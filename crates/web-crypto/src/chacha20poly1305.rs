
pub fn chacha20_block(key: &[u8; 32], nonce: &[u8; 12], counter: u32) -> [u8; 64] {
    #[inline]
    fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(7);
    }
    let mut state = [0u32; 16];
    state[0] = 0x6170_7865;
    state[1] = 0x3320_646e;
    state[2] = 0x7962_2d32;
    state[3] = 0x6b20_6574;
    for i in 0..8 {
        state[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    state[12] = counter;
    for i in 0..3 {
        state[13 + i] = u32::from_le_bytes(nonce[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let mut w = state;
    for _ in 0..10 {
        qr(&mut w, 0, 4, 8, 12);
        qr(&mut w, 1, 5, 9, 13);
        qr(&mut w, 2, 6, 10, 14);
        qr(&mut w, 3, 7, 11, 15);
        qr(&mut w, 0, 5, 10, 15);
        qr(&mut w, 1, 6, 11, 12);
        qr(&mut w, 2, 7, 8, 13);
        qr(&mut w, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        let v = w[i].wrapping_add(state[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

pub fn chacha20_xor(key: &[u8; 32], nonce: &[u8; 12], counter0: u32, data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let mut counter = counter0;
    for chunk in out.chunks_mut(64) {
        let ks = chacha20_block(key, nonce, counter);
        for (b, k) in chunk.iter_mut().zip(ks.iter()) {
            *b ^= *k;
        }
        counter = counter.wrapping_add(1);
    }
    out
}

pub fn poly1305(msg: &[u8], otk: &[u8; 32]) -> [u8; 16] {
    use crate::BigUInt;

    let mut p_be = [0xffu8; 17];
    p_be[0] = 0x03;
    p_be[16] = 0xfb;
    let p = BigUInt::from_be_bytes(&p_be);

    let mut rb = [0u8; 16];
    rb.copy_from_slice(&otk[0..16]);
    rb[3] &= 15;
    rb[7] &= 15;
    rb[11] &= 15;
    rb[15] &= 15;
    rb[4] &= 252;
    rb[8] &= 252;
    rb[12] &= 252;
    rb.reverse();
    let r = BigUInt::from_be_bytes(&rb);
    let mut sb = [0u8; 16];
    sb.copy_from_slice(&otk[16..32]);
    sb.reverse();
    let s = BigUInt::from_be_bytes(&sb);
    let mut acc = BigUInt::zero();
    for chunk in msg.chunks(16) {

        let mut blk = chunk.to_vec();
        blk.push(0x01);
        blk.reverse();
        let n = BigUInt::from_be_bytes(&blk);
        acc = acc.add(&n).modulo(&p);
        acc = acc.mul(&r).modulo(&p);
    }
    acc = acc.add(&s);

    let be = acc.to_be_bytes(32);
    let mut tag = [0u8; 16];
    tag.copy_from_slice(&be[16..32]);
    tag.reverse();
    tag
}

pub fn chacha20_poly1305_seal(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    pt: &[u8],
) -> (Vec<u8>, [u8; 16]) {
    let otk_block = chacha20_block(key, nonce, 0);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&otk_block[0..32]);
    let ct = chacha20_xor(key, nonce, 1, pt);
    let tag = poly1305(&aead_mac_data(aad, &ct), &otk);
    (ct, tag)
}

pub fn chacha20_poly1305_open(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ct: &[u8],
    tag: &[u8],
) -> Option<Vec<u8>> {
    let otk_block = chacha20_block(key, nonce, 0);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&otk_block[0..32]);
    let expected = poly1305(&aead_mac_data(aad, ct), &otk);

    if !(1..=16).contains(&tag.len()) {
        return None;
    }

    let diff = expected[..tag.len()]
        .iter()
        .zip(tag)
        .fold(0u8, |d, (a, b)| d | (a ^ b));
    if diff != 0 {
        return None;
    }
    Some(chacha20_xor(key, nonce, 1, ct))
}

fn aead_mac_data(aad: &[u8], ct: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(aad.len() + ct.len() + 32);
    m.extend_from_slice(aad);
    while m.len() % 16 != 0 {
        m.push(0);
    }
    m.extend_from_slice(ct);
    while m.len() % 16 != 0 {
        m.push(0);
    }
    m.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    m.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    m
}

#[cfg(test)]
mod rfc8439_tests {
    use super::*;
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn chacha20_block_rfc8439_2_3_2() {
        let key: [u8; 32] = core::array::from_fn(|i| i as u8);
        let nonce: [u8; 12] = unhex("000000090000004a00000000").try_into().unwrap();
        let out = chacha20_block(&key, &nonce, 1);
        assert_eq!(&hex(&out)[..32], "10f1e7e4d13b5915500fdd1fa32071c4");
    }

    #[test]
    fn poly1305_rfc8439_2_5_2() {
        let key: [u8; 32] =
            unhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b")
                .try_into()
                .unwrap();
        let tag = poly1305(b"Cryptographic Forum Research Group", &key);
        assert_eq!(hex(&tag), "a8061dc1305136c6c22b8baf0c0127a9");
    }

    #[test]
    fn aead_rfc8439_2_8_2() {
        let key: [u8; 32] = core::array::from_fn(|i| 0x80 + i as u8);
        let nonce: [u8; 12] = unhex("070000004041424344454647").try_into().unwrap();
        let aad = unhex("50515253c0c1c2c3c4c5c6c7");
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let (ct, tag) = chacha20_poly1305_seal(&key, &nonce, &aad, pt);
        assert_eq!(hex(&tag), "1ae10b594f09e26a7e902ecbd0600691");
        assert_eq!(&hex(&ct)[..32], "d31a8d34648e60db7b86afbc53ef7ec2");
        assert_eq!(
            chacha20_poly1305_open(&key, &nonce, &aad, &ct, &tag).as_deref(),
            Some(&pt[..])
        );
        let mut bad = tag;
        bad[0] ^= 1;
        assert!(chacha20_poly1305_open(&key, &nonce, &aad, &ct, &bad).is_none());
    }
}
