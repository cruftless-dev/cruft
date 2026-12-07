
use crate::{aes_encrypt_block, aes_key_expansion};

type Block = [u8; 16];

fn check(key: &[u8], nonce: &[u8], tag_len: usize, msg_len: usize) -> Result<usize, String> {
    if !matches!(key.len(), 16 | 24 | 32) {
        return Err("AES-CCM key must be 16, 24, or 32 bytes".into());
    }
    if !(7..=13).contains(&nonce.len()) {
        return Err("AES-CCM nonce must be 7..=13 bytes".into());
    }
    if !(4..=16).contains(&tag_len) || tag_len % 2 != 0 {
        return Err("AES-CCM tag length must be one of 4, 6, ..., 16".into());
    }
    let l = 15 - nonce.len();
    if l < 8 && (msg_len as u128) >= (1u128 << (8 * l)) {
        return Err("AES-CCM message too long for this nonce length".into());
    }
    Ok(l)
}

fn tag_block(w: &[u32], nonce: &[u8], l: usize, aad: &[u8], msg: &[u8], tag_len: usize) -> Block {
    let mut b0 = [0u8; 16];
    b0[0] = (if aad.is_empty() { 0 } else { 0x40 })
        | ((((tag_len - 2) / 2) as u8) << 3)
        | (l as u8 - 1);
    b0[1..1 + nonce.len()].copy_from_slice(nonce);
    let len = (msg.len() as u64).to_be_bytes();
    b0[16 - l..].copy_from_slice(&len[8 - l.min(8)..][..l.min(8)]);
    let mut x = aes_encrypt_block(&b0, w);
    let mut absorb = |data: &[u8], x: &mut Block| {
        for chunk in data.chunks(16) {
            for (i, b) in chunk.iter().enumerate() {
                x[i] ^= b;
            }
            *x = aes_encrypt_block(x, w);
        }
    };
    if !aad.is_empty() {
        let a = aad.len() as u64;
        let mut enc = if a < 0xFF00 {
            (a as u16).to_be_bytes().to_vec()
        } else if a <= u32::MAX as u64 {
            let mut v = vec![0xFF, 0xFE];
            v.extend_from_slice(&(a as u32).to_be_bytes());
            v
        } else {
            let mut v = vec![0xFF, 0xFF];
            v.extend_from_slice(&a.to_be_bytes());
            v
        };
        enc.extend_from_slice(aad);
        absorb(&enc, &mut x);
    }
    absorb(msg, &mut x);
    let s0 = aes_encrypt_block(&counter_block(nonce, l, 0), w);
    core::array::from_fn(|i| x[i] ^ s0[i])
}

fn counter_block(nonce: &[u8], l: usize, i: u64) -> Block {
    let mut a = [0u8; 16];
    a[0] = l as u8 - 1;
    a[1..1 + nonce.len()].copy_from_slice(nonce);
    let c = i.to_be_bytes();
    let n = l.min(8);
    a[16 - n..].copy_from_slice(&c[8 - n..]);
    a
}

fn ctr(w: &[u32], nonce: &[u8], l: usize, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (i, chunk) in data.chunks(16).enumerate() {
        let s = aes_encrypt_block(&counter_block(nonce, l, i as u64 + 1), w);
        out.extend(chunk.iter().zip(s.iter()).map(|(a, b)| a ^ b));
    }
    out
}

pub fn aes_ccm_encrypt(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    plaintext: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let l = check(key, nonce, tag_len, plaintext.len())?;
    let w = aes_key_expansion(key);
    let tag = tag_block(&w, nonce, l, aad, plaintext, tag_len);
    Ok((ctr(&w, nonce, l, plaintext), tag[..tag_len].to_vec()))
}

pub fn aes_ccm_decrypt(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8],
) -> Option<Vec<u8>> {
    let l = check(key, nonce, tag.len(), ciphertext.len()).ok()?;
    let w = aes_key_expansion(key);
    let mut pt = ctr(&w, nonce, l, ciphertext);
    let expected = tag_block(&w, nonce, l, aad, &pt, tag.len());
    let diff = expected[..tag.len()]
        .iter()
        .zip(tag)
        .fold(0u8, |d, (a, b)| d | (a ^ b));
    if diff != 0 {
        for b in pt.iter_mut() {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        return None;
    }
    Some(pt)
}

#[cfg(test)]
mod rfc3610_tests {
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
    fn pat(n: usize, x: usize) -> Vec<u8> {
        (0..n).map(|i| ((i * 11 + x) % 256) as u8).collect()
    }

    #[test]
    fn rfc3610_packet_vector_1() {
        let key = unhex("c0c1c2c3c4c5c6c7c8c9cacbcccdcecf");
        let nonce = unhex("00000003020100a0a1a2a3a4a5");
        let aad = unhex("0001020304050607");
        let pt = unhex("08090a0b0c0d0e0f101112131415161718191a1b1c1d1e");
        let (ct, tag) = aes_ccm_encrypt(&key, &nonce, &aad, &pt, 8).unwrap();
        assert_eq!(hex(&ct), "588c979a61c663d2f066d0c2c0f989806d5f6b61dac384");
        assert_eq!(hex(&tag), "17e8d12cfdf926e0");
        assert_eq!(aes_ccm_decrypt(&key, &nonce, &aad, &ct, &tag).unwrap(), pt);
    }

    #[test]
    fn node_v26_oracle_vectors() {
        for line in include_str!("testdata/ccm_node_v26.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
        {
            let f: Vec<&str> = line.split('|').collect();
            let n: Vec<usize> = f[..5].iter().map(|x| x.parse().unwrap()).collect();
            let (key, nonce, aad, pt) = (pat(n[0], 1), pat(n[1], 2), pat(n[4], 3), pat(n[3], 4));
            let (ct, tag) = aes_ccm_encrypt(&key, &nonce, &aad, &pt, n[2]).unwrap();
            assert_eq!(
                (hex(&ct), hex(&tag)),
                (f[5].to_string(), f[6].to_string()),
                "{line}"
            );
            assert_eq!(
                aes_ccm_decrypt(&key, &nonce, &aad, &ct, &tag).as_deref(),
                Some(&pt[..])
            );
            let mut bad = tag.clone();
            bad[0] ^= 1;
            assert!(aes_ccm_decrypt(&key, &nonce, &aad, &ct, &bad).is_none());
        }
    }

    #[test]
    fn parameter_checks() {
        let k = [0u8; 16];
        assert!(aes_ccm_encrypt(&k, &[0; 6], b"", b"", 8).is_err());
        assert!(aes_ccm_encrypt(&k, &[0; 14], b"", b"", 8).is_err());
        assert!(aes_ccm_encrypt(&k, &[0; 12], b"", b"", 5).is_err());
        assert!(aes_ccm_encrypt(&k, &[0; 12], b"", b"", 18).is_err());

        assert!(aes_ccm_encrypt(&k, &[0; 13], b"", &vec![0; 65536], 8).is_err());
    }
}
