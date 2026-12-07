
use crate::{aes_decrypt_block, aes_encrypt_block, aes_key_expansion};

type Block = [u8; 16];

fn xor(a: &Block, b: &Block) -> Block {
    core::array::from_fn(|i| a[i] ^ b[i])
}

fn double(s: &Block) -> Block {
    let mut out = [0u8; 16];
    let carry = s[0] >> 7;
    for i in 0..15 {
        out[i] = (s[i] << 1) | (s[i + 1] >> 7);
    }
    out[15] = (s[15] << 1) ^ (0x87 * carry);
    out
}

struct Ocb {
    w: crate::SecretWords,
    l_star: Block,
    l_dollar: Block,
    l: Vec<Block>,
}

impl Ocb {
    fn new(key: &[u8]) -> Self {
        let w = aes_key_expansion(key);
        let l_star = aes_encrypt_block(&[0u8; 16], &w);
        let l_dollar = double(&l_star);
        let mut l = vec![double(&l_dollar)];
        for _ in 1..64 {
            let next = double(l.last().unwrap());
            l.push(next);
        }
        Ocb {
            w,
            l_star,
            l_dollar,
            l,
        }
    }

    fn enc(&self, b: &Block) -> Block {
        aes_encrypt_block(b, &self.w)
    }

    fn dec(&self, b: &Block) -> Block {
        aes_decrypt_block(b, &self.w)
    }

    fn l_ntz(&self, i: usize) -> &Block {
        &self.l[i.trailing_zeros() as usize]
    }

    fn hash(&self, aad: &[u8]) -> Block {
        let mut sum = [0u8; 16];
        let mut offset = [0u8; 16];
        let full = aad.len() / 16;
        for i in 0..full {
            offset = xor(&offset, self.l_ntz(i + 1));
            let a: Block = aad[i * 16..i * 16 + 16].try_into().unwrap();
            sum = xor(&sum, &self.enc(&xor(&a, &offset)));
        }
        let rest = &aad[full * 16..];
        if !rest.is_empty() {
            offset = xor(&offset, &self.l_star);
            let mut padded = [0u8; 16];
            padded[..rest.len()].copy_from_slice(rest);
            padded[rest.len()] = 0x80;
            sum = xor(&sum, &self.enc(&xor(&padded, &offset)));
        }
        sum
    }

    fn initial_offset(&self, nonce: &[u8], tag_len: usize) -> Block {

        let mut n = [0u8; 16];
        n[16 - nonce.len()..].copy_from_slice(nonce);
        n[15 - nonce.len()] |= 0x01;
        n[0] |= (((tag_len * 8) % 128) as u8) << 1;
        let bottom = (n[15] & 0x3F) as usize;
        let mut top = n;
        top[15] &= 0xC0;
        let ktop = self.enc(&top);
        let mut stretch = [0u8; 24];
        stretch[..16].copy_from_slice(&ktop);
        for i in 0..8 {
            stretch[16 + i] = ktop[i] ^ ktop[i + 1];
        }

        let (byte_shift, bit_shift) = (bottom / 8, bottom % 8);
        core::array::from_fn(|i| {
            let hi = stretch[i + byte_shift] << bit_shift;
            let lo = if bit_shift == 0 {
                0
            } else {
                stretch[i + byte_shift + 1] >> (8 - bit_shift)
            };
            hi | lo
        })
    }

    fn crypt(
        &self,
        nonce: &[u8],
        aad: &[u8],
        input: &[u8],
        tag_len: usize,
        encrypt: bool,
    ) -> (Vec<u8>, Block) {
        let mut offset = self.initial_offset(nonce, tag_len);
        let mut checksum = [0u8; 16];
        let mut out = Vec::with_capacity(input.len());
        let full = input.len() / 16;
        for i in 0..full {
            offset = xor(&offset, self.l_ntz(i + 1));
            let blk: Block = input[i * 16..i * 16 + 16].try_into().unwrap();
            let res = if encrypt {
                checksum = xor(&checksum, &blk);
                xor(&offset, &self.enc(&xor(&blk, &offset)))
            } else {
                let p = xor(&offset, &self.dec(&xor(&blk, &offset)));
                checksum = xor(&checksum, &p);
                p
            };
            out.extend_from_slice(&res);
        }
        let rest = &input[full * 16..];
        if !rest.is_empty() {
            offset = xor(&offset, &self.l_star);
            let pad = self.enc(&offset);
            let part: Vec<u8> = rest.iter().zip(pad.iter()).map(|(a, b)| a ^ b).collect();
            let plain = if encrypt { rest } else { &part[..] };
            let mut padded = [0u8; 16];
            padded[..plain.len()].copy_from_slice(plain);
            padded[plain.len()] = 0x80;
            checksum = xor(&checksum, &padded);
            out.extend_from_slice(&part);
        }
        let tag = xor(
            &self.enc(&xor(&xor(&checksum, &offset), &self.l_dollar)),
            &self.hash(aad),
        );
        (out, tag)
    }
}

fn check_params(key: &[u8], nonce: &[u8], tag_len: usize) -> Result<(), String> {
    if !matches!(key.len(), 16 | 24 | 32) {
        return Err("AES-OCB key must be 16, 24, or 32 bytes".into());
    }
    if nonce.is_empty() || nonce.len() > 15 {
        return Err("AES-OCB nonce must be 1..=15 bytes".into());
    }
    if tag_len == 0 || tag_len > 16 {
        return Err("AES-OCB tag must be 1..=16 bytes".into());
    }
    Ok(())
}

pub fn aes_ocb_encrypt(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    plaintext: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    check_params(key, nonce, tag_len)?;
    let (ct, tag) = Ocb::new(key).crypt(nonce, aad, plaintext, tag_len, true);
    Ok((ct, tag[..tag_len].to_vec()))
}

pub fn aes_ocb_decrypt(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8],
) -> Option<Vec<u8>> {
    check_params(key, nonce, tag.len()).ok()?;
    let (pt, expected) = Ocb::new(key).crypt(nonce, aad, ciphertext, tag.len(), false);
    let diff = expected[..tag.len()]
        .iter()
        .zip(tag)
        .fold(0u8, |d, (a, b)| d | (a ^ b));
    (diff == 0).then_some(pt)
}

#[cfg(test)]
mod rfc7253_tests {
    use super::*;
    fn pat(n: usize, x: usize) -> Vec<u8> {
        (0..n).map(|i| ((i * 7 + x) % 256) as u8).collect()
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn rfc7253_sample_empty() {
        let key = unhex("000102030405060708090a0b0c0d0e0f");
        let nonce = unhex("bbaa99887766554433221100");
        let (ct, tag) = aes_ocb_encrypt(&key, &nonce, b"", b"", 16).unwrap();
        assert!(ct.is_empty());
        assert_eq!(hex(&tag), "785407bfffc8ad9edcc5520ac9111ee6");
    }

    const NODE_V26_OCB: &[(usize, usize, usize, usize, usize, &str, &str)] = &[
        (16,12,16,0,0,"","d601afe9968f523c537617431041f5eb"),
        (16,12,16,1,20,"68","019e7b5e884b22203d9311be6b032df6"),
        (16,12,16,15,0,"687b50d9549cc681b76b58b7010c22","b84079f8e1037eefdfa3862712fb978c"),
        (16,12,16,16,20,"bb54f3ee442ad9df3a5796d6358a6c2b","8d33b7e7cfa94b8400ea1430689db081"),
        (16,12,16,17,1,"bb54f3ee442ad9df3a5796d6358a6c2be3","16ddde3d6be000e0783e2b3c5b581691"),
        (16,12,16,17,16,"bb54f3ee442ad9df3a5796d6358a6c2be3","ea752a719af9875d0f766ea74bf5705d"),
        (16,12,16,33,0,"bb54f3ee442ad9df3a5796d6358a6c2b7d7f2d7e344df8e2932b966e1729169ae2","a000a55176285877a172fb745946a318"),
        (16,12,16,64,20,"bb54f3ee442ad9df3a5796d6358a6c2b7d7f2d7e344df8e2932b966e1729169a92f9ad787437f75b0c0fb130a5d7f3c8b8267812feb721e8f5b466429396c47e","48489b7c0cd7a95a1d0718bb2cc97523"),
        (16,12,16,100,20,"bb54f3ee442ad9df3a5796d6358a6c2b7d7f2d7e344df8e2932b966e1729169a92f9ad787437f75b0c0fb130a5d7f3c8b8267812feb721e8f5b466429396c47e5841e9c854bbffae726df66fdcc66460f37bdd82504b1aa8b14f49d7e9d90745596cb1f3","1ab90d44babab507a9cd0c7a6ff8b453"),
        (16,1,16,0,0,"","037b388dc754145864317b300f367a03"),
        (16,1,16,1,20,"f9","40c3790fa5994062a993ae1e75502ccd"),
        (16,1,16,15,0,"f9d8dbb1aab50c35c0db66a5cb1319","0cbfc8efc3e596c26b6704dd84d57fe7"),
        (16,1,16,16,20,"e54db85b859d2f74e9cba23cd307dd70","fb8ab77c5fb1170588ac0344c12a90b4"),
        (16,1,16,17,1,"e54db85b859d2f74e9cba23cd307dd707e","4f437f87ac624982c6b5ac47e55bab28"),
        (16,1,16,17,16,"e54db85b859d2f74e9cba23cd307dd707e","b3eb8bcb5d7bce3fb1fde9dcf5f6cde4"),
        (16,1,16,33,0,"e54db85b859d2f74e9cba23cd307dd70a9ec4e3576e32118333025761834889282","c7d2161117786abd9fe7724f6d0bd878"),
        (16,1,16,64,20,"e54db85b859d2f74e9cba23cd307dd70a9ec4e3576e32118333025761834889288c938b4790fa3644d206c501ca10bad08f0f56b5c725e10aaa5063e2d986a8b","8e38adf11e2b065edd9dd20454ba923b"),
        (16,1,16,100,20,"e54db85b859d2f74e9cba23cd307dd70a9ec4e3576e32118333025761834889288c938b4790fa3644d206c501ca10bad08f0f56b5c725e10aaa5063e2d986a8b81b4165bf0bb191fe18eb32c2b398e0d138c09538e4c027f854446bb74f72c2a8a270fd6","e483f3636b489b3e1d0652365a25a5be"),
        (16,7,8,0,0,"","5205dc58b72a1697"),
        (16,7,8,1,20,"1a","38fb6aa76babbafe"),
        (16,7,8,15,0,"1a64e5fed8f7a6afcb39480e1c0585","aff89dac2967e3df"),
        (16,7,8,16,20,"1e25f1f41b948cb8e3fd45da9a2d223a","66aaebc977eba320"),
        (16,7,8,17,1,"1e25f1f41b948cb8e3fd45da9a2d223a7b","0b6d16ffe6f28fa5"),
        (16,7,8,17,16,"1e25f1f41b948cb8e3fd45da9a2d223a7b","f7c5e2b317eb0818"),
        (16,7,8,33,0,"1e25f1f41b948cb8e3fd45da9a2d223a25f4ef75bab36b0e794815998c888531da","ea4a32b719fcfc0d"),
        (16,7,8,64,20,"1e25f1f41b948cb8e3fd45da9a2d223a25f4ef75bab36b0e794815998c8885315f6b8865bc8fc499ee83d8d33e42b71ee602afc326bf7dd04e78f82cfdf6a0f3","2f5fc1a92d13457e"),
        (16,7,8,100,20,"1e25f1f41b948cb8e3fd45da9a2d223a25f4ef75bab36b0e794815998c8885315f6b8865bc8fc499ee83d8d33e42b71ee602afc326bf7dd04e78f82cfdf6a0f3ec5975435d6baf8259c3ce4c18137268135ef535985e9e874336547fb55c529d54578a05","b316be0f38a117de"),
        (16,15,12,0,0,"","04490c132141f29c8b189d4c"),
        (16,15,12,1,20,"71","c3161278ec08556edca89672"),
        (16,15,12,15,0,"71a8d2f639cb40ca3ef195fb3fb2b5","0bab87fbf4e4b4e4597e3f22"),
        (16,15,12,16,20,"b4b45eeabc64cc05c124508d224f583a","83914dbab1fb7fb906c84f15"),
        (16,15,12,17,1,"b4b45eeabc64cc05c124508d224f583a57","4609ce73fd8c7e870b20e01c"),
        (16,15,12,17,16,"b4b45eeabc64cc05c124508d224f583a57","baa13a3f0c95f93a7c68a587"),
        (16,15,12,33,0,"b4b45eeabc64cc05c124508d224f583ae87c4a5fa13fbf72b16fe67356c97de055","b05c1b09e3d14845528d1a6d"),
        (16,15,12,64,20,"b4b45eeabc64cc05c124508d224f583ae87c4a5fa13fbf72b16fe67356c97de0ca59d685b067d515b6d7ec29cb506bb0822dcf8c5dccc3c578ea5fe3dd57a037","91607b79c2d959cc2505fb55"),
        (16,15,12,100,20,"b4b45eeabc64cc05c124508d224f583ae87c4a5fa13fbf72b16fe67356c97de0ca59d685b067d515b6d7ec29cb506bb0822dcf8c5dccc3c578ea5fe3dd57a0374dcec31192a10c5057f95c1b55e55b46c0de560adc99132b9a54fe3b146714e203ebb63d","7475a26f760c94af43b298c0"),
        (16,12,4,0,0,"","ce78f513"),
        (16,12,4,1,20,"28","386428ba"),
        (16,12,4,15,0,"283be356afd37c2638827264051375","89269bf7"),
        (16,12,4,16,20,"eb35c2c6d9e72783e7818e38e4a3e0f4","5dff268b"),
        (16,12,4,17,1,"eb35c2c6d9e72783e7818e38e4a3e0f475","f186ea09"),
        (16,12,4,17,16,"eb35c2c6d9e72783e7818e38e4a3e0f475","0d2e1e45"),
        (16,12,4,33,0,"eb35c2c6d9e72783e7818e38e4a3e0f47098887c1ef5b6779503459d0eb5e37de2","8e555415"),
        (16,12,4,64,20,"eb35c2c6d9e72783e7818e38e4a3e0f47098887c1ef5b6779503459d0eb5e37dfb687ba996676424a87f717a116714085ae2b6767f4024ed742439adf3822a99","34003705"),
        (16,12,4,100,20,"eb35c2c6d9e72783e7818e38e4a3e0f47098887c1ef5b6779503459d0eb5e37dfb687ba996676424a87f717a116714085ae2b6767f4024ed742439adf3822a995a044573b6a04522104359fbe01b07eb3da452b83894b6b7270ba9c31cdb569c1d8a2896","1ddb9686"),
        (24,12,16,0,0,"","094d6850ec3111f974705a89cd3d9411"),
        (24,12,16,1,20,"6d","96f81dd4f7b192766b01e421b40d7ecd"),
        (24,12,16,15,0,"6dbc2141ec7f30f6a4158d7dc4e56d","03d25866195fedff75959125cbcac7ef"),
        (24,12,16,16,20,"4e1d20a79fb6ebafe800b9d7f2c9bd37","e83d62eca098c334eed0fd7732a2a0ea"),
        (24,12,16,17,1,"4e1d20a79fb6ebafe800b9d7f2c9bd37bf","7f79c58d958fb4bc3d557155a6179f0d"),
        (24,12,16,17,16,"4e1d20a79fb6ebafe800b9d7f2c9bd37bf","9898085ecdebda0c87e27987b78cea00"),
        (24,12,16,33,0,"4e1d20a79fb6ebafe800b9d7f2c9bd37ff30bc006bab5271884ecac833aef2a346","fc573357b028c1e8db06e8e235568aed"),
        (24,12,16,64,20,"4e1d20a79fb6ebafe800b9d7f2c9bd37ff30bc006bab5271884ecac833aef2a3385ff5ea1c41ee57054799d0fb64ff7111aa6d93b705d41553052e1026078818","4ab254a10bf028c5b81e13132d41469a"),
        (24,12,16,100,20,"4e1d20a79fb6ebafe800b9d7f2c9bd37ff30bc006bab5271884ecac833aef2a3385ff5ea1c41ee57054799d0fb64ff7111aa6d93b705d41553052e1026078818b04d097294ccf30a6aa114afe31dea139c0cbbe9bd7a68ee0e80fa394dc2a3415c1de204","9c7ccbc52d64580381973d63574c7bfb"),
        (24,1,16,0,0,"","810dbc1d7a50d5bec726158dfe25baaa"),
        (24,1,16,1,20,"ca","062471df6be1ffef5442ba923c44eea9"),
        (24,1,16,15,0,"cadea4eac4692eeb29927a609e8b51","88668bd14f1adbebd7593f392e7f6d7e"),
        (24,1,16,16,20,"27c90f3696b83d6258e3831bd4b750aa","b8b5fe4e0715b9ccaa6a4ee0c42792c7"),
        (24,1,16,17,1,"27c90f3696b83d6258e3831bd4b750aac7","dccbfc492adbe9c513a5138c2cc33d72"),
        (24,1,16,17,16,"27c90f3696b83d6258e3831bd4b750aac7","3b2a319a72bf8775a9121b5e3d58487f"),
        (24,1,16,33,0,"27c90f3696b83d6258e3831bd4b750aac3d298868423eb399e7aa64ef5b5f4e596","11a574e0d5033bea6f1e855fb275f646"),
        (24,1,16,64,20,"27c90f3696b83d6258e3831bd4b750aac3d298868423eb399e7aa64ef5b5f4e503bac95b41df002740a5efdc70ca83e2e53a293f2a306042fabc99268502f6a6","d8589da214d1ac74be997a29ca37b51d"),
        (24,1,16,100,20,"27c90f3696b83d6258e3831bd4b750aac3d298868423eb399e7aa64ef5b5f4e503bac95b41df002740a5efdc70ca83e2e53a293f2a306042fabc99268502f6a6a9fb7f92c3a32c1fbc5a1ed150399a650a64b094b66533b56df11b4ef1dc5f167ca7c5a9","d1002b956a995797a8cffdb5eee2e789"),
        (24,7,8,0,0,"","bdd2eab280ec8e82"),
        (24,7,8,1,20,"a6","0ed9ad443cc97093"),
        (24,7,8,15,0,"a68ee4d350fc323375d3b9ebe005f6","b743038ca3ad4f22"),
        (24,7,8,16,20,"dc870fa5806e20cda0594e67c72f5974","a64f4c81d8d5743d"),
        (24,7,8,17,1,"dc870fa5806e20cda0594e67c72f597432","499c237a9d6957d1"),
        (24,7,8,17,16,"dc870fa5806e20cda0594e67c72f597432","ae7deea9c50d3961"),
        (24,7,8,33,0,"dc870fa5806e20cda0594e67c72f5974a468afca92bfa6f23b034fd251f9de26f9","9ada86a8eafac4bf"),
        (24,7,8,64,20,"dc870fa5806e20cda0594e67c72f5974a468afca92bfa6f23b034fd251f9de26373990ef9e1dd7a391eafb5fe6ff3970ccca143d9a775214a8c924375f4f7f78","a9c6d3a0e7cf243c"),
        (24,7,8,100,20,"dc870fa5806e20cda0594e67c72f5974a468afca92bfa6f23b034fd251f9de26373990ef9e1dd7a391eafb5fe6ff3970ccca143d9a775214a8c924375f4f7f7868ab0e967533633c4ec8992a90a64ecbfbb0e777c545ad0276ddb1565f6b015ad49a80d4","bd55fb37ad6ca873"),
        (24,15,12,0,0,"","5d0b63e389c8c50f981bf119"),
        (24,15,12,1,20,"66","b1232a87adb02b82ab98cc3d"),
        (24,15,12,15,0,"6678a0964335d7c5e8f5b33d319b95","19895dcc9ca125fb7591b252"),
        (24,15,12,16,20,"a1efc46ddd83dbcaecbd2bb09d010b7d","f4290dea115ad0b08eeda5c9"),
        (24,15,12,17,1,"a1efc46ddd83dbcaecbd2bb09d010b7d20","8efd228717622d0395f1380c"),
        (24,15,12,17,16,"a1efc46ddd83dbcaecbd2bb09d010b7d20","691cef544f0643b32f4630de"),
        (24,15,12,33,0,"a1efc46ddd83dbcaecbd2bb09d010b7d6448de0eb650c5446615258d1e4b1a3716","acae707357f3a2c3934d313e"),
        (24,15,12,64,20,"a1efc46ddd83dbcaecbd2bb09d010b7d6448de0eb650c5446615258d1e4b1a370396e2875612e9b51fc372b05bad235494854c7e28abc4325038d6dba94fbb65","00f59dad59b99fb34c321474"),
        (24,15,12,100,20,"a1efc46ddd83dbcaecbd2bb09d010b7d6448de0eb650c5446615258d1e4b1a370396e2875612e9b51fc372b05bad235494854c7e28abc4325038d6dba94fbb6539ab2d73e122852ff2006da0c88fced16cef577593b36229e8b81dddcf9d8f3ae4d6b0a7","4141991f1b65cc33f0bdda9a"),
        (24,12,4,0,0,"","80398ff2"),
        (24,12,4,1,20,"71","5d881757"),
        (24,12,4,15,0,"714f6c9a8894c2847ef54803412ed0","9152d739"),
        (24,12,4,16,20,"6c72c0aac34eacf60f8f68c3a7c32d12","6f3be403"),
        (24,12,4,17,1,"6c72c0aac34eacf60f8f68c3a7c32d1265","4baf9f22"),
        (24,12,4,17,16,"6c72c0aac34eacf60f8f68c3a7c32d1265","ac4e52f1"),
        (24,12,4,33,0,"6c72c0aac34eacf60f8f68c3a7c32d12adfadbebdcdb30d13471b0e124b30a179a","67143861"),
        (24,12,4,64,20,"6c72c0aac34eacf60f8f68c3a7c32d12adfadbebdcdb30d13471b0e124b30a17936f095464431cb8176a3ad5cc3b873e665be660becbaecf0c3d1698843e4a15","53085238"),
        (24,12,4,100,20,"6c72c0aac34eacf60f8f68c3a7c32d12adfadbebdcdb30d13471b0e124b30a17936f095464431cb8176a3ad5cc3b873e665be660becbaecf0c3d1698843e4a15d195a7e399a13334cd9154e484b483989b3433cab27bcc2184eab3215e60eca136d02dfa","a246dbb7"),
        (32,12,16,0,0,"","269a329edb6435bec76a5de89eeba16d"),
        (32,12,16,1,20,"e6","9c10fd7421d7fcc9463488b44ce28b54"),
        (32,12,16,15,0,"e64811313e7c36cb73711b576c1149","a5ffbfc7c302168ac87b122f3fd71523"),
        (32,12,16,16,20,"c6e6c52e5a0e8d02de92ac352645d7da","e6284f0ee385f7549fae6be29e9dc5f0"),
        (32,12,16,17,1,"c6e6c52e5a0e8d02de92ac352645d7da59","eae30479d2684e25eade022121b1f5eb"),
        (32,12,16,17,16,"c6e6c52e5a0e8d02de92ac352645d7da59","c4b0f3ac5a4e18522896d2ce8e371138"),
        (32,12,16,33,0,"c6e6c52e5a0e8d02de92ac352645d7dac6413cdff3374873392d2fea0e7f7a0536","fbb077bb2f2e4b47249b813824815dcb"),
        (32,12,16,64,20,"c6e6c52e5a0e8d02de92ac352645d7dac6413cdff3374873392d2fea0e7f7a05c79097c7f544c19b2373479c480379ddd508b66c9bf5c8ad41dc1092d0a01cc7","9e778f43a48d9ee1ca51cfaa5c016565"),
        (32,12,16,100,20,"c6e6c52e5a0e8d02de92ac352645d7dac6413cdff3374873392d2fea0e7f7a05c79097c7f544c19b2373479c480379ddd508b66c9bf5c8ad41dc1092d0a01cc7a27a9d2f34d1a8026f7b36fd3a98be97ebfa15dc2d096fe9ed9b765b20778245b8aaee19","12995de10b38c5ff415844aad69f2fb4"),
        (32,1,16,0,0,"","dc91cf7fadb476d6c18c767ebadee6d3"),
        (32,1,16,1,20,"ad","949552771e22cd72a8bb461a0cbe511a"),
        (32,1,16,15,0,"ad60a5e4c35a9ea3fa3dfeffa8365c","5669b8e383992d6ff9a21bf9854ed507"),
        (32,1,16,16,20,"dc6241559817ca9c6eb4ac6cf238a49d","455bd80ff3052ac63325b871b443fdc7"),
        (32,1,16,17,1,"dc6241559817ca9c6eb4ac6cf238a49de2","b8484dafedce5b959f361b6ddaf4c373"),
        (32,1,16,17,16,"dc6241559817ca9c6eb4ac6cf238a49de2","961bba7a65e80de25d7ecb82757227a0"),
        (32,1,16,33,0,"dc6241559817ca9c6eb4ac6cf238a49d7a469bea00d85914a313431bffd0e2a197","bdb40b9c61a93331bf5ec72b671cc756"),
        (32,1,16,64,20,"dc6241559817ca9c6eb4ac6cf238a49d7a469bea00d85914a313431bffd0e2a10589f97c4e5f4c2135b948bb1e4e177ab8afe2f10a6123e78d2a8efe42a19b34","3c042dabdf5208c42307c94317e6ce6a"),
        (32,1,16,100,20,"dc6241559817ca9c6eb4ac6cf238a49d7a469bea00d85914a313431bffd0e2a10589f97c4e5f4c2135b948bb1e4e177ab8afe2f10a6123e78d2a8efe42a19b349d7b668188776cf70a7644f3e28e4838ee51a8a4b7e81bab8fe979060473e8b1e2d44228","cf000f8587c1a348601004de7dc60baa"),
        (32,7,8,0,0,"","3dc4fd27f1c0c4ba"),
        (32,7,8,1,20,"eb","31879068b8f66c25"),
        (32,7,8,15,0,"ebe61e18cbff97296dc745519a5d90","03e935fdf6060399"),
        (32,7,8,16,20,"f2ac668d05dc5126e02a8715a4a5eb72","553e71d2f69f984a"),
        (32,7,8,17,1,"f2ac668d05dc5126e02a8715a4a5eb722f","3fd2730357748323"),
        (32,7,8,17,16,"f2ac668d05dc5126e02a8715a4a5eb722f","118184d6df52d554"),
        (32,7,8,33,0,"f2ac668d05dc5126e02a8715a4a5eb726bac409602366ce0c47f3c2b80c8f921cd","031636e071cd29ab"),
        (32,7,8,64,20,"f2ac668d05dc5126e02a8715a4a5eb726bac409602366ce0c47f3c2b80c8f9212a784e22fe8d270c620b24d53240e17bce7f64ed8f2e5b04b6459ed3e8e4981d","2a54a365a04bf7bb"),
        (32,7,8,100,20,"f2ac668d05dc5126e02a8715a4a5eb726bac409602366ce0c47f3c2b80c8f9212a784e22fe8d270c620b24d53240e17bce7f64ed8f2e5b04b6459ed3e8e4981dad49fe06aacdb7513513a71318c76974dcb737df6e8f4ef828fca225e59064eb706988c4","8487edf4e434044a"),
        (32,15,12,0,0,"","131b0ac2f076d2e8c38231cf"),
        (32,15,12,1,20,"4b","d938e11c0d7b76406b56cb9d"),
        (32,15,12,15,0,"4b40d678bb8f15df8d8f712d7c1b85","f906586f20804095b8b927e3"),
        (32,15,12,16,20,"701b2ef14f1d9039fa7f8100c301c313","a3237e2e4a661f5ad53efc0f"),
        (32,15,12,17,1,"701b2ef14f1d9039fa7f8100c301c313ae","4cd5b7245c02077d79963c5e"),
        (32,15,12,17,16,"701b2ef14f1d9039fa7f8100c301c313ae","628640f1d424510abbdeecb1"),
        (32,15,12,33,0,"701b2ef14f1d9039fa7f8100c301c31314679a6790f69db8a6a7ae4d27a13386b8","e4f4c4287da74e441c037c1d"),
        (32,15,12,64,20,"701b2ef14f1d9039fa7f8100c301c31314679a6790f69db8a6a7ae4d27a13386abf92a31b2e08a51708807a46968f878ec2c630e9a60e8344409c9cb5269aed9","9056db06c66498b17278c4a7"),
        (32,15,12,100,20,"701b2ef14f1d9039fa7f8100c301c31314679a6790f69db8a6a7ae4d27a13386abf92a31b2e08a51708807a46968f878ec2c630e9a60e8344409c9cb5269aed93607c1f49c25ceaac3f113e5e371e0224b6b0085ae975a9e2549da57e37da4b41b8bd546","4920aaa78c27ca0e62ec56be"),
        (32,12,4,0,0,"","600d9c70"),
        (32,12,4,1,20,"cc","93c774b6"),
        (32,12,4,15,0,"cc2abcc7eafb30ad2148fdbb9eebc1","deba17e9"),
        (32,12,4,16,20,"78514e11c304fba9d80239c5cb727e16","64058871"),
        (32,12,4,17,1,"78514e11c304fba9d80239c5cb727e16aa","22f4e511"),
        (32,12,4,17,16,"78514e11c304fba9d80239c5cb727e16aa","0ca712c4"),
        (32,12,4,33,0,"78514e11c304fba9d80239c5cb727e167c3ed90993ee800aa214ef4c103232770a","6826923f"),
        (32,12,4,64,20,"78514e11c304fba9d80239c5cb727e167c3ed90993ee800aa214ef4c10323277c67f2a91b8e0fbe06c9f52f58fe90e2cbd988c1fa9ba9c0b4d7d860cd3c717db","2fe72910"),
        (32,12,4,100,20,"78514e11c304fba9d80239c5cb727e167c3ed90993ee800aa214ef4c10323277c67f2a91b8e0fbe06c9f52f58fe90e2cbd988c1fa9ba9c0b4d7d860cd3c717db41a0a7816596cf40290df27f3119e260974a4af456ae220c93884572ee8cb8c93740d7d0","9491ef73"),
    ];

    #[test]
    fn node_v26_oracle_vectors_seal_and_open() {
        for &(kl, nl, tl, pl, al, ct_hex, tag_hex) in NODE_V26_OCB {
            let (key, nonce, aad, pt) = (pat(kl, 1), pat(nl, 2), pat(al, 3), pat(pl, 4));
            let (ct, tag) = aes_ocb_encrypt(&key, &nonce, &aad, &pt, tl).unwrap();
            assert_eq!(
                (hex(&ct), hex(&tag)),
                (ct_hex.to_string(), tag_hex.to_string()),
                "kl={kl} nl={nl} tl={tl} pl={pl} al={al}"
            );
            assert_eq!(
                aes_ocb_decrypt(&key, &nonce, &aad, &ct, &tag).as_deref(),
                Some(&pt[..])
            );
            let mut bad = tag.clone();
            bad[0] ^= 1;
            assert!(aes_ocb_decrypt(&key, &nonce, &aad, &ct, &bad).is_none());
        }
    }
}
