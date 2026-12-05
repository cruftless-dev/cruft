
use crate::{digest_sha256, digest_sha512, hmac_sha256, hmac_sha512, shake256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlhHash {
    Sha2,
    Shake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlhDsaParams {
    pub name: &'static str,
    pub hash: SlhHash,
    pub n: usize,
    pub h: usize,
    pub d: usize,
    pub hp: usize,
    pub a: usize,
    pub k: usize,
    pub m: usize,
}

const fn p(
    name: &'static str,
    hash: SlhHash,
    n: usize,
    h: usize,
    d: usize,
    hp: usize,
    a: usize,
    k: usize,
    m: usize,
) -> SlhDsaParams {
    SlhDsaParams {
        name,
        hash,
        n,
        h,
        d,
        hp,
        a,
        k,
        m,
    }
}

pub const SLH_DSA_SHA2_128S: SlhDsaParams =
    p("slh-dsa-sha2-128s", SlhHash::Sha2, 16, 63, 7, 9, 12, 14, 30);
pub const SLH_DSA_SHAKE_128S: SlhDsaParams = p(
    "slh-dsa-shake-128s",
    SlhHash::Shake,
    16,
    63,
    7,
    9,
    12,
    14,
    30,
);
pub const SLH_DSA_SHA2_128F: SlhDsaParams =
    p("slh-dsa-sha2-128f", SlhHash::Sha2, 16, 66, 22, 3, 6, 33, 34);
pub const SLH_DSA_SHAKE_128F: SlhDsaParams = p(
    "slh-dsa-shake-128f",
    SlhHash::Shake,
    16,
    66,
    22,
    3,
    6,
    33,
    34,
);
pub const SLH_DSA_SHA2_192S: SlhDsaParams =
    p("slh-dsa-sha2-192s", SlhHash::Sha2, 24, 63, 7, 9, 14, 17, 39);
pub const SLH_DSA_SHAKE_192S: SlhDsaParams = p(
    "slh-dsa-shake-192s",
    SlhHash::Shake,
    24,
    63,
    7,
    9,
    14,
    17,
    39,
);
pub const SLH_DSA_SHA2_192F: SlhDsaParams =
    p("slh-dsa-sha2-192f", SlhHash::Sha2, 24, 66, 22, 3, 8, 33, 42);
pub const SLH_DSA_SHAKE_192F: SlhDsaParams = p(
    "slh-dsa-shake-192f",
    SlhHash::Shake,
    24,
    66,
    22,
    3,
    8,
    33,
    42,
);
pub const SLH_DSA_SHA2_256S: SlhDsaParams =
    p("slh-dsa-sha2-256s", SlhHash::Sha2, 32, 64, 8, 8, 14, 22, 47);
pub const SLH_DSA_SHAKE_256S: SlhDsaParams = p(
    "slh-dsa-shake-256s",
    SlhHash::Shake,
    32,
    64,
    8,
    8,
    14,
    22,
    47,
);
pub const SLH_DSA_SHA2_256F: SlhDsaParams =
    p("slh-dsa-sha2-256f", SlhHash::Sha2, 32, 68, 17, 4, 9, 35, 49);
pub const SLH_DSA_SHAKE_256F: SlhDsaParams = p(
    "slh-dsa-shake-256f",
    SlhHash::Shake,
    32,
    68,
    17,
    4,
    9,
    35,
    49,
);

pub const SLH_DSA_ALL: [SlhDsaParams; 12] = [
    SLH_DSA_SHA2_128S,
    SLH_DSA_SHAKE_128S,
    SLH_DSA_SHA2_128F,
    SLH_DSA_SHAKE_128F,
    SLH_DSA_SHA2_192S,
    SLH_DSA_SHAKE_192S,
    SLH_DSA_SHA2_192F,
    SLH_DSA_SHAKE_192F,
    SLH_DSA_SHA2_256S,
    SLH_DSA_SHAKE_256S,
    SLH_DSA_SHA2_256F,
    SLH_DSA_SHAKE_256F,
];

pub fn slh_dsa_params_by_name(name: &str) -> Option<SlhDsaParams> {
    SLH_DSA_ALL.iter().copied().find(|p| p.name == name)
}

const W: usize = 16;
const LG_W: usize = 4;
const LEN2: usize = 3;

impl SlhDsaParams {
    fn len1(&self) -> usize {
        2 * self.n
    }
    fn len(&self) -> usize {
        self.len1() + LEN2
    }
    pub fn public_key_len(&self) -> usize {
        2 * self.n
    }
    pub fn private_key_len(&self) -> usize {
        4 * self.n
    }
    pub fn signature_len(&self) -> usize {
        self.n * (1 + self.k * (1 + self.a) + self.h + self.d * self.len())
    }
}

const WOTS_HASH: u32 = 0;
const WOTS_PK: u32 = 1;
const TREE: u32 = 2;
const FORS_TREE: u32 = 3;
const FORS_ROOTS: u32 = 4;
const WOTS_PRF: u32 = 5;
const FORS_PRF: u32 = 6;

#[derive(Clone, Copy, Default)]
struct Adrs([u8; 32]);

impl Adrs {
    fn set_word(&mut self, at: usize, v: u32) {
        self.0[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
    fn word(&self, at: usize) -> u32 {
        u32::from_be_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    fn set_layer(&mut self, l: u32) {
        self.set_word(0, l);
    }
    fn set_tree(&mut self, t: u64) {
        self.0[4..8].fill(0);
        self.0[8..16].copy_from_slice(&t.to_be_bytes());
    }
    fn set_type_and_clear(&mut self, ty: u32) {
        self.set_word(16, ty);
        self.0[20..32].fill(0);
    }
    fn set_key_pair(&mut self, i: u32) {
        self.set_word(20, i);
    }
    fn key_pair(&self) -> u32 {
        self.word(20)
    }
    fn set_chain(&mut self, i: u32) {
        self.set_word(24, i);
    }
    fn set_tree_height(&mut self, z: u32) {
        self.set_word(24, z);
    }
    fn set_hash(&mut self, i: u32) {
        self.set_word(28, i);
    }
    fn set_tree_index(&mut self, i: u32) {
        self.set_word(28, i);
    }
    fn tree_index(&self) -> u32 {
        self.word(28)
    }

    fn compressed(&self) -> [u8; 22] {
        let mut c = [0u8; 22];
        c[0] = self.0[3];
        c[1..9].copy_from_slice(&self.0[8..16]);
        c[9] = self.0[19];
        c[10..22].copy_from_slice(&self.0[20..32]);
        c
    }
}

struct Ctx<'a> {
    p: SlhDsaParams,
    pk_seed: &'a [u8],
    sk_seed: &'a [u8],
}

fn shake(parts: &[&[u8]], out_len: usize) -> Vec<u8> {
    let mut input = Vec::new();
    for part in parts {
        input.extend_from_slice(part);
    }
    let mut out = vec![0u8; out_len];
    shake256(&input, &mut out);
    out
}

fn mgf1(seed: &[u8], out_len: usize, sha512: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(out_len + 64);
    let mut counter = 0u32;
    while out.len() < out_len {
        let mut block = seed.to_vec();
        block.extend_from_slice(&counter.to_be_bytes());
        if sha512 {
            out.extend_from_slice(&digest_sha512(&block));
        } else {
            out.extend_from_slice(&digest_sha256(&block));
        }
        counter += 1;
    }
    out.truncate(out_len);
    out
}

impl Ctx<'_> {

    fn sha2_tweak(&self, adrs: &Adrs, msg: &[&[u8]], wide: bool) -> Vec<u8> {
        let n = self.p.n;
        let block = if wide { 128 } else { 64 };
        let mut input = Vec::with_capacity(block + 22 + msg.iter().map(|m| m.len()).sum::<usize>());
        input.extend_from_slice(self.pk_seed);
        input.resize(block, 0);
        input.extend_from_slice(&adrs.compressed());
        for m in msg {
            input.extend_from_slice(m);
        }
        if wide {
            digest_sha512(&input)[..n].to_vec()
        } else {
            digest_sha256(&input)[..n].to_vec()
        }
    }
    fn shake_tweak(&self, adrs: &Adrs, msg: &[&[u8]]) -> Vec<u8> {
        let mut parts: Vec<&[u8]> = vec![self.pk_seed, &adrs.0];
        parts.extend_from_slice(msg);
        shake(&parts, self.p.n)
    }

    fn f(&self, adrs: &Adrs, m: &[u8]) -> Vec<u8> {
        match self.p.hash {
            SlhHash::Shake => self.shake_tweak(adrs, &[m]),
            SlhHash::Sha2 => self.sha2_tweak(adrs, &[m], false),
        }
    }

    fn t(&self, adrs: &Adrs, msg: &[&[u8]]) -> Vec<u8> {
        match self.p.hash {
            SlhHash::Shake => self.shake_tweak(adrs, msg),
            SlhHash::Sha2 => self.sha2_tweak(adrs, msg, self.p.n > 16),
        }
    }
    fn prf(&self, adrs: &Adrs) -> Vec<u8> {
        match self.p.hash {
            SlhHash::Shake => shake(&[self.pk_seed, &adrs.0, self.sk_seed], self.p.n),
            SlhHash::Sha2 => self.sha2_tweak(adrs, &[self.sk_seed], false),
        }
    }
}

fn prf_msg(p: &SlhDsaParams, sk_prf: &[u8], opt_rand: &[u8], msg: &[u8]) -> Vec<u8> {
    match p.hash {
        SlhHash::Shake => shake(&[sk_prf, opt_rand, msg], p.n),
        SlhHash::Sha2 => {
            let mut data = opt_rand.to_vec();
            data.extend_from_slice(msg);
            if p.n > 16 {
                hmac_sha512(sk_prf, &data)[..p.n].to_vec()
            } else {
                hmac_sha256(sk_prf, &data)[..p.n].to_vec()
            }
        }
    }
}

fn h_msg(p: &SlhDsaParams, r: &[u8], pk_seed: &[u8], pk_root: &[u8], msg: &[u8]) -> Vec<u8> {
    match p.hash {
        SlhHash::Shake => shake(&[r, pk_seed, pk_root, msg], p.m),
        SlhHash::Sha2 => {
            let mut inner = Vec::with_capacity(r.len() + pk_seed.len() + pk_root.len() + msg.len());
            inner.extend_from_slice(r);
            inner.extend_from_slice(pk_seed);
            inner.extend_from_slice(pk_root);
            inner.extend_from_slice(msg);
            let wide = p.n > 16;
            let mut seed = r.to_vec();
            seed.extend_from_slice(pk_seed);
            if wide {
                seed.extend_from_slice(&digest_sha512(&inner));
            } else {
                seed.extend_from_slice(&digest_sha256(&inner));
            }
            mgf1(&seed, p.m, wide)
        }
    }
}

fn to_int(x: &[u8]) -> u64 {
    x.iter().fold(0u64, |acc, &b| (acc << 8) | b as u64)
}

fn base_2b(x: &[u8], b: usize, out_len: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(out_len);
    let (mut idx, mut bits, mut total) = (0usize, 0usize, 0u64);
    for _ in 0..out_len {
        while bits < b {
            total = (total << 8) | x[idx] as u64;
            idx += 1;
            bits += 8;
        }
        bits -= b;
        out.push(((total >> bits) & ((1u64 << b) - 1)) as u32);
    }
    out
}

fn chain(c: &Ctx, x: &[u8], i: u32, s: u32, adrs: &mut Adrs) -> Vec<u8> {
    let mut tmp = x.to_vec();
    for j in i..i + s {
        adrs.set_hash(j);
        tmp = c.f(adrs, &tmp);
    }
    tmp
}

fn wots_sk(c: &Ctx, adrs: &Adrs, i: u32) -> Vec<u8> {
    let mut sk_adrs = *adrs;
    sk_adrs.set_type_and_clear(WOTS_PRF);
    sk_adrs.set_key_pair(adrs.key_pair());
    sk_adrs.set_chain(i);
    c.prf(&sk_adrs)
}

fn wots_compress(c: &Ctx, adrs: &Adrs, tmp: &[Vec<u8>]) -> Vec<u8> {
    let mut pk_adrs = *adrs;
    pk_adrs.set_type_and_clear(WOTS_PK);
    pk_adrs.set_key_pair(adrs.key_pair());
    let parts: Vec<&[u8]> = tmp.iter().map(|v| v.as_slice()).collect();
    c.t(&pk_adrs, &parts)
}

fn wots_pk_gen(c: &Ctx, adrs: &mut Adrs) -> Vec<u8> {
    let tmp: Vec<Vec<u8>> = (0..c.p.len() as u32)
        .map(|i| {
            let sk = wots_sk(c, adrs, i);
            adrs.set_chain(i);
            chain(c, &sk, 0, (W - 1) as u32, adrs)
        })
        .collect();
    wots_compress(c, adrs, &tmp)
}

fn wots_digits(p: &SlhDsaParams, msg: &[u8]) -> Vec<u32> {
    let mut digits = base_2b(msg, LG_W, p.len1());
    let mut csum: u32 = digits.iter().map(|&d| (W as u32 - 1) - d).sum();
    csum <<= (8 - ((LEN2 * LG_W) % 8)) % 8;
    let csum_bytes = (csum as u16).to_be_bytes();
    digits.extend(base_2b(&csum_bytes, LG_W, LEN2));
    digits
}

fn wots_sign(c: &Ctx, msg: &[u8], adrs: &mut Adrs) -> Vec<u8> {
    let mut sig = Vec::with_capacity(c.p.len() * c.p.n);
    for (i, &d) in wots_digits(&c.p, msg).iter().enumerate() {
        let sk = wots_sk(c, adrs, i as u32);
        adrs.set_chain(i as u32);
        sig.extend(chain(c, &sk, 0, d, adrs));
    }
    sig
}

fn wots_pk_from_sig(c: &Ctx, sig: &[u8], msg: &[u8], adrs: &mut Adrs) -> Vec<u8> {
    let n = c.p.n;
    let tmp: Vec<Vec<u8>> = wots_digits(&c.p, msg)
        .iter()
        .enumerate()
        .map(|(i, &d)| {
            adrs.set_chain(i as u32);
            chain(c, &sig[i * n..(i + 1) * n], d, W as u32 - 1 - d, adrs)
        })
        .collect();
    wots_compress(c, adrs, &tmp)
}

fn xmss_node(c: &Ctx, i: u32, z: u32, adrs: &mut Adrs) -> Vec<u8> {
    if z == 0 {
        adrs.set_type_and_clear(WOTS_HASH);
        adrs.set_key_pair(i);
        return wots_pk_gen(c, adrs);
    }
    let l = xmss_node(c, 2 * i, z - 1, adrs);
    let r = xmss_node(c, 2 * i + 1, z - 1, adrs);
    adrs.set_type_and_clear(TREE);
    adrs.set_tree_height(z);
    adrs.set_tree_index(i);
    c.t(adrs, &[&l, &r])
}

fn xmss_sign(c: &Ctx, msg: &[u8], idx: u32, adrs: &mut Adrs) -> Vec<u8> {
    let mut auth = Vec::with_capacity(c.p.hp * c.p.n);
    for j in 0..c.p.hp as u32 {
        let k = (idx >> j) ^ 1;
        auth.extend(xmss_node(c, k, j, adrs));
    }
    adrs.set_type_and_clear(WOTS_HASH);
    adrs.set_key_pair(idx);
    let mut sig = wots_sign(c, msg, adrs);
    sig.extend(auth);
    sig
}

fn xmss_pk_from_sig(c: &Ctx, idx: u32, sig: &[u8], msg: &[u8], adrs: &mut Adrs) -> Vec<u8> {
    let n = c.p.n;
    let wots_len = c.p.len() * n;
    adrs.set_type_and_clear(WOTS_HASH);
    adrs.set_key_pair(idx);
    let mut node = wots_pk_from_sig(c, &sig[..wots_len], msg, adrs);
    let auth = &sig[wots_len..];
    adrs.set_type_and_clear(TREE);
    adrs.set_tree_index(idx);
    for k in 0..c.p.hp {
        adrs.set_tree_height(k as u32 + 1);
        let a = &auth[k * n..(k + 1) * n];
        if (idx >> k) & 1 == 0 {
            adrs.set_tree_index(adrs.tree_index() / 2);
            node = c.t(adrs, &[&node, a]);
        } else {
            adrs.set_tree_index((adrs.tree_index() - 1) / 2);
            node = c.t(adrs, &[a, &node]);
        }
    }
    node
}

fn xmss_sig_len(p: &SlhDsaParams) -> usize {
    (p.hp + p.len()) * p.n
}

fn ht_sign(c: &Ctx, msg: &[u8], mut idx_tree: u64, mut idx_leaf: u32) -> Vec<u8> {
    let mut adrs = Adrs::default();
    adrs.set_tree(idx_tree);
    let mut sig = xmss_sign(c, msg, idx_leaf, &mut adrs);
    let mut root = xmss_pk_from_sig(c, idx_leaf, &sig, msg, &mut adrs);
    for j in 1..c.p.d {
        idx_leaf = (idx_tree & ((1u64 << c.p.hp) - 1)) as u32;
        idx_tree >>= c.p.hp;
        adrs.set_layer(j as u32);
        adrs.set_tree(idx_tree);
        let layer = xmss_sign(c, &root, idx_leaf, &mut adrs);
        if j < c.p.d - 1 {
            root = xmss_pk_from_sig(c, idx_leaf, &layer, &root, &mut adrs);
        }
        sig.extend(layer);
    }
    sig
}

fn ht_verify(
    c: &Ctx,
    msg: &[u8],
    sig: &[u8],
    mut idx_tree: u64,
    mut idx_leaf: u32,
    pk_root: &[u8],
) -> bool {
    let step = xmss_sig_len(&c.p);
    let mut adrs = Adrs::default();
    adrs.set_tree(idx_tree);
    let mut node = xmss_pk_from_sig(c, idx_leaf, &sig[..step], msg, &mut adrs);
    for j in 1..c.p.d {
        idx_leaf = (idx_tree & ((1u64 << c.p.hp) - 1)) as u32;
        idx_tree >>= c.p.hp;
        adrs.set_layer(j as u32);
        adrs.set_tree(idx_tree);
        node = xmss_pk_from_sig(
            c,
            idx_leaf,
            &sig[j * step..(j + 1) * step],
            &node,
            &mut adrs,
        );
    }
    ct_eq(&node, pk_root)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn fors_sk(c: &Ctx, adrs: &Adrs, idx: u32) -> Vec<u8> {
    let mut sk_adrs = *adrs;
    sk_adrs.set_type_and_clear(FORS_PRF);
    sk_adrs.set_key_pair(adrs.key_pair());
    sk_adrs.set_tree_index(idx);
    c.prf(&sk_adrs)
}

fn fors_node(c: &Ctx, i: u32, z: u32, adrs: &mut Adrs) -> Vec<u8> {
    if z == 0 {
        let sk = fors_sk(c, adrs, i);
        adrs.set_tree_height(0);
        adrs.set_tree_index(i);
        return c.f(adrs, &sk);
    }
    let l = fors_node(c, 2 * i, z - 1, adrs);
    let r = fors_node(c, 2 * i + 1, z - 1, adrs);
    adrs.set_tree_height(z);
    adrs.set_tree_index(i);
    c.t(adrs, &[&l, &r])
}

fn fors_sign(c: &Ctx, md: &[u8], adrs: &mut Adrs) -> Vec<u8> {
    let (a, k) = (c.p.a as u32, c.p.k);
    let mut sig = Vec::with_capacity(k * (1 + c.p.a) * c.p.n);
    for (i, &idx) in base_2b(md, c.p.a, k).iter().enumerate() {
        let i = i as u32;
        sig.extend(fors_sk(c, adrs, (i << a) + idx));
        for j in 0..a {
            let s = (idx >> j) ^ 1;
            sig.extend(fors_node(c, (i << (a - j)) + s, j, adrs));
        }
    }
    sig
}

fn fors_pk_from_sig(c: &Ctx, sig: &[u8], md: &[u8], adrs: &mut Adrs) -> Vec<u8> {
    let (n, a) = (c.p.n, c.p.a);
    let mut roots = Vec::with_capacity(c.p.k);
    for (i, &idx) in base_2b(md, a, c.p.k).iter().enumerate() {
        let base = i * (a + 1) * n;
        let sk = &sig[base..base + n];
        adrs.set_tree_height(0);
        adrs.set_tree_index(((i as u32) << a) + idx);
        let mut node = c.f(adrs, sk);
        for j in 0..a {
            let auth = &sig[base + (j + 1) * n..base + (j + 2) * n];
            adrs.set_tree_height(j as u32 + 1);
            if (idx >> j) & 1 == 0 {
                adrs.set_tree_index(adrs.tree_index() / 2);
                node = c.t(adrs, &[&node, auth]);
            } else {
                adrs.set_tree_index((adrs.tree_index() - 1) / 2);
                node = c.t(adrs, &[auth, &node]);
            }
        }
        roots.push(node);
    }
    let mut pk_adrs = *adrs;
    pk_adrs.set_type_and_clear(FORS_ROOTS);
    pk_adrs.set_key_pair(adrs.key_pair());
    let parts: Vec<&[u8]> = roots.iter().map(|v| v.as_slice()).collect();
    c.t(&pk_adrs, &parts)
}

pub fn slh_dsa_keygen_internal(
    p: &SlhDsaParams,
    sk_seed: &[u8],
    sk_prf: &[u8],
    pk_seed: &[u8],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    if sk_seed.len() != p.n || sk_prf.len() != p.n || pk_seed.len() != p.n {
        return Err("SLH-DSA: seed length mismatch".into());
    }
    let c = Ctx {
        p: *p,
        pk_seed,
        sk_seed,
    };
    let mut adrs = Adrs::default();
    adrs.set_layer(p.d as u32 - 1);
    let root = xmss_node(&c, 0, p.hp as u32, &mut adrs);
    let mut pk = pk_seed.to_vec();
    pk.extend_from_slice(&root);
    let mut sk = sk_seed.to_vec();
    sk.extend_from_slice(sk_prf);
    sk.extend_from_slice(&pk);
    Ok((sk, pk))
}

pub fn slh_dsa_keygen(p: &SlhDsaParams) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut seeds = vec![0u8; 3 * p.n];
    crate::get_random_values(&mut seeds).map_err(|e| e.to_string())?;
    let r = slh_dsa_keygen_internal(p, &seeds[..p.n], &seeds[p.n..2 * p.n], &seeds[2 * p.n..]);
    seeds.iter_mut().for_each(|b| *b = 0);
    r
}

pub fn slh_dsa_public_from_private(p: &SlhDsaParams, sk: &[u8]) -> Option<Vec<u8>> {
    (sk.len() == p.private_key_len()).then(|| sk[2 * p.n..].to_vec())
}

pub fn slh_dsa_private_key_consistent(p: &SlhDsaParams, sk: &[u8]) -> bool {
    if sk.len() != p.private_key_len() {
        return false;
    }
    let n = p.n;
    match slh_dsa_keygen_internal(p, &sk[..n], &sk[n..2 * n], &sk[2 * n..3 * n]) {
        Ok((_, pk)) => ct_eq(&pk[n..], &sk[3 * n..]),
        Err(_) => false,
    }
}

fn digest_split(p: &SlhDsaParams, digest: &[u8]) -> (Vec<u8>, u64, u32) {
    let md_len = (p.k * p.a).div_ceil(8);
    let tree_bits = p.h - p.hp;
    let tree_len = tree_bits.div_ceil(8);
    let leaf_len = p.hp.div_ceil(8);
    let md = digest[..md_len].to_vec();
    let tree = to_int(&digest[md_len..md_len + tree_len]);
    let tree = if tree_bits >= 64 {
        tree
    } else {
        tree & ((1u64 << tree_bits) - 1)
    };
    let leaf = to_int(&digest[md_len + tree_len..md_len + tree_len + leaf_len]);
    let leaf = (leaf & ((1u64 << p.hp) - 1)) as u32;
    (md, tree, leaf)
}

pub fn slh_dsa_sign_internal(
    p: &SlhDsaParams,
    sk: &[u8],
    msg: &[u8],
    addrnd: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if sk.len() != p.private_key_len() {
        return Err("SLH-DSA: private key length mismatch".into());
    }
    let n = p.n;
    let (sk_seed, sk_prf, pk_seed, pk_root) =
        (&sk[..n], &sk[n..2 * n], &sk[2 * n..3 * n], &sk[3 * n..]);
    let opt_rand = addrnd.unwrap_or(pk_seed);
    if opt_rand.len() != n {
        return Err("SLH-DSA: addrnd length mismatch".into());
    }
    let c = Ctx {
        p: *p,
        pk_seed,
        sk_seed,
    };
    let r = prf_msg(p, sk_prf, opt_rand, msg);
    let digest = h_msg(p, &r, pk_seed, pk_root, msg);
    let (md, idx_tree, idx_leaf) = digest_split(p, &digest);
    let mut adrs = Adrs::default();
    adrs.set_tree(idx_tree);
    adrs.set_type_and_clear(FORS_TREE);
    adrs.set_key_pair(idx_leaf);
    let sig_fors = fors_sign(&c, &md, &mut adrs);
    let pk_fors = fors_pk_from_sig(&c, &sig_fors, &md, &mut adrs);
    let sig_ht = ht_sign(&c, &pk_fors, idx_tree, idx_leaf);
    let mut sig = r;
    sig.extend(sig_fors);
    sig.extend(sig_ht);
    Ok(sig)
}

pub fn slh_dsa_verify_internal(p: &SlhDsaParams, pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    if pk.len() != p.public_key_len() || sig.len() != p.signature_len() {
        return false;
    }
    let n = p.n;
    let (pk_seed, pk_root) = (&pk[..n], &pk[n..]);
    let c = Ctx {
        p: *p,
        pk_seed,
        sk_seed: &[],
    };
    let r = &sig[..n];
    let fors_len = p.k * (1 + p.a) * n;
    let sig_fors = &sig[n..n + fors_len];
    let sig_ht = &sig[n + fors_len..];
    let digest = h_msg(p, r, pk_seed, pk_root, msg);
    let (md, idx_tree, idx_leaf) = digest_split(p, &digest);
    let mut adrs = Adrs::default();
    adrs.set_tree(idx_tree);
    adrs.set_type_and_clear(FORS_TREE);
    adrs.set_key_pair(idx_leaf);
    let pk_fors = fors_pk_from_sig(&c, sig_fors, &md, &mut adrs);
    ht_verify(&c, &pk_fors, sig_ht, idx_tree, idx_leaf, pk_root)
}

fn pure_message(msg: &[u8], ctx: &[u8]) -> Result<Vec<u8>, String> {
    if ctx.len() > 255 {
        return Err("SLH-DSA: context must be at most 255 bytes".into());
    }
    let mut m = vec![0u8, ctx.len() as u8];
    m.extend_from_slice(ctx);
    m.extend_from_slice(msg);
    Ok(m)
}

pub fn slh_dsa_sign(
    p: &SlhDsaParams,
    sk: &[u8],
    msg: &[u8],
    ctx: &[u8],
    deterministic: bool,
) -> Result<Vec<u8>, String> {
    let m = pure_message(msg, ctx)?;
    if deterministic {
        return slh_dsa_sign_internal(p, sk, &m, None);
    }
    let mut addrnd = vec![0u8; p.n];
    crate::get_random_values(&mut addrnd).map_err(|e| e.to_string())?;
    slh_dsa_sign_internal(p, sk, &m, Some(&addrnd))
}

pub fn slh_dsa_verify(p: &SlhDsaParams, pk: &[u8], msg: &[u8], sig: &[u8], ctx: &[u8]) -> bool {
    match pure_message(msg, ctx) {
        Ok(m) => slh_dsa_verify_internal(p, pk, &m, sig),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn node_vectors() -> Vec<(SlhDsaParams, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>)> {
        include_str!("testdata/slhdsa_node_v26.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('|').collect();
                (
                    slh_dsa_params_by_name(f[0]).unwrap(),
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
    fn keygen_reproduces_all_node_fixture_keys() {
        let vectors = node_vectors();
        let mut seen = std::collections::BTreeSet::new();
        for (p, sk, pk, _, _, sig) in &vectors {
            if !sig.is_empty() {
                continue;
            }
            let n = p.n;
            let (sk2, pk2) =
                slh_dsa_keygen_internal(p, &sk[..n], &sk[n..2 * n], &sk[2 * n..3 * n]).unwrap();
            assert_eq!(&pk2, pk, "{}", p.name);
            assert_eq!(&sk2, sk, "{}", p.name);
            assert!(slh_dsa_private_key_consistent(p, sk));
            seen.insert(p.name);
        }
        assert_eq!(seen.len(), 12);
    }

    #[test]
    fn node_signatures_verify() {
        let mut checked = 0;
        for (p, sk, pk, msg, ctx, sig) in node_vectors() {
            if sig.is_empty() {
                continue;
            }
            assert!(slh_dsa_verify(&p, &pk, &msg, &sig, &ctx), "{}", p.name);
            assert!(!slh_dsa_verify(&p, &pk, &msg, &sig, b"other"), "{}", p.name);
            assert!(!slh_dsa_verify(&p, &pk, b"other", &sig, &ctx), "{}", p.name);
            let ours = slh_dsa_sign(&p, &sk, &msg, &ctx, false).unwrap();
            assert!(slh_dsa_verify(&p, &pk, &msg, &ours, &ctx), "{}", p.name);
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    #[test]
    fn signature_lengths_match_fips205_table2() {
        let want = [
            7856, 7856, 17088, 17088, 16224, 16224, 35664, 35664, 29792, 29792, 49856, 49856,
        ];
        for (p, w) in SLH_DSA_ALL.iter().zip(want) {
            assert_eq!(p.signature_len(), w, "{}", p.name);
        }
    }

    #[test]
    fn sign_verify_roundtrip_fast_sets() {
        for p in SLH_DSA_ALL.iter().filter(|p| p.name.ends_with('f')) {
            let (sk, pk) = slh_dsa_keygen(p).unwrap();
            assert!(slh_dsa_private_key_consistent(p, &sk));
            let sig = slh_dsa_sign(p, &sk, b"msg", b"", false).unwrap();
            assert!(slh_dsa_verify(p, &pk, b"msg", &sig, b""), "{}", p.name);
            assert!(!slh_dsa_verify(p, &pk, b"msh", &sig, b""), "{}", p.name);
            assert!(!slh_dsa_verify(p, &pk, b"msg", &sig, b"x"), "{}", p.name);
        }
    }
}
