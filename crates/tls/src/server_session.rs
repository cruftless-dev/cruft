
use crate::client::{CIPHER_AES_128_GCM_SHA256, EXT_COOKIE, EXT_KEY_SHARE, EXT_PRE_SHARED_KEY};
use crate::driver::TlsSecret;
use crate::handshake::{
    aead_decrypt_record, aead_encrypt_record, decode_handshake, encode_handshake,
    encode_tls13_new_session_ticket, finished_verify_data_equal, hello_retry_transcript_prefix,
    HandshakeType, HashAlgorithm, KeySchedule, Tls13NewSessionTicket, Tls13StoredTicket,
    TrafficKeys,
};
use crate::record::{ContentType, TlsError, MAX_CIPHERTEXT_LEN};
use crate::server::{
    client_hello_server_name, decode_client_hello, encode_hello_retry_request, select_cipher_suite,
    select_key_share, server_handshake, server_handshake_with_transcript_prefix,
    server_handshake_with_transcript_prefix_and_psks, ServerConfig,
};

fn server_hello_cipher_suite(server_hello: &[u8]) -> Option<u16> {
    let sid_len = *server_hello.get(4 + 2 + 32)? as usize;
    let at = 4 + 2 + 32 + 1 + sid_len;
    Some(u16::from_be_bytes([
        *server_hello.get(at)?,
        *server_hello.get(at + 1)?,
    ]))
}

pub const CLIENT_DID_NOT_OFFER_TLS13: &str =
    "unsupported protocol: ClientHello does not offer TLS 1.3";

pub const NO_APPLICATION_PROTOCOL: &str =
    "no application protocol: no ALPN protocol in common with the client";

fn frame_record(content_type: u8, fragment: &[u8]) -> Vec<u8> {
    let mut r = Vec::with_capacity(5 + fragment.len());
    r.push(content_type);
    r.extend_from_slice(&[0x03, 0x03]);
    r.push((fragment.len() >> 8) as u8);
    r.push((fragment.len() & 0xFF) as u8);
    r.extend_from_slice(fragment);
    r
}

fn take_record(buf: &[u8]) -> Option<(u8, Vec<u8>, usize)> {
    if buf.len() < 5 {
        return None;
    }
    let len = ((buf[3] as usize) << 8) | (buf[4] as usize);
    if buf.len() < 5 + len {
        return None;
    }
    Some((buf[0], buf[5..5 + len].to_vec(), 5 + len))
}

fn psk_identity_matches(first: &[u8], retry: &[u8]) -> bool {
    if first.len() < 2 || retry.len() < 2 {
        return false;
    }
    let first_len = usize::from(u16::from_be_bytes([first[0], first[1]]));
    let retry_len = usize::from(u16::from_be_bytes([retry[0], retry[1]]));
    first_len >= 6
        && first_len == retry_len
        && first.len() >= 2 + first_len + 3
        && retry.len() >= 2 + retry_len + 3
        && first[..2 + first_len] == retry[..2 + retry_len]
}

fn retry_extensions_match(
    first: &crate::server::ClientHello,
    retry: &crate::server::ClientHello,
    expected_cookie: Option<&[u8]>,
    admits_psk: bool,
) -> bool {
    let cookie = retry.find_extension(EXT_COOKIE).and_then(|encoded| {
        (encoded.len() >= 2
            && usize::from(u16::from_be_bytes([encoded[0], encoded[1]])) + 2 == encoded.len())
        .then_some(&encoded[2..])
    });
    if cookie != expected_cookie {
        return false;
    }
    let psk_matches = match (
        first.find_extension(EXT_PRE_SHARED_KEY),
        retry.find_extension(EXT_PRE_SHARED_KEY),
    ) {
        (None, None) => true,
        (Some(first), Some(retry)) if admits_psk => psk_identity_matches(first, retry),
        _ => false,
    };
    psk_matches
        && first
            .extensions
            .iter()
            .filter(|(kind, _)| {
                *kind != EXT_KEY_SHARE && *kind != EXT_COOKIE && *kind != EXT_PRE_SHARED_KEY
            })
            .eq(retry.extensions.iter().filter(|(kind, _)| {
                *kind != EXT_KEY_SHARE && *kind != EXT_COOKIE && *kind != EXT_PRE_SHARED_KEY
            }))
}

struct Pending {
    read_keys: TrafficKeys,
    expected_client_finished: Vec<u8>,
    server_finished: Vec<u8>,
    server_app: TrafficKeys,
    client_app: TrafficKeys,
    exporter_master_secret: TlsSecret,
    keylog: Vec<String>,
    local_certificate_der: Option<Vec<u8>>,
    selected_group: u16,
    client_seq: u64,
    key_schedule: KeySchedule,
    transcript_through_server_finished: Vec<u8>,
}

enum Phase {
    WaitClientHello,
    WaitRetryClientHello {
        config: ServerConfig,
        client_hello1: Vec<u8>,
        hello_retry_request: Vec<u8>,
        legacy_session_id: Vec<u8>,
        requested_group: u16,
        cookie: Option<Vec<u8>>,
        use_psk: bool,
    },
    WaitClientFinished(Box<Pending>),
    Done,
    Failed,
}

pub struct ServerHandshakeMachine {
    config: ServerConfig,
    sni_contexts: Vec<(String, ServerConfig)>,
    server_random: [u8; 32],
    hrr_cookie: Option<Vec<u8>>,
    tls13_psks: Vec<(Vec<u8>, TlsSecret)>,
    rbuf: Vec<u8>,
    phase: Phase,
    pub server_app: Option<TrafficKeys>,
    pub client_app: Option<TrafficKeys>,
    pub exporter_master_secret: Option<TlsSecret>,

    pub keylog: Vec<String>,

    pub resumption_master_secret: Option<TlsSecret>,
    pub local_finished: Option<Vec<u8>>,
    pub peer_finished: Option<Vec<u8>>,

    pub local_certificate_der: Option<Vec<u8>>,

    pub selected_group: Option<u16>,

    pub selected_suite: Option<u16>,

    pub negotiated_alpn: Option<Vec<u8>>,
}

impl ServerHandshakeMachine {
    pub fn new(config: ServerConfig) -> Result<Self, TlsError> {
        Self::new_with_sni_contexts(config, Vec::new())
    }

    pub fn new_with_sni_contexts(
        config: ServerConfig,
        sni_contexts: Vec<(String, ServerConfig)>,
    ) -> Result<Self, TlsError> {
        let mut server_random = [0u8; 32];
        rusty_web_crypto::get_random_values(&mut server_random)
            .map_err(|e| TlsError::SignatureFail(format!("RNG: {}", e)))?;
        Ok(Self {
            config,
            sni_contexts,
            server_random,
            hrr_cookie: None,
            tls13_psks: Vec::new(),
            rbuf: Vec::new(),
            phase: Phase::WaitClientHello,
            server_app: None,
            client_app: None,
            exporter_master_secret: None,
            keylog: Vec::new(),
            resumption_master_secret: None,
            local_finished: None,
            peer_finished: None,
            local_certificate_der: None,
            selected_group: None,
            selected_suite: None,
            negotiated_alpn: None,
        })
    }

    pub fn with_hrr_cookie(mut self, cookie: Vec<u8>) -> Result<Self, TlsError> {
        if cookie.is_empty() || cookie.len() > u16::MAX as usize {
            return Err(TlsError::SignatureFail(
                "invalid HelloRetryRequest cookie".into(),
            ));
        }
        self.hrr_cookie = Some(cookie);
        Ok(self)
    }

    pub fn with_tls13_psk(mut self, identity: Vec<u8>, psk: Vec<u8>) -> Result<Self, TlsError> {
        if identity.is_empty()
            || identity.len() > u16::MAX as usize
            || HashAlgorithm::for_secret_len(psk.len()).is_none()
        {
            return Err(TlsError::SignatureFail("invalid TLS 1.3 server PSK".into()));
        }
        self.tls13_psks.push((identity, psk.into()));
        Ok(self)
    }

    pub fn with_tls13_psks(mut self, tickets: Vec<(Vec<u8>, TlsSecret)>) -> Result<Self, TlsError> {
        if tickets.is_empty()
            || tickets.len() > 2
            || tickets.iter().any(|(identity, psk)| {
                identity.is_empty()
                    || identity.len() > u16::MAX as usize
                    || HashAlgorithm::for_secret_len(psk.len()).is_none()
            })
        {
            return Err(TlsError::SignatureFail(
                "invalid TLS 1.3 server PSK set".into(),
            ));
        }
        self.tls13_psks = tickets;
        Ok(self)
    }

    pub fn is_complete(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    pub fn issues_tls13_tickets(&self) -> bool {

        !matches!(self.selected_suite, Some(suite) if !matches!(suite, CIPHER_AES_128_GCM_SHA256 | 0x1302))
    }

    pub fn issue_tls13_ticket(
        &self,
        ticket: Tls13NewSessionTicket,
        issued_unix_millis: u64,
    ) -> Result<Tls13StoredTicket, TlsError> {
        let secret = self.resumption_master_secret.as_ref().ok_or_else(|| {
            TlsError::SignatureFail("cannot issue TLS 1.3 ticket before client Finished".into())
        })?;
        if !self.issues_tls13_tickets() {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 tickets are issued only for admitted TLS 1.3 cipher suites".into(),
            ));
        }

        let hash = HashAlgorithm::for_secret_len(secret.len()).ok_or_else(|| {
            TlsError::SignatureFail("TLS 1.3 resumption secret has no known hash".into())
        })?;
        let psk = ticket.derive_resumption_psk(hash, secret)?;
        Ok(Tls13StoredTicket {
            ticket,
            issued_unix_millis,
            psk: psk.into(),
        })
    }

    pub fn issue_tls13_ticket_record(
        &self,
        ticket: Tls13NewSessionTicket,
        issued_unix_millis: u64,
    ) -> Result<(Tls13StoredTicket, Vec<u8>), TlsError> {
        let stored = self.issue_tls13_ticket(ticket, issued_unix_millis)?;
        let body = encode_tls13_new_session_ticket(&stored.ticket)?;
        let message = encode_handshake(&crate::handshake::HandshakeMessage {
            msg_type: HandshakeType::NewSessionTicket,
            body,
        });
        let keys = self.server_app.as_ref().ok_or_else(|| {
            TlsError::SignatureFail("cannot emit TLS 1.3 ticket before handshake completion".into())
        })?;
        let ciphertext = aead_encrypt_record(keys, 0, 22, &message)?;
        Ok((stored, frame_record(23, &ciphertext)))
    }

    pub fn drain_buffered(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rbuf)
    }

    pub fn feed(&mut self, inbound: &[u8]) -> Result<Vec<u8>, TlsError> {

        let max_buffered_record = MAX_CIPHERTEXT_LEN + 5;
        let result = (|| {
            self.rbuf.extend_from_slice(inbound);

            if self.rbuf.len() >= 5 {
                ContentType::try_from(self.rbuf[0])?;
                let length = ((self.rbuf[3] as usize) << 8) | self.rbuf[4] as usize;
                if length > MAX_CIPHERTEXT_LEN {
                    return Err(TlsError::FragmentTooLong(length));
                }
            }
            let mut out = Vec::new();
            let tls13_psks = self.tls13_psks.clone();

            while !matches!(self.phase, Phase::Done) {
                let Some((ct, frag, consumed)) = take_record(&self.rbuf) else {
                    break;
                };
                self.rbuf.drain(0..consumed);
                if matches!(self.phase, Phase::Failed) {
                    return Err(TlsError::SignatureFail(
                        "TLS handshake is terminally failed".into(),
                    ));
                }
                if ct == 20 {
                    continue;
                }
                match &mut self.phase {
                    Phase::WaitClientHello => {

                        let selected_config = match client_hello_server_name(&frag)? {
                            Some(name) => self
                                .sni_contexts
                                .iter()
                                .find(|(ctx_name, _)| sni_context_matches(ctx_name, &name))
                                .map(|(_, config)| config)
                                .unwrap_or(&self.config),
                            None => &self.config,
                        };
                        let selected_config = selected_config.clone();
                        let (hs, used) = decode_handshake(&frag)?;
                        let ch = decode_client_hello(&hs.body)?;
                        if hs.msg_type != HandshakeType::ClientHello || used != frag.len() {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "expected complete ClientHello".into(),
                            ));
                        }
                        if ch.legacy_compression_methods != [0] {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "unsupported legacy ClientHello compression".into(),
                            ));
                        }
                        if !ch.offers_tls13() {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(CLIENT_DID_NOT_OFFER_TLS13.into()));
                        }
                        let offered_psk = ch.find_extension(EXT_PRE_SHARED_KEY).is_some();
                        if select_key_share(&ch.key_shares(), &selected_config.groups).is_none() {
                            let suite =
                                select_cipher_suite(&ch.cipher_suites, &selected_config.suites)
                                    .ok_or_else(|| {
                                        TlsError::SignatureFail(
                                            "no mutually-supported cipher suite".into(),
                                        )
                                    })?;
                            let requested_group = selected_config
                                .groups
                                .iter()
                                .copied()
                                .find(|group| ch.supported_groups().contains(group))
                                .ok_or_else(|| {
                                    TlsError::SignatureFail(
                                        "no mutually-supported key share".into(),
                                    )
                                })?;
                            let hrr = encode_hello_retry_request(
                                &ch.legacy_session_id,
                                suite,
                                requested_group,
                                self.hrr_cookie.as_deref(),
                            )?;
                            out.extend_from_slice(&frame_record(22, &hrr));
                            self.phase = Phase::WaitRetryClientHello {
                                config: selected_config,
                                client_hello1: frag,
                                hello_retry_request: hrr,
                                legacy_session_id: ch.legacy_session_id,
                                requested_group,
                                cookie: self.hrr_cookie.clone(),

                                use_psk: offered_psk,
                            };
                            continue;
                        }
                        let res = if offered_psk && !tls13_psks.is_empty() {
                            server_handshake_with_transcript_prefix_and_psks(
                                &selected_config,
                                &[],
                                &frag,
                                &self.server_random,
                                Some(&tls13_psks),
                            )?
                        } else {
                            server_handshake(&selected_config, &frag, &self.server_random)?
                        };
                        self.negotiated_alpn = res.selected_alpn.clone();
                        self.local_certificate_der = res.local_certificate_der.clone();
                        self.selected_group = Some(res.selected_group);
                        self.selected_suite = server_hello_cipher_suite(&res.server_hello);
                        out.extend_from_slice(&frame_record(22, &res.server_hello));
                        out.extend_from_slice(&frame_record(20, &[0x01]));
                        for rec in &res.encrypted_flight {
                            out.extend_from_slice(&frame_record(23, rec));
                        }
                        self.phase = Phase::WaitClientFinished(Box::new(Pending {
                            read_keys: res.hs_keys.read.clone(),
                            expected_client_finished: res.expected_client_finished,
                            server_finished: res.server_finished,
                            server_app: res.server_app,
                            client_app: res.client_app,
                            exporter_master_secret: res.exporter_master_secret,
                            keylog: res.keylog,
                            local_certificate_der: res.local_certificate_der,
                            selected_group: res.selected_group,
                            client_seq: 0,
                            key_schedule: res.hs_keys.key_schedule.clone(),
                            transcript_through_server_finished: res
                                .transcript_through_server_finished,
                        }));
                    }
                    Phase::WaitRetryClientHello {
                        config,
                        client_hello1,
                        hello_retry_request,
                        legacy_session_id,
                        requested_group,
                        cookie,
                        use_psk,
                    } => {
                        let (hs, used) = decode_handshake(&frag)?;
                        if hs.msg_type != HandshakeType::ClientHello || used != frag.len() {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "expected complete retry ClientHello".into(),
                            ));
                        }
                        let ch = decode_client_hello(&hs.body)?;
                        let (first_hs, _) = decode_handshake(client_hello1)?;
                        let first_ch = decode_client_hello(&first_hs.body)?;
                        let shares = ch.key_shares();
                        if ch.legacy_version != first_ch.legacy_version
                            || ch.random != first_ch.random
                            || ch.cipher_suites != first_ch.cipher_suites
                            || ch.legacy_compression_methods != first_ch.legacy_compression_methods
                            || ch.legacy_session_id != *legacy_session_id
                            || !retry_extensions_match(&first_ch, &ch, cookie.as_deref(), *use_psk)
                            || !ch.supported_groups().contains(requested_group)
                            || shares.len() != 1
                            || shares[0].0 != *requested_group
                        {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "invalid HelloRetryRequest ClientHello".into(),
                            ));
                        }
                        let mut prefix =
                            hello_retry_transcript_prefix(HashAlgorithm::Sha256, client_hello1);
                        prefix.extend_from_slice(hello_retry_request);
                        let res = if *use_psk && !tls13_psks.is_empty() {
                            server_handshake_with_transcript_prefix_and_psks(
                                config,
                                &prefix,
                                &frag,
                                &self.server_random,
                                Some(&tls13_psks),
                            )?
                        } else {
                            server_handshake_with_transcript_prefix(
                                config,
                                &prefix,
                                &frag,
                                &self.server_random,
                            )?
                        };
                        self.negotiated_alpn = res.selected_alpn.clone();
                        self.local_certificate_der = res.local_certificate_der.clone();
                        self.selected_group = Some(res.selected_group);
                        self.selected_suite = server_hello_cipher_suite(&res.server_hello);
                        out.extend_from_slice(&frame_record(22, &res.server_hello));
                        out.extend_from_slice(&frame_record(20, &[0x01]));
                        for rec in &res.encrypted_flight {
                            out.extend_from_slice(&frame_record(23, rec));
                        }
                        self.phase = Phase::WaitClientFinished(Box::new(Pending {
                            read_keys: res.hs_keys.read.clone(),
                            expected_client_finished: res.expected_client_finished,
                            server_finished: res.server_finished,
                            server_app: res.server_app,
                            client_app: res.client_app,
                            exporter_master_secret: res.exporter_master_secret,
                            keylog: res.keylog,
                            local_certificate_der: res.local_certificate_der,
                            selected_group: res.selected_group,
                            client_seq: 0,
                            key_schedule: res.hs_keys.key_schedule.clone(),
                            transcript_through_server_finished: res
                                .transcript_through_server_finished,
                        }));
                    }
                    Phase::WaitClientFinished(p) => {

                        let (inner_ct, plaintext) =
                            aead_decrypt_record(&p.read_keys, p.client_seq, &frag)?;
                        p.client_seq += 1;
                        if inner_ct != 22 {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "expected encrypted client Finished handshake record".into(),
                            ));
                        }
                        let (hs, used) = decode_handshake(&plaintext)?;
                        if used != plaintext.len() {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "trailing data after client Finished".into(),
                            ));
                        }
                        if hs.msg_type != HandshakeType::Finished {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail("expected client Finished".into()));
                        }
                        if !finished_verify_data_equal(&hs.body, &p.expected_client_finished) {
                            self.phase = Phase::Failed;
                            return Err(TlsError::SignatureFail(
                                "client Finished MAC mismatch".into(),
                            ));
                        }
                        self.server_app = Some(p.server_app.clone());
                        self.client_app = Some(p.client_app.clone());
                        self.exporter_master_secret = Some(p.exporter_master_secret.clone());
                        self.keylog = p.keylog.clone();
                        let mut transcript = p.transcript_through_server_finished.clone();
                        transcript.extend_from_slice(&plaintext);
                        self.resumption_master_secret = Some(
                            p.key_schedule
                                .resumption_master_secret(&p.key_schedule.hash.digest(&transcript))?
                                .into(),
                        );
                        self.local_finished = Some(p.server_finished.clone());
                        self.peer_finished = Some(hs.body.clone());
                        self.local_certificate_der = p.local_certificate_der.clone();
                        self.selected_group = Some(p.selected_group);
                        self.phase = Phase::Done;
                        break;
                    }
                    Phase::Done => {
                        return Err(TlsError::SignatureFail(
                            "TLS handshake is already complete".into(),
                        ))
                    }
                    Phase::Failed => {
                        return Err(TlsError::SignatureFail(
                            "TLS handshake is terminally failed".into(),
                        ))
                    }
                }
            }
            if !matches!(self.phase, Phase::Done) && self.rbuf.len() > max_buffered_record {
                return Err(TlsError::SignatureFail(
                    "TLS handshake record exceeds ciphertext limit".into(),
                ));
            }
            Ok(out)
        })();
        if result.is_err() {
            self.rbuf.clear();
            self.phase = Phase::Failed;
        }
        result
    }
}

fn sni_context_matches(pattern: &str, server_name: &str) -> bool {
    if pattern == server_name {
        return true;
    }
    let Some(suffix) = pattern.strip_prefix("*.") else {
        return false;
    };
    let Some(label) = server_name.strip_suffix(suffix) else {
        return false;
    };
    label.ends_with('.') && !label[..label.len() - 1].contains('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{
        decode_server_hello, encode_client_hello, encode_client_hello_with_resumption,
        encode_hello_retry_client_hello, encode_hello_retry_client_hello_with_resumption,
        ClientHelloParams, Tls13PskOffer, CIPHER_AES_128_GCM_SHA256, GROUP_SECP256R1, GROUP_X25519,
        GROUP_X25519MLKEM768, SIG_ECDSA_SECP256R1_SHA256,
    };
    use crate::driver::TlsSecret;
    use crate::handshake::{
        aead_encrypt_record, derive_traffic_keys, encode_handshake, finished_mac, HandshakeMessage,
        HashAlgorithm, KeySchedule, TrafficKeys,
    };
    use crate::server::{certificate_verify_tbs, derive_server_handshake_keys};
    use crate::{ClientEphemeral, EphemeralEcdh};

    #[test]
    fn sni_context_matching_admits_exact_and_single_label_wildcard() {
        assert!(sni_context_matches("localhost", "localhost"));
        assert!(sni_context_matches("*.localhost", "foo.localhost"));
        assert!(!sni_context_matches("*.localhost", "a.b.localhost"));
        assert!(!sni_context_matches("*.localhost", "localhost"));
        assert!(!sni_context_matches("localhost", "foo.localhost"));
    }

    #[test]
    fn record_machine_refuses_oversized_incomplete_record_at_header() {
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: server.into_private_scalar(),
            suites: vec![CIPHER_AES_128_GCM_SHA256],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        let announced = (MAX_CIPHERTEXT_LEN + 1) as u16;
        assert!(matches!(
            machine.feed(&[23, 3, 3, (announced >> 8) as u8, announced as u8]),
            Err(TlsError::FragmentTooLong(length)) if length == MAX_CIPHERTEXT_LEN + 1
        ));
        assert!(machine.rbuf.is_empty());
        assert!(matches!(machine.phase, Phase::Failed));
    }

    #[test]
    fn record_machine_rejects_unknown_content_type_before_fragment_arrives() {
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: server.into_private_scalar(),
            suites: vec![CIPHER_AES_128_GCM_SHA256],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        assert!(matches!(
            machine.feed(&[42, 42, 42, 42, 42]),
            Err(TlsError::UnknownContentType(42))
        ));
        assert!(machine.rbuf.is_empty());
        assert!(matches!(machine.phase, Phase::Failed));
    }

    #[test]
    fn record_machine_terminalizes_every_malformed_client_hello_error() {
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: server.into_private_scalar(),
            suites: vec![CIPHER_AES_128_GCM_SHA256],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        assert!(machine.feed(&frame_record(22, &[1, 0, 0, 0])).is_err());
        assert!(machine.rbuf.is_empty());
        assert!(matches!(machine.phase, Phase::Failed));
        assert!(matches!(
            machine.feed(&frame_record(22, &[1, 0, 0, 0])),
            Err(TlsError::SignatureFail(message)) if message == "TLS handshake is terminally failed"
        ));
        assert!(matches!(
            machine.feed(&frame_record(20, &[1])),
            Err(TlsError::SignatureFail(message)) if message == "TLS handshake is terminally failed"
        ));
    }

    #[test]
    fn record_machine_rejects_non_handshake_before_client_finished() {
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: server.into_private_scalar(),
            suites: vec![CIPHER_AES_128_GCM_SHA256],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        let keys = TrafficKeys {
            key: vec![0x11; 16],
            iv: vec![0x22; 12],
        };
        machine.phase = Phase::WaitClientFinished(Box::new(Pending {
            read_keys: keys.clone(),
            expected_client_finished: vec![],
            server_finished: vec![],
            server_app: keys.clone(),
            client_app: keys.clone(),
            exporter_master_secret: TlsSecret::from(vec![0; 32]),
            keylog: Vec::new(),
            local_certificate_der: None,
            selected_group: GROUP_SECP256R1,
            client_seq: 0,
            key_schedule: KeySchedule::new(HashAlgorithm::Sha256, &[1], &[]).unwrap(),
            transcript_through_server_finished: vec![],
        }));
        let ciphertext = aead_encrypt_record(&keys, 0, 23, b"unexpected app data").unwrap();

        assert!(matches!(
            machine.feed(&frame_record(23, &ciphertext)),
            Err(TlsError::SignatureFail(message)) if message == "expected encrypted client Finished handshake record"
        ));
        assert!(matches!(machine.phase, Phase::Failed));
        assert!(!machine.is_complete());
    }

    #[test]
    fn record_machine_selects_admitted_tls13_psk_without_certificates() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let psk = vec![0x66; 32];
        let identity = b"machine-ticket".to_vec();
        let client = EphemeralEcdh::generate().unwrap();
        let hello = encode_client_hello_with_resumption(
            &ClientHelloParams {
                random: &[5; 32],
                legacy_session_id: &[6; 32],
                cipher_suites: &[suite],
                server_name: Some("localhost"),
                supported_groups: &[GROUP_SECP256R1],
                signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
                key_shares: &[(GROUP_SECP256R1, client.public_point.clone())],
                supported_versions: &[0x0304],
                alpn: None,
                session_ticket: None,
            },
            &Tls13PskOffer {
                identity: &identity,
                obfuscated_ticket_age: 0,
                psk: &psk,
            },
        )
        .unwrap();
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: server.into_private_scalar(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap()
        .with_tls13_psk(identity.clone(), psk.clone())
        .unwrap();
        let out = machine.feed(&frame_record(22, &hello)).unwrap();
        let (ct, server_hello, used) = take_record(&out).unwrap();
        assert_eq!(ct, 22);
        let (hello, _) = decode_handshake(&server_hello).unwrap();
        assert_eq!(
            decode_server_hello(&hello.body)
                .unwrap()
                .selected_psk_identity(),
            Some(0)
        );
        let (_, _, ccs_used) = take_record(&out[used..]).unwrap();
        let (_, _, ee_used) = take_record(&out[used + ccs_used..]).unwrap();
        let (finished_ct, _, _) = take_record(&out[used + ccs_used + ee_used..]).unwrap();
        assert_eq!(finished_ct, 23);
        assert_eq!(
            out[used + ccs_used + ee_used..].len(),
            5 + ((out[used + ccs_used + ee_used + 3] as usize) << 8
                | out[used + ccs_used + ee_used + 4] as usize)
        );
    }

    fn hello_offering_psk(identity: &[u8], psk: &[u8]) -> Vec<u8> {
        let client = EphemeralEcdh::generate().unwrap();
        encode_client_hello_with_resumption(
            &ClientHelloParams {
                random: &[5; 32],
                legacy_session_id: &[6; 32],
                cipher_suites: &[CIPHER_AES_128_GCM_SHA256],
                server_name: Some("localhost"),
                supported_groups: &[GROUP_SECP256R1],
                signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
                key_shares: &[(GROUP_SECP256R1, client.public_point.clone())],
                supported_versions: &[0x0304],
                alpn: None,
                session_ticket: None,
            },
            &Tls13PskOffer {
                identity,
                obfuscated_ticket_age: 0,
                psk,
            },
        )
        .unwrap()
    }

    fn machine_holding_ticket(identity: &[u8], psk: &[u8]) -> ServerHandshakeMachine {
        let server = EphemeralEcdh::generate().unwrap();
        ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCA, 0xFE]],
            signing_key: server.into_private_scalar(),
            suites: vec![CIPHER_AES_128_GCM_SHA256],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap()
        .with_tls13_psk(identity.to_vec(), psk.to_vec())
        .unwrap()
    }

    #[test]
    fn unknown_tls13_psk_identity_falls_back_to_full_handshake() {
        let hello = hello_offering_psk(b"rotated-ticket", &[0x77; 32]);
        let mut machine = machine_holding_ticket(b"current-ticket", &[0x66; 32]);
        let out = machine.feed(&frame_record(22, &hello)).unwrap();
        let (_, server_hello, _) = take_record(&out).unwrap();
        let (hello, _) = decode_handshake(&server_hello).unwrap();
        assert_eq!(
            decode_server_hello(&hello.body)
                .unwrap()
                .selected_psk_identity(),
            None
        );
        assert!(machine.local_certificate_der.is_some());
    }

    #[test]
    fn held_tls13_psk_identity_with_wrong_binder_aborts() {
        let hello = hello_offering_psk(b"current-ticket", &[0x77; 32]);
        let mut machine = machine_holding_ticket(b"current-ticket", &[0x66; 32]);
        assert!(machine.feed(&frame_record(22, &hello)).is_err());
    }

    #[test]
    fn configured_ticket_does_not_block_an_ordinary_full_handshake() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let client = EphemeralEcdh::generate().unwrap();
        let hello = encode_client_hello(&ClientHelloParams {
            random: &[5; 32],
            legacy_session_id: &[6; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, client.public_point.clone())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCA, 0xFE]],
            signing_key: server.into_private_scalar(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap()
        .with_tls13_psk(b"stored-ticket".to_vec(), vec![0x66; 32])
        .unwrap();

        let out = machine.feed(&frame_record(22, &hello)).unwrap();
        let (_, server_hello, _) = take_record(&out).unwrap();
        let (hello, _) = decode_handshake(&server_hello).unwrap();
        assert_eq!(
            decode_server_hello(&hello.body)
                .unwrap()
                .selected_psk_identity(),
            None
        );
    }

    #[test]
    fn record_machine_selects_admitted_tls13_psk_after_hello_retry() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let psk = vec![0x66; 32];
        let identity = b"retry-machine-ticket".to_vec();
        let random = [5; 32];
        let session_id = [6; 32];
        let x25519 = ClientEphemeral::generate(GROUP_X25519).unwrap();
        let params = ClientHelloParams {
            random: &random,
            legacy_session_id: &session_id,
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let offer = Tls13PskOffer {
            identity: &identity,
            obfuscated_ticket_age: 0,
            psk: &psk,
        };
        let hello1 = encode_client_hello_with_resumption(&params, &offer).unwrap();
        let server = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: server.into_private_scalar(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap()
        .with_tls13_psk(identity.clone(), psk.clone())
        .unwrap();
        let hrr_out = machine.feed(&frame_record(22, &hello1)).unwrap();
        let (ct, hrr, _) = take_record(&hrr_out).unwrap();
        assert_eq!(ct, 22);
        let retry = ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let mut prefix = hello_retry_transcript_prefix(HashAlgorithm::Sha256, &hello1);
        prefix.extend_from_slice(&hrr);
        let hello2 = encode_hello_retry_client_hello_with_resumption(
            &params,
            GROUP_SECP256R1,
            retry.public_point(),
            None,
            &offer,
            &prefix,
        )
        .unwrap();
        let out = machine.feed(&frame_record(22, &hello2)).unwrap();
        let (ct, server_hello, _) = take_record(&out).unwrap();
        assert_eq!(ct, 22);
        let (hello, _) = decode_handshake(&server_hello).unwrap();
        assert_eq!(
            decode_server_hello(&hello.body)
                .unwrap()
                .selected_psk_identity(),
            Some(0)
        );
    }

    #[test]
    fn record_framed_handshake_completes() {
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
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCAu8, 0xFE]],
            signing_key: server_key.private_scalar.clone(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        let server_out = machine.feed(&frame_record(22, &ch)).unwrap();
        assert!(!machine.is_complete());
        assert!(machine.resumption_master_secret.is_none());
        assert!(machine
            .issue_tls13_ticket(
                Tls13NewSessionTicket {
                    lifetime_secs: 60,
                    age_add: 7,
                    nonce: vec![1],
                    ticket: vec![2],
                },
                1_000
            )
            .is_err());

        let mut buf = &server_out[..];
        let mut records = Vec::new();
        while let Some((ct, frag, used)) = take_record(buf) {
            records.push((ct, frag));
            buf = &buf[used..];
        }
        assert_eq!(records[0].0, 22);
        let sh = decode_server_hello(&decode_handshake(&records[0].1).unwrap().0.body).unwrap();
        let (_g, server_pub) = sh.server_key_share().unwrap();
        let dhe = client_ecdh.shared_secret(server_pub).unwrap();
        let mut transcript = ch.clone();
        transcript.extend_from_slice(&records[0].1);
        let chk = derive_server_handshake_keys(&dhe, &hash.digest(&transcript), suite).unwrap();

        let enc: Vec<&(u8, Vec<u8>)> = records.iter().filter(|(ct, _)| *ct == 23).collect();
        let mut msgs = Vec::new();
        for (seq, (_ct, frag)) in enc.iter().enumerate() {
            let (ict, pt) = aead_decrypt_record(&chk.write, seq as u64, frag).unwrap();
            assert_eq!(ict, 22);
            msgs.push(pt);
        }

        for m in &msgs {
            transcript.extend_from_slice(m);
        }
        let transcript_sf = hash.digest(&transcript);

        let cfin_data = finished_mac(hash, &chk.client_hs_secret, &transcript_sf).unwrap();
        let cfin_msg = encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::Finished,
            body: cfin_data,
        });

        let cfin_ct = aead_encrypt_record(&chk.read, 0, 22, &cfin_msg).unwrap();
        let done_out = machine.feed(&frame_record(23, &cfin_ct)).unwrap();
        assert!(done_out.is_empty());
        assert!(machine.is_complete());
        assert_eq!(machine.resumption_master_secret.as_ref().unwrap().len(), 32);
        let ticket = machine
            .issue_tls13_ticket(
                Tls13NewSessionTicket {
                    lifetime_secs: 60,
                    age_add: 7,
                    nonce: vec![1],
                    ticket: vec![2],
                },
                1_000,
            )
            .unwrap();
        assert_eq!(ticket.psk.len(), 32);

        let server_app = machine.server_app.clone().unwrap();
        let client_server_app = derive_traffic_keys(
            hash,
            &chk.key_schedule
                .server_application_traffic(&transcript_sf)
                .unwrap(),
            16,
            12,
        )
        .unwrap();
        assert_eq!(server_app.key, client_server_app.key);
        let (_, record) = machine
            .issue_tls13_ticket_record(
                Tls13NewSessionTicket {
                    lifetime_secs: 60,
                    age_add: 7,
                    nonce: vec![3],
                    ticket: vec![4],
                },
                1_000,
            )
            .unwrap();
        let (_, ciphertext, _) = take_record(&record).unwrap();
        let (inner_ct, ticket_message) =
            aead_decrypt_record(&client_server_app, 0, &ciphertext).unwrap();
        assert_eq!(inner_ct, 22);
        let (ticket_message, _) = decode_handshake(&ticket_message).unwrap();
        assert_eq!(ticket_message.msg_type, HandshakeType::NewSessionTicket);
        let _ = certificate_verify_tbs;
        let app = b"echo over the record layer";
        let rec = aead_encrypt_record(&server_app, 0, 23, app).unwrap();
        let (ct, recovered) = aead_decrypt_record(&client_server_app, 0, &rec).unwrap();
        assert_eq!(ct, 23);
        assert_eq!(recovered, app);
    }

    #[test]
    fn hello_retry_requests_the_hybrid_group_in_server_preference_order() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let client_hello = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_X25519MLKEM768, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_X25519MLKEM768, GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        let hello_retry = machine.feed(&frame_record(22, &client_hello)).unwrap();
        let (_, hrr, _) = take_record(&hello_retry).unwrap();
        let hrr = decode_server_hello(&decode_handshake(&hrr).unwrap().0.body).unwrap();
        assert!(hrr.is_hello_retry_request());
        assert_eq!(
            hrr.hello_retry_requested_group(),
            Some(GROUP_X25519MLKEM768)
        );
    }

    #[test]
    fn hello_retry_rejects_a_replayed_first_client_hello() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let client_hello = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        let hello_retry = machine.feed(&frame_record(22, &client_hello)).unwrap();
        let (ct, hrr, _) = take_record(&hello_retry).unwrap();
        assert_eq!(ct, 22);
        assert!(decode_server_hello(&decode_handshake(&hrr).unwrap().0.body)
            .unwrap()
            .is_hello_retry_request());

        let err = machine.feed(&frame_record(22, &client_hello)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_a_client_hello_with_trailing_handshake_data() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let mut client_hello = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        client_hello.extend_from_slice(&encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::Finished,
            body: vec![],
        }));
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        let err = machine.feed(&frame_record(22, &client_hello)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("complete ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_a_wrong_group_key_share() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let params = ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let client_hello1 = encode_client_hello(&params).unwrap();
        let replacement_x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let client_hello2 = encode_client_hello(&ClientHelloParams {
            key_shares: &[(GROUP_X25519, replacement_x25519.public_point().to_vec())],
            ..params
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let err = machine.feed(&frame_record(22, &client_hello2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_a_changed_legacy_session_id() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let client_hello1 = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let client_hello2 = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[9u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let err = machine.feed(&frame_record(22, &client_hello2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_a_changed_client_random() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let client_hello1 = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let client_hello2 = encode_client_hello(&ClientHelloParams {
            random: &[9u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let err = machine.feed(&frame_record(22, &client_hello2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_a_changed_supported_groups_extension() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let client_hello1 = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let client_hello2 = encode_client_hello(&ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let err = machine.feed(&frame_record(22, &client_hello2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_an_unsolicited_cookie() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let params = ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let client_hello1 = encode_client_hello(&params).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let client_hello2 = encode_hello_retry_client_hello(
            &params,
            GROUP_SECP256R1,
            p256.public_point(),
            Some(&[0xA5, 0x5A]),
        )
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();

        machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let err = machine.feed(&frame_record(22, &client_hello2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_accepts_the_issued_cookie_on_client_hello_two() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let params = ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let client_hello1 = encode_client_hello(&params).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let cookie = [0xA5, 0x5A];
        let client_hello2 = encode_hello_retry_client_hello(
            &params,
            GROUP_SECP256R1,
            p256.public_point(),
            Some(&cookie),
        )
        .unwrap();
        let server_key = EphemeralEcdh::generate().unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![vec![0xCA, 0xFE]],
            signing_key: server_key.into_private_scalar(),
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap()
        .with_hrr_cookie(cookie.to_vec())
        .unwrap();

        let hello_retry = machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let (_, hrr, _) = take_record(&hello_retry).unwrap();
        let hrr = decode_server_hello(&decode_handshake(&hrr).unwrap().0.body).unwrap();
        assert_eq!(hrr.hello_retry_cookie(), Some(&cookie[..]));
        let flight = machine.feed(&frame_record(22, &client_hello2)).unwrap();
        assert!(!flight.is_empty());
        assert!(!machine.is_complete());
    }

    #[test]
    fn hello_retry_rejects_a_different_issued_cookie() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x25519 = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let params = ClientHelloParams {
            random: &[7u8; 32],
            legacy_session_id: &[8u8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x25519.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let client_hello1 = encode_client_hello(&params).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let client_hello2 = encode_hello_retry_client_hello(
            &params,
            GROUP_SECP256R1,
            p256.public_point(),
            Some(&[0xA5, 0x00]),
        )
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap()
        .with_hrr_cookie(vec![0xA5, 0x5A])
        .unwrap();

        machine.feed(&frame_record(22, &client_hello1)).unwrap();
        let err = machine.feed(&frame_record(22, &client_hello2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
        assert!(!machine.is_complete());
    }

    #[test]
    fn refuses_a_client_hello_that_does_not_offer_tls13() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let ch = encode_client_hello(&ClientHelloParams {
            random: &[7; 32],
            legacy_session_id: &[8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            supported_versions: &[0x0303],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        let err = machine.feed(&frame_record(22, &ch)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message == CLIENT_DID_NOT_OFFER_TLS13)
        );
    }

    #[test]
    fn hello_retry_rejects_a_changed_supported_version() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let p = ClientHelloParams {
            random: &[7; 32],
            legacy_session_id: &[8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let ch1 = encode_client_hello(&p).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let ch2 = encode_client_hello(&ClientHelloParams {
            supported_versions: &[0x0303],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            ..p
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        machine.feed(&frame_record(22, &ch1)).unwrap();
        let err = machine.feed(&frame_record(22, &ch2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
    }

    #[test]
    fn hello_retry_rejects_a_changed_legacy_version() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let p = ClientHelloParams {
            random: &[7; 32],
            legacy_session_id: &[8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let ch1 = encode_client_hello(&p).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let mut ch2 = encode_client_hello(&ClientHelloParams {
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            ..p
        })
        .unwrap();

        ch2[4..6].copy_from_slice(&[0x03, 0x01]);
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        machine.feed(&frame_record(22, &ch1)).unwrap();
        let err = machine.feed(&frame_record(22, &ch2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
    }

    #[test]
    fn hello_retry_rejects_a_changed_cipher_suite_vector() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let p = ClientHelloParams {
            random: &[7; 32],
            legacy_session_id: &[8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let ch1 = encode_client_hello(&p).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let ch2 = encode_client_hello(&ClientHelloParams {
            cipher_suites: &[suite, 0x1302],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            ..p
        })
        .unwrap();
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        machine.feed(&frame_record(22, &ch1)).unwrap();
        let err = machine.feed(&frame_record(22, &ch2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
    }

    #[test]
    fn hello_retry_rejects_a_changed_legacy_compression_method() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let x = crate::driver::ClientEphemeral::generate(GROUP_X25519).unwrap();
        let p = ClientHelloParams {
            random: &[7; 32],
            legacy_session_id: &[8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_X25519, GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_X25519, x.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        };
        let ch1 = encode_client_hello(&p).unwrap();
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let mut ch2 = encode_client_hello(&ClientHelloParams {
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            ..p
        })
        .unwrap();

        let compression_method = 4 + 2 + 32 + 1 + 32 + 2 + 2 + 1;
        ch2[compression_method] = 1;
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        machine.feed(&frame_record(22, &ch1)).unwrap();
        let err = machine.feed(&frame_record(22, &ch2)).unwrap_err();
        assert!(
            matches!(err, TlsError::SignatureFail(message) if message.contains("invalid HelloRetryRequest ClientHello"))
        );
    }

    #[test]
    fn rejects_non_null_legacy_client_hello_compression() {
        let suite = CIPHER_AES_128_GCM_SHA256;
        let p256 = crate::driver::ClientEphemeral::generate(GROUP_SECP256R1).unwrap();
        let mut client_hello = encode_client_hello(&ClientHelloParams {
            random: &[7; 32],
            legacy_session_id: &[8; 32],
            cipher_suites: &[suite],
            server_name: Some("localhost"),
            supported_groups: &[GROUP_SECP256R1],
            signature_algorithms: &[SIG_ECDSA_SECP256R1_SHA256],
            key_shares: &[(GROUP_SECP256R1, p256.public_point().to_vec())],
            supported_versions: &[0x0304],
            alpn: None,
            session_ticket: None,
        })
        .unwrap();
        let compression_method = 4 + 2 + 32 + 1 + 32 + 2 + 2 + 1;
        client_hello[compression_method] = 1;
        let mut machine = ServerHandshakeMachine::new(ServerConfig {
            rsa_key: None,
            cert_chain: vec![],
            signing_key: vec![],
            suites: vec![suite],
            groups: vec![GROUP_SECP256R1],
            alpn_protocols: vec![],
        })
        .unwrap();
        let err = machine.feed(&frame_record(22, &client_hello)).unwrap_err();
        assert!(matches!(err, TlsError::SignatureFail(message) if message.contains("compression")));
        assert!(!machine.is_complete());
    }
}
