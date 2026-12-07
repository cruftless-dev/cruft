
use crate::handshake::{
    encode_handshake, tls13_resumption_binder, HandshakeMessage, HandshakeType, HashAlgorithm,
};
use crate::record::TlsError;

pub const CIPHER_AES_128_GCM_SHA256: u16 = 0x1301;

pub const CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256: u16 = 0xC02B;

pub const EXT_EC_POINT_FORMATS: u16 = 0x000B;
pub const CIPHER_AES_256_GCM_SHA384: u16 = 0x1302;
pub const CIPHER_CHACHA20_POLY1305_SHA256: u16 = 0x1303;

pub const GROUP_SECP256R1: u16 = 0x0017;
pub const GROUP_SECP384R1: u16 = 0x0018;
pub const GROUP_X25519: u16 = 0x001D;

pub const GROUP_X25519MLKEM768: u16 = 0x11EC;

pub const SIG_RSA_PKCS1_SHA256: u16 = 0x0401;
pub const SIG_RSA_PKCS1_SHA384: u16 = 0x0501;
pub const SIG_RSA_PKCS1_SHA512: u16 = 0x0601;
pub const SIG_ECDSA_SECP256R1_SHA256: u16 = 0x0403;
pub const SIG_ECDSA_SECP384R1_SHA384: u16 = 0x0503;
pub const SIG_RSA_PSS_RSAE_SHA256: u16 = 0x0804;
pub const SIG_RSA_PSS_RSAE_SHA384: u16 = 0x0805;

pub const ADMITTED_CLIENT_CIPHER_SUITES: &[u16] = &[
    CIPHER_AES_256_GCM_SHA384,
    CIPHER_AES_128_GCM_SHA256,

    0xC02F,
    CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256,
    0xC030,
    0xC02C,
];
pub const ADMITTED_SERVER_CIPHER_SUITES: &[u16] =
    &[CIPHER_AES_256_GCM_SHA384, CIPHER_AES_128_GCM_SHA256];
pub const ADMITTED_CLIENT_GROUPS: &[u16] = &[GROUP_SECP256R1, GROUP_SECP384R1];
pub const ADMITTED_SERVER_GROUPS: &[u16] = &[GROUP_SECP256R1, GROUP_SECP384R1, GROUP_X25519];
pub const ADMITTED_CLIENT_SIGNATURE_ALGORITHMS: &[u16] = &[
    SIG_ECDSA_SECP256R1_SHA256,
    SIG_RSA_PKCS1_SHA256,
    SIG_RSA_PSS_RSAE_SHA256,
];
pub const ADMITTED_SERVER_SIGNATURE_ALGORITHMS: &[u16] =
    &[SIG_ECDSA_SECP256R1_SHA256, SIG_RSA_PSS_RSAE_SHA256];

pub fn is_admitted_client_cipher_suite(suite: u16) -> bool {
    ADMITTED_CLIENT_CIPHER_SUITES.contains(&suite)
}

pub fn is_admitted_server_cipher_suite(suite: u16) -> bool {
    ADMITTED_SERVER_CIPHER_SUITES.contains(&suite)
}

pub fn is_known_but_not_admitted_cipher_suite(suite: u16) -> bool {
    matches!(
        suite,
        CIPHER_AES_256_GCM_SHA384 | CIPHER_CHACHA20_POLY1305_SHA256
    ) && !is_admitted_client_cipher_suite(suite)
        && !is_admitted_server_cipher_suite(suite)
}

pub const EXT_SERVER_NAME: u16 = 0x0000;
pub const EXT_SUPPORTED_GROUPS: u16 = 0x000A;
pub const EXT_SIGNATURE_ALGORITHMS: u16 = 0x000D;
pub const EXT_ALPN: u16 = 0x0010;
pub const EXT_SUPPORTED_VERSIONS: u16 = 0x002B;
pub const EXT_KEY_SHARE: u16 = 0x0033;

pub const EXT_COOKIE: u16 = 0x002C;

pub const EXT_SESSION_TICKET: u16 = 0x0023;
pub const EXT_PRE_SHARED_KEY: u16 = 0x0029;
pub const EXT_PSK_KEY_EXCHANGE_MODES: u16 = 0x002D;

pub struct ClientHelloParams<'a> {
    pub random: &'a [u8; 32],
    pub legacy_session_id: &'a [u8],
    pub cipher_suites: &'a [u16],
    pub server_name: Option<&'a str>,
    pub supported_groups: &'a [u16],
    pub signature_algorithms: &'a [u16],
    pub key_shares: &'a [(u16, Vec<u8>)],
    pub alpn: Option<&'a [&'a [u8]]>,
    pub supported_versions: &'a [u16],

    pub session_ticket: Option<&'a [u8]>,
}

pub struct Tls13PskOffer<'a> {
    pub identity: &'a [u8],
    pub obfuscated_ticket_age: u32,
    pub psk: &'a [u8],
}

pub fn encode_client_hello(p: &ClientHelloParams) -> Result<Vec<u8>, TlsError> {
    encode_client_hello_with_key_shares(p, p.key_shares, None, None)
}

pub fn encode_client_hello_with_resumption(
    p: &ClientHelloParams,
    offer: &Tls13PskOffer,
) -> Result<Vec<u8>, TlsError> {
    if offer.identity.is_empty() || offer.identity.len() > u16::MAX as usize {
        return Err(TlsError::SignatureFail(
            "invalid TLS 1.3 PSK identity".into(),
        ));
    }

    let psk_hash = HashAlgorithm::for_secret_len(offer.psk.len())
        .ok_or_else(|| TlsError::SignatureFail("invalid TLS 1.3 PSK length".into()))?;
    let binder_len = psk_hash.output_len();
    let mut encoded = encode_client_hello_with_key_shares(
        p,
        p.key_shares,
        None,
        Some((
            offer.identity,
            offer.obfuscated_ticket_age,
            vec![0; binder_len],
        )),
    )?;
    let binder_start = encoded.len() - binder_len;

    let truncated_end = binder_start - 3;
    let binder = tls13_resumption_binder(psk_hash, offer.psk, &encoded[..truncated_end])?;
    encoded[binder_start..].copy_from_slice(&binder);
    Ok(encoded)
}

pub fn encode_hello_retry_client_hello(
    p: &ClientHelloParams,
    requested_group: u16,
    key_share: &[u8],
    cookie: Option<&[u8]>,
) -> Result<Vec<u8>, TlsError> {
    if !p.supported_groups.contains(&requested_group) {
        return Err(TlsError::SignatureFail(format!(
            "HelloRetryRequest requested unoffered group 0x{requested_group:04x}"
        )));
    }
    if cookie.is_some_and(|cookie| cookie.is_empty()) {
        return Err(TlsError::SignatureFail(
            "HelloRetryRequest cookie must not be empty".into(),
        ));
    }
    let retry_key_share = [(requested_group, key_share.to_vec())];
    encode_client_hello_with_key_shares(p, &retry_key_share, cookie, None)
}

pub fn encode_hello_retry_cookie_client_hello(
    p: &ClientHelloParams,
    key_shares: &[(u16, Vec<u8>)],
    cookie: &[u8],
) -> Result<Vec<u8>, TlsError> {
    if cookie.is_empty() {
        return Err(TlsError::SignatureFail(
            "HelloRetryRequest cookie must not be empty".into(),
        ));
    }
    encode_client_hello_with_key_shares(p, key_shares, Some(cookie), None)
}

pub fn encode_hello_retry_client_hello_with_resumption(
    p: &ClientHelloParams,
    requested_group: u16,
    key_share: &[u8],
    cookie: Option<&[u8]>,
    offer: &Tls13PskOffer,
    transcript_prefix: &[u8],
) -> Result<Vec<u8>, TlsError> {
    if !p.supported_groups.contains(&requested_group) {
        return Err(TlsError::SignatureFail(format!(
            "HelloRetryRequest requested unoffered group 0x{requested_group:04x}"
        )));
    }
    if cookie.is_some_and(|cookie| cookie.is_empty()) {
        return Err(TlsError::SignatureFail(
            "HelloRetryRequest cookie must not be empty".into(),
        ));
    }
    if offer.identity.is_empty() || offer.identity.len() > u16::MAX as usize {
        return Err(TlsError::SignatureFail(
            "invalid TLS 1.3 PSK identity".into(),
        ));
    }
    let retry_key_share = [(requested_group, key_share.to_vec())];

    let psk_hash = HashAlgorithm::for_secret_len(offer.psk.len())
        .ok_or_else(|| TlsError::SignatureFail("invalid TLS 1.3 PSK length".into()))?;
    let binder_len = psk_hash.output_len();
    let mut encoded = encode_client_hello_with_key_shares(
        p,
        &retry_key_share,
        cookie,
        Some((
            offer.identity,
            offer.obfuscated_ticket_age,
            vec![0; binder_len],
        )),
    )?;
    let binder_start = encoded.len() - binder_len;
    let truncated_end = binder_start - 3;
    let mut binder_input = Vec::with_capacity(transcript_prefix.len() + truncated_end);
    binder_input.extend_from_slice(transcript_prefix);
    binder_input.extend_from_slice(&encoded[..truncated_end]);
    let binder = tls13_resumption_binder(psk_hash, offer.psk, &binder_input)?;
    encoded[binder_start..].copy_from_slice(&binder);
    Ok(encoded)
}

pub fn encode_hello_retry_cookie_client_hello_with_resumption(
    p: &ClientHelloParams,
    key_shares: &[(u16, Vec<u8>)],
    cookie: &[u8],
    offer: &Tls13PskOffer,
    transcript_prefix: &[u8],
) -> Result<Vec<u8>, TlsError> {
    if cookie.is_empty() {
        return Err(TlsError::SignatureFail(
            "HelloRetryRequest cookie must not be empty".into(),
        ));
    }
    if offer.identity.is_empty() || offer.identity.len() > u16::MAX as usize {
        return Err(TlsError::SignatureFail(
            "invalid TLS 1.3 PSK identity".into(),
        ));
    }

    let psk_hash = HashAlgorithm::for_secret_len(offer.psk.len())
        .ok_or_else(|| TlsError::SignatureFail("invalid TLS 1.3 PSK length".into()))?;
    let binder_len = psk_hash.output_len();
    let mut encoded = encode_client_hello_with_key_shares(
        p,
        key_shares,
        Some(cookie),
        Some((
            offer.identity,
            offer.obfuscated_ticket_age,
            vec![0; binder_len],
        )),
    )?;
    let binder_start = encoded.len() - binder_len;
    let truncated_end = binder_start - 3;
    let mut binder_input = Vec::with_capacity(transcript_prefix.len() + truncated_end);
    binder_input.extend_from_slice(transcript_prefix);
    binder_input.extend_from_slice(&encoded[..truncated_end]);
    let binder = tls13_resumption_binder(psk_hash, offer.psk, &binder_input)?;
    encoded[binder_start..].copy_from_slice(&binder);
    Ok(encoded)
}

fn encode_client_hello_with_key_shares(
    p: &ClientHelloParams,
    key_shares: &[(u16, Vec<u8>)],
    hello_retry_cookie: Option<&[u8]>,
    psk_offer: Option<(&[u8], u32, Vec<u8>)>,
) -> Result<Vec<u8>, TlsError> {
    let mut body = Vec::new();

    body.extend_from_slice(&[0x03, 0x03]);

    body.extend_from_slice(p.random);

    if p.legacy_session_id.len() > 32 {
        return Err(TlsError::SignatureFail("session id too long".into()));
    }
    body.push(p.legacy_session_id.len() as u8);
    body.extend_from_slice(p.legacy_session_id);

    let cs_len = 2 * p.cipher_suites.len();
    body.push((cs_len >> 8) as u8);
    body.push((cs_len & 0xFF) as u8);
    for &cs in p.cipher_suites {
        body.push((cs >> 8) as u8);
        body.push((cs & 0xFF) as u8);
    }

    body.push(0x01);
    body.push(0x00);

    let exts = encode_client_extensions(p, key_shares, hello_retry_cookie, psk_offer)?;
    body.push(((exts.len() >> 8) & 0xFF) as u8);
    body.push((exts.len() & 0xFF) as u8);
    body.extend_from_slice(&exts);

    let msg = HandshakeMessage {
        msg_type: HandshakeType::ClientHello,
        body,
    };
    Ok(encode_handshake(&msg))
}

fn encode_client_extensions(
    p: &ClientHelloParams,
    key_shares: &[(u16, Vec<u8>)],
    hello_retry_cookie: Option<&[u8]>,
    psk_offer: Option<(&[u8], u32, Vec<u8>)>,
) -> Result<Vec<u8>, TlsError> {
    let mut exts = Vec::new();

    if let Some(host) = p.server_name.filter(|host| !host.is_empty()) {
        let host_bytes = host.as_bytes();
        let mut sn_ext = Vec::new();

        let entry_len = 1 + 2 + host_bytes.len();
        sn_ext.push((entry_len >> 8) as u8);
        sn_ext.push((entry_len & 0xFF) as u8);
        sn_ext.push(0x00);
        sn_ext.push(((host_bytes.len() >> 8) & 0xFF) as u8);
        sn_ext.push((host_bytes.len() & 0xFF) as u8);
        sn_ext.extend_from_slice(host_bytes);
        push_extension(&mut exts, EXT_SERVER_NAME, &sn_ext);
    }

    let mut sv = Vec::new();
    sv.push((2 * p.supported_versions.len()) as u8);
    for &version in p.supported_versions {
        sv.push((version >> 8) as u8);
        sv.push((version & 0xff) as u8);
    }
    push_extension(&mut exts, EXT_SUPPORTED_VERSIONS, &sv);

    push_extension(&mut exts, EXT_EC_POINT_FORMATS, &[1, 0]);

    if let Some(ticket) = p.session_ticket {
        push_extension(&mut exts, EXT_SESSION_TICKET, ticket);
    }

    let sg_len = 2 * p.supported_groups.len();
    let mut sg = Vec::new();
    sg.push((sg_len >> 8) as u8);
    sg.push((sg_len & 0xFF) as u8);
    for &g in p.supported_groups {
        sg.push((g >> 8) as u8);
        sg.push((g & 0xFF) as u8);
    }
    push_extension(&mut exts, EXT_SUPPORTED_GROUPS, &sg);

    let sa_len = 2 * p.signature_algorithms.len();
    let mut sa = Vec::new();
    sa.push((sa_len >> 8) as u8);
    sa.push((sa_len & 0xFF) as u8);
    for &a in p.signature_algorithms {
        sa.push((a >> 8) as u8);
        sa.push((a & 0xFF) as u8);
    }
    push_extension(&mut exts, EXT_SIGNATURE_ALGORITHMS, &sa);

    let mut ks = Vec::new();
    let mut entries = Vec::new();
    for (group, pubkey) in key_shares {
        entries.push((*group >> 8) as u8);
        entries.push((*group & 0xFF) as u8);
        entries.push(((pubkey.len() >> 8) & 0xFF) as u8);
        entries.push((pubkey.len() & 0xFF) as u8);
        entries.extend_from_slice(pubkey);
    }
    ks.push((entries.len() >> 8) as u8);
    ks.push((entries.len() & 0xFF) as u8);
    ks.extend_from_slice(&entries);
    push_extension(&mut exts, EXT_KEY_SHARE, &ks);

    if let Some(cookie) = hello_retry_cookie {
        let mut cookie_extension = Vec::with_capacity(2 + cookie.len());
        cookie_extension.push((cookie.len() >> 8) as u8);
        cookie_extension.push(cookie.len() as u8);
        cookie_extension.extend_from_slice(cookie);
        push_extension(&mut exts, EXT_COOKIE, &cookie_extension);
    }

    if let Some(protos) = p.alpn {
        let mut alpn = Vec::new();
        let mut entries = Vec::new();
        for proto in protos {
            entries.push(proto.len() as u8);
            entries.extend_from_slice(proto);
        }
        alpn.push((entries.len() >> 8) as u8);
        alpn.push((entries.len() & 0xFF) as u8);
        alpn.extend_from_slice(&entries);
        push_extension(&mut exts, EXT_ALPN, &alpn);
    }

    push_extension(&mut exts, EXT_PSK_KEY_EXCHANGE_MODES, &[1, 1]);
    if let Some((identity, ticket_age, binder)) = psk_offer {
        if HashAlgorithm::for_secret_len(binder.len()).is_none() {
            return Err(TlsError::SignatureFail(
                "invalid TLS 1.3 PSK binder length".into(),
            ));
        }
        let mut psk = Vec::with_capacity(2 + identity.len() + 4 + 2 + 1 + binder.len());
        let identities_len = 2 + identity.len() + 4;
        psk.extend_from_slice(&(identities_len as u16).to_be_bytes());
        psk.extend_from_slice(&(identity.len() as u16).to_be_bytes());
        psk.extend_from_slice(identity);
        psk.extend_from_slice(&ticket_age.to_be_bytes());
        psk.extend_from_slice(&((1 + binder.len()) as u16).to_be_bytes());
        psk.push(binder.len() as u8);
        psk.extend_from_slice(&binder);

        push_extension(&mut exts, EXT_PRE_SHARED_KEY, &psk);
    }

    Ok(exts)
}

pub(crate) fn push_extension(out: &mut Vec<u8>, ext_type: u16, body: &[u8]) {
    out.push((ext_type >> 8) as u8);
    out.push((ext_type & 0xFF) as u8);
    out.push(((body.len() >> 8) & 0xFF) as u8);
    out.push((body.len() & 0xFF) as u8);
    out.extend_from_slice(body);
}

#[derive(Debug, Clone)]
pub struct ServerHello {

    pub legacy_version: u16,
    pub random: [u8; 32],
    pub legacy_session_id_echo: Vec<u8>,
    pub cipher_suite: u16,
    pub legacy_compression_method: u8,
    pub extensions: Vec<(u16, Vec<u8>)>,
}

impl ServerHello {

    pub fn is_hello_retry_request(&self) -> bool {
        self.random
            == [
                0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65,
                0xb8, 0x91, 0xc2, 0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e, 0x07, 0x9e, 0x09, 0xe2,
                0xc8, 0xa8, 0x33, 0x9c,
            ]
    }

    pub fn hello_retry_requested_group(&self) -> Option<u16> {
        if !self.is_hello_retry_request() {
            return None;
        }
        let value = self.find_extension(EXT_KEY_SHARE)?;
        (value.len() == 2).then(|| ((value[0] as u16) << 8) | value[1] as u16)
    }

    pub fn hello_retry_cookie(&self) -> Option<&[u8]> {
        if !self.is_hello_retry_request() {
            return None;
        }
        let value = self.find_extension(EXT_COOKIE)?;
        if value.len() < 3 {
            return None;
        }
        let len = ((value[0] as usize) << 8) | value[1] as usize;
        (len != 0 && value.len() == 2 + len).then_some(&value[2..])
    }

    pub fn has_tls13_downgrade_sentinel(&self) -> bool {
        let marker = &self.random[24..32];
        marker == b"DOWNGRD\x01" || marker == b"DOWNGRD\x00"
    }

    pub fn find_extension(&self, ext_type: u16) -> Option<&[u8]> {
        self.extensions
            .iter()
            .find(|(t, _)| *t == ext_type)
            .map(|(_, v)| v.as_slice())
    }

    pub fn selected_version(&self) -> Option<u16> {

        if let Some(v) = self.find_extension(EXT_SUPPORTED_VERSIONS) {
            if v.len() == 2 {
                return Some(((v[0] as u16) << 8) | (v[1] as u16));
            }
        }
        Some(self.legacy_version)
    }

    pub fn server_key_share(&self) -> Option<(u16, &[u8])> {
        let v = self.find_extension(EXT_KEY_SHARE)?;
        if v.len() < 4 {
            return None;
        }
        let group = ((v[0] as u16) << 8) | (v[1] as u16);
        let len = ((v[2] as usize) << 8) | (v[3] as usize);
        if v.len() < 4 + len {
            return None;
        }
        Some((group, &v[4..4 + len]))
    }

    pub fn selected_psk_identity(&self) -> Option<u16> {
        let value = self.find_extension(EXT_PRE_SHARED_KEY)?;
        (value.len() == 2).then(|| u16::from_be_bytes([value[0], value[1]]))
    }
}

pub fn decode_server_hello(body: &[u8]) -> Result<ServerHello, TlsError> {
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
    let legacy_session_id_echo = body[pos..pos + sid_len].to_vec();
    pos += sid_len;

    if body.len() < pos + 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let cipher_suite = ((body[pos] as u16) << 8) | (body[pos + 1] as u16);
    pos += 2;

    if body.len() < pos + 1 {
        return Err(TlsError::UnexpectedEnd);
    }
    let legacy_compression_method = body[pos];
    pos += 1;

    if pos == body.len() {
        return Ok(ServerHello {
            legacy_version,
            random,
            legacy_session_id_echo,
            cipher_suite,
            legacy_compression_method,
            extensions: Vec::new(),
        });
    }

    if body.len() < pos + 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let exts_len = ((body[pos] as usize) << 8) | (body[pos + 1] as usize);
    pos += 2;
    if body.len() != pos + exts_len {
        return Err(TlsError::UnexpectedEnd);
    }
    let extensions = decode_extensions(&body[pos..pos + exts_len])?;
    Ok(ServerHello {
        legacy_version,
        random,
        legacy_session_id_echo,
        cipher_suite,
        legacy_compression_method,
        extensions,
    })
}

pub(crate) fn decode_extensions(buf: &[u8]) -> Result<Vec<(u16, Vec<u8>)>, TlsError> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < buf.len() {
        if buf.len() < pos + 4 {
            return Err(TlsError::UnexpectedEnd);
        }
        let ext_type = ((buf[pos] as u16) << 8) | (buf[pos + 1] as u16);
        let len = ((buf[pos + 2] as usize) << 8) | (buf[pos + 3] as usize);
        pos += 4;
        if buf.len() < pos + len {
            return Err(TlsError::UnexpectedEnd);
        }
        let body = buf[pos..pos + len].to_vec();
        out.push((ext_type, body));
        pos += len;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{
        decode_extensions, encode_client_hello_with_resumption,
        encode_hello_retry_client_hello_with_resumption, encode_hello_retry_cookie_client_hello,
        ClientHelloParams, ServerHello, Tls13PskOffer, EXT_COOKIE, EXT_KEY_SHARE,
        EXT_PRE_SHARED_KEY, EXT_PSK_KEY_EXCHANGE_MODES,
    };
    use crate::handshake::{hello_retry_transcript_prefix, tls13_resumption_binder, HashAlgorithm};

    #[test]
    fn resumed_client_hello_places_bound_psk_last() {
        let random = [1; 32];
        let params = ClientHelloParams {
            random: &random,
            legacy_session_id: &[],
            cipher_suites: &[0x1301],
            server_name: Some("fixture.cruft.test"),
            supported_groups: &[0x001d],
            signature_algorithms: &[0x0403],
            key_shares: &[(0x001d, vec![2; 32])],
            alpn: None,
            supported_versions: &[0x0304],
            session_ticket: None,
        };
        let encoded = encode_client_hello_with_resumption(
            &params,
            &Tls13PskOffer {
                identity: &[9, 8, 7],
                obfuscated_ticket_age: 5,
                psk: &[6; 32],
            },
        )
        .unwrap();
        let body = &encoded[4..];
        let mut cursor = 2 + 32;
        cursor += 1 + body[cursor] as usize;
        let suites_len = u16::from_be_bytes([body[cursor], body[cursor + 1]]) as usize;
        cursor += 2 + suites_len;
        cursor += 1 + body[cursor] as usize;
        let extensions_len = u16::from_be_bytes([body[cursor], body[cursor + 1]]) as usize;
        cursor += 2;
        let extensions = decode_extensions(&body[cursor..cursor + extensions_len]).unwrap();
        assert!(extensions
            .iter()
            .any(|(kind, _)| *kind == EXT_PSK_KEY_EXCHANGE_MODES));
        let (_, psk) = extensions.last().unwrap();
        assert_eq!(extensions.last().unwrap().0, EXT_PRE_SHARED_KEY);
        assert!(psk.ends_with(&[6; 32]) == false);
    }

    #[test]
    fn resumed_hello_retry_client_hello_binds_the_retry_transcript_prefix() {
        let random = [1; 32];
        let params = ClientHelloParams {
            random: &random,
            legacy_session_id: &[],
            cipher_suites: &[0x1301],
            server_name: Some("fixture.cruft.test"),
            supported_groups: &[0x001d, 0x0017],
            signature_algorithms: &[0x0403],
            key_shares: &[(0x001d, vec![2; 32])],
            alpn: None,
            supported_versions: &[0x0304],
            session_ticket: None,
        };
        let prefix = hello_retry_transcript_prefix(HashAlgorithm::Sha256, b"client hello one");
        let offer = Tls13PskOffer {
            identity: &[9, 8, 7],
            obfuscated_ticket_age: 5,
            psk: &[6; 32],
        };
        let encoded = encode_hello_retry_client_hello_with_resumption(
            &params,
            0x0017,
            &[4; 65],
            Some(&[0xaa, 0xbb]),
            &offer,
            &prefix,
        )
        .unwrap();
        let binder_start = encoded.len() - 32;
        let truncated_end = binder_start - 3;
        let mut expected_input = prefix;
        expected_input.extend_from_slice(&encoded[..truncated_end]);
        assert_eq!(
            &encoded[binder_start..],
            tls13_resumption_binder(HashAlgorithm::Sha256, offer.psk, &expected_input).unwrap()
        );
    }

    #[test]
    fn cookie_only_hello_retry_retains_all_original_key_shares() {
        let random = [1; 32];
        let params = ClientHelloParams {
            random: &random,
            legacy_session_id: &[],
            cipher_suites: &[0x1301],
            server_name: Some("fixture.cruft.test"),
            supported_groups: &[0x001d, 0x0017],
            signature_algorithms: &[0x0403],
            key_shares: &[],
            alpn: None,
            supported_versions: &[0x0304],
            session_ticket: None,
        };
        let encoded = encode_hello_retry_cookie_client_hello(
            &params,
            &[(0x001d, vec![2; 32]), (0x0017, vec![4; 65])],
            &[0xaa, 0xbb],
        )
        .unwrap();
        let body = &encoded[4..];
        let mut cursor = 2 + 32;
        cursor += 1 + body[cursor] as usize;
        let suites_len = u16::from_be_bytes([body[cursor], body[cursor + 1]]) as usize;
        cursor += 2 + suites_len;
        cursor += 1 + body[cursor] as usize;
        let extensions_len = u16::from_be_bytes([body[cursor], body[cursor + 1]]) as usize;
        cursor += 2;
        let extensions = decode_extensions(&body[cursor..cursor + extensions_len]).unwrap();
        assert_eq!(
            extensions
                .iter()
                .find(|(kind, _)| *kind == EXT_COOKIE)
                .unwrap()
                .1,
            vec![0, 2, 0xaa, 0xbb]
        );
        let key_share = &extensions
            .iter()
            .find(|(kind, _)| *kind == EXT_KEY_SHARE)
            .unwrap()
            .1;
        assert_eq!(u16::from_be_bytes([key_share[2], key_share[3]]), 0x001d);
        assert_eq!(u16::from_be_bytes([key_share[38], key_share[39]]), 0x0017);
    }

    #[test]
    fn server_hello_psk_selection_requires_exact_u16_identity() {
        let hello = ServerHello {
            legacy_version: 0x0303,
            random: [0; 32],
            legacy_session_id_echo: Vec::new(),
            cipher_suite: 0x1301,
            legacy_compression_method: 0,
            extensions: vec![(EXT_PRE_SHARED_KEY, vec![0, 0])],
        };
        assert_eq!(hello.selected_psk_identity(), Some(0));
        let malformed = ServerHello {
            extensions: vec![(EXT_PRE_SHARED_KEY, vec![0])],
            ..hello
        };
        assert_eq!(malformed.selected_psk_identity(), None);
    }
}
