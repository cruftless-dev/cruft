
use crate::fips202::{Shake128, Shake256};

const Q: i64 = 8_380_417;
const N: usize = 256;
const D: u32 = 13;
const ZETA: i64 = 1753;

type Poly = [i64; N];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MlDsaParams {
    pub k: usize,
    pub l: usize,
    pub eta: i64,
    pub tau: usize,
    pub beta: i64,
    pub gamma1: i64,
    pub gamma2: i64,
    pub omega: usize,

    pub lambda: usize,
}

pub const ML_DSA_44: MlDsaParams = MlDsaParams {
    k: 4,
    l: 4,
    eta: 2,
    tau: 39,
    beta: 78,
    gamma1: 1 << 17,
    gamma2: (Q - 1) / 88,
    omega: 80,
    lambda: 128,
};
pub const ML_DSA_65: MlDsaParams = MlDsaParams {
    k: 6,
    l: 5,
    eta: 4,
    tau: 49,
    beta: 196,
    gamma1: 1 << 19,
    gamma2: (Q - 1) / 32,
    omega: 55,
    lambda: 192,
};
pub const ML_DSA_87: MlDsaParams = MlDsaParams {
    k: 8,
    l: 7,
    eta: 2,
    tau: 60,
    beta: 120,
    gamma1: 1 << 19,
    gamma2: (Q - 1) / 32,
    omega: 75,
    lambda: 256,
};

pub const ML_DSA_SEED_BYTES: usize = 32;

impl MlDsaParams {
    fn eta_bits(&self) -> usize {
        if self.eta == 2 {
            3
        } else {
            4
        }
    }
    fn gamma1_bits(&self) -> usize {
        if self.gamma1 == (1 << 17) {
            18
        } else {
            20
        }
    }
    fn w1_bits(&self) -> usize {
        if self.gamma2 == (Q - 1) / 88 {
            6
        } else {
            4
        }
    }
    fn ctilde_bytes(&self) -> usize {
        self.lambda / 4
    }
    pub fn public_key_bytes(&self) -> usize {
        32 + 320 * self.k
    }
    pub fn private_key_bytes(&self) -> usize {
        128 + 32 * ((self.l + self.k) * self.eta_bits() + 13 * self.k)
    }
    pub fn signature_bytes(&self) -> usize {
        self.ctilde_bytes() + 32 * self.l * self.gamma1_bits() + self.omega + self.k
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MlDsaError {
    InvalidSeedLength,
    InvalidKeyLength,
    InvalidSignatureLength,
    ContextTooLong,
    RandomnessUnavailable,
}

fn md(a: i64) -> i64 {
    a.rem_euclid(Q)
}

fn pow_mod(mut b: i64, mut e: u64) -> i64 {
    let mut r = 1i64;
    b = md(b);
    while e > 0 {
        if e & 1 == 1 {
            r = r * b % Q;
        }
        b = b * b % Q;
        e >>= 1;
    }
    r
}

fn zetas() -> &'static [i64; 256] {
    use std::sync::OnceLock;
    static Z: OnceLock<[i64; 256]> = OnceLock::new();
    Z.get_or_init(|| {
        core::array::from_fn(|m| {
            let brv = (m as u8).reverse_bits() as u64;
            pow_mod(ZETA, brv)
        })
    })
}

fn ntt(w: &Poly) -> Poly {
    let z = zetas();
    let mut a = *w;
    let mut m = 0usize;
    let mut len = 128usize;
    while len >= 1 {
        let mut start = 0;
        while start < N {
            m += 1;
            let zeta = z[m];
            for j in start..start + len {
                let t = zeta * a[j + len] % Q;
                a[j + len] = md(a[j] - t);
                a[j] = md(a[j] + t);
            }
            start += 2 * len;
        }
        len /= 2;
    }
    a
}

fn inv_ntt(w: &Poly) -> Poly {
    let z = zetas();
    let mut a = *w;
    let mut m = 256usize;
    let mut len = 1usize;
    while len < N {
        let mut start = 0;
        while start < N {
            m -= 1;
            let zeta = md(-z[m]);
            for j in start..start + len {
                let t = a[j];
                a[j] = md(t + a[j + len]);
                a[j + len] = md(t - a[j + len]);
                a[j + len] = zeta * a[j + len] % Q;
            }
            start += 2 * len;
        }
        len *= 2;
    }
    const F: i64 = 8_347_681;
    for x in a.iter_mut() {
        *x = *x * F % Q;
    }
    a
}

fn pmul(a: &Poly, b: &Poly) -> Poly {
    core::array::from_fn(|i| a[i] * b[i] % Q)
}
fn padd(a: &Poly, b: &Poly) -> Poly {
    core::array::from_fn(|i| md(a[i] + b[i]))
}
fn psub(a: &Poly, b: &Poly) -> Poly {
    core::array::from_fn(|i| md(a[i] - b[i]))
}

fn centered(a: i64) -> i64 {
    let r = md(a);
    if r > Q / 2 {
        r - Q
    } else {
        r
    }
}

fn inf_norm(v: &[Poly]) -> i64 {
    v.iter()
        .flat_map(|p| p.iter())
        .map(|&c| centered(c).abs())
        .max()
        .unwrap_or(0)
}

fn h(parts: &[&[u8]], out: &mut [u8]) {
    let mut x = Shake256::new();
    for p in parts {
        x.absorb(p);
    }
    x.finalize();
    x.squeeze(out);
}

fn rej_ntt_poly(seed: &[u8]) -> Poly {
    let mut x = Shake128::new();
    x.absorb(seed);
    x.finalize();
    let mut a = [0i64; N];
    let mut j = 0;
    let mut buf = [0u8; 168];
    while j < N {
        x.squeeze(&mut buf);
        for c in buf.chunks_exact(3) {
            if j == N {
                break;
            }
            let v = c[0] as i64 | (c[1] as i64) << 8 | ((c[2] & 0x7f) as i64) << 16;
            if v < Q {
                a[j] = v;
                j += 1;
            }
        }
    }
    a
}

fn rej_bounded_poly(p: MlDsaParams, seed: &[u8]) -> Poly {
    let mut x = Shake256::new();
    x.absorb(seed);
    x.finalize();
    let mut a = [0i64; N];
    let mut j = 0;
    let mut buf = [0u8; 136];
    let coeff = |b: i64| -> Option<i64> {
        if p.eta == 2 {
            (b < 15).then(|| 2 - (b % 5))
        } else {
            (b < 9).then(|| 4 - b)
        }
    };
    while j < N {
        x.squeeze(&mut buf);
        for &z in buf.iter() {
            for nib in [(z & 0x0f) as i64, (z >> 4) as i64] {
                if j < N {
                    if let Some(c) = coeff(nib) {
                        a[j] = md(c);
                        j += 1;
                    }
                }
            }
        }
    }
    a
}

fn expand_a(p: MlDsaParams, rho: &[u8]) -> Vec<Vec<Poly>> {
    (0..p.k)
        .map(|r| {
            (0..p.l)
                .map(|s| {
                    let mut seed = rho.to_vec();
                    seed.push(s as u8);
                    seed.push(r as u8);
                    rej_ntt_poly(&seed)
                })
                .collect()
        })
        .collect()
}

fn expand_s(p: MlDsaParams, rho_prime: &[u8]) -> (Vec<Poly>, Vec<Poly>) {
    let poly = |r: usize| {
        let mut seed = rho_prime.to_vec();
        seed.extend_from_slice(&(r as u16).to_le_bytes());
        rej_bounded_poly(p, &seed)
    };
    (
        (0..p.l).map(poly).collect(),
        (p.l..p.l + p.k).map(poly).collect(),
    )
}

fn expand_mask(p: MlDsaParams, rho_pp: &[u8], kappa: usize) -> Vec<Poly> {
    let bits = p.gamma1_bits();
    (0..p.l)
        .map(|r| {
            let mut v = vec![0u8; 32 * bits];
            h(&[rho_pp, &((kappa + r) as u16).to_le_bytes()], &mut v);
            bit_unpack(&v, p.gamma1 - 1, p.gamma1, bits)
        })
        .collect()
}

fn sample_in_ball(p: MlDsaParams, ctilde: &[u8]) -> Poly {
    let mut x = Shake256::new();
    x.absorb(ctilde);
    x.finalize();
    let mut s = [0u8; 8];
    x.squeeze(&mut s);
    let signs = u64::from_le_bytes(s);
    let mut c = [0i64; N];
    let mut byte = [0u8; 1];
    for (k, i) in (N - p.tau..N).enumerate() {
        let j = loop {
            x.squeeze(&mut byte);
            if byte[0] as usize <= i {
                break byte[0] as usize;
            }
        };
        c[i] = c[j];
        c[j] = if (signs >> k) & 1 == 1 { Q - 1 } else { 1 };
    }
    c
}

fn power2round(r: i64) -> (i64, i64) {
    let rp = md(r);
    let half = 1i64 << (D - 1);
    let mut r0 = rp & ((1 << D) - 1);
    if r0 > half {
        r0 -= 1 << D;
    }
    ((rp - r0) >> D, r0)
}

fn decompose(p: MlDsaParams, r: i64) -> (i64, i64) {
    let rp = md(r);
    let two_g2 = 2 * p.gamma2;
    let mut r0 = rp % two_g2;
    if r0 > p.gamma2 {
        r0 -= two_g2;
    }
    if rp - r0 == Q - 1 {
        (0, r0 - 1)
    } else {
        ((rp - r0) / two_g2, r0)
    }
}

fn high_bits(p: MlDsaParams, r: i64) -> i64 {
    decompose(p, r).0
}
fn low_bits(p: MlDsaParams, r: i64) -> i64 {
    decompose(p, r).1
}

fn use_hint(p: MlDsaParams, hint: bool, r: i64) -> i64 {
    let m = (Q - 1) / (2 * p.gamma2);
    let (r1, r0) = decompose(p, r);
    if !hint {
        r1
    } else if r0 > 0 {
        (r1 + 1).rem_euclid(m)
    } else {
        (r1 - 1).rem_euclid(m)
    }
}

fn pack_bits(values: impl Iterator<Item = u64>, bits: usize, out: &mut Vec<u8>) {
    let mut acc: u128 = 0;
    let mut n = 0usize;
    for v in values {
        acc |= (v as u128) << n;
        n += bits;
        while n >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            n -= 8;
        }
    }
    if n > 0 {
        out.push(acc as u8);
    }
}

fn unpack_bits(bytes: &[u8], bits: usize, count: usize) -> Vec<u64> {
    let mut out = Vec::with_capacity(count);
    let mut acc: u128 = 0;
    let mut n = 0usize;
    let mut it = bytes.iter();
    while out.len() < count {
        while n < bits {
            acc |= (*it.next().unwrap_or(&0) as u128) << n;
            n += 8;
        }
        out.push((acc & ((1u128 << bits) - 1)) as u64);
        acc >>= bits;
        n -= bits;
    }
    out
}

fn bit_pack(w: &Poly, b: i64, bits: usize, out: &mut Vec<u8>) {
    pack_bits(w.iter().map(|&c| (b - centered(c)) as u64), bits, out);
}

fn bit_unpack(v: &[u8], _a: i64, b: i64, bits: usize) -> Poly {
    let raw = unpack_bits(v, bits, N);
    core::array::from_fn(|i| md(b - raw[i] as i64))
}

fn pk_encode(p: MlDsaParams, rho: &[u8], t1: &[Poly]) -> Vec<u8> {
    let mut out = rho.to_vec();
    for poly in t1 {
        pack_bits(poly.iter().map(|&c| c as u64), 10, &mut out);
    }
    debug_assert_eq!(out.len(), p.public_key_bytes());
    out
}

fn pk_decode(p: MlDsaParams, pk: &[u8]) -> (Vec<u8>, Vec<Poly>) {
    let rho = pk[..32].to_vec();
    let t1 = pk[32..]
        .chunks_exact(320)
        .take(p.k)
        .map(|c| {
            let v = unpack_bits(c, 10, N);
            core::array::from_fn(|i| v[i] as i64)
        })
        .collect();
    (rho, t1)
}

struct SecretKey {
    rho: Vec<u8>,
    key: Vec<u8>,
    tr: Vec<u8>,
    s1: Vec<Poly>,
    s2: Vec<Poly>,
    t0: Vec<Poly>,
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        for b in self.key.iter_mut().chain(self.tr.iter_mut()) {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        for poly in self
            .s1
            .iter_mut()
            .chain(self.s2.iter_mut())
            .chain(self.t0.iter_mut())
        {
            for c in poly.iter_mut() {
                unsafe { std::ptr::write_volatile(c, 0) };
            }
        }
    }
}

fn sk_encode(p: MlDsaParams, sk: &SecretKey) -> Vec<u8> {
    let mut out = Vec::with_capacity(p.private_key_bytes());
    out.extend_from_slice(&sk.rho);
    out.extend_from_slice(&sk.key);
    out.extend_from_slice(&sk.tr);
    for s in sk.s1.iter().chain(sk.s2.iter()) {
        bit_pack(s, p.eta, p.eta_bits(), &mut out);
    }
    for t in &sk.t0 {
        bit_pack(t, 1 << (D - 1), 13, &mut out);
    }
    out
}

fn sk_decode(p: MlDsaParams, sk: &[u8]) -> SecretKey {
    let eb = 32 * p.eta_bits();
    let mut off = 128;
    let mut take = |n: usize| {
        let s = &sk[off..off + n];
        off += n;
        s.to_vec()
    };
    let mut s1 = Vec::new();
    for _ in 0..p.l {
        s1.push(bit_unpack(&take(eb), p.eta, p.eta, p.eta_bits()));
    }
    let mut s2 = Vec::new();
    for _ in 0..p.k {
        s2.push(bit_unpack(&take(eb), p.eta, p.eta, p.eta_bits()));
    }
    let mut t0 = Vec::new();
    for _ in 0..p.k {
        t0.push(bit_unpack(
            &take(32 * 13),
            (1 << (D - 1)) - 1,
            1 << (D - 1),
            13,
        ));
    }
    SecretKey {
        rho: sk[..32].to_vec(),
        key: sk[32..64].to_vec(),
        tr: sk[64..128].to_vec(),
        s1,
        s2,
        t0,
    }
}

fn w1_encode(p: MlDsaParams, w1: &[Poly]) -> Vec<u8> {
    let mut out = Vec::new();
    for poly in w1 {
        pack_bits(poly.iter().map(|&c| c as u64), p.w1_bits(), &mut out);
    }
    out
}

fn sig_encode(p: MlDsaParams, ctilde: &[u8], z: &[Poly], hints: &[Vec<bool>]) -> Vec<u8> {
    let mut out = ctilde.to_vec();
    for poly in z {
        bit_pack(poly, p.gamma1, p.gamma1_bits(), &mut out);
    }
    let mut y = vec![0u8; p.omega + p.k];
    let mut index = 0usize;
    for (i, hint) in hints.iter().enumerate() {
        for (j, &bit) in hint.iter().enumerate() {
            if bit {
                y[index] = j as u8;
                index += 1;
            }
        }
        y[p.omega + i] = index as u8;
    }
    out.extend_from_slice(&y);
    out
}

fn sig_decode(p: MlDsaParams, sig: &[u8]) -> Option<(Vec<u8>, Vec<Poly>, Vec<Vec<bool>>)> {
    let cb = p.ctilde_bytes();
    let zb = 32 * p.gamma1_bits();
    let ctilde = sig[..cb].to_vec();
    let z = (0..p.l)
        .map(|i| {
            bit_unpack(
                &sig[cb + i * zb..cb + (i + 1) * zb],
                p.gamma1 - 1,
                p.gamma1,
                p.gamma1_bits(),
            )
        })
        .collect();
    let y = &sig[cb + p.l * zb..];
    let mut hints = vec![vec![false; N]; p.k];
    let mut index = 0usize;
    for (i, hint) in hints.iter_mut().enumerate() {
        let end = y[p.omega + i] as usize;
        if end < index || end > p.omega {
            return None;
        }
        let first = index;
        while index < end {
            if index > first && y[index - 1] >= y[index] {
                return None;
            }
            hint[y[index] as usize] = true;
            index += 1;
        }
    }
    if y[index..p.omega].iter().any(|&b| b != 0) {
        return None;
    }
    Some((ctilde, z, hints))
}

fn mat_vec_ntt(a: &[Vec<Poly>], v_ntt: &[Poly]) -> Vec<Poly> {
    a.iter()
        .map(|row| {
            row.iter()
                .zip(v_ntt)
                .fold([0i64; N], |acc, (x, y)| padd(&acc, &pmul(x, y)))
        })
        .collect()
}

fn keygen_internal(p: MlDsaParams, xi: &[u8]) -> (Vec<u8>, SecretKey) {
    let mut seed = [0u8; 128];
    h(&[xi, &[p.k as u8, p.l as u8]], &mut seed);
    let (rho, rho_prime, key) = (&seed[..32], &seed[32..96], &seed[96..128]);
    let a = expand_a(p, rho);
    let (s1, s2) = expand_s(p, rho_prime);
    let s1_ntt: Vec<Poly> = s1.iter().map(ntt).collect();
    let t: Vec<Poly> = mat_vec_ntt(&a, &s1_ntt)
        .iter()
        .zip(&s2)
        .map(|(x, e)| padd(&inv_ntt(x), e))
        .collect();
    let (t1, t0): (Vec<Poly>, Vec<Poly>) = t
        .iter()
        .map(|poly| {
            let pairs: Vec<(i64, i64)> = poly.iter().map(|&c| power2round(c)).collect();
            (
                core::array::from_fn(|i| pairs[i].0),
                core::array::from_fn(|i| md(pairs[i].1)),
            )
        })
        .unzip();
    let pk = pk_encode(p, rho, &t1);
    let mut tr = vec![0u8; 64];
    h(&[&pk], &mut tr);
    let sk = SecretKey {
        rho: rho.to_vec(),
        key: key.to_vec(),
        tr,
        s1,
        s2,
        t0,
    };
    for b in seed.iter_mut() {
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    (pk, sk)
}

fn sign_internal(p: MlDsaParams, sk: &SecretKey, m_prime: &[u8], rnd: &[u8; 32]) -> Vec<u8> {
    let a = expand_a(p, &sk.rho);
    let s1_ntt: Vec<Poly> = sk.s1.iter().map(ntt).collect();
    let s2_ntt: Vec<Poly> = sk.s2.iter().map(ntt).collect();
    let t0_ntt: Vec<Poly> = sk.t0.iter().map(ntt).collect();
    let mut mu = [0u8; 64];
    h(&[&sk.tr, m_prime], &mut mu);
    let mut rho_pp = [0u8; 64];
    h(&[&sk.key, rnd, &mu], &mut rho_pp);
    let mut kappa = 0usize;
    loop {
        let y = expand_mask(p, &rho_pp, kappa);
        kappa += p.l;
        let y_ntt: Vec<Poly> = y.iter().map(ntt).collect();
        let w: Vec<Poly> = mat_vec_ntt(&a, &y_ntt).iter().map(inv_ntt).collect();
        let w1: Vec<Poly> = w
            .iter()
            .map(|poly| core::array::from_fn(|i| high_bits(p, poly[i])))
            .collect();
        let mut ctilde = vec![0u8; p.ctilde_bytes()];
        h(&[&mu, &w1_encode(p, &w1)], &mut ctilde);
        let c_ntt = ntt(&sample_in_ball(p, &ctilde));
        let cs1: Vec<Poly> = s1_ntt.iter().map(|s| inv_ntt(&pmul(&c_ntt, s))).collect();
        let cs2: Vec<Poly> = s2_ntt.iter().map(|s| inv_ntt(&pmul(&c_ntt, s))).collect();
        let z: Vec<Poly> = y.iter().zip(&cs1).map(|(a, b)| padd(a, b)).collect();
        let w_cs2: Vec<Poly> = w.iter().zip(&cs2).map(|(a, b)| psub(a, b)).collect();
        let r0: Vec<Poly> = w_cs2
            .iter()
            .map(|poly| core::array::from_fn(|i| low_bits(p, poly[i])))
            .collect();
        if inf_norm(&z) >= p.gamma1 - p.beta || inf_norm(&r0) >= p.gamma2 - p.beta {
            continue;
        }
        let ct0: Vec<Poly> = t0_ntt.iter().map(|t| inv_ntt(&pmul(&c_ntt, t))).collect();
        if inf_norm(&ct0) >= p.gamma2 {
            continue;
        }

        let hints: Vec<Vec<bool>> = w_cs2
            .iter()
            .zip(&ct0)
            .map(|(r, t)| {
                (0..N)
                    .map(|i| high_bits(p, md(r[i] + t[i])) != high_bits(p, r[i]))
                    .collect()
            })
            .collect();
        if hints.iter().flatten().filter(|&&b| b).count() > p.omega {
            continue;
        }
        return sig_encode(p, &ctilde, &z, &hints);
    }
}

fn verify_internal(p: MlDsaParams, pk: &[u8], m_prime: &[u8], sig: &[u8]) -> bool {
    let (rho, t1) = pk_decode(p, pk);
    let Some((ctilde, z, hints)) = sig_decode(p, sig) else {
        return false;
    };
    if inf_norm(&z) >= p.gamma1 - p.beta {
        return false;
    }
    let a = expand_a(p, &rho);
    let mut tr = [0u8; 64];
    h(&[pk], &mut tr);
    let mut mu = [0u8; 64];
    h(&[&tr, m_prime], &mut mu);
    let c_ntt = ntt(&sample_in_ball(p, &ctilde));
    let z_ntt: Vec<Poly> = z.iter().map(ntt).collect();
    let az = mat_vec_ntt(&a, &z_ntt);
    let w_approx: Vec<Poly> = az
        .iter()
        .zip(&t1)
        .map(|(azi, t)| {
            let t_scaled: Poly = core::array::from_fn(|i| t[i] << D);
            inv_ntt(&psub(azi, &pmul(&c_ntt, &ntt(&t_scaled))))
        })
        .collect();
    let w1: Vec<Poly> = w_approx
        .iter()
        .zip(&hints)
        .map(|(w, hint)| core::array::from_fn(|i| use_hint(p, hint[i], w[i])))
        .collect();
    let mut ctilde2 = vec![0u8; p.ctilde_bytes()];
    h(&[&mu, &w1_encode(p, &w1)], &mut ctilde2);
    ctilde == ctilde2
}

fn pure_message(ctx: &[u8], msg: &[u8]) -> Result<Vec<u8>, MlDsaError> {
    if ctx.len() > 255 {
        return Err(MlDsaError::ContextTooLong);
    }
    let mut m = vec![0u8, ctx.len() as u8];
    m.extend_from_slice(ctx);
    m.extend_from_slice(msg);
    Ok(m)
}

pub fn mldsa_keygen(p: MlDsaParams, seed: &[u8]) -> Result<(Vec<u8>, Vec<u8>), MlDsaError> {
    if seed.len() != ML_DSA_SEED_BYTES {
        return Err(MlDsaError::InvalidSeedLength);
    }
    let (pk, sk) = keygen_internal(p, seed);
    Ok((pk, sk_encode(p, &sk)))
}

pub fn mldsa_sign(
    p: MlDsaParams,
    private_key: &[u8],
    msg: &[u8],
    ctx: &[u8],
    rnd: Option<[u8; 32]>,
) -> Result<Vec<u8>, MlDsaError> {
    if private_key.len() != p.private_key_bytes() {
        return Err(MlDsaError::InvalidKeyLength);
    }
    let m_prime = pure_message(ctx, msg)?;
    let rnd = match rnd {
        Some(r) => r,
        None => {
            let mut r = [0u8; 32];
            crate::get_random_values(&mut r).map_err(|_| MlDsaError::RandomnessUnavailable)?;
            r
        }
    };
    let sk = sk_decode(p, private_key);
    Ok(sign_internal(p, &sk, &m_prime, &rnd))
}

pub fn mldsa_public_key_from_private(p: MlDsaParams, private_key: &[u8]) -> Option<Vec<u8>> {
    if private_key.len() != p.private_key_bytes() {
        return None;
    }
    let sk = sk_decode(p, private_key);
    let a = expand_a(p, &sk.rho);
    let s1_ntt: Vec<Poly> = sk.s1.iter().map(ntt).collect();
    let t1: Vec<Poly> = mat_vec_ntt(&a, &s1_ntt)
        .iter()
        .zip(&sk.s2)
        .map(|(x, e)| {
            let t = padd(&inv_ntt(x), e);
            core::array::from_fn(|i| power2round(t[i]).0)
        })
        .collect();
    let pk = pk_encode(p, &sk.rho, &t1);
    let mut tr = [0u8; 64];
    h(&[&pk], &mut tr);
    (tr[..] == sk.tr[..]).then_some(pk)
}

pub fn mldsa_verify(p: MlDsaParams, public_key: &[u8], msg: &[u8], ctx: &[u8], sig: &[u8]) -> bool {
    if public_key.len() != p.public_key_bytes() || sig.len() != p.signature_bytes() {
        return false;
    }
    match pure_message(ctx, msg) {
        Ok(m_prime) => verify_internal(p, public_key, &m_prime, sig),
        Err(_) => false,
    }
}

#[cfg(test)]
mod fips204_tests {
    use super::*;
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    fn params(name: &str) -> MlDsaParams {
        match name {
            "ml-dsa-44" => ML_DSA_44,
            "ml-dsa-65" => ML_DSA_65,
            _ => ML_DSA_87,
        }
    }
    fn vectors() -> Vec<(MlDsaParams, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>)> {
        include_str!("testdata/mldsa_node_v26.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('|').collect();
                (
                    params(f[0]),
                    unhex(f[1]),
                    unhex(f[2]),
                    f[3].as_bytes().to_vec(),
                    f[4].as_bytes().to_vec(),
                    unhex(f[5]),
                )
            })
            .collect()
    }

    #[test]
    fn sizes_match_fips204_table2() {
        for (p, pk, sk, sig) in [
            (ML_DSA_44, 1312, 2560, 2420),
            (ML_DSA_65, 1952, 4032, 3309),
            (ML_DSA_87, 2592, 4896, 4627),
        ] {
            assert_eq!(
                (
                    p.public_key_bytes(),
                    p.private_key_bytes(),
                    p.signature_bytes()
                ),
                (pk, sk, sig)
            );
        }
    }

    #[test]
    fn node_v26_keygen_and_signature_interop() {
        for (p, seed, node_pk, msg, ctx, node_sig) in vectors() {
            let (pk, sk) = mldsa_keygen(p, &seed).unwrap();
            assert_eq!(pk, node_pk, "{p:?} public key differs from Node");
            assert!(
                mldsa_verify(p, &pk, &msg, &ctx, &node_sig),
                "{p:?} Node signature rejected"
            );
            assert!(!mldsa_verify(p, &pk, &msg, b"other-context", &node_sig));
            let mut bad_msg = msg.clone();
            bad_msg.push(1);
            assert!(!mldsa_verify(p, &pk, &bad_msg, &ctx, &node_sig));
            let ours = mldsa_sign(p, &sk, &msg, &ctx, None).unwrap();
            assert_eq!(ours.len(), p.signature_bytes());
            assert!(mldsa_verify(p, &pk, &msg, &ctx, &ours));
            assert_eq!(
                mldsa_public_key_from_private(p, &sk).as_deref(),
                Some(&pk[..])
            );
            let det = mldsa_sign(p, &sk, &msg, &ctx, Some([0u8; 32])).unwrap();
            assert_eq!(
                det,
                mldsa_sign(p, &sk, &msg, &ctx, Some([0u8; 32])).unwrap()
            );
            let mut tampered = node_sig.clone();
            tampered[10] ^= 1;
            assert!(!mldsa_verify(p, &pk, &msg, &ctx, &tampered));
        }
    }
}
