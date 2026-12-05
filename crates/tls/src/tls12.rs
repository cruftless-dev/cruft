
use crate::client::ServerHello;
use crate::driver::{volatile_wipe_secret_bytes, EphemeralEcdh, TlsSession, TlsTransport};
use crate::handshake::{HashAlgorithm, TrafficKeys};
use crate::record::{
    decode_record, encode_record, ContentType, ProtocolVersion, TlsError, TlsRecord,
};
use crate::store::{validate_server_certificate, TrustStore};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const ADMITTED_TLS12_CIPHER_SUITES: &[u16] = &[
    crate::client::CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256,
    0xC02C,
    0xC02F,
    0xC030,
];

pub fn is_admitted_tls12_cipher_suite(suite: u16) -> bool {
    ADMITTED_TLS12_CIPHER_SUITES.contains(&suite)
}

pub fn tls12_cbc_is_admitted() -> bool {
    false
}

pub fn tls12_renegotiation_is_admitted() -> bool {
    false
}

#[derive(Clone)]
pub struct StoredTicket {
    pub ticket: Vec<u8>,
    pub master_secret: Vec<u8>,
    pub cipher_suite: u16,

    pub session_id: Vec<u8>,
}

impl Drop for StoredTicket {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.master_secret);
    }
}

const CRUFT_SESSION_MAGIC: &[u8; 4] = b"CRS1";

const CRUFT_SESSION_ID_MAGIC: &[u8; 4] = b"CRS4";
const CRUFT_SESSION_HOST_HASH_LEN: usize = 32;

impl StoredTicket {

    pub fn encode_for_host(&self, host: &str) -> Option<Vec<u8>> {
        if self.ticket.is_empty()
            && !self.session_id.is_empty()
            && self.session_id.len() <= 32
            && self.master_secret.len() == 48
            && is_admitted_tls12_cipher_suite(self.cipher_suite)
        {
            let host_hash = rusty_web_crypto::digest_sha256(host.as_bytes());
            let mut out = Vec::with_capacity(4 + 32 + 2 + 1 + self.session_id.len() + 48);
            out.extend_from_slice(CRUFT_SESSION_ID_MAGIC);
            out.extend_from_slice(&host_hash);
            out.extend_from_slice(&self.cipher_suite.to_be_bytes());
            out.push(self.session_id.len() as u8);
            out.extend_from_slice(&self.session_id);
            out.extend_from_slice(&self.master_secret);
            return Some(out);
        }
        if self.ticket.is_empty()
            || self.ticket.len() > u16::MAX as usize
            || self.master_secret.len() != 48
            || !is_admitted_tls12_cipher_suite(self.cipher_suite)
        {
            return None;
        }
        let host_hash = rusty_web_crypto::digest_sha256(host.as_bytes());
        let mut out = Vec::with_capacity(
            4 + CRUFT_SESSION_HOST_HASH_LEN + 2 + 2 + self.ticket.len() + self.master_secret.len(),
        );
        out.extend_from_slice(CRUFT_SESSION_MAGIC);
        out.extend_from_slice(&host_hash);
        out.extend_from_slice(&self.cipher_suite.to_be_bytes());
        out.extend_from_slice(&(self.ticket.len() as u16).to_be_bytes());
        out.extend_from_slice(&self.ticket);
        out.extend_from_slice(&self.master_secret);
        Some(out)
    }

    pub fn decode_for_host(host: &str, bytes: &[u8]) -> Result<Self, TlsError> {
        if bytes.len() >= 4 + CRUFT_SESSION_HOST_HASH_LEN + 2 + 1 + 1 + 48
            && &bytes[..4] == CRUFT_SESSION_ID_MAGIC
        {
            let expected_host_hash = rusty_web_crypto::digest_sha256(host.as_bytes());
            if !crate::handshake::finished_verify_data_equal(
                &bytes[4..4 + CRUFT_SESSION_HOST_HASH_LEN],
                &expected_host_hash,
            ) {
                return Err(TlsError::SignatureFail(
                    "TLS session is bound to another host".into(),
                ));
            }
            let mut cursor = 4 + CRUFT_SESSION_HOST_HASH_LEN;
            let cipher_suite = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
            cursor += 2;
            let id_len = bytes[cursor] as usize;
            cursor += 1;
            if !is_admitted_tls12_cipher_suite(cipher_suite)
                || id_len == 0
                || id_len > 32
                || bytes.len() != cursor + id_len + 48
            {
                return Err(TlsError::SignatureFail("malformed TLS session".into()));
            }
            return Ok(Self {
                ticket: Vec::new(),
                session_id: bytes[cursor..cursor + id_len].to_vec(),
                master_secret: bytes[cursor + id_len..].to_vec(),
                cipher_suite,
            });
        }
        let min_len = 4 + CRUFT_SESSION_HOST_HASH_LEN + 2 + 2 + 1 + 48;
        if bytes.len() < min_len || &bytes[..4] != CRUFT_SESSION_MAGIC {
            return Err(TlsError::SignatureFail(
                "unsupported TLS session format".into(),
            ));
        }
        let expected_host_hash = rusty_web_crypto::digest_sha256(host.as_bytes());
        if !crate::handshake::finished_verify_data_equal(
            &bytes[4..4 + CRUFT_SESSION_HOST_HASH_LEN],
            &expected_host_hash,
        ) {
            return Err(TlsError::SignatureFail(
                "TLS session is bound to another host".into(),
            ));
        }
        let mut cursor = 4 + CRUFT_SESSION_HOST_HASH_LEN;
        let cipher_suite = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
        cursor += 2;
        if !is_admitted_tls12_cipher_suite(cipher_suite) {
            return Err(TlsError::SignatureFail(
                "TLS session has an unsupported cipher suite".into(),
            ));
        }
        let ticket_len = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
        cursor += 2;
        if ticket_len == 0 || bytes.len() != cursor + ticket_len + 48 {
            return Err(TlsError::SignatureFail("malformed TLS session".into()));
        }
        let ticket = bytes[cursor..cursor + ticket_len].to_vec();
        cursor += ticket_len;
        Ok(Self {
            ticket,
            master_secret: bytes[cursor..].to_vec(),
            cipher_suite,
            session_id: Vec::new(),
        })
    }
}

fn ticket_store() -> &'static Mutex<HashMap<String, StoredTicket>> {
    static S: OnceLock<Mutex<HashMap<String, StoredTicket>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn store_ticket(host: &str, t: StoredTicket) {
    ticket_store()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(host.to_string(), t);
}

pub fn lookup_ticket(host: &str) -> Option<StoredTicket> {
    ticket_store()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(host)
        .cloned()
}

fn parse_new_session_ticket(msg: &[u8]) -> Option<Vec<u8>> {
    if msg.len() < 10 || msg[0] != 4 {
        return None;
    }
    let ticket_len = ((msg[8] as usize) << 8) | (msg[9] as usize);
    let start = 10;
    if msg.len() < start + ticket_len {
        return None;
    }
    Some(msg[start..start + ticket_len].to_vec())
}

fn next_tls12_record<T: TlsTransport>(
    transport: &mut T,
    accumulator: &mut Vec<u8>,
) -> Result<Option<TlsRecord>, TlsError> {
    match decode_record(accumulator) {
        Ok((record, used)) => {
            accumulator.drain(..used);
            Ok(Some(record))
        }
        Err(TlsError::UnexpectedEnd) => {
            transport.read_some(accumulator)?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn require_tls12_server_change_cipher_spec(record: &TlsRecord) -> Result<(), TlsError> {
    if record.fragment == [0x01] {
        Ok(())
    } else {
        Err(TlsError::SignatureFail(
            "invalid TLS 1.2 server ChangeCipherSpec".into(),
        ))
    }
}

fn tls12_certificate_request_error() -> TlsError {
    TlsError::SignatureFail("TLS 1.2 client certificate authentication is not supported".into())
}

fn require_tls12_ecdhe_ecdsa_sha256(
    signature_hash: u8,
    signature_algorithm: u8,
) -> Result<(), TlsError> {
    if matches!(
        (signature_hash, signature_algorithm),
        (4, 3) | (4, 1) | (8, 4)
    ) {
        return Ok(());
    }
    Err(TlsError::SignatureFail(format!(
        "unsupported TLS 1.2 ServerKeyExchange signature algorithm {signature_hash}/{signature_algorithm}"
    )))
}

fn parse_tls12_server_key_exchange(ske_body: &[u8]) -> Result<(&[u8], &[u8]), TlsError> {
    if ske_body.len() < 4 {
        return Err(TlsError::SignatureFail("short ServerKeyExchange".into()));
    }

    if ske_body[0] != 3 {
        return Err(TlsError::SignatureFail("SKE not named_curve".into()));
    }
    let group = u16::from_be_bytes([ske_body[1], ske_body[2]]);
    let (point_len, uncompressed) = match group {
        crate::client::GROUP_SECP256R1 => (65, true),
        crate::client::GROUP_SECP384R1 => (97, true),
        crate::client::GROUP_X25519 => (32, false),
        _ => {
            return Err(TlsError::SignatureFail(format!(
                "SKE named curve 0x{group:04x} is not supported"
            )))
        }
    };
    if ske_body[3] as usize != point_len {
        return Err(TlsError::SignatureFail(format!(
            "SKE point for group 0x{group:04x} must be {point_len} bytes"
        )));
    }
    let params_end = 4 + point_len;
    if ske_body.len() < params_end + 4 {
        return Err(TlsError::UnexpectedEnd);
    }
    if uncompressed && ske_body[4] != 0x04 {
        return Err(TlsError::SignatureFail(
            "SKE EC point must be uncompressed".into(),
        ));
    }
    require_tls12_ecdhe_ecdsa_sha256(ske_body[params_end], ske_body[params_end + 1])?;
    let sig_len = ((ske_body[params_end + 2] as usize) << 8) | (ske_body[params_end + 3] as usize);
    let sig_start = params_end + 4;
    let sig_end = sig_start + sig_len;
    if ske_body.len() < sig_end {
        return Err(TlsError::UnexpectedEnd);
    }
    if ske_body.len() != sig_end {
        return Err(TlsError::SignatureFail(
            "trailing bytes after TLS 1.2 ServerKeyExchange signature".into(),
        ));
    }
    Ok((&ske_body[..params_end], &ske_body[sig_start..sig_end]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tls12ServerFlightState {
    ExpectCertificate,
    ExpectServerKeyExchange,
    ExpectServerHelloDone,
    Complete,
}

fn advance_tls12_server_flight(
    state: &mut Tls12ServerFlightState,
    message_type: u8,
    body: &[u8],
) -> Result<(), TlsError> {
    match (*state, message_type) {
        (_, 13) => Err(tls12_certificate_request_error()),
        (Tls12ServerFlightState::ExpectCertificate, 11) => {
            *state = Tls12ServerFlightState::ExpectServerKeyExchange;
            Ok(())
        }
        (Tls12ServerFlightState::ExpectServerKeyExchange, 12) => {
            *state = Tls12ServerFlightState::ExpectServerHelloDone;
            Ok(())
        }
        (Tls12ServerFlightState::ExpectServerHelloDone, 14) if body.is_empty() => {
            *state = Tls12ServerFlightState::Complete;
            Ok(())
        }
        (_, 14) if !body.is_empty() => Err(TlsError::SignatureFail(
            "TLS 1.2 ServerHelloDone must be empty".into(),
        )),
        (state, message_type) => Err(TlsError::SignatureFail(format!(
            "unexpected TLS 1.2 server-flight message type {message_type} in state {state:?}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_store_recovers_from_poisoning() {
        let _ = std::thread::spawn(|| {
            let _guard = ticket_store().lock().unwrap();
            panic!("poison ticket store");
        })
        .join();

        store_ticket(
            "fixture.cruft.test",
            StoredTicket {
                ticket: b"ticket".to_vec(),
                master_secret: b"secret".to_vec(),
                cipher_suite: crate::client::CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256,
                session_id: Vec::new(),
            },
        );
        assert!(lookup_ticket("fixture.cruft.test").is_some());
    }

    #[test]
    fn tls12_policy_matrix_is_narrow_and_explicit() {
        assert!(is_admitted_tls12_cipher_suite(
            crate::client::CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256
        ));
        assert!(!is_admitted_tls12_cipher_suite(
            crate::client::CIPHER_AES_128_GCM_SHA256
        ));
        assert!(!tls12_cbc_is_admitted());
        assert!(!tls12_renegotiation_is_admitted());
    }

    #[test]
    fn cruft_session_id_format_round_trips_and_is_host_bound() {
        let session = StoredTicket {
            ticket: Vec::new(),
            master_secret: vec![9; 48],
            cipher_suite: 0xC02F,
            session_id: vec![5; 32],
        };
        let encoded = session.encode_for_host("a.example").expect("CRS4 encodes");
        assert_eq!(&encoded[..4], b"CRS4");
        let decoded = StoredTicket::decode_for_host("a.example", &encoded).expect("decodes");
        assert!(decoded.ticket.is_empty());
        assert_eq!(decoded.session_id, vec![5; 32]);
        assert_eq!(decoded.master_secret, vec![9; 48]);
        assert_eq!(decoded.cipher_suite, 0xC02F);
        assert!(StoredTicket::decode_for_host("b.example", &encoded).is_err());
        let mut truncated = encoded.clone();
        truncated.pop();
        assert!(StoredTicket::decode_for_host("a.example", &truncated).is_err());
    }

    #[test]
    fn cruft_session_format_is_versioned_and_host_bound() {
        let ticket = StoredTicket {
            ticket: b"ticket".to_vec(),
            master_secret: vec![7; 48],
            cipher_suite: crate::client::CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256,
            session_id: Vec::new(),
        };
        let encoded = ticket.encode_for_host("fixture.cruft.test").unwrap();
        let decoded = StoredTicket::decode_for_host("fixture.cruft.test", &encoded).unwrap();
        assert_eq!(decoded.ticket, ticket.ticket);
        assert!(StoredTicket::decode_for_host("other.cruft.test", &encoded).is_err());
        assert!(StoredTicket::decode_for_host("fixture.cruft.test", b"node-session").is_err());
    }

    #[derive(Default)]
    struct NoReadTransport {
        reads: usize,
    }

    impl TlsTransport for NoReadTransport {
        fn write_all(&mut self, _bytes: &[u8]) -> Result<(), TlsError> {
            Ok(())
        }

        fn read_some(&mut self, _buf: &mut Vec<u8>) -> Result<usize, TlsError> {
            self.reads += 1;
            Err(TlsError::UnexpectedEnd)
        }
    }

    #[test]
    fn tls12_fatal_record_header_does_not_read_again() {
        let mut transport = NoReadTransport::default();
        let mut accumulator = vec![23, 3, 3, 0xff, 0xff];
        assert!(matches!(
            next_tls12_record(&mut transport, &mut accumulator),
            Err(TlsError::FragmentTooLong(_))
        ));
        assert_eq!(transport.reads, 0);
    }

    #[test]
    fn tls12_server_change_cipher_spec_must_be_exactly_one() {
        let valid = TlsRecord {
            content_type: ContentType::ChangeCipherSpec,
            version: ProtocolVersion::LEGACY,
            fragment: vec![1],
        };
        let malformed = TlsRecord {
            fragment: vec![0, 1],
            ..valid.clone()
        };
        assert!(require_tls12_server_change_cipher_spec(&valid).is_ok());
        assert!(require_tls12_server_change_cipher_spec(&malformed).is_err());
    }

    #[test]
    fn tls12_certificate_request_fails_closed_without_client_auth() {
        assert!(matches!(
            tls12_certificate_request_error(),
            TlsError::SignatureFail(message) if message.contains("client certificate authentication")
        ));
    }

    #[test]
    fn tls12_ske_signature_algorithm_requires_sha256_ecdsa() {
        assert!(require_tls12_ecdhe_ecdsa_sha256(4, 3).is_ok());
        assert!(require_tls12_ecdhe_ecdsa_sha256(4, 1).is_ok());
        assert!(require_tls12_ecdhe_ecdsa_sha256(8, 4).is_ok());
        assert!(require_tls12_ecdhe_ecdsa_sha256(2, 3).is_err());
        assert!(require_tls12_ecdhe_ecdsa_sha256(2, 1).is_err());
        assert!(require_tls12_ecdhe_ecdsa_sha256(8, 5).is_err());
    }

    fn valid_tls12_ske_body() -> Vec<u8> {
        let mut body = vec![3, 0, 0x17, 65, 0x04];
        body.extend_from_slice(&[0; 64]);
        body.extend_from_slice(&[4, 3, 0, 1, 0]);
        body
    }

    #[test]
    fn tls12_ske_frame_requires_exact_p256_point_and_signature_body() {
        let body = valid_tls12_ske_body();
        assert!(parse_tls12_server_key_exchange(&body).is_ok());

        let mut short_point = body.clone();
        short_point[3] = 64;
        assert!(parse_tls12_server_key_exchange(&short_point).is_err());

        let mut truncated_signature = body.clone();
        truncated_signature[72] = 2;
        assert!(matches!(
            parse_tls12_server_key_exchange(&truncated_signature),
            Err(TlsError::UnexpectedEnd)
        ));

        let mut trailing = body;
        trailing.push(0);
        assert!(parse_tls12_server_key_exchange(&trailing).is_err());
    }

    #[test]
    fn tls12_ecdsa_der_requires_canonical_exact_encoding() {
        let valid = [0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01];
        assert_eq!(der_ecdsa_to_raw(&valid).unwrap().len(), 64);

        let outer_trailing = [0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01, 0x00];
        assert!(der_ecdsa_to_raw(&outer_trailing).is_err());

        let inner_trailing = [0x30, 0x07, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01, 0x00];
        assert!(der_ecdsa_to_raw(&inner_trailing).is_err());

        let long_form_short_length = [0x30, 0x81, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01];
        assert!(der_ecdsa_to_raw(&long_form_short_length).is_err());

        let negative_integer = [0x30, 0x06, 0x02, 0x01, 0x80, 0x02, 0x01, 0x01];
        assert!(der_ecdsa_to_raw(&negative_integer).is_err());

        let redundant_sign_padding = [0x30, 0x07, 0x02, 0x02, 0x00, 0x01, 0x02, 0x01, 0x01];
        assert!(der_ecdsa_to_raw(&redundant_sign_padding).is_err());
    }

    #[test]
    fn tls12_certificate_list_requires_exact_body_consumption() {
        assert!(parse_cert_list_tls12(&[0, 0, 0]).is_ok());
        assert!(parse_cert_list_tls12(&[0, 0, 0, 0]).is_err());
    }

    #[test]
    fn tls12_server_flight_requires_one_ordered_message_of_each_kind() {
        let mut state = Tls12ServerFlightState::ExpectCertificate;
        assert!(advance_tls12_server_flight(&mut state, 11, &[0]).is_ok());
        assert_eq!(state, Tls12ServerFlightState::ExpectServerKeyExchange);
        assert!(advance_tls12_server_flight(&mut state, 12, &[0]).is_ok());
        assert_eq!(state, Tls12ServerFlightState::ExpectServerHelloDone);
        assert!(advance_tls12_server_flight(&mut state, 14, &[]).is_ok());
        assert_eq!(state, Tls12ServerFlightState::Complete);
    }

    #[test]
    fn tls12_server_flight_rejects_reordering_duplicates_and_nonempty_done() {
        let mut state = Tls12ServerFlightState::ExpectCertificate;
        assert!(advance_tls12_server_flight(&mut state, 12, &[0]).is_err());
        assert!(advance_tls12_server_flight(&mut state, 11, &[0]).is_ok());
        assert!(advance_tls12_server_flight(&mut state, 11, &[0]).is_err());
        assert!(advance_tls12_server_flight(&mut state, 12, &[0]).is_ok());
        assert!(advance_tls12_server_flight(&mut state, 14, &[0]).is_err());
    }
}

fn resume_abbreviated_tls12<T: TlsTransport>(
    mut transport: T,
    sh: &ServerHello,
    client_random: &[u8; 32],
    mut transcript: Vec<u8>,
    mut acc: Vec<u8>,
    st: StoredTicket,
    host: &str,
) -> Result<TlsSession<T>, TlsError> {
    let session_ticket = st.clone();
    let server_random = sh.random;
    let mut st = st;
    let master = std::mem::take(&mut st.master_secret);

    let mut sr_cr = Vec::with_capacity(64);
    sr_cr.extend_from_slice(&server_random);
    sr_cr.extend_from_slice(client_random);
    let kb = prf(&master, b"key expansion", &sr_cr, 40);
    let client_write_key = kb[0..16].to_vec();
    let server_write_key = kb[16..32].to_vec();
    let client_iv = kb[32..36].to_vec();
    let server_iv = kb[36..40].to_vec();

    let mut server_ccs_seen = false;
    let peer_finished = loop {
        match next_tls12_record(&mut transport, &mut acc)? {
            Some(rec) => {
                match rec.content_type {
                    ContentType::ChangeCipherSpec if !server_ccs_seen => {
                        require_tls12_server_change_cipher_spec(&rec)?;
                        server_ccs_seen = true;
                    }
                    ContentType::ChangeCipherSpec => {
                        return Err(TlsError::SignatureFail(
                            "resume: duplicate server ChangeCipherSpec".into(),
                        ));
                    }
                    ContentType::Handshake if !server_ccs_seen => {

                        if rec.fragment.first() == Some(&4) {
                            if let Some(ticket) = parse_new_session_ticket(&rec.fragment) {
                                let renewed = StoredTicket {
                                    ticket,
                                    master_secret: master.clone(),
                                    cipher_suite: sh.cipher_suite,
                                    session_id: Vec::new(),
                                };
                                store_ticket(host, renewed.clone());
                            }
                            transcript.extend_from_slice(&rec.fragment);
                        } else {
                            return Err(TlsError::SignatureFail(
                                "resume: unexpected cleartext handshake before CCS".into(),
                            ));
                        }
                    }
                    ContentType::Handshake => {
                        let pt = decrypt_record_tls12(
                            &server_write_key,
                            &server_iv,
                            0,
                            ContentType::Handshake as u8,
                            &rec.fragment,
                        )?;
                        if pt.len() < 4 || pt[0] != 20 {
                            return Err(TlsError::SignatureFail(
                                "resume: decrypted server msg is not Finished".into(),
                            ));
                        }
                        let expected_sf = prf(
                            &master,
                            b"server finished",
                            &rusty_web_crypto::digest_sha256(&transcript),
                            12,
                        );
                        if !crate::handshake::finished_verify_data_equal(&pt[4..], &expected_sf) {
                            return Err(TlsError::SignatureFail(
                                "resume: server Finished verify_data mismatch".into(),
                            ));
                        }

                        let peer_finished = pt[4..].to_vec();
                        transcript.extend_from_slice(&pt);
                        break peer_finished;
                    }
                    ContentType::Alert => return Err(crate::record::classify_alert(&rec.fragment)),
                    _ => {
                        return Err(TlsError::SignatureFail(
                            "resume: unexpected record while awaiting server Finished".into(),
                        ));
                    }
                }
            }
            None => continue,
        }
    };

    transport.write_all(&encode_record(&TlsRecord {
        content_type: ContentType::ChangeCipherSpec,
        version: ProtocolVersion::LEGACY,
        fragment: vec![0x01],
    })?)?;

    let vd = prf(
        &master,
        b"client finished",
        &rusty_web_crypto::digest_sha256(&transcript),
        12,
    );
    let mut fin_msg = Vec::with_capacity(16);
    fin_msg.push(20);
    fin_msg.extend_from_slice(&[0x00, 0x00, 0x0c]);
    fin_msg.extend_from_slice(&vd);
    let fin_frag = encrypt_record_tls12(
        &client_write_key,
        &client_iv,
        0,
        ContentType::Handshake as u8,
        &fin_msg,
    )?;
    transport.write_all(&encode_record(&TlsRecord {
        content_type: ContentType::Handshake,
        version: ProtocolVersion::LEGACY,
        fragment: fin_frag,
    })?)?;

    if std::env::var("CRUFT_TLS_DEBUG").is_ok() {
        eprintln!("[resumption] abbreviated handshake OK: host={host} (no ECDHE/cert/verify)");
    }

    Ok(TlsSession {
        transport,
        client_app_keys: TrafficKeys {
            key: client_write_key,
            iv: client_iv,
        },
        server_app_keys: TrafficKeys {
            key: server_write_key,
            iv: server_iv,
        },
        client_app_seq: 1,
        server_app_seq: 1,
        hash: HashAlgorithm::Sha256,
        tls12: true,
        cipher_suite: sh.cipher_suite,
        selected_group: crate::client::GROUP_SECP256R1,
        selected_alpn: None,
        peer_certificate: None,
        peer_certificate_chain: Vec::new(),
        peer_chain_verified: true,
        peer_verification_error: None,
        exporter_master_secret: None,
        keylog: vec![crate::driver::nss_keylog_line(
            "CLIENT_RANDOM",
            client_random,
            &master,
        )],
        local_finished: Some(vd),
        peer_finished: Some(peer_finished),
        session_reused: true,
        session_ticket: Some(session_ticket),
        tls13_resumption_master_secret: None,
        tls13_new_session_ticket: None,
        tls13_new_session_tickets: Vec::new(),
        post_handshake_buffer: Vec::new(),
        pending_out: Vec::new(),
    })
}

fn prf(secret: &[u8], label: &[u8], seed: &[u8], out_len: usize) -> Vec<u8> {
    prf_with(HashAlgorithm::Sha256, secret, label, seed, out_len)
}

fn prf_with(
    hash: HashAlgorithm,
    secret: &[u8],
    label: &[u8],
    seed: &[u8],
    out_len: usize,
) -> Vec<u8> {
    let hmac = |key: &[u8], message: &[u8]| -> Vec<u8> {
        match hash {
            HashAlgorithm::Sha256 => rusty_web_crypto::hmac_sha256(key, message).to_vec(),
            HashAlgorithm::Sha384 => rusty_web_crypto::hmac_sha384(key, message).to_vec(),
        }
    };
    let mut label_seed = Vec::with_capacity(label.len() + seed.len());
    label_seed.extend_from_slice(label);
    label_seed.extend_from_slice(seed);
    let mut out = Vec::with_capacity(out_len + 48);
    let mut a = hmac(secret, &label_seed);
    while out.len() < out_len {
        let mut input = a.clone();
        input.extend_from_slice(&label_seed);
        out.extend_from_slice(&hmac(secret, &input));
        a = hmac(secret, &a);
    }
    out.truncate(out_len);
    out
}

fn der_ecdsa_to_raw(der: &[u8]) -> Result<Vec<u8>, TlsError> {
    let err = || TlsError::SignatureFail("malformed DER ECDSA signature".into());
    if der.len() < 2 || der[0] != 0x30 {
        return Err(err());
    }

    let (mut p, seq_len) = read_der_len(der, 1).ok_or_else(err)?;
    let seq_end = p
        .checked_add(seq_len)
        .filter(|&end| end == der.len())
        .ok_or_else(err)?;
    let read_int = |buf: &[u8], at: usize| -> Option<(Vec<u8>, usize)> {
        if buf.get(at)? != &0x02 {
            return None;
        }
        let (vp, len) = read_der_len(buf, at + 1)?;
        let raw = buf.get(vp..vp + len)?;
        if raw.is_empty() || raw[0] & 0x80 != 0 {
            return None;
        }
        if raw.len() > 1 && raw[0] == 0 && raw[1] & 0x80 == 0 {
            return None;
        }
        let v = if raw.len() > 1 && raw[0] == 0 {
            &raw[1..]
        } else {
            raw
        };
        if v.len() > 32 {
            return None;
        }
        let mut padded = vec![0u8; 32 - v.len()];
        padded.extend_from_slice(v);
        Some((padded, vp + len))
    };
    let (r, np) = read_int(&der[..seq_end], p).ok_or_else(err)?;
    p = np;
    let (s, p) = read_int(&der[..seq_end], p).ok_or_else(err)?;
    if p != seq_end {
        return Err(err());
    }
    let mut out = r;
    out.extend_from_slice(&s);
    Ok(out)
}

fn read_der_len(buf: &[u8], at: usize) -> Option<(usize, usize)> {
    let b = *buf.get(at)?;
    if b & 0x80 == 0 {
        Some((at + 1, b as usize))
    } else {
        let n = (b & 0x7f) as usize;
        if n == 0 || n > 4 {
            return None;
        }
        if *buf.get(at + 1)? == 0 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | (*buf.get(at + 1 + i)? as usize);
        }
        if len < 128 {
            return None;
        }
        Some((at + 1 + n, len))
    }
}

fn parse_cert_list_tls12(body: &[u8]) -> Result<Vec<rusty_x509::Certificate>, TlsError> {
    if body.len() < 3 {
        return Err(TlsError::UnexpectedEnd);
    }
    let list_len = ((body[0] as usize) << 16) | ((body[1] as usize) << 8) | (body[2] as usize);
    let mut pos = 3;
    let end = pos + list_len;
    if body.len() < end {
        return Err(TlsError::UnexpectedEnd);
    }
    if body.len() != end {
        return Err(TlsError::SignatureFail(
            "trailing bytes after TLS 1.2 Certificate list".into(),
        ));
    }
    let mut certs = Vec::new();
    while pos < end {
        if body.len() < pos + 3 {
            return Err(TlsError::UnexpectedEnd);
        }
        let clen = ((body[pos] as usize) << 16)
            | ((body[pos + 1] as usize) << 8)
            | (body[pos + 2] as usize);
        pos += 3;
        if body.len() < pos + clen {
            return Err(TlsError::UnexpectedEnd);
        }
        certs.push(rusty_x509::parse_certificate(&body[pos..pos + clen]).map_err(TlsError::X509)?);
        pos += clen;
    }
    Ok(certs)
}

pub fn encrypt_record_tls12(
    key: &[u8],
    fixed_iv: &[u8],
    seq: u64,
    content_type: u8,
    plaintext: &[u8],
) -> Result<Vec<u8>, TlsError> {
    let explicit = seq.to_be_bytes();
    let mut nonce = Vec::with_capacity(12);
    nonce.extend_from_slice(fixed_iv);
    nonce.extend_from_slice(&explicit);
    let mut aad = Vec::with_capacity(13);
    aad.extend_from_slice(&explicit);
    aad.push(content_type);
    aad.extend_from_slice(&[0x03, 0x03]);
    aad.push((plaintext.len() >> 8) as u8);
    aad.push((plaintext.len() & 0xFF) as u8);
    let ct = rusty_web_crypto::aes_gcm_encrypt(key, &nonce, &aad, plaintext)
        .map_err(TlsError::SignatureFail)?;
    let mut frag = Vec::with_capacity(8 + ct.len());
    frag.extend_from_slice(&explicit);
    frag.extend_from_slice(&ct);
    Ok(frag)
}

pub fn decrypt_record_tls12(
    key: &[u8],
    fixed_iv: &[u8],
    seq: u64,
    content_type: u8,
    fragment: &[u8],
) -> Result<Vec<u8>, TlsError> {
    if fragment.len() < 8 + 16 {
        crate::handshake::aead_reject_work_floor(key);
        return Err(TlsError::UnexpectedEnd);
    }
    let explicit = &fragment[..8];
    let ct = &fragment[8..];
    let plaintext_len = ct.len() - 16;
    let mut nonce = Vec::with_capacity(12);
    nonce.extend_from_slice(fixed_iv);
    nonce.extend_from_slice(explicit);
    let mut aad = Vec::with_capacity(13);
    aad.extend_from_slice(&seq.to_be_bytes());
    aad.push(content_type);
    aad.extend_from_slice(&[0x03, 0x03]);
    aad.push((plaintext_len >> 8) as u8);
    aad.push((plaintext_len & 0xFF) as u8);
    rusty_web_crypto::aes_gcm_decrypt(key, &nonce, &aad, ct).map_err(TlsError::SignatureFail)
}

fn read_cleartext_handshake<T: TlsTransport>(
    transport: &mut T,
    acc: &mut Vec<u8>,
    hs_buf: &mut Vec<u8>,
    transcript: &mut Vec<u8>,
) -> Result<(u8, Vec<u8>), TlsError> {
    loop {

        if hs_buf.len() >= 4 {
            let len =
                ((hs_buf[1] as usize) << 16) | ((hs_buf[2] as usize) << 8) | (hs_buf[3] as usize);
            if hs_buf.len() >= 4 + len {
                let msg_type = hs_buf[0];
                let raw = hs_buf[..4 + len].to_vec();
                transcript.extend_from_slice(&raw);
                let body = hs_buf[4..4 + len].to_vec();
                hs_buf.drain(..4 + len);
                return Ok((msg_type, body));
            }
        }

        match next_tls12_record(transport, acc)? {
            Some(rec) => match rec.content_type {
                ContentType::Handshake => hs_buf.extend_from_slice(&rec.fragment),
                ContentType::ChangeCipherSpec => {}
                ContentType::Alert => return Err(crate::record::classify_alert(&rec.fragment)),
                _ => {
                    return Err(TlsError::SignatureFail(
                        "unexpected record in 1.2 handshake".into(),
                    ))
                }
            },
            None => continue,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn complete_handshake_tls12<T: TlsTransport>(
    mut transport: T,
    sh: &ServerHello,
    offered_ephemerals: Vec<crate::driver::ClientEphemeral>,
    client_random: &[u8; 32],
    mut transcript: Vec<u8>,
    mut acc: Vec<u8>,
    server_hello_trailing: Vec<u8>,
    trust_store: &TrustStore,
    host: &str,
    client_session_id: &[u8],
    offered_ticket: Option<StoredTicket>,
    config: crate::driver::TlsClientConfig,
) -> Result<TlsSession<T>, TlsError> {
    let server_random = sh.random;
    if !is_admitted_tls12_cipher_suite(sh.cipher_suite) {
        return Err(TlsError::SignatureFail(format!(
            "TLS 1.2 unsupported cipher suite 0x{:04x}",
            sh.cipher_suite
        )));
    }

    if let Some(st) = offered_ticket {
        if !client_session_id.is_empty()
            && sh.legacy_session_id_echo == client_session_id
            && sh.cipher_suite == st.cipher_suite
        {
            return resume_abbreviated_tls12(
                transport,
                sh,
                client_random,
                transcript,
                acc,
                st,
                host,
            );
        }
    }

    let mut hs_buf: Vec<u8> = server_hello_trailing;

    let mut server_certs: Vec<rusty_x509::Certificate> = Vec::new();
    let mut ske_body: Vec<u8> = Vec::new();
    let mut server_flight = Tls12ServerFlightState::ExpectCertificate;
    loop {
        let (mt, body) =
            read_cleartext_handshake(&mut transport, &mut acc, &mut hs_buf, &mut transcript)?;
        advance_tls12_server_flight(&mut server_flight, mt, &body)?;
        match mt {
            11 => server_certs = parse_cert_list_tls12(&body)?,
            12 => ske_body = body,
            14 => break,
            other => {
                return Err(TlsError::SignatureFail(format!(
                    "unexpected 1.2 handshake msg type {other}"
                )))
            }
        }
    }

    let leaf = server_certs
        .first()
        .ok_or_else(|| TlsError::SignatureFail("no leaf cert".into()))?
        .clone();
    let intermediates: Vec<_> = server_certs.iter().skip(1).cloned().collect();
    let _prof = std::env::var("CRUFT_TLS_PROFILE").is_ok();
    let _t = std::time::Instant::now();
    let peer_chain_verified = if config.insecure_skip_certificate_validation {
        crate::store::chain_walk(&leaf, &intermediates, trust_store, 8)
            .and_then(|_| {
                crate::store::validate_certificate_time(&leaf, std::time::SystemTime::now())
            })
            .and_then(|_| crate::store::validate_server_auth_eku(&leaf))
            .is_ok()
    } else if config.skip_hostname_validation {

        crate::store::chain_walk(&leaf, &intermediates, trust_store, 8)
            .and_then(|_| {
                crate::store::validate_certificate_time(&leaf, std::time::SystemTime::now())
            })
            .and_then(|_| crate::store::validate_server_auth_eku(&leaf))?;
        true
    } else {
        validate_server_certificate(
            &leaf,
            &intermediates,
            trust_store,
            8,
            host,
            std::time::SystemTime::now(),
        )?;
        true
    };
    if _prof {
        eprintln!(
            "[hs-prof] chain_walk(verify) {}us",
            _t.elapsed().as_micros()
        );
    }

    let (signed_params, der_sig) = parse_tls12_server_key_exchange(&ske_body)?;
    let server_ecdhe_pub = signed_params[4..].to_vec();

    let mut to_verify = Vec::with_capacity(64 + signed_params.len());
    to_verify.extend_from_slice(client_random);
    to_verify.extend_from_slice(&server_random);
    to_verify.extend_from_slice(signed_params);
    let digest = rusty_web_crypto::digest_sha256(&to_verify);
    let scheme = u16::from_be_bytes([
        ske_body[signed_params.len()],
        ske_body[signed_params.len() + 1],
    ]);
    let ecdsa_suite = matches!(sh.cipher_suite, 0xC02B | 0xC02C);
    let _t = std::time::Instant::now();
    match (&leaf.subject_public_key_info.key, ecdsa_suite, scheme) {

        (rusty_x509::PublicKey::Ec { curve_oid, point }, true, 0x0403) => {
            if curve_oid.as_str() != rusty_x509::OID_P256_CURVE
                || point.len() != 65
                || point[0] != 0x04
            {
                return Err(TlsError::SignatureFail("leaf EC pubkey not P-256".into()));
            }
            let raw_sig = der_ecdsa_to_raw(der_sig)?;
            rusty_web_crypto::ecdsa_verify(
                &rusty_web_crypto::curve_p256(),
                &point[1..33],
                &point[33..65],
                &digest,
                &raw_sig,
            )
            .map_err(|e| TlsError::SignatureFail(format!("SKE signature: {e}")))?;
        }

        (rusty_x509::PublicKey::Rsa { n, e }, false, 0x0401) => {
            rusty_web_crypto::rsa_pkcs1_v15_verify(n, e, &digest, der_sig, "SHA-256")
                .map_err(|err| TlsError::SignatureFail(format!("SKE signature: {err}")))?;
        }
        (rusty_x509::PublicKey::Rsa { n, e }, false, 0x0804) => {
            rusty_web_crypto::rsa_pss_verify_auto(
                n,
                e,
                &to_verify,
                der_sig,
                |data| rusty_web_crypto::digest_sha256(data).to_vec(),
                32,
            )
            .map_err(|err| TlsError::SignatureFail(format!("SKE signature: {err}")))?;
        }
        _ => {
            return Err(TlsError::SignatureFail(
                "TLS 1.2 ServerKeyExchange signature does not match the suite and certificate"
                    .into(),
            ))
        }
    }
    if _prof {
        eprintln!("[hs-prof] ske_ecdsa_verify {}us", _t.elapsed().as_micros());
    }

    let _t = std::time::Instant::now();

    let ske_group = u16::from_be_bytes([signed_params[1], signed_params[2]]);
    let ephemeral = match offered_ephemerals
        .into_iter()
        .find(|ephemeral| ephemeral.group() == ske_group)
    {
        Some(ephemeral) => ephemeral,
        None => crate::driver::ClientEphemeral::generate(ske_group)?,
    };
    let mut premaster = ephemeral.shared_secret(&server_ecdhe_pub)?;
    if _prof {
        eprintln!(
            "[hs-prof] ecdhe_shared_secret {}us",
            _t.elapsed().as_micros()
        );
    }
    let mut cr_sr = Vec::with_capacity(64);
    cr_sr.extend_from_slice(client_random);
    cr_sr.extend_from_slice(&server_random);

    let (suite_hash, key_len) = tls12_server_suite_params(sh.cipher_suite).ok_or_else(|| {
        TlsError::SignatureFail(format!(
            "TLS 1.2 suite 0x{:04x} has no parameters",
            sh.cipher_suite
        ))
    })?;
    let master = prf_with(suite_hash, &premaster, b"master secret", &cr_sr, 48);
    volatile_wipe_secret_bytes(&mut premaster);
    let mut sr_cr = Vec::with_capacity(64);
    sr_cr.extend_from_slice(&server_random);
    sr_cr.extend_from_slice(client_random);

    let kb = prf_with(
        suite_hash,
        &master,
        b"key expansion",
        &sr_cr,
        2 * key_len + 8,
    );
    let client_write_key = kb[0..key_len].to_vec();
    let server_write_key = kb[key_len..2 * key_len].to_vec();
    let client_iv = kb[2 * key_len..2 * key_len + 4].to_vec();
    let server_iv = kb[2 * key_len + 4..2 * key_len + 8].to_vec();

    let mut cke = Vec::new();
    cke.push(16);
    let cke_body_len = 1 + ephemeral.public_point().len();
    cke.push((cke_body_len >> 16) as u8);
    cke.push((cke_body_len >> 8) as u8);
    cke.push((cke_body_len & 0xFF) as u8);
    cke.push(ephemeral.public_point().len() as u8);
    cke.extend_from_slice(ephemeral.public_point());
    transcript.extend_from_slice(&cke);
    transport.write_all(&encode_record(&TlsRecord {
        content_type: ContentType::Handshake,
        version: ProtocolVersion::LEGACY,
        fragment: cke,
    })?)?;

    transport.write_all(&encode_record(&TlsRecord {
        content_type: ContentType::ChangeCipherSpec,
        version: ProtocolVersion::LEGACY,
        fragment: vec![0x01],
    })?)?;

    let vd = prf_with(
        suite_hash,
        &master,
        b"client finished",
        &suite_hash.digest(&transcript),
        12,
    );
    let mut fin_msg = Vec::with_capacity(4 + 12);
    fin_msg.push(20);
    fin_msg.extend_from_slice(&[0x00, 0x00, 0x0c]);
    fin_msg.extend_from_slice(&vd);
    transcript.extend_from_slice(&fin_msg);
    let fin_frag = encrypt_record_tls12(
        &client_write_key,
        &client_iv,
        0,
        ContentType::Handshake as u8,
        &fin_msg,
    )?;
    transport.write_all(&encode_record(&TlsRecord {
        content_type: ContentType::Handshake,
        version: ProtocolVersion::LEGACY,
        fragment: fin_frag,
    })?)?;

    let mut server_ccs_seen = false;
    let mut session_ticket = None;
    let peer_finished = loop {
        match next_tls12_record(&mut transport, &mut acc)? {
            Some(rec) => {
                match rec.content_type {
                    ContentType::ChangeCipherSpec if !server_ccs_seen => {
                        require_tls12_server_change_cipher_spec(&rec)?;
                        server_ccs_seen = true;
                    }
                    ContentType::ChangeCipherSpec => {
                        return Err(TlsError::SignatureFail(
                            "duplicate server ChangeCipherSpec".into(),
                        ));
                    }
                    ContentType::Handshake if !server_ccs_seen => {

                        if rec.fragment.first() == Some(&4) {
                            if let Some(ticket) = parse_new_session_ticket(&rec.fragment) {
                                if std::env::var("CRUFT_TLS_DEBUG").is_ok() {
                                    eprintln!(
                                        "[resumption] captured ticket: host={host} {} bytes, cipher=0x{:04x}",
                                        ticket.len(),
                                        sh.cipher_suite
                                    );
                                }
                                let stored = StoredTicket {
                                    ticket,
                                    master_secret: master.clone(),
                                    cipher_suite: sh.cipher_suite,
                                    session_id: Vec::new(),
                                };

                                if matches!(suite_hash, HashAlgorithm::Sha256) && key_len == 16 {
                                    store_ticket(host, stored.clone());
                                }
                                session_ticket = Some(stored);
                            }

                            transcript.extend_from_slice(&rec.fragment);
                        } else {
                            return Err(TlsError::SignatureFail(
                                "unexpected cleartext handshake before ChangeCipherSpec".into(),
                            ));
                        }
                    }
                    ContentType::Handshake => {
                        let pt = decrypt_record_tls12(
                            &server_write_key,
                            &server_iv,
                            0,
                            ContentType::Handshake as u8,
                            &rec.fragment,
                        )?;
                        if pt.len() < 4 || pt[0] != 20 {
                            return Err(TlsError::SignatureFail(
                                "decrypted server msg is not Finished".into(),
                            ));
                        }
                        let expected_sf = prf_with(
                            suite_hash,
                            &master,
                            b"server finished",
                            &suite_hash.digest(&transcript),
                            12,
                        );
                        if !crate::handshake::finished_verify_data_equal(&pt[4..], &expected_sf) {
                            return Err(TlsError::SignatureFail(
                                "server Finished verify_data mismatch".into(),
                            ));
                        }
                        break pt[4..].to_vec();
                    }
                    ContentType::Alert => return Err(crate::record::classify_alert(&rec.fragment)),
                    _ => {
                        return Err(TlsError::SignatureFail(
                            "unexpected record while awaiting server Finished".into(),
                        ));
                    }
                }
            }
            None => continue,
        }
    };

    if session_ticket.is_none()
        && !sh.legacy_session_id_echo.is_empty()
        && sh.legacy_session_id_echo != client_session_id
        && matches!(suite_hash, HashAlgorithm::Sha256)
        && key_len == 16
    {
        session_ticket = Some(StoredTicket {
            ticket: Vec::new(),
            master_secret: master.clone(),
            cipher_suite: sh.cipher_suite,
            session_id: sh.legacy_session_id_echo.clone(),
        });
    }

    Ok(TlsSession {
        transport,
        client_app_keys: TrafficKeys {
            key: client_write_key,
            iv: client_iv,
        },
        server_app_keys: TrafficKeys {
            key: server_write_key,
            iv: server_iv,
        },
        client_app_seq: 1,
        server_app_seq: 1,
        hash: suite_hash,
        tls12: true,
        cipher_suite: sh.cipher_suite,
        selected_group: crate::client::GROUP_SECP256R1,
        selected_alpn: None,
        peer_certificate: server_certs.first().cloned(),
        peer_certificate_chain: server_certs,
        peer_chain_verified,
        peer_verification_error: None,
        exporter_master_secret: None,
        keylog: vec![crate::driver::nss_keylog_line(
            "CLIENT_RANDOM",
            client_random,
            &master,
        )],
        local_finished: Some(vd),
        peer_finished: Some(peer_finished),
        session_reused: false,
        session_ticket,
        tls13_resumption_master_secret: None,
        tls13_new_session_ticket: None,
        tls13_new_session_tickets: Vec::new(),
        post_handshake_buffer: Vec::new(),
        pending_out: Vec::new(),
    })
}

pub const TLS12_DOWNGRADE_SENTINEL: [u8; 8] = *b"DOWNGRD\x01";

pub struct Tls12ServerSession<T: TlsTransport> {
    pub transport: T,
    pub write_keys: TrafficKeys,
    pub read_keys: TrafficKeys,
    pub write_seq: u64,
    pub read_seq: u64,
    pub cipher_suite: u16,
    pub local_finished: Vec<u8>,
    pub peer_finished: Vec<u8>,

    pub session_id: Vec<u8>,

    pub master_secret: Vec<u8>,

    pub resumed: bool,
}

pub struct Tls12ServerResume {
    pub session_id: Vec<u8>,
    pub master_secret: Vec<u8>,
    pub cipher_suite: u16,
}

impl Drop for Tls12ServerResume {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.master_secret);
    }
}

pub fn tls12_client_hello_session_id(client_hello_msg: &[u8]) -> Option<Vec<u8>> {
    let (hs, _) = crate::handshake::decode_handshake(client_hello_msg).ok()?;
    let ch = crate::server::decode_client_hello(&hs.body).ok()?;
    (!ch.legacy_session_id.is_empty()).then_some(ch.legacy_session_id)
}

fn tls12_key_block(
    hash: crate::handshake::HashAlgorithm,
    key_len: usize,
    master: &[u8],
    server_random: &[u8; 32],
    client_random: &[u8; 32],
) -> (TrafficKeys, TrafficKeys) {
    let mut sr_cr = Vec::with_capacity(64);
    sr_cr.extend_from_slice(server_random);
    sr_cr.extend_from_slice(client_random);
    let kb = prf_with(hash, master, b"key expansion", &sr_cr, 2 * key_len + 8);
    (
        TrafficKeys {
            key: kb[0..key_len].to_vec(),
            iv: kb[2 * key_len..2 * key_len + 4].to_vec(),
        },
        TrafficKeys {
            key: kb[key_len..2 * key_len].to_vec(),
            iv: kb[2 * key_len + 4..2 * key_len + 8].to_vec(),
        },
    )
}

fn tls12_handshake_message(msg_type: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + body.len());
    out.push(msg_type);
    out.push((body.len() >> 16) as u8);
    out.push((body.len() >> 8) as u8);
    out.push(body.len() as u8);
    out.extend_from_slice(body);
    out
}

fn tls12_write_plain<T: TlsTransport>(
    transport: &mut T,
    content_type: ContentType,
    fragment: Vec<u8>,
) -> Result<(), TlsError> {
    transport.write_all(&encode_record(&TlsRecord {
        content_type,
        version: ProtocolVersion::LEGACY,
        fragment,
    })?)
}

pub enum Tls12ServerKey<'a> {

    EcdsaP256(&'a [u8]),

    Rsa(&'a crate::server::RsaPrivateKey),
}

pub fn tls12_server_suite_params(suite: u16) -> Option<(HashAlgorithm, usize)> {
    match suite {
        0xC02B | 0xC02F => Some((HashAlgorithm::Sha256, 16)),
        0xC02C | 0xC030 => Some((HashAlgorithm::Sha384, 32)),
        _ => None,
    }
}

fn tls12_suite_matches_key(suite: u16, key: &Tls12ServerKey<'_>) -> bool {
    match key {
        Tls12ServerKey::EcdsaP256(_) => matches!(suite, 0xC02B | 0xC02C),
        Tls12ServerKey::Rsa(_) => matches!(suite, 0xC02F | 0xC030),
    }
}

pub fn select_tls12_credential(
    client_hello_msg: &[u8],
    keys: &[Tls12ServerKey<'_>],
) -> Option<usize> {
    let (hs, _) = crate::handshake::decode_handshake(client_hello_msg).ok()?;
    let ch = crate::server::decode_client_hello(&hs.body).ok()?;
    ch.cipher_suites.iter().copied().find_map(|suite| {
        tls12_server_suite_params(suite)?;
        keys.iter()
            .position(|key| tls12_suite_matches_key(suite, key))
    })
}

pub fn server_handshake_tls12<T: TlsTransport>(
    transport: T,
    client_hello_msg: &[u8],
    cert_chain: &[Vec<u8>],
    key: Tls12ServerKey<'_>,
) -> Result<Tls12ServerSession<T>, TlsError> {
    server_handshake_tls12_with(transport, client_hello_msg, cert_chain, key, true)
}

pub fn server_handshake_tls12_with<T: TlsTransport>(
    transport: T,
    client_hello_msg: &[u8],
    cert_chain: &[Vec<u8>],
    key: Tls12ServerKey<'_>,
    tls13_capable: bool,
) -> Result<Tls12ServerSession<T>, TlsError> {
    server_handshake_tls12_session(
        transport,
        client_hello_msg,
        cert_chain,
        key,
        tls13_capable,
        None,
        false,
    )
}

pub fn server_handshake_tls12_session<T: TlsTransport>(
    mut transport: T,
    client_hello_msg: &[u8],
    cert_chain: &[Vec<u8>],
    key: Tls12ServerKey<'_>,
    tls13_capable: bool,
    resume: Option<Tls12ServerResume>,
    issue_session_id: bool,
) -> Result<Tls12ServerSession<T>, TlsError> {
    let (hs, used) = crate::handshake::decode_handshake(client_hello_msg)?;
    if used != client_hello_msg.len() || hs.msg_type != crate::handshake::HandshakeType::ClientHello
    {
        return Err(TlsError::SignatureFail(
            "expected complete ClientHello".into(),
        ));
    }
    let ch = crate::server::decode_client_hello(&hs.body)?;
    let Some(suite) = ch.cipher_suites.iter().copied().find(|suite| {
        tls12_server_suite_params(*suite).is_some() && tls12_suite_matches_key(*suite, &key)
    }) else {
        return Err(TlsError::SignatureFail(
            "no mutually-supported TLS 1.2 cipher suite".into(),
        ));
    };
    let (hash, key_len) = tls12_server_suite_params(suite).expect("admitted suite");
    let digest = |data: &[u8]| hash.digest(data);

    let offered_sigalgs: Vec<u16> = ch
        .find_extension(crate::client::EXT_SIGNATURE_ALGORITHMS)
        .filter(|body| body.len() >= 2)
        .map(|body| {
            body[2..]
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect()
        })
        .unwrap_or_default();
    let groups = ch.supported_groups();
    if !groups.is_empty() && !groups.contains(&crate::client::GROUP_SECP256R1) {
        return Err(TlsError::SignatureFail(
            "no mutually-supported TLS 1.2 ECDHE group".into(),
        ));
    }
    if cert_chain.is_empty() {
        return Err(TlsError::SignatureFail(
            "TLS 1.2 server has no certificate".into(),
        ));
    }
    let client_random = ch.random;
    let mut server_random = [0u8; 32];
    if tls13_capable {
        rusty_web_crypto::get_random_values(&mut server_random[..24])
            .map_err(|e| TlsError::SignatureFail(format!("RNG: {e}")))?;
        server_random[24..].copy_from_slice(&TLS12_DOWNGRADE_SENTINEL);
    } else {
        rusty_web_crypto::get_random_values(&mut server_random)
            .map_err(|e| TlsError::SignatureFail(format!("RNG: {e}")))?;
    }

    let mut transcript = client_hello_msg.to_vec();

    let offers_ri = ch.cipher_suites.contains(&0x00ff) || ch.find_extension(0xff01).is_some();
    let server_hello = |session_id: &[u8], suite: u16| {
        let mut sh = Vec::new();
        sh.extend_from_slice(&[0x03, 0x03]);
        sh.extend_from_slice(&server_random);
        sh.push(session_id.len() as u8);
        sh.extend_from_slice(session_id);
        sh.extend_from_slice(&suite.to_be_bytes());
        sh.push(0);
        if offers_ri {
            sh.extend_from_slice(&5u16.to_be_bytes());
            sh.extend_from_slice(&[0xff, 0x01, 0x00, 0x01, 0x00]);
        }
        tls12_handshake_message(2, &sh)
    };

    if let Some(resume) = resume.as_ref().filter(|r| {
        !r.session_id.is_empty()
            && r.session_id == ch.legacy_session_id
            && r.master_secret.len() == 48
            && ch.cipher_suites.contains(&r.cipher_suite)
            && tls12_server_suite_params(r.cipher_suite).is_some()
    }) {
        let suite = resume.cipher_suite;
        let (hash, key_len) = tls12_server_suite_params(suite).expect("admitted suite");
        let digest = |data: &[u8]| hash.digest(data);
        let master = resume.master_secret.clone();
        let (client_write, server_write) =
            tls12_key_block(hash, key_len, &master, &server_random, &client_random);
        let sh_msg = server_hello(&resume.session_id, suite);
        transcript.extend_from_slice(&sh_msg);
        tls12_write_plain(&mut transport, ContentType::Handshake, sh_msg)?;

        tls12_write_plain(&mut transport, ContentType::ChangeCipherSpec, vec![0x01])?;
        let vd = prf_with(hash, &master, b"server finished", &digest(&transcript), 12);
        let fin_msg = tls12_handshake_message(20, &vd);
        transcript.extend_from_slice(&fin_msg);
        let fin_frag = encrypt_record_tls12(
            &server_write.key,
            &server_write.iv,
            0,
            ContentType::Handshake as u8,
            &fin_msg,
        )?;
        tls12_write_plain(&mut transport, ContentType::Handshake, fin_frag)?;
        let expected_cf = prf_with(hash, &master, b"client finished", &digest(&transcript), 12);
        let mut acc = Vec::new();
        let mut ccs_seen = false;
        let peer_finished = loop {
            let Some(rec) = next_tls12_record(&mut transport, &mut acc)? else {
                continue;
            };
            match rec.content_type {
                ContentType::ChangeCipherSpec if !ccs_seen => {
                    if rec.fragment != [0x01] {
                        return Err(TlsError::SignatureFail(
                            "invalid TLS 1.2 ChangeCipherSpec".into(),
                        ));
                    }
                    ccs_seen = true;
                }
                ContentType::Handshake if ccs_seen => {
                    let pt = decrypt_record_tls12(
                        &client_write.key,
                        &client_write.iv,
                        0,
                        ContentType::Handshake as u8,
                        &rec.fragment,
                    )?;
                    if pt.len() != 16 || pt[0] != 20 {
                        return Err(TlsError::SignatureFail("expected client Finished".into()));
                    }
                    if !crate::handshake::finished_verify_data_equal(&pt[4..], &expected_cf) {
                        return Err(TlsError::SignatureFail(
                            "client Finished verify_data mismatch".into(),
                        ));
                    }
                    break pt[4..].to_vec();
                }
                ContentType::Alert => return Err(crate::record::classify_alert(&rec.fragment)),
                _ => {
                    return Err(TlsError::SignatureFail(
                        "unexpected record before client Finished".into(),
                    ))
                }
            }
        };
        return Ok(Tls12ServerSession {
            transport,
            write_keys: server_write,
            read_keys: client_write,
            write_seq: 1,
            read_seq: 1,
            cipher_suite: suite,
            local_finished: vd,
            peer_finished,
            session_id: resume.session_id.clone(),
            master_secret: master,
            resumed: true,
        });
    }

    let mut session_id = Vec::new();
    if issue_session_id {
        session_id = vec![0u8; 32];
        rusty_web_crypto::get_random_values(&mut session_id)
            .map_err(|e| TlsError::SignatureFail(format!("RNG: {e}")))?;
    }
    let sh_msg = server_hello(&session_id, suite);

    let mut list = Vec::new();
    for der in cert_chain {
        list.push((der.len() >> 16) as u8);
        list.push((der.len() >> 8) as u8);
        list.push(der.len() as u8);
        list.extend_from_slice(der);
    }
    let mut cert_body = Vec::with_capacity(3 + list.len());
    cert_body.push((list.len() >> 16) as u8);
    cert_body.push((list.len() >> 8) as u8);
    cert_body.push(list.len() as u8);
    cert_body.extend_from_slice(&list);
    let cert_msg = tls12_handshake_message(11, &cert_body);

    let ephemeral = EphemeralEcdh::generate()?;
    let mut params = vec![3, 0x00, 0x17, ephemeral.public_point.len() as u8];
    params.extend_from_slice(&ephemeral.public_point);
    let mut signed = Vec::with_capacity(64 + params.len());
    signed.extend_from_slice(&client_random);
    signed.extend_from_slice(&server_random);
    signed.extend_from_slice(&params);
    let (sig_scheme, signature): (u16, Vec<u8>) = match &key {
        Tls12ServerKey::EcdsaP256(scalar) => (
            0x0403,
            crate::server::sign_certificate_verify_ecdsa_p256(scalar, &signed)?,
        ),
        Tls12ServerKey::Rsa(rsa) if offered_sigalgs.contains(&0x0804) => (
            0x0804,
            crate::server::sign_certificate_verify_rsa_pss_crt(rsa, &signed)?,
        ),
        Tls12ServerKey::Rsa(rsa)
            if offered_sigalgs.is_empty() || offered_sigalgs.contains(&0x0401) =>
        {
            (
                0x0401,
                rusty_web_crypto::rsa_pkcs1_v15_sign(
                    &rsa.modulus,
                    &rsa.private_exponent,
                    &rusty_web_crypto::digest_sha256(&signed),
                    "SHA-256",
                )
                .map_err(TlsError::SignatureFail)?,
            )
        }
        Tls12ServerKey::Rsa(_) => {
            return Err(TlsError::SignatureFail(
                "no mutually-supported TLS 1.2 RSA signature algorithm".into(),
            ))
        }
    };
    let mut ske = params;
    ske.extend_from_slice(&sig_scheme.to_be_bytes());
    ske.extend_from_slice(&(signature.len() as u16).to_be_bytes());
    ske.extend_from_slice(&signature);
    let ske_msg = tls12_handshake_message(12, &ske);
    let shd_msg = tls12_handshake_message(14, &[]);

    for msg in [&sh_msg, &cert_msg, &ske_msg, &shd_msg] {
        transcript.extend_from_slice(msg);
        for chunk in msg.chunks(16384) {
            tls12_write_plain(&mut transport, ContentType::Handshake, chunk.to_vec())?;
        }
    }

    let mut acc = Vec::new();
    let mut hs_buf = Vec::new();
    let (mt, cke) =
        read_cleartext_handshake(&mut transport, &mut acc, &mut hs_buf, &mut transcript)?;
    if mt != 16 || cke.is_empty() || cke[0] as usize + 1 != cke.len() {
        return Err(TlsError::SignatureFail(
            "expected TLS 1.2 ClientKeyExchange".into(),
        ));
    }
    let mut premaster = ephemeral.shared_secret(&cke[1..])?;
    let mut cr_sr = Vec::with_capacity(64);
    cr_sr.extend_from_slice(&client_random);
    cr_sr.extend_from_slice(&server_random);
    let master = prf_with(hash, &premaster, b"master secret", &cr_sr, 48);
    volatile_wipe_secret_bytes(&mut premaster);
    let mut sr_cr = Vec::with_capacity(64);
    sr_cr.extend_from_slice(&server_random);
    sr_cr.extend_from_slice(&client_random);

    let kb = prf_with(hash, &master, b"key expansion", &sr_cr, 2 * key_len + 8);
    let client_write = TrafficKeys {
        key: kb[0..key_len].to_vec(),
        iv: kb[2 * key_len..2 * key_len + 4].to_vec(),
    };
    let server_write = TrafficKeys {
        key: kb[key_len..2 * key_len].to_vec(),
        iv: kb[2 * key_len + 4..2 * key_len + 8].to_vec(),
    };

    let expected_cf = prf_with(hash, &master, b"client finished", &digest(&transcript), 12);
    let mut ccs_seen = false;
    let peer_finished = loop {
        let Some(rec) = next_tls12_record(&mut transport, &mut acc)? else {
            continue;
        };
        match rec.content_type {
            ContentType::ChangeCipherSpec if !ccs_seen => {
                if rec.fragment != [0x01] {
                    return Err(TlsError::SignatureFail(
                        "invalid TLS 1.2 ChangeCipherSpec".into(),
                    ));
                }
                ccs_seen = true;
            }
            ContentType::Handshake if ccs_seen => {
                let pt = decrypt_record_tls12(
                    &client_write.key,
                    &client_write.iv,
                    0,
                    ContentType::Handshake as u8,
                    &rec.fragment,
                )?;
                if pt.len() != 16 || pt[0] != 20 {
                    return Err(TlsError::SignatureFail("expected client Finished".into()));
                }
                if !crate::handshake::finished_verify_data_equal(&pt[4..], &expected_cf) {
                    return Err(TlsError::SignatureFail(
                        "client Finished verify_data mismatch".into(),
                    ));
                }
                transcript.extend_from_slice(&pt);
                break pt[4..].to_vec();
            }
            ContentType::Alert => return Err(crate::record::classify_alert(&rec.fragment)),
            _ => {
                return Err(TlsError::SignatureFail(
                    "unexpected record before client Finished".into(),
                ))
            }
        }
    };

    tls12_write_plain(&mut transport, ContentType::ChangeCipherSpec, vec![0x01])?;
    let vd = prf_with(hash, &master, b"server finished", &digest(&transcript), 12);
    let fin_msg = tls12_handshake_message(20, &vd);
    let fin_frag = encrypt_record_tls12(
        &server_write.key,
        &server_write.iv,
        0,
        ContentType::Handshake as u8,
        &fin_msg,
    )?;
    tls12_write_plain(&mut transport, ContentType::Handshake, fin_frag)?;

    Ok(Tls12ServerSession {
        transport,
        write_keys: server_write,
        read_keys: client_write,
        write_seq: 1,
        read_seq: 1,
        cipher_suite: suite,
        local_finished: vd,
        peer_finished,
        session_id,
        master_secret: master,
        resumed: false,
    })
}

#[cfg(test)]
mod tls12_server_tests {
    use super::*;
    use crate::driver::TlsClientConfig;

    fn fixture_pair() -> (Vec<u8>, Vec<u8>) {
        let cert_pem = include_str!("../tests/fixtures/tls12-server/ec-cert.pem");
        let key_pem = include_str!("../tests/fixtures/tls12-server/ec-key.pem");
        let key_block = &key_pem[key_pem.find("-----BEGIN EC PRIVATE KEY-----").unwrap()..];
        let cert_der = rusty_x509::pem_to_der(cert_pem).unwrap();
        let scalar = crate::server::parse_ec_p256_private_key_pem(key_block).unwrap();
        (cert_der, scalar)
    }

    #[test]
    fn tls12_server_full_flight_round_trip() {
        use std::sync::mpsc;
        let (cert_der, scalar) = fixture_pair();

        struct Pipe {
            tx: mpsc::Sender<Vec<u8>>,
            rx: mpsc::Receiver<Vec<u8>>,
        }
        impl TlsTransport for Pipe {
            fn write_all(&mut self, bytes: &[u8]) -> Result<(), TlsError> {
                self.tx
                    .send(bytes.to_vec())
                    .map_err(|_| TlsError::UnexpectedEnd)
            }
            fn read_some(&mut self, buf: &mut Vec<u8>) -> Result<usize, TlsError> {
                let chunk = self
                    .rx
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .map_err(|e| TlsError::SignatureFail(format!("pipe read: {e:?}")))?;
                buf.extend_from_slice(&chunk);
                Ok(chunk.len())
            }
        }
        let (c2s_tx, c2s_rx) = mpsc::channel();
        let (s2c_tx, s2c_rx) = mpsc::channel();
        let client_pipe = Pipe {
            tx: c2s_tx,
            rx: s2c_rx,
        };
        let mut server_pipe = Pipe {
            tx: s2c_tx,
            rx: c2s_rx,
        };

        let client = std::thread::spawn(move || {

            let config = TlsClientConfig::insecure_no_verify()
                .with_protocol_bounds(0x0303, 0x0303)
                .with_named_group(crate::client::GROUP_SECP256R1);
            let store = crate::store::TrustStore::new();
            crate::driver::tls_handshake_with_transport_and_ticket(
                client_pipe,
                "agent2",
                &store,
                None,
                config,
                crate::driver::Tls12TicketOffer::Disabled,
            )
        });

        let mut acc = Vec::new();
        let mut hs_buf = Vec::new();
        let mut transcript = Vec::new();
        let (mt, _) =
            read_cleartext_handshake(&mut server_pipe, &mut acc, &mut hs_buf, &mut transcript)
                .unwrap();
        assert_eq!(mt, 1);
        assert!(acc.is_empty() && hs_buf.is_empty());
        let server = match server_handshake_tls12(
            server_pipe,
            &transcript,
            &[cert_der],
            Tls12ServerKey::EcdsaP256(&scalar),
        ) {
            Ok(server) => server,
            Err(error) => panic!(
                "server: {error:?}; client: {:?}",
                client.join().unwrap().err()
            ),
        };

        let mut client = client.join().unwrap().expect("client handshake");
        assert!(client.tls12);
        assert_eq!(
            client.cipher_suite,
            crate::client::CIPHER_ECDHE_ECDSA_AES128_GCM_SHA256
        );

        assert_eq!(client.client_app_keys.key, server.read_keys.key);
        assert_eq!(client.client_app_keys.iv, server.read_keys.iv);
        assert_eq!(client.server_app_keys.key, server.write_keys.key);
        assert_eq!(
            client.local_finished.as_deref(),
            Some(server.peer_finished.as_slice())
        );
        assert_eq!(
            client.peer_finished.as_deref(),
            Some(server.local_finished.as_slice())
        );

        let frag = encrypt_record_tls12(
            &server.write_keys.key,
            &server.write_keys.iv,
            server.write_seq,
            ContentType::ApplicationData as u8,
            b"hello over tls 1.2",
        )
        .unwrap();
        let mut transport = server.transport;
        tls12_write_plain(&mut transport, ContentType::ApplicationData, frag).unwrap();
        let mut acc = Vec::new();
        let got = client.receive_application_data(&mut acc).unwrap();
        assert_eq!(got, b"hello over tls 1.2");
    }

    #[test]
    fn tls12_server_interops_with_openssl_s_client_for_every_tier_a_suite() {
        if std::process::Command::new("openssl")
            .arg("version")
            .output()
            .is_err()
        {
            eprintln!("openssl not found; skipping");
            return;
        }
        let (ec_cert, ec_scalar) = fixture_pair();
        let rsa_cert = rusty_x509::pem_to_der(include_str!(
            "../tests/fixtures/tls12-server/agent1-cert.pem"
        ))
        .unwrap();
        let rsa_key = crate::server::parse_rsa_private_key_crt_pem(include_str!(
            "../tests/fixtures/tls12-server/agent1-key.pem"
        ))
        .unwrap();
        for (openssl_name, suite) in [
            ("ECDHE-ECDSA-AES128-GCM-SHA256", 0xC02B_u16),
            ("ECDHE-ECDSA-AES256-GCM-SHA384", 0xC02C),
            ("ECDHE-RSA-AES128-GCM-SHA256", 0xC02F),
            ("ECDHE-RSA-AES256-GCM-SHA384", 0xC030),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let mut child = std::process::Command::new("openssl")
                .args([
                    "s_client",
                    "-tls1_2",
                    "-cipher",
                    openssl_name,
                    "-connect",
                    &format!("127.0.0.1:{port}"),
                    "-brief",
                    "-quiet",
                ])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut transport = crate::driver::TcpTlsTransport::Tcp(stream);
            let mut acc = Vec::new();
            let mut hs_buf = Vec::new();
            let mut client_hello = Vec::new();
            let (mt, _) =
                read_cleartext_handshake(&mut transport, &mut acc, &mut hs_buf, &mut client_hello)
                    .unwrap();
            assert_eq!(mt, 1);
            let key = if matches!(suite, 0xC02B | 0xC02C) {
                Tls12ServerKey::EcdsaP256(&ec_scalar)
            } else {
                Tls12ServerKey::Rsa(&rsa_key)
            };
            let chain = if matches!(suite, 0xC02B | 0xC02C) {
                ec_cert.clone()
            } else {
                rsa_cert.clone()
            };
            let server = server_handshake_tls12(transport, &client_hello, &[chain], key)
                .unwrap_or_else(|e| panic!("{openssl_name}: server handshake: {e:?}"));
            assert_eq!(server.cipher_suite, suite, "{openssl_name}");
            let frag = encrypt_record_tls12(
                &server.write_keys.key,
                &server.write_keys.iv,
                server.write_seq,
                ContentType::ApplicationData as u8,
                b"tier-a-ok\n",
            )
            .unwrap();
            let mut transport = server.transport;
            tls12_write_plain(&mut transport, ContentType::ApplicationData, frag).unwrap();
            drop(transport);
            drop(child.stdin.take());
            let output = child.wait_with_output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stdout.contains("tier-a-ok"),
                "{openssl_name}: stdout={stdout} stderr={stderr}"
            );
            assert!(
                stderr.contains("TLSv1.2"),
                "{openssl_name}: stderr={stderr}"
            );
            assert!(
                stderr.contains(openssl_name),
                "{openssl_name}: stderr={stderr}"
            );
        }
    }

    #[test]
    fn tls12_downgrade_sentinel_is_downgrd01() {
        assert_eq!(&TLS12_DOWNGRADE_SENTINEL, b"DOWNGRD\x01");
    }
}
