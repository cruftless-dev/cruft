
use crate::client::{
    decode_extensions, is_admitted_server_cipher_suite, push_extension, CIPHER_AES_128_GCM_SHA256,
    CIPHER_AES_256_GCM_SHA384, EXT_ALPN, EXT_KEY_SHARE, EXT_PRE_SHARED_KEY, EXT_SERVER_NAME,
    EXT_SUPPORTED_GROUPS, EXT_SUPPORTED_VERSIONS, GROUP_SECP256R1, GROUP_SECP384R1, GROUP_X25519,
    GROUP_X25519MLKEM768, SIG_ECDSA_SECP256R1_SHA256, SIG_RSA_PSS_RSAE_SHA256,
};
use crate::driver::TlsSecret;

pub fn select_alpn(client: &[Vec<u8>], server: &[Vec<u8>]) -> Option<Vec<u8>> {
    server
        .iter()
        .find(|s| client.iter().any(|c| c == *s))
        .cloned()
}

fn alpn_extension(proto: &[u8]) -> (u16, Vec<u8>) {
    let mut data = Vec::with_capacity(3 + proto.len());
    let list_len = 1 + proto.len();
    data.push((list_len >> 8) as u8);
    data.push((list_len & 0xFF) as u8);
    data.push(proto.len() as u8);
    data.extend_from_slice(proto);
    (EXT_ALPN, data)
}

pub enum ServerEphemeral {
    P256(crate::driver::EphemeralEcdh),
    P384(crate::driver::EphemeralEcdh384),
    X25519 {
        scalar: crate::driver::X25519EphemeralScalar,
        public: Vec<u8>,
    },

    X25519MlKem768(Box<rusty_web_crypto::X25519MlKem768ServerKeyShare>),
}

impl ServerEphemeral {

    pub fn respond(group: u16, client_pub: &[u8]) -> Result<Self, TlsError> {
        match group {
            GROUP_X25519MLKEM768 => Ok(ServerEphemeral::X25519MlKem768(Box::new(
                rusty_web_crypto::X25519MlKem768ServerKeyShare::respond(client_pub)
                    .map_err(crate::driver::hybrid_key_share_error)?,
            ))),
            _ => Self::generate(group),
        }
    }

    pub fn generate(group: u16) -> Result<Self, TlsError> {
        match group {
            GROUP_SECP256R1 => Ok(ServerEphemeral::P256(
                crate::driver::EphemeralEcdh::generate()?,
            )),
            GROUP_SECP384R1 => Ok(ServerEphemeral::P384(
                crate::driver::EphemeralEcdh384::generate()?,
            )),
            GROUP_X25519 => {
                let mut scalar = [0u8; 32];
                rusty_web_crypto::get_random_values(&mut scalar)
                    .map_err(|e| TlsError::SignatureFail(format!("RNG: {}", e)))?;

                let public = rusty_web_crypto::x25519_base(&scalar);
                Ok(ServerEphemeral::X25519 {
                    scalar: crate::driver::X25519EphemeralScalar::new(scalar),
                    public,
                })
            }
            _ => Err(TlsError::SignatureFail(format!(
                "server: unsupported key-share group 0x{:04x}",
                group
            ))),
        }
    }

    pub fn public_point(&self) -> &[u8] {
        match self {
            ServerEphemeral::P256(e) => &e.public_point,
            ServerEphemeral::P384(e) => &e.public_point,
            ServerEphemeral::X25519 { public, .. } => public,
            ServerEphemeral::X25519MlKem768(share) => share.public_share(),
        }
    }

    pub fn shared_secret(&self, client_pub: &[u8]) -> Result<Vec<u8>, TlsError> {
        match self {
            ServerEphemeral::P256(e) => e.shared_secret(client_pub),
            ServerEphemeral::P384(e) => e.shared_secret(client_pub),
            ServerEphemeral::X25519 { scalar, .. } => {
                crate::driver::x25519_shared_secret(scalar.as_bytes(), client_pub)
            }

            ServerEphemeral::X25519MlKem768(share) => Ok(
                crate::driver::hybrid_shared_secret_bytes(share.shared_secret()),
            ),
        }
    }
}
use crate::handshake::{
    derive_traffic_keys, encode_handshake, finished_mac, finished_verify_data_equal,
    tls13_resumption_binder, HandshakeMessage, HandshakeType, HashAlgorithm, KeySchedule,
    TrafficKeys,
};
use crate::record::TlsError;

#[derive(Debug, Clone)]
pub struct ClientHello {
    pub legacy_version: u16,
    pub random: [u8; 32],
    pub legacy_session_id: Vec<u8>,
    pub cipher_suites: Vec<u16>,
    pub legacy_compression_methods: Vec<u8>,
    pub extensions: Vec<(u16, Vec<u8>)>,
}

impl ClientHello {

    pub fn offers_tls13(&self) -> bool {
        let Some(v) = self.find_extension(EXT_SUPPORTED_VERSIONS) else {
            return false;
        };
        let Some((&len, list)) = v.split_first() else {
            return false;
        };
        let list = &list[..(len as usize).min(list.len())];
        list.chunks_exact(2).any(|pair| pair == [0x03, 0x04])
    }

    pub fn find_extension(&self, ext_type: u16) -> Option<&[u8]> {
        self.extensions
            .iter()
            .find(|(t, _)| *t == ext_type)
            .map(|(_, v)| v.as_slice())
    }

    pub fn key_shares(&self) -> Vec<(u16, Vec<u8>)> {
        let mut out = Vec::new();
        let v = match self.find_extension(EXT_KEY_SHARE) {
            Some(v) if v.len() >= 2 => v,
            _ => return out,
        };
        let list_len = ((v[0] as usize) << 8) | (v[1] as usize);
        let end = (2 + list_len).min(v.len());
        let mut pos = 2;
        while pos + 4 <= end {
            let group = ((v[pos] as u16) << 8) | (v[pos + 1] as u16);
            let klen = ((v[pos + 2] as usize) << 8) | (v[pos + 3] as usize);
            pos += 4;
            if pos + klen > end {
                break;
            }
            out.push((group, v[pos..pos + klen].to_vec()));
            pos += klen;
        }
        out
    }

    pub fn supported_groups(&self) -> Vec<u16> {
        let Some(v) = self.find_extension(EXT_SUPPORTED_GROUPS) else {
            return Vec::new();
        };
        if v.len() < 2 {
            return Vec::new();
        }
        let len = u16::from_be_bytes([v[0], v[1]]) as usize;
        if len == 0 || len % 2 != 0 || v.len() != len + 2 {
            return Vec::new();
        }
        v[2..]
            .chunks_exact(2)
            .map(|g| u16::from_be_bytes([g[0], g[1]]))
            .collect()
    }

    pub fn alpn_protocols(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let v = match self.find_extension(EXT_ALPN) {
            Some(v) if v.len() >= 2 => v,
            _ => return out,
        };
        let list_len = ((v[0] as usize) << 8) | (v[1] as usize);
        let end = (2 + list_len).min(v.len());
        let mut pos = 2;
        while pos < end {
            let plen = v[pos] as usize;
            pos += 1;
            if pos + plen > end {
                break;
            }
            out.push(v[pos..pos + plen].to_vec());
            pos += plen;
        }
        out
    }

    pub fn server_name(&self) -> Option<String> {
        let v = self.find_extension(EXT_SERVER_NAME)?;
        if v.len() < 2 {
            return None;
        }
        let list_len = ((v[0] as usize) << 8) | (v[1] as usize);
        let end = (2 + list_len).min(v.len());
        let mut pos = 2;
        while pos + 3 <= end {
            let name_type = v[pos];
            let name_len = ((v[pos + 1] as usize) << 8) | (v[pos + 2] as usize);
            pos += 3;
            if pos + name_len > end {
                return None;
            }
            if name_type == 0 {
                return std::str::from_utf8(&v[pos..pos + name_len])
                    .ok()
                    .map(|s| s.trim_end_matches('.').to_ascii_lowercase());
            }
            pos += name_len;
        }
        None
    }
}

pub fn verify_single_psk_binder(
    client_hello_msg: &[u8],
    expected_identity: &[u8],
    psk: &[u8],
) -> Result<(), TlsError> {
    verify_single_psk_binder_with_prefix(&[], client_hello_msg, expected_identity, psk)
}

pub fn verify_single_psk_binder_with_prefix(
    transcript_prefix: &[u8],
    client_hello_msg: &[u8],
    expected_identity: &[u8],
    psk: &[u8],
) -> Result<(), TlsError> {
    match select_psk_by_binder(
        transcript_prefix,
        client_hello_msg,
        &[(expected_identity, psk)],
    )? {
        Some(_) => Ok(()),
        None => Err(TlsError::SignatureFail(
            "TLS 1.3 PSK identity mismatch".into(),
        )),
    }
}

fn select_psk_by_binder(
    transcript_prefix: &[u8],
    client_hello_msg: &[u8],
    candidates: &[(&[u8], &[u8])],
) -> Result<Option<(u16, usize)>, TlsError> {
    let (handshake, used) = crate::handshake::decode_handshake(client_hello_msg)?;
    if used != client_hello_msg.len() || handshake.msg_type != HandshakeType::ClientHello {
        return Err(TlsError::SignatureFail(
            "expected complete ClientHello".into(),
        ));
    }
    let hello = decode_client_hello(&handshake.body)?;
    if hello.extensions.last().map(|(kind, _)| *kind) != Some(EXT_PRE_SHARED_KEY) {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 pre_shared_key must be the final extension".into(),
        ));
    }
    let body = hello.find_extension(EXT_PRE_SHARED_KEY).ok_or_else(|| {
        TlsError::SignatureFail("TLS 1.3 ClientHello has no pre_shared_key".into())
    })?;
    if body.len() < 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let identities_len = u16::from_be_bytes([body[0], body[1]]) as usize;
    if identities_len < 7 || body.len() < 2 + identities_len + 2 {
        return Err(TlsError::UnexpectedEnd);
    }

    let mut identities = Vec::new();
    let mut at = 2;
    while at < 2 + identities_len {
        if at + 2 > 2 + identities_len {
            return Err(TlsError::UnexpectedEnd);
        }
        let identity_len = u16::from_be_bytes([body[at], body[at + 1]]) as usize;
        let identity_end = at + 2 + identity_len;
        if identity_len == 0 || identity_end + 4 > 2 + identities_len {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 PSK identity is malformed".into(),
            ));
        }
        identities.push(&body[at + 2..identity_end]);
        at = identity_end + 4;
    }

    let binders_at = 2 + identities_len;
    let binders_len = u16::from_be_bytes([body[binders_at], body[binders_at + 1]]) as usize;
    if binders_len < 33 || body.len() != binders_at + 2 + binders_len {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 PSK binders are malformed".into(),
        ));
    }
    let mut binders = Vec::with_capacity(identities.len());
    let mut at = binders_at + 2;
    while at < body.len() {
        let binder_len = body[at] as usize;
        if binder_len < 32 || at + 1 + binder_len > body.len() {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 PSK binder is malformed".into(),
            ));
        }
        binders.push(&body[at + 1..at + 1 + binder_len]);
        at += 1 + binder_len;
    }
    if binders.len() != identities.len() {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 PSK identities and binders differ in count".into(),
        ));
    }
    let binders_vector = &body[binders_at..];
    if !client_hello_msg.ends_with(binders_vector) {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 PSK binders are not final".into(),
        ));
    }
    let Some((offered, selected)) = identities.iter().enumerate().find_map(|(offered, id)| {
        candidates
            .iter()
            .position(|(identity, _)| id == identity)
            .map(|selected| (offered, selected))
    }) else {
        return Ok(None);
    };
    let psk = candidates[selected].1;
    let binder = binders[offered];
    let psk_hash = HashAlgorithm::for_secret_len(psk.len())
        .ok_or_else(|| TlsError::SignatureFail("TLS 1.3 PSK has no known hash".into()))?;
    if binder.len() != psk_hash.output_len() {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 PSK binder does not match the PSK hash".into(),
        ));
    }

    let truncated_len = client_hello_msg.len() - binders_vector.len();
    let mut binder_input = Vec::with_capacity(transcript_prefix.len() + truncated_len);
    binder_input.extend_from_slice(transcript_prefix);
    binder_input.extend_from_slice(&client_hello_msg[..truncated_len]);
    let expected = tls13_resumption_binder(psk_hash, psk, &binder_input)?;
    if !finished_verify_data_equal(binder, &expected) {
        return Err(TlsError::SignatureFail(
            "TLS 1.3 PSK binder mismatch".into(),
        ));
    }
    Ok(Some((offered as u16, selected)))
}

pub fn client_hello_alpn_protocols(client_hello_msg: &[u8]) -> Result<Vec<Vec<u8>>, TlsError> {
    let (hs, used) = crate::handshake::decode_handshake(client_hello_msg)?;
    if used != client_hello_msg.len() || hs.msg_type != HandshakeType::ClientHello {
        return Err(TlsError::SignatureFail(
            "expected complete ClientHello".into(),
        ));
    }
    Ok(decode_client_hello(&hs.body)?.alpn_protocols())
}

pub fn client_hello_server_name(client_hello_msg: &[u8]) -> Result<Option<String>, TlsError> {
    let (hs, used) = crate::handshake::decode_handshake(client_hello_msg)?;
    if used != client_hello_msg.len() || hs.msg_type != HandshakeType::ClientHello {
        return Err(TlsError::SignatureFail(
            "expected complete ClientHello".into(),
        ));
    }
    Ok(decode_client_hello(&hs.body)?.server_name())
}

pub fn decode_client_hello(body: &[u8]) -> Result<ClientHello, TlsError> {

    if body.len() < 2 + 32 + 1 {
        return Err(TlsError::UnexpectedEnd);
    }
    let legacy_version = ((body[0] as u16) << 8) | (body[1] as u16);
    let mut pos = 2;
    let mut random = [0u8; 32];
    random.copy_from_slice(&body[pos..pos + 32]);
    pos += 32;

    let sid_len = body[pos] as usize;
    pos += 1;
    if body.len() < pos + sid_len {
        return Err(TlsError::UnexpectedEnd);
    }
    let legacy_session_id = body[pos..pos + sid_len].to_vec();
    pos += sid_len;

    if body.len() < pos + 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let cs_bytes = ((body[pos] as usize) << 8) | (body[pos + 1] as usize);
    pos += 2;
    if body.len() < pos + cs_bytes || cs_bytes % 2 != 0 {
        return Err(TlsError::UnexpectedEnd);
    }
    let mut cipher_suites = Vec::with_capacity(cs_bytes / 2);
    let cs_end = pos + cs_bytes;
    while pos + 2 <= cs_end {
        cipher_suites.push(((body[pos] as u16) << 8) | (body[pos + 1] as u16));
        pos += 2;
    }

    if body.len() < pos + 1 {
        return Err(TlsError::UnexpectedEnd);
    }
    let comp_len = body[pos] as usize;
    pos += 1;
    if body.len() < pos + comp_len {
        return Err(TlsError::UnexpectedEnd);
    }
    let legacy_compression_methods = body[pos..pos + comp_len].to_vec();
    pos += comp_len;

    let extensions = if body.len() >= pos + 2 {
        let exts_len = ((body[pos] as usize) << 8) | (body[pos + 1] as usize);
        pos += 2;
        if body.len() < pos + exts_len {
            return Err(TlsError::UnexpectedEnd);
        }
        decode_extensions(&body[pos..pos + exts_len])?
    } else {
        Vec::new()
    };
    Ok(ClientHello {
        legacy_version,
        random,
        legacy_session_id,
        cipher_suites,
        legacy_compression_methods,
        extensions,
    })
}

pub struct ServerHelloParams<'a> {
    pub random: &'a [u8; 32],

    pub legacy_session_id_echo: &'a [u8],
    pub cipher_suite: u16,
    pub key_share_group: u16,
    pub key_share_pubkey: &'a [u8],

    pub selected_psk_identity: Option<u16>,
}

pub fn encode_server_hello(p: &ServerHelloParams) -> Result<Vec<u8>, TlsError> {
    if p.legacy_session_id_echo.len() > 32 {
        return Err(TlsError::SignatureFail("session id too long".into()));
    }
    let mut body = Vec::new();
    body.extend_from_slice(&[0x03, 0x03]);
    body.extend_from_slice(p.random);
    body.push(p.legacy_session_id_echo.len() as u8);
    body.extend_from_slice(p.legacy_session_id_echo);
    body.push((p.cipher_suite >> 8) as u8);
    body.push((p.cipher_suite & 0xFF) as u8);
    body.push(0x00);

    let mut exts = Vec::new();
    push_extension(&mut exts, EXT_SUPPORTED_VERSIONS, &[0x03, 0x04]);
    let mut ks = Vec::new();
    ks.push((p.key_share_group >> 8) as u8);
    ks.push((p.key_share_group & 0xFF) as u8);
    ks.push(((p.key_share_pubkey.len() >> 8) & 0xFF) as u8);
    ks.push((p.key_share_pubkey.len() & 0xFF) as u8);
    ks.extend_from_slice(p.key_share_pubkey);
    push_extension(&mut exts, EXT_KEY_SHARE, &ks);
    if let Some(identity) = p.selected_psk_identity {
        push_extension(&mut exts, EXT_PRE_SHARED_KEY, &identity.to_be_bytes());
    }

    body.push(((exts.len() >> 8) & 0xFF) as u8);
    body.push((exts.len() & 0xFF) as u8);
    body.extend_from_slice(&exts);

    let msg = HandshakeMessage {
        msg_type: HandshakeType::ServerHello,
        body,
    };
    Ok(encode_handshake(&msg))
}

pub fn encode_hello_retry_request(
    legacy_session_id_echo: &[u8],
    cipher_suite: u16,
    requested_group: u16,
    cookie: Option<&[u8]>,
) -> Result<Vec<u8>, TlsError> {
    const HRR_RANDOM: [u8; 32] = [
        0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65, 0xb8,
        0x91, 0xc2, 0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e, 0x07, 0x9e, 0x09, 0xe2, 0xc8, 0xa8,
        0x33, 0x9c,
    ];
    if legacy_session_id_echo.len() > 32 {
        return Err(TlsError::SignatureFail("session id too long".into()));
    }
    let mut body = vec![0x03, 0x03];
    body.extend_from_slice(&HRR_RANDOM);
    body.push(legacy_session_id_echo.len() as u8);
    body.extend_from_slice(legacy_session_id_echo);
    body.extend_from_slice(&cipher_suite.to_be_bytes());
    body.push(0);
    let mut exts = Vec::new();
    push_extension(&mut exts, EXT_SUPPORTED_VERSIONS, &[0x03, 0x04]);
    push_extension(&mut exts, EXT_KEY_SHARE, &requested_group.to_be_bytes());
    if let Some(cookie) = cookie {
        if cookie.is_empty() || cookie.len() > u16::MAX as usize {
            return Err(TlsError::SignatureFail(
                "invalid HelloRetryRequest cookie".into(),
            ));
        }
        let mut encoded = Vec::with_capacity(2 + cookie.len());
        encoded.extend_from_slice(&(cookie.len() as u16).to_be_bytes());
        encoded.extend_from_slice(cookie);
        push_extension(&mut exts, crate::client::EXT_COOKIE, &encoded);
    }
    body.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    body.extend_from_slice(&exts);
    Ok(encode_handshake(&HandshakeMessage {
        msg_type: HandshakeType::ServerHello,
        body,
    }))
}

pub fn select_cipher_suite(client_suites: &[u16], supported: &[u16]) -> Option<u16> {
    supported
        .iter()
        .copied()
        .find(|s| is_admitted_tls_cipher_suite(*s) && client_suites.contains(s))
}

pub fn is_admitted_tls_cipher_suite(suite: u16) -> bool {
    is_admitted_server_cipher_suite(suite)
}

pub fn select_key_share(
    client_shares: &[(u16, Vec<u8>)],
    supported_groups: &[u16],
) -> Option<(u16, Vec<u8>)> {
    for &g in supported_groups {
        if let Some((_, pk)) = client_shares.iter().find(|(cg, _)| *cg == g) {
            return Some((g, pk.clone()));
        }
    }
    None
}

pub fn suite_params(suite: u16) -> Result<(HashAlgorithm, usize), TlsError> {
    match suite {
        CIPHER_AES_128_GCM_SHA256 => Ok((HashAlgorithm::Sha256, 16)),
        CIPHER_AES_256_GCM_SHA384 => Ok((HashAlgorithm::Sha384, 32)),
        _ => Err(TlsError::SignatureFail(format!(
            "server: unsupported cipher suite 0x{:04x}",
            suite
        ))),
    }
}

pub struct ServerHandshakeKeys {
    pub hash: HashAlgorithm,
    pub key_schedule: KeySchedule,
    pub server_hs_secret: Vec<u8>,
    pub client_hs_secret: Vec<u8>,
    pub write: TrafficKeys,
    pub read: TrafficKeys,
}

pub fn derive_server_handshake_keys(
    dhe: &[u8],
    transcript_through_sh: &[u8],
    suite: u16,
) -> Result<ServerHandshakeKeys, TlsError> {
    derive_server_handshake_keys_with_psk(dhe, transcript_through_sh, suite, None)
}

pub fn derive_server_handshake_keys_with_psk(
    dhe: &[u8],
    transcript_through_sh: &[u8],
    suite: u16,
    psk: Option<&[u8]>,
) -> Result<ServerHandshakeKeys, TlsError> {
    let (hash, key_len) = suite_params(suite)?;
    let ks = match psk {
        Some(psk) => KeySchedule::new_with_psk(hash, psk, dhe, transcript_through_sh)?,
        None => KeySchedule::new(hash, dhe, transcript_through_sh)?,
    };
    let server_hs_secret = ks.server_handshake_traffic(transcript_through_sh)?;
    let client_hs_secret = ks.client_handshake_traffic(transcript_through_sh)?;
    let write = derive_traffic_keys(hash, &server_hs_secret, key_len, 12)?;
    let read = derive_traffic_keys(hash, &client_hs_secret, key_len, 12)?;
    Ok(ServerHandshakeKeys {
        hash,
        key_schedule: ks,
        server_hs_secret,
        client_hs_secret,
        write,
        read,
    })
}

pub fn encode_encrypted_extensions(exts: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut inner = Vec::new();
    for (t, v) in exts {
        push_extension(&mut inner, *t, v);
    }
    let mut body = Vec::with_capacity(2 + inner.len());
    body.push(((inner.len() >> 8) & 0xFF) as u8);
    body.push((inner.len() & 0xFF) as u8);
    body.extend_from_slice(&inner);
    encode_handshake(&HandshakeMessage {
        msg_type: HandshakeType::EncryptedExtensions,
        body,
    })
}

pub fn encode_certificate(cert_chain: &[&[u8]]) -> Vec<u8> {
    let mut entries = Vec::new();
    for cert in cert_chain {
        let n = cert.len();
        entries.push(((n >> 16) & 0xFF) as u8);
        entries.push(((n >> 8) & 0xFF) as u8);
        entries.push((n & 0xFF) as u8);
        entries.extend_from_slice(cert);
        entries.extend_from_slice(&[0x00, 0x00]);
    }
    let mut body = Vec::new();
    body.push(0x00);
    body.push(((entries.len() >> 16) & 0xFF) as u8);
    body.push(((entries.len() >> 8) & 0xFF) as u8);
    body.push((entries.len() & 0xFF) as u8);
    body.extend_from_slice(&entries);
    encode_handshake(&HandshakeMessage {
        msg_type: HandshakeType::Certificate,
        body,
    })
}

pub fn certificate_verify_tbs(transcript_hash_through_cert: &[u8]) -> Vec<u8> {
    let mut tbs = Vec::with_capacity(64 + 33 + 1 + transcript_hash_through_cert.len());
    tbs.extend_from_slice(&[0x20u8; 64]);
    tbs.extend_from_slice(b"TLS 1.3, server CertificateVerify");
    tbs.push(0x00);
    tbs.extend_from_slice(transcript_hash_through_cert);
    tbs
}

pub fn encode_certificate_verify(scheme: u16, signature: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(4 + signature.len());
    body.push((scheme >> 8) as u8);
    body.push((scheme & 0xFF) as u8);
    body.push(((signature.len() >> 8) & 0xFF) as u8);
    body.push((signature.len() & 0xFF) as u8);
    body.extend_from_slice(signature);
    encode_handshake(&HandshakeMessage {
        msg_type: HandshakeType::CertificateVerify,
        body,
    })
}

pub fn sign_certificate_verify_ecdsa_p256(d_bytes: &[u8], tbs: &[u8]) -> Result<Vec<u8>, TlsError> {
    let raw = rusty_web_crypto::ecdsa_p256_sha256_sign_deterministic(d_bytes, tbs)
        .map_err(TlsError::SignatureFail)?;
    if raw.len() != 64 {
        return Err(TlsError::SignatureFail("ECDSA signature size".into()));
    }
    Ok(rusty_asn1_der::enc_sequence(&[
        rusty_asn1_der::enc_integer_unsigned(&raw[..32]),
        rusty_asn1_der::enc_integer_unsigned(&raw[32..]),
    ]))
}

pub fn encode_finished(
    hash: HashAlgorithm,
    server_hs_secret: &[u8],
    transcript_hash_through_cert_verify: &[u8],
) -> Result<Vec<u8>, TlsError> {
    let verify_data = finished_mac(hash, server_hs_secret, transcript_hash_through_cert_verify)?;
    Ok(encode_handshake(&HandshakeMessage {
        msg_type: HandshakeType::Finished,
        body: verify_data,
    }))
}

pub fn parse_cert_chain_pem(pem: &str) -> Vec<Vec<u8>> {
    rusty_x509::pem_all_to_der(pem)
}

pub fn parse_ec_p256_private_key_pem(pem: &str) -> Result<Vec<u8>, TlsError> {

    let der = pem_block_to_der(pem)?;
    parse_ec_p256_private_key_der(&der)
}

fn pem_block_to_der(pem: &str) -> Result<Vec<u8>, TlsError> {

    let begin = pem
        .match_indices("-----BEGIN ")
        .find(|(i, _)| {
            pem[*i..]
                .lines()
                .next()
                .map(|l| l.contains("PRIVATE KEY"))
                .unwrap_or(false)
        })
        .map(|(i, _)| i)
        .or_else(|| pem.find("-----BEGIN "))
        .ok_or_else(|| TlsError::SignatureFail("PEM: missing BEGIN".into()))?;
    let body_start = pem[begin..]
        .find('\n')
        .map(|n| begin + n + 1)
        .ok_or_else(|| TlsError::SignatureFail("PEM: malformed header".into()))?;
    let end = pem[body_start..]
        .find("-----END ")
        .map(|e| body_start + e)
        .ok_or_else(|| TlsError::SignatureFail("PEM: missing END".into()))?;
    let b64: String = pem[body_start..end]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    pem_base64_decode(&b64)
}

fn pem_base64_decode(s: &str) -> Result<Vec<u8>, TlsError> {
    const BAD: u8 = 255;
    let mut table = [BAD; 256];
    for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter()
        .enumerate()
    {
        table[*c as usize] = i as u8;
    }
    let bytes: Vec<u8> = s.bytes().filter(|b| *b != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut acc = 0u32;
    let mut nbits = 0u32;
    for &b in &bytes {
        let v = table[b as usize];
        if v == BAD {
            return Err(TlsError::SignatureFail("PEM: invalid base64".into()));
        }
        acc = (acc << 6) | v as u32;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            out.push((acc >> nbits) as u8);
        }
    }
    Ok(out)
}

pub fn parse_ec_p256_private_key_der(der: &[u8]) -> Result<Vec<u8>, TlsError> {
    let seq = rusty_asn1_der::parse_single(der)
        .map_err(|e| TlsError::SignatureFail(format!("EC key DER: {}", e)))?;
    if seq.tag != rusty_asn1_der::TAG_SEQUENCE {
        return Err(TlsError::SignatureFail("EC key: outer not SEQUENCE".into()));
    }
    let mut rd = rusty_asn1_der::DerReader::new(seq.content);

    rd.read_tag(rusty_asn1_der::TAG_INTEGER)
        .map_err(|e| TlsError::SignatureFail(format!("EC key version: {}", e)))?;
    let second = rd
        .read_tlv()
        .map_err(|e| TlsError::SignatureFail(format!("EC key body: {}", e)))?;
    match second.tag {

        rusty_asn1_der::TAG_OCTET_STRING => normalize_p256_scalar(second.content),

        rusty_asn1_der::TAG_SEQUENCE => {
            let pk = rd
                .read_tag(rusty_asn1_der::TAG_OCTET_STRING)
                .map_err(|e| TlsError::SignatureFail(format!("PKCS#8 privateKey: {}", e)))?;
            parse_ec_p256_private_key_der(pk.content)
        }
        _ => Err(TlsError::SignatureFail(
            "EC key: unexpected structure after version".into(),
        )),
    }
}

fn normalize_p256_scalar(bytes: &[u8]) -> Result<Vec<u8>, TlsError> {
    if bytes.is_empty() || bytes.len() > 32 {
        return Err(TlsError::SignatureFail(format!(
            "EC key: P-256 scalar must be 1..=32 bytes (got {})",
            bytes.len()
        )));
    }
    let mut out = vec![0u8; 32];
    out[32 - bytes.len()..].copy_from_slice(bytes);
    Ok(out)
}

fn strip_int_sign(bytes: &[u8]) -> &[u8] {
    if bytes.len() > 1 && bytes[0] == 0x00 {
        &bytes[1..]
    } else {
        bytes
    }
}

#[derive(Clone)]
pub struct RsaCrtParameters {
    pub p: Vec<u8>,
    pub q: Vec<u8>,
    pub dp: Vec<u8>,
    pub dq: Vec<u8>,
    pub qinv: Vec<u8>,
}

#[derive(Clone)]
pub struct RsaPrivateKey {
    pub modulus: Vec<u8>,
    pub private_exponent: Vec<u8>,
    pub crt: Option<RsaCrtParameters>,
}

pub fn parse_rsa_private_key_pem(pem: &str) -> Result<(Vec<u8>, Vec<u8>), TlsError> {
    let key = parse_rsa_private_key_crt_pem(pem)?;
    Ok((key.modulus, key.private_exponent))
}

pub fn parse_rsa_private_key_der(der: &[u8]) -> Result<(Vec<u8>, Vec<u8>), TlsError> {
    let key = parse_rsa_private_key_crt_der(der)?;
    Ok((key.modulus, key.private_exponent))
}

pub fn parse_rsa_private_key_crt_pem(pem: &str) -> Result<RsaPrivateKey, TlsError> {
    let der = pem_block_to_der(pem)?;
    parse_rsa_private_key_crt_der(&der)
}

pub fn parse_rsa_private_key_crt_der(der: &[u8]) -> Result<RsaPrivateKey, TlsError> {
    let seq = rusty_asn1_der::parse_single(der)
        .map_err(|e| TlsError::SignatureFail(format!("RSA key DER: {}", e)))?;
    if seq.tag != rusty_asn1_der::TAG_SEQUENCE {
        return Err(TlsError::SignatureFail(
            "RSA key: outer not SEQUENCE".into(),
        ));
    }
    let mut rd = rusty_asn1_der::DerReader::new(seq.content);
    rd.read_tag(rusty_asn1_der::TAG_INTEGER)
        .map_err(|e| TlsError::SignatureFail(format!("RSA key version: {}", e)))?;
    let second = rd
        .read_tlv()
        .map_err(|e| TlsError::SignatureFail(format!("RSA key body: {}", e)))?;
    match second.tag {

        rusty_asn1_der::TAG_SEQUENCE => {
            let pk = rd
                .read_tag(rusty_asn1_der::TAG_OCTET_STRING)
                .map_err(|e| TlsError::SignatureFail(format!("PKCS#8 RSA privateKey: {}", e)))?;
            parse_rsa_private_key_crt_der(pk.content)
        }

        rusty_asn1_der::TAG_INTEGER => {
            let modulus = strip_int_sign(second.content).to_vec();
            rd.read_tag(rusty_asn1_der::TAG_INTEGER)
                .map_err(|e| TlsError::SignatureFail(format!("RSA publicExponent: {}", e)))?;
            let d = rd
                .read_tag(rusty_asn1_der::TAG_INTEGER)
                .map_err(|e| TlsError::SignatureFail(format!("RSA privateExponent: {}", e)))?;
            let private_exponent = strip_int_sign(d.content).to_vec();
            let read_crt_integer = |label: &str,
                                    rd: &mut rusty_asn1_der::DerReader<'_>|
             -> Result<Vec<u8>, TlsError> {
                let value = rd
                    .read_tag(rusty_asn1_der::TAG_INTEGER)
                    .map_err(|e| TlsError::SignatureFail(format!("RSA {label}: {e}")))?;
                Ok(strip_int_sign(value.content).to_vec())
            };
            let crt = match read_crt_integer("prime1", &mut rd) {
                Ok(p) => Some(RsaCrtParameters {
                    p,
                    q: read_crt_integer("prime2", &mut rd)?,
                    dp: read_crt_integer("exponent1", &mut rd)?,
                    dq: read_crt_integer("exponent2", &mut rd)?,
                    qinv: read_crt_integer("coefficient", &mut rd)?,
                }),

                Err(_) => None,
            };
            Ok(RsaPrivateKey {
                modulus,
                private_exponent,
                crt,
            })
        }
        _ => Err(TlsError::SignatureFail(
            "RSA key: unexpected structure after version".into(),
        )),
    }
}

pub fn sign_certificate_verify_rsa_pss(
    n: &[u8],
    d: &[u8],
    tbs: &[u8],
) -> Result<Vec<u8>, TlsError> {
    let mut salt = [0u8; 32];
    let _ = rusty_web_crypto::get_random_values(&mut salt);
    rusty_web_crypto::rsa_pss_sign(
        n,
        d,
        tbs,
        &salt,
        |m| rusty_web_crypto::digest_sha256(m).to_vec(),
        32,
    )
    .map_err(|e| TlsError::SignatureFail(format!("RSA-PSS CertificateVerify sign: {e}")))
}

pub fn sign_certificate_verify_rsa_pss_crt(
    key: &RsaPrivateKey,
    tbs: &[u8],
) -> Result<Vec<u8>, TlsError> {
    let Some(crt) = key.crt.as_ref() else {
        return sign_certificate_verify_rsa_pss(&key.modulus, &key.private_exponent, tbs);
    };
    let mut salt = [0u8; 32];
    let _ = rusty_web_crypto::get_random_values(&mut salt);
    rusty_web_crypto::rsa_pss_sign_crt(
        &key.modulus,
        &crt.p,
        &crt.q,
        &crt.dp,
        &crt.dq,
        &crt.qinv,
        tbs,
        &salt,
        |m| rusty_web_crypto::digest_sha256(m).to_vec(),
        32,
    )
    .map_err(|e| TlsError::SignatureFail(format!("RSA-PSS CRT CertificateVerify sign: {e}")))
}

#[derive(Clone)]
pub struct ServerConfig {

    pub cert_chain: Vec<Vec<u8>>,

    pub signing_key: Vec<u8>,

    pub rsa_key: Option<RsaPrivateKey>,

    pub suites: Vec<u16>,
    pub groups: Vec<u16>,

    pub alpn_protocols: Vec<Vec<u8>>,
}

pub struct ServerHandshakeResult {
    pub server_hello: Vec<u8>,
    pub encrypted_flight: Vec<Vec<u8>>,
    pub hs_keys: ServerHandshakeKeys,
    pub server_app: TrafficKeys,
    pub client_app: TrafficKeys,

    pub expected_client_finished: Vec<u8>,

    pub server_finished: Vec<u8>,

    pub selected_alpn: Option<Vec<u8>>,

    pub local_certificate_der: Option<Vec<u8>>,

    pub selected_group: u16,

    pub exporter_master_secret: TlsSecret,

    pub keylog: Vec<String>,

    pub transcript_through_server_finished: Vec<u8>,
}

pub fn server_handshake(
    config: &ServerConfig,
    client_hello_msg: &[u8],
    server_random: &[u8; 32],
) -> Result<ServerHandshakeResult, TlsError> {
    server_handshake_with_transcript_prefix(config, &[], client_hello_msg, server_random)
}

pub fn server_handshake_with_transcript_prefix(
    config: &ServerConfig,
    transcript_prefix: &[u8],
    client_hello_msg: &[u8],
    server_random: &[u8; 32],
) -> Result<ServerHandshakeResult, TlsError> {
    server_handshake_with_transcript_prefix_and_psk(
        config,
        transcript_prefix,
        client_hello_msg,
        server_random,
        None,
    )
}

pub fn server_handshake_with_transcript_prefix_and_psk(
    config: &ServerConfig,
    transcript_prefix: &[u8],
    client_hello_msg: &[u8],
    server_random: &[u8; 32],
    resumption: Option<(&[u8], &[u8])>,
) -> Result<ServerHandshakeResult, TlsError> {
    let owned = resumption.map(|(identity, psk)| vec![(identity.to_vec(), psk.to_vec().into())]);
    server_handshake_with_transcript_prefix_and_psks(
        config,
        transcript_prefix,
        client_hello_msg,
        server_random,
        owned.as_deref(),
    )
}

pub fn server_handshake_with_transcript_prefix_and_psks(
    config: &ServerConfig,
    transcript_prefix: &[u8],
    client_hello_msg: &[u8],
    server_random: &[u8; 32],
    resumptions: Option<&[(Vec<u8>, TlsSecret)]>,
) -> Result<ServerHandshakeResult, TlsError> {

    let (hs, used) = crate::handshake::decode_handshake(client_hello_msg)?;
    if used != client_hello_msg.len() || hs.msg_type != HandshakeType::ClientHello {
        return Err(TlsError::SignatureFail(
            "expected complete ClientHello".into(),
        ));
    }
    let ch = decode_client_hello(&hs.body)?;
    let suite = select_cipher_suite(&ch.cipher_suites, &config.suites)
        .ok_or_else(|| TlsError::SignatureFail("no mutually-supported cipher suite".into()))?;
    let (group, client_pub) = select_key_share(&ch.key_shares(), &config.groups)
        .ok_or_else(|| TlsError::SignatureFail("no mutually-supported key share".into()))?;
    let (hash, _key_len) = suite_params(suite)?;
    let selected_psk_identity = match resumptions {
        Some(candidates) => {

            let matching: Vec<&(Vec<u8>, TlsSecret)> = candidates
                .iter()
                .filter(|(_, psk)| psk.as_ref().len() == hash.output_len())
                .collect();
            let admitted: Vec<(&[u8], &[u8])> = matching
                .iter()
                .map(|(identity, psk)| (identity.as_slice(), psk.as_ref()))
                .collect();
            select_psk_by_binder(transcript_prefix, client_hello_msg, &admitted)?
                .map(|(offered, index)| (offered, matching[index].1.as_ref()))
        }
        None => None,
    };

    let server_eph = ServerEphemeral::respond(group, &client_pub)?;
    let mut dhe = server_eph.shared_secret(&client_pub)?;
    let server_hello = encode_server_hello(&ServerHelloParams {
        random: server_random,
        legacy_session_id_echo: &ch.legacy_session_id,
        cipher_suite: suite,
        key_share_group: group,
        key_share_pubkey: server_eph.public_point(),
        selected_psk_identity: selected_psk_identity.map(|(identity, _)| identity),
    })?;

    let mut transcript = transcript_prefix.to_vec();
    transcript.extend_from_slice(client_hello_msg);
    transcript.extend_from_slice(&server_hello);
    let hs_keys_result = derive_server_handshake_keys_with_psk(
        &dhe,
        &hash.digest(&transcript),
        suite,
        selected_psk_identity.map(|(_, psk)| psk),
    );
    crate::driver::volatile_wipe_secret_bytes(&mut dhe);
    let hs_keys = hs_keys_result?;

    let offered_alpn = ch.alpn_protocols();
    let selected_alpn = select_alpn(&offered_alpn, &config.alpn_protocols);
    if selected_alpn.is_none() && !offered_alpn.is_empty() && !config.alpn_protocols.is_empty() {
        return Err(TlsError::SignatureFail(
            crate::server_session::NO_APPLICATION_PROTOCOL.into(),
        ));
    }
    let ee_exts: Vec<(u16, Vec<u8>)> = match &selected_alpn {
        Some(p) => vec![alpn_extension(p)],
        None => Vec::new(),
    };
    let ee = encode_encrypted_extensions(&ee_exts);
    transcript.extend_from_slice(&ee);
    let mut authenticated_messages = Vec::new();
    if selected_psk_identity.is_none() {
        let cert_refs: Vec<&[u8]> = config.cert_chain.iter().map(|c| c.as_slice()).collect();
        let cert = encode_certificate(&cert_refs);
        transcript.extend_from_slice(&cert);

        let tbs = certificate_verify_tbs(&hash.digest(&transcript));
        let (cv_scheme, sig) = if let Some(key) = config.rsa_key.as_ref() {
            (
                SIG_RSA_PSS_RSAE_SHA256,
                sign_certificate_verify_rsa_pss_crt(key, &tbs)?,
            )
        } else {
            (
                SIG_ECDSA_SECP256R1_SHA256,
                sign_certificate_verify_ecdsa_p256(&config.signing_key, &tbs)?,
            )
        };
        let cv = encode_certificate_verify(cv_scheme, &sig);
        transcript.extend_from_slice(&cv);
        authenticated_messages.push(cert);
        authenticated_messages.push(cv);
    }

    let fin = encode_finished(hash, &hs_keys.server_hs_secret, &hash.digest(&transcript))?;
    let server_finished = fin[4..].to_vec();
    transcript.extend_from_slice(&fin);

    let transcript_sf = hash.digest(&transcript);
    let server_app_secret = hs_keys
        .key_schedule
        .server_application_traffic(&transcript_sf)?;
    let client_app_secret = hs_keys
        .key_schedule
        .client_application_traffic(&transcript_sf)?;
    let exporter_master_secret = hs_keys
        .key_schedule
        .exporter_master_secret(&transcript_sf)?;
    let (_h, key_len) = suite_params(suite)?;
    let server_app = derive_traffic_keys(hash, &server_app_secret, key_len, 12)?;
    let client_app = derive_traffic_keys(hash, &client_app_secret, key_len, 12)?;

    let expected_client_finished = finished_mac(hash, &hs_keys.client_hs_secret, &transcript_sf)?;

    let mut plaintext_flight = Vec::with_capacity(2 + authenticated_messages.len());
    plaintext_flight.push(ee);
    plaintext_flight.extend(authenticated_messages);
    plaintext_flight.push(fin);
    let mut encrypted_flight = Vec::with_capacity(plaintext_flight.len());
    for (seq, msg) in plaintext_flight.iter().enumerate() {
        encrypted_flight.push(crate::handshake::aead_encrypt_record(
            &hs_keys.write,
            seq as u64,
            22,
            msg,
        )?);
    }

    let keylog = vec![
        crate::driver::nss_keylog_line(
            "CLIENT_HANDSHAKE_TRAFFIC_SECRET",
            &ch.random,
            &hs_keys.client_hs_secret,
        ),
        crate::driver::nss_keylog_line(
            "SERVER_HANDSHAKE_TRAFFIC_SECRET",
            &ch.random,
            &hs_keys.server_hs_secret,
        ),
        crate::driver::nss_keylog_line("CLIENT_TRAFFIC_SECRET_0", &ch.random, &client_app_secret),
        crate::driver::nss_keylog_line("SERVER_TRAFFIC_SECRET_0", &ch.random, &server_app_secret),
        crate::driver::nss_keylog_line("EXPORTER_SECRET", &ch.random, &exporter_master_secret),
    ];
    Ok(ServerHandshakeResult {
        server_hello,
        encrypted_flight,
        hs_keys,
        server_app,
        client_app,
        expected_client_finished,
        server_finished,
        selected_alpn,
        local_certificate_der: if selected_psk_identity.is_none() {
            config.cert_chain.first().cloned()
        } else {
            None
        },
        selected_group: group,
        keylog,
        exporter_master_secret: exporter_master_secret.into(),
        transcript_through_server_finished: transcript,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{
        encode_client_hello, encode_client_hello_with_resumption,
        encode_hello_retry_client_hello_with_resumption, ClientHelloParams, Tls13PskOffer,
        CIPHER_AES_128_GCM_SHA256, GROUP_SECP256R1, SIG_ECDSA_SECP256R1_SHA256,
    };
    use crate::driver::EphemeralEcdh;
    use crate::handshake::decode_handshake;
    use crate::handshake::{hello_retry_transcript_prefix, HashAlgorithm};
    use rusty_asn1_der::{enc_integer_small, enc_integer_unsigned, enc_sequence};

    #[test]
    fn rsa_private_key_parser_retains_pkcs1_crt_factors() {

        let pkcs1 = enc_sequence(&[
            enc_integer_small(0),
            enc_integer_unsigned(&[0x0c, 0xa1]),
            enc_integer_unsigned(&[17]),
            enc_integer_unsigned(&[0x0a, 0xc1]),
            enc_integer_unsigned(&[61]),
            enc_integer_unsigned(&[53]),
            enc_integer_unsigned(&[53]),
            enc_integer_unsigned(&[49]),
            enc_integer_unsigned(&[38]),
        ]);
        let pkcs8 = enc_sequence(&[
            enc_integer_small(0),
            enc_sequence(&[]),
            rusty_asn1_der::enc_octet_string(&pkcs1),
        ]);

        let key = parse_rsa_private_key_crt_der(&pkcs8).unwrap();
        let crt = key.crt.as_ref().unwrap();
        assert_eq!(key.modulus, vec![0x0c, 0xa1]);
        assert_eq!(key.private_exponent, vec![0x0a, 0xc1]);
        assert_eq!(crt.p, vec![61]);
        assert_eq!(crt.q, vec![53]);
        assert_eq!(crt.dp, vec![53]);
        assert_eq!(crt.dq, vec![49]);
        assert_eq!(crt.qinv, vec![38]);
    }

    #[test]
    fn hello_retry_request_encodes_requested_group() {
        let hrr = encode_hello_retry_request(
            &[7; 32],
            CIPHER_AES_128_GCM_SHA256,
            GROUP_SECP256R1,
            Some(&[0xaa, 0xbb, 0xcc]),
        )
        .unwrap();
        let (hs, _) = decode_handshake(&hrr).unwrap();
        let decoded = crate::client::decode_server_hello(&hs.body).unwrap();
        assert!(decoded.is_hello_retry_request());
        assert_eq!(decoded.selected_version(), Some(0x0304));
        assert_eq!(decoded.hello_retry_requested_group(), Some(GROUP_SECP256R1));
        assert_eq!(decoded.hello_retry_cookie(), Some(&[0xaa, 0xbb, 0xcc][..]));
    }

    #[test]
    fn server_parses_client_hello_and_ecdh_secret_matches() {

        let client_ecdh = EphemeralEcdh::generate().unwrap();
        let client_random = [7u8; 32];
        let session_id = [9u8; 32];
        let ch_bytes = encode_client_hello(&ClientHelloParams {
            random: &client_random,
            legacy_session_id: &session_id,
            cipher_suites: &[CIPHER_AES_128_GCM_SHA256],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client_ecdh.public_point.clone())],
            supported_versions: &[0x0304, 0x0303],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();

        let (hs, _used) = decode_handshake(&ch_bytes).unwrap();
        assert_eq!(hs.msg_type, HandshakeType::ClientHello);
        let ch = decode_client_hello(&hs.body).unwrap();
        assert_eq!(ch.random, client_random);
        assert_eq!(ch.legacy_session_id, session_id.to_vec());
        assert_eq!(ch.cipher_suites, vec![CIPHER_AES_128_GCM_SHA256]);

        let suite = select_cipher_suite(&ch.cipher_suites, &[CIPHER_AES_128_GCM_SHA256]).unwrap();
        assert_eq!(suite, CIPHER_AES_128_GCM_SHA256);
        let (group, client_pub) = select_key_share(&ch.key_shares(), &[GROUP_SECP256R1]).unwrap();
        assert_eq!(group, GROUP_SECP256R1);
        assert_eq!(client_pub, client_ecdh.public_point);

        let server_ecdh = EphemeralEcdh::generate().unwrap();
        let server_random = [3u8; 32];
        let sh_bytes = encode_server_hello(&ServerHelloParams {
            random: &server_random,
            legacy_session_id_echo: &ch.legacy_session_id,
            cipher_suite: suite,
            key_share_group: group,
            key_share_pubkey: &server_ecdh.public_point,
            selected_psk_identity: Some(0),
        })
        .unwrap();

        let (shs, _u) = decode_handshake(&sh_bytes).unwrap();
        assert_eq!(shs.msg_type, HandshakeType::ServerHello);
        let sh = crate::client::decode_server_hello(&shs.body).unwrap();
        assert_eq!(sh.selected_psk_identity(), Some(0));
        assert_eq!(sh.cipher_suite, suite);
        assert_eq!(sh.selected_version(), Some(0x0304));
        let (sh_group, sh_pub) = sh.server_key_share().unwrap();
        assert_eq!(sh_group, GROUP_SECP256R1);
        assert_eq!(sh_pub, &server_ecdh.public_point[..]);
        assert_eq!(sh.legacy_session_id_echo, ch.legacy_session_id);

        let server_secret = server_ecdh.shared_secret(&client_pub).unwrap();
        let client_secret = client_ecdh.shared_secret(sh_pub).unwrap();
        assert_eq!(server_secret, client_secret);
        assert!(!server_secret.is_empty());
    }

    fn client_hello_offering_psks(offers: &[(&[u8], &[u8])], binder_count: usize) -> Vec<u8> {
        let params = ClientHelloParams {
            random: &[1; 32],
            legacy_session_id: &[],
            cipher_suites: &[CIPHER_AES_128_GCM_SHA256],
            server_name: Some("fixture.cruft.test"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(
                GROUP_SECP256R1,
                EphemeralEcdh::generate().unwrap().public_point.clone(),
            )],
            alpn: None,
            supported_versions: &[0x0304],
            session_ticket: None,
        };
        let single = encode_client_hello_with_resumption(
            &params,
            &Tls13PskOffer {
                identity: offers[0].0,
                obfuscated_ticket_age: 0,
                psk: offers[0].1,
            },
        )
        .unwrap();
        let old_ext = 4 + 2 + (2 + offers[0].0.len() + 4) + 2 + 33;
        let mut identities = Vec::new();
        for (identity, _) in offers {
            identities.extend_from_slice(&(identity.len() as u16).to_be_bytes());
            identities.extend_from_slice(identity);
            identities.extend_from_slice(&0u32.to_be_bytes());
        }
        let binders_len = 33 * binder_count;
        let mut data = (identities.len() as u16).to_be_bytes().to_vec();
        data.extend_from_slice(&identities);
        data.extend_from_slice(&(binders_len as u16).to_be_bytes());
        data.extend(
            std::iter::repeat([32u8].into_iter().chain([0u8; 32]))
                .take(binder_count)
                .flatten(),
        );
        let mut msg = single[..single.len() - old_ext].to_vec();
        msg.extend_from_slice(&[0x00, 0x29]);
        msg.extend_from_slice(&(data.len() as u16).to_be_bytes());
        msg.extend_from_slice(&data);

        let sid_at = 4 + 2 + 32;
        let suites_at = sid_at + 1 + msg[sid_at] as usize;
        let comp_at =
            suites_at + 2 + u16::from_be_bytes([msg[suites_at], msg[suites_at + 1]]) as usize;
        let ext_len_at = comp_at + 1 + msg[comp_at] as usize;
        let ext_len = (msg.len() - ext_len_at - 2) as u16;
        msg[ext_len_at..ext_len_at + 2].copy_from_slice(&ext_len.to_be_bytes());
        let hs_len = (msg.len() - 4) as u32;
        msg[1..4].copy_from_slice(&hs_len.to_be_bytes()[1..]);
        let truncated_end = msg.len() - 2 - binders_len;
        let truncated = msg[..truncated_end].to_vec();
        for (index, (_, psk)) in offers.iter().take(binder_count).enumerate() {
            let binder = tls13_resumption_binder(HashAlgorithm::Sha256, psk, &truncated).unwrap();
            let at = truncated_end + 2 + index * 33 + 1;
            msg[at..at + 32].copy_from_slice(&binder);
        }
        msg
    }

    #[test]
    fn server_selects_first_held_identity_among_several_offered() {
        let held: &[u8] = &[7; 32];
        let other: &[u8] = &[9; 32];
        let ch = client_hello_offering_psks(&[(b"rotated", &[8; 32]), (b"held", held)], 2);
        assert_eq!(
            select_psk_by_binder(&[], &ch, &[(b"other", other), (b"held", held)]).unwrap(),
            Some((1, 1))
        );
        let both = client_hello_offering_psks(&[(b"held", held), (b"other", other)], 2);
        assert_eq!(
            select_psk_by_binder(&[], &both, &[(b"other", other), (b"held", held)]).unwrap(),
            Some((0, 1))
        );
        let none = client_hello_offering_psks(&[(b"rotated", &[8; 32]), (b"gone", &[6; 32])], 2);
        assert_eq!(
            select_psk_by_binder(&[], &none, &[(b"held", held)]).unwrap(),
            None
        );
    }

    #[test]
    fn server_hello_names_the_offered_index_of_the_selected_psk() {
        let psk = [7; 32];
        let ch = client_hello_offering_psks(&[(b"rotated", &[8; 32]), (b"ticket", &psk)], 2);
        let server_key = EphemeralEcdh::generate().unwrap();
        let config = ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCA, 0xFE]],
            signing_key: server_key.private_scalar.clone(),
            suites: vec![CIPHER_AES_128_GCM_SHA256],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        };
        let res = server_handshake_with_transcript_prefix_and_psk(
            &config,
            &[],
            &ch,
            &[8u8; 32],
            Some((b"ticket", &psk)),
        )
        .unwrap();
        let (sh_hs, _) = decode_handshake(&res.server_hello).unwrap();
        let sh = crate::client::decode_server_hello(&sh_hs.body).unwrap();
        assert_eq!(sh.selected_psk_identity(), Some(1));
        assert!(res.local_certificate_der.is_none());
    }

    #[test]
    fn server_aborts_on_bad_binder_or_binder_count_among_several_identities() {
        let held: &[u8] = &[7; 32];
        let ch = client_hello_offering_psks(&[(b"rotated", &[8; 32]), (b"held", &[5; 32])], 2);
        assert!(select_psk_by_binder(&[], &ch, &[(b"held", held)]).is_err());
        let short = client_hello_offering_psks(&[(b"rotated", &[8; 32]), (b"held", held)], 1);
        assert!(select_psk_by_binder(&[], &short, &[(b"held", held)]).is_err());
    }

    #[test]
    fn server_verifies_single_bound_psk_binder() {
        let random = [1; 32];
        let params = ClientHelloParams {
            random: &random,
            legacy_session_id: &[],
            cipher_suites: &[CIPHER_AES_128_GCM_SHA256],
            server_name: Some("fixture.cruft.test"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, vec![2; 65])],
            alpn: None,
            supported_versions: &[0x0304],
            session_ticket: None,
        };
        let psk = [7; 32];
        let client_hello = encode_client_hello_with_resumption(
            &params,
            &Tls13PskOffer {
                identity: b"ticket",
                obfuscated_ticket_age: 0,
                psk: &psk,
            },
        )
        .unwrap();
        verify_single_psk_binder(&client_hello, b"ticket", &psk).unwrap();
        assert!(verify_single_psk_binder(&client_hello, b"other", &psk).is_err());
        assert!(verify_single_psk_binder(&client_hello, b"ticket", &[8; 32]).is_err());
    }

    #[test]
    fn server_verifies_hello_retry_psk_binder_with_its_prefix() {
        let random = [1; 32];
        let params = ClientHelloParams {
            random: &random,
            legacy_session_id: &[],
            cipher_suites: &[CIPHER_AES_128_GCM_SHA256],
            server_name: Some("fixture.cruft.test"),
            supported_groups: &[GROUP_SECP256R1, 0x001d],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(0x001d, vec![2; 32])],
            alpn: None,
            supported_versions: &[0x0304],
            session_ticket: None,
        };
        let psk = [7; 32];
        let mut prefix = hello_retry_transcript_prefix(HashAlgorithm::Sha256, b"client hello one");
        prefix.extend_from_slice(b"hello retry request");
        let client_hello2 = encode_hello_retry_client_hello_with_resumption(
            &params,
            GROUP_SECP256R1,
            &[4; 65],
            Some(&[0xaa, 0xbb]),
            &Tls13PskOffer {
                identity: b"ticket",
                obfuscated_ticket_age: 0,
                psk: &psk,
            },
            &prefix,
        )
        .unwrap();
        verify_single_psk_binder_with_prefix(&prefix, &client_hello2, b"ticket", &psk).unwrap();
        assert!(verify_single_psk_binder(&client_hello2, b"ticket", &psk).is_err());
        assert!(verify_single_psk_binder_with_prefix(
            b"different",
            &client_hello2,
            b"ticket",
            &psk
        )
        .is_err());
    }

    #[test]
    fn server_cipher_selection_does_not_admit_cbc_suites() {

        const TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA: u16 = 0xC013;

        assert!(!is_admitted_tls_cipher_suite(
            TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA
        ));
        assert_eq!(
            select_cipher_suite(
                &[TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA],
                &[TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA],
            ),
            None
        );
        assert_eq!(
            select_cipher_suite(
                &[
                    TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA,
                    CIPHER_AES_128_GCM_SHA256,
                ],
                &[
                    TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA,
                    CIPHER_AES_128_GCM_SHA256,
                ],
            ),
            Some(CIPHER_AES_128_GCM_SHA256)
        );
    }

    #[test]
    fn tls_admission_manifest_separates_known_constants_from_support() {
        use crate::client::{
            is_admitted_client_cipher_suite, is_known_but_not_admitted_cipher_suite,
            ADMITTED_CLIENT_CIPHER_SUITES, ADMITTED_CLIENT_GROUPS,
            ADMITTED_CLIENT_SIGNATURE_ALGORITHMS, ADMITTED_SERVER_CIPHER_SUITES,
            ADMITTED_SERVER_GROUPS, ADMITTED_SERVER_SIGNATURE_ALGORITHMS,
            CIPHER_AES_256_GCM_SHA384, CIPHER_CHACHA20_POLY1305_SHA256,
        };

        assert!(ADMITTED_CLIENT_CIPHER_SUITES.contains(&CIPHER_AES_128_GCM_SHA256));
        assert!(ADMITTED_SERVER_CIPHER_SUITES.contains(&CIPHER_AES_128_GCM_SHA256));
        assert!(ADMITTED_CLIENT_GROUPS.contains(&GROUP_SECP256R1));
        assert!(ADMITTED_SERVER_GROUPS.contains(&GROUP_SECP256R1));
        assert!(ADMITTED_SERVER_GROUPS.contains(&GROUP_X25519));
        assert!(ADMITTED_CLIENT_SIGNATURE_ALGORITHMS.contains(&SIG_ECDSA_SECP256R1_SHA256));
        assert!(ADMITTED_SERVER_SIGNATURE_ALGORITHMS.contains(&SIG_ECDSA_SECP256R1_SHA256));

        assert!(is_admitted_client_cipher_suite(CIPHER_AES_256_GCM_SHA384));
        assert!(is_admitted_tls_cipher_suite(CIPHER_AES_256_GCM_SHA384));
        assert!(!is_known_but_not_admitted_cipher_suite(
            CIPHER_AES_256_GCM_SHA384
        ));
        assert!(is_known_but_not_admitted_cipher_suite(
            CIPHER_CHACHA20_POLY1305_SHA256
        ));
        assert_eq!(
            select_cipher_suite(
                &[CIPHER_CHACHA20_POLY1305_SHA256],
                &[CIPHER_AES_256_GCM_SHA384, CIPHER_CHACHA20_POLY1305_SHA256],
            ),
            None
        );
        assert_eq!(
            select_cipher_suite(
                &[CIPHER_AES_256_GCM_SHA384, CIPHER_CHACHA20_POLY1305_SHA256],
                &[CIPHER_AES_256_GCM_SHA384, CIPHER_CHACHA20_POLY1305_SHA256],
            ),
            Some(CIPHER_AES_256_GCM_SHA384)
        );
        assert_eq!(suite_params(CIPHER_AES_256_GCM_SHA384).unwrap().1, 32);
    }

    #[test]
    fn server_x25519_rejects_wrong_length_and_all_zero_shared_secrets() {
        let ephemeral = ServerEphemeral::X25519 {
            scalar: crate::driver::X25519EphemeralScalar::new([0x5a; 32]),
            public: Vec::new(),
        };
        assert!(matches!(
            ephemeral.shared_secret(&[0; 31]),
            Err(TlsError::SignatureFail(message)) if message == "X25519 key_share not 32 bytes"
        ));
        assert!(matches!(
            ephemeral.shared_secret(&[0; 32]),
            Err(TlsError::SignatureFail(message)) if message == "X25519 key_share produced all-zero shared secret"
        ));
    }

    #[test]
    fn server_p256_rejects_off_curve_client_key_share_before_derivation() {
        let ephemeral = ServerEphemeral::P256(EphemeralEcdh::generate().unwrap());
        let mut off_curve = [0u8; 65];
        off_curve[0] = 0x04;
        assert!(matches!(
            ephemeral.shared_secret(&off_curve),
            Err(TlsError::SignatureFail(message)) if message == "ECDH: peer public key not on curve"
        ));
    }

    #[test]
    fn server_handshake_keys_match_and_record_round_trips() {

        let client_ecdh = EphemeralEcdh::generate().unwrap();
        let server_ecdh = EphemeralEcdh::generate().unwrap();
        let suite = CIPHER_AES_128_GCM_SHA256;

        let ch_bytes = encode_client_hello(&ClientHelloParams {
            random: &[1u8; 32],
            legacy_session_id: &[2u8; 32],
            cipher_suites: &[suite],
            server_name: None,
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client_ecdh.public_point.clone())],
            supported_versions: &[0x0304, 0x0303],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let ch = decode_client_hello(&decode_handshake(&ch_bytes).unwrap().0.body).unwrap();
        let (group, client_pub) = select_key_share(&ch.key_shares(), &[GROUP_SECP256R1]).unwrap();
        let sh_bytes = encode_server_hello(&ServerHelloParams {
            random: &[4u8; 32],
            legacy_session_id_echo: &ch.legacy_session_id,
            cipher_suite: suite,
            key_share_group: group,
            key_share_pubkey: &server_ecdh.public_point,
            selected_psk_identity: None,
        })
        .unwrap();

        let mut transcript_msgs = ch_bytes.clone();
        transcript_msgs.extend_from_slice(&sh_bytes);
        let transcript = HashAlgorithm::Sha256.digest(&transcript_msgs);

        let dhe_server = server_ecdh.shared_secret(&client_pub).unwrap();

        let sk = derive_server_handshake_keys(&dhe_server, &transcript, suite).unwrap();

        let client_view = derive_server_handshake_keys(&dhe_server, &transcript, suite).unwrap();
        assert_eq!(sk.write.key, client_view.write.key);
        assert_eq!(sk.write.iv, client_view.write.iv);
        assert_eq!(sk.server_hs_secret, client_view.server_hs_secret);
        assert_ne!(sk.server_hs_secret, sk.client_hs_secret);

        let plaintext = b"\x08\x00\x00\x02\x00\x00";
        let ct = crate::handshake::aead_encrypt_record(&sk.write, 0, 22, plaintext).unwrap();
        let (content_type, recovered) =
            crate::handshake::aead_decrypt_record(&client_view.write, 0, &ct).unwrap();
        assert_eq!(content_type, 22);
        assert_eq!(recovered, plaintext);
    }

    #[test]
    fn server_psk_schedule_preserves_zero_psk_and_changes_nonzero_keys() {
        let dhe = [3; 32];
        let transcript = [4; 32];
        let ordinary =
            derive_server_handshake_keys(&dhe, &transcript, CIPHER_AES_128_GCM_SHA256).unwrap();
        let zero = derive_server_handshake_keys_with_psk(
            &dhe,
            &transcript,
            CIPHER_AES_128_GCM_SHA256,
            Some(&[0; 32]),
        )
        .unwrap();
        let resumed = derive_server_handshake_keys_with_psk(
            &dhe,
            &transcript,
            CIPHER_AES_128_GCM_SHA256,
            Some(&[9; 32]),
        )
        .unwrap();
        assert_eq!(ordinary.server_hs_secret, zero.server_hs_secret);
        assert_ne!(ordinary.server_hs_secret, resumed.server_hs_secret);
        assert_ne!(ordinary.write.key, resumed.write.key);
    }

    #[test]
    fn server_flight_messages_frame_correctly() {
        use crate::handshake::{decode_handshake, finished_mac, HashAlgorithm};

        let ee = encode_encrypted_extensions(&[]);
        let (ee_hs, _) = decode_handshake(&ee).unwrap();
        assert_eq!(ee_hs.msg_type, HandshakeType::EncryptedExtensions);
        assert_eq!(ee_hs.body, vec![0x00, 0x00]);

        let cert = vec![0xDEu8, 0xAD, 0xBE, 0xEF];
        let c = encode_certificate(&[&cert]);
        let (c_hs, _) = decode_handshake(&c).unwrap();
        assert_eq!(c_hs.msg_type, HandshakeType::Certificate);

        assert_eq!(c_hs.body[0], 0x00);
        let list_len = ((c_hs.body[1] as usize) << 16)
            | ((c_hs.body[2] as usize) << 8)
            | (c_hs.body[3] as usize);
        assert_eq!(list_len, 3 + cert.len() + 2);
        let cl = ((c_hs.body[4] as usize) << 16)
            | ((c_hs.body[5] as usize) << 8)
            | (c_hs.body[6] as usize);
        assert_eq!(cl, cert.len());
        assert_eq!(&c_hs.body[7..7 + cert.len()], &cert[..]);

        let transcript = HashAlgorithm::Sha256.digest(b"some transcript");
        let tbs = certificate_verify_tbs(&transcript);
        assert_eq!(&tbs[..64], &[0x20u8; 64][..]);
        assert_eq!(&tbs[64..64 + 33], b"TLS 1.3, server CertificateVerify");
        assert_eq!(tbs[97], 0x00);
        assert_eq!(&tbs[98..], &transcript[..]);

        let sig = vec![1u8, 2, 3, 4, 5];
        let cv = encode_certificate_verify(SIG_ECDSA_SECP256R1_SHA256, &sig);
        let (cv_hs, _) = decode_handshake(&cv).unwrap();
        assert_eq!(cv_hs.msg_type, HandshakeType::CertificateVerify);
        let scheme = ((cv_hs.body[0] as u16) << 8) | (cv_hs.body[1] as u16);
        assert_eq!(scheme, SIG_ECDSA_SECP256R1_SHA256);
        let siglen = ((cv_hs.body[2] as usize) << 8) | (cv_hs.body[3] as usize);
        assert_eq!(siglen, sig.len());
        assert_eq!(&cv_hs.body[4..], &sig[..]);

        let server_hs_secret = vec![0x42u8; 32];
        let fin = encode_finished(HashAlgorithm::Sha256, &server_hs_secret, &transcript).unwrap();
        let (fin_hs, _) = decode_handshake(&fin).unwrap();
        assert_eq!(fin_hs.msg_type, HandshakeType::Finished);
        let expected = finished_mac(HashAlgorithm::Sha256, &server_hs_secret, &transcript).unwrap();
        assert_eq!(fin_hs.body, expected);
    }

    #[test]
    fn server_certificate_verify_signature_round_trips() {
        use crate::handshake::HashAlgorithm;

        let kp = EphemeralEcdh::generate().unwrap();
        let qx = &kp.public_point[1..33];
        let qy = &kp.public_point[33..65];

        let transcript = HashAlgorithm::Sha256.digest(b"server transcript through certificate");
        let tbs = certificate_verify_tbs(&transcript);

        let der_sig = sign_certificate_verify_ecdsa_p256(&kp.private_scalar, &tbs).unwrap();
        let cv = encode_certificate_verify(SIG_ECDSA_SECP256R1_SHA256, &der_sig);
        let (cv_hs, _) = decode_handshake(&cv).unwrap();
        let on_wire_sig = &cv_hs.body[4..];
        assert_eq!(on_wire_sig, &der_sig[..]);

        let seq = rusty_asn1_der::parse_single(&der_sig).unwrap();
        assert_eq!(seq.tag, rusty_asn1_der::TAG_SEQUENCE);
        let mut reader = rusty_asn1_der::DerReader::new(seq.content);
        let r = reader
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .unwrap()
            .as_unsigned_integer()
            .unwrap();
        let s = reader
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .unwrap()
            .as_unsigned_integer()
            .unwrap();
        let mut raw = vec![0u8; 64];
        raw[32 - r.len()..32].copy_from_slice(r);
        raw[64 - s.len()..64].copy_from_slice(s);
        rusty_web_crypto::ecdsa_p256_sha256_verify(qx, qy, &tbs, &raw)
            .expect("server CertificateVerify signature must verify against its public key");

        let other = certificate_verify_tbs(&HashAlgorithm::Sha256.digest(b"different"));
        assert!(rusty_web_crypto::ecdsa_p256_sha256_verify(qx, qy, &other, &raw).is_err());
    }

    #[test]
    fn full_in_memory_server_handshake_completes_and_app_data_flows() {
        use crate::handshake::{
            aead_decrypt_record, decode_handshake, derive_traffic_keys, finished_mac, HashAlgorithm,
        };

        let hash = HashAlgorithm::Sha256;
        let suite = CIPHER_AES_128_GCM_SHA256;

        let client_ecdh = EphemeralEcdh::generate().unwrap();
        let ch = encode_client_hello(&ClientHelloParams {
            random: &[5u8; 32],
            legacy_session_id: &[6u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client_ecdh.public_point.clone())],
            supported_versions: &[0x0304, 0x0303],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();

        let server_key = EphemeralEcdh::generate().unwrap();
        let config = ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCAu8, 0xFE, 0xBA, 0xBE]],
            signing_key: server_key.private_scalar.clone(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        };
        let res = server_handshake(&config, &ch, &[8u8; 32]).unwrap();

        let (sh_hs, _) = decode_handshake(&res.server_hello).unwrap();
        let sh = crate::client::decode_server_hello(&sh_hs.body).unwrap();
        let (_g, server_pub) = sh.server_key_share().unwrap();
        let dhe_client = client_ecdh.shared_secret(server_pub).unwrap();
        let mut transcript = ch.clone();
        transcript.extend_from_slice(&res.server_hello);
        let client_hs =
            derive_server_handshake_keys(&dhe_client, &hash.digest(&transcript), suite).unwrap();

        assert_eq!(client_hs.write.key, res.hs_keys.write.key);

        let mut flight_msgs = Vec::new();
        for (seq, rec) in res.encrypted_flight.iter().enumerate() {
            let (ct, pt) = aead_decrypt_record(&client_hs.write, seq as u64, rec).unwrap();
            assert_eq!(ct, 22);
            flight_msgs.push(pt);
        }
        let (ee, cert, cv, fin) = (
            &flight_msgs[0],
            &flight_msgs[1],
            &flight_msgs[2],
            &flight_msgs[3],
        );
        assert_eq!(
            decode_handshake(ee).unwrap().0.msg_type,
            HandshakeType::EncryptedExtensions
        );

        transcript.extend_from_slice(ee);
        transcript.extend_from_slice(cert);
        let tbs = certificate_verify_tbs(&hash.digest(&transcript));
        let (cv_hs, _) = decode_handshake(cv).unwrap();
        let der_sig = &cv_hs.body[4..];
        let seq = rusty_asn1_der::parse_single(der_sig).unwrap();
        let mut rd = rusty_asn1_der::DerReader::new(seq.content);
        let r = rd
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .unwrap()
            .as_unsigned_integer()
            .unwrap();
        let s = rd
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .unwrap()
            .as_unsigned_integer()
            .unwrap();
        let mut raw = vec![0u8; 64];
        raw[32 - r.len()..32].copy_from_slice(r);
        raw[64 - s.len()..64].copy_from_slice(s);
        rusty_web_crypto::ecdsa_p256_sha256_verify(
            &server_key.public_point[1..33],
            &server_key.public_point[33..65],
            &tbs,
            &raw,
        )
        .expect("client must accept the server CertificateVerify");

        transcript.extend_from_slice(cv);
        let expected_fin =
            finished_mac(hash, &client_hs.server_hs_secret, &hash.digest(&transcript)).unwrap();
        let (fin_hs, _) = decode_handshake(fin).unwrap();
        assert_eq!(fin_hs.body, expected_fin);

        transcript.extend_from_slice(fin);
        let transcript_sf = hash.digest(&transcript);
        let client_server_app = derive_traffic_keys(
            hash,
            &client_hs
                .key_schedule
                .server_application_traffic(&transcript_sf)
                .unwrap(),
            16,
            12,
        )
        .unwrap();
        assert_eq!(client_server_app.key, res.server_app.key);
        assert_eq!(client_server_app.iv, res.server_app.iv);

        let app = b"hello over TLS 1.3";
        let rec = crate::handshake::aead_encrypt_record(&res.server_app, 0, 23, app).unwrap();
        let (ct, recovered) = aead_decrypt_record(&client_server_app, 0, &rec).unwrap();
        assert_eq!(ct, 23);
        assert_eq!(recovered, app);
    }

    #[test]
    fn server_handshake_rejects_trailing_handshake_data() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let client_ecdh = EphemeralEcdh::generate().unwrap();
        let mut client_hello = encode_client_hello(&ClientHelloParams {
            random: &[5u8; 32],
            legacy_session_id: &[6u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client_ecdh.public_point.clone())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        client_hello.extend_from_slice(&encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::Finished,
            body: vec![],
        }));
        let server_key = EphemeralEcdh::generate().unwrap();
        let config = ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCAu8, 0xFE]],
            signing_key: server_key.private_scalar.clone(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        };
        let err = match server_handshake(&config, &client_hello, &[8u8; 32]) {
            Ok(_) => panic!("server unexpectedly accepted trailing handshake data"),
            Err(err) => err,
        };
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("complete ClientHello"))
        );
    }

    #[test]
    fn full_in_memory_psk_server_flight_matches_client_keys() {
        use crate::handshake::{
            aead_decrypt_record, decode_handshake, derive_traffic_keys, HashAlgorithm,
        };

        let hash = HashAlgorithm::Sha256;
        let suite = CIPHER_AES_128_GCM_SHA256;
        let psk = [7; 32];
        let client_ecdh = EphemeralEcdh::generate().unwrap();
        let params = ClientHelloParams {
            random: &[5u8; 32],
            legacy_session_id: &[6u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client_ecdh.public_point.clone())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let ch = encode_client_hello_with_resumption(
            &params,
            &Tls13PskOffer {
                identity: b"ticket",
                obfuscated_ticket_age: 0,
                psk: &psk,
            },
        )
        .unwrap();
        let server_key = EphemeralEcdh::generate().unwrap();
        let config = ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCA, 0xFE, 0xBA, 0xBE]],
            signing_key: server_key.private_scalar.clone(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        };
        let res = server_handshake_with_transcript_prefix_and_psk(
            &config,
            &[],
            &ch,
            &[8u8; 32],
            Some((b"ticket", &psk)),
        )
        .unwrap();
        let (sh_hs, _) = decode_handshake(&res.server_hello).unwrap();
        let sh = crate::client::decode_server_hello(&sh_hs.body).unwrap();
        assert_eq!(sh.selected_psk_identity(), Some(0));
        let (_, server_pub) = sh.server_key_share().unwrap();
        let dhe = client_ecdh.shared_secret(server_pub).unwrap();
        let mut transcript = ch.clone();
        transcript.extend_from_slice(&res.server_hello);
        let client_hs = derive_server_handshake_keys_with_psk(
            &dhe,
            &hash.digest(&transcript),
            suite,
            Some(&psk),
        )
        .unwrap();
        assert_eq!(client_hs.write.key, res.hs_keys.write.key);
        for (seq, record) in res.encrypted_flight.iter().enumerate() {
            let (_, plaintext) = aead_decrypt_record(&client_hs.write, seq as u64, record).unwrap();
            transcript.extend_from_slice(&plaintext);
        }
        let client_server_app = derive_traffic_keys(
            hash,
            &client_hs
                .key_schedule
                .server_application_traffic(&hash.digest(&transcript))
                .unwrap(),
            16,
            12,
        )
        .unwrap();
        assert_eq!(client_server_app.key, res.server_app.key);
    }

    #[test]
    fn server_negotiates_alpn() {
        assert_eq!(
            select_alpn(
                &[b"http/1.1".to_vec(), b"h2".to_vec()],
                &[b"h2".to_vec(), b"http/1.1".to_vec()]
            ),
            Some(b"h2".to_vec())
        );
        assert_eq!(select_alpn(&[b"spdy".to_vec()], &[b"h2".to_vec()]), None);

        let client_ecdh = EphemeralEcdh::generate().unwrap();
        let suite = CIPHER_AES_128_GCM_SHA256;
        let ch = encode_client_hello(&ClientHelloParams {
            random: &[1u8; 32],
            legacy_session_id: &[2u8; 32],
            cipher_suites: &[suite],
            server_name: None,
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client_ecdh.public_point.clone())],
            supported_versions: &[0x0304, 0x0303],
            alpn: Some(&[b"h2", b"http/1.1"]),
            session_ticket: None,
        })
        .unwrap();
        let server_key = EphemeralEcdh::generate().unwrap();
        let config = ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCAu8, 0xFE]],
            signing_key: server_key.private_scalar.clone(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![b"http/1.1".to_vec()],
        };
        let res = server_handshake(&config, &ch, &[3u8; 32]).unwrap();
        assert_eq!(res.selected_alpn, Some(b"http/1.1".to_vec()));

        let parsed = decode_client_hello(&decode_handshake(&ch).unwrap().0.body).unwrap();
        assert_eq!(
            parsed.alpn_protocols(),
            vec![b"h2".to_vec(), b"http/1.1".to_vec()]
        );
    }

    #[test]
    fn parse_ec_private_key_sec1_and_pkcs8() {

        let kp = EphemeralEcdh::generate().unwrap();
        let scalar = kp.private_scalar.clone();

        let sec1 = rusty_asn1_der::enc_sequence(&[
            rusty_asn1_der::enc_integer_small(1),
            rusty_asn1_der::enc_tlv(rusty_asn1_der::TAG_OCTET_STRING, &scalar),
        ]);
        assert_eq!(parse_ec_p256_private_key_der(&sec1).unwrap(), scalar);

        let pkcs8 = rusty_asn1_der::enc_sequence(&[
            rusty_asn1_der::enc_integer_small(0),
            rusty_asn1_der::enc_sequence(&[]),
            rusty_asn1_der::enc_tlv(rusty_asn1_der::TAG_OCTET_STRING, &sec1),
        ]);
        assert_eq!(parse_ec_p256_private_key_der(&pkcs8).unwrap(), scalar);

        let parsed = parse_ec_p256_private_key_der(&sec1).unwrap();
        let (qx, qy) =
            rusty_web_crypto::ec_public_from_private(&rusty_web_crypto::curve_p256(), &parsed)
                .expect("derive public from parsed scalar");
        let tbs = certificate_verify_tbs(&HashAlgorithm::Sha256.digest(b"k"));
        let sig = sign_certificate_verify_ecdsa_p256(&parsed, &tbs).unwrap();
        let seq = rusty_asn1_der::parse_single(&sig).unwrap();
        let mut rd = rusty_asn1_der::DerReader::new(seq.content);
        let r = rd
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .unwrap()
            .as_unsigned_integer()
            .unwrap();
        let s = rd
            .read_tag(rusty_asn1_der::TAG_INTEGER)
            .unwrap()
            .as_unsigned_integer()
            .unwrap();
        let mut raw = vec![0u8; 64];
        raw[32 - r.len()..32].copy_from_slice(r);
        raw[64 - s.len()..64].copy_from_slice(s);
        rusty_web_crypto::ecdsa_p256_sha256_verify(&qx, &qy, &tbs, &raw)
            .expect("CertificateVerify from the parsed key must verify");
    }
}
