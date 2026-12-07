
use rusty_asn1_der::{
    DerReader, DerValue, TAG_INTEGER, TAG_OCTET_STRING, TAG_OID, TAG_SEQUENCE, TAG_SET,
};

pub struct Pkcs12Contents {
    pub private_key_der: Option<Vec<u8>>,
    pub certificates: Vec<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pkcs12Error {

    MacVerifyFailure,

    Unsupported,

    Asn1(&'static str),
}

impl Pkcs12Error {
    pub fn message(&self) -> &'static str {
        match self {
            Pkcs12Error::MacVerifyFailure => "mac verify failure",
            Pkcs12Error::Unsupported => "Unsupported PKCS12 PFX data",
            Pkcs12Error::Asn1(reason) => reason,
        }
    }
}

const OID_DATA: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x01];
const OID_ENCRYPTED_DATA: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x06];
const OID_KEY_BAG: &[u8] = &[
    0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x0C, 0x0A, 0x01, 0x01,
];
const OID_SHROUDED_KEY_BAG: &[u8] = &[
    0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x0C, 0x0A, 0x01, 0x02,
];
const OID_CERT_BAG: &[u8] = &[
    0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x0C, 0x0A, 0x01, 0x03,
];
const OID_X509_CERTIFICATE: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x16, 0x01];
const OID_LOCAL_KEY_ID: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x15];
const OID_PBE_SHA1_3DES: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x0C, 0x01, 0x03];
const OID_PBES2: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x05, 0x0D];
const OID_PBKDF2: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x05, 0x0C];
const OID_HMAC_SHA1: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x02, 0x07];
const OID_HMAC_SHA256: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x02, 0x09];
const OID_AES128_CBC: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x02];
const OID_AES256_CBC: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2A];
const OID_SHA1: &[u8] = &[0x2B, 0x0E, 0x03, 0x02, 0x1A];
const OID_SHA256: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];

const MAX_ITERATIONS: u64 = 10_000_000;

type R<T> = Result<T, Pkcs12Error>;

fn bad<T>() -> R<T> {
    Err(Pkcs12Error::Unsupported)
}

fn tlv<'a>(rd: &mut DerReader<'a>, tag: u8) -> R<DerValue<'a>> {
    rd.read_tag(tag).map_err(|_| Pkcs12Error::Unsupported)
}

fn any<'a>(rd: &mut DerReader<'a>) -> R<DerValue<'a>> {
    rd.read_tlv().map_err(|_| Pkcs12Error::Unsupported)
}

fn small_uint(content: &[u8]) -> R<u64> {
    if content.is_empty() || content.len() > 8 || content[0] & 0x80 != 0 {
        return bad();
    }
    Ok(content.iter().fold(0u64, |acc, b| (acc << 8) | *b as u64))
}

fn explicit0<'a>(rd: &mut DerReader<'a>) -> R<DerReader<'a>> {
    let v = any(rd)?;
    if v.tag != 0xA0 {
        return bad();
    }
    Ok(DerReader::new(v.content))
}

#[derive(Clone, Copy)]
enum Hash {
    Sha1,
    Sha256,
}

impl Hash {
    fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Hash::Sha1 => rusty_web_crypto::digest_sha1(data).to_vec(),
            Hash::Sha256 => rusty_web_crypto::digest_sha256(data).to_vec(),
        }
    }
    fn hmac(self, key: &[u8], data: &[u8]) -> Vec<u8> {
        match self {
            Hash::Sha1 => rusty_web_crypto::hmac_sha1(key, data).to_vec(),
            Hash::Sha256 => rusty_web_crypto::hmac_sha256(key, data).to_vec(),
        }
    }
    fn len(self) -> usize {
        match self {
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
        }
    }
}

fn bmp_password(password: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(password.len() * 2 + 2);
    for unit in password.encode_utf16() {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}

fn pkcs12_kdf(
    hash: Hash,
    password: &[u8],
    salt: &[u8],
    id: u8,
    iterations: u64,
    n: usize,
) -> Vec<u8> {
    const V: usize = 64;
    let fill = |src: &[u8]| -> Vec<u8> {
        if src.is_empty() {
            return Vec::new();
        }
        let len = V * src.len().div_ceil(V);
        (0..len).map(|i| src[i % src.len()]).collect()
    };
    let d = vec![id; V];
    let mut i_buf = fill(salt);
    i_buf.extend_from_slice(&fill(password));
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let mut a = hash.digest(&[d.as_slice(), i_buf.as_slice()].concat());
        for _ in 1..iterations {
            a = hash.digest(&a);
        }
        out.extend_from_slice(&a);
        if out.len() >= n {
            break;
        }
        let b: Vec<u8> = (0..V).map(|k| a[k % a.len()]).collect();
        for block in i_buf.chunks_mut(V) {

            let mut carry = 1u16;
            for k in (0..V).rev() {
                let sum = block[k] as u16 + b[k] as u16 + carry;
                block[k] = sum as u8;
                carry = sum >> 8;
            }
        }
    }
    out.truncate(n);
    out
}

fn decrypt(alg: &[u8], ciphertext: &[u8], password: &str) -> R<Vec<u8>> {
    let mut rd = DerReader::new(alg);
    let oid = tlv(&mut rd, TAG_OID)?;
    if oid.content == OID_PBE_SHA1_3DES {
        let params = tlv(&mut rd, TAG_SEQUENCE)?;
        let mut pr = DerReader::new(params.content);
        let salt = tlv(&mut pr, TAG_OCTET_STRING)?.content;
        let iterations = small_uint(tlv(&mut pr, TAG_INTEGER)?.content)?;
        if iterations == 0 || iterations > MAX_ITERATIONS {
            return bad();
        }
        let pass = bmp_password(password);
        let key = pkcs12_kdf(Hash::Sha1, &pass, salt, 1, iterations, 24);
        let iv = pkcs12_kdf(Hash::Sha1, &pass, salt, 2, iterations, 8);
        return crate::crypto::des_ede3_cbc_decrypt_padded(&key, &iv, ciphertext)
            .map_err(|_| Pkcs12Error::MacVerifyFailure);
    }
    if oid.content == OID_PBES2 {
        let params = tlv(&mut rd, TAG_SEQUENCE)?;
        let mut pr = DerReader::new(params.content);

        let kdf = tlv(&mut pr, TAG_SEQUENCE)?;
        let mut kr = DerReader::new(kdf.content);
        if tlv(&mut kr, TAG_OID)?.content != OID_PBKDF2 {
            return bad();
        }
        let kdf_params = tlv(&mut kr, TAG_SEQUENCE)?;
        let mut kp = DerReader::new(kdf_params.content);
        let salt = tlv(&mut kp, TAG_OCTET_STRING)?.content;
        let iterations = small_uint(tlv(&mut kp, TAG_INTEGER)?.content)?;
        if iterations == 0 || iterations > MAX_ITERATIONS {
            return bad();
        }
        let mut prf = Hash::Sha1;
        while !kp.is_empty() {
            let v = any(&mut kp)?;
            if v.tag == TAG_INTEGER {
                continue;
            }
            if v.tag != TAG_SEQUENCE {
                return bad();
            }
            let mut prd = DerReader::new(v.content);
            prf = match tlv(&mut prd, TAG_OID)?.content {
                o if o == OID_HMAC_SHA1 => Hash::Sha1,
                o if o == OID_HMAC_SHA256 => Hash::Sha256,
                _ => return bad(),
            };
        }

        let scheme = tlv(&mut pr, TAG_SEQUENCE)?;
        let mut sr = DerReader::new(scheme.content);
        let key_len = match tlv(&mut sr, TAG_OID)?.content {
            o if o == OID_AES128_CBC => 16,
            o if o == OID_AES256_CBC => 32,
            _ => return bad(),
        };
        let iv = tlv(&mut sr, TAG_OCTET_STRING)?.content;

        let key = match prf {
            Hash::Sha1 => rusty_web_crypto::pbkdf2_hmac_sha1(
                password.as_bytes(),
                salt,
                iterations as u32,
                key_len,
            ),
            Hash::Sha256 => rusty_web_crypto::pbkdf2_hmac_sha256(
                password.as_bytes(),
                salt,
                iterations as u32,
                key_len,
            ),
        };
        return rusty_web_crypto::aes_cbc_decrypt(&key, iv, ciphertext)
            .map_err(|_| Pkcs12Error::MacVerifyFailure);
    }
    bad()
}

#[derive(Default)]
struct Bags {
    keys: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    certs: Vec<(Vec<u8>, Option<Vec<u8>>)>,
}

fn local_key_id(attributes: Option<DerValue<'_>>) -> Option<Vec<u8>> {
    let attrs = attributes?;
    let mut rd = DerReader::new(attrs.content);
    while let Ok(attr) = rd.read_tag(TAG_SEQUENCE) {
        let mut ar = DerReader::new(attr.content);
        let oid = ar.read_tag(TAG_OID).ok()?;
        if oid.content == OID_LOCAL_KEY_ID {
            let set = ar.read_tag(TAG_SET).ok()?;
            let mut sr = DerReader::new(set.content);
            return sr
                .read_tag(TAG_OCTET_STRING)
                .ok()
                .map(|v| v.content.to_vec());
        }
    }
    None
}

fn read_safe_contents(der: &[u8], password: &str, bags: &mut Bags) -> R<()> {
    let mut outer = DerReader::new(der);
    let seq = tlv(&mut outer, TAG_SEQUENCE)?;
    let mut rd = DerReader::new(seq.content);
    while !rd.is_empty() {
        let bag = tlv(&mut rd, TAG_SEQUENCE)?;
        let mut br = DerReader::new(bag.content);
        let bag_id = tlv(&mut br, TAG_OID)?.content;
        let mut value = explicit0(&mut br)?;
        let attributes = if br.is_empty() {
            None
        } else {
            Some(tlv(&mut br, TAG_SET)?)
        };
        let key_id = local_key_id(attributes);
        if bag_id == OID_KEY_BAG {
            let info = any(&mut value)?;
            bags.keys.push((der_of(&info), key_id));
        } else if bag_id == OID_SHROUDED_KEY_BAG {
            let epki = tlv(&mut value, TAG_SEQUENCE)?;
            let mut er = DerReader::new(epki.content);
            let alg = tlv(&mut er, TAG_SEQUENCE)?;
            let data = tlv(&mut er, TAG_OCTET_STRING)?;
            bags.keys
                .push((decrypt(alg.content, data.content, password)?, key_id));
        } else if bag_id == OID_CERT_BAG {
            let cert_bag = tlv(&mut value, TAG_SEQUENCE)?;
            let mut cr = DerReader::new(cert_bag.content);
            if tlv(&mut cr, TAG_OID)?.content != OID_X509_CERTIFICATE {
                continue;
            }
            let mut inner = explicit0(&mut cr)?;
            let cert = tlv(&mut inner, TAG_OCTET_STRING)?;
            bags.certs.push((cert.content.to_vec(), key_id));
        }

    }
    Ok(())
}

fn der_of(v: &DerValue<'_>) -> Vec<u8> {
    rusty_asn1_der::enc_tlv(v.tag, v.content)
}

fn envelope_asn1_error(pfx: &[u8]) -> Option<&'static str> {
    if pfx.is_empty() {
        return Some("not enough data");
    }
    if pfx.len() < 2 {
        return Some("header too long");
    }
    let first = pfx[1];
    let (length, header) = if first < 0x80 {
        (first as usize, 2usize)
    } else if first == 0x80 {
        return None;
    } else {
        let n = (first & 0x7f) as usize;
        if n > 4 || pfx.len() < 2 + n {
            return Some("header too long");
        }
        let length = pfx[2..2 + n]
            .iter()
            .fold(0usize, |acc, b| (acc << 8) | *b as usize);
        if length > pfx.len() - (2 + n) {
            return Some("header too long");
        }
        (length, 2 + n)
    };
    if length > pfx.len() - header {
        return Some("not enough data");
    }
    if pfx[0] != TAG_SEQUENCE {
        return Some("wrong tag");
    }
    let mut rd = DerReader::new(&pfx[header..header + length]);
    if rd.read_tlv().is_err() || rd.is_empty() || rd.read_tlv().is_err() {
        return Some("field missing");
    }
    None
}

pub fn parse_pkcs12(pfx: &[u8], password: &str) -> R<Pkcs12Contents> {
    if let Some(reason) = envelope_asn1_error(pfx) {
        return Err(Pkcs12Error::Asn1(reason));
    }
    let mut top = DerReader::new(pfx);
    let pfx_seq = tlv(&mut top, TAG_SEQUENCE)?;
    let mut rd = DerReader::new(pfx_seq.content);
    if small_uint(tlv(&mut rd, TAG_INTEGER)?.content)? != 3 {
        return bad();
    }

    let auth_safe = tlv(&mut rd, TAG_SEQUENCE)?;
    let mut ar = DerReader::new(auth_safe.content);
    if tlv(&mut ar, TAG_OID)?.content != OID_DATA {
        return bad();
    }
    let mut ar0 = explicit0(&mut ar)?;
    let auth_octets = tlv(&mut ar0, TAG_OCTET_STRING)?.content;

    if !rd.is_empty() {
        let mac_data = tlv(&mut rd, TAG_SEQUENCE)?;
        let mut mr = DerReader::new(mac_data.content);
        let digest_info = tlv(&mut mr, TAG_SEQUENCE)?;
        let mut dr = DerReader::new(digest_info.content);
        let alg = tlv(&mut dr, TAG_SEQUENCE)?;
        let mut alr = DerReader::new(alg.content);
        let hash = match tlv(&mut alr, TAG_OID)?.content {
            o if o == OID_SHA1 => Hash::Sha1,
            o if o == OID_SHA256 => Hash::Sha256,
            _ => return bad(),
        };
        let expected = tlv(&mut dr, TAG_OCTET_STRING)?.content;
        let salt = tlv(&mut mr, TAG_OCTET_STRING)?.content;
        let iterations = if mr.is_empty() {
            1
        } else {
            small_uint(tlv(&mut mr, TAG_INTEGER)?.content)?
        };
        if iterations == 0 || iterations > MAX_ITERATIONS {
            return bad();
        }
        let key = pkcs12_kdf(
            hash,
            &bmp_password(password),
            salt,
            3,
            iterations,
            hash.len(),
        );
        let mac = hash.hmac(&key, auth_octets);
        if !crate::crypto::constant_time_eq(&mac, expected) {

            return Err(Pkcs12Error::MacVerifyFailure);
        }
    }
    let mut bags = Bags::default();
    let mut safes_outer = DerReader::new(auth_octets);
    let safes = tlv(&mut safes_outer, TAG_SEQUENCE)?;
    let mut sr = DerReader::new(safes.content);
    while !sr.is_empty() {
        let info = tlv(&mut sr, TAG_SEQUENCE)?;
        let mut ir = DerReader::new(info.content);
        let content_type = tlv(&mut ir, TAG_OID)?.content;
        let mut content = explicit0(&mut ir)?;
        if content_type == OID_DATA {
            let octets = tlv(&mut content, TAG_OCTET_STRING)?.content;
            read_safe_contents(octets, password, &mut bags)?;
        } else if content_type == OID_ENCRYPTED_DATA {

            let encrypted = tlv(&mut content, TAG_SEQUENCE)?;
            let mut er = DerReader::new(encrypted.content);
            tlv(&mut er, TAG_INTEGER)?;
            let eci = tlv(&mut er, TAG_SEQUENCE)?;
            let mut ecr = DerReader::new(eci.content);
            tlv(&mut ecr, TAG_OID)?;
            let alg = tlv(&mut ecr, TAG_SEQUENCE)?;
            let data = any(&mut ecr)?;
            let ciphertext = match data.tag {
                0x80 => data.content.to_vec(),

                0xA0 => {
                    let mut fr = DerReader::new(data.content);
                    let mut out = Vec::new();
                    while !fr.is_empty() {
                        out.extend_from_slice(tlv(&mut fr, TAG_OCTET_STRING)?.content);
                    }
                    out
                }
                _ => return bad(),
            };
            let plain = decrypt(alg.content, &ciphertext, password)?;
            read_safe_contents(&plain, password, &mut bags)?;
        } else {
            return bad();
        }
    }

    let key = bags.keys.into_iter().next();
    let key_id = key.as_ref().and_then(|(_, id)| id.clone());
    let leaf_index = key_id
        .as_ref()
        .and_then(|id| {
            bags.certs
                .iter()
                .position(|(_, cid)| cid.as_ref() == Some(id))
        })
        .unwrap_or(0);
    let mut certificates: Vec<Vec<u8>> = Vec::with_capacity(bags.certs.len());
    if leaf_index < bags.certs.len() {
        certificates.push(bags.certs[leaf_index].0.clone());
    }
    for (index, (cert, _)) in bags.certs.into_iter().enumerate() {
        if index != leaf_index {
            certificates.push(cert);
        }
    }
    Ok(Pkcs12Contents {
        private_key_der: key.map(|(der, _)| der),
        certificates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_non_pfx_bytes() {

        assert_eq!(
            parse_pkcs12(b"not der", "").err(),
            Some(Pkcs12Error::Asn1("not enough data"))
        );

        assert_eq!(
            parse_pkcs12(b"sample", "").err(),
            Some(Pkcs12Error::Asn1("not enough data"))
        );
        assert_eq!(
            parse_pkcs12(b"x", "").err(),
            Some(Pkcs12Error::Asn1("header too long"))
        );
        assert_eq!(
            parse_pkcs12(&[0x30, 0x82, 0xff, 0xff], "").err(),
            Some(Pkcs12Error::Asn1("header too long"))
        );
        assert_eq!(
            parse_pkcs12(&[0x30, 0x03, 0x02, 0x01, 0x05], "").err(),
            Some(Pkcs12Error::Asn1("field missing"))
        );
        assert_eq!(
            parse_pkcs12(&[0x04, 0x02, 0x00, 0x00], "").err(),
            Some(Pkcs12Error::Asn1("wrong tag"))
        );
        assert_eq!(
            parse_pkcs12(&[], "").err(),
            Some(Pkcs12Error::Asn1("not enough data"))
        );
    }
}
