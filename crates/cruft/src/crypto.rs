
use crate::register::{
    make_callable, make_callable_rooted, new_object, register_method, set_constant,
};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::value::{ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static LAST_UUID_V7_MILLIS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };

    static SECURE_HEAP_USED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn x509_time_display(bytes: &[u8], tag: u8) -> String {
    let s: String = bytes.iter().map(|&b| b as char).collect();
    let digits: Vec<char> = s.chars().filter(|c| c.is_ascii_digit()).collect();
    let (year, rest): (i32, &[char]) = if tag == 0x18 && digits.len() >= 14 {
        (
            digits[0..4].iter().collect::<String>().parse().unwrap_or(0),
            &digits[4..],
        )
    } else if digits.len() >= 12 {
        let yy: i32 = digits[0..2].iter().collect::<String>().parse().unwrap_or(0);
        (if yy < 50 { 2000 + yy } else { 1900 + yy }, &digits[2..])
    } else {
        return s;
    };
    let g =
        |a: usize, b: usize| -> i32 { rest[a..b].iter().collect::<String>().parse().unwrap_or(0) };
    let (mo, da, hh, mi, ss) = (g(0, 2), g(2, 4), g(4, 6), g(6, 8), g(8, 10));
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = M.get((mo.max(1) - 1) as usize).copied().unwrap_or("Jan");
    format!("{mon} {da:>2} {hh:02}:{mi:02}:{ss:02} {year} GMT")
}

fn crypto_number_display(value: f64) -> String {
    rusty_js_runtime::node_received::out_of_range_number(value)
}

fn out_of_range_display<T: std::borrow::Borrow<f64>>(value: T) -> String {
    crypto_number_display(*value.borrow())
}

fn secure_heap_configuration() -> Option<(usize, usize)> {
    let total = std::env::var("CRUFT_NODE_SECURE_HEAP_TOTAL")
        .ok()?
        .parse::<usize>()
        .ok()?;
    let minimum = std::env::var("CRUFT_NODE_SECURE_HEAP_MIN")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1);
    Some((total, minimum))
}

fn secure_heap_used() -> usize {
    SECURE_HEAP_USED.with(|used| used.get())
}

fn reserve_secure_key_material(bytes: usize) -> Result<(), RuntimeError> {
    let Some((total, minimum)) = secure_heap_configuration() else {
        return Ok(());
    };
    let units = bytes
        .checked_add(minimum.saturating_sub(1))
        .and_then(|value| value.checked_div(minimum))
        .unwrap_or(usize::MAX);
    let allocation = units.checked_mul(minimum).unwrap_or(usize::MAX);
    SECURE_HEAP_USED.with(|used| {
        let next = used.get().checked_add(allocation).unwrap_or(usize::MAX);
        if next > total {
            return Err(RuntimeError::TypeError(
                "secure heap allocation failed".into(),
            ));
        }
        used.set(next);
        Ok(())
    })
}

fn key_object_slot(rt: &Runtime, id: ObjectRef, name: &str) -> Value {
    rt.obj(id)
        .private_members()
        .and_then(|members| members.fields.get(name))
        .cloned()
        .unwrap_or(Value::Undefined)
}

fn set_key_object_slot(rt: &mut Runtime, id: ObjectRef, name: &str, value: Value) {
    rt.obj_mut(id)
        .private_members_mut()
        .fields
        .insert(name.to_string(), value);
}

enum AsyncCryptoResult {
    Signature(Vec<u8>),
    Verified(bool),
}

enum AsyncCryptoJob {
    SignEd25519 {
        seed: Vec<u8>,
        data: Vec<u8>,
        context: Vec<u8>,
    },
    SignEd448 {
        seed: Vec<u8>,
        public_key: Vec<u8>,
        data: Vec<u8>,
        context: Vec<u8>,
    },
    VerifyEd25519 {
        public_key: Vec<u8>,
        data: Vec<u8>,
        signature: Vec<u8>,
        context: Vec<u8>,
    },
    VerifyEd448 {
        public_key: Vec<u8>,
        data: Vec<u8>,
        signature: Vec<u8>,
        context: Vec<u8>,
    },
}

impl AsyncCryptoJob {
    fn run(self) -> AsyncCryptoResult {
        match self {
            Self::SignEd25519 {
                seed,
                data,
                context,
            } => AsyncCryptoResult::Signature(rusty_web_crypto::ed25519_sign_with_context(
                &seed, &data, &context,
            )),
            Self::SignEd448 {
                seed,
                public_key,
                data,
                context,
            } => AsyncCryptoResult::Signature(
                rusty_web_crypto::ed448_sign_with_context_and_public_key(
                    &seed,
                    &data,
                    &context,
                    &public_key,
                    &|input, len| shake(input, 136, len),
                ),
            ),
            Self::VerifyEd25519 {
                public_key,
                data,
                signature,
                context,
            } => AsyncCryptoResult::Verified(rusty_web_crypto::ed25519_verify_with_context(
                &public_key,
                &data,
                &signature,
                &context,
            )),
            Self::VerifyEd448 {
                public_key,
                data,
                signature,
                context,
            } => AsyncCryptoResult::Verified(rusty_web_crypto::ed448_verify_with_context(
                &public_key,
                &data,
                &signature,
                &context,
                &|input, len| shake(input, 136, len),
            )),
        }
    }
}

struct PendingAsyncCrypto {
    agent_id: AgentId,
    rx: std::sync::mpsc::Receiver<AsyncCryptoResult>,
    callback: Value,
    domain: Value,
    root_key: String,
}

thread_local! {
    static PENDING_ASYNC_CRYPTO: std::cell::RefCell<Vec<PendingAsyncCrypto>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static NEXT_ASYNC_CRYPTO_ID: std::cell::RefCell<u64> = const { std::cell::RefCell::new(1) };
    static ED448_PUBLIC_KEY_CACHE: std::cell::RefCell<Vec<(Vec<u8>, Vec<u8>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn cached_ed448_public_key(seed: &[u8]) -> Vec<u8> {
    ED448_PUBLIC_KEY_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, public_key)) = cache.iter().find(|(known, _)| known == seed) {
            return public_key.clone();
        }
        let public_key =
            rusty_web_crypto::ed448_public_key(seed, &|input, len| shake(input, 136, len));
        if cache.len() == 32 {
            cache.remove(0);
        }
        cache.push((seed.to_vec(), public_key.clone()));
        public_key
    })
}

fn next_async_crypto_root_key() -> String {
    NEXT_ASYNC_CRYPTO_ID.with(|id| {
        let mut id = id.borrow_mut();
        let key = format!("crypto:async-job:{}", *id);
        *id = id.wrapping_add(1);
        key
    })
}

pub fn poll_async_crypto(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    use std::sync::mpsc::TryRecvError;

    let agent_id = rt.agent_id();
    let ready = PENDING_ASYNC_CRYPTO.with(|pending| {
        let mut pending = pending.borrow_mut();
        let mut index = 0;
        while index < pending.len() {
            if pending[index].agent_id != agent_id {
                index += 1;
                continue;
            }
            match pending[index].rx.try_recv() {
                Ok(result) => return Some((pending.swap_remove(index), result)),
                Err(TryRecvError::Disconnected) => {
                    let orphan = pending.swap_remove(index);
                    rt.release_host_roots(&orphan.root_key);
                }
                Err(TryRecvError::Empty) => index += 1,
            }
        }
        None
    });

    let Some((job, result)) = ready else {
        return Ok(false);
    };
    rt.release_host_roots(&job.root_key);
    let outcome = match result {
        AsyncCryptoResult::Signature(bytes) => Ok(make_buffer(rt, &bytes)),
        AsyncCryptoResult::Verified(verified) => Ok(Value::Boolean(verified)),
    };
    enqueue_crypto_callback_with_domain(
        rt,
        "crypto async worker callback",
        job.domain,
        job.callback,
        outcome,
    );
    Ok(true)
}

pub fn has_pending_async_crypto(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    PENDING_ASYNC_CRYPTO.with(|pending| pending.borrow().iter().any(|job| job.agent_id == agent_id))
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let h = sha256_core(
        data,
        &[
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ],
    );
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn sha224(data: &[u8]) -> [u8; 28] {
    let h = sha256_core(
        data,
        &[
            0xc1059ed8, 0x367cd507, 0x3070dd17, 0xf70e5939, 0xffc00b31, 0x68581511, 0x64f98fa7,
            0xbefa4fa4,
        ],
    );
    let mut out = [0u8; 28];
    for i in 0..7 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn sha256_core(data: &[u8], iv: &[u32; 8]) -> [u32; 8] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = *iv;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let mj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(mj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let (f, k) = if i < 20 {
                ((b & c) | (!b & d), 0x5A827999)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9EBA1)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1BBCDC)
            } else {
                (b ^ c ^ d, 0xCA62C1D6)
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for i in 0..5 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
        for i in 0..64 {
            let (f, g) = if i < 16 {
                ((b & c) | (!b & d), i)
            } else if i < 32 {
                ((d & b) | (!d & c), (5 * i + 1) % 16)
            } else if i < 48 {
                (b ^ c ^ d, (3 * i + 5) % 16)
            } else {
                (c ^ (b | !d), (7 * i) % 16)
            };
            let t = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(t.rotate_left(S[i]));
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for i in 0..4 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_le_bytes());
    }
    out
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i + 2 < bytes.len() {
        let b = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(T[((b >> 18) & 0x3f) as usize] as char);
        out.push(T[((b >> 12) & 0x3f) as usize] as char);
        out.push(T[((b >> 6) & 0x3f) as usize] as char);
        out.push(T[(b & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = bytes.len() - i;
    if rem == 1 {
        let b = (bytes[i] as u32) << 16;
        out.push(T[((b >> 18) & 0x3f) as usize] as char);
        out.push(T[((b >> 12) & 0x3f) as usize] as char);
        out.push_str("==");
    } else if rem == 2 {
        let b = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
        out.push(T[((b >> 18) & 0x3f) as usize] as char);
        out.push(T[((b >> 12) & 0x3f) as usize] as char);
        out.push(T[((b >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
    out
}

fn base64url_encode(bytes: &[u8]) -> String {
    let mut s = base64_encode(bytes);
    s = s.replace('+', "-").replace('/', "_");
    while s.ends_with('=') {
        s.pop();
    }
    s
}

fn base64url_decode(s: &str) -> Vec<u8> {
    let mut t = s.replace('-', "+").replace('_', "/");
    while t.len() % 4 != 0 {
        t.push('=');
    }
    rusty_js_basen::decode_base64(&t).unwrap_or_default()
}

fn ripemd160(data: &[u8]) -> [u8; 20] {
    #[inline]
    fn f(j: usize, x: u32, y: u32, z: u32) -> u32 {
        match j {
            0..=15 => x ^ y ^ z,
            16..=31 => (x & y) | (!x & z),
            32..=47 => (x | !y) ^ z,
            48..=63 => (x & z) | (y & !z),
            _ => x ^ (y | !z),
        }
    }
    const KL: [u32; 5] = [
        0x0000_0000,
        0x5A82_7999,
        0x6ED9_EBA1,
        0x8F1B_BCDC,
        0xA953_FD4E,
    ];
    const KR: [u32; 5] = [
        0x50A2_8BE6,
        0x5C4D_D124,
        0x6D70_3EF3,
        0x7A6D_76E9,
        0x0000_0000,
    ];
    const RL: [usize; 80] = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9,
        5, 2, 14, 11, 8, 3, 10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8,
        12, 4, 13, 3, 7, 15, 14, 5, 6, 2, 4, 0, 5, 9, 7, 12, 2, 10, 14, 1, 3, 8, 11, 6, 15, 13,
    ];
    const RR: [usize; 80] = [
        5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8,
        12, 4, 9, 1, 2, 15, 5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11,
        15, 0, 5, 12, 2, 13, 9, 7, 10, 14, 12, 15, 10, 4, 1, 5, 8, 7, 6, 2, 13, 14, 0, 3, 9, 11,
    ];
    const SL: [u32; 80] = [
        11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12,
        15, 9, 11, 7, 13, 12, 11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14,
        15, 14, 15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12, 9, 15, 5, 11, 6, 8, 13, 12, 5, 12, 13, 14, 11,
        8, 5, 6,
    ];
    const SR: [u32; 80] = [
        8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7,
        12, 7, 6, 15, 13, 11, 9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11,
        14, 14, 6, 14, 6, 9, 12, 9, 12, 5, 15, 8, 8, 5, 12, 9, 12, 5, 14, 6, 8, 13, 6, 5, 15, 13,
        11, 11,
    ];
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_le_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut x = [0u32; 16];
        for (i, w) in x.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut al, mut bl, mut cl, mut dl, mut el) = (h[0], h[1], h[2], h[3], h[4]);
        let (mut ar, mut br, mut cr, mut dr, mut er) = (h[0], h[1], h[2], h[3], h[4]);
        for j in 0..80 {
            let round = j / 16;
            let t = al
                .wrapping_add(f(j, bl, cl, dl))
                .wrapping_add(x[RL[j]])
                .wrapping_add(KL[round])
                .rotate_left(SL[j])
                .wrapping_add(el);
            al = el;
            el = dl;
            dl = cl.rotate_left(10);
            cl = bl;
            bl = t;
            let t2 = ar
                .wrapping_add(f(79 - j, br, cr, dr))
                .wrapping_add(x[RR[j]])
                .wrapping_add(KR[round])
                .rotate_left(SR[j])
                .wrapping_add(er);
            ar = er;
            er = dr;
            dr = cr.rotate_left(10);
            cr = br;
            br = t2;
        }
        let t = h[1].wrapping_add(cl).wrapping_add(dr);
        h[1] = h[2].wrapping_add(dl).wrapping_add(er);
        h[2] = h[3].wrapping_add(el).wrapping_add(ar);
        h[3] = h[4].wrapping_add(al).wrapping_add(br);
        h[4] = h[0].wrapping_add(bl).wrapping_add(cr);
        h[0] = t;
    }
    let mut out = [0u8; 20];
    for (i, hv) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&hv.to_le_bytes());
    }
    out
}

fn keccak_f1600(a: &mut [u64; 25]) {
    const RC: [u64; 24] = [
        0x0000_0000_0000_0001,
        0x0000_0000_0000_8082,
        0x8000_0000_0000_808a,
        0x8000_0000_8000_8000,
        0x0000_0000_0000_808b,
        0x0000_0000_8000_0001,
        0x8000_0000_8000_8081,
        0x8000_0000_0000_8009,
        0x0000_0000_0000_008a,
        0x0000_0000_0000_0088,
        0x0000_0000_8000_8009,
        0x0000_0000_8000_000a,
        0x0000_0000_8000_808b,
        0x8000_0000_0000_008b,
        0x8000_0000_0000_8089,
        0x8000_0000_0000_8003,
        0x8000_0000_0000_8002,
        0x8000_0000_0000_0080,
        0x0000_0000_0000_800a,
        0x8000_0000_8000_000a,
        0x8000_0000_8000_8081,
        0x8000_0000_0000_8080,
        0x0000_0000_8000_0001,
        0x8000_0000_8000_8008,
    ];
    const RHO: [u32; 24] = [
        1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44,
    ];
    const PI: [usize; 24] = [
        10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1,
    ];
    for rc in RC.iter() {

        let mut c = [0u64; 5];
        for x in 0..5 {
            c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20];
        }
        for x in 0..5 {
            let d = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                a[x + 5 * y] ^= d;
            }
        }

        let mut last = a[1];
        for i in 0..24 {
            let j = PI[i];
            let tmp = a[j];
            a[j] = last.rotate_left(RHO[i]);
            last = tmp;
        }

        for y in 0..5 {
            let row = [
                a[5 * y],
                a[5 * y + 1],
                a[5 * y + 2],
                a[5 * y + 3],
                a[5 * y + 4],
            ];
            for x in 0..5 {
                a[x + 5 * y] = row[x] ^ ((!row[(x + 1) % 5]) & row[(x + 2) % 5]);
            }
        }

        a[0] ^= *rc;
    }
}

fn sha3(data: &[u8], rate_bytes: usize, out_len: usize) -> Vec<u8> {
    keccak_xof(data, rate_bytes, out_len, 0x06)
}

fn shake(data: &[u8], rate_bytes: usize, out_len: usize) -> Vec<u8> {
    keccak_xof(data, rate_bytes, out_len, 0x1f)
}

fn keccak_xof(data: &[u8], rate_bytes: usize, out_len: usize, dom: u8) -> Vec<u8> {

    if out_len == 0 {
        return Vec::new();
    }
    let mut buf = data.to_vec();
    let padlen = rate_bytes - (buf.len() % rate_bytes);
    if padlen == 1 {
        buf.push(dom | 0x80);
    } else {
        buf.push(dom);
        buf.extend(std::iter::repeat(0u8).take(padlen - 2));
        buf.push(0x80);
    }
    let mut state = [0u64; 25];
    for block in buf.chunks_exact(rate_bytes) {
        for i in 0..(rate_bytes / 8) {
            let lane = u64::from_le_bytes([
                block[i * 8],
                block[i * 8 + 1],
                block[i * 8 + 2],
                block[i * 8 + 3],
                block[i * 8 + 4],
                block[i * 8 + 5],
                block[i * 8 + 6],
                block[i * 8 + 7],
            ]);
            state[i] ^= lane;
        }
        keccak_f1600(&mut state);
    }
    let mut out = Vec::with_capacity(out_len);
    'squeeze: loop {
        for i in 0..(rate_bytes / 8) {
            for b in state[i].to_le_bytes() {
                out.push(b);
                if out.len() == out_len {
                    break 'squeeze;
                }
            }
        }
        keccak_f1600(&mut state);
    }
    out
}

fn blake2b512(data: &[u8]) -> [u8; 64] {
    const IV: [u64; 8] = [
        0x6a09e667f3bcc908,
        0xbb67ae8584caa73b,
        0x3c6ef372fe94f82b,
        0xa54ff53a5f1d36f1,
        0x510e527fade682d1,
        0x9b05688c2b3e6c1f,
        0x1f83d9abfb41bd6b,
        0x5be0cd19137e2179,
    ];
    const SIGMA: [[usize; 16]; 12] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
        [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
        [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
        [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
        [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
        [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
        [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
        [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
        [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    ];
    #[inline]
    fn g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
        v[d] = (v[d] ^ v[a]).rotate_right(32);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(24);
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
        v[d] = (v[d] ^ v[a]).rotate_right(16);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(63);
    }
    fn compress(h: &mut [u64; 8], block: &[u8; 128], t: u128, last: bool) {
        let mut m = [0u64; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u64::from_le_bytes(block[i * 8..i * 8 + 8].try_into().unwrap());
        }
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= t as u64;
        v[13] ^= (t >> 64) as u64;
        if last {
            v[14] ^= 0xffff_ffff_ffff_ffff;
        }
        for s in SIGMA.iter() {
            g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
    }
    let mut h = IV;

    h[0] ^= 0x0101_0000 ^ 64;
    let ll = data.len();
    if ll == 0 {
        compress(&mut h, &[0u8; 128], 0, true);
    } else {
        let non_last = (ll - 1) / 128;
        for i in 0..non_last {
            let mut block = [0u8; 128];
            block.copy_from_slice(&data[i * 128..i * 128 + 128]);
            compress(&mut h, &block, ((i as u128) + 1) * 128, false);
        }
        let start = non_last * 128;
        let mut block = [0u8; 128];
        block[..ll - start].copy_from_slice(&data[start..]);
        compress(&mut h, &block, ll as u128, true);
    }
    let mut out = [0u8; 64];
    for (i, word) in h.iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn blake2s256(data: &[u8]) -> [u8; 32] {
    const IV: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    const SIGMA: [[usize; 16]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
        [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
        [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
        [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
        [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
        [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
        [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
        [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
        [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    ];
    #[inline]
    fn g(v: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, x: u32, y: u32) {
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
        v[d] = (v[d] ^ v[a]).rotate_right(16);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(12);
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
        v[d] = (v[d] ^ v[a]).rotate_right(8);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(7);
    }
    fn compress(h: &mut [u32; 8], block: &[u8; 64], t: u64, last: bool) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        let mut v = [0u32; 16];
        v[..8].copy_from_slice(h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= t as u32;
        v[13] ^= (t >> 32) as u32;
        if last {
            v[14] ^= 0xffff_ffff;
        }
        for s in SIGMA.iter() {
            g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
    }
    let mut h = IV;

    h[0] ^= 0x0101_0000 ^ 32;
    let ll = data.len();
    if ll == 0 {
        compress(&mut h, &[0u8; 64], 0, true);
    } else {
        let non_last = (ll - 1) / 64;
        for i in 0..non_last {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[i * 64..i * 64 + 64]);
            compress(&mut h, &block, ((i as u64) + 1) * 64, false);
        }
        let start = non_last * 64;
        let mut block = [0u8; 64];
        block[..ll - start].copy_from_slice(&data[start..]);
        compress(&mut h, &block, ll as u64, true);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn sha512_core(data: &[u8], iv: &[u64; 8]) -> [u64; 8] {
    const K: [u64; 80] = [
        0x428a2f98d728ae22,
        0x7137449123ef65cd,
        0xb5c0fbcfec4d3b2f,
        0xe9b5dba58189dbbc,
        0x3956c25bf348b538,
        0x59f111f1b605d019,
        0x923f82a4af194f9b,
        0xab1c5ed5da6d8118,
        0xd807aa98a3030242,
        0x12835b0145706fbe,
        0x243185be4ee4b28c,
        0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f,
        0x80deb1fe3b1696b1,
        0x9bdc06a725c71235,
        0xc19bf174cf692694,
        0xe49b69c19ef14ad2,
        0xefbe4786384f25e3,
        0x0fc19dc68b8cd5b5,
        0x240ca1cc77ac9c65,
        0x2de92c6f592b0275,
        0x4a7484aa6ea6e483,
        0x5cb0a9dcbd41fbd4,
        0x76f988da831153b5,
        0x983e5152ee66dfab,
        0xa831c66d2db43210,
        0xb00327c898fb213f,
        0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2,
        0xd5a79147930aa725,
        0x06ca6351e003826f,
        0x142929670a0e6e70,
        0x27b70a8546d22ffc,
        0x2e1b21385c26c926,
        0x4d2c6dfc5ac42aed,
        0x53380d139d95b3df,
        0x650a73548baf63de,
        0x766a0abb3c77b2a8,
        0x81c2c92e47edaee6,
        0x92722c851482353b,
        0xa2bfe8a14cf10364,
        0xa81a664bbc423001,
        0xc24b8b70d0f89791,
        0xc76c51a30654be30,
        0xd192e819d6ef5218,
        0xd69906245565a910,
        0xf40e35855771202a,
        0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8,
        0x1e376c085141ab53,
        0x2748774cdf8eeb99,
        0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63,
        0x4ed8aa4ae3418acb,
        0x5b9cca4f7763e373,
        0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc,
        0x78a5636f43172f60,
        0x84c87814a1f0ab72,
        0x8cc702081a6439ec,
        0x90befffa23631e28,
        0xa4506cebde82bde9,
        0xbef9a3f7b2c67915,
        0xc67178f2e372532b,
        0xca273eceea26619c,
        0xd186b8c721c0c207,
        0xeada7dd6cde0eb1e,
        0xf57d4f7fee6ed178,
        0x06f067aa72176fba,
        0x0a637dc5a2c898a6,
        0x113f9804bef90dae,
        0x1b710b35131c471b,
        0x28db77f523047d84,
        0x32caab7b40c72493,
        0x3c9ebe0a15c9bebc,
        0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6,
        0x597f299cfc657e2a,
        0x5fcb6fab3ad6faec,
        0x6c44198c4a475817,
    ];
    let mut h: [u64; 8] = *iv;
    let bit_len = (data.len() as u128).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 128 != 112 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(128) {
        let mut w = [0u64; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u64::from_be_bytes(chunk[i * 8..i * 8 + 8].try_into().unwrap());
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let mj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(mj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h
}

fn sha512_256(data: &[u8]) -> [u8; 32] {
    let h = sha512_core(
        data,
        &[
            0x22312194fc2bf72c,
            0x9f555fa3c84c64c2,
            0x2393b86b6f53b151,
            0x963877195940eabd,
            0x96283ee2a88effe3,
            0xbe5e1e2553863992,
            0x2b0199fc2c85b8aa,
            0x0eb72ddc81c52ca2,
        ],
    );
    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..i * 8 + 8].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn sha512_224(data: &[u8]) -> [u8; 28] {
    let h = sha512_core(
        data,
        &[
            0x8c3d37c819544da2,
            0x73e1996689dcd4d6,
            0x1dfab7ae32ff9c82,
            0x679dd514582f9fcf,
            0x0f6d2b697bd44da8,
            0x77e36f7304c48942,
            0x3f9d85a86a1d36c8,
            0x1112e6ad91d692a1,
        ],
    );
    let mut out = [0u8; 28];

    for i in 0..3 {
        out[i * 8..i * 8 + 8].copy_from_slice(&h[i].to_be_bytes());
    }
    out[24..28].copy_from_slice(&h[3].to_be_bytes()[..4]);
    out
}

fn sm3(data: &[u8]) -> [u8; 32] {
    #[inline]
    fn p0(x: u32) -> u32 {
        x ^ x.rotate_left(9) ^ x.rotate_left(17)
    }
    #[inline]
    fn p1(x: u32) -> u32 {
        x ^ x.rotate_left(15) ^ x.rotate_left(23)
    }
    let mut v: [u32; 8] = [
        0x7380166f, 0x4914b2b9, 0x172442d7, 0xda8a0600, 0xa96f30bc, 0x163138aa, 0xe38dee4d,
        0xb0fb0e4e,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 68];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for j in 16..68 {
            w[j] = p1(w[j - 16] ^ w[j - 9] ^ w[j - 3].rotate_left(15))
                ^ w[j - 13].rotate_left(7)
                ^ w[j - 6];
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) =
            (v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
        for j in 0..64 {
            let t = if j < 16 { 0x79cc4519u32 } else { 0x7a879d8au32 };
            let ss1 = a
                .rotate_left(12)
                .wrapping_add(e)
                .wrapping_add(t.rotate_left((j % 32) as u32))
                .rotate_left(7);
            let ss2 = ss1 ^ a.rotate_left(12);
            let (ff, gg) = if j < 16 {
                (a ^ b ^ c, e ^ f ^ g)
            } else {
                ((a & b) | (a & c) | (b & c), (e & f) | (!e & g))
            };
            let wpj = w[j] ^ w[j + 4];
            let tt1 = ff.wrapping_add(d).wrapping_add(ss2).wrapping_add(wpj);
            let tt2 = gg.wrapping_add(h).wrapping_add(ss1).wrapping_add(w[j]);
            d = c;
            c = b.rotate_left(9);
            b = a;
            a = tt1;
            h = g;
            g = f.rotate_left(19);
            f = e;
            e = p0(tt2);
        }
        v[0] ^= a;
        v[1] ^= b;
        v[2] ^= c;
        v[3] ^= d;
        v[4] ^= e;
        v[5] ^= f;
        v[6] ^= g;
        v[7] ^= h;
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&v[i].to_be_bytes());
    }
    out
}

fn digest_bytes(alg: &str, data: &[u8]) -> Vec<u8> {
    match normalize_digest(alg).as_str() {
        "sha256" => sha256(data).to_vec(),
        "sha224" => sha224(data).to_vec(),
        "sha1" => sha1(data).to_vec(),
        "md5" => md5(data).to_vec(),
        "sha384" => rusty_web_crypto::digest_sha384(data).to_vec(),
        "sha512" => rusty_web_crypto::digest_sha512(data).to_vec(),

        "ripemd160" | "rmd160" | "ripemd" => ripemd160(data).to_vec(),

        "sha3256" => sha3(data, 136, 32),
        "sha3512" => sha3(data, 72, 64),
        "sha3384" => sha3(data, 104, 48),
        "sha3224" => sha3(data, 144, 28),
        "blake2b512" => blake2b512(data).to_vec(),
        "blake2s256" => blake2s256(data).to_vec(),

        "md5sha1" => {
            let mut v = md5(data).to_vec();
            v.extend_from_slice(&sha1(data));
            v
        }
        "sha512256" => sha512_256(data).to_vec(),
        "sha512224" => sha512_224(data).to_vec(),
        "sm3" => sm3(data).to_vec(),
        _ => sha256(data).to_vec(),
    }
}

fn digest_bytes_len(alg: &str, data: &[u8], out_len: Option<usize>) -> Vec<u8> {
    match normalize_digest(alg).as_str() {

        "shake128" => shake(data, 168, out_len.unwrap_or(16)),
        "shake256" => shake(data, 136, out_len.unwrap_or(32)),
        _ => digest_bytes(alg, data),
    }
}

fn normalize_digest(alg: &str) -> String {
    let n = alg.to_ascii_lowercase().replace('-', "");

    if n == "dss1" {
        "sha1".to_string()
    } else {
        n
    }
}

fn digest_supported(alg: &str) -> bool {
    matches!(
        normalize_digest(alg).as_str(),
        "sha1"
            | "sha224"
            | "sha256"
            | "sha384"
            | "sha512"
            | "md5"
            | "ripemd160"
            | "rmd160"
            | "ripemd"
            | "sha3224"
            | "sha3256"
            | "sha3384"
            | "sha3512"
            | "shake128"
            | "shake256"
            | "blake2b512"
            | "blake2s256"
            | "md5sha1"
            | "sha512256"
            | "sha512224"
            | "sm3"
    )
}

fn value_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.as_str().to_string(),
        Some(Value::Number(n)) => {
            if n.fract() == 0.0 {
                (*n as i64).to_string()
            } else {
                n.to_string()
            }
        }
        Some(Value::Boolean(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn object_len(rt: &mut Runtime, id: ObjectRef) -> usize {
    match rt.object_get(id, "length") {
        Value::Number(n) if n.is_finite() && n > 0.0 => n as usize,
        _ => 0,
    }
}

fn node_received_suffix(rt: &Runtime, value: Option<&Value>) -> String {

    rusty_js_runtime::node_received::received_suffix(rt, value)
}

fn node_invalid_arg_type(
    rt: &mut Runtime,
    name: &str,
    expected: &str,
    value: Option<&Value>,
) -> RuntimeError {
    let suffix = node_received_suffix(rt, value);
    coded_crypto_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        &format!("The \"{name}\" argument must be {expected}.{suffix}"),
    )
}

fn require_string_arg(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
) -> Result<(), RuntimeError> {
    if matches!(value, Some(Value::String(_))) {
        Ok(())
    } else {
        Err(node_invalid_arg_type(rt, name, "of type string", value))
    }
}

fn require_number_arg(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
) -> Result<(), RuntimeError> {
    if matches!(value, Some(Value::Number(_))) {
        Ok(())
    } else {
        Err(node_invalid_arg_type(rt, name, "of type number", value))
    }
}

fn require_object_arg(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
) -> Result<(), RuntimeError> {
    let ok = match value {
        Some(Value::Object(id)) => {
            !rt.is_callable(&Value::Object(*id))
                && !matches!(
                    rt.obj(*id).internal_kind,
                    rusty_js_runtime::value::InternalKind::Array
                )
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(node_invalid_arg_type(rt, name, "of type object", value))
    }
}

fn is_array_buffer_or_view(rt: &Runtime, value: Option<&Value>) -> bool {
    match value {
        Some(Value::Object(id)) => {
            rt.typed_array_view_bytes(*id).is_some() || rt.array_buffers.contains_key(id)
        }
        _ => false,
    }
}

fn require_byte_source_arg(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
    expected: &str,
    allow_secret_key: bool,
) -> Result<(), RuntimeError> {
    let ok = match value {
        Some(Value::String(_)) => true,
        Some(Value::Object(id)) => {
            is_array_buffer_or_view(rt, value)
                || (allow_secret_key
                    && matches!(
                        key_object_slot(rt, *id, "__cruft_key_bytes"),
                        Value::String(_)
                    ))
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(node_invalid_arg_type(rt, name, expected, value))
    }
}

fn require_cipher_key_arg(rt: &mut Runtime, value: Option<&Value>) -> Result<(), RuntimeError> {
    if let Some(Value::Object(key)) = value {
        if matches!(
            rusty_js_runtime::crypto_key_slot(rt, *key, "material"),
            Value::Object(_)
        ) {
            return Ok(());
        }
        if matches!(
            key_object_slot(rt, *key, "__cruft_key_object"),
            Value::Boolean(true)
        ) {
            require_key_object_type(rt, value.expect("present key"), &["secret"])?;
        }
    }
    require_byte_source_arg(
        rt, value, "key",
        "of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, KeyObject, or CryptoKey",
        true,
    )
}

fn require_cipher_iv_arg(rt: &mut Runtime, value: Option<&Value>) -> Result<(), RuntimeError> {
    if matches!(value, Some(Value::Null)) {
        return Ok(());
    }
    require_byte_source_arg(
        rt,
        value,
        "iv",
        "of type string or an instance of ArrayBuffer, Buffer, TypedArray, or DataView",
        false,
    )
}

fn require_number_property(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
) -> Result<(), RuntimeError> {
    if matches!(value, Some(Value::Number(_))) {
        return Ok(());
    }
    let suffix = node_received_suffix(rt, value);
    Err(coded_crypto_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        &format!("The \"{name}\" property must be of type number.{suffix}"),
    ))
}

fn invalid_property_value(rt: &mut Runtime, name: &str, value: &Value) -> RuntimeError {
    let shown = rusty_js_runtime::node_received::arg_value_received(rt, value);
    coded_crypto_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_VALUE",
        &format!("The property '{name}' is invalid. Received {shown}"),
    )
}

fn raw_asymmetric_key_type_error(
    rt: &mut Runtime,
    algorithm: &str,
    format: &str,
) -> Option<RuntimeError> {
    let raw_capable = matches!(
        algorithm,
        "ed25519"
            | "ed448"
            | "x25519"
            | "x448"
            | "ec"
            | "ml-dsa-44"
            | "ml-dsa-65"
            | "ml-dsa-87"
            | "ml-kem-512"
            | "ml-kem-768"
            | "ml-kem-1024"
    ) || algorithm.starts_with("slh-dsa-");
    let no_raw_form = matches!(algorithm, "rsa" | "rsa-pss" | "dsa" | "dh")
        || (algorithm == "ec" && format == "raw-seed");
    if no_raw_form {
        return Some(coded_crypto_error(
            rt,
            "Error",
            "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
            "The selected key encoding is incompatible with the key type",
        ));
    }
    if !raw_capable {
        let shown = algorithm.split('\0').next().unwrap_or("");
        return Some(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            &format!("Invalid asymmetricKeyType: {shown}"),
        ));
    }
    None
}

fn require_key_object_type(
    rt: &mut Runtime,
    value: &Value,
    allowed: &[&str],
) -> Result<(), RuntimeError> {
    if let Value::Object(id) = value {

        if let Ok(Value::String(actual)) = rt.read_property(*id, "type") {
            let actual = actual.as_str().to_string();
            if matches!(actual.as_str(), "secret" | "public" | "private")
                && !allowed.contains(&actual.as_str())
            {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_CRYPTO_INVALID_KEY_OBJECT_TYPE",
                    &format!(
                        "Invalid key object type {actual}, expected {}.",
                        allowed.join(" or ")
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn require_key_carrier_encoding(
    rt: &mut Runtime,
    value: &Value,
    path: &str,
    private_only: bool,
) -> Result<(), RuntimeError> {
    let Value::Object(id) = value else {
        return Ok(());
    };
    if matches!(
        key_object_slot(rt, *id, "__cruft_key_object"),
        Value::Boolean(true)
    ) || is_array_buffer_or_view(rt, Some(value))
    {
        return Ok(());
    }
    let format = rt.read_property(*id, "format")?;
    let format_name = match &format {
        Value::Undefined => "pem",
        Value::String(s) => s.as_str(),
        _ => {
            return Err(invalid_property_value(
                rt,
                &format!("{path}.format"),
                &format,
            ))
        }
    };
    if !matches!(
        format_name,
        "pem" | "der" | "jwk" | "raw-public" | "raw-private" | "raw-seed"
    ) || (private_only && format_name == "raw-public")
    {
        return Err(invalid_property_value(
            rt,
            &format!("{path}.format"),
            &format,
        ));
    }
    if format_name == "jwk" {
        let key = rt.read_property(*id, "key")?;
        let valid = matches!(&key, Value::Object(key_id)
            if !rt.is_callable(&key)
                && !matches!(rt.obj(*key_id).internal_kind, rusty_js_runtime::value::InternalKind::Array));
        if !valid {
            let suffix = node_received_suffix(rt, Some(&key));
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"{path}.key\" property must be of type object.{suffix}"),
            ));
        }
    }
    if matches!(format_name, "pem" | "der") {
        let kind = rt.read_property(*id, "type")?;
        let valid = match &kind {
            Value::Undefined => format_name == "pem",
            Value::String(s) => {
                matches!(s.as_str(), "pkcs1" | "pkcs8" | "sec1")
                    || (!private_only && s.as_str() == "spki")
            }
            _ => false,
        };
        if !valid {
            return Err(invalid_property_value(rt, &format!("{path}.type"), &kind));
        }
    }
    Ok(())
}

fn require_array_buffer_or_view_arg(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
) -> Result<(), RuntimeError> {
    if is_array_buffer_or_view(rt, value) {
        Ok(())
    } else {
        Err(node_invalid_arg_type(
            rt,
            name,
            "an instance of ArrayBuffer or ArrayBufferView",
            value,
        ))
    }
}

fn extract_bytes(rt: &mut Runtime, v: &Value) -> Vec<u8> {
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) => {

            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return bytes;
            }

            if let Some(rec) = rt.array_buffers.get(id) {
                return rec.data.clone();
            }

            if let Value::String(hex) = key_object_slot(rt, *id, "__cruft_key_bytes") {
                let h = hex.as_bytes();
                let mut out = Vec::with_capacity(h.len() / 2);
                let mut i = 0;
                while i + 1 < h.len() {
                    let hi = (h[i] as char).to_digit(16);
                    let lo = (h[i + 1] as char).to_digit(16);
                    if let (Some(hi), Some(lo)) = (hi, lo) {
                        out.push(((hi << 4) | lo) as u8);
                    }
                    i += 2;
                }
                return out;
            }

            if let Value::Object(material) = rusty_js_runtime::crypto_key_slot(rt, *id, "material")
            {
                if let Some(bytes) = rt.typed_array_view_bytes(material) {
                    return bytes;
                }
                if let Some(rec) = rt.array_buffers.get(&material) {
                    return rec.data.clone();
                }
            }
            let len = object_len(rt, *id);
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                match rt.object_get(*id, &i.to_string()) {
                    Value::Number(n) => out.push(n as u8),
                    _ => {}
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

fn pbkdf2_bytes_argument(
    rt: &mut Runtime,
    name: &str,
    value: Option<&Value>,
) -> Result<Vec<u8>, RuntimeError> {
    let value = value.unwrap_or(&Value::Undefined);
    let valid = match value {
        Value::String(_) => true,
        Value::Object(id) => {
            rt.typed_array_view_bytes(*id).is_some() || rt.array_buffers.contains_key(id)
        }
        _ => false,
    };
    if valid {
        return Ok(extract_bytes(rt, value));
    }
    Err(coded_crypto_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        &format!(
            "The \"{name}\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, or DataView.{}",
            random_argument_suffix(rt, value)
        ),
    ))
}

fn make_buffer(rt: &mut Runtime, bytes: &[u8]) -> Value {

    crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
}

fn make_arraybuffer(rt: &mut Runtime, bytes: &[u8]) -> Value {
    let mut ab = rusty_js_runtime::value::Object::new_ordinary();
    ab.proto = rt.array_buffer_prototype;
    let ab_id = rt.alloc_object(ab);
    rt.array_buffers.insert(
        ab_id,
        rusty_js_runtime::interp::ArrayBufferRecord {
            byte_length: bytes.len(),
            max_byte_length: bytes.len(),
            backing_epoch: 0,
            data: bytes.to_vec(),
            detached: false,
            untransferable: false,
            immutable: false,
            shared: None,
        },
    );
    Value::Object(ab_id)
}

fn push_bytes(rt: &mut Runtime, id: ObjectRef, bytes: &[u8]) {
    let cur_len = object_len(rt, id);
    for (i, b) in bytes.iter().enumerate() {
        rt.object_set(id, (cur_len + i).to_string(), Value::Number(*b as f64));
    }
    rt.object_set(
        id,
        "length".into(),
        Value::Number((cur_len + bytes.len()) as f64),
    );
}

fn set_bytes_prop(rt: &mut Runtime, id: ObjectRef, prop: &str, bytes: &[u8]) {
    let v = make_buffer(rt, bytes);
    rt.object_set(id, prop.into(), v);
}

fn get_bytes_prop(rt: &mut Runtime, id: ObjectRef, prop: &str) -> Vec<u8> {
    let v = rt.object_get(id, prop);
    extract_bytes(rt, &v)
}

fn crypto_error(msg: impl Into<String>) -> RuntimeError {
    RuntimeError::TypeError(msg.into())
}

fn crypto_callback_error_value(rt: &mut Runtime, error: RuntimeError) -> Value {
    match error {
        RuntimeError::Thrown(value) => value,
        RuntimeError::TypeError(message) => {
            rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message)
                .map(Value::Object)
                .unwrap_or_else(|| {
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
                })
        }
        RuntimeError::RangeError(message) => {
            rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", &message)
                .map(Value::Object)
                .unwrap_or_else(|| {
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
                })
        }
        other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
            "{other:?}"
        )))),
    }
}

fn active_domain(rt: &Runtime) -> Value {
    match crate::process::canonical_process(rt) {
        Value::Object(process) => rt.object_get(process, "domain"),
        _ => Value::Null,
    }
}

fn call_crypto_callback_in_domain(
    rt: &mut Runtime,
    domain: Value,
    callback: Value,
    callback_args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    if let Value::Object(domain) = domain {
        let run = rt.object_get(domain, "run");
        let mut args = vec![callback.clone()];
        args.extend(callback_args);
        match rt.call_function(run, Value::Object(domain), args) {

            Err(error)
                if rusty_js_runtime::host_callback::is_expected_compartment_continuation_denial(
                    rt, &callback, &error,
                ) =>
            {
                Ok(Value::Undefined)
            }
            result => result,
        }
    } else {
        rusty_js_runtime::host_callback::deliver_user_callback(
            rt,
            callback,
            Value::Undefined,
            callback_args,
            None,
        )
    }
}

fn enqueue_crypto_callback(
    rt: &mut Runtime,
    label: &'static str,
    callback: Value,
    outcome: Result<Value, RuntimeError>,
) {
    enqueue_crypto_callback_with_domain(rt, label, active_domain(rt), callback, outcome);
}

fn enqueue_crypto_callback_with_domain(
    rt: &mut Runtime,
    label: &'static str,
    domain: Value,
    callback: Value,
    outcome: Result<Value, RuntimeError>,
) {
    let callback_args = match outcome {
        Ok(value) => vec![Value::Null, value],
        Err(error) => vec![crypto_callback_error_value(rt, error)],
    };
    enqueue_crypto_callback_args(rt, label, domain, callback, callback_args);
}

fn enqueue_crypto_callback_args(
    rt: &mut Runtime,
    label: &'static str,
    domain: Value,
    callback: Value,
    callback_args: Vec<Value>,
) {
    let mut roots = crate::timer::roots_for_callback(&callback, &callback_args);
    if let Value::Object(domain) = domain {
        roots.push(domain);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::CryptoRandomIntCompletionMacrotask,
        label,
        roots,
        move |rt| {
            call_crypto_callback_in_domain(rt, domain, callback, callback_args)?;
            Ok(())
        },
    );
}

const CRYPTO_MAC_JS: &str = include_str!("crypto_mac.js");

fn hmac_any(alg: &str, key: &[u8], data: &[u8]) -> Vec<u8> {
    let block_size: usize = match normalize_digest(alg).as_str() {
        "sha384" | "sha512" | "sha512224" | "sha512256" | "blake2b512" => 128,
        "sha3224" => 144,
        "sha3256" => 136,
        "sha3384" => 104,
        "sha3512" => 72,
        _ => 64,
    };
    let mut key = if key.len() > block_size {
        digest_bytes(alg, key)
    } else {
        key.to_vec()
    };
    key.resize(block_size, 0);
    let mut inner: Vec<u8> = key.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(data);
    let mut outer: Vec<u8> = key.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&digest_bytes(alg, &inner));
    digest_bytes(alg, &outer)
}

fn mac_provider_error(rt: &mut Runtime, code_hex: &str, reason: &str) -> RuntimeError {
    let code = format!("ERR_OSSL_{}", reason.to_ascii_uppercase().replace(' ', "_"));
    openssl_error(
        rt,
        &format!("error:{code_hex}:Provider routines::{reason}"),
        "Provider routines",
        reason,
        &code,
    )
}

fn mac_evp_error(rt: &mut Runtime, code_hex: &str, reason: &str) -> RuntimeError {
    let code = format!(
        "ERR_OSSL_EVP_{}",
        reason.to_ascii_uppercase().replace(' ', "_")
    );
    openssl_error(
        rt,
        &format!("error:{code_hex}:digital envelope routines::{reason}"),
        "digital envelope routines",
        reason,
        &code,
    )
}

fn mac_init_failed(rt: &mut Runtime) -> RuntimeError {
    coded_crypto_error(
        rt,
        "Error",
        "ERR_CRYPTO_OPERATION_FAILED",
        "Failed to initialize MAC",
    )
}

fn cmac_cipher(name: &str) -> Option<(usize, usize, bool)> {
    match name.to_ascii_lowercase().as_str() {
        "aes-128-cbc" => Some((16, 16, false)),
        "aes-192-cbc" => Some((24, 16, false)),
        "aes-256-cbc" => Some((32, 16, false)),
        "des-ede3-cbc" => Some((24, 8, true)),
        _ => None,
    }
}

fn cipher_name_known_other_mode(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["aes-128-", "aes-192-", "aes-256-", "des-ede3", "chacha20"]
        .iter()
        .any(|p| n.starts_with(p))
        || matches!(n.as_str(), "aes128" | "aes192" | "aes256" | "des3")
}

#[allow(clippy::too_many_arguments)]
fn mac_run(
    rt: &mut Runtime,
    alg: &str,
    key: &[u8],
    data: Option<&[u8]>,
    digest: Option<&str>,
    cipher: Option<&str>,
    iv: Option<&[u8]>,
    custom: Option<&[u8]>,
    salt: Option<&[u8]>,
    out_len: Option<usize>,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    let empty: &[u8] = &[];
    let done = |v: Vec<u8>| Ok(Some(v));
    match alg {
        "hmac" => {
            let digest = digest.unwrap_or_default();
            let norm = normalize_digest(digest);
            if norm.starts_with("shake") {
                return Err(mac_init_failed(rt));
            }
            if digest.eq_ignore_ascii_case("dss1") {
                return Err(mac_evp_error(rt, "0308010C", "unsupported"));
            }
            if !digest_supported(digest) || digest.to_ascii_lowercase().starts_with("rsa-") {
                return Err(mac_evp_error(rt, "0308010C", "unsupported"));
            }
            match data {
                None => Ok(None),
                Some(d) => done(hmac_any(digest, key, d)),
            }
        }
        "cmac" => {
            let name = cipher.unwrap_or_default();
            let Some((key_len, block_len, des3)) = cmac_cipher(name) else {
                return Err(if cipher_name_known_other_mode(name) {
                    mac_provider_error(rt, "1C80007D", "invalid mode")
                } else {
                    mac_evp_error(rt, "0308010C", "unsupported")
                });
            };
            if key.len() != key_len {
                return Err(mac_evp_error(rt, "03000082", "invalid key length"));
            }
            let Some(d) = data else { return Ok(None) };
            let key = key.to_vec();
            let encrypt = move |b: &[u8]| -> Vec<u8> {
                if des3 {
                    des_ede3_cbc(&key, &[0u8; 8], b, false, false).unwrap_or_default()
                } else {
                    rusty_web_crypto::aes_encrypt_block_with_key(&key, b.try_into().unwrap())
                        .to_vec()
                }
            };
            rusty_web_crypto::cmac(block_len, &encrypt, d)
                .map(Some)
                .map_err(|e| crypto_error(format!("createMac: {e}")))
        }
        "gmac" => {
            let name = cipher.unwrap_or_default().to_ascii_lowercase();
            let key_len = match name.as_str() {
                "aes-128-gcm" | "id-aes128-gcm" => 16,
                "aes-192-gcm" | "id-aes192-gcm" => 24,
                "aes-256-gcm" | "id-aes256-gcm" => 32,
                other if cipher_name_known_other_mode(other) => {
                    return Err(mac_provider_error(rt, "1C80007D", "invalid mode"))
                }
                _ => return Err(mac_evp_error(rt, "0308010C", "unsupported")),
            };
            if key.len() != key_len {
                return Err(mac_provider_error(rt, "1C800069", "invalid key length"));
            }
            let Some(d) = data else { return Ok(None) };

            rusty_web_crypto::aes_gcm_encrypt(key, iv.unwrap_or(empty), d, &[])
                .map(Some)
                .map_err(|e| crypto_error(format!("createMac: {e}")))
        }
        "poly1305" => {
            let Ok(otk) = <[u8; 32]>::try_from(key) else {
                return Err(mac_provider_error(rt, "1C800069", "invalid key length"));
            };
            match data {
                None => Ok(None),
                Some(d) => done(rusty_web_crypto::poly1305(d, &otk).to_vec()),
            }
        }
        "siphash" => {
            let out = out_len.unwrap_or(16);
            if key.len() != 16 || (out != 8 && out != 16) {
                return Err(mac_init_failed(rt));
            }
            match data {
                None => Ok(None),
                Some(d) => rusty_web_crypto::siphash24(key, d, out)
                    .map(Some)
                    .map_err(|e| crypto_error(format!("createMac: {e}"))),
            }
        }
        "blake2bmac" | "blake2smac" => {
            let wide = alg == "blake2bmac";
            let max = if wide { 64 } else { 32 };
            let half = max / 4;
            if key.is_empty() || key.len() > max {
                return Err(mac_provider_error(rt, "1C800069", "invalid key length"));
            }
            let out = out_len.unwrap_or(max);
            if out == 0 || out > max {
                return Err(mac_provider_error(
                    rt,
                    "1C800071",
                    "not xof or invalid length",
                ));
            }
            if salt.unwrap_or(empty).len() > half {
                return Err(mac_provider_error(rt, "1C800070", "invalid salt length"));
            }
            if custom.unwrap_or(empty).len() > half {
                return Err(mac_provider_error(rt, "1C80006F", "invalid custom length"));
            }
            let Some(d) = data else { return Ok(None) };
            let (salt, custom) = (salt.unwrap_or(empty), custom.unwrap_or(empty));
            if wide {
                rusty_web_crypto::blake2b_mac(key, salt, custom, out, d)
            } else {
                rusty_web_crypto::blake2s_mac(key, salt, custom, out, d)
            }
            .map(Some)
            .map_err(|e| crypto_error(format!("createMac: {e}")))
        }
        "kmac128" | "kmac256" => {
            if key.len() < 4 || key.len() > 512 {
                return Err(mac_provider_error(rt, "1C800069", "invalid key length"));
            }
            if custom.unwrap_or(empty).len() > 512 {
                return Err(mac_provider_error(rt, "1C80006F", "invalid custom length"));
            }
            let Some(d) = data else { return Ok(None) };
            let out = out_len.unwrap_or(if alg == "kmac128" { 32 } else { 64 });
            let mut tag = vec![0u8; out];
            if alg == "kmac128" {
                rusty_web_crypto::kmac128(key, d, custom.unwrap_or(empty), &mut tag, false);
            } else {
                rusty_web_crypto::kmac256(key, d, custom.unwrap_or(empty), &mut tag, false);
            }
            done(tag)
        }
        _ => Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_CRYPTO_INVALID_MAC",
            &format!("Invalid MAC: {alg}"),
        )),
    }
}

fn install_mac(rt: &mut Runtime, crypto: ObjectRef) {
    let native = new_object(rt);

    register_method(rt, native, "run", |rt, args| {
        let s = |v: Option<&Value>| match v {
            Some(Value::String(s)) => Some(s.as_str().to_string()),
            _ => None,
        };
        let b = |rt: &mut Runtime, v: Option<&Value>| match v {
            None | Some(Value::Undefined) | Some(Value::Null) => None,
            Some(v) => Some(extract_bytes(rt, v)),
        };
        let alg = s(args.first()).unwrap_or_default();
        let key = b(rt, args.get(1)).unwrap_or_default();
        let data = b(rt, args.get(2));
        let digest = s(args.get(3));
        let cipher = s(args.get(4));
        let iv = b(rt, args.get(5));
        let custom = b(rt, args.get(6));
        let salt = b(rt, args.get(7));
        let out_len = match args.get(8) {
            Some(Value::Number(n)) => Some(*n as usize),
            _ => None,
        };
        let tag = mac_run(
            rt,
            &alg,
            &key,
            data.as_deref(),
            digest.as_deref(),
            cipher.as_deref(),
            iv.as_deref(),
            custom.as_deref(),
            salt.as_deref(),
            out_len,
        )?;
        Ok(match tag {
            Some(tag) => make_buffer(rt, &tag),
            None => Value::Undefined,
        })
    });
    rt.define_global_property("__cruft_mac_native", Value::Object(native));
    rt.define_global_property("__cruft_mac_crypto", Value::Object(crypto));
    if let Err(e) = rt.run_script(CRYPTO_MAC_JS, "cruft:internal/crypto/mac.js") {
        eprintln!("[cruft] crypto createMac install failed: {e:?}");
    }
}

fn hash_update_data_check(rt: &mut Runtime, data: Option<&Value>) -> Result<(), RuntimeError> {
    let ok = match data {
        Some(Value::String(_)) => true,
        Some(Value::Object(id)) => {
            rt.obj(*id).is_buffer || rt.typed_array_view_bytes(*id).is_some()
        }
        _ => false,
    };
    if ok {
        return Ok(());
    }
    let suffix = random_argument_suffix(rt, data.unwrap_or(&Value::Undefined));
    Err(coded_crypto_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        &format!(
            "The \"data\" argument must be of type string or an instance of Buffer, TypedArray, or DataView.{suffix}"
        ),
    ))
}

fn openssl_error(
    rt: &mut Runtime,
    msg: &str,
    library: &str,
    reason: &str,
    code: &str,
) -> RuntimeError {
    let string_value = |value: &str| {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            value.to_string(),
        )))
    };
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", msg) {
        Some(id) => {
            for (key, value) in [("library", library), ("reason", reason), ("code", code)] {
                if let Err(error) = rt.object_set_via(id, key.to_string(), string_value(value)) {
                    return error;
                }
            }
            let stack = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
            rt.object_set(stack, "0".into(), string_value(msg));
            rt.object_set(stack, "length".into(), Value::Number(1.0));

            rt.object_set(id, "opensslErrorStack".into(), Value::Object(stack));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn sign_digest_supported(algo: &str) -> bool {
    matches!(
        algo.to_ascii_lowercase().replace("rsa-", "").as_str(),
        "sha1" | "dss1" | "sha256" | "sha384" | "sha512" | "sha3-256" | "sha3-384" | "sha3-512"
    )
}

use rusty_web_crypto::{chacha20_poly1305_open, chacha20_poly1305_seal, chacha20_xor};

const DES_IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, 62, 54, 46, 38, 30, 22, 14, 6,
    64, 56, 48, 40, 32, 24, 16, 8, 57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3, 61,
    53, 45, 37, 29, 21, 13, 5, 63, 55, 47, 39, 31, 23, 15, 7,
];
const DES_FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, 38, 6, 46, 14, 54, 22, 62, 30,
    37, 5, 45, 13, 53, 21, 61, 29, 36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27,
    34, 2, 42, 10, 50, 18, 58, 26, 33, 1, 41, 9, 49, 17, 57, 25,
];
const DES_E: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9, 8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17, 16, 17, 18,
    19, 20, 21, 20, 21, 22, 23, 24, 25, 24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];
const DES_P: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19,
    13, 30, 6, 22, 11, 4, 25,
];
const DES_PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60,
    52, 44, 36, 63, 55, 47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29,
    21, 13, 5, 28, 20, 12, 4,
];
const DES_PC2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41, 52,
    31, 37, 47, 55, 30, 40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];
const DES_SHIFTS: [u8; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];
const DES_S: [[u8; 64]; 8] = [
    [
        14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12,
        11, 9, 5, 3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2, 4, 9,
        1, 7, 5, 11, 3, 14, 10, 0, 6, 13,
    ],
    [
        15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, 3, 13, 4, 7, 15, 2, 8, 14, 12, 0, 1,
        10, 6, 9, 11, 5, 0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, 13, 8, 10, 1, 3, 15,
        4, 2, 11, 6, 7, 12, 0, 5, 14, 9,
    ],
    [
        10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8, 13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5,
        14, 12, 11, 15, 1, 13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7, 1, 10, 13, 0, 6,
        9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12,
    ],
    [
        7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15, 13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2,
        12, 1, 10, 14, 9, 10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, 3, 15, 0, 6, 10, 1,
        13, 8, 9, 4, 5, 11, 12, 7, 2, 14,
    ],
    [
        2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, 14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15,
        10, 3, 9, 8, 6, 4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, 11, 8, 12, 7, 1, 14,
        2, 13, 6, 15, 0, 9, 10, 4, 5, 3,
    ],
    [
        12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, 10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13,
        14, 0, 11, 3, 8, 9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6, 4, 3, 2, 12, 9, 5,
        15, 10, 11, 14, 1, 7, 6, 0, 8, 13,
    ],
    [
        4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1, 13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5,
        12, 2, 15, 8, 6, 1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2, 6, 11, 13, 8, 1, 4,
        10, 7, 9, 5, 0, 15, 14, 2, 3, 12,
    ],
    [
        13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, 1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6,
        11, 0, 14, 9, 2, 7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, 2, 1, 14, 7, 4, 10,
        8, 13, 15, 12, 9, 0, 3, 5, 6, 11,
    ],
];

fn des_permute(input: u64, input_bits: u8, table: &[u8]) -> u64 {
    table.iter().fold(0u64, |out, &position| {
        (out << 1) | ((input >> (input_bits - position)) & 1)
    })
}

fn des_subkeys(key: &[u8]) -> [u64; 16] {
    let key = u64::from_be_bytes(key.try_into().expect("DES key is 8 bytes"));
    let pc1 = des_permute(key, 64, &DES_PC1);
    let mut c = (pc1 >> 28) as u32;
    let mut d = pc1 as u32 & 0x0fff_ffff;
    let mut subkeys = [0u64; 16];
    for (round, &shift) in DES_SHIFTS.iter().enumerate() {
        c = ((c << shift) | (c >> (28 - shift))) & 0x0fff_ffff;
        d = ((d << shift) | (d >> (28 - shift))) & 0x0fff_ffff;
        subkeys[round] = des_permute(((c as u64) << 28) | d as u64, 56, &DES_PC2);
    }
    subkeys
}

fn des_f(right: u32, subkey: u64) -> u32 {
    let expanded = des_permute(right as u64, 32, &DES_E) ^ subkey;
    let mut substituted = 0u32;
    for box_index in 0..8 {
        let six = ((expanded >> (42 - box_index * 6)) & 0x3f) as usize;
        let row = ((six & 0x20) >> 4) | (six & 1);
        let col = (six >> 1) & 0x0f;
        substituted = (substituted << 4) | DES_S[box_index][row * 16 + col] as u32;
    }
    des_permute(substituted as u64, 32, &DES_P) as u32
}

fn des_block(block: [u8; 8], subkeys: &[u64; 16], decrypt: bool) -> [u8; 8] {
    let ip = des_permute(u64::from_be_bytes(block), 64, &DES_IP);
    let mut left = (ip >> 32) as u32;
    let mut right = ip as u32;
    for round in 0..16 {
        let key = if decrypt {
            subkeys[15 - round]
        } else {
            subkeys[round]
        };
        let next = left ^ des_f(right, key);
        left = right;
        right = next;
    }
    des_permute(((right as u64) << 32) | left as u64, 64, &DES_FP).to_be_bytes()
}

fn des_ede3_block(block: [u8; 8], key: &[u8], decrypt: bool) -> [u8; 8] {
    let k1 = des_subkeys(&key[0..8]);
    let k2 = des_subkeys(&key[8..16]);
    let k3 = des_subkeys(&key[16..24]);
    if decrypt {
        des_block(
            des_block(des_block(block, &k3, true), &k2, false),
            &k1,
            true,
        )
    } else {
        des_block(
            des_block(des_block(block, &k1, false), &k2, true),
            &k3,
            false,
        )
    }
}

pub(crate) fn des_ede3_cbc_decrypt_padded(
    key: &[u8],
    iv: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, String> {
    des_ede3_cbc(key, iv, ciphertext, true, true)
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn des_ede3_cbc(
    key: &[u8],
    iv: &[u8],
    data: &[u8],
    decrypt: bool,
    auto_pad: bool,
) -> Result<Vec<u8>, String> {
    if data.len() % 8 != 0 && (decrypt || !auto_pad) {
        return Err("wrong final block length".to_string());
    }
    let mut input = data.to_vec();
    if !decrypt && auto_pad {
        let pad = 8 - input.len() % 8;
        input.extend(std::iter::repeat(pad as u8).take(pad));
    }
    let mut chain: [u8; 8] = iv.try_into().map_err(|_| "invalid IV")?;
    let mut output = Vec::with_capacity(input.len());
    for chunk in input.chunks_exact(8) {
        let block: [u8; 8] = chunk.try_into().unwrap();
        if decrypt {
            let plain = des_ede3_block(block, key, true);
            output.extend(plain.iter().zip(chain).map(|(&a, b)| a ^ b));
            chain = block;
        } else {
            let mixed = std::array::from_fn(|i| block[i] ^ chain[i]);
            let encrypted = des_ede3_block(mixed, key, false);
            output.extend_from_slice(&encrypted);
            chain = encrypted;
        }
    }
    if decrypt && auto_pad {
        let pad = output.last().copied().unwrap_or(0) as usize;
        if pad == 0
            || pad > 8
            || pad > output.len()
            || output[output.len() - pad..]
                .iter()
                .any(|&b| b as usize != pad)
        {
            return Err("bad decrypt".to_string());
        }
        output.truncate(output.len() - pad);
    }
    Ok(output)
}

fn cipher_supported(algo: &str) -> bool {
    matches!(
        algo.to_ascii_lowercase().as_str(),
        "aes-128-cbc"
            | "aes-192-cbc"
            | "aes-256-cbc"
            | "aes-128-ctr"
            | "aes-192-ctr"
            | "aes-256-ctr"
            | "aes-128-gcm"
            | "aes-192-gcm"
            | "aes-256-gcm"
            | "aes-128-ecb"
            | "aes-192-ecb"
            | "aes-256-ecb"
            | "aes-128-cfb"
            | "aes-192-cfb"
            | "aes-256-cfb"
            | "aes-128-ofb"
            | "aes-192-ofb"
            | "aes-256-ofb"
            | "aes-128-ocb"
            | "aes-192-ocb"
            | "aes-256-ocb"
            | "aes-128-ccm"
            | "aes-192-ccm"
            | "aes-256-ccm"
            | "chacha20-poly1305"
            | "chacha20"
            | "des-ede3-cbc"
    )
}

fn cipher_key_len(algo: &str) -> usize {
    if algo == "des-ede3-cbc" {
        24
    } else if algo.contains("128") {
        16
    } else if algo.contains("192") {
        24
    } else {
        32
    }
}

fn cipher_iv_len(algo: &str) -> Option<usize> {
    if algo == "des-ede3-cbc" {
        Some(8)
    } else if algo.contains("gcm") || algo.contains("ocb") || algo.contains("ccm") {
        None
    } else if algo.contains("ecb") {
        Some(0)
    } else if algo == "chacha20-poly1305" {
        Some(12)
    } else {

        Some(16)
    }
}

fn hash_finalized_error(rt: &mut Runtime) -> RuntimeError {
    coded_crypto_error(
        rt,
        "Error",
        "ERR_CRYPTO_HASH_FINALIZED",
        "Digest already called",
    )
}

fn hash_is_finalized(rt: &Runtime, id: ObjectRef) -> bool {
    matches!(rt.object_get(id, "__finalized__"), Value::Boolean(true))
}

fn coded_crypto_error(rt: &mut Runtime, kind: &str, code: &str, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, kind, msg) {
        Some(id) => {

            rt.object_set(
                id,
                "message".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    msg.to_string(),
                ))),
            );
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    code.to_string(),
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

const RANDOM_BYTES_MAX_LENGTH: f64 = 2_147_483_647.0;

fn random_argument_suffix(rt: &Runtime, value: &Value) -> String {
    rusty_js_runtime::node_received::received_suffix(rt, Some(value))
}

fn random_byte_count(rt: &mut Runtime, value: Option<&Value>) -> Result<usize, RuntimeError> {
    let value = value.unwrap_or(&Value::Undefined);
    let Value::Number(size) = value else {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"size\" argument must be of type number.{}",
                random_argument_suffix(rt, value)
            ),
        ));
    };
    if !size.is_finite() || *size < 0.0 || *size > RANDOM_BYTES_MAX_LENGTH {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!(
                "The value of \"size\" is out of range. It must be >= 0 && <= {}. Received {}",
                RANDOM_BYTES_MAX_LENGTH as i64,
                crypto_number_display(*size)
            ),
        ));
    }
    Ok(size.floor() as usize)
}

fn random_int_safe_integer(
    rt: &mut Runtime,
    name: &str,
    value: &Value,
) -> Result<f64, RuntimeError> {
    let Value::Number(number) = value else {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"{name}\" argument must be a safe integer.{}",
                random_argument_suffix(rt, value)
            ),
        ));
    };
    if !number.is_finite() || number.fract() != 0.0 || number.abs() > 9_007_199_254_740_991.0 {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"{name}\" argument must be a safe integer.{}",
                random_argument_suffix(rt, value)
            ),
        ));
    }
    Ok(*number)
}

fn random_fill_target(rt: &Runtime, id: ObjectRef) -> Option<(ObjectRef, usize, usize, usize)> {
    if let Some(view) = rt.typed_array_views.get(&id) {
        let byte_length = view
            .fixed_length
            .map(|length| length.saturating_mul(view.bytes_per_element))
            .unwrap_or_else(|| {
                rt.array_buffers
                    .get(&view.buffer)
                    .map(|buffer| buffer.byte_len().saturating_sub(view.byte_offset))
                    .unwrap_or(0)
            });
        let unit = if view.element_kind.as_ref() == "DataView" {
            1
        } else {
            view.bytes_per_element.max(1)
        };
        return Some((view.buffer, view.byte_offset, byte_length / unit, unit));
    }
    rt.array_buffers
        .get(&id)
        .filter(|buffer| !buffer.detached)
        .map(|buffer| (id, 0, buffer.byte_len(), 1))
}

fn random_fill_index(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
    default: usize,
    max: usize,
) -> Result<usize, RuntimeError> {
    let Some(value) = value else {
        return Ok(default);
    };
    let Value::Number(number) = value else {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"{name}\" argument must be of type number.{}",
                random_argument_suffix(rt, value)
            ),
        ));
    };
    if !number.is_finite() || *number < 0.0 || *number > max as f64 || number.fract() != 0.0 {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!(
                "The value of \"{name}\" is out of range. It must be >= 0 && <= {max}. Received {}",
                crypto_number_display(*number)
            ),
        ));
    }
    Ok(*number as usize)
}

fn unsigned_byte_bit_len(bytes: &[u8]) -> usize {
    let leading = bytes.iter().position(|byte| *byte != 0);
    leading.map_or(0, |index| {
        (bytes.len() - index - 1) * 8 + (8 - bytes[index].leading_zeros() as usize)
    })
}

fn unsigned_byte_cmp(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
    let left = left
        .iter()
        .skip_while(|byte| **byte == 0)
        .copied()
        .collect::<Vec<_>>();
    let right = right
        .iter()
        .skip_while(|byte| **byte == 0)
        .copied()
        .collect::<Vec<_>>();
    left.len().cmp(&right.len()).then_with(|| left.cmp(&right))
}

fn webcrypto_dom_exception(rt: &mut Runtime, name: &str, message: &str) -> RuntimeError {
    let dom_exception = rt.global_get("DOMException");
    match rt.construct(
        dom_exception,
        vec![
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message))),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(name))),
        ],
    ) {
        Ok(value) => RuntimeError::Thrown(value),
        Err(_) => RuntimeError::TypeError(message.to_string()),
    }
}

fn validate_cipher_key_iv(
    rt: &mut Runtime,
    algo: &str,
    key: &[u8],
    iv: &[u8],
) -> Result<(), RuntimeError> {
    if key.len() != cipher_key_len(algo) {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_CRYPTO_INVALID_KEYLEN",
            "Invalid key length",
        ));
    }
    let iv_ok = match cipher_iv_len(algo) {
        Some(n) => iv.len() == n,
        None if algo.contains("ocb") => (1..=15).contains(&iv.len()),
        None if algo.contains("ccm") => (7..=13).contains(&iv.len()),
        None => !iv.is_empty(),
    };
    if !iv_ok {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_CRYPTO_INVALID_IV",
            "Invalid initialization vector",
        ));
    }
    Ok(())
}

fn unknown_cipher_error(rt: &mut Runtime) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "Unknown cipher") {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_CRYPTO_UNKNOWN_CIPHER",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError("Unknown cipher".to_string()),
    }
}

fn invalid_digest_error_msg(rt: &mut Runtime, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_CRYPTO_INVALID_DIGEST",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn invalid_digest_error(rt: &mut Runtime, name: &str) -> RuntimeError {
    let msg = format!("Invalid digest: {name}");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_CRYPTO_INVALID_DIGEST",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg),
    }
}

fn fill_random(bytes: &mut [u8]) -> Result<(), RuntimeError> {
    rusty_web_crypto::get_random_values(bytes)
        .map_err(|e| crypto_error(format!("node:crypto random: {e}")))
}

fn get_random_values(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    let id = match args.first() {
        Some(Value::Object(id)) => *id,
        _ => {
            return Err(RuntimeError::TypeError(
                "getRandomValues: argument is not an integer typed array".into(),
            ))
        }
    };
    let Some(view) = rt.typed_array_views.get(&id).cloned() else {
        return Err(RuntimeError::TypeError(
            "getRandomValues: argument is not an integer typed array".into(),
        ));
    };
    let byte_len = view
        .fixed_length
        .map(|length| length.saturating_mul(view.bytes_per_element))
        .unwrap_or_else(|| {
            rt.array_buffers
                .get(&view.buffer)
                .map(|buffer| buffer.byte_len().saturating_sub(view.byte_offset))
                .unwrap_or(0)
        });
    if byte_len > 65_536 {
        return Err(RuntimeError::TypeError(
            "getRandomValues: quota exceeded (65536 bytes)".into(),
        ));
    }
    let mut bytes = vec![0u8; byte_len];
    fill_random(&mut bytes)?;
    let Some(buffer) = rt.array_buffers.get_mut(&view.buffer) else {
        return Err(RuntimeError::TypeError(
            "getRandomValues: detached ArrayBuffer".into(),
        ));
    };
    if buffer.detached || view.byte_offset.saturating_add(byte_len) > buffer.byte_len() {
        return Err(RuntimeError::TypeError(
            "getRandomValues: detached ArrayBuffer".into(),
        ));
    }
    buffer.write_bytes(view.byte_offset, &bytes);
    Ok(Value::Object(id))
}

fn argon2_parameter_number(
    rt: &mut Runtime,
    parameters: ObjectRef,
    name: &str,
    min: u64,
    max: u64,
) -> Result<u32, RuntimeError> {
    let value = rt.object_get(parameters, name);
    let Value::Number(number) = value else {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"parameters.{name}\" property must be of type number."),
        ));
    };
    if !number.is_finite() || number.fract() != 0.0 || number < min as f64 || number > max as f64 {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!("The value of \"parameters.{name}\" is out of range."),
        ));
    }
    Ok(number as u32)
}

fn argon2_parameter_bytes(
    rt: &mut Runtime,
    parameters: ObjectRef,
    name: &str,
    required: bool,
) -> Result<Vec<u8>, RuntimeError> {
    let value = rt.object_get(parameters, name);
    if matches!(value, Value::Undefined) && required {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"parameters.{name}\" property must be of type string or an instance of Buffer, TypedArray, or DataView."),
        ));
    }
    if matches!(value, Value::Undefined) {
        return Ok(Vec::new());
    }
    match value {
        Value::String(_) => Ok(extract_bytes(rt, &value)),
        Value::Object(id) if rt.typed_array_views.contains_key(&id) => {
            Ok(extract_bytes(rt, &value))
        }
        _ => Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"parameters.{name}\" property must be of type string or an instance of Buffer, TypedArray, or DataView."),
        )),
    }
}

fn argon2_result(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    let algorithm = match args.first() {
        Some(Value::String(name)) => match name.as_str() {
            "argon2d" => rusty_web_crypto::Argon2Variant::D,
            "argon2i" => rusty_web_crypto::Argon2Variant::I,
            "argon2id" => rusty_web_crypto::Argon2Variant::Id,
            other => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!("Invalid Argon2 algorithm: {other}"),
                ))
            }
        },
        _ => {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"algorithm\" argument must be of type string.",
            ))
        }
    };
    let Some(Value::Object(parameters)) = args.get(1) else {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"parameters\" argument must be of type object.",
        ));
    };
    let message = argon2_parameter_bytes(rt, *parameters, "message", true)?;
    let nonce = argon2_parameter_bytes(rt, *parameters, "nonce", true)?;
    if nonce.len() < 8 {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            "The value of \"parameters.nonce.byteLength\" is out of range.",
        ));
    }
    let parallelism = argon2_parameter_number(rt, *parameters, "parallelism", 1, (1 << 24) - 1)?;
    let tag_length = argon2_parameter_number(rt, *parameters, "tagLength", 4, u32::MAX as u64)?;
    let memory = argon2_parameter_number(rt, *parameters, "memory", 8, u32::MAX as u64)?;
    if memory < 8 * parallelism {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            "The value of \"parameters.memory\" is out of range.",
        ));
    }
    let passes = argon2_parameter_number(rt, *parameters, "passes", 1, u32::MAX as u64)?;
    let secret = argon2_parameter_bytes(rt, *parameters, "secret", false)?;
    let associated_data = argon2_parameter_bytes(rt, *parameters, "associatedData", false)?;
    let result = rusty_web_crypto::argon2_hash(
        &message,
        &nonce,
        &secret,
        &associated_data,
        algorithm,
        &rusty_web_crypto::Argon2idParams {
            t_cost: passes,
            m_kib: memory,
            parallelism,
            tau: tag_length,
        },
    )
    .map_err(|error| crypto_error(format!("argon2: {error}")))?;
    Ok(make_buffer(rt, &result))
}

pub(crate) fn argon2_internal_job_result(
    rt: &mut Runtime,
    password: Value,
    salt: Value,
    lanes: Value,
    key_length: Value,
    memory_cost: Value,
    iterations: Value,
    secret: Value,
    associated_data: Value,
    algorithm_type: Value,
) -> Result<Value, RuntimeError> {

    let native_parameter_error = |rt: &mut Runtime, reason: &str, code: &str| {
        openssl_error(
            rt,
            &format!("Argon2 derivation failed: {reason}"),
            "Provider routines",
            reason,
            code,
        )
    };
    if matches!(lanes, Value::Number(number) if number == 0.0) {
        return Err(native_parameter_error(
            rt,
            "invalid thread pool size",
            "ERR_OSSL_INVALID_THREAD_POOL_SIZE",
        ));
    }
    if matches!(memory_cost, Value::Number(number) if number == 0.0) {
        return Err(native_parameter_error(
            rt,
            "invalid memory size",
            "ERR_OSSL_INVALID_MEMORY_SIZE",
        ));
    }
    if matches!(iterations, Value::Number(number) if number == 0.0) {
        return Err(native_parameter_error(
            rt,
            "invalid iteration count",
            "ERR_OSSL_INVALID_ITERATION_COUNT",
        ));
    }
    let algorithm = match algorithm_type {
        Value::Number(0.0) => "argon2d",
        Value::Number(1.0) => "argon2i",
        Value::Number(2.0) => "argon2id",
        _ => {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_INVALID_ARGON2_PARAMETERS",
                "Argon2 derivation failed",
            ));
        }
    };
    let parameters = new_object(rt);
    rt.object_set(parameters, "message".into(), password);
    rt.object_set(parameters, "nonce".into(), salt);
    rt.object_set(parameters, "parallelism".into(), lanes);
    rt.object_set(parameters, "tagLength".into(), key_length);
    rt.object_set(parameters, "memory".into(), memory_cost);
    rt.object_set(parameters, "passes".into(), iterations);
    rt.object_set(parameters, "secret".into(), secret);
    rt.object_set(parameters, "associatedData".into(), associated_data);
    let arguments = [
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(algorithm))),
        Value::Object(parameters),
    ];
    argon2_result(rt, &arguments).map_err(|_| {
        coded_crypto_error(
            rt,
            "Error",
            "ERR_CRYPTO_INVALID_ARGON2_PARAMETERS",
            "Argon2 derivation failed",
        )
    })
}

fn digest_fn_and_len(
    digest: &str,
) -> Result<(fn(&[u8]) -> Vec<u8>, usize, &'static str), RuntimeError> {
    match normalize_digest(digest).as_str() {
        "sha1" => Ok((|d| rusty_web_crypto::digest_sha1(d).to_vec(), 20, "SHA-1")),
        "sha256" => Ok((
            |d| rusty_web_crypto::digest_sha256(d).to_vec(),
            32,
            "SHA-256",
        )),
        "sha384" => Ok((
            |d| rusty_web_crypto::digest_sha384(d).to_vec(),
            48,
            "SHA-384",
        )),
        "sha512" => Ok((
            |d| rusty_web_crypto::digest_sha512(d).to_vec(),
            64,
            "SHA-512",
        )),
        "sha3256" => Ok((|d| rusty_web_crypto::sha3_256(d).to_vec(), 32, "SHA3-256")),
        "sha3384" => Ok((|d| rusty_web_crypto::sha3_384(d).to_vec(), 48, "SHA3-384")),
        "sha3512" => Ok((|d| rusty_web_crypto::sha3_512(d).to_vec(), 64, "SHA3-512")),
        _ => Err(crypto_error("node:crypto: unsupported digest")),
    }
}

fn pbkdf2(
    password: &[u8],
    salt: &[u8],
    iterations: usize,
    key_len: usize,
    digest: &str,
) -> Result<Vec<u8>, RuntimeError> {
    let iterations = u32::try_from(iterations)
        .map_err(|_| crypto_error("node:crypto pbkdf2Sync: iterations exceed u32"))?;
    match normalize_digest(digest).as_str() {
        "sha1" => Ok(rusty_web_crypto::pbkdf2_hmac_sha1(
            password, salt, iterations, key_len,
        )),
        "sha256" => Ok(rusty_web_crypto::pbkdf2_hmac_sha256(
            password, salt, iterations, key_len,
        )),
        "sha384" => Ok(rusty_web_crypto::pbkdf2_hmac_sha384(
            password, salt, iterations, key_len,
        )),
        "sha512" => Ok(rusty_web_crypto::pbkdf2_hmac_sha512(
            password, salt, iterations, key_len,
        )),
        _ => Err(crypto_error("node:crypto pbkdf2Sync: unsupported digest")),
    }
}

fn cipher_encode_output(rt: &mut Runtime, bytes: &[u8], enc_arg: Option<&Value>) -> Value {
    let enc = match enc_arg {
        Some(Value::String(s)) => s.as_str().to_ascii_lowercase(),
        _ => String::new(),
    };
    let s = |txt: String| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(txt)));
    match enc.as_str() {
        "hex" => s(hex_encode(bytes)),
        "base64" => s(base64_encode(bytes)),
        "base64url" => s(base64url_encode(bytes)),
        "latin1" | "binary" => s(bytes.iter().map(|&b| b as char).collect::<String>()),
        "utf8" | "utf-8" | "ucs2" | "utf16le" => s(String::from_utf8_lossy(bytes).into_owned()),
        _ => make_buffer(rt, bytes),
    }
}

fn cipher_output_encoding(
    rt: &mut Runtime,
    enc_arg: Option<&Value>,
) -> Result<Option<String>, RuntimeError> {
    let Some(Value::String(encoding)) = enc_arg else {
        return Ok(None);
    };
    let normalized = encoding.as_str().to_ascii_lowercase();

    if normalized.is_empty() || normalized == "buffer" {
        return Ok(None);
    }
    let canonical = match normalized.as_str() {
        "hex" | "base64" | "base64url" | "latin1" | "binary" | "ascii" => normalized,
        "utf8" | "utf-8" => "utf8".to_string(),
        "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => "utf16le".to_string(),
        _ => {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_UNKNOWN_ENCODING",
                &format!("Unknown encoding: {}", encoding.as_str()),
            ))
        }
    };
    Ok(Some(canonical))
}

fn cipher_latch_output_encoding(
    rt: &mut Runtime,
    cipher: ObjectRef,
    enc_arg: Option<&Value>,
) -> Result<(), RuntimeError> {
    let Some(encoding) = cipher_output_encoding(rt, enc_arg)? else {
        return Ok(());
    };
    if let Value::String(previous) = rt.object_get(cipher, "__output_encoding__") {
        if previous.as_str() != encoding {
            return Err(crypto_error("Cannot change encoding"));
        }
        return Ok(());
    }
    rt.object_set(
        cipher,
        "__output_encoding__".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(encoding))),
    );
    Ok(())
}

fn hex_str_to_bytes(s: &str) -> Vec<u8> {
    let h = s.as_bytes();
    let mut out = Vec::with_capacity(h.len() / 2);
    let mut i = 0;
    while i + 1 < h.len() {
        if let (Some(hi), Some(lo)) = ((h[i] as char).to_digit(16), (h[i + 1] as char).to_digit(16))
        {
            out.push(((hi << 4) | lo) as u8);
        }
        i += 2;
    }
    out
}

fn base64_str_to_bytes(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let (mut bits, mut nbits, mut out) = (0u32, 0u32, Vec::new());
    for &c in s.as_bytes() {
        if let Some(v) = val(c) {
            bits = (bits << 6) | v as u32;
            nbits += 6;
            if nbits >= 8 {
                nbits -= 8;
                out.push((bits >> nbits) as u8);
            }
        }
    }
    out
}

fn apply_gcm_auth_tag_length(
    rt: &mut Runtime,
    cipher: &Value,
    algo: &str,
    opts: Option<&Value>,
) -> Result<(), RuntimeError> {
    let Value::Object(cid) = cipher else {
        return Ok(());
    };
    let is_gcm = algo.contains("gcm");

    let is_chacha20_poly1305 = algo == "chacha20-poly1305" || algo.contains("-ocb");
    let is_ccm = algo.contains("-ccm");

    let tag_length_required = is_ccm || algo.contains("-ocb");
    let ccm_tag_required = |rt: &mut Runtime| {
        coded_crypto_error(
            rt,
            "TypeError",
            "ERR_CRYPTO_INVALID_AUTH_TAG",
            &format!("authTagLength required for {algo}"),
        )
    };
    let option_object = match opts {
        Some(Value::Object(o)) => *o,
        _ if tag_length_required => return Err(ccm_tag_required(rt)),
        _ => return Ok(()),
    };
    let option_value = Value::Object(option_object);
    let option_key = |name| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(name)));
    let auth_tag_length = rt.get_via(&option_value, &option_key("authTagLength"))?;
    let len = match auth_tag_length {
        Value::Undefined | Value::Null => None,
        Value::Number(n) if n.is_finite() && n >= 0.0 && n.fract() == 0.0 => Some(n as usize),
        _ => {

            let received =
                rusty_js_runtime::node_received::arg_value_received(rt, &auth_tag_length);
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                &format!("The property 'options.authTagLength' is invalid. Received {received}"),
            ));
        }
    };
    let cts_mode = rt.get_via(&option_value, &option_key("ctsMode"))?;
    match &cts_mode {
        Value::Undefined | Value::Null | Value::String(_) => {}
        _ => {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options.ctsMode\" property must be of type string.",
            ))
        }
    }
    let xts_standard = rt.get_via(&option_value, &option_key("xtsStandard"))?;
    match &xts_standard {
        Value::Undefined | Value::Null | Value::String(_) => {}
        _ => {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options.xtsStandard\" property must be of type string.",
            ))
        }
    }
    if let Value::String(mode) = cts_mode {
        if !matches!(mode.as_str(), "CS1" | "CS2" | "CS3") {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "Invalid ctsMode",
            ));
        }
        return Err(coded_crypto_error(
            rt,
            "Error",
            "ERR_CRYPTO_UNSUPPORTED_OPERATION",
            &format!("ctsMode is not supported for {algo}"),
        ));
    }
    if let Value::String(standard) = xts_standard {
        if standard.as_str() != "GB" {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "Invalid xtsStandard",
            ));
        }
        return Err(coded_crypto_error(
            rt,
            "Error",
            "ERR_CRYPTO_UNSUPPORTED_OPERATION",
            &format!("xtsStandard is not supported for {algo}"),
        ));
    }
    let Some(len) = len else {
        if tag_length_required {
            return Err(ccm_tag_required(rt));
        }
        return Ok(());
    };
    if !is_gcm && !is_chacha20_poly1305 && !is_ccm {
        return Ok(());
    }

    if len == 0 && algo.contains("-ocb") {
        rt.object_set(*cid, "__ocb_zero_tag__".into(), Value::Boolean(true));
        return Ok(());
    }
    let valid = if is_ccm {
        (4..=16).contains(&len) && len % 2 == 0
    } else if is_gcm {
        matches!(len, 4 | 8 | 12 | 13 | 14 | 15 | 16)
    } else {
        (1..=16).contains(&len)
    };
    if !valid {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_CRYPTO_INVALID_AUTH_TAG",
            &format!("Invalid authentication tag length: {len}"),
        ));
    }
    rt.object_set(*cid, "__authtaglen__".into(), Value::Number(len as f64));
    Ok(())
}

fn ccm_max_message_len(rt: &mut Runtime, this: ObjectRef) -> u64 {
    let nonce_len = get_bytes_prop(rt, this, "__iv__").len();
    let l = 15usize.saturating_sub(nonce_len).clamp(2, 8);
    if l >= 8 {
        u64::MAX
    } else {
        (1u64 << (8 * l)) - 1
    }
}

fn ccm_state_error(rt: &mut Runtime, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", msg) {
        Some(eid) => RuntimeError::Thrown(Value::Object(eid)),
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn cipher_decode_input(rt: &mut Runtime, data: Option<&Value>, enc: Option<&Value>) -> Vec<u8> {
    if let (Some(Value::String(sv)), Some(Value::String(ienc))) = (data, enc) {
        match ienc.as_str().to_ascii_lowercase().as_str() {
            "hex" => return hex_str_to_bytes(sv.as_str()),
            "base64" | "base64url" => return base64_str_to_bytes(sv.as_str()),
            "latin1" | "binary" => return sv.as_str().chars().map(|c| c as u8).collect(),
            "ascii" => {
                return sv
                    .as_str()
                    .chars()
                    .map(|c| (c as u32 & 0x7f) as u8)
                    .collect()
            }
            "utf16le" | "ucs2" | "utf-16le" | "ucs-2" => {
                return sv
                    .as_str()
                    .encode_utf16()
                    .flat_map(|u| [(u & 0xff) as u8, (u >> 8) as u8])
                    .collect()
            }
            "utf8" | "utf-8" | "" => return sv.as_bytes().to_vec(),
            _ => {}
        }
    }
    extract_bytes(rt, data.unwrap_or(&Value::Undefined))
}

fn build_cipher(rt: &mut Runtime, algo: &str, key: &[u8], iv: &[u8], decrypt: bool) -> Value {
    let id = new_object(rt);
    rt.object_set(
        id,
        "__cruft_crypto_kind".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            if decrypt { "decipher" } else { "cipher" },
        ))),
    );
    rt.object_set(
        id,
        "__algo__".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            algo.to_string(),
        ))),
    );
    rt.object_set(id, "__decrypt__".into(), Value::Boolean(decrypt));
    set_bytes_prop(rt, id, "__key__", key);
    set_bytes_prop(rt, id, "__iv__", iv);

    {
        let acc = new_object(rt);
        rt.object_set(acc, "length".into(), Value::Number(0.0));
        rt.object_set(id, "__buf__".into(), Value::Object(acc));
    }
    set_bytes_prop(rt, id, "__aad__", &[]);
    set_bytes_prop(rt, id, "__tag__", &[]);
    rt.object_set(id, "readableLength".into(), Value::Number(0.0));
    register_method(rt, id, "update", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        cipher_latch_output_encoding(rt, this, args.get(2))?;
        if matches!(
            rt.object_get(this, "__ocb_zero_tag__"),
            Value::Boolean(true)
        ) {
            return Err(ccm_state_error(
                rt,
                "Trying to add data in unsupported state",
            ));
        }
        let data = cipher_decode_input(rt, args.first(), args.get(1));
        if matches!(rt.object_get(this, "__algo__"), Value::String(a) if a.as_str().to_ascii_lowercase().contains("-ccm"))
        {

            if matches!(rt.object_get(this, "__ccm_updated__"), Value::Boolean(true)) {
                return Err(ccm_state_error(
                    rt,
                    "Trying to add data in unsupported state",
                ));
            }
            if data.len() as u64 > ccm_max_message_len(rt, this) {
                return Err(ccm_state_error(rt, "Invalid message length"));
            }
            rt.object_set(this, "__ccm_updated__".into(), Value::Boolean(true));
        }
        let buf = match rt.object_get(this, "__buf__") {
            Value::Object(id) => id,
            _ => return Err(crypto_error("node:crypto cipher: missing state")),
        };
        push_bytes(rt, buf, &data);
        let algo = match rt.object_get(this, "__algo__") {
            Value::String(algo) => algo.as_str().to_ascii_lowercase(),
            _ => String::new(),
        };
        if algo.contains("gcm")
            && matches!(rt.object_get(this, "__decrypt__"), Value::Boolean(true))
        {
            let ciphertext = get_bytes_prop(rt, this, "__buf__");
            let key = get_bytes_prop(rt, this, "__key__");
            let iv = get_bytes_prop(rt, this, "__iv__");
            let plaintext = rusty_web_crypto::aes_gcm_decrypt_unchecked(&key, &iv, &ciphertext)
                .map_err(|error| crypto_error(format!("node:crypto cipher: {error}")))?;
            let emitted = match rt.object_get(this, "__gcm_emitted_plaintext_len__") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                _ => 0,
            };
            let fresh = plaintext.get(emitted..).unwrap_or_default();
            rt.object_set(
                this,
                "__gcm_emitted_plaintext_len__".into(),
                Value::Number(plaintext.len() as f64),
            );
            return Ok(cipher_encode_output(rt, fresh, args.get(2)));
        }
        if algo == "chacha20-poly1305"
            && matches!(rt.object_get(this, "__decrypt__"), Value::Boolean(true))
        {
            let ciphertext = get_bytes_prop(rt, this, "__buf__");
            let key: [u8; 32] = get_bytes_prop(rt, this, "__key__")
                .as_slice()
                .try_into()
                .map_err(|_| crypto_error("chacha20-poly1305: key must be 32 bytes"))?;
            let nonce: [u8; 12] = get_bytes_prop(rt, this, "__iv__")
                .as_slice()
                .try_into()
                .map_err(|_| crypto_error("chacha20-poly1305: nonce must be 12 bytes"))?;
            let plaintext = chacha20_xor(&key, &nonce, 1, &ciphertext);
            let emitted = match rt.object_get(this, "__aead_emitted_plaintext_len__") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                _ => 0,
            };
            let fresh = plaintext.get(emitted..).unwrap_or_default();
            rt.object_set(
                this,
                "__aead_emitted_plaintext_len__".into(),
                Value::Number(plaintext.len() as f64),
            );
            return Ok(cipher_encode_output(rt, fresh, args.get(2)));
        }
        Ok(cipher_encode_output(rt, &[], args.get(2)))
    });
    register_method(rt, id, "setAAD", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let algo = match rt.object_get(this, "__algo__") {
            Value::String(algo) => algo.as_str().to_ascii_lowercase(),
            _ => String::new(),
        };
        let supports_aad = algo.contains("-gcm")
            || algo.contains("-ccm")
            || algo.contains("-ocb")
            || algo == "chacha20-poly1305";
        if !supports_aad {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_INVALID_STATE",
                "Invalid state for operation setAAD",
            ));
        }
        let aad = extract_bytes(rt, args.first().unwrap_or(&Value::Undefined));
        if algo.contains("-ccm") {

            let plaintext_length = match args.get(1) {
                Some(Value::Object(o)) => rt.object_get(*o, "plaintextLength"),
                _ => Value::Undefined,
            };
            match plaintext_length {
                Value::Undefined => {
                    if !aad.is_empty() {
                        return Err(ccm_state_error(
                            rt,
                            "options.plaintextLength required for CCM mode with AAD",
                        ));
                    }
                }
                Value::Number(n) if n.is_finite() && n >= 0.0 && n.fract() == 0.0 => {
                    if n as u64 > ccm_max_message_len(rt, this) {
                        return Err(ccm_state_error(rt, "Invalid message length"));
                    }
                }
                other => {
                    let shown = match &other {
                        Value::Number(n) if n.is_nan() => "NaN".to_string(),
                        Value::Number(n) => {
                            let s = rusty_js_runtime::abstract_ops::to_string(&Value::Number(*n));
                            s.as_str().to_string()
                        }
                        Value::Boolean(b) => b.to_string(),
                        Value::String(s) => format!("'{}'", s.as_str()),
                        Value::Null => "null".to_string(),
                        _ => "[object]".to_string(),
                    };
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.plaintextLength' is invalid. Received {shown}"
                        ),
                    ));
                }
            }
        }
        set_bytes_prop(rt, this, "__aad__", &aad);
        Ok(Value::Object(this))
    });

    register_method(rt, id, "setAutoPadding", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let auto = !matches!(args.first(), Some(Value::Boolean(false)));
        rt.object_set(this, "__autopad__".into(), Value::Boolean(auto));
        Ok(Value::Object(this))
    });
    register_method(rt, id, "setAuthTag", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if matches!(
            rt.object_get(this, "__auth_tag_set__"),
            Value::Boolean(true)
        ) {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_INVALID_STATE",
                "Invalid state for operation setAuthTag",
            ));
        }
        let tag = extract_bytes(rt, args.first().unwrap_or(&Value::Undefined));

        let expected = match rt.object_get(this, "__authtaglen__") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
            _ => 16,
        };
        if tag.len() != expected {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_CRYPTO_INVALID_AUTH_TAG",
                &format!("Invalid authentication tag length: {}", tag.len()),
            ));
        }
        set_bytes_prop(rt, this, "__tag__", &tag);
        rt.object_set(this, "__auth_tag_set__".into(), Value::Boolean(true));
        Ok(Value::Object(this))
    });
    register_method(rt, id, "getAuthTag", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        if !matches!(
            rt.object_get(this, "__gcm_tag_ready__"),
            Value::Boolean(true)
        ) {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_INVALID_STATE",
                "Invalid state for operation getAuthTag",
            ));
        }
        let mut tag = get_bytes_prop(rt, this, "__tag__");

        if let Value::Number(n) = rt.object_get(this, "__authtaglen__") {
            let len = n as usize;
            if len < tag.len() {
                tag.truncate(len);
            }
        }
        Ok(make_buffer(rt, &tag))
    });
    register_method(rt, id, "final", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        if matches!(
            rt.object_get(this, "__ocb_zero_tag__"),
            Value::Boolean(true)
        ) {
            return Err(ccm_state_error(
                rt,
                "Unsupported state or unable to authenticate data",
            ));
        }
        let out_enc = args.first().cloned();
        let algo = match rt.object_get(this, "__algo__") {
            Value::String(s) => s.as_str().to_ascii_lowercase(),
            _ => String::new(),
        };
        let decrypt = matches!(rt.object_get(this, "__decrypt__"), Value::Boolean(true));
        let key = get_bytes_prop(rt, this, "__key__");
        let iv = get_bytes_prop(rt, this, "__iv__");
        let aad = get_bytes_prop(rt, this, "__aad__");
        let mut data = get_bytes_prop(rt, this, "__buf__");
        let out = if algo.contains("gcm") {
            if decrypt {

                let tag = get_bytes_prop(rt, this, "__tag__");
                match rusty_web_crypto::aes_gcm_decrypt_split(&key, &iv, &aad, &data, &tag) {
                    Ok(pt) => {
                        let emitted = match rt.object_get(this, "__gcm_emitted_plaintext_len__") {
                            Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                            _ => 0,
                        };
                        Ok(pt.get(emitted..).unwrap_or_default().to_vec())
                    }
                    Err(_) => {

                        let msg = "Unsupported state or unable to authenticate data";
                        return Err(
                            match rusty_js_runtime::intrinsics::make_error_instance(
                                rt, "Error", msg,
                            ) {
                                Some(eid) => RuntimeError::Thrown(Value::Object(eid)),
                                None => RuntimeError::TypeError(msg.to_string()),
                            },
                        );
                    }
                }
            } else {
                let mut combined = rusty_web_crypto::aes_gcm_encrypt(&key, &iv, &aad, &data)
                    .map_err(|e| crypto_error(format!("node:crypto cipher: {e}")))?;
                let tag = combined.split_off(combined.len().saturating_sub(16));
                set_bytes_prop(rt, this, "__tag__", &tag);
                rt.object_set(this, "__gcm_tag_ready__".into(), Value::Boolean(true));
                Ok(combined)
            }
        } else if algo.contains("-ccm") {

            if decrypt
                && (!matches!(rt.object_get(this, "__ccm_updated__"), Value::Boolean(true))
                    || !matches!(
                        rt.object_get(this, "__auth_tag_set__"),
                        Value::Boolean(true)
                    ))
            {
                return Err(ccm_state_error(
                    rt,
                    "Unsupported state or unable to authenticate data",
                ));
            }
            let tag_len = match rt.object_get(this, "__authtaglen__") {
                Value::Number(n) if n.is_finite() && n >= 4.0 => n as usize,
                _ => 16,
            };
            if decrypt {
                let tag = get_bytes_prop(rt, this, "__tag__");
                match rusty_web_crypto::aes_ccm_decrypt(&key, &iv, &aad, &data, &tag) {
                    Some(pt) => Ok(pt),
                    None => {
                        let msg = "Unsupported state or unable to authenticate data";
                        return Err(
                            match rusty_js_runtime::intrinsics::make_error_instance(
                                rt, "Error", msg,
                            ) {
                                Some(eid) => RuntimeError::Thrown(Value::Object(eid)),
                                None => RuntimeError::TypeError(msg.to_string()),
                            },
                        );
                    }
                }
            } else {
                let (ct, tag) = rusty_web_crypto::aes_ccm_encrypt(&key, &iv, &aad, &data, tag_len)
                    .map_err(|e| crypto_error(format!("node:crypto cipher: {e}")))?;
                set_bytes_prop(rt, this, "__tag__", &tag);
                rt.object_set(this, "__gcm_tag_ready__".into(), Value::Boolean(true));
                Ok(ct)
            }
        } else if algo.contains("-ocb") {

            let tag_len = match rt.object_get(this, "__authtaglen__") {
                Value::Number(n) if n.is_finite() && n >= 1.0 => n as usize,
                _ => 16,
            };
            if decrypt {
                let tag = get_bytes_prop(rt, this, "__tag__");
                match rusty_web_crypto::aes_ocb_decrypt(&key, &iv, &aad, &data, &tag) {
                    Some(pt) => Ok(pt),
                    None => {
                        let msg = "Unsupported state or unable to authenticate data";
                        return Err(
                            match rusty_js_runtime::intrinsics::make_error_instance(
                                rt, "Error", msg,
                            ) {
                                Some(eid) => RuntimeError::Thrown(Value::Object(eid)),
                                None => RuntimeError::TypeError(msg.to_string()),
                            },
                        );
                    }
                }
            } else {
                let (ct, tag) = rusty_web_crypto::aes_ocb_encrypt(&key, &iv, &aad, &data, tag_len)
                    .map_err(|e| crypto_error(format!("node:crypto cipher: {e}")))?;
                set_bytes_prop(rt, this, "__tag__", &tag);
                rt.object_set(this, "__gcm_tag_ready__".into(), Value::Boolean(true));
                Ok(ct)
            }
        } else if algo == "chacha20-poly1305" {

            let k: [u8; 32] = match key.as_slice().try_into() {
                Ok(a) => a,
                Err(_) => return Err(crypto_error("chacha20-poly1305: key must be 32 bytes")),
            };
            let n: [u8; 12] = match iv.as_slice().try_into() {
                Ok(a) => a,
                Err(_) => return Err(crypto_error("chacha20-poly1305: nonce must be 12 bytes")),
            };
            if decrypt {
                let tag = get_bytes_prop(rt, this, "__tag__");
                match chacha20_poly1305_open(&k, &n, &aad, &data, &tag) {
                    Some(pt) => {
                        let emitted = match rt.object_get(this, "__aead_emitted_plaintext_len__") {
                            Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                            _ => 0,
                        };
                        Ok(pt.get(emitted..).unwrap_or_default().to_vec())
                    }
                    None => {

                        let msg = "Unsupported state or unable to authenticate data";
                        return Err(
                            match rusty_js_runtime::intrinsics::make_error_instance(
                                rt, "Error", msg,
                            ) {
                                Some(eid) => RuntimeError::Thrown(Value::Object(eid)),
                                None => RuntimeError::TypeError(msg.to_string()),
                            },
                        );
                    }
                }
            } else {
                let (ct, tag) = chacha20_poly1305_seal(&k, &n, &aad, &data);
                set_bytes_prop(rt, this, "__tag__", &tag);
                rt.object_set(this, "__gcm_tag_ready__".into(), Value::Boolean(true));
                Ok(ct)
            }
        } else if algo == "chacha20" {

            let k: [u8; 32] = match key.as_slice().try_into() {
                Ok(a) => a,
                Err(_) => return Err(crypto_error("chacha20: key must be 32 bytes")),
            };
            if iv.len() != 16 {
                return Err(crypto_error("chacha20: iv must be 16 bytes"));
            }
            let counter = u32::from_le_bytes([iv[0], iv[1], iv[2], iv[3]]);
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&iv[4..16]);
            Ok(chacha20_xor(&k, &nonce, counter, &data))
        } else if algo == "des-ede3-cbc" {

            let auto_pad = !matches!(rt.object_get(this, "__autopad__"), Value::Boolean(false));
            des_ede3_cbc(&key, &iv, &data, decrypt, auto_pad)
        } else if algo.contains("ecb") {

            let auto_pad = !matches!(rt.object_get(this, "__autopad__"), Value::Boolean(false));
            if decrypt {
                if data.is_empty() || data.len() % 16 != 0 {
                    return Err(openssl_error(
                        rt,
                        "error:1C80006B:Provider routines::wrong final block length",
                        "Provider routines",
                        "wrong final block length",
                        "ERR_OSSL_WRONG_FINAL_BLOCK_LENGTH",
                    ));
                }
                let mut out = Vec::with_capacity(data.len());
                for blk in data.chunks_exact(16) {
                    let b: [u8; 16] = blk.try_into().unwrap();
                    out.extend_from_slice(&rusty_web_crypto::aes_decrypt_block_with_key(&key, &b));
                }
                if auto_pad {

                    let bad = out.is_empty() || {
                        let p = out[out.len() - 1] as usize;
                        p == 0
                            || p > 16
                            || p > out.len()
                            || out[out.len() - p..].iter().any(|&b| b as usize != p)
                    };
                    if bad {
                        return Err(openssl_error(
                            rt,
                            "error:1C800064:Provider routines::bad decrypt",
                            "Provider routines",
                            "bad decrypt",
                            "ERR_OSSL_BAD_DECRYPT",
                        ));
                    }
                    let p = out[out.len() - 1] as usize;
                    out.truncate(out.len() - p);
                }
                Ok(out)
            } else {
                let mut buf = data.clone();
                if auto_pad {
                    let pad = 16 - (buf.len() % 16);
                    buf.extend(std::iter::repeat(pad as u8).take(pad));
                } else if buf.len() % 16 != 0 {
                    return Err(openssl_error(
                        rt,
                        "error:1C80006B:Provider routines::wrong final block length",
                        "Provider routines",
                        "wrong final block length",
                        "ERR_OSSL_WRONG_FINAL_BLOCK_LENGTH",
                    ));
                }
                let mut out = Vec::with_capacity(buf.len());
                for blk in buf.chunks_exact(16) {
                    let b: [u8; 16] = blk.try_into().unwrap();
                    out.extend_from_slice(&rusty_web_crypto::aes_encrypt_block_with_key(&key, &b));
                }
                Ok(out)
            }
        } else if algo.contains("cfb") {

            let mut fb = [0u8; 16];
            if iv.len() != 16 {
                return Err(crypto_error("aes-cfb: iv must be 16 bytes"));
            }
            fb.copy_from_slice(&iv);
            let mut out = Vec::with_capacity(data.len());
            for chunk in data.chunks(16) {
                let ks = rusty_web_crypto::aes_encrypt_block_with_key(&key, &fb);
                let mut cblk = [0u8; 16];
                for (i, &b) in chunk.iter().enumerate() {
                    let x = b ^ ks[i];
                    out.push(x);

                    cblk[i] = if decrypt { b } else { x };
                }
                if chunk.len() == 16 {
                    fb = cblk;
                }
            }
            Ok(out)
        } else if algo.contains("ofb") {

            if iv.len() != 16 {
                return Err(crypto_error("aes-ofb: iv must be 16 bytes"));
            }
            let mut fb = [0u8; 16];
            fb.copy_from_slice(&iv);
            let mut out = Vec::with_capacity(data.len());
            for chunk in data.chunks(16) {
                fb = rusty_web_crypto::aes_encrypt_block_with_key(&key, &fb);
                for (i, &b) in chunk.iter().enumerate() {
                    out.push(b ^ fb[i]);
                }
            }
            Ok(out)
        } else if algo.contains("ctr") {
            rusty_web_crypto::aes_ctr_xor_with_key(&key, &iv, 64, &data)
        } else if algo.contains("cbc") {
            if decrypt {

                let auto_pad = !matches!(rt.object_get(this, "__autopad__"), Value::Boolean(false));
                if !auto_pad {
                    rusty_web_crypto::aes_cbc_decrypt_no_pad(&key, &iv, &data)
                } else {

                    match rusty_web_crypto::aes_cbc_decrypt(&key, &iv, &data) {
                        Ok(v) => Ok(v),
                        Err(_) => {
                            return Err(openssl_error(
                                rt,
                                "error:1C800064:Provider routines::bad decrypt",
                                "Provider routines",
                                "bad decrypt",
                                "ERR_OSSL_BAD_DECRYPT",
                            ))
                        }
                    }
                }
            } else {

                let auto_pad = !matches!(rt.object_get(this, "__autopad__"), Value::Boolean(false));
                if !auto_pad {
                    if data.len() % 16 != 0 {
                        return Err(openssl_error(
                            rt,
                            "error:1C80006B:Provider routines::wrong final block length",
                            "Provider routines",
                            "wrong final block length",
                            "ERR_OSSL_WRONG_FINAL_BLOCK_LENGTH",
                        ));
                    }
                    rusty_web_crypto::aes_cbc_encrypt_no_pad(&key, &iv, &data)
                } else {
                    rusty_web_crypto::aes_cbc_encrypt(&key, &iv, &data)
                }
            }
        } else {
            Err("unsupported cipher".to_string())
        }
        .map_err(|e| crypto_error(format!("node:crypto cipher: {e}")))?;

        cipher_latch_output_encoding(rt, this, args.first())?;
        Ok(cipher_encode_output(rt, &out, out_enc.as_ref()))
    });

    register_method(rt, id, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(rt.current_this()),
        };
        if let Some(data) = args.first() {
            if !matches!(data, Value::Undefined | Value::Null) {
                let update = rt.object_get(this, "update");
                if rt.is_callable(&update) {
                    let mut update_args = vec![data.clone()];
                    if let Some(encoding) = args.get(1) {
                        update_args.push(encoding.clone());
                    }
                    rt.call_function(update, Value::Object(this), update_args)?;
                }
            }
        }
        let finalizer = rt.object_get(this, "final");
        if rt.is_callable(&finalizer) {
            let result = rt.call_function(finalizer, Value::Object(this), Vec::new())?;
            let len = extract_bytes(rt, &result).len();
            rt.object_set(this, "__stream_cipher_result".into(), result);
            rt.object_set(this, "readableLength".into(), Value::Number(len as f64));
        }
        Ok(Value::Object(this))
    });
    register_method(rt, id, "read", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(Value::Undefined),
        };
        let result = rt.object_get(this, "__stream_cipher_result");
        if !matches!(result, Value::Undefined) {
            rt.object_set(this, "__stream_cipher_result".into(), Value::Undefined);
            rt.object_set(this, "readableLength".into(), Value::Number(0.0));
        }
        Ok(result)
    });
    Value::Object(id)
}

fn key_bytes(rt: &mut Runtime, key: &Value, prop: &str) -> Vec<u8> {
    match key {
        Value::Object(id) => get_bytes_prop(rt, *id, prop),
        _ => Vec::new(),
    }
}

fn rsa_sign(
    rt: &mut Runtime,
    digest: &str,
    data: &[u8],
    key: &Value,
    pss: bool,
) -> Result<Vec<u8>, RuntimeError> {
    let n = key_bytes(rt, key, "n");
    let d = key_bytes(rt, key, "d");
    if n.is_empty() || d.is_empty() {
        return Err(crypto_error(
            "node:crypto sign: RSA key requires n and d byte properties",
        ));
    }
    let (hash_fn, hlen, hash_name) = digest_fn_and_len(digest)?;
    if pss {
        let mut salt = vec![0u8; hlen];
        fill_random(&mut salt)?;
        rusty_web_crypto::rsa_pss_sign(&n, &d, data, &salt, hash_fn, hlen)
            .map_err(|e| crypto_error(format!("node:crypto sign: {e}")))
    } else {
        let hash = hash_fn(data);
        rusty_web_crypto::rsa_pkcs1_v15_sign(&n, &d, &hash, hash_name).map_err(|e| {
            if e.contains("intended encoded message length too short") {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_OSSL_RSA_DIGEST_TOO_BIG_FOR_RSA_KEY",
                    "error:02000070:rsa routines::digest too big for rsa key",
                )
            } else {
                crypto_error(format!("node:crypto sign: {e}"))
            }
        })
    }
}

fn rsa_verify(
    rt: &mut Runtime,
    digest: &str,
    data: &[u8],
    key: &Value,
    sig: &[u8],
    pss: bool,
) -> Result<bool, RuntimeError> {
    let n = key_bytes(rt, key, "n");
    let e = key_bytes(rt, key, "e");
    if n.is_empty() || e.is_empty() {
        return Err(crypto_error(
            "node:crypto verify: RSA key requires n and e byte properties",
        ));
    }
    let (hash_fn, hlen, hash_name) = digest_fn_and_len(digest)?;
    let ok = if pss {
        rusty_web_crypto::rsa_pss_verify(&n, &e, data, sig, hlen, hash_fn, hlen)
    } else {
        let hash = hash_fn(data);
        rusty_web_crypto::rsa_pkcs1_v15_verify(&n, &e, &hash, sig, hash_name)
    };
    Ok(ok.is_ok())
}

fn hash_output_length_option(
    rt: &mut Runtime,
    alg: &str,
    options: Option<&Value>,
) -> Result<Option<usize>, RuntimeError> {
    let Some(Value::Object(options)) = options else {
        return Ok(None);
    };
    let value = rt.object_get(*options, "outputLength");
    if matches!(value, Value::Undefined) {
        return Ok(None);
    }
    let Value::Number(length) = value else {
        return Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.outputLength\" property must be of type number.",
        ));
    };
    if !length.is_finite()
        || length < 0.0
        || length.fract() != 0.0
        || length > 9_007_199_254_740_991.0
    {
        return Err(coded_crypto_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            "The value of \"options.outputLength\" is out of range.",
        ));
    }
    let length = length as usize;
    let fixed_length = match normalize_digest(alg).as_str() {
        "md5" => Some(16),
        "sha1" => Some(20),
        "sha224" => Some(28),
        "sha256" => Some(32),
        "sha384" => Some(48),
        "sha512" => Some(64),
        "ripemd160" => Some(20),
        _ => None,
    };
    if fixed_length.is_some_and(|expected| length != expected) {
        return Err(coded_crypto_error(
            rt,
            "Error",
            "ERR_OSSL_EVP_NOT_XOF_OR_INVALID_LENGTH",
            "invalid output length for non-XOF hash",
        ));
    }
    Ok(Some(length))
}

fn install_hash_object(rt: &mut Runtime, alg: &str) -> rusty_js_runtime::ObjectRef {
    let hash = new_object(rt);
    rt.object_set(
        hash,
        "__cruft_crypto_kind".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("hash"))),
    );
    set_constant(
        rt,
        hash,
        "algorithm",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            alg.to_string(),
        ))),
    );

    let buf = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.object_set(buf, "length".into(), Value::Number(0.0));
    rt.object_set(hash, "__buf__".into(), Value::Object(buf));
    register_method(rt, hash, "update", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if hash_is_finalized(rt, this_id) {
            return Err(hash_finalized_error(rt));
        }
        hash_update_data_check(rt, args.first())?;
        let data = args.first().expect("checked by hash_update_data_check");
        let buf_id = match rt.object_get(this_id, "__buf__") {
            Value::Object(id) => id,
            _ => return Ok(rt.current_this()),
        };

        let bytes = cipher_decode_input(rt, Some(data), args.get(1));
        let cur_len = match rt.object_get(buf_id, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        for (i, b) in bytes.iter().enumerate() {
            rt.object_set(buf_id, (cur_len + i).to_string(), Value::Number(*b as f64));
        }
        rt.object_set(
            buf_id,
            "length".into(),
            Value::Number((cur_len + bytes.len()) as f64),
        );
        Ok(rt.current_this())
    });
    register_method(rt, hash, "digest", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if hash_is_finalized(rt, this_id) {
            return Err(hash_finalized_error(rt));
        }
        rt.object_set(this_id, "__finalized__".into(), Value::Boolean(true));
        let alg = match rt.object_get(this_id, "algorithm") {
            Value::String(s) => (*s).clone(),
            _ => "sha256".into(),
        };
        let buf_id = match rt.object_get(this_id, "__buf__") {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let len = match rt.object_get(buf_id, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        let mut bytes = Vec::with_capacity(len);
        for i in 0..len {
            if let Value::Number(n) = rt.object_get(buf_id, &i.to_string()) {
                bytes.push(n as u8);
            }
        }
        let out_len = match rt.object_get(this_id, "__hash_outlen") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n as usize),
            _ => None,
        };
        let d = digest_bytes_len(&alg, &bytes, out_len);
        let enc = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Object(value)) => {
                let primitive = rt.to_primitive(&Value::Object(*value), "string")?;
                rusty_js_runtime::abstract_ops::to_string(&primitive)
                    .as_str()
                    .to_string()
            }
            _ => "".to_string(),
        };
        match enc.as_str() {
            "hex" => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(hex_encode(&d)),
            ))),
            "base64" => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(base64_encode(&d)),
            ))),
            "base64url" => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(base64url_encode(&d)),
            ))),

            "latin1" | "binary" => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(
                    d.iter().map(|&b| b as char).collect::<String>(),
                ),
            ))),
            "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(
                    d.chunks_exact(2)
                        .map(|pair| {
                            char::from_u32(u16::from_le_bytes([pair[0], pair[1]]) as u32)
                                .unwrap_or('\u{fffd}')
                        })
                        .collect::<String>(),
                ),
            ))),
            "" | "buffer" => {

                Ok(make_buffer(rt, &d))
            }
            _ => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(hex_encode(&d)),
            ))),
        }
    });

    register_method(rt, hash, "write", |rt, args| {
        let this = rt.current_this();
        let Value::Object(this_id) = this else {
            return Ok(Value::Boolean(false));
        };
        let update = rt.object_get(this_id, "update");
        if rt.is_callable(&update) {
            rt.call_function(update, Value::Object(this_id), args.to_vec())?;
        }
        Ok(Value::Boolean(true))
    });
    register_method(rt, hash, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            value => return Ok(value),
        };
        if let Some(data) = args.first() {
            if !matches!(data, Value::Undefined | Value::Null) {
                let update = rt.object_get(this, "update");
                if rt.is_callable(&update) {
                    let mut update_args = vec![data.clone()];
                    if let Some(encoding) = args.get(1) {
                        update_args.push(encoding.clone());
                    }
                    rt.call_function(update, Value::Object(this), update_args)?;
                }
            }
        }
        let digest = rt.object_get(this, "digest");
        if rt.is_callable(&digest) {
            let result = rt.call_function(digest, Value::Object(this), Vec::new())?;
            let length = extract_bytes(rt, &result).len();
            rt.object_set(this, "__stream_digest_result".into(), result);
            rt.object_set(this, "readableLength".into(), Value::Number(length as f64));
        }
        Ok(Value::Object(this))
    });
    register_method(rt, hash, "read", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(Value::Undefined),
        };
        let result = rt.object_get(this, "__stream_digest_result");
        if !matches!(result, Value::Undefined) {
            rt.object_set(this, "__stream_digest_result".into(), Value::Undefined);
            rt.object_set(this, "readableLength".into(), Value::Number(0.0));
        }
        Ok(result)
    });

    register_method(rt, hash, "copy", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if hash_is_finalized(rt, this_id) {
            return Err(hash_finalized_error(rt));
        }
        let alg = match rt.object_get(this_id, "algorithm") {
            Value::String(s) => (*s).as_str().to_string(),
            _ => "sha256".to_string(),
        };
        let new_hash = install_hash_object(rt, &alg);
        if let (Value::Object(src_buf), Value::Object(dst_buf)) = (
            rt.object_get(this_id, "__buf__"),
            rt.object_get(new_hash, "__buf__"),
        ) {
            let len = match rt.object_get(src_buf, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            for i in 0..len {
                let b = rt.object_get(src_buf, &i.to_string());
                rt.object_set(dst_buf, i.to_string(), b);
            }
            rt.object_set(dst_buf, "length".into(), Value::Number(len as f64));
        }

        if matches!(alg.as_str(), "shake128" | "shake256") {
            if let Some(length) = hash_output_length_option(rt, &alg, args.first())? {
                rt.object_set(
                    new_hash,
                    "__hash_outlen".into(),
                    Value::Number(length as f64),
                );
            }
        } else if let Value::Number(n) = rt.object_get(this_id, "__hash_outlen") {
            rt.object_set(new_hash, "__hash_outlen".into(), Value::Number(n));
        }
        Ok(Value::Object(new_hash))
    });
    hash
}

fn node_crypto_namespace(rt: &Runtime) -> Option<ObjectRef> {
    match rt.global_get("__cruft_node_crypto") {
        Value::Object(crypto) => Some(crypto),
        _ => None,
    }
}

static PQC_PERSONA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn pqc_persona() -> bool {
    PQC_PERSONA.load(std::sync::atomic::Ordering::Relaxed)
}

fn record_openssl_persona(rt: &mut Runtime) {
    let version = match rt.global_get_binding("process") {
        Value::Object(process) => match rt.read_property(process, "versions") {
            Ok(Value::Object(versions)) => match rt.read_property(versions, "openssl") {
                Ok(Value::String(v)) => v.as_str().to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        },
        _ => String::new(),
    };
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse::<u32>().ok());
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    PQC_PERSONA.store(
        (major, minor) >= (3, 5),
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub(crate) const DEFAULT_CORE_CIPHER_LIST: &str = "TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256:TLS_AES_128_GCM_SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-AES256-GCM-SHA384:DHE-RSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-SHA256:DHE-RSA-AES128-SHA256:ECDHE-RSA-AES256-SHA384:DHE-RSA-AES256-SHA384:ECDHE-RSA-AES256-SHA256:DHE-RSA-AES256-SHA256:HIGH:!aNULL:!eNULL:!EXPORT:!DES:!RC4:!MD5:!PSK:!SRP:!CAMELLIA";

pub(crate) fn default_cipher_list() -> String {
    std::env::var("CRUFT_TLS_CIPHER_LIST")
        .ok()
        .filter(|list| !list.is_empty())
        .unwrap_or_else(|| DEFAULT_CORE_CIPHER_LIST.to_string())
}

pub fn install(rt: &mut Runtime) {
    record_openssl_persona(rt);

    rt.materialize_lazy_global("crypto");
    let webcrypto = match rt
        .engine_helpers
        .get("__cruft_webcrypto_singleton")
        .cloned()
    {
        Some(Value::Object(webcrypto)) => webcrypto,
        _ => new_object(rt),
    };
    let crypto = new_object(rt);

    register_method(rt, crypto, "createHash", |rt, args| {
        let alg = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(value) => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"algorithm\" argument must be of type string. Received {value:?}"
                    ),
                ));
            }
            None => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"algorithm\" argument must be of type string. Received undefined",
                ));
            }
        };

        if !digest_supported(&alg) {
            return Err(RuntimeError::Thrown(
                match rusty_js_runtime::intrinsics::make_error_instance(
                    rt,
                    "Error",
                    "Digest method not supported",
                ) {
                    Some(id) => Value::Object(id),
                    None => {
                        return Err(RuntimeError::TypeError(
                            "Digest method not supported".into(),
                        ))
                    }
                },
            ));
        }
        let output_length = hash_output_length_option(rt, &alg, args.get(1))?;
        if matches!(normalize_digest(&alg).as_str(), "shake128" | "shake256")
            && output_length.is_none()
        {

            if let Some(crypto) = node_crypto_namespace(rt) {
                let emitted = matches!(
                    rt.object_get(crypto, "__cruft_dep0198_default_shake_length_emitted"),
                    Value::Boolean(true)
                );
                if !emitted {
                    rt.object_set(
                        crypto,
                        "__cruft_dep0198_default_shake_length_emitted".into(),
                        Value::Boolean(true),
                    );
                    if let Value::Object(process) = crate::process::canonical_process(rt) {
                        let emit_warning = rt.object_get(process, "emitWarning");
                        if rt.is_callable(&emit_warning) {
                            let options = new_object(rt);
                            rt.object_set(
                                options,
                                "type".into(),
                                crypto_sval("DeprecationWarning"),
                            );
                            rt.object_set(options, "code".into(), crypto_sval("DEP0198"));
                            let _ = rt.call_function(
                                emit_warning,
                                Value::Object(process),
                                vec![
                                    crypto_sval("Creating SHAKE128/256 digests without an explicit options.outputLength is deprecated."),
                                    Value::Object(options),
                                ],
                            );
                        }
                    }
                }
            }
        }
        let hash = install_hash_object(rt, &alg);

        if matches!(normalize_digest(&alg).as_str(), "shake128" | "shake256") {
            if let Some(length) = output_length {
                rt.object_set(hash, "__hash_outlen".into(), Value::Number(length as f64));
            }
        }
        Ok(Value::Object(hash))
    });

    register_method(rt, crypto, "createHmac", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 1)?;
        let args = converted_args.as_slice();
        let alg = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Null) => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"hmac\" argument must be of type string. Received null",
                ));
            }
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"hmac\" argument must be of type string",
                ));
            }
        };

        if normalize_digest(&alg).starts_with("shake") {
            return Err(RuntimeError::Thrown(
                match rusty_js_runtime::intrinsics::make_error_instance(
                    rt,
                    "Error",
                    "error:00000000:lib(0)::reason(0)",
                ) {
                    Some(id) => Value::Object(id),
                    None => Value::Undefined,
                },
            ));
        }

        if !digest_supported(&alg) {
            let msg = format!("Invalid digest: {alg}");
            return Err(RuntimeError::Thrown(
                match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &msg) {
                    Some(id) => {
                        rt.object_set(
                            id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_CRYPTO_INVALID_DIGEST",
                            ))),
                        );
                        Value::Object(id)
                    }
                    None => return Err(RuntimeError::TypeError(msg)),
                },
            ));
        }
        let key_v = args.get(1).cloned().unwrap_or(Value::Undefined);
        if matches!(key_v, Value::Null | Value::Undefined) {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"key\" argument must be of type string or an instance of Buffer, TypedArray, or DataView",
            ));
        }

        if let Value::Object(id) = key_v {
            let is_key_object = matches!(
                key_object_slot(rt, id, "__cruft_key_object"),
                Value::Boolean(true)
            );
            let is_byte_carrier = rt.obj(id).is_buffer
                || rt.typed_array_view_bytes(id).is_some()
                || rt.array_buffers.contains_key(&id);
            if !is_key_object && !is_byte_carrier {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"key\" argument must be of type string or an instance of Buffer, TypedArray, DataView, or KeyObject.",
                ));
            }
        }
        let key_bytes = extract_bytes(rt, &key_v);
        let hmac = new_object(rt);
        set_constant(
            rt,
            hmac,
            "algorithm",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(alg))),
        );

        let key_obj = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        for (i, b) in key_bytes.iter().enumerate() {
            rt.object_set(key_obj, i.to_string(), Value::Number(*b as f64));
        }
        rt.object_set(
            key_obj,
            "length".into(),
            Value::Number(key_bytes.len() as f64),
        );
        rt.object_set(
            hmac,
            "__cruft_crypto_kind".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("hmac"))),
        );
        rt.object_set(hmac, "__key__".into(), Value::Object(key_obj));
        let buf = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.object_set(buf, "length".into(), Value::Number(0.0));
        rt.object_set(hmac, "__buf__".into(), Value::Object(buf));
        register_method(rt, hmac, "update", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            if hash_is_finalized(rt, this_id) {
                return Err(hash_finalized_error(rt));
            }
            hash_update_data_check(rt, args.first())?;
            let buf_id = match rt.object_get(this_id, "__buf__") {
                Value::Object(id) => id,
                _ => return Ok(rt.current_this()),
            };

            let bytes = cipher_decode_input(rt, args.first(), args.get(1));
            let cur_len = match rt.object_get(buf_id, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            for (i, b) in bytes.iter().enumerate() {
                rt.object_set(buf_id, (cur_len + i).to_string(), Value::Number(*b as f64));
            }
            rt.object_set(
                buf_id,
                "length".into(),
                Value::Number((cur_len + bytes.len()) as f64),
            );
            Ok(rt.current_this())
        });
        register_method(rt, hmac, "digest", |rt, args| {
            let this_id = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let already_finalized = hash_is_finalized(rt, this_id);

            rt.object_set(this_id, "__finalized__".into(), Value::Boolean(true));
            let alg = match rt.object_get(this_id, "algorithm") {
                Value::String(s) => (*s).clone(),
                _ => "sha256".into(),
            };
            let key_id = match rt.object_get(this_id, "__key__") {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let buf_id = match rt.object_get(this_id, "__buf__") {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };

            let k_len = match rt.object_get(key_id, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            let mut key: Vec<u8> = (0..k_len)
                .map(|i| match rt.object_get(key_id, &i.to_string()) {
                    Value::Number(n) => n as u8,
                    _ => 0,
                })
                .collect();
            let m_len = match rt.object_get(buf_id, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            let msg: Vec<u8> = (0..m_len)
                .map(|i| match rt.object_get(buf_id, &i.to_string()) {
                    Value::Number(n) => n as u8,
                    _ => 0,
                })
                .collect();

            rt.object_set(buf_id, "length".into(), Value::Number(0.0));

            let d = hmac_any(&alg, &key, &msg);
            let enc = match args.first() {
                Some(Value::String(s)) => s.as_str().to_string(),
                Some(Value::Object(value)) => {
                    let primitive = rt.to_primitive(&Value::Object(*value), "string")?;
                    rusty_js_runtime::abstract_ops::to_string(&primitive)
                        .as_str()
                        .to_string()
                }
                _ => "".to_string(),
            };
            if already_finalized {
                return match enc.as_str() {
                    "hex" | "base64" | "base64url" | "latin1" | "binary" | "ucs2" | "ucs-2"
                    | "utf16le" | "utf-16le" => Ok(Value::String(Rc::new(
                        rusty_js_runtime::value::JsString::from(""),
                    ))),
                    _ => Ok(make_buffer(rt, &[])),
                };
            }
            match enc.as_str() {
                "hex" => Ok(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(hex_encode(&d)),
                ))),
                "base64" => Ok(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(base64_encode(&d)),
                ))),
                "base64url" => Ok(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(base64url_encode(&d)),
                ))),
                "latin1" | "binary" => Ok(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(
                        d.iter().map(|&b| b as char).collect::<String>(),
                    ),
                ))),
                "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => Ok(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(
                        d.chunks_exact(2)
                            .map(|pair| {
                                char::from_u32(u16::from_le_bytes([pair[0], pair[1]]) as u32)
                                    .unwrap_or('\u{fffd}')
                            })
                            .collect::<String>(),
                    ),
                ))),
                _ => {

                    Ok(make_buffer(rt, &d))
                }
            }
        });

        register_method(rt, hmac, "end", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                _ => return Ok(rt.current_this()),
            };
            if let Some(data) = args.first() {
                if !matches!(data, Value::Undefined | Value::Null) {
                    let update = rt.object_get(this, "update");
                    if rt.is_callable(&update) {
                        rt.call_function(update, Value::Object(this), vec![data.clone()])?;
                    }
                }
            }
            let digest = rt.object_get(this, "digest");
            if rt.is_callable(&digest) {
                let result = rt.call_function(digest, Value::Object(this), Vec::new())?;
                rt.object_set(this, "__stream_digest_result".into(), result);
            }
            Ok(Value::Object(this))
        });
        register_method(rt, hmac, "read", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                _ => return Ok(Value::Undefined),
            };
            let result = rt.object_get(this, "__stream_digest_result");
            if !matches!(result, Value::Undefined) {
                rt.object_set(this, "__stream_digest_result".into(), Value::Undefined);
            }
            Ok(result)
        });
        Ok(Value::Object(hmac))
    });

    fn crypto_random_bytes(
        rt: &mut Runtime,
        args: &[Value],
        task_label: &'static str,
    ) -> Result<Value, RuntimeError> {
        let n = random_byte_count(rt, args.first())?;
        if let Some(callback) = args.get(1) {
            if !matches!(callback, Value::Undefined) && !rt.is_callable(callback) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"callback\" argument must be of type function.{}",
                        random_argument_suffix(rt, callback)
                    ),
                ));
            }
        }
        let mut bytes_vec = vec![0u8; n];
        fill_random(&mut bytes_vec)?;
        let out = make_buffer(rt, &bytes_vec);
        if let Some(cb) = args.get(1).cloned().filter(|v| rt.is_callable(v)) {
            let cb_args = vec![Value::Null, out];
            let domain = active_domain(rt);
            let resource = new_object(rt);
            crate::node_stubs::async_hooks_emit_init_for_global(
                rt,
                "RANDOMBYTESREQUEST",
                Value::Object(resource),
            )?;
            let mut roots = crate::timer::roots_for_callback(&cb, &cb_args);
            roots.push(resource);
            if let Value::Object(domain) = domain {
                roots.push(domain);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                task_label,
                roots,
                move |rt| {
                    let result = if matches!(&domain, Value::Object(_)) {

                        call_crypto_callback_in_domain(rt, domain, cb, cb_args)
                    } else {
                        crate::node_stubs::async_hooks_call_with_global_resource_handling_uncaught(
                            rt,
                            resource,
                            cb,
                            Value::Undefined,
                            cb_args,
                        )
                    };
                    crate::node_stubs::async_hooks_emit_destroy_for_global(
                        rt,
                        Value::Object(resource),
                    )?;
                    result?;
                    Ok(())
                },
            );
            Ok(Value::Undefined)
        } else {
            Ok(out)
        }
    }
    register_method(rt, crypto, "randomBytes", |rt, args| {
        crypto_random_bytes(rt, args, "crypto.randomBytes callback")
    });
    register_method(rt, crypto, "pseudoRandomBytes", |rt, args| {

        if let Some(crypto) = node_crypto_namespace(rt) {
            let emitted = matches!(
                rt.object_get(crypto, "__cruft_dep0115_pseudo_random_bytes_emitted"),
                Value::Boolean(true)
            );
            if !emitted {

                rt.object_set(
                    crypto,
                    "__cruft_dep0115_pseudo_random_bytes_emitted".into(),
                    Value::Boolean(true),
                );
                if let Value::Object(process) = crate::process::canonical_process(rt) {
                    let emit_warning = rt.object_get(process, "emitWarning");
                    if rt.is_callable(&emit_warning) {
                        let options = new_object(rt);
                        rt.object_set(options, "type".into(), crypto_sval("DeprecationWarning"));
                        rt.object_set(options, "code".into(), crypto_sval("DEP0115"));
                        let _ = rt.call_function(
                            emit_warning,
                            Value::Object(process),
                            vec![
                                crypto_sval("crypto.pseudoRandomBytes is deprecated."),
                                Value::Object(options),
                            ],
                        );
                    }
                }
            }
        }
        crypto_random_bytes(rt, args, "crypto.pseudoRandomBytes callback")
    });

    register_method(rt, crypto, "randomUUID", |rt, args| {
        if let Some(options) = args
            .first()
            .filter(|value| !matches!(value, Value::Undefined))
        {
            let Value::Object(options) = options else {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object.",
                ));
            };
            let disable_entropy_cache = rt.object_get(*options, "disableEntropyCache");
            if !matches!(disable_entropy_cache, Value::Undefined | Value::Boolean(_)) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options.disableEntropyCache\" property must be of type boolean.",
                ));
            }
        }

        let mut b = [0u8; 16];
        fill_random(&mut b)?;
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let s = format!(
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
        );
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(s),
        )))
    });

    rt.object_set(crypto, "webcrypto".into(), Value::Object(webcrypto));

    register_method(rt, crypto, "getRandomValues", move |rt, args| {
        if !matches!(rt.current_this(), Value::Object(this) if this == crypto) {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_THIS",
                "Value of \"this\" must be of type Crypto",
            ));
        }
        get_random_values(rt, args)
    });

    register_method(rt, crypto, "randomFillSync", |rt, args| {
        require_array_buffer_or_view_arg(rt, args.first(), "buf")?;
        let id = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(crypto_error(
                    "node:crypto randomFillSync: buffer object required",
                ))
            }
        };
        let Some((backing, base, len, unit)) = random_fill_target(rt, id) else {
            return Err(crypto_error(
                "node:crypto randomFillSync: buffer object required",
            ));
        };
        let offset = random_fill_index(rt, args.get(1), "offset", 0, len)?;
        let size = random_fill_index(
            rt,
            args.get(2),
            "size",
            len.saturating_sub(offset),
            RANDOM_BYTES_MAX_LENGTH as usize,
        )?;
        if size > len.saturating_sub(offset) {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"size + offset\" is out of range. It must be <= {len}. Received {}",
                    crypto_number_display(size.saturating_add(offset) as f64)
                ),
            ));
        }
        let byte_offset = offset.saturating_mul(unit);
        let byte_size = size.saturating_mul(unit);
        let mut bytes = vec![0u8; byte_size];
        fill_random(&mut bytes)?;
        let Some(buffer) = rt.array_buffers.get_mut(&backing) else {
            return Err(crypto_error("node:crypto randomFillSync: detached buffer"));
        };
        if buffer.detached || base.saturating_add(byte_offset + byte_size) > buffer.byte_len() {
            return Err(crypto_error("node:crypto randomFillSync: detached buffer"));
        }
        buffer.write_bytes(base + byte_offset, &bytes);
        Ok(Value::Object(id))
    });

    register_method(rt, crypto, "createCipheriv", |rt, args| {
        require_string_arg(rt, args.first(), "cipher")?;
        require_cipher_key_arg(rt, args.get(1))?;
        let algo = value_string(args.first()).to_ascii_lowercase();

        if matches!(
            args.get(1),
            Some(Value::Object(key))
                if matches!(rusty_js_runtime::crypto_key_slot(rt, *key, "material"), Value::Object(_))
        ) {
            emit_dep0203_once(rt);
        }
        require_cipher_iv_arg(rt, args.get(2))?;
        if !cipher_supported(&algo) {
            return Err(unknown_cipher_error(rt));
        }
        let key = extract_bytes(rt, args.get(1).unwrap_or(&Value::Undefined));
        let iv = extract_bytes(rt, args.get(2).unwrap_or(&Value::Undefined));
        validate_cipher_key_iv(rt, &algo, &key, &iv)?;
        let cipher = build_cipher(rt, &algo, &key, &iv, false);
        apply_gcm_auth_tag_length(rt, &cipher, &algo, args.get(3))?;
        Ok(cipher)
    });
    register_method(rt, crypto, "createDecipheriv", |rt, args| {
        require_string_arg(rt, args.first(), "cipher")?;
        require_cipher_key_arg(rt, args.get(1))?;
        require_cipher_iv_arg(rt, args.get(2))?;
        let algo = value_string(args.first()).to_ascii_lowercase();
        if !cipher_supported(&algo) {
            return Err(unknown_cipher_error(rt));
        }
        let key = extract_bytes(rt, args.get(1).unwrap_or(&Value::Undefined));
        let iv = extract_bytes(rt, args.get(2).unwrap_or(&Value::Undefined));
        validate_cipher_key_iv(rt, &algo, &key, &iv)?;
        let cipher = build_cipher(rt, &algo, &key, &iv, true);
        apply_gcm_auth_tag_length(rt, &cipher, &algo, args.get(3))?;
        Ok(cipher)
    });
    register_method(rt, crypto, "pbkdf2Sync", |rt, args| {
        let password = pbkdf2_bytes_argument(rt, "password", args.first())?;
        let salt = pbkdf2_bytes_argument(rt, "salt", args.get(1))?;
        let iterations = match args.get(2).unwrap_or(&Value::Undefined) {
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= 1.0
                    && *n <= i32::MAX as f64 => *n as usize,
            Value::Number(n) => {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"iterations\" is out of range. It must be >= 1 && <= {}. Received {}",
                        i32::MAX,
                        rusty_js_runtime::node_received::out_of_range_number(*n)
                    ),
                ))
            }
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"iterations\" argument must be of type number.{}",
                        random_argument_suffix(rt, value)
                    ),
                ))
            }
        };
        let key_len = match args.get(3).unwrap_or(&Value::Undefined) {
            Value::Number(n)
                if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= i32::MAX as f64 =>
            {
                *n as usize
            }
            Value::Number(n) => {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                    "The value of \"keylen\" is out of range. It must be an integer. Received {}",
                    rusty_js_runtime::node_received::out_of_range_number(*n)
                ),
                ))
            }
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"keylen\" argument must be of type number.{}",
                        random_argument_suffix(rt, value)
                    ),
                ))
            }
        };

        require_string_arg(rt, args.get(4), "digest")?;
        let digest = value_string(args.get(4));

        if !matches!(
            normalize_digest(&digest).as_str(),
            "sha1" | "sha256" | "sha384" | "sha512"
        ) {
            return Err(invalid_digest_error(rt, &digest));
        }
        Ok(make_buffer(
            rt,
            &pbkdf2(&password, &salt, iterations, key_len, &digest)?,
        ))
    });
    register_method(rt, crypto, "scryptSync", |rt, args| {

        require_byte_source_arg(
            rt,
            args.first(),
            "password",
            "of type string or an instance of ArrayBuffer, Buffer, TypedArray, or DataView",
            false,
        )?;
        require_byte_source_arg(
            rt,
            args.get(1),
            "salt",
            "of type string or an instance of ArrayBuffer, Buffer, TypedArray, or DataView",
            false,
        )?;
        require_number_arg(rt, args.get(2), "keylen")?;

        let password = extract_bytes(rt, args.first().unwrap_or(&Value::Undefined));
        let salt = extract_bytes(rt, args.get(1).unwrap_or(&Value::Undefined));
        let key_len = match args.get(2) {
            Some(Value::Number(n))
                if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= i32::MAX as f64 =>
            {
                *n as usize
            }
            Some(Value::Number(_)) => return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                "The value of \"keylen\" is out of range. It must be a non-negative safe integer.",
            )),
            _ => {
                return Err(crypto_error(
                    "node:crypto scryptSync: keylen must be non-negative",
                ))
            }
        };
        let opt_u32 = |rt: &mut Runtime,
                       id: ObjectRef,
                       names: &[&str],
                       default: u32|
         -> Result<u32, RuntimeError> {
            for name in names {
                match rt.read_property(id, name)? {
                    Value::Undefined => {}
                    Value::Number(n)
                        if n.is_finite() && n.fract() == 0.0 && n > 0.0 && n <= u32::MAX as f64 =>
                    {
                        return Ok(n as u32);
                    }
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!("The \"{name}\" option must be of type number."),
                        ))
                    }
                }
            }
            Ok(default)
        };
        let opt_u64 = |rt: &mut Runtime,
                       id: ObjectRef,
                       name: &str,
                       default: u64|
         -> Result<u64, RuntimeError> {
            match rt.read_property(id, name)? {
                Value::Undefined => Ok(default),
                Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => Ok(n as u64),
                _ => Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"{name}\" option must be of type number."),
                )),
            }
        };
        let (n, r, p, max_mem) = match args.get(3) {
            Some(Value::Object(id)) => {
                let id = *id;
                let maxmem_value = rt.read_property(id, "maxmem")?;
                if let Value::Number(value) = maxmem_value {
                    if !value.is_finite()
                        || value.fract() != 0.0
                        || value < 0.0
                        || value > 9_007_199_254_740_991.0
                    {
                        return Err(coded_crypto_error(
                            rt,
                            "RangeError",
                            "ERR_OUT_OF_RANGE",
                            "The value of \"maxmem\" is out of range. It must be a non-negative safe integer.",
                        ));
                    }
                }
                for (short, long) in [("N", "cost"), ("p", "parallelization"), ("r", "blockSize")] {
                    if !matches!(rt.read_property(id, short)?, Value::Undefined)
                        && !matches!(rt.read_property(id, long)?, Value::Undefined)
                    {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INCOMPATIBLE_OPTION_PAIR",
                            &format!(
                                "Option \"{short}\" cannot be used in combination with option \"{long}\""
                            ),
                        ));
                    }
                }
                (
                    opt_u32(rt, id, &["N", "cost"], 16384)?,
                    opt_u32(rt, id, &["r", "blockSize"], 8)?,
                    opt_u32(rt, id, &["p", "parallelization"], 1)?,
                    opt_u64(rt, id, "maxmem", 32 << 20)?,
                )
            }
            _ => (16384, 8, 1, 32 << 20),
        };

        let n_domain_invalid =
            n < 2 || !n.is_power_of_two() || (r < 4 && u64::from(n) >= (1_u64 << (16 * r)));
        let p_domain_invalid =
            r == 0 || p == 0 || u64::from(p) > (u64::from((1_u32 << 30) - 1) / u64::from(r));
        let required_memory = 128_u64
            .checked_mul(u64::from(n))
            .and_then(|value| value.checked_mul(u64::from(r)))
            .and_then(|value| {
                value.checked_add(
                    256_u64
                        .checked_mul(u64::from(r))?
                        .checked_mul(u64::from(p))?,
                )
            });
        if n_domain_invalid
            || p_domain_invalid
            || !matches!(required_memory, Some(required) if required <= max_mem)
        {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_CRYPTO_INVALID_SCRYPT_PARAMS",
                "Invalid scrypt params: memory limit exceeded",
            ));
        }

        let dk = match rusty_web_crypto::scrypt(&password, &salt, n, r, p, key_len, max_mem) {
            Ok(dk) => dk,
            Err(_) => {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_CRYPTO_INVALID_SCRYPT_PARAMS",
                    "Invalid scrypt params",
                ))
            }
        };
        Ok(make_buffer(rt, &dk))
    });

    fn build_asym_key_object(
        rt: &mut Runtime,
        pem: &str,
        ktype: &str,
        details: Value,
    ) -> rusty_js_runtime::ObjectRef {
        let ko = new_object(rt);

        let proto_global = if ktype == "public" {
            "__cruft_PublicKeyObject_proto"
        } else {
            "__cruft_PrivateKeyObject_proto"
        };
        if let Value::Object(p) = rt.global_get(proto_global) {
            rt.obj_mut(ko).proto = Some(p);
        }

        set_key_object_slot(rt, ko, "__cruft_key_object", Value::Boolean(true));

        set_key_object_slot(rt, ko, "__cruft_key_type", crypto_sval(ktype));
        set_key_object_slot(rt, ko, "__cruft_key_pem", crypto_sval(pem));
        set_key_object_slot(
            rt,
            ko,
            "__cruft_asymmetric_key_type",
            crypto_sval(key_type_of(pem)),
        );
        set_key_object_slot(rt, ko, "__cruft_asymmetric_key_details", details);
        ko
    }

    fn keypair_result_value(
        rt: &mut Runtime,
        opts: &Value,
        enc_field: &str,
        pem: &str,
        ktype: &str,
        details: Value,
    ) -> Result<Value, RuntimeError> {
        let has_enc = matches!(opts, Value::Object(id)
            if matches!(rt.object_get(*id, enc_field), Value::Object(_)));
        if has_enc {
            let encoding = match opts {
                Value::Object(id) => rt.object_get(*id, enc_field),
                _ => Value::Undefined,
            };
            let format = match &encoding {
                Value::Object(id) => value_string(Some(&rt.object_get(*id, "format"))),
                _ => String::new(),
            };
            let encoding_type = match &encoding {
                Value::Object(id) => value_string(Some(&rt.object_get(*id, "type"))),
                _ => String::new(),
            };
            if matches!(format.as_str(), "raw-public" | "raw-private" | "raw-seed") {
                let details = Value::Object(new_object(rt));
                let key = build_asym_key_object(rt, pem, ktype, details);
                let export = rt.object_get(key, "export");
                if rt.is_callable(&export) {

                    return rt.call_function(export, Value::Object(key), vec![encoding]);
                }
            }
            if format == "der" {
                return Ok(make_buffer(rt, &pem_to_der(pem)));
            }
            if format == "pem" && encoding_type == "pkcs1" && is_rsa_key_pem(pem) {
                use rusty_asn1_der as der;
                let der = if ktype == "public" {
                    let Some((n, e)) = parse_rsa_pub(pem) else {
                        return Ok(crypto_sval(pem));
                    };
                    der::enc_sequence(&[
                        der::enc_integer_unsigned(&n),
                        der::enc_integer_unsigned(&e),
                    ])
                } else {
                    let Some([n, e, d, p, q, dp, dq, qi]) = parse_rsa_priv(pem) else {
                        return Ok(crypto_sval(pem));
                    };
                    der::enc_sequence(&[
                        der::enc_integer_small(0),
                        der::enc_integer_unsigned(&n),
                        der::enc_integer_unsigned(&e),
                        der::enc_integer_unsigned(&d),
                        der::enc_integer_unsigned(&p),
                        der::enc_integer_unsigned(&q),
                        der::enc_integer_unsigned(&dp),
                        der::enc_integer_unsigned(&dq),
                        der::enc_integer_unsigned(&qi),
                    ])
                };
                return Ok(crypto_sval(&pem_wrap(
                    if ktype == "public" {
                        "RSA PUBLIC KEY"
                    } else {
                        "RSA PRIVATE KEY"
                    },
                    &der,
                )));
            }
            Ok(crypto_sval(pem))
        } else {
            Ok(Value::Object(build_asym_key_object(
                rt, pem, ktype, details,
            )))
        }
    }

    fn ec_key_details(rt: &mut Runtime, name: &str) -> Value {
        let o = new_object(rt);
        rt.object_set(o, "namedCurve".into(), crypto_sval(name));
        Value::Object(o)
    }
    fn rsa_key_details(rt: &mut Runtime, modulus_len: usize, pub_exp: u64) -> Value {
        let o = new_object(rt);
        rt.object_set(o, "modulusLength".into(), Value::Number(modulus_len as f64));
        rt.object_set(
            o,
            "publicExponent".into(),
            Value::BigInt(Rc::new(rusty_js_runtime::bigint::JsBigInt::from_u64(
                pub_exp,
            ))),
        );
        Value::Object(o)
    }
    fn dsa_key_details(rt: &mut Runtime, modulus_len: usize, divisor_len: usize) -> Value {
        let o = new_object(rt);
        rt.object_set(o, "modulusLength".into(), Value::Number(modulus_len as f64));
        rt.object_set(o, "divisorLength".into(), Value::Number(divisor_len as f64));
        Value::Object(o)
    }

    fn key_details_from_pem(rt: &mut Runtime, pem: &str) -> Value {
        match key_type_of(pem) {
            "rsa" | "rsa-pss" => {

                let ne = parse_rsa_pub(pem)
                    .or_else(|| parse_rsa_priv(pem).map(|c| (c[0].clone(), c[1].clone())));
                match ne {
                    Some((n, e)) => {
                        let bits = if n.is_empty() {
                            0
                        } else {
                            n.len() * 8 - n[0].leading_zeros() as usize
                        };
                        let exp = e.iter().fold(0u64, |a, &b| (a << 8) | b as u64);
                        let details = rsa_key_details(rt, bits, exp);
                        if key_type_of(pem) == "rsa-pss" {
                            if let (
                                Value::Object(details),
                                Some(Some((hash, mgf_hash, salt_length))),
                            ) = (details.clone(), pss_algorithm_details(pem))
                            {
                                rt.object_set(details, "hashAlgorithm".into(), crypto_sval(hash));
                                rt.object_set(
                                    details,
                                    "mgf1HashAlgorithm".into(),
                                    crypto_sval(mgf_hash),
                                );
                                rt.object_set(
                                    details,
                                    "saltLength".into(),
                                    Value::Number(salt_length as f64),
                                );
                            }
                        }
                        details
                    }
                    None => Value::Object(new_object(rt)),
                }
            }
            "ec" => ec_curve_name_from_pem(pem)
                .map(|name| ec_key_details(rt, name))
                .unwrap_or_else(|| Value::Object(new_object(rt))),

            _ => Value::Object(new_object(rt)),
        }
    }
    register_method(rt, crypto, "generateKeyPairSync", |rt, args| {
        let kind = match args.first() {
            Some(Value::String(kind)) => kind.as_str().to_ascii_lowercase(),
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"type\" argument must be of type string.{}",
                        invalid_arg_type_suffix(rt, value)
                    ),
                ));
            }
        };
        if !matches!(
            kind.as_str(),
            "rsa"
                | "rsa-pss"
                | "ec"
                | "ed25519"
                | "ed448"
                | "x25519"
                | "x448"
                | "dh"
                | "dsa"
                | "ml-kem-512"
                | "ml-kem-768"
                | "ml-kem-1024"
                | "ml-dsa-44"
                | "ml-dsa-65"
                | "ml-dsa-87"
        ) && slh_params_of_name(&kind).is_none()
            || ((kind.starts_with("ml-") || kind.starts_with("slh-")) && !pqc_persona())
        {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                &format!(
                    "The argument 'type' must be a supported key type. Received '{}'",
                    value_string(args.first())
                ),
            ));
        }
        let opts = args.get(1).cloned().unwrap_or(Value::Undefined);
        if let Value::Object(options) = &opts {
            let param_encoding = rt.object_get(*options, "paramEncoding");
            if !matches!(param_encoding, Value::Undefined)
                && !matches!(
                    &param_encoding,
                    Value::String(value) if matches!(value.as_str(), "named" | "explicit")
                )
            {
                let received = value_string(Some(&param_encoding));
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!(
                        "The property 'options.paramEncoding' is invalid. Received '{received}'"
                    ),
                ));
            }
            for (field, is_public) in [("publicKeyEncoding", true), ("privateKeyEncoding", false)] {
                let encoding_value = rt.object_get(*options, field);
                if matches!(encoding_value, Value::Undefined) {
                    continue;
                }
                let Value::Object(encoding) = encoding_value.clone() else {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.{field}' is invalid. Received {}",
                            keygen_inspect_value(rt, &encoding_value)
                        ),
                    ));
                };
                let encoding_format = rt.object_get(encoding, "format");
                let valid_format = matches!(
                    &encoding_format,
                    Value::String(value) if matches!(
                        value.as_str(),
                        "pem" | "der" | "jwk" | "raw-public" | "raw-private" | "raw-seed"
                    )
                );
                if !valid_format {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.{field}.format' is invalid. Received {}",
                            keygen_inspect_value(rt, &encoding_format)
                        ),
                    ));
                }
                let format = value_string(Some(&encoding_format));

                if format == "jwk" && matches!(kind.as_str(), "dsa" | "rsa-pss" | "dh") {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_JWK_UNSUPPORTED_KEY_TYPE",
                        "Unsupported JWK Key Type.",
                    ));
                }

                let raw_format = matches!(
                    format.as_str(),
                    "raw-public" | "raw-private" | "raw-seed" | "jwk"
                );
                let encoding_type = rt.object_get(encoding, "type");
                if !raw_format && !matches!(encoding_type, Value::String(_)) {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.{field}.type' is invalid. Received {}",
                            keygen_inspect_value(rt, &encoding_type)
                        ),
                    ));
                }
                let encoding_type_name = value_string(Some(&encoding_type));

                let type_is_valid = if is_public {
                    matches!(encoding_type_name.as_str(), "pkcs1" | "spki")
                } else {
                    matches!(encoding_type_name.as_str(), "pkcs1" | "pkcs8" | "sec1")
                };
                if !raw_format && !type_is_valid {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.{field}.type' is invalid. Received {}",
                            keygen_inspect_value(rt, &encoding_type)
                        ),
                    ));
                }
                if !raw_format && encoding_type_name == "pkcs1" && kind != "rsa" {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                        "The selected key encoding pkcs1 can only be used for RSA keys.",
                    ));
                }
                if !raw_format && encoding_type_name == "sec1" && kind != "ec" {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                        "The selected key encoding sec1 can only be used for EC keys.",
                    ));
                }
                if !is_public
                    && format == "der"
                    && matches!(encoding_type_name.as_str(), "pkcs1" | "sec1")
                    && !matches!(rt.object_get(encoding, "cipher"), Value::Undefined)
                {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                        &format!(
                            "The selected key encoding {encoding_type_name} does not support encryption."
                        ),
                    ));
                }
                if !is_public {
                    let cipher = rt.object_get(encoding, "cipher");
                    if !matches!(cipher, Value::Undefined | Value::String(_)) {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_VALUE",
                            &format!(
                                "The property 'options.{field}.cipher' is invalid. Received {}",
                                keygen_inspect_value(rt, &cipher)
                            ),
                        ));
                    }
                    if let Value::String(cipher) = cipher {
                        if format == "der" && encoding_type_name != "pkcs8" {
                            return Err(coded_crypto_error(
                                rt,
                                "Error",
                                "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                                &format!(
                                    "The selected key encoding {encoding_type_name} does not support encryption."
                                ),
                            ));
                        }
                        if !cipher_supported(cipher.as_str()) {
                            return Err(unknown_cipher_error(rt));
                        }
                        let passphrase = rt.object_get(encoding, "passphrase");
                        let valid_passphrase = matches!(passphrase, Value::String(_))
                            || matches!(passphrase, Value::Object(id) if rt.typed_array_view_bytes(id).is_some() || rt.array_buffers.contains_key(&id));
                        if !valid_passphrase {
                            return Err(coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_VALUE",
                                &format!(
                                    "The property 'options.{field}.passphrase' is invalid. Received {}",
                                    keygen_inspect_value(rt, &passphrase)
                                ),
                            ));
                        }
                    }
                }
                if kind == "ec" && format == "jwk" {
                    let named_curve = value_string(Some(&rt.object_get(*options, "namedCurve")));
                    if !matches!(
                        named_curve.as_str(),
                        "prime256v1"
                            | "secp256r1"
                            | "p-256"
                            | "P-256"
                            | "secp256k1"
                            | "secp384r1"
                            | "p-384"
                            | "P-384"
                            | "secp521r1"
                            | "p-521"
                            | "P-521"
                    ) {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_JWK_UNSUPPORTED_CURVE",
                            &format!("Unsupported JWK EC curve: {named_curve}."),
                        ));
                    }
                }
                if !matches!(format.as_str(), "raw-public" | "raw-private" | "raw-seed") {
                    continue;
                }
                if matches!(kind.as_str(), "rsa" | "dsa" | "dh") {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                        "The selected key encoding is incompatible with the key type",
                    ));
                }
                if (is_public && matches!(format.as_str(), "raw-private" | "raw-seed"))
                    || (!is_public && format == "raw-public")
                {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.{field}.format' is invalid. Received '{format}'"
                        ),
                    ));
                }
                if !is_public && !matches!(rt.object_get(encoding, "cipher"), Value::Undefined) {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                        "The selected key encoding does not support encryption.",
                    ));
                }
            }
        }
        let modulus_len = match &opts {
            Value::Object(id) => {

                match rt.object_get(*id, "modulusLength") {
                    Value::Number(n)
                        if n.is_finite()
                            && n.fract() == 0.0
                            && n >= 0.0
                            && n <= u32::MAX as f64 =>
                    {
                        n as usize
                    }
                    Value::Number(n) if matches!(kind.as_str(), "rsa" | "rsa-pss" | "dsa") => {
                        let bound = if n.is_finite() && n.fract() != 0.0 {
                            "It must be an integer.".to_string()
                        } else {
                            "It must be >= 0 && <= 4294967295.".to_string()
                        };
                        return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!("The value of \"options.modulusLength\" is out of range. {bound} Received {}", crypto_number_display(n)),
                    ));
                    }
                    value if matches!(kind.as_str(), "rsa" | "rsa-pss" | "dsa") => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"options.modulusLength\" property must be of type number.{}",
                                invalid_arg_type_suffix(rt, Some(&value))
                            ),
                        ));
                    }
                    _ => 2048,
                }
            }
            _ => 2048,
        };
        let pub_exp = match &opts {
            Value::Object(id) => match rt.object_get(*id, "publicExponent") {
                Value::Undefined => 65537,
                Value::Number(n)
                    if n.is_finite() && n.fract() == 0.0 && n > 0.0 && n <= u32::MAX as f64 =>
                {
                    n as u64
                }
                Value::Number(n) if matches!(kind.as_str(), "rsa" | "rsa-pss") => {
                    return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!(
                            "The value of \"options.publicExponent\" is out of range. {} Received {}",
                            if n.is_finite() && n.fract() != 0.0 { "It must be an integer." } else { "It must be >= 0 && <= 4294967295." },
                            crypto_number_display(n)
                        ),
                    ))
                }
                value if matches!(kind.as_str(), "rsa" | "rsa-pss") => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options.publicExponent\" property must be of type number.{}",
                            invalid_arg_type_suffix(rt, Some(&value))
                        ),
                    ))
                }
                _ => 65537,
            },
            _ => 65537,
        };
        if kind == "ed25519" {
            let mut seed = vec![0u8; 32];
            let _ = rusty_web_crypto::get_random_values(&mut seed);
            let pubkey = rusty_web_crypto::ed25519_public_key(&seed);
            let (priv_pem, pub_pem) = ed25519_keypair_to_pem(&seed, &pubkey);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if kind == "ed448" {
            let mut seed = vec![0u8; 57];
            let _ = rusty_web_crypto::get_random_values(&mut seed);
            let pubkey = cached_ed448_public_key(&seed);
            let (priv_pem, pub_pem) = ed448_keypair_to_pem(&seed, &pubkey);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if let Some(params) = slh_params_of_name(&kind) {

            if let Value::Object(o) = &opts {
                if let Value::Object(enc) = rt.object_get(*o, "privateKeyEncoding") {
                    if value_string(Some(&rt.object_get(enc, "format"))) == "raw-seed" {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                            "The selected key encoding is incompatible with the key type",
                        ));
                    }
                }
            }
            let (mut sk, pk) = rusty_web_crypto::slh_dsa_keygen(&params)
                .map_err(|_| crypto_error("SLH-DSA key generation failed"))?;
            let priv_pem = slh_private_pem(&params, &sk);
            let pub_pem = slh_public_pem(&params, &pk);
            for byte in sk.iter_mut() {
                unsafe { std::ptr::write_volatile(byte, 0) };
            }
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if let Some(params) = mldsa_params_of_name(&kind) {

            if let Value::Object(o) = &opts {
                if let Value::Object(enc) = rt.object_get(*o, "privateKeyEncoding") {
                    if value_string(Some(&rt.object_get(enc, "format"))) == "raw-private" {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                            "The selected key encoding is incompatible with the key type",
                        ));
                    }
                }
            }
            let mut seed = vec![0u8; 32];
            fill_random(&mut seed)?;
            let (pk, _sk) = rusty_web_crypto::mldsa_keygen(params, &seed)
                .map_err(|_| crypto_error("ML-DSA key generation failed"))?;
            let priv_pem = mldsa_private_pem(params, &seed);
            let pub_pem = mldsa_public_pem(params, &pk);
            for byte in seed.iter_mut() {
                unsafe { std::ptr::write_volatile(byte, 0) };
            }
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if let Some(params) = match kind.as_str() {
            "ml-kem-512" => Some(rusty_web_crypto::ML_KEM_512),
            "ml-kem-768" => Some(rusty_web_crypto::ML_KEM_768),
            "ml-kem-1024" => Some(rusty_web_crypto::ML_KEM_1024),
            _ => None,
        } {

            if let Value::Object(o) = &opts {
                if let Value::Object(enc) = rt.object_get(*o, "privateKeyEncoding") {
                    if value_string(Some(&rt.object_get(enc, "format"))) == "raw-private" {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                            "The selected key encoding is incompatible with the key type",
                        ));
                    }
                }
            }

            let mut seed = vec![0u8; 64];
            fill_random(&mut seed)?;
            let (ek, _dk) = rusty_web_crypto::mlkem_keygen(params, &seed)
                .map_err(|_| crypto_error("ML-KEM key generation failed"))?;
            let priv_pem = mlkem_private_pem(params, &seed);
            let pub_pem = mlkem_public_pem(params, &ek);

            for byte in seed.iter_mut() {
                unsafe { std::ptr::write_volatile(byte, 0) };
            }
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if kind == "x25519" {
            let mut scalar = vec![0u8; 32];
            let _ = rusty_web_crypto::get_random_values(&mut scalar);

            let pubkey = rusty_web_crypto::x25519_base(&scalar);
            let (priv_pem, pub_pem) = x25519_keypair_to_pem(&scalar, &pubkey);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if kind == "x448" {
            let mut scalar = vec![0u8; 56];
            let _ = rusty_web_crypto::get_random_values(&mut scalar);
            let pubkey = rusty_web_crypto::x448_base(&scalar);
            let (priv_pem, pub_pem) = x448_keypair_to_pem(&scalar, &pubkey);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let d1 = Value::Object(new_object(rt));
            let d2 = Value::Object(new_object(rt));
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;

            if let Value::Object(private) = privv {
                rt.obj_mut(private)
                    .set_own_internal("__x448_public".into(), crypto_sval(&hex_encode(&pubkey)));
            }
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if kind == "dh" {
            let Value::Object(options) = opts else {
                return Err(crypto_error(
                    "generateKeyPairSync: dh options object required",
                ));
            };
            for (left, right) in [
                ("group", "prime"),
                ("group", "primeLength"),
                ("group", "generator"),
                ("prime", "primeLength"),
            ] {
                if !matches!(rt.object_get(options, left), Value::Undefined)
                    && !matches!(rt.object_get(options, right), Value::Undefined)
                {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INCOMPATIBLE_OPTION_PAIR",
                        &format!(
                            "Option \"{left}\" cannot be used in combination with option \"{right}\""
                        ),
                    ));
                }
            }

            for (name, expected) in [
                ("group", "of type string"),
                ("prime", "an instance of Buffer, TypedArray, or DataView"),
                ("primeLength", "of type number"),
                ("generator", "of type number"),
            ] {
                let value = rt.object_get(options, name);
                let ok = match (&value, name) {
                    (Value::Undefined, _) => true,
                    (Value::String(_), "group") => true,
                    (Value::Number(_), "primeLength" | "generator") => true,
                    (Value::Object(id), "prime") => {
                        rt.obj(*id).is_buffer || rt.typed_array_view_bytes(*id).is_some()
                    }
                    _ => false,
                };
                if !ok {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options.{name}\" property must be {expected}.{}",
                            invalid_arg_type_suffix(rt, Some(&value))
                        ),
                    ));
                }
            }
            for name in ["primeLength", "generator"] {
                if let Value::Number(n) = rt.object_get(options, name) {
                    if !(n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n <= i32::MAX as f64) {
                        return Err(coded_crypto_error(
                            rt,
                            "RangeError",
                            "ERR_OUT_OF_RANGE",
                            &format!(
                                "The value of \"options.{name}\" is out of range. {} Received {}",
                                if n.is_finite() && n.fract() != 0.0 {
                                    "It must be an integer."
                                } else {
                                    "It must be >= 0 && <= 2147483647."
                                },
                                crypto_number_display(n)
                            ),
                        ));
                    }
                }
            }
            if ["group", "prime", "primeLength"]
                .iter()
                .all(|name| matches!(rt.object_get(options, name), Value::Undefined))
            {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_MISSING_OPTION",
                    "At least one of the group, prime, or primeLength options is required",
                ));
            }
            let params = match rt.object_get(options, "group") {
                Value::String(group) => match dh_named_group(group.as_str()) {
                    Some((p, g)) => (hex_decode(p), hex_decode(g)),
                    None => {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_UNKNOWN_DH_GROUP",
                            "Unknown DH group",
                        ))
                    }
                },
                _ => {
                    let prime = rt.object_get(options, "prime");
                    let p = extract_bytes(rt, &prime);
                    if p.is_empty() {
                        return Err(crypto_error(
                            "generateKeyPairSync: dh group or prime required",
                        ));
                    }
                    let g = match rt.object_get(options, "generator") {
                        Value::Number(value) if value.is_finite() && value >= 2.0 => {
                            let mut bytes = (value as u64).to_be_bytes().to_vec();
                            while bytes.len() > 1 && bytes[0] == 0 {
                                bytes.remove(0);
                            }
                            bytes
                        }
                        value @ Value::Object(_) => extract_bytes(rt, &value),
                        _ => vec![2],
                    };
                    if g.is_empty() {
                        return Err(crypto_error("generateKeyPairSync: dh generator required"));
                    }
                    (p, g)
                }
            };
            let private = dh_random_private(&params.0);
            let public = dh_mod_pow(&params.1, &private, &params.0);
            let (priv_pem, pub_pem) = dh_keypair_to_pem(&params, &private, &public);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let public_details = Value::Object(new_object(rt));
            let private_details = Value::Object(new_object(rt));
            let pubv = keypair_result_value(
                rt,
                &Value::Object(options),
                "publicKeyEncoding",
                &pub_pem,
                "public",
                public_details,
            )?;
            let privv = keypair_result_value(
                rt,
                &Value::Object(options),
                "privateKeyEncoding",
                &priv_pem,
                "private",
                private_details,
            )?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if kind == "dsa" {
            let Value::Object(options) = opts else {
                return Err(crypto_error(
                    "generateKeyPairSync: dsa options object required",
                ));
            };
            let divisor_len = match rt.object_get(options, "divisorLength") {

                Value::Undefined | Value::Null => 224,
                Value::Number(n)
                    if n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n <= i32::MAX as f64 =>
                {
                    n as usize
                }
                Value::Number(n) => {
                    return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!(
                        "The value of \"options.divisorLength\" is out of range. {} Received {}",
                        if n.is_finite() && n.fract() != 0.0 {
                            "It must be an integer."
                        } else {
                            "It must be >= 0 && <= 2147483647."
                        },
                        crypto_number_display(n)
                    ),
                    ))
                }
                value => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options.divisorLength\" property must be of type number.{}",
                            invalid_arg_type_suffix(rt, Some(&value))
                        ),
                    ))
                }
            };
            if modulus_len < 512 || divisor_len >= modulus_len {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    "DSA modulusLength and divisorLength are incompatible",
                ));
            }
            let (p, q, g, x, y) = rusty_web_crypto::dsa_generate_keypair(modulus_len, divisor_len)
                .map_err(|error| crypto_error(format!("generateKeyPairSync: {error}")))?;
            let (priv_pem, pub_pem) = dsa_keypair_to_pem(&p, &q, &g, &x, &y);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let public_details = dsa_key_details(rt, modulus_len, divisor_len);
            let pubv = keypair_result_value(
                rt,
                &Value::Object(options),
                "publicKeyEncoding",
                &pub_pem,
                "public",
                public_details,
            )?;
            let private_encoding = rt.object_get(options, "privateKeyEncoding");
            let privv = if let Value::Object(encoding) = private_encoding {
                let format = value_string(Some(&rt.object_get(encoding, "format")));
                let key_type = value_string(Some(&rt.object_get(encoding, "type")));
                let cipher = value_string(Some(&rt.object_get(encoding, "cipher")));
                if format == "der" && key_type == "pkcs8" && !cipher.is_empty() {
                    let private_der = dsa_private_key_to_pkcs8_der(&priv_pem).ok_or_else(|| {
                        crypto_error("generateKeyPairSync: could not encode DSA PKCS#8")
                    })?;
                    let passphrase = extract_bytes(rt, &rt.object_get(encoding, "passphrase"));
                    let encrypted =
                        encrypt_pkcs8_private_key(rt, &private_der, &passphrase, &cipher)?;
                    make_buffer(rt, &encrypted)
                } else {
                    let private_details = dsa_key_details(rt, modulus_len, divisor_len);
                    keypair_result_value(
                        rt,
                        &Value::Object(options),
                        "privateKeyEncoding",
                        &priv_pem,
                        "private",
                        private_details,
                    )?
                }
            } else {
                let private_details = dsa_key_details(rt, modulus_len, divisor_len);
                keypair_result_value(
                    rt,
                    &Value::Object(options),
                    "privateKeyEncoding",
                    &priv_pem,
                    "private",
                    private_details,
                )?
            };
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if kind == "ec" {
            let curve = match &opts {
                Value::Object(id) => match rt.object_get(*id, "namedCurve") {
                    Value::String(value) => value.as_str().to_ascii_lowercase(),
                    value => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"options.namedCurve\" property must be of type string.{}",
                                invalid_arg_type_suffix(rt, Some(&value))
                            ),
                        ));
                    }
                },
                _ => unreachable!("EC options were admitted by the keygen mouth"),
            };
            let curve = match curve.as_str() {
                "prime256v1" | "secp256r1" | "p-256" => rusty_web_crypto::curve_p256(),
                "secp256k1" => rusty_web_crypto::curve_secp256k1(),
                "secp224r1" | "p-224" => rusty_web_crypto::curve_secp224r1(),
                "secp384r1" | "p-384" => rusty_web_crypto::curve_p384(),
                "secp521r1" | "p-521" => rusty_web_crypto::curve_p521(),
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_CRYPTO_INVALID_CURVE",
                        "Invalid EC curve name",
                    ));
                }
            };
            let d = ecdh_gen_scalar_curve(&curve);
            let point = ecdh_pubkey_curve(&curve, &d);
            let width = curve.coord_bytes;
            let (priv_pem, pub_pem) =
                ec_keypair_to_pem_curve(&curve, &d, &point[1..1 + width], &point[1 + width..]);
            let result = new_object(rt);
            let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
            let detail_name = match curve.coord_bytes {
                28 => "secp224r1",
                32 => "prime256v1",
                48 => "secp384r1",
                66 => "secp521r1",
                _ => unreachable!(),
            };
            let d1 = ec_key_details(rt, detail_name);
            let d2 = ec_key_details(rt, detail_name);
            let pubv =
                keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
            let privv =
                keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
            rt.object_set(result, "publicKey".into(), pubv);
            rt.object_set(result, "privateKey".into(), privv);
            return Ok(Value::Object(result));
        }
        if !matches!(kind.as_str(), "rsa" | "rsa-pss") {
            return Err(crypto_error(
                "generateKeyPairSync: 'rsa'/'ec'/'ed25519'/'x25519'/'dh'/'dsa' supported",
            ));
        }
        if modulus_len < 512 {
            return Err(crypto_error(
                "generateKeyPairSync: rsa modulusLength must be at least 512",
            ));
        }

        if pub_exp < 3 || pub_exp % 2 == 0 {
            return Err(openssl_error(
                rt,
                "error:020000B2:rsa routines::pub exponent out of range",
                "rsa routines",
                "pub exponent out of range",
                "ERR_OSSL_RSA_PUB_EXPONENT_OUT_OF_RANGE",
            ));
        }
        let pss_parameters = if kind == "rsa-pss" {
            let option = |name: &str| match &opts {
                Value::Object(id) => rt.object_get(*id, name),
                _ => Value::Undefined,
            };
            let hash = match option("hashAlgorithm") {
                Value::Undefined => None,
                value @ (Value::Number(_) | Value::Boolean(_) | Value::Null | Value::Object(_)) => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options.hashAlgorithm\" property must be of type string.{}",
                            invalid_arg_type_suffix(rt, Some(&value))
                        ),
                    ))
                }
                Value::String(value) if pss_digest_oid(value.as_str()).is_some() => {
                    Some(value.as_str().to_ascii_lowercase())
                }
                Value::String(value) => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_CRYPTO_INVALID_DIGEST",
                        &format!("Invalid digest: {}", value.as_str()),
                    ))
                }
                value => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.hashAlgorithm' is invalid. Received {}",
                            keygen_inspect_value(rt, &value)
                        ),
                    ))
                }
            };
            let mgf_hash = match option("mgf1HashAlgorithm") {
                Value::Undefined => hash.clone(),
                Value::String(value) if pss_digest_oid(value.as_str()).is_some() => {
                    Some(value.as_str().to_ascii_lowercase())
                }
                Value::String(value) => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_CRYPTO_INVALID_DIGEST",
                        &format!("Invalid MGF1 digest: {}", value.as_str()),
                    ))
                }
                value @ (Value::Number(_) | Value::Boolean(_) | Value::Null | Value::Object(_)) => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options.mgf1HashAlgorithm\" property must be of type string.{}",
                            invalid_arg_type_suffix(rt, Some(&value))
                        ),
                    ))
                }
                value => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.mgf1HashAlgorithm' is invalid. Received {}",
                            keygen_inspect_value(rt, &value)
                        ),
                    ))
                }
            };
            let salt_length = match option("saltLength") {
                Value::Undefined => hash.as_deref().and_then(pss_digest_len),
                Value::Number(value)
                    if value.is_finite()
                        && value.fract() == 0.0
                        && (0.0..=i32::MAX as f64).contains(&value) =>
                {
                    Some(value as usize)
                }
                Value::Number(value) => return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"options.saltLength\" is out of range. It must be >= 0 && <= 2147483647. Received {}", out_of_range_display(value)
                    ),
                )),
                value => return Err(coded_crypto_error(
                    rt, "TypeError", "ERR_INVALID_ARG_VALUE",
                    &format!("The property 'options.saltLength' is invalid. Received {}", keygen_inspect_value(rt, &value)),
                )),
            };
            Some((hash, mgf_hash, salt_length))
        } else {
            None
        };
        let mut e_bytes = pub_exp.to_be_bytes().to_vec();
        while e_bytes.len() > 1 && e_bytes[0] == 0 {
            e_bytes.remove(0);
        }
        let e_big = rusty_web_crypto::BigUInt::from_be_bytes(&e_bytes);
        let (n, e, d, pp, q, dp, dq, qinv) =
            rusty_web_crypto::rsa_generate_keypair_crt(modulus_len, &e_big)
                .map_err(|err| crypto_error(format!("generateKeyPairSync: {err}")))?;
        let (priv_pem, pub_pem) = match pss_parameters {
            Some((hash, mgf_hash, salt_length)) => rsa_pss_keypair_to_pem(
                &n,
                &e,
                &d,
                &pp,
                &q,
                &dp,
                &dq,
                &qinv,
                hash.as_deref(),
                mgf_hash.as_deref(),
                salt_length,
            )
            .ok_or_else(|| crypto_error("generateKeyPairSync: unsupported RSA-PSS digest"))?,
            None => rsa_keypair_to_pem(&n, &e, &d, &pp, &q, &dp, &dq, &qinv),
        };
        let result = new_object(rt);
        let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
        let d1 = rsa_key_details(rt, modulus_len, pub_exp);
        let d2 = rsa_key_details(rt, modulus_len, pub_exp);
        let pubv = keypair_result_value(rt, &opts, "publicKeyEncoding", &pub_pem, "public", d1)?;
        let privv =
            keypair_result_value(rt, &opts, "privateKeyEncoding", &priv_pem, "private", d2)?;
        rt.object_set(result, "publicKey".into(), pubv);
        rt.object_set(result, "privateKey".into(), privv);
        Ok(Value::Object(result))
    });

    register_method(rt, crypto, "diffieHellman", |rt, args| {
        require_object_arg(rt, args.first(), "options")?;
        let callback = args.get(1).cloned();
        if let Some(callback) = callback.as_ref() {
            if !rt.is_callable(callback) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"callback\" argument must be of type function.{}",
                        invalid_arg_type_suffix(rt, Some(callback))
                    ),
                ));
            }
        }
        let opts =
            match args.first() {
                Some(Value::Object(id)) => *id,
                _ => return Err(crypto_error(
                    "crypto.diffieHellman: options object with {privateKey, publicKey} required",
                )),
            };
        let priv_v = rt.object_get(opts, "privateKey");
        let pub_v = rt.object_get(opts, "publicKey");
        let cached_x448_public = match &pub_v {
            Value::Object(id) => match rt.object_get(*id, "__x448_public") {
                Value::String(value) => Some(hex_decode(value.as_str())),
                _ => None,
            },
            _ => None,
        };

        require_key_object_type(rt, &priv_v, &["private"])?;
        require_key_object_type(rt, &pub_v, &["private", "public"])?;

        require_key_carrier_encoding(rt, &priv_v, "options.privateKey", true)?;
        let priv_pem = agreement_key_pem(rt, &priv_v, "options.privateKey", true)?;
        validate_key_carrier_decode(rt, &priv_v, &priv_pem)?;
        require_key_carrier_encoding(rt, &pub_v, "options.publicKey", false)?;
        let pub_pem = agreement_key_pem(rt, &pub_v, "options.publicKey", false)?;
        validate_key_carrier_decode(rt, &pub_v, &pub_pem)?;

        let outcome = (|| {
            match key_alg_oid(&priv_pem).as_deref() {
                Some(o) if o == X25519_OID => {
                    let scalar = parse_ed25519_priv(&priv_pem).ok_or_else(|| {
                        crypto_error("crypto.diffieHellman: X25519 private key parse failed")
                    })?;
                    let peer = parse_ed25519_pub(&pub_pem)
                        .or_else(|| {
                            parse_ed25519_priv(&pub_pem)
                                .map(|private| rusty_web_crypto::x25519_base(&private))
                        })
                        .ok_or_else(|| {
                            crypto_error("crypto.diffieHellman: X25519 public key parse failed")
                        })?;
                    let secret = rusty_web_crypto::x25519(&scalar, &peer);
                    if secret.iter().all(|byte| *byte == 0) {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_OSSL_FAILED_DURING_DERIVATION",
                            "error:1C8000A4:Provider routines::failed during derivation",
                        ));
                    }
                    Ok(make_buffer(rt, &secret))
                }
                Some(o) if o == X448_OID => {
                    let scalar = parse_ed25519_priv(&priv_pem).ok_or_else(|| {
                        crypto_error("crypto.diffieHellman: X448 private key parse failed")
                    })?;
                    if key_alg_oid(&pub_pem).as_deref() != Some(&X448_OID) {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_INCOMPATIBLE_KEY",
                            "Incompatible key types for Diffie-Hellman",
                        ));
                    }
                    let peer = parse_ed25519_pub(&pub_pem)
                        .or(cached_x448_public)
                        .or_else(|| {
                            parse_ed25519_priv(&pub_pem)
                                .map(|private| rusty_web_crypto::x448_base(&private))
                        })
                        .ok_or_else(|| {
                            crypto_error("crypto.diffieHellman: X448 public key parse failed")
                        })?;
                    Ok(make_buffer(rt, &rusty_web_crypto::x448(&scalar, &peer)))
                }
                Some(o) if o == EC_PUBKEY_OID => {

                    let d = parse_ec_private_key(&priv_pem)
                        .map(|(_, scalar)| scalar)
                        .ok_or_else(|| {
                            crypto_error(
                                "crypto.diffieHellman: EC private key parse failed (P-256 only)",
                            )
                        })?;
                    if key_alg_oid(&pub_pem).as_deref() != Some(&EC_PUBKEY_OID) {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_INCOMPATIBLE_KEY",
                            "Incompatible key types for Diffie-Hellman",
                        ));
                    }

                    let (public_curve, x, y) = parse_ec_public_key(&pub_pem)
                        .or_else(|| {
                            let (curve, scalar) = parse_ec_private_key(&pub_pem)?;
                            Some({
                                let width = curve.coord_bytes;
                                let point = ecdh_pubkey_curve(&curve, &scalar);
                                (
                                    curve,
                                    point[1..1 + width].to_vec(),
                                    point[1 + width..].to_vec(),
                                )
                            })
                        })
                        .ok_or_else(|| {
                            crypto_error(
                                "crypto.diffieHellman: EC public key parse failed (P-256 only)",
                            )
                        })?;
                    if public_curve.coord_bytes != 32 {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_OSSL_MISMATCHING_DOMAIN_PARAMETERS",
                            "error:1C8000CB:Provider routines::mismatching domain parameters",
                        ));
                    }
                    let secret =
                        rusty_web_crypto::ecdh(&rusty_web_crypto::curve_p256(), &d, &x, &y)
                            .map_err(|e| crypto_error(format!("crypto.diffieHellman: {e}")))?;
                    Ok(make_buffer(rt, &secret))
                }
                Some(o) if o == DH_OID => {
                    let (private_params, private) =
                        parse_dh_private_key(&priv_pem).ok_or_else(|| {
                            crypto_error("crypto.diffieHellman: DH private key parse failed")
                        })?;

                    let (public_params, public) = parse_dh_public_key(&pub_pem)
                        .or_else(|| {
                            parse_dh_private_key(&pub_pem).map(|(params, scalar)| {
                                let value = dh_mod_pow(&params.1, &scalar, &params.0);
                                (params, value)
                            })
                        })
                        .ok_or_else(|| {
                            crypto_error("crypto.diffieHellman: DH public key parse failed")
                        })?;
                    if private_params != public_params {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_OSSL_MISMATCHING_DOMAIN_PARAMETERS",
                            "error:1C8000CB:Provider routines::mismatching domain parameters",
                        ));
                    }
                    let secret = dh_mod_pow(&public, &private, &private_params.0);
                    Ok(make_buffer(rt, &secret))
                }
                _ => Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY",
                    "Incompatible key types for Diffie-Hellman",
                )),
            }
        })();
        if let Some(callback) = callback {
            enqueue_crypto_callback(rt, "crypto.diffieHellman callback", callback, outcome);
            Ok(Value::Undefined)
        } else {
            outcome
        }
    });

    fn enqueue_eddsa_callback_job(
        rt: &mut Runtime,
        name: &str,
        args: &[Value],
        callback: Value,
    ) -> Result<bool, RuntimeError> {
        let digest = value_string(args.first());
        if !digest.is_empty() {
            return Ok(false);
        }
        let data = signing_data_bytes(rt, args.get(1))?;
        let key = args.get(2).cloned().unwrap_or(Value::Undefined);
        let context = eddsa_context(rt, &key)?;
        let Some(pem) = key_as_pem(rt, &key) else {
            return Ok(false);
        };
        let oid = key_alg_oid(&pem);
        let is_ed25519 = oid.as_deref() == Some(&ED25519_OID);
        let is_ed448 = oid.as_deref() == Some(&ED448_OID);
        if !is_ed25519 && !is_ed448 {
            return Ok(false);
        }

        let result = if name == "sign" {
            if is_ed25519 {
                let Some(seed) = parse_ed25519_priv(&pem).filter(|seed| seed.len() == 32) else {
                    return Ok(false);
                };
                AsyncCryptoJob::SignEd25519 {
                    seed,
                    data,
                    context,
                }
            } else {
                let Some(seed) = parse_ed25519_priv(&pem).filter(|seed| seed.len() == 57) else {
                    return Ok(false);
                };
                let public_key = cached_ed448_public_key(&seed);
                AsyncCryptoJob::SignEd448 {
                    seed,
                    public_key,
                    data,
                    context,
                }
            }
        } else {
            let signature = args.get(3).cloned().unwrap_or(Value::Undefined);
            let signature_valid = matches!(signature, Value::String(_))
                || matches!(signature, Value::Object(id) if rt.obj(id).is_buffer || rt.typed_array_view_bytes(id).is_some());
            if !signature_valid {
                return Ok(false);
            }
            let signature = extract_bytes(rt, &signature);
            let pem = certificate_public_key_pem(&pem).unwrap_or(pem);
            if is_ed25519 {
                let Some(public_key) = parse_ed25519_pub(&pem).or_else(|| {
                    parse_ed25519_priv(&pem)
                        .filter(|seed| seed.len() == 32)
                        .map(|seed| rusty_web_crypto::ed25519_public_key(&seed))
                }) else {
                    return Ok(false);
                };
                AsyncCryptoJob::VerifyEd25519 {
                    public_key,
                    data,
                    signature,
                    context,
                }
            } else {
                let Some(public_key) = parse_ed25519_pub(&pem)
                    .filter(|key| key.len() == 57)
                    .or_else(|| {
                        parse_ed25519_priv(&pem)
                            .filter(|seed| seed.len() == 57)
                            .map(|seed| cached_ed448_public_key(&seed))
                    })
                else {
                    return Ok(false);
                };
                AsyncCryptoJob::VerifyEd448 {
                    public_key,
                    data,
                    signature,
                    context,
                }
            }
        };

        let (tx, rx) = std::sync::mpsc::channel();
        let wake = rt.agent_wake_handle();
        std::thread::spawn(move || {
            let _ = tx.send(result.run());
            let (lock, cv) = &*wake;
            if let Ok(mut generation) = lock.lock() {
                *generation = generation.wrapping_add(1);
                cv.notify_all();
            }
        });
        let domain = active_domain(rt);
        let root_key = next_async_crypto_root_key();
        let mut roots = vec![callback.clone()];
        if let Value::Object(domain_id) = &domain {
            roots.push(Value::Object(*domain_id));
        }
        rt.retain_host_roots(root_key.clone(), roots);
        PENDING_ASYNC_CRYPTO.with(|pending| {
            pending.borrow_mut().push(PendingAsyncCrypto {
                agent_id: rt.agent_id(),
                rx,
                callback,
                domain,
                root_key,
            });
        });
        Ok(true)
    }

    register_method(rt, crypto, "sign", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 2)?;
        let args = converted_args.as_slice();
        let digest = value_string(args.first());
        if !digest.is_empty() && !sign_digest_supported(&digest) {
            return Err(invalid_digest_error_msg(rt, "Invalid digest"));
        }
        let data = signing_data_bytes(rt, args.get(1))?;
        let key = args.get(2).cloned().unwrap_or(Value::Undefined);
        let context = eddsa_context(rt, &key)?;
        let ieee_p1363 = wants_ieee_p1363(rt, &key);

        if let Some(pem) = key_as_pem(rt, &key) {

            if let Some((message, library, reason, code)) = key_pem_malformed(&pem) {
                return Err(openssl_error(rt, message, library, reason, code));
            }
            let key_oid = key_alg_oid(&pem);
            if !context.is_empty()
                && !matches!(key_oid.as_deref(), Some(o) if o == ED25519_OID || o == ED448_OID)
                && !key_type_of(&pem).starts_with("ml-dsa-")
                && !key_type_of(&pem).starts_with("slh-dsa-")
            {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_OPERATION_FAILED",
                    "Context parameter is unsupported",
                ));
            }
            if pqc_persona() && key_type_of(&pem).starts_with("slh-dsa-") {

                ed25519_reject_digest(rt, args.first())?;
                let (params, sk) = parse_slh_priv(&pem)
                    .ok_or_else(|| crypto_error("sign: SLH-DSA private key required"))?;
                let sig = rusty_web_crypto::slh_dsa_sign(&params, &sk, &data, &context, false)
                    .map_err(|e| crypto_error(format!("sign: {e}")))?;
                return Ok(make_buffer(rt, &sig));
            }
            if pqc_persona() && key_type_of(&pem).starts_with("ml-dsa-") {

                ed25519_reject_digest(rt, args.first())?;
                let (params, _, sk, _) = parse_mldsa_priv(&pem)
                    .ok_or_else(|| crypto_error("sign: ML-DSA private key required"))?;
                let sig = rusty_web_crypto::mldsa_sign(params, &sk, &data, &context, None)
                    .map_err(|e| crypto_error(format!("sign: ML-DSA {e:?}")))?;
                return Ok(make_buffer(rt, &sig));
            }
            if key_oid.as_deref() == Some(&ED25519_OID) {

                ed25519_reject_digest(rt, args.first())?;
                let seed = parse_ed25519_priv(&pem)
                    .ok_or_else(|| crypto_error("sign: Ed25519 key parse failed"))?;
                return Ok(make_buffer(
                    rt,
                    &rusty_web_crypto::ed25519_sign_with_context(&seed, &data, &context),
                ));
            }
            if key_oid.as_deref() == Some(&ED448_OID) {
                ed25519_reject_digest(rt, args.first())?;
                let seed = parse_ed25519_priv(&pem)
                    .filter(|seed| seed.len() == 57)
                    .ok_or_else(|| crypto_error("sign: Ed448 key parse failed"))?;
                let public_key = cached_ed448_public_key(&seed);
                return Ok(make_buffer(
                    rt,
                    &rusty_web_crypto::ed448_sign_with_context_and_public_key(
                        &seed,
                        &data,
                        &context,
                        &public_key,
                        &|input, len| shake(input, 136, len),
                    ),
                ));
            }
            if let Ok((n, d)) = rusty_tls::parse_rsa_private_key_pem(&pem) {
                reject_rsa_encryption_padding(rt, &key)?;
                let dg = if digest.is_empty() {
                    "sha256".to_string()
                } else {
                    digest.clone()
                };
                if is_pss_padding(rt, &key) {

                    let (hash_fn, hlen, _) = digest_fn_and_len(&dg)?;
                    let slen = pss_salt_len(rt, &key, &n, hlen);
                    let mut salt = vec![0u8; slen];
                    fill_random(&mut salt)?;
                    let sig = rusty_web_crypto::rsa_pss_sign(&n, &d, &data, &salt, hash_fn, hlen)
                        .map_err(|e| crypto_error(format!("sign: {e}")))?;
                    return Ok(make_buffer(rt, &sig));
                }
                let (h, hn) = sign_digest(&dg, &data);
                let sig = rusty_web_crypto::rsa_pkcs1_v15_sign(&n, &d, &h, &hn).map_err(|e| {
                    if e.contains("intended encoded message length too short") {
                        coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_OSSL_RSA_DIGEST_TOO_BIG_FOR_RSA_KEY",
                            "error:02000070:rsa routines::digest too big for rsa key",
                        )
                    } else {
                        crypto_error(format!("sign: {e}"))
                    }
                })?;
                return Ok(make_buffer(rt, &sig));
            }
            if let Some(((p, q, g), _y, x)) = parse_dsa_private_key(&pem) {
                let (hash, _) = sign_digest(&digest, &data);
                let raw = rusty_web_crypto::dsa_sign(&p, &q, &g, &x, &hash)
                    .map_err(|e| crypto_error(format!("sign: {e}")))?;
                let out = if ieee_p1363 {
                    raw
                } else {
                    ecdsa_raw_to_der_width(&raw, q.len())
                };
                return Ok(make_buffer(rt, &out));
            }
            if let Some((curve, d)) = parse_ec_private_key(&pem) {
                let (hash, _) = sign_digest(&digest, &data);
                let raw = rusty_web_crypto::ecdsa_sign_deterministic(&curve, &d, &hash)
                    .map_err(|e| crypto_error(format!("sign: {e}")))?;

                let out = if ieee_p1363 {
                    raw
                } else {
                    ecdsa_raw_to_der_width(&raw, curve.coord_bytes)
                };
                return Ok(make_buffer(rt, &out));
            }
        }
        let is_rsa = match &key {
            Value::Object(id) => !matches!(rt.object_get(*id, "n"), Value::Undefined),
            _ => false,
        };
        if is_rsa {
            reject_rsa_encryption_padding(rt, &key)?;
            let pss = match &key {
                Value::Object(id) => value_string(Some(&rt.object_get(*id, "padding")))
                    .to_ascii_lowercase()
                    .contains("pss"),
                _ => false,
            };
            let sig = rsa_sign(rt, &digest, &data, &key, pss)?;
            return Ok(make_buffer(rt, &sig));
        }
        let d = key_bytes(rt, &key, "d");
        if d.is_empty() {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"key\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, or KeyObject.{}",
                    invalid_arg_type_suffix(rt, Some(&key))
                ),
            ));
        }
        let hash = digest_bytes(&digest, &data);
        let sig =
            rusty_web_crypto::ecdsa_sign_deterministic(&rusty_web_crypto::curve_p256(), &d, &hash)
                .map_err(|e| crypto_error(format!("node:crypto sign: {e}")))?;
        Ok(make_buffer(rt, &sig))
    });
    register_method(rt, crypto, "verify", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 2)?;
        let args = converted_args.as_slice();

        let digest = value_string(args.first());
        if !digest.is_empty() && !sign_digest_supported(&digest) {
            return Err(invalid_digest_error_msg(rt, "Invalid digest"));
        }
        let data = signing_data_bytes(rt, args.get(1))?;
        let key = args.get(2).cloned().unwrap_or(Value::Undefined);
        let context = eddsa_context(rt, &key)?;
        let ieee_p1363 = wants_ieee_p1363(rt, &key);
        let signature = args.get(3).unwrap_or(&Value::Undefined);
        let signature_valid = match signature {
            Value::String(_) => true,
            Value::Object(id) => rt.obj(*id).is_buffer || rt.typed_array_view_bytes(*id).is_some(),
            _ => false,
        };
        if !signature_valid {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"signature\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, or DataView.{}",
                    invalid_arg_type_suffix(rt, Some(signature))
                ),
            ));
        }
        let sig = extract_bytes(rt, signature);
        if let Some(pem) = key_as_pem(rt, &key) {

            if let Some((message, library, reason, code)) = key_pem_malformed(&pem) {
                return Err(openssl_error(rt, message, library, reason, code));
            }
            let pem = certificate_public_key_pem(&pem).unwrap_or(pem);
            let key_oid = key_alg_oid(&pem);
            if !context.is_empty()
                && !matches!(key_oid.as_deref(), Some(o) if o == ED25519_OID || o == ED448_OID)
                && !key_type_of(&pem).starts_with("ml-dsa-")
                && !key_type_of(&pem).starts_with("slh-dsa-")
            {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_OPERATION_FAILED",
                    "Context parameter is unsupported",
                ));
            }
            if pqc_persona() && key_type_of(&pem).starts_with("slh-dsa-") {
                ed25519_reject_digest(rt, args.first())?;
                let (params, pk) = slh_public_key(&pem)
                    .ok_or_else(|| crypto_error("verify: SLH-DSA key parse failed"))?;
                return Ok(Value::Boolean(rusty_web_crypto::slh_dsa_verify(
                    &params, &pk, &data, &sig, &context,
                )));
            }
            if pqc_persona() && key_type_of(&pem).starts_with("ml-dsa-") {
                ed25519_reject_digest(rt, args.first())?;
                let (params, pk) = mldsa_public_key(&pem)
                    .ok_or_else(|| crypto_error("verify: ML-DSA key parse failed"))?;
                return Ok(Value::Boolean(rusty_web_crypto::mldsa_verify(
                    params, &pk, &data, &context, &sig,
                )));
            }
            if key_oid.as_deref() == Some(&ED25519_OID) {

                ed25519_reject_digest(rt, args.first())?;
                let pk = parse_ed25519_pub(&pem)
                    .or_else(|| {
                        parse_ed25519_priv(&pem)
                            .filter(|seed| seed.len() == 32)
                            .map(|seed| rusty_web_crypto::ed25519_public_key(&seed))
                    })
                    .ok_or_else(|| crypto_error("verify: Ed25519 key parse failed"))?;
                return Ok(Value::Boolean(
                    rusty_web_crypto::ed25519_verify_with_context(&pk, &data, &sig, &context),
                ));
            }
            if key_oid.as_deref() == Some(&ED448_OID) {
                ed25519_reject_digest(rt, args.first())?;
                let pk = parse_ed25519_pub(&pem)
                    .filter(|pk| pk.len() == 57)
                    .or_else(|| {
                        parse_ed25519_priv(&pem)
                            .filter(|seed| seed.len() == 57)
                            .map(|seed| {
                                rusty_web_crypto::ed448_public_key(&seed, &|input, len| {
                                    shake(input, 136, len)
                                })
                            })
                    })
                    .ok_or_else(|| crypto_error("verify: Ed448 key parse failed"))?;
                return Ok(Value::Boolean(rusty_web_crypto::ed448_verify_with_context(
                    &pk,
                    &data,
                    &sig,
                    &context,
                    &|input, len| shake(input, 136, len),
                )));
            }
            if let Some((n, e)) = (!is_dsa_key_pem(&pem))
                .then(|| {
                    parse_rsa_priv(&pem)
                        .map(|facts| (facts[0].clone(), facts[1].clone()))
                        .or_else(|| parse_rsa_pub(&pem))
                })
                .flatten()
            {
                let dg = if digest.is_empty() {
                    "sha256".to_string()
                } else {
                    digest.clone()
                };
                if is_pss_padding(rt, &key) {
                    let (hash_fn, hlen, _) = digest_fn_and_len(&dg)?;
                    if pss_salt_is_auto(rt, &key) {
                        return Ok(Value::Boolean(
                            rusty_web_crypto::rsa_pss_verify_auto(
                                &n, &e, &data, &sig, hash_fn, hlen,
                            )
                            .is_ok(),
                        ));
                    }
                    let slen = pss_salt_len(rt, &key, &n, hlen);
                    return Ok(Value::Boolean(
                        rusty_web_crypto::rsa_pss_verify(&n, &e, &data, &sig, slen, hash_fn, hlen)
                            .is_ok(),
                    ));
                }
                let (h, hn) = sign_digest(&dg, &data);
                return Ok(Value::Boolean(
                    rusty_web_crypto::rsa_pkcs1_v15_verify(&n, &e, &h, &sig, &hn).is_ok(),
                ));
            }
            let dsa_public = parse_dsa_public_key(&pem).or_else(|| {
                let ((p, q, g), y, _x) = parse_dsa_private_key(&pem)?;
                Some(((p, q, g), y))
            });
            if let Some(((p, q, g), y)) = dsa_public {
                let raw = if ieee_p1363 {
                    Some(sig.clone())
                } else {
                    ecdsa_der_to_raw_width(&sig, q.len())
                };
                return Ok(Value::Boolean(match raw {
                    Some(raw) => {
                        let (hash, _) = sign_digest(&digest, &data);
                        rusty_web_crypto::dsa_verify(&p, &q, &g, &y, &hash, &raw).is_ok()
                    }
                    None => false,
                }));
            }
            let ec_public_key = parse_ec_public_key(&pem).or_else(|| {
                let (curve, scalar) = parse_ec_private_key(&pem)?;
                let point = ecdh_pubkey_curve(&curve, &scalar);
                let width = curve.coord_bytes;
                (point.len() == 1 + 2 * width && point[0] == 0x04).then(|| {
                    (
                        curve,
                        point[1..1 + width].to_vec(),
                        point[1 + width..].to_vec(),
                    )
                })
            });
            if let Some((curve, x, y)) = ec_public_key {

                let raw = if ieee_p1363 {
                    Some(sig.clone())
                } else {
                    ecdsa_der_to_raw_width(&sig, curve.coord_bytes)
                };
                return Ok(Value::Boolean(match raw {
                    Some(raw) => {
                        let (hash, _) = sign_digest(&digest, &data);
                        rusty_web_crypto::ecdsa_verify(&curve, &x, &y, &hash, &raw).is_ok()
                    }
                    None => false,
                }));
            }
        }
        let is_rsa = match &key {
            Value::Object(id) => !matches!(rt.object_get(*id, "n"), Value::Undefined),
            _ => false,
        };
        if is_rsa {
            let pss = match &key {
                Value::Object(id) => value_string(Some(&rt.object_get(*id, "padding")))
                    .to_ascii_lowercase()
                    .contains("pss"),
                _ => false,
            };
            return Ok(Value::Boolean(rsa_verify(
                rt, &digest, &data, &key, &sig, pss,
            )?));
        }
        let qx = key_bytes(rt, &key, "qx");
        let qy = key_bytes(rt, &key, "qy");
        if qx.is_empty() || qy.is_empty() {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"key\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, or KeyObject.{}",
                    invalid_arg_type_suffix(rt, Some(&key))
                ),
            ));
        }
        let hash = digest_bytes(&digest, &data);
        let ok =
            rusty_web_crypto::ecdsa_verify(&rusty_web_crypto::curve_p256(), &qx, &qy, &hash, &sig)
                .is_ok();
        Ok(Value::Boolean(ok))
    });

    for name in ["sign", "verify"] {
        let sync = rt.object_get(crypto, name);
        let Value::Object(sync_id) = sync else {
            continue;
        };
        let label = if name == "sign" {
            "crypto.sign callback"
        } else {
            "crypto.verify callback"
        };
        let wrapper = make_callable_rooted(rt, name, vec![sync_id], move |rt, args| {
            let callback = args.last().filter(|value| rt.is_callable(value)).cloned();
            let Some(callback) = callback else {
                return rt.call_function(Value::Object(sync_id), Value::Undefined, args.to_vec());
            };
            let call_args = args[..args.len() - 1].to_vec();
            if enqueue_eddsa_callback_job(rt, name, &call_args, callback.clone())? {
                return Ok(Value::Undefined);
            }
            let outcome = rt.call_function(Value::Object(sync_id), Value::Undefined, call_args);
            enqueue_crypto_callback(rt, label, callback, outcome);
            Ok(Value::Undefined)
        });
        rt.object_set(crypto, name.into(), Value::Object(wrapper));
    }

    register_method(rt, crypto, "getHashes", |rt, _args| {

        let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        let _arr_root = rt.push_temporary_value_roots(&[Value::Object(arr)]);
        let names = [

            "sha1",
            "sha224",
            "sha256",
            "sha384",
            "sha512",
            "md5",
            "ripemd160",
            "rmd160",
            "sha3-224",
            "sha3-256",
            "sha3-384",
            "sha3-512",
            "shake128",
            "shake256",
            "blake2b512",
            "blake2s256",
            "md5-sha1",
            "sha512-256",
            "sha512-224",
            "sm3",
        ];
        for (i, name) in names.iter().enumerate() {
            rt.object_set(
                arr,
                i.to_string(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    *name,
                ))),
            );
        }
        rt.object_set(arr, "length".into(), Value::Number(names.len() as f64));
        Ok(Value::Object(arr))
    });
    register_method(rt, crypto, "getCiphers", |rt, _args| {
        let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        let _arr_root = rt.push_temporary_value_roots(&[Value::Object(arr)]);
        let names = [
            "aes-128-cbc",
            "aes-192-cbc",
            "aes-256-cbc",
            "aes-128-ctr",
            "aes-192-ctr",
            "aes-256-ctr",
            "aes-128-gcm",
            "aes-192-gcm",
            "aes-256-gcm",
            "aes-128-ecb",
            "aes-192-ecb",
            "aes-256-ecb",
            "aes-128-cfb",
            "aes-192-cfb",
            "aes-256-cfb",
            "aes-128-ofb",
            "aes-192-ofb",
            "aes-256-ofb",
            "aes-128-ccm",
            "aes-192-ccm",
            "aes-256-ccm",
            "aes-128-ocb",
            "aes-192-ocb",
            "aes-256-ocb",
            "chacha20-poly1305",
            "chacha20",
        ];
        for (i, name) in names.iter().enumerate() {
            rt.object_set(
                arr,
                i.to_string(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    *name,
                ))),
            );
        }

        rt.object_set(arr, "length".into(), Value::Number(names.len() as f64));
        Ok(Value::Object(arr))
    });
    register_method(rt, crypto, "getCurves", |rt, _args| {

        let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        let _arr_root = rt.push_temporary_value_roots(&[Value::Object(arr)]);
        for (i, name) in [
            "prime256v1",
            "secp224r1",
            "secp256k1",
            "secp384r1",
            "secp521r1",
        ]
        .iter()
        .enumerate()
        {
            rt.object_set(
                arr,
                i.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(*name))),
            );
        }
        rt.object_set(arr, "length".into(), Value::Number(5.0));
        Ok(Value::Object(arr))
    });
    register_method(rt, crypto, "timingSafeEqual", |rt, args| {

        let timing_safe_equal_bytes = |rt: &mut Runtime, value: &Value, name: &str| {
            let Value::Object(id) = value else {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"{name}\" argument must be an instance of ArrayBuffer, Buffer, TypedArray, or DataView"),
                ));
            };
            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return Ok(bytes);
            }
            if let Some(record) = rt.array_buffers.get(id) {
                return Ok(record.data.clone());
            }
            Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"{name}\" argument must be an instance of ArrayBuffer, Buffer, TypedArray, or DataView"),
            ))
        };
        let a = timing_safe_equal_bytes(
            rt,
            &args.first().cloned().unwrap_or(Value::Undefined),
            "buf1",
        )?;
        let b = timing_safe_equal_bytes(
            rt,
            &args.get(1).cloned().unwrap_or(Value::Undefined),
            "buf2",
        )?;
        if a.len() != b.len() {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_CRYPTO_TIMING_SAFE_EQUAL_LENGTH",
                "Input buffers must have the same byte length",
            ));
        }
        let mut diff = 0u8;
        for i in 0..a.len() {
            diff |= a[i] ^ b[i];
        }
        Ok(Value::Boolean(diff == 0))
    });

    {
        let subtle = rt.object_get(webcrypto, "subtle");
        if !matches!(subtle, Value::Undefined) {
            rt.object_set(crypto, "subtle".into(), subtle.clone());
            rt.object_set(webcrypto, "subtle".into(), subtle);
        }
    }

    set_constant(rt, crypto, "default", Value::Object(crypto));

    pub fn b64_to_bytes(s: &str) -> Vec<u8> {
        fn val(c: u8) -> Option<u8> {
            match c {
                b'A'..=b'Z' => Some(c - b'A'),
                b'a'..=b'z' => Some(c - b'a' + 26),
                b'0'..=b'9' => Some(c - b'0' + 52),
                b'+' => Some(62),
                b'/' => Some(63),
                _ => None,
            }
        }
        let mut out = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0u32;
        for &c in s.as_bytes() {
            if let Some(v) = val(c) {
                acc = (acc << 6) | v as u32;
                bits += 6;
                if bits >= 8 {
                    bits -= 8;
                    out.push((acc >> bits) as u8);
                }
            }
        }
        out
    }

    fn pss_sign(
        n: &[u8],
        d: &[u8],
        data: &[u8],
        salt_len: usize,
        hname: &str,
    ) -> Result<Vec<u8>, String> {
        use rusty_web_crypto as w;
        let mut salt = vec![0u8; salt_len];
        let _ = w::get_random_values(&mut salt);
        match hname {
            "SHA-1" => w::rsa_pss_sign(n, d, data, &salt, |m| w::digest_sha1(m).to_vec(), 20),
            "SHA-384" => w::rsa_pss_sign(n, d, data, &salt, |m| w::digest_sha384(m).to_vec(), 48),
            "SHA-512" => w::rsa_pss_sign(n, d, data, &salt, |m| w::digest_sha512(m).to_vec(), 64),
            _ => w::rsa_pss_sign(n, d, data, &salt, |m| w::digest_sha256(m).to_vec(), 32),
        }
    }
    fn pss_verify(n: &[u8], e: &[u8], data: &[u8], sig: &[u8], s_len: usize, hname: &str) -> bool {
        use rusty_web_crypto as w;
        match hname {
            "SHA-1" => {
                w::rsa_pss_verify(n, e, data, sig, s_len, |m| w::digest_sha1(m).to_vec(), 20)
            }
            "SHA-384" => {
                w::rsa_pss_verify(n, e, data, sig, s_len, |m| w::digest_sha384(m).to_vec(), 48)
            }
            "SHA-512" => {
                w::rsa_pss_verify(n, e, data, sig, s_len, |m| w::digest_sha512(m).to_vec(), 64)
            }
            _ => w::rsa_pss_verify(n, e, data, sig, s_len, |m| w::digest_sha256(m).to_vec(), 32),
        }
        .is_ok()
    }
    fn pss_verify_auto(n: &[u8], e: &[u8], data: &[u8], sig: &[u8], hname: &str) -> bool {
        use rusty_web_crypto as w;
        match hname {
            "SHA-1" => w::rsa_pss_verify_auto(n, e, data, sig, |m| w::digest_sha1(m).to_vec(), 20),
            "SHA-384" => {
                w::rsa_pss_verify_auto(n, e, data, sig, |m| w::digest_sha384(m).to_vec(), 48)
            }
            "SHA-512" => {
                w::rsa_pss_verify_auto(n, e, data, sig, |m| w::digest_sha512(m).to_vec(), 64)
            }
            _ => w::rsa_pss_verify_auto(n, e, data, sig, |m| w::digest_sha256(m).to_vec(), 32),
        }
        .is_ok()
    }
    fn pss_salt_is_auto(rt: &Runtime, key: &Value) -> bool {
        matches!(key, Value::Object(id)
            if matches!(rt.object_get(*id, "saltLength"), Value::Number(n) if n == -2.0))
    }
    fn validate_rsa_sign_options(rt: &mut Runtime, key: &Value) -> Result<(), RuntimeError> {
        let Value::Object(id) = key else {
            return Ok(());
        };
        for property in ["padding", "saltLength"] {
            let value = rt.object_get(*id, property);
            let valid = matches!(value, Value::Undefined)
                || matches!(value, Value::Number(n) if n.is_finite() && n.fract() == 0.0);
            if !valid {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!("The property 'options.{property}' is invalid. Received {value:?}"),
                ));
            }
        }
        Ok(())
    }

    fn reject_rsa_encryption_padding(rt: &mut Runtime, key: &Value) -> Result<(), RuntimeError> {
        let Value::Object(id) = key else {
            return Ok(());
        };
        if matches!(rt.object_get(*id, "padding"), Value::Number(n) if n == 4.0) {
            return Err(openssl_error(
                rt,
                "error:1C8000A5:Provider routines::illegal or unsupported padding mode",
                "Provider routines",
                "illegal or unsupported padding mode",
                "ERR_OSSL_ILLEGAL_OR_UNSUPPORTED_PADDING_MODE",
            ));
        }
        Ok(())
    }
    fn invalid_arg_type_suffix(rt: &Runtime, value: Option<&Value>) -> String {
        rusty_js_runtime::node_received::received_suffix(rt, value)
    }

    fn keygen_inspect_value(_rt: &Runtime, value: &Value) -> String {
        match value {
            Value::Undefined => "undefined".into(),
            Value::Null => "null".into(),
            Value::Boolean(value) => value.to_string(),
            Value::Number(value) if value.fract() == 0.0 => format!("{value:.0}"),
            Value::Number(value) => value.to_string(),
            Value::String(value) => format!("'{}'", value.as_str()),
            Value::Object(_) => "{}".into(),
            other => format!("{other:?}"),
        }
    }
    fn signing_data_bytes(
        rt: &mut Runtime,
        value: Option<&Value>,
    ) -> Result<Vec<u8>, RuntimeError> {
        let value = value.unwrap_or(&Value::Undefined);
        let valid = match value {
            Value::String(_) => true,
            Value::Object(id) => rt.obj(*id).is_buffer || rt.typed_array_view_bytes(*id).is_some(),
            _ => false,
        };
        if valid {
            Ok(extract_bytes(rt, value))
        } else {
            Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"data\" argument must be of type string or an instance of Buffer, TypedArray, or DataView.{}",
                    invalid_arg_type_suffix(rt, Some(value))
                ),
            ))
        }
    }
    fn is_pss(rt: &Runtime, key_arg: &Value) -> bool {
        matches!(key_arg, Value::Object(id) if matches!(rt.object_get(*id, "padding"), Value::Number(n) if n as i64 == 6))
    }
    fn salt_len_of(rt: &Runtime, key_arg: &Value, default: usize) -> usize {
        match key_arg {
            Value::Object(id) => match rt.object_get(*id, "saltLength") {
                Value::Number(n) if n >= 0.0 => n as usize,
                _ => default,
            },
            _ => default,
        }
    }

    fn key_type_of(pem: &str) -> &'static str {
        match key_alg_oid(pem).as_deref() {
            Some(o) if o == RSASSA_PSS_OID => "rsa-pss",
            Some(o) if o == DSA_OID => "dsa",
            Some(o) if o == ED25519_OID => "ed25519",
            Some(o) if o == ED448_OID => "ed448",
            Some(o) if o == X25519_OID => "x25519",
            Some(o) if o == X448_OID => "x448",
            Some(o) if o == EC_PUBKEY_OID => "ec",
            Some(o) if o == DH_OID => "dh",
            Some(o) => match (mlkem_params_of_oid(o), mldsa_params_of_oid(o)) {
                (Some((name, _)), _) | (_, Some((name, _))) => name,
                _ => slh_params_of_oid(o).map(|p| p.name).unwrap_or("rsa"),
            },
            _ => "rsa",
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum KeyDefect {

        Empty,

        Unparseable,

        WrongTag,

        Shape,
    }

    fn key_carrier_defect(pem: &str) -> Option<(KeyDefect, bool)> {
        use rusty_asn1_der as der;
        let label = pem
            .lines()
            .find_map(|l| {
                l.strip_prefix("-----BEGIN ")
                    .and_then(|r| r.strip_suffix("-----"))
            })?
            .to_string();
        let public = match label.as_str() {
            "PRIVATE KEY" | "RSA PRIVATE KEY" | "EC PRIVATE KEY" | "DSA PRIVATE KEY" => false,
            "PUBLIC KEY" | "RSA PUBLIC KEY" => true,
            _ => return None,
        };
        let bytes = pem_to_der(pem);
        if bytes.is_empty() {
            return Some((KeyDefect::Empty, public));
        }
        let outer = match der::parse_single(&bytes) {
            Ok(outer) => outer,
            Err(der::DerError::UnknownTag(_)) if bytes.len() >= 2 => {
                return Some((KeyDefect::WrongTag, public));
            }
            Err(_) => return Some((KeyDefect::Unparseable, public)),
        };
        if outer.tag != der::TAG_SEQUENCE {
            return Some((KeyDefect::WrongTag, public));
        }
        let mut rd = der::DerReader::new(outer.content);
        let ok = match label.as_str() {

            "PRIVATE KEY" => (|| {
                rd.read_tag(der::TAG_INTEGER).ok()?;
                let alg = rd.read_tag(der::TAG_SEQUENCE).ok()?;
                der::DerReader::new(alg.content)
                    .read_tag(der::TAG_OID)
                    .ok()?;
                rd.read_tag(der::TAG_OCTET_STRING).ok()
            })()
            .is_some(),

            "PUBLIC KEY" => {
                let mut rsa = der::DerReader::new(outer.content);
                (|| {
                    let alg = rd.read_tag(der::TAG_SEQUENCE).ok()?;
                    der::DerReader::new(alg.content)
                        .read_tag(der::TAG_OID)
                        .ok()?;
                    rd.read_tag(der::TAG_BIT_STRING).ok()
                })()
                .is_some()
                    || (|| {
                        rsa.read_tag(der::TAG_INTEGER).ok()?;
                        rsa.read_tag(der::TAG_INTEGER).ok()
                    })()
                    .is_some()
            }
            "RSA PRIVATE KEY" => parse_rsa_priv(pem).is_some(),
            "RSA PUBLIC KEY" => (|| {
                rd.read_tag(der::TAG_INTEGER).ok()?;
                rd.read_tag(der::TAG_INTEGER).ok()
            })()
            .is_some(),

            _ => (|| {
                rd.read_tag(der::TAG_INTEGER).ok()?;
                (!rd.is_empty()).then_some(())
            })()
            .is_some(),
        };
        (!ok).then_some((KeyDefect::Shape, public))
    }

    type OsslShape = (&'static str, &'static str, &'static str, &'static str);
    const OSSL_DECODER_UNSUPPORTED: OsslShape = (
        "error:1E08010C:DECODER routines::unsupported",
        "DECODER routines",
        "unsupported",
        "ERR_OSSL_UNSUPPORTED",
    );
    const OSSL_ASN1_TOO_LONG: OsslShape = (
        "error:0680009B:asn1 encoding routines::too long",
        "asn1 encoding routines",
        "too long",
        "ERR_OSSL_ASN1_TOO_LONG",
    );
    const OSSL_ASN1_FIELD_MISSING: OsslShape = (
        "error:06800079:asn1 encoding routines::field missing",
        "asn1 encoding routines",
        "field missing",
        "ERR_OSSL_ASN1_FIELD_MISSING",
    );
    const OSSL_ASN1_NOT_ENOUGH_DATA: OsslShape = (
        "error:0680008E:asn1 encoding routines::not enough data",
        "asn1 encoding routines",
        "not enough data",
        "ERR_OSSL_ASN1_NOT_ENOUGH_DATA",
    );
    const OSSL_ASN1_WRONG_TAG: OsslShape = (
        "error:068000A8:asn1 encoding routines::wrong tag",
        "asn1 encoding routines",
        "wrong tag",
        "ERR_OSSL_ASN1_WRONG_TAG",
    );

    fn validate_key_carrier_decode(
        rt: &mut Runtime,
        value: &Value,
        pem: &str,
    ) -> Result<(), RuntimeError> {
        let Value::Object(options) = value else {
            return Ok(());
        };
        if value_string(Some(&rt.object_get(*options, "format"))) == "der" {
            let public = value_string(Some(&rt.object_get(*options, "type"))) == "spki";
            if public {
                let bytes = pem_to_der(pem);
                let diagnostic = if bytes.is_empty() {
                    Some(("too small", "ERR_OSSL_ASN1_TOO_SMALL"))
                } else if bytes.len() < 2 {
                    Some(("header too long", "ERR_OSSL_ASN1_HEADER_TOO_LONG"))
                } else if matches!(
                    rusty_asn1_der::ber::normalize_containers(&bytes),
                    Err(rusty_asn1_der::ber::BerError::MissingEndOfContents)
                ) {
                    Some(("missing eoc", "ERR_OSSL_ASN1_MISSING_EOC"))
                } else if rusty_asn1_der::parse_single(&bytes)
                    .ok()
                    .filter(|outer| outer.tag == rusty_asn1_der::TAG_SEQUENCE)
                    .is_some_and(|outer| {
                        matches!(
                            rusty_asn1_der::DerReader::new(outer.content)
                                .read_tag(rusty_asn1_der::TAG_SEQUENCE),
                            Err(rusty_asn1_der::DerError::WrongTag { .. }
                                | rusty_asn1_der::DerError::UnknownTag(_))
                        )
                    })
                {
                    Some(("wrong tag", "ERR_OSSL_ASN1_WRONG_TAG"))
                } else {
                    None
                };
                if let Some((reason, code)) = diagnostic {
                    return Err(openssl_error(
                        rt,
                        "Failed to read asymmetric key",
                        "asn1 encoding routines",
                        reason,
                        code,
                    ));
                }
            }
            if let Some(error) = key_der_malformed(rt, pem, public) {
                return Err(error);
            }
        }
        Ok(())
    }

    fn key_pem_malformed(pem: &str) -> Option<OsslShape> {
        let (defect, public) = key_carrier_defect(pem)?;
        Some(match (public, defect) {
            (false, _) => OSSL_DECODER_UNSUPPORTED,
            (true, KeyDefect::Shape) => OSSL_ASN1_FIELD_MISSING,
            (true, _) => OSSL_ASN1_TOO_LONG,
        })
    }

    fn key_der_malformed(rt: &mut Runtime, pem: &str, public: bool) -> Option<RuntimeError> {

        let (defect, _) = key_carrier_defect(pem)?;
        if public {
            let (_, library, reason, code) = match defect {
                KeyDefect::WrongTag => OSSL_ASN1_WRONG_TAG,
                KeyDefect::Shape => OSSL_ASN1_FIELD_MISSING,
                _ => OSSL_ASN1_TOO_LONG,
            };
            return Some(openssl_error(
                rt,
                "Failed to read asymmetric key",
                library,
                reason,
                code,
            ));
        }
        let (message, library, reason, code) = match defect {
            KeyDefect::Empty => {
                return Some(
                    match rusty_js_runtime::intrinsics::make_error_instance(
                        rt,
                        "Error",
                        "Failed to read private key",
                    ) {
                        Some(id) => RuntimeError::Thrown(Value::Object(id)),
                        None => RuntimeError::TypeError("Failed to read private key".into()),
                    },
                )
            }
            KeyDefect::Shape => OSSL_ASN1_FIELD_MISSING,
            KeyDefect::Unparseable => OSSL_ASN1_NOT_ENOUGH_DATA,
            KeyDefect::WrongTag => OSSL_ASN1_WRONG_TAG,
        };
        Some(openssl_error(rt, message, library, reason, code))
    }

    fn streaming_sign_unsupported(rt: &mut Runtime, pem: &str) -> Option<RuntimeError> {
        let t = key_type_of(pem);
        if matches!(t, "ed25519" | "ed448") || t.starts_with("ml-dsa-") || t.starts_with("slh-dsa-")
        {
            return Some(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_UNSUPPORTED_OPERATION",
                "Unsupported crypto operation",
            ));
        }
        if matches!(t, "x25519" | "x448") || t.starts_with("ml-kem-") {
            return Some(openssl_error(
                rt,
                "error:03000096:digital envelope routines::operation not supported for this keytype",
                "digital envelope routines",
                "operation not supported for this keytype",
                "ERR_OSSL_EVP_OPERATION_NOT_SUPPORTED_FOR_THIS_KEYTYPE",
            ));
        }
        None
    }

    fn crypto_key_to_key_object(
        rt: &mut Runtime,
        value: &Value,
    ) -> Result<Option<Value>, RuntimeError> {
        let Value::Object(key) = value else {
            return Ok(None);
        };
        let key = *key;
        let material = rusty_js_runtime::crypto_key_slot(rt, key, "material");
        if matches!(material, Value::Undefined) {
            return Ok(None);
        }
        if let (Value::String(source_type), Value::String(source_material)) = (
            key_object_slot(rt, key, "__cruft_key_object_source_type"),
            key_object_slot(rt, key, "__cruft_key_object_source_material"),
        ) {
            if source_type.as_str() == "secret" {
                return Ok(Some(Value::Object(build_secret_key(
                    rt,
                    &hex_decode(source_material.as_str()),
                ))));
            }
            if matches!(source_type.as_str(), "public" | "private") {
                let pem = source_material.as_str().to_string();
                let details = key_details_from_pem(rt, &pem);
                return Ok(Some(Value::Object(build_asym_key_object(
                    rt,
                    &pem,
                    source_type.as_str(),
                    details,
                ))));
            }
        }
        let key_type = value_string(Some(&rusty_js_runtime::crypto_key_slot(rt, key, "type")));
        if key_type == "secret" {
            let bytes = extract_bytes(rt, &material);
            return Ok(Some(Value::Object(build_secret_key(rt, &bytes))));
        }
        if matches!(key_type.as_str(), "public" | "private") {
            let hook = rt.global_get("__cruft_crypto_key_export_der");
            if rt.is_callable(&hook) {
                let exported =
                    rt.call_function(hook, Value::Undefined, vec![Value::Object(key)])?;
                if let Value::Object(exported) = exported {
                    let data = rt.object_get(exported, "data");
                    let der = extract_bytes(rt, &data);
                    let label = if key_type == "public" {
                        "PUBLIC KEY"
                    } else {
                        "PRIVATE KEY"
                    };
                    let pem = pem_wrap(label, &der);
                    let details = key_details_from_pem(rt, &pem);
                    return Ok(Some(Value::Object(build_asym_key_object(
                        rt, &pem, &key_type, details,
                    ))));
                }
            }
        }
        Ok(None)
    }

    fn emit_dep0203_once(rt: &mut Runtime) {
        static DEP0203_EMITTED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if DEP0203_EMITTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if let Value::Object(process) = crate::process::canonical_process(rt) {
            let emit_warning = rt.object_get(process, "emitWarning");
            if rt.is_callable(&emit_warning) {
                let options = new_object(rt);
                rt.object_set(options, "type".into(), crypto_sval("DeprecationWarning"));
                rt.object_set(options, "code".into(), crypto_sval("DEP0203"));
                let _ = rt.call_function(
                    emit_warning,
                    Value::Object(process),
                    vec![
                        crypto_sval("Passing a CryptoKey to node:crypto functions is deprecated."),
                        Value::Object(options),
                    ],
                );
            }
        }
    }

    fn crypto_key_args(
        rt: &mut Runtime,
        args: &[Value],
        index: usize,
    ) -> Result<Vec<Value>, RuntimeError> {
        let mut out = args.to_vec();
        let Some(value) = args.get(index) else {
            return Ok(out);
        };

        let (nested, target) = match value {
            Value::Object(id)
                if matches!(
                    rusty_js_runtime::crypto_key_slot(rt, *id, "material"),
                    Value::Undefined
                ) =>
            {
                match rt.object_get(*id, "key") {
                    inner @ Value::Object(_) => (Some(*id), inner),
                    _ => (None, value.clone()),
                }
            }
            _ => (None, value.clone()),
        };
        let Some(key_object) = crypto_key_to_key_object(rt, &target)? else {
            return Ok(out);
        };
        emit_dep0203_once(rt);
        match nested {
            Some(options) => {

                let copy = new_object(rt);
                for name in [
                    "padding",
                    "saltLength",
                    "dsaEncoding",
                    "oaepHash",
                    "oaepLabel",
                    "encoding",
                    "passphrase",
                    "format",
                    "type",
                    "context",
                ] {
                    let v = rt.object_get(options, name);
                    if !matches!(v, Value::Undefined) {
                        rt.object_set(copy, name.into(), v);
                    }
                }
                rt.object_set(copy, "key".into(), key_object);
                out[index] = Value::Object(copy);
            }
            None => out[index] = key_object,
        }
        Ok(out)
    }

    fn key_algorithm_is_supported(pem: &str) -> bool {
        let Some(oid) = key_alg_oid(pem) else {
            return true;
        };
        oid == RSA_OID
            || oid == RSASSA_PSS_OID
            || oid == DSA_OID
            || oid == ED25519_OID
            || oid == ED448_OID
            || oid == X25519_OID
            || oid == X448_OID
            || oid == EC_PUBKEY_OID
            || oid == DH_OID
            || (pqc_persona()
                && (mlkem_params_of_oid(&oid).is_some()
                    || mldsa_params_of_oid(&oid).is_some()
                    || slh_params_of_oid(&oid).is_some()))
    }

    const MLDSA_44_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 3, 17];
    const MLDSA_65_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 3, 18];
    const MLDSA_87_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 3, 19];

    fn mldsa_params_of_oid(oid: &[u64]) -> Option<(&'static str, rusty_web_crypto::MlDsaParams)> {
        if oid == MLDSA_44_OID {
            Some(("ml-dsa-44", rusty_web_crypto::ML_DSA_44))
        } else if oid == MLDSA_65_OID {
            Some(("ml-dsa-65", rusty_web_crypto::ML_DSA_65))
        } else if oid == MLDSA_87_OID {
            Some(("ml-dsa-87", rusty_web_crypto::ML_DSA_87))
        } else {
            None
        }
    }

    fn mldsa_params_of_name(name: &str) -> Option<rusty_web_crypto::MlDsaParams> {
        match name {
            "ml-dsa-44" => Some(rusty_web_crypto::ML_DSA_44),
            "ml-dsa-65" => Some(rusty_web_crypto::ML_DSA_65),
            "ml-dsa-87" => Some(rusty_web_crypto::ML_DSA_87),
            _ => None,
        }
    }

    fn mldsa_oid_of(params: rusty_web_crypto::MlDsaParams) -> &'static [u64] {
        match params.k {
            4 => &MLDSA_44_OID,
            6 => &MLDSA_65_OID,
            _ => &MLDSA_87_OID,
        }
    }

    fn parse_mldsa_pub(pem: &str) -> Option<(rusty_web_crypto::MlDsaParams, Vec<u8>)> {
        let (_, params) = mldsa_params_of_oid(&key_alg_oid(pem)?)?;
        if !pem.contains("-----BEGIN PUBLIC KEY-----") {
            return None;
        }
        let pk = parse_ed25519_pub(pem)?;
        (pk.len() == params.public_key_bytes()).then_some((params, pk))
    }

    fn parse_mldsa_priv(
        pem: &str,
    ) -> Option<(
        rusty_web_crypto::MlDsaParams,
        Option<Vec<u8>>,
        Vec<u8>,
        Vec<u8>,
    )> {
        let (_, params) = mldsa_params_of_oid(&key_alg_oid(pem)?)?;
        if !pem.contains("-----BEGIN PRIVATE KEY-----") {
            return None;
        }
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let wrapped = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
        let inner = rusty_asn1_der::parse_single(wrapped.content).ok()?;
        match inner.tag {
            0x80 if inner.content.len() == 32 => {
                let (pk, sk) = rusty_web_crypto::mldsa_keygen(params, inner.content).ok()?;
                Some((params, Some(inner.content.to_vec()), sk, pk))
            }
            rusty_asn1_der::TAG_OCTET_STRING
                if inner.content.len() == params.private_key_bytes() =>
            {
                let pk = rusty_web_crypto::mldsa_public_key_from_private(params, inner.content)?;
                Some((params, None, inner.content.to_vec(), pk))
            }
            rusty_asn1_der::TAG_SEQUENCE => {
                let mut sr = rusty_asn1_der::DerReader::new(inner.content);
                let seed = sr.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
                let expanded = sr.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
                if seed.content.len() != 32 {
                    return None;
                }
                let (pk, sk) = rusty_web_crypto::mldsa_keygen(params, seed.content).ok()?;
                (sk == expanded.content).then(|| (params, Some(seed.content.to_vec()), sk, pk))
            }
            _ => None,
        }
    }

    fn mldsa_public_key(pem: &str) -> Option<(rusty_web_crypto::MlDsaParams, Vec<u8>)> {
        parse_mldsa_pub(pem).or_else(|| parse_mldsa_priv(pem).map(|(p, _, _, pk)| (p, pk)))
    }

    fn mldsa_public_pem(params: rusty_web_crypto::MlDsaParams, pk: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(mldsa_oid_of(params))]);
        pem_wrap(
            "PUBLIC KEY",
            &der::enc_sequence(&[alg_id, der::enc_bit_string(pk)]),
        )
    }

    fn mldsa_private_pem(params: rusty_web_crypto::MlDsaParams, seed: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(mldsa_oid_of(params))]);
        let mut seed_tlv = vec![0x80, seed.len() as u8];
        seed_tlv.extend_from_slice(seed);
        pem_wrap(
            "PRIVATE KEY",
            &der::enc_sequence(&[
                der::enc_integer_small(0),
                alg_id,
                der::enc_octet_string(&seed_tlv),
            ]),
        )
    }

    fn slh_oid_arc(params: &rusty_web_crypto::SlhDsaParams) -> u64 {
        let arcs = [
            "slh-dsa-sha2-128s",
            "slh-dsa-sha2-128f",
            "slh-dsa-sha2-192s",
            "slh-dsa-sha2-192f",
            "slh-dsa-sha2-256s",
            "slh-dsa-sha2-256f",
            "slh-dsa-shake-128s",
            "slh-dsa-shake-128f",
            "slh-dsa-shake-192s",
            "slh-dsa-shake-192f",
            "slh-dsa-shake-256s",
            "slh-dsa-shake-256f",
        ];
        20 + arcs
            .iter()
            .position(|n| *n == params.name)
            .expect("SLH-DSA name") as u64
    }
    fn slh_oid_of(params: &rusty_web_crypto::SlhDsaParams) -> Vec<u64> {
        vec![2, 16, 840, 1, 101, 3, 4, 3, slh_oid_arc(params)]
    }
    fn slh_params_of_oid(oid: &[u64]) -> Option<rusty_web_crypto::SlhDsaParams> {
        rusty_web_crypto::SLH_DSA_ALL
            .iter()
            .copied()
            .find(|p| slh_oid_of(p) == oid)
    }
    fn slh_params_of_name(name: &str) -> Option<rusty_web_crypto::SlhDsaParams> {
        rusty_web_crypto::slh_dsa_params_by_name(name)
    }

    fn slh_jose_alg(params: &rusty_web_crypto::SlhDsaParams) -> String {
        let (head, tail) = params.name.split_at(params.name.len() - 1);
        format!("{}{}", head.to_ascii_uppercase(), tail)
    }
    fn parse_slh_pub(pem: &str) -> Option<(rusty_web_crypto::SlhDsaParams, Vec<u8>)> {
        let params = slh_params_of_oid(&key_alg_oid(pem)?)?;
        if !pem.contains("-----BEGIN PUBLIC KEY-----") {
            return None;
        }
        let pk = parse_ed25519_pub(pem)?;
        (pk.len() == params.public_key_len()).then_some((params, pk))
    }
    fn parse_slh_priv(pem: &str) -> Option<(rusty_web_crypto::SlhDsaParams, Vec<u8>)> {
        let params = slh_params_of_oid(&key_alg_oid(pem)?)?;
        if !pem.contains("-----BEGIN PRIVATE KEY-----") {
            return None;
        }
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let sk = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
        (sk.content.len() == params.private_key_len()).then(|| (params, sk.content.to_vec()))
    }

    fn slh_public_key(pem: &str) -> Option<(rusty_web_crypto::SlhDsaParams, Vec<u8>)> {
        parse_slh_pub(pem).or_else(|| {
            parse_slh_priv(pem).and_then(|(p, sk)| {
                rusty_web_crypto::slh_dsa_public_from_private(&p, &sk).map(|pk| (p, pk))
            })
        })
    }
    fn slh_public_pem(params: &rusty_web_crypto::SlhDsaParams, pk: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(&slh_oid_of(params))]);
        pem_wrap(
            "PUBLIC KEY",
            &der::enc_sequence(&[alg_id, der::enc_bit_string(pk)]),
        )
    }
    fn slh_private_pem(params: &rusty_web_crypto::SlhDsaParams, sk: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(&slh_oid_of(params))]);
        pem_wrap(
            "PRIVATE KEY",
            &der::enc_sequence(&[der::enc_integer_small(0), alg_id, der::enc_octet_string(sk)]),
        )
    }

    const MLKEM_512_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 4, 1];
    const MLKEM_768_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 4, 2];
    const MLKEM_1024_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 4, 3];

    fn mlkem_params_of_oid(oid: &[u64]) -> Option<(&'static str, rusty_web_crypto::MlKemParams)> {
        if oid == MLKEM_512_OID {
            Some(("ml-kem-512", rusty_web_crypto::ML_KEM_512))
        } else if oid == MLKEM_768_OID {
            Some(("ml-kem-768", rusty_web_crypto::ML_KEM_768))
        } else if oid == MLKEM_1024_OID {
            Some(("ml-kem-1024", rusty_web_crypto::ML_KEM_1024))
        } else {
            None
        }
    }

    fn parse_mlkem_pub(pem: &str) -> Option<(rusty_web_crypto::MlKemParams, Vec<u8>)> {
        let (_, params) = mlkem_params_of_oid(&key_alg_oid(pem)?)?;
        if !pem.contains("-----BEGIN PUBLIC KEY-----") {
            return None;
        }
        let ek = parse_ed25519_pub(pem)?;
        (ek.len() == params.encapsulation_key_bytes()).then_some((params, ek))
    }

    fn parse_mlkem_priv(
        pem: &str,
    ) -> Option<(rusty_web_crypto::MlKemParams, Option<Vec<u8>>, Vec<u8>)> {
        let (_, params) = mlkem_params_of_oid(&key_alg_oid(pem)?)?;
        if !pem.contains("-----BEGIN PRIVATE KEY-----") {
            return None;
        }
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let wrapped = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
        let inner = rusty_asn1_der::parse_single(wrapped.content).ok()?;
        let from_seed = |seed: &[u8]| {
            rusty_web_crypto::mlkem_keygen(params, seed)
                .ok()
                .map(|(_, dk)| dk)
        };
        match inner.tag {
            0x80 if inner.content.len() == 64 => {
                let dk = from_seed(inner.content)?;
                Some((params, Some(inner.content.to_vec()), dk))
            }
            rusty_asn1_der::TAG_OCTET_STRING
                if inner.content.len() == params.decapsulation_key_bytes() =>
            {
                Some((params, None, inner.content.to_vec()))
            }
            rusty_asn1_der::TAG_SEQUENCE => {
                let mut sr = rusty_asn1_der::DerReader::new(inner.content);
                let seed = sr.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
                let dk = sr.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;

                (seed.content.len() == 64 && from_seed(seed.content)? == dk.content)
                    .then(|| (params, Some(seed.content.to_vec()), dk.content.to_vec()))
            }
            _ => None,
        }
    }

    fn mlkem_oid_of(params: rusty_web_crypto::MlKemParams) -> &'static [u64] {
        match params.k {
            2 => &MLKEM_512_OID,
            3 => &MLKEM_768_OID,
            _ => &MLKEM_1024_OID,
        }
    }

    fn mlkem_public_pem(params: rusty_web_crypto::MlKemParams, ek: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(mlkem_oid_of(params))]);
        pem_wrap(
            "PUBLIC KEY",
            &der::enc_sequence(&[alg_id, der::enc_bit_string(ek)]),
        )
    }

    fn mlkem_private_pem(params: rusty_web_crypto::MlKemParams, seed: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(mlkem_oid_of(params))]);
        let mut seed_tlv = vec![0x80, seed.len() as u8];
        seed_tlv.extend_from_slice(seed);
        pem_wrap(
            "PRIVATE KEY",
            &der::enc_sequence(&[
                der::enc_integer_small(0),
                alg_id,
                der::enc_octet_string(&seed_tlv),
            ]),
        )
    }

    fn pq_private_pem_expanded(oid: &[u64], expanded: &[u8]) -> String {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(oid)]);
        pem_wrap(
            "PRIVATE KEY",
            &der::enc_sequence(&[
                der::enc_integer_small(0),
                alg_id,
                der::enc_octet_string(&der::enc_octet_string(expanded)),
            ]),
        )
    }

    fn pq_canonical_private_pem(pem: &str) -> Option<String> {
        if let Some((params, seed, dk)) = parse_mlkem_priv(pem) {
            return Some(match seed {
                Some(seed) => mlkem_private_pem(params, &seed),
                None => pq_private_pem_expanded(mlkem_oid_of(params), &dk),
            });
        }
        if let Some((params, seed, sk, _)) = parse_mldsa_priv(pem) {
            return Some(match seed {
                Some(seed) => mldsa_private_pem(params, &seed),
                None => pq_private_pem_expanded(mldsa_oid_of(params), &sk),
            });
        }
        None
    }

    fn pq_material_equal(a: &Value, b: &Value) -> Option<bool> {
        let (Value::String(a), Value::String(b)) = (a, b) else {
            return None;
        };
        let (a, b) = (a.as_str(), b.as_str());
        if !key_type_of(a).starts_with("ml-") && !key_type_of(a).starts_with("slh-") {
            return None;
        }
        if key_type_of(a) != key_type_of(b) {
            return Some(false);
        }
        let public = |pem: &str| {
            mldsa_public_key(pem)
                .map(|(_, pk)| pk)
                .or_else(|| slh_public_key(pem).map(|(_, pk)| pk))
                .or_else(|| mlkem_encapsulation_key(pem).map(|(_, ek)| ek))
        };
        let (pa, pb) = (public(a), public(b));
        Some(pa.is_some() && pa == pb)
    }

    fn mlkem_encapsulation_key(pem: &str) -> Option<(rusty_web_crypto::MlKemParams, Vec<u8>)> {
        parse_mlkem_pub(pem).or_else(|| {
            let (params, _, dk) = parse_mlkem_priv(pem)?;
            let start = 384 * params.k;
            Some((
                params,
                dk[start..start + params.encapsulation_key_bytes()].to_vec(),
            ))
        })
    }

    fn is_rsa_key_pem(pem: &str) -> bool {
        pem.contains("-----BEGIN RSA PRIVATE KEY-----")
            || pem.contains("-----BEGIN RSA PUBLIC KEY-----")
            || matches!(key_alg_oid(pem).as_deref(), Some(oid) if oid == RSA_OID)
    }

    const ED25519_OID: [u64; 4] = [1, 3, 101, 112];
    const ED448_OID: [u64; 4] = [1, 3, 101, 113];
    const X25519_OID: [u64; 4] = [1, 3, 101, 110];
    const X448_OID: [u64; 4] = [1, 3, 101, 111];
    const RSASSA_PSS_OID: [u64; 7] = [1, 2, 840, 113549, 1, 1, 10];
    const MGF1_OID: [u64; 7] = [1, 2, 840, 113549, 1, 1, 8];

    const DH_OID: [u64; 7] = [1, 2, 840, 113549, 1, 3, 1];

    const PBES2_OID: [u64; 7] = [1, 2, 840, 113549, 1, 5, 13];
    const PBKDF2_OID: [u64; 7] = [1, 2, 840, 113549, 1, 5, 12];
    const HMAC_SHA1_OID: [u64; 6] = [1, 2, 840, 113549, 2, 7];
    const HMAC_SHA256_OID: [u64; 6] = [1, 2, 840, 113549, 2, 9];
    const HMAC_SHA384_OID: [u64; 6] = [1, 2, 840, 113549, 2, 10];
    const HMAC_SHA512_OID: [u64; 6] = [1, 2, 840, 113549, 2, 11];
    const AES_128_CBC_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 1, 2];
    const AES_192_CBC_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 1, 22];
    const AES_256_CBC_OID: [u64; 9] = [2, 16, 840, 1, 101, 3, 4, 1, 42];

    const DES_EDE3_CBC_OID: [u64; 6] = [1, 2, 840, 113549, 3, 7];

    fn digest_name_from_oid(oid: &[u64]) -> Option<&'static str> {
        match oid {
            [1, 3, 14, 3, 2, 26] => Some("sha1"),
            [2, 16, 840, 1, 101, 3, 4, 2, 1] => Some("sha256"),
            [2, 16, 840, 1, 101, 3, 4, 2, 2] => Some("sha384"),
            [2, 16, 840, 1, 101, 3, 4, 2, 3] => Some("sha512"),
            _ => None,
        }
    }

    fn pss_algorithm_details(pem: &str) -> Option<Option<(&'static str, &'static str, usize)>> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut outer_reader = rusty_asn1_der::DerReader::new(outer.content);
        let first = outer_reader.read_tlv().ok()?;
        let algorithm = if first.tag == rusty_asn1_der::TAG_INTEGER {
            outer_reader.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?
        } else {
            first
        };
        let mut algorithm_reader = rusty_asn1_der::DerReader::new(algorithm.content);
        if algorithm_reader
            .read_tag(rusty_asn1_der::TAG_OID)
            .ok()?
            .as_oid()
            .ok()?
            != RSASSA_PSS_OID
        {
            return Some(None);
        }
        if algorithm_reader.is_empty() {
            return Some(None);
        }
        let params = algorithm_reader
            .read_tag(rusty_asn1_der::TAG_SEQUENCE)
            .ok()?;
        if !algorithm_reader.is_empty() {
            return None;
        }
        let mut hash = "sha1";
        let mut mgf_hash = "sha1";
        let mut salt_length = 20usize;
        let mut reader = rusty_asn1_der::DerReader::new(params.content);
        while !reader.is_empty() {
            let field = reader.read_tlv().ok()?;
            match field.tag {
                0xA0 => {
                    let algorithm = rusty_asn1_der::parse_single(field.content).ok()?;
                    let mut r = rusty_asn1_der::DerReader::new(algorithm.content);
                    hash = digest_name_from_oid(
                        &r.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?,
                    )?;
                }
                0xA1 => {
                    let algorithm = rusty_asn1_der::parse_single(field.content).ok()?;
                    let mut r = rusty_asn1_der::DerReader::new(algorithm.content);
                    if r.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()? != MGF1_OID {
                        return None;
                    }
                    let digest_algorithm = r.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
                    let mut digest_reader =
                        rusty_asn1_der::DerReader::new(digest_algorithm.content);
                    mgf_hash = digest_name_from_oid(
                        &digest_reader
                            .read_tag(rusty_asn1_der::TAG_OID)
                            .ok()?
                            .as_oid()
                            .ok()?,
                    )?;
                }
                0xA2 => {
                    let integer = rusty_asn1_der::parse_single(field.content).ok()?;
                    if integer.tag != rusty_asn1_der::TAG_INTEGER {
                        return None;
                    }
                    salt_length = der_positive_usize(integer.content)?;
                }
                _ => return None,
            }
        }
        Some(Some((hash, mgf_hash, salt_length)))
    }

    fn encrypted_private_key_error(rt: &mut Runtime, message: &str) -> RuntimeError {
        openssl_error(
            rt,
            message,
            "Provider routines",
            "bad decrypt",
            "ERR_OSSL_BAD_DECRYPT",
        )
    }

    fn der_positive_usize(bytes: &[u8]) -> Option<usize> {
        if bytes.is_empty() || bytes[0] & 0x80 != 0 {
            return None;
        }
        bytes.iter().try_fold(0usize, |value, byte| {
            value.checked_mul(256)?.checked_add(*byte as usize)
        })
    }

    fn decrypt_encrypted_private_key(
        rt: &mut Runtime,
        pem: &str,
        passphrase: &[u8],
    ) -> Result<String, RuntimeError> {
        macro_rules! malformed {
            () => {
                encrypted_private_key_error(rt, "error:1E08010C:DECODER routines::unsupported")
            };
        }
        macro_rules! bad_decrypt {
            () => {
                encrypted_private_key_error(rt, "error:1C800064:Provider routines::bad decrypt")
            };
        }
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).map_err(|_| malformed!())?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return Err(malformed!());
        }
        let mut outer_reader = rusty_asn1_der::DerReader::new(outer.content);
        let algorithm = outer_reader
            .read_tag(rusty_asn1_der::TAG_SEQUENCE)
            .map_err(|_| malformed!())?;
        let ciphertext = outer_reader
            .read_tag(rusty_asn1_der::TAG_OCTET_STRING)
            .map_err(|_| malformed!())?;
        if !outer_reader.is_empty() {
            return Err(malformed!());
        }

        let mut algorithm_reader = rusty_asn1_der::DerReader::new(algorithm.content);
        let pbes2_oid = algorithm_reader
            .read_tag(rusty_asn1_der::TAG_OID)
            .map_err(|_| malformed!())?
            .as_oid()
            .map_err(|_| malformed!())?;
        if pbes2_oid != PBES2_OID {
            return Err(malformed!());
        }
        let pbes2_params = algorithm_reader
            .read_tag(rusty_asn1_der::TAG_SEQUENCE)
            .map_err(|_| malformed!())?;
        if !algorithm_reader.is_empty() {
            return Err(malformed!());
        }
        let mut pbes2_reader = rusty_asn1_der::DerReader::new(pbes2_params.content);
        let kdf = pbes2_reader
            .read_tag(rusty_asn1_der::TAG_SEQUENCE)
            .map_err(|_| malformed!())?;
        let encryption = pbes2_reader
            .read_tag(rusty_asn1_der::TAG_SEQUENCE)
            .map_err(|_| malformed!())?;
        if !pbes2_reader.is_empty() {
            return Err(malformed!());
        }

        let mut kdf_reader = rusty_asn1_der::DerReader::new(kdf.content);
        let kdf_oid = kdf_reader
            .read_tag(rusty_asn1_der::TAG_OID)
            .map_err(|_| malformed!())?
            .as_oid()
            .map_err(|_| malformed!())?;
        if kdf_oid != PBKDF2_OID {
            return Err(malformed!());
        }
        let pbkdf2_params = kdf_reader
            .read_tag(rusty_asn1_der::TAG_SEQUENCE)
            .map_err(|_| malformed!())?;
        if !kdf_reader.is_empty() {
            return Err(malformed!());
        }
        let mut pbkdf2_reader = rusty_asn1_der::DerReader::new(pbkdf2_params.content);
        let salt = pbkdf2_reader
            .read_tag(rusty_asn1_der::TAG_OCTET_STRING)
            .map_err(|_| malformed!())?;
        let iterations = pbkdf2_reader
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .map_err(|_| malformed!())?;
        let iterations = der_positive_usize(iterations.content).ok_or_else(|| malformed!())?;
        let mut prf_oid = HMAC_SHA1_OID.to_vec();
        if !pbkdf2_reader.is_empty() {
            let next = pbkdf2_reader.read_tlv().map_err(|_| malformed!())?;
            if next.tag == rusty_asn1_der::TAG_INTEGER {

                if der_positive_usize(next.content).is_none() || pbkdf2_reader.is_empty() {
                    return Err(malformed!());
                }
                let prf = pbkdf2_reader
                    .read_tag(rusty_asn1_der::TAG_SEQUENCE)
                    .map_err(|_| malformed!())?;
                let mut prf_reader = rusty_asn1_der::DerReader::new(prf.content);
                prf_oid = prf_reader
                    .read_tag(rusty_asn1_der::TAG_OID)
                    .map_err(|_| malformed!())?
                    .as_oid()
                    .map_err(|_| malformed!())?;
                if prf_reader.peek_tag() == Some(rusty_asn1_der::TAG_NULL) {
                    prf_reader
                        .read_tag(rusty_asn1_der::TAG_NULL)
                        .map_err(|_| malformed!())?;
                }
                if !prf_reader.is_empty() || !pbkdf2_reader.is_empty() {
                    return Err(malformed!());
                }
            } else if next.tag == rusty_asn1_der::TAG_SEQUENCE {
                let mut prf_reader = rusty_asn1_der::DerReader::new(next.content);
                prf_oid = prf_reader
                    .read_tag(rusty_asn1_der::TAG_OID)
                    .map_err(|_| malformed!())?
                    .as_oid()
                    .map_err(|_| malformed!())?;
                if prf_reader.peek_tag() == Some(rusty_asn1_der::TAG_NULL) {
                    prf_reader
                        .read_tag(rusty_asn1_der::TAG_NULL)
                        .map_err(|_| malformed!())?;
                }
                if !prf_reader.is_empty() || !pbkdf2_reader.is_empty() {
                    return Err(malformed!());
                }
            } else {
                return Err(malformed!());
            }
        }

        let mut encryption_reader = rusty_asn1_der::DerReader::new(encryption.content);
        let cipher_oid = encryption_reader
            .read_tag(rusty_asn1_der::TAG_OID)
            .map_err(|_| malformed!())?
            .as_oid()
            .map_err(|_| malformed!())?;
        let iv = encryption_reader
            .read_tag(rusty_asn1_der::TAG_OCTET_STRING)
            .map_err(|_| malformed!())?;
        let is_des3 = cipher_oid == DES_EDE3_CBC_OID;
        if !encryption_reader.is_empty() || iv.content.len() != if is_des3 { 8 } else { 16 } {
            return Err(malformed!());
        }
        let key_len = if is_des3 {
            24
        } else if cipher_oid == AES_128_CBC_OID {
            16
        } else if cipher_oid == AES_192_CBC_OID {
            24
        } else if cipher_oid == AES_256_CBC_OID {
            32
        } else {
            return Err(malformed!());
        };
        let digest = if prf_oid == HMAC_SHA1_OID {
            "sha1"
        } else if prf_oid == HMAC_SHA256_OID {
            "sha256"
        } else if prf_oid == HMAC_SHA384_OID {
            "sha384"
        } else if prf_oid == HMAC_SHA512_OID {
            "sha512"
        } else {
            return Err(malformed!());
        };
        let key = pbkdf2(passphrase, salt.content, iterations, key_len, digest)
            .map_err(|_| malformed!())?;
        let plaintext = if is_des3 {
            des_ede3_cbc(&key, iv.content, ciphertext.content, true, true)
        } else {
            rusty_web_crypto::aes_cbc_decrypt(&key, iv.content, ciphertext.content)
        }
        .map_err(|_| bad_decrypt!())?;
        let private_key = rusty_asn1_der::parse_single(&plaintext).map_err(|_| bad_decrypt!())?;
        if private_key.tag != rusty_asn1_der::TAG_SEQUENCE {
            return Err(bad_decrypt!());
        }
        Ok(pem_wrap("PRIVATE KEY", &plaintext))
    }
    fn decrypt_traditional_private_key(
        rt: &mut Runtime,
        pem: &str,
        passphrase: &[u8],
    ) -> Result<String, RuntimeError> {
        let mut label = None;
        let mut cipher = None;
        let mut body = String::new();
        let mut in_body = false;
        for line in pem.lines() {
            if let Some(rest) = line.strip_prefix("-----BEGIN ") {
                label = rest.strip_suffix("-----").map(str::to_owned);
            } else if let Some(rest) = line.strip_prefix("DEK-Info: ") {
                cipher = rest.split_once(',').map(|(name, iv)| (name, iv));
            } else if line.trim().is_empty() && cipher.is_some() {
                in_body = true;
            } else if in_body && !line.starts_with("-----END") {
                body.push_str(line.trim());
            }
        }
        let (cipher, iv) = cipher.ok_or_else(|| {
            encrypted_private_key_error(rt, "error:1C800064:Provider routines::bad decrypt")
        })?;
        let iv = hex_str_to_bytes(iv);
        let key_len = match cipher {
            "AES-128-CBC" => 16,
            "AES-192-CBC" => 24,
            "AES-256-CBC" => 32,
            _ => {
                return Err(encrypted_private_key_error(
                    rt,
                    "error:1C800064:Provider routines::bad decrypt",
                ))
            }
        };
        if iv.len() != 16 {
            return Err(encrypted_private_key_error(
                rt,
                "error:1C800064:Provider routines::bad decrypt",
            ));
        }

        let mut derived = Vec::with_capacity(key_len);
        let mut previous = Vec::new();
        while derived.len() < key_len {
            let mut block = previous;
            block.extend_from_slice(passphrase);
            block.extend_from_slice(&iv[..8]);
            previous = md5(&block).to_vec();
            derived.extend_from_slice(&previous);
        }
        let plaintext =
            rusty_web_crypto::aes_cbc_decrypt(&derived[..key_len], &iv, &b64_to_bytes(&body))
                .map_err(|_| {
                    encrypted_private_key_error(rt, "error:1C800064:Provider routines::bad decrypt")
                })?;
        if !matches!(rusty_asn1_der::parse_single(&plaintext), Ok(der) if der.tag == rusty_asn1_der::TAG_SEQUENCE)
        {
            return Err(encrypted_private_key_error(
                rt,
                "error:1C800064:Provider routines::bad decrypt",
            ));
        }
        Ok(pem_wrap(
            label.as_deref().unwrap_or("PRIVATE KEY"),
            &plaintext,
        ))
    }
    fn decrypt_private_key_pem(
        rt: &mut Runtime,
        pem: &str,
        passphrase: &[u8],
    ) -> Result<String, RuntimeError> {
        if pem.contains("ENCRYPTED PRIVATE KEY") {
            decrypt_encrypted_private_key(rt, pem, passphrase)
        } else if pem.contains("Proc-Type: 4,ENCRYPTED") {
            decrypt_traditional_private_key(rt, pem, passphrase)
        } else {
            Ok(pem.to_owned())
        }
    }
    fn encrypt_traditional_private_key(
        rt: &mut Runtime,
        pem: &str,
        passphrase: &[u8],
        cipher: &str,
    ) -> Result<String, RuntimeError> {
        let key_len = match cipher.to_ascii_lowercase().as_str() {
            "aes-128-cbc" => 16,
            "aes-192-cbc" => 24,
            "aes-256-cbc" => 32,
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_UNKNOWN_CIPHER",
                    "Unknown cipher",
                ))
            }
        };
        let mut iv = [0u8; 16];
        rusty_web_crypto::get_random_values(&mut iv)
            .map_err(|error| crypto_error(format!("private key export: {error}")))?;
        let mut key = Vec::with_capacity(key_len);
        let mut previous = Vec::new();
        while key.len() < key_len {
            let mut block = previous;
            block.extend_from_slice(passphrase);
            block.extend_from_slice(&iv[..8]);
            previous = md5(&block).to_vec();
            key.extend_from_slice(&previous);
        }
        let ciphertext = rusty_web_crypto::aes_cbc_encrypt(&key[..key_len], &iv, &pem_to_der(pem))
            .map_err(|error| crypto_error(format!("private key export: {error}")))?;
        let label = pem
            .lines()
            .find_map(|line| line.strip_prefix("-----BEGIN ")?.strip_suffix("-----"))
            .unwrap_or("PRIVATE KEY");
        let body = base64_encode(&ciphertext);
        let mut out = format!(
            "-----BEGIN {label}-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: {},{}\n\n",
            cipher.to_ascii_uppercase(),
            hex_encode(&iv).to_ascii_uppercase(),
        );
        for chunk in body.as_bytes().chunks(64) {
            out.push_str(std::str::from_utf8(chunk).expect("base64 is UTF-8"));
            out.push('\n');
        }
        out.push_str(&format!("-----END {label}-----\n"));
        Ok(out)
    }

    fn encrypt_pkcs8_private_key(
        rt: &mut Runtime,
        plaintext: &[u8],
        passphrase: &[u8],
        cipher: &str,
    ) -> Result<Vec<u8>, RuntimeError> {
        use rusty_asn1_der as der;
        let (key_len, cipher_oid, iv_len) = match cipher.to_ascii_lowercase().as_str() {
            "aes-128-cbc" => (16, AES_128_CBC_OID.as_slice(), 16),
            "aes-192-cbc" => (24, AES_192_CBC_OID.as_slice(), 16),
            "aes-256-cbc" => (32, AES_256_CBC_OID.as_slice(), 16),
            "des-ede3-cbc" => (24, DES_EDE3_CBC_OID.as_slice(), 8),
            _ => return Err(unknown_cipher_error(rt)),
        };
        let mut salt = [0u8; 16];
        let mut iv = vec![0u8; iv_len];
        rusty_web_crypto::get_random_values(&mut salt)
            .map_err(|error| crypto_error(format!("private key export: {error}")))?;
        rusty_web_crypto::get_random_values(&mut iv)
            .map_err(|error| crypto_error(format!("private key export: {error}")))?;
        let key = pbkdf2(passphrase, &salt, 2048, key_len, "sha256")?;
        let ciphertext = if iv_len == 8 {
            des_ede3_cbc(&key, &iv, plaintext, false, true)
        } else {
            rusty_web_crypto::aes_cbc_encrypt(&key, &iv, plaintext)
        }
        .map_err(|error| crypto_error(format!("private key export: {error}")))?;
        let prf = der::enc_sequence(&[der::enc_oid(&HMAC_SHA256_OID), der::enc_null()]);
        let pbkdf2_params = der::enc_sequence(&[
            der::enc_octet_string(&salt),
            der::enc_integer_small(2048),
            prf,
        ]);
        let kdf = der::enc_sequence(&[der::enc_oid(&PBKDF2_OID), pbkdf2_params]);
        let encryption = der::enc_sequence(&[der::enc_oid(cipher_oid), der::enc_octet_string(&iv)]);
        let pbes2_params = der::enc_sequence(&[kdf, encryption]);
        let algorithm = der::enc_sequence(&[der::enc_oid(&PBES2_OID), pbes2_params]);
        Ok(der::enc_sequence(&[
            algorithm,
            der::enc_octet_string(&ciphertext),
        ]))
    }

    fn x25519_keypair_to_pem(scalar: &[u8], pubkey: &[u8]) -> (String, String) {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(&X25519_OID)]);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&der::enc_octet_string(scalar)),
        ]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(pubkey)]);
        (
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        )
    }
    fn x448_keypair_to_pem(scalar: &[u8], pubkey: &[u8]) -> (String, String) {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(&X448_OID)]);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&der::enc_octet_string(scalar)),
        ]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(pubkey)]);
        (
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        )
    }
    fn ed448_keypair_to_pem(seed: &[u8], pubkey: &[u8]) -> (String, String) {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(&ED448_OID)]);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&der::enc_octet_string(seed)),
        ]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(pubkey)]);
        (
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        )
    }

    fn key_alg_oid(pem: &str) -> Option<Vec<u64>> {

        if pem.contains("-----BEGIN EC PRIVATE KEY-----") && parse_ec_private_key(pem).is_some() {
            return Some(EC_PUBKEY_OID.to_vec());
        }

        if !pem.contains("-----BEGIN PRIVATE KEY-----")
            && !pem.contains("-----BEGIN PUBLIC KEY-----")
        {
            return None;
        }
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let first = rd.read_tlv().ok()?;

        let alg = if first.tag == rusty_asn1_der::TAG_INTEGER {
            rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?
        } else {
            first
        };
        let mut ar = rusty_asn1_der::DerReader::new(alg.content);
        ar.read_tlv().ok().and_then(|oid| oid.as_oid().ok())
    }
    fn is_dsa_key_pem(pem: &str) -> bool {
        pem.contains("-----BEGIN DSA ")
            || matches!(key_alg_oid(pem).as_deref(), Some(oid) if oid == DSA_OID)
    }

    fn parse_ed25519_priv(pem: &str) -> Option<Vec<u8>> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let pk = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
        let inner = rusty_asn1_der::parse_single(pk.content).ok()?;
        Some(inner.content.to_vec())
    }

    fn parse_ed25519_pub(pem: &str) -> Option<Vec<u8>> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let bitstr = rd.read_tag(rusty_asn1_der::TAG_BIT_STRING).ok()?;
        Some(bitstr.content[1..].to_vec())
    }

    fn ed25519_keypair_to_pem(seed: &[u8], pubkey: &[u8]) -> (String, String) {
        use rusty_asn1_der as der;
        let alg_id = der::enc_sequence(&[der::enc_oid(&ED25519_OID)]);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&der::enc_octet_string(seed)),
        ]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(pubkey)]);
        (
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        )
    }

    fn wants_ieee_p1363(rt: &mut Runtime, v: &Value) -> bool {
        matches!(v, Value::Object(id)
            if matches!(rt.object_get(*id, "dsaEncoding"), Value::String(ref s) if s.as_str() == "ieee-p1363"))
    }

    fn is_pss_padding(rt: &mut Runtime, v: &Value) -> bool {
        matches!(v, Value::Object(id)
            if matches!(rt.object_get(*id, "padding"), Value::Number(n) if n == 6.0))
    }

    fn pss_max_salt_len(n: &[u8], hlen: usize) -> usize {
        let mut mod_bits = n.len() * 8;
        for &b in n {
            if b == 0 {
                mod_bits -= 8;
            } else {
                mod_bits -= b.leading_zeros() as usize;
                break;
            }
        }
        let em_len = (mod_bits.saturating_sub(1) + 7) / 8;
        em_len.saturating_sub(hlen + 2)
    }

    fn pss_salt_len(rt: &mut Runtime, key: &Value, n: &[u8], hlen: usize) -> usize {
        let requested = match key {
            Value::Object(id) => match rt.object_get(*id, "saltLength") {
                Value::Number(x) if x.is_finite() => Some(x as i64),
                _ => None,
            },
            _ => None,
        };
        match requested {
            Some(-1) => hlen,
            Some(v) if v >= 0 => v as usize,
            _ => pss_max_salt_len(n, hlen),
        }
    }

    fn ed25519_reject_digest(rt: &mut Runtime, alg: Option<&Value>) -> Result<(), RuntimeError> {
        match alg {
            None | Some(Value::Undefined) | Some(Value::Null) => Ok(()),
            _ => Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_OSSL_INVALID_DIGEST",
                "error:1C80007A:Provider routines::invalid digest",
            )),
        }
    }

    fn eddsa_context(rt: &mut Runtime, key: &Value) -> Result<Vec<u8>, RuntimeError> {
        let Value::Object(id) = key else {
            return Ok(Vec::new());
        };
        let context = rt.object_get(*id, "context");
        if matches!(context, Value::Undefined) {
            return Ok(Vec::new());
        }
        let bytes = extract_bytes(rt, &context);
        if bytes.len() > 255 {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                "context string must be at most 255 bytes",
            ));
        }
        Ok(bytes)
    }

    fn agreement_key_pem(
        rt: &mut Runtime,
        value: &Value,
        path: &str,
        private: bool,
    ) -> Result<String, RuntimeError> {
        if let Value::Object(options) = value {
            if value_string(Some(&rt.object_get(*options, "format"))) == "jwk" {
                if let Value::Object(key) = rt.object_get(*options, "key") {
                    let has_private = matches!(rt.object_get(key, "d"), Value::String(_))
                        || matches!(rt.object_get(key, "priv"), Value::String(_));
                    return checked_jwk_to_pem(
                        rt,
                        key,
                        if private || has_private {
                            "private"
                        } else {
                            "public"
                        },
                    );
                }
            }
        }
        key_as_pem(rt, value).ok_or_else(|| invalid_property_value(rt, path, value))
    }

    fn checked_jwk_to_pem(
        rt: &mut Runtime,
        jwk: ObjectRef,
        want: &str,
    ) -> Result<String, RuntimeError> {
        let kty = rt.object_get(jwk, "kty");
        let private_field = if matches!(&kty, Value::String(s) if s.as_str() == "AKP") {
            "priv"
        } else {
            "d"
        };
        if want != "private" || matches!(rt.object_get(jwk, private_field), Value::String(_)) {
            if let Some(pem) = jwk_to_pem(rt, jwk, want) {
                return Ok(pem);
            }
        }
        let message = match kty {
            Value::String(kty) if matches!(kty.as_str(), "RSA" | "EC" | "OKP" | "AKP") => {
                format!("Invalid JWK {} key", kty.as_str())
            }
            Value::String(kty) => format!("{} is not a supported JWK key type", kty.as_str()),
            _ => "Invalid JWK format".into(),
        };
        Err(coded_crypto_error(
            rt,
            "TypeError",
            "ERR_CRYPTO_INVALID_JWK",
            &message,
        ))
    }

    fn key_as_pem(rt: &mut Runtime, v: &Value) -> Option<String> {
        fn selected_key_block(text: &str) -> String {

            for kind in [
                "EC PRIVATE KEY",
                "DSA PRIVATE KEY",
                "RSA PRIVATE KEY",
                "ENCRYPTED PRIVATE KEY",
                "PRIVATE KEY",
                "PUBLIC KEY",
            ] {
                let begin = format!("-----BEGIN {kind}-----");
                let end = format!("-----END {kind}-----");
                if let Some(start) = text.find(&begin) {
                    if let Some(stop) = text[start..].find(&end) {
                        let stop = start + stop + end.len();
                        let selected = &text[start..stop];
                        if kind == "EC PRIVATE KEY" {
                            let param_begin = "-----BEGIN EC PARAMETERS-----";
                            let param_end = "-----END EC PARAMETERS-----";
                            if let Some(param_start) = text.find(param_begin) {
                                if let Some(param_stop) = text[param_start..].find(param_end) {
                                    let param_stop = param_start + param_stop + param_end.len();
                                    return format!(
                                        "{}\n{selected}",
                                        &text[param_start..param_stop]
                                    );
                                }
                            }
                        }
                        return selected.to_string();
                    }
                }
            }
            text.to_string()
        }
        fn byte_key_as_pem(bytes: Vec<u8>, key_type: Option<&str>) -> Option<String> {

            let bytes = if key_type.is_some() {
                rusty_asn1_der::ber::normalize_containers(&bytes).unwrap_or(bytes)
            } else {
                bytes
            };
            if let Some(text) = String::from_utf8(bytes.clone())
                .ok()
                .filter(|_| key_type.is_none())
            {
                if text.contains("-----BEGIN") {
                    return Some(selected_key_block(&text));
                }
            }
            let label = match key_type {

                Some("pkcs8")
                    if rusty_asn1_der::parse_single(&bytes).ok().and_then(|outer| {
                        let mut reader = rusty_asn1_der::DerReader::new(outer.content);
                        reader.read_tlv().ok().map(|first| first.tag)
                    }) == Some(rusty_asn1_der::TAG_SEQUENCE) =>
                {
                    "ENCRYPTED PRIVATE KEY"
                }
                Some("pkcs8") => "PRIVATE KEY",
                Some("spki") => "PUBLIC KEY",

                Some("pkcs1") => {
                    let private = rusty_asn1_der::parse_single(&bytes)
                        .ok()
                        .and_then(|outer| {
                            let mut reader = rusty_asn1_der::DerReader::new(outer.content);
                            reader.read_tag(rusty_asn1_der::TAG_INTEGER).ok()
                        })
                        .is_some_and(|first| first.content == [0]);
                    if private {
                        "RSA PRIVATE KEY"
                    } else {
                        "PUBLIC KEY"
                    }
                }
                Some("sec1") => "EC PRIVATE KEY",
                _ => return None,
            };
            Some(pem_wrap(label, &bytes))
        }
        match v {
            Value::String(s) if s.as_str().contains("BEGIN") => {
                Some(selected_key_block(s.as_str()))
            }
            Value::Object(id) => {
                let format = value_string(Some(&rt.object_get(*id, "format")));

                if matches!(format.as_str(), "raw-public" | "raw-private" | "raw-seed") {
                    let ctor_name = if format == "raw-public" {
                        "createPublicKey"
                    } else {
                        "createPrivateKey"
                    };
                    let crypto = match rt.global_get("__cruft_node_crypto") {
                        Value::Object(c) => c,
                        _ => return None,
                    };
                    let ctor = rt.object_get(crypto, ctor_name);
                    let key = rt
                        .call_function(ctor, Value::Object(crypto), vec![v.clone()])
                        .ok()?;
                    let Value::Object(key) = key else { return None };
                    return match key_object_slot(rt, key, "__cruft_key_pem") {
                        Value::String(pem) => Some(pem.as_str().to_string()),
                        _ => None,
                    };
                }
                let encoding = value_string(Some(&rt.object_get(*id, "encoding")));
                let key_type = value_string(Some(&rt.object_get(*id, "type")));
                if encoding == "hex" {
                    if let Value::String(key) = rt.object_get(*id, "key") {
                        return byte_key_as_pem(hex_str_to_bytes(key.as_str()), Some(&key_type));
                    }
                }
                if format == "jwk" {
                    if let Value::Object(jwk) = rt.object_get(*id, "key") {
                        let want = if matches!(rt.object_get(jwk, "d"), Value::String(_)) {
                            "private"
                        } else {
                            "public"
                        };
                        if let Some(pem) = jwk_to_pem(rt, jwk, want) {
                            return Some(pem);
                        }
                    }
                }
                if matches!(format.as_str(), "raw-private" | "raw-public") {
                    let key = rt.object_get(*id, "key");
                    let bytes = extract_bytes(rt, &key);
                    let mut kind = value_string(Some(&key_object_slot(
                        rt,
                        *id,
                        "__cruft_asymmetric_key_type",
                    )));

                    if kind.is_empty() {
                        kind = value_string(Some(&rt.object_get(*id, "asymmetricKeyType")));
                    }
                    if matches!(kind.as_str(), "ed25519" | "ed448" | "x25519" | "x448")
                        && bytes.len()
                            == match kind.as_str() {
                                "ed25519" | "x25519" => 32,
                                "ed448" => 57,
                                "x448" => 56,
                                _ => unreachable!(),
                            }
                    {
                        let public = if format == "raw-private" {
                            match kind.as_str() {
                                "ed25519" => rusty_web_crypto::ed25519_public_key(&bytes),
                                "ed448" => cached_ed448_public_key(&bytes),
                                "x25519" => rusty_web_crypto::x25519_base(&bytes),
                                "x448" => rusty_web_crypto::x448_base(&bytes),
                                _ => unreachable!(),
                            }
                        } else {
                            bytes.clone()
                        };
                        let (private_pem, public_pem) = match kind.as_str() {
                            "ed25519" => ed25519_keypair_to_pem(&bytes, &public),
                            "ed448" => ed448_keypair_to_pem(&bytes, &public),
                            "x25519" => x25519_keypair_to_pem(&bytes, &public),
                            "x448" => x448_keypair_to_pem(&bytes, &public),
                            _ => unreachable!(),
                        };
                        return Some(if format == "raw-private" {
                            private_pem
                        } else {
                            public_pem
                        });
                    }
                    if kind == "ec" {
                        let curve = value_string(Some(&rt.object_get(*id, "namedCurve")));
                        let curve = ecdh_curve(&curve)?;
                        let width = curve.coord_bytes;
                        if format == "raw-private" && bytes.len() == width {
                            let point = ecdh_pubkey_curve(&curve, &bytes);
                            return Some(
                                ec_keypair_to_pem_curve(
                                    &curve,
                                    &bytes,
                                    &point[1..1 + width],
                                    &point[1 + width..],
                                )
                                .0,
                            );
                        }
                        if format == "raw-public" {
                            let point =
                                rusty_web_crypto::ec_decode_sec1_point(&curve, &bytes).ok()?;
                            return Some(
                                ec_keypair_to_pem_curve(
                                    &curve,
                                    &[],
                                    &point[1..1 + width],
                                    &point[1 + width..],
                                )
                                .1,
                            );
                        }
                    }
                }

                if let Value::String(s) = key_object_slot(rt, *id, "__cruft_key_pem") {
                    if s.as_str().contains("BEGIN") {
                        return Some(selected_key_block(s.as_str()));
                    }
                }
                match rt.object_get(*id, "key") {
                    Value::String(s) if format == "der" => {
                        byte_key_as_pem(s.as_bytes().to_vec(), Some(&key_type))
                    }
                    Value::String(s) if s.as_str().contains("BEGIN") => {
                        Some(selected_key_block(s.as_str()))
                    }

                    nested @ Value::Object(_) => {

                        if format == "der" {
                            let der_type = value_string(Some(&rt.object_get(*id, "type")));
                            return byte_key_as_pem(extract_bytes(rt, &nested), Some(&der_type));
                        }
                        if let Some(pem) = key_as_pem(rt, &nested) {
                            return Some(pem);
                        }
                        None
                    }
                    _ => byte_key_as_pem(extract_bytes(rt, v), None),
                }
            }
            _ => None,
        }
    }

    fn public_pem_from_private(pem: &str) -> Option<String> {
        if key_type_of(pem).starts_with("ml-kem-") {
            let (params, ek) = mlkem_encapsulation_key(pem)?;
            return Some(mlkem_public_pem(params, &ek));
        }
        if key_type_of(pem).starts_with("ml-dsa-") {
            let (params, pk) = mldsa_public_key(pem)?;
            return Some(mldsa_public_pem(params, &pk));
        }
        if key_type_of(pem).starts_with("slh-dsa-") {
            let (params, pk) = slh_public_key(pem)?;
            return Some(slh_public_pem(&params, &pk));
        }
        match key_type_of(pem) {
            "rsa" | "rsa-pss" => {
                let [n, e, d, p, q, dp, dq, qi] = parse_rsa_priv(pem)?;
                Some(rsa_keypair_to_pem(&n, &e, &d, &p, &q, &dp, &dq, &qi).1)
            }
            "ec" => {
                let (curve, scalar) = parse_ec_private_key(pem)?;
                let point = ecdh_pubkey_curve(&curve, &scalar);
                let width = curve.coord_bytes;
                Some(
                    ec_keypair_to_pem_curve(
                        &curve,
                        &scalar,
                        &point[1..1 + width],
                        &point[1 + width..],
                    )
                    .1,
                )
            }
            "ed25519" => {
                let seed = parse_ed25519_priv(pem)?;
                Some(ed25519_keypair_to_pem(&seed, &rusty_web_crypto::ed25519_public_key(&seed)).1)
            }
            "ed448" => {
                let seed = parse_ed25519_priv(pem)?;
                Some(ed448_keypair_to_pem(&seed, &cached_ed448_public_key(&seed)).1)
            }
            "x25519" => {
                let scalar = parse_ed25519_priv(pem)?;
                Some(x25519_keypair_to_pem(&scalar, &rusty_web_crypto::x25519_base(&scalar)).1)
            }
            "x448" => {
                let scalar = parse_ed25519_priv(pem)?;
                Some(x448_keypair_to_pem(&scalar, &rusty_web_crypto::x448_base(&scalar)).1)
            }
            _ => None,
        }
    }

    const EC_PUBKEY_OID: [u64; 6] = [1, 2, 840, 10045, 2, 1];
    const P256_CURVE_OID: [u64; 7] = [1, 2, 840, 10045, 3, 1, 7];
    fn ec_keypair_to_pem(d: &[u8], x: &[u8], y: &[u8]) -> (String, String) {
        ec_keypair_to_pem_curve(&rusty_web_crypto::curve_p256(), d, x, y)
    }
    fn ec_curve_oid(curve: &rusty_web_crypto::Curve) -> Option<Vec<u64>> {
        match curve.coord_bytes {
            28 => Some(vec![1, 3, 132, 0, 33]),
            32 if curve.a.cmp(&rusty_web_crypto::BigUInt::zero()) == std::cmp::Ordering::Equal => {
                Some(vec![1, 3, 132, 0, 10])
            }
            32 => Some(P256_CURVE_OID.to_vec()),
            48 => Some(vec![1, 3, 132, 0, 34]),
            66 => Some(vec![1, 3, 132, 0, 35]),
            _ => None,
        }
    }
    fn ec_keypair_to_pem_curve(
        curve: &rusty_web_crypto::Curve,
        d: &[u8],
        x: &[u8],
        y: &[u8],
    ) -> (String, String) {
        use rusty_asn1_der as der;
        let mut point = vec![0x04u8];
        point.extend_from_slice(x);
        point.extend_from_slice(y);
        let curve_oid = ec_curve_oid(curve).expect("supported EC key carrier curve");
        let alg_id = der::enc_sequence(&[der::enc_oid(&EC_PUBKEY_OID), der::enc_oid(&curve_oid)]);

        let sec1 = der::enc_sequence(&[
            der::enc_integer_small(1),
            der::enc_octet_string(d),
            der::enc_context_constructed(1, &der::enc_bit_string(&point)),
        ]);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&sec1),
        ]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(&point)]);
        (
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        )
    }

    fn ec_curve_from_oid(oid: &[u64]) -> Option<rusty_web_crypto::Curve> {
        match oid {
            [1, 2, 840, 10045, 3, 1, 7] => Some(rusty_web_crypto::curve_p256()),
            [1, 3, 132, 0, 33] => Some(rusty_web_crypto::curve_secp224r1()),
            [1, 3, 132, 0, 10] => Some(rusty_web_crypto::curve_secp256k1()),
            [1, 3, 132, 0, 34] => Some(rusty_web_crypto::curve_p384()),
            [1, 3, 132, 0, 35] => Some(rusty_web_crypto::curve_p521()),
            _ => None,
        }
    }
    fn ec_curve_name_from_oid(oid: &[u64]) -> Option<&'static str> {
        match oid {
            [1, 2, 840, 10045, 3, 1, 7] => Some("prime256v1"),
            [1, 3, 132, 0, 33] => Some("secp224r1"),
            [1, 3, 132, 0, 10] => Some("secp256k1"),
            [1, 3, 132, 0, 34] => Some("secp384r1"),
            [1, 3, 132, 0, 35] => Some("secp521r1"),
            _ => None,
        }
    }
    fn ec_curve_name_from_pem(pem: &str) -> Option<&'static str> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let first = rd.read_tlv().ok()?;
        let alg = if first.tag == rusty_asn1_der::TAG_INTEGER {
            rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?
        } else {
            first
        };
        let mut ar = rusty_asn1_der::DerReader::new(alg.content);
        let alg_oid = ar.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?;
        if alg_oid != EC_PUBKEY_OID {
            return None;
        }
        ec_curve_name_from_oid(&ar.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?)
    }
    fn parse_ec_algorithm(alg: &[u8]) -> Option<rusty_web_crypto::Curve> {
        let mut rd = rusty_asn1_der::DerReader::new(alg);
        let alg_oid = rd.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?;
        if alg_oid != [1, 2, 840, 10045, 2, 1] {
            return None;
        }
        let curve_oid = rd.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?;
        ec_curve_from_oid(&curve_oid)
    }
    fn parse_ec_public_key(pem: &str) -> Option<(rusty_web_crypto::Curve, Vec<u8>, Vec<u8>)> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let alg = rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let curve = parse_ec_algorithm(alg.content)?;
        let bitstr = rd.read_tag(rusty_asn1_der::TAG_BIT_STRING).ok()?;
        let pt = bitstr.content.get(1..)?;
        let width = curve.coord_bytes;
        if pt.len() != 1 + 2 * width || pt[0] != 0x04 {
            return None;
        }
        Some((curve, pt[1..1 + width].to_vec(), pt[1 + width..].to_vec()))
    }
    fn parse_ec_private_key(pem: &str) -> Option<(rusty_web_crypto::Curve, Vec<u8>)> {
        let parameter_curve = if let Some(start) = pem.find("-----BEGIN EC PARAMETERS-----") {
            let end_marker = "-----END EC PARAMETERS-----";
            let stop = start + pem[start..].find(end_marker)? + end_marker.len();
            let parameter_der = pem_to_der(&pem[start..stop]);
            let oid = rusty_asn1_der::parse_single(&parameter_der).ok()?;
            ec_curve_from_oid(&oid.as_oid().ok()?)
        } else {
            None
        };
        let key_text = if let Some(start) = pem.find("-----BEGIN EC PRIVATE KEY-----") {
            let end_marker = "-----END EC PRIVATE KEY-----";
            let stop = start + pem[start..].find(end_marker)? + end_marker.len();
            &pem[start..stop]
        } else {
            pem
        };
        let der = pem_to_der(key_text);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        let second = rd.read_tlv().ok()?;
        let (curve, scalar) = if second.tag == rusty_asn1_der::TAG_SEQUENCE {
            let curve = parse_ec_algorithm(second.content)?;
            let wrapped = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
            let sec1 = rusty_asn1_der::parse_single(wrapped.content).ok()?;
            let mut inner = rusty_asn1_der::DerReader::new(sec1.content);
            inner.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
            (
                curve,
                inner
                    .read_tag(rusty_asn1_der::TAG_OCTET_STRING)
                    .ok()?
                    .content,
            )
        } else if second.tag == rusty_asn1_der::TAG_OCTET_STRING {
            let mut curve = parameter_curve;
            if curve.is_none() && rd.peek_tag() == Some(0xA0) {
                let tagged = rd.read_tlv().ok()?;
                let oid = rusty_asn1_der::parse_single(tagged.content).ok()?;
                curve = ec_curve_from_oid(&oid.as_oid().ok()?);
            }
            (curve?, second.content)
        } else {
            return None;
        };
        if scalar.len() != curve.coord_bytes {
            return None;
        }
        Some((curve, scalar.to_vec()))
    }
    fn parse_ec_pub(pem: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let (curve, x, y) = parse_ec_public_key(pem)?;
        (curve.coord_bytes == 32).then_some((x, y))
    }

    fn ecdsa_raw_to_der(raw: &[u8]) -> Vec<u8> {
        ecdsa_raw_to_der_width(raw, 32)
    }
    fn ecdsa_raw_to_der_width(raw: &[u8], width: usize) -> Vec<u8> {
        use rusty_asn1_der as der;
        der::enc_sequence(&[
            der::enc_integer_unsigned(&raw[..width]),
            der::enc_integer_unsigned(&raw[width..]),
        ])
    }

    fn ecdsa_der_to_raw(sig: &[u8]) -> Option<Vec<u8>> {
        ecdsa_der_to_raw_width(sig, 32)
    }
    fn ecdsa_der_to_raw_width(sig: &[u8], width: usize) -> Option<Vec<u8>> {
        let seq = rusty_asn1_der::parse_single(sig).ok()?;
        if seq.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(seq.content);
        let r = strip_int_sign(rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
        let s = strip_int_sign(rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
        let pad = |v: &[u8]| {
            if v.len() > width {
                return None;
            }
            let mut o = vec![0u8; width];
            let n = v.len();
            o[width - n..].copy_from_slice(v);
            Some(o)
        };
        let mut out = pad(&r)?;
        out.extend_from_slice(&pad(&s)?);
        Some(out)
    }

    const DSA_OID: [u64; 6] = [1, 2, 840, 10040, 4, 1];
    type DsaParams = (Vec<u8>, Vec<u8>, Vec<u8>);

    fn parse_dsa_params(content: &[u8]) -> Option<DsaParams> {
        let mut rd = rusty_asn1_der::DerReader::new(content);
        let integer = |rd: &mut rusty_asn1_der::DerReader<'_>| {
            Some(strip_int_sign(
                rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content,
            ))
        };
        Some((integer(&mut rd)?, integer(&mut rd)?, integer(&mut rd)?))
    }

    fn parse_dsa_algorithm(content: &[u8]) -> Option<DsaParams> {
        let mut rd = rusty_asn1_der::DerReader::new(content);
        let oid = rd.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?;
        if oid != DSA_OID {
            return None;
        }
        parse_dsa_params(rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?.content)
    }

    fn parse_dsa_private_key(pem: &str) -> Option<(DsaParams, Vec<u8>, Vec<u8>)> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        let second = rd.read_tlv().ok()?;
        if second.tag == rusty_asn1_der::TAG_INTEGER {
            let p = strip_int_sign(second.content);
            let q = strip_int_sign(rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
            let g = strip_int_sign(rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
            let y = strip_int_sign(rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
            let x = strip_int_sign(rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
            return Some(((p, q, g), y, x));
        }
        if second.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let params = parse_dsa_algorithm(second.content)?;
        let wrapped = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
        let x_tlv = rusty_asn1_der::parse_single(wrapped.content).ok()?;
        if x_tlv.tag != rusty_asn1_der::TAG_INTEGER {
            return None;
        }
        let x = strip_int_sign(x_tlv.content);
        let y = rusty_web_crypto::dsa_public_key(&params.0, &params.2, &x).ok()?;
        Some((params, y, x))
    }

    fn parse_dsa_public_key(pem: &str) -> Option<(DsaParams, Vec<u8>)> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let alg = rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let params = parse_dsa_algorithm(alg.content)?;
        let bit_string = rd.read_tag(rusty_asn1_der::TAG_BIT_STRING).ok()?;
        let y_tlv = rusty_asn1_der::parse_single(bit_string.content.get(1..)?).ok()?;
        (y_tlv.tag == rusty_asn1_der::TAG_INTEGER).then(|| (params, strip_int_sign(y_tlv.content)))
    }

    fn dsa_private_key_to_pkcs8_der(pem: &str) -> Option<Vec<u8>> {
        use rusty_asn1_der as der;
        let ((p, q, g), _y, x) = parse_dsa_private_key(pem)?;
        let params = der::enc_sequence(&[
            der::enc_integer_unsigned(&p),
            der::enc_integer_unsigned(&q),
            der::enc_integer_unsigned(&g),
        ]);
        let algorithm = der::enc_sequence(&[der::enc_oid(&DSA_OID), params]);
        Some(der::enc_sequence(&[
            der::enc_integer_small(0),
            algorithm,
            der::enc_octet_string(&der::enc_integer_unsigned(&x)),
        ]))
    }

    fn dsa_keypair_to_pem(p: &[u8], q: &[u8], g: &[u8], x: &[u8], y: &[u8]) -> (String, String) {
        use rusty_asn1_der as der;
        let params = der::enc_sequence(&[
            der::enc_integer_unsigned(p),
            der::enc_integer_unsigned(q),
            der::enc_integer_unsigned(g),
        ]);
        let algorithm = der::enc_sequence(&[der::enc_oid(&DSA_OID), params]);
        let private = der::enc_sequence(&[
            der::enc_integer_small(0),
            algorithm.clone(),
            der::enc_octet_string(&der::enc_integer_unsigned(x)),
        ]);
        let public = der::enc_sequence(&[
            algorithm,
            der::enc_bit_string(&der::enc_integer_unsigned(y)),
        ]);
        (
            pem_wrap("PRIVATE KEY", &private),
            pem_wrap("PUBLIC KEY", &public),
        )
    }

    type DhParams = (Vec<u8>, Vec<u8>);

    fn parse_dh_algorithm(content: &[u8]) -> Option<DhParams> {
        let mut rd = rusty_asn1_der::DerReader::new(content);
        let oid = rd.read_tag(rusty_asn1_der::TAG_OID).ok()?.as_oid().ok()?;
        if oid != DH_OID {
            return None;
        }
        let mut params =
            rusty_asn1_der::DerReader::new(rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?.content);
        let p = strip_int_sign(params.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
        let g = strip_int_sign(params.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content);
        (!p.is_empty() && !g.is_empty()).then_some((p, g))
    }

    fn parse_dh_private_key(pem: &str) -> Option<(DhParams, Vec<u8>)> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        let params = parse_dh_algorithm(rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?.content)?;
        let wrapped = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
        let scalar = rusty_asn1_der::parse_single(wrapped.content).ok()?;
        (scalar.tag == rusty_asn1_der::TAG_INTEGER)
            .then(|| (params, strip_int_sign(scalar.content)))
    }

    fn parse_dh_public_key(pem: &str) -> Option<(DhParams, Vec<u8>)> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let params = parse_dh_algorithm(rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?.content)?;
        let bits = rd.read_tag(rusty_asn1_der::TAG_BIT_STRING).ok()?;
        let value = rusty_asn1_der::parse_single(bits.content.get(1..)?).ok()?;
        (value.tag == rusty_asn1_der::TAG_INTEGER).then(|| (params, strip_int_sign(value.content)))
    }

    fn dh_keypair_to_pem(params: &DhParams, private: &[u8], public: &[u8]) -> (String, String) {
        use rusty_asn1_der as der;
        let algorithm = der::enc_sequence(&[
            der::enc_oid(&DH_OID),
            der::enc_sequence(&[
                der::enc_integer_unsigned(&params.0),
                der::enc_integer_unsigned(&params.1),
            ]),
        ]);
        let private = der::enc_sequence(&[
            der::enc_integer_small(0),
            algorithm.clone(),
            der::enc_octet_string(&der::enc_integer_unsigned(private)),
        ]);
        let public = der::enc_sequence(&[
            algorithm,
            der::enc_bit_string(&der::enc_integer_unsigned(public)),
        ]);
        (
            pem_wrap("PRIVATE KEY", &private),
            pem_wrap("PUBLIC KEY", &public),
        )
    }

    const RSA_OID: [u64; 7] = [1, 2, 840, 113549, 1, 1, 1];
    fn pem_wrap(label: &str, der: &[u8]) -> String {
        let b64 = base64_encode(der);
        let mut body = String::new();
        let mut i = 0;
        while i < b64.len() {
            let end = (i + 64).min(b64.len());
            body.push_str(&b64[i..end]);
            body.push('\n');
            i = end;
        }
        format!("-----BEGIN {label}-----\n{body}-----END {label}-----\n")
    }
    #[allow(clippy::too_many_arguments)]
    fn rsa_keypair_to_pem(
        n: &[u8],
        e: &[u8],
        d: &[u8],
        p: &[u8],
        q: &[u8],
        dp: &[u8],
        dq: &[u8],
        qinv: &[u8],
    ) -> (String, String) {
        use rusty_asn1_der as der;

        let rsa_priv = der::enc_sequence(&[
            der::enc_integer_small(0),
            der::enc_integer_unsigned(n),
            der::enc_integer_unsigned(e),
            der::enc_integer_unsigned(d),
            der::enc_integer_unsigned(p),
            der::enc_integer_unsigned(q),
            der::enc_integer_unsigned(dp),
            der::enc_integer_unsigned(dq),
            der::enc_integer_unsigned(qinv),
        ]);
        let alg_id = der::enc_sequence(&[der::enc_oid(&RSA_OID), der::enc_null()]);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&rsa_priv),
        ]);

        let rsa_pub =
            der::enc_sequence(&[der::enc_integer_unsigned(n), der::enc_integer_unsigned(e)]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(&rsa_pub)]);
        (
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        )
    }

    fn pss_digest_oid(name: &str) -> Option<&'static [u64]> {
        match name.to_ascii_lowercase().as_str() {
            "sha1" => Some(&[1, 3, 14, 3, 2, 26]),
            "sha256" => Some(&[2, 16, 840, 1, 101, 3, 4, 2, 1]),
            "sha384" => Some(&[2, 16, 840, 1, 101, 3, 4, 2, 2]),
            "sha512" => Some(&[2, 16, 840, 1, 101, 3, 4, 2, 3]),
            _ => None,
        }
    }

    fn pss_digest_len(name: &str) -> Option<usize> {
        match name.to_ascii_lowercase().as_str() {
            "sha1" => Some(20),
            "sha256" => Some(32),
            "sha384" => Some(48),
            "sha512" => Some(64),
            _ => None,
        }
    }

    fn pss_hash_algorithm(name: &str) -> Option<Vec<u8>> {
        use rusty_asn1_der as der;
        Some(der::enc_sequence(&[
            der::enc_oid(pss_digest_oid(name)?),
            der::enc_null(),
        ]))
    }

    #[allow(clippy::too_many_arguments)]
    fn rsa_pss_keypair_to_pem(
        n: &[u8],
        e: &[u8],
        d: &[u8],
        p: &[u8],
        q: &[u8],
        dp: &[u8],
        dq: &[u8],
        qinv: &[u8],
        hash: Option<&str>,
        mgf_hash: Option<&str>,
        salt_length: Option<usize>,
    ) -> Option<(String, String)> {
        use rusty_asn1_der as der;
        let rsa_priv = der::enc_sequence(&[
            der::enc_integer_small(0),
            der::enc_integer_unsigned(n),
            der::enc_integer_unsigned(e),
            der::enc_integer_unsigned(d),
            der::enc_integer_unsigned(p),
            der::enc_integer_unsigned(q),
            der::enc_integer_unsigned(dp),
            der::enc_integer_unsigned(dq),
            der::enc_integer_unsigned(qinv),
        ]);
        let mut params = Vec::new();
        if let Some(hash) = hash {
            params.push(der::enc_context_constructed(0, &pss_hash_algorithm(hash)?));
        }
        if let Some(mgf_hash) = mgf_hash {
            let mgf = der::enc_sequence(&[der::enc_oid(&MGF1_OID), pss_hash_algorithm(mgf_hash)?]);
            params.push(der::enc_context_constructed(1, &mgf));
        }
        if let Some(salt_length) = salt_length {
            params.push(der::enc_context_constructed(
                2,
                &der::enc_integer_small(salt_length as u64),
            ));
        }
        let mut algorithm = vec![der::enc_oid(&RSASSA_PSS_OID)];
        if !params.is_empty() {
            algorithm.push(der::enc_sequence(&params));
        }
        let alg_id = der::enc_sequence(&algorithm);
        let pkcs8 = der::enc_sequence(&[
            der::enc_integer_small(0),
            alg_id.clone(),
            der::enc_octet_string(&rsa_priv),
        ]);
        let rsa_pub =
            der::enc_sequence(&[der::enc_integer_unsigned(n), der::enc_integer_unsigned(e)]);
        let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(&rsa_pub)]);
        Some((
            pem_wrap("PRIVATE KEY", &pkcs8),
            pem_wrap("PUBLIC KEY", &spki),
        ))
    }

    fn ecdh_curve(name: &str) -> Option<rusty_web_crypto::Curve> {
        match name {
            "prime256v1" | "secp256r1" | "p-256" | "P-256" => Some(rusty_web_crypto::curve_p256()),
            "secp224r1" | "p-224" | "P-224" => Some(rusty_web_crypto::curve_secp224r1()),
            "secp256k1" => Some(rusty_web_crypto::curve_secp256k1()),
            "secp384r1" | "p-384" | "P-384" => Some(rusty_web_crypto::curve_p384()),
            "secp521r1" | "p-521" | "P-521" => Some(rusty_web_crypto::curve_p521()),
            _ => None,
        }
    }
    fn ecdh_pubkey_curve(c: &rusty_web_crypto::Curve, d_bytes: &[u8]) -> Vec<u8> {
        let d = rusty_web_crypto::BigUInt::from_be_bytes(d_bytes);
        match rusty_web_crypto::ec_scalar_mul(c, &d, &c.g) {
            rusty_web_crypto::P256Point::Affine { x, y } => {
                let mut o = vec![0x04u8];
                o.extend_from_slice(&x.to_be_bytes(c.coord_bytes));
                o.extend_from_slice(&y.to_be_bytes(c.coord_bytes));
                o
            }
            _ => Vec::new(),
        }
    }
    fn ecdh_public_key_format(
        rt: &mut Runtime,
        uncompressed: &[u8],
        format: Option<&Value>,
    ) -> Result<Vec<u8>, RuntimeError> {
        let format = match format {
            None | Some(Value::Undefined) => return Ok(uncompressed.to_vec()),
            Some(Value::String(value)) => value.as_str(),
            Some(Value::Number(value)) => {
                let display = if value.fract() == 0.0 {
                    (*value as i64).to_string()
                } else {
                    value.to_string()
                };
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_CRYPTO_ECDH_INVALID_FORMAT",
                    &format!("Invalid ECDH format: {display}"),
                ));
            }
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_CRYPTO_ECDH_INVALID_FORMAT",
                    "Invalid ECDH format",
                ));
            }
        };
        if uncompressed.len() < 3 || uncompressed[0] != 0x04 || (uncompressed.len() - 1) % 2 != 0 {
            return Ok(uncompressed.to_vec());
        }
        let coordinate_bytes = (uncompressed.len() - 1) / 2;
        let y_is_odd = uncompressed[coordinate_bytes * 2] & 1 == 1;
        match format {
            "uncompressed" => Ok(uncompressed.to_vec()),
            "compressed" => {
                let mut out = Vec::with_capacity(1 + coordinate_bytes);
                out.push(if y_is_odd { 0x03 } else { 0x02 });
                out.extend_from_slice(&uncompressed[1..1 + coordinate_bytes]);
                Ok(out)
            }
            "hybrid" => {
                let mut out = uncompressed.to_vec();
                out[0] = if y_is_odd { 0x07 } else { 0x06 };
                Ok(out)
            }
            _ => Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_CRYPTO_ECDH_INVALID_FORMAT",
                &format!("Invalid ECDH format: {format}"),
            )),
        }
    }
    fn ecdh_gen_d(c: &rusty_web_crypto::Curve) -> Vec<u8> {
        rusty_web_crypto::ec_generate_keypair(c).0
    }

    fn strip_int_sign(b: &[u8]) -> Vec<u8> {
        let mut i = 0;
        while i + 1 < b.len() && b[i] == 0 {
            i += 1;
        }
        b[i..].to_vec()
    }

    fn key_pem(rt: &mut Runtime, v: &Value) -> String {

        if let Some(pem) = key_as_pem(rt, v) {
            return pem;
        }
        match v {
            Value::String(s) => s.as_str().to_string(),
            Value::Object(id) => {

                match key_object_slot(rt, *id, "__cruft_key_pem") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => match rt.object_get(*id, "key") {
                        nested @ Value::Object(_) => key_pem(rt, &nested),
                        Value::String(s) => s.as_str().to_string(),
                        _ => String::from_utf8(extract_bytes(rt, v)).unwrap_or_default(),
                    },
                }
            }
            _ => String::new(),
        }
    }

    fn rsa_option_input_bytes(rt: &mut Runtime, key: &Value, input: &Value) -> Vec<u8> {
        let encoding = match key {
            Value::Object(id) => value_string(Some(&rt.object_get(*id, "encoding"))),
            _ => String::new(),
        };
        if encoding == "hex" {
            if let Value::String(input) = input {
                return hex_str_to_bytes(input.as_str());
            }
        }
        extract_bytes(rt, input)
    }
    fn rsa_key_pem(rt: &mut Runtime, key: &Value) -> Result<String, RuntimeError> {
        let pem = key_pem(rt, key);
        let pem = certificate_public_key_pem(&pem).unwrap_or(pem);
        if !pem.contains("ENCRYPTED PRIVATE KEY") && !pem.contains("Proc-Type: 4,ENCRYPTED") {
            return Ok(pem);
        }
        let passphrase = match key {
            Value::Object(id) => rt.object_get(*id, "passphrase"),
            _ => Value::Undefined,
        };
        if matches!(passphrase, Value::Undefined) {
            return Err(openssl_error(
                rt,
                "error:07880109:common libcrypto routines::interrupted or cancelled",
                "common libcrypto routines",
                "interrupted or cancelled",
                "ERR_OSSL_UNSUPPORTED",
            ));
        }
        let passphrase = extract_bytes(rt, &passphrase);
        decrypt_private_key_pem(rt, &pem, &passphrase)
    }
    fn rsa_option_number(rt: &mut Runtime, key: &Value, name: &str) -> Option<f64> {
        let Value::Object(id) = key else { return None };
        match rt.object_get(*id, name) {
            Value::Number(value) => Some(value),
            _ => None,
        }
    }
    fn rsa_oaep_parameters(
        rt: &mut Runtime,
        key: &Value,
    ) -> Result<(fn(&[u8]) -> Vec<u8>, usize, Vec<u8>), RuntimeError> {
        let (hash, label) = match key {
            Value::Object(id) => {
                let hash = rt.object_get(*id, "oaepHash");
                let hash = match hash {
                    Value::Undefined => String::new(),
                    Value::String(value) => value.as_str().to_owned(),
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            "The \"options.oaepHash\" property must be of type string.",
                        ))
                    }
                };
                let label = rt.object_get(*id, "oaepLabel");
                let label = match label {
                    Value::Undefined => Vec::new(),
                    Value::String(_) => extract_bytes(rt, &label),
                    Value::Object(label_id)
                        if rt.obj(label_id).is_buffer
                            || rt.typed_array_view_bytes(label_id).is_some()
                            || rt.array_buffers.contains_key(&label_id) =>
                    {
                        extract_bytes(rt, &label)
                    }
                    _ => return Err(coded_crypto_error(
                        rt, "TypeError", "ERR_INVALID_ARG_TYPE",
                        "The \"options.oaepLabel\" property must be of type string or an instance of Buffer, TypedArray, or DataView.",
                    )),
                };
                (hash, label)
            }
            _ => (String::new(), Vec::new()),
        };
        let (digest, length, _) = digest_fn_and_len(if hash.is_empty() { "sha1" } else { &hash })
            .map_err(|_| {
            openssl_error(
                rt,
                "error:0308010C:digital envelope routines::unsupported",
                "digital envelope routines",
                "unsupported",
                "ERR_OSSL_EVP_INVALID_DIGEST",
            )
        })?;
        Ok((digest, length, label))
    }
    fn rsa_no_padding_public(n: &[u8], e: &[u8], input: &[u8]) -> Result<Vec<u8>, RuntimeError> {
        if input.len() != n.len() {
            return Err(RuntimeError::TypeError(
                "RSA_NO_PADDING: input must match modulus size".into(),
            ));
        }
        let n_int = rusty_web_crypto::BigUInt::from_be_bytes(n);
        let e_int = rusty_web_crypto::BigUInt::from_be_bytes(e);
        let input = rusty_web_crypto::BigUInt::from_be_bytes(input);
        rusty_web_crypto::rsaep(&n_int, &e_int, &input)
            .map(|value| value.to_be_bytes(n.len()))
            .map_err(RuntimeError::TypeError)
    }
    fn rsa_no_padding_private(n: &[u8], d: &[u8], input: &[u8]) -> Result<Vec<u8>, RuntimeError> {
        if input.len() != n.len() {
            return Err(RuntimeError::TypeError(
                "RSA_NO_PADDING: input must match modulus size".into(),
            ));
        }
        let n_int = rusty_web_crypto::BigUInt::from_be_bytes(n);
        let d_int = rusty_web_crypto::BigUInt::from_be_bytes(d);
        let input = rusty_web_crypto::BigUInt::from_be_bytes(input);
        rusty_web_crypto::rsadp(&n_int, &d_int, &input)
            .map(|value| value.to_be_bytes(n.len()))
            .map_err(RuntimeError::TypeError)
    }
    fn certificate_public_key_pem(pem: &str) -> Option<String> {
        if !pem.contains("-----BEGIN CERTIFICATE-----") {
            return None;
        }
        let cert = rusty_x509::parse_certificate(&pem_to_der(pem)).ok()?;
        Some(pem_wrap(
            "PUBLIC KEY",
            &cert.subject_public_key_info.raw_der,
        ))
    }
    fn pem_to_der(pem: &str) -> Vec<u8> {
        let b64: String = pem
            .lines()
            .filter(|l| !l.contains("-----"))
            .flat_map(|l| l.chars())
            .filter(|c| !c.is_whitespace())
            .collect();
        b64_to_bytes(&b64)
    }

    fn key_object_export(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let pem = match key_object_slot(rt, this, "__cruft_key_pem") {
            Value::String(s) => s.as_str().to_string(),
            _ => return Ok(Value::Undefined),
        };

        let opts = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object.",
                ))
            }
        };
        let format = match rt.object_get(opts, "format") {
            Value::String(s) => s.as_str().to_string(),
            _ => "pem".to_string(),
        };
        let key_kind = value_string(Some(&key_object_slot(rt, this, "__cruft_key_type")));
        let pem = if key_kind == "private" && key_type_of(&pem).starts_with("ml-") {
            pq_canonical_private_pem(&pem).unwrap_or(pem)
        } else {
            pem
        };
        let requested_type = value_string(Some(&rt.object_get(opts, "type")));
        if key_kind == "private"
            && format == "jwk"
            && !matches!(rt.object_get(opts, "passphrase"), Value::Undefined)
        {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                "The selected key encoding jwk does not support encryption.",
            ));
        }
        if key_kind == "private"
            && !matches!(rt.object_get(opts, "passphrase"), Value::Undefined)
            && matches!(rt.object_get(opts, "cipher"), Value::Undefined)
        {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "The property 'options.cipher' is required when a passphrase is specified. Received undefined",
            ));
        }
        if requested_type == "pkcs1" && key_type_of(&pem) == "rsa-pss" {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                "The selected key encoding pkcs1 does not support RSA-PSS keys.",
            ));
        }

        if (key_kind == "public" && matches!(format.as_str(), "raw-private" | "raw-seed"))
            || (key_kind == "private" && format == "raw-public")
        {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                &format!("The property 'options.format' is invalid. Received '{format}'"),
            ));
        }
        if key_kind == "public" && matches!(requested_type.as_str(), "pkcs8" | "sec1") {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "The requested key encoding is not valid for a public key.",
            ));
        }

        let pkcs8_cipher = value_string(Some(&rt.object_get(opts, "cipher")));
        if !pkcs8_cipher.is_empty()
            && requested_type == "pkcs8"
            && matches!(format.as_str(), "pem" | "der")
        {
            if key_kind != "private" {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                    "The selected key encoding does not support encryption.",
                ));
            }
            let passphrase = extract_bytes(rt, &rt.object_get(opts, "passphrase"));
            let plain_opts = new_object(rt);
            rt.object_set(plain_opts, "type".into(), crypto_sval("pkcs8"));
            rt.object_set(plain_opts, "format".into(), crypto_sval("der"));
            let plain = key_object_export(rt, &[Value::Object(plain_opts)])?;
            let mut plain_der = extract_bytes(rt, &plain);
            let encrypted = encrypt_pkcs8_private_key(rt, &plain_der, &passphrase, &pkcs8_cipher);
            for byte in plain_der.iter_mut() {
                unsafe { std::ptr::write_volatile(byte, 0) };
            }
            let encrypted = encrypted?;
            return Ok(if format == "der" {
                make_buffer(rt, &encrypted)
            } else {
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(pem_wrap(
                    "ENCRYPTED PRIVATE KEY",
                    &encrypted,
                ))))
            });
        }
        if format == "pem" {
            let cipher = value_string(Some(&rt.object_get(opts, "cipher")));
            if !cipher.is_empty() && key_kind == "private" {
                let passphrase = extract_bytes(rt, &rt.object_get(opts, "passphrase"));
                if key_kind != "private" {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                        "The selected key encoding does not support encryption.",
                    ));
                }
                let plaintext = if requested_type == "pkcs1" && is_rsa_key_pem(&pem) {
                    let [n, e, d, p, q, dp, dq, qi] = parse_rsa_priv(&pem).ok_or_else(|| {
                        coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_VALUE",
                            "The requested PKCS#1 encoding does not match this key.",
                        )
                    })?;
                    use rusty_asn1_der as der;
                    pem_wrap(
                        "RSA PRIVATE KEY",
                        &der::enc_sequence(&[
                            der::enc_integer_small(0),
                            der::enc_integer_unsigned(&n),
                            der::enc_integer_unsigned(&e),
                            der::enc_integer_unsigned(&d),
                            der::enc_integer_unsigned(&p),
                            der::enc_integer_unsigned(&q),
                            der::enc_integer_unsigned(&dp),
                            der::enc_integer_unsigned(&dq),
                            der::enc_integer_unsigned(&qi),
                        ]),
                    )
                } else {
                    pem.clone()
                };
                return encrypt_traditional_private_key(rt, &plaintext, &passphrase, &cipher).map(
                    |pem| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(pem))),
                );
            }
        }
        if format == "der" {
            if requested_type == "pkcs1" && is_rsa_key_pem(&pem) {
                use rusty_asn1_der as der;
                let der = if key_kind == "public" {
                    let (n, e) = parse_rsa_pub(&pem).ok_or_else(|| {
                        coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_VALUE",
                            "The requested PKCS#1 encoding does not match this key.",
                        )
                    })?;
                    der::enc_sequence(&[
                        der::enc_integer_unsigned(&n),
                        der::enc_integer_unsigned(&e),
                    ])
                } else {
                    let [n, e, d, p, q, dp, dq, qi] = parse_rsa_priv(&pem).ok_or_else(|| {
                        coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_VALUE",
                            "The requested PKCS#1 encoding does not match this key.",
                        )
                    })?;
                    der::enc_sequence(&[
                        der::enc_integer_small(0),
                        der::enc_integer_unsigned(&n),
                        der::enc_integer_unsigned(&e),
                        der::enc_integer_unsigned(&d),
                        der::enc_integer_unsigned(&p),
                        der::enc_integer_unsigned(&q),
                        der::enc_integer_unsigned(&dp),
                        der::enc_integer_unsigned(&dq),
                        der::enc_integer_unsigned(&qi),
                    ])
                };
                return Ok(make_buffer(rt, &der));
            }
            if requested_type == "pkcs8"
                && key_kind == "private"

                && is_rsa_key_pem(&pem)
            {
                let [n, e, d, p, q, dp, dq, qi] = parse_rsa_priv(&pem).ok_or_else(|| {
                    coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "The requested PKCS#8 encoding does not match this key.",
                    )
                })?;
                let pkcs8_pem = rsa_keypair_to_pem(&n, &e, &d, &p, &q, &dp, &dq, &qi).0;
                return Ok(make_buffer(rt, &pem_to_der(&pkcs8_pem)));
            }
            if requested_type == "pkcs8" && key_kind == "private" && is_dsa_key_pem(&pem) {
                let der = dsa_private_key_to_pkcs8_der(&pem).ok_or_else(|| {
                    coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "The requested PKCS#8 encoding does not match this key.",
                    )
                })?;
                return Ok(make_buffer(rt, &der));
            }
            let der = pem_to_der(&pem);
            return Ok(make_buffer(rt, &der));
        }
        if matches!(format.as_str(), "raw-private" | "raw-public" | "raw-seed")
            && key_type_of(&pem).starts_with("slh-dsa-")
        {

            return match format.as_str() {
                "raw-public" => match slh_public_key(&pem) {
                    Some((_, pk)) => Ok(make_buffer(rt, &pk)),
                    None => Err(crypto_error("SLH-DSA key export failed")),
                },
                "raw-private" => match parse_slh_priv(&pem) {
                    Some((_, sk)) => Ok(make_buffer(rt, &sk)),
                    None => Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "The property 'options.format' is invalid. Received 'raw-private'",
                    )),
                },
                _ => Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                    "The selected key encoding is incompatible with the key type",
                )),
            };
        }
        if matches!(format.as_str(), "raw-private" | "raw-public" | "raw-seed")
            && key_type_of(&pem).starts_with("ml-dsa-")
        {

            let incompatible = |rt: &mut Runtime| {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                    "The selected key encoding is incompatible with the key type",
                )
            };
            return match format.as_str() {
                "raw-public" => match mldsa_public_key(&pem) {
                    Some((_, pk)) => Ok(make_buffer(rt, &pk)),
                    None => Err(incompatible(rt)),
                },
                "raw-seed" => match parse_mldsa_priv(&pem) {
                    Some((_, Some(seed), _, _)) => Ok(make_buffer(rt, &seed)),
                    Some((_, None, _, _)) => Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_OPERATION_FAILED",
                        "Failed to get raw seed",
                    )),
                    None => Err(incompatible(rt)),
                },
                _ => Err(incompatible(rt)),
            };
        }
        if matches!(format.as_str(), "raw-private" | "raw-public" | "raw-seed")
            && key_type_of(&pem).starts_with("ml-kem-")
        {

            let incompatible = |rt: &mut Runtime| {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                    "The selected key encoding is incompatible with the key type",
                )
            };
            return match format.as_str() {
                "raw-public" => match mlkem_encapsulation_key(&pem) {
                    Some((_, ek)) => Ok(make_buffer(rt, &ek)),
                    None => Err(incompatible(rt)),
                },
                "raw-seed" => match parse_mlkem_priv(&pem) {
                    Some((_, Some(seed), _)) => Ok(make_buffer(rt, &seed)),
                    Some((_, None, _)) => Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_OPERATION_FAILED",
                        "Failed to get raw seed",
                    )),
                    None => Err(incompatible(rt)),
                },
                _ => Err(incompatible(rt)),
            };
        }
        if matches!(format.as_str(), "raw-private" | "raw-public" | "raw-seed") {
            if format == "raw-seed" {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                    "The selected key encoding is incompatible with the key type",
                ));
            }

            if format == "raw-public"
                && key_type_of(&pem) == "ec"
                && !matches!(requested_type.as_str(), "" | "compressed" | "uncompressed")
            {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!("The property 'options.type' is invalid. Received '{requested_type}'"),
                ));
            }
            let private = format == "raw-private";
            let bytes = match (key_type_of(&pem), private) {
                ("ed25519", true) => parse_ed25519_priv(&pem),
                ("ed25519", false) => parse_ed25519_pub(&pem),
                ("ed448", true) => parse_ed25519_priv(&pem),
                ("ed448", false) => parse_ed25519_pub(&pem),
                ("x25519", true) => parse_ed25519_priv(&pem),
                ("x25519", false) => parse_ed25519_pub(&pem),
                ("x448", true) => parse_ed25519_priv(&pem),
                ("x448", false) => parse_ed25519_pub(&pem),
                ("ec", true) => parse_ec_private_key(&pem).map(|(_, scalar)| scalar),
                ("ec", false) => parse_ec_public_key(&pem).and_then(|(_, x, y)| {
                    let mut point = vec![0x04];
                    point.extend_from_slice(&x);
                    point.extend_from_slice(&y);
                    if requested_type == "compressed" {
                        ecdh_public_key_format(
                            rt,
                            &point,
                            Some(&Value::String(Rc::new(
                                rusty_js_runtime::value::JsString::from("compressed"),
                            ))),
                        )
                        .ok()
                    } else {
                        Some(point)
                    }
                }),
                _ => None,
            };
            return bytes.map(|bytes| make_buffer(rt, &bytes)).ok_or_else(|| {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                    "The selected key encoding is incompatible with the key type",
                )
            });
        }
        if format == "jwk" {
            if matches!(key_type_of(&pem), "dsa" | "rsa-pss") {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_JWK_UNSUPPORTED_KEY_TYPE",
                    "Unsupported JWK Key Type.",
                ));
            }
            if let Some((params, pk)) = slh_public_key(&pem) {

                let sk = parse_slh_priv(&pem).map(|(_, sk)| sk);
                let jwk = new_object(rt);
                let js =
                    |v: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v)));
                rt.object_set(jwk, "kty".into(), js("AKP"));
                rt.object_set(jwk, "alg".into(), js(&slh_jose_alg(&params)));
                rt.object_set(jwk, "pub".into(), js(&base64url_encode(&pk)));
                if let Some(sk) = sk {
                    rt.object_set(jwk, "priv".into(), js(&base64url_encode(&sk)));
                }
                return Ok(Value::Object(jwk));
            }
            if let Some(name) = Some(key_type_of(&pem)).filter(|t| t.starts_with("ml-dsa-")) {
                let (_, pk) = mldsa_public_key(&pem).ok_or_else(|| {
                    coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_OPERATION_FAILED",
                        "key export failed",
                    )
                })?;
                let seed = if pem.contains("-----BEGIN PRIVATE KEY-----") {
                    match parse_mldsa_priv(&pem) {
                        Some((_, Some(seed), _, _)) => Some(seed),
                        _ => {
                            return Err(coded_crypto_error(
                                rt,
                                "Error",
                                "ERR_CRYPTO_OPERATION_FAILED",
                                "key does not have an available seed",
                            ))
                        }
                    }
                } else {
                    None
                };
                let jwk = new_object(rt);
                let js =
                    |v: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v)));
                rt.object_set(jwk, "kty".into(), js("AKP"));
                rt.object_set(jwk, "alg".into(), js(&name.to_ascii_uppercase()));
                rt.object_set(jwk, "pub".into(), js(&base64url_encode(&pk)));
                if let Some(seed) = seed {
                    rt.object_set(jwk, "priv".into(), js(&base64url_encode(&seed)));
                }
                return Ok(Value::Object(jwk));
            }
            if let Some(name) = Some(key_type_of(&pem)).filter(|t| t.starts_with("ml-kem-")) {

                let (_, ek) = mlkem_encapsulation_key(&pem).ok_or_else(|| {
                    coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_OPERATION_FAILED",
                        "key export failed",
                    )
                })?;
                let seed = if pem.contains("-----BEGIN PRIVATE KEY-----") {
                    match parse_mlkem_priv(&pem) {
                        Some((_, Some(seed), _)) => Some(seed),
                        _ => {
                            return Err(coded_crypto_error(
                                rt,
                                "Error",
                                "ERR_CRYPTO_OPERATION_FAILED",
                                "key does not have an available seed",
                            ))
                        }
                    }
                } else {
                    None
                };
                let jwk = new_object(rt);
                let js =
                    |v: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v)));
                rt.object_set(jwk, "kty".into(), js("AKP"));
                rt.object_set(jwk, "alg".into(), js(&name.to_ascii_uppercase()));
                rt.object_set(jwk, "pub".into(), js(&base64url_encode(&ek)));
                if let Some(seed) = seed {
                    rt.object_set(jwk, "priv".into(), js(&base64url_encode(&seed)));
                }
                return Ok(Value::Object(jwk));
            }
            if key_type_of(&pem) == "ec" {
                if let Some(curve) = ec_curve_name_from_pem(&pem) {
                    if !matches!(
                        curve,
                        "prime256v1" | "secp256k1" | "secp384r1" | "secp521r1"
                    ) {
                        return Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_JWK_UNSUPPORTED_CURVE",
                            &format!("Unsupported JWK EC curve: {curve}."),
                        ));
                    }
                }
            }
            let is_public = matches!(key_object_slot(rt, this, "__cruft_key_type"), Value::String(ref s) if s.as_str() == "public");
            if is_public {
                if let Some(jwk) = key_public_jwk(rt, &pem, true) {
                    return Ok(jwk);
                }
            } else if let Some(jwk) = key_private_jwk(rt, &pem) {
                return Ok(jwk);
            }

            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_JWK_UNSUPPORTED_KEY",
                "Unsupported JWK Key Type.",
            ));
        }
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(pem),
        )))
    }

    fn key_public_jwk(rt: &mut Runtime, pem: &str, is_public: bool) -> Option<Value> {
        if !is_public {
            return None;
        }
        let jwk = new_object(rt);
        match key_type_of(pem) {
            "rsa" => {
                let (n, e) = parse_rsa_pub(pem)?;
                rt.object_set(jwk, "kty".into(), crypto_sval("RSA"));
                rt.object_set(jwk, "n".into(), crypto_sval(&base64url_encode(&n)));
                rt.object_set(jwk, "e".into(), crypto_sval(&base64url_encode(&e)));
            }
            "ec" => {
                let (curve, x, y) = parse_ec_public_key(pem)?;
                let crv = match ec_curve_name_from_pem(pem)? {
                    "prime256v1" => "P-256",
                    "secp384r1" => "P-384",
                    "secp521r1" => "P-521",
                    "secp256k1" => "secp256k1",
                    _ => return None,
                };
                rt.object_set(jwk, "kty".into(), crypto_sval("EC"));
                rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
                rt.object_set(jwk, "y".into(), crypto_sval(&base64url_encode(&y)));
                rt.object_set(jwk, "crv".into(), crypto_sval(crv));
            }
            "ed25519" => {
                let x = parse_ed25519_pub(pem)?;
                rt.object_set(jwk, "crv".into(), crypto_sval("Ed25519"));
                rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
                rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            }
            "ed448" => {
                let x = parse_ed25519_pub(pem)?;
                rt.object_set(jwk, "crv".into(), crypto_sval("Ed448"));
                rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
                rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            }
            "x25519" => {
                let x = parse_ed25519_pub(pem)?;
                rt.object_set(jwk, "crv".into(), crypto_sval("X25519"));
                rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
                rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            }
            "x448" => {
                let x = parse_ed25519_pub(pem)?;
                rt.object_set(jwk, "crv".into(), crypto_sval("X448"));
                rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
                rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            }
            _ => return None,
        }
        Some(Value::Object(jwk))
    }

    fn parse_rsa_priv(pem: &str) -> Option<[Vec<u8>; 8]> {
        let parse_components = |content: &[u8]| -> Option<[Vec<u8>; 8]> {
            let mut ir = rusty_asn1_der::DerReader::new(content);
            ir.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
            let mut next = || -> Option<Vec<u8>> {
                Some(strip_int_sign(
                    ir.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?.content,
                ))
            };
            Some([
                next()?,
                next()?,
                next()?,
                next()?,
                next()?,
                next()?,
                next()?,
                next()?,
            ])
        };
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
        let next = rd.read_tlv().ok()?;
        if next.tag == rusty_asn1_der::TAG_SEQUENCE {
            let pk = rd.read_tag(rusty_asn1_der::TAG_OCTET_STRING).ok()?;
            let inner = rusty_asn1_der::parse_single(pk.content).ok()?;
            parse_components(inner.content)
        } else if next.tag == rusty_asn1_der::TAG_INTEGER {
            parse_components(outer.content)
        } else {
            None
        }
    }

    fn key_private_jwk(rt: &mut Runtime, pem: &str) -> Option<Value> {
        if key_type_of(pem) == "ec" {
            let (curve, d) = parse_ec_private_key(pem)?;
            let point = ecdh_pubkey_curve(&curve, &d);
            let width = curve.coord_bytes;
            let crv = match ec_curve_name_from_pem(pem)? {
                "prime256v1" => "P-256",
                "secp384r1" => "P-384",
                "secp521r1" => "P-521",
                "secp256k1" => "secp256k1",
                _ => return None,
            };
            let jwk = new_object(rt);
            rt.object_set(jwk, "kty".into(), crypto_sval("EC"));
            rt.object_set(
                jwk,
                "x".into(),
                crypto_sval(&base64url_encode(&point[1..1 + width])),
            );
            rt.object_set(
                jwk,
                "y".into(),
                crypto_sval(&base64url_encode(&point[1 + width..])),
            );
            rt.object_set(jwk, "crv".into(), crypto_sval(crv));
            rt.object_set(jwk, "d".into(), crypto_sval(&base64url_encode(&d)));
            return Some(Value::Object(jwk));
        }
        if key_type_of(pem) == "x25519" {
            let d = parse_ed25519_priv(pem)?;
            let x = rusty_web_crypto::x25519_base(&d);
            let jwk = new_object(rt);
            rt.object_set(jwk, "crv".into(), crypto_sval("X25519"));
            rt.object_set(jwk, "d".into(), crypto_sval(&base64url_encode(&d)));
            rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
            rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            return Some(Value::Object(jwk));
        }
        if key_type_of(pem) == "ed25519" {
            let d = parse_ed25519_priv(pem)?;
            let x = rusty_web_crypto::ed25519_public_key(&d);
            let jwk = new_object(rt);
            rt.object_set(jwk, "crv".into(), crypto_sval("Ed25519"));
            rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
            rt.object_set(jwk, "d".into(), crypto_sval(&base64url_encode(&d)));
            rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            return Some(Value::Object(jwk));
        }
        if key_type_of(pem) == "ed448" {
            let d = parse_ed25519_priv(pem)?;
            let x = cached_ed448_public_key(&d);
            let jwk = new_object(rt);
            rt.object_set(jwk, "crv".into(), crypto_sval("Ed448"));
            rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
            rt.object_set(jwk, "d".into(), crypto_sval(&base64url_encode(&d)));
            rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            return Some(Value::Object(jwk));
        }
        if key_type_of(pem) == "x448" {
            let d = parse_ed25519_priv(pem)?;
            let x = rusty_web_crypto::x448_base(&d);
            let jwk = new_object(rt);
            rt.object_set(jwk, "crv".into(), crypto_sval("X448"));
            rt.object_set(jwk, "d".into(), crypto_sval(&base64url_encode(&d)));
            rt.object_set(jwk, "x".into(), crypto_sval(&base64url_encode(&x)));
            rt.object_set(jwk, "kty".into(), crypto_sval("OKP"));
            return Some(Value::Object(jwk));
        }
        if key_type_of(pem) != "rsa" {
            return None;
        }
        let [n, e, d, p, q, dp, dq, qi] = parse_rsa_priv(pem)?;
        let jwk = new_object(rt);

        rt.object_set(jwk, "kty".into(), crypto_sval("RSA"));
        for (k, v) in [
            ("n", &n),
            ("e", &e),
            ("d", &d),
            ("p", &p),
            ("q", &q),
            ("dp", &dp),
            ("dq", &dq),
            ("qi", &qi),
        ] {
            rt.object_set(jwk, k.into(), crypto_sval(&base64url_encode(v)));
        }
        Some(Value::Object(jwk))
    }

    fn jwk_to_pem(rt: &Runtime, jwk: ObjectRef, want: &str) -> Option<String> {
        let field = |k: &str| -> Option<Vec<u8>> {
            match rt.object_get(jwk, k) {
                Value::String(s) => Some(base64url_decode(s.as_str())),
                _ => None,
            }
        };
        let kty = match rt.object_get(jwk, "kty") {
            Value::String(s) => s.as_str().to_string(),
            _ => return None,
        };
        match kty.as_str() {
            "AKP" if !pqc_persona() => None,
            "AKP" => {

                if let Value::String(a) = rt.object_get(jwk, "alg") {

                    let jose = match a.as_str() {
                        "ML-DSA-44" => Some("ml-dsa-44"),
                        "ML-DSA-65" => Some("ml-dsa-65"),
                        "ML-DSA-87" => Some("ml-dsa-87"),
                        _ => None,
                    };
                    if let Some(params) = rusty_web_crypto::SLH_DSA_ALL
                        .iter()
                        .copied()
                        .find(|p| slh_jose_alg(p) == a.as_str())
                    {

                        let pk = field("pub")?;
                        if pk.len() != params.public_key_len() {
                            return None;
                        }
                        if want == "private" {
                            let sk = field("priv")?;
                            if rusty_web_crypto::slh_dsa_public_from_private(&params, &sk)? != pk {
                                return None;
                            }
                            return Some(slh_private_pem(&params, &sk));
                        }
                        return Some(slh_public_pem(&params, &pk));
                    }
                    if let Some(params) = jose.and_then(mldsa_params_of_name) {
                        let pk = field("pub")?;
                        if want == "private" {
                            let seed = field("priv")?;
                            let (derived, _) =
                                rusty_web_crypto::mldsa_keygen(params, &seed).ok()?;
                            if derived != pk {
                                return None;
                            }
                            return Some(mldsa_private_pem(params, &seed));
                        }
                        if pk.len() != params.public_key_bytes() {
                            return None;
                        }
                        return Some(mldsa_public_pem(params, &pk));
                    }
                }
                let params = match rt.object_get(jwk, "alg") {
                    Value::String(a) => match a.as_str() {
                        "ML-KEM-512" => rusty_web_crypto::ML_KEM_512,
                        "ML-KEM-768" => rusty_web_crypto::ML_KEM_768,
                        "ML-KEM-1024" => rusty_web_crypto::ML_KEM_1024,
                        _ => return None,
                    },
                    _ => return None,
                };
                let ek = field("pub")?;
                if want == "private" {
                    let seed = field("priv")?;
                    let (derived, _) = rusty_web_crypto::mlkem_keygen(params, &seed).ok()?;
                    if derived != ek {
                        return None;
                    }
                    return Some(mlkem_private_pem(params, &seed));
                }
                rusty_web_crypto::mlkem_encapsulation_key_check(params, &ek).ok()?;
                return Some(mlkem_public_pem(params, &ek));
            }
            "RSA" => {
                let n = field("n")?;
                let e = field("e")?;

                if let (Some(d), Some(p), Some(q), Some(dp), Some(dq), Some(qi)) = (
                    field("d"),
                    field("p"),
                    field("q"),
                    field("dp"),
                    field("dq"),
                    field("qi"),
                ) {
                    let modulus = rusty_web_crypto::BigUInt::from_be_bytes(&n);
                    let left_prime = rusty_web_crypto::BigUInt::from_be_bytes(&p);
                    let right_prime = rusty_web_crypto::BigUInt::from_be_bytes(&q);
                    if left_prime.mul(&right_prime).cmp(&modulus) != std::cmp::Ordering::Equal {
                        return None;
                    }
                    let (priv_pem, pub_pem) = rsa_keypair_to_pem(&n, &e, &d, &p, &q, &dp, &dq, &qi);
                    return Some(if want == "private" { priv_pem } else { pub_pem });
                }

                use rusty_asn1_der as der;
                let rsa_pub = der::enc_sequence(&[
                    der::enc_integer_unsigned(&n),
                    der::enc_integer_unsigned(&e),
                ]);
                let alg_id = der::enc_sequence(&[der::enc_oid(&RSA_OID), der::enc_null()]);
                let spki = der::enc_sequence(&[alg_id, der::enc_bit_string(&rsa_pub)]);
                Some(pem_wrap("PUBLIC KEY", &spki))
            }
            "EC" => {
                let x = field("x")?;
                let y = field("y")?;
                let d = field("d").unwrap_or_default();
                let curve = match rt.object_get(jwk, "crv") {
                    Value::String(value) => ecdh_curve(value.as_str())?,
                    _ => return None,
                };
                if x.len() != curve.coord_bytes || y.len() != curve.coord_bytes {
                    return None;
                }
                if !d.is_empty() {
                    let point = ecdh_pubkey_curve(&curve, &d);
                    let width = curve.coord_bytes;
                    if point.get(1..1 + width) != Some(x.as_slice())
                        || point.get(1 + width..) != Some(y.as_slice())
                    {
                        return None;
                    }
                }
                let (priv_pem, pub_pem) = ec_keypair_to_pem_curve(&curve, &d, &x, &y);
                Some(if want == "private" && !d.is_empty() {
                    priv_pem
                } else {
                    pub_pem
                })
            }
            "OKP" => {
                let x = field("x")?;
                let crv = match rt.object_get(jwk, "crv") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => String::new(),
                };
                let d = field("d").unwrap_or_default();
                let build = match crv.as_str() {
                    "X25519" => x25519_keypair_to_pem,
                    "X448" => x448_keypair_to_pem,
                    "Ed448" => ed448_keypair_to_pem,
                    "Ed25519" => ed25519_keypair_to_pem,
                    _ => return None,
                };
                if !d.is_empty() {
                    let expected_x = match crv.as_str() {
                        "X25519" => rusty_web_crypto::x25519_base(&d),
                        "X448" => rusty_web_crypto::x448_base(&d),
                        "Ed448" => cached_ed448_public_key(&d),
                        "Ed25519" => rusty_web_crypto::ed25519_public_key(&d),
                        _ => unreachable!(),
                    };
                    if expected_x != x {
                        return None;
                    }
                }
                let (priv_pem, pub_pem) = build(&d, &x);
                Some(if want == "private" && !d.is_empty() {
                    priv_pem
                } else {
                    pub_pem
                })
            }
            _ => None,
        }
    }

    fn parse_rsa_pub(pem: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let der = pem_to_der(pem);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let first = rd.read_tlv().ok()?;

        if first.tag == rusty_asn1_der::TAG_SEQUENCE {
            let bitstr = rd.read_tag(rusty_asn1_der::TAG_BIT_STRING).ok()?;
            let spk = &bitstr.content[1..];
            let rsaseq = rusty_asn1_der::parse_single(spk).ok()?;
            let mut r2 = rusty_asn1_der::DerReader::new(rsaseq.content);
            let n = r2.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
            let e = r2.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
            return Some((strip_int_sign(n.content), strip_int_sign(e.content)));
        }

        if first.tag == rusty_asn1_der::TAG_INTEGER {
            let e = rd.read_tag(rusty_asn1_der::TAG_INTEGER).ok()?;
            return Some((strip_int_sign(first.content), strip_int_sign(e.content)));
        }
        None
    }

    fn parse_spkac(input: &[u8]) -> Option<(Vec<u8>, String, Vec<u8>, Vec<u8>, String)> {
        let text = std::str::from_utf8(input).ok()?.trim();
        let der = b64_to_bytes(text);
        let outer = rusty_asn1_der::parse_single(&der).ok()?;
        if outer.tag != rusty_asn1_der::TAG_SEQUENCE {
            return None;
        }
        let mut rd = rusty_asn1_der::DerReader::new(outer.content);
        let pkac = rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let algorithm = rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let signature = rd.read_tag(rusty_asn1_der::TAG_BIT_STRING).ok()?;
        if !rd.is_empty() || signature.content.first().copied()? != 0 {
            return None;
        }
        let mut pkac_rd = rusty_asn1_der::DerReader::new(pkac.content);
        let spki = pkac_rd.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let challenge = pkac_rd.read_tag(rusty_asn1_der::TAG_IA5_STRING).ok()?;
        if !pkac_rd.is_empty() {
            return None;
        }
        let mut alg_rd = rusty_asn1_der::DerReader::new(algorithm.content);
        let oid = alg_rd
            .read_tag(rusty_asn1_der::TAG_OID)
            .ok()?
            .as_oid()
            .ok()?;
        if alg_rd.peek_tag() == Some(rusty_asn1_der::TAG_NULL) {
            alg_rd.read_tag(rusty_asn1_der::TAG_NULL).ok()?;
        }
        if !alg_rd.is_empty() {
            return None;
        }
        let hash = match oid.as_slice() {
            [1, 2, 840, 113549, 1, 1, 4] => "MD5",
            [1, 2, 840, 113549, 1, 1, 5] => "SHA-1",
            [1, 2, 840, 113549, 1, 1, 11] => "SHA-256",
            [1, 2, 840, 113549, 1, 1, 12] => "SHA-384",
            [1, 2, 840, 113549, 1, 1, 13] => "SHA-512",
            _ => return None,
        };
        let signed = rusty_asn1_der::enc_sequence(&[pkac.content.to_vec()]);
        let spki_der = rusty_asn1_der::enc_sequence(&[spki.content.to_vec()]);
        Some((
            signed,
            pem_wrap("PUBLIC KEY", &spki_der),
            challenge.content.to_vec(),
            signature.content[1..].to_vec(),
            hash.to_string(),
        ))
    }
    fn spkac_input(rt: &mut Runtime, value: &Value) -> Result<Vec<u8>, RuntimeError> {
        match value {
            Value::String(s) => Ok(s.as_str().as_bytes().to_vec()),
            Value::Object(id)
                if rt.array_buffers.contains_key(id)
                    || rt.typed_array_view_bytes(*id).is_some()
                    || matches!(rt.object_get(*id, "__is_buffer__"), Value::Boolean(true)) =>
            {
                Ok(extract_bytes(rt, value))
            }
            _ => Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"spkac\" argument must be of type string or an instance of Buffer, TypedArray, or DataView.",
            )),
        }
    }
    fn certificate_spkac_method(
        rt: &mut Runtime,
        args: &[Value],
        action: &str,
    ) -> Result<Value, RuntimeError> {
        let input = spkac_input(rt, &args.first().cloned().unwrap_or(Value::Undefined))?;
        let Some((signed, public_pem, challenge, signature, hash)) = parse_spkac(&input) else {
            return Ok(if action == "verify" {
                Value::Boolean(false)
            } else {
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("")))
            });
        };
        match action {
            "verify" => {
                let Some((n, e)) = parse_rsa_pub(&public_pem) else {
                    return Ok(Value::Boolean(false));
                };
                let digest = match hash.as_str() {
                    "MD5" => md5(&signed).to_vec(),
                    "SHA-1" => rusty_web_crypto::digest_sha1(&signed).to_vec(),
                    "SHA-384" => rusty_web_crypto::digest_sha384(&signed).to_vec(),
                    "SHA-512" => rusty_web_crypto::digest_sha512(&signed).to_vec(),
                    _ => rusty_web_crypto::digest_sha256(&signed).to_vec(),
                };
                Ok(Value::Boolean(
                    rusty_web_crypto::rsa_pkcs1_v15_verify(&n, &e, &digest, &signature, &hash)
                        .is_ok(),
                ))
            }
            "public" => Ok(make_buffer(rt, public_pem.as_bytes())),
            _ => Ok(make_buffer(rt, &challenge)),
        }
    }

    fn sign_digest(algo: &str, data: &[u8]) -> (Vec<u8>, String) {
        let a = algo.to_ascii_lowercase().replace("rsa-", "");
        match a.as_str() {
            "sha1" | "dss1" => (rusty_web_crypto::digest_sha1(data).to_vec(), "SHA-1".into()),
            "sha384" => (
                rusty_web_crypto::digest_sha384(data).to_vec(),
                "SHA-384".into(),
            ),
            "sha512" => (
                rusty_web_crypto::digest_sha512(data).to_vec(),
                "SHA-512".into(),
            ),
            "sha3-256" => (rusty_web_crypto::sha3_256(data).to_vec(), "SHA3-256".into()),
            "sha3-384" => (rusty_web_crypto::sha3_384(data).to_vec(), "SHA3-384".into()),
            "sha3-512" => (rusty_web_crypto::sha3_512(data).to_vec(), "SHA3-512".into()),
            _ => (
                rusty_web_crypto::digest_sha256(data).to_vec(),
                "SHA-256".into(),
            ),
        }
    }
    fn sign_data_of(rt: &Runtime, obj: rusty_js_runtime::value::ObjectRef) -> Vec<u8> {
        match rt.object_get(obj, "__sign_data") {
            Value::String(s) => hex_decode(s.as_str()),
            _ => Vec::new(),
        }
    }

    fn oid_short(oid: &str) -> &'static str {
        match oid {
            "2.5.4.3" => "CN",
            "2.5.4.6" => "C",
            "2.5.4.7" => "L",
            "2.5.4.8" => "ST",
            "2.5.4.10" => "O",
            "2.5.4.11" => "OU",
            "2.5.4.5" => "serialNumber",
            "1.2.840.113549.1.9.1" => "emailAddress",
            _ => "",
        }
    }

    fn host_matches(pattern: &str, name: &str) -> bool {
        if let Some(rest) = pattern.strip_prefix("*.") {
            match name.strip_suffix(rest).and_then(|p| p.strip_suffix('.')) {
                Some(label) => !label.is_empty() && !label.contains('.'),
                None => false,
            }
        } else {
            pattern == name
        }
    }
    fn format_dn(dn: &rusty_x509::DistinguishedName) -> String {
        fn escape(value: &str) -> String {
            let mut out = String::new();
            for ch in value.chars() {
                match ch {
                    '\\' => out.push_str("\\\\"),
                    ',' => out.push_str("\\,"),
                    '+' => out.push_str("\\+"),
                    ch if ch.is_control() => {
                        use std::fmt::Write;
                        let _ = write!(out, "\\{:02X}", ch as u32);
                    }
                    ch => out.push(ch),
                }
            }
            out
        }
        dn.rdn_groups
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|(oid, val)| {
                        let k = oid_short(oid);
                        if k.is_empty() {
                            format!("{oid}={}", escape(val))
                        } else {
                            format!("{k}={}", escape(val))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" + ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn colon_hex(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    }

    fn format_x509_time(bytes: &[u8], tag: u8) -> String {
        x509_time_display(bytes, tag)
    }
    fn make_x509(rt: &mut Runtime, der: &[u8]) -> Result<Value, RuntimeError> {

        let cert = rusty_x509::parse_certificate_deferred_spki(der)
            .map_err(|e| RuntimeError::TypeError(format!("X509Certificate: parse: {e:?}")))?;
        let obj = new_object(rt);

        rt.object_set(
            obj,
            "__cruft_x509_certificate__".into(),
            Value::Boolean(true),
        );
        rt.object_set(
            obj,
            "subject".into(),
            crypto_sval(&format_dn(&cert.subject)),
        );
        rt.object_set(obj, "issuer".into(), crypto_sval(&format_dn(&cert.issuer)));
        rt.object_set(
            obj,
            "serialNumber".into(),
            crypto_sval(
                &cert
                    .serial_number
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<String>(),
            ),
        );
        rt.object_set(
            obj,
            "fingerprint".into(),
            crypto_sval(&colon_hex(&rusty_web_crypto::digest_sha1(der))),
        );
        rt.object_set(
            obj,
            "fingerprint256".into(),
            crypto_sval(&colon_hex(&rusty_web_crypto::digest_sha256(der))),
        );
        rt.object_set(
            obj,
            "fingerprint512".into(),
            crypto_sval(&colon_hex(&rusty_web_crypto::digest_sha512(der))),
        );

        let signature_algorithm_oid = cert.signature_algorithm.oid.clone();
        rt.object_set(
            obj,
            "signatureAlgorithmOid".into(),
            crypto_sval(&signature_algorithm_oid),
        );
        let signature_algorithm_name = match signature_algorithm_oid.as_str() {
            "1.2.840.113549.1.1.5" => Some("sha1WithRSAEncryption"),
            "1.2.840.113549.1.1.11" => Some("sha256WithRSAEncryption"),
            "1.2.840.113549.1.1.12" => Some("sha384WithRSAEncryption"),
            "1.2.840.113549.1.1.13" => Some("sha512WithRSAEncryption"),
            "1.2.840.10045.4.3.2" => Some("ecdsa-with-SHA256"),
            "1.2.840.10045.4.3.3" => Some("ecdsa-with-SHA384"),
            "1.2.840.10045.4.3.4" => Some("ecdsa-with-SHA512"),
            "1.3.101.112" => Some("ED25519"),
            "1.3.101.113" => Some("ED448"),
            _ => None,
        };
        if let Some(name) = signature_algorithm_name {
            rt.object_set(obj, "signatureAlgorithm".into(), crypto_sval(name));
        }
        let valid_from = format_x509_time(&cert.validity.not_before, cert.validity.not_before_tag);
        let valid_to = format_x509_time(&cert.validity.not_after, cert.validity.not_after_tag);
        rt.object_set(obj, "validFrom".into(), crypto_sval(&valid_from));
        rt.object_set(obj, "validTo".into(), crypto_sval(&valid_to));

        if let Ok(Value::Object(valid_from_date)) =
            rt.construct(rt.global_get("Date"), vec![crypto_sval(&valid_from)])
        {
            rt.object_set(obj, "validFromDate".into(), Value::Object(valid_from_date));
        }
        if let Ok(Value::Object(valid_to_date)) =
            rt.construct(rt.global_get("Date"), vec![crypto_sval(&valid_to)])
        {
            rt.object_set(obj, "validToDate".into(), Value::Object(valid_to_date));
        }
        let raw = make_buffer(rt, der);
        rt.object_set(obj, "raw".into(), raw);
        let pem = format!(
            "-----BEGIN CERTIFICATE-----\n{}-----END CERTIFICATE-----\n",
            {
                let b64 = base64_encode(der);
                let mut o = String::new();
                let mut i = 0;
                while i < b64.len() {
                    let e = (i + 64).min(b64.len());
                    o.push_str(&b64[i..e]);
                    o.push('\n');
                    i = e;
                }
                o
            }
        );
        rt.object_set(obj, "__pem".into(), crypto_sval(&pem));

        if cert.subject_public_key_info.key_decoded {
            let spki_pem = pem_wrap("PUBLIC KEY", &cert.subject_public_key_info.raw_der);
            let details = Value::Object(new_object(rt));
            let pk = build_asym_key_object(rt, &spki_pem, "public", details);
            rt.object_set(obj, "publicKey".into(), Value::Object(pk));
        } else {

            let getter = make_callable(rt, "get publicKey", |rt, _args| {

                let message = "error:03000072:digital envelope routines::decode error";
                let Some(id) =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
                else {
                    return Err(RuntimeError::TypeError(message.into()));
                };
                for (key, value) in [
                    ("library", "digital envelope routines"),
                    ("reason", "decode error"),
                    ("code", "ERR_OSSL_EVP_DECODE_ERROR"),
                ] {
                    rt.object_set(id, key.into(), crypto_sval(value));
                }
                Err(RuntimeError::Thrown(Value::Object(id)))
            });
            let descriptor = new_object(rt);
            rt.object_set(descriptor, "get".into(), Value::Object(getter));
            rt.object_set(descriptor, "enumerable".into(), Value::Boolean(true));
            rt.object_set(descriptor, "configurable".into(), Value::Boolean(true));
            if let Value::Object(object_ctor) = rt.global_get("Object") {
                let define = rt.object_get(object_ctor, "defineProperty");
                rt.call_function(
                    define,
                    Value::Object(object_ctor),
                    vec![
                        Value::Object(obj),
                        crypto_sval("publicKey"),
                        Value::Object(descriptor),
                    ],
                )?;
            }
        }

        let ca = cert
            .extensions
            .iter()
            .find(|e| e.oid == rusty_x509::OID_BASIC_CONSTRAINTS)
            .map(|e| {
                rusty_asn1_der::parse_single(&e.value)
                    .ok()
                    .map(|seq| {
                        let mut reader = rusty_asn1_der::DerReader::new(seq.content);
                        let is_ca = reader.read_tlv().ok().is_some_and(|tlv| {
                            tlv.tag == rusty_asn1_der::TAG_BOOLEAN
                                && tlv.content.first() == Some(&0xff)
                        });

                        let has_negative_path_len = reader.read_tlv().ok().is_some_and(|tlv| {
                            tlv.tag == rusty_asn1_der::TAG_INTEGER
                                && tlv.content.first().is_some_and(|byte| byte & 0x80 != 0)
                        });
                        is_ca && !has_negative_path_len
                    })
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        rt.object_set(obj, "ca".into(), Value::Boolean(ca));

        rt.object_set(
            obj,
            "__tbs".into(),
            crypto_sval(&hex_encode(&cert.tbs_certificate)),
        );
        rt.object_set(
            obj,
            "__sig".into(),
            crypto_sval(&hex_encode(&cert.signature_value)),
        );
        rt.object_set(
            obj,
            "__sigalg".into(),
            crypto_sval(&cert.signature_algorithm.oid),
        );

        let san_names = cert.subject_alt_names().unwrap_or_default();
        let san_dns: Vec<String> = san_names
            .iter()
            .filter_map(|n| match n {
                rusty_x509::GeneralName::DnsName(d) => Some(d.clone()),
                _ => None,
            })
            .collect();

        if let Some(san_text) = crate::tls::subject_alt_name_text(&cert) {
            rt.object_set(obj, "subjectAltName".into(), crypto_sval(&san_text));
        }
        if let Some(info_access) = crate::tls::authority_info_access_text(&cert) {
            rt.object_set(obj, "infoAccess".into(), crypto_sval(&info_access));
        }
        let cn = cert
            .subject
            .attributes
            .iter()
            .find(|(oid, _)| oid == "2.5.4.3")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let subject_email = cert
            .subject
            .attributes
            .iter()
            .find(|(oid, _)| oid == "1.2.840.113549.1.9.1")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        rt.object_set(obj, "__san_dns".into(), crypto_sval(&san_dns.join("\n")));
        rt.object_set(obj, "__cn".into(), crypto_sval(&cn));

        let san_email: Vec<String> = san_names
            .iter()
            .filter_map(|n| match n {
                rusty_x509::GeneralName::Other { tag: 0x81, value } => {
                    Some(String::from_utf8_lossy(value).to_string())
                }
                _ => None,
            })
            .collect();
        rt.object_set(
            obj,
            "__san_email".into(),
            crypto_sval(&san_email.join("\n")),
        );
        rt.object_set(obj, "__subject_email".into(), crypto_sval(&subject_email));

        rt.object_set(
            obj,
            "__issuer_der".into(),
            crypto_sval(&hex_encode(&cert.issuer.raw_der)),
        );
        rt.object_set(
            obj,
            "__subject_der".into(),
            crypto_sval(&hex_encode(&cert.subject.raw_der)),
        );

        if let Some(eku) = cert
            .extensions
            .iter()
            .find(|e| e.oid == rusty_x509::OID_EXTENDED_KEY_USAGE)
        {
            if let Ok(seq) = rusty_asn1_der::parse_single(&eku.value) {
                let mut rd = rusty_asn1_der::DerReader::new(seq.content);
                let mut oids: Vec<String> = Vec::new();
                while let Ok(tlv) = rd.read_tlv() {
                    if tlv.tag == rusty_asn1_der::TAG_OID {
                        if let Ok(o) = tlv.as_oid() {
                            oids.push(
                                o.iter()
                                    .map(|n| n.to_string())
                                    .collect::<Vec<_>>()
                                    .join("."),
                            );
                        }
                    }
                }
                if !oids.is_empty() {
                    let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
                    for (i, s) in oids.iter().enumerate() {
                        rt.object_set(arr, i.to_string(), crypto_sval(s));
                    }
                    rt.object_set(arr, "length".into(), Value::Number(oids.len() as f64));
                    rt.object_set(obj, "keyUsage".into(), Value::Object(arr));
                }
            }
        }

        register_method(rt, obj, "verify", |rt, args| {
            let converted_args = crypto_key_args(rt, args, 0)?;
            let args = converted_args.as_slice();
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(false)),
            };
            let tbs = match rt.object_get(this, "__tbs") {
                Value::String(s) => hex_decode(s.as_str()),
                _ => return Ok(Value::Boolean(false)),
            };
            let sig = match rt.object_get(this, "__sig") {
                Value::String(s) => hex_decode(s.as_str()),
                _ => Vec::new(),
            };
            let sigalg = match rt.object_get(this, "__sigalg") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let key = args.first().cloned().unwrap_or(Value::Undefined);
            let Value::Object(key_object) = key else {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"publicKey\" argument must be an instance of KeyObject.",
                ));
            };
            let key = Value::Object(key_object);
            let pem = match key_as_pem(rt, &key) {
                Some(p) => p,
                None => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"publicKey\" argument must be an instance of KeyObject.",
                    ))
                }
            };
            if pem.contains("PRIVATE KEY")
                || matches!(rt.object_get(key_object, "type"), Value::String(kind) if kind.as_str() == "private")
            {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    "The \"publicKey\" argument must be a public key.",
                ));
            }
            if key_alg_oid(&pem).as_deref() == Some(&ED25519_OID) {
                let pk = match parse_ed25519_pub(&pem) {
                    Some(p) => p,
                    None => return Ok(Value::Boolean(false)),
                };
                return Ok(Value::Boolean(rusty_web_crypto::ed25519_verify(
                    &pk, &tbs, &sig,
                )));
            }
            if let Some((n, e)) = parse_rsa_pub(&pem)
                .or_else(|| parse_rsa_priv(&pem).map(|facts| (facts[0].clone(), facts[1].clone())))
            {
                let dg = match sigalg.as_str() {
                    "1.2.840.113549.1.1.12" => "sha384",
                    "1.2.840.113549.1.1.13" => "sha512",
                    _ => "sha256",
                };
                let (h, hn) = sign_digest(dg, &tbs);
                return Ok(Value::Boolean(
                    rusty_web_crypto::rsa_pkcs1_v15_verify(&n, &e, &h, &sig, &hn).is_ok(),
                ));
            }
            if let Some((x, y)) = parse_ec_pub(&pem) {
                return Ok(Value::Boolean(match ecdsa_der_to_raw(&sig) {
                    Some(raw) => {
                        rusty_web_crypto::ecdsa_p256_sha256_verify(&x, &y, &tbs, &raw).is_ok()
                    }
                    None => false,
                }));
            }
            Ok(Value::Boolean(false))
        });

        register_method(rt, obj, "checkPrivateKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Boolean(false)),
            };
            let private = args.first().cloned().unwrap_or(Value::Undefined);
            let private_pem = key_as_pem(rt, &private).ok_or_else(|| {
                coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"privateKey\" argument must be an instance of KeyObject.",
                )
            })?;
            let public_pem = public_pem_from_private(&private_pem).ok_or_else(|| {
                coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_CRYPTO_INVALID_KEY_OBJECT_TYPE",
                    "Private key is not supported.",
                )
            })?;
            let certificate_pem = match rt.object_get(this, "publicKey") {
                Value::Object(key) => key_object_slot(rt, key, "__cruft_key_pem"),
                _ => Value::Undefined,
            };
            let Value::String(certificate_pem) = certificate_pem else {
                return Ok(Value::Boolean(false));
            };
            Ok(Value::Boolean(
                pem_to_der(&public_pem) == pem_to_der(certificate_pem.as_str()),
            ))
        });
        register_method(rt, obj, "toString", |rt, _a| {
            Ok(rt.object_get(
                match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Undefined),
                },
                "__pem",
            ))
        });
        register_method(rt, obj, "toJSON", |rt, _a| {
            Ok(rt.object_get(
                match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Undefined),
                },
                "__pem",
            ))
        });
        let legacy_certificate = cert.clone();
        register_method(rt, obj, "toLegacyObject", move |rt, _a| {
            Ok(crate::tls::peer_certificate_object(
                rt,
                Some(&legacy_certificate),
            ))
        });
        register_method(rt, obj, "checkHost", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let name = match args.first() {
                Some(Value::String(value)) if !value.as_str().contains('\0') => {
                    value.as_str().to_ascii_lowercase()
                }
                Some(Value::String(_)) => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "Invalid host name.",
                    ));
                }
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"name\" argument must be of type string.",
                    ));
                }
            };
            if name.is_empty() {
                return Ok(Value::Undefined);
            }
            let san = match rt.object_get(this, "__san_dns") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let cn = match rt.object_get(this, "__cn") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let subject_policy = match args.get(1) {
                None | Some(Value::Undefined) => "default".to_string(),
                Some(Value::Object(options)) => {
                    for key in [
                        "subject",
                        "wildcards",
                        "partialWildcards",
                        "multiLabelWildcards",
                        "singleLabelSubdomains",
                    ] {
                        let value = rt.object_get(*options, key);
                        if matches!(value, Value::Undefined) {
                            continue;
                        }
                        if key == "subject" {
                            if !matches!(value, Value::String(_)) {
                                return Err(coded_crypto_error(
                                    rt,
                                    "TypeError",
                                    "ERR_INVALID_ARG_TYPE",
                                    "The \"options.subject\" property must be of type string.",
                                ));
                            }
                        } else if !matches!(value, Value::Boolean(_)) {
                            return Err(coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_TYPE",
                                "The host matching options must be boolean.",
                            ));
                        }
                    }
                    match rt.object_get(*options, "subject") {
                        Value::String(value) => value.as_str().to_string(),
                        _ => "default".to_string(),
                    }
                }
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options\" argument must be of type object.",
                    ))
                }
            };
            let mut candidates: Vec<String> = san.lines().map(|line| line.to_string()).collect();
            match subject_policy.as_str() {
                "always" if !cn.is_empty() => candidates.push(cn),
                "never" => {}
                _ if candidates.is_empty() && !cn.is_empty() => candidates.push(cn),
                _ => {}
            }
            for pat in candidates {
                if host_matches(&pat.to_ascii_lowercase(), &name) {

                    return Ok(crypto_sval(&pat));
                }
            }
            Ok(Value::Undefined)
        });
        register_method(rt, obj, "checkIP", |rt, args| {
            let input = match args.first() {
                Some(Value::String(value)) => value.as_str(),
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"ip\" argument must be of type string.",
                    ));
                }
            };

            if input.starts_with('[') || input.ends_with(']') {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    "Invalid IP address.",
                ));
            }

            Ok(Value::Undefined)
        });
        register_method(rt, obj, "checkEmail", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let email = match args.first() {
                Some(Value::String(value)) if !value.as_str().contains('\0') => {
                    value.as_str().to_string()
                }
                Some(Value::String(_)) => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "Invalid email address.",
                    ))
                }
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"email\" argument must be of type string.",
                    ))
                }
            };
            if email.is_empty() {
                return Ok(Value::Undefined);
            }

            let stash = match rt.object_get(this, "__san_email") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            for e in stash.lines() {
                if e == email {
                    return Ok(crypto_sval(e));
                }
            }
            if stash.is_empty() {
                if let Value::String(subject_email) = rt.object_get(this, "__subject_email") {
                    if subject_email.as_str() == email {
                        return Ok(Value::String(subject_email));
                    }
                }
            }
            Ok(Value::Undefined)
        });

        register_method(rt, obj, "checkIssued", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(false)),
            };
            let other = match args.first() {
                Some(Value::Object(o))
                    if matches!(
                        rt.object_get(*o, "__cruft_x509_certificate__"),
                        Value::Boolean(true)
                    ) =>
                {
                    *o
                }
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"otherCert\" argument must be an instance of X509Certificate.",
                    ))
                }
            };
            let my_issuer = match rt.object_get(this, "__issuer_der") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let other_subject = match rt.object_get(other, "__subject_der") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let other_is_ca = matches!(rt.object_get(other, "ca"), Value::Boolean(true));
            Ok(Value::Boolean(
                other_is_ca && !my_issuer.is_empty() && my_issuer == other_subject,
            ))
        });
        Ok(Value::Object(obj))
    }

    fn dh_named_group(name: &str) -> Option<(&'static str, &'static str)> {
        match name {
        "modp1" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a63a3620ffffffffffffffff", "02")),
        "modp2" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece65381ffffffffffffffff", "02")),
        "modp5" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf0598da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb9ed529077096966d670c354e4abc9804f1746c08ca237327ffffffffffffffff", "02")),
        "modp14" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf0598da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb9ed529077096966d670c354e4abc9804f1746c08ca18217c32905e462e36ce3be39e772c180e86039b2783a2ec07a28fb5c55df06f4c52c9de2bcbf6955817183995497cea956ae515d2261898fa051015728e5a8aacaa68ffffffffffffffff", "02")),
        "modp15" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf0598da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb9ed529077096966d670c354e4abc9804f1746c08ca18217c32905e462e36ce3be39e772c180e86039b2783a2ec07a28fb5c55df06f4c52c9de2bcbf6955817183995497cea956ae515d2261898fa051015728e5a8aaac42dad33170d04507a33a85521abdf1cba64ecfb850458dbef0a8aea71575d060c7db3970f85a6e1e4c7abf5ae8cdb0933d71e8c94e04a25619dcee3d2261ad2ee6bf12ffa06d98a0864d87602733ec86a64521f2b18177b200cbbe117577a615d6c770988c0bad946e208e24fa074e5ab3143db5bfce0fd108e4b82d120a93ad2caffffffffffffffff", "02")),
        "modp16" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf0598da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb9ed529077096966d670c354e4abc9804f1746c08ca18217c32905e462e36ce3be39e772c180e86039b2783a2ec07a28fb5c55df06f4c52c9de2bcbf6955817183995497cea956ae515d2261898fa051015728e5a8aaac42dad33170d04507a33a85521abdf1cba64ecfb850458dbef0a8aea71575d060c7db3970f85a6e1e4c7abf5ae8cdb0933d71e8c94e04a25619dcee3d2261ad2ee6bf12ffa06d98a0864d87602733ec86a64521f2b18177b200cbbe117577a615d6c770988c0bad946e208e24fa074e5ab3143db5bfce0fd108e4b82d120a92108011a723c12a787e6d788719a10bdba5b2699c327186af4e23c1a946834b6150bda2583e9ca2ad44ce8dbbbc2db04de8ef92e8efc141fbecaa6287c59474e6bc05d99b2964fa090c3a2233ba186515be7ed1f612970cee2d7afb81bdd762170481cd0069127d5b05aa993b4ea988d8fddc186ffb7dc90a6c08f4df435c934063199ffffffffffffffff", "02")),
        "modp17" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf0598da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb9ed529077096966d670c354e4abc9804f1746c08ca18217c32905e462e36ce3be39e772c180e86039b2783a2ec07a28fb5c55df06f4c52c9de2bcbf6955817183995497cea956ae515d2261898fa051015728e5a8aaac42dad33170d04507a33a85521abdf1cba64ecfb850458dbef0a8aea71575d060c7db3970f85a6e1e4c7abf5ae8cdb0933d71e8c94e04a25619dcee3d2261ad2ee6bf12ffa06d98a0864d87602733ec86a64521f2b18177b200cbbe117577a615d6c770988c0bad946e208e24fa074e5ab3143db5bfce0fd108e4b82d120a92108011a723c12a787e6d788719a10bdba5b2699c327186af4e23c1a946834b6150bda2583e9ca2ad44ce8dbbbc2db04de8ef92e8efc141fbecaa6287c59474e6bc05d99b2964fa090c3a2233ba186515be7ed1f612970cee2d7afb81bdd762170481cd0069127d5b05aa993b4ea988d8fddc186ffb7dc90a6c08f4df435c93402849236c3fab4d27c7026c1d4dcb2602646dec9751e763dba37bdf8ff9406ad9e530ee5db382f413001aeb06a53ed9027d831179727b0865a8918da3edbebcf9b14ed44ce6cbaced4bb1bdb7f1447e6cc254b332051512bd7af426fb8f401378cd2bf5983ca01c64b92ecf032ea15d1721d03f482d7ce6e74fef6d55e702f46980c82b5a84031900b1c9e59e7c97fbec7e8f323a97a7e36cc88be0f1d45b7ff585ac54bd407b22b4154aacc8f6d7ebf48e1d814cc5ed20f8037e0a79715eef29be32806a1d58bb7c5da76f550aa3d8a1fbff0eb19ccb1a313d55cda56c9ec2ef29632387fe8d76e3c0468043e8f663f4860ee12bf2d5b0b7474d6e694f91e6dcc4024ffffffffffffffff", "02")),
        "modp18" => Some(("ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f14374fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7edee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf0598da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb9ed529077096966d670c354e4abc9804f1746c08ca18217c32905e462e36ce3be39e772c180e86039b2783a2ec07a28fb5c55df06f4c52c9de2bcbf6955817183995497cea956ae515d2261898fa051015728e5a8aaac42dad33170d04507a33a85521abdf1cba64ecfb850458dbef0a8aea71575d060c7db3970f85a6e1e4c7abf5ae8cdb0933d71e8c94e04a25619dcee3d2261ad2ee6bf12ffa06d98a0864d87602733ec86a64521f2b18177b200cbbe117577a615d6c770988c0bad946e208e24fa074e5ab3143db5bfce0fd108e4b82d120a92108011a723c12a787e6d788719a10bdba5b2699c327186af4e23c1a946834b6150bda2583e9ca2ad44ce8dbbbc2db04de8ef92e8efc141fbecaa6287c59474e6bc05d99b2964fa090c3a2233ba186515be7ed1f612970cee2d7afb81bdd762170481cd0069127d5b05aa993b4ea988d8fddc186ffb7dc90a6c08f4df435c93402849236c3fab4d27c7026c1d4dcb2602646dec9751e763dba37bdf8ff9406ad9e530ee5db382f413001aeb06a53ed9027d831179727b0865a8918da3edbebcf9b14ed44ce6cbaced4bb1bdb7f1447e6cc254b332051512bd7af426fb8f401378cd2bf5983ca01c64b92ecf032ea15d1721d03f482d7ce6e74fef6d55e702f46980c82b5a84031900b1c9e59e7c97fbec7e8f323a97a7e36cc88be0f1d45b7ff585ac54bd407b22b4154aacc8f6d7ebf48e1d814cc5ed20f8037e0a79715eef29be32806a1d58bb7c5da76f550aa3d8a1fbff0eb19ccb1a313d55cda56c9ec2ef29632387fe8d76e3c0468043e8f663f4860ee12bf2d5b0b7474d6e694f91e6dbe115974a3926f12fee5e438777cb6a932df8cd8bec4d073b931ba3bc832b68d9dd300741fa7bf8afc47ed2576f6936ba424663aab639c5ae4f5683423b4742bf1c978238f16cbe39d652de3fdb8befc848ad922222e04a4037c0713eb57a81a23f0c73473fc646cea306b4bcbc8862f8385ddfa9d4b7fa2c087e879683303ed5bdd3a062b3cf5b3a278a66d2a13f83f44f82ddf310ee074ab6a364597e899a0255dc164f31cc50846851df9ab48195ded7ea1b1d510bd7ee74d73faf36bc31ecfa268359046f4eb879f924009438b481c6cd7889a002ed5ee382bc9190da6fc026e479558e4475677e9aa9e3050e2765694dfc81f56e880b96e7160c980dd98edd3dfffffffffffffffff", "02")),
        _ => None,
    }
    }
    fn dh_mod_pow(base: &[u8], exp: &[u8], modulus: &[u8]) -> Vec<u8> {
        let b = rusty_web_crypto::BigUInt::from_be_bytes(base);
        let e = rusty_web_crypto::BigUInt::from_be_bytes(exp);
        let m = rusty_web_crypto::BigUInt::from_be_bytes(modulus);
        rusty_web_crypto::mod_pow_mont(&b, &e, &m).to_be_bytes(modulus.len())
    }
    fn dh_compare_unsigned(left: &[u8], right: &[u8]) -> std::cmp::Ordering {
        let left = left
            .iter()
            .position(|byte| *byte != 0)
            .map(|start| &left[start..])
            .unwrap_or(&[]);
        let right = right
            .iter()
            .position(|byte| *byte != 0)
            .map(|start| &right[start..])
            .unwrap_or(&[]);
        left.len().cmp(&right.len()).then_with(|| left.cmp(right))
    }

    fn validate_dh_peer_key(
        rt: &mut Runtime,
        peer: &[u8],
        modulus: &[u8],
    ) -> Result<(), RuntimeError> {
        if dh_compare_unsigned(peer, &[2]) == std::cmp::Ordering::Less {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_CRYPTO_INVALID_KEYLEN",
                "Supplied key is too small",
            ));
        }
        let p = rusty_web_crypto::BigUInt::from_be_bytes(modulus);
        let largest_peer = if p.is_zero() {
            p
        } else {
            p.sub(&rusty_web_crypto::BigUInt::one())
        };
        if rusty_web_crypto::BigUInt::from_be_bytes(peer).cmp(&largest_peer)
            != std::cmp::Ordering::Less
        {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_CRYPTO_INVALID_KEYLEN",
                "Supplied key is too large",
            ));
        }
        Ok(())
    }

    fn dh_random_private(modulus: &[u8]) -> Vec<u8> {

        let mut private = vec![0u8; modulus.len().clamp(1, 32)];
        let _ = rusty_web_crypto::get_random_values(&mut private);
        private[0] &= 0x7f;
        if private.iter().all(|byte| *byte == 0) {
            *private.last_mut().expect("DH private key has width") = 1;
        }
        private
    }
    fn dh_get(rt: &Runtime, obj: rusty_js_runtime::value::ObjectRef, key: &str) -> Vec<u8> {
        match rt.object_get(obj, key) {
            Value::String(s) => hex_decode(s.as_str()),
            _ => Vec::new(),
        }
    }

    fn dh_verify_error(prime: &[u8], generator: &[u8]) -> u32 {
        use rusty_web_crypto::BigUInt;
        use std::cmp::Ordering;
        let p = BigUInt::from_be_bytes(prime);
        let g = BigUInt::from_be_bytes(generator);
        let one = BigUInt::one();
        let two = BigUInt::from_be_bytes(&[2]);
        let mut flags = if p.bit_len() < 512 { 128 } else { 0 };
        if p.cmp(&one) != Ordering::Greater {
            return flags | 1 | 8;
        }
        let p_minus_one = p.sub(&one);
        if g.cmp(&one) != Ordering::Greater || g.cmp(&p_minus_one) != Ordering::Less {
            flags |= 8;
        }

        let canonical = p.to_be_bytes(p.bit_len().div_ceil(8));
        let known_safe = [
            "modp1", "modp2", "modp5", "modp14", "modp15", "modp16", "modp17", "modp18",
        ]
        .iter()
        .filter_map(|name| dh_named_group(name))
        .any(|(hex, _)| hex_decode(hex) == canonical);
        if !known_safe {
            if p.cmp(&two) == Ordering::Equal {
                flags |= 1 | 2;
            } else if !rusty_web_crypto::is_probable_prime_be(&canonical, 64) {
                flags |= 1;
            } else {
                let (q, _) = p_minus_one.divmod(&two);
                if !rusty_web_crypto::is_probable_prime_be(
                    &q.to_be_bytes(q.bit_len().div_ceil(8)),
                    64,
                ) {
                    flags |= 2;
                }
            }
        }
        flags
    }

    fn dh_make(
        rt: &mut Runtime,
        prime: Vec<u8>,
        gen: Vec<u8>,
    ) -> rusty_js_runtime::value::ObjectRef {
        let obj = new_object(rt);
        rt.object_set(obj, "__dh_p".into(), crypto_sval(&hex_encode(&prime)));
        rt.object_set(obj, "__dh_g".into(), crypto_sval(&hex_encode(&gen)));

        rt.object_set(
            obj,
            "verifyError".into(),
            Value::Number(dh_verify_error(&prime, &gen) as f64),
        );
        register_method(rt, obj, "generateKeys", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let p = dh_get(rt, this, "__dh_p");
            let g = dh_get(rt, this, "__dh_g");
            let private_missing = !matches!(rt.object_get(this, "__dh_priv"), Value::String(_));
            let priv_b = if private_missing {
                let private = dh_random_private(&p);
                reserve_secure_key_material(private.len())?;
                rt.object_set(this, "__dh_priv".into(), crypto_sval(&hex_encode(&private)));
                private
            } else {
                dh_get(rt, this, "__dh_priv")
            };
            let public_stale = private_missing
                || !matches!(rt.object_get(this, "__dh_pub"), Value::String(_))
                || matches!(
                    rt.object_get(this, "__dh_public_dirty"),
                    Value::Boolean(true)
                );
            let pubk = if public_stale {
                let public = dh_mod_pow(&g, &priv_b, &p);
                rt.object_set(this, "__dh_pub".into(), crypto_sval(&hex_encode(&public)));
                rt.object_set(this, "__dh_public_dirty".into(), Value::Boolean(false));
                public
            } else {
                dh_get(rt, this, "__dh_pub")
            };
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            Ok(ecdh_output(rt, &pubk, enc.as_deref()))
        });
        register_method(rt, obj, "getPublicKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let pubk = match rt.object_get(this, "__dh_pub") {
                Value::String(_) => dh_get(rt, this, "__dh_pub"),
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_INVALID_STATE",
                        "Invalid key state",
                    ))
                }
            };
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            Ok(ecdh_output(rt, &pubk, enc.as_deref()))
        });
        register_method(rt, obj, "getPrivateKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let pr = dh_get(rt, this, "__dh_priv");
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            Ok(ecdh_output(rt, &pr, enc.as_deref()))
        });
        register_method(rt, obj, "setPrivateKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let enc = args.get(1).and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            let pr = ecdh_input(
                rt,
                &args.first().cloned().unwrap_or(Value::Undefined),
                enc.as_deref(),
            );
            rt.object_set(this, "__dh_priv".into(), crypto_sval(&hex_encode(&pr)));
            rt.object_set(this, "__dh_public_dirty".into(), Value::Boolean(true));
            Ok(rt.current_this())
        });
        register_method(rt, obj, "computeSecret", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let other_is_str = matches!(args.first(), Some(Value::String(_)));
            let in_enc = if other_is_str {
                args.get(1).and_then(|v| {
                    if let Value::String(s) = v {
                        Some(s.as_str().to_string())
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            let out_enc = args.get(2).and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            let other = ecdh_input(
                rt,
                &args.first().cloned().unwrap_or(Value::Undefined),
                in_enc.as_deref(),
            );
            let (p, pr) = (dh_get(rt, this, "__dh_p"), dh_get(rt, this, "__dh_priv"));
            validate_dh_peer_key(rt, &other, &p)?;
            let secret = dh_mod_pow(&other, &pr, &p);
            Ok(ecdh_output(rt, &secret, out_enc.as_deref()))
        });
        register_method(rt, obj, "getPrime", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let p = dh_get(rt, this, "__dh_p");
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            Ok(ecdh_output(rt, &p, enc.as_deref()))
        });
        register_method(rt, obj, "getGenerator", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let g = dh_get(rt, this, "__dh_g");
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            Ok(ecdh_output(rt, &g, enc.as_deref()))
        });
        register_method(rt, obj, "setPublicKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let encoding = args.get(1).and_then(|value| match value {
                Value::String(value) => Some(value.as_str().to_string()),
                _ => None,
            });
            let public = ecdh_input(
                rt,
                &args.first().cloned().unwrap_or(Value::Undefined),
                encoding.as_deref(),
            );
            rt.object_set(this, "__dh_pub".into(), crypto_sval(&hex_encode(&public)));
            rt.object_set(this, "__dh_public_dirty".into(), Value::Boolean(false));
            Ok(rt.current_this())
        });
        obj
    }

    fn hex_decode(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..s.len() / 2)
            .filter_map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
            .collect()
    }
    fn p256_order() -> rusty_web_crypto::BigUInt {
        rusty_web_crypto::BigUInt::from_be_bytes(&[
            0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2,
            0xfc, 0x63, 0x25, 0x51,
        ])
    }
    fn ecdh_gen_scalar() -> Vec<u8> {
        ecdh_gen_scalar_curve(&rusty_web_crypto::curve_p256())
    }
    fn ecdh_gen_scalar_curve(curve: &rusty_web_crypto::Curve) -> Vec<u8> {
        use std::cmp::Ordering;
        let zero = rusty_web_crypto::BigUInt::from_be_bytes(&[0]);
        loop {
            let mut bytes = vec![0u8; curve.coord_bytes];
            let _ = rusty_web_crypto::get_random_values(&mut bytes);
            let d = rusty_web_crypto::BigUInt::from_be_bytes(&bytes);
            if d.cmp(&zero) == Ordering::Greater && d.cmp(&curve.n) == Ordering::Less {
                return bytes;
            }
        }
    }

    fn ecdh_pubkey(d_bytes: &[u8]) -> Vec<u8> {
        let d = rusty_web_crypto::BigUInt::from_be_bytes(d_bytes);
        match rusty_web_crypto::p256_scalar_mul_base_solinas(&d) {
            rusty_web_crypto::P256Point::Affine { x, y } => {
                let mut out = vec![0x04u8];
                out.extend_from_slice(&x.to_be_bytes(32));
                out.extend_from_slice(&y.to_be_bytes(32));
                out
            }
            _ => Vec::new(),
        }
    }

    fn ecdh_input(rt: &mut Runtime, v: &Value, enc: Option<&str>) -> Vec<u8> {
        match v {

            Value::String(s) => match enc {
                Some("base64") => b64_to_bytes(s.as_str()),
                Some("base64url") => b64_to_bytes(&s.as_str().replace('-', "+").replace('_', "/")),
                Some("latin1") | Some("binary") => s.as_str().chars().map(|c| c as u8).collect(),
                Some("utf8") | Some("utf-8") => s.as_str().as_bytes().to_vec(),
                _ => hex_decode(s.as_str()),
            },
            _ => extract_bytes(rt, v),
        }
    }

    fn ecdh_output(rt: &mut Runtime, bytes: &[u8], enc: Option<&str>) -> Value {
        match enc {
            Some("hex") => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                hex_encode(bytes),
            ))),
            Some("base64") => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                base64_encode(bytes),
            ))),
            Some("latin1") | Some("binary") => {
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    bytes.iter().map(|&b| b as char).collect::<String>(),
                )))
            }
            _ => make_buffer(rt, bytes),
        }
    }
    fn ecdh_d_of(rt: &Runtime, obj: rusty_js_runtime::value::ObjectRef) -> Vec<u8> {
        match rt.object_get(obj, "__ecdh_d") {
            Value::String(s) => hex_decode(s.as_str()),
            _ => Vec::new(),
        }
    }
    fn ecdh_lifecycle_error(rt: &mut Runtime, message: &str) -> RuntimeError {
        RuntimeError::Thrown(
            rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
                .map(Value::Object)
                .unwrap_or_else(|| crypto_sval(message)),
        )
    }
    fn ecdh_public_of(
        rt: &mut Runtime,
        obj: rusty_js_runtime::value::ObjectRef,
        curve: &rusty_web_crypto::Curve,
    ) -> Result<Vec<u8>, RuntimeError> {
        if let Value::String(point) = rt.object_get(obj, "__ecdh_pub") {
            return Ok(hex_decode(point.as_str()));
        }
        let private = ecdh_d_of(rt, obj);
        if private.is_empty() {
            return Err(ecdh_lifecycle_error(rt, "Failed to get ECDH public key"));
        }
        Ok(ecdh_pubkey_curve(curve, &private))
    }

    fn crypto_sval(s: &str) -> Value {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            s.to_string(),
        )))
    }

    fn build_secret_key(rt: &mut Runtime, bytes: &[u8]) -> ObjectRef {
        let ko = new_object(rt);

        if let Some(Value::Object(p)) = rt
            .engine_helpers
            .get("__cruft_SecretKeyObject_proto")
            .cloned()
        {
            rt.obj_mut(ko).proto = Some(p);
        }

        set_key_object_slot(rt, ko, "__cruft_key_object", Value::Boolean(true));
        set_key_object_slot(rt, ko, "__cruft_key_type", crypto_sval("secret"));
        set_key_object_slot(rt, ko, "__cruft_key_bytes", crypto_sval(&hex_encode(bytes)));
        set_key_object_slot(
            rt,
            ko,
            "__cruft_symmetric_key_size",
            Value::Number(bytes.len() as f64),
        );
        ko
    }

    for (async_name, sync_name) in [
        ("pbkdf2", "pbkdf2Sync"),
        ("scrypt", "scryptSync"),
        ("randomFill", "randomFillSync"),
        ("hkdf", "hkdfSync"),
        ("generateKey", "generateKeySync"),
    ] {
        let sname = sync_name.to_string();
        register_method(rt, crypto, async_name, move |rt, args| {
            crate::node_stubs::trace_threadpool_work("crypto");
            let cb = args.iter().rev().find(|v| rt.is_callable(v)).cloned();
            let pass: Vec<Value> = args
                .iter()
                .filter(|v| !rt.is_callable(v))
                .cloned()
                .collect();
            let Some(cg) = node_crypto_namespace(rt) else {
                return Ok(Value::Undefined);
            };
            let sync_fn = rt.object_get(cg, &sname);
            if !rt.is_callable(&sync_fn) {
                if let Some(cb) = cb {
                    let err = crypto_sval(&format!("crypto.{sname}: not implemented"));
                    let cb_args = vec![err];
                    let domain = active_domain(rt);
                    let mut roots = crate::timer::roots_for_callback(&cb, &cb_args);
                    if let Value::Object(domain) = domain {
                        roots.push(domain);
                    }
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "crypto async callback",
                        roots,
                        move |rt| {
                            call_crypto_callback_in_domain(rt, domain, cb, cb_args)?;
                            Ok(())
                        },
                    );
                }
                return Ok(Value::Undefined);
            }
            let mut roots = vec![Value::Object(cg), sync_fn.clone()];
            roots.extend(pass.iter().cloned());
            if let Some(cb) = &cb {
                roots.push(cb.clone());
            }
            let _sync_roots = rt.push_temporary_value_roots(&roots);
            match rt.call_function(sync_fn, Value::Object(cg), pass) {
                Ok(v) => {
                    let Some(cb) = cb else {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            "The \"callback\" argument must be of type function",
                        ));
                    };
                    let cb_args = vec![Value::Null, v];
                    let domain = active_domain(rt);
                    let mut roots = crate::timer::roots_for_callback(&cb, &cb_args);
                    if let Value::Object(domain) = domain {
                        roots.push(domain);
                    }
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "crypto async callback",
                        roots,
                        move |rt| {
                            call_crypto_callback_in_domain(rt, domain, cb, cb_args)?;
                            Ok(())
                        },
                    );
                }

                Err(e) => return Err(e),
            }
            Ok(Value::Undefined)
        });
    }

    if !rt.is_callable(&rt.object_get(crypto, "hkdfSync")) {
        register_method(rt, crypto, "hkdfSync", |rt, args| {

            require_string_arg(rt, args.first(), "digest")?;
            if !matches!(args.get(1), Some(Value::Object(id)) if !matches!(rusty_js_runtime::crypto_key_slot(rt, *id, "material"), Value::Undefined))
            {
                require_byte_source_arg(rt, args.get(1), "ikm", "of type string or an instance of SecretKeyObject, ArrayBuffer, TypedArray, DataView, or Buffer", true)?;
            }
            if matches!(args.get(1), Some(Value::Object(id)) if !matches!(rusty_js_runtime::crypto_key_slot(rt, *id, "material"), Value::Undefined))
            {
                return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"ikm\" argument must be of type string or an instance of SecretKeyObject, ArrayBuffer, TypedArray, DataView, or Buffer. Received an instance of CryptoKey",
            ));
            }
            require_byte_source_arg(
                rt,
                args.get(2),
                "salt",
                "of type string or an instance of ArrayBuffer, TypedArray, DataView, or Buffer",
                false,
            )?;
            require_byte_source_arg(
                rt,
                args.get(3),
                "info",
                "of type string or an instance of ArrayBuffer, TypedArray, DataView, or Buffer",
                false,
            )?;
            require_number_arg(rt, args.get(4), "length")?;
            let digest = value_string(args.first());
            let ikm = extract_bytes(rt, &args.get(1).cloned().unwrap_or(Value::Undefined));
            let salt = extract_bytes(rt, &args.get(2).cloned().unwrap_or(Value::Undefined));
            let info = extract_bytes(rt, &args.get(3).cloned().unwrap_or(Value::Undefined));

            if info.len() > 1024 {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    "The value of \"info\" is out of range",
                ));
            }
            let keylen = match args.get(4) {
                Some(Value::Number(n)) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
                    *n as usize
                }
                Some(Value::Number(_)) => {
                    return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        "The value of \"length\" is out of range",
                    ))
                }
                Some(_) | None => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"length\" argument must be of type number",
                    ))
                }
            };

            let hlen = match normalize_digest(&digest).as_str() {
                "sha1" => 20usize,
                "sha256" => 32,
                "sha384" => 48,
                "sha512" => 64,
                _ => 0,
            };
            if hlen == 0 {
                return Err(invalid_digest_error(rt, &digest));
            }
            if hlen > 0 && keylen > 255 * hlen {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_CRYPTO_INVALID_KEYLEN",
                    "Invalid key length",
                ));
            }
            let out = match normalize_digest(&digest).as_str() {
                "sha1" => rusty_web_crypto::hkdf_sha1(&ikm, &salt, &info, keylen),
                "sha256" => rusty_web_crypto::hkdf_sha256(&ikm, &salt, &info, keylen),
                "sha384" => rusty_web_crypto::hkdf_sha384(&ikm, &salt, &info, keylen),
                "sha512" => rusty_web_crypto::hkdf_sha512(&ikm, &salt, &info, keylen),
                _ => Err("unsupported digest".into()),
            }
            .map_err(|e| crypto_error(format!("node:crypto hkdfSync: {e}")))?;
            Ok(make_arraybuffer(rt, &out))
        });
    }

    register_method(rt, crypto, "hash", |rt, args| {
        let algo = match args.first() {
            Some(Value::String(algo)) => Value::String(algo.clone()),
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"algorithm\" argument must be of type string",
                ));
            }
        };
        let data = args.get(1).cloned().unwrap_or(Value::Undefined);
        let valid_data = match &data {
            Value::String(_) => true,
            Value::Object(id) => {
                rt.obj(*id).is_buffer
                    || rt.typed_array_views.contains_key(id)
                    || rt.array_buffers.contains_key(id)
            }
            _ => false,
        };
        if !valid_data {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"input\" argument must be of type string or an instance of Buffer, TypedArray, or DataView",
            ));
        }
        let validate_encoding = |rt: &mut Runtime, value: Value| -> Result<Value, RuntimeError> {
            match value {
                Value::Undefined => Ok(crypto_sval("hex")),
                Value::String(enc) => match enc.as_str() {
                    "buffer" | "hex" | "base64" | "base64url" | "latin1" | "binary" => {
                        Ok(Value::String(enc))
                    }
                    _ => Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "The \"outputEncoding\" argument is invalid",
                    )),
                },
                _ => Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"outputEncoding\" argument must be of type string",
                )),
            }
        };
        let (enc, hash_options) = match args.get(2).cloned().unwrap_or(Value::Undefined) {
            Value::Object(options) => {
                let enc = validate_encoding(rt, rt.object_get(options, "outputEncoding"))?;
                if let Value::Number(length) = rt.object_get(options, "outputLength") {
                    if !length.is_finite() || length < 0.0 || length.fract() != 0.0 {
                        return Err(coded_crypto_error(
                            rt,
                            "RangeError",
                            "ERR_OUT_OF_RANGE",
                            "The \"outputLength\" argument is out of range",
                        ));
                    }
                    let algorithm = match &algo {
                        Value::String(value) => value.as_str(),
                        _ => unreachable!(),
                    };
                    let normalized = normalize_digest(algorithm);
                    if normalized != "shake128" && normalized != "shake256" {
                        let expected = digest_bytes(algorithm, &[]).len();
                        if length as usize != expected {
                            return Err(RuntimeError::Thrown(
                                rusty_js_runtime::intrinsics::make_error_instance(
                                    rt,
                                    "Error",
                                    &format!(
                                        "Output length {} is invalid for {}, which does not support XOF",
                                        length as usize, algorithm
                                    ),
                                )
                                .map(Value::Object)
                                .unwrap_or(Value::Undefined),
                            ));
                        }
                    }
                }
                (enc, Some(Value::Object(options)))
            }
            value => (validate_encoding(rt, value)?, None),
        };
        let Some(cg) = node_crypto_namespace(rt) else {
            return Ok(Value::Undefined);
        };
        let ch = rt.object_get(cg, "createHash");
        let mut create_args = vec![algo];
        if let Some(options) = hash_options {
            create_args.push(options);
        }
        let h = rt.call_function(ch, Value::Object(cg), create_args)?;
        if let Value::Object(hid) = h {
            let upd = rt.object_get(hid, "update");
            rt.call_function(upd, Value::Object(hid), vec![data])?;
            let dig = rt.object_get(hid, "digest");
            return rt.call_function(dig, Value::Object(hid), vec![enc]);
        }
        Ok(Value::Undefined)
    });

    register_method(rt, crypto, "randomInt", |rt, args| {
        const MAX_RANDOM_INT_RANGE: f64 = 0xFFFF_FFFF_FFFFu64 as f64;
        let has_min = args.len() >= 2 && !rt.is_callable(&args[1]);
        let (min, max, callback) = if has_min {
            let min =
                random_int_safe_integer(rt, "min", args.first().unwrap_or(&Value::Undefined))?;
            let max = random_int_safe_integer(rt, "max", args.get(1).unwrap_or(&Value::Undefined))?;
            (min, max, args.get(2))
        } else {
            let max =
                random_int_safe_integer(rt, "max", args.first().unwrap_or(&Value::Undefined))?;
            (0.0, max, args.get(1))
        };
        if let Some(callback) = callback.filter(|value| !matches!(value, Value::Undefined)) {
            if !rt.is_callable(callback) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"callback\" argument must be of type function.{}",
                        random_argument_suffix(rt, callback)
                    ),
                ));
            }
        }
        if max <= min {
            let msg = format!(
                "The value of \"max\" is out of range. It must be greater than the value of \"min\" ({}). Received {}",
                rusty_js_runtime::node_received::message_number(min),
                crypto_number_display(max)
            );
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &msg,
            ));
        }
        let range = max - min;
        if range > MAX_RANDOM_INT_RANGE {
            let received = crypto_number_display(range);
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"max - min\" is out of range. It must be <= {}. Received {received}",
                    MAX_RANDOM_INT_RANGE as u64,
                ),
            ));
        }
        let Some(cg) = node_crypto_namespace(rt) else {
            return Ok(Value::Undefined);
        };
        let rb = rt.object_get(cg, "randomBytes");
        let _random_roots = rt.push_temporary_value_roots(&[Value::Object(cg), rb.clone()]);
        let buf = rt.call_function(rb, Value::Object(cg), vec![Value::Number(6.0)])?;
        let _buf_root = rt.push_temporary_value_roots(&[buf.clone()]);
        let acc = extract_bytes(rt, &buf)
            .into_iter()
            .take(6)
            .fold(0f64, |value, byte| value * 256.0 + byte as f64);
        let v = min + (acc % range).floor();
        let cb = callback.cloned().filter(|value| rt.is_callable(value));
        if let Some(cb) = cb {
            let result = Value::Number(v);
            let domain = active_domain(rt);
            enqueue_crypto_callback_args(
                rt,
                "crypto.randomInt",
                domain,
                cb,
                vec![Value::Null, result],
            );
            return Ok(Value::Undefined);
        }
        Ok(Value::Number(v))
    });
    register_method(rt, crypto, "randomUUIDv7", |rt, args| {
        if let Some(options) = args
            .first()
            .filter(|value| !matches!(value, Value::Undefined))
        {
            let Value::Object(options) = options else {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object.",
                ));
            };
            if !matches!(
                rt.object_get(*options, "disableEntropyCache"),
                Value::Undefined | Value::Boolean(_)
            ) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options.disableEntropyCache\" property must be of type boolean.",
                ));
            }
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let millis = LAST_UUID_V7_MILLIS.with(|last| {
            let next = now.max(last.get());
            last.set(next);
            next
        });
        let mut b = [0u8; 16];
        fill_random(&mut b)?;
        for (index, byte) in b[..6].iter_mut().enumerate() {
            *byte = (millis >> (40 - index * 8)) as u8;
        }
        b[6] = (b[6] & 0x0f) | 0x70;
        b[8] = (b[8] & 0x3f) | 0x80;
        Ok(Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
        )))))
    });

    register_method(rt, crypto, "getFips", |_rt, _a| Ok(Value::Number(0.0)));
    register_method(rt, crypto, "setFips", |rt, _a| {
        let inprocess_worker = matches!(
            rt.global_get("process"),
            Value::Object(process)
                if matches!(rt.object_get(process, "__cruft_inprocess_worker"), Value::Boolean(true))
        );
        let worker_thread = matches!(
            crate::node_stubs::worker_namespace(rt),
            Value::Object(worker_threads)
                if matches!(rt.object_get(worker_threads, "isMainThread"), Value::Boolean(false))
        );
        if std::env::var_os("CRUFT_WORKER").is_some() || inprocess_worker || worker_thread {
            return Err(RuntimeError::TypeError(
                "Calling crypto.setFips() is not supported in workers".into(),
            ));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, crypto, "setEngine", |_rt, _a| Ok(Value::Undefined));
    register_method(rt, crypto, "secureHeapUsed", |rt, _a| {
        let o = new_object(rt);
        let (total, min) = secure_heap_configuration().unwrap_or((0, 0));
        let used = secure_heap_used();
        rt.object_set(o, "total".into(), Value::Number(total as f64));
        rt.object_set(o, "min".into(), Value::Number(min as f64));
        rt.object_set(o, "used".into(), Value::Number(used as f64));
        rt.object_set(
            o,
            "utilization".into(),
            Value::Number(if total == 0 {
                0.0
            } else {
                used as f64 / total as f64
            }),
        );
        Ok(Value::Object(o))
    });
    register_method(rt, crypto, "getCipherInfo", |rt, args| {

        #[allow(clippy::type_complexity)]
        const T: &[(&str, &str, u32, &str, Option<u32>, u32, Option<u32>)] = &[
            (
                "aes-128-cbc",
                "aes-128-cbc",
                419,
                "cbc",
                Some(16),
                16,
                Some(16),
            ),
            (
                "aes-192-cbc",
                "aes-192-cbc",
                423,
                "cbc",
                Some(16),
                24,
                Some(16),
            ),
            (
                "aes-256-cbc",
                "aes-256-cbc",
                427,
                "cbc",
                Some(16),
                32,
                Some(16),
            ),
            (
                "aes-128-ctr",
                "aes-128-ctr",
                904,
                "ctr",
                Some(1),
                16,
                Some(16),
            ),
            (
                "aes-192-ctr",
                "aes-192-ctr",
                905,
                "ctr",
                Some(1),
                24,
                Some(16),
            ),
            (
                "aes-256-ctr",
                "aes-256-ctr",
                906,
                "ctr",
                Some(1),
                32,
                Some(16),
            ),
            (
                "aes-128-gcm",
                "id-aes128-gcm",
                895,
                "gcm",
                Some(1),
                16,
                Some(12),
            ),
            (
                "aes-192-gcm",
                "id-aes192-gcm",
                898,
                "gcm",
                Some(1),
                24,
                Some(12),
            ),
            (
                "aes-256-gcm",
                "id-aes256-gcm",
                901,
                "gcm",
                Some(1),
                32,
                Some(12),
            ),
            (
                "aes-128-ccm",
                "id-aes128-ccm",
                896,
                "ccm",
                Some(1),
                16,
                Some(12),
            ),
            (
                "aes-192-ccm",
                "id-aes192-ccm",
                899,
                "ccm",
                Some(1),
                24,
                Some(12),
            ),
            (
                "aes-256-ccm",
                "id-aes256-ccm",
                902,
                "ccm",
                Some(1),
                32,
                Some(12),
            ),
            (
                "aes-128-ocb",
                "aes-128-ocb",
                958,
                "ocb",
                Some(16),
                16,
                Some(12),
            ),
            (
                "aes-192-ocb",
                "aes-192-ocb",
                959,
                "ocb",
                Some(16),
                24,
                Some(12),
            ),
            (
                "aes-256-ocb",
                "aes-256-ocb",
                960,
                "ocb",
                Some(16),
                32,
                Some(12),
            ),
            ("aes-128-ecb", "aes-128-ecb", 418, "ecb", Some(16), 16, None),
            ("aes-192-ecb", "aes-192-ecb", 422, "ecb", Some(16), 24, None),
            ("aes-256-ecb", "aes-256-ecb", 426, "ecb", Some(16), 32, None),
            (
                "aes-128-cfb",
                "aes-128-cfb",
                421,
                "cfb",
                Some(1),
                16,
                Some(16),
            ),
            (
                "aes-192-cfb",
                "aes-192-cfb",
                425,
                "cfb",
                Some(1),
                24,
                Some(16),
            ),
            (
                "aes-256-cfb",
                "aes-256-cfb",
                429,
                "cfb",
                Some(1),
                32,
                Some(16),
            ),
            (
                "aes-128-ofb",
                "aes-128-ofb",
                420,
                "ofb",
                Some(1),
                16,
                Some(16),
            ),
            (
                "aes-192-ofb",
                "aes-192-ofb",
                424,
                "ofb",
                Some(1),
                24,
                Some(16),
            ),
            (
                "aes-256-ofb",
                "aes-256-ofb",
                428,
                "ofb",
                Some(1),
                32,
                Some(16),
            ),
            (
                "aes-128-ccm",
                "id-aes128-ccm",
                896,
                "ccm",
                Some(1),
                16,
                Some(12),
            ),
            (
                "aes-192-ccm",
                "id-aes192-ccm",
                899,
                "ccm",
                Some(1),
                24,
                Some(12),
            ),
            (
                "aes-256-ccm",
                "id-aes256-ccm",
                902,
                "ccm",
                Some(1),
                32,
                Some(12),
            ),
            (
                "aes-128-ocb",
                "aes-128-ocb",
                958,
                "ocb",
                Some(16),
                16,
                Some(12),
            ),
            (
                "aes-192-ocb",
                "aes-192-ocb",
                959,
                "ocb",
                Some(16),
                24,
                Some(12),
            ),
            (
                "aes-256-ocb",
                "aes-256-ocb",
                960,
                "ocb",
                Some(16),
                32,
                Some(12),
            ),
            (
                "chacha20-poly1305",
                "chacha20-poly1305",
                1018,
                "stream",
                None,
                32,
                Some(12),
            ),
            ("chacha20", "chacha20", 1019, "stream", None, 32, Some(16)),
        ];
        let found = match args.first() {
            Some(Value::String(s)) => {
                let n = s.as_str().to_ascii_lowercase();
                T.iter().find(|e| e.0 == n)
            }
            Some(Value::Number(nid)) => {
                let nid = *nid as u32;
                T.iter().find(|e| e.2 == nid)
            }
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"cipher\" argument must be of type string or number.{}",
                        invalid_arg_type_suffix(rt, value)
                    ),
                ));
            }
        };
        let options = match args.get(1) {
            None | Some(Value::Undefined) => None,
            Some(Value::Object(id))
                if !matches!(
                    rt.array_is_array_via(&[Value::Object(*id)])?,
                    Value::Boolean(true)
                ) =>
            {
                Some(*id)
            }
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"options\" argument must be of type object.{}",
                        invalid_arg_type_suffix(rt, value)
                    ),
                ));
            }
        };
        let mut option_length = |name: &str| -> Result<Option<f64>, RuntimeError> {
            let Some(options) = options else {
                return Ok(None);
            };
            match rt.object_get(options, name) {
                Value::Undefined => Ok(None),
                Value::Number(length) => Ok(Some(length)),
                value => Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"options.{name}\" property must be of type number.{}",
                        invalid_arg_type_suffix(rt, Some(&value))
                    ),
                )),
            }
        };
        let key_length = option_length("keyLength")?;
        let iv_length = option_length("ivLength")?;
        let e = match found {
            Some(e) => e,
            None => return Ok(Value::Undefined),
        };
        let iv_length_matches = |length: f64| match e.3 {
            "ccm" => (7.0..=13.0).contains(&length),
            "ocb" => (1.0..=15.0).contains(&length),
            _ => e.6 == Some(length as u32),
        };
        if key_length.is_some_and(|length| length != e.5 as f64)
            || iv_length.is_some_and(|length| !iv_length_matches(length))
        {
            return Ok(Value::Undefined);
        }
        let s = |txt: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(txt)));
        let o = new_object(rt);

        rt.object_set(o, "mode".into(), s(e.3));
        rt.object_set(o, "name".into(), s(e.1));
        rt.object_set(o, "nid".into(), Value::Number(e.2 as f64));
        rt.object_set(o, "keyLength".into(), Value::Number(e.5 as f64));
        if let Some(bs) = e.4 {
            rt.object_set(o, "blockSize".into(), Value::Number(bs as f64));
        }
        if let Some(iv) = e.6 {
            rt.object_set(o, "ivLength".into(), Value::Number(iv as f64));
        }
        Ok(Value::Object(o))
    });

    {
        let c = new_object(rt);
        for (k, v) in [
            ("RSA_PKCS1_PADDING", 1.0),
            ("RSA_NO_PADDING", 3.0),
            ("RSA_PKCS1_OAEP_PADDING", 4.0),
            ("RSA_X931_PADDING", 5.0),
            ("RSA_PKCS1_PSS_PADDING", 6.0),
            ("RSA_PSS_SALTLEN_DIGEST", -1.0),
            ("RSA_PSS_SALTLEN_MAX_SIGN", -2.0),
            ("RSA_PSS_SALTLEN_AUTO", -2.0),
            ("POINT_CONVERSION_COMPRESSED", 2.0),
            ("POINT_CONVERSION_UNCOMPRESSED", 4.0),
            ("POINT_CONVERSION_HYBRID", 6.0),

            ("SSL_OP_ALL", 2147485776.0),
            ("SSL_OP_ALLOW_NO_DHE_KEX", 1024.0),
            ("SSL_OP_ALLOW_UNSAFE_LEGACY_RENEGOTIATION", 262144.0),
            ("SSL_OP_CIPHER_SERVER_PREFERENCE", 4194304.0),
            ("SSL_OP_CISCO_ANYCONNECT", 32768.0),
            ("SSL_OP_COOKIE_EXCHANGE", 8192.0),
            ("SSL_OP_CRYPTOPRO_TLSEXT_BUG", 2147483648.0),
            ("SSL_OP_DONT_INSERT_EMPTY_FRAGMENTS", 2048.0),
            ("SSL_OP_LEGACY_SERVER_CONNECT", 4.0),
            ("SSL_OP_NO_COMPRESSION", 131072.0),
            ("SSL_OP_NO_ENCRYPT_THEN_MAC", 524288.0),
            ("SSL_OP_NO_QUERY_MTU", 4096.0),
            ("SSL_OP_NO_RENEGOTIATION", 1073741824.0),
            ("SSL_OP_NO_SESSION_RESUMPTION_ON_RENEGOTIATION", 65536.0),
            ("SSL_OP_NO_SSLv2", 0.0),
            ("SSL_OP_NO_SSLv3", 33554432.0),
            ("SSL_OP_NO_TICKET", 16384.0),
            ("SSL_OP_NO_TLSv1", 67108864.0),
            ("SSL_OP_NO_TLSv1_1", 268435456.0),
            ("SSL_OP_NO_TLSv1_2", 134217728.0),
            ("SSL_OP_NO_TLSv1_3", 536870912.0),
            ("SSL_OP_PRIORITIZE_CHACHA", 2097152.0),
            ("SSL_OP_TLS_ROLLBACK_BUG", 8388608.0),

            ("ENGINE_METHOD_RSA", 1.0),
            ("ENGINE_METHOD_DSA", 2.0),
            ("ENGINE_METHOD_DH", 4.0),
            ("ENGINE_METHOD_RAND", 8.0),
            ("ENGINE_METHOD_EC", 2048.0),
            ("ENGINE_METHOD_CIPHERS", 64.0),
            ("ENGINE_METHOD_DIGESTS", 128.0),
            ("ENGINE_METHOD_PKEY_METHS", 512.0),
            ("ENGINE_METHOD_PKEY_ASN1_METHS", 1024.0),
            ("ENGINE_METHOD_ALL", 65535.0),
            ("ENGINE_METHOD_NONE", 0.0),

            ("DH_CHECK_P_NOT_SAFE_PRIME", 2.0),
            ("DH_CHECK_P_NOT_PRIME", 1.0),
            ("DH_UNABLE_TO_CHECK_GENERATOR", 4.0),
            ("DH_NOT_SUITABLE_GENERATOR", 8.0),

            ("TLS1_VERSION", 769.0),
            ("TLS1_1_VERSION", 770.0),
            ("TLS1_2_VERSION", 771.0),
            ("TLS1_3_VERSION", 772.0),
        ] {
            rt.object_set(c, k.to_string(), Value::Number(v));
        }

        for (key, value) in [
            (
                "defaultCoreCipherList",
                DEFAULT_CORE_CIPHER_LIST.to_string(),
            ),
            ("defaultCipherList", default_cipher_list()),
        ] {
            rt.object_set(
                c,
                key.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(value))),
            );
        }
        set_constant(rt, crypto, "constants", Value::Object(c));
    }

    register_method(rt, crypto, "generateKeyPair", |rt, args| {
        if !matches!(args.last(), Some(value) if rt.is_callable(value)) {

            let last = if args.get(1).is_some_and(|v| rt.is_callable(v)) {
                args.get(1).cloned()
            } else {
                args.get(2).cloned()
            };
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"callback\" argument must be of type function.{}",
                    invalid_arg_type_suffix(rt, last.as_ref())
                ),
            ));
        }
        let cb = args.iter().rev().find(|v| rt.is_callable(v)).cloned();
        let pass: Vec<Value> = args
            .iter()
            .filter(|v| !rt.is_callable(v))
            .cloned()
            .collect();
        let Some(cg) = node_crypto_namespace(rt) else {
            return Ok(Value::Undefined);
        };
        let sync_fn = rt.object_get(cg, "generateKeyPairSync");

        let supported_type = matches!(args.first(), Some(Value::String(_)));
        let has_options = pass.get(1);
        let has_options_object = matches!(has_options, Some(Value::Object(_)));

        let options_optional = matches!(
            args.first(),
            Some(Value::String(kind)) if matches!(kind.as_str(), "ed25519" | "ed448" | "x25519" | "x448")
                || kind.as_str().starts_with("ml-")
                || kind.as_str().starts_with("slh-")
        );
        if !supported_type {
            return rt.call_function(sync_fn, Value::Object(cg), pass);
        }
        if !has_options_object && !(options_optional && has_options.is_none()) {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options\" argument must be of type object.{}",
                    invalid_arg_type_suffix(rt, has_options)
                ),
            ));
        }

        let mut roots = vec![Value::Object(cg), sync_fn.clone()];
        roots.extend(pass.iter().cloned());
        if let Some(cb) = &cb {
            roots.push(cb.clone());
        }
        let _sync_roots = rt.push_temporary_value_roots(&roots);
        match rt.call_function(sync_fn, Value::Object(cg), pass) {
            Ok(Value::Object(res)) => {
                let pub_k = rt.object_get(res, "publicKey");
                let priv_k = rt.object_get(res, "privateKey");
                if let Some(cb) = cb {
                    let _call_roots = rt.push_temporary_value_roots(&[
                        cb.clone(),
                        Value::Object(res),
                        pub_k.clone(),
                        priv_k.clone(),
                    ]);
                    let domain = active_domain(rt);
                    enqueue_crypto_callback_args(
                        rt,
                        "crypto.generateKeyPair",
                        domain,
                        cb,
                        vec![Value::Null, pub_k, priv_k],
                    );
                }
            }
            Err(e) => {
                let err = crypto_callback_error_value(rt, e);

                let code = match &err {
                    Value::Object(id) => value_string(Some(&rt.object_get(*id, "code"))),
                    _ => String::new(),
                };
                if code.starts_with("ERR_INVALID_ARG_")
                    || matches!(
                        code.as_str(),
                        "ERR_OUT_OF_RANGE"
                            | "ERR_MISSING_OPTION"
                            | "ERR_INCOMPATIBLE_OPTION_PAIR"
                            | "ERR_CRYPTO_INVALID_CURVE"
                            | "ERR_CRYPTO_UNKNOWN_DH_GROUP"
                            | "ERR_CRYPTO_INVALID_DIGEST"
                            | "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS"
                    )
                {
                    return Err(RuntimeError::Thrown(err));
                }
                if let Some(cb) = cb {
                    let domain = active_domain(rt);
                    enqueue_crypto_callback_args(
                        rt,
                        "crypto.generateKeyPair",
                        domain,
                        cb,
                        vec![err],
                    );
                }
            }
            _ => {}
        }
        Ok(Value::Undefined)
    });

    if let Value::Object(original) = rt.object_get(crypto, "generateKeyPair") {
        let custom = make_callable_rooted(
            rt,
            "generateKeyPairPromisified",
            vec![original],
            move |rt, args| {
                let promise = new_promise(rt);
                let callback = make_callable_rooted(
                    rt,
                    "generateKeyPairPromiseCallback",
                    vec![promise],
                    move |rt, callback_args| {
                        let error = callback_args.first().cloned().unwrap_or(Value::Null);
                        if !matches!(
                            error,
                            Value::Null | Value::Undefined | Value::Boolean(false)
                        ) {
                            reject_promise(rt, promise, error);
                            return Ok(Value::Undefined);
                        }
                        let keys = new_object(rt);
                        rt.object_set(
                            keys,
                            "publicKey".into(),
                            callback_args.get(1).cloned().unwrap_or(Value::Undefined),
                        );
                        rt.object_set(
                            keys,
                            "privateKey".into(),
                            callback_args.get(2).cloned().unwrap_or(Value::Undefined),
                        );
                        resolve_promise(rt, promise, Value::Object(keys));
                        Ok(Value::Undefined)
                    },
                );
                let mut call_args = args.to_vec();
                call_args.push(Value::Object(callback));
                if let Err(error) =
                    rt.call_function(Value::Object(original), Value::Undefined, call_args)
                {
                    reject_promise(rt, promise, crypto_sval(&format!("{error:?}")));
                }
                Ok(Value::Object(promise))
            },
        );
        rt.object_set(
            original,
            "@@sym:nodejs.util.promisify.custom".into(),
            Value::Object(custom),
        );
    }

    register_method(rt, crypto, "publicEncrypt", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 0)?;
        let args = converted_args.as_slice();
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let pem = rsa_key_pem(rt, &key)?;
        let msg =
            rsa_option_input_bytes(rt, &key, &args.get(1).cloned().unwrap_or(Value::Undefined));
        let (n, e) = if pem.contains("PRIVATE KEY") {
            parse_rsa_priv(&pem).map(|parts| (parts[0].clone(), parts[1].clone()))
        } else {
            parse_rsa_pub(&pem)
        }
        .ok_or_else(|| {
            RuntimeError::TypeError("publicEncrypt: RSA public key parse failed".into())
        })?;
        if rsa_option_number(rt, &key, "padding") == Some(3.0) {
            return Ok(make_buffer(rt, &rsa_no_padding_public(&n, &e, &msg)?));
        }
        let (hash, hlen, label) = rsa_oaep_parameters(rt, &key)?;
        let mut seed = vec![0u8; hlen];
        let _ = rusty_web_crypto::get_random_values(&mut seed);
        let ct = rusty_web_crypto::rsa_oaep_encrypt(&n, &e, &msg, &label, &seed, hash, hlen)
            .map_err(|e| RuntimeError::TypeError(format!("publicEncrypt: {e}")))?;
        Ok(make_buffer(rt, &ct))
    });
    register_method(rt, crypto, "privateDecrypt", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 0)?;
        let args = converted_args.as_slice();
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let pem = rsa_key_pem(rt, &key)?;
        let ct =
            rsa_option_input_bytes(rt, &key, &args.get(1).cloned().unwrap_or(Value::Undefined));
        let (n, d) = rusty_tls::parse_rsa_private_key_pem(&pem)
            .map_err(|e| RuntimeError::TypeError(format!("privateDecrypt: key parse: {e:?}")))?;
        if rsa_option_number(rt, &key, "padding") == Some(3.0) {
            return Ok(make_buffer(rt, &rsa_no_padding_private(&n, &d, &ct)?));
        }
        let (hash, hlen, label) = rsa_oaep_parameters(rt, &key)?;
        let pt = rusty_web_crypto::rsa_oaep_decrypt(&n, &d, &ct, &label, hash, hlen)
            .map_err(|e| RuntimeError::TypeError(format!("privateDecrypt: {e}")))?;
        Ok(make_buffer(rt, &pt))
    });

    register_method(rt, crypto, "privateEncrypt", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 0)?;
        let args = converted_args.as_slice();
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let pem = rsa_key_pem(rt, &key)?;
        let msg =
            rsa_option_input_bytes(rt, &key, &args.get(1).cloned().unwrap_or(Value::Undefined));
        let (n, d) = rusty_tls::parse_rsa_private_key_pem(&pem)
            .map_err(|e| RuntimeError::TypeError(format!("privateEncrypt: key parse: {e:?}")))?;
        let ct = rusty_web_crypto::rsa_private_encrypt_pkcs1(&n, &d, &msg)
            .map_err(|e| RuntimeError::TypeError(format!("privateEncrypt: {e}")))?;
        Ok(make_buffer(rt, &ct))
    });
    register_method(rt, crypto, "publicDecrypt", |rt, args| {
        let converted_args = crypto_key_args(rt, args, 0)?;
        let args = converted_args.as_slice();
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let pem = rsa_key_pem(rt, &key)?;
        let ct =
            rsa_option_input_bytes(rt, &key, &args.get(1).cloned().unwrap_or(Value::Undefined));
        let (n, e) = if pem.contains("PRIVATE KEY") {
            parse_rsa_priv(&pem).map(|parts| (parts[0].clone(), parts[1].clone()))
        } else {
            parse_rsa_pub(&pem)
        }
        .ok_or_else(|| {
            RuntimeError::TypeError("publicDecrypt: RSA public key parse failed".into())
        })?;
        let pt = rusty_web_crypto::rsa_public_decrypt_pkcs1(&n, &e, &ct)
            .map_err(|e| RuntimeError::TypeError(format!("publicDecrypt: {e}")))?;
        Ok(make_buffer(rt, &pt))
    });

    for (name, ktype) in [
        ("createPrivateKey", "private"),
        ("createPublicKey", "public"),
    ] {
        register_method(rt, crypto, name, move |rt, args| {

            let converted_public;
            let args = match args.first() {
                Some(Value::Object(id))
                    if !matches!(
                        rusty_js_runtime::crypto_key_slot(rt, *id, "material"),
                        Value::Undefined
                    ) =>
                {
                    if ktype == "private" {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            "The \"key\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, or URL. Received an instance of CryptoKey",
                        ));
                    }
                    let slot_type =
                        value_string(Some(&rusty_js_runtime::crypto_key_slot(rt, *id, "type")));
                    if slot_type != "private" {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_CRYPTO_INVALID_KEY_OBJECT_TYPE",
                            &format!("Invalid key object type {slot_type}, expected private."),
                        ));
                    }
                    converted_public = crypto_key_args(rt, args, 0)?;
                    converted_public.as_slice()
                }
                _ => args,
            };
            let (mut pem, from_string) = match args.first() {
                Some(Value::String(s)) => (s.as_str().to_string(), true),
                Some(Value::Object(id)) => {
                    if matches!(
                        key_object_slot(rt, *id, "__cruft_key_object"),
                        Value::Boolean(true)
                    ) {
                        let source_type =
                            value_string(Some(&key_object_slot(rt, *id, "__cruft_key_type")));
                        if ktype == "private" {
                            return Err(coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_TYPE",
                                "The \"key\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, or an object with a \"key\" property.",
                            ));
                        }
                        if source_type != "private" {
                            return Err(coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_CRYPTO_INVALID_KEY_OBJECT_TYPE",
                                &format!(
                                    "Invalid key object type {source_type}, expected private."
                                ),
                            ));
                        }
                        let private_pem = key_as_pem(rt, &Value::Object(*id)).ok_or_else(|| {
                            coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_TYPE",
                                "The \"key\" argument must be a private KeyObject with recognized key material.",
                            )
                        })?;
                        let public_pem = public_pem_from_private(&private_pem).ok_or_else(|| {
                            coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_TYPE",
                                "The \"key\" argument must be a private KeyObject with recognized key material.",
                            )
                        })?;
                        (public_pem, false)
                    } else {
                        let format = value_string(Some(&rt.object_get(*id, "format")));
                        let key = rt.object_get(*id, "key");
                        let encoding_type = value_string(Some(&rt.object_get(*id, "type")));
                        if ktype == "private" && encoding_type == "spki" {
                            return Err(coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_VALUE",
                                "The property 'key.type' is invalid. Received 'spki'",
                            ));
                        }
                        if ktype == "private" && encoding_type == "pkcs1" {
                            let bytes = extract_bytes(rt, &key);

                            if rusty_asn1_der::parse_single(&bytes).is_err() {
                                let (message, library, reason, code) = OSSL_ASN1_NOT_ENOUGH_DATA;
                                return Err(openssl_error(rt, message, library, reason, code));
                            }
                            let private = rusty_asn1_der::parse_single(&bytes)
                                .ok()
                                .and_then(|outer| {
                                    let mut reader = rusty_asn1_der::DerReader::new(outer.content);
                                    reader.read_tag(rusty_asn1_der::TAG_INTEGER).ok()
                                })
                                .is_some_and(|first| first.content == [0]);
                            if !private {
                                return Err(openssl_error(
                                    rt,
                                    "error:1E08010C:DECODER routines::unsupported",
                                    "DECODER routines",
                                    "unsupported",
                                    "ERR_OSSL_UNSUPPORTED",
                                ));
                            }
                        }
                        if matches!(format.as_str(), "raw-public" | "raw-private" | "raw-seed")
                            && matches!(key, Value::String(_))
                        {
                            return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            "The \"key\" argument must be an instance of ArrayBuffer, Buffer, TypedArray, or DataView.",
                        ));
                        }
                        let p = if matches!(
                            format.as_str(),
                            "raw-public" | "raw-private" | "raw-seed"
                        ) {
                            let raw = extract_bytes(rt, &key);
                            if format == "raw-public" && ktype == "private" {
                                return Err(coded_crypto_error(
                                    rt,
                                    "TypeError",
                                    "ERR_INVALID_ARG_VALUE",
                                    "The property 'key.format' is invalid. Received 'raw-public'",
                                ));
                            }
                            let algorithm =
                                value_string(Some(&rt.object_get(*id, "asymmetricKeyType")));
                            if let Some(err) =
                                raw_asymmetric_key_type_error(rt, &algorithm, &format)
                            {
                                return Err(err);
                            }
                            if matches!(algorithm.as_str(), "rsa" | "dsa" | "dh") {
                                return Err(coded_crypto_error(
                                    rt,
                                    "Error",
                                    "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                                    "The selected key encoding is incompatible with the key type",
                                ));
                            }
                            let mlkem = match algorithm.as_str() {
                                "ml-kem-512" => Some(rusty_web_crypto::ML_KEM_512),
                                "ml-kem-768" => Some(rusty_web_crypto::ML_KEM_768),
                                "ml-kem-1024" => Some(rusty_web_crypto::ML_KEM_1024),
                                _ => None,
                            };
                            if (algorithm.starts_with("ml-") || algorithm.starts_with("slh-"))
                                && !pqc_persona()
                            {
                                return Err(coded_crypto_error(
                                    rt,
                                    "TypeError",
                                    "ERR_INVALID_ARG_VALUE",
                                    "Invalid asymmetricKeyType or unsupported key type.",
                                ));
                            }
                            if let Some(params) = slh_params_of_name(&algorithm) {

                                let invalid = |rt: &mut Runtime| {
                                    coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_INVALID_ARG_VALUE",
                                        "Invalid key data",
                                    )
                                };
                                match format.as_str() {
                                        "raw-public" if raw.len() == params.public_key_len() => {
                                            slh_public_pem(&params, &raw)
                                        }
                                        "raw-private" if raw.len() == params.private_key_len() => {
                                            slh_private_pem(&params, &raw)
                                        }
                                        "raw-public" | "raw-private" => return Err(invalid(rt)),
                                        _ => {
                                            return Err(coded_crypto_error(
                                                rt,
                                                "Error",
                                                "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                                                "The selected key encoding is incompatible with the key type",
                                            ))
                                        }
                                    }
                            } else if let Some(params) = mldsa_params_of_name(&algorithm) {

                                let invalid = |rt: &mut Runtime| {
                                    coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_INVALID_ARG_VALUE",
                                        "Invalid raw key length.",
                                    )
                                };
                                match format.as_str() {
                                        "raw-public" if raw.len() == params.public_key_bytes() => {
                                            mldsa_public_pem(params, &raw)
                                        }
                                        "raw-seed" if raw.len() == 32 => mldsa_private_pem(params, &raw),
                                        "raw-public" | "raw-seed" => return Err(invalid(rt)),
                                        _ => {
                                            return Err(coded_crypto_error(
                                                rt,
                                                "Error",
                                                "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                                                "The selected key encoding is incompatible with the key type",
                                            ))
                                        }
                                    }
                            } else if let Some(params) = mlkem {

                                let invalid = |rt: &mut Runtime| {
                                    coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_INVALID_ARG_VALUE",
                                        "Invalid raw key length.",
                                    )
                                };
                                match format.as_str() {
                                        "raw-public" => {
                                            if rusty_web_crypto::mlkem_encapsulation_key_check(params, &raw).is_err() {
                                                return Err(invalid(rt));
                                            }
                                            mlkem_public_pem(params, &raw)
                                        }
                                        "raw-seed" => {
                                            if raw.len() != 64 {
                                                return Err(invalid(rt));
                                            }
                                            mlkem_private_pem(params, &raw)
                                        }
                                        _ => {
                                            return Err(coded_crypto_error(
                                                rt,
                                                "Error",
                                                "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                                                "The selected key encoding is incompatible with the key type",
                                            ))
                                        }
                                    }
                            } else if format == "raw-seed" {

                                if matches!(
                                    algorithm.as_str(),
                                    "ed25519" | "ed448" | "x25519" | "x448"
                                ) {
                                    return Err(coded_crypto_error(
                                            rt,
                                            "Error",
                                            "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
                                            "The selected key encoding is incompatible with the key type",
                                        ));
                                }
                                return Err(coded_crypto_error(
                                    rt,
                                    "TypeError",
                                    "ERR_INVALID_ARG_VALUE",
                                    "Invalid asymmetricKeyType or unsupported key type.",
                                ));
                            } else if matches!(
                                algorithm.as_str(),
                                "ed25519" | "ed448" | "x25519" | "x448"
                            ) {
                                let expected_len = match algorithm.as_str() {
                                    "ed25519" | "x25519" => 32,
                                    "ed448" => 57,
                                    "x448" => 56,
                                    _ => unreachable!(),
                                };
                                if raw.len() != expected_len {
                                    return Err(coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_INVALID_ARG_VALUE",
                                        "Invalid raw key length.",
                                    ));
                                }
                                let public = if format == "raw-private" {
                                    match algorithm.as_str() {
                                        "ed25519" => rusty_web_crypto::ed25519_public_key(&raw),
                                        "ed448" => cached_ed448_public_key(&raw),
                                        "x25519" => rusty_web_crypto::x25519_base(&raw),
                                        "x448" => rusty_web_crypto::x448_base(&raw),
                                        _ => unreachable!(),
                                    }
                                } else {
                                    raw.clone()
                                };
                                let (private_pem, public_pem) = match algorithm.as_str() {
                                    "ed25519" => ed25519_keypair_to_pem(&raw, &public),
                                    "ed448" => ed448_keypair_to_pem(&raw, &public),
                                    "x25519" => x25519_keypair_to_pem(&raw, &public),
                                    "x448" => x448_keypair_to_pem(&raw, &public),
                                    _ => unreachable!(),
                                };
                                if format == "raw-public" {
                                    public_pem
                                } else {
                                    private_pem
                                }
                            } else {
                                let named_curve =
                                    value_string(Some(&rt.object_get(*id, "namedCurve")));
                                if algorithm != "ec" {
                                    return Err(coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_INVALID_ARG_VALUE",
                                        "Invalid asymmetricKeyType or unsupported key type.",
                                    ));
                                }
                                let curve = ecdh_curve(&named_curve).ok_or_else(|| {
                                    coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_INVALID_ARG_VALUE",
                                        "Invalid EC curve name",
                                    )
                                })?;
                                let width = curve.coord_bytes;
                                if format == "raw-public" {

                                    let point =
                                        rusty_web_crypto::ec_decode_sec1_point(&curve, &raw)
                                            .map_err(|_| {
                                                coded_crypto_error(
                                                    rt,
                                                    "TypeError",
                                                    "ERR_INVALID_ARG_VALUE",
                                                    "Invalid raw public EC key.",
                                                )
                                            })?;
                                    debug_assert_eq!(point.len(), 1 + 2 * width);
                                    ec_keypair_to_pem_curve(
                                        &curve,
                                        &[],
                                        &point[1..1 + width],
                                        &point[1 + width..],
                                    )
                                    .1
                                } else {
                                    if raw.len() != width {
                                        return Err(coded_crypto_error(
                                            rt,
                                            "TypeError",
                                            "ERR_INVALID_ARG_VALUE",
                                            "Invalid raw private EC key.",
                                        ));
                                    }
                                    let point = ecdh_pubkey_curve(&curve, &raw);
                                    ec_keypair_to_pem_curve(
                                        &curve,
                                        &raw,
                                        &point[1..1 + width],
                                        &point[1 + width..],
                                    )
                                    .0
                                }
                            }
                        } else if format == "jwk" {
                            let key = match key {
                                Value::Object(key) => key,
                                _ => {
                                    return Err(coded_crypto_error(
                                        rt,
                                        "TypeError",
                                        "ERR_CRYPTO_INVALID_JWK",
                                        "Invalid JWK key material.",
                                    ))
                                }
                            };
                            checked_jwk_to_pem(rt, key, ktype)?
                        } else {
                            key_as_pem(rt, &Value::Object(*id)).unwrap_or_default()
                        };
                        if p.is_empty() {
                            return Err(openssl_error(
                                rt,
                                "error:1E08010C:DECODER routines::unsupported",
                                "DECODER routines",
                                "unsupported",
                                "ERR_OSSL_UNSUPPORTED",
                            ));
                        }
                        (p, false)
                    }
                }
                _ => (String::new(), false),
            };

            if from_string {
                let has_pem = pem.contains("-----BEGIN");
                let ok = has_pem
                    && if ktype == "private" {
                        pem.contains("PRIVATE KEY")
                    } else {
                        pem.contains("PUBLIC KEY")
                            || pem.contains("PRIVATE KEY")
                            || pem.contains("CERTIFICATE")
                    };
                if !ok {
                    return Err(RuntimeError::TypeError(format!(
                        "error:1E08010C:DECODER routines::unsupported ({name}: not valid key material)"
                    )));
                }
            }
            if pem.contains("ENCRYPTED PRIVATE KEY") || pem.contains("Proc-Type: 4,ENCRYPTED") {
                let passphrase = match args.first() {
                    Some(Value::Object(options)) => rt.object_get(*options, "passphrase"),
                    _ => Value::Undefined,
                };
                if matches!(passphrase, Value::Undefined) {
                    return Err(openssl_error(
                        rt,
                        "error:07880109:common libcrypto routines::interrupted or cancelled",
                        "common libcrypto routines",
                        "interrupted or cancelled",
                        "ERR_OSSL_UNSUPPORTED",
                    ));
                }
                if extract_bytes(rt, &passphrase).len() > 1024 {
                    return Err(openssl_error(
                        rt,
                        "error:1C80009F:Provider routines::unable to get passphrase",
                        "Provider routines",
                        "unable to get passphrase",
                        "ERR_OSSL_UNSUPPORTED",
                    ));
                }
                let passphrase_bytes = extract_bytes(rt, &passphrase);
                pem = decrypt_private_key_pem(rt, &pem, &passphrase_bytes)?;
            }

            let der_input = matches!(args.first(), Some(Value::Object(o))
                if value_string(Some(&rt.object_get(*o, "format"))) == "der");
            if der_input {
                if let Some(err) = key_der_malformed(rt, &pem, ktype == "public") {
                    return Err(err);
                }
            } else if let Some((message, library, reason, code)) = key_pem_malformed(&pem) {
                return Err(openssl_error(rt, message, library, reason, code));
            }
            if !key_algorithm_is_supported(&pem) {
                let (message, library, reason, code) = if ktype == "public" {
                    (
                        "error:03000072:digital envelope routines::decode error",
                        "digital envelope routines",
                        "decode error",
                        "ERR_OSSL_EVP_DECODE_ERROR",
                    )
                } else {
                    (
                        "error:1E08010C:DECODER routines::unsupported",
                        "DECODER routines",
                        "unsupported",
                        "ERR_OSSL_UNSUPPORTED",
                    )
                };
                return Err(openssl_error(rt, message, library, reason, code));
            }
            if ktype == "public" && pem.contains("PRIVATE KEY") {
                pem = public_pem_from_private(&pem).ok_or_else(|| {
                    openssl_error(
                        rt,
                        "error:1E08010C:DECODER routines::unsupported",
                        "DECODER routines",
                        "unsupported",
                        "ERR_OSSL_UNSUPPORTED",
                    )
                })?;
            }
            let ko = new_object(rt);
            let proto_global = if ktype == "public" {
                "__cruft_PublicKeyObject_proto"
            } else {
                "__cruft_PrivateKeyObject_proto"
            };
            if let Value::Object(p) = rt.global_get(proto_global) {
                rt.obj_mut(ko).proto = Some(p);
            }

            set_key_object_slot(rt, ko, "__cruft_key_object", Value::Boolean(true));

            set_key_object_slot(rt, ko, "__cruft_key_type", crypto_sval(ktype));
            set_key_object_slot(rt, ko, "__cruft_key_pem", crypto_sval(&pem));
            set_key_object_slot(
                rt,
                ko,
                "__cruft_asymmetric_key_type",
                crypto_sval(key_type_of(&pem)),
            );

            let details = if pem.is_empty() {
                Value::Undefined
            } else {
                key_details_from_pem(rt, &pem)
            };
            set_key_object_slot(rt, ko, "__cruft_asymmetric_key_details", details);
            Ok(Value::Object(ko))
        });
    }
    register_method(rt, crypto, "createSecretKey", |rt, args| {

        if matches!(args.first(), Some(Value::Object(id)) if !matches!(rusty_js_runtime::crypto_key_slot(rt, *id, "material"), Value::Undefined))
        {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"key\" argument must be an instance of ArrayBuffer, Buffer, TypedArray, or DataView. Received an instance of CryptoKey",
            ));
        }
        let bytes = extract_bytes(rt, &args.first().cloned().unwrap_or(Value::Undefined));
        Ok(Value::Object(build_secret_key(rt, &bytes)))
    });

    register_method(rt, crypto, "generateKeySync", |rt, args| {
        require_string_arg(rt, args.first(), "type")?;
        require_object_arg(rt, args.get(1), "options")?;
        let typ = value_string(args.first());
        if typ.eq_ignore_ascii_case("hmac") {
            if let Some(Value::Object(o)) = args.get(1) {
                let length = rt.object_get(*o, "length");
                require_number_property(rt, Some(&length), "options.length")?;
            }
        }
        let length_bits: i64 = match args.get(1) {
            Some(Value::Object(o)) => match rt.object_get(*o, "length") {
                Value::Number(n) if n.is_finite() => n as i64,
                _ => -1,
            },
            _ => -1,
        };
        let nbytes = match typ.to_ascii_lowercase().as_str() {
            "aes" => {
                if !matches!(length_bits, 128 | 192 | 256) {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.length' must be one of: 128, 192, 256. Received {length_bits}"
                        ),
                    ));
                }
                (length_bits / 8) as usize
            }
            "hmac" => {
                if length_bits < 8 || length_bits > 2_147_483_647 {
                    return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!(
                            "The value of \"options.length\" is out of range. It must be >= 8 && <= 2147483647. Received {length_bits}"
                        ),
                    ));
                }
                (length_bits / 8) as usize
            }
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!("The argument 'type' must be a supported key type. Received '{typ}'"),
                ))
            }
        };
        let mut bytes = vec![0u8; nbytes];
        let _ = rusty_web_crypto::get_random_values(&mut bytes);
        Ok(Value::Object(build_secret_key(rt, &bytes)))
    });

    register_method(rt, crypto, "createSign", |rt, args| {
        let algo = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"algorithm\" argument must be of type string.{}",
                        invalid_arg_type_suffix(rt, value)
                    ),
                ))
            }
        };

        if !sign_digest_supported(&algo) {
            return Err(invalid_digest_error_msg(rt, "Invalid digest"));
        }
        let obj = new_object(rt);
        rt.object_set(obj, "__sign_algo".into(), crypto_sval(&algo));
        rt.object_set(obj, "__sign_data".into(), crypto_sval(""));
        register_method(rt, obj, "update", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let mut cur = sign_data_of(rt, this);
            cur.extend_from_slice(&signing_data_bytes(rt, args.first())?);
            rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
            Ok(rt.current_this())
        });

        register_method(rt, obj, "write", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                let mut cur = sign_data_of(rt, this);
                cur.extend_from_slice(&signing_data_bytes(rt, args.first())?);
                rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
            }
            Ok(Value::Boolean(true))
        });
        register_method(rt, obj, "_write", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let mut cur = sign_data_of(rt, this);
            cur.extend_from_slice(&signing_data_bytes(rt, args.first())?);
            rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
            Ok(Value::Undefined)
        });
        register_method(rt, obj, "end", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                if let Some(v) = args.first() {
                    if !rt.is_callable(v) {
                        let mut cur = sign_data_of(rt, this);
                        cur.extend_from_slice(&extract_bytes(rt, v));
                        rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
                    }
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "sign", |rt, args| {
            if !rusty_js_runtime::abstract_ops::to_boolean(
                args.first().unwrap_or(&Value::Undefined),
            ) {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_SIGN_KEY_REQUIRED",
                    "No key provided to sign",
                ));
            }
            let converted_args = crypto_key_args(rt, args, 0)?;
            let args = converted_args.as_slice();
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let algo = match rt.object_get(this, "__sign_algo") {
                Value::String(s) => s.as_str().to_string(),
                _ => "sha256".into(),
            };
            let data = sign_data_of(rt, this);
            let key_arg = args.first().cloned().unwrap_or(Value::Undefined);
            if let Some(err) =
                key_as_pem(rt, &key_arg).and_then(|p| streaming_sign_unsupported(rt, &p))
            {
                return Err(err);
            }
            let pem = rsa_key_pem(rt, &key_arg)?;
            let enc = args.get(1).and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            validate_rsa_sign_options(rt, &key_arg)?;
            let sig = if let Ok((n, d)) = rusty_tls::parse_rsa_private_key_pem(&pem) {
                if key_type_of(&pem) == "rsa-pss" {
                    if let Some(Some((hash, _mgf_hash, minimum_salt_length))) =
                        pss_algorithm_details(&pem)
                    {
                        if let Value::Object(options) = key_arg {
                            if let Value::Number(salt_length) = rt.object_get(options, "saltLength")
                            {
                                if salt_length >= 0.0
                                    && (salt_length as usize) < minimum_salt_length
                                {
                                    return Err(RuntimeError::TypeError(
                                        "pss saltlen too small".into(),
                                    ));
                                }
                            }
                        }
                        if !algo.eq_ignore_ascii_case(hash) {
                            return Err(RuntimeError::TypeError("digest not allowed".into()));
                        }
                    }
                }
                let (digest, hname) = sign_digest(&algo, &data);
                let padding = match &key_arg {
                    Value::Object(id) => rt.object_get(*id, "padding"),
                    _ => Value::Undefined,
                };
                if matches!(padding, Value::Number(n) if n == 4.0) {
                    return Err(openssl_error(
                        rt,
                        "error:1C8000A5:Provider routines::illegal or unsupported padding mode",
                        "Provider routines",
                        "illegal or unsupported padding mode",
                        "ERR_OSSL_ILLEGAL_OR_UNSUPPORTED_PADDING_MODE",
                    ));
                }
                if is_pss(rt, &key_arg) || key_type_of(&pem) == "rsa-pss" {
                    let slen = pss_salt_len(rt, &key_arg, &n, digest.len());
                    pss_sign(&n, &d, &data, slen, &hname)
                        .map_err(|e| RuntimeError::TypeError(format!("sign(PSS): {e}")))?
                } else {
                    rusty_web_crypto::rsa_pkcs1_v15_sign(&n, &d, &digest, &hname)
                        .map_err(|e| RuntimeError::TypeError(format!("sign: {e}")))?
                }
            } else if let Some(((p, q, g), _y, x)) = parse_dsa_private_key(&pem) {
                let (digest, _) = sign_digest(&algo, &data);
                let raw = rusty_web_crypto::dsa_sign(&p, &q, &g, &x, &digest)
                    .map_err(|e| RuntimeError::TypeError(format!("sign(DSA): {e}")))?;
                if wants_ieee_p1363(rt, &key_arg) {
                    raw
                } else {
                    ecdsa_raw_to_der_width(&raw, q.len())
                }
            } else if let Some((curve, d)) = parse_ec_private_key(&pem) {
                let (digest, _) = sign_digest(&algo, &data);
                let raw = rusty_web_crypto::ecdsa_sign_deterministic(&curve, &d, &digest)
                    .map_err(|e| RuntimeError::TypeError(format!("sign(ECDSA): {e}")))?;
                if wants_ieee_p1363(rt, &key_arg) {
                    raw
                } else {
                    ecdsa_raw_to_der_width(&raw, curve.coord_bytes)
                }
            } else {
                return Err(openssl_error(
                    rt,
                    "error:1E08010C:DECODER routines::unsupported",
                    "DECODER routines",
                    "unsupported",
                    "ERR_OSSL_UNSUPPORTED",
                ));
            };
            Ok(ecdh_output(rt, &sig, enc.as_deref()))
        });
        Ok(Value::Object(obj))
    });

    register_method(rt, crypto, "createVerify", |rt, args| {
        let algo = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"algorithm\" argument must be of type string.{}",
                        invalid_arg_type_suffix(rt, value)
                    ),
                ))
            }
        };
        if !sign_digest_supported(&algo) {
            return Err(invalid_digest_error_msg(rt, "Invalid digest"));
        }
        let obj = new_object(rt);
        rt.object_set(obj, "__sign_algo".into(), crypto_sval(&algo));
        rt.object_set(obj, "__sign_data".into(), crypto_sval(""));
        register_method(rt, obj, "update", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let mut cur = sign_data_of(rt, this);
            cur.extend_from_slice(&signing_data_bytes(rt, args.first())?);
            rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
            Ok(rt.current_this())
        });

        register_method(rt, obj, "write", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                let mut cur = sign_data_of(rt, this);
                cur.extend_from_slice(&signing_data_bytes(rt, args.first())?);
                rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
            }
            Ok(Value::Boolean(true))
        });
        register_method(rt, obj, "_write", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let mut cur = sign_data_of(rt, this);
            cur.extend_from_slice(&signing_data_bytes(rt, args.first())?);
            rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
            Ok(Value::Undefined)
        });
        register_method(rt, obj, "end", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                if let Some(v) = args.first() {
                    if !rt.is_callable(v) {
                        let mut cur = sign_data_of(rt, this);
                        cur.extend_from_slice(&extract_bytes(rt, v));
                        rt.object_set(this, "__sign_data".into(), crypto_sval(&hex_encode(&cur)));
                    }
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "verify", |rt, args| {
            let converted_args = crypto_key_args(rt, args, 0)?;
            let args = converted_args.as_slice();
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(false)),
            };
            if let Some(Value::Object(options)) = args.first() {
                for property in ["padding", "saltLength"] {
                    if matches!(rt.object_get(*options, property), Value::Null) {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_VALUE",
                            &format!("The property 'options.{property}' is invalid. Received null"),
                        ));
                    }
                }
            }
            let algo = match rt.object_get(this, "__sign_algo") {
                Value::String(s) => s.as_str().to_string(),
                _ => "sha256".into(),
            };
            let data = sign_data_of(rt, this);
            let pem = key_pem(rt, &args.first().cloned().unwrap_or(Value::Undefined));
            let pem = certificate_public_key_pem(&pem).unwrap_or(pem);
            if let Some(err) = streaming_sign_unsupported(rt, &pem) {
                return Err(err);
            }

            let sig = {
                let v = args.get(1).cloned().unwrap_or(Value::Undefined);
                let enc = args.get(2).and_then(|e| {
                    if let Value::String(s) = e {
                        Some(s.as_str().to_string())
                    } else {
                        None
                    }
                });
                ecdh_input(rt, &v, enc.as_deref())
            };
            let key_arg = args.first().cloned().unwrap_or(Value::Undefined);
            let ok = if let Some((n, e)) = (!is_dsa_key_pem(&pem))
                .then(|| {
                    if pem.contains("PRIVATE KEY") {
                        parse_rsa_priv(&pem).map(|facts| (facts[0].clone(), facts[1].clone()))
                    } else {
                        parse_rsa_pub(&pem).or_else(|| {
                            parse_rsa_priv(&pem).map(|facts| (facts[0].clone(), facts[1].clone()))
                        })
                    }
                })
                .flatten()
            {
                let (digest, hname) = sign_digest(&algo, &data);
                if is_pss(rt, &key_arg) || key_type_of(&pem) == "rsa-pss" {
                    if pss_salt_is_auto(rt, &key_arg) {
                        pss_verify_auto(&n, &e, &data, &sig, &hname)
                    } else {
                        let slen = pss_salt_len(rt, &key_arg, &n, digest.len());
                        pss_verify(&n, &e, &data, &sig, slen, &hname)
                    }
                } else {
                    rusty_web_crypto::rsa_pkcs1_v15_verify(&n, &e, &digest, &sig, &hname).is_ok()
                }
            } else if let Some(((p, q, g), y)) = parse_dsa_public_key(&pem).or_else(|| {
                let ((p, q, g), y, _x) = parse_dsa_private_key(&pem)?;
                Some(((p, q, g), y))
            }) {
                let raw = if wants_ieee_p1363(rt, &key_arg) {
                    Some(sig)
                } else {
                    ecdsa_der_to_raw_width(&sig, q.len())
                };
                match raw {
                    Some(raw) => {
                        let (digest, _) = sign_digest(&algo, &data);
                        rusty_web_crypto::dsa_verify(&p, &q, &g, &y, &digest, &raw).is_ok()
                    }
                    None => false,
                }
            } else if let Some((curve, x, y)) = parse_ec_public_key(&pem).or_else(|| {
                let (curve, scalar) = parse_ec_private_key(&pem)?;
                let point = ecdh_pubkey_curve(&curve, &scalar);
                let width = curve.coord_bytes;
                (point.len() == 1 + 2 * width && point[0] == 0x04).then(|| {
                    (
                        curve,
                        point[1..1 + width].to_vec(),
                        point[1 + width..].to_vec(),
                    )
                })
            }) {
                let raw = if wants_ieee_p1363(rt, &key_arg) {
                    Some(sig)
                } else {
                    ecdsa_der_to_raw_width(&sig, curve.coord_bytes)
                };
                match raw {
                    Some(raw) => {
                        let (digest, _) = sign_digest(&algo, &data);
                        rusty_web_crypto::ecdsa_verify(&curve, &x, &y, &digest, &raw).is_ok()
                    }
                    None => false,
                }
            } else {
                return Err(RuntimeError::TypeError(
                    "verify: public key parse failed (RSA + EC P-256 supported)".into(),
                ));
            };
            Ok(Value::Boolean(ok))
        });
        Ok(Value::Object(obj))
    });

    register_method(rt, crypto, "getDiffieHellman", move |rt, args| {
        let name = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "getDiffieHellman: group name required".into(),
                ))
            }
        };
        match dh_named_group(&name) {
            Some((p, g)) => {
                let group = dh_make(rt, hex_decode(p), hex_decode(g));
                if let Value::Object(ctor) = rt.object_get(crypto, "DiffieHellmanGroup") {
                    if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                        rt.obj_mut(group).proto = Some(proto);
                    }
                }
                for key in ["setPrivateKey", "setPublicKey"] {
                    let key = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key)));
                    let _ = rt.delete_own_via(&Value::Object(group), &key);
                }
                Ok(Value::Object(group))
            }
            None => Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_UNKNOWN_DH_GROUP",
                "Unknown DH group",
            )),
        }
    });
    register_method(rt, crypto, "createDiffieHellmanGroup", move |rt, args| {
        let name = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "createDiffieHellmanGroup: name required".into(),
                ))
            }
        };
        match dh_named_group(&name) {
            Some((p, g)) => {
                let group = dh_make(rt, hex_decode(p), hex_decode(g));
                if let Value::Object(ctor) = rt.object_get(crypto, "DiffieHellmanGroup") {
                    if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                        rt.obj_mut(group).proto = Some(proto);
                    }
                }
                for key in ["setPrivateKey", "setPublicKey"] {
                    let key = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key)));
                    let _ = rt.delete_own_via(&Value::Object(group), &key);
                }
                Ok(Value::Object(group))
            }
            None => Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_UNKNOWN_DH_GROUP",
                "Unknown DH group",
            )),
        }
    });
    register_method(rt, crypto, "createDiffieHellman", |rt, args| {

        let prime = match args.first() {
            Some(Value::Number(n)) => {
                if !n.is_finite() || n.fract() != 0.0 {
                    return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!("The value of \"sizeOrKey\" is out of range. It must be an integer. Received {}", out_of_range_display(n)),
                    ));
                }
                if *n < 2.0 {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_OSSL_DH_MODULUS_TOO_SMALL",
                        "error:0280007E:Diffie-Hellman routines::modulus too small",
                    ));
                }
                if *n < 512.0 {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "Invalid DH parameters",
                    ));
                }

                match rusty_web_crypto::generate_safe_prime(*n as usize) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        return Err(RuntimeError::TypeError(format!(
                            "createDiffieHellman(primeLength): {e}"
                        )))
                    }
                }
            }
            Some(v @ Value::String(_)) => {
                let enc = args.get(1).and_then(|e| {
                    if let Value::String(s) = e {
                        Some(s.as_str().to_string())
                    } else {
                        None
                    }
                });
                ecdh_input(rt, &v.clone(), enc.as_deref())
            }
            Some(v @ Value::Object(id))
                if rt.typed_array_view_bytes(*id).is_some()
                    || rt.array_buffers.contains_key(id) =>
            {
                ecdh_input(rt, &v.clone(), None)
            }
            Some(_) => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"sizeOrKey\" argument must be of type number, string, ArrayBuffer, Buffer, TypedArray, or DataView",
                ));
            }
            None => {
                return Err(RuntimeError::TypeError(
                    "createDiffieHellman: prime required".into(),
                ))
            }
        };
        let is_binary = |rt: &mut Runtime, value: &Value| matches!(value, Value::Object(id) if rt.typed_array_view_bytes(*id).is_some() || rt.array_buffers.contains_key(id));
        if let Some(value) = args.get(1) {
            if !matches!(value, Value::String(_) | Value::Number(_)) && !is_binary(rt, value) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"generator\" argument must be of type number, string, ArrayBuffer, Buffer, TypedArray, or DataView",
                ));
            }
        }
        if let Some(value) = args.get(2) {
            if !matches!(value, Value::String(_) | Value::Number(_)) && !is_binary(rt, value) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"generator\" argument must be of type number, ArrayBuffer, Buffer, TypedArray, or DataView",
                ));
            }
        }
        let prime_is_string = matches!(args.first(), Some(Value::String(_)));
        let is_encoding_label = |value: Option<&Value>| {
            matches!(value,
                Some(Value::String(value)) if matches!(
                    value.as_str(),
                    "buffer" | "hex" | "base64" | "base64url" | "latin1" | "binary" | "utf8" | "utf-8"
                )
            )
        };

        let prime_encoding_present = prime_is_string || is_encoding_label(args.get(1));
        let generator_index = if prime_encoding_present {
            match args.get(1) {
                Some(Value::String(_)) if prime_is_string || is_encoding_label(args.get(1)) => 2,
                _ => 1,
            }
        } else {
            1
        };
        let generator_encoding_index = if prime_encoding_present {
            generator_index + 1
        } else {
            2
        };
        let gen = match args.get(generator_index) {
            Some(Value::Number(n)) => {
                if !n.is_finite() || n.fract() != 0.0 {
                    return Err(coded_crypto_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!("The value of \"generator\" is out of range. It must be an integer. Received {}", out_of_range_display(n)),
                    ));
                }

                if *n == 0.0 {
                    vec![2u8]
                } else if *n < 2.0 {
                    return Err(coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_OSSL_DH_BAD_GENERATOR",
                        "error:1C8000A0:Provider routines::bad generator",
                    ));
                } else {
                    vec![*n as u8]
                }
            }
            Some(Value::String(_)) => {
                let encoding = args
                    .get(generator_encoding_index)
                    .and_then(|value| match value {
                        Value::String(value) => Some(value.as_str().to_string()),
                        _ => None,
                    });
                let Value::String(generator) = &args[generator_index] else {
                    unreachable!("string generator arm")
                };

                match encoding.as_deref() {
                    Some(encoding) => {
                        ecdh_input(rt, &Value::String(generator.clone()), Some(encoding))
                    }
                    None => generator.as_str().as_bytes().to_vec(),
                }
            }
            Some(v) => extract_bytes(rt, &v.clone()),
            _ => vec![2u8],
        };
        let modulus = rusty_web_crypto::BigUInt::from_be_bytes(&prime);
        let generator = rusty_web_crypto::BigUInt::from_be_bytes(&gen);
        if generator.cmp(&rusty_web_crypto::BigUInt::one()) != std::cmp::Ordering::Greater
            || (modulus.bit_len() >= 512 && generator.cmp(&modulus) != std::cmp::Ordering::Less)
        {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_OSSL_DH_BAD_GENERATOR",
                "error:1C8000A0:Provider routines::bad generator",
            ));
        }
        Ok(Value::Object(dh_make(rt, prime, gen)))
    });

    {

        fn first_certificate_pem_to_der(pem: &str) -> Vec<u8> {
            const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
            const END: &str = "-----END CERTIFICATE-----";
            match pem.find(BEGIN) {
                Some(start) => {
                    let rest = &pem[start..];
                    let end = rest.find(END).map(|i| i + END.len()).unwrap_or(rest.len());
                    pem_to_der(&rest[..end])
                }
                None => pem_to_der(pem),
            }
        }
        let ctor = make_callable(rt, "X509Certificate", |rt, args| {
            let der = match args.first() {
                Some(Value::String(s)) if s.as_str().contains("BEGIN CERTIFICATE") => {
                    first_certificate_pem_to_der(s.as_str())
                }
                Some(Value::String(s)) => s.as_bytes().to_vec(),
                Some(v) => {
                    let bytes = extract_bytes(rt, v);
                    let text = String::from_utf8_lossy(&bytes);
                    if text.contains("BEGIN CERTIFICATE") {
                        first_certificate_pem_to_der(&text)
                    } else {
                        bytes
                    }
                }
                None => {
                    return Err(RuntimeError::TypeError(
                        "X509Certificate: input required".into(),
                    ))
                }
            };
            let cert = make_x509(rt, &der)?;

            if let (Value::Object(obj), Value::Object(crypto)) =
                (&cert, rt.global_get("__cruft_node_crypto"))
            {
                if let Value::Object(class) = rt.object_get(crypto, "X509Certificate") {
                    if let Value::Object(proto) = rt.object_get(class, "prototype") {
                        let _ = rt.ordinary_set_prototype_of(*obj, Some(proto));
                    }
                }
            }
            Ok(cert)
        });
        let pr = new_object(rt);
        rt.object_set(pr, "constructor".into(), Value::Object(ctor));
        rt.object_set(ctor, "prototype".into(), Value::Object(pr));
        set_constant(rt, crypto, "X509Certificate", Value::Object(ctor));
    }

    register_method(rt, crypto, "createECDH", |rt, args| {
        let curve = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"curve\" argument must be of type string.{}",
                        invalid_arg_type_suffix(rt, value)
                    ),
                ));
            }
        };
        if ecdh_curve(&curve).is_none() {
            return Err(RuntimeError::TypeError(format!(
                "createECDH: curve '{curve}' not supported (P-256/384/521)"
            )));
        }
        let obj = new_object(rt);
        rt.object_set(obj, "__ecdh_curve".into(), crypto_sval(&curve));
        register_method(rt, obj, "generateKeys", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let cn = match rt.object_get(this, "__ecdh_curve") {
                Value::String(s) => s.as_str().to_string(),
                _ => "prime256v1".to_string(),
            };
            let c = ecdh_curve(&cn).unwrap_or_else(rusty_web_crypto::curve_p256);
            let d = ecdh_gen_d(&c);
            rt.object_set(this, "__ecdh_d".into(), crypto_sval(&hex_encode(&d)));
            let pubk = ecdh_pubkey_curve(&c, &d);
            rt.object_set(this, "__ecdh_pub".into(), crypto_sval(&hex_encode(&pubk)));
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            let pubk = ecdh_public_key_format(rt, &pubk, args.get(1))?;
            Ok(ecdh_output(rt, &pubk, enc.as_deref()))
        });
        register_method(rt, obj, "getPublicKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let cn = match rt.object_get(this, "__ecdh_curve") {
                Value::String(s) => s.as_str().to_string(),
                _ => "prime256v1".to_string(),
            };
            let c = ecdh_curve(&cn).unwrap_or_else(rusty_web_crypto::curve_p256);
            let pubk = ecdh_public_of(rt, this, &c)?;
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            let pubk = ecdh_public_key_format(rt, &pubk, args.get(1))?;
            Ok(ecdh_output(rt, &pubk, enc.as_deref()))
        });
        register_method(rt, obj, "getPrivateKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let d = ecdh_d_of(rt, this);
            if d.is_empty() {
                return Err(ecdh_lifecycle_error(rt, "Failed to get ECDH private key"));
            }
            let enc = args.first().and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            Ok(ecdh_output(rt, &d, enc.as_deref()))
        });
        register_method(rt, obj, "setPrivateKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let enc = args.get(1).and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            let d = ecdh_input(
                rt,
                &args.first().cloned().unwrap_or(Value::Undefined),
                enc.as_deref(),
            );
            let c = match rt.object_get(this, "__ecdh_curve") {
                Value::String(s) => {
                    ecdh_curve(s.as_str()).unwrap_or_else(rusty_web_crypto::curve_p256)
                }
                _ => rusty_web_crypto::curve_p256(),
            };
            let scalar = rusty_web_crypto::BigUInt::from_be_bytes(&d);
            if scalar.is_zero() || scalar.cmp(&c.n) != std::cmp::Ordering::Less {
                return Err(ecdh_lifecycle_error(
                    rt,
                    "Private key is not valid for specified curve",
                ));
            }
            rt.object_set(this, "__ecdh_d".into(), crypto_sval(&hex_encode(&d)));
            let pubk = ecdh_pubkey_curve(&c, &d);
            rt.object_set(this, "__ecdh_pub".into(), crypto_sval(&hex_encode(&pubk)));
            Ok(rt.current_this())
        });
        register_method(rt, obj, "computeSecret", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let other = args.first().cloned().unwrap_or(Value::Undefined);
            let other_is_str = matches!(other, Value::String(_));
            let in_enc = if other_is_str {
                args.get(1).and_then(|v| {
                    if let Value::String(s) = v {
                        Some(s.as_str().to_string())
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            let out_enc = args.get(2).and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            });
            let encoded_point = ecdh_input(rt, &other, in_enc.as_deref());
            let cn = match rt.object_get(this, "__ecdh_curve") {
                Value::String(s) => s.as_str().to_string(),
                _ => "prime256v1".to_string(),
            };
            let c = ecdh_curve(&cn).unwrap_or_else(rusty_web_crypto::curve_p256);
            let cb = c.coord_bytes;
            let pub_bytes =
                rusty_web_crypto::ec_decode_sec1_point(&c, &encoded_point).map_err(|_| {
                    coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_ECDH_INVALID_PUBLIC_KEY",
                        "Public key is not valid for specified curve",
                    )
                })?;
            let d = ecdh_d_of(rt, this);
            if let Value::String(stored_public) = rt.object_get(this, "__ecdh_pub") {
                let derived_public = ecdh_pubkey_curve(&c, &d);
                if hex_decode(stored_public.as_str()) != derived_public {
                    return Err(ecdh_lifecycle_error(rt, "Invalid key pair"));
                }
            }
            match rusty_web_crypto::ecdh(
                &c,
                &d,
                &pub_bytes[1..1 + cb],
                &pub_bytes[1 + cb..1 + 2 * cb],
            ) {
                Ok(secret) => Ok(ecdh_output(rt, &secret, out_enc.as_deref())),
                Err(e) => Err(RuntimeError::TypeError(format!("computeSecret: {e}"))),
            }
        });
        register_method(rt, obj, "setPublicKey", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            if let Some(crypto) = node_crypto_namespace(rt) {
                let emitted = matches!(
                    rt.object_get(crypto, "__cruft_dep0031_ecdh_set_public_key_emitted"),
                    Value::Boolean(true)
                );
                if !emitted {

                    rt.object_set(
                        crypto,
                        "__cruft_dep0031_ecdh_set_public_key_emitted".into(),
                        Value::Boolean(true),
                    );
                    if let Value::Object(process) = crate::process::canonical_process(rt) {
                        let emit_warning = rt.object_get(process, "emitWarning");
                        if rt.is_callable(&emit_warning) {
                            let options = new_object(rt);
                            rt.object_set(
                                options,
                                "type".into(),
                                crypto_sval("DeprecationWarning"),
                            );
                            rt.object_set(options, "code".into(), crypto_sval("DEP0031"));
                            let _ = rt.call_function(
                                emit_warning,
                                Value::Object(process),
                                vec![
                                    crypto_sval("ecdh.setPublicKey() is deprecated."),
                                    Value::Object(options),
                                ],
                            );
                        }
                    }
                }
            }
            let encoding = args.get(1).and_then(|value| match value {
                Value::String(value) => Some(value.as_str().to_string()),
                _ => None,
            });
            let input = ecdh_input(
                rt,
                &args.first().cloned().unwrap_or(Value::Undefined),
                encoding.as_deref(),
            );
            let curve = match rt.object_get(this, "__ecdh_curve") {
                Value::String(s) => {
                    ecdh_curve(s.as_str()).unwrap_or_else(rusty_web_crypto::curve_p256)
                }
                _ => rusty_web_crypto::curve_p256(),
            };
            let point = rusty_web_crypto::ec_decode_sec1_point(&curve, &input).map_err(|_| {
                RuntimeError::TypeError("Failed to convert Buffer to EC_POINT".into())
            })?;
            rt.object_set(this, "__ecdh_pub".into(), crypto_sval(&hex_encode(&point)));
            Ok(rt.current_this())
        });
        Ok(Value::Object(obj))
    });

    for cls in [
        "Hash",
        "Hmac",
        "DiffieHellman",
        "DiffieHellmanGroup",
        "ECDH",
    ] {
        let c = make_callable(rt, cls, |rt, _a| Ok(rt.current_this()));
        let proto = new_object(rt);
        rt.object_set(proto, "constructor".into(), Value::Object(c));
        rt.object_set(c, "prototype".into(), Value::Object(proto));
        set_constant(rt, crypto, cls, Value::Object(c));
    }
    let key_object_ctor = make_callable(rt, "KeyObject", |rt, args| {
        let type_ = match args.first() {
            Some(Value::String(value))
                if matches!(value.as_str(), "secret" | "public" | "private") =>
            {
                value.as_str().to_string()
            }
            Some(Value::String(value)) => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!(
                        "The argument 'type' is invalid. Received '{}'",
                        value.as_str()
                    ),
                ))
            }
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    "The argument 'type' is invalid.",
                ))
            }
        };
        if !matches!(args.get(1), Some(Value::Object(_))) {
            return Err(node_invalid_arg_type(
                rt,
                "handle",
                "of type object",
                args.get(1),
            ));
        }
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        set_key_object_slot(rt, this, "__cruft_key_object", Value::Boolean(true));
        set_key_object_slot(
            rt,
            this,
            "__cruft_key_type",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(type_))),
        );
        Ok(Value::Object(this))
    });
    let key_object_proto = new_object(rt);
    rt.object_set(
        key_object_proto,
        "constructor".into(),
        Value::Object(key_object_ctor),
    );
    rt.object_set(
        key_object_ctor,
        "prototype".into(),
        Value::Object(key_object_proto),
    );
    set_constant(rt, crypto, "KeyObject", Value::Object(key_object_ctor));
    for (cls, factory_name) in [
        ("Cipheriv", "createCipheriv"),
        ("Decipheriv", "createDecipheriv"),
    ] {
        let proto = new_object(rt);
        if let Value::Object(factory) = rt.object_get(crypto, factory_name) {
            let ctor =
                make_callable_rooted(rt, cls, vec![crypto, proto, factory], move |rt, args| {
                    let instance = rt.call_function(
                        Value::Object(factory),
                        Value::Object(crypto),
                        args.to_vec(),
                    )?;
                    if let Value::Object(instance) = instance {
                        rt.obj_mut(instance).proto = Some(proto);
                    }
                    Ok(instance)
                });
            rt.object_set(proto, "constructor".into(), Value::Object(ctor));
            rt.object_set(ctor, "prototype".into(), Value::Object(proto));
            set_constant(rt, crypto, cls, Value::Object(ctor));
        }
    }

    let certificate_proto = new_object(rt);
    let certificate_ctor = make_callable_rooted(
        rt,
        "Certificate",
        vec![crypto, certificate_proto],
        move |rt, _args| {
            let instance = new_object(rt);
            rt.obj_mut(instance).proto = Some(certificate_proto);
            Ok(Value::Object(instance))
        },
    );
    rt.object_set(
        certificate_proto,
        "constructor".into(),
        Value::Object(certificate_ctor),
    );
    rt.object_set(
        certificate_ctor,
        "prototype".into(),
        Value::Object(certificate_proto),
    );
    for target in [certificate_ctor, certificate_proto] {
        register_method(rt, target, "verifySpkac", |rt, args| {
            certificate_spkac_method(rt, args, "verify")
        });
        register_method(rt, target, "exportPublicKey", |rt, args| {
            certificate_spkac_method(rt, args, "public")
        });
        register_method(rt, target, "exportChallenge", |rt, args| {
            certificate_spkac_method(rt, args, "challenge")
        });
    }
    set_constant(rt, crypto, "Certificate", Value::Object(certificate_ctor));

    let hash_proto = new_object(rt);
    if let Value::Object(create_hash) = rt.object_get(crypto, "createHash") {
        let hash_ctor = make_callable_rooted(
            rt,
            "Hash",
            vec![crypto, hash_proto, create_hash],
            move |rt, args| {
                let instance = rt.call_function(
                    Value::Object(create_hash),
                    Value::Object(crypto),
                    args.to_vec(),
                )?;
                if let Value::Object(instance) = instance {
                    rt.obj_mut(instance).proto = Some(hash_proto);
                    Ok(Value::Object(instance))
                } else {
                    Ok(instance)
                }
            },
        );
        rt.object_set(hash_proto, "constructor".into(), Value::Object(hash_ctor));
        rt.object_set(hash_ctor, "prototype".into(), Value::Object(hash_proto));
        set_constant(rt, crypto, "Hash", Value::Object(hash_ctor));
    }

    let hmac_proto = new_object(rt);
    if let Value::Object(create_hmac) = rt.object_get(crypto, "createHmac") {
        let hmac_ctor = make_callable_rooted(
            rt,
            "Hmac",
            vec![crypto, hmac_proto, create_hmac],
            move |rt, args| {
                let emitted = matches!(
                    rt.object_get(crypto, "__cruft_dep0181_hmac_constructor_emitted"),
                    Value::Boolean(true)
                );
                if !emitted {

                    rt.object_set(
                        crypto,
                        "__cruft_dep0181_hmac_constructor_emitted".into(),
                        Value::Boolean(true),
                    );
                    if let Value::Object(process) = crate::process::canonical_process(rt) {
                        let emit_warning = rt.object_get(process, "emitWarning");
                        if rt.is_callable(&emit_warning) {
                            let options = new_object(rt);
                            rt.object_set(
                                options,
                                "type".into(),
                                crypto_sval("DeprecationWarning"),
                            );
                            rt.object_set(options, "code".into(), crypto_sval("DEP0181"));
                            let _ = rt.call_function(
                                emit_warning,
                                Value::Object(process),
                                vec![
                                    crypto_sval("crypto.Hmac constructor is deprecated."),
                                    Value::Object(options),
                                ],
                            );
                        }
                    }
                }
                let instance = rt.call_function(
                    Value::Object(create_hmac),
                    Value::Object(crypto),
                    args.to_vec(),
                )?;
                if let Value::Object(instance) = instance {
                    rt.obj_mut(instance).proto = Some(hmac_proto);
                    Ok(Value::Object(instance))
                } else {
                    Ok(instance)
                }
            },
        );
        rt.object_set(hmac_proto, "constructor".into(), Value::Object(hmac_ctor));
        rt.object_set(hmac_ctor, "prototype".into(), Value::Object(hmac_proto));
        set_constant(rt, crypto, "Hmac", Value::Object(hmac_ctor));
    }

    for (cls, factory, proto_global) in [
        ("Sign", "createSign", "__cruft_Sign_proto"),
        ("Verify", "createVerify", "__cruft_Verify_proto"),
    ] {
        let proto = new_object(rt);
        let factory_fn = match rt.object_get(crypto, factory) {
            Value::Object(id) => id,
            _ => continue,
        };
        let ctor =
            make_callable_rooted(rt, cls, vec![crypto, proto, factory_fn], move |rt, args| {
                let instance = rt.call_function(
                    Value::Object(factory_fn),
                    Value::Object(crypto),
                    args.to_vec(),
                )?;
                if let Value::Object(id) = instance {
                    rt.obj_mut(id).proto = Some(proto);
                    Ok(Value::Object(id))
                } else {
                    Ok(instance)
                }
            });
        rt.object_set(proto, "constructor".into(), Value::Object(ctor));
        rt.object_set(ctor, "prototype".into(), Value::Object(proto));
        rt.define_global_property(proto_global, Value::Object(proto));
        set_constant(rt, crypto, cls, Value::Object(ctor));
    }

    for (class, factory_name) in [
        ("Hash", "createHash"),
        ("Hmac", "createHmac"),
        ("Cipheriv", "createCipheriv"),
        ("Decipheriv", "createDecipheriv"),
        ("Sign", "createSign"),
        ("Verify", "createVerify"),
        ("DiffieHellman", "createDiffieHellman"),
        ("DiffieHellmanGroup", "createDiffieHellmanGroup"),
        ("ECDH", "createECDH"),
    ] {
        let (Value::Object(class_ctor), Value::Object(factory)) = (
            rt.object_get(crypto, class),
            rt.object_get(crypto, factory_name),
        ) else {
            continue;
        };
        let Value::Object(proto) = rt.object_get(class_ctor, "prototype") else {
            continue;
        };
        let wrapper = make_callable_rooted(
            rt,
            factory_name,
            vec![crypto, factory, proto],
            move |rt, args| {
                let instance =
                    rt.call_function(Value::Object(factory), Value::Object(crypto), args.to_vec())?;
                if let Value::Object(instance) = instance {
                    rt.obj_mut(instance).proto = Some(proto);
                    Ok(Value::Object(instance))
                } else {
                    Ok(instance)
                }
            },
        );
        rt.object_set(crypto, factory_name.into(), Value::Object(wrapper));
    }
    for (class, factory_name) in [
        ("DiffieHellman", "createDiffieHellman"),
        ("DiffieHellmanGroup", "createDiffieHellmanGroup"),
        ("ECDH", "createECDH"),
    ] {
        let (Value::Object(old_ctor), Value::Object(factory)) = (
            rt.object_get(crypto, class),
            rt.object_get(crypto, factory_name),
        ) else {
            continue;
        };
        let Value::Object(proto) = rt.object_get(old_ctor, "prototype") else {
            continue;
        };
        let ctor =
            make_callable_rooted(rt, class, vec![crypto, factory, proto], move |rt, args| {
                rt.call_function(Value::Object(factory), Value::Object(crypto), args.to_vec())
            });
        rt.object_set(proto, "constructor".into(), Value::Object(ctor));
        rt.object_set(ctor, "prototype".into(), Value::Object(proto));
        if class == "ECDH" {
            register_method(rt, ctor, "convertKey", |rt, args| {
                let key = args.first().ok_or_else(|| coded_crypto_error(
                    rt, "TypeError", "ERR_INVALID_ARG_TYPE",
                    "The \"key\" argument must be of type string or an instance of Buffer, TypedArray, or DataView",
                ))?;
                let curve_name = match args.get(1) {
                    Some(Value::String(name)) => name.as_str(),
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            "The \"curve\" argument must be of type string",
                        ))
                    }
                };
                let curve = ecdh_curve(curve_name)
                    .ok_or_else(|| RuntimeError::TypeError("Invalid EC curve name".into()))?;
                let input_encoding = args.get(2).and_then(|value| match value {
                    Value::String(value) => Some(value.as_str().to_string()),
                    _ => None,
                });
                let output_encoding = args.get(3).and_then(|value| match value {
                    Value::String(value) => Some(value.as_str().to_string()),
                    _ => None,
                });
                let point = ecdh_input(rt, key, input_encoding.as_deref());
                let uncompressed =
                    rusty_web_crypto::ec_decode_sec1_point(&curve, &point).map_err(|_| {
                        RuntimeError::TypeError("Failed to convert Buffer to EC_POINT".into())
                    })?;
                let output = ecdh_public_key_format(rt, &uncompressed, args.get(4))?;
                Ok(ecdh_output(rt, &output, output_encoding.as_deref()))
            });
        }
        set_constant(rt, crypto, class, Value::Object(ctor));
    }

    {
        let key_object_proto = match rt.object_get(crypto, "KeyObject") {
            Value::Object(ko) => match rt.object_get(ko, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        if let Some(key_object_proto) = key_object_proto {
            let key_type_getter = make_callable(rt, "get type", |rt, _args| {
                let this = match rt.current_this() {
                    Value::Object(id)
                        if matches!(
                            key_object_slot(rt, id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        id
                    }
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_THIS",
                            "Value of \"this\" must be of type KeyObject",
                        ))
                    }
                };
                Ok(key_object_slot(rt, this, "__cruft_key_type"))
            });
            rt.obj_mut(key_object_proto).dict_mut().insert(
                PropertyKey::String("type".into()),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: false,
                    configurable: true,
                    getter: Some(Value::Object(key_type_getter)),
                    setter: None,
                },
            );
            register_method(rt, key_object_proto, "equals", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(id)
                        if matches!(
                            key_object_slot(rt, id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        id
                    }
                    _ => return Ok(Value::Boolean(false)),
                };
                let other = match args.first() {
                    Some(Value::Object(id))
                        if matches!(
                            key_object_slot(rt, *id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        *id
                    }
                    value => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"otherKeyObject\" argument must be an instance of KeyObject.{}",
                                random_argument_suffix(rt, value.unwrap_or(&Value::Undefined)),
                            ),
                        ));
                    }
                };
                if key_object_slot(rt, this, "__cruft_key_type")
                    != key_object_slot(rt, other, "__cruft_key_type")
                {
                    return Ok(Value::Boolean(false));
                }
                let material = key_object_slot(rt, this, "__cruft_key_pem");
                let other_material = key_object_slot(rt, other, "__cruft_key_pem");
                if let Some(equal) = pq_material_equal(&material, &other_material) {
                    return Ok(Value::Boolean(equal));
                }
                if !matches!(material, Value::Undefined)
                    || !matches!(other_material, Value::Undefined)
                {
                    return Ok(Value::Boolean(material == other_material));
                }
                Ok(Value::Boolean(
                    key_object_slot(rt, this, "__cruft_key_bytes")
                        == key_object_slot(rt, other, "__cruft_key_bytes"),
                ))
            });

            if let Value::Object(symbol) = rt.global_get("Symbol") {
                if let Value::Symbol(tag) = rt.object_get(symbol, "toStringTag") {
                    rt.obj_mut(key_object_proto).dict_mut().insert(
                        PropertyKey::Symbol(tag),
                        PropertyDescriptor {
                            value: crypto_sval("KeyObject"),
                            writable: false,
                            enumerable: false,
                            configurable: true,
                            getter: None,
                            setter: None,
                        },
                    );
                }
            }

            register_method(rt, key_object_proto, "toCryptoKey", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(id)
                        if matches!(
                            key_object_slot(rt, id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        id
                    }
                    _ => return Err(RuntimeError::TypeError("Illegal invocation".into())),
                };
                let key_type = match key_object_slot(rt, this, "__cruft_key_type") {
                    Value::String(value) => value.as_str().to_string(),
                    _ => return Err(RuntimeError::TypeError("Invalid KeyObject".into())),
                };
                let algorithm_input = args.first().cloned().unwrap_or(Value::Undefined);
                let (name, input_algorithm) = match &algorithm_input {
                    Value::String(value) => (value.as_str().to_string(), None),
                    Value::Object(value) => match rt.object_get(*value, "name") {
                        Value::String(name) => (name.as_str().to_string(), Some(*value)),
                        _ => {
                            return Err(RuntimeError::TypeError(
                                "Algorithm name is required".into(),
                            ))
                        }
                    },
                    _ => return Err(RuntimeError::TypeError("Algorithm name is required".into())),
                };
                let extractable = matches!(args.get(1), Some(Value::Boolean(true)));
                let usages = match args.get(2) {
                    Some(Value::Object(usages)) => {
                        let mut values = Vec::new();
                        for index in 0..rt.array_length(*usages) {
                            if let Value::String(value) = rt.object_get(*usages, &index.to_string())
                            {
                                values.push(value.as_str().to_string());
                            }
                        }
                        values
                    }
                    _ => Vec::new(),
                };
                let symmetric = matches!(
                    name.as_str(),
                    "AES-CTR"
                        | "AES-CBC"
                        | "AES-GCM"
                        | "AES-KW"
                        | "ChaCha20-Poly1305"
                        | "HMAC"
                        | "PBKDF2"
                        | "KMAC128"
                        | "KMAC256"
                );
                if symmetric && key_type != "secret" {
                    return Err(webcrypto_dom_exception(rt, "DataError", "Invalid key type"));
                }
                let asymmetric_type = match key_object_slot(rt, this, "__cruft_asymmetric_key_type")
                {
                    Value::String(value) => Some(value.as_str().to_string()),
                    _ => None,
                };

                let upper = name.to_ascii_uppercase();
                if upper.starts_with("ML-DSA-") || upper.starts_with("ML-KEM-") {
                    if asymmetric_type.as_deref() != Some(upper.to_ascii_lowercase().as_str()) {
                        return Err(webcrypto_dom_exception(rt, "DataError", "Invalid key type"));
                    }
                    let Value::String(pem) = key_object_slot(rt, this, "__cruft_key_pem") else {
                        return Err(webcrypto_dom_exception(rt, "DataError", "Invalid key type"));
                    };
                    let der = pem_to_der(pem.as_str());
                    let der = make_buffer(rt, &der);
                    let hook = rt.global_get("__cruft_import_pqc_crypto_key");
                    if !rt.is_callable(&hook) {
                        return Err(webcrypto_dom_exception(
                            rt,
                            "NotSupportedError",
                            "Unrecognized algorithm name",
                        ));
                    }
                    let usage_array = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
                    for (i, usage) in usages.iter().enumerate() {
                        rt.object_set(usage_array, i.to_string(), crypto_sval(usage));
                    }
                    rt.object_set(
                        usage_array,
                        "length".into(),
                        Value::Number(usages.len() as f64),
                    );
                    let usage_array = Value::Object(usage_array);
                    return rt.call_function(
                        hook,
                        Value::Undefined,
                        vec![
                            crypto_sval(&upper),
                            crypto_sval(&key_type),
                            der,
                            Value::Boolean(extractable),
                            usage_array,
                        ],
                    );
                }
                let expected_asymmetric_type = match name.as_str() {
                    "Ed25519" => Some("ed25519"),
                    "Ed448" => Some("ed448"),
                    "X25519" => Some("x25519"),
                    "X448" => Some("x448"),
                    "RSASSA-PKCS1-v1_5" | "RSA-PSS" | "RSA-OAEP" => Some("rsa"),
                    "ECDH" | "ECDSA" => Some("ec"),
                    _ => None,
                };
                if let Some(expected) = expected_asymmetric_type {
                    if asymmetric_type.as_deref() != Some(expected) {
                        return Err(webcrypto_dom_exception(rt, "DataError", "Invalid key type"));
                    }
                }
                if name == "PBKDF2" && extractable {
                    return Err(coded_crypto_error(
                        rt,
                        "SyntaxError",
                        "",
                        "PBKDF2 keys are not extractable",
                    ));
                }
                let bytes = extract_bytes(rt, &Value::Object(this));
                if bytes.is_empty() && matches!(name.as_str(), "HMAC" | "KMAC128" | "KMAC256") {
                    return Err(webcrypto_dom_exception(
                        rt,
                        "DataError",
                        "Zero-length key is not supported",
                    ));
                }
                if usages.is_empty() && matches!(name.as_str(), "HMAC" | "KMAC128" | "KMAC256") {
                    return Err(coded_crypto_error(
                        rt,
                        "SyntaxError",
                        "",
                        "Usages cannot be empty when importing a secret key.",
                    ));
                }
                if name == "PBKDF2"
                    && usages
                        .iter()
                        .any(|usage| usage != "deriveBits" && usage != "deriveKey")
                {
                    return Err(coded_crypto_error(
                        rt,
                        "SyntaxError",
                        "",
                        "Unsupported key usage for a PBKDF2 key",
                    ));
                }
                if key_type == "private"
                    && usages.is_empty()
                    && matches!(
                        name.as_str(),
                        "ECDH"
                            | "ECDSA"
                            | "Ed25519"
                            | "Ed448"
                            | "X25519"
                            | "X448"
                            | "RSASSA-PKCS1-v1_5"
                            | "RSA-PSS"
                            | "RSA-OAEP"
                    )
                {
                    return Err(coded_crypto_error(
                        rt,
                        "SyntaxError",
                        "",
                        "Usages cannot be empty when importing a private key.",
                    ));
                }
                let algorithm = new_object(rt);
                rt.object_set(algorithm, "name".into(), crypto_sval(&name));
                if matches!(name.as_str(), "AES-CTR" | "AES-CBC" | "AES-GCM" | "AES-KW") {
                    rt.object_set(
                        algorithm,
                        "length".into(),
                        Value::Number((bytes.len() * 8) as f64),
                    );
                }
                if name == "HMAC" {
                    let hash = input_algorithm
                        .and_then(|algorithm| match rt.object_get(algorithm, "hash") {
                            Value::String(hash) => Some(hash.as_str().to_string()),
                            Value::Object(hash) => match rt.object_get(hash, "name") {
                                Value::String(name) => Some(name.as_str().to_string()),
                                _ => None,
                            },
                            _ => None,
                        })
                        .unwrap_or_else(|| "SHA-256".to_string());
                    let hash_algorithm = new_object(rt);
                    rt.object_set(hash_algorithm, "name".into(), crypto_sval(&hash));
                    rt.object_set(algorithm, "hash".into(), Value::Object(hash_algorithm));
                    if matches!(
                        input_algorithm.and_then(|algorithm| {
                            match rt.object_get(algorithm, "length") {
                                Value::Number(length) => Some(length),
                                _ => None,
                            }
                        }),
                        Some(0.0)
                    ) {
                        return Err(webcrypto_dom_exception(
                            rt,
                            "DataError",
                            "HmacImportParams.length cannot be 0",
                        ));
                    }
                    rt.object_set(
                        algorithm,
                        "length".into(),
                        Value::Number((bytes.len() * 8) as f64),
                    );
                }
                if matches!(name.as_str(), "KMAC128" | "KMAC256") {
                    if matches!(
                        input_algorithm.and_then(|algorithm| {
                            match rt.object_get(algorithm, "length") {
                                Value::Number(length) => Some(length),
                                _ => None,
                            }
                        }),
                        Some(0.0)
                    ) {
                        return Err(webcrypto_dom_exception(
                            rt,
                            "DataError",
                            "KmacImportParams.length cannot be 0",
                        ));
                    }
                    rt.object_set(
                        algorithm,
                        "length".into(),
                        Value::Number((bytes.len() * 8) as f64),
                    );
                }
                if matches!(name.as_str(), "RSASSA-PKCS1-v1_5" | "RSA-PSS" | "RSA-OAEP") {
                    let hash = input_algorithm
                        .and_then(|algorithm| match rt.object_get(algorithm, "hash") {
                            Value::String(hash) => Some(hash.as_str().to_string()),
                            Value::Object(hash) => match rt.object_get(hash, "name") {
                                Value::String(name) => Some(name.as_str().to_string()),
                                _ => None,
                            },
                            _ => None,
                        })
                        .unwrap_or_else(|| "SHA-256".to_string());
                    let hash_algorithm = new_object(rt);
                    rt.object_set(hash_algorithm, "name".into(), crypto_sval(&hash));
                    rt.object_set(algorithm, "hash".into(), Value::Object(hash_algorithm));
                }
                if matches!(name.as_str(), "ECDH" | "ECDSA") {
                    let requested_curve = input_algorithm
                        .and_then(|algorithm| match rt.object_get(algorithm, "namedCurve") {
                            Value::String(curve) => Some(curve.as_str().to_string()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "P-256".to_string());
                    let actual_curve =
                        match key_object_slot(rt, this, "__cruft_asymmetric_key_details") {
                            Value::Object(details) => match rt.object_get(details, "namedCurve") {
                                Value::String(curve) => match curve.as_str() {
                                    "prime256v1" => "P-256".to_string(),
                                    "secp384r1" => "P-384".to_string(),
                                    "secp521r1" => "P-521".to_string(),
                                    other => other.to_string(),
                                },
                                _ => requested_curve.clone(),
                            },
                            _ => requested_curve.clone(),
                        };
                    if requested_curve != actual_curve {
                        return Err(webcrypto_dom_exception(
                            rt,
                            "DataError",
                            "Named curve mismatch",
                        ));
                    }
                    rt.object_set(algorithm, "namedCurve".into(), crypto_sval(&actual_curve));
                }
                let usages_value = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
                rt.object_set(usages_value, "length".into(), Value::Number(0.0));
                for (index, usage) in usages.iter().enumerate() {
                    rt.object_set(usages_value, index.to_string().into(), crypto_sval(usage));
                    rt.object_set(
                        usages_value,
                        "length".into(),
                        Value::Number((index + 1) as f64),
                    );
                }

                let material = if key_type == "secret" {
                    make_buffer(rt, &bytes)
                } else {
                    match key_object_slot(rt, this, "__cruft_key_pem") {
                        Value::String(pem) => {
                            let der = pem_to_der(pem.as_str());
                            make_buffer(rt, &der)
                        }
                        _ => make_buffer(rt, &bytes),
                    }
                };
                let clone = rt.global_get("__cruft_clone_crypto_key");
                let crypto_key = rt.call_function(
                    clone,
                    Value::Undefined,
                    vec![
                        crypto_sval(&key_type),
                        Value::Boolean(extractable),
                        Value::Object(algorithm),
                        Value::Object(usages_value),
                        material,
                    ],
                )?;
                if let Value::Object(crypto_key) = crypto_key {
                    set_key_object_slot(
                        rt,
                        crypto_key,
                        "__cruft_key_object_source_type",
                        crypto_sval(&key_type),
                    );
                    if key_type == "secret" {
                        set_key_object_slot(
                            rt,
                            crypto_key,
                            "__cruft_key_object_source_material",
                            crypto_sval(&hex_encode(&bytes)),
                        );
                    } else if let Value::String(pem) = key_object_slot(rt, this, "__cruft_key_pem")
                    {
                        set_key_object_slot(
                            rt,
                            crypto_key,
                            "__cruft_key_object_source_material",
                            Value::String(pem),
                        );
                    }
                }
                Ok(crypto_key)
            });
        }

        let asymmetric_key_object_proto = new_object(rt);
        if let Some(kp) = key_object_proto {
            rt.obj_mut(asymmetric_key_object_proto).proto = Some(kp);
        }
        let asymmetric_key_object_ctor =
            make_callable(rt, "AsymmetricKeyObject", |rt, _args| Ok(rt.current_this()));
        rt.object_set(
            asymmetric_key_object_proto,
            "constructor".into(),
            Value::Object(asymmetric_key_object_ctor),
        );
        for property in ["asymmetricKeyType", "asymmetricKeyDetails"] {
            let property = property.to_string();
            let backing_property = match property.as_str() {
                "asymmetricKeyType" => "__cruft_asymmetric_key_type",
                "asymmetricKeyDetails" => "__cruft_asymmetric_key_details",
                _ => unreachable!(),
            };
            let getter_name = format!("get {property}");
            let getter = make_callable(rt, &getter_name, move |rt, _args| {
                let this = match rt.current_this() {
                    Value::Object(id)
                        if matches!(
                            key_object_slot(rt, id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) && matches!(key_object_slot(rt, id, "__cruft_key_type"), Value::String(ref kind) if matches!(kind.as_str(), "public" | "private")) =>
                    {
                        id
                    }
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_THIS",
                            "Value of \"this\" must be of type KeyObject",
                        ))
                    }
                };
                let value = key_object_slot(rt, this, backing_property);
                if backing_property != "__cruft_asymmetric_key_details" {
                    return Ok(value);
                }
                let Value::Object(details) = value else {
                    return Ok(Value::Undefined);
                };
                let projection = new_object(rt);
                for key in rt.obj(details).string_key_clones().collect::<Vec<_>>() {
                    rt.object_set(projection, key.clone().into(), rt.object_get(details, &key));
                }
                Ok(Value::Object(projection))
            });
            rt.obj_mut(asymmetric_key_object_proto).dict_mut().insert(
                PropertyKey::String(property.into()),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: false,
                    configurable: true,
                    getter: Some(Value::Object(getter)),
                    setter: None,
                },
            );
        }
        register_method(rt, asymmetric_key_object_proto, "export", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id)
                    if matches!(
                        key_object_slot(rt, id, "__cruft_key_object"),
                        Value::Boolean(true)
                    ) =>
                {
                    id
                }
                _ => {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_THIS",
                        "Value of \"this\" must be of type KeyObject",
                    ))
                }
            };
            key_object_export(rt, args)
        });
        for (cls, global_name) in [
            ("PublicKeyObject", "__cruft_PublicKeyObject_proto"),
            ("PrivateKeyObject", "__cruft_PrivateKeyObject_proto"),
        ] {
            let c = make_callable(rt, cls, |rt, _a| Ok(rt.current_this()));
            let proto = new_object(rt);
            rt.obj_mut(proto).proto = Some(asymmetric_key_object_proto);
            rt.object_set(proto, "constructor".into(), Value::Object(c));

            register_method(rt, proto, "equals", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Boolean(false)),
                };
                let other = match args.first() {
                    Some(Value::Object(o))
                        if matches!(
                            key_object_slot(rt, *o, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        *o
                    }
                    value => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"otherKeyObject\" argument must be an instance of KeyObject.{}",
                                random_argument_suffix(rt, value.unwrap_or(&Value::Undefined)),
                            ),
                        ));
                    }
                };
                let same_type = key_object_slot(rt, this, "__cruft_key_type")
                    == key_object_slot(rt, other, "__cruft_key_type");
                let same_pem = pq_material_equal(
                    &key_object_slot(rt, this, "__cruft_key_pem"),
                    &key_object_slot(rt, other, "__cruft_key_pem"),
                )
                .unwrap_or_else(|| {
                    key_object_slot(rt, this, "__cruft_key_pem")
                        == key_object_slot(rt, other, "__cruft_key_pem")
                });
                if same_type
                    && !same_pem
                    && matches!(key_object_slot(rt, this, "__cruft_asymmetric_key_type"), Value::String(ref kind) if kind.as_str() == "ec")
                    && matches!(key_object_slot(rt, other, "__cruft_asymmetric_key_type"), Value::String(ref kind) if kind.as_str() == "ec")
                {
                    let canonical_equal = match (
                        key_object_slot(rt, this, "__cruft_key_type"),
                        key_object_slot(rt, this, "__cruft_key_pem"),
                        key_object_slot(rt, other, "__cruft_key_pem"),
                    ) {
                        (Value::String(kind), Value::String(left), Value::String(right))
                            if kind.as_str() == "public" =>
                        {
                            match (
                                parse_ec_public_key(left.as_str()),
                                parse_ec_public_key(right.as_str()),
                            ) {
                                (
                                    Some((left_curve, left_x, left_y)),
                                    Some((right_curve, right_x, right_y)),
                                ) => {
                                    left_curve.coord_bytes == right_curve.coord_bytes
                                        && left_x == right_x
                                        && left_y == right_y
                                }
                                _ => false,
                            }
                        }
                        (Value::String(kind), Value::String(left), Value::String(right))
                            if kind.as_str() == "private" =>
                        {
                            match (
                                parse_ec_private_key(left.as_str()),
                                parse_ec_private_key(right.as_str()),
                            ) {
                                (
                                    Some((left_curve, left_scalar)),
                                    Some((right_curve, right_scalar)),
                                ) => {
                                    left_curve.coord_bytes == right_curve.coord_bytes
                                        && left_scalar == right_scalar
                                }
                                _ => false,
                            }
                        }
                        _ => false,
                    };
                    return Ok(Value::Boolean(canonical_equal));
                }
                Ok(Value::Boolean(same_type && same_pem))
            });
            rt.object_set(c, "prototype".into(), Value::Object(proto));
            rt.define_global_property(global_name, Value::Object(proto));
        }

        {
            let c = make_callable(rt, "SecretKeyObject", |rt, _a| Ok(rt.current_this()));
            let proto = new_object(rt);
            if let Some(kp) = key_object_proto {
                rt.obj_mut(proto).proto = Some(kp);
            }
            rt.object_set(proto, "constructor".into(), Value::Object(c));
            let symmetric_size_getter = make_callable(rt, "get symmetricKeySize", |rt, _args| {
                let this = match rt.current_this() {
                    Value::Object(id)
                        if matches!(
                            key_object_slot(rt, id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) && matches!(key_object_slot(rt, id, "__cruft_key_type"), Value::String(ref kind) if kind.as_str() == "secret") =>
                    {
                        id
                    }
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_THIS",
                            "Value of \"this\" must be of type SecretKeyObject",
                        ))
                    }
                };
                Ok(key_object_slot(rt, this, "__cruft_symmetric_key_size"))
            });
            rt.obj_mut(proto).dict_mut().insert(
                PropertyKey::String("symmetricKeySize".into()),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: false,
                    configurable: true,
                    getter: Some(Value::Object(symmetric_size_getter)),
                    setter: None,
                },
            );
            register_method(rt, proto, "equals", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Boolean(false)),
                };
                let other = match args.first() {
                    Some(Value::Object(o))
                        if matches!(
                            key_object_slot(rt, *o, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        *o
                    }
                    value => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"otherKeyObject\" argument must be an instance of KeyObject.{}",
                                random_argument_suffix(rt, value.unwrap_or(&Value::Undefined)),
                            ),
                        ));
                    }
                };
                let same_type = key_object_slot(rt, this, "__cruft_key_type")
                    == key_object_slot(rt, other, "__cruft_key_type");
                let same_key = key_object_slot(rt, this, "__cruft_key_bytes")
                    == key_object_slot(rt, other, "__cruft_key_bytes");
                Ok(Value::Boolean(same_type && same_key))
            });
            register_method(rt, proto, "export", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(id)
                        if matches!(
                            key_object_slot(rt, id, "__cruft_key_object"),
                            Value::Boolean(true)
                        ) =>
                    {
                        id
                    }
                    _ => {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_THIS",
                            "Value of \"this\" must be of type SecretKeyObject",
                        ))
                    }
                };
                let bytes = match key_object_slot(rt, this, "__cruft_key_bytes") {
                    Value::String(hex) => hex_decode(hex.as_str()),
                    _ => Vec::new(),
                };
                if let Some(Value::Object(options)) = args.first() {
                    if let Value::String(format) = rt.object_get(*options, "format") {
                        if matches!(format.as_str(), "raw-public" | "raw-private" | "raw-seed") {
                            return Err(coded_crypto_error(
                                rt,
                                "TypeError",
                                "ERR_INVALID_ARG_VALUE",
                                &format!(
                                    "The property 'options.format' is invalid. Received '{}'",
                                    format.as_str()
                                ),
                            ));
                        }
                    }
                }
                if matches!(args.first(), Some(Value::Object(options)) if matches!(rt.object_get(*options, "format"), Value::String(ref format) if format.as_str() == "jwk"))
                {
                    let jwk = new_object(rt);
                    rt.object_set(jwk, "kty".into(), crypto_sval("oct"));
                    rt.object_set(jwk, "k".into(), crypto_sval(&base64url_encode(&bytes)));
                    return Ok(Value::Object(jwk));
                }
                Ok(make_buffer(rt, &bytes))
            });
            rt.object_set(c, "prototype".into(), Value::Object(proto));
            rt.engine_helpers
                .insert("__cruft_SecretKeyObject_proto".into(), Value::Object(proto));
        }
        if let Value::Object(key_object_ctor) = rt.object_get(crypto, "KeyObject") {
            register_method(rt, key_object_ctor, "from", |rt, args| {
                let key = match args.first() {
                    Some(Value::Object(key))
                        if !matches!(
                            rusty_js_runtime::crypto_key_slot(rt, *key, "material"),
                            Value::Undefined
                        ) =>
                    {
                        *key
                    }
                    _ => {
                        return Err(node_invalid_arg_type(
                            rt,
                            "key",
                            "an instance of CryptoKey",
                            args.first(),
                        ));
                    }
                };
                if let (Value::String(source_type), Value::String(source_material)) = (
                    key_object_slot(rt, key, "__cruft_key_object_source_type"),
                    key_object_slot(rt, key, "__cruft_key_object_source_material"),
                ) {
                    if source_type.as_str() == "secret" {
                        return Ok(Value::Object(build_secret_key(
                            rt,
                            &hex_decode(source_material.as_str()),
                        )));
                    }
                    if matches!(source_type.as_str(), "public" | "private") {
                        let pem = source_material.as_str().to_string();
                        let details = key_details_from_pem(rt, &pem);
                        return Ok(Value::Object(build_asym_key_object(
                            rt,
                            &pem,
                            source_type.as_str(),
                            details,
                        )));
                    }
                }

                let slot_type =
                    value_string(Some(&rusty_js_runtime::crypto_key_slot(rt, key, "type")));
                if matches!(slot_type.as_str(), "public" | "private") {
                    return match crypto_key_to_key_object(rt, &Value::Object(key))? {
                        Some(key_object) => Ok(key_object),
                        None => Err(coded_crypto_error(
                            rt,
                            "Error",
                            "ERR_CRYPTO_OPERATION_FAILED",
                            "KeyObject.from: asymmetric CryptoKey export is unavailable",
                        )),
                    };
                }
                let material = rusty_js_runtime::crypto_key_slot(rt, key, "material");
                let bytes = extract_bytes(rt, &material);
                if bytes.is_empty() {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"key\" argument must be a CryptoKey",
                    ));
                }
                if matches!(
                    rusty_js_runtime::crypto_key_slot(rt, key, "extractable"),
                    Value::Boolean(false)
                ) {
                    if let Value::Object(process) = crate::process::canonical_process(rt) {
                        let emit_warning = rt.object_get(process, "emitWarning");
                        if rt.is_callable(&emit_warning) {
                            let options = new_object(rt);
                            rt.object_set(
                                options,
                                "type".into(),
                                crypto_sval("DeprecationWarning"),
                            );
                            rt.object_set(options, "code".into(), crypto_sval("DEP0204"));
                            let _ = rt.call_function(
                                emit_warning,
                                Value::Object(process),
                                vec![
                                    crypto_sval("Passing a non-extractable CryptoKey to KeyObject.from() is deprecated."),
                                    Value::Object(options),
                                ],
                            );
                        }
                    }
                }
                Ok(Value::Object(build_secret_key(rt, &bytes)))
            });
        }
    }

    fn check_prime_bytes(
        rt: &mut Runtime,
        args: &[Value],
    ) -> Result<(Vec<u8>, usize), RuntimeError> {
        let candidate = args.first().cloned().unwrap_or(Value::Undefined);
        let bytes = match &candidate {
            Value::BigInt(b) if b.is_negative() => {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"candidate\" is out of range. It must be >= 0. Received {}n",
                        b.to_decimal()
                    ),
                ));
            }
            Value::BigInt(b) => b.to_be_bytes(),
            Value::Object(id)
                if rt.typed_array_view_bytes(*id).is_some()
                    || rt.array_buffers.contains_key(id) =>
            {
                extract_bytes(rt, &candidate)
            }
            value => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                    "The \"candidate\" argument must be of type bigint or an instance of Buffer.{}",
                    random_argument_suffix(rt, value)
                ),
                ))
            }
        };
        if bytes.len() >= 67_108_864 {
            return Err(coded_crypto_error(
                rt,
                "RangeError",
                "ERR_OSSL_BN_BIGNUM_TOO_LONG",
                "bignum too long",
            ));
        }
        let checks = match args.get(1) {
            Some(Value::Object(id)) => match rt.object_get(*id, "checks") {
                Value::Undefined => 0,
                Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n <= RANDOM_BYTES_MAX_LENGTH => n as usize,
                Value::Number(n) => return Err(coded_crypto_error(
                    rt, "RangeError", "ERR_OUT_OF_RANGE",
                    &format!("The value of \"checks\" is out of range. It must be >= 0 && <= {}. Received {}", RANDOM_BYTES_MAX_LENGTH as i64, out_of_range_display(n)),
                )),
                value => return Err(coded_crypto_error(
                    rt, "TypeError", "ERR_INVALID_ARG_TYPE",
                    &format!("The \"checks\" argument must be of type number.{}", random_argument_suffix(rt, &value)),
                )),
            },
            _ => 0,
        };

        let rounds = if checks == 0 { 64 } else { checks };
        Ok((bytes, rounds))
    }
    register_method(rt, crypto, "checkPrimeSync", |rt, args| {
        let (bytes, rounds) = check_prime_bytes(rt, args)?;
        Ok(Value::Boolean(rusty_web_crypto::is_probable_prime_be(
            &bytes, rounds,
        )))
    });
    register_method(rt, crypto, "checkPrime", |rt, args| {

        let cb = args.iter().rev().find(|v| rt.is_callable(v)).cloned();
        let (bytes, rounds) = check_prime_bytes(rt, args)?;
        let result = rusty_web_crypto::is_probable_prime_be(&bytes, rounds);
        if let Some(cb) = cb {
            let mut roots: Vec<_> = match &cb {
                Value::Object(id) => vec![*id],
                _ => vec![],
            };
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "crypto.checkPrime",
                roots,
                move |rt| {

                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![Value::Undefined, Value::Boolean(result)],
                        None,
                    )?;
                    Ok(())
                },
            );
        }
        Ok(Value::Undefined)
    });

    fn generate_prime_result(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
        let size = match args.first() {
            Some(Value::Number(n))
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= 1.0
                    && *n <= RANDOM_BYTES_MAX_LENGTH =>
            {
                *n as usize
            }
            Some(Value::Number(n)) => {
                return Err(coded_crypto_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                    "The value of \"size\" is out of range. It must be >= 1 && <= {}. Received {}",
                    RANDOM_BYTES_MAX_LENGTH as i64,
                    out_of_range_display(n)
                ),
                ))
            }
            _ => {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"size\" argument must be of type number.",
                ))
            }
        };
        if let Some(options) = args.get(1) {
            if !matches!(options, Value::Undefined | Value::Object(_)) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"options\" argument must be of type object.{}",
                        random_argument_suffix(rt, options)
                    ),
                ));
            }
        }
        let (safe, bigint_out, congruence) = match args.get(1) {
            Some(Value::Object(id)) => {
                let safe_value = rt.object_get(*id, "safe");
                if !matches!(safe_value, Value::Undefined | Value::Boolean(_)) {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.safe\" property must be of type boolean.",
                    ));
                }
                let bigint_value = rt.object_get(*id, "bigint");
                if !matches!(bigint_value, Value::Undefined | Value::Boolean(_)) {
                    return Err(coded_crypto_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.bigint\" property must be of type boolean.",
                    ));
                }
                let add = rt.object_get(*id, "add");
                let rem = rt.object_get(*id, "rem");
                for (name, value) in [("add", &add), ("rem", &rem)] {
                    if matches!(value, Value::Undefined) {
                        continue;
                    }
                    if let Value::BigInt(bigint) = value {
                        if bigint.is_negative() {
                            return Err(coded_crypto_error(
                                rt,
                                "RangeError",
                                "ERR_OUT_OF_RANGE",
                                &format!(
                                    "The value of \"options.{name}\" is out of range. It must be >= 0. Received {}n",
                                    bigint.to_decimal()
                                ),
                            ));
                        }
                    }
                    let binary = matches!(value, Value::Object(value_id)
                        if rt.typed_array_view_bytes(*value_id).is_some() || rt.array_buffers.contains_key(value_id));
                    if !matches!(value, Value::BigInt(_)) && !binary {
                        return Err(coded_crypto_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"options.{name}\" property must be of type BigInt or Buffer."
                            ),
                        ));
                    }
                }
                let safe = matches!(safe_value, Value::Boolean(true));
                let add_bytes = match add {
                    Value::Undefined => None,
                    Value::BigInt(value) => Some(value.to_be_bytes()),
                    ref value => Some(extract_bytes(rt, value)),
                };
                let rem_bytes = match rem {
                    Value::Undefined if add_bytes.is_some() => {
                        Some(if safe { vec![3] } else { vec![1] })
                    }
                    Value::Undefined => None,
                    Value::BigInt(value) => Some(value.to_be_bytes()),
                    ref value => Some(extract_bytes(rt, value)),
                };
                if let Some((add, rem)) = add_bytes.as_ref().zip(rem_bytes.as_ref()) {
                    if unsigned_byte_bit_len(add) > size {
                        return Err(coded_crypto_error(
                            rt,
                            "RangeError",
                            "ERR_OUT_OF_RANGE",
                            "invalid options.add",
                        ));
                    }
                    if add.iter().all(|byte| *byte == 0)
                        || unsigned_byte_cmp(rem, add) != std::cmp::Ordering::Less
                    {
                        return Err(coded_crypto_error(
                            rt,
                            "RangeError",
                            "ERR_OUT_OF_RANGE",
                            "invalid options.rem",
                        ));
                    }
                }
                (
                    safe,
                    matches!(bigint_value, Value::Boolean(true)),
                    add_bytes.zip(rem_bytes),
                )
            }
            _ => (false, false, None),
        };
        let bytes = if size < 8 {

            let lower = if size == 1 { 1 } else { 3u16 << (size - 2) };
            let upper = 1u16 << size;
            let relation = congruence.as_ref().map(|(add, rem)| {
                let decode = |bytes: &Vec<u8>| {
                    bytes.iter().fold(0u16, |value, byte| {
                        value.saturating_mul(256).saturating_add(*byte as u16)
                    })
                };
                (decode(add), decode(rem))
            });
            (lower..upper)
                .find(|candidate| {
                    let matches_relation =
                        relation.is_none_or(|(add, rem)| add != 0 && *candidate % add == rem);
                    matches_relation
                        && rusty_web_crypto::is_probable_prime_be(&candidate.to_be_bytes(), 40)
                })
                .map(|candidate| vec![candidate as u8])
                .ok_or_else(|| "no prime satisfies the requested small-width relation".to_string())
        } else if let Some((add, rem)) = congruence {
            rusty_web_crypto::generate_congruent_prime(size, &add, &rem, safe)
        } else if safe {
            rusty_web_crypto::generate_safe_prime(size)
        } else {
            rusty_web_crypto::generate_dh_prime(size)
        }
        .map_err(|e| crypto_error(format!("generatePrime: {e}")))?;
        if bigint_out {
            Ok(Value::BigInt(std::rc::Rc::new(
                rusty_js_runtime::bigint::JsBigInt::from_be_bytes(&bytes),
            )))
        } else {
            Ok(make_arraybuffer(rt, &bytes))
        }
    }
    register_method(rt, crypto, "generatePrimeSync", |rt, args| {
        generate_prime_result(rt, args)
    });
    register_method(rt, crypto, "generatePrime", |rt, args| {

        let callback_position = if args.get(1).is_some_and(|value| rt.is_callable(value)) {
            Some(1)
        } else if args.get(2).is_some_and(|value| rt.is_callable(value)) {
            Some(2)
        } else {
            None
        };
        let prime_args = match callback_position {
            Some(1) => vec![args[0].clone()],
            Some(2) => vec![args[0].clone(), args[1].clone()],
            None if args.len() > 1 => vec![args[0].clone(), args[1].clone()],
            None => args.to_vec(),
            _ => unreachable!(),
        };
        let prime = generate_prime_result(rt, &prime_args)?;
        if let Some(position) = callback_position {
            let cb = args[position].clone();
            let mut roots: Vec<_> = match &cb {
                Value::Object(id) => vec![*id],
                _ => vec![],
            };
            if let Value::Object(id) = &prime {
                roots.push(*id);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "crypto.generatePrime",
                roots,
                move |rt| {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![Value::Undefined, prime],
                        None,
                    )?;
                    Ok(())
                },
            );
        } else {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function.",
            ));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, crypto, "argon2Sync", |rt, args| argon2_result(rt, args));
    register_method(rt, crypto, "argon2", |rt, args| {
        let callback = args.get(2).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&callback) {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function.",
            ));
        }

        let result = argon2_result(rt, args)?;
        enqueue_crypto_callback(rt, "crypto.argon2", callback, Ok(result));
        Ok(Value::Undefined)
    });

    fn kem_invalid_key(rt: &mut Runtime, key: &Value) -> RuntimeError {
        coded_crypto_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"key\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, or KeyObject.{}",
                invalid_arg_type_suffix(rt, Some(key))
            ),
        )
    }
    fn kem_decapsulation_failed(rt: &mut Runtime) -> RuntimeError {
        coded_crypto_error(
            rt,
            "Error",
            "ERR_CRYPTO_OPERATION_FAILED",
            "Decapsulation failed",
        )
    }
    fn rsa_kem_encapsulate(rt: &mut Runtime, key: &Value) -> Result<Value, RuntimeError> {
        let pem = key_as_pem(rt, key).ok_or_else(|| kem_invalid_key(rt, key))?;
        if key_alg_oid(&pem).as_deref() == Some(&RSASSA_PSS_OID) {
            return Err(coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_OPERATION_FAILED",
                "Key type is not supported for encapsulation",
            ));
        }
        let (n_bytes, e_bytes) = parse_rsa_pub(&pem).ok_or_else(|| {
            coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_KEM_NOT_SUPPORTED",
                "Key type is not supported for encapsulation",
            )
        })?;
        let n = rusty_web_crypto::BigUInt::from_be_bytes(&n_bytes);
        let e = rusty_web_crypto::BigUInt::from_be_bytes(&e_bytes);
        let mut shared = vec![0u8; n_bytes.len()];
        let representative = loop {
            fill_random(&mut shared)?;
            let candidate = rusty_web_crypto::BigUInt::from_be_bytes(&shared);
            if !candidate.is_zero() && candidate.cmp(&n).is_lt() {
                break candidate;
            }
        };
        let ciphertext = rusty_web_crypto::rsaep(&n, &e, &representative)
            .map_err(|_| kem_decapsulation_failed(rt))?
            .to_be_bytes(n_bytes.len());
        let result = new_object(rt);
        let shared_key = make_buffer(rt, &shared);
        let ciphertext = make_buffer(rt, &ciphertext);
        rt.object_set(result, "sharedKey".into(), shared_key);
        rt.object_set(result, "ciphertext".into(), ciphertext);
        Ok(Value::Object(result))
    }
    fn rsa_kem_decapsulate(
        rt: &mut Runtime,
        key: &Value,
        ciphertext: &Value,
    ) -> Result<Value, RuntimeError> {
        let ciphertext_valid = matches!(ciphertext, Value::Object(id)
            if rt.obj(*id).is_buffer || rt.typed_array_view_bytes(*id).is_some());
        if !ciphertext_valid {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"ciphertext\" argument must be an instance of ArrayBuffer, Buffer, TypedArray, or DataView.{}",
                    invalid_arg_type_suffix(rt, Some(ciphertext))
                ),
            ));
        }
        let pem = key_as_pem(rt, key).ok_or_else(|| kem_invalid_key(rt, key))?;
        let (n_bytes, d_bytes) =
            rusty_tls::parse_rsa_private_key_pem(&pem).map_err(|_| kem_decapsulation_failed(rt))?;
        let encrypted = extract_bytes(rt, ciphertext);
        if encrypted.len() != n_bytes.len() {
            return Err(kem_decapsulation_failed(rt));
        }
        let n = rusty_web_crypto::BigUInt::from_be_bytes(&n_bytes);
        let d = rusty_web_crypto::BigUInt::from_be_bytes(&d_bytes);
        let encrypted = rusty_web_crypto::BigUInt::from_be_bytes(&encrypted);
        let shared = rusty_web_crypto::rsadp(&n, &d, &encrypted)
            .map_err(|_| kem_decapsulation_failed(rt))?
            .to_be_bytes(n_bytes.len());
        Ok(make_buffer(rt, &shared))
    }
    fn ec_kem_result(rt: &mut Runtime, shared: Vec<u8>, ciphertext: Vec<u8>) -> Value {
        let result = new_object(rt);
        let shared_key = make_buffer(rt, &shared);
        let ciphertext = make_buffer(rt, &ciphertext);
        rt.object_set(result, "sharedKey".into(), shared_key);
        rt.object_set(result, "ciphertext".into(), ciphertext);
        Value::Object(result)
    }
    fn dhkem_parameters(curve: &rusty_web_crypto::Curve) -> Option<(u16, usize)> {
        match curve.coord_bytes {
            32 => Some((0x0010, 32)),
            48 => Some((0x0011, 48)),
            66 => Some((0x0012, 64)),
            _ => None,
        }
    }
    fn dhkem_hmac(hash_len: usize, key: &[u8], message: &[u8]) -> Vec<u8> {
        match hash_len {
            48 => rusty_web_crypto::hmac_sha384(key, message).to_vec(),
            64 => rusty_web_crypto::hmac_sha512(key, message).to_vec(),
            _ => rusty_web_crypto::hmac_sha256(key, message).to_vec(),
        }
    }

    fn dhkem_shared_with_parameters(
        kem_id: u16,
        hash_len: usize,
        dh: &[u8],
        enc: &[u8],
        pk_rm: &[u8],
    ) -> Option<Vec<u8>> {
        let mut suite_id = b"KEM".to_vec();
        suite_id.extend_from_slice(&kem_id.to_be_bytes());
        let mut labeled_ikm = b"HPKE-v1".to_vec();
        labeled_ikm.extend_from_slice(&suite_id);
        labeled_ikm.extend_from_slice(b"eae_prk");
        labeled_ikm.extend_from_slice(dh);
        let prk = dhkem_hmac(hash_len, &vec![0u8; hash_len], &labeled_ikm);
        let mut kem_context = Vec::with_capacity(enc.len() + pk_rm.len());
        kem_context.extend_from_slice(enc);
        kem_context.extend_from_slice(pk_rm);
        let mut labeled_info =
            Vec::with_capacity(2 + 7 + suite_id.len() + 13 + kem_context.len() + 1);
        labeled_info.extend_from_slice(&(hash_len as u16).to_be_bytes());
        labeled_info.extend_from_slice(b"HPKE-v1");
        labeled_info.extend_from_slice(&suite_id);
        labeled_info.extend_from_slice(b"shared_secret");
        labeled_info.extend_from_slice(&kem_context);
        labeled_info.push(1);
        Some(dhkem_hmac(hash_len, &prk, &labeled_info))
    }
    fn dhkem_shared(
        curve: &rusty_web_crypto::Curve,
        dh: &[u8],
        enc: &[u8],
        pk_rm: &[u8],
    ) -> Option<Vec<u8>> {
        let (kem_id, hash_len) = dhkem_parameters(curve)?;
        dhkem_shared_with_parameters(kem_id, hash_len, dh, enc, pk_rm)
    }
    fn ec_kem_encapsulate(rt: &mut Runtime, pem: &str) -> Result<Value, RuntimeError> {
        let (curve, x, y) = parse_ec_public_key(pem).ok_or_else(|| {
            coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_KEM_NOT_SUPPORTED",
                "Key type is not supported for encapsulation",
            )
        })?;
        dhkem_parameters(&curve).ok_or_else(|| {
            coded_crypto_error(
                rt,
                "Error",
                "ERR_CRYPTO_KEM_NOT_SUPPORTED",
                "Key type is not supported for encapsulation",
            )
        })?;
        let ephemeral = ecdh_gen_scalar_curve(&curve);
        let ciphertext = ecdh_pubkey_curve(&curve, &ephemeral);
        let dh = rusty_web_crypto::ecdh(&curve, &ephemeral, &x, &y)
            .map_err(|_| kem_decapsulation_failed(rt))?;
        let mut recipient = vec![0x04];
        recipient.extend_from_slice(&x);
        recipient.extend_from_slice(&y);
        let shared = dhkem_shared(&curve, &dh, &ciphertext, &recipient)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        Ok(ec_kem_result(rt, shared, ciphertext))
    }
    fn ec_kem_decapsulate(
        rt: &mut Runtime,
        pem: &str,
        ciphertext: &Value,
    ) -> Result<Value, RuntimeError> {
        let (curve, private) =
            parse_ec_private_key(pem).ok_or_else(|| kem_decapsulation_failed(rt))?;
        dhkem_parameters(&curve).ok_or_else(|| kem_decapsulation_failed(rt))?;
        let encoded = extract_bytes(rt, ciphertext);
        let point = rusty_web_crypto::ec_decode_sec1_point(&curve, &encoded)
            .map_err(|_| kem_decapsulation_failed(rt))?;
        let width = curve.coord_bytes;
        let dh =
            rusty_web_crypto::ecdh(&curve, &private, &point[1..1 + width], &point[1 + width..])
                .map_err(|_| kem_decapsulation_failed(rt))?;
        let recipient = ecdh_pubkey_curve(&curve, &private);
        let shared = dhkem_shared(&curve, &dh, &encoded, &recipient)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        Ok(make_buffer(rt, &shared))
    }
    fn x25519_kem_encapsulate(rt: &mut Runtime, pem: &str) -> Result<Value, RuntimeError> {
        let recipient = parse_ed25519_pub(pem)
            .filter(|key| key.len() == 32)
            .ok_or_else(|| {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_KEM_NOT_SUPPORTED",
                    "Key type is not supported for encapsulation",
                )
            })?;
        let mut ephemeral = vec![0u8; 32];
        fill_random(&mut ephemeral)?;
        let ciphertext = rusty_web_crypto::x25519_base(&ephemeral);
        let dh = rusty_web_crypto::x25519(&ephemeral, &recipient);
        if dh.iter().all(|byte| *byte == 0) {
            return Err(kem_decapsulation_failed(rt));
        }
        let shared = dhkem_shared_with_parameters(0x0020, 32, &dh, &ciphertext, &recipient)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        Ok(ec_kem_result(rt, shared, ciphertext))
    }
    fn x25519_kem_decapsulate(
        rt: &mut Runtime,
        pem: &str,
        ciphertext: &Value,
    ) -> Result<Value, RuntimeError> {
        let private = parse_ed25519_priv(pem)
            .filter(|key| key.len() == 32)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        let enc = extract_bytes(rt, ciphertext);
        if enc.len() != 32 {
            return Err(kem_decapsulation_failed(rt));
        }
        let dh = rusty_web_crypto::x25519(&private, &enc);
        if dh.iter().all(|byte| *byte == 0) {
            return Err(kem_decapsulation_failed(rt));
        }
        let recipient = rusty_web_crypto::x25519_base(&private);
        let shared = dhkem_shared_with_parameters(0x0020, 32, &dh, &enc, &recipient)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        Ok(make_buffer(rt, &shared))
    }
    fn x448_kem_encapsulate(rt: &mut Runtime, pem: &str) -> Result<Value, RuntimeError> {
        let recipient = parse_ed25519_pub(pem)
            .filter(|key| key.len() == 56)
            .ok_or_else(|| {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_KEM_NOT_SUPPORTED",
                    "Key type is not supported for encapsulation",
                )
            })?;
        let mut ephemeral = vec![0u8; 56];
        fill_random(&mut ephemeral)?;
        let ciphertext = rusty_web_crypto::x448_base(&ephemeral);
        let dh = rusty_web_crypto::x448(&ephemeral, &recipient);
        if dh.iter().all(|byte| *byte == 0) {
            return Err(kem_decapsulation_failed(rt));
        }
        let shared = dhkem_shared_with_parameters(0x0021, 64, &dh, &ciphertext, &recipient)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        Ok(ec_kem_result(rt, shared, ciphertext))
    }
    fn x448_kem_decapsulate(
        rt: &mut Runtime,
        pem: &str,
        ciphertext: &Value,
    ) -> Result<Value, RuntimeError> {
        let private = parse_ed25519_priv(pem)
            .filter(|key| key.len() == 56)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        let enc = extract_bytes(rt, ciphertext);
        if enc.len() != 56 {
            return Err(kem_decapsulation_failed(rt));
        }
        let dh = rusty_web_crypto::x448(&private, &enc);
        if dh.iter().all(|byte| *byte == 0) {
            return Err(kem_decapsulation_failed(rt));
        }
        let recipient = rusty_web_crypto::x448_base(&private);
        let shared = dhkem_shared_with_parameters(0x0021, 64, &dh, &enc, &recipient)
            .ok_or_else(|| kem_decapsulation_failed(rt))?;
        Ok(make_buffer(rt, &shared))
    }

    fn kem_admission_error(rt: &mut Runtime, pem: &str) -> Option<RuntimeError> {
        if key_algorithm_is_supported(pem) {
            return None;
        }
        Some(if pem.contains("PRIVATE KEY") {
            openssl_error(
                rt,
                "error:1E08010C:DECODER routines::unsupported",
                "DECODER routines",
                "unsupported",
                "ERR_OSSL_UNSUPPORTED",
            )
        } else {
            openssl_error(
                rt,
                "error:03000072:digital envelope routines::decode error",
                "digital envelope routines",
                "decode error",
                "ERR_OSSL_EVP_DECODE_ERROR",
            )
        })
    }

    fn kem_encapsulate(rt: &mut Runtime, key: &Value) -> Result<Value, RuntimeError> {
        let pem = key_as_pem(rt, key).ok_or_else(|| kem_invalid_key(rt, key))?;
        if let Some(err) = kem_admission_error(rt, &pem) {
            return Err(err);
        }
        if key_type_of(&pem) == "ec" {
            if !matches!(
                ec_curve_name_from_pem(&pem),
                Some("prime256v1" | "secp384r1" | "secp521r1")
            ) {
                return Err(coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_OPERATION_FAILED",
                    "Key type is not supported for encapsulation",
                ));
            }
            ec_kem_encapsulate(rt, &pem)
        } else if key_alg_oid(&pem).as_deref() == Some(&X25519_OID) {
            x25519_kem_encapsulate(rt, &pem)
        } else if key_alg_oid(&pem).as_deref() == Some(&X448_OID) {
            x448_kem_encapsulate(rt, &pem)
        } else if pqc_persona() && key_type_of(&pem).starts_with("ml-kem-") {
            let (params, ek) = mlkem_encapsulation_key(&pem).ok_or_else(|| {
                coded_crypto_error(
                    rt,
                    "Error",
                    "ERR_CRYPTO_OPERATION_FAILED",
                    "Encapsulation failed",
                )
            })?;
            let (shared, ciphertext) =
                rusty_web_crypto::mlkem_encapsulate(params, &ek).map_err(|_| {
                    coded_crypto_error(
                        rt,
                        "Error",
                        "ERR_CRYPTO_OPERATION_FAILED",
                        "Encapsulation failed",
                    )
                })?;
            Ok(ec_kem_result(rt, shared.to_vec(), ciphertext))
        } else {
            rsa_kem_encapsulate(rt, key)
        }
    }
    fn kem_decapsulate(
        rt: &mut Runtime,
        key: &Value,
        ciphertext: &Value,
    ) -> Result<Value, RuntimeError> {
        let ciphertext_valid = matches!(ciphertext, Value::Object(id)
            if rt.obj(*id).is_buffer || rt.typed_array_view_bytes(*id).is_some());
        if !ciphertext_valid {
            return Err(coded_crypto_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"ciphertext\" argument must be an instance of ArrayBuffer, Buffer, TypedArray, or DataView.{}",
                    invalid_arg_type_suffix(rt, Some(ciphertext))
                ),
            ));
        }
        let pem = key_as_pem(rt, key).ok_or_else(|| kem_invalid_key(rt, key))?;
        if let Some(err) = kem_admission_error(rt, &pem) {
            return Err(err);
        }
        if key_type_of(&pem) == "ec" {
            if !matches!(
                ec_curve_name_from_pem(&pem),
                Some("prime256v1" | "secp384r1" | "secp521r1")
            ) {
                return Err(kem_decapsulation_failed(rt));
            }
            ec_kem_decapsulate(rt, &pem, ciphertext)
        } else if key_alg_oid(&pem).as_deref() == Some(&X25519_OID) {
            x25519_kem_decapsulate(rt, &pem, ciphertext)
        } else if key_alg_oid(&pem).as_deref() == Some(&X448_OID) {
            x448_kem_decapsulate(rt, &pem, ciphertext)
        } else if pqc_persona() && key_type_of(&pem).starts_with("ml-kem-") {
            let (params, _, dk) =
                parse_mlkem_priv(&pem).ok_or_else(|| kem_decapsulation_failed(rt))?;
            let ct = extract_bytes(rt, ciphertext);
            let shared = rusty_web_crypto::mlkem_decapsulate(params, &dk, &ct)
                .map_err(|_| kem_decapsulation_failed(rt))?;
            Ok(make_buffer(rt, &shared))
        } else {
            rsa_kem_decapsulate(rt, key, ciphertext)
        }
    }
    register_method(rt, crypto, "encapsulate", |rt, args| {
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let callback = args.get(1).cloned();
        if let Some(callback) = callback.as_ref() {
            if !rt.is_callable(callback) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"callback\" argument must be of type function.",
                ));
            }
        }
        let outcome = kem_encapsulate(rt, &key);
        if let Some(callback) = callback {
            enqueue_crypto_callback(rt, "crypto.encapsulate callback", callback, outcome);
            Ok(Value::Undefined)
        } else {
            outcome
        }
    });
    register_method(rt, crypto, "decapsulate", |rt, args| {
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let ciphertext = args.get(1).cloned().unwrap_or(Value::Undefined);
        let callback = args.get(2).cloned();
        if let Some(callback) = callback.as_ref() {
            if !rt.is_callable(callback) {
                return Err(coded_crypto_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"callback\" argument must be of type function.",
                ));
            }
        }
        let outcome = kem_decapsulate(rt, &key, &ciphertext);
        if let Some(callback) = callback {
            enqueue_crypto_callback(rt, "crypto.decapsulate callback", callback, outcome);
            Ok(Value::Undefined)
        } else {
            outcome
        }
    });

    install_mac(rt, crypto);
    rt.define_global_property("__cruft_node_crypto", Value::Object(crypto));

    rt.materialize_lazy_global("crypto");
    {
        if let Value::Object(crypto_ctor) = rt.global_get("Crypto") {
            rt.object_set(webcrypto, "constructor".into(), Value::Object(crypto_ctor));
        }
    }

    let random_bytes = rt.object_get(crypto, "randomBytes");
    let pseudo_random_bytes = rt.object_get(crypto, "pseudoRandomBytes");
    rt.define_data_property_attrs(
        crypto,
        "pseudoRandomBytes",
        pseudo_random_bytes,
        true,
        false,
        true,
    );
    rt.define_data_property_attrs(crypto, "prng", random_bytes.clone(), true, false, true);
    rt.define_data_property_attrs(crypto, "rng", random_bytes, true, false, true);

    rt.define_global_property("__cruft_webcrypto_accessor_target", Value::Object(crypto));
    if let Err(e) = rt.run_script(
        r#"(function () {
  var c = globalThis.__cruft_webcrypto_accessor_target;
  delete globalThis.__cruft_webcrypto_accessor_target;
  // The singleton the prelude installed on c.webcrypto. Not globalThis.crypto:
  // under `-e` that free name is a lazy node:crypto binding, and reading it
  // here would re-enter this module's own install.
  var wc = c.webcrypto;
  if (!wc || !wc.subtle) {
    try {
      var g = globalThis.crypto;
      if (g && g !== c && g.subtle) wc = g;
    } catch (e) {
      // Re-entrant lazy binding (see above): keep c.webcrypto.
    }
  }
  // Node's export is a plain function over the webcrypto singleton, callable
  // unbound (`const { getRandomValues } = require('crypto')`).
  var grv = function getRandomValues(array) { return wc.getRandomValues(array); };
  // Data properties, not Node's getters: builtin ESM namespaces snapshot own
  // data properties only (accessor exports are routed to the module lane),
  // and identity across require/import/-e is the observable contract.
  Object.defineProperty(c, 'webcrypto', { value: wc, enumerable: true, writable: false, configurable: false });
  Object.defineProperty(c, 'subtle', { value: wc.subtle, enumerable: true, writable: false, configurable: false });
  Object.defineProperty(c, 'getRandomValues', { value: grv, enumerable: true, writable: false, configurable: false });
})();"#,
        "cruft:internal/crypto/webcrypto-accessors.js",
    ) {
        eprintln!("[cruft] crypto webcrypto accessors install failed: {e:?}");
    }

    crate::util::sync_text_encoding_exports(rt);
}
