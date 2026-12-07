
use std::collections::{BTreeMap, VecDeque};

pub const DTLS12: [u8; 2] = [0xfe, 0xfd];
pub const DTLS10: [u8; 2] = [0xfe, 0xff];

const CT_CCS: u8 = 20;
const CT_ALERT: u8 = 21;
const CT_HANDSHAKE: u8 = 22;
const CT_APP: u8 = 23;

const HT_CLIENT_HELLO: u8 = 1;
const HT_NEW_SESSION_TICKET: u8 = 4;
const HT_SERVER_HELLO: u8 = 2;
const HT_HELLO_VERIFY_REQUEST: u8 = 3;
const HT_CERTIFICATE: u8 = 11;
const HT_SERVER_KEY_EXCHANGE: u8 = 12;
const HT_CERTIFICATE_REQUEST: u8 = 13;
const HT_CERTIFICATE_VERIFY: u8 = 15;
const HT_SERVER_HELLO_DONE: u8 = 14;
const HT_CLIENT_KEY_EXCHANGE: u8 = 16;
const HT_FINISHED: u8 = 20;

pub const SUITE_ECDHE_RSA_AES128_GCM_SHA256: u16 = 0xc02f;

pub const SUITE_ECDHE_PSK_AES128_GCM_SHA256: u16 = 0xd001;

pub const SUITE_PSK_AES128_CCM8: u16 = 0xc0a8;

const SUITES: &[(&str, &str, u16)] = &[
    (
        "ECDHE-RSA-AES128-GCM-SHA256",
        "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
        SUITE_ECDHE_RSA_AES128_GCM_SHA256,
    ),
    (
        "ECDHE-PSK-AES128-GCM-SHA256",
        "TLS_ECDHE_PSK_WITH_AES_128_GCM_SHA256",
        SUITE_ECDHE_PSK_AES128_GCM_SHA256,
    ),
    (
        "PSK-AES128-CCM8",
        "TLS_PSK_WITH_AES_128_CCM_8",
        SUITE_PSK_AES128_CCM8,
    ),
];

const UNSERVED_SUITES: &[(&str, u16)] = &[
    ("ECDHE-RSA-AES256-GCM-SHA384", 0xc030),
    ("ECDHE-ECDSA-AES128-GCM-SHA256", 0xc02b),
    ("ECDHE-ECDSA-AES256-GCM-SHA384", 0xc02c),
    ("ECDHE-RSA-CHACHA20-POLY1305", 0xcca8),
    ("ECDHE-ECDSA-CHACHA20-POLY1305", 0xcca9),
    ("ECDHE-RSA-AES128-SHA256", 0xc027),
    ("ECDHE-RSA-AES256-SHA384", 0xc028),
    ("ECDHE-RSA-AES128-SHA", 0xc013),
    ("ECDHE-RSA-AES256-SHA", 0xc014),
    ("AES128-GCM-SHA256", 0x009c),
    ("AES256-GCM-SHA384", 0x009d),
    ("AES128-SHA256", 0x003c),
    ("AES256-SHA256", 0x003d),
    ("AES128-SHA", 0x002f),
    ("AES256-SHA", 0x0035),
    ("PSK-AES128-GCM-SHA256", 0x00a8),
    ("PSK-AES256-GCM-SHA384", 0x00a9),
    ("PSK-AES128-CCM", 0xc0a4),
    ("ECDHE-PSK-AES256-GCM-SHA384", 0xd002),
    ("ECDHE-PSK-CHACHA20-POLY1305", 0xccac),
];

fn is_psk_suite(suite: u16) -> bool {
    suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 || suite == SUITE_PSK_AES128_CCM8
}

const SERVER_SUITE_ORDER: &[u16] = &[
    SUITE_ECDHE_PSK_AES128_GCM_SHA256,
    SUITE_PSK_AES128_CCM8,
    SUITE_ECDHE_RSA_AES128_GCM_SHA256,
];
const GROUP_X25519: u16 = 0x001d;
const GROUP_SECP256R1: u16 = 0x0017;

pub const DEFAULT_GROUPS: &[u16] = &[GROUP_X25519, GROUP_SECP256R1];

pub fn parse_curve_list(list: &str) -> Option<Vec<u16>> {
    let mut out = Vec::new();
    for t in list.split(':').map(str::trim).filter(|t| !t.is_empty()) {
        let g = match t.to_ascii_lowercase().as_str() {
            "auto" => {
                for g in DEFAULT_GROUPS {
                    if !out.contains(g) {
                        out.push(*g);
                    }
                }
                continue;
            }
            "x25519" => GROUP_X25519,
            "p-256" | "prime256v1" | "secp256r1" => GROUP_SECP256R1,
            _ => return None,
        };
        if !out.contains(&g) {
            out.push(g);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}
const SIG_RSA_PKCS1_SHA256: u16 = 0x0401;

const EXT_SERVER_NAME: u16 = 0x0000;
const EXT_SUPPORTED_GROUPS: u16 = 0x000a;
const EXT_EC_POINT_FORMATS: u16 = 0x000b;
const EXT_SIGNATURE_ALGORITHMS: u16 = 0x000d;
const EXT_ALPN: u16 = 0x0010;
const EXT_EXTENDED_MASTER_SECRET: u16 = 0x0017;
const EXT_RENEGOTIATION_INFO: u16 = 0xff01;
const EXT_SESSION_TICKET: u16 = 0x0023;
const EXT_USE_SRTP: u16 = 0x000e;

const SRTP_PROFILES: &[(&str, u16)] = &[
    ("SRTP_AES128_CM_SHA1_80", 0x0001),
    ("SRTP_AES128_CM_SHA1_32", 0x0002),
    ("SRTP_AEAD_AES_128_GCM", 0x0007),
    ("SRTP_AEAD_AES_256_GCM", 0x0008),
];

pub fn parse_srtp_profiles(list: &str) -> Option<Vec<u16>> {
    let mut out = Vec::new();
    for t in list.split(':').map(str::trim).filter(|t| !t.is_empty()) {
        let (_, id) = SRTP_PROFILES.iter().find(|(n, _)| *n == t)?;
        if !out.contains(id) {
            out.push(*id);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn srtp_profile_name(id: u16) -> Option<&'static str> {
    SRTP_PROFILES
        .iter()
        .find(|(_, i)| *i == id)
        .map(|(n, _)| *n)
}
pub const TICKET_KEYS_LEN: usize = 80;
const TICKET_LIFETIME_SECS: u32 = 7200;

const ALERT_WARNING: u8 = 1;
const ALERT_FATAL: u8 = 2;
const ALERT_CLOSE_NOTIFY: u8 = 0;
const ALERT_HANDSHAKE_FAILURE: u8 = 40;
const ALERT_BAD_CERTIFICATE: u8 = 42;
const ALERT_UNKNOWN_CA: u8 = 48;
const ALERT_UNRECOGNIZED_NAME: u8 = 112;
const ALERT_UNKNOWN_PSK_IDENTITY: u8 = 115;
const ALERT_DECODE_ERROR: u8 = 50;
const ALERT_DECRYPT_ERROR: u8 = 51;
const ALERT_NO_APPLICATION_PROTOCOL: u8 = 120;

const RECORD_HEADER: usize = 13;
pub const MAX_RECORD_PLAINTEXT: usize = 16384;
const HANDSHAKE_HEADER: usize = 12;
const GCM_OVERHEAD: usize = 8 + 16;
const INITIAL_RTO_MS: u64 = 1000;
const MAX_RTO_MS: u64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DtlsError {
    Decode(&'static str),
    Crypto(String),
    Handshake(String),
    Alert { level: u8, description: u8 },
    Closed,
}

impl std::fmt::Display for DtlsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DtlsError::Decode(m) => write!(f, "DTLS decode error: {m}"),
            DtlsError::Crypto(m) => write!(f, "DTLS crypto error: {m}"),
            DtlsError::Handshake(m) => write!(f, "DTLS handshake error: {m}"),
            DtlsError::Alert { level, description } => {
                write!(
                    f,
                    "DTLS alert received: {} (level {level}, description {description})",
                    alert_name(*description)
                )
            }
            DtlsError::Closed => write!(f, "DTLS session closed"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {

    HandshakeComplete {
        protocol: String,
        cipher: String,
        alpn: Option<String>,
    },
    Data(Vec<u8>),

    PeerClosed,

    Keylog(String),

    PskNeeded {
        identity: Option<String>,
    },

    Error(String),
}

#[derive(Clone, Default)]
pub struct ClientConfig {
    pub server_name: Option<String>,
    pub alpn: Vec<Vec<u8>>,

    pub ca_der: Vec<Vec<u8>>,
    pub reject_unauthorized: bool,

    pub verify_host: Option<String>,

    pub groups: Vec<u16>,

    pub resume: Option<Vec<u8>>,

    pub srtp_profiles: Vec<u16>,

    pub suites: Vec<u16>,

    pub psk: Option<(Vec<u8>, Vec<u8>)>,

    pub psk_callback: bool,

    pub cert_chain_der: Vec<Vec<u8>>,
    pub rsa_n: Vec<u8>,
    pub rsa_d: Vec<u8>,
    pub mtu: usize,
}

#[derive(Clone)]
pub struct ServerConfig {
    pub cert_chain_der: Vec<Vec<u8>>,
    pub rsa_n: Vec<u8>,
    pub rsa_d: Vec<u8>,
    pub alpn: Vec<Vec<u8>>,
    pub mtu: usize,

    pub request_cert: bool,

    pub groups: Vec<u16>,

    pub srtp_profiles: Vec<u16>,

    pub suites: Vec<u16>,

    pub psk: bool,

    pub psk_hint: Option<Vec<u8>>,

    pub refuse: Option<String>,

    pub ticket_keys: [u8; TICKET_KEYS_LEN],

    pub reject_unauthorized: bool,
    pub ca_der: Vec<Vec<u8>>,
}

impl ServerConfig {

    pub fn psk_only() -> Result<Self, DtlsError> {
        let mut cfg = ServerConfig::from_parts(Vec::new(), Vec::new(), Vec::new())?;
        cfg.psk = true;
        Ok(cfg)
    }

    fn has_certificate(&self) -> bool {
        !self.cert_chain_der.is_empty()
    }

    pub fn from_pem(cert_pem: &str, key_pem: &str) -> Result<Self, DtlsError> {
        let (chain, n, d) = load_rsa_credentials(cert_pem, key_pem)?;
        ServerConfig::from_parts(chain, n, d)
    }

    fn from_parts(chain: Vec<Vec<u8>>, n: Vec<u8>, d: Vec<u8>) -> Result<Self, DtlsError> {
        Ok(ServerConfig {
            cert_chain_der: chain,
            rsa_n: n,
            rsa_d: d,
            alpn: Vec::new(),
            mtu: 1200,
            request_cert: false,
            groups: Vec::new(),
            srtp_profiles: Vec::new(),
            suites: Vec::new(),
            psk: false,
            psk_hint: None,
            refuse: None,
            ticket_keys: {
                let mut k = [0u8; TICKET_KEYS_LEN];
                fill_random(&mut k)?;
                k
            },
            reject_unauthorized: true,
            ca_der: Vec::new(),
        })
    }
}

pub fn alert_name(description: u8) -> &'static str {
    match description {
        0 => "close notify",
        10 => "unexpected message",
        20 => "bad record mac",
        40 => "handshake failure",
        42 => "bad certificate",
        43 => "unsupported certificate",
        44 => "certificate revoked",
        45 => "certificate expired",
        46 => "certificate unknown",
        47 => "illegal parameter",
        48 => "unknown ca",
        50 => "decode error",
        51 => "decrypt error",
        70 => "protocol version",
        80 => "internal error",
        112 => "unrecognized name",
        115 => "unknown psk identity",
        116 => "certificate required",
        120 => "no application protocol",
        _ => "unknown alert",
    }
}

pub fn load_rsa_credentials(
    cert_pem: &str,
    key_pem: &str,
) -> Result<(Vec<Vec<u8>>, Vec<u8>, Vec<u8>), DtlsError> {
    let chain = rusty_x509::pem_all_to_der(cert_pem);
    if chain.is_empty() {
        return Err(DtlsError::Handshake("no certificate in cert PEM".into()));
    }
    let leaf = rusty_x509::parse_certificate(&chain[0])
        .map_err(|e| DtlsError::Handshake(format!("invalid certificate: {e:?}")))?;
    let (n, d) = rusty_tls::parse_rsa_private_key_pem(key_pem)
        .map_err(|e| DtlsError::Handshake(format!("invalid private key: {e:?}")))?;
    match &leaf.subject_public_key_info.key {
        rusty_x509::PublicKey::Rsa { n: cert_n, .. } if strip_zeros(cert_n) == strip_zeros(&n) => {
            Ok((chain, n, d))
        }
        rusty_x509::PublicKey::Rsa { .. } => {
            Err(DtlsError::Handshake("key values mismatch".into()))
        }
        _ => Err(DtlsError::Handshake(
            "unsupported certificate key type".into(),
        )),
    }
}

pub fn complete_chain(mut chain: Vec<Vec<u8>>, ca: &[Vec<u8>]) -> Vec<Vec<u8>> {
    for _ in 0..8 {
        let Some(last) = chain
            .last()
            .and_then(|d| rusty_x509::parse_certificate(d).ok())
        else {
            break;
        };
        if last.subject.raw_der == last.issuer.raw_der {
            break;
        }
        let Some(issuer) = ca.iter().find(|d| {
            rusty_x509::parse_certificate(d)
                .map(|c| c.subject.raw_der == last.issuer.raw_der)
                .unwrap_or(false)
        }) else {
            break;
        };
        if chain.contains(issuer) {
            break;
        }
        chain.push(issuer.clone());
    }
    chain
}

fn strip_zeros(b: &[u8]) -> &[u8] {
    let i = b.iter().position(|&x| x != 0).unwrap_or(b.len());
    &b[i..]
}

#[derive(Debug, PartialEq, Eq)]
pub enum ListenOutcome {

    Reply(Vec<u8>),

    Accept,

    Drop,
}

fn cookie_for(secret: &[u8], peer: &[u8]) -> Vec<u8> {
    rusty_web_crypto::hmac_sha256(secret, peer)[..20].to_vec()
}

pub fn listen_check(secret: &[u8], peer: &[u8], datagram: &[u8]) -> ListenOutcome {
    let (ct, epoch, seq, frag) = match parse_record_header(datagram) {
        Some((ct, _ver, epoch, seq, body, _rest)) => (ct, epoch, seq, body),
        None => return ListenOutcome::Drop,
    };
    if ct != CT_HANDSHAKE || epoch != 0 || frag.len() < HANDSHAKE_HEADER {
        return ListenOutcome::Drop;
    }
    let h = match parse_handshake_header(frag) {
        Some(h) => h,
        None => return ListenOutcome::Drop,
    };
    if h.msg_type != HT_CLIENT_HELLO || h.frag_offset != 0 || h.frag_len != h.length {
        return ListenOutcome::Drop;
    }
    let ch = match decode_client_hello(&frag[HANDSHAKE_HEADER..HANDSHAKE_HEADER + h.frag_len]) {
        Ok(ch) => ch,
        Err(_) => return ListenOutcome::Drop,
    };
    let expected = cookie_for(secret, peer);
    if !ch.cookie.is_empty() && constant_time_eq(&ch.cookie, &expected) {
        return ListenOutcome::Accept;
    }
    let mut hvr = Vec::new();
    hvr.extend_from_slice(&DTLS10);
    hvr.push(expected.len() as u8);
    hvr.extend_from_slice(&expected);
    let msg = handshake_message(HT_HELLO_VERIFY_REQUEST, h.message_seq, &hvr);
    ListenOutcome::Reply(encode_record(CT_HANDSHAKE, DTLS10, 0, seq, &msg))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn encode_record(ct: u8, version: [u8; 2], epoch: u16, seq: u64, fragment: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(RECORD_HEADER + fragment.len());
    out.push(ct);
    out.extend_from_slice(&version);
    out.extend_from_slice(&epoch.to_be_bytes());
    out.extend_from_slice(&seq.to_be_bytes()[2..]);
    out.extend_from_slice(&(fragment.len() as u16).to_be_bytes());
    out.extend_from_slice(fragment);
    out
}

fn parse_record_header(buf: &[u8]) -> Option<(u8, [u8; 2], u16, u64, &[u8], &[u8])> {
    if buf.len() < RECORD_HEADER {
        return None;
    }
    let ct = buf[0];
    let version = [buf[1], buf[2]];
    let epoch = u16::from_be_bytes([buf[3], buf[4]]);
    let mut seq_bytes = [0u8; 8];
    seq_bytes[2..].copy_from_slice(&buf[5..11]);
    let seq = u64::from_be_bytes(seq_bytes);
    let len = u16::from_be_bytes([buf[11], buf[12]]) as usize;
    if buf.len() < RECORD_HEADER + len {
        return None;
    }
    Some((
        ct,
        version,
        epoch,
        seq,
        &buf[RECORD_HEADER..RECORD_HEADER + len],
        &buf[RECORD_HEADER + len..],
    ))
}

#[derive(Debug, Clone, Copy)]
struct HandshakeHeader {
    msg_type: u8,
    length: usize,
    message_seq: u16,
    frag_offset: usize,
    frag_len: usize,
}

fn u24(b: &[u8]) -> usize {
    ((b[0] as usize) << 16) | ((b[1] as usize) << 8) | b[2] as usize
}

fn put_u24(out: &mut Vec<u8>, v: usize) {
    out.push((v >> 16) as u8);
    out.push((v >> 8) as u8);
    out.push(v as u8);
}

fn parse_handshake_header(b: &[u8]) -> Option<HandshakeHeader> {
    if b.len() < HANDSHAKE_HEADER {
        return None;
    }
    let h = HandshakeHeader {
        msg_type: b[0],
        length: u24(&b[1..4]),
        message_seq: u16::from_be_bytes([b[4], b[5]]),
        frag_offset: u24(&b[6..9]),
        frag_len: u24(&b[9..12]),
    };
    if b.len() < HANDSHAKE_HEADER + h.frag_len || h.frag_offset + h.frag_len > h.length {
        return None;
    }
    Some(h)
}

fn handshake_message(msg_type: u8, message_seq: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HANDSHAKE_HEADER + body.len());
    out.push(msg_type);
    put_u24(&mut out, body.len());
    out.extend_from_slice(&message_seq.to_be_bytes());
    put_u24(&mut out, 0);
    put_u24(&mut out, body.len());
    out.extend_from_slice(body);
    out
}

fn fragment_message(msg: &[u8], max_fragment: usize) -> Vec<Vec<u8>> {
    let body = &msg[HANDSHAKE_HEADER..];
    if body.len() <= max_fragment {
        return vec![msg.to_vec()];
    }
    let mut out = Vec::new();
    let mut off = 0;
    while off < body.len() {
        let n = (body.len() - off).min(max_fragment);
        let mut f = Vec::with_capacity(HANDSHAKE_HEADER + n);
        f.extend_from_slice(&msg[..6]);
        put_u24(&mut f, off);
        put_u24(&mut f, n);
        f.extend_from_slice(&body[off..off + n]);
        out.push(f);
        off += n;
    }
    out
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Reader { b, i: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], DtlsError> {
        if self.i + n > self.b.len() {
            return Err(DtlsError::Decode("truncated"));
        }
        let s = &self.b[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, DtlsError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, DtlsError> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }
    fn vec8(&mut self) -> Result<&'a [u8], DtlsError> {
        let n = self.u8()? as usize;
        self.take(n)
    }
    fn vec16(&mut self) -> Result<&'a [u8], DtlsError> {
        let n = self.u16()? as usize;
        self.take(n)
    }
    fn vec24(&mut self) -> Result<&'a [u8], DtlsError> {
        let s = self.take(3)?;
        let n = u24(s);
        self.take(n)
    }
    fn done(&self) -> bool {
        self.i == self.b.len()
    }
}

fn parse_extensions(b: &[u8]) -> Result<Vec<(u16, Vec<u8>)>, DtlsError> {
    let mut r = Reader::new(b);
    let mut out = Vec::new();
    while !r.done() {
        let t = r.u16()?;
        let v = r.vec16()?;
        out.push((t, v.to_vec()));
    }
    Ok(out)
}

fn put_ext(out: &mut Vec<u8>, t: u16, v: &[u8]) {
    out.extend_from_slice(&t.to_be_bytes());
    out.extend_from_slice(&(v.len() as u16).to_be_bytes());
    out.extend_from_slice(v);
}

fn decode_server_name(v: &[u8]) -> Option<String> {
    let mut r = Reader::new(v);
    let list = r.vec16().ok()?;
    let mut lr = Reader::new(list);
    while !lr.done() {
        let kind = lr.u8().ok()?;
        let name = lr.vec16().ok()?;
        if kind == 0 {
            return String::from_utf8(name.to_vec()).ok();
        }
    }
    None
}

pub fn parse_cipher_list(list: &str) -> Option<Vec<u16>> {
    let mut out: Vec<u16> = Vec::new();
    for t in list.split([':', ',', ' ']).filter(|t| !t.is_empty()) {
        for part in t.split('@') {
            let part = part.trim_start_matches('+');
            if part.is_empty()
                || part.starts_with("SECLEVEL")
                || part.starts_with('!')
                || part.starts_with('-')
            {
                continue;
            }
            let chosen: Vec<u16> = match part {
                "ALL" | "DEFAULT" | "HIGH" | "AESGCM" | "AES128" | "AES" | "SHA256" | "TLSv1.2" => {
                    SUITES.iter().map(|(_, _, id)| *id).collect()
                }
                "ECDHE" | "EECDH" | "kECDHE" => vec![
                    SUITE_ECDHE_RSA_AES128_GCM_SHA256,
                    SUITE_ECDHE_PSK_AES128_GCM_SHA256,
                ],
                "aRSA" => vec![SUITE_ECDHE_RSA_AES128_GCM_SHA256],
                "PSK" | "kPSK" | "aPSK" => {
                    vec![SUITE_ECDHE_PSK_AES128_GCM_SHA256, SUITE_PSK_AES128_CCM8]
                }
                name => SUITES
                    .iter()
                    .filter(|(n, _, _)| *n == name)
                    .map(|(_, _, id)| *id)
                    .chain(
                        UNSERVED_SUITES
                            .iter()
                            .filter(|(n, _)| *n == name)
                            .map(|(_, id)| *id),
                    )
                    .collect(),
            };
            for c in chosen {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

pub fn cipher_list_admits(list: &str) -> bool {
    parse_cipher_list(list).is_some()
}

fn encode_alpn_list(protocols: &[Vec<u8>]) -> Vec<u8> {
    let mut list = Vec::new();
    for p in protocols {
        list.push(p.len() as u8);
        list.extend_from_slice(p);
    }
    let mut v = (list.len() as u16).to_be_bytes().to_vec();
    v.extend_from_slice(&list);
    v
}

fn decode_alpn_list(v: &[u8]) -> Result<Vec<Vec<u8>>, DtlsError> {
    let mut r = Reader::new(v);
    let list = r.vec16()?;
    let mut lr = Reader::new(list);
    let mut out = Vec::new();
    while !lr.done() {
        let p = lr.vec8()?;
        if p.is_empty() {
            return Err(DtlsError::Decode("empty ALPN protocol"));
        }
        out.push(p.to_vec());
    }
    Ok(out)
}

struct ClientHello {
    random: [u8; 32],
    session_id: Vec<u8>,
    cookie: Vec<u8>,
    cipher_suites: Vec<u16>,
    extensions: Vec<(u16, Vec<u8>)>,
}

impl ClientHello {
    fn ext(&self, t: u16) -> Option<&[u8]> {
        self.extensions
            .iter()
            .find(|(k, _)| *k == t)
            .map(|(_, v)| v.as_slice())
    }
}

fn decode_client_hello(body: &[u8]) -> Result<ClientHello, DtlsError> {
    let mut r = Reader::new(body);
    let _version = r.take(2)?;
    let mut random = [0u8; 32];
    random.copy_from_slice(r.take(32)?);
    let session_id = r.vec8()?.to_vec();
    let cookie = r.vec8()?.to_vec();
    let suites_raw = r.vec16()?;
    if suites_raw.len() % 2 != 0 {
        return Err(DtlsError::Decode("odd cipher_suites"));
    }
    let cipher_suites = suites_raw
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let _compression = r.vec8()?;
    let extensions = if r.done() {
        Vec::new()
    } else {
        parse_extensions(r.vec16()?)?
    };
    Ok(ClientHello {
        random,
        session_id,
        cookie,
        cipher_suites,
        extensions,
    })
}

fn p_sha256(secret: &[u8], seed: &[u8], out_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(out_len + 32);
    let mut a = rusty_web_crypto::hmac_sha256(secret, seed).to_vec();
    while out.len() < out_len {
        let mut input = a.clone();
        input.extend_from_slice(seed);
        out.extend_from_slice(&rusty_web_crypto::hmac_sha256(secret, &input));
        a = rusty_web_crypto::hmac_sha256(secret, &a).to_vec();
    }
    out.truncate(out_len);
    out
}

fn prf(secret: &[u8], label: &[u8], seed: &[u8], out_len: usize) -> Vec<u8> {
    let mut s = label.to_vec();
    s.extend_from_slice(seed);
    p_sha256(secret, &s, out_len)
}

#[derive(Clone)]
struct Keys {

    ccm8: bool,
    write_key: Vec<u8>,
    write_iv: Vec<u8>,
    read_key: Vec<u8>,
    read_iv: Vec<u8>,
}

fn gcm_nonce(iv: &[u8], epoch: u16, seq: u64) -> (Vec<u8>, [u8; 8]) {
    let mut explicit = [0u8; 8];
    explicit[..2].copy_from_slice(&epoch.to_be_bytes());
    explicit[2..].copy_from_slice(&seq.to_be_bytes()[2..]);
    let mut nonce = iv.to_vec();
    nonce.extend_from_slice(&explicit);
    (nonce, explicit)
}

fn gcm_aad(epoch: u16, seq: u64, ct: u8, len: usize) -> Vec<u8> {
    let mut aad = Vec::with_capacity(13);
    aad.extend_from_slice(&epoch.to_be_bytes());
    aad.extend_from_slice(&seq.to_be_bytes()[2..]);
    aad.push(ct);
    aad.extend_from_slice(&DTLS12);
    aad.extend_from_slice(&(len as u16).to_be_bytes());
    aad
}

fn seal(keys: &Keys, epoch: u16, seq: u64, ct: u8, plaintext: &[u8]) -> Result<Vec<u8>, DtlsError> {
    let (nonce, explicit) = gcm_nonce(&keys.write_iv, epoch, seq);
    let aad = gcm_aad(epoch, seq, ct, plaintext.len());
    let sealed = if keys.ccm8 {
        let (mut ct_bytes, tag) =
            rusty_web_crypto::aes_ccm_encrypt(&keys.write_key, &nonce, &aad, plaintext, 8)
                .map_err(DtlsError::Crypto)?;
        ct_bytes.extend_from_slice(&tag);
        ct_bytes
    } else {
        rusty_web_crypto::aes_gcm_encrypt(&keys.write_key, &nonce, &aad, plaintext)
            .map_err(DtlsError::Crypto)?
    };
    let mut frag = explicit.to_vec();
    frag.extend_from_slice(&sealed);
    Ok(frag)
}

fn open(keys: &Keys, epoch: u16, seq: u64, ct: u8, fragment: &[u8]) -> Result<Vec<u8>, DtlsError> {
    let tag_len = if keys.ccm8 { 8 } else { 16 };
    if fragment.len() < 8 + tag_len {
        return Err(DtlsError::Decode("short protected record"));
    }
    let explicit = &fragment[..8];
    let sealed = &fragment[8..];
    let mut nonce = keys.read_iv.clone();
    nonce.extend_from_slice(explicit);
    let aad = gcm_aad(epoch, seq, ct, sealed.len() - tag_len);
    if keys.ccm8 {
        let (body, tag) = sealed.split_at(sealed.len() - tag_len);
        return rusty_web_crypto::aes_ccm_decrypt(&keys.read_key, &nonce, &aad, body, tag)
            .ok_or_else(|| DtlsError::Crypto("CCM tag mismatch".into()));
    }
    rusty_web_crypto::aes_gcm_decrypt(&keys.read_key, &nonce, &aad, sealed)
        .map_err(DtlsError::Crypto)
}

#[derive(Default)]
struct ReplayWindow {
    max: Option<u64>,
    bitmap: u64,
}

impl ReplayWindow {
    fn check(&self, seq: u64) -> bool {
        match self.max {
            None => true,
            Some(max) if seq > max => true,
            Some(max) => {
                let d = max - seq;
                d < 64 && self.bitmap & (1u64 << d) == 0
            }
        }
    }
    fn mark(&mut self, seq: u64) {
        match self.max {
            None => {
                self.max = Some(seq);
                self.bitmap = 1;
            }
            Some(max) if seq > max => {
                let shift = seq - max;
                self.bitmap = if shift >= 64 { 0 } else { self.bitmap << shift };
                self.bitmap |= 1;
                self.max = Some(seq);
            }
            Some(max) => self.bitmap |= 1u64 << (max - seq),
        }
    }
}

#[derive(Clone)]
enum PskWait {

    Server {
        identity: Vec<u8>,
        ecdhe_point: Vec<u8>,
    },

    Client,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    ClientStart,
    ClientWaitHelloOrVerify,
    ClientWaitServerFlight,
    ClientWaitServerFinished,

    ClientWaitResumeServerFinished,
    ServerWaitClientHello,
    ServerWaitClientFlight,

    ServerWaitResumeClientFinished,
    Connected,
    Closed,
}

#[derive(Clone)]
enum FlightItem {
    Handshake { epoch: u16, msg: Vec<u8> },
    ChangeCipherSpec,
}

struct Reassembly {
    length: usize,
    msg_type: u8,
    buf: Vec<u8>,
    have: Vec<(usize, usize)>,
}

impl Reassembly {
    fn complete(&self) -> bool {
        let mut covered = 0usize;
        let mut ranges = self.have.clone();
        ranges.sort();
        for (s, e) in ranges {
            if s > covered {
                return false;
            }
            covered = covered.max(e);
        }
        covered >= self.length
    }
}

pub struct Session {
    is_client: bool,
    state: State,
    client_cfg: Option<ClientConfig>,
    server_cfg: Option<ServerConfig>,
    mtu: usize,

    client_random: [u8; 32],
    server_random: [u8; 32],
    cookie: Vec<u8>,
    transcript: Vec<u8>,
    master_secret: Vec<u8>,
    ecdhe_scalar: [u8; 32],

    group: u16,
    p256: Option<rusty_tls::EphemeralEcdh>,
    peer_cert_chain: Vec<Vec<u8>>,
    peer_ecdhe_public: Vec<u8>,
    alpn: Option<Vec<u8>>,
    use_ems: bool,

    verify_error: Option<&'static str>,
    verified: bool,

    peer_server_name: Option<String>,

    cert_requested: bool,

    sent_client_cert: bool,

    peer_flight_first: Option<u16>,

    resumed: bool,
    offered_session_id: Vec<u8>,
    resume_state: Option<ResumeState>,

    ticket: Option<Vec<u8>>,

    peer_supports_tickets: bool,

    srtp_profile: Option<u16>,

    suite: u16,

    paused: Option<PskWait>,
    held: VecDeque<Vec<u8>>,

    psk_peer_text: Option<String>,

    write_epoch: u16,
    write_seq: [u64; 2],
    read_epoch: u16,
    replay: [ReplayWindow; 2],
    keys: Option<Keys>,
    pending_keys: Option<Keys>,

    send_msg_seq: u16,
    recv_msg_seq: u16,
    reassembly: BTreeMap<u16, Reassembly>,

    early_epoch1: Vec<(u64, Vec<u8>)>,

    flight: Vec<FlightItem>,

    peer_last_flight_seq: Option<(u16, u16)>,
    rto_ms: u64,
    timer_armed: bool,
    elapsed_since_send_ms: u64,

    output: VecDeque<Vec<u8>>,
    events: VecDeque<Event>,
}

impl Session {
    fn base(is_client: bool, mtu: usize) -> Self {
        Session {
            is_client,
            state: if is_client {
                State::ClientStart
            } else {
                State::ServerWaitClientHello
            },
            client_cfg: None,
            server_cfg: None,
            mtu: if mtu == 0 { 1200 } else { mtu.max(256) },
            client_random: [0; 32],
            server_random: [0; 32],
            cookie: Vec::new(),
            transcript: Vec::new(),
            master_secret: Vec::new(),
            ecdhe_scalar: [0; 32],
            group: GROUP_X25519,
            p256: None,
            peer_cert_chain: Vec::new(),
            peer_ecdhe_public: Vec::new(),
            alpn: None,
            use_ems: false,
            verify_error: None,
            verified: false,
            peer_server_name: None,
            cert_requested: false,
            sent_client_cert: false,
            peer_flight_first: None,
            resumed: false,
            offered_session_id: Vec::new(),
            resume_state: None,
            ticket: None,
            peer_supports_tickets: false,
            srtp_profile: None,
            suite: SUITE_ECDHE_RSA_AES128_GCM_SHA256,
            paused: None,
            held: VecDeque::new(),
            psk_peer_text: None,
            write_epoch: 0,
            write_seq: [0, 0],
            read_epoch: 0,
            replay: [ReplayWindow::default(), ReplayWindow::default()],
            keys: None,
            pending_keys: None,
            send_msg_seq: 0,
            recv_msg_seq: 0,
            reassembly: BTreeMap::new(),
            early_epoch1: Vec::new(),
            flight: Vec::new(),
            peer_last_flight_seq: None,
            rto_ms: INITIAL_RTO_MS,
            timer_armed: false,
            elapsed_since_send_ms: 0,
            output: VecDeque::new(),
            events: VecDeque::new(),
        }
    }

    pub fn client(cfg: ClientConfig) -> Self {
        let mut s = Self::base(true, cfg.mtu);
        s.client_cfg = Some(cfg);
        s
    }

    pub fn server(cfg: ServerConfig) -> Self {
        let mut s = Self::base(false, cfg.mtu);
        s.server_cfg = Some(cfg);
        s
    }

    pub fn is_connected(&self) -> bool {
        self.state == State::Connected
    }
    pub fn is_closed(&self) -> bool {
        self.state == State::Closed
    }
    pub fn alpn_protocol(&self) -> Option<String> {
        self.alpn
            .as_ref()
            .map(|a| String::from_utf8_lossy(a).into_owned())
    }
    pub fn peer_certificate_chain(&self) -> &[Vec<u8>] {
        &self.peer_cert_chain
    }

    pub fn authorized(&self) -> bool {
        self.verified && self.verify_error.is_none()
    }

    pub fn authorization_error(&self) -> Option<&'static str> {
        if !self.verified {
            return None;
        }
        self.verify_error
    }

    pub fn srtp_profile(&self) -> Option<&'static str> {
        self.srtp_profile.and_then(srtp_profile_name)
    }

    pub fn resumed(&self) -> bool {
        self.resumed
    }

    pub fn session_state(&self) -> Option<Vec<u8>> {
        if !self.is_client || self.state != State::Connected {
            return None;
        }
        let ticket = self.ticket.as_ref()?;
        Some(encode_session_blob(ticket, &self.current_resume_state()))
    }

    fn current_resume_state(&self) -> ResumeState {
        ResumeState {
            master_secret: self.master_secret.clone(),
            ems: self.use_ems,
            verify_error: self.verify_error.map(String::from),
            peer_chain: self.peer_cert_chain.clone(),
        }
    }

    pub fn peer_server_name(&self) -> Option<&str> {
        self.peer_server_name.as_deref()
    }

    pub fn cipher_name(&self) -> &'static str {
        SUITES
            .iter()
            .find(|(_, _, id)| *id == self.suite)
            .map(|(n, _, _)| *n)
            .unwrap_or("")
    }

    pub fn cipher_standard_name(&self) -> &'static str {
        SUITES
            .iter()
            .find(|(_, _, id)| *id == self.suite)
            .map(|(_, n, _)| *n)
            .unwrap_or("")
    }

    pub fn provide_server_psk(&mut self, key: Option<Vec<u8>>) {
        let Some(PskWait::Server {
            identity: _,
            ecdhe_point,
        }) = self.paused.clone()
        else {
            return;
        };
        self.paused = None;
        let Some(key) = key else {
            self.fail(DtlsError::Handshake("unknown psk identity".into()));
            return;
        };
        let result = (|| -> Result<(), DtlsError> {
            let other = if self.suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 {
                self.ecdhe_shared(&ecdhe_point)?
            } else {
                vec![0u8; key.len()]
            };
            self.derive_keys(&psk_premaster(&other, &key));
            self.verified = true;
            self.verify_error = None;
            Ok(())
        })();
        if let Err(e) = result {
            self.fail(e);
            return;
        }
        self.resume_after_pause();
    }

    pub fn provide_client_psk(&mut self, psk: Option<(Vec<u8>, Vec<u8>)>) {
        if !matches!(self.paused, Some(PskWait::Client)) {
            return;
        }
        self.paused = None;
        let Some(psk) = psk else {
            self.fail(DtlsError::Handshake(
                "no PSK for the server's identity hint".into(),
            ));
            return;
        };
        if let Some(cfg) = self.client_cfg.as_mut() {
            cfg.psk = Some(psk);
        }
        if let Err(e) = self.client_send_final_flight() {
            self.fail(e);
            return;
        }
        self.resume_after_pause();
    }

    fn resume_after_pause(&mut self) {
        if let Err(e) = self.process_reassembled() {
            self.fail(e);
            return;
        }
        while self.paused.is_none() && self.state != State::Closed {
            let Some(d) = self.held.pop_front() else {
                break;
            };
            self.handle_datagram(&d);
        }
    }

    pub fn export_keying_material(
        &self,
        label: &[u8],
        context: Option<&[u8]>,
        len: usize,
    ) -> Result<Vec<u8>, DtlsError> {
        if self.state != State::Connected {
            return Err(DtlsError::Closed);
        }
        let mut seed = self.client_random.to_vec();
        seed.extend_from_slice(&self.server_random);
        if let Some(ctx) = context {
            seed.extend_from_slice(&(ctx.len() as u16).to_be_bytes());
            seed.extend_from_slice(ctx);
        }
        Ok(prf(&self.master_secret, label, &seed, len))
    }
    pub fn poll_output(&mut self) -> Option<Vec<u8>> {
        self.output.pop_front()
    }
    pub fn poll_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    pub fn next_timeout_ms(&self) -> Option<u64> {
        if self.timer_armed {
            Some(self.rto_ms.saturating_sub(self.elapsed_since_send_ms))
        } else {
            None
        }
    }

    pub fn handle_timeout(&mut self) {
        if !self.timer_armed || self.state == State::Closed {
            return;
        }
        self.rto_ms = (self.rto_ms * 2).min(MAX_RTO_MS);
        self.transmit_flight();
    }

    pub fn start(&mut self) -> Result<(), DtlsError> {
        if !self.is_client || self.state != State::ClientStart {
            return Ok(());
        }
        fill_random(&mut self.client_random)?;
        fill_random(&mut self.ecdhe_scalar)?;
        self.send_client_hello()?;
        self.state = State::ClientWaitHelloOrVerify;
        Ok(())
    }

    pub fn send(&mut self, data: &[u8]) -> Result<(), DtlsError> {
        if self.state != State::Connected {
            return Err(DtlsError::Closed);
        }

        if data.len() > MAX_RECORD_PLAINTEXT {
            return Err(DtlsError::Handshake(format!(
                "message of {} bytes exceeds the {} byte maximum for one DTLS record",
                data.len(),
                MAX_RECORD_PLAINTEXT
            )));
        }
        let rec = self.protect_record(CT_APP, data)?;
        self.output.push_back(rec);
        Ok(())
    }

    pub fn close(&mut self) {
        if self.state == State::Closed {
            return;
        }
        if self.state == State::Connected {
            if let Ok(rec) = self.protect_record(CT_ALERT, &[ALERT_WARNING, ALERT_CLOSE_NOTIFY]) {
                self.output.push_back(rec);
            }
        }
        self.state = State::Closed;
        self.timer_armed = false;
    }

    pub fn handle_datagram(&mut self, datagram: &[u8]) {
        if self.paused.is_some() {
            self.held.push_back(datagram.to_vec());
            return;
        }
        let mut rest = datagram;
        while !rest.is_empty() && self.state != State::Closed {
            let Some((ct, _ver, epoch, seq, fragment, next)) = parse_record_header(rest) else {
                break;
            };
            rest = next;
            if let Err(e) = self.handle_record(ct, epoch, seq, fragment) {
                self.fail(e);
                return;
            }
            if self.paused.is_some() {

                if !rest.is_empty() {
                    self.held.push_back(rest.to_vec());
                }
                return;
            }
        }
    }

    fn fail(&mut self, e: DtlsError) {
        if self.state == State::Closed {
            return;
        }
        let description = match &e {
            DtlsError::Decode(_) => ALERT_DECODE_ERROR,
            DtlsError::Crypto(_) => ALERT_DECRYPT_ERROR,
            DtlsError::Handshake(m) if m.contains("unknown ca") => ALERT_UNKNOWN_CA,
            DtlsError::Handshake(m) if m.contains("unrecognized name") => ALERT_UNRECOGNIZED_NAME,
            DtlsError::Handshake(m) if m.contains("unknown psk identity") => {
                ALERT_UNKNOWN_PSK_IDENTITY
            }
            DtlsError::Handshake(m) if m.contains("did not return a certificate") => {
                ALERT_HANDSHAKE_FAILURE
            }
            DtlsError::Handshake(m) if m.contains("certificate") => ALERT_BAD_CERTIFICATE,
            DtlsError::Handshake(m) if m.contains("application protocol") => {
                ALERT_NO_APPLICATION_PROTOCOL
            }
            _ => ALERT_HANDSHAKE_FAILURE,
        };
        if !matches!(e, DtlsError::Alert { .. }) {
            let alert = [ALERT_FATAL, description];
            let rec = if self.write_epoch > 0 {
                self.protect_record(CT_ALERT, &alert).ok()
            } else {
                Some(self.plain_record(CT_ALERT, &alert))
            };
            if let Some(r) = rec {
                self.output.push_back(r);
            }
        }
        self.state = State::Closed;
        self.timer_armed = false;
        self.events.push_back(Event::Error(e.to_string()));
    }

    fn handle_record(
        &mut self,
        ct: u8,
        epoch: u16,
        seq: u64,
        fragment: &[u8],
    ) -> Result<(), DtlsError> {
        if epoch > 1 {
            return Ok(());
        }
        let ei = epoch as usize;
        if !self.replay[ei].check(seq) {
            return Ok(());
        }

        if !self.is_client && self.state == State::ServerWaitClientHello && epoch == 0 {
            self.write_seq[0] = self.write_seq[0].max(seq + 1);
        }
        let plaintext = if epoch == 0 {
            fragment.to_vec()
        } else if self.read_epoch == 1 {
            let keys = self.keys.clone().expect("epoch 1 keys");
            match open(&keys, 1, seq, ct, fragment) {
                Ok(p) => p,

                Err(_) => return Ok(()),
            }
        } else {

            if ct == CT_HANDSHAKE {
                self.early_epoch1.push((seq, fragment.to_vec()));
            }
            return Ok(());
        };
        if epoch == 1 && self.read_epoch == 1 {
            self.replay[1].mark(seq);
        } else if epoch == 0 {
            self.replay[0].mark(seq);
        }
        match ct {
            CT_HANDSHAKE => self.handle_handshake_fragment(&plaintext),
            CT_CCS => {
                if plaintext != [1] {
                    return Err(DtlsError::Decode("bad change_cipher_spec"));
                }
                self.handle_ccs()
            }
            CT_ALERT => self.handle_alert(&plaintext),
            CT_APP => {
                if epoch == 1 && self.state == State::Connected {
                    self.events.push_back(Event::Data(plaintext));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn handle_alert(&mut self, body: &[u8]) -> Result<(), DtlsError> {
        if body.len() != 2 {
            return Err(DtlsError::Decode("bad alert"));
        }
        if body[1] == ALERT_CLOSE_NOTIFY {
            self.state = State::Closed;
            self.timer_armed = false;
            self.events.push_back(Event::PeerClosed);
            return Ok(());
        }
        if body[0] == ALERT_FATAL {
            return Err(DtlsError::Alert {
                level: body[0],
                description: body[1],
            });
        }
        Ok(())
    }

    fn handle_ccs(&mut self) -> Result<(), DtlsError> {
        let Some(keys) = self.pending_keys.clone() else {
            return Ok(());
        };
        if self.read_epoch == 1 {
            return Ok(());
        }
        self.keys = Some(keys.clone());
        self.read_epoch = 1;
        let held = std::mem::take(&mut self.early_epoch1);
        for (seq, frag) in held {
            if !self.replay[1].check(seq) {
                continue;
            }
            if let Ok(p) = open(&keys, 1, seq, CT_HANDSHAKE, &frag) {
                self.replay[1].mark(seq);
                self.handle_handshake_fragment(&p)?;
            }
        }
        Ok(())
    }

    fn handle_handshake_fragment(&mut self, b: &[u8]) -> Result<(), DtlsError> {
        let mut rest = b;
        while rest.len() >= HANDSHAKE_HEADER {
            let h = parse_handshake_header(rest).ok_or(DtlsError::Decode("handshake header"))?;
            let frag = &rest[HANDSHAKE_HEADER..HANDSHAKE_HEADER + h.frag_len];
            rest = &rest[HANDSHAKE_HEADER + h.frag_len..];

            if self.state == State::ServerWaitClientHello
                && h.msg_type == HT_CLIENT_HELLO
                && self.reassembly.is_empty()
            {
                self.recv_msg_seq = h.message_seq;
            }
            if h.message_seq < self.recv_msg_seq {

                if let Some((first, last)) = self.peer_last_flight_seq {
                    if h.message_seq >= first && h.message_seq <= last && h.frag_offset == 0 {
                        self.transmit_flight();
                    }
                }
                continue;
            }
            let entry = self
                .reassembly
                .entry(h.message_seq)
                .or_insert_with(|| Reassembly {
                    length: h.length,
                    msg_type: h.msg_type,
                    buf: vec![0u8; h.length],
                    have: Vec::new(),
                });
            if entry.length != h.length || entry.msg_type != h.msg_type {
                return Err(DtlsError::Decode("inconsistent handshake fragments"));
            }
            entry.buf[h.frag_offset..h.frag_offset + h.frag_len].copy_from_slice(frag);
            entry.have.push((h.frag_offset, h.frag_offset + h.frag_len));
        }
        self.process_reassembled()
    }

    fn process_reassembled(&mut self) -> Result<(), DtlsError> {
        while self.paused.is_none() {
            let Some(r) = self.reassembly.get(&self.recv_msg_seq) else {
                break;
            };
            if !r.complete() {
                break;
            }
            let r = self.reassembly.remove(&self.recv_msg_seq).unwrap();
            let seq = self.recv_msg_seq;
            self.recv_msg_seq += 1;
            self.handle_message(r.msg_type, seq, &r.buf)?;
            if self.state == State::Closed {
                break;
            }
        }
        Ok(())
    }

    fn ecdhe_public(&mut self) -> Result<Vec<u8>, DtlsError> {
        match self.group {
            GROUP_SECP256R1 => {
                if self.p256.is_none() {
                    self.p256 = Some(
                        rusty_tls::EphemeralEcdh::generate()
                            .map_err(|e| DtlsError::Crypto(format!("{e:?}")))?,
                    );
                }
                Ok(self.p256.as_ref().unwrap().public_point.clone())
            }
            _ => Ok(rusty_web_crypto::x25519_base(&self.ecdhe_scalar)),
        }
    }

    fn ecdhe_shared(&self, peer: &[u8]) -> Result<Vec<u8>, DtlsError> {
        match self.group {
            GROUP_SECP256R1 => self
                .p256
                .as_ref()
                .ok_or(DtlsError::Crypto("missing P-256 ephemeral".into()))?
                .shared_secret(peer)
                .map_err(|_| DtlsError::Crypto("invalid ECDHE share".into())),
            _ => {
                if peer.len() != 32 {
                    return Err(DtlsError::Crypto("invalid ECDHE share".into()));
                }
                let pms = rusty_web_crypto::x25519(&self.ecdhe_scalar, peer);
                if rusty_web_crypto::x25519_all_zero_mask(
                    &pms.clone().try_into().unwrap_or([0; 32]),
                ) != 0
                {
                    return Err(DtlsError::Crypto("invalid ECDHE share".into()));
                }
                Ok(pms)
            }
        }
    }

    fn append_transcript(&mut self, msg_type: u8, seq: u16, body: &[u8]) {
        self.transcript
            .extend_from_slice(&handshake_message(msg_type, seq, body));
    }

    fn handle_message(&mut self, msg_type: u8, seq: u16, body: &[u8]) -> Result<(), DtlsError> {
        match (self.state, msg_type) {
            (State::ClientWaitHelloOrVerify, HT_HELLO_VERIFY_REQUEST) => {
                let mut r = Reader::new(body);
                let _v = r.take(2)?;
                let cookie = r.vec8()?.to_vec();
                if cookie.is_empty() || cookie.len() > 255 {
                    return Err(DtlsError::Decode("bad cookie"));
                }
                self.cookie = cookie;

                self.transcript.clear();
                self.send_client_hello()
            }
            (State::ClientWaitHelloOrVerify, HT_SERVER_HELLO) => {
                self.state = State::ClientWaitServerFlight;
                self.client_handle_server_hello(seq, body)
            }
            (State::ClientWaitServerFlight, HT_CERTIFICATE) => {
                self.append_transcript(msg_type, seq, body);
                let mut r = Reader::new(body);
                let list = r.vec24()?;
                let mut lr = Reader::new(list);
                let mut chain = Vec::new();
                while !lr.done() {
                    chain.push(lr.vec24()?.to_vec());
                }
                if chain.is_empty() {
                    return Err(DtlsError::Handshake("server sent no certificate".into()));
                }
                self.peer_cert_chain = chain;
                self.verify_server_chain()
            }
            (State::ClientWaitServerFlight, HT_SERVER_KEY_EXCHANGE) => {
                self.append_transcript(msg_type, seq, body);
                self.client_handle_server_key_exchange(body)
            }
            (State::ClientWaitServerFlight, HT_CERTIFICATE_REQUEST) => {
                self.append_transcript(msg_type, seq, body);
                self.cert_requested = true;
                Ok(())
            }
            (State::ClientWaitServerFlight, HT_SERVER_HELLO_DONE) => {
                self.append_transcript(msg_type, seq, body);
                self.peer_last_flight_seq = Some((1, seq));
                let cfg = self.client_cfg.clone().unwrap_or_default();
                if is_psk_suite(self.suite) && cfg.psk.is_none() {

                    self.paused = Some(PskWait::Client);
                    self.events.push_back(Event::PskNeeded {
                        identity: self.psk_peer_text.clone(),
                    });
                    return Ok(());
                }
                self.client_send_final_flight()
            }
            (State::ClientWaitServerFinished, HT_NEW_SESSION_TICKET)
            | (State::ClientWaitResumeServerFinished, HT_NEW_SESSION_TICKET) => {
                self.append_transcript(msg_type, seq, body);
                let mut r = Reader::new(body);
                let _lifetime = r.take(4)?;
                let ticket = r.vec16()?.to_vec();
                if !ticket.is_empty() {
                    self.ticket = Some(ticket);
                }
                Ok(())
            }
            (State::ClientWaitResumeServerFinished, HT_FINISHED) => {
                if self.read_epoch != 1 {
                    return Err(DtlsError::Handshake(
                        "Finished before change_cipher_spec".into(),
                    ));
                }
                let expected = self.finished_verify_data(b"server finished");
                if !constant_time_eq(&expected, body) {
                    return Err(DtlsError::Crypto(
                        "server Finished verify_data mismatch".into(),
                    ));
                }
                self.append_transcript(msg_type, seq, body);
                self.peer_last_flight_seq = Some((1, seq));
                let verify = self.finished_verify_data(b"client finished");
                self.write_epoch = 1;
                let fin = self.next_handshake(HT_FINISHED, &verify);
                self.flight = vec![
                    FlightItem::ChangeCipherSpec,
                    FlightItem::Handshake { epoch: 1, msg: fin },
                ];
                self.transmit_flight();
                self.timer_armed = false;
                self.complete_handshake();
                Ok(())
            }
            (State::ServerWaitResumeClientFinished, HT_FINISHED) => {
                if self.read_epoch != 1 {
                    return Err(DtlsError::Handshake(
                        "Finished before change_cipher_spec".into(),
                    ));
                }
                let expected = self.finished_verify_data(b"client finished");
                if !constant_time_eq(&expected, body) {
                    return Err(DtlsError::Crypto(
                        "client Finished verify_data mismatch".into(),
                    ));
                }
                self.append_transcript(msg_type, seq, body);
                self.timer_armed = false;
                self.complete_handshake();
                Ok(())
            }
            (State::ClientWaitServerFinished, HT_FINISHED) => {
                if self.read_epoch != 1 {
                    return Err(DtlsError::Handshake(
                        "Finished before change_cipher_spec".into(),
                    ));
                }
                let expected = self.finished_verify_data(b"server finished");
                if !constant_time_eq(&expected, body) {
                    return Err(DtlsError::Crypto(
                        "server Finished verify_data mismatch".into(),
                    ));
                }
                self.append_transcript(msg_type, seq, body);
                self.complete_handshake();
                Ok(())
            }
            (State::ServerWaitClientHello, HT_CLIENT_HELLO) => {
                self.server_handle_client_hello(seq, body)
            }
            (State::ServerWaitClientFlight, HT_CERTIFICATE) => {
                self.peer_flight_first.get_or_insert(seq);
                self.append_transcript(msg_type, seq, body);
                let mut r = Reader::new(body);
                let list = r.vec24()?;
                let mut lr = Reader::new(list);
                let mut chain = Vec::new();
                while !lr.done() {
                    chain.push(lr.vec24()?.to_vec());
                }
                self.server_verify_client_chain(chain)
            }
            (State::ServerWaitClientFlight, HT_CERTIFICATE_VERIFY) => {
                let mut r = Reader::new(body);
                let alg = r.u16()?;
                let sig = r.vec16()?;
                if alg != SIG_RSA_PKCS1_SHA256 || self.peer_cert_chain.is_empty() {
                    return Err(DtlsError::Handshake(
                        "unsupported client certificate verify".into(),
                    ));
                }
                let hash = rusty_web_crypto::digest_sha256(&self.transcript);
                let leaf =
                    rusty_x509::parse_certificate(&self.peer_cert_chain[0]).map_err(|e| {
                        DtlsError::Handshake(format!("invalid client certificate: {e:?}"))
                    })?;
                let rusty_x509::PublicKey::Rsa { n, e } = &leaf.subject_public_key_info.key else {
                    return Err(DtlsError::Handshake(
                        "unsupported client certificate key".into(),
                    ));
                };
                rusty_web_crypto::rsa_pkcs1_v15_verify(strip_zeros(n), e, &hash, sig, "SHA-256")
                    .map_err(|_| {
                        DtlsError::Crypto("client certificate verify signature invalid".into())
                    })?;
                self.append_transcript(msg_type, seq, body);
                Ok(())
            }
            (State::ServerWaitClientFlight, HT_CLIENT_KEY_EXCHANGE) => {
                self.peer_flight_first.get_or_insert(seq);
                let cfg = self.server_cfg.clone().expect("server config");
                if cfg.request_cert && !self.verified {

                    self.server_verify_client_chain(Vec::new())?;
                }
                self.append_transcript(msg_type, seq, body);
                let mut r = Reader::new(body);
                if is_psk_suite(self.suite) {

                    let identity = r.vec16()?.to_vec();
                    let ecdhe_point = if self.suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 {
                        r.vec8()?.to_vec()
                    } else {
                        Vec::new()
                    };
                    self.psk_peer_text = Some(String::from_utf8_lossy(&identity).into_owned());
                    self.paused = Some(PskWait::Server {
                        identity: identity.clone(),
                        ecdhe_point,
                    });
                    self.events.push_back(Event::PskNeeded {
                        identity: self.psk_peer_text.clone(),
                    });
                    return Ok(());
                }
                let point = r.vec8()?;
                let pms = self.ecdhe_shared(point)?;
                self.derive_keys(&pms);
                Ok(())
            }
            (State::ServerWaitClientFlight, HT_FINISHED) => {
                if self.read_epoch != 1 {
                    return Err(DtlsError::Handshake(
                        "Finished before change_cipher_spec".into(),
                    ));
                }
                let expected = self.finished_verify_data(b"client finished");
                if !constant_time_eq(&expected, body) {
                    return Err(DtlsError::Crypto(
                        "client Finished verify_data mismatch".into(),
                    ));
                }
                let first = self
                    .peer_flight_first
                    .unwrap_or_else(|| self.recv_msg_seq.saturating_sub(2));
                self.peer_last_flight_seq = Some((first, seq));
                self.append_transcript(msg_type, seq, body);
                self.flight.clear();
                if self.peer_supports_tickets {
                    let cfg = self.server_cfg.clone().expect("server config");
                    let state = self.current_resume_state();
                    if let Ok(ticket) = seal_ticket(&cfg.ticket_keys, &state) {
                        let nst = self.next_handshake(
                            HT_NEW_SESSION_TICKET,
                            &new_session_ticket_body(&ticket),
                        );
                        self.flight
                            .push(FlightItem::Handshake { epoch: 0, msg: nst });
                    }
                }
                let verify = self.finished_verify_data(b"server finished");
                self.flight.push(FlightItem::ChangeCipherSpec);
                let fin = self.next_handshake(HT_FINISHED, &verify);
                self.flight
                    .push(FlightItem::Handshake { epoch: 1, msg: fin });
                self.write_epoch = 1;
                self.transmit_flight();

                self.timer_armed = false;
                self.complete_handshake();
                Ok(())
            }
            (State::Connected, HT_FINISHED) | (State::Connected, _) => Ok(()),
            _ => Err(DtlsError::Handshake(format!(
                "unexpected handshake message {msg_type}"
            ))),
        }
    }

    fn complete_handshake(&mut self) {
        if !self.is_client && !self.verified {

            self.verified = true;
            self.verify_error = Some("UNABLE_TO_GET_ISSUER_CERT");
        }
        self.state = State::Connected;
        if self.is_client {
            self.timer_armed = false;
        }
        self.events.push_back(Event::HandshakeComplete {
            protocol: "DTLSv1.2".into(),
            cipher: self.cipher_name().into(),
            alpn: self.alpn_protocol(),
        });
    }

    fn next_handshake(&mut self, msg_type: u8, body: &[u8]) -> Vec<u8> {
        let seq = self.send_msg_seq;
        self.send_msg_seq += 1;
        let msg = handshake_message(msg_type, seq, body);
        self.transcript.extend_from_slice(&msg);
        msg
    }

    fn send_client_hello(&mut self) -> Result<(), DtlsError> {
        let cfg = self.client_cfg.clone().unwrap_or_default();
        let mut b = Vec::new();
        b.extend_from_slice(&DTLS12);
        b.extend_from_slice(&self.client_random);
        if let Some((_, _)) = cfg.resume.as_deref().and_then(decode_session_blob) {
            if self.offered_session_id.is_empty() {
                let mut sid = [0u8; 32];
                fill_random(&mut sid)?;
                self.offered_session_id = sid.to_vec();
            }
        }
        b.push(self.offered_session_id.len() as u8);
        b.extend_from_slice(&self.offered_session_id);
        b.push(self.cookie.len() as u8);
        b.extend_from_slice(&self.cookie);
        let offered = client_offered_suites(&cfg);
        if offered.is_empty() {
            return Err(DtlsError::Handshake(
                "no cipher suite is both requested and usable".into(),
            ));
        }
        b.extend_from_slice(&((offered.len() * 2) as u16).to_be_bytes());
        for suite in &offered {
            b.extend_from_slice(&suite.to_be_bytes());
        }
        b.extend_from_slice(&[1, 0]);
        let mut ext = Vec::new();
        if let Some(name) = &cfg.server_name {
            let mut v = Vec::new();
            let mut entry = vec![0u8];
            entry.extend_from_slice(&(name.len() as u16).to_be_bytes());
            entry.extend_from_slice(name.as_bytes());
            v.extend_from_slice(&(entry.len() as u16).to_be_bytes());
            v.extend_from_slice(&entry);
            put_ext(&mut ext, EXT_SERVER_NAME, &v);
        }
        let groups = if cfg.groups.is_empty() {
            DEFAULT_GROUPS.to_vec()
        } else {
            cfg.groups.clone()
        };
        let mut glist = ((groups.len() * 2) as u16).to_be_bytes().to_vec();
        for g in &groups {
            glist.extend_from_slice(&g.to_be_bytes());
        }
        put_ext(&mut ext, EXT_SUPPORTED_GROUPS, &glist);
        put_ext(&mut ext, EXT_EC_POINT_FORMATS, &[1, 0]);
        put_ext(
            &mut ext,
            EXT_SIGNATURE_ALGORITHMS,
            &[
                0,
                2,
                (SIG_RSA_PKCS1_SHA256 >> 8) as u8,
                SIG_RSA_PKCS1_SHA256 as u8,
            ],
        );
        if !cfg.alpn.is_empty() {
            put_ext(&mut ext, EXT_ALPN, &encode_alpn_list(&cfg.alpn));
        }
        put_ext(&mut ext, EXT_EXTENDED_MASTER_SECRET, &[]);
        put_ext(&mut ext, EXT_RENEGOTIATION_INFO, &[0]);
        if !cfg.srtp_profiles.is_empty() {
            put_ext(&mut ext, EXT_USE_SRTP, &encode_use_srtp(&cfg.srtp_profiles));
        }

        let offered_ticket = cfg
            .resume
            .as_deref()
            .and_then(decode_session_blob)
            .map(|(t, _)| t)
            .unwrap_or_default();
        put_ext(&mut ext, EXT_SESSION_TICKET, &offered_ticket);
        b.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        b.extend_from_slice(&ext);
        let msg = self.next_handshake(HT_CLIENT_HELLO, &b);
        self.flight = vec![FlightItem::Handshake { epoch: 0, msg }];
        self.rto_ms = INITIAL_RTO_MS;
        self.transmit_flight();
        Ok(())
    }

    fn client_handle_server_hello(&mut self, seq: u16, body: &[u8]) -> Result<(), DtlsError> {
        self.append_transcript(HT_SERVER_HELLO, seq, body);
        let mut r = Reader::new(body);
        let version = r.take(2)?;
        if version != DTLS12 {
            return Err(DtlsError::Handshake(
                "server selected an unsupported protocol version".into(),
            ));
        }
        self.server_random.copy_from_slice(r.take(32)?);
        let sid = r.vec8()?.to_vec();
        let suite = r.u16()?;
        let cfg_now = self.client_cfg.clone().unwrap_or_default();
        if !client_offered_suites(&cfg_now).contains(&suite) {
            return Err(DtlsError::Handshake(
                "server selected an unoffered cipher suite".into(),
            ));
        }
        self.suite = suite;
        if is_psk_suite(suite) {

            self.verified = true;
            self.verify_error = None;
        }
        if r.u8()? != 0 {
            return Err(DtlsError::Handshake("server selected compression".into()));
        }
        let exts = if r.done() {
            Vec::new()
        } else {
            parse_extensions(r.vec16()?)?
        };
        for (t, v) in &exts {
            match *t {
                EXT_EXTENDED_MASTER_SECRET => self.use_ems = true,
                EXT_USE_SRTP => {
                    let (profiles, _mki) = decode_use_srtp(v)?;
                    let offered = self
                        .client_cfg
                        .as_ref()
                        .map(|c| c.srtp_profiles.clone())
                        .unwrap_or_default();
                    if profiles.len() != 1 || !offered.contains(&profiles[0]) {
                        return Err(DtlsError::Handshake(
                            "server selected an unoffered SRTP profile".into(),
                        ));
                    }
                    self.srtp_profile = Some(profiles[0]);
                }
                EXT_ALPN => {
                    let list = decode_alpn_list(v)?;
                    let offered = self
                        .client_cfg
                        .as_ref()
                        .map(|c| c.alpn.clone())
                        .unwrap_or_default();
                    if list.len() != 1 || !offered.contains(&list[0]) {
                        return Err(DtlsError::Handshake(
                            "server selected an unoffered application protocol".into(),
                        ));
                    }
                    self.alpn = Some(list[0].clone());
                }
                _ => {}
            }
        }

        if !self.offered_session_id.is_empty() && sid == self.offered_session_id {
            let cfg = self.client_cfg.clone().unwrap_or_default();
            let Some((ticket, state)) = cfg.resume.as_deref().and_then(decode_session_blob) else {
                return Err(DtlsError::Handshake(
                    "server resumed an unoffered session".into(),
                ));
            };
            self.resumed = true;
            self.ticket = Some(ticket);
            self.use_ems = state.ems;
            self.master_secret = state.master_secret.clone();
            self.peer_cert_chain = state.peer_chain.clone();
            self.verified = true;
            self.verify_error = state.verify_error.as_deref().map(static_verify_code);
            if let (Some(code), true) = (self.verify_error, cfg.reject_unauthorized) {
                return Err(DtlsError::Handshake(format!(
                    "Peer certificate verification failed: {}",
                    verify_error_message(code)
                )));
            }
            self.derive_key_block();
            self.state = State::ClientWaitResumeServerFinished;
        }
        Ok(())
    }

    fn verify_server_chain(&mut self) -> Result<(), DtlsError> {
        let cfg = self.client_cfg.clone().unwrap_or_default();
        let leaf = rusty_x509::parse_certificate(&self.peer_cert_chain[0])
            .map_err(|e| DtlsError::Handshake(format!("invalid peer certificate: {e:?}")))?;
        if !matches!(
            leaf.subject_public_key_info.key,
            rusty_x509::PublicKey::Rsa { .. }
        ) {
            return Err(DtlsError::Handshake(
                "unsupported peer certificate key".into(),
            ));
        }
        let mut error = self.chain_error(&cfg.ca_der);
        if error.is_none() {
            if let Some(host) = &cfg.verify_host {
                if rusty_tls::validate_certificate_name(&leaf, host).is_err() {
                    error = Some("HOSTNAME_MISMATCH");
                }
            }
        }
        self.verified = true;
        self.verify_error = error;
        match error {
            Some(code) if cfg.reject_unauthorized => Err(DtlsError::Handshake(format!(
                "certificate verify failed ({})",
                verify_error_message(code)
            ))),
            _ => Ok(()),
        }
    }

    fn server_verify_client_chain(&mut self, chain: Vec<Vec<u8>>) -> Result<(), DtlsError> {
        let cfg = self.server_cfg.clone().expect("server config");
        self.verified = true;
        if chain.is_empty() {
            self.verify_error = Some("UNABLE_TO_GET_ISSUER_CERT");
            if cfg.request_cert && cfg.reject_unauthorized {
                return Err(DtlsError::Handshake(
                    "peer did not return a certificate".into(),
                ));
            }
            return Ok(());
        }
        self.peer_cert_chain = chain;
        self.verify_error = self.chain_error(&cfg.ca_der);
        if self.verify_error.is_some() && cfg.reject_unauthorized {
            return Err(DtlsError::Handshake(
                "client certificate: unknown ca".into(),
            ));
        }
        Ok(())
    }

    fn chain_error(&self, anchors: &[Vec<u8>]) -> Option<&'static str> {
        let Ok(mut current) = rusty_x509::parse_certificate(&self.peer_cert_chain[0]) else {
            return Some("CERT_UNTRUSTED");
        };
        for depth in 0..8 {
            let issuer_der = self
                .peer_cert_chain
                .get(depth + 1)
                .cloned()
                .into_iter()
                .chain(anchors.iter().cloned())
                .find(|d| {
                    rusty_x509::parse_certificate(d)
                        .map(|c| c.subject.raw_der == current.issuer.raw_der)
                        .unwrap_or(false)
                });
            let Some(issuer_der) = issuer_der else {
                return Some(if depth == 0 {
                    "UNABLE_TO_GET_ISSUER_CERT_LOCALLY"
                } else {
                    "UNABLE_TO_GET_ISSUER_CERT"
                });
            };
            let Ok(issuer) = rusty_x509::parse_certificate(&issuer_der) else {
                return Some("CERT_UNTRUSTED");
            };
            if rusty_x509::verify_signature(&current, &issuer.subject_public_key_info).is_err() {
                return Some("CERT_SIGNATURE_FAILURE");
            }
            if anchors.iter().any(|a| *a == issuer_der) {
                return None;
            }
            if issuer.subject.raw_der == issuer.issuer.raw_der {

                return Some("SELF_SIGNED_CERT_IN_CHAIN");
            }
            current = issuer;
        }
        Some("CERT_CHAIN_TOO_LONG")
    }

    fn client_handle_server_key_exchange(&mut self, body: &[u8]) -> Result<(), DtlsError> {
        let mut r = Reader::new(body);
        if is_psk_suite(self.suite) {

            let hint = r.vec16()?;
            self.psk_peer_text = if hint.is_empty() {
                None
            } else {
                Some(String::from_utf8_lossy(hint).into_owned())
            };
            if self.suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 {
                let curve_type = r.u8()?;
                let group = r.u16()?;
                let point = r.vec8()?.to_vec();
                let offered = self
                    .client_cfg
                    .as_ref()
                    .map(|c| c.groups.clone())
                    .filter(|g| !g.is_empty())
                    .unwrap_or_else(|| DEFAULT_GROUPS.to_vec());
                if curve_type != 3 || !offered.contains(&group) {
                    return Err(DtlsError::Handshake(
                        "server selected an unoffered ECDHE group".into(),
                    ));
                }
                self.group = group;
                self.peer_ecdhe_public = point;
            }
            return Ok(());
        }
        let curve_type = r.u8()?;
        let group = r.u16()?;
        let point = r.vec8()?.to_vec();
        let params_len = r.i;
        let sig_alg = r.u16()?;
        let sig = r.vec16()?;
        let offered = self
            .client_cfg
            .as_ref()
            .map(|c| c.groups.clone())
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| DEFAULT_GROUPS.to_vec());
        if curve_type != 3 || !offered.contains(&group) {
            return Err(DtlsError::Handshake(
                "server selected an unoffered ECDHE group".into(),
            ));
        }
        self.group = group;
        if sig_alg != SIG_RSA_PKCS1_SHA256 {
            return Err(DtlsError::Handshake(
                "unsupported server signature algorithm".into(),
            ));
        }
        let mut signed = self.client_random.to_vec();
        signed.extend_from_slice(&self.server_random);
        signed.extend_from_slice(&body[..params_len]);
        let hash = rusty_web_crypto::digest_sha256(&signed);
        let leaf = rusty_x509::parse_certificate(&self.peer_cert_chain[0])
            .map_err(|e| DtlsError::Handshake(format!("invalid peer certificate: {e:?}")))?;
        let rusty_x509::PublicKey::Rsa { n, e } = &leaf.subject_public_key_info.key else {
            return Err(DtlsError::Handshake(
                "unsupported peer certificate key".into(),
            ));
        };
        rusty_web_crypto::rsa_pkcs1_v15_verify(strip_zeros(n), e, &hash, sig, "SHA-256")
            .map_err(|_| DtlsError::Crypto("server key exchange signature invalid".into()))?;
        self.peer_ecdhe_public = point;
        Ok(())
    }

    fn client_send_final_flight(&mut self) -> Result<(), DtlsError> {
        let cfg = self.client_cfg.clone().unwrap_or_default();
        if is_psk_suite(self.suite) {
            return self.client_send_psk_final_flight(&cfg);
        }
        if self.peer_ecdhe_public.is_empty() || self.peer_cert_chain.is_empty() {
            return Err(DtlsError::Handshake("incomplete server flight".into()));
        }
        let mut cert_msg = None;
        if self.cert_requested {
            let mut list = Vec::new();
            for der in &cfg.cert_chain_der {
                put_u24(&mut list, der.len());
                list.extend_from_slice(der);
            }
            let mut body = Vec::new();
            put_u24(&mut body, list.len());
            body.extend_from_slice(&list);
            self.sent_client_cert = !cfg.cert_chain_der.is_empty();
            cert_msg = Some(self.next_handshake(HT_CERTIFICATE, &body));
        }
        let public = self.ecdhe_public()?;
        let mut cke = vec![public.len() as u8];
        cke.extend_from_slice(&public);
        let cke_msg = self.next_handshake(HT_CLIENT_KEY_EXCHANGE, &cke);

        let peer_public = self.peer_ecdhe_public.clone();
        let pms = self.ecdhe_shared(&peer_public)?;
        self.derive_keys(&pms);
        let mut cv_msg = None;
        if self.sent_client_cert {
            let hash = rusty_web_crypto::digest_sha256(&self.transcript);
            let sig = rusty_web_crypto::rsa_pkcs1_v15_sign(
                strip_zeros(&cfg.rsa_n),
                &cfg.rsa_d,
                &hash,
                "SHA-256",
            )
            .map_err(DtlsError::Crypto)?;
            let mut cv = SIG_RSA_PKCS1_SHA256.to_be_bytes().to_vec();
            cv.extend_from_slice(&(sig.len() as u16).to_be_bytes());
            cv.extend_from_slice(&sig);
            cv_msg = Some(self.next_handshake(HT_CERTIFICATE_VERIFY, &cv));
        }
        let verify = self.finished_verify_data(b"client finished");
        self.write_epoch = 1;
        let fin = self.next_handshake(HT_FINISHED, &verify);
        let mut flight = Vec::new();
        if let Some(m) = cert_msg {
            flight.push(FlightItem::Handshake { epoch: 0, msg: m });
        }
        flight.push(FlightItem::Handshake {
            epoch: 0,
            msg: cke_msg,
        });
        if let Some(m) = cv_msg {
            flight.push(FlightItem::Handshake { epoch: 0, msg: m });
        }
        flight.push(FlightItem::ChangeCipherSpec);
        flight.push(FlightItem::Handshake { epoch: 1, msg: fin });
        self.flight = flight;
        self.rto_ms = INITIAL_RTO_MS;
        self.state = State::ClientWaitServerFinished;
        self.transmit_flight();
        Ok(())
    }

    fn client_send_psk_final_flight(&mut self, cfg: &ClientConfig) -> Result<(), DtlsError> {
        let (identity, key) = cfg
            .psk
            .clone()
            .ok_or_else(|| DtlsError::Handshake("no PSK configured".into()))?;
        let mut cke = (identity.len() as u16).to_be_bytes().to_vec();
        cke.extend_from_slice(&identity);
        let other = if self.suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 {
            if self.peer_ecdhe_public.is_empty() {
                return Err(DtlsError::Handshake("incomplete server flight".into()));
            }
            let public = self.ecdhe_public()?;
            cke.push(public.len() as u8);
            cke.extend_from_slice(&public);
            let peer = self.peer_ecdhe_public.clone();
            self.ecdhe_shared(&peer)?
        } else {
            vec![0u8; key.len()]
        };
        let cke_msg = self.next_handshake(HT_CLIENT_KEY_EXCHANGE, &cke);
        self.derive_keys(&psk_premaster(&other, &key));
        let verify = self.finished_verify_data(b"client finished");
        self.write_epoch = 1;
        let fin = self.next_handshake(HT_FINISHED, &verify);
        self.flight = vec![
            FlightItem::Handshake {
                epoch: 0,
                msg: cke_msg,
            },
            FlightItem::ChangeCipherSpec,
            FlightItem::Handshake { epoch: 1, msg: fin },
        ];
        self.rto_ms = INITIAL_RTO_MS;
        self.state = State::ClientWaitServerFinished;
        self.transmit_flight();
        Ok(())
    }

    fn server_handle_client_hello(&mut self, seq: u16, body: &[u8]) -> Result<(), DtlsError> {
        let ch = decode_client_hello(body)?;

        self.send_msg_seq = seq;
        self.append_transcript(HT_CLIENT_HELLO, seq, body);
        self.client_random = ch.random;
        let cfg = self.server_cfg.clone().expect("server config");

        self.suite = *SERVER_SUITE_ORDER
            .iter()
            .filter(|s| {
                if is_psk_suite(**s) {
                    cfg.psk
                } else {
                    cfg.has_certificate()
                }
            })
            .filter(|s| cfg.suites.is_empty() || cfg.suites.contains(s))
            .find(|s| ch.cipher_suites.contains(s))
            .ok_or_else(|| DtlsError::Handshake("no shared cipher".into()))?;
        let ours = if cfg.groups.is_empty() {
            DEFAULT_GROUPS.to_vec()
        } else {
            cfg.groups.clone()
        };
        let theirs: Vec<u16> = match ch.ext(EXT_SUPPORTED_GROUPS) {
            Some(groups) => {
                let mut r = Reader::new(groups);
                r.vec16()?
                    .chunks(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect()
            }
            None => vec![GROUP_X25519],
        };
        if self.suite != SUITE_PSK_AES128_CCM8 {
            self.group = *ours
                .iter()
                .find(|g| theirs.contains(g))
                .ok_or_else(|| DtlsError::Handshake("no shared group".into()))?;
        }
        let mut selected_alpn = None;
        if let Some(v) = ch.ext(EXT_ALPN) {
            let offered = decode_alpn_list(v)?;
            if !cfg.alpn.is_empty() {
                match rusty_tls::select_alpn(&offered, &cfg.alpn) {
                    Some(p) => selected_alpn = Some(p),
                    None => return Err(DtlsError::Handshake("no application protocol".into())),
                }
            }
        }
        self.use_ems = ch.ext(EXT_EXTENDED_MASTER_SECRET).is_some();
        if let (Some(v), false) = (ch.ext(EXT_USE_SRTP), cfg.srtp_profiles.is_empty()) {
            let (theirs, _mki) = decode_use_srtp(v)?;
            self.srtp_profile = cfg
                .srtp_profiles
                .iter()
                .copied()
                .find(|p| theirs.contains(p));
        }
        if let Some(v) = ch.ext(EXT_SERVER_NAME) {
            self.peer_server_name = decode_server_name(v);
        }

        if let Some(reason) = cfg.refuse.clone() {
            return Err(DtlsError::Handshake(reason));
        }
        let cfg = self.server_cfg.clone().expect("server config");
        fill_random(&mut self.server_random)?;
        fill_random(&mut self.ecdhe_scalar)?;
        self.recv_msg_seq = seq + 1;
        self.alpn = selected_alpn.clone();
        if let Some(t) = ch.ext(EXT_SESSION_TICKET) {
            self.peer_supports_tickets = true;
            if !t.is_empty() && !ch.session_id.is_empty() {
                if let Some(state) = open_ticket(&cfg.ticket_keys, t) {
                    return self.server_resume(seq, &ch, state);
                }
            }
        }

        let mut sh = Vec::new();
        sh.extend_from_slice(&DTLS12);
        sh.extend_from_slice(&self.server_random);
        sh.push(0);
        sh.extend_from_slice(&self.suite.to_be_bytes());
        sh.push(0);
        let mut ext = Vec::new();
        if self.use_ems {
            put_ext(&mut ext, EXT_EXTENDED_MASTER_SECRET, &[]);
        }
        if ch.ext(EXT_RENEGOTIATION_INFO).is_some() {
            put_ext(&mut ext, EXT_RENEGOTIATION_INFO, &[0]);
        }
        put_ext(&mut ext, EXT_EC_POINT_FORMATS, &[1, 0]);
        if let Some(p) = &selected_alpn {
            put_ext(
                &mut ext,
                EXT_ALPN,
                &encode_alpn_list(std::slice::from_ref(p)),
            );
        }
        if self.peer_supports_tickets {
            put_ext(&mut ext, EXT_SESSION_TICKET, &[]);
        }
        if let Some(p) = self.srtp_profile {
            put_ext(&mut ext, EXT_USE_SRTP, &encode_use_srtp(&[p]));
        }
        sh.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        sh.extend_from_slice(&ext);
        self.alpn = selected_alpn;
        let sh_msg = self.next_handshake(HT_SERVER_HELLO, &sh);

        if is_psk_suite(self.suite) {
            return self.server_send_psk_flight(seq, sh_msg, &cfg);
        }
        let mut list = Vec::new();
        for der in &cfg.cert_chain_der {
            put_u24(&mut list, der.len());
            list.extend_from_slice(der);
        }
        let mut cert = Vec::new();
        put_u24(&mut cert, list.len());
        cert.extend_from_slice(&list);
        let cert_msg = self.next_handshake(HT_CERTIFICATE, &cert);

        let public = self.ecdhe_public()?;
        let mut params = vec![3u8];
        params.extend_from_slice(&self.group.to_be_bytes());
        params.push(public.len() as u8);
        params.extend_from_slice(&public);
        let mut signed = self.client_random.to_vec();
        signed.extend_from_slice(&self.server_random);
        signed.extend_from_slice(&params);
        let hash = rusty_web_crypto::digest_sha256(&signed);
        let sig = rusty_web_crypto::rsa_pkcs1_v15_sign(
            strip_zeros(&cfg.rsa_n),
            &cfg.rsa_d,
            &hash,
            "SHA-256",
        )
        .map_err(DtlsError::Crypto)?;
        let mut ske = params;
        ske.extend_from_slice(&SIG_RSA_PKCS1_SHA256.to_be_bytes());
        ske.extend_from_slice(&(sig.len() as u16).to_be_bytes());
        ske.extend_from_slice(&sig);
        let ske_msg = self.next_handshake(HT_SERVER_KEY_EXCHANGE, &ske);
        let mut cr_msg = None;
        if cfg.request_cert {
            let mut cr = vec![2u8, 1, 64];
            cr.extend_from_slice(&2u16.to_be_bytes());
            cr.extend_from_slice(&SIG_RSA_PKCS1_SHA256.to_be_bytes());
            let mut names = Vec::new();
            for der in &cfg.ca_der {
                if let Ok(c) = rusty_x509::parse_certificate(der) {
                    names.extend_from_slice(&(c.subject.raw_der.len() as u16).to_be_bytes());
                    names.extend_from_slice(&c.subject.raw_der);
                }
            }
            cr.extend_from_slice(&(names.len() as u16).to_be_bytes());
            cr.extend_from_slice(&names);
            cr_msg = Some(self.next_handshake(HT_CERTIFICATE_REQUEST, &cr));
        }
        let done_msg = self.next_handshake(HT_SERVER_HELLO_DONE, &[]);

        self.flight = vec![
            FlightItem::Handshake {
                epoch: 0,
                msg: sh_msg,
            },
            FlightItem::Handshake {
                epoch: 0,
                msg: cert_msg,
            },
            FlightItem::Handshake {
                epoch: 0,
                msg: ske_msg,
            },
        ];
        if let Some(cr) = cr_msg {
            self.flight
                .push(FlightItem::Handshake { epoch: 0, msg: cr });
        }
        self.flight.push(FlightItem::Handshake {
            epoch: 0,
            msg: done_msg,
        });
        self.peer_last_flight_seq = Some((seq, seq));
        self.rto_ms = INITIAL_RTO_MS;
        self.state = State::ServerWaitClientFlight;
        self.transmit_flight();
        Ok(())
    }

    fn server_send_psk_flight(
        &mut self,
        seq: u16,
        sh_msg: Vec<u8>,
        cfg: &ServerConfig,
    ) -> Result<(), DtlsError> {
        let hint = cfg.psk_hint.clone().unwrap_or_default();
        let mut flight = vec![FlightItem::Handshake {
            epoch: 0,
            msg: sh_msg,
        }];
        if self.suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 || !hint.is_empty() {
            let mut ske = (hint.len() as u16).to_be_bytes().to_vec();
            ske.extend_from_slice(&hint);
            if self.suite == SUITE_ECDHE_PSK_AES128_GCM_SHA256 {
                let public = self.ecdhe_public()?;
                ske.push(3);
                ske.extend_from_slice(&self.group.to_be_bytes());
                ske.push(public.len() as u8);
                ske.extend_from_slice(&public);
            }
            let ske_msg = self.next_handshake(HT_SERVER_KEY_EXCHANGE, &ske);
            flight.push(FlightItem::Handshake {
                epoch: 0,
                msg: ske_msg,
            });
        }
        let done_msg = self.next_handshake(HT_SERVER_HELLO_DONE, &[]);
        flight.push(FlightItem::Handshake {
            epoch: 0,
            msg: done_msg,
        });
        self.flight = flight;
        self.peer_last_flight_seq = Some((seq, seq));
        self.rto_ms = INITIAL_RTO_MS;
        self.state = State::ServerWaitClientFlight;
        self.transmit_flight();
        Ok(())
    }

    fn server_resume(
        &mut self,
        _seq: u16,
        ch: &ClientHello,
        state: ResumeState,
    ) -> Result<(), DtlsError> {
        let cfg = self.server_cfg.clone().expect("server config");
        self.resumed = true;
        self.use_ems = state.ems;
        self.master_secret = state.master_secret.clone();
        self.peer_cert_chain = state.peer_chain.clone();
        self.verified = true;
        self.verify_error = state.verify_error.as_deref().map(static_verify_code);
        let mut sh = Vec::new();
        sh.extend_from_slice(&DTLS12);
        sh.extend_from_slice(&self.server_random);
        sh.push(ch.session_id.len() as u8);
        sh.extend_from_slice(&ch.session_id);
        sh.extend_from_slice(&self.suite.to_be_bytes());
        sh.push(0);
        let mut ext = Vec::new();
        if self.use_ems {
            put_ext(&mut ext, EXT_EXTENDED_MASTER_SECRET, &[]);
        }
        if ch.ext(EXT_RENEGOTIATION_INFO).is_some() {
            put_ext(&mut ext, EXT_RENEGOTIATION_INFO, &[0]);
        }
        if let Some(p) = self.alpn.clone() {
            put_ext(
                &mut ext,
                EXT_ALPN,
                &encode_alpn_list(std::slice::from_ref(&p)),
            );
        }
        put_ext(&mut ext, EXT_SESSION_TICKET, &[]);
        if let Some(p) = self.srtp_profile {
            put_ext(&mut ext, EXT_USE_SRTP, &encode_use_srtp(&[p]));
        }
        sh.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        sh.extend_from_slice(&ext);
        let sh_msg = self.next_handshake(HT_SERVER_HELLO, &sh);
        let ticket = seal_ticket(&cfg.ticket_keys, &state)?;
        let nst = self.next_handshake(HT_NEW_SESSION_TICKET, &new_session_ticket_body(&ticket));
        self.derive_key_block();
        let verify = self.finished_verify_data(b"server finished");
        self.write_epoch = 1;
        let fin = self.next_handshake(HT_FINISHED, &verify);
        self.flight = vec![
            FlightItem::Handshake {
                epoch: 0,
                msg: sh_msg,
            },
            FlightItem::Handshake { epoch: 0, msg: nst },
            FlightItem::ChangeCipherSpec,
            FlightItem::Handshake { epoch: 1, msg: fin },
        ];
        self.rto_ms = INITIAL_RTO_MS;
        self.state = State::ServerWaitResumeClientFinished;
        self.transmit_flight();
        Ok(())
    }

    fn derive_keys(&mut self, pms: &[u8]) {
        self.master_secret = if self.use_ems {
            let session_hash = rusty_web_crypto::digest_sha256(&self.transcript);
            prf(pms, b"extended master secret", &session_hash, 48)
        } else {
            let mut seed = self.client_random.to_vec();
            seed.extend_from_slice(&self.server_random);
            prf(pms, b"master secret", &seed, 48)
        };
        self.derive_key_block();
    }

    fn derive_key_block(&mut self) {

        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        self.events.push_back(Event::Keylog(format!(
            "CLIENT_RANDOM {} {}",
            hex(&self.client_random),
            hex(&self.master_secret)
        )));
        let mut seed = self.server_random.to_vec();
        seed.extend_from_slice(&self.client_random);
        let kb = prf(&self.master_secret, b"key expansion", &seed, 2 * 16 + 2 * 4);
        let (ck, sk, civ, siv) = (
            kb[0..16].to_vec(),
            kb[16..32].to_vec(),
            kb[32..36].to_vec(),
            kb[36..40].to_vec(),
        );
        let ccm8 = self.suite == SUITE_PSK_AES128_CCM8;
        self.pending_keys = Some(if self.is_client {
            Keys {
                ccm8,
                write_key: ck,
                write_iv: civ,
                read_key: sk,
                read_iv: siv,
            }
        } else {
            Keys {
                ccm8,
                write_key: sk,
                write_iv: siv,
                read_key: ck,
                read_iv: civ,
            }
        });
    }

    fn finished_verify_data(&self, label: &[u8]) -> Vec<u8> {
        let h = rusty_web_crypto::digest_sha256(&self.transcript);
        prf(&self.master_secret, label, &h, 12)
    }

    fn plain_record(&mut self, ct: u8, body: &[u8]) -> Vec<u8> {
        let seq = self.write_seq[0];
        self.write_seq[0] += 1;
        encode_record(ct, DTLS12, 0, seq, body)
    }

    fn protect_record(&mut self, ct: u8, body: &[u8]) -> Result<Vec<u8>, DtlsError> {
        let keys = self
            .keys
            .clone()
            .or_else(|| self.pending_keys.clone())
            .ok_or(DtlsError::Closed)?;
        let seq = self.write_seq[1];
        self.write_seq[1] += 1;
        let frag = seal(&keys, 1, seq, ct, body)?;
        Ok(encode_record(ct, DTLS12, 1, seq, &frag))
    }

    fn transmit_flight(&mut self) {
        let items = self.flight.clone();
        let mut datagram: Vec<u8> = Vec::new();
        let max_plain = self.mtu - RECORD_HEADER - GCM_OVERHEAD - HANDSHAKE_HEADER;
        for item in items {
            let records: Vec<Vec<u8>> = match item {
                FlightItem::ChangeCipherSpec => vec![self.plain_record(CT_CCS, &[1])],
                FlightItem::Handshake { epoch, msg } => fragment_message(&msg, max_plain)
                    .into_iter()
                    .filter_map(|f| {
                        if epoch == 0 {
                            Some(self.plain_record(CT_HANDSHAKE, &f))
                        } else {
                            self.protect_record(CT_HANDSHAKE, &f).ok()
                        }
                    })
                    .collect(),
            };
            for rec in records {
                if !datagram.is_empty() && datagram.len() + rec.len() > self.mtu {
                    self.output.push_back(std::mem::take(&mut datagram));
                }
                datagram.extend_from_slice(&rec);
            }
        }
        if !datagram.is_empty() {
            self.output.push_back(datagram);
        }
        self.timer_armed = true;
        self.elapsed_since_send_ms = 0;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResumeState {
    master_secret: Vec<u8>,
    ems: bool,
    verify_error: Option<String>,
    peer_chain: Vec<Vec<u8>>,
}

impl ResumeState {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.master_secret);
        out.push(self.ems as u8);
        let err = self.verify_error.clone().unwrap_or_default();
        out.push(err.len() as u8);
        out.extend_from_slice(err.as_bytes());
        out.push(self.peer_chain.len() as u8);
        for der in &self.peer_chain {
            put_u24(&mut out, der.len());
            out.extend_from_slice(der);
        }
        out
    }
    fn decode(b: &[u8]) -> Option<ResumeState> {
        let mut r = Reader::new(b);
        let master_secret = r.take(48).ok()?.to_vec();
        let ems = r.u8().ok()? != 0;
        let err = r.vec8().ok()?;
        let verify_error = if err.is_empty() {
            None
        } else {
            Some(String::from_utf8(err.to_vec()).ok()?)
        };
        let n = r.u8().ok()?;
        let mut peer_chain = Vec::new();
        for _ in 0..n {
            peer_chain.push(r.vec24().ok()?.to_vec());
        }
        if !r.done() {
            return None;
        }
        Some(ResumeState {
            master_secret,
            ems,
            verify_error,
            peer_chain,
        })
    }
}

fn seal_ticket(keys: &[u8; TICKET_KEYS_LEN], state: &ResumeState) -> Result<Vec<u8>, DtlsError> {
    let name = &keys[..16];
    let mut nonce = [0u8; 12];
    fill_random(&mut nonce)?;
    let ct = rusty_web_crypto::aes_gcm_encrypt(&keys[48..80], &nonce, name, &state.encode())
        .map_err(DtlsError::Crypto)?;
    let mut t = name.to_vec();
    t.extend_from_slice(&nonce);
    t.extend_from_slice(&ct);
    Ok(t)
}

fn open_ticket(keys: &[u8; TICKET_KEYS_LEN], ticket: &[u8]) -> Option<ResumeState> {
    if ticket.len() < 16 + 12 + 16 || ticket[..16] != keys[..16] {
        return None;
    }
    let pt = rusty_web_crypto::aes_gcm_decrypt(
        &keys[48..80],
        &ticket[16..28],
        &keys[..16],
        &ticket[28..],
    )
    .ok()?;
    ResumeState::decode(&pt)
}

const SESSION_BLOB_MAGIC: &[u8; 4] = b"CDS1";

fn encode_session_blob(ticket: &[u8], state: &ResumeState) -> Vec<u8> {
    let mut out = SESSION_BLOB_MAGIC.to_vec();
    out.extend_from_slice(&(ticket.len() as u16).to_be_bytes());
    out.extend_from_slice(ticket);
    out.extend_from_slice(&state.encode());
    out
}

fn decode_session_blob(b: &[u8]) -> Option<(Vec<u8>, ResumeState)> {
    if b.len() < 6 || &b[..4] != SESSION_BLOB_MAGIC {
        return None;
    }
    let mut r = Reader::new(&b[4..]);
    let ticket = r.vec16().ok()?.to_vec();
    let state = ResumeState::decode(&b[4 + 2 + ticket.len()..])?;
    Some((ticket, state))
}

pub fn client_hello_server_name(datagram: &[u8]) -> Option<String> {
    let (ct, _, epoch, _, frag, _) = parse_record_header(datagram)?;
    if ct != CT_HANDSHAKE || epoch != 0 {
        return None;
    }
    let h = parse_handshake_header(frag)?;
    if h.msg_type != HT_CLIENT_HELLO || h.frag_offset != 0 || h.frag_len != h.length {
        return None;
    }
    let ch = decode_client_hello(&frag[HANDSHAKE_HEADER..HANDSHAKE_HEADER + h.frag_len]).ok()?;
    decode_server_name(ch.ext(EXT_SERVER_NAME)?)
}

pub fn session_blob_is_valid(blob: &[u8]) -> bool {
    decode_session_blob(blob).is_some()
}

pub fn verify_error_message(code: &str) -> &'static str {
    match code {
        "UNABLE_TO_GET_ISSUER_CERT_LOCALLY" => "unable to get local issuer certificate",
        "UNABLE_TO_GET_ISSUER_CERT" => "unable to get issuer certificate",
        "CERT_SIGNATURE_FAILURE" => "certificate signature failure",
        "HOSTNAME_MISMATCH" => "Hostname mismatch",
        "CERT_CHAIN_TOO_LONG" => "certificate chain too long",
        _ => "certificate verify failed",
    }
}

fn encode_use_srtp(profiles: &[u16]) -> Vec<u8> {
    let mut v = ((profiles.len() * 2) as u16).to_be_bytes().to_vec();
    for p in profiles {
        v.extend_from_slice(&p.to_be_bytes());
    }
    v.push(0);
    v
}

fn decode_use_srtp(v: &[u8]) -> Result<(Vec<u16>, Vec<u8>), DtlsError> {
    let mut r = Reader::new(v);
    let list = r.vec16()?;
    if list.len() % 2 != 0 {
        return Err(DtlsError::Decode("odd use_srtp profile list"));
    }
    let mki = r.vec8()?.to_vec();
    Ok((
        list.chunks(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect(),
        mki,
    ))
}

fn psk_premaster(other: &[u8], psk: &[u8]) -> Vec<u8> {
    let mut pms = (other.len() as u16).to_be_bytes().to_vec();
    pms.extend_from_slice(other);
    pms.extend_from_slice(&(psk.len() as u16).to_be_bytes());
    pms.extend_from_slice(psk);
    pms
}

fn client_offered_suites(cfg: &ClientConfig) -> Vec<u16> {
    let base: Vec<u16> = if cfg.psk.is_some() || cfg.psk_callback {
        vec![SUITE_ECDHE_PSK_AES128_GCM_SHA256, SUITE_PSK_AES128_CCM8]
    } else {
        vec![SUITE_ECDHE_RSA_AES128_GCM_SHA256]
    };
    base.into_iter()
        .filter(|s| cfg.suites.is_empty() || cfg.suites.contains(s))
        .collect()
}

fn new_session_ticket_body(ticket: &[u8]) -> Vec<u8> {
    let mut b = TICKET_LIFETIME_SECS.to_be_bytes().to_vec();
    b.extend_from_slice(&(ticket.len() as u16).to_be_bytes());
    b.extend_from_slice(ticket);
    b
}

fn static_verify_code(code: &str) -> &'static str {
    match code {
        "UNABLE_TO_GET_ISSUER_CERT_LOCALLY" => "UNABLE_TO_GET_ISSUER_CERT_LOCALLY",
        "UNABLE_TO_GET_ISSUER_CERT" => "UNABLE_TO_GET_ISSUER_CERT",
        "CERT_SIGNATURE_FAILURE" => "CERT_SIGNATURE_FAILURE",
        "HOSTNAME_MISMATCH" => "HOSTNAME_MISMATCH",
        "SELF_SIGNED_CERT_IN_CHAIN" => "SELF_SIGNED_CERT_IN_CHAIN",
        "CERT_CHAIN_TOO_LONG" => "CERT_CHAIN_TOO_LONG",
        _ => "CERT_UNTRUSTED",
    }
}

fn fill_random(buf: &mut [u8]) -> Result<(), DtlsError> {
    rusty_web_crypto::get_random_values(buf).map_err(|e| DtlsError::Crypto(format!("RNG: {e}")))
}

#[cfg(test)]
mod tests;
