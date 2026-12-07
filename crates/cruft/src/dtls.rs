
use std::cell::RefCell;
use std::collections::HashMap;

use rusty_dtls::{ClientConfig, Event, ListenOutcome, ServerConfig, Session};
use rusty_js_runtime::value::JsString;
use rusty_js_runtime::{Runtime, RuntimeError, Value};

const DTLS_JS: &str = include_str!("dtls.js");

static EXPERIMENTAL_DTLS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn admit_experimental_dtls() {
    EXPERIMENTAL_DTLS.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn refuse_experimental_dtls() {
    EXPERIMENTAL_DTLS.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn experimental_dtls_enabled() -> bool {
    EXPERIMENTAL_DTLS.load(std::sync::atomic::Ordering::Relaxed)
}

pub const DTLS_SUBSTRATE_AVAILABLE: bool = true;

struct Registry {
    next: u32,
    sessions: HashMap<u32, Session>,
    configs: HashMap<u32, ServerConfig>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry {
        next: 1,
        sessions: HashMap::new(),
        configs: HashMap::new(),
    });
}

fn alloc_id() -> u32 {
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        let id = r.next;
        r.next += 1;
        id
    })
}

fn sval(s: &str) -> Value {
    Value::String(std::rc::Rc::new(JsString::from(s)))
}

fn coded_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
        .map(|id| {
            rt.object_set(id, "code".into(), sval(code));
            Value::Object(id)
        })
        .unwrap_or_else(|| sval(message));
    RuntimeError::Thrown(error)
}

fn bytes_of(rt: &mut Runtime, v: &Value) -> Vec<u8> {
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) => {
            let len = match rt.object_get(*id, "length") {
                Value::Number(n) if n >= 0.0 => n as usize,
                _ => 0,
            };
            (0..len)
                .map(|i| match rt.object_get(*id, &i.to_string()) {
                    Value::Number(n) => n as u8,
                    _ => 0,
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

fn string_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn array_values(rt: &mut Runtime, v: &Value) -> Vec<Value> {
    let Value::Object(id) = v else {
        return Vec::new();
    };
    let len = match rt.object_get(*id, "length") {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => 0,
    };
    (0..len)
        .map(|i| rt.object_get(*id, &i.to_string()))
        .collect()
}

fn session_id(args: &[Value]) -> u32 {
    match args.first() {
        Some(Value::Number(n)) => *n as u32,
        _ => 0,
    }
}

fn with_session<R>(id: u32, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    REGISTRY.with(|r| r.borrow_mut().sessions.get_mut(&id).map(f))
}

fn drain(rt: &mut Runtime, id: u32) -> Result<Value, RuntimeError> {
    let collected = with_session(id, |s| {
        let out: Vec<Vec<u8>> = std::iter::from_fn(|| s.poll_output()).collect();
        let events: Vec<Event> = std::iter::from_fn(|| s.poll_event()).collect();
        (
            out,
            events,
            s.next_timeout_ms(),
            s.is_connected(),
            s.is_closed(),
            s.alpn_protocol(),
        )
    });
    let Some((out, events, timeout, connected, closed, alpn)) = collected else {
        return Ok(Value::Undefined);
    };
    let result = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
    let out_arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    for (i, d) in out.iter().enumerate() {
        let b = crate::net::net_buffer_from_bytes(rt, d);
        rt.object_set(out_arr, i.to_string(), b);
    }
    rt.object_set(out_arr, "length".into(), Value::Number(out.len() as f64));
    rt.object_set(result, "out".into(), Value::Object(out_arr));
    let ev_arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    for (i, e) in events.iter().enumerate() {
        let o = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        match e {
            Event::HandshakeComplete {
                protocol,
                cipher,
                alpn,
            } => {
                rt.object_set(o, "type".into(), sval("handshake"));
                rt.object_set(o, "protocol".into(), sval(protocol));
                rt.object_set(o, "cipher".into(), sval(cipher));
                rt.object_set(
                    o,
                    "alpn".into(),
                    alpn.as_deref().map(sval).unwrap_or(Value::Undefined),
                );
            }
            Event::Data(d) => {
                rt.object_set(o, "type".into(), sval("data"));
                let b = crate::net::net_buffer_from_bytes(rt, d);
                rt.object_set(o, "data".into(), b);
            }
            Event::PeerClosed => rt.object_set(o, "type".into(), sval("peerclose")),
            Event::Keylog(line) => {
                rt.object_set(o, "type".into(), sval("keylog"));
                rt.object_set(o, "line".into(), sval(line));
            }
            Event::PskNeeded { identity } => {
                rt.object_set(o, "type".into(), sval("psk"));
                rt.object_set(
                    o,
                    "identity".into(),
                    identity.as_deref().map(sval).unwrap_or(Value::Undefined),
                );
            }
            Event::Error(m) => {
                rt.object_set(o, "type".into(), sval("error"));
                rt.object_set(o, "message".into(), sval(m));
            }
        }
        rt.object_set(ev_arr, i.to_string(), Value::Object(o));
    }
    rt.object_set(ev_arr, "length".into(), Value::Number(events.len() as f64));
    rt.object_set(result, "events".into(), Value::Object(ev_arr));
    rt.object_set(
        result,
        "timeoutMs".into(),
        timeout
            .map(|t| Value::Number(t as f64))
            .unwrap_or(Value::Null),
    );
    rt.object_set(result, "connected".into(), Value::Boolean(connected));
    rt.object_set(result, "closed".into(), Value::Boolean(closed));
    rt.object_set(
        result,
        "alpn".into(),
        alpn.as_deref().map(sval).unwrap_or(Value::Undefined),
    );
    Ok(Value::Object(result))
}

fn alpn_list(rt: &mut Runtime, v: &Value) -> Vec<Vec<u8>> {
    array_values(rt, v)
        .into_iter()
        .filter_map(|p| string_of(&p).map(|s| s.into_bytes()))
        .collect()
}

fn install_native(rt: &mut Runtime) -> rusty_js_runtime::value::ObjectRef {
    use crate::register::make_callable;
    let native = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());

    let f = make_callable(rt, "serverConfig", |rt, args| {
        let cert = string_of(&arg(args, 0)).unwrap_or_default();
        let key = string_of(&arg(args, 1)).unwrap_or_default();
        let psk_enabled = match arg(args, 4) {
            Value::Object(o) => matches!(rt.object_get(o, "psk"), Value::Boolean(true)),
            _ => false,
        };

        let built = if cert.is_empty() && key.is_empty() && psk_enabled {
            ServerConfig::psk_only()
        } else {
            ServerConfig::from_pem(&cert, &key)
        };
        let mut cfg = match built {
            Ok(c) => c,
            Err(e) => {
                let msg = e.to_string();
                let code = if msg.contains("key values mismatch") {
                    "ERR_OSSL_X509_KEY_VALUES_MISMATCH"
                } else {
                    "ERR_OSSL_PEM_NO_START_LINE"
                };
                return Err(coded_error(rt, code, &msg));
            }
        };
        cfg.alpn = alpn_list(rt, &arg(args, 2));
        if let Value::Number(m) = arg(args, 3) {
            cfg.mtu = m as usize;
        }

        if let Value::Object(o) = arg(args, 4) {
            cfg.psk = psk_enabled;
            if let Some(h) = string_of(&rt.object_get(o, "pskIdentityHint")) {
                cfg.psk_hint = Some(h.into_bytes());
            }
            if let Some(c) = string_of(&rt.object_get(o, "ciphers")) {
                cfg.suites = rusty_dtls::parse_cipher_list(&c).unwrap_or_default();
            }
            cfg.request_cert = matches!(rt.object_get(o, "requestCert"), Value::Boolean(true));
            if let Some(curves) = string_of(&rt.object_get(o, "ecdhCurve")) {
                cfg.groups = rusty_dtls::parse_curve_list(&curves).unwrap_or_default();
            }
            if let Some(list) = string_of(&rt.object_get(o, "srtp")) {
                cfg.srtp_profiles = rusty_dtls::parse_srtp_profiles(&list).unwrap_or_default();
            }
            let tk = rt.object_get(o, "ticketKeys");
            if !matches!(tk, Value::Undefined) {
                let bytes = bytes_of(rt, &tk);
                if bytes.len() == rusty_dtls::TICKET_KEYS_LEN {
                    cfg.ticket_keys.copy_from_slice(&bytes);
                }
            }
            cfg.reject_unauthorized = !matches!(
                rt.object_get(o, "rejectUnauthorized"),
                Value::Boolean(false)
            );
            let ca = rt.object_get(o, "ca");
            for pem in array_values(rt, &ca) {
                if let Some(p) = string_of(&pem) {
                    cfg.ca_der.extend(rusty_x509::pem_all_to_der(&p));
                }
            }
        }

        cfg.cert_chain_der =
            rusty_dtls::complete_chain(std::mem::take(&mut cfg.cert_chain_der), &cfg.ca_der);
        let id = alloc_id();
        REGISTRY.with(|r| r.borrow_mut().configs.insert(id, cfg));
        Ok(Value::Number(id as f64))
    });
    rt.object_set(native, "serverConfig".into(), Value::Object(f));

    let f = make_callable(rt, "listenCheck", |rt, args| {
        let secret = bytes_of(rt, &arg(args, 0));
        let peer = string_of(&arg(args, 1)).unwrap_or_default();
        let datagram = bytes_of(rt, &arg(args, 2));
        Ok(
            match rusty_dtls::listen_check(&secret, peer.as_bytes(), &datagram) {
                ListenOutcome::Reply(hvr) => crate::net::net_buffer_from_bytes(rt, &hvr),
                ListenOutcome::Accept => sval("accept"),
                ListenOutcome::Drop => sval("drop"),
            },
        )
    });
    rt.object_set(native, "listenCheck".into(), Value::Object(f));

    let f = make_callable(rt, "newServer", |_rt, args| {
        let cfg_id = session_id(args);
        let Some(cfg) = REGISTRY.with(|r| r.borrow().configs.get(&cfg_id).cloned()) else {
            return Ok(Value::Undefined);
        };
        let id = alloc_id();
        REGISTRY.with(|r| r.borrow_mut().sessions.insert(id, Session::server(cfg)));
        Ok(Value::Number(id as f64))
    });
    rt.object_set(native, "newServer".into(), Value::Object(f));

    let f = make_callable(rt, "newClient", |rt, args| {
        let opts = arg(args, 0);
        let mut cfg = ClientConfig::default();
        if let Value::Object(o) = opts {
            cfg.server_name = string_of(&rt.object_get(o, "servername"));
            let alpn = rt.object_get(o, "alpn");
            cfg.alpn = alpn_list(rt, &alpn);
            let ca = rt.object_get(o, "ca");
            for pem in array_values(rt, &ca) {
                if let Some(p) = string_of(&pem) {
                    cfg.ca_der.extend(rusty_x509::pem_all_to_der(&p));
                }
            }
            cfg.reject_unauthorized = !matches!(
                rt.object_get(o, "rejectUnauthorized"),
                Value::Boolean(false)
            );
            cfg.verify_host = string_of(&rt.object_get(o, "verifyHost"));
            if let Some(c) = string_of(&rt.object_get(o, "ciphers")) {
                cfg.suites = rusty_dtls::parse_cipher_list(&c).unwrap_or_default();
            }
            cfg.psk_callback = matches!(rt.object_get(o, "pskCallback"), Value::Boolean(true));
            let psk_key = rt.object_get(o, "pskKey");
            if !matches!(psk_key, Value::Undefined) {
                let identity = string_of(&rt.object_get(o, "pskIdentity")).unwrap_or_default();
                cfg.psk = Some((identity.into_bytes(), bytes_of(rt, &psk_key)));
            }
            if let Some(curves) = string_of(&rt.object_get(o, "ecdhCurve")) {
                cfg.groups = rusty_dtls::parse_curve_list(&curves).unwrap_or_default();
            }
            if let Some(list) = string_of(&rt.object_get(o, "srtp")) {
                cfg.srtp_profiles = rusty_dtls::parse_srtp_profiles(&list).unwrap_or_default();
            }
            let session = rt.object_get(o, "session");
            if !matches!(session, Value::Undefined) {
                cfg.resume = Some(bytes_of(rt, &session));
            }
            let cert = string_of(&rt.object_get(o, "cert"));
            let key = string_of(&rt.object_get(o, "key"));
            if let (Some(cert), Some(key)) = (cert, key) {
                match rusty_dtls::load_rsa_credentials(&cert, &key) {
                    Ok((chain, n, d)) => {
                        cfg.cert_chain_der = rusty_dtls::complete_chain(chain, &cfg.ca_der);
                        cfg.rsa_n = n;
                        cfg.rsa_d = d;
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        let code = if msg.contains("key values mismatch") {
                            "ERR_OSSL_X509_KEY_VALUES_MISMATCH"
                        } else {
                            "ERR_OSSL_PEM_NO_START_LINE"
                        };
                        return Err(coded_error(rt, code, &msg));
                    }
                }
            }
            if let Value::Number(m) = rt.object_get(o, "mtu") {
                cfg.mtu = m as usize;
            }
        }
        let mut s = Session::client(cfg);
        let _ = s.start();
        let id = alloc_id();
        REGISTRY.with(|r| r.borrow_mut().sessions.insert(id, s));
        Ok(Value::Number(id as f64))
    });
    rt.object_set(native, "newClient".into(), Value::Object(f));

    let f = make_callable(rt, "input", |rt, args| {
        let id = session_id(args);
        let datagram = bytes_of(rt, &arg(args, 1));
        with_session(id, |s| s.handle_datagram(&datagram));
        Ok(Value::Undefined)
    });
    rt.object_set(native, "input".into(), Value::Object(f));

    let f = make_callable(rt, "send", |rt, args| {
        let id = session_id(args);
        let data = bytes_of(rt, &arg(args, 1));
        match with_session(id, |s| s.send(&data)) {
            Some(Ok(())) => Ok(Value::Undefined),
            Some(Err(e)) => Err(coded_error(rt, "ERR_INVALID_STATE", &e.to_string())),
            None => Err(coded_error(
                rt,
                "ERR_INVALID_STATE",
                "DTLS session is closed",
            )),
        }
    });
    rt.object_set(native, "send".into(), Value::Object(f));

    let f = make_callable(rt, "timeout", |_rt, args| {
        with_session(session_id(args), |s| s.handle_timeout());
        Ok(Value::Undefined)
    });
    rt.object_set(native, "timeout".into(), Value::Object(f));

    let f = make_callable(rt, "close", |_rt, args| {
        with_session(session_id(args), |s| s.close());
        Ok(Value::Undefined)
    });
    rt.object_set(native, "close".into(), Value::Object(f));

    let f = make_callable(rt, "info", |rt, args| {
        let id = session_id(args);
        let Some((authorized, error, cipher, peer, servername, resumed, state, srtp)) =
            with_session(id, |s| {
                (
                    s.authorized(),
                    s.authorization_error(),
                    (s.cipher_name(), s.cipher_standard_name()),
                    s.peer_certificate_chain().to_vec(),
                    s.peer_server_name().map(String::from),
                    s.resumed(),
                    s.session_state(),
                    s.srtp_profile(),
                )
            })
        else {
            return Ok(Value::Undefined);
        };
        let o = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        rt.object_set(o, "authorized".into(), Value::Boolean(authorized));
        rt.object_set(
            o,
            "authorizationError".into(),
            error.map(sval).unwrap_or(Value::Undefined),
        );
        rt.object_set(o, "cipher".into(), sval(cipher.0));
        rt.object_set(o, "cipherStandard".into(), sval(cipher.1));

        let peer_value = match peer.first() {
            Some(der) => crate::net::net_buffer_from_bytes(rt, der),
            None => Value::Undefined,
        };
        rt.object_set(o, "peerCertificateDer".into(), peer_value);
        let chain_arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        for (i, der) in peer.iter().enumerate() {
            let b = crate::net::net_buffer_from_bytes(rt, der);
            rt.object_set(chain_arr, i.to_string(), b);
        }
        rt.object_set(chain_arr, "length".into(), Value::Number(peer.len() as f64));
        rt.object_set(
            o,
            "peerCertificateChainDer".into(),
            Value::Object(chain_arr),
        );
        rt.object_set(
            o,
            "servername".into(),
            servername.as_deref().map(sval).unwrap_or(Value::Undefined),
        );
        rt.object_set(o, "resumed".into(), Value::Boolean(resumed));
        rt.object_set(
            o,
            "srtpProfile".into(),
            srtp.map(sval).unwrap_or(Value::Undefined),
        );
        let state_value = match state {
            Some(b) => crate::net::net_buffer_from_bytes(rt, &b),
            None => Value::Undefined,
        };
        rt.object_set(o, "session".into(), state_value);
        Ok(Value::Object(o))
    });
    rt.object_set(native, "info".into(), Value::Object(f));

    let f = make_callable(rt, "exportKeyingMaterial", |rt, args| {
        let id = session_id(args);
        let len = match arg(args, 1) {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        let label = string_of(&arg(args, 2)).unwrap_or_default();
        let context = match arg(args, 3) {
            Value::Undefined => None,
            v => Some(bytes_of(rt, &v)),
        };
        match with_session(id, |s| {
            s.export_keying_material(label.as_bytes(), context.as_deref(), len)
        }) {
            Some(Ok(bytes)) => Ok(crate::net::net_buffer_from_bytes(rt, &bytes)),
            _ => Err(coded_error(
                rt,
                "ERR_INVALID_STATE",
                "DTLS session is not established",
            )),
        }
    });
    rt.object_set(native, "exportKeyingMaterial".into(), Value::Object(f));

    let f = make_callable(rt, "clientHelloServerName", |rt, args| {
        let d = bytes_of(rt, &arg(args, 0));
        Ok(rusty_dtls::client_hello_server_name(&d)
            .as_deref()
            .map(sval)
            .unwrap_or(Value::Undefined))
    });
    rt.object_set(native, "clientHelloServerName".into(), Value::Object(f));

    let f = make_callable(rt, "identityConfig", |rt, args| {
        let base_id = session_id(args);
        let Some(mut cfg) = REGISTRY.with(|r| r.borrow().configs.get(&base_id).cloned()) else {
            return Ok(Value::Undefined);
        };
        if let Value::Object(o) = arg(args, 1) {
            if let Some(reason) = string_of(&rt.object_get(o, "refuse")) {
                cfg.refuse = Some(reason);
            } else {
                let cert = string_of(&rt.object_get(o, "cert")).unwrap_or_default();
                let key = string_of(&rt.object_get(o, "key")).unwrap_or_default();
                match rusty_dtls::load_rsa_credentials(&cert, &key) {
                    Ok((chain, n, d)) => {
                        let ca_value = rt.object_get(o, "ca");
                        let mut ca = Vec::new();
                        for pem in array_values(rt, &ca_value) {
                            if let Some(p) = string_of(&pem) {
                                ca.extend(rusty_x509::pem_all_to_der(&p));
                            }
                        }
                        cfg.cert_chain_der = rusty_dtls::complete_chain(chain, &ca);
                        cfg.rsa_n = n;
                        cfg.rsa_d = d;
                        cfg.ca_der = ca;
                    }
                    Err(e) => cfg.refuse = Some(format!("handshake failure: {e}")),
                }
            }
        }
        let id = alloc_id();
        REGISTRY.with(|r| r.borrow_mut().configs.insert(id, cfg));
        Ok(Value::Number(id as f64))
    });
    rt.object_set(native, "identityConfig".into(), Value::Object(f));

    let f = make_callable(rt, "sessionBlobIsValid", |rt, args| {
        let bytes = bytes_of(rt, &arg(args, 0));
        Ok(Value::Boolean(rusty_dtls::session_blob_is_valid(&bytes)))
    });
    rt.object_set(native, "sessionBlobIsValid".into(), Value::Object(f));

    let f = make_callable(rt, "srtpListAdmits", |_rt, args| {
        Ok(Value::Boolean(
            rusty_dtls::parse_srtp_profiles(&string_of(&arg(args, 0)).unwrap_or_default())
                .is_some(),
        ))
    });
    rt.object_set(native, "srtpListAdmits".into(), Value::Object(f));

    let f = make_callable(rt, "curveListAdmits", |_rt, args| {
        Ok(Value::Boolean(
            rusty_dtls::parse_curve_list(&string_of(&arg(args, 0)).unwrap_or_default()).is_some(),
        ))
    });
    rt.object_set(native, "curveListAdmits".into(), Value::Object(f));

    let f = make_callable(rt, "cipherListAdmits", |_rt, args| {
        Ok(Value::Boolean(rusty_dtls::cipher_list_admits(
            &string_of(&arg(args, 0)).unwrap_or_default(),
        )))
    });
    rt.object_set(native, "cipherListAdmits".into(), Value::Object(f));

    let f = make_callable(rt, "providePsk", |rt, args| {
        let id = session_id(args);
        let key = match arg(args, 1) {
            Value::Undefined | Value::Null => None,
            v => Some(bytes_of(rt, &v)),
        };
        with_session(id, |s| s.provide_server_psk(key));
        Ok(Value::Undefined)
    });
    rt.object_set(native, "providePsk".into(), Value::Object(f));

    let f = make_callable(rt, "provideClientPsk", |rt, args| {
        let id = session_id(args);
        let psk = string_of(&arg(args, 1))
            .map(|identity| (identity.into_bytes(), bytes_of(rt, &arg(args, 2))));
        with_session(id, |s| s.provide_client_psk(psk));
        Ok(Value::Undefined)
    });
    rt.object_set(native, "provideClientPsk".into(), Value::Object(f));

    let f = make_callable(rt, "drain", |rt, args| drain(rt, session_id(args)));
    rt.object_set(native, "drain".into(), Value::Object(f));

    let f = make_callable(rt, "destroy", |_rt, args| {
        let id = session_id(args);
        REGISTRY.with(|r| {
            let mut r = r.borrow_mut();
            r.sessions.remove(&id);
            r.configs.remove(&id);
        });
        Ok(Value::Undefined)
    });
    rt.object_set(native, "destroy".into(), Value::Object(f));

    native
}

pub fn install(rt: &mut Runtime) {
    let native = install_native(rt);
    rt.define_global_property("__cruft_dtls_native", Value::Object(native));
    if let Err(e) = rt.run_script(DTLS_JS, "cruft:internal/dtls.js") {
        eprintln!("[cruft] node:dtls install failed: {e:?}");
    }
}
