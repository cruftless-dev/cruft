
use crate::driver::{volatile_wipe_secret_bytes, TlsSecret};
use crate::record::TlsError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeType {
    ClientHello = 1,
    ServerHello = 2,
    NewSessionTicket = 4,
    EndOfEarlyData = 5,
    EncryptedExtensions = 8,
    Certificate = 11,
    CertificateRequest = 13,
    CertificateVerify = 15,
    Finished = 20,
    KeyUpdate = 24,
    MessageHash = 254,
}

impl HandshakeType {
    pub fn from_u8(b: u8) -> Option<HandshakeType> {
        use HandshakeType::*;
        Some(match b {
            1 => ClientHello,
            2 => ServerHello,
            4 => NewSessionTicket,
            5 => EndOfEarlyData,
            8 => EncryptedExtensions,
            11 => Certificate,
            13 => CertificateRequest,
            15 => CertificateVerify,
            20 => Finished,
            24 => KeyUpdate,
            254 => MessageHash,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub struct HandshakeMessage {
    pub msg_type: HandshakeType,
    pub body: Vec<u8>,
}

pub fn encode_handshake(msg: &HandshakeMessage) -> Vec<u8> {
    let len = msg.body.len();
    let mut out = Vec::with_capacity(4 + len);
    out.push(msg.msg_type as u8);
    out.push(((len >> 16) & 0xFF) as u8);
    out.push(((len >> 8) & 0xFF) as u8);
    out.push((len & 0xFF) as u8);
    out.extend_from_slice(&msg.body);
    out
}

pub fn decode_handshake(buf: &[u8]) -> Result<(HandshakeMessage, usize), TlsError> {
    if buf.len() < 4 {
        return Err(TlsError::UnexpectedEnd);
    }
    let msg_type = HandshakeType::from_u8(buf[0]).ok_or(TlsError::UnknownContentType(buf[0]))?;
    let len = ((buf[1] as usize) << 16) | ((buf[2] as usize) << 8) | (buf[3] as usize);
    if buf.len() < 4 + len {
        return Err(TlsError::UnexpectedEnd);
    }
    let body = buf[4..4 + len].to_vec();
    Ok((HandshakeMessage { msg_type, body }, 4 + len))
}

pub fn hello_retry_transcript_prefix(hash: HashAlgorithm, client_hello: &[u8]) -> Vec<u8> {
    encode_handshake(&HandshakeMessage {
        msg_type: HandshakeType::MessageHash,
        body: hash.digest(client_hello),
    })
}

#[derive(Debug, Clone, Copy)]
pub enum HashAlgorithm {
    Sha256,
    Sha384,
}

impl HashAlgorithm {

    pub fn for_secret_len(len: usize) -> Option<Self> {
        match len {
            32 => Some(HashAlgorithm::Sha256),
            48 => Some(HashAlgorithm::Sha384),
            _ => None,
        }
    }

    pub fn output_len(&self) -> usize {
        match self {
            HashAlgorithm::Sha256 => 32,
            HashAlgorithm::Sha384 => 48,
        }
    }

    pub fn digest(&self, data: &[u8]) -> Vec<u8> {
        match self {
            HashAlgorithm::Sha256 => rusty_web_crypto::digest_sha256(data).to_vec(),
            HashAlgorithm::Sha384 => rusty_web_crypto::digest_sha384(data).to_vec(),
        }
    }

    pub fn empty_hash(&self) -> Vec<u8> {
        self.digest(&[])
    }

    pub fn hkdf_extract(&self, salt: &[u8], ikm: &[u8]) -> Vec<u8> {

        match self {
            HashAlgorithm::Sha256 => rusty_web_crypto::hmac_sha256(salt, ikm).to_vec(),
            HashAlgorithm::Sha384 => rusty_web_crypto::hmac_sha384(salt, ikm).to_vec(),
        }
    }

    pub fn hkdf_expand(&self, prk: &[u8], info: &[u8], length: usize) -> Result<Vec<u8>, String> {
        let hash_len = self.output_len();
        if length > 255 * hash_len {
            return Err("HKDF-Expand: length too large".into());
        }
        let mut out = Vec::with_capacity(length);
        let mut t_prev: Vec<u8> = Vec::new();
        let n = (length + hash_len - 1) / hash_len;
        for i in 1..=n {
            let mut input = Vec::with_capacity(t_prev.len() + info.len() + 1);
            input.extend_from_slice(&t_prev);
            input.extend_from_slice(info);
            input.push(i as u8);
            let t_i: Vec<u8> = match self {
                HashAlgorithm::Sha256 => rusty_web_crypto::hmac_sha256(prk, &input).to_vec(),
                HashAlgorithm::Sha384 => rusty_web_crypto::hmac_sha384(prk, &input).to_vec(),
            };
            out.extend_from_slice(&t_i);
            t_prev = t_i;
        }
        out.truncate(length);
        Ok(out)
    }
}

pub fn hkdf_expand_label(
    hash: HashAlgorithm,
    secret: &[u8],
    label: &[u8],
    context: &[u8],
    length: u16,
) -> Result<Vec<u8>, TlsError> {
    let full_label_len = b"tls13 ".len() + label.len();
    if full_label_len > 255 {
        return Err(TlsError::SignatureFail("label too long".into()));
    }
    if context.len() > 255 {
        return Err(TlsError::SignatureFail("context too long".into()));
    }
    let mut info = Vec::with_capacity(2 + 1 + full_label_len + 1 + context.len());
    info.push((length >> 8) as u8);
    info.push((length & 0xFF) as u8);
    info.push(full_label_len as u8);
    info.extend_from_slice(b"tls13 ");
    info.extend_from_slice(label);
    info.push(context.len() as u8);
    info.extend_from_slice(context);
    hash.hkdf_expand(secret, &info, length as usize)
        .map_err(|e| TlsError::SignatureFail(e))
}

pub fn derive_secret(
    hash: HashAlgorithm,
    secret: &[u8],
    label: &[u8],
    transcript_hash: &[u8],
) -> Result<Vec<u8>, TlsError> {
    hkdf_expand_label(
        hash,
        secret,
        label,
        transcript_hash,
        hash.output_len() as u16,
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tls13NewSessionTicket {
    pub lifetime_secs: u32,
    pub age_add: u32,
    pub nonce: Vec<u8>,
    pub ticket: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tls13StoredTicket {
    pub ticket: Tls13NewSessionTicket,
    pub issued_unix_millis: u64,
    pub psk: TlsSecret,
}

const CRUFT_TLS13_SESSION_MAGIC_V2: &[u8; 4] = b"CRS2";
const CRUFT_TLS13_SESSION_MAGIC_V3: &[u8; 4] = b"CRS3";

impl Tls13StoredTicket {

    pub fn is_live_at(&self, now_unix_millis: u64) -> bool {
        self.ticket.lifetime_secs != 0
            && now_unix_millis.saturating_sub(self.issued_unix_millis)
                < u64::from(self.ticket.lifetime_secs).saturating_mul(1_000)
    }

    pub fn obfuscated_ticket_age(&self, now_unix_millis: u64) -> u32 {
        let age_millis = now_unix_millis
            .saturating_sub(self.issued_unix_millis)
            .min(u32::MAX as u64) as u32;
        self.ticket.age_add.wrapping_add(age_millis)
    }

    pub fn encode_for_host(&self, host: &str) -> Option<Vec<u8>> {
        if self.ticket.ticket.is_empty()
            || self.ticket.nonce.len() > u8::MAX as usize
            || self.ticket.ticket.len() > u16::MAX as usize
        {
            return None;
        }

        let suite = match HashAlgorithm::for_secret_len(self.psk.len())? {
            HashAlgorithm::Sha256 => crate::client::CIPHER_AES_128_GCM_SHA256,
            HashAlgorithm::Sha384 => crate::client::CIPHER_AES_256_GCM_SHA384,
        };
        let host_hash = rusty_web_crypto::digest_sha256(host.as_bytes());
        let mut out = Vec::with_capacity(
            4 + 32
                + 2
                + 8
                + 4
                + 4
                + 1
                + self.ticket.nonce.len()
                + 2
                + self.ticket.ticket.len()
                + self.psk.len(),
        );
        out.extend_from_slice(CRUFT_TLS13_SESSION_MAGIC_V3);
        out.extend_from_slice(&host_hash);
        out.extend_from_slice(&suite.to_be_bytes());
        out.extend_from_slice(&self.issued_unix_millis.to_be_bytes());
        out.extend_from_slice(&self.ticket.lifetime_secs.to_be_bytes());
        out.extend_from_slice(&self.ticket.age_add.to_be_bytes());
        out.push(self.ticket.nonce.len() as u8);
        out.extend_from_slice(&self.ticket.nonce);
        out.extend_from_slice(&(self.ticket.ticket.len() as u16).to_be_bytes());
        out.extend_from_slice(&self.ticket.ticket);
        out.extend_from_slice(&self.psk);
        Some(out)
    }

    pub fn decode_for_host(host: &str, bytes: &[u8]) -> Result<Self, TlsError> {
        let fixed_len = 4 + 32 + 2 + 8 + 4 + 4 + 1 + 2 + HashAlgorithm::Sha256.output_len();
        if bytes.len() < fixed_len
            || (!bytes.starts_with(CRUFT_TLS13_SESSION_MAGIC_V2)
                && !bytes.starts_with(CRUFT_TLS13_SESSION_MAGIC_V3))
        {
            return Err(TlsError::SignatureFail(
                "unsupported TLS 1.3 session format".into(),
            ));
        }
        let expected_host_hash = rusty_web_crypto::digest_sha256(host.as_bytes());
        if !finished_verify_data_equal(&bytes[4..36], &expected_host_hash) {
            return Err(TlsError::SignatureFail(
                "TLS session is bound to another host".into(),
            ));
        }
        let mut cursor = 36;
        let cipher_suite = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
        cursor += 2;
        let psk_len = match cipher_suite {
            crate::client::CIPHER_AES_128_GCM_SHA256 => HashAlgorithm::Sha256.output_len(),
            crate::client::CIPHER_AES_256_GCM_SHA384 => HashAlgorithm::Sha384.output_len(),
            _ => {
                return Err(TlsError::SignatureFail(
                    "TLS 1.3 session has an unsupported cipher suite".into(),
                ))
            }
        };
        let issued = u64::from_be_bytes(bytes[cursor..cursor + 8].try_into().unwrap());
        let issued_unix_millis = if bytes.starts_with(CRUFT_TLS13_SESSION_MAGIC_V2) {
            issued.saturating_mul(1_000)
        } else {
            issued
        };
        cursor += 8;
        let lifetime_secs = u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        if lifetime_secs > 604_800 {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 session ticket lifetime exceeds seven days".into(),
            ));
        }
        let age_add = u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        let nonce_len = bytes[cursor] as usize;
        cursor += 1;
        if bytes.len() < cursor + nonce_len + 2 + psk_len {
            return Err(TlsError::UnexpectedEnd);
        }
        let nonce = bytes[cursor..cursor + nonce_len].to_vec();
        cursor += nonce_len;
        let ticket_len = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
        cursor += 2;
        if ticket_len == 0 || bytes.len() != cursor + ticket_len + psk_len {
            return Err(TlsError::SignatureFail("malformed TLS 1.3 session".into()));
        }
        let ticket = bytes[cursor..cursor + ticket_len].to_vec();
        cursor += ticket_len;
        Ok(Self {
            ticket: Tls13NewSessionTicket {
                lifetime_secs,
                age_add,
                nonce,
                ticket,
            },
            issued_unix_millis,
            psk: bytes[cursor..].to_vec().into(),
        })
    }
}

impl Tls13NewSessionTicket {

    pub fn derive_resumption_psk(
        &self,
        hash: HashAlgorithm,
        resumption_master_secret: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        if resumption_master_secret.len() != hash.output_len() {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 resumption master secret has wrong length".into(),
            ));
        }
        hkdf_expand_label(
            hash,
            resumption_master_secret,
            b"resumption",
            &self.nonce,
            hash.output_len() as u16,
        )
    }
}

pub fn parse_tls13_new_session_ticket(body: &[u8]) -> Result<Tls13NewSessionTicket, TlsError> {
    if body.len() < 4 + 4 + 1 + 2 + 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let lifetime_secs = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);

    if lifetime_secs > 604_800 {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 session ticket lifetime exceeds seven days".into(),
        ));
    }
    let age_add = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
    let nonce_len = body[8] as usize;
    let mut cursor = 9;
    if body.len() < cursor + nonce_len + 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let nonce = body[cursor..cursor + nonce_len].to_vec();
    cursor += nonce_len;
    let ticket_len = u16::from_be_bytes([body[cursor], body[cursor + 1]]) as usize;
    cursor += 2;
    if ticket_len == 0 || body.len() < cursor + ticket_len + 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let ticket = body[cursor..cursor + ticket_len].to_vec();
    cursor += ticket_len;
    let extensions_len = u16::from_be_bytes([body[cursor], body[cursor + 1]]) as usize;
    cursor += 2;
    if body.len() != cursor + extensions_len {
        return Err(TlsError::UnexpectedEnd);
    }
    if extensions_len != 0 {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 session ticket extensions require unsupported 0-RTT policy".into(),
        ));
    }
    Ok(Tls13NewSessionTicket {
        lifetime_secs,
        age_add,
        nonce,
        ticket,
    })
}

pub fn encode_tls13_new_session_ticket(
    ticket: &Tls13NewSessionTicket,
) -> Result<Vec<u8>, TlsError> {
    if ticket.lifetime_secs > 604_800 {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 session ticket lifetime exceeds seven days".into(),
        ));
    }
    if ticket.nonce.len() > u8::MAX as usize
        || ticket.ticket.is_empty()
        || ticket.ticket.len() > u16::MAX as usize
    {
        return Err(TlsError::SignatureFail(
            "invalid TLS 1.3 session ticket shape".into(),
        ));
    }
    let mut body = Vec::with_capacity(4 + 4 + 1 + ticket.nonce.len() + 2 + ticket.ticket.len() + 2);
    body.extend_from_slice(&ticket.lifetime_secs.to_be_bytes());
    body.extend_from_slice(&ticket.age_add.to_be_bytes());
    body.push(ticket.nonce.len() as u8);
    body.extend_from_slice(&ticket.nonce);
    body.extend_from_slice(&(ticket.ticket.len() as u16).to_be_bytes());
    body.extend_from_slice(&ticket.ticket);
    body.extend_from_slice(&0u16.to_be_bytes());
    Ok(body)
}

#[derive(Clone)]
pub struct KeySchedule {
    pub hash: HashAlgorithm,
    pub early_secret: Vec<u8>,
    pub handshake_secret: Vec<u8>,
    pub master_secret: Vec<u8>,
}

impl Drop for KeySchedule {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.early_secret);
        volatile_wipe_secret_bytes(&mut self.handshake_secret);
        volatile_wipe_secret_bytes(&mut self.master_secret);
    }
}

impl KeySchedule {

    pub fn new(hash: HashAlgorithm, dhe: &[u8], transcript_hello: &[u8]) -> Result<Self, TlsError> {
        let zeros = vec![0u8; hash.output_len()];
        Self::new_with_psk(hash, &zeros, dhe, transcript_hello)
    }

    pub fn new_with_psk(
        hash: HashAlgorithm,
        psk: &[u8],
        dhe: &[u8],
        transcript_hello: &[u8],
    ) -> Result<Self, TlsError> {
        if psk.len() != hash.output_len() {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 PSK length does not match handshake hash".into(),
            ));
        }
        let zeros = vec![0u8; hash.output_len()];

        let early_secret = hash.hkdf_extract(&zeros, psk);

        let empty_hash = hash.empty_hash();
        let derived_early = hkdf_expand_label(
            hash,
            &early_secret,
            b"derived",
            &empty_hash,
            hash.output_len() as u16,
        )?;

        let handshake_secret = hash.hkdf_extract(&derived_early, dhe);

        let derived_handshake = hkdf_expand_label(
            hash,
            &handshake_secret,
            b"derived",
            &empty_hash,
            hash.output_len() as u16,
        )?;

        let master_secret = hash.hkdf_extract(&derived_handshake, &zeros);
        let _ = transcript_hello;
        Ok(KeySchedule {
            hash,
            early_secret,
            handshake_secret,
            master_secret,
        })
    }

    pub fn client_handshake_traffic(
        &self,
        transcript_through_sh: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        derive_secret(
            self.hash,
            &self.handshake_secret,
            b"c hs traffic",
            transcript_through_sh,
        )
    }

    pub fn server_handshake_traffic(
        &self,
        transcript_through_sh: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        derive_secret(
            self.hash,
            &self.handshake_secret,
            b"s hs traffic",
            transcript_through_sh,
        )
    }

    pub fn client_application_traffic(
        &self,
        transcript_through_sf: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        derive_secret(
            self.hash,
            &self.master_secret,
            b"c ap traffic",
            transcript_through_sf,
        )
    }

    pub fn server_application_traffic(
        &self,
        transcript_through_sf: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        derive_secret(
            self.hash,
            &self.master_secret,
            b"s ap traffic",
            transcript_through_sf,
        )
    }

    pub fn exporter_master_secret(
        &self,
        transcript_through_sf: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        derive_secret(
            self.hash,
            &self.master_secret,
            b"exp master",
            transcript_through_sf,
        )
    }

    pub fn resumption_master_secret(
        &self,
        transcript_through_client_finished: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        derive_secret(
            self.hash,
            &self.master_secret,
            b"res master",
            transcript_through_client_finished,
        )
    }
}

#[derive(Clone)]
pub struct TrafficKeys {

    pub key: Vec<u8>,

    pub iv: Vec<u8>,
}

impl Drop for TrafficKeys {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.key);
        volatile_wipe_secret_bytes(&mut self.iv);
    }
}

pub fn derive_traffic_keys(
    hash: HashAlgorithm,
    traffic_secret: &[u8],
    key_len: usize,
    iv_len: usize,
) -> Result<TrafficKeys, TlsError> {
    let key = hkdf_expand_label(hash, traffic_secret, b"key", &[], key_len as u16)?;
    let iv = hkdf_expand_label(hash, traffic_secret, b"iv", &[], iv_len as u16)?;
    Ok(TrafficKeys { key, iv })
}

pub fn export_keying_material_tls13(
    hash: HashAlgorithm,
    exporter_master_secret: &[u8],
    label: &[u8],
    context: &[u8],
    length: usize,
) -> Result<Vec<u8>, TlsError> {
    if length > u16::MAX as usize {
        return Err(TlsError::SignatureFail("exporter length too large".into()));
    }
    let derived_secret = derive_secret(hash, exporter_master_secret, label, &hash.empty_hash())?;
    let context_hash = hash.digest(context);
    hkdf_expand_label(
        hash,
        &derived_secret,
        b"exporter",
        &context_hash,
        length as u16,
    )
}

pub fn record_nonce(iv: &[u8], seq: u64) -> Vec<u8> {
    let mut nonce = iv.to_vec();
    let n = nonce.len();

    for i in 0..8 {
        let shift = 8 * (7 - i);
        let byte = ((seq >> shift) & 0xFF) as u8;
        nonce[n - 8 + i] ^= byte;
    }
    nonce
}

pub(crate) fn aead_reject_work_floor(key: &[u8]) {
    let nonce = [0u8; 12];
    let aad = [0u8; 13];
    let ct_and_tag = [0u8; 32];
    let _ = rusty_web_crypto::aes_gcm_decrypt(key, &nonce, &aad, &ct_and_tag);
}

pub fn aead_encrypt_record(
    keys: &TrafficKeys,
    seq: u64,
    inner_content_type: u8,
    plaintext: &[u8],
) -> Result<Vec<u8>, TlsError> {
    crate::record::check_record_sequence(seq)?;
    let mut inner = Vec::with_capacity(plaintext.len() + 1);
    inner.extend_from_slice(plaintext);
    inner.push(inner_content_type);
    let nonce = record_nonce(&keys.iv, seq);

    let ct_len = inner.len() + 16;
    let mut aad = vec![0x17, 0x03, 0x03];
    aad.push(((ct_len >> 8) & 0xFF) as u8);
    aad.push((ct_len & 0xFF) as u8);
    rusty_web_crypto::aes_gcm_encrypt(&keys.key, &nonce, &aad, &inner)
        .map_err(|e| TlsError::SignatureFail(e))
}

pub fn aead_decrypt_record(
    keys: &TrafficKeys,
    seq: u64,
    ct_fragment: &[u8],
) -> Result<(u8, Vec<u8>), TlsError> {
    crate::record::check_record_sequence(seq)?;
    if ct_fragment.len() < 16 {
        aead_reject_work_floor(&keys.key);
        return Err(TlsError::UnexpectedEnd);
    }
    let nonce = record_nonce(&keys.iv, seq);
    let mut aad = vec![0x17, 0x03, 0x03];
    aad.push(((ct_fragment.len() >> 8) & 0xFF) as u8);
    aad.push((ct_fragment.len() & 0xFF) as u8);
    let inner = rusty_web_crypto::aes_gcm_decrypt(&keys.key, &nonce, &aad, ct_fragment)
        .map_err(|e| TlsError::SignatureFail(e))?;
    if inner.is_empty() {
        return Err(TlsError::UnexpectedEnd);
    }

    let mut end = inner.len();
    while end > 0 && inner[end - 1] == 0 {
        end -= 1;
    }
    if end == 0 {
        return Err(TlsError::UnexpectedEnd);
    }
    let content_type = inner[end - 1];
    let plaintext = inner[..end - 1].to_vec();
    Ok((content_type, plaintext))
}

pub fn finished_mac(
    hash: HashAlgorithm,
    secret: &[u8],
    transcript_hash: &[u8],
) -> Result<Vec<u8>, TlsError> {
    let finished_key = hkdf_expand_label(hash, secret, b"finished", &[], hash.output_len() as u16)?;
    Ok(match hash {
        HashAlgorithm::Sha256 => {
            rusty_web_crypto::hmac_sha256(&finished_key, transcript_hash).to_vec()
        }
        HashAlgorithm::Sha384 => {
            rusty_web_crypto::hmac_sha384(&finished_key, transcript_hash).to_vec()
        }
    })
}

pub fn tls13_resumption_binder(
    hash: HashAlgorithm,
    psk: &[u8],
    truncated_client_hello: &[u8],
) -> Result<Vec<u8>, TlsError> {
    if psk.len() != hash.output_len() {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 PSK length does not match handshake hash".into(),
        ));
    }
    let zeros = vec![0u8; hash.output_len()];
    let early_secret = hash.hkdf_extract(&zeros, psk);
    let binder_key = derive_secret(hash, &early_secret, b"res binder", &hash.empty_hash())?;
    finished_mac(hash, &binder_key, &hash.digest(truncated_client_hello))
}

pub fn finished_verify_data_equal(actual: &[u8], expected: &[u8]) -> bool {
    let mut diff = actual.len() ^ expected.len();
    for i in 0..expected.len() {
        let a = if i < actual.len() { actual[i] } else { 0 };
        diff |= (a ^ expected[i]) as usize;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::{
        finished_verify_data_equal, parse_tls13_new_session_ticket, tls13_resumption_binder,
        HashAlgorithm, KeySchedule,
    };

    #[test]
    fn finished_verify_data_rejects_content_and_length_mismatch() {
        let expected = [0x5au8; 32];
        let mut bad = expected;
        bad[31] ^= 1;
        let short = [0x5au8; 12];
        let mut long = Vec::from(expected);
        long.push(0x5a);

        assert!(finished_verify_data_equal(&expected, &expected));
        assert!(!finished_verify_data_equal(&bad, &expected));
        assert!(!finished_verify_data_equal(&short, &expected));
        assert!(!finished_verify_data_equal(&long, &expected));
    }

    #[test]
    fn psk_key_schedule_preserves_zero_psk_and_rejects_wrong_length() {
        let hash = HashAlgorithm::Sha256;
        let dhe = [0x42u8; 32];
        let transcript = hash.digest(b"client hello || server hello");
        let ordinary = KeySchedule::new(hash, &dhe, &transcript).unwrap();
        let zero_psk = KeySchedule::new_with_psk(hash, &[0u8; 32], &dhe, &transcript).unwrap();
        let resumed = KeySchedule::new_with_psk(hash, &[0x5au8; 32], &dhe, &transcript).unwrap();

        assert_eq!(ordinary.early_secret, zero_psk.early_secret);
        assert_eq!(ordinary.handshake_secret, zero_psk.handshake_secret);
        assert_eq!(ordinary.master_secret, zero_psk.master_secret);
        assert_ne!(ordinary.handshake_secret, resumed.handshake_secret);
        assert_ne!(ordinary.master_secret, resumed.master_secret);
        assert!(KeySchedule::new_with_psk(hash, &[0u8; 31], &dhe, &transcript).is_err());
    }

    #[test]
    fn resumption_master_secret_is_transcript_bound() {
        let hash = HashAlgorithm::Sha256;
        let schedule = KeySchedule::new(hash, &[0x42; 32], &hash.digest(b"hello")).unwrap();
        let first = schedule
            .resumption_master_secret(&hash.digest(b"hello finished"))
            .unwrap();
        let second = schedule
            .resumption_master_secret(&hash.digest(b"hello finished changed"))
            .unwrap();

        assert_eq!(first.len(), 32);
        assert_ne!(first, second);
    }

    #[test]
    fn tls13_new_session_ticket_is_bounded_and_derives_psk() {
        let body = [
            0, 0, 0, 60,
            1, 2, 3, 4,
            2, 0xaa, 0xbb,
            0, 3, 1, 2, 3,
            0, 0,
        ];
        let ticket = parse_tls13_new_session_ticket(&body).unwrap();
        assert_eq!(ticket.lifetime_secs, 60);
        assert_eq!(ticket.age_add, 0x0102_0304);
        assert_eq!(ticket.nonce, [0xaa, 0xbb]);
        assert_eq!(ticket.ticket, [1, 2, 3]);
        assert_eq!(
            ticket
                .derive_resumption_psk(HashAlgorithm::Sha256, &[7; 32])
                .unwrap()
                .len(),
            32
        );
        assert!(parse_tls13_new_session_ticket(&body[..body.len() - 1]).is_err());
        let mut with_extensions = body.to_vec();
        *with_extensions.last_mut().unwrap() = 1;
        with_extensions.push(0);
        assert!(parse_tls13_new_session_ticket(&with_extensions).is_err());
        assert_eq!(
            parse_tls13_new_session_ticket(
                &super::encode_tls13_new_session_ticket(&ticket).unwrap()
            )
            .unwrap(),
            ticket
        );
    }

    #[test]
    fn tls13_stored_ticket_is_host_bound() {
        let stored = super::Tls13StoredTicket {
            ticket: super::Tls13NewSessionTicket {
                lifetime_secs: 60,
                age_add: 7,
                nonce: vec![1, 2],
                ticket: vec![3, 4, 5],
            },
            issued_unix_millis: 123_000,
            psk: vec![9; 32].into(),
        };
        let encoded = stored.encode_for_host("fixture.cruft.test").unwrap();
        assert_eq!(
            super::Tls13StoredTicket::decode_for_host("fixture.cruft.test", &encoded).unwrap(),
            stored
        );
        assert!(super::Tls13StoredTicket::decode_for_host("other.cruft.test", &encoded).is_err());
        assert!(
            super::Tls13StoredTicket::decode_for_host("fixture.cruft.test", b"node-session")
                .is_err()
        );
        let mut legacy = encoded;
        legacy[..4].copy_from_slice(b"CRS2");
        legacy[38..46].copy_from_slice(&(123u64).to_be_bytes());
        assert_eq!(
            super::Tls13StoredTicket::decode_for_host("fixture.cruft.test", &legacy)
                .unwrap()
                .issued_unix_millis,
            123_000
        );
    }

    #[test]
    fn tls13_stored_ticket_obfuscates_age_with_u32_wraparound() {
        let stored = super::Tls13StoredTicket {
            ticket: super::Tls13NewSessionTicket {
                lifetime_secs: 60,
                age_add: u32::MAX - 1,
                nonce: vec![1],
                ticket: vec![2],
            },
            issued_unix_millis: 100_000,
            psk: vec![9; 32].into(),
        };
        assert_eq!(stored.obfuscated_ticket_age(100_000), u32::MAX - 1);
        assert_eq!(stored.obfuscated_ticket_age(102_000), 1_998);
        assert_eq!(stored.obfuscated_ticket_age(99_000), u32::MAX - 1);
    }

    #[test]
    fn tls13_stored_ticket_expires_at_its_advertised_lifetime() {
        let stored = super::Tls13StoredTicket {
            ticket: super::Tls13NewSessionTicket {
                lifetime_secs: 1,
                age_add: 7,
                nonce: vec![1],
                ticket: vec![2],
            },
            issued_unix_millis: 10_000,
            psk: vec![3; 32].into(),
        };
        assert!(stored.is_live_at(10_999));
        assert!(!stored.is_live_at(11_000));
        let zero_lifetime = super::Tls13StoredTicket {
            ticket: super::Tls13NewSessionTicket {
                lifetime_secs: 0,
                ..stored.ticket.clone()
            },
            ..stored
        };
        assert!(!zero_lifetime.is_live_at(10_000));
    }

    #[test]
    fn resumption_binder_requires_hash_length_psk_and_is_transcript_bound() {
        let psk = [7; 32];
        let first = tls13_resumption_binder(HashAlgorithm::Sha256, &psk, b"hello").unwrap();
        let second = tls13_resumption_binder(HashAlgorithm::Sha256, &psk, b"hello!").unwrap();
        assert_eq!(first.len(), 32);
        assert_ne!(first, second);
        assert!(tls13_resumption_binder(HashAlgorithm::Sha256, &[7; 31], b"hello").is_err());
    }
}
