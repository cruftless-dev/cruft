use super::*;

const CERT: &str = include_str!("testdata/agent1-cert.pem");
const KEY: &str = include_str!("testdata/agent1-key.pem");
const CA: &str = include_str!("testdata/ca1-cert.pem");
const OTHER_KEY: &str = include_str!("testdata/agent2-key.pem");
const OTHER_CA: &str = include_str!("testdata/ca2-cert.pem");

const PEER: &[u8] = b"127.0.0.1:5555";
const SECRET: &[u8] = b"cookie-secret";

struct Pair {
    client: Session,
    server: Option<Session>,
    server_cfg: ServerConfig,
}

impl Pair {
    fn new(client_cfg: ClientConfig, server_cfg: ServerConfig) -> Self {
        let mut client = Session::client(client_cfg);
        client.start().unwrap();
        Pair {
            client,
            server: None,
            server_cfg,
        }
    }

    fn pump(&mut self, mut tamper: impl FnMut(&mut Vec<u8>)) {
        for _ in 0..64 {
            let mut moved = false;
            while let Some(mut d) = self.client.poll_output() {
                moved = true;
                tamper(&mut d);
                match &mut self.server {
                    Some(s) => s.handle_datagram(&d),
                    None => match listen_check(SECRET, PEER, &d) {
                        ListenOutcome::Reply(hvr) => self.client.handle_datagram(&hvr),
                        ListenOutcome::Accept => {
                            let mut s = Session::server(self.server_cfg.clone());
                            s.handle_datagram(&d);
                            self.server = Some(s);
                        }
                        ListenOutcome::Drop => {}
                    },
                }
            }
            if let Some(s) = &mut self.server {
                while let Some(d) = s.poll_output() {
                    moved = true;
                    self.client.handle_datagram(&d);
                }
            }
            if !moved {
                break;
            }
        }
    }
}

fn events(s: &mut Session) -> Vec<Event> {
    std::iter::from_fn(|| s.poll_event())
        .filter(|e| !matches!(e, Event::Keylog(_)))
        .collect()
}

fn server_cfg() -> ServerConfig {
    ServerConfig::from_pem(CERT, KEY).unwrap()
}

#[test]
fn loopback_handshake_exchange_and_close() {
    let mut p = Pair::new(
        ClientConfig {
            ca_der: rusty_x509::pem_all_to_der(CA),
            reject_unauthorized: true,
            ..Default::default()
        },
        server_cfg(),
    );
    p.pump(|_| {});
    assert!(
        p.client.is_connected(),
        "client events: {:?}",
        events(&mut p.client)
    );
    let server = p.server.as_mut().unwrap();
    assert!(server.is_connected());
    assert!(
        matches!(events(&mut p.client).as_slice(), [Event::HandshakeComplete { protocol, .. }] if protocol == "DTLSv1.2")
    );
    assert!(matches!(
        events(server).as_slice(),
        [Event::HandshakeComplete { .. }]
    ));

    p.client.send(b"hello from client").unwrap();
    p.pump(|_| {});
    let server = p.server.as_mut().unwrap();
    assert_eq!(
        events(server),
        vec![Event::Data(b"hello from client".to_vec())]
    );
    server.send(b"hello from server").unwrap();
    p.pump(|_| {});
    assert_eq!(
        events(&mut p.client),
        vec![Event::Data(b"hello from server".to_vec())]
    );

    p.client.close();
    p.pump(|_| {});
    let server = p.server.as_mut().unwrap();
    assert_eq!(events(server), vec![Event::PeerClosed]);
    assert!(server.is_closed() && p.client.is_closed());
}

#[test]
fn cookie_exchange_precedes_state() {
    let mut client = Session::client(ClientConfig::default());
    client.start().unwrap();
    let ch = client.poll_output().unwrap();
    assert!(matches!(
        listen_check(SECRET, PEER, &ch),
        ListenOutcome::Reply(_)
    ));

    let ListenOutcome::Reply(hvr) = listen_check(SECRET, b"10.0.0.9:1", &ch) else {
        panic!()
    };
    client.handle_datagram(&hvr);
    let ch2 = client.poll_output().unwrap();
    assert!(matches!(
        listen_check(SECRET, PEER, &ch2),
        ListenOutcome::Reply(_)
    ));
    assert_eq!(listen_check(SECRET, PEER, b"garbage"), ListenOutcome::Drop);
}

#[test]
fn tampered_application_record_is_dropped() {
    let mut p = Pair::new(ClientConfig::default(), server_cfg());
    p.pump(|_| {});
    assert!(p.client.is_connected());
    events(&mut p.client);
    events(p.server.as_mut().unwrap());
    p.client.send(b"payload").unwrap();
    p.pump(|d| {
        let n = d.len();
        d[n - 1] ^= 1;
    });
    let server = p.server.as_mut().unwrap();
    assert!(events(server).is_empty());
    assert!(server.is_connected());
}

#[test]
fn untrusted_chain_is_rejected_when_authorizing() {
    let mut p = Pair::new(
        ClientConfig {
            ca_der: rusty_x509::pem_all_to_der(OTHER_CA),
            reject_unauthorized: true,
            ..Default::default()
        },
        server_cfg(),
    );
    p.pump(|_| {});
    assert!(p.client.is_closed());
    assert!(matches!(events(&mut p.client).as_slice(), [Event::Error(m)] if m.contains("verif")));
}

#[test]
fn mismatched_key_is_refused() {
    assert!(ServerConfig::from_pem(CERT, OTHER_KEY).is_err());
    assert!(ServerConfig::from_pem("not a pem", KEY).is_err());
}

#[test]
fn alpn_negotiates_and_mismatch_fails() {
    let mut cfg = server_cfg();
    cfg.alpn = vec![b"coap".to_vec()];
    let mut p = Pair::new(
        ClientConfig {
            alpn: vec![b"h3".to_vec(), b"coap".to_vec()],
            ..Default::default()
        },
        cfg.clone(),
    );
    p.pump(|_| {});
    assert_eq!(p.client.alpn_protocol().as_deref(), Some("coap"));

    let mut q = Pair::new(
        ClientConfig {
            alpn: vec![b"h3".to_vec()],
            ..Default::default()
        },
        cfg,
    );
    q.pump(|_| {});
    assert!(q.client.is_closed());
}

#[test]
fn lost_final_flight_is_retransmitted() {
    let mut p = Pair::new(ClientConfig::default(), server_cfg());

    let mut dropped = 0;
    p.pump(|d| {
        if d.first() == Some(&CT_HANDSHAKE)
            && d.len() > 60
            && dropped == 0
            && d[13] == HT_CLIENT_KEY_EXCHANGE
        {
            dropped += 1;
            d.clear();
        }
    });
    assert!(!p.client.is_connected());
    assert!(p.client.next_timeout_ms().is_some());
    p.client.handle_timeout();
    p.pump(|_| {});
    assert!(p.client.is_connected() && p.server.as_ref().unwrap().is_connected());
}

#[test]
fn verification_outcome_without_rejecting() {
    for (ca, host, code) in [
        (CA, Some("agent1"), None),
        (
            OTHER_CA,
            Some("agent1"),
            Some("UNABLE_TO_GET_ISSUER_CERT_LOCALLY"),
        ),
        (CA, Some("not-agent1"), Some("HOSTNAME_MISMATCH")),
    ] {
        let mut p = Pair::new(
            ClientConfig {
                ca_der: rusty_x509::pem_all_to_der(ca),
                reject_unauthorized: false,
                verify_host: host.map(String::from),
                ..Default::default()
            },
            server_cfg(),
        );
        p.pump(|_| {});
        assert!(p.client.is_connected());
        assert_eq!(p.client.authorization_error(), code);
        assert_eq!(p.client.authorized(), code.is_none());
        let s = p.server.as_ref().unwrap();
        assert!(!s.authorized());
        assert_eq!(s.authorization_error(), Some("UNABLE_TO_GET_ISSUER_CERT"));
    }
}

#[test]
fn exporter_matches_on_both_sides() {
    let mut p = Pair::new(ClientConfig::default(), server_cfg());
    p.pump(|_| {});
    let a = p
        .client
        .export_keying_material(b"EXPORTER-test", None, 60)
        .unwrap();
    let b = p
        .server
        .as_ref()
        .unwrap()
        .export_keying_material(b"EXPORTER-test", None, 60)
        .unwrap();
    assert_eq!(a, b);
    assert_eq!(a.len(), 60);
    let c = p
        .client
        .export_keying_material(b"EXPORTER-test", Some(b"ctx"), 60)
        .unwrap();
    assert_ne!(a, c);
}

#[test]
fn cipher_list_admission() {
    assert!(cipher_list_admits("ECDHE-RSA-AES128-GCM-SHA256"));
    assert!(cipher_list_admits("HIGH:!aNULL"));
    assert!(!cipher_list_admits("THIS-IS-NOT-A-CIPHER"));
}

#[test]
fn server_sees_offered_servername() {
    let mut p = Pair::new(
        ClientConfig {
            server_name: Some("agent1".into()),
            ..Default::default()
        },
        server_cfg(),
    );
    p.pump(|_| {});
    assert_eq!(
        p.server.as_ref().unwrap().peer_server_name(),
        Some("agent1")
    );
}

fn client_with_cert(ca: &str, reject: bool) -> ClientConfig {
    let (chain, n, d) = load_rsa_credentials(CERT, KEY).unwrap();
    ClientConfig {
        cert_chain_der: complete_chain(chain, &rusty_x509::pem_all_to_der(CA)),
        rsa_n: n,
        rsa_d: d,
        ca_der: rusty_x509::pem_all_to_der(ca),
        reject_unauthorized: reject,
        ..Default::default()
    }
}

fn requesting_server(ca: &str, reject: bool) -> ServerConfig {
    let mut cfg = server_cfg();
    cfg.request_cert = true;
    cfg.reject_unauthorized = reject;
    cfg.ca_der = rusty_x509::pem_all_to_der(ca);
    cfg
}

#[test]
fn mutual_authentication_outcomes() {

    let mut p = Pair::new(client_with_cert(CA, false), requesting_server(CA, false));
    p.pump(|_| {});
    let s = p.server.as_ref().unwrap();
    assert!(
        s.is_connected() && s.authorized(),
        "{:?}",
        s.authorization_error()
    );
    assert_eq!(s.peer_certificate_chain().len(), 2);

    let mut p = Pair::new(
        client_with_cert(CA, false),
        requesting_server(OTHER_CA, false),
    );
    p.pump(|_| {});
    let s = p.server.as_ref().unwrap();
    assert!(s.is_connected());
    assert_eq!(s.authorization_error(), Some("SELF_SIGNED_CERT_IN_CHAIN"));

    let mut p = Pair::new(ClientConfig::default(), requesting_server(CA, false));
    p.pump(|_| {});
    let s = p.server.as_ref().unwrap();
    assert!(s.is_connected());
    assert_eq!(s.authorization_error(), Some("UNABLE_TO_GET_ISSUER_CERT"));
}

#[test]
fn enforced_client_certificate_failures_alert() {
    let mut p = Pair::new(ClientConfig::default(), requesting_server(CA, true));
    p.pump(|_| {});
    assert!(
        matches!(events(&mut p.client).as_slice(), [Event::Error(m)] if m.contains("handshake failure"))
    );
    let mut p = Pair::new(
        client_with_cert(CA, false),
        requesting_server(OTHER_CA, true),
    );
    p.pump(|_| {});
    assert!(
        matches!(events(&mut p.client).as_slice(), [Event::Error(m)] if m.contains("unknown ca"))
    );
}

#[test]
fn record_limit_not_mtu_bounds_send() {
    let mut p = Pair::new(
        ClientConfig {
            mtu: 1200,
            ..Default::default()
        },
        server_cfg(),
    );
    p.pump(|_| {});
    events(&mut p.client);
    events(p.server.as_mut().unwrap());
    p.client.send(&vec![0x61; 4000]).unwrap();
    p.client.send(&vec![0x61; MAX_RECORD_PLAINTEXT]).unwrap();
    assert!(p
        .client
        .send(&vec![0x61; MAX_RECORD_PLAINTEXT + 1])
        .is_err());
    p.pump(|_| {});
    let got: Vec<usize> = events(p.server.as_mut().unwrap())
        .into_iter()
        .filter_map(|e| match e {
            Event::Data(d) => Some(d.len()),
            _ => None,
        })
        .collect();
    assert_eq!(got, vec![4000, MAX_RECORD_PLAINTEXT]);
}

#[test]
fn p256_group_negotiates() {
    let mut cfg = server_cfg();
    cfg.groups = parse_curve_list("P-256").unwrap();
    let mut p = Pair::new(
        ClientConfig {
            groups: parse_curve_list("prime256v1").unwrap(),
            ..Default::default()
        },
        cfg,
    );
    p.pump(|_| {});
    assert!(p.client.is_connected() && p.server.as_ref().unwrap().is_connected());

    let mut cfg = server_cfg();
    cfg.groups = parse_curve_list("P-256").unwrap();
    let mut q = Pair::new(
        ClientConfig {
            groups: parse_curve_list("X25519").unwrap(),
            ..Default::default()
        },
        cfg,
    );
    q.pump(|_| {});
    assert!(q.client.is_closed());
    assert!(parse_curve_list("not-a-curve").is_none());
    assert_eq!(parse_curve_list("auto").unwrap(), DEFAULT_GROUPS.to_vec());
}

fn bytes_moved(p: &mut Pair) -> usize {
    let mut total = 0;
    for _ in 0..64 {
        let mut moved = false;
        while let Some(d) = p.client.poll_output() {
            moved = true;
            total += d.len();
            match &mut p.server {
                Some(s) => s.handle_datagram(&d),
                None => match listen_check(SECRET, PEER, &d) {
                    ListenOutcome::Reply(h) => {
                        total += h.len();
                        p.client.handle_datagram(&h)
                    }
                    ListenOutcome::Accept => {
                        let mut s = Session::server(p.server_cfg.clone());
                        s.handle_datagram(&d);
                        p.server = Some(s);
                    }
                    ListenOutcome::Drop => {}
                },
            }
        }
        if let Some(s) = &mut p.server {
            while let Some(d) = s.poll_output() {
                moved = true;
                total += d.len();
                p.client.handle_datagram(&d);
            }
        }
        if !moved {
            break;
        }
    }
    total
}

#[test]
fn ticket_resumption_is_abbreviated() {
    let cfg = server_cfg();
    let mut first = Pair::new(ClientConfig::default(), cfg.clone());
    let full = bytes_moved(&mut first);
    assert!(first.client.is_connected() && !first.client.resumed());
    let blob = first.client.session_state().expect("ticket issued");
    assert!(session_blob_is_valid(&blob));
    let mut second = Pair::new(
        ClientConfig {
            resume: Some(blob),
            ..Default::default()
        },
        cfg.clone(),
    );
    let short = bytes_moved(&mut second);
    assert!(
        second.client.is_connected(),
        "{:?}",
        events(&mut second.client)
    );
    assert!(second.client.resumed() && second.server.as_ref().unwrap().resumed());
    assert!(short < full / 2, "resumed {short} vs full {full}");

    events(&mut second.client);
    events(second.server.as_mut().unwrap());
    second.client.send(b"again").unwrap();
    second.pump(|_| {});
    assert_eq!(
        events(second.server.as_mut().unwrap()),
        vec![Event::Data(b"again".to_vec())]
    );
    assert!(second.client.session_state().is_some());
}

#[test]
fn stale_ticket_falls_back_and_shared_keys_resume() {
    let mut first = Pair::new(ClientConfig::default(), server_cfg());
    first.pump(|_| {});
    let blob = first.client.session_state().unwrap();

    let mut stale = Pair::new(
        ClientConfig {
            resume: Some(blob.clone()),
            ..Default::default()
        },
        server_cfg(),
    );
    stale.pump(|_| {});
    assert!(stale.client.is_connected() && !stale.client.resumed());

    let a = server_cfg();
    let mut b = server_cfg();
    b.ticket_keys = a.ticket_keys;
    let mut one = Pair::new(ClientConfig::default(), a);
    one.pump(|_| {});
    let blob = one.client.session_state().unwrap();
    let mut two = Pair::new(
        ClientConfig {
            resume: Some(blob),
            ..Default::default()
        },
        b,
    );
    two.pump(|_| {});
    assert!(two.client.resumed());
}

#[test]
fn resumption_carries_verification_outcome() {

    let mut first = Pair::new(ClientConfig::default(), server_cfg());
    first.pump(|_| {});
    assert!(first.client.authorization_error().is_some());
    let blob = first.client.session_state().unwrap();
    let cfg = first.server_cfg.clone();
    let mut second = Pair::new(
        ClientConfig {
            resume: Some(blob),
            reject_unauthorized: true,
            ..Default::default()
        },
        cfg,
    );
    second.pump(|_| {});
    assert!(
        matches!(events(&mut second.client).as_slice(), [Event::Error(m)] if m.contains("Peer certificate verification failed"))
    );

    let cfg = server_cfg();
    let auth = || ClientConfig {
        ca_der: rusty_x509::pem_all_to_der(CA),
        reject_unauthorized: true,
        verify_host: Some("agent1".into()),
        ..Default::default()
    };
    let mut a = Pair::new(auth(), cfg.clone());
    a.pump(|_| {});
    assert!(a.client.authorized());
    let blob = a.client.session_state().unwrap();
    let mut b = Pair::new(
        ClientConfig {
            resume: Some(blob),
            ..auth()
        },
        cfg,
    );
    b.pump(|_| {});
    assert!(b.client.resumed() && b.client.authorized());
    assert!(!b.client.peer_certificate_chain().is_empty());
}

#[test]
fn refused_config_alerts_and_sni_is_readable() {
    let mut cfg = server_cfg();
    cfg.refuse = Some("unrecognized name: no SNI identity".into());
    let mut p = Pair::new(
        ClientConfig {
            server_name: Some("x.example".into()),
            ..Default::default()
        },
        cfg,
    );
    p.pump(|_| {});
    assert!(
        matches!(events(&mut p.client).as_slice(), [Event::Error(m)] if m.contains("unrecognized name"))
    );
    let mut c = Session::client(ClientConfig {
        server_name: Some("named.example".into()),
        ..Default::default()
    });
    c.start().unwrap();
    let ch = c.poll_output().unwrap();
    assert_eq!(
        client_hello_server_name(&ch).as_deref(),
        Some("named.example")
    );
    let mut n = Session::client(ClientConfig::default());
    n.start().unwrap();
    assert_eq!(client_hello_server_name(&n.poll_output().unwrap()), None);
}

#[test]
fn srtp_profile_negotiates() {
    let mut cfg = server_cfg();
    cfg.srtp_profiles =
        parse_srtp_profiles("SRTP_AEAD_AES_128_GCM:SRTP_AES128_CM_SHA1_80").unwrap();
    let mut p = Pair::new(
        ClientConfig {
            srtp_profiles: parse_srtp_profiles("SRTP_AES128_CM_SHA1_80:SRTP_AEAD_AES_128_GCM")
                .unwrap(),
            ..Default::default()
        },
        cfg,
    );
    p.pump(|_| {});
    assert_eq!(p.client.srtp_profile(), Some("SRTP_AEAD_AES_128_GCM"));
    assert_eq!(
        p.server.as_ref().unwrap().srtp_profile(),
        Some("SRTP_AEAD_AES_128_GCM")
    );
    let a = p
        .client
        .export_keying_material(b"EXTRACTOR-dtls_srtp", None, 60)
        .unwrap();
    assert_eq!(
        a,
        p.server
            .as_ref()
            .unwrap()
            .export_keying_material(b"EXTRACTOR-dtls_srtp", None, 60)
            .unwrap()
    );
    assert!(parse_srtp_profiles("NOT_A_PROFILE").is_none());

    let mut q = Pair::new(ClientConfig::default(), server_cfg());
    q.pump(|_| {});
    assert_eq!(q.client.srtp_profile(), None);
}

fn pump_psk(
    p: &mut Pair,
    resolve: &dyn Fn(Option<String>) -> Option<Vec<u8>>,
    client_psk: &dyn Fn(Option<String>) -> Option<(Vec<u8>, Vec<u8>)>,
) {
    for _ in 0..64 {
        p.pump(|_| {});
        let mut acted = false;
        if let Some(s) = &mut p.server {
            let evs: Vec<Event> = std::iter::from_fn(|| s.poll_event()).collect();
            for e in &evs {
                if let Event::PskNeeded { identity } = e {
                    s.provide_server_psk(resolve(identity.clone()));
                    acted = true;
                }
            }
            for e in evs
                .into_iter()
                .filter(|e| !matches!(e, Event::PskNeeded { .. }))
            {

                let _ = e;
            }
        }
        let cevs: Vec<Event> = std::iter::from_fn(|| p.client.poll_event()).collect();
        for e in &cevs {
            if let Event::PskNeeded { identity } = e {
                p.client.provide_client_psk(client_psk(identity.clone()));
                acted = true;
            }
        }
        if !acted && p.client.poll_output().is_none() {
            break;
        }
    }
    p.pump(|_| {});
}

fn psk_server(hint: Option<&str>, suites: &[u16]) -> ServerConfig {
    let mut cfg = ServerConfig::psk_only().unwrap();
    cfg.psk_hint = hint.map(|h| h.as_bytes().to_vec());
    cfg.suites = suites.to_vec();
    cfg
}

const PSK_KEY: &[u8] = b"0123456789abcdef";

#[test]
fn psk_default_suite_is_ecdhe_psk() {
    let mut p = Pair::new(
        ClientConfig {
            psk: Some((b"device-42".to_vec(), PSK_KEY.to_vec())),
            ..Default::default()
        },
        psk_server(None, &[]),
    );
    pump_psk(
        &mut p,
        &|id| (id.as_deref() == Some("device-42")).then(|| PSK_KEY.to_vec()),
        &|_| None,
    );
    assert!(
        p.client.is_connected(),
        "{:?}",
        std::iter::from_fn(|| p.client.poll_event()).collect::<Vec<_>>()
    );
    assert_eq!(
        p.client.cipher_standard_name(),
        "TLS_ECDHE_PSK_WITH_AES_128_GCM_SHA256"
    );
    assert!(p.client.authorized() && p.server.as_ref().unwrap().authorized());
    p.client.send(b"over psk").unwrap();
    p.pump(|_| {});
    let got: Vec<Event> = std::iter::from_fn(|| p.server.as_mut().unwrap().poll_event()).collect();
    assert!(got.contains(&Event::Data(b"over psk".to_vec())), "{got:?}");
}

#[test]
fn psk_ccm8_suite_under_ciphers() {
    let suites = parse_cipher_list("PSK-AES128-CCM8@SECLEVEL=0").unwrap();
    assert_eq!(suites, vec![SUITE_PSK_AES128_CCM8]);
    let mut p = Pair::new(
        ClientConfig {
            psk: Some((b"device-42".to_vec(), PSK_KEY.to_vec())),
            suites: suites.clone(),
            ..Default::default()
        },
        psk_server(None, &suites),
    );
    pump_psk(&mut p, &|_| Some(PSK_KEY.to_vec()), &|_| None);
    assert!(p.client.is_connected());
    assert_eq!(
        p.client.cipher_standard_name(),
        "TLS_PSK_WITH_AES_128_CCM_8"
    );
    p.client.send(b"ccm8 record").unwrap();
    p.pump(|_| {});
    let got: Vec<Event> = std::iter::from_fn(|| p.server.as_mut().unwrap().poll_event()).collect();
    assert!(
        got.contains(&Event::Data(b"ccm8 record".to_vec())),
        "{got:?}"
    );
}

#[test]
fn psk_unknown_identity_alerts_and_wrong_key_stalls() {
    let mut p = Pair::new(
        ClientConfig {
            psk: Some((b"unknown".to_vec(), PSK_KEY.to_vec())),
            ..Default::default()
        },
        psk_server(None, &[]),
    );
    pump_psk(&mut p, &|_| None, &|_| None);
    assert!(p.client.is_closed());
    let mut q = Pair::new(
        ClientConfig {
            psk: Some((b"device-42".to_vec(), b"fedcba9876543210".to_vec())),
            ..Default::default()
        },
        psk_server(None, &[]),
    );
    pump_psk(&mut q, &|_| Some(PSK_KEY.to_vec()), &|_| None);

    assert!(!q.client.is_connected() && !q.client.is_closed());
}

#[test]
fn psk_client_callback_sees_hint() {
    let seen = std::cell::RefCell::new(None);
    let mut p = Pair::new(
        ClientConfig {
            psk_callback: true,
            ..Default::default()
        },
        psk_server(Some("example.com"), &[]),
    );
    pump_psk(&mut p, &|_| Some(PSK_KEY.to_vec()), &|hint| {
        *seen.borrow_mut() = hint;
        Some((b"device-42".to_vec(), PSK_KEY.to_vec()))
    });
    assert!(p.client.is_connected());
    assert_eq!(seen.borrow().as_deref(), Some("example.com"));
}

#[test]
fn mixed_server_serves_psk_and_certificate_clients() {
    let mut cfg = server_cfg();
    cfg.psk = true;
    let mut a = Pair::new(
        ClientConfig {
            psk: Some((b"d".to_vec(), PSK_KEY.to_vec())),
            ..Default::default()
        },
        cfg.clone(),
    );
    pump_psk(&mut a, &|_| Some(PSK_KEY.to_vec()), &|_| None);
    assert!(a.client.cipher_standard_name().contains("_PSK_"));
    let mut b = Pair::new(ClientConfig::default(), cfg);
    b.pump(|_| {});
    assert!(b.client.is_connected());
    assert!(!b.client.cipher_standard_name().contains("_PSK_"));
}

#[test]
fn keylog_line_matches_on_both_sides() {
    let mut p = Pair::new(ClientConfig::default(), server_cfg());
    let mut lines = (Vec::new(), Vec::new());
    p.pump(|_| {});
    for e in std::iter::from_fn(|| p.client.poll_event()) {
        if let Event::Keylog(l) = e {
            lines.0.push(l)
        }
    }
    for e in std::iter::from_fn(|| p.server.as_mut().unwrap().poll_event()) {
        if let Event::Keylog(l) = e {
            lines.1.push(l)
        }
    }
    assert_eq!(lines.0.len(), 1);
    assert_eq!(lines.0, lines.1);
    let parts: Vec<&str> = lines.0[0].split(' ').collect();
    assert_eq!(
        (parts[0], parts[1].len(), parts[2].len()),
        ("CLIENT_RANDOM", 64, 96)
    );
}
