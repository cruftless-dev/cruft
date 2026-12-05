
pub fn cmac(
    block_len: usize,
    encrypt: &dyn Fn(&[u8]) -> Vec<u8>,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let rb = match block_len {
        16 => 0x87u8,
        8 => 0x1bu8,
        _ => return Err("CMAC: unsupported block size".into()),
    };
    let dbl = |b: &[u8]| -> Vec<u8> {
        let mut out = vec![0u8; block_len];
        let mut carry = 0u8;
        for i in (0..block_len).rev() {
            out[i] = (b[i] << 1) | carry;
            carry = b[i] >> 7;
        }
        if carry == 1 {
            out[block_len - 1] ^= rb;
        }
        out
    };
    let l = encrypt(&vec![0u8; block_len]);
    let k1 = dbl(&l);
    let k2 = dbl(&k1);
    let n = if data.is_empty() {
        1
    } else {
        data.len().div_ceil(block_len)
    };
    let complete = !data.is_empty() && data.len() % block_len == 0;
    let mut last = vec![0u8; block_len];
    let tail = &data[(n - 1) * block_len..];
    if complete {
        for i in 0..block_len {
            last[i] = tail[i] ^ k1[i];
        }
    } else {
        last[..tail.len()].copy_from_slice(tail);
        last[tail.len()] = 0x80;
        for i in 0..block_len {
            last[i] ^= k2[i];
        }
    }
    let mut x = vec![0u8; block_len];
    for blk in 0..n - 1 {
        for i in 0..block_len {
            x[i] ^= data[blk * block_len + i];
        }
        x = encrypt(&x);
    }
    for i in 0..block_len {
        x[i] ^= last[i];
    }
    Ok(encrypt(&x))
}

pub fn siphash24(key: &[u8], data: &[u8], out_len: usize) -> Result<Vec<u8>, String> {
    if key.len() != 16 {
        return Err("SipHash: key must be 16 bytes".into());
    }
    if out_len != 8 && out_len != 16 {
        return Err("SipHash: output length must be 8 or 16".into());
    }
    let k0 = u64::from_le_bytes(key[..8].try_into().unwrap());
    let k1 = u64::from_le_bytes(key[8..].try_into().unwrap());
    let mut v = [
        k0 ^ 0x736f6d6570736575,
        k1 ^ 0x646f72616e646f6d,
        k0 ^ 0x6c7967656e657261,
        k1 ^ 0x7465646279746573,
    ];
    if out_len == 16 {
        v[1] ^= 0xee;
    }
    fn round(v: &mut [u64; 4]) {
        v[0] = v[0].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(13) ^ v[0];
        v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(16) ^ v[2];
        v[0] = v[0].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(21) ^ v[0];
        v[2] = v[2].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(17) ^ v[2];
        v[2] = v[2].rotate_left(32);
    }
    let full = data.len() / 8;
    for i in 0..full {
        let m = u64::from_le_bytes(data[i * 8..i * 8 + 8].try_into().unwrap());
        v[3] ^= m;
        round(&mut v);
        round(&mut v);
        v[0] ^= m;
    }
    let mut last = [0u8; 8];
    let rest = &data[full * 8..];
    last[..rest.len()].copy_from_slice(rest);
    last[7] = data.len() as u8;
    let b = u64::from_le_bytes(last);
    v[3] ^= b;
    round(&mut v);
    round(&mut v);
    v[0] ^= b;
    v[2] ^= if out_len == 16 { 0xee } else { 0xff };
    for _ in 0..4 {
        round(&mut v);
    }
    let mut out = (v[0] ^ v[1] ^ v[2] ^ v[3]).to_le_bytes().to_vec();
    if out_len == 16 {
        v[1] ^= 0xdd;
        for _ in 0..4 {
            round(&mut v);
        }
        out.extend_from_slice(&(v[0] ^ v[1] ^ v[2] ^ v[3]).to_le_bytes());
    }
    Ok(out)
}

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

fn padded(field: &[u8], len: usize, what: &str) -> Result<Vec<u8>, String> {
    if field.len() > len {
        return Err(format!("BLAKE2: {what} longer than {len} bytes"));
    }
    let mut v = field.to_vec();
    v.resize(len, 0);
    Ok(v)
}

pub fn blake2b_mac(
    key: &[u8],
    salt: &[u8],
    personal: &[u8],
    out_len: usize,
    data: &[u8],
) -> Result<Vec<u8>, String> {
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
    if key.is_empty() || key.len() > 64 {
        return Err("BLAKE2b: invalid key length".into());
    }
    if out_len == 0 || out_len > 64 {
        return Err("BLAKE2b: invalid output length".into());
    }
    let mut param = [0u8; 64];
    param[0] = out_len as u8;
    param[1] = key.len() as u8;
    param[2] = 1;
    param[3] = 1;
    param[32..48].copy_from_slice(&padded(salt, 16, "salt")?);
    param[48..64].copy_from_slice(&padded(personal, 16, "personalization")?);
    let mut h = IV;
    for i in 0..8 {
        h[i] ^= u64::from_le_bytes(param[i * 8..i * 8 + 8].try_into().unwrap());
    }
    let mut input = key.to_vec();
    input.resize(128, 0);
    input.extend_from_slice(data);
    let blocks = input.len().div_ceil(128);
    let mut counter: u128 = 0;
    for b in 0..blocks {
        let chunk = &input[b * 128..((b + 1) * 128).min(input.len())];
        let mut block = [0u8; 128];
        block[..chunk.len()].copy_from_slice(chunk);
        counter += chunk.len() as u128;
        let last = b == blocks - 1;
        let m: Vec<u64> = (0..16)
            .map(|i| u64::from_le_bytes(block[i * 8..i * 8 + 8].try_into().unwrap()))
            .collect();
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= counter as u64;
        v[13] ^= (counter >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        for r in 0..12 {
            let s = &SIGMA[r % 10];
            let mut g = |a: usize, b: usize, c: usize, d: usize, x: u64, y: u64| {
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
                v[d] = (v[d] ^ v[a]).rotate_right(32);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(24);
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
                v[d] = (v[d] ^ v[a]).rotate_right(16);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(63);
            };
            g(0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
    }
    let mut out: Vec<u8> = h.iter().flat_map(|w| w.to_le_bytes()).collect();
    out.truncate(out_len);
    Ok(out)
}

pub fn blake2s_mac(
    key: &[u8],
    salt: &[u8],
    personal: &[u8],
    out_len: usize,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    const IV: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    if key.is_empty() || key.len() > 32 {
        return Err("BLAKE2s: invalid key length".into());
    }
    if out_len == 0 || out_len > 32 {
        return Err("BLAKE2s: invalid output length".into());
    }
    let mut param = [0u8; 32];
    param[0] = out_len as u8;
    param[1] = key.len() as u8;
    param[2] = 1;
    param[3] = 1;
    param[16..24].copy_from_slice(&padded(salt, 8, "salt")?);
    param[24..32].copy_from_slice(&padded(personal, 8, "personalization")?);
    let mut h = IV;
    for i in 0..8 {
        h[i] ^= u32::from_le_bytes(param[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let mut input = key.to_vec();
    input.resize(64, 0);
    input.extend_from_slice(data);
    let blocks = input.len().div_ceil(64);
    let mut counter: u64 = 0;
    for b in 0..blocks {
        let chunk = &input[b * 64..((b + 1) * 64).min(input.len())];
        let mut block = [0u8; 64];
        block[..chunk.len()].copy_from_slice(chunk);
        counter += chunk.len() as u64;
        let last = b == blocks - 1;
        let m: Vec<u32> = (0..16)
            .map(|i| u32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().unwrap()))
            .collect();
        let mut v = [0u32; 16];
        v[..8].copy_from_slice(&h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= counter as u32;
        v[13] ^= (counter >> 32) as u32;
        if last {
            v[14] = !v[14];
        }
        for s in SIGMA.iter() {
            let mut g = |a: usize, b: usize, c: usize, d: usize, x: u32, y: u32| {
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
                v[d] = (v[d] ^ v[a]).rotate_right(16);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(12);
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
                v[d] = (v[d] ^ v[a]).rotate_right(8);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(7);
            };
            g(0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
    }
    let mut out: Vec<u8> = h.iter().flat_map(|w| w.to_le_bytes()).collect();
    out.truncate(out_len);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hx(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn rfc4493_aes128_cmac() {
        let key = hx("2b7e151628aed2a6abf7158809cf4f3c");
        let enc =
            |b: &[u8]| crate::aes_encrypt_block_with_key(&key, b.try_into().unwrap()).to_vec();
        assert_eq!(
            cmac(16, &enc, &[]).unwrap(),
            hx("bb1d6929e95937287fa37d129b756746")
        );
        let m = hx("6bc1bee22e409f96e93d7e117393172a");
        assert_eq!(
            cmac(16, &enc, &m).unwrap(),
            hx("070a16b46b4d4144f79bdd9dd04a287c")
        );
        let m40 =
            hx("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411");
        assert_eq!(
            cmac(16, &enc, &m40).unwrap(),
            hx("dfa66747de9ae63030ca32611497c827")
        );
    }

    #[test]
    fn siphash_reference_vectors() {
        let key: Vec<u8> = (0u8..16).collect();
        assert_eq!(siphash24(&key, &[], 8).unwrap(), hx("310e0edd47db6f72"));
        let m: Vec<u8> = (0u8..15).collect();
        assert_eq!(siphash24(&key, &m, 8).unwrap(), hx("e545be4961ca29a1"));

        assert_eq!(
            siphash24(&key, &[], 16).unwrap(),
            hx("a3817f04ba25a8e66df67214c7550293")
        );
    }

    #[test]
    fn blake2_rfc7693_appendix_and_node_vectors() {

        let key = hx("000102030405060708090a0b0c0d0e0f");
        assert_eq!(
            blake2b_mac(&key, &key, &[], 32, b"abc").unwrap(),
            hx("6e583b101a126f2d1fb6d1fff9834f3a0d0e23c17b902cca4f1a0d7abfb327fa")
        );
        assert_eq!(
            blake2s_mac(&key, &key[..8], &[], 16, b"abc").unwrap(),
            hx("18adff242af55a56c7b7646df6c3d9ba")
        );
    }
}
