
use crate::net::{install_emitter, internal_option_symbol, net_buffer_from_bytes, net_emit_result};
use crate::register::{make_callable, new_object, register_method};

thread_local! {

    static TLS_LISTENER_THROW: RefCell<Option<RuntimeError>> = const { RefCell::new(None) };
}

fn net_emit(rt: &mut Runtime, obj: ObjectRef, event: &str, args: Vec<Value>) -> bool {
    match net_emit_result(rt, obj, event, args) {
        Ok(handled) => handled,
        Err(error) => {
            TLS_LISTENER_THROW.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.is_none() {
                    *slot = Some(error);
                }
            });
            false
        }
    }
}

fn take_tls_listener_throw() -> Result<(), RuntimeError> {
    match TLS_LISTENER_THROW.with(|slot| slot.borrow_mut().take()) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
use rusty_js_runtime::caps::{self, ModuleId, ModuleProvenance};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::value::{InternalKind, Object, ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use rusty_tls::driver::{
    tls_connect, tls_connect_with_server_name_alpn_config_and_ticket,
    tls_handshake_with_tcp_transport_and_ticket, TcpTlsTransport, Tls12TicketOffer,
    TlsClientConfig, TlsSession,
};
use rusty_tls::record::TlsError;
use rusty_tls::store::TrustStore;
use rusty_x509::{Certificate as X509Certificate, GeneralName};
use std::cell::RefCell;
use std::net::ToSocketAddrs;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

static CONSUMED_NODE_TLS_SESSIONS: OnceLock<Mutex<std::collections::HashSet<Vec<u8>>>> =
    OnceLock::new();

const TLS_DEFAULT_CA_SENTINEL: &str = "__cruft_tls_default_ca_certificates";
const TLS_DEFAULT_CA_CACHE_SENTINEL: &str = "__cruft_tls_default_ca_cache";
const TLS_SYSTEM_CA_CACHE_SENTINEL: &str = "__cruft_tls_system_ca_cache";

pub(crate) fn reject_unsupported_revocation_options(
    rt: &Runtime,
    opts: ObjectRef,
    label: &str,
) -> Result<(), RuntimeError> {
    for key in ["crl", "requestOCSP", "ocsp", "checkRevocation"] {
        if !matches!(rt.object_get(opts, key), Value::Undefined | Value::Null) {
            return Err(RuntimeError::TypeError(format!(
                "{label}: TLS revocation/OCSP option `{key}` is not supported by cruft; process.features.tls_ocsp is false"
            )));
        }
    }
    Ok(())
}

pub(crate) fn reject_unsupported_client_auth_options(
    rt: &Runtime,
    opts: ObjectRef,
    label: &str,
) -> Result<(), RuntimeError> {
    if matches!(rt.object_get(opts, "requestCert"), Value::Boolean(true)) {
        return Err(RuntimeError::TypeError(format!(
            "{label}: TLS client-certificate authentication option `requestCert` is not supported by cruft; mTLS is not implemented"
        )));
    }
    Ok(())
}

fn reject_unsupported_client_certificate_options(
    rt: &Runtime,
    opts: ObjectRef,
    label: &str,
) -> Result<(), RuntimeError> {
    let has_client_certificate =
        |owner, key| !matches!(rt.object_get(owner, key), Value::Undefined | Value::Null);
    let direct = has_client_certificate(opts, "cert") || has_client_certificate(opts, "key");
    let context = match rt.object_get(opts, "secureContext") {
        Value::Object(context) => {
            has_client_certificate(context, "__tls_cert")
                || has_client_certificate(context, "__tls_key")
        }
        _ => false,
    };
    if direct || context {
        return Err(RuntimeError::TypeError(format!(
            "{label}: TLS client certificate authentication is not supported by cruft; mTLS is not implemented"
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn platform_root_certificate_pems() -> Vec<String> {
    TrustStore::load_windows_root_pems().unwrap_or_default()
}

#[cfg(not(windows))]
fn platform_root_certificate_pems() -> Vec<String> {
    for path in [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
        "/etc/ssl/cert.pem",
        "/etc/ssl/ca-bundle.pem",
    ] {
        if let Ok(contents) = std::fs::read_to_string(path) {
            let certs = split_pem_certificates(&contents);
            if !certs.is_empty() {
                return certs;
            }
        }
    }
    Vec::new()
}

fn bundled_root_certificate_pems() -> Vec<String> {
    split_pem_certificates(include_str!(
        "../data/node-v26.3.0-bundled-roots.pem"
    ))
    .into_iter()
    .map(|pem| pem.trim_end_matches('\n').to_string())
    .collect()
}

fn use_system_ca() -> bool {
    if std::env::var_os("CRUFT_NODE_NO_USE_SYSTEM_CA").is_some() {
        return false;
    }
    std::env::var_os("CRUFT_NODE_USE_SYSTEM_CA").is_some()
        || std::env::var("NODE_USE_SYSTEM_CA").is_ok_and(|value| value == "1")
}

fn extra_ca_certificate_pems() -> Vec<String> {
    let Ok(path) = std::env::var("NODE_EXTRA_CA_CERTS") else {
        return Vec::new();
    };
    if path.trim().is_empty() {
        return Vec::new();
    }
    match std::fs::read_to_string(&path) {
        Ok(contents) => split_pem_certificates(&contents),
        Err(error) => {

            static WARNED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true, std::sync::atomic::Ordering::SeqCst) {
                let reason = match error.kind() {
                    std::io::ErrorKind::NotFound => "No such file or directory".to_string(),
                    std::io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
                    _ => error.to_string(),
                };
                eprintln!(
                    "Warning: Ignoring extra certs from `{path}`, load failed: error:80000002:system library::{reason}"
                );
            }
            Vec::new()
        }
    }
}

pub(crate) fn default_ca_override(rt: &Runtime) -> Option<Vec<String>> {
    let Value::Object(tls) = rt.global_get("tls") else {
        return None;
    };
    let Value::String(pems) = rt.object_get(tls, TLS_DEFAULT_CA_SENTINEL) else {
        return None;
    };

    Some(split_pem_certificates(pems.as_str()))
}

fn agent_uses_system_ca(rt: &Runtime) -> bool {
    let Value::Object(process) = crate::process::canonical_process(rt) else {
        return use_system_ca();
    };
    let mut flag = None;
    if let Value::Object(exec_argv) = rt.object_get(process, "execArgv") {
        let length = match rt.object_get(exec_argv, "length") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
            _ => 0,
        };
        for index in 0..length {
            if let Value::String(arg) = rt.object_get(exec_argv, &index.to_string()) {
                match arg.as_str() {
                    "--no-use-system-ca" => flag = Some(false),
                    "--use-system-ca" if flag.is_none() => flag = Some(true),
                    _ => {}
                }
            }
        }
    }
    if let Some(flag) = flag {
        return flag;
    }
    if let Value::Object(env) = rt.object_get(process, "env") {
        if let Value::String(value) = rt.object_get(env, "NODE_USE_SYSTEM_CA") {
            return value.as_str() == "1";
        }
        return false;
    }
    use_system_ca()
}

fn default_ca_certificate_pems(rt: &Runtime) -> Vec<String> {
    default_ca_override(rt).unwrap_or_else(|| {
        let mut pems = bundled_root_certificate_pems();
        if agent_uses_system_ca(rt) {
            pems.extend(platform_root_certificate_pems());
        }
        pems.extend(extra_ca_certificate_pems());
        pems
    })
}

pub(crate) fn default_trust_store_from_override(
    override_pems: Option<&[String]>,
) -> Result<TrustStore, TlsError> {
    if let Some(pems) = override_pems {
        let mut store = TrustStore::new();
        let added = store.add_pem_bundle(&pems.join("\n"))?;
        if added == 0 {
            return Err(TlsError::StoreLoad(
                "default CA certificate override is empty".into(),
            ));
        }
        Ok(store)
    } else {
        let mut store = TrustStore::load_node_v26_3_0_bundled()?;
        if use_system_ca() {
            #[cfg(windows)]
            {
                store.add_windows_root_store()?;
            }
            #[cfg(not(windows))]
            {
                let system_pems = platform_root_certificate_pems();
                if !system_pems.is_empty() {
                    store.add_pem_bundle(&system_pems.join("\n"))?;
                }
            }
        }
        let extra = extra_ca_certificate_pems();
        if !extra.is_empty() {
            store.add_pem_bundle(&extra.join("\n"))?;
        }
        Ok(store)
    }
}

pub(crate) fn default_trust_store(rt: &Runtime) -> Result<TrustStore, TlsError> {
    let override_pems = default_ca_override(rt);
    default_trust_store_from_override(override_pems.as_deref())
}

fn split_pem_certificates(pem: &str) -> Vec<String> {
    let mut certs = Vec::new();
    let mut rest = pem;
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    while let Some(start) = rest.find(BEGIN) {
        rest = &rest[start..];
        let Some(end) = rest.find(END) else {
            break;
        };
        let end_idx = end + END.len();
        let mut block = rest[..end_idx].to_string();
        block.push('\n');
        certs.push(block);
        rest = &rest[end_idx..];
    }
    certs
}

fn append_verified_trust_chain(session: &mut TlsSession<TcpTlsTransport>, trust: &TrustStore) {
    for _ in 0..8 {
        let Some(child) = session.peer_certificate_chain.last() else {
            return;
        };
        let Some(issuer) = trust.find_issuers(child).into_iter().next() else {
            return;
        };
        if session
            .peer_certificate_chain
            .iter()
            .any(|certificate| certificate.raw_der == issuer.raw_der)
        {
            return;
        }
        session.peer_certificate_chain.push(issuer.clone());
        if issuer.subject.raw_der == issuer.issuer.raw_der {
            return;
        }
    }
}

fn js_string(value: impl Into<String>) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        value.into(),
    )))
}

fn new_null_prototype_object(rt: &mut Runtime) -> ObjectRef {
    let object = new_object(rt);
    let _ = rt.ordinary_set_prototype_of(object, None);
    object
}

fn value_to_string(value: Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn node_type_name(value: &Value) -> &'static str {
    match value {
        Value::Boolean(_) => "boolean",
        Value::Object(_) => "object",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Symbol(_) => "symbol",
        Value::BigInt(_) => "bigint",
        Value::Null => "null",
        Value::Undefined => "undefined",
    }
}

fn object_string_prop(rt: &Runtime, obj: ObjectRef, key: &str) -> Option<String> {
    value_to_string(rt.object_get(obj, key))
}

fn normalize_dns_name(name: &str) -> String {
    name.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn dns_name_matches(pattern: &str, host: &str) -> bool {
    let pattern = normalize_dns_name(pattern);
    let host = normalize_dns_name(host);
    if pattern == host {
        return true;
    }
    let pattern_labels: Vec<_> = pattern.split('.').collect();
    let host_labels: Vec<_> = host.split('.').collect();
    if pattern_labels.len() < 3
        || pattern_labels.len() != host_labels.len()
        || pattern_labels.iter().any(|label| label.is_empty())
        || host_labels.iter().any(|label| label.is_empty())
        || pattern_labels[0].starts_with("xn--")
    {
        return false;
    }
    let wildcard = pattern_labels[0];
    if wildcard.matches('*').count() != 1
        || pattern_labels[1..] != host_labels[1..]
        || !dns_label_matches(wildcard, host_labels[0])
    {
        return false;
    }
    true
}

fn dns_label_matches(pattern: &str, label: &str) -> bool {
    let Some((prefix, suffix)) = pattern.split_once('*') else {
        return false;
    };
    label.len() >= prefix.len() + suffix.len()
        && label.starts_with(prefix)
        && label.ends_with(suffix)
}

fn parse_subject_alt_names(subjectaltname: &str) -> Result<(Vec<String>, Vec<String>, bool), ()> {
    let mut dns = Vec::new();
    let mut ips = Vec::new();
    let mut has_dns = false;
    let chars: Vec<char> = subjectaltname.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        while matches!(chars.get(index), Some(ch) if ch.is_ascii_whitespace() || *ch == ',') {
            index += 1;
        }
        if index == chars.len() {
            break;
        }
        let label_start = index;
        while matches!(chars.get(index), Some(ch) if *ch != ':') {
            index += 1;
        }
        if index == chars.len() {
            return Err(());
        }
        let label: String = chars[label_start..index].iter().collect();
        index += 1;
        let value = if chars.get(index) == Some(&'"') {
            index += 1;
            let mut value = String::new();
            loop {
                let Some(ch) = chars.get(index).copied() else {
                    return Err(());
                };
                index += 1;
                match ch {
                    '"' => break,
                    '\\' => {
                        let Some(escape) = chars.get(index).copied() else {
                            return Err(());
                        };
                        index += 1;
                        match escape {
                            '"' | '\\' | '/' => value.push(escape),
                            'b' => value.push('\u{0008}'),
                            'f' => value.push('\u{000C}'),
                            'n' => value.push('\n'),
                            'r' => value.push('\r'),
                            't' => value.push('\t'),
                            'u' => {
                                if index + 4 > chars.len() {
                                    return Err(());
                                }
                                let hex: String = chars[index..index + 4].iter().collect();
                                let code = u32::from_str_radix(&hex, 16).map_err(|_| ())?;
                                value.push(char::from_u32(code).ok_or(())?);
                                index += 4;
                            }
                            _ => return Err(()),
                        }
                    }
                    ch if ch.is_control() => return Err(()),
                    ch => value.push(ch),
                }
            }
            value
        } else {
            let value_start = index;
            while matches!(chars.get(index), Some(ch) if *ch != ',') {
                index += 1;
            }
            chars[value_start..index]
                .iter()
                .collect::<String>()
                .trim()
                .to_string()
        };
        match label.trim() {
            "DNS" => {
                has_dns = true;
                dns.push(value);
            }
            "IP Address" | "IP" => {
                if let Ok(ip) = value.parse::<std::net::IpAddr>() {
                    ips.push(ip.to_string());
                }
            }
            _ => {}
        }
    }
    Ok((dns, ips, has_dns))
}

fn is_ip_literal(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
}

fn cn_values(rt: &mut Runtime, cert: ObjectRef) -> Vec<String> {
    let Value::Object(subject) = rt.object_get(cert, "subject") else {
        return Vec::new();
    };
    match rt.object_get(subject, "CN") {
        Value::String(s) => vec![s.as_str().to_string()],
        Value::Object(arr) => {
            let mut out = Vec::new();
            for i in 0..rt.array_length(arr) {
                if let Value::String(s) = rt.object_get(arr, &i.to_string()) {
                    out.push(s.as_str().to_string());
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

fn tls_altname_error(rt: &mut Runtime, reason: String) -> Value {
    let message = format!("Hostname/IP does not match certificate's altnames: {reason}");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message) {
        Some(err) => {
            rt.object_set(
                err,
                "code".into(),
                js_string("ERR_TLS_CERT_ALTNAME_INVALID"),
            );
            rt.object_set(err, "reason".into(), js_string(reason));
            Value::Object(err)
        }
        None => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message))),
    }
}

fn tls_pem_no_start_line_error(rt: &mut Runtime) -> RuntimeError {
    let message = "error:0480006C:PEM routines::no start line";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message) {
        Some(err) => {
            rt.object_set(err, "code".into(), js_string("ERR_OSSL_PEM_NO_START_LINE"));
            RuntimeError::Thrown(Value::Object(err))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn node_code_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message) {
        Some(err) => {
            rt.object_set(err, "code".into(), js_string(code));
            RuntimeError::Thrown(Value::Object(err))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn node_type_code_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message) {
        Some(err) => {
            rt.object_set(err, "code".into(), js_string(code));
            RuntimeError::Thrown(Value::Object(err))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn node_range_code_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", message) {
        Some(err) => {
            rt.object_set(err, "code".into(), js_string(code));
            RuntimeError::Thrown(Value::Object(err))
        }
        None => RuntimeError::RangeError(message.to_string()),
    }
}

fn validate_tls_protocol_option(
    rt: &mut Runtime,
    opts: ObjectRef,
    key: &str,
    kind: &str,
) -> Result<(), RuntimeError> {
    let value = match rt.object_get(opts, key) {
        Value::String(s) => s.as_str().to_string(),
        Value::Undefined => return Ok(()),
        other => match value_to_string(other) {
            Some(s) => s,
            None => return Ok(()),
        },
    };
    if matches!(value.as_str(), "TLSv1" | "TLSv1.1" | "TLSv1.2" | "TLSv1.3") {
        return Ok(());
    }
    Err(node_type_code_error(
        rt,
        "ERR_TLS_INVALID_PROTOCOL_VERSION",
        &format!("\"{value}\" is not a valid {kind} TLS protocol version"),
    ))
}

fn tls_protocol_version_code(value: &str) -> Option<u16> {
    match value {
        "TLSv1" => Some(0x0301),
        "TLSv1.1" => Some(0x0302),
        "TLSv1.2" => Some(0x0303),
        "TLSv1.3" => Some(0x0304),
        _ => None,
    }
}

fn tls_protocol_bound_option(rt: &mut Runtime, opts: ObjectRef, key: &str) -> Option<u16> {
    match rt.object_get(opts, key) {
        Value::String(s) => tls_protocol_version_code(s.as_str()),
        _ => None,
    }
}

fn secure_protocol_method_bounds(method: &str) -> Option<(Option<u16>, Option<u16>)> {
    match method {
        "SSLv23_method"
        | "SSLv23_client_method"
        | "SSLv23_server_method"
        | "TLS_method"
        | "TLS_client_method" => Some((None, None)),
        "TLSv1_method" | "TLSv1_client_method" | "TLSv1_server_method" | "TLS1_method" => {
            Some((Some(0x0301), Some(0x0301)))
        }
        "TLSv1_1_method" | "TLSv1_1_client_method" | "TLSv1_1_server_method" | "TLS1_1_method" => {
            Some((Some(0x0302), Some(0x0302)))
        }
        "TLSv1_2_method" | "TLSv1_2_client_method" | "TLSv1_2_server_method" | "TLS1_2_method" => {
            Some((Some(0x0303), Some(0x0303)))
        }
        _ => None,
    }
}

fn secure_protocol_option_string(rt: &mut Runtime, opts: ObjectRef) -> Option<String> {
    match rt.object_get(opts, "secureProtocol") {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

pub(crate) fn secure_protocol_bounds_from_options(
    rt: &mut Runtime,
    opts: ObjectRef,
) -> Option<(Option<u16>, Option<u16>)> {
    secure_protocol_option_string(rt, opts)
        .and_then(|method| secure_protocol_method_bounds(&method))
}

fn validate_secure_protocol_option(rt: &mut Runtime, opts: ObjectRef) -> Result<(), RuntimeError> {
    let Some(method) = secure_protocol_option_string(rt, opts) else {
        return Ok(());
    };
    if matches!(
        method.as_str(),
        "SSLv2_method" | "SSLv2_client_method" | "SSLv2_server_method"
    ) {
        return Err(node_code_error(
            rt,
            "ERR_TLS_INVALID_PROTOCOL_METHOD",
            "SSLv2 methods disabled",
        ));
    }
    if matches!(
        method.as_str(),
        "SSLv3_method" | "SSLv3_client_method" | "SSLv3_server_method"
    ) {
        return Err(node_code_error(
            rt,
            "ERR_TLS_INVALID_PROTOCOL_METHOD",
            "SSLv3 methods disabled",
        ));
    }
    if secure_protocol_method_bounds(&method).is_none() {
        return Err(node_type_code_error(
            rt,
            "ERR_TLS_INVALID_PROTOCOL_METHOD",
            &format!("Unknown method: {method}"),
        ));
    }
    for key in ["minVersion", "maxVersion"] {
        if let Value::String(v) = rt.object_get(opts, key) {
            return Err(node_type_code_error(
                rt,
                "ERR_TLS_PROTOCOL_VERSION_CONFLICT",
                &format!(
                    "TLS protocol version \"{}\" conflicts with secureProtocol \"{}\"",
                    v.as_str(),
                    method
                ),
            ));
        }
    }
    Ok(())
}

pub(crate) fn tls_client_protocol_bounds(rt: &mut Runtime, opts: ObjectRef) -> (u16, u16) {
    let mut min = std::env::var("CRUFT_TLS_MIN_VERSION")
        .ok()
        .and_then(|version| tls_protocol_version_code(&version))
        .unwrap_or(0x0303);
    let mut max = 0x0304;
    if let Some(v) = tls_protocol_bound_option(rt, opts, "minVersion") {
        min = v;
    }
    if let Some(v) = tls_protocol_bound_option(rt, opts, "maxVersion") {
        max = v;
    }
    if let Some(method) = secure_protocol_option_string(rt, opts) {
        if let Some((method_min, method_max)) = secure_protocol_method_bounds(&method) {
            if matches!(rt.object_get(opts, "minVersion"), Value::Undefined) {
                if let Some(v) = method_min {
                    min = v;
                }
            }
            if matches!(rt.object_get(opts, "maxVersion"), Value::Undefined) {
                if let Some(v) = method_max {
                    max = v;
                }
            }
        }
    }
    if let Value::Object(ctx) = rt.object_get(opts, "secureContext") {
        if matches!(rt.object_get(opts, "minVersion"), Value::Undefined) {
            if let Value::Number(v) = rt.object_get(ctx, "__tls_min_version") {
                min = v as u16;
            }
        }
        if matches!(rt.object_get(opts, "maxVersion"), Value::Undefined) {
            if let Value::Number(v) = rt.object_get(ctx, "__tls_max_version") {
                max = v as u16;
            }
        }
    }
    (min, max)
}

pub(crate) fn tls_client_cipher_exclusion_mask(rt: &mut Runtime, opts: ObjectRef) -> u8 {
    let mut list = rt.object_get(opts, "ciphers");
    if matches!(list, Value::Undefined) {
        if let Value::Object(ctx) = rt.object_get(opts, "secureContext") {
            list = rt.object_get(ctx, "__tls_ciphers");
        }
    }

    let list = match list {
        Value::String(list) => list.as_str().to_string(),
        Value::Undefined | Value::Null => crate::crypto::default_cipher_list(),
        _ => return 0,
    };
    let names: Vec<&str> = list
        .split(':')
        .filter(|token| !token.is_empty() && !token.starts_with(['!', '-', '+', '@']))
        .collect();
    if names
        .iter()
        .any(|name| matches!(*name, "DEFAULT" | "HIGH" | "ALL"))
    {
        return 0;
    }

    let concrete_only = names
        .iter()
        .all(|name| name.contains('-') && !name.contains('+') || name.starts_with("TLS_"));
    if !concrete_only {
        return 0;
    }
    let mut mask = 0u8;
    for (index, suite) in rusty_tls::client::ADMITTED_CLIENT_CIPHER_SUITES
        .iter()
        .enumerate()
    {
        if *suite >> 8 != 0xC0 {
            continue;
        }
        let (name, _) = tls_cipher_suite_names(*suite);
        if !names.contains(&name) {
            mask |= 1 << index;
        }
    }
    mask
}

pub(crate) fn tls_client_tls13_cipher_exclusion_mask(rt: &mut Runtime, opts: ObjectRef) -> u8 {
    let mut list = rt.object_get(opts, "ciphersuites");
    if matches!(list, Value::Undefined) {
        if let Value::Object(ctx) = rt.object_get(opts, "secureContext") {
            list = rt.object_get(ctx, "__tls_ciphersuites");
        }
    }
    let list = match list {
        Value::String(list) => list.as_str().to_string(),
        Value::Undefined | Value::Null => crate::crypto::default_cipher_list(),
        _ => return 0,
    };
    let names: Vec<&str> = list
        .split(':')
        .filter(|token| !token.is_empty() && !token.starts_with(['!', '-', '+', '@']))
        .collect();
    if names
        .iter()
        .any(|name| matches!(*name, "DEFAULT" | "HIGH" | "ALL"))
    {
        return 0;
    }
    let concrete_only = names
        .iter()
        .all(|name| name.starts_with("TLS_") || name.contains('-'));
    if !concrete_only {
        return 0;
    }
    let mut mask = 0u8;
    for (index, suite) in rusty_tls::client::ADMITTED_CLIENT_CIPHER_SUITES
        .iter()
        .enumerate()
    {
        if *suite >> 8 != 0x13 {
            continue;
        }
        let (name, _) = tls_cipher_suite_names(*suite);
        if !names.contains(&name) {
            mask |= 1 << index;
        }
    }
    mask
}

fn tls_connect_protocol_bounds(rt: &mut Runtime, args: &[Value]) -> (u16, u16) {
    match args.first() {
        Some(Value::Object(opts)) => tls_client_protocol_bounds(rt, *opts),
        _ => (0x0303, 0x0304),
    }
}

fn validate_secure_context_options(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = args.first() else {
        return Ok(());
    };
    reject_unsupported_revocation_options(rt, *opts, "tls.createSecureContext")?;
    validate_tls_protocol_option(rt, *opts, "minVersion", "minimum")?;
    validate_tls_protocol_option(rt, *opts, "maxVersion", "maximum")?;
    validate_secure_protocol_option(rt, *opts)?;
    validate_cipher_curve_options(rt, *opts)?;
    validate_tls_option_types(rt, *opts, false, true)?;
    let client_cert_engine = rt.object_get(*opts, "clientCertEngine");
    if !matches!(
        client_cert_engine,
        Value::Undefined | Value::Null | Value::String(_)
    ) {
        return Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"clientCertEngine\" property must be of type string. Received {}",
                node_option_type_description(&client_cert_engine)
            ),
        ));
    }
    if matches!(client_cert_engine, Value::String(_)) {
        return Err(node_code_error(
            rt,
            "ERR_CRYPTO_CUSTOM_ENGINE_NOT_SUPPORTED",
            "Custom engines not supported by this OpenSSL",
        ));
    }
    let private_key_engine = rt.object_get(*opts, "privateKeyEngine");
    let private_key_identifier = rt.object_get(*opts, "privateKeyIdentifier");
    for (key, value) in [
        ("privateKeyEngine", &private_key_engine),
        ("privateKeyIdentifier", &private_key_identifier),
    ] {
        if !matches!(value, Value::Undefined | Value::Null | Value::String(_)) {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options.{key}\" property must be of type string. Received {}",
                    node_option_type_description(value)
                ),
            ));
        }
    }

    if matches!(private_key_engine, Value::String(_))
        || matches!(private_key_identifier, Value::String(_))
    {
        return Err(node_code_error(
            rt,
            "ERR_CRYPTO_CUSTOM_ENGINE_NOT_SUPPORTED",
            "Custom engines not supported by this OpenSSL",
        ));
    }
    for key in ["cert", "key"] {
        if let Some(pem) = pem_option(rt, rt.object_get(*opts, key)) {

            if !pem.is_empty() && !pem.contains("-----BEGIN ") {
                return Err(tls_pem_no_start_line_error(rt));
            }
        }
    }
    Ok(())
}

fn node_option_type_description(value: &Value) -> String {
    match value {
        Value::Number(number) => format!("type number ({number})"),
        Value::String(text) => format!("type string ('{}')", text.as_str()),
        Value::Boolean(value) => format!("type boolean ({value})"),
        Value::Null => "null".into(),
        other => node_type_name(other).to_string(),
    }
}

fn tls_credential_type_description(rt: &mut Runtime, value: &Value) -> String {
    match value {
        Value::Object(id) if tls_is_js_array(rt, *id) => "an instance of Array".into(),
        Value::Object(_) => "an instance of Object".into(),
        _ => node_option_type_description(value),
    }
}

fn validate_tls_credential_value(
    rt: &mut Runtime,
    key: &str,
    value: Value,
    array_entry: bool,
    allow_falsy: bool,
) -> Result<(), RuntimeError> {
    match value {
        Value::Undefined | Value::Boolean(false) | Value::String(_) => Ok(()),
        Value::Null | Value::Number(0.0) if allow_falsy => Ok(()),
        Value::Object(id) if rt.typed_array_view_bytes(id).is_some() => Ok(()),
        Value::Object(id) if tls_is_js_array(rt, id) => {
            let length = match rt.object_get(id, "length") {
                Value::Number(length) if length.is_finite() && length >= 0.0 => length as usize,
                _ => 0,
            };
            for index in 0..length {
                validate_tls_credential_value(
                    rt,
                    key,
                    rt.object_get(id, &index.to_string()),
                    true,
                    false,
                )?;
            }
            Ok(())
        }
        Value::Object(id) if key == "key" && array_entry => {
            validate_tls_credential_value(rt, key, rt.object_get(id, "pem"), false, false)
        }
        other => {
            let received = tls_credential_type_description(rt, &other);
            Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options.{key}\" property must be of type string or an instance of Buffer, TypedArray, or DataView. Received {received}",
                ),
            ))
        }
    }
}

fn tls_cipher_expression_token_supported(name: &str) -> bool {
    let (suite, policy) = name.split_once("@SECLEVEL=").unwrap_or((name, ""));
    let policy_supported = policy.is_empty()
        || policy
            .parse::<u8>()
            .is_ok_and(|level| (0..=5).contains(&level));

    if suite.is_empty() && name.starts_with("@SECLEVEL=") {
        return policy_supported;
    }

    policy_supported
        && !suite.is_empty()
        && suite
            .split('+')
            .all(|part| OPENSSL_CIPHER_VOCABULARY.contains(&part))
}

const OPENSSL_CIPHER_VOCABULARY: &[&str] = &[
    "ALL",
    "DEFAULT",
    "HIGH",
    "ADH",
    "ADH-AES128-GCM-SHA256",
    "ADH-AES128-SHA",
    "ADH-AES128-SHA256",
    "ADH-AES256-GCM-SHA384",
    "ADH-AES256-SHA",
    "ADH-AES256-SHA256",
    "ADH-CAMELLIA128-SHA",
    "ADH-CAMELLIA128-SHA256",
    "ADH-CAMELLIA256-SHA",
    "ADH-CAMELLIA256-SHA256",
    "AECDH",
    "AECDH-AES128-SHA",
    "AECDH-AES256-SHA",
    "AECDH-NULL-SHA",
    "AES",
    "AES128",
    "AES128-CCM",
    "AES128-CCM8",
    "AES128-GCM-SHA256",
    "AES128-SHA",
    "AES128-SHA256",
    "AES256",
    "AES256-CCM",
    "AES256-CCM8",
    "AES256-GCM-SHA384",
    "AES256-SHA",
    "AES256-SHA256",
    "AESCCM",
    "AESGCM",
    "ARIA",
    "ARIA128-GCM-SHA256",
    "ARIA256-GCM-SHA384",
    "CAMELLIA",
    "CAMELLIA128-SHA",
    "CAMELLIA128-SHA256",
    "CAMELLIA256-SHA",
    "CAMELLIA256-SHA256",
    "CHACHA20",
    "COMPLEMENTOFALL",
    "COMPLEMENTOFDEFAULT",
    "DHE",
    "DHE-DSS-AES128-GCM-SHA256",
    "DHE-DSS-AES128-SHA",
    "DHE-DSS-AES128-SHA256",
    "DHE-DSS-AES256-GCM-SHA384",
    "DHE-DSS-AES256-SHA",
    "DHE-DSS-AES256-SHA256",
    "DHE-DSS-ARIA128-GCM-SHA256",
    "DHE-DSS-ARIA256-GCM-SHA384",
    "DHE-DSS-CAMELLIA128-SHA",
    "DHE-DSS-CAMELLIA128-SHA256",
    "DHE-DSS-CAMELLIA256-SHA",
    "DHE-DSS-CAMELLIA256-SHA256",
    "DHE-PSK-AES128-CBC-SHA",
    "DHE-PSK-AES128-CBC-SHA256",
    "DHE-PSK-AES128-CCM",
    "DHE-PSK-AES128-CCM8",
    "DHE-PSK-AES128-GCM-SHA256",
    "DHE-PSK-AES256-CBC-SHA",
    "DHE-PSK-AES256-CBC-SHA384",
    "DHE-PSK-AES256-CCM",
    "DHE-PSK-AES256-CCM8",
    "DHE-PSK-AES256-GCM-SHA384",
    "DHE-PSK-ARIA128-GCM-SHA256",
    "DHE-PSK-ARIA256-GCM-SHA384",
    "DHE-PSK-CAMELLIA128-SHA256",
    "DHE-PSK-CAMELLIA256-SHA384",
    "DHE-PSK-CHACHA20-POLY1305",
    "DHE-PSK-NULL-SHA",
    "DHE-PSK-NULL-SHA256",
    "DHE-PSK-NULL-SHA384",
    "DHE-RSA-AES128-CCM",
    "DHE-RSA-AES128-CCM8",
    "DHE-RSA-AES128-GCM-SHA256",
    "DHE-RSA-AES128-SHA",
    "DHE-RSA-AES128-SHA256",
    "DHE-RSA-AES256-CCM",
    "DHE-RSA-AES256-CCM8",
    "DHE-RSA-AES256-GCM-SHA384",
    "DHE-RSA-AES256-SHA",
    "DHE-RSA-AES256-SHA256",
    "DHE-RSA-ARIA128-GCM-SHA256",
    "DHE-RSA-ARIA256-GCM-SHA384",
    "DHE-RSA-CAMELLIA128-SHA",
    "DHE-RSA-CAMELLIA128-SHA256",
    "DHE-RSA-CAMELLIA256-SHA",
    "DHE-RSA-CAMELLIA256-SHA256",
    "DHE-RSA-CHACHA20-POLY1305",
    "DSS",
    "ECDHE",
    "ECDHE-ARIA128-GCM-SHA256",
    "ECDHE-ARIA256-GCM-SHA384",
    "ECDHE-ECDSA-AES128-CCM",
    "ECDHE-ECDSA-AES128-CCM8",
    "ECDHE-ECDSA-AES128-GCM-SHA256",
    "ECDHE-ECDSA-AES128-SHA",
    "ECDHE-ECDSA-AES128-SHA256",
    "ECDHE-ECDSA-AES256-CCM",
    "ECDHE-ECDSA-AES256-CCM8",
    "ECDHE-ECDSA-AES256-GCM-SHA384",
    "ECDHE-ECDSA-AES256-SHA",
    "ECDHE-ECDSA-AES256-SHA384",
    "ECDHE-ECDSA-ARIA128-GCM-SHA256",
    "ECDHE-ECDSA-ARIA256-GCM-SHA384",
    "ECDHE-ECDSA-CAMELLIA128-SHA256",
    "ECDHE-ECDSA-CAMELLIA256-SHA384",
    "ECDHE-ECDSA-CHACHA20-POLY1305",
    "ECDHE-ECDSA-NULL-SHA",
    "ECDHE-PSK-AES128-CBC-SHA",
    "ECDHE-PSK-AES128-CBC-SHA256",
    "ECDHE-PSK-AES256-CBC-SHA",
    "ECDHE-PSK-AES256-CBC-SHA384",
    "ECDHE-PSK-CAMELLIA128-SHA256",
    "ECDHE-PSK-CAMELLIA256-SHA384",
    "ECDHE-PSK-CHACHA20-POLY1305",
    "ECDHE-PSK-NULL-SHA",
    "ECDHE-PSK-NULL-SHA256",
    "ECDHE-PSK-NULL-SHA384",
    "ECDHE-RSA-AES128-GCM-SHA256",
    "ECDHE-RSA-AES128-SHA",
    "ECDHE-RSA-AES128-SHA256",
    "ECDHE-RSA-AES256-GCM-SHA384",
    "ECDHE-RSA-AES256-SHA",
    "ECDHE-RSA-AES256-SHA384",
    "ECDHE-RSA-CAMELLIA128-SHA256",
    "ECDHE-RSA-CAMELLIA256-SHA384",
    "ECDHE-RSA-CHACHA20-POLY1305",
    "ECDHE-RSA-NULL-SHA",
    "ECDSA",
    "EDH",
    "EECDH",
    "MD5",
    "MEDIUM",
    "NULL",
    "NULL-MD5",
    "NULL-SHA",
    "NULL-SHA256",
    "PSK",
    "PSK-AES128-CBC-SHA",
    "PSK-AES128-CBC-SHA256",
    "PSK-AES128-CCM",
    "PSK-AES128-CCM8",
    "PSK-AES128-GCM-SHA256",
    "PSK-AES256-CBC-SHA",
    "PSK-AES256-CBC-SHA384",
    "PSK-AES256-CCM",
    "PSK-AES256-CCM8",
    "PSK-AES256-GCM-SHA384",
    "PSK-ARIA128-GCM-SHA256",
    "PSK-ARIA256-GCM-SHA384",
    "PSK-CAMELLIA128-SHA256",
    "PSK-CAMELLIA256-SHA384",
    "PSK-CHACHA20-POLY1305",
    "PSK-NULL-SHA",
    "PSK-NULL-SHA256",
    "PSK-NULL-SHA384",
    "RSA",
    "RSA-PSK-AES128-CBC-SHA",
    "RSA-PSK-AES128-CBC-SHA256",
    "RSA-PSK-AES128-GCM-SHA256",
    "RSA-PSK-AES256-CBC-SHA",
    "RSA-PSK-AES256-CBC-SHA384",
    "RSA-PSK-AES256-GCM-SHA384",
    "RSA-PSK-ARIA128-GCM-SHA256",
    "RSA-PSK-ARIA256-GCM-SHA384",
    "RSA-PSK-CAMELLIA128-SHA256",
    "RSA-PSK-CAMELLIA256-SHA384",
    "RSA-PSK-CHACHA20-POLY1305",
    "RSA-PSK-NULL-SHA",
    "RSA-PSK-NULL-SHA256",
    "RSA-PSK-NULL-SHA384",
    "SHA",
    "SHA1",
    "SHA256",
    "SHA384",
    "SRP",
    "SRP-AES-128-CBC-SHA",
    "SRP-AES-256-CBC-SHA",
    "SRP-DSS-AES-128-CBC-SHA",
    "SRP-DSS-AES-256-CBC-SHA",
    "SRP-RSA-AES-128-CBC-SHA",
    "SRP-RSA-AES-256-CBC-SHA",
    "SSLv3",
    "SUITEB128",
    "SUITEB128ONLY",
    "SUITEB192",
    "TLS_AES_128_GCM_SHA256",
    "TLS_AES_256_GCM_SHA384",
    "TLS_CHACHA20_POLY1305_SHA256",
    "TLSv1",
    "TLSv1.0",
    "TLSv1.2",
    "aDSS",
    "aECDSA",
    "aNULL",
    "aPSK",
    "aRSA",
    "eNULL",
    "kDHE",
    "kECDHE",
    "kEDH",
    "kEECDH",
    "kPSK",
    "kRSA",
];

fn validate_cipher_curve_options(rt: &mut Runtime, opts: ObjectRef) -> Result<(), RuntimeError> {
    match rt.object_get(opts, "ciphers") {
        Value::Undefined | Value::Null => {}
        Value::String(s) => {
            let text = s.as_str();

            let selects_any = text
                .split(':')
                .filter(|token| !token.is_empty())
                .filter(|token| !token.starts_with(['!', '-', '+']))
                .any(|token| {
                    tls_cipher_expression_token_supported(token) && !token.starts_with("@SECLEVEL=")
                });
            if !text.is_empty() && !selects_any {
                return Err(node_code_error(
                    rt,
                    "ERR_SSL_NO_CIPHER_MATCH",
                    "error:0A0000B9:SSL routines::no cipher match",
                ));
            }
        }
        other => {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options.ciphers\" property must be of type string. Received {}",
                    node_option_type_description(&other)
                ),
            ));
        }
    }
    match rt.object_get(opts, "ciphersuites") {
        Value::Undefined | Value::Null => {}
        Value::String(s) => {
            let names: Vec<_> = s
                .as_str()
                .split(':')
                .filter(|name| !name.is_empty())
                .collect();
            let selects_admitted = names.iter().any(|name| {
                rusty_tls::client::ADMITTED_CLIENT_CIPHER_SUITES
                    .iter()
                    .any(|suite| *suite >> 8 == 0x13 && tls_cipher_suite_names(*suite).0 == *name)
            });
            if !s.as_str().is_empty() && !selects_admitted {
                return Err(node_code_error(
                    rt,
                    "ERR_SSL_NO_CIPHER_MATCH",
                    "error:0A0000B9:SSL routines::no cipher match",
                ));
            }
        }
        other => {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options.ciphersuites\" property must be of type string. Received {}",
                    node_option_type_description(&other)
                ),
            ));
        }
    }
    match rt.object_get(opts, "ecdhCurve") {
        Value::Undefined => {}
        Value::String(s) => {
            let text = s.as_str();
            let names: Vec<_> = text.split(':').collect();
            if !text.is_empty()
                && text != "auto"
                && (names.len() > 2
                    || !names.iter().all(|name| {
                        matches!(
                            *name,
                            "P-256"
                                | "prime256v1"
                                | "secp256r1"
                                | "P-384"
                                | "secp384r1"
                                | "X25519"
                                | "x25519"
                                | "X25519MLKEM768"
                        )
                    }))
            {
                return Err(node_code_error(
                    rt,
                    "ERR_CRYPTO_OPERATION_FAILED",
                    "Failed to set ECDH curve",
                ));
            }
        }
        other => {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options.ecdhCurve\" property must be of type string. Received {}",
                    node_option_type_description(&other)
                ),
            ));
        }
    }
    Ok(())
}

fn validate_tls_option_types(
    rt: &mut Runtime,
    opts: ObjectRef,
    server: bool,
    allow_falsy_credentials: bool,
) -> Result<(), RuntimeError> {

    for key in ["ca", "cert", "key"] {
        validate_tls_credential_value(
            rt,
            key,
            rt.object_get(opts, key),
            false,
            allow_falsy_credentials,
        )?;
    }
    if let value @ (Value::Number(_) | Value::Boolean(_)) = rt.object_get(opts, "passphrase") {
        return Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"options.passphrase\" property must be of type string. Received {}",
                node_option_type_description(&value)
            ),
        ));
    }
    if server {
        for key in ["handshakeTimeout", "sessionTimeout"] {
            let value = rt.object_get(opts, key);
            if !matches!(value, Value::Undefined | Value::Number(_)) {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"options.{key}\" property must be of type number. Received {}",
                        node_option_type_description(&value)
                    ),
                ));
            }
        }
        match rt.object_get(opts, "ticketKeys") {
            Value::Undefined => {}
            Value::Object(value) if rt.obj(value).is_buffer => {
                let len = rt.array_length(value);
                if len != 48 {
                    return Err(node_code_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        "The property 'options.ticketKeys' must be exactly 48 bytes",
                    ));
                }
            }
            value => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"options.ticketKeys\" property must be an instance of Buffer. Received {}",
                        node_option_type_description(&value)
                    ),
                ));
            }
        }
    }
    let identity = rt.object_get(opts, "checkServerIdentity");
    if rt.obj(opts).has_own_str("checkServerIdentity") && !rt.is_callable(&identity) {
        return Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"options.checkServerIdentity\" property must be of type function. Received {}",
                node_option_type_description(&identity)
            ),
        ));
    }
    Ok(())
}

pub(crate) fn tls_client_named_groups(rt: &Runtime, opts: ObjectRef) -> Vec<u16> {
    match rt.object_get(opts, "ecdhCurve") {
        Value::String(s) if !s.as_str().is_empty() && s.as_str() != "auto" => s
            .as_str()
            .split(':')
            .map(|name| match name {
                "X25519" | "x25519" => rusty_tls::client::GROUP_X25519,
                "P-384" | "secp384r1" => rusty_tls::client::GROUP_SECP384R1,
                "X25519MLKEM768" => rusty_tls::client::GROUP_X25519MLKEM768,
                _ => rusty_tls::client::GROUP_SECP256R1,
            })
            .fold(Vec::new(), |mut groups, group| {
                if !groups.contains(&group) {
                    groups.push(group);
                }
                groups
            }),
        _ => vec![
            rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
            rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK,
        ],
    }
}

pub(crate) fn tls_client_uses_default_hrr_profile(rt: &Runtime, opts: ObjectRef) -> bool {
    matches!(rt.object_get(opts, "ecdhCurve"), Value::Undefined)
        || matches!(rt.object_get(opts, "ecdhCurve"), Value::String(s) if s.as_str().is_empty() || s.as_str() == "auto")
}

pub(crate) fn tls_client_named_group(rt: &Runtime, opts: ObjectRef) -> u16 {
    tls_client_named_groups(rt, opts)
        .into_iter()
        .next()
        .unwrap_or(rusty_tls::client::GROUP_SECP256R1)
}

fn validate_tls_server_options(
    rt: &mut Runtime,
    opts: ObjectRef,
    surface: &str,
) -> Result<(), RuntimeError> {
    validate_sni_callback_option(rt, opts)?;
    reject_unsupported_client_auth_options(rt, opts, surface)?;
    validate_secure_protocol_option(rt, opts)?;
    validate_cipher_curve_options(rt, opts)?;
    validate_tls_option_types(rt, opts, true, false)?;
    let alpn_value = rt.object_get(opts, "ALPNProtocols");
    let _alpn_roots = rt.push_temporary_value_roots(&[Value::Object(opts), alpn_value.clone()]);
    let _ = parse_alpn_protocols(rt, alpn_value)?;

    if let Value::Number(timeout) = rt.object_get(opts, "sessionTimeout") {
        let _ = surface;
        if timeout.fract() != 0.0 || !timeout.is_finite() {
            return Err(node_range_code_error(
                rt,
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"options.sessionTimeout\" is out of range. It must be an integer. Received {timeout}"
                ),
            ));
        }
        if !(0.0..=2_147_483_647.0).contains(&timeout) {
            return Err(node_range_code_error(
                rt,
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"options.sessionTimeout\" is out of range. It must be >= 0 && <= 2147483647. Received {timeout}"
                ),
            ));
        }
    }
    Ok(())
}

fn validate_sni_callback_option(rt: &mut Runtime, opts: ObjectRef) -> Result<(), RuntimeError> {
    let callback = rt.object_get(opts, "SNICallback");
    if !matches!(callback, Value::Undefined | Value::Null) && !rt.is_callable(&callback) {
        return Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options.SNICallback\" property must be of type function.",
        ));
    }
    Ok(())
}

fn tls_handshake_timeout_ms(rt: &Runtime, opts: Option<ObjectRef>) -> f64 {
    opts.and_then(|opts| match rt.object_get(opts, "handshakeTimeout") {
        Value::Number(timeout) if timeout.is_finite() => Some(timeout),
        _ => None,
    })
    .unwrap_or(120_000.0)
}

fn tls_session_timeout_secs(rt: &Runtime, opts: Option<ObjectRef>) -> u32 {
    opts.and_then(|opts| match rt.object_get(opts, "sessionTimeout") {
        Value::Number(timeout) if timeout > 0.0 => Some(timeout as u32),
        _ => None,
    })
    .unwrap_or(300)
}

pub(crate) fn validate_tls_connect_options(
    rt: &mut Runtime,
    opts: ObjectRef,
    surface: &str,
) -> Result<(), RuntimeError> {
    reject_unsupported_revocation_options(rt, opts, surface)?;
    let ca = rt.object_get(opts, "ca");
    if !matches!(ca, Value::Undefined)
        && ca_option_string(rt, ca).is_none_or(|pem| pem.trim().is_empty())
    {
        return Err(RuntimeError::TypeError(format!(
            "{surface}: TLS option `ca` must contain at least one usable certificate"
        )));
    }
    validate_tls_protocol_option(rt, opts, "minVersion", "minimum")?;
    validate_tls_protocol_option(rt, opts, "maxVersion", "maximum")?;
    validate_secure_protocol_option(rt, opts)?;
    validate_cipher_curve_options(rt, opts)?;
    validate_tls_option_types(rt, opts, false, false)?;
    for key in ["cert", "key"] {
        if let Some(pem) = pem_option(rt, rt.object_get(opts, key)) {
            if !pem.contains("-----BEGIN ") {
                return Err(tls_pem_no_start_line_error(rt));
            }
        }
    }

    reject_unsupported_client_certificate_options(rt, opts, surface)?;
    Ok(())
}

fn secure_context_option_string(
    rt: &mut Runtime,
    opts: Option<ObjectRef>,
    key: &str,
) -> Option<String> {
    let opts = opts?;
    pem_option(rt, rt.object_get(opts, key))
}

fn reject_mismatched_key_and_cert(rt: &mut Runtime, opts: ObjectRef) -> Result<(), RuntimeError> {
    let single = |rt: &mut Runtime, key: &str| match rt.object_get(opts, key) {
        Value::Object(id) if rt.typed_array_view_bytes(id).is_none() && rt.array_length(id) > 1 => {
            None
        }
        value => ca_option_string(rt, value),
    };
    let (Some(key_pem), Some(cert_pem)) = (single(rt, "key"), single(rt, "cert")) else {
        return Ok(());
    };
    if key_pem.contains("ENCRYPTED") {
        return Ok(());
    }
    let Ok(private) = rusty_tls::server::parse_rsa_private_key_crt_pem(&key_pem) else {
        return Ok(());
    };
    let Some(cert_der) = rusty_x509::pem_to_der(&cert_pem).ok() else {
        return Ok(());
    };
    let Ok(cert) = rusty_x509::parse_certificate(&cert_der) else {
        return Ok(());
    };
    let trim = |bytes: &[u8]| {
        let start = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
        bytes[start..].to_vec()
    };
    if let rusty_x509::PublicKey::Rsa { n, .. } = &cert.subject_public_key_info.key {
        if trim(n) != trim(&private.modulus) {
            return Err(RuntimeError::Thrown(make_err(
                rt,
                "error:05800074:x509 certificate routines::key values mismatch".into(),
            )));
        }
    }
    Ok(())
}

fn enforce_security_level(rt: &mut Runtime, opts: ObjectRef) -> Result<(), RuntimeError> {
    let level = match rt.object_get(opts, "ciphers") {
        Value::String(ciphers) => ciphers
            .as_str()
            .rsplit("@SECLEVEL=")
            .next()
            .filter(|_| ciphers.as_str().contains("@SECLEVEL="))
            .and_then(|rest| rest.chars().next())
            .and_then(|c| c.to_digit(10))
            .unwrap_or(1),
        _ => 1,
    };
    if level == 0 {
        return Ok(());
    }
    let cert_value = match rt.object_get(opts, "cert") {
        Value::Object(id) if rt.typed_array_view_bytes(id).is_none() && rt.array_length(id) > 1 => {
            return Ok(())
        }
        value => value,
    };
    let Some(cert_pem) = ca_option_string(rt, cert_value) else {
        return Ok(());
    };
    let Ok(der) = rusty_x509::pem_to_der(&cert_pem) else {
        return Ok(());
    };
    let Ok(cert) = rusty_x509::parse_certificate(&der) else {
        return Ok(());
    };
    let (bits, minimum) = match &cert.subject_public_key_info.key {
        rusty_x509::PublicKey::Rsa { n, .. } => {
            let start = n.iter().position(|b| *b != 0).unwrap_or(n.len());
            let bytes = &n[start..];
            let bits = if bytes.is_empty() {
                0
            } else {
                bytes.len() * 8 - bytes[0].leading_zeros() as usize
            };
            (
                bits,
                [1024, 2048, 3072, 7680, 15360][(level as usize).min(5) - 1],
            )
        }
        rusty_x509::PublicKey::Ec { point, .. } => {

            let bits = point.len().saturating_sub(1) / 2 * 8;
            (bits, [160, 224, 256, 384, 512][(level as usize).min(5) - 1])
        }
    };
    if bits < minimum {
        let err = make_err(rt, "error:0A00018F:SSL routines::ee key too small".into());
        if let Value::Object(id) = err {
            rt.object_set(id, "code".into(), js_string("ERR_SSL_EE_KEY_TOO_SMALL"));
            rt.object_set(id, "library".into(), js_string("SSL routines"));
            rt.object_set(id, "reason".into(), js_string("ee key too small"));
        }
        return Err(RuntimeError::Thrown(err));
    }
    Ok(())
}

pub(crate) fn ca_option_string(rt: &mut Runtime, value: Value) -> Option<String> {
    match value {

        Value::Object(id) if rt.typed_array_view_bytes(id).is_some() => {
            String::from_utf8(rt.typed_array_view_bytes(id)?).ok()
        }
        Value::Object(arr) if rt.array_length(arr) > 0 => {
            let mut parts = Vec::new();
            for i in 0..rt.array_length(arr) {
                if let Some(pem) = pem_option(rt, rt.object_get(arr, &i.to_string())) {
                    parts.push(pem);
                }
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        }
        other => pem_option(rt, other),
    }
}

fn make_secure_context_instance(
    rt: &mut Runtime,
    proto: ObjectRef,
    opts: Option<ObjectRef>,
) -> ObjectRef {
    let mut instance = Object::new_ordinary();
    instance.proto = Some(proto);
    let instance_id = rt.alloc_object(instance);
    let _root = rt.push_temporary_value_roots(&[Value::Object(instance_id)]);

    let mut context = Object::new_ordinary();
    context.proto = Some(proto);
    let context_id = rt.alloc_object(context);
    let external_getter =
        crate::register::make_callable(rt, "SecureContext._external", move |rt, _args| {
            match rt.current_this() {
                Value::Object(receiver) if receiver == context_id => Ok(Value::Undefined),
                _ => Err(RuntimeError::TypeError(
                    "SecureContext _external accessor receiver".into(),
                )),
            }
        });
    rt.obj_mut(context_id).dict_mut().insert(
        PropertyKey::String("_external".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: false,
            configurable: true,
            getter: Some(Value::Object(external_getter)),
            setter: None,
        },
    );
    rt.object_set(instance_id, "context".into(), Value::Object(context_id));
    rt.set_engine_sentinel(
        context_id,
        "__tls_context_owner",
        Value::Object(instance_id),
    );

    register_method(rt, context_id, "setOptions", move |rt, args| {
        if !matches!(rt.current_this(), Value::Object(receiver) if receiver == context_id) {
            return Err(RuntimeError::TypeError("Illegal invocation".into()));
        }
        if let Some(options) = args.first() {
            rt.set_engine_sentinel(context_id, "__tls_context_options", options.clone());
        }
        Ok(Value::Undefined)
    });
    register_method(rt, context_id, "addCACert", move |rt, args| {
        let ca = ca_option_string(rt, args.first().cloned().unwrap_or(Value::Undefined))
            .ok_or_else(|| {
                RuntimeError::TypeError("SecureContext.addCACert: PEM required".into())
            })?;
        let context = match rt.current_this() {
            Value::Object(context) => context,
            _ => {
                return Err(RuntimeError::TypeError(
                    "SecureContext.addCACert receiver".into(),
                ))
            }
        };
        let combined = match rt.object_get(context, "__tls_ca") {
            Value::String(existing) if !existing.as_str().is_empty() => {
                format!("{}\n{}", existing.as_str(), ca)
            }
            _ => ca,
        };
        let value = js_string(combined);
        rt.set_engine_sentinel(context, "__tls_ca", value.clone());
        if let Value::Object(owner) = rt.object_get(context, "__tls_context_owner") {
            rt.set_engine_sentinel(owner, "__tls_ca", value);
        }
        Ok(Value::Undefined)
    });
    if let Some(ca) = opts.and_then(|o| ca_option_string(rt, rt.object_get(o, "ca"))) {
        let ca_v = js_string(ca);
        rt.set_engine_sentinel(instance_id, "__tls_ca", ca_v.clone());
        rt.set_engine_sentinel(context_id, "__tls_ca", ca_v);
    }
    if let Some(cert) = secure_context_option_string(rt, opts, "cert") {
        let cert_v = js_string(cert);
        rt.set_engine_sentinel(instance_id, "__tls_cert", cert_v.clone());
        rt.set_engine_sentinel(context_id, "__tls_cert", cert_v);
    }
    if let Some(key) = secure_context_option_string(rt, opts, "key") {
        let key_v = js_string(key);
        rt.set_engine_sentinel(instance_id, "__tls_key", key_v.clone());
        rt.set_engine_sentinel(context_id, "__tls_key", key_v);
    }
    if let Some(opts_id) = opts {
        for (key, sentinel) in [
            ("ciphers", "__tls_ciphers"),
            ("ciphersuites", "__tls_ciphersuites"),
        ] {
            let value = rt.object_get(opts_id, key);
            if !matches!(value, Value::Undefined | Value::Null) {
                rt.set_engine_sentinel(instance_id, sentinel, value.clone());
                rt.set_engine_sentinel(context_id, sentinel, value);
            }
        }
        if let Some(method) = secure_protocol_option_string(rt, opts_id) {
            if let Some((min, max)) = secure_protocol_method_bounds(&method) {
                if let Some(min) = min {
                    let min_v = Value::Number(min as f64);
                    rt.set_engine_sentinel(instance_id, "__tls_min_version", min_v.clone());
                    rt.set_engine_sentinel(context_id, "__tls_min_version", min_v);
                }
                if let Some(max) = max {
                    let max_v = Value::Number(max as f64);
                    rt.set_engine_sentinel(instance_id, "__tls_max_version", max_v.clone());
                    rt.set_engine_sentinel(context_id, "__tls_max_version", max_v);
                }
            }
        }
        if let Some(min) = tls_protocol_bound_option(rt, opts_id, "minVersion") {
            let min_v = Value::Number(min as f64);
            rt.set_engine_sentinel(instance_id, "__tls_min_version", min_v.clone());
            rt.set_engine_sentinel(context_id, "__tls_min_version", min_v);
        }
        if let Some(max) = tls_protocol_bound_option(rt, opts_id, "maxVersion") {
            let max_v = Value::Number(max as f64);
            rt.set_engine_sentinel(instance_id, "__tls_max_version", max_v.clone());
            rt.set_engine_sentinel(context_id, "__tls_max_version", max_v);
        }
    }
    instance_id
}

fn frozen_pem_array(rt: &mut Runtime, pems: Vec<String>) -> Value {
    let arr = rt.alloc_object(Object::new_array());
    for (idx, pem) in pems.into_iter().enumerate() {
        rt.object_set(arr, idx.to_string(), js_string(pem));
    }
    let len = match rt.object_get(arr, "length") {
        Value::Number(n) if n >= 0.0 => n,
        _ => 0.0,
    };
    rt.object_set(arr, "length".into(), Value::Number(len));
    let _ = rt.object_freeze_via(&Value::Object(arr));
    Value::Object(arr)
}

fn get_ca_certificates_value(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    let kind = match args.first() {
        None | Some(Value::Undefined) => "default".to_string(),
        Some(Value::String(s)) => s.as_str().to_string(),
        Some(Value::Number(n)) => {
            let rendered = if n.fract() == 0.0 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            };
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"type\" argument must be of type string. Received type number ({rendered})"
                ),
            ));
        }
        Some(Value::Null) => {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"type\" argument must be of type string. Received null",
            ));
        }
        Some(other) => {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"type\" argument must be of type string. Received {}",
                    node_type_name(other)
                ),
            ));
        }
    };
    match kind.as_str() {
        "default" => {
            let Value::Object(tls) = rt.global_get("tls") else {
                return Err(RuntimeError::TypeError("tls namespace unavailable".into()));
            };
            if let Value::Object(cache) = rt.object_get(tls, TLS_DEFAULT_CA_CACHE_SENTINEL) {
                return Ok(Value::Object(cache));
            }
            let cache = frozen_pem_array(rt, default_ca_certificate_pems(rt));
            rt.set_engine_sentinel(tls, TLS_DEFAULT_CA_CACHE_SENTINEL, cache.clone());
            Ok(cache)
        }
        "bundled" => match rt.global_get("tls") {
            Value::Object(tls) => Ok(rt.object_get(tls, "rootCertificates")),
            _ => Ok(frozen_pem_array(rt, bundled_root_certificate_pems())),
        },
        "system" => {
            let Value::Object(tls) = rt.global_get("tls") else {
                return Err(RuntimeError::TypeError("tls namespace unavailable".into()));
            };
            if let Value::Object(cache) = rt.object_get(tls, TLS_SYSTEM_CA_CACHE_SENTINEL) {
                return Ok(Value::Object(cache));
            }
            let cache = frozen_pem_array(rt, platform_root_certificate_pems());
            rt.set_engine_sentinel(tls, TLS_SYSTEM_CA_CACHE_SENTINEL, cache.clone());
            Ok(cache)
        }
        "extra" => Ok(frozen_pem_array(rt, extra_ca_certificate_pems())),
        other => Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_VALUE",
            &format!("The argument 'type' is invalid. Received '{other}'"),
        )),
    }
}

fn set_default_ca_certificates_value(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let Some(Value::Object(arr)) = args.first() else {
        return Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"certs\" argument must be an instance of Array. Received type string ('not an array')",
        ));
    };
    if !matches!(rt.obj(*arr).internal_kind, InternalKind::Array) {
        return Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"certs\" argument must be an instance of Array",
        ));
    }
    let len = rt.array_length(*arr);
    let mut pems = Vec::new();
    for i in 0..len {
        let value = rt.object_get(*arr, &i.to_string());
        let pem = match value {
            Value::String(pem) => pem.as_str().to_string(),
            Value::Object(id) => {
                let Some(bytes) = rt.typed_array_view_bytes(id) else {
                    return Err(node_type_code_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"certs[{i}]\" argument must be of type string or an instance of ArrayBufferView"
                        ),
                    ));
                };
                String::from_utf8(bytes).map_err(|_| {
                    node_type_code_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"certs[{i}]\" argument must be of type string or an instance of ArrayBufferView"
                        ),
                    )
                })?
            }
            _ => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"certs[{i}]\" argument must be of type string or an instance of ArrayBufferView"
                    ),
                ));
            }
        };
        let certificates = split_pem_certificates(&pem);
        if certificates.is_empty() {
            return Err(node_code_error(
                rt,
                "ERR_CRYPTO_OPERATION_FAILED",
                "No valid certificates found in the provided array",
            ));
        }

        for certificate in certificates {
            let der = rusty_x509::pem_to_der(&certificate);
            if !matches!(der.as_deref(), Ok([0x30, ..])) {
                return Err(node_code_error(
                    rt,
                    "ERR_OSSL_PEM_ASN1_LIB",
                    "error:0480006C:PEM routines::no start line",
                ));
            }
            if !pems.contains(&certificate) {
                pems.push(certificate);
            }
        }
    }
    let Value::Object(tls) = rt.global_get("tls") else {
        return Err(RuntimeError::TypeError(
            "tls.setDefaultCACertificates: TLS namespace is not installed".into(),
        ));
    };
    rt.set_engine_sentinel(tls, TLS_DEFAULT_CA_SENTINEL, js_string(pems.join("\n")));
    rt.set_engine_sentinel(tls, TLS_DEFAULT_CA_CACHE_SENTINEL, Value::Undefined);
    Ok(Value::Undefined)
}

fn check_server_identity_value(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {

    let hostname = args
        .first()
        .map(|value| rt.coerce_to_string(value))
        .transpose()?;
    let cert = match args.get(1) {
        Some(Value::Object(id)) => Some(*id),
        _ => None,
    };
    let (Some(hostname), Some(cert)) = (hostname, cert) else {
        return Ok(Value::Undefined);
    };

    if rusty_tls::store::is_noncanonical_ip_hostname(&hostname) {
        return Ok(tls_altname_error(
            rt,
            "Host is a non-canonical IP address".to_string(),
        ));
    }

    let subject_alt_name = object_string_prop(rt, cert, "subjectaltname");
    let (dns, ips, has_dns) = subject_alt_name
        .as_deref()
        .map(parse_subject_alt_names)
        .transpose()
        .map_err(|_| {
            node_code_error(
                rt,
                "ERR_TLS_CERT_ALTNAME_FORMAT",
                "Invalid subject alternative name string",
            )
        })?
        .unwrap_or_default();
    if is_ip_literal(&hostname) {
        if ips.iter().any(|ip| ip == &hostname) {
            return Ok(Value::Undefined);
        }
        let list = ips.join(", ");
        return Ok(tls_altname_error(
            rt,
            format!("IP: {hostname} is not in the cert's list: {list}"),
        ));
    }
    if let Some(subject_alt_name) = subject_alt_name {
        if has_dns {
            if dns.iter().any(|name| dns_name_matches(name, &hostname)) {
                return Ok(Value::Undefined);
            }
            return Ok(tls_altname_error(
                rt,
                format!("Host: {hostname}. is not in the cert's altnames: {subject_alt_name}"),
            ));
        }
    }

    let cns = cn_values(rt, cert);
    if cns.is_empty() {
        return Ok(tls_altname_error(
            rt,
            "Cert does not contain a DNS name".to_string(),
        ));
    }
    if cns.iter().any(|cn| dns_name_matches(cn, &hostname)) {
        return Ok(Value::Undefined);
    }
    let cn_text = cns.join(", ");
    Ok(tls_altname_error(
        rt,
        format!("Host: {hostname}. is not cert's CN: {cn_text}"),
    ))
}

fn caller_module_id(rt: &Runtime) -> ModuleId {
    let url = rt.current_module_url.last().cloned().unwrap_or_default();
    let provenance = if url.contains("/node_modules/") {
        ModuleProvenance::Dependency
    } else if url.starts_with("node:") {
        ModuleProvenance::Builtin
    } else {
        ModuleProvenance::Application
    };
    ModuleId { url, provenance }
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_to_bytes(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

fn strip_leading_zero_bytes(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| *byte != 0)
        .unwrap_or(bytes.len());
    &bytes[start..]
}

fn colon_hex_upper(bytes: &[u8]) -> String {
    let hex = hex_lower(bytes).to_ascii_uppercase();
    let mut out = String::with_capacity(hex.len() + hex.len() / 2);
    for (i, ch) in hex.chars().enumerate() {
        if i > 0 && i % 2 == 0 {
            out.push(':');
        }
        out.push(ch);
    }
    out
}

fn tls_cipher_suite_names(cipher_suite: u16) -> (&'static str, &'static str) {
    match cipher_suite {
        rusty_tls::CIPHER_AES_128_GCM_SHA256 => {
            ("TLS_AES_128_GCM_SHA256", "TLS_AES_128_GCM_SHA256")
        }
        rusty_tls::CIPHER_AES_256_GCM_SHA384 => {
            ("TLS_AES_256_GCM_SHA384", "TLS_AES_256_GCM_SHA384")
        }
        rusty_tls::CIPHER_CHACHA20_POLY1305_SHA256 => (
            "TLS_CHACHA20_POLY1305_SHA256",
            "TLS_CHACHA20_POLY1305_SHA256",
        ),
        0xC02B => (
            "ECDHE-ECDSA-AES128-GCM-SHA256",
            "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
        ),
        0xC02C => (
            "ECDHE-ECDSA-AES256-GCM-SHA384",
            "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
        ),
        0xC02F => (
            "ECDHE-RSA-AES128-GCM-SHA256",
            "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
        ),
        0xC030 => (
            "ECDHE-RSA-AES256-GCM-SHA384",
            "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
        ),
        _ => ("UNKNOWN", "UNKNOWN"),
    }
}

pub(crate) fn tls_cipher_descriptor(rt: &mut Runtime, cipher_suite: u16, tls12: bool) -> Value {
    let obj = new_object(rt);
    let (name, standard_name) = tls_cipher_suite_names(cipher_suite);
    let version = if cipher_suite >> 8 == 0xC0 || (name == "UNKNOWN" && tls12) {
        "TLSv1.2"
    } else {
        "TLSv1.3"
    };
    rt.object_set(obj, "name".into(), js_string(name));
    rt.object_set(obj, "standardName".into(), js_string(standard_name));
    rt.object_set(obj, "version".into(), js_string(version));
    Value::Object(obj)
}

fn tls_ephemeral_key_info_descriptor(rt: &mut Runtime, group: u16) -> Value {
    let obj = new_object(rt);
    match group {
        rusty_tls::GROUP_SECP256R1 => {
            rt.object_set(obj, "type".into(), js_string("ECDH"));
            rt.object_set(obj, "name".into(), js_string("prime256v1"));
            rt.object_set(obj, "size".into(), Value::Number(256.0));
        }
        rusty_tls::GROUP_X25519 => {
            rt.object_set(obj, "type".into(), js_string("ECDH"));
            rt.object_set(obj, "name".into(), js_string("X25519"));
            rt.object_set(obj, "size".into(), Value::Number(253.0));
        }
        rusty_tls::client::GROUP_SECP384R1 => {
            rt.object_set(obj, "type".into(), js_string("ECDH"));
            rt.object_set(obj, "name".into(), js_string("secp384r1"));
            rt.object_set(obj, "size".into(), Value::Number(384.0));
        }

        rusty_tls::client::GROUP_X25519MLKEM768 => {
            rt.object_set(obj, "type".into(), js_string("TLSGroup"));
            rt.object_set(obj, "name".into(), js_string("X25519MLKEM768"));
        }
        _ => {}
    }
    Value::Object(obj)
}

pub(crate) fn set_tls_ephemeral_key_info(rt: &mut Runtime, socket: ObjectRef, group: u16) {
    let info = tls_ephemeral_key_info_descriptor(rt, group);
    rt.set_engine_sentinel(socket, "__tls_ephemeral_key_info", info);
}

pub(crate) fn tls_protocol_value(tls12: bool) -> Value {
    js_string(if tls12 { "TLSv1.2" } else { "TLSv1.3" })
}

fn format_x509_time(bytes: &[u8], tag: u8) -> Value {
    js_string(crate::crypto::x509_time_display(bytes, tag))
}

pub(crate) fn tls_altname_reason(host: &str, cert: &X509Certificate) -> String {
    if let Some(san) = subject_alt_name_text(cert) {
        format!("Host: {host}. is not in the cert's altnames: {san}")
    } else if let Some(cn) = cert.common_name() {
        format!("Host: {host}. is not cert's CN: {cn}")
    } else {
        "Cert does not contain a DNS name".to_string()
    }
}

pub(crate) fn subject_alt_name_text(cert: &X509Certificate) -> Option<String> {
    let names = cert.subject_alt_names_for_display().ok()?;
    if names.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for name in names {
        match name {
            GeneralName::DnsName(dns) => parts.push(format!("DNS:{}", node_san_text(&dns, true))),
            GeneralName::IpAddress(bytes) if bytes.len() == 4 => {
                parts.push(format!(
                    "IP Address:{}.{}.{}.{}",
                    bytes[0], bytes[1], bytes[2], bytes[3]
                ));
            }
            GeneralName::IpAddress(bytes) if bytes.len() == 16 => {
                let mut segs = Vec::new();
                for chunk in bytes.chunks_exact(2) {
                    segs.push(format!("{:X}", ((chunk[0] as u16) << 8) | chunk[1] as u16));
                }
                parts.push(format!("IP Address:{}", segs.join(":")));
            }
            GeneralName::IpAddress(bytes) => {
                parts.push(format!("IP Address:<invalid length={}", bytes.len()));
                let last = parts.last_mut().expect("just pushed invalid IP display");
                last.push('>');
            }
            GeneralName::Other { tag: 0x81, value } => parts.push(format!(
                "email:{}",
                node_san_text(
                    &value.iter().map(|byte| *byte as char).collect::<String>(),
                    false
                )
            )),
            GeneralName::Other { tag: 0x86, value } => parts.push(format!(
                "URI:{}",
                node_san_text(
                    &value.iter().map(|byte| *byte as char).collect::<String>(),
                    false
                )
            )),
            GeneralName::Other { tag: 0x88, value } => {
                let oid = oid_from_content(&value);
                parts.push(format!(
                    "Registered ID:{}",
                    oid.unwrap_or_else(|| "<invalid>".into())
                ));
            }
            GeneralName::Other { tag: 0xa4, value } => {
                let text = rusty_x509::parse_distinguished_name_der(&value)
                    .ok()
                    .map(|name| format_x509_dn_for_san(&name))
                    .unwrap_or_else(|| "<unsupported>".into());
                parts.push(format!("DirName:{}", node_san_text(&text, false)));
            }
            GeneralName::Other { tag: 0xa0, value } => {
                parts.push(format_other_name(&value));
            }
            GeneralName::Other { .. } => parts.push("othername:<unsupported>".into()),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

pub(crate) fn authority_info_access_text(cert: &X509Certificate) -> Option<String> {
    let entries = authority_info_access_entries(cert)?;
    Some(
        entries
            .into_iter()
            .map(|(method, kind, value)| {
                let rendered = if kind == "othername" {
                    format!("othername:{}", node_san_text(&value, false))
                } else {
                    format!("{kind}:{}", node_san_text(&value, kind == "DNS"))
                };
                format!("{method} - {rendered}")
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn authority_info_access_entries(cert: &X509Certificate) -> Option<Vec<(String, String, String)>> {
    const AUTHORITY_INFO_ACCESS: &str = "1.3.6.1.5.5.7.1.1";
    let extension = cert
        .extensions
        .iter()
        .find(|extension| extension.oid == AUTHORITY_INFO_ACCESS)?;
    let sequence = rusty_asn1_der::parse_single(&extension.value).ok()?;
    if sequence.tag != rusty_asn1_der::TAG_SEQUENCE {
        return None;
    }
    let mut descriptions = rusty_asn1_der::DerReader::new(sequence.content);
    let mut entries = Vec::new();
    while !descriptions.is_empty() {
        let description = descriptions.read_tag(rusty_asn1_der::TAG_SEQUENCE).ok()?;
        let mut fields = rusty_asn1_der::DerReader::new(description.content);
        let method = fields
            .read_tag(rusty_asn1_der::TAG_OID)
            .ok()?
            .as_oid()
            .ok()?
            .into_iter()
            .map(|arc| arc.to_string())
            .collect::<Vec<_>>()
            .join(".");
        let location = fields.read_tlv().ok()?;
        let method = match method.as_str() {
            "1.3.6.1.5.5.7.48.1" => "OCSP".to_string(),
            "1.3.6.1.5.5.7.48.2" => "CA Issuers".to_string(),
            other => other.to_string(),
        };
        let (kind, value) = legacy_general_name(location.tag, location.content);
        entries.push((method, kind, value));
    }
    Some(entries)
}

fn legacy_general_name(tag: u8, value: &[u8]) -> (String, String) {
    let raw = || value.iter().map(|byte| *byte as char).collect::<String>();
    match tag {
        0x81 => ("email".into(), raw()),
        0x82 => ("DNS".into(), raw()),
        0x86 => ("URI".into(), raw()),
        0xa0 => {
            let value = other_name_value(value);
            ("othername".into(), value)
        }
        _ => ("othername".into(), "<unsupported>".into()),
    }
}

fn authority_info_access_object(rt: &mut Runtime, cert: &X509Certificate) -> Option<Value> {
    let entries = authority_info_access_entries(cert)?;
    let object = new_null_prototype_object(rt);
    for (method, kind, value) in entries {
        let key = format!("{method} - {kind}");
        let current = rt.object_get(object, &key);
        let array = match current {
            Value::Object(array) => array,
            _ => rt.alloc_object(Object::new_array()),
        };
        let length = rt.array_length(array);
        rt.object_set(array, length.to_string(), js_string(value));
        rt.object_set(array, "length".into(), Value::Number((length + 1) as f64));
        rt.object_set(object, key, Value::Object(array));
    }
    Some(Value::Object(object))
}

fn format_general_name(tag: u8, value: &[u8]) -> String {
    match tag {
        0x81 => format!(
            "email:{}",
            node_san_text(
                &value.iter().map(|byte| *byte as char).collect::<String>(),
                false
            )
        ),
        0x82 => format!(
            "DNS:{}",
            node_san_text(
                &value.iter().map(|byte| *byte as char).collect::<String>(),
                true
            )
        ),
        0x86 => format!(
            "URI:{}",
            node_san_text(
                &value.iter().map(|byte| *byte as char).collect::<String>(),
                false
            )
        ),
        0xa0 => format_other_name(value),
        _ => "othername:<unsupported>".into(),
    }
}

fn oid_from_content(content: &[u8]) -> Option<String> {
    let mut encoded = Vec::with_capacity(content.len() + 3);
    encoded.push(rusty_asn1_der::TAG_OID);
    if content.len() < 128 {
        encoded.push(content.len() as u8);
    } else {
        return None;
    }
    encoded.extend_from_slice(content);
    rusty_asn1_der::parse_single(&encoded)
        .ok()?
        .as_oid()
        .ok()
        .map(|arcs| {
            arcs.into_iter()
                .map(|arc| arc.to_string())
                .collect::<Vec<_>>()
                .join(".")
        })
}

fn x509_attribute_name(oid: &str) -> &str {
    match oid {
        "2.5.4.3" => "CN",
        "2.5.4.6" => "C",
        "2.5.4.7" => "L",
        "2.5.4.8" => "ST",
        "2.5.4.10" => "O",
        "2.5.4.11" => "OU",
        _ => oid,
    }
}

fn format_x509_dn_for_san(name: &rusty_x509::DistinguishedName) -> String {
    fn escape(value: &str) -> String {
        let mut out = String::new();
        let mut chars = value.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {

                '\\' if !matches!(chars.peek(), Some(',' | '+')) => out.push_str("\\\\"),
                '\\' => out.push('\\'),
                ',' => out.push_str("\\,"),
                '+' => out.push_str("\\+"),
                ch => out.push(ch),
            }
        }
        out
    }
    name.attributes
        .iter()
        .rev()
        .map(|(oid, value)| format!("{}={}", x509_attribute_name(oid), escape(value)))
        .collect::<Vec<_>>()
        .join(",")
}

fn format_other_name(value: &[u8]) -> String {
    format!(
        "othername:{}",
        node_san_text(&other_name_value(value), false)
    )
}

fn other_name_value(value: &[u8]) -> String {
    let mut reader = rusty_asn1_der::DerReader::new(value);
    let oid = match reader
        .read_tag(rusty_asn1_der::TAG_OID)
        .ok()
        .and_then(|value| value.as_oid().ok())
    {
        Some(arcs) => arcs
            .into_iter()
            .map(|arc| arc.to_string())
            .collect::<Vec<_>>()
            .join("."),
        None => return "<unsupported>".into(),
    };
    let wrapped = match reader.read_tlv() {
        Ok(value) if value.tag == 0xa0 => value,
        _ => return "<unsupported>".into(),
    };
    let (string_tag, text) = match rusty_asn1_der::parse_single(wrapped.content) {
        Ok(value)
            if matches!(
                value.tag,
                rusty_asn1_der::TAG_UTF8_STRING | rusty_asn1_der::TAG_IA5_STRING
            ) =>
        {
            (
                value.tag,
                value
                    .content
                    .iter()
                    .map(|byte| *byte as char)
                    .collect::<String>(),
            )
        }
        _ => return "<unsupported>".into(),
    };
    let label = match oid.as_str() {
        "1.3.6.1.5.5.7.8.5" => "XmppAddr",
        "1.3.6.1.5.5.7.8.7" if string_tag == rusty_asn1_der::TAG_IA5_STRING => "SRVName",
        _ => return "<unsupported>".into(),
    };
    format!("{label}:{text}")
}

fn node_san_text(value: &str, escape_non_ascii: bool) -> String {
    let mut escaped = String::new();
    let mut quoted = false;
    for ch in value.chars() {
        match ch {
            '\0' => {
                escaped.push_str("\\u0000");
                quoted = true;
            }
            '\\' => {
                escaped.push_str("\\\\");
                quoted = true;
            }
            '"' => {
                escaped.push_str("\\\"");
                quoted = true;
            }
            ch if ch.is_control() => {
                use std::fmt::Write;
                let _ = write!(escaped, "\\u{:04x}", ch as u32);
                quoted = true;
            }
            ch if escape_non_ascii && !ch.is_ascii() => {
                use std::fmt::Write;
                let _ = write!(escaped, "\\u{:04x}", ch as u32);
                quoted = true;
            }
            ',' => {
                escaped.push_str("\\u002c");
                quoted = true;
            }
            ch => escaped.push(ch),
        }
    }
    if quoted {
        format!("\"{escaped}\"")
    } else {
        escaped
    }
}

pub(crate) fn peer_certificate_object(rt: &mut Runtime, cert: Option<&X509Certificate>) -> Value {
    let obj = new_object(rt);
    let Some(cert) = cert else {
        return Value::Object(obj);
    };
    let subject = x509_distinguished_name_object(rt, &cert.subject);
    let issuer = x509_distinguished_name_object(rt, &cert.issuer);
    rt.object_set(obj, "subject".into(), subject);
    rt.object_set(obj, "issuer".into(), issuer);
    rt.object_set(
        obj,
        "serialNumber".into(),
        js_string(hex_lower(&cert.serial_number).to_uppercase()),
    );
    if let Some(san) = subject_alt_name_text(cert) {
        rt.object_set(obj, "subjectaltname".into(), js_string(&san));
    }
    if let Some(info_access) = authority_info_access_object(rt, cert) {
        rt.object_set(obj, "infoAccess".into(), info_access);
    }

    rt.object_set(
        obj,
        "ca".into(),
        Value::Boolean(cert.is_ca().unwrap_or(false)),
    );
    if let rusty_x509::PublicKey::Rsa { n, e } = &cert.subject_public_key_info.key {
        let n = strip_leading_zero_bytes(n);
        let e = strip_leading_zero_bytes(e);
        let bits = match n.first() {
            Some(top) => (n.len() - 1) * 8 + (8 - top.leading_zeros() as usize),
            None => 0,
        };
        rt.object_set(
            obj,
            "modulus".into(),
            js_string(hex_lower(n).to_uppercase()),
        );
        rt.object_set(obj, "bits".into(), Value::Number(bits as f64));
        let exponent = e.iter().fold(0u64, |acc, byte| (acc << 8) | *byte as u64);
        rt.object_set(obj, "exponent".into(), js_string(format!("0x{exponent:x}")));
        let pubkey = net_buffer_from_bytes(rt, &cert.subject_public_key_info.raw_der);
        rt.object_set(obj, "pubkey".into(), pubkey);
    }

    if let rusty_x509::PublicKey::Ec { curve_oid, point } = &cert.subject_public_key_info.key {
        let curve = match curve_oid.as_str() {
            "1.2.840.10045.3.1.7" => Some((256.0, "prime256v1", "P-256")),
            "1.3.132.0.34" => Some((384.0, "secp384r1", "P-384")),
            "1.3.132.0.35" => Some((521.0, "secp521r1", "P-521")),
            _ => None,
        };
        if let Some((bits, asn1_curve, nist_curve)) = curve {
            rt.object_set(obj, "bits".into(), Value::Number(bits));
            let pubkey = net_buffer_from_bytes(rt, point);
            rt.object_set(obj, "pubkey".into(), pubkey);
            rt.object_set(obj, "asn1Curve".into(), js_string(asn1_curve));
            rt.object_set(obj, "nistCurve".into(), js_string(nist_curve));
        }
    }
    rt.object_set(
        obj,
        "valid_from".into(),
        format_x509_time(&cert.validity.not_before, cert.validity.not_before_tag),
    );
    rt.object_set(
        obj,
        "valid_to".into(),
        format_x509_time(&cert.validity.not_after, cert.validity.not_after_tag),
    );
    rt.object_set(
        obj,
        "fingerprint".into(),
        js_string(&colon_hex_upper(&rusty_web_crypto::digest_sha1(
            &cert.raw_der,
        ))),
    );
    rt.object_set(
        obj,
        "fingerprint256".into(),
        js_string(&colon_hex_upper(&rusty_web_crypto::digest_sha256(
            &cert.raw_der,
        ))),
    );
    rt.object_set(
        obj,
        "fingerprint512".into(),
        js_string(&colon_hex_upper(&rusty_web_crypto::digest_sha512(
            &cert.raw_der,
        ))),
    );
    let raw = net_buffer_from_bytes(rt, &cert.raw_der);
    rt.object_set(obj, "raw".into(), raw);
    Value::Object(obj)
}

fn x509_distinguished_name_object(rt: &mut Runtime, name: &rusty_x509::DistinguishedName) -> Value {
    let obj = new_null_prototype_object(rt);
    for (oid, value) in &name.attributes {
        let key = match oid.as_str() {
            "2.5.4.3" => "CN",
            "2.5.4.6" => "C",
            "2.5.4.7" => "L",
            "2.5.4.8" => "ST",
            "2.5.4.10" => "O",
            "2.5.4.11" => "OU",
            "2.5.4.5" => "serialNumber",
            "1.2.840.113549.1.9.1" => "emailAddress",
            _ => oid.as_str(),
        };
        match rt.object_get(obj, key) {
            Value::Undefined => rt.object_set(obj, key.into(), js_string(value)),
            Value::Object(values) => {
                let length = rt.array_length(values);
                rt.object_set(values, length.to_string(), js_string(value));
                rt.object_set(values, "length".into(), Value::Number((length + 1) as f64));
            }
            existing => {
                let values = rt.alloc_object(Object::new_array());
                rt.object_set(values, "0".into(), existing);
                rt.object_set(values, "1".into(), js_string(value));
                rt.object_set(values, "length".into(), Value::Number(2.0));
                rt.object_set(obj, key.into(), Value::Object(values));
            }
        }
    }
    Value::Object(obj)
}

fn peer_certificate_chain_object(rt: &mut Runtime, chain: &[X509Certificate]) -> Value {
    let certificates: Vec<Value> = chain
        .iter()
        .map(|certificate| peer_certificate_object(rt, Some(certificate)))
        .collect();
    for index in (0..certificates.len()).rev() {
        let Value::Object(certificate) = certificates[index] else {
            continue;
        };
        let issuer = certificates
            .get(index + 1)
            .cloned()
            .unwrap_or_else(|| certificates[index].clone());
        rt.object_set(certificate, "issuerCertificate".into(), issuer);
    }
    certificates
        .into_iter()
        .next()
        .unwrap_or_else(|| peer_certificate_object(rt, None))
}

fn x509_dn_text(dn: &rusty_x509::DistinguishedName) -> String {
    dn.attributes
        .iter()
        .map(|(oid, value)| {
            let name = match oid.as_str() {
                "2.5.4.3" => "CN",
                "2.5.4.6" => "C",
                "2.5.4.7" => "L",
                "2.5.4.8" => "ST",
                "2.5.4.10" => "O",
                "2.5.4.11" => "OU",
                "2.5.4.5" => "serialNumber",
                "1.2.840.113549.1.9.1" => "emailAddress",
                _ => oid.as_str(),
            };
            format!("{name}={value}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn x509_certificate_object_from_der(rt: &mut Runtime, der: &[u8]) -> Value {
    let Ok(cert) = rusty_x509::parse_certificate(der) else {
        return Value::Undefined;
    };
    let obj = new_object(rt);
    let raw = net_buffer_from_bytes(rt, der);
    let fingerprint256 = js_string(&colon_hex_upper(&rusty_web_crypto::digest_sha256(der)));
    let subject = js_string(&x509_dn_text(&cert.subject));
    let issuer = js_string(&x509_dn_text(&cert.issuer));
    rt.obj_mut(obj).set_own_internal("raw".into(), raw);
    rt.obj_mut(obj)
        .set_own_internal("fingerprint256".into(), fingerprint256);
    rt.obj_mut(obj).set_own_internal("subject".into(), subject);
    rt.obj_mut(obj).set_own_internal("issuer".into(), issuer);
    Value::Object(obj)
}

fn tls_x509_from_der_sentinel(rt: &mut Runtime, socket: ObjectRef, key: &str) -> Value {
    match rt.object_get(socket, key) {
        Value::String(hex) => hex_to_bytes(hex.as_str())
            .map(|der| crypto_x509_certificate_from_der(rt, &der))
            .unwrap_or(Value::Undefined),
        _ => Value::Undefined,
    }
}

fn crypto_x509_certificate_from_der(rt: &mut Runtime, der: &[u8]) -> Value {
    rt.materialize_lazy_host_module("__cruft_node_crypto");
    if let Value::Object(crypto) = rt.global_get("__cruft_node_crypto") {
        let ctor = rt.object_get(crypto, "X509Certificate");
        if rt.is_callable(&ctor) {
            let buf = net_buffer_from_bytes(rt, der);
            if let Ok(value @ Value::Object(_)) =
                rt.call_function(ctor, Value::Undefined, vec![buf])
            {
                return value;
            }
        }
    }
    x509_certificate_object_from_der(rt, der)
}

fn tls_peer_x509_chain(rt: &mut Runtime, socket: ObjectRef) -> Value {
    let Value::String(chain) = rt.object_get(socket, "__tls_peer_certificate_chain_der_hex") else {
        return tls_x509_from_der_sentinel(rt, socket, "__tls_peer_certificate_der_hex");
    };
    let certs: Vec<Value> = chain
        .as_str()
        .split(',')
        .filter_map(hex_to_bytes)
        .map(|der| crypto_x509_certificate_from_der(rt, &der))
        .collect();
    for pair in certs.windows(2) {
        if let (Value::Object(cert), issuer) = (&pair[0], &pair[1]) {
            rt.object_set(*cert, "issuerCertificate".into(), issuer.clone());
        }
    }
    certs.into_iter().next().unwrap_or(Value::Undefined)
}

fn tls_session_material(rt: &mut Runtime, socket: ObjectRef) -> Value {
    match rt.object_get(socket, "__tls_session_material_hex") {
        Value::String(s) => hex_to_bytes(s.as_str())
            .map(|bytes| net_buffer_from_bytes(rt, &bytes))
            .unwrap_or(Value::Undefined),
        _ => Value::Undefined,
    }
}

pub(crate) fn tls_session_material_bytes(
    tls12: bool,
    cipher_suite: u16,
    local_finished: Option<&[u8]>,
    peer_finished: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let Some(local_finished) = local_finished else {
        return None;
    };
    let Some(peer_finished) = peer_finished else {
        return None;
    };
    let mut material = Vec::with_capacity(8 + local_finished.len() + peer_finished.len());
    material.extend_from_slice(if tls12 { b"CRS12" } else { b"CRS13" });
    material.extend_from_slice(&cipher_suite.to_be_bytes());
    material.push(local_finished.len().min(u8::MAX as usize) as u8);
    material.extend_from_slice(local_finished);
    material.push(peer_finished.len().min(u8::MAX as usize) as u8);
    material.extend_from_slice(peer_finished);
    Some(material)
}

fn emit_tls12_client_session_event(rt: &mut Runtime, socket: ObjectRef) {
    let protocol = rt.object_get(socket, "getProtocol");
    if !rt.is_callable(&protocol) {
        return;
    }
    let is_tls12 = matches!(
        rt.call_function(protocol, Value::Object(socket), Vec::new()),
        Ok(Value::String(v)) if v.as_str() == "TLSv1.2"
    );
    if !is_tls12 {
        return;
    }
    let get_session = rt.object_get(socket, "getSession");
    if !rt.is_callable(&get_session) {
        return;
    }
    if let Ok(session @ Value::Object(_)) =
        rt.call_function(get_session, Value::Object(socket), Vec::new())
    {
        net_emit(rt, socket, "session", vec![session]);
    }
}

fn tls13_session_material_ticket(material: &[u8]) -> Option<Vec<u8>> {
    if !material.starts_with(b"CRS3") {
        return None;
    }
    let nonce_len = *material.get(54)? as usize;
    let at = 55 + nonce_len;
    let len = u16::from_be_bytes([*material.get(at)?, *material.get(at + 1)?]) as usize;
    material.get(at + 2..at + 2 + len).map(<[u8]>::to_vec)
}

pub(crate) fn set_tls_session_material_bytes(rt: &mut Runtime, socket: ObjectRef, material: &[u8]) {
    rt.set_engine_sentinel(
        socket,
        "__tls_session_material_hex",
        js_string(hex_lower(material)),
    );
}

pub(crate) fn set_tls_finished_material(
    rt: &mut Runtime,
    socket: ObjectRef,
    local_finished: Option<&[u8]>,
    peer_finished: Option<&[u8]>,
) {
    if let Some(finished) = local_finished {
        rt.set_engine_sentinel(
            socket,
            "__tls_local_finished_hex",
            js_string(hex_lower(finished)),
        );
    }
    if let Some(finished) = peer_finished {
        rt.set_engine_sentinel(
            socket,
            "__tls_peer_finished_hex",
            js_string(hex_lower(finished)),
        );
    }
}

pub(crate) fn set_tls_peer_certificate(
    rt: &mut Runtime,
    socket: ObjectRef,
    cert: Option<&X509Certificate>,
) {
    let peer = peer_certificate_object(rt, cert);
    rt.set_engine_sentinel(socket, "__tls_peer_certificate", peer);
    let detailed = peer_certificate_object(rt, cert);
    rt.set_engine_sentinel(socket, "__tls_peer_certificate_detailed", detailed);
    if let Some(cert) = cert {
        rt.set_engine_sentinel(
            socket,
            "__tls_peer_certificate_der_hex",
            js_string(hex_lower(&cert.raw_der)),
        );
    }
}

fn tls_store_session_material(
    rt: &mut Runtime,
    socket: ObjectRef,
    tls12: bool,
    cipher_suite: u16,
    local_finished: Option<&[u8]>,
    peer_finished: Option<&[u8]>,
) {
    if let Some(material) =
        tls_session_material_bytes(tls12, cipher_suite, local_finished, peer_finished)
    {
        set_tls_session_material_bytes(rt, socket, &material);
    }
}

pub(crate) fn install_tls_socket_introspection_methods(rt: &mut Runtime, socket: ObjectRef) {
    for name in [
        "_destroySSL",
        "_emitTLSError",
        "_finishInit",
        "_handleTimeout",
        "_init",
        "_releaseControl",
        "_start",
        "_tlsError",
        "_wrapHandle",
    ] {
        register_method(rt, socket, name, |_rt, _args| Ok(Value::Undefined));
    }

    register_method(rt, socket, "destroySoon", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            if !matches!(rt.object_get(this, "writable"), Value::Boolean(false))
                && !matches!(rt.object_get(this, "destroyed"), Value::Boolean(true))
            {
                let end = rt.object_get(this, "end");
                if rt.is_callable(&end) {
                    rt.call_function(end, Value::Object(this), Vec::new())?;
                }
            }
        }
        Ok(Value::Undefined)
    });

    register_method(rt, socket, "_undestroy", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "destroyed".into(), Value::Boolean(false));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, socket, "getCipher", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(rt.object_get(this, "__tls_cipher"))
    });
    register_method(rt, socket, "getProtocol", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(rt.object_get(this, "__tls_protocol"))
    });
    register_method(rt, socket, "getPeerCertificate", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let detailed = matches!(args.first(), Some(Value::Boolean(true)));
        Ok(rt.object_get(
            this,
            if detailed {
                "__tls_peer_certificate_detailed"
            } else {
                "__tls_peer_certificate"
            },
        ))
    });
    register_method(rt, socket, "getCertificate", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(rt.object_get(this, "__tls_local_certificate"))
    });
    register_method(rt, socket, "getX509Certificate", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(tls_x509_from_der_sentinel(
            rt,
            this,
            "__tls_local_certificate_der_hex",
        ))
    });
    register_method(rt, socket, "getPeerX509Certificate", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(tls_peer_x509_chain(rt, this))
    });
    register_method(rt, socket, "getFinished", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        match rt.object_get(this, "__tls_local_finished_hex") {
            Value::String(s) => Ok(hex_to_bytes(s.as_str())
                .map(|bytes| net_buffer_from_bytes(rt, &bytes))
                .unwrap_or(Value::Undefined)),
            _ => Ok(Value::Undefined),
        }
    });
    register_method(rt, socket, "getPeerFinished", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        match rt.object_get(this, "__tls_peer_finished_hex") {
            Value::String(s) => Ok(hex_to_bytes(s.as_str())
                .map(|bytes| net_buffer_from_bytes(rt, &bytes))
                .unwrap_or(Value::Undefined)),
            _ => Ok(Value::Undefined),
        }
    });
    register_method(rt, socket, "getEphemeralKeyInfo", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(rt.object_get(this, "__tls_ephemeral_key_info"))
    });
    register_method(rt, socket, "isSessionReused", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        match rt.object_get(this, "__tls_session_reused") {
            Value::Boolean(reused) => Ok(Value::Boolean(reused)),
            _ => Ok(Value::Boolean(false)),
        }
    });

    register_method(rt, socket, "getTLSTicket", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Value::String(hex) = rt.object_get(this, "__tls_session_material_hex") else {
            return Ok(Value::Undefined);
        };
        match hex_to_bytes(hex.as_str()).and_then(|bytes| tls13_session_material_ticket(&bytes)) {
            Some(ticket) => Ok(net_buffer_from_bytes(rt, &ticket)),
            None => Ok(Value::Undefined),
        }
    });
    register_method(rt, socket, "getSharedSigalgs", |rt, _args| {
        let arr = rt.alloc_object(Object::new_array());
        rt.object_set(arr, "length".into(), Value::Number(0.0));
        Ok(Value::Object(arr))
    });
    register_method(rt, socket, "setMaxSendFragment", |_rt, args| {
        let this = match _rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        match args.first() {

            Some(Value::Number(n)) if *n >= 512.0 && *n <= 16384.0 => {
                _rt.set_engine_sentinel(this, "__tls_max_send_fragment", Value::Number(n.floor()));
                if let Some(id) = tls_sconn_id_of(_rt, this) {
                    let agent_id = _rt.agent_id();
                    TLS_SERVER_CONNS.with(|conns| {
                        if let Some(conn) = conns
                            .borrow_mut()
                            .get_mut(id)
                            .and_then(|slot| slot.as_mut())
                        {
                            if conn.agent_id == agent_id {
                                conn.max_send_fragment = Some(n.floor() as usize);
                            }
                        }
                    });
                }
                if let Some(id) = tls_id_of(_rt, this) {
                    let agent_id = _rt.agent_id();
                    TLS_SESSIONS.with(|sessions| {
                        if let Some(rec) = sessions
                            .borrow_mut()
                            .get_mut(id)
                            .and_then(|slot| slot.as_mut())
                        {
                            if rec.agent_id == agent_id {
                                rec.max_send_fragment = Some(n.floor() as usize);
                            }
                        }
                    });
                }
                Ok(Value::Boolean(true))
            }

            Some(Value::Number(n))
                if !n.is_finite()
                    || n.fract() != 0.0
                    || *n < -2147483648.0
                    || *n > 2147483647.0 =>
            {
                Err(node_range_code_error(
                    _rt,
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"size\" is out of range. It must be an integer. Received {}",
                        if n.is_nan() {
                            "NaN".to_string()
                        } else if n.is_infinite() {
                            if *n > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
                        } else if n.fract() == 0.0 {
                            format!("{}", *n as i64)
                        } else {
                            format!("{n}")
                        }
                    ),
                ))
            }
            Some(Value::Number(_)) => Ok(Value::Boolean(false)),
            other => {
                let received = match other {
                    Some(value) => node_type_name(value),
                    None => "undefined",
                };
                Err(node_type_code_error(
                    _rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"size\" argument must be of type number. Received {received}"),
                ))
            }
        }
    });
    register_method(rt, socket, "enableTrace", |_rt, _args| Ok(Value::Undefined));
    register_method(rt, socket, "disableRenegotiation", |_rt, _args| {
        Ok(Value::Undefined)
    });
    register_method(rt, socket, "renegotiate", |rt, args| match args.first() {
        Some(Value::Object(_)) => {

            let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !matches!(callback, Value::Undefined) && !rt.is_callable(&callback) {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"callback\" argument must be of type function. Received {}",
                        node_type_name(&callback)
                    ),
                ));
            }
            if rt.is_callable(&callback) {
                let this = rt.current_this();
                let tls13 = match this {
                    Value::Object(this) => !matches!(
                        rt.object_get(this, "__tls_protocol"),
                        Value::String(ref p) if p.as_str() == "TLSv1.2"
                    ),
                    _ => true,
                };
                let err = if tls13 {
                    make_tls_record_error(rt, "ERR_SSL_WRONG_SSL_VERSION", "", "wrong ssl version")
                } else {
                    let err = make_err(
                        rt,
                        "TLS session renegotiation is unsupported by this TLS implementation"
                            .into(),
                    );
                    if let Value::Object(id) = err {
                        rt.object_set(
                            id,
                            "code".into(),
                            js_string("ERR_TLS_RENEGOTIATION_UNSUPPORTED"),
                        );
                    }
                    err
                };
                if tls13 {
                    if let Value::Object(id) = err {
                        rt.object_set(
                            id,
                            "message".into(),
                            js_string("error:0A00010A:SSL routines::wrong ssl version"),
                        );
                    }
                }
                let set_immediate = rt.global_get("setImmediate");
                if rt.is_callable(&set_immediate) {
                    rt.call_function(set_immediate, Value::Undefined, vec![callback, err])?;
                }
            }
            Ok(Value::Boolean(false))
        }
        Some(other) => Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"options\" argument must be of type object. Received {}",
                node_type_name(other)
            ),
        )),
        None => Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options\" argument must be of type object. Received undefined",
        )),
    });

    register_method(rt, socket, "setKeyCert", |rt, args| {
        if let (Value::Object(this), Some(Value::Object(context))) =
            (rt.current_this(), args.first())
        {
            rt.set_engine_sentinel(this, "__tls_set_key_cert", Value::Object(*context));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, socket, "setServername", |rt, args| match args.first() {
        Some(Value::String(_))
            if matches!(
                rt.object_get(
                    match rt.current_this() {
                        Value::Object(this) => this,
                        _ => return Ok(Value::Undefined),
                    },
                    "__tls_constructed_server"
                ),
                Value::Boolean(true)
            ) =>
        {
            Err(node_code_error(
                rt,
                "ERR_TLS_SNI_FROM_SERVER",
                "Cannot issue SNI from a TLS server-side socket",
            ))
        }
        Some(Value::String(_)) => Ok(Value::Undefined),
        Some(other) => {
            let received = tls_credential_type_description(rt, other);
            Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"name\" argument must be of type string. Received {received}"),
            ))
        }
        None => Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"name\" argument must be of type string. Received undefined",
        )),
    });
    register_method(rt, socket, "setSession", |rt, args| match args.first() {

        Some(Value::Null) => Err(node_type_code_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "Session must be a buffer",
        )),
        Some(Value::Object(id)) if rt.typed_array_view_bytes(*id).is_some() => {
            if let Value::Object(this) = rt.current_this() {
                let bytes = rt.typed_array_view_bytes(*id).unwrap_or_default();
                if !bytes.starts_with(b"CRS1")
                    && !bytes.starts_with(b"CRS2")
                    && !bytes.starts_with(b"CRS3")
                    && !bytes.starts_with(b"CRS4")
                {
                    return Ok(Value::Undefined);
                }
                rt.set_engine_sentinel(this, "__tls_pending_session", Value::Object(*id));
                let agent_id = rt.agent_id();
                PENDING_TLS_CONNECTS.with(|pending| {
                    for slot in pending.borrow_mut().iter_mut() {
                        let Some(connect) = slot.as_mut() else {
                            continue;
                        };
                        if connect.agent_id == agent_id && connect.socket == this {
                            connect.consumed_session = Some(bytes.clone());
                            break;
                        }
                    }
                });
            }
            Ok(Value::Undefined)
        }
        _ => Ok(Value::Undefined),
    });
    register_method(rt, socket, "getSession", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(tls_session_material(rt, this))
    });
    register_method(rt, socket, "exportKeyingMaterial", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let len = match args.first() {
            Some(Value::Number(n)) if *n >= 1.0 && *n <= u16::MAX as f64 => *n as usize,
            Some(Value::Number(n)) => {
                return Err(node_range_code_error(
                    rt,
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"length\" is out of range. It must be >= 1 && <= {}. Received {}",
                        u16::MAX,
                        *n
                    ),
                ))
            }
            Some(other) => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"length\" argument must be of type number. Received {}",
                        node_type_name(other)
                    ),
                ))
            }
            None => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"length\" argument must be of type number. Received undefined",
                ))
            }
        };
        let label = match args.get(1) {
            Some(Value::String(label)) => label.as_str().to_string(),
            Some(other) => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"label\" argument must be of type string. Received {}",
                        node_type_name(other)
                    ),
                ))
            }
            None => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"label\" argument must be of type string. Received undefined",
                ))
            }
        };

        let established = matches!(
            rt.object_get(this, "_secureEstablished"),
            Value::Boolean(true)
        ) || tls_exporter_master_secret(rt, this).is_some();
        if !established {
            return Err(node_code_error(
                rt,
                "ERR_TLS_INVALID_STATE",
                "TLS socket connection must be securely established",
            ));
        }
        let secret = tls_exporter_master_secret(rt, this).ok_or_else(|| {
            RuntimeError::TypeError(
                "TLSSocket.exportKeyingMaterial is only available for TLS 1.3 sessions".into(),
            )
        })?;
        let context = match args.get(2) {
            Some(Value::Object(_)) => write_bytes(rt, args.get(2)),
            Some(other) => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"context\" argument must be an instance of Buffer, TypedArray, or DataView. Received {}",
                        node_type_name(other)
                    ),
                ))
            }
            None => Vec::new(),
        };

        let hash = HashAlgorithm::for_secret_len(secret.len()).unwrap_or(HashAlgorithm::Sha256);
        let out = export_keying_material_tls13(hash, &secret, label.as_bytes(), &context, len)
            .map_err(|e| RuntimeError::TypeError(format!("TLSSocket.exportKeyingMaterial: {e}")))?;
        Ok(net_buffer_from_bytes(rt, &out))
    });
}

fn install_constructed_tls_socket_stream_shape(rt: &mut Runtime, socket: ObjectRef) {
    for name in ["ref", "unref"] {
        register_method(rt, socket, name, |rt, _args| Ok(rt.current_this()));
    }
    register_method(rt, socket, "pipe", |rt, args| {
        Ok(args.first().cloned().unwrap_or_else(|| rt.current_this()))
    });
    register_method(rt, socket, "address", |rt, _args| {
        let out = new_object(rt);
        rt.object_set(out, "address".into(), Value::Undefined);
        rt.object_set(out, "family".into(), Value::Undefined);
        rt.object_set(out, "port".into(), Value::Undefined);
        Ok(Value::Object(out))
    });
}

thread_local! {

    static SERVER_TICKET_KEYS: RefCell<std::collections::HashMap<(AgentId, ObjectRef), Vec<u8>>> =
        RefCell::new(std::collections::HashMap::new());

    static TICKET_STORES: RefCell<std::collections::HashMap<(AgentId, Vec<u8>), Vec<Tls13StoredTicket>>> =
        RefCell::new(std::collections::HashMap::new());
}

fn set_server_ticket_keys(rt: &mut Runtime, server: ObjectRef, bytes: &[u8]) -> Value {
    let buf = net_buffer_from_bytes(rt, bytes);
    rt.set_engine_sentinel(server, "__tls_ticket_keys", buf.clone());
    let agent_id = rt.agent_id();
    SERVER_TICKET_KEYS.with(|keys| keys.borrow_mut().insert((agent_id, server), bytes.to_vec()));
    buf
}

fn tls_ticket_keys(rt: &mut Runtime, server: ObjectRef) -> Value {
    match rt.object_get(server, "__tls_ticket_keys") {
        Value::Object(id) if rt.obj(id).is_buffer => Value::Object(id),
        _ => {
            let mut keys = vec![0u8; 48];
            let _ = rusty_web_crypto::get_random_values(&mut keys);
            set_server_ticket_keys(rt, server, &keys)
        }
    }
}

fn server_ticket_store_key(agent_id: AgentId, server: ObjectRef) -> Option<(AgentId, Vec<u8>)> {
    SERVER_TICKET_KEYS
        .with(|keys| keys.borrow().get(&(agent_id, server)).cloned())
        .map(|keys| (agent_id, keys))
}

fn server_tickets(agent_id: AgentId, server: ObjectRef) -> Vec<Tls13StoredTicket> {
    let Some(key) = server_ticket_store_key(agent_id, server) else {
        return Vec::new();
    };
    TICKET_STORES.with(|stores| stores.borrow().get(&key).cloned().unwrap_or_default())
}

fn store_server_tickets(agent_id: AgentId, server: ObjectRef, tickets: Vec<Tls13StoredTicket>) {
    if let Some(key) = server_ticket_store_key(agent_id, server) {
        TICKET_STORES.with(|stores| stores.borrow_mut().insert(key, tickets));
    }
}

fn install_tls_server_prototype_methods(rt: &mut Runtime, server: ObjectRef) {
    register_method(rt, server, "addContext", |_rt, _args| Ok(Value::Undefined));
    register_method(rt, server, "setSecureContext", |_rt, _args| {
        Ok(Value::Undefined)
    });
    register_method(rt, server, "getTicketKeys", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        Ok(tls_ticket_keys(rt, this))
    });
    register_method(rt, server, "setTicketKeys", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let bytes = match args.first() {
            Some(Value::Object(id)) => match rt.typed_array_view_bytes(*id) {
                Some(bytes) => bytes,
                None => return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"keys\" argument must be an instance of Buffer, TypedArray, or DataView.",
                )),
            },
            _ => {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"keys\" argument must be an instance of Buffer, TypedArray, or DataView.",
                ))
            }
        };
        if bytes.len() != 48 {
            return Err(node_code_error(
                rt,
                "ERR_INTERNAL_ASSERTION",
                "Session ticket keys must be a 48-byte buffer",
            ));
        }

        set_server_ticket_keys(rt, this, &bytes);
        Ok(Value::Undefined)
    });
    register_method(rt, server, "_getServerData", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let out = new_object(rt);
        let keys = tls_ticket_keys(rt, this);
        rt.object_set(out, "ticketKeys".into(), keys);
        Ok(Value::Object(out))
    });
    register_method(rt, server, "_setServerData", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(Value::Object(data)) = args.first() {
            if let Value::Object(keys) = rt.object_get(*data, "ticketKeys") {
                if let Some(bytes) = rt.typed_array_view_bytes(keys) {
                    if bytes.len() == 48 {
                        set_server_ticket_keys(rt, this, &bytes);
                    }
                }
            }
        }
        Ok(Value::Undefined)
    });
}

fn apply_client_tls_session_metadata(
    rt: &mut Runtime,
    socket: ObjectRef,
    session: &TlsSession<TcpTlsTransport>,
    server_name: &str,
    insecure: bool,
    constructed_client: bool,
) {
    rt.object_set(socket, "encrypted".into(), Value::Boolean(true));
    rt.object_set(
        socket,
        "authorized".into(),
        Value::Boolean(!insecure && session.peer_chain_verified),
    );
    let verification_code = session
        .peer_verification_error
        .as_ref()
        .map(tls_verification_error_code);
    rt.object_set(
        socket,
        "authorizationError".into(),
        if let Some(code) = verification_code {
            js_string(code)
        } else if insecure {
            js_string("DEPTH_ZERO_SELF_SIGNED_CERT")
        } else {
            Value::Null
        },
    );
    if constructed_client {
        let ssl = new_object(rt);
        let code = verification_code.map(str::to_owned);
        register_method(rt, ssl, "verifyError", move |rt, _args| {
            Ok(match &code {
                Some(code) => {
                    let error = make_err(rt, "TLS certificate verification failed".into());
                    if let Value::Object(error) = error {
                        rt.object_set(error, "code".into(), js_string(code.clone()));
                        Value::Object(error)
                    } else {
                        error
                    }
                }
                None => Value::Null,
            })
        });
        rt.object_set(socket, "ssl".into(), Value::Object(ssl));
    }
    let cipher = tls_cipher_descriptor(rt, session.cipher_suite, session.tls12);
    rt.set_engine_sentinel(socket, "__tls_cipher", cipher);
    rt.set_engine_sentinel(socket, "__tls_protocol", tls_protocol_value(session.tls12));

    let peer = peer_certificate_object(rt, session.peer_certificate_chain.first());
    rt.set_engine_sentinel(socket, "__tls_peer_certificate", peer);
    let detailed = peer_certificate_chain_object(rt, &session.peer_certificate_chain);
    rt.set_engine_sentinel(socket, "__tls_peer_certificate_detailed", detailed);
    if let Some(cert) = session.peer_certificate.as_ref() {
        rt.set_engine_sentinel(
            socket,
            "__tls_peer_certificate_der_hex",
            js_string(hex_lower(&cert.raw_der)),
        );
    }

    if !session.peer_certificate_chain.is_empty() {
        let chain = session
            .peer_certificate_chain
            .iter()
            .map(|cert| hex_lower(&cert.raw_der))
            .collect::<Vec<_>>()
            .join(",");
        rt.set_engine_sentinel(
            socket,
            "__tls_peer_certificate_chain_der_hex",
            js_string(chain),
        );
    }
    let local = peer_certificate_object(rt, None);
    rt.set_engine_sentinel(socket, "__tls_local_certificate", local);
    set_tls_ephemeral_key_info(rt, socket, session.selected_group);
    if let Some(alpn) = &session.selected_alpn {
        rt.object_set(
            socket,
            "alpnProtocol".into(),
            js_string(String::from_utf8_lossy(alpn).to_string()),
        );
    } else {
        rt.object_set(socket, "alpnProtocol".into(), Value::Boolean(false));
    }
    if let Some(finished) = &session.local_finished {
        rt.set_engine_sentinel(
            socket,
            "__tls_local_finished_hex",
            js_string(hex_lower(finished)),
        );
    }
    if let Some(finished) = &session.peer_finished {
        rt.set_engine_sentinel(
            socket,
            "__tls_peer_finished_hex",
            js_string(hex_lower(finished)),
        );
    }

    if session.tls12 {
        tls_store_session_material(
            rt,
            socket,
            true,
            session.cipher_suite,
            session.local_finished.as_deref(),
            session.peer_finished.as_deref(),
        );
    }
    if let Some(ticket) = session.session_ticket.as_ref() {
        if let Some(encoded) = ticket.encode_for_host(server_name) {
            set_tls_session_material_bytes(rt, socket, &encoded);
        }
    } else if !session.tls12 && !session.session_reused {

        tls_store_session_material(
            rt,
            socket,
            false,
            session.cipher_suite,
            session.local_finished.as_deref(),
            session.peer_finished.as_deref(),
        );
    }
    rt.set_engine_sentinel(
        socket,
        "__tls_session_reused",
        Value::Boolean(session.session_reused),
    );
}

pub(crate) fn tls_verification_error_code(error: &TlsError) -> &'static str {
    match error {
        TlsError::NoIssuerFound | TlsError::TrustAnchorNotFound => {
            "UNABLE_TO_VERIFY_LEAF_SIGNATURE"
        }
        TlsError::SelfSignedNotInTrust => "DEPTH_ZERO_SELF_SIGNED_CERT",
        TlsError::IssuerNotFoundLocally => "UNABLE_TO_GET_ISSUER_CERT_LOCALLY",
        TlsError::IssuerCertNotFound => "UNABLE_TO_GET_ISSUER_CERT",
        TlsError::SelfSignedInChain => "SELF_SIGNED_CERT_IN_CHAIN",
        TlsError::ValidityExpired => "CERT_HAS_EXPIRED",
        TlsError::CertificateRevoked => "CERT_REVOKED",
        TlsError::CertificatePurposeMismatch => "INVALID_PURPOSE",
        TlsError::CertificateNameMismatch(_)
        | TlsError::CertificateNameMismatchWithCertificate { .. }
        | TlsError::NonCanonicalIpHostname(_) => "ERR_TLS_CERT_ALTNAME_INVALID",
        _ => "UNABLE_TO_VERIFY_LEAF_SIGNATURE",
    }
}

fn apply_server_tls_session_metadata(
    rt: &mut Runtime,
    socket: ObjectRef,
    selected_alpn: Option<Vec<u8>>,
    local_finished: Option<Vec<u8>>,
    peer_finished: Option<Vec<u8>>,
    local_certificate_der: Option<Vec<u8>>,
) {
    rt.object_set(socket, "encrypted".into(), Value::Boolean(true));

    rt.object_set(socket, "_secureEstablished".into(), Value::Boolean(true));
    rt.object_set(socket, "authorized".into(), Value::Boolean(false));
    rt.object_set(socket, "authorizationError".into(), Value::Null);
    let suite = match rt.object_get(socket, "__tls_server_suite") {
        Value::Number(suite) => suite as u16,
        _ => rusty_tls::CIPHER_AES_128_GCM_SHA256,
    };

    let tls12 = suite >> 8 == 0xC0;
    let cipher = tls_cipher_descriptor(rt, suite, tls12);
    rt.set_engine_sentinel(socket, "__tls_cipher", cipher);
    rt.set_engine_sentinel(socket, "__tls_protocol", tls_protocol_value(tls12));
    let peer = peer_certificate_object(rt, None);
    rt.set_engine_sentinel(socket, "__tls_peer_certificate", peer);
    let detailed = peer_certificate_object(rt, None);
    rt.set_engine_sentinel(socket, "__tls_peer_certificate_detailed", detailed);
    let local_cert = local_certificate_der
        .as_deref()
        .and_then(|der| rusty_x509::parse_certificate(der).ok());
    let local = peer_certificate_object(rt, local_cert.as_ref());
    rt.set_engine_sentinel(socket, "__tls_local_certificate", local);
    if let Some(der) = local_certificate_der.as_deref() {
        rt.set_engine_sentinel(
            socket,
            "__tls_local_certificate_der_hex",
            js_string(hex_lower(der)),
        );
    }

    rt.set_engine_sentinel(socket, "__tls_ephemeral_key_info", Value::Null);
    if let Some(alpn) = selected_alpn {
        rt.object_set(
            socket,
            "alpnProtocol".into(),
            js_string(String::from_utf8_lossy(&alpn).to_string()),
        );
    } else {
        rt.object_set(socket, "alpnProtocol".into(), Value::Boolean(false));
    }
    if let Some(finished) = local_finished.as_ref() {
        rt.set_engine_sentinel(
            socket,
            "__tls_local_finished_hex",
            js_string(hex_lower(finished)),
        );
    }
    if let Some(finished) = peer_finished.as_ref() {
        rt.set_engine_sentinel(
            socket,
            "__tls_peer_finished_hex",
            js_string(hex_lower(finished)),
        );
    }
    tls_store_session_material(
        rt,
        socket,
        false,
        rusty_tls::CIPHER_AES_128_GCM_SHA256,
        local_finished.as_deref(),
        peer_finished.as_deref(),
    );
}

struct TlsRecord {
    agent_id: AgentId,
    session: TlsSession<TcpTlsTransport>,
    accumulator: Vec<u8>,
    socket: ObjectRef,
    realm: usize,
    max_send_fragment: Option<usize>,
    server_name: String,
    tls13_ticket_identity: Option<Vec<u8>>,

    write_shutdown: bool,

    peer_ended: bool,

    fin_pending: bool,

    close_pending: bool,
}

fn client_shutdown_write_when_drained(record: &mut TlsRecord) {
    if matches!(record.session.flush_pending(), Ok(true)) {
        let _ = record.session.transport.shutdown_write();
        record.fin_pending = false;
    } else {
        record.fin_pending = true;
    }
}

fn tls_exporter_master_secret(rt: &Runtime, socket: ObjectRef) -> Option<rusty_tls::TlsSecret> {
    let agent_id = rt.agent_id();
    let client_secret = TLS_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .find(|session| session.agent_id == agent_id && session.socket == socket)
            .and_then(|session| session.session.exporter_master_secret.clone())
    });
    client_secret.or_else(|| {
        TLS_SERVER_CONNS.with(|connections| {
            connections
                .borrow()
                .iter()
                .flatten()
                .find(|connection| connection.agent_id == agent_id && connection.socket == socket)
                .and_then(|connection| connection.exporter_master_secret.clone())
        })
    })
}

struct PendingTlsConnect {
    agent_id: AgentId,
    rx: std::sync::mpsc::Receiver<Result<TlsSession<TcpTlsTransport>, TlsConnectWorkerError>>,
    start_tx: Option<std::sync::mpsc::Sender<Option<Vec<u8>>>>,

    tcp_connected_rx: Option<std::sync::mpsc::Receiver<()>>,

    dialed_stream: std::sync::Arc<Mutex<Option<std::net::TcpStream>>>,
    socket: ObjectRef,
    callback: Value,
    check_server_identity: Value,
    server_name: String,
    insecure: bool,
    realm: usize,
    root_key: String,
    consumed_session: Option<Vec<u8>>,

    pending_writes: Vec<Vec<u8>>,
}

#[derive(Debug)]
enum TlsConnectWorkerError {
    Text(String),
    Verification(TlsError),
}

impl From<String> for TlsConnectWorkerError {
    fn from(message: String) -> Self {
        Self::Text(message)
    }
}

thread_local! {
    static TLS_SESSIONS: RefCell<Vec<Option<TlsRecord>>> = const { RefCell::new(Vec::new()) };
    static PENDING_TLS_CONNECTS: RefCell<Vec<Option<PendingTlsConnect>>> =
        const { RefCell::new(Vec::new()) };
    static NEXT_PENDING_TLS_CONNECT_ID: RefCell<u64> = const { RefCell::new(1) };

    static PENDING_SERVER_KEYLOG: RefCell<Vec<(ObjectRef, Vec<String>)>> =
        const { RefCell::new(Vec::new()) };
    static JS_STREAM_SOCKET_ROOTS: RefCell<Vec<(AgentId, ObjectRef)>> = const { RefCell::new(Vec::new()) };
}

fn is_js_duplex_transport(rt: &Runtime, socket: ObjectRef) -> bool {
    !matches!(rt.object_get(socket, "__net_stream_id"), Value::Number(_))
        && !matches!(rt.object_get(socket, "connecting"), Value::Boolean(true))
        && rt.is_callable(&rt.object_get(socket, "write"))
        && rt.is_callable(&rt.object_get(socket, "on"))
}

struct DuplexBridge {
    agent_id: AgentId,
    duplex: ObjectRef,
    from_tls: std::sync::mpsc::Receiver<Vec<u8>>,
    ended: bool,
}

thread_local! {

    static DUPLEX_BRIDGES: RefCell<Vec<DuplexBridge>> = const { RefCell::new(Vec::new()) };
}

fn install_duplex_bridge(rt: &mut Runtime, duplex: ObjectRef, peer: rusty_tls::ChannelPeer) {
    let rusty_tls::ChannelPeer { to_tls, from_tls } = peer;
    let data_sender = to_tls.clone();
    let on_data = make_callable(rt, "tls duplex transport data", move |rt, args| {
        let bytes = write_bytes(rt, args.first());
        if !bytes.is_empty() {
            let _ = data_sender.send(bytes);
        }
        Ok(Value::Undefined)
    });
    let end_sender = to_tls.clone();
    let on_end = make_callable(rt, "tls duplex transport end", move |_rt, _args| {
        let _ = end_sender.send(Vec::new());
        Ok(Value::Undefined)
    });
    let close_sender = to_tls;
    let on_close = make_callable(rt, "tls duplex transport close", move |_rt, _args| {
        let _ = close_sender.send(Vec::new());
        Ok(Value::Undefined)
    });
    net_emit_add_listener(rt, duplex, "data", Value::Object(on_data));
    net_emit_add_listener(rt, duplex, "end", Value::Object(on_end));
    net_emit_add_listener(rt, duplex, "close", Value::Object(on_close));
    let agent_id = rt.agent_id();
    DUPLEX_BRIDGES.with(|bridges| {
        bridges.borrow_mut().push(DuplexBridge {
            agent_id,
            duplex,
            from_tls,
            ended: false,
        })
    });
}

fn pump_duplex_bridges(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let agent_id = rt.agent_id();
    let mut work: Vec<(ObjectRef, Vec<Vec<u8>>)> = Vec::new();
    DUPLEX_BRIDGES.with(|bridges| {
        let mut bridges = bridges.borrow_mut();
        for bridge in bridges
            .iter_mut()
            .filter(|b| b.agent_id == agent_id && !b.ended)
        {
            let mut chunks = Vec::new();
            loop {
                match bridge.from_tls.try_recv() {
                    Ok(chunk) => {
                        let end = chunk.is_empty();
                        chunks.push(chunk);
                        if end {
                            bridge.ended = true;
                            break;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        bridge.ended = true;
                        break;
                    }
                }
            }
            if !chunks.is_empty() {
                work.push((bridge.duplex, chunks));
            }
        }
        bridges.retain(|b| !(b.agent_id == agent_id && b.ended));
    });
    let moved = !work.is_empty();
    for (duplex, chunks) in work {
        for chunk in chunks {
            if chunk.is_empty() {
                let end = rt.object_get(duplex, "end");
                if rt.is_callable(&end) {
                    rt.call_function(end, Value::Object(duplex), Vec::new())?;
                }
            } else {
                let buf = net_buffer_from_bytes(rt, &chunk);
                let write = rt.object_get(duplex, "write");
                if rt.is_callable(&write) {
                    rt.call_function(write, Value::Object(duplex), vec![buf])?;
                }
            }
        }
    }
    Ok(moved)
}

#[cfg(unix)]
struct SocketpairBridge {
    agent_id: AgentId,
    stream: ObjectRef,
    pair: std::os::unix::net::UnixStream,
    inbound: Vec<u8>,
    inbound_end: bool,
    done: bool,
}

#[cfg(unix)]
thread_local! {
    static SOCKETPAIR_BRIDGES: RefCell<Vec<Rc<RefCell<SocketpairBridge>>>> =
        const { RefCell::new(Vec::new()) };
}

#[cfg(unix)]
fn socketpair_bridge_flush_inbound(bridge: &mut SocketpairBridge) {
    use std::io::Write;
    while !bridge.inbound.is_empty() {
        match bridge.pair.write(&bridge.inbound) {
            Ok(0) => break,
            Ok(n) => {
                bridge.inbound.drain(0..n);
            }
            Err(_) => break,
        }
    }
    if bridge.inbound.is_empty() && bridge.inbound_end {
        let _ = bridge.pair.shutdown(std::net::Shutdown::Write);
    }
}

#[cfg(unix)]
fn install_socketpair_bridge(
    rt: &mut Runtime,
    stream: ObjectRef,
    pair: std::os::unix::net::UnixStream,
) -> Result<(), RuntimeError> {
    pair.set_nonblocking(true)
        .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?;
    let bridge = Rc::new(RefCell::new(SocketpairBridge {
        agent_id: rt.agent_id(),
        stream,
        pair,
        inbound: Vec::new(),
        inbound_end: false,
        done: false,
    }));
    if tls_sconn_id_of(rt, stream).is_some() {

        rt.set_engine_sentinel(stream, "__tls_adopted_by_server", Value::Boolean(true));
    } else {
        let feed = bridge.clone();
        let on_data = make_callable(rt, "tls server adopted stream data", move |rt, args| {
            let bytes = write_bytes(rt, args.first());
            let mut bridge = feed.borrow_mut();
            bridge.inbound.extend_from_slice(&bytes);
            socketpair_bridge_flush_inbound(&mut bridge);
            Ok(Value::Undefined)
        });
        net_emit_add_listener(rt, stream, "data", Value::Object(on_data));
    }
    let ender = bridge.clone();
    let on_end = make_callable(rt, "tls server adopted stream end", move |_rt, _args| {
        let mut bridge = ender.borrow_mut();
        bridge.inbound_end = true;
        socketpair_bridge_flush_inbound(&mut bridge);
        Ok(Value::Undefined)
    });
    net_emit_add_listener(rt, stream, "end", Value::Object(on_end));
    SOCKETPAIR_BRIDGES.with(|bridges| bridges.borrow_mut().push(bridge));
    Ok(())
}

#[cfg(unix)]
fn socketpair_bridge_take_data(rt: &Runtime, socket: ObjectRef, chunk: &[u8]) -> bool {
    if !matches!(
        rt.object_get(socket, "__tls_adopted_by_server"),
        Value::Boolean(true)
    ) {
        return false;
    }
    SOCKETPAIR_BRIDGES.with(|bridges| {
        for bridge in bridges.borrow().iter() {
            let mut bridge = bridge.borrow_mut();
            if bridge.stream == socket && !bridge.done {
                bridge.inbound.extend_from_slice(chunk);
                socketpair_bridge_flush_inbound(&mut bridge);
                return true;
            }
        }
        false
    })
}

#[cfg(not(unix))]
fn socketpair_bridge_take_data(_rt: &Runtime, _socket: ObjectRef, _chunk: &[u8]) -> bool {
    false
}

#[cfg(unix)]
fn pump_socketpair_bridges(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    use std::io::Read;
    let agent_id = rt.agent_id();
    let mut work: Vec<(ObjectRef, Vec<u8>, bool)> = Vec::new();
    SOCKETPAIR_BRIDGES.with(|bridges| {
        let mut bridges = bridges.borrow_mut();
        for shared in bridges.iter() {
            let mut bridge = shared.borrow_mut();
            if bridge.agent_id != agent_id || bridge.done {
                continue;
            }
            socketpair_bridge_flush_inbound(&mut bridge);
            let mut out = Vec::new();
            let mut ended = false;
            let mut buf = [0u8; 16384];
            loop {
                match bridge.pair.read(&mut buf) {
                    Ok(0) => {
                        ended = true;
                        break;
                    }
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                    Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        ended = true;
                        break;
                    }
                }
            }
            if ended {
                bridge.done = true;
            }
            if !out.is_empty() || ended {
                work.push((bridge.stream, out, ended));
            }
        }
        bridges.retain(|shared| !shared.borrow().done);
    });
    let moved = !work.is_empty();
    for (stream, out, ended) in work {
        if !out.is_empty() {
            let buf = net_buffer_from_bytes(rt, &out);
            let write = rt.object_get(stream, "write");
            if rt.is_callable(&write) {
                rt.call_function(write, Value::Object(stream), vec![buf])?;
            }
        }
        if ended {
            let end = rt.object_get(stream, "end");
            if rt.is_callable(&end) {
                rt.call_function(end, Value::Object(stream), Vec::new())?;
            }
        }
    }
    Ok(moved)
}

#[cfg(not(unix))]
fn pump_socketpair_bridges(_rt: &mut Runtime) -> Result<bool, RuntimeError> {
    Ok(false)
}

fn retain_js_stream_socket(rt: &Runtime, socket: ObjectRef) {
    JS_STREAM_SOCKET_ROOTS.with(|roots| roots.borrow_mut().push((rt.agent_id(), socket)));
}

fn release_js_stream_socket(rt: &Runtime, socket: ObjectRef) {
    JS_STREAM_SOCKET_ROOTS.with(|roots| {
        roots
            .borrow_mut()
            .retain(|(agent, root)| *agent != rt.agent_id() || *root != socket);
    });
}

fn notify_agent_wake(wake: &Arc<(Mutex<u64>, Condvar)>) {
    let (lock, cv) = &**wake;
    let mut generation = lock.lock().unwrap();
    *generation = generation.wrapping_add(1);
    cv.notify_all();
}

fn register_session(rec: TlsRecord) -> usize {
    TLS_SESSIONS.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(rec));
        v.len() - 1
    })
}

fn tls_id_of(rt: &Runtime, obj: ObjectRef) -> Option<usize> {
    match rt.object_get(obj, "__tls_id") {
        Value::Number(n) => Some(n as usize),
        _ => None,
    }
}

fn next_pending_tls_connect_root_key() -> String {
    let id = NEXT_PENDING_TLS_CONNECT_ID.with(|next| {
        let mut next = next.borrow_mut();
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    });
    format!("tls-connect:{id}")
}

fn has_pending_tls_connect(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    PENDING_TLS_CONNECTS.with(|v| {
        v.borrow()
            .iter()
            .any(|x| x.as_ref().is_some_and(|p| p.agent_id == agent_id))
    })
}

fn tls_abort_error(rt: &mut Runtime) -> Value {
    let err = make_err(rt, "The operation was aborted".into());
    if let Value::Object(id) = err {
        rt.object_set(id, "name".into(), js_string("AbortError"));
        rt.object_set(id, "code".into(), js_string("ABORT_ERR"));
        Value::Object(id)
    } else {
        err
    }
}

fn abort_pending_tls_connect(rt: &mut Runtime, root_key: &str) {
    let agent_id = rt.agent_id();
    let socket = PENDING_TLS_CONNECTS.with(|pending| {
        pending
            .borrow_mut()
            .iter_mut()
            .find(|slot| {
                slot.as_ref().is_some_and(|connect| {
                    connect.agent_id == agent_id && connect.root_key == root_key
                })
            })
            .and_then(|slot| slot.take().map(|connect| connect.socket))
    });
    let Some(socket) = socket else { return };
    let err = tls_abort_error(rt);
    net_emit(rt, socket, "error", vec![err]);
    net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
    rt.release_host_roots(root_key);
    PENDING_TLS_CONNECTS.with(|v| v.borrow_mut().retain(|slot| slot.is_some()));
}

fn tls_emit_client_error(
    rt: &mut Runtime,
    server_object: ObjectRef,
    err: Value,
    socket: ObjectRef,
) {
    rt.object_set(socket, "_secureEstablished".into(), Value::Boolean(false));
    let https = matches!(
        rt.object_get(server_object, "__cruft_https_server"),
        Value::Boolean(true)
    );
    if https {
        if tls_listener_count(rt, server_object, "clientError") > 0 {
            net_emit(
                rt,
                server_object,
                "clientError",
                vec![err.clone(), Value::Object(socket)],
            );
        } else {

            let destroy = rt.object_get(socket, "destroy");
            if rt.is_callable(&destroy) {
                let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
            }
        }
    }
    net_emit(
        rt,
        server_object,
        "tlsClientError",
        vec![err, Value::Object(socket)],
    );
}

pub(crate) fn tls_emit_keylog(
    rt: &mut Runtime,
    emitter: ObjectRef,
    socket: Option<ObjectRef>,
    lines: &[String],
) {
    if lines.is_empty() {
        return;
    }

    if let Ok(path) = std::env::var("CRUFT_TLS_KEYLOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            use std::io::Write;
            for line in lines {
                let _ = writeln!(file, "{line}");
            }
        }
    }
    if tls_listener_count(rt, emitter, "keylog") == 0 {
        return;
    }
    for line in lines {
        let mut bytes = line.as_bytes().to_vec();
        bytes.push(b'\n');
        let buf = net_buffer_from_bytes(rt, &bytes);
        let mut args = vec![buf];
        if let Some(socket) = socket {
            args.push(Value::Object(socket));
        }
        net_emit(rt, emitter, "keylog", args);
    }
}

fn tls_tcp_connect_already_emitted(rt: &mut Runtime, socket: ObjectRef) -> bool {
    matches!(
        rt.object_get(socket, "__tls_tcp_connect_emitted"),
        Value::Boolean(true)
    )
}

fn poll_pending_tls_connect(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    use std::sync::mpsc::TryRecvError;
    let agent_id = rt.agent_id();
    PENDING_TLS_CONNECTS.with(|pending| {
        for slot in pending.borrow_mut().iter_mut() {
            if let Some(connect) = slot.as_mut().filter(|p| p.agent_id == agent_id) {
                if let Some(start_tx) = connect.start_tx.take() {
                    let _ = start_tx.send(connect.consumed_session.clone());
                }
            }
        }
    });

    let tcp_connected: Vec<(ObjectRef, usize)> = PENDING_TLS_CONNECTS.with(|pending| {
        let mut out = Vec::new();
        for connect in pending.borrow_mut().iter_mut().flatten() {
            if connect.agent_id != agent_id {
                continue;
            }
            if let Some(rx) = connect.tcp_connected_rx.as_ref() {
                if rx.try_recv().is_ok() {
                    connect.tcp_connected_rx = None;
                    out.push((connect.socket, connect.realm));
                }
            }
        }
        out
    });
    let emitted_tcp_connect = !tcp_connected.is_empty();
    for (socket, realm) in tcp_connected {
        let prior = rt.enter_realm(realm);
        rt.set_engine_sentinel(socket, "__tls_tcp_connect_emitted", Value::Boolean(true));
        net_emit(rt, socket, "connect", Vec::new());
        rt.exit_realm(prior);
    }
    let done: Option<(
        ObjectRef,
        Value,
        Value,
        String,
        bool,
        usize,
        String,
        Option<Vec<u8>>,
        Vec<Vec<u8>>,
        Result<TlsSession<TcpTlsTransport>, TlsConnectWorkerError>,
    )> = PENDING_TLS_CONNECTS.with(|v| {
        let mut pending = v.borrow_mut();
        for slot in pending.iter_mut() {
            if slot.as_ref().is_some_and(|p| p.agent_id != agent_id) {
                continue;
            }
            let ready = match slot.as_ref() {
                Some(p) => match p.rx.try_recv() {
                    Ok(result) => Some(result),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(Err(TlsConnectWorkerError::Text(
                        "tls.connect worker terminated".to_string(),
                    ))),
                },
                None => None,
            };
            if let Some(result) = ready {
                let p = slot.take().unwrap();
                return Some((
                    p.socket,
                    p.callback,
                    p.check_server_identity,
                    p.server_name,
                    p.insecure,
                    p.realm,
                    p.root_key,
                    p.consumed_session,
                    p.pending_writes,
                    result,
                ));
            }
        }
        None
    });
    let Some((
        socket,
        callback,
        check_server_identity,
        server_name,
        insecure,
        realm,
        root_key,
        consumed_session,
        pending_writes,
        result,
    )) = done
    else {
        return Ok(emitted_tcp_connect);
    };
    let prior = rt.enter_realm(realm);
    match result {
        Ok(session) => {

            let keylog_lines = session.keylog.clone();
            if let Err(e) = session.transport.set_nonblocking(true) {
                let err = make_err(rt, format!("tls: set_nonblocking {e:?}"));
                net_emit(rt, socket, "error", vec![err]);
                net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
            } else {
                tls_emit_keylog(rt, socket, None, &keylog_lines);
                let constructed_client = matches!(
                    rt.object_get(socket, "__tls_constructed_client"),
                    Value::Boolean(true)
                );
                let strict_verification_error = (!insecure && !constructed_client)
                    .then(|| session.peer_verification_error.as_ref())
                    .flatten()
                    .map(tls_verification_error_code);
                apply_client_tls_session_metadata(
                    rt,
                    socket,
                    &session,
                    &server_name,
                    insecure,
                    constructed_client,
                );
                if let Some(peer) = session.transport.tcp_peer_addr() {
                    rt.object_set(
                        socket,
                        "remoteAddress".into(),
                        js_string(peer.ip().to_string()),
                    );
                    rt.object_set(
                        socket,
                        "remotePort".into(),
                        Value::Number(peer.port() as f64),
                    );
                }
                if let Some(local) = session.transport.tcp_local_addr() {
                    rt.object_set(
                        socket,
                        "localAddress".into(),
                        js_string(local.ip().to_string()),
                    );
                    rt.object_set(
                        socket,
                        "localPort".into(),
                        Value::Number(local.port() as f64),
                    );
                }
                if let Some(session_bytes) =
                    consumed_session.filter(|bytes| bytes.starts_with(b"CRS1"))
                {
                    CONSUMED_NODE_TLS_SESSIONS
                        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .insert(session_bytes);
                }

                if insecure
                    && session.peer_chain_verified
                    && !rt.is_callable(&check_server_identity)
                {
                    if let Value::Object(tls) = rt.global_get("tls") {
                        let default_identity = rt.object_get(tls, "checkServerIdentity");
                        if rt.is_callable(&default_identity) {
                            let peer = rt.object_get(socket, "__tls_peer_certificate_detailed");
                            if let Ok(Value::Object(error)) = rt.call_function(
                                default_identity,
                                Value::Undefined,
                                vec![js_string(server_name.clone()), peer],
                            ) {
                                if let Some(code) = object_string_prop(rt, error, "code") {
                                    rt.object_set(
                                        socket,
                                        "authorizationError".into(),
                                        js_string(code),
                                    );
                                }
                            }
                        }
                    }
                }
                if rt.is_callable(&check_server_identity) {
                    let peer = rt.object_get(socket, "__tls_peer_certificate_detailed");
                    let identity_result = rt.call_function(
                        check_server_identity.clone(),
                        Value::Undefined,
                        vec![js_string(server_name.clone()), peer],
                    );
                    match identity_result {
                        Ok(Value::Undefined) => {}
                        Ok(Value::Null) => {}
                        Ok(value) => {
                            let message = match value {
                                Value::Object(obj) => object_string_prop(rt, obj, "message")
                                    .unwrap_or_else(|| "checkServerIdentity rejected".into()),
                                Value::String(s) => s.as_str().to_string(),
                                _ => "checkServerIdentity rejected".into(),
                            };
                            let err = make_err(rt, message);
                            net_emit(rt, socket, "error", vec![err]);
                            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
                            rt.exit_realm(prior);
                            rt.release_host_roots(&root_key);
                            PENDING_TLS_CONNECTS.with(|v| v.borrow_mut().retain(|x| x.is_some()));
                            return Ok(true);
                        }
                        Err(e) => {
                            let err = make_tls_connect_err(
                                rt,
                                format!("tls.connect: checkServerIdentity threw: {e:?}"),
                            );
                            net_emit(rt, socket, "error", vec![err]);
                            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
                            rt.exit_realm(prior);
                            rt.release_host_roots(&root_key);
                            PENDING_TLS_CONNECTS.with(|v| v.borrow_mut().retain(|x| x.is_some()));
                            return Ok(true);
                        }
                    }
                }
                let id = register_session(TlsRecord {
                    agent_id,
                    session,
                    accumulator: Vec::new(),
                    socket,
                    realm,
                    max_send_fragment: None,
                    server_name,
                    tls13_ticket_identity: None,
                    write_shutdown: false,
                    peer_ended: false,
                    fin_pending: false,
                    close_pending: false,
                });
                rt.set_engine_sentinel(socket, "__tls_id", Value::Number(id as f64));
                if !pending_writes.is_empty() {
                    TLS_SESSIONS.with(|sessions| {
                        let mut sessions = sessions.borrow_mut();
                        let Some(Some(record)) = sessions.get_mut(id) else {
                            return;
                        };
                        for bytes in pending_writes {
                            if !send_tls_record_application_data(record, &bytes) {
                                break;
                            }
                        }
                    });
                }
                if matches!(
                    rt.object_get(socket, "__tls_pending_end"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(socket, "__tls_pending_end", Value::Boolean(false));
                    TLS_SESSIONS.with(|sessions| {
                        if let Some(Some(record)) = sessions.borrow_mut().get_mut(id) {
                            let _ = record.session.send_close_notify();
                            client_shutdown_write_when_drained(record);
                            record.write_shutdown = true;
                        }
                    });
                    rt.object_set(socket, "bufferSize".into(), Value::Number(0.0));
                    rt.object_set(socket, "writableLength".into(), Value::Number(0.0));
                    net_emit(rt, socket, "finish", Vec::new());
                }
                let constructed_started = matches!(
                    rt.object_get(socket, "__tls_constructed_started"),
                    Value::Boolean(true)
                );
                if constructed_started && constructed_client {
                    rt.object_set(socket, "readyState".into(), js_string("open"));

                    if !tls_tcp_connect_already_emitted(rt, socket) {
                        net_emit(rt, socket, "connect", Vec::new());
                    }
                    net_emit(rt, socket, "secure", Vec::new());
                    if rt.is_callable(&callback) {
                        if let Err(error) = crate::host_callback::deliver_user_callback(
                            rt,
                            callback.clone(),
                            Value::Object(socket),
                            Vec::new(),
                            Some(&root_key),
                        ) {
                            rt.exit_realm(prior);
                            rt.release_host_roots(&root_key);
                            PENDING_TLS_CONNECTS.with(|v| v.borrow_mut().retain(|x| x.is_some()));
                            return Err(error);
                        }
                    }
                    emit_tls12_client_session_event(rt, socket);
                } else if let Some(code) = strict_verification_error {
                    let error = make_err(rt, "TLS certificate verification failed".into());
                    if let Value::Object(error) = error {
                        rt.object_set(error, "code".into(), js_string(code));
                        net_emit(rt, socket, "error", vec![Value::Object(error)]);
                    } else {
                        net_emit(rt, socket, "error", vec![error]);
                    }
                } else if !constructed_started {
                    rt.object_set(socket, "readyState".into(), js_string("open"));

                    let early_connect = tls_tcp_connect_already_emitted(rt, socket);
                    if !early_connect {
                        net_emit(rt, socket, "connect", Vec::new());
                    }

                    if rt.is_callable(&callback) {
                        if let Err(error) = crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Object(socket),
                            Vec::new(),
                            Some(&root_key),
                        ) {
                            rt.exit_realm(prior);
                            rt.release_host_roots(&root_key);
                            PENDING_TLS_CONNECTS.with(|v| v.borrow_mut().retain(|x| x.is_some()));
                            return Err(error);
                        }
                    }
                    net_emit(rt, socket, "secureConnect", Vec::new());
                    net_emit(rt, socket, "secure", Vec::new());
                    emit_tls12_client_session_event(rt, socket);
                }
            }
        }
        Err(TlsConnectWorkerError::Verification(
            TlsError::CertificateNameMismatchWithCertificate { host, certificate },
        )) => {
            let err = tls_altname_error(rt, tls_altname_reason(&host, &certificate));
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
        }
        Err(TlsConnectWorkerError::Verification(e)) if !matches!(e, TlsError::UnexpectedEnd) => {
            let err = make_tls_connect_err(rt, format!("tls.connect: {e}"));
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
        }
        Err(TlsConnectWorkerError::Verification(_)) => {
            let err = make_err(
                rt,
                "Client network socket disconnected before secure TLS connection was established"
                    .into(),
            );
            if let Value::Object(id) = err {
                rt.object_set(id, "code".into(), js_string("ECONNRESET"));
                let host = rt.object_get(socket, "__tls_connect_host");
                let port = rt.object_get(socket, "__tls_connect_port");
                rt.object_set(id, "host".into(), host);
                rt.object_set(id, "port".into(), port);
                let local_address = rt.object_get(socket, "__tls_connect_local_address");
                rt.object_set(id, "localAddress".into(), local_address);
                let path = rt.object_get(socket, "__tls_connect_path");
                rt.object_set(id, "path".into(), path);
            }
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
        }
        Err(TlsConnectWorkerError::Text(e)) if e.contains("unexpected end of TLS record") => {

            let err = make_err(
                rt,
                "Client network socket disconnected before secure TLS connection was established"
                    .into(),
            );
            if let Value::Object(id) = err {
                rt.object_set(id, "code".into(), js_string("ECONNRESET"));
                let host = rt.object_get(socket, "__tls_connect_host");
                let port = rt.object_get(socket, "__tls_connect_port");
                rt.object_set(id, "host".into(), host);
                rt.object_set(id, "port".into(), port);
                let local_address = rt.object_get(socket, "__tls_connect_local_address");
                rt.object_set(id, "localAddress".into(), local_address);
            }
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
        }
        Err(TlsConnectWorkerError::Text(e)) => {
            let err = make_tls_connect_err(rt, format!("tls.connect: {e}"));
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
        }
    }
    let settled = if matches!(rt.object_get(socket, "__tls_id"), Value::Number(_)) {
        None
    } else {
        Some(tls_write_canceled_error(rt))
    };
    let _ = tls_settle_pending_write_callbacks(rt, socket, settled);
    rt.exit_realm(prior);
    rt.release_host_roots(&root_key);
    PENDING_TLS_CONNECTS.with(|v| v.borrow_mut().retain(|x| x.is_some()));
    Ok(true)
}

fn write_bytes(rt: &mut Runtime, v: Option<&Value>) -> Vec<u8> {
    match v {
        Some(Value::String(s)) => s.as_bytes().to_vec(),
        Some(Value::Object(id)) => {
            let len = rt.array_length(*id);
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                if let Value::Number(n) = rt.object_get(*id, &i.to_string()) {
                    out.push(n as u8);
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

pub(crate) fn parse_alpn_protocols(
    rt: &mut Runtime,
    value: Value,
) -> Result<Option<Vec<Vec<u8>>>, RuntimeError> {
    match value {
        Value::Object(id) => {
            let len = rt.array_length(id);
            if len == 0 {
                return Ok(None);
            }
            let first = rt.object_get(id, "0");
            if matches!(first, Value::Number(_)) {
                let bytes = write_bytes(rt, Some(&Value::Object(id)));
                let mut protocols = Vec::new();
                let mut pos = 0usize;
                while pos < bytes.len() {
                    let n = bytes[pos] as usize;
                    pos += 1;
                    if n == 0 {
                        return Err(node_type_code_error(
                            rt,
                            "ERR_INVALID_ARG_VALUE",
                            "The argument 'ALPNProtocols' must not contain zero-length protocol",
                        ));
                    }
                    if pos + n > bytes.len() {
                        return Err(node_type_code_error(
                            rt,
                            "ERR_INVALID_ARG_VALUE",
                            "The argument 'ALPNProtocols' contains truncated protocol",
                        ));
                    }
                    protocols.push(bytes[pos..pos + n].to_vec());
                    pos += n;
                }
                if protocols.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(protocols))
                }
            } else {
                let mut protocols = Vec::new();
                for i in 0..len {
                    if let Value::String(s) = rt.object_get(id, &i.to_string()) {
                        protocols.push(s.as_bytes().to_vec());
                    }
                }
                if protocols.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(protocols))
                }
            }
        }
        _ => Ok(None),
    }
}

fn send_tls_record_application_data(rec: &mut TlsRecord, bytes: &[u8]) -> bool {
    let max = rec.max_send_fragment.unwrap_or(16384).clamp(1, 16384);
    if bytes.is_empty() {
        return rec.session.send_application_data(bytes).is_ok();
    }
    bytes
        .chunks(max)
        .all(|chunk| rec.session.send_application_data(chunk).is_ok())
}

fn tls_deliver_onread(rt: &mut Runtime, socket: ObjectRef, onread: ObjectRef, chunk: &[u8]) {
    let mut offset = 0;
    while offset < chunk.len() {
        let buffer = match rt.object_get(onread, "buffer") {
            callable if rt.is_callable(&callable) => rt
                .call_function(callable, Value::Object(onread), Vec::new())
                .unwrap_or(Value::Undefined),
            value => value,
        };
        let Value::Object(buffer_id) = buffer else {
            return;
        };
        let capacity = rt
            .typed_array_view_bytes(buffer_id)
            .map(|bytes| bytes.len())
            .unwrap_or(0);
        if capacity == 0 {
            return;
        }
        let piece = &chunk[offset..(offset + capacity).min(chunk.len())];
        for (index, byte) in piece.iter().enumerate() {
            let _ =
                rt.object_set_checked(buffer_id, index.to_string(), Value::Number(*byte as f64));
        }
        offset += piece.len();
        let callback = rt.object_get(onread, "callback");
        if rt.is_callable(&callback) {
            let _ = rt.call_function(
                callback,
                Value::Object(socket),
                vec![Value::Number(piece.len() as f64), Value::Object(buffer_id)],
            );
        }
    }
}

fn tls_deliver_client_data(rt: &mut Runtime, socket: ObjectRef, chunk: &[u8]) {
    if let Value::Object(onread) = rt.object_get(socket, "__tls_onread") {
        tls_deliver_onread(rt, socket, onread, chunk);
        return;
    }
    let paused_reader = crate::net::net_listener_count(rt, socket, "readable") > 0
        && crate::net::net_listener_count(rt, socket, "data") == 0;
    let buf = tls_data_value(rt, socket, chunk);
    if !paused_reader {
        net_emit(rt, socket, "data", vec![buf]);
        return;
    }
    let queue = match rt.object_get(socket, "__tls_read_queue") {
        Value::Object(queue) => queue,
        _ => {
            let queue = rt.alloc_object(Object::new_array());
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.set_engine_sentinel(socket, "__tls_read_queue", Value::Object(queue));
            queue
        }
    };
    let length = rt.array_length(queue);
    rt.object_set(queue, length.to_string(), buf);
    rt.object_set(queue, "length".into(), Value::Number((length + 1) as f64));
    net_emit(rt, socket, "readable", Vec::new());
}

fn tls_socket_read(rt: &mut Runtime, socket: ObjectRef) -> Result<Value, RuntimeError> {
    let Value::Object(queue) = rt.object_get(socket, "__tls_read_queue") else {
        return Ok(Value::Null);
    };
    let length = rt.array_length(queue);
    if length == 0 {
        return Ok(Value::Null);
    }
    let fresh = rt.alloc_object(Object::new_array());
    rt.object_set(fresh, "length".into(), Value::Number(0.0));
    rt.set_engine_sentinel(socket, "__tls_read_queue", Value::Object(fresh));
    if length == 1 {
        return Ok(rt.object_get(queue, "0"));
    }
    if let Value::String(_) = rt.object_get(queue, "0") {
        let mut text = String::new();
        for index in 0..length {
            if let Value::String(part) = rt.object_get(queue, &index.to_string()) {
                text.push_str(part.as_str());
            }
        }
        return Ok(js_string(text));
    }
    let buffer = rt.global_get("Buffer");
    let Value::Object(buffer) = buffer else {
        return Ok(rt.object_get(queue, "0"));
    };
    let concat = rt.object_get(buffer, "concat");
    rt.call_function(concat, Value::Object(buffer), vec![Value::Object(queue)])
}

fn tls_paused_queue_push(rt: &mut Runtime, socket: ObjectRef, chunk: Value) {
    let queue = match rt.object_get(socket, "__tls_paused_queue") {
        Value::Object(queue) => queue,
        _ => {
            let queue = rt.alloc_object(Object::new_array());
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.set_engine_sentinel(socket, "__tls_paused_queue", Value::Object(queue));
            queue
        }
    };
    let length = rt.array_length(queue);
    rt.object_set(queue, length.to_string(), chunk);
    rt.object_set(queue, "length".into(), Value::Number((length + 1) as f64));
}

fn tls_queue_pending_write_callback(rt: &mut Runtime, socket: ObjectRef, callback: Value) {
    let queue = match rt.object_get(socket, "__tls_pending_write_cbs") {
        Value::Object(queue) => queue,
        _ => {
            let queue = rt.alloc_object(Object::new_array());
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.set_engine_sentinel(socket, "__tls_pending_write_cbs", Value::Object(queue));
            queue
        }
    };
    let length = rt.array_length(queue);
    rt.object_set(queue, length.to_string(), callback);
    rt.object_set(queue, "length".into(), Value::Number((length + 1) as f64));
}

fn tls_settle_pending_write_callbacks(
    rt: &mut Runtime,
    socket: ObjectRef,
    error: Option<Value>,
) -> Result<(), RuntimeError> {
    let Value::Object(queue) = rt.object_get(socket, "__tls_pending_write_cbs") else {
        return Ok(());
    };
    rt.set_engine_sentinel(socket, "__tls_pending_write_cbs", Value::Undefined);
    let set_immediate = rt.global_get("setImmediate");
    if !rt.is_callable(&set_immediate) {
        return Ok(());
    }
    for index in 0..rt.array_length(queue) {
        let callback = rt.object_get(queue, &index.to_string());
        if rt.is_callable(&callback) {
            let mut args = vec![callback];
            if let Some(error) = error.clone() {
                args.push(error);
            }
            rt.call_function(set_immediate.clone(), Value::Undefined, args)?;
        }
    }
    Ok(())
}

fn tls_write_canceled_error(rt: &mut Runtime) -> Value {
    let err = make_err(rt, "The operation was aborted".into());
    if let Value::Object(id) = err {
        rt.object_set(id, "code".into(), js_string("ECANCELED"));
    }
    err
}

fn tls_data_value(rt: &mut Runtime, socket: ObjectRef, bytes: &[u8]) -> Value {
    match rt.object_get(socket, "__net_encoding") {
        Value::String(enc) if matches!(enc.as_str(), "utf8" | "utf-8") => {
            js_string(String::from_utf8_lossy(bytes).into_owned())
        }
        Value::String(enc) if enc.as_str() == "ascii" => js_string(
            bytes
                .iter()
                .map(|byte| char::from(byte & 0x7f))
                .collect::<String>(),
        ),
        _ => net_buffer_from_bytes(rt, bytes),
    }
}

fn tls_open_handles(rt: &mut Runtime) -> (bool, bool, bool) {
    let agent_id = rt.agent_id();
    let bridges_active = js_stream_transport_active();
    let has_client_sessions = TLS_SESSIONS.with(|v| {
        v.borrow().iter().any(|s| {
            s.as_ref().is_some_and(|rec| {

                rec.agent_id == agent_id
                    && (!rec.peer_ended || rec.fin_pending)
                    && (bridges_active
                        || !matches!(rec.session.transport, TcpTlsTransport::Channel(_)))
            })
        })
    });
    let has_servers = TLS_SERVERS.with(|v| {
        v.borrow().iter().any(|s| {
            s.as_ref().is_some_and(|rec| {
                rec.agent_id == agent_id
                    && !matches!(
                        rt.object_get(rec.server_object, "__tls_server_refed"),
                        Value::Boolean(false)
                    )
            })
        })
    });
    let has_server_conns = TLS_SERVER_CONNS.with(|c| {
        c.borrow().iter().any(|s| {
            s.as_ref().is_some_and(|rec| {
                rec.agent_id == agent_id
                    && (bridges_active
                        || !matches!(
                            rt.object_get(rec.socket, "__tls_js_stream_backed"),
                            Value::Boolean(true)
                        ))
            })
        })
    });
    (has_client_sessions, has_servers, has_server_conns)
}

pub fn has_refed_handles(rt: &mut Runtime) -> bool {
    let (clients, servers, conns) = tls_open_handles(rt);
    clients || servers || conns || has_pending_tls_connect(rt)
}

pub(crate) fn tls_allow_unauthorized_from_env(rt: &mut Runtime) -> bool {
    let allow =
        crate::os::js_process_env_var(rt, "NODE_TLS_REJECT_UNAUTHORIZED").as_deref() == Some("0");
    if !allow {
        return false;
    }
    let process = match rt.global_get("__cruft_node_process") {
        Value::Object(process) => Some(process),
        _ => match rt.global_get("process") {
            Value::Object(process) => Some(process),
            _ => None,
        },
    };
    let (Some(process), Value::Object(global)) = (process, rt.global_get("globalThis")) else {
        return allow;
    };
    const MARKER: &str = "__cruft_tls_allow_unauthorized_warned";
    if !matches!(rt.object_get(global, MARKER), Value::Boolean(true)) {
        rt.set_engine_sentinel(global, MARKER, Value::Boolean(true));
        let emit_warning = rt.object_get(process, "emitWarning");
        if rt.is_callable(&emit_warning) {
            let _ = rt.call_function(
                emit_warning,
                Value::Object(process),
                vec![js_string(
                    "Setting the NODE_TLS_REJECT_UNAUTHORIZED environment variable to '0' \
                     makes TLS connections and HTTPS requests insecure by disabling \
                     certificate verification.",
                )],
            );
        }
    }
    allow
}

fn retire_expired_https_keep_alive(rt: &mut Runtime) -> bool {
    let agent_id = rt.agent_id();
    let idle: Vec<(u64, ObjectRef, std::time::Instant)> = TLS_SERVER_CONNS.with(|conns| {
        conns
            .borrow()
            .iter()
            .flatten()
            .filter(|conn| conn.agent_id == agent_id && conn.http_server_id.is_some())
            .filter_map(|conn| Some((conn.stream_id, conn.server_object, conn.http_idle_since?)))
            .collect()
    });
    let mut expired = Vec::new();
    for (stream_id, server, since) in idle {
        let mut ms = |key: &str, default: f64| match rt.object_get(server, key) {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n,
            _ => default,
        };
        let timeout = ms("keepAliveTimeout", 0.0);
        if timeout > 0.0
            && since.elapsed().as_secs_f64() * 1000.0
                >= timeout + ms("keepAliveTimeoutBuffer", 1000.0)
        {
            expired.push(stream_id);
        }
    }
    if expired.is_empty() {
        return false;
    }
    let mut retired = Vec::new();
    TLS_SERVER_CONNS.with(|conns| {
        for slot in conns.borrow_mut().iter_mut() {
            let Some(conn) = slot.as_mut() else { continue };
            if conn.agent_id == agent_id
                && conn.http_idle_since.is_some()
                && expired.contains(&conn.stream_id)
            {
                server_conn_shutdown_write(conn);
                retired.push((conn.stream_id, conn.socket, conn.server_object));
                *slot = None;
            }
        }
    });
    for (stream_id, socket, server) in retired {
        let _ = rusty_sockets::handle_close(stream_id);
        net_emit(rt, socket, "close", vec![]);
        finish_tls_server_close_if_drained(rt, server);
    }
    true
}

fn arm_https_connection_timeout(
    rt: &mut Runtime,
    server: ObjectRef,
    socket: ObjectRef,
) -> Result<(), RuntimeError> {

    let timeout = match rt.object_get(server, "timeout") {
        Value::Number(ms) if ms.is_finite() && ms > 0.0 => ms,
        _ => 0.0,
    };
    let on_timeout = crate::register::make_callable(rt, "socketOnTimeout", move |rt, _args| {
        let Value::Object(socket) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if !crate::http::http_socket_on_timeout(rt, socket, Some(server))? {
            let destroy = rt.object_get(socket, "destroy");
            if rt.is_callable(&destroy) {
                rt.call_function(destroy, Value::Object(socket), Vec::new())?;
            }
        }
        Ok(Value::Undefined)
    });
    let on = rt.object_get(socket, "on");
    if rt.is_callable(&on) {
        rt.call_function(
            on,
            Value::Object(socket),
            vec![js_string("timeout"), Value::Object(on_timeout)],
        )?;
    }
    let set_timeout = rt.object_get(socket, "setTimeout");
    if timeout > 0.0 && rt.is_callable(&set_timeout) {
        rt.call_function(
            set_timeout,
            Value::Object(socket),
            vec![Value::Number(timeout)],
        )?;
    }
    Ok(())
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    if retire_expired_https_keep_alive(rt) {
        return Ok(true);
    }
    let progressed = poll_io_dispatch(rt);
    take_tls_listener_throw()?;
    progressed
}

thread_local! {

    static BRIDGE_IDLE_POLLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

const BRIDGE_IDLE_POLL_LIMIT: u32 = 64;

fn js_stream_transport_active() -> bool {
    BRIDGE_IDLE_POLLS.with(|idle| idle.get() < BRIDGE_IDLE_POLL_LIMIT)
}

fn poll_io_dispatch(rt: &mut Runtime) -> Result<bool, RuntimeError> {

    let bridged = pump_duplex_bridges(rt)? | pump_socketpair_bridges(rt)?;
    BRIDGE_IDLE_POLLS.with(|idle| {
        idle.set(if bridged {
            0
        } else {
            idle.get().saturating_add(1)
        })
    });
    if poll_pending_tls_connect(rt)? {
        return Ok(true);
    }
    if bridged {
        return Ok(true);
    }

    let mut server_did = false;
    for _ in 0..8 {
        if !server_poll_io(rt)? {
            break;
        }
        server_did = true;
    }
    enum Ev {
        Data(Vec<u8>, ObjectRef, usize),

        Session(Vec<u8>, Vec<u8>, ObjectRef, usize),
        Close(usize, ObjectRef, usize),
        ProtocolError(usize, ObjectRef, usize),
    }

    let agent_id = rt.agent_id();
    let drained: Vec<(ObjectRef, usize)> = TLS_SESSIONS.with(|v| {
        let mut drained = Vec::new();
        for rec in v.borrow_mut().iter_mut().flatten() {
            if rec.agent_id != agent_id {
                continue;
            }
            let had_pending = rec.session.pending_output_len() > 0;
            if !had_pending && !rec.fin_pending {
                continue;
            }
            match rec.session.flush_pending() {
                Ok(true) => {
                    if rec.fin_pending {
                        let _ = rec.session.transport.shutdown_write();
                        rec.fin_pending = false;
                    }
                    if had_pending {
                        drained.push((rec.socket, rec.realm));
                    }
                }
                Ok(false) => {}
                Err(_) => {
                    rec.fin_pending = false;
                }
            }
        }
        drained
    });
    for (socket, realm) in drained {
        if matches!(
            rt.object_get(socket, "__tls_need_drain"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(socket, "__tls_need_drain", Value::Boolean(false));
            rt.object_set(socket, "writableLength".into(), Value::Number(0.0));
            rt.object_set(socket, "bufferSize".into(), Value::Number(0.0));
            let prior = rt.enter_realm(realm);
            net_emit(rt, socket, "drain", Vec::new());
            rt.exit_realm(prior);
        }
    }
    let ev = TLS_SESSIONS.with(|v| -> Option<Ev> {
        let mut sessions = v.borrow_mut();
        for i in 0..sessions.len() {
            if let Some(rec) = sessions[i].as_mut() {
                if rec.agent_id != rt.agent_id() {
                    continue;
                }
                if rec.peer_ended {
                    continue;
                }
                let (sock, realm) = (rec.socket, rec.realm);

                if !rec.session.tls12 {
                    let issued_unix_millis = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_millis() as u64)
                        .unwrap_or(0);
                    match rec.session.take_tls13_stored_ticket(issued_unix_millis) {
                        Ok(Some(ticket)) => {
                            let ticket_identity = ticket.ticket.ticket.clone();
                            if rec.tls13_ticket_identity.as_ref() != Some(&ticket_identity) {
                                if let Some(encoded) = ticket.encode_for_host(&rec.server_name) {
                                    rec.tls13_ticket_identity = Some(ticket_identity);
                                    return Some(Ev::Session(encoded, Vec::new(), sock, realm));
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(_) => return Some(Ev::ProtocolError(i, sock, realm)),
                    }
                }

                if rec.close_pending {
                    rec.close_pending = false;
                    return Some(Ev::Close(i, sock, realm));
                }
                match rec.session.receive_application_data(&mut rec.accumulator) {
                    Ok(chunk) => {
                        if !rec.session.tls12 {
                            let issued_unix_millis = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|duration| duration.as_millis() as u64)
                                .unwrap_or(0);
                            if let Ok(Some(ticket)) =
                                rec.session.take_tls13_stored_ticket(issued_unix_millis)
                            {
                                let ticket_identity = ticket.ticket.ticket.clone();
                                if rec.tls13_ticket_identity.as_ref() != Some(&ticket_identity) {
                                    if let Some(encoded) = ticket.encode_for_host(&rec.server_name)
                                    {
                                        rec.tls13_ticket_identity = Some(ticket_identity);
                                        return Some(Ev::Session(encoded, chunk, sock, realm));
                                    }
                                }
                            }
                        }
                        if !chunk.is_empty() {
                            return Some(Ev::Data(chunk, sock, realm));
                        }
                    }
                    Err(TlsError::WouldBlock) => {}
                    Err(TlsError::UnexpectedEnd | TlsError::CloseNotify) => {

                        if !rec.session.tls12 && !rec.session.tls13_new_session_tickets.is_empty() {
                            rec.close_pending = true;
                            continue;
                        }
                        return Some(Ev::Close(i, sock, realm));
                    }
                    Err(_) => return Some(Ev::ProtocolError(i, sock, realm)),
                }
            }
        }
        None
    });
    match ev {
        Some(Ev::Session(material, chunk, socket, realm)) => {
            let prior = rt.enter_realm(realm);
            set_tls_session_material_bytes(rt, socket, &material);
            let buf = net_buffer_from_bytes(rt, &material);
            net_emit(rt, socket, "session", vec![buf]);
            if !chunk.is_empty() {
                tls_deliver_client_data(rt, socket, &chunk);
            }
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Ev::Data(chunk, socket, realm)) => {
            let prior = rt.enter_realm(realm);
            tls_deliver_client_data(rt, socket, &chunk);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Ev::Close(idx, socket, realm)) => {

            if let Value::Object(onread) = rt.object_get(socket, "__tls_onread") {
                let buffer = rt.object_get(onread, "buffer");
                if rt.is_callable(&buffer) {
                    let _ = rt.call_function(buffer, Value::Object(onread), Vec::new());
                }
            }
            let allow_half_open =
                matches!(rt.object_get(socket, "allowHalfOpen"), Value::Boolean(true));
            if allow_half_open {
                TLS_SESSIONS.with(|v| {
                    if let Some(Some(record)) = v.borrow_mut().get_mut(idx) {
                        if record.agent_id == rt.agent_id() {
                            record.peer_ended = true;
                        }
                    }
                });
                let prior = rt.enter_realm(realm);
                net_emit(rt, socket, "end", Vec::new());
                rt.exit_realm(prior);
                return Ok(true);
            }

            TLS_SESSIONS.with(|v| {
                if let Some(Some(record)) = v.borrow_mut().get_mut(idx) {
                    if record.agent_id == rt.agent_id() {
                        if !record.write_shutdown {
                            let _ = record.session.send_close_notify();
                            record.write_shutdown = true;
                        }
                        client_shutdown_write_when_drained(record);
                    }
                }
            });
            let prior = rt.enter_realm(realm);
            rt.object_set(socket, "readyState".into(), js_string("closed"));
            rt.object_set(socket, "readable".into(), Value::Boolean(false));
            rt.object_set(socket, "writable".into(), Value::Boolean(false));
            rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
            net_emit(rt, socket, "end", Vec::new());

            rt.object_set(socket, "bufferSize".into(), Value::Undefined);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
            rt.exit_realm(prior);
            TLS_SESSIONS.with(|v| {
                if let Some(s) = v.borrow_mut().get_mut(idx) {
                    if s.as_ref().is_some_and(|rec| rec.agent_id == rt.agent_id()) {
                        *s = None;
                    }
                }
            });
            Ok(true)
        }
        Some(Ev::ProtocolError(idx, socket, realm)) => {
            let prior = rt.enter_realm(realm);

            let err = make_tls_record_error(
                rt,
                "ERR_SSL_SSL/TLS_ALERT_UNEXPECTED_MESSAGE",
                "ssl3_read_bytes",
                "ssl/tls alert unexpected message",
            );

            rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
            rt.object_set(socket, "readable".into(), Value::Boolean(false));
            rt.object_set(socket, "writable".into(), Value::Boolean(false));
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
            rt.exit_realm(prior);
            TLS_SESSIONS.with(|sessions| {
                if let Some(slot) = sessions.borrow_mut().get_mut(idx) {
                    *slot = None;
                }
            });
            Ok(true)
        }
        None => {

            Ok(server_did)
        }
    }
}

fn make_tls_socket(rt: &mut Runtime, realm: usize) -> ObjectRef {
    let _ = realm;
    let obj = new_object(rt);
    install_emitter(rt, obj);
    install_node_js_stream_wrap_shape(rt, obj, Value::Undefined);
    install_tls_socket_introspection_methods(rt, obj);
    rt.object_set(obj, "authorized".into(), Value::Boolean(true));
    rt.object_set(obj, "encrypted".into(), Value::Boolean(true));

    rt.object_set(obj, "readable".into(), Value::Boolean(true));
    rt.object_set(obj, "writable".into(), Value::Boolean(true));
    rt.object_set(obj, "readyState".into(), js_string("opening"));
    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));
    rt.object_set(obj, "timeout".into(), Value::Number(0.0));
    rt.object_set(obj, "allowHalfOpen".into(), Value::Boolean(false));
    rt.object_set(
        obj,
        "readableHighWaterMark".into(),
        Value::Number(64.0 * 1024.0),
    );
    rt.object_set(
        obj,
        "writableHighWaterMark".into(),
        Value::Number(64.0 * 1024.0),
    );
    rt.object_set(obj, "bufferSize".into(), Value::Number(0.0));
    rt.object_set(obj, "writableLength".into(), Value::Number(0.0));

    rt.object_set(obj, "bytesRead".into(), Value::Number(0.0));
    rt.object_set(obj, "bytesWritten".into(), Value::Number(0.0));
    for method in ["pause", "resume"] {
        register_method(rt, obj, method, |rt, _args| Ok(rt.current_this()));
    }

    register_method(rt, obj, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let id = match tls_id_of(rt, this) {
            Some(i) => i,
            None => {
                let bytes = write_bytes(rt, args.first());
                let accepted = PENDING_TLS_CONNECTS.with(|pending| {
                    pending
                        .borrow_mut()
                        .iter_mut()
                        .flatten()
                        .find(|connect| connect.agent_id == rt.agent_id() && connect.socket == this)
                        .map(|connect| {
                            connect.pending_writes.push(bytes);
                            true
                        })
                        .unwrap_or(false)
                });
                if accepted {

                    if let Some(callback) = args
                        .iter()
                        .skip(1)
                        .rev()
                        .find(|value| rt.is_callable(value))
                        .cloned()
                    {
                        tls_queue_pending_write_callback(rt, this, callback);
                    }
                }
                return Ok(Value::Boolean(accepted));
            }
        };
        let bytes = write_bytes(rt, args.first());
        let (ok, queued) = TLS_SESSIONS.with(|v| {
            if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                let ok = rec.agent_id == rt.agent_id()
                    && !rec.write_shutdown
                    && send_tls_record_application_data(rec, &bytes);
                (ok, rec.session.pending_output_len())
            } else {
                (false, 0)
            }
        });

        if ok && queued > 16 * 1024 {
            rt.set_engine_sentinel(this, "__tls_need_drain", Value::Boolean(true));
            rt.object_set(this, "writableLength".into(), Value::Number(queued as f64));
            rt.object_set(this, "bufferSize".into(), Value::Number(queued as f64));
            return Ok(Value::Boolean(false));
        }
        if ok {

            let handle = rt.object_get(this, "_handle");
            if let Value::Object(handle) = handle {
                let queued_now = match rt.object_get(handle, "writeQueueSize") {
                    Value::Number(n) => n,
                    _ => 0.0,
                };
                rt.object_set(
                    handle,
                    "writeQueueSize".into(),
                    Value::Number(queued_now + bytes.len().max(queued) as f64),
                );
            }
            let callback = args
                .iter()
                .skip(1)
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();
            let set_immediate = rt.global_get("setImmediate");
            if rt.is_callable(&set_immediate) {
                let settle = make_callable(rt, "tls client write settle", move |rt, _args| {
                    if let Value::Object(handle) = handle {
                        rt.object_set(handle, "writeQueueSize".into(), Value::Number(0.0));
                    }
                    if let Some(callback) = callback.clone() {
                        rt.call_function(callback, Value::Object(this), Vec::new())?;
                    }
                    Ok(Value::Undefined)
                });
                rt.call_function(set_immediate, Value::Undefined, vec![Value::Object(settle)])?;
            }
            let pending = match rt.object_get(this, "bufferSize") {
                Value::Number(value) => value,
                _ => 0.0,
            };
            rt.object_set(
                this,
                "bufferSize".into(),
                Value::Number(pending + bytes.len() as f64),
            );
            rt.object_set(
                this,
                "writableLength".into(),
                Value::Number(pending + bytes.len() as f64),
            );
        }
        Ok(Value::Boolean(ok))
    });

    register_method(rt, obj, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(id) = tls_id_of(rt, this) {
            let bytes = write_bytes(rt, args.first());
            let release_after_end = TLS_SESSIONS.with(|v| {
                if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                    if rec.agent_id != rt.agent_id() || rec.write_shutdown {
                        return false;
                    }
                    if !bytes.is_empty() {
                        let _ = send_tls_record_application_data(rec, &bytes);
                    }

                    let _ = rec.session.send_close_notify();
                    client_shutdown_write_when_drained(rec);
                    rec.write_shutdown = true;
                    return rec.peer_ended;
                }
                false
            });
            if release_after_end {
                TLS_SESSIONS.with(|v| {
                    if let Some(slot) = v.borrow_mut().get_mut(id) {
                        if slot
                            .as_ref()
                            .is_some_and(|rec| rec.agent_id == rt.agent_id())
                        {
                            *slot = None;
                        }
                    }
                });
            }
        } else {

            let bytes = write_bytes(rt, args.first());
            let agent_id = rt.agent_id();
            let queued = PENDING_TLS_CONNECTS.with(|pending| {
                pending
                    .borrow_mut()
                    .iter_mut()
                    .flatten()
                    .find(|connect| connect.agent_id == agent_id && connect.socket == this)
                    .map(|connect| {
                        if !bytes.is_empty() {
                            connect.pending_writes.push(bytes);
                        }
                        true
                    })
                    .unwrap_or(false)
            });
            if queued {
                rt.set_engine_sentinel(this, "__tls_pending_end", Value::Boolean(true));
                return Ok(rt.current_this());
            }
        }
        rt.object_set(this, "bufferSize".into(), Value::Number(0.0));
        rt.object_set(this, "writableLength".into(), Value::Number(0.0));
        net_emit(rt, this, "finish", Vec::new());
        Ok(rt.current_this())
    });

    register_method(rt, obj, "setEncoding", |rt, args| {
        if let (Value::Object(this), Some(Value::String(enc))) = (rt.current_this(), args.first()) {
            rt.set_engine_sentinel(this, "__net_encoding", Value::String(enc.clone()));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "read", |rt, _args| match rt.current_this() {
        Value::Object(this) => tls_socket_read(rt, this),
        _ => Ok(Value::Null),
    });
    register_method(rt, obj, "setNoDelay", |rt, _a| Ok(rt.current_this()));
    register_method(rt, obj, "setTimeout", |rt, args| {
        if let (Value::Object(this), Some(Value::Number(timeout))) =
            (rt.current_this(), args.first())
        {
            rt.object_set(this, "timeout".into(), Value::Number(*timeout));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "pipe", |rt, args| {
        let source = match rt.current_this() {
            Value::Object(source) => source,
            other => return Ok(other),
        };
        let destination = match args.first() {
            Some(Value::Object(destination)) => *destination,
            _ => return Ok(Value::Object(source)),
        };
        let forward = crate::register::make_callable(rt, "tlsPipeData", move |rt, args| {
            let write = rt.object_get(destination, "write");
            if rt.is_callable(&write) {
                let _ = rt.call_function(write, Value::Object(destination), args.to_vec());
            }
            Ok(Value::Undefined)
        });
        let finish = crate::register::make_callable(rt, "tlsPipeEnd", move |rt, _args| {
            let end = rt.object_get(destination, "end");
            if rt.is_callable(&end) {
                let _ = rt.call_function(end, Value::Object(destination), Vec::new());
            }
            Ok(Value::Undefined)
        });

        net_emit_add_listener(rt, source, "data", Value::Object(forward));
        net_emit_add_listener(rt, source, "end", Value::Object(finish));
        Ok(Value::Object(destination))
    });
    register_method(rt, obj, "destroy", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                return Ok(rt.current_this());
            }
            let destroy_error = match args.first() {
                Some(error @ Value::Object(_)) => Some(error.clone()),
                _ => None,
            };
            if destroy_error.is_some() {
                rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
            }
            rt.object_set(this, "readyState".into(), js_string("closed"));
            rt.object_set(this, "destroyed".into(), Value::Boolean(true));
            rt.object_set(this, "readable".into(), Value::Boolean(false));
            rt.object_set(this, "writable".into(), Value::Boolean(false));
            if let Some(id) = tls_id_of(rt, this) {
                TLS_SESSIONS.with(|v| {
                    if let Some(s) = v.borrow_mut().get_mut(id) {
                        if s.as_ref().is_some_and(|rec| rec.agent_id == rt.agent_id()) {
                            *s = None;
                        }
                    }
                });
            }

            if let Some(id) = tls_sconn_id_of(rt, this) {
                let agent_id = rt.agent_id();
                let retired = TLS_SERVER_CONNS.with(|connections| {
                    let mut connections = connections.borrow_mut();
                    let slot = connections.get_mut(id)?;
                    if slot
                        .as_ref()
                        .is_some_and(|conn| conn.agent_id == agent_id && conn.socket == this)
                    {
                        return slot.take().map(|conn| conn.stream_id);
                    }
                    None
                });
                if let Some(stream_id) = retired {
                    let _ = rusty_sockets::handle_close(stream_id);
                }
            }

            let agent_id = rt.agent_id();
            let root_keys = PENDING_TLS_CONNECTS.with(|pending| {
                pending
                    .borrow_mut()
                    .iter_mut()
                    .filter_map(|slot| {
                        let connect = slot.as_ref()?;
                        if connect.agent_id == agent_id && connect.socket == this {
                            let root_key = connect.root_key.clone();

                            if let Some(stream) = connect
                                .dialed_stream
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .take()
                            {
                                let _ = stream.shutdown(std::net::Shutdown::Both);
                            }
                            *slot = None;
                            Some(root_key)
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            });
            for root_key in root_keys {
                rt.release_host_roots(&root_key);
            }
            PENDING_TLS_CONNECTS.with(|pending| pending.borrow_mut().retain(|slot| slot.is_some()));

            if let Value::Object(lower_socket) = rt.object_get(this, "__cruft_tls_supplied_socket")
            {
                rt.set_engine_sentinel(
                    lower_socket,
                    "__cruft_tls_pending_options",
                    Value::Undefined,
                );
                rt.set_engine_sentinel(
                    lower_socket,
                    "__cruft_tls_pending_callback",
                    Value::Undefined,
                );
                let destroy = rt.object_get(lower_socket, "destroy");
                if rt.is_callable(&destroy) {
                    let _ = rt.call_function(destroy, Value::Object(lower_socket), Vec::new());
                }
            }
            if let Some(error) = destroy_error {
                net_emit(rt, this, "error", vec![error]);
            }
            let had_error = matches!(rt.object_get(this, "__net_had_error"), Value::Boolean(true));
            net_emit(rt, this, "close", vec![Value::Boolean(had_error)]);
        }
        Ok(rt.current_this())
    });
    obj
}

fn install_node_js_stream_wrap_shape(rt: &mut Runtime, socket: ObjectRef, stream: Value) {
    let handle = new_object(rt);
    let parent_wrap = new_object(rt);
    let constructor_holder = new_object(rt);
    register_method(rt, constructor_holder, "JSStreamSocket", |rt, args| {
        let receiver = match rt.current_this() {
            Value::Object(id) => id,
            _ => new_object(rt),
        };
        install_emitter(rt, receiver);
        let stream = args.first().cloned().unwrap_or(Value::Undefined);
        install_node_js_stream_wrap_shape(rt, receiver, stream);
        Ok(Value::Object(receiver))
    });
    rt.object_set(
        parent_wrap,
        "constructor".into(),
        rt.object_get(constructor_holder, "JSStreamSocket"),
    );
    rt.object_set(parent_wrap, "stream".into(), stream);
    rt.object_set(handle, "_parentWrap".into(), Value::Object(parent_wrap));
    register_method(rt, handle, "getpeername", |rt, args| {
        if let Some(Value::Object(out)) = args.first() {
            rt.object_set(*out, "family".into(), Value::Undefined);
            rt.object_set(*out, "address".into(), Value::Undefined);
            rt.object_set(*out, "port".into(), Value::Undefined);
        }
        Ok(Value::Undefined)
    });

    register_method(rt, handle, "shutdown", move |rt, args| {
        if let Some(id) = tls_id_of(rt, socket) {
            TLS_SESSIONS.with(|sessions| {
                if let Some(Some(record)) = sessions.borrow_mut().get_mut(id) {
                    if record.agent_id == rt.agent_id() && !record.write_shutdown {
                        let _ = record.session.send_close_notify();
                        record.write_shutdown = true;
                    }
                }
            });
        }
        if let Some(Value::Object(request)) = args.first() {
            let oncomplete = rt.object_get(*request, "oncomplete");
            if rt.is_callable(&oncomplete) {
                let _ = rt.call_function(oncomplete, Value::Object(*request), vec![]);
            }
        }
        Ok(Value::Undefined)
    });
    rt.object_set(socket, "_handle".into(), Value::Object(handle));
}

pub fn make_internal_tls_common_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    register_method(rt, module, "translatePeerCertificate", |rt, args| {
        Ok(translate_peer_certificate(
            rt,
            args.first().cloned().unwrap_or(Value::Undefined),
        )?)
    });
    module
}

fn translate_peer_certificate(rt: &mut Runtime, value: Value) -> Result<Value, RuntimeError> {
    if !rusty_js_runtime::abstract_ops::to_boolean(&value) {
        return Ok(Value::Null);
    }
    let Value::Object(cert) = value else {
        return Ok(value);
    };
    let issuer = rt.object_get(cert, "issuerCertificate");
    if !matches!(issuer, Value::Undefined | Value::Null)
        && !matches!(issuer, Value::Object(id) if id == cert)
    {
        let translated = translate_peer_certificate(rt, issuer)?;
        rt.object_set(cert, "issuerCertificate".into(), translated);
    }
    let info = rt.object_get(cert, "infoAccess");
    if !matches!(info, Value::Undefined | Value::Null) {
        let text = rt.coerce_to_string(&info)?.to_string();
        let map = new_object(rt);
        let _ = rt.ordinary_set_prototype_of(map, None);
        for line in text.split('\n') {
            let Some((key, raw)) = line.split_once(':') else {
                continue;
            };
            let mut val = js_string(raw);
            if raw.starts_with('"') {
                if let Value::Object(json) = rt.global_get("JSON") {
                    let parse = rt.object_get(json, "parse");
                    val = rt.call_function(parse, Value::Object(json), vec![val])?;
                }
            }
            match rt.object_get(map, key) {
                Value::Object(list) => {
                    let length = rt.array_length(list);
                    rt.object_set(list, length.to_string(), val);
                    rt.object_set(list, "length".into(), Value::Number((length + 1) as f64));
                }
                _ => {
                    let list = rt.alloc_object(Object::new_array());
                    rt.object_set(list, "0".into(), val);
                    rt.object_set(list, "length".into(), Value::Number(1.0));
                    rt.object_set(map, key.into(), Value::Object(list));
                }
            }
        }
        rt.object_set(cert, "infoAccess".into(), Value::Object(map));
    }
    Ok(Value::Object(cert))
}

pub fn make_internal_js_stream_socket_module(rt: &mut Runtime) -> ObjectRef {
    let ctor = make_callable(rt, "JSStreamSocket", |rt, args| {
        let stream = args.first().cloned().unwrap_or(Value::Undefined);
        rt.materialize_lazy_host_module("net");
        let Value::Object(net) = rt.global_get("net") else {
            return Err(RuntimeError::TypeError(
                "JSStreamSocket: net unavailable".into(),
            ));
        };
        let socket = match rt.construct(rt.object_get(net, "Socket"), Vec::new())? {
            Value::Object(socket) => socket,
            _ => {
                return Err(RuntimeError::TypeError(
                    "JSStreamSocket: Socket unavailable".into(),
                ))
            }
        };
        install_node_js_stream_wrap_shape(rt, socket, stream.clone());
        rt.object_set(
            socket,
            "__cruft_js_stream_socket".into(),
            Value::Boolean(true),
        );
        retain_js_stream_socket(rt, socket);

        if let Value::Object(stream_id) = stream.clone() {
            let on = rt.object_get(stream_id, "on");
            if rt.is_callable(&on) {
                for event in ["data", "end", "error", "close"] {
                    let event_name = event.to_string();
                    let handler =
                        make_callable(rt, "JSStreamSocket stream event", move |rt, values| {

                            let private_handled = crate::net::invoke_private_http_transport(
                                rt,
                                socket,
                                &event_name,
                                values.to_vec(),
                            );
                            if event_name != "data" || !private_handled {
                                net_emit(rt, socket, &event_name, values.to_vec());
                            }
                            if event_name == "close" {
                                release_js_stream_socket(rt, socket);
                            }
                            Ok(Value::Undefined)
                        });
                    let _ = rt.call_function(
                        on.clone(),
                        Value::Object(stream_id),
                        vec![Value::String(Rc::new(event.into())), Value::Object(handler)],
                    );
                }
            }
        }
        let stream_for_read_stop = stream.clone();
        register_method(rt, socket, "readStop", move |rt, _values| {
            if let Value::Object(stream_id) = stream_for_read_stop.clone() {
                let pause = rt.object_get(stream_id, "pause");
                if rt.is_callable(&pause) {
                    let _ = rt.call_function(pause, Value::Object(stream_id), Vec::new());
                }
            }
            Ok(Value::Number(0.0))
        });
        for method in ["write", "end", "destroy"] {
            let stream = stream.clone();
            register_method(rt, socket, method, move |rt, values| {
                let Value::Object(stream_id) = stream.clone() else {
                    return Ok(Value::Undefined);
                };
                let callee = rt.object_get(stream_id, method);
                if rt.is_callable(&callee) {
                    match rt.call_function(callee, Value::Object(stream_id), values.to_vec()) {
                        Ok(value) => Ok(value),
                        Err(error) => {
                            if method == "end" {
                                let RuntimeError::Thrown(thrown) = error else {
                                    return Err(error);
                                };
                                let err = rusty_js_runtime::intrinsics::make_error_instance(
                                    rt,
                                    "Error",
                                    "write EPROTO",
                                )
                                .map(Value::Object)
                                .unwrap_or(Value::Undefined);

                                let mut roots = vec![socket, stream_id];
                                if let Value::Object(error) = &thrown {
                                    roots.push(*error);
                                }
                                rt.enqueue_host_phase_rooted(
                                    HostEnqueuePhase::HostCompletionMacrotask,
                                    "JSStreamSocket write error",
                                    roots,
                                    move |rt| {
                                        if crate::process::has_process_listener(
                                            rt,
                                            "uncaughtException",
                                        ) {
                                            crate::process::emit_process_event(
                                                rt,
                                                "uncaughtException",
                                                vec![thrown.clone(), Value::Undefined],
                                            );
                                        } else {
                                            return Err(RuntimeError::Thrown(thrown));
                                        }
                                        net_emit(rt, socket, "error", vec![err]);
                                        Ok(())
                                    },
                                );
                                return Ok(Value::Undefined);
                            }
                            Err(error)
                        }
                    }
                } else {
                    Ok(Value::Undefined)
                }
            });
        }
        Ok(Value::Object(socket))
    });

    rt.object_set(ctor, "JSStreamSocket".into(), Value::Object(ctor));
    ctor
}

fn do_connect(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {

    if let Some(Value::String(path)) = args.first() {
        let Value::Object(net) = rt.global_get("net") else {
            return Err(RuntimeError::TypeError(
                "tls.connect: net unavailable".into(),
            ));
        };
        let connect = rt.object_get(net, "connect");
        if !rt.is_callable(&connect) {
            return Err(RuntimeError::TypeError(
                "tls.connect: net.connect unavailable".into(),
            ));
        }
        let lower =
            rt.call_function(connect, Value::Object(net), vec![js_string(path.as_str())])?;
        let Value::Object(lower) = lower else {
            return Err(RuntimeError::TypeError(
                "tls.connect: pipe socket unavailable".into(),
            ));
        };
        let options = new_object(rt);
        if let Some(Value::Object(source)) = args.get(1) {
            for key in [
                "ALPNProtocols",
                "allowHalfOpen",
                "ca",
                "checkServerIdentity",
                "ecdhCurve",
                "highWaterMark",
                "keepAlive",
                "keepAliveInitialDelay",
                "maxVersion",
                "minVersion",
                "noDelay",
                "rejectUnauthorized",
                "secureContext",
                "secureProtocol",
                "servername",
            ] {
                let value = rt.object_get(*source, key);
                if !matches!(value, Value::Undefined) {
                    rt.object_set(options, key.into(), value);
                }
            }
        }
        rt.object_set(options, "socket".into(), Value::Object(lower));
        let callback = args
            .iter()
            .find(|value| rt.is_callable(value))
            .cloned()
            .unwrap_or(Value::Undefined);
        return do_connect(rt, &[Value::Object(options), callback]);
    }

    if let Some(port @ Value::Number(_)) = args.first().cloned() {
        let options = new_object(rt);
        let mut rest = args[1..].iter();
        let mut next = rest.next();
        if let Some(Value::String(host)) = next {
            rt.object_set(options, "host".into(), Value::String(host.clone()));
            next = rest.next();
        }
        let mut callback = Value::Undefined;
        if let Some(Value::Object(source)) = next {
            if rt.is_callable(&Value::Object(*source)) {
                callback = Value::Object(*source);
            } else {
                if let Value::Object(object_ctor) = rt.global_get("Object") {
                    let assign = rt.object_get(object_ctor, "assign");
                    rt.call_function(
                        assign,
                        Value::Object(object_ctor),
                        vec![Value::Object(options), Value::Object(*source)],
                    )?;
                }
                if let Some(cb) = rest.next() {
                    if rt.is_callable(cb) {
                        callback = cb.clone();
                    }
                }
            }
        }
        rt.object_set(options, "port".into(), port);
        return do_connect(rt, &[Value::Object(options), callback]);
    }

    if let Some(Value::Object(options)) = args.first() {
        tls_pfx_credentials(rt, *options)?;
    }

    if let Some(Value::Object(options)) = args.first() {
        if let Value::String(servername) = rt.object_get(*options, "servername") {
            if is_ip_literal(servername.as_str()) {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_VALUE",
                    &format!(
                        "The property 'options.servername' Setting the TLS ServerName to an IP address is not permitted.. Received '{}'",
                        servername.as_str()
                    ),
                ));
            }
        }
    }

    if let Some(Value::Object(options)) = args.first() {
        if matches!(rt.object_get(*options, "secureContext"), Value::Undefined) {
            if let Value::Object(tls) = rt.global_get("tls") {
                let context_options = new_object(rt);
                for key in [
                    "ca",
                    "cert",
                    "ciphers",
                    "ciphersuites",
                    "ecdhCurve",
                    "key",
                    "maxVersion",
                    "minVersion",
                    "secureProtocol",
                ] {
                    let value = rt.object_get(*options, key);
                    if !matches!(value, Value::Undefined) {
                        rt.object_set(context_options, key.into(), value);
                    }
                }
                if matches!(rt.object_get(context_options, "ciphers"), Value::Undefined) {
                    rt.object_set(
                        context_options,
                        "ciphers".into(),
                        rt.object_get(tls, "DEFAULT_CIPHERS"),
                    );
                }
                let factory = rt.object_get(tls, "createSecureContext");
                if rt.is_callable(&factory) {
                    let context = rt.call_function(
                        factory,
                        Value::Object(tls),
                        vec![Value::Object(context_options)],
                    )?;
                    if let Value::Object(context) = context {
                        rt.set_engine_sentinel(*options, "secureContext", Value::Object(context));
                    }
                }
            }
        }
    } else if let Value::Object(tls) = rt.global_get("tls") {
        let context_options = new_object(rt);
        rt.object_set(
            context_options,
            "ciphers".into(),
            rt.object_get(tls, "DEFAULT_CIPHERS"),
        );
        let factory = rt.object_get(tls, "createSecureContext");
        if rt.is_callable(&factory) {
            let _ = rt.call_function(
                factory,
                Value::Object(tls),
                vec![Value::Object(context_options)],
            )?;
        }
    }

    let connect_options = args.iter().find_map(|value| match value {
        Value::Object(options) => Some(*options),
        _ => None,
    });
    let (port, host, server_name) = match args.first() {
        Some(Value::Number(n)) => {
            let host = match args.get(1) {
                Some(Value::String(s)) => s.as_str().to_string(),
                _ => connect_options
                    .and_then(|options| match rt.object_get(options, "host") {
                        Value::String(s) => Some(s.as_str().to_string()),
                        _ => None,
                    })
                    .unwrap_or_else(|| "127.0.0.1".to_string()),
            };
            let server_name = connect_options
                .and_then(|options| match rt.object_get(options, "servername") {
                    Value::String(s) => Some(s.as_str().to_string()),
                    _ => None,
                })
                .unwrap_or_else(|| host.clone());
            (*n as u16, host, server_name)
        }
        Some(Value::Object(o)) => {
            validate_tls_connect_options(rt, *o, "tls.connect")?;
            let port = match rt.object_get(*o, "port") {
                Value::Number(n) => n as u16,

                Value::String(s) => match s.as_str().trim().parse::<u16>() {
                    Ok(port) => port,
                    Err(_) => 443,
                },
                _ => 443,
            };
            let host = match rt.object_get(*o, "host") {
                Value::String(s) => s.as_str().to_string(),

                _ => "localhost".to_string(),
            };
            let server_name = match rt.object_get(*o, "servername") {
                Value::String(s) => s.as_str().to_string(),
                _ => host.clone(),
            };
            (port, host, server_name)
        }
        _ => {
            return Err(RuntimeError::TypeError(
                "tls.connect: port or options required".into(),
            ))
        }
    };

    let send_sni = {
        let options = match args.first() {
            Some(Value::Object(o)) => Some(*o),
            _ => args.iter().skip(1).find_map(|value| match value {
                Value::Object(o) if !rt.is_callable(value) => Some(*o),
                _ => None,
            }),
        };
        options
            .map(|o| rusty_js_runtime::abstract_ops::to_boolean(&rt.object_get(o, "servername")))
            .unwrap_or(false)
    };
    let allow_partial_trust_chain = match args.first() {
        Some(Value::Object(o)) => {
            matches!(
                rt.object_get(*o, "allowPartialTrustChain"),
                Value::Boolean(true)
            )
        }
        _ => false,
    };
    let caller = caller_module_id(rt);
    let supplied_socket = match args.first() {
        Some(Value::Object(o)) => {
            let supplied = match rt.object_get(*o, "socket") {
                Value::Undefined => None,
                Value::Object(socket) => Some(socket),
                _ => {
                    return Err(RuntimeError::TypeError(
                        "tls.connect: socket must be a connected net.Socket".into(),
                    ))
                }
            };
            supplied.or_else(|| match rt.object_get(*o, "__cruft_tls_lower_socket") {
                Value::Object(socket) => Some(socket),
                _ => None,
            })
        }
        _ => None,
    };
    if supplied_socket.is_none() {
        if let Some(Value::Object(options)) = args.first() {
            let lookup = rt.object_get(*options, "lookup");
            if rt.is_callable(&lookup) {
                if let Value::Object(net) = rt.global_get("net") {
                    let connect = rt.object_get(net, "connect");
                    if rt.is_callable(&connect) {
                        let lower = rt.call_function(
                            connect,
                            Value::Object(net),
                            vec![Value::Object(*options)],
                        )?;
                        if let Value::Object(lower) = lower {
                            rt.set_engine_sentinel(
                                *options,
                                "__cruft_tls_lower_socket",
                                Value::Object(lower),
                            );
                            let result = do_connect(rt, args);
                            rt.set_engine_sentinel(
                                *options,
                                "__cruft_tls_lower_socket",
                                Value::Undefined,
                            );
                            return result;
                        }
                    }
                }
            }
        }
    }
    if supplied_socket.is_none() {
        rt.caps
            .require_net(
                &caps::Net::none(),
                caps::NetOp::Connect {
                    host: host.clone(),
                    port,
                },
                &caller,
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))?;
    }

    let (ca_pem, has_secure_context) = match connect_options {
        Some(o) => match rt.object_get(o, "secureContext") {
            Value::Object(ctx) => (
                match rt.object_get(ctx, "__tls_ca") {
                    Value::String(s) => Some(s.as_str().to_string()),
                    _ => None,
                },
                true,
            ),
            _ => (ca_option_string(rt, rt.object_get(o, "ca")), false),
        },
        _ => (None, false),
    };
    let insecure = match connect_options.map(|o| rt.object_get(o, "rejectUnauthorized")) {
        Some(Value::Undefined) | None => tls_allow_unauthorized_from_env(rt),
        Some(value) => matches!(value, Value::Boolean(false)),
    };
    let (min_protocol_version, max_protocol_version) = tls_connect_protocol_bounds(rt, args);
    let excluded_cipher_suite_mask = match args.first() {
        Some(Value::Object(opts)) => {
            tls_client_cipher_exclusion_mask(rt, *opts)
                | tls_client_tls13_cipher_exclusion_mask(rt, *opts)
        }
        _ => 0,
    };
    let (named_groups, default_hrr_profile) = match args.first() {
        Some(Value::Object(opts)) => (
            tls_client_named_groups(rt, *opts),
            tls_client_uses_default_hrr_profile(rt, *opts),
        ),
        _ => (
            vec![
                rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
                rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK,
            ],
            true,
        ),
    };
    let alpn_protocols: Option<Vec<Vec<u8>>> = match args.first() {
        Some(Value::Object(o)) => {
            let value = rt.object_get(*o, "ALPNProtocols");
            let _alpn_roots = rt.push_temporary_value_roots(&[Value::Object(*o), value.clone()]);
            parse_alpn_protocols(rt, value)?
        }
        _ => None,
    };
    let realm = rt.current_realm;

    let dial_host = match args.first() {
        Some(Value::Object(options)) => match rt.object_get(*options, "family") {
            Value::Number(4.0) | Value::Number(6.0)
                if host.parse::<std::net::IpAddr>().is_err() =>
            {
                let want_v6 = matches!(rt.object_get(*options, "family"), Value::Number(6.0));
                (host.as_str(), port)
                    .to_socket_addrs()
                    .ok()
                    .and_then(|mut addresses| {
                        addresses.find(|address| address.is_ipv6() == want_v6)
                    })
                    .map(|address| address.ip().to_string())
                    .unwrap_or_else(|| host.clone())
            }
            _ => host.clone(),
        },
        _ => host.clone(),
    };
    let socket = match args.first() {
        Some(Value::Object(o)) => match rt.object_get(*o, "__cruft_tls_existing_socket") {
            Value::Object(socket) => socket,
            _ => make_tls_socket(rt, realm),
        },
        _ => make_tls_socket(rt, realm),
    };
    if let Some(options) = connect_options {
        if matches!(
            rt.object_get(options, "allowHalfOpen"),
            Value::Boolean(true)
        ) {
            rt.object_set(socket, "allowHalfOpen".into(), Value::Boolean(true));
        }
        if let Value::Number(high_water_mark) = rt.object_get(options, "highWaterMark") {
            if high_water_mark.is_finite() && high_water_mark >= 0.0 {
                rt.object_set(
                    socket,
                    "readableHighWaterMark".into(),
                    Value::Number(high_water_mark),
                );
                rt.object_set(
                    socket,
                    "writableHighWaterMark".into(),
                    Value::Number(high_water_mark),
                );
            }
        }
        if let Value::Number(timeout) = rt.object_get(options, "timeout") {
            if timeout.is_finite() && timeout >= 0.0 {
                rt.object_set(socket, "timeout".into(), Value::Number(timeout));
            }
        }
        let no_delay = matches!(rt.object_get(options, "noDelay"), Value::Boolean(true));
        let keep_alive = matches!(rt.object_get(options, "keepAlive"), Value::Boolean(true));
        let keep_alive_delay = match rt.object_get(options, "keepAliveInitialDelay") {
            Value::Number(delay) if delay.is_finite() && delay > 0.0 => {
                Value::Number((delay / 1000.0).floor())
            }
            _ => Value::Number(0.0),
        };
        for (name, value) in [
            ("kSetNoDelay", Value::Boolean(no_delay)),
            ("kSetKeepAlive", Value::Boolean(keep_alive)),
            ("kSetKeepAliveInitialDelay", keep_alive_delay),
        ] {
            let key = PropertyKey::Symbol(internal_option_symbol(rt, name));
            rt.obj_mut(socket).dict_mut().insert(
                key,
                PropertyDescriptor {
                    value,
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
    let callback = args
        .iter()
        .find(|v| rt.is_callable(v))
        .cloned()
        .unwrap_or(Value::Undefined);
    let check_server_identity = match connect_options {
        Some(options) => {
            let v = rt.object_get(options, "checkServerIdentity");
            if rt.is_callable(&v) {
                v
            } else {
                Value::Undefined
            }
        }
        _ => Value::Undefined,
    };
    let supplied_session = match connect_options {
        Some(options) => match rt.object_get(options, "session") {
            Value::Undefined => None,
            Value::Object(id) => rt.typed_array_view_bytes(id),
            _ => Some(Vec::new()),
        },
        _ => None,
    };
    let consumed_session = supplied_session.clone();

    let native_supplied = supplied_socket.filter(|socket| !is_js_duplex_transport(rt, *socket));
    if let Some(lower_socket) = native_supplied {

        let lower_is_connecting = matches!(
            rt.object_get(lower_socket, "connecting"),
            Value::Boolean(true)
        );
        if lower_is_connecting
            || !matches!(
                rt.object_get(lower_socket, "__net_stream_id"),
                Value::Number(_)
            )
        {
            let Some(Value::Object(options)) = args.first() else {
                return Err(RuntimeError::TypeError(
                    "tls.connect: pending socket requires options".into(),
                ));
            };
            rt.set_engine_sentinel(
                *options,
                "__cruft_tls_existing_socket",
                Value::Object(socket),
            );
            rt.set_engine_sentinel(
                socket,
                "__cruft_tls_supplied_socket",
                Value::Object(lower_socket),
            );
            rt.set_engine_sentinel(
                lower_socket,
                "__cruft_tls_pending_options",
                Value::Object(*options),
            );
            rt.set_engine_sentinel(
                lower_socket,
                "__cruft_tls_pending_callback",
                callback.clone(),
            );
            let resume = crate::register::make_callable(
                rt,
                "tls.connect pending socket handoff",
                move |rt, _args| {
                    if matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) {
                        return Ok(Value::Undefined);
                    }
                    let options = rt.object_get(lower_socket, "__cruft_tls_pending_options");
                    let callback = rt.object_get(lower_socket, "__cruft_tls_pending_callback");
                    rt.set_engine_sentinel(
                        lower_socket,
                        "__cruft_tls_pending_options",
                        Value::Undefined,
                    );
                    rt.set_engine_sentinel(
                        lower_socket,
                        "__cruft_tls_pending_callback",
                        Value::Undefined,
                    );
                    if let Value::Object(options) = options {
                        let callback_for_start = callback.clone();
                        let start = make_callable(
                            rt,
                            "tls.connect pending socket start",
                            move |rt, _args| {
                                if matches!(
                                    rt.object_get(socket, "destroyed"),
                                    Value::Boolean(true)
                                ) {
                                    return Ok(Value::Undefined);
                                }
                                rt.set_engine_sentinel(
                                    socket,
                                    "__cruft_tls_deferred_start_done",
                                    Value::Boolean(true),
                                );
                                if let Err(error) = do_connect(
                                    rt,
                                    &[Value::Object(options), callback_for_start.clone()],
                                ) {
                                    let err =
                                        make_tls_connect_err(rt, format!("tls.connect: {error:?}"));
                                    net_emit(rt, socket, "error", vec![err]);
                                    net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
                                }
                                Ok(Value::Undefined)
                            },
                        );
                        rt.set_engine_sentinel(
                            start,
                            "__cruft_tls_pending_socket",
                            Value::Object(socket),
                        );
                        rt.set_engine_sentinel(
                            start,
                            "__cruft_tls_pending_options",
                            Value::Object(options),
                        );
                        if let Value::Object(callback_object) = &callback {
                            rt.set_engine_sentinel(
                                start,
                                "__cruft_tls_pending_callback",
                                Value::Object(*callback_object),
                            );
                        }
                        let set_timeout = rt.global_get("setTimeout");
                        let _ = rt.call_function(
                            set_timeout,
                            Value::Undefined,
                            vec![Value::Object(start), Value::Number(0.0)],
                        );
                    }
                    Ok(Value::Undefined)
                },
            );
            add_listener(rt, lower_socket, "connect", Value::Object(resume));

            let fail_socket = socket;
            let fail = make_callable(rt, "tls.connect pending socket error", move |rt, args| {
                if matches!(
                    rt.object_get(fail_socket, "destroyed"),
                    Value::Boolean(true)
                ) {
                    return Ok(Value::Undefined);
                }
                let error = args.first().cloned().unwrap_or_else(|| {
                    make_tls_connect_err(rt, "tls.connect: lower socket error".into())
                });
                rt.object_set(fail_socket, "destroyed".into(), Value::Boolean(true));
                net_emit(rt, fail_socket, "error", vec![error]);
                net_emit(rt, fail_socket, "close", vec![Value::Boolean(true)]);
                Ok(Value::Undefined)
            });
            add_listener(rt, lower_socket, "error", Value::Object(fail));
            return Ok(Value::Object(socket));
        }

        let deferred_start_done = matches!(
            rt.object_get(socket, "__cruft_tls_deferred_start_done"),
            Value::Boolean(true)
        );
        if !deferred_start_done {
            let Some(Value::Object(options)) = args.first() else {
                return Err(RuntimeError::TypeError(
                    "tls.connect: supplied socket requires options".into(),
                ));
            };
            let options = *options;
            rt.set_engine_sentinel(
                options,
                "__cruft_tls_existing_socket",
                Value::Object(socket),
            );
            rt.set_engine_sentinel(
                socket,
                "__cruft_tls_supplied_socket",
                Value::Object(lower_socket),
            );
            rt.set_engine_sentinel(
                socket,
                "__cruft_tls_deferred_start_done",
                Value::Boolean(true),
            );
            let callback_for_resume = callback.clone();
            let resume = make_callable(
                rt,
                "tls.connect deferred supplied socket",
                move |rt, _args| {
                    if matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) {
                        return Ok(Value::Undefined);
                    }
                    if let Err(error) =
                        do_connect(rt, &[Value::Object(options), callback_for_resume.clone()])
                    {
                        let err = make_tls_connect_err(rt, format!("tls.connect: {error:?}"));
                        net_emit(rt, socket, "error", vec![err]);
                        net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
                    }
                    Ok(Value::Undefined)
                },
            );
            rt.set_engine_sentinel(resume, "__cruft_tls_deferred_socket", Value::Object(socket));
            rt.set_engine_sentinel(
                resume,
                "__cruft_tls_deferred_options",
                Value::Object(options),
            );
            if let Value::Object(callback_object) = &callback {
                rt.set_engine_sentinel(
                    resume,
                    "__cruft_tls_deferred_callback",
                    Value::Object(*callback_object),
                );
            }
            let set_timeout = rt.global_get("setTimeout");
            let _ = rt.call_function(
                set_timeout,
                Value::Undefined,
                vec![Value::Object(resume), Value::Number(0.0)],
            );
            return Ok(Value::Object(socket));
        }
    }
    let tls_socket_for_release = socket;
    let mut duplex_bridge = None;
    let supplied_transport = match supplied_socket {

        Some(duplex) if is_js_duplex_transport(rt, duplex) => {
            let (transport, peer) = TcpTlsTransport::channel_pair();
            duplex_bridge = Some((duplex, peer));
            Some(transport)
        }
        other => other
            .map(|socket| {

                if let Value::Number(lower_id) = rt.object_get(socket, "__net_stream_id") {
                    let lower_id = lower_id as u64;
                    let release =
                        make_callable(rt, "tls supplied socket release", move |_rt, _args| {
                            let _ = rusty_sockets::handle_close(lower_id);
                            Ok(Value::Undefined)
                        });
                    rt.set_engine_sentinel(
                        tls_socket_for_release,
                        "__tls_lower_release",
                        Value::Object(release),
                    );
                }
                crate::net::take_stream_for_tls(rt, socket)
                    .map(|stream| match stream {
                        rusty_sockets::StreamClone::Tcp(stream) => {
                            TcpTlsTransport::from_tcp(stream)
                        }
                        #[cfg(unix)]
                        rusty_sockets::StreamClone::Unix(stream) => {
                            TcpTlsTransport::from_unix(stream)
                        }
                    })
                    .map_err(RuntimeError::TypeError)
            })
            .transpose()?,
    };
    if let Some((duplex, peer)) = duplex_bridge {
        install_duplex_bridge(rt, duplex, peer);
    }
    if let Value::Object(release) = rt.object_get(tls_socket_for_release, "__tls_lower_release") {
        net_emit_add_listener(rt, tls_socket_for_release, "close", Value::Object(release));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let (start_tx, start_rx) = std::sync::mpsc::channel::<Option<Vec<u8>>>();

    let (tcp_connected_tx, tcp_connected_rx) = std::sync::mpsc::channel::<()>();
    let dialed_stream: std::sync::Arc<Mutex<Option<std::net::TcpStream>>> =
        std::sync::Arc::new(Mutex::new(None));
    let dialed_stream_for_worker = dialed_stream.clone();
    let wake = rt.agent_wake_handle();
    let wake_for_tcp = rt.agent_wake_handle();
    let has_custom_check_server_identity = rt.is_callable(&check_server_identity);

    let constructed_client = matches!(
        rt.object_get(socket, "__tls_constructed_client"),
        Value::Boolean(true)
    );
    let server_name_for_worker = server_name.clone();
    let unix_path: Option<String> = match (args.first(), supplied_socket) {
        (Some(Value::Object(o)), None) => match rt.object_get(*o, "path") {
            Value::String(path) if !path.as_str().is_empty() => Some(path.as_str().to_string()),
            _ => None,
        },
        _ => None,
    };
    let unix_path_for_worker = unix_path.clone();
    let dial_host_for_worker = dial_host.clone();

    let default_ca_override = default_ca_override(rt);
    std::thread::spawn(move || {
        let result = (|| -> Result<TlsSession<TcpTlsTransport>, TlsConnectWorkerError> {
            let supplied_session = start_rx
                .recv()
                .map_err(|_| "TLS connect start channel closed".to_string())?;

            let trust = if let (true, Some(ca)) = (has_secure_context, ca_pem.as_ref()) {
                let mut ts = TrustStore::new();
                ts.add_pem_bundle(ca)
                    .map_err(|e| format!("ca bundle {e:?}"))?;
                ts
            } else if let Some(ca) = ca_pem.filter(|_| !has_secure_context) {
                let mut ts = TrustStore::new();
                ts.add_pem_bundle(&ca)
                    .map_err(|e| format!("ca bundle {e:?}"))?;
                ts
            } else {
                default_trust_store_from_override(default_ca_override.as_deref())
                    .map_err(|e| format!("trust store {e:?}"))?
            };
            let mut trust = trust;

            trust.set_partial_chain(allow_partial_trust_chain);
            let mut config =
                TlsClientConfig::from_reject_unauthorized(!(insecure || constructed_client))
                    .with_protocol_bounds(min_protocol_version, max_protocol_version)
                    .with_excluded_cipher_suite_mask(excluded_cipher_suite_mask)
                    .with_send_sni(send_sni)
                    .with_deferred_strict_verification_error()
                    .with_named_group_fallback(
                        named_groups[0],
                        *named_groups.get(1).unwrap_or(&named_groups[0]),
                    );

            if constructed_client {
                config = config.without_hostname_validation();
            }
            if default_hrr_profile {
                config =
                    config.with_advertised_groups(rusty_tls::driver::DEFAULT_ADVERTISED_GROUPS);
            }

            if !default_hrr_profile && named_groups.len() == 1 {
                config = match named_groups[0] {
                    rusty_tls::client::GROUP_X25519 => {
                        config.with_advertised_groups(&[rusty_tls::client::GROUP_X25519])
                    }
                    rusty_tls::client::GROUP_SECP384R1 => {
                        config.with_advertised_groups(&[rusty_tls::client::GROUP_SECP384R1])
                    }

                    rusty_tls::client::GROUP_X25519MLKEM768 => config,
                    _ => config.with_advertised_groups(&[rusty_tls::client::GROUP_SECP256R1]),
                };
            }
            if has_custom_check_server_identity && !insecure {
                config = config.without_hostname_validation();
            }
            let ticket_offer = match supplied_session.as_deref() {
                None => Tls12TicketOffer::Lookup,

                Some([]) => Tls12TicketOffer::Disabled,
                Some(bytes)
                    if bytes.starts_with(b"CRS1")
                        && CONSUMED_NODE_TLS_SESSIONS
                            .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .contains(bytes) =>
                {
                    Tls12TicketOffer::Disabled
                }
                Some(bytes) if bytes.starts_with(b"CRS2") || bytes.starts_with(b"CRS3") => {
                    let ticket = rusty_tls::handshake::Tls13StoredTicket::decode_for_host(
                        &server_name_for_worker,
                        bytes,
                    )
                    .map_err(|e| e.to_string())?;
                    if ticket.is_live_at(current_unix_millis()) {
                        Tls12TicketOffer::Tls13Explicit(ticket)
                    } else {
                        Tls12TicketOffer::Disabled
                    }
                }
                Some(bytes) => Tls12TicketOffer::Explicit(
                    rusty_tls::tls12::StoredTicket::decode_for_host(&server_name_for_worker, bytes)
                        .map_err(|e| e.to_string())?,
                ),
            };
            #[cfg(unix)]
            let supplied_was_none = supplied_transport.is_none();

            #[cfg(unix)]
            let supplied_transport = match (supplied_transport, unix_path_for_worker.as_deref()) {
                (None, Some(path)) => Some(TcpTlsTransport::from_unix(
                    std::os::unix::net::UnixStream::connect(path)
                        .map_err(|e| format!("connect {path}: {e}"))?,
                )),
                (transport, _) => transport,
            };

            #[cfg(unix)]
            let dialed_unix = unix_path_for_worker.is_some() && supplied_was_none;
            #[cfg(not(unix))]
            let dialed_unix = false;
            let supplied_transport = match supplied_transport {
                Some(transport) => {
                    if dialed_unix {
                        let _ = tcp_connected_tx.send(());
                    }
                    Some(transport)
                }
                None => {
                    let stream = rusty_tls::driver::happy_eyeballs_connect(
                        &dial_host_for_worker,
                        port,
                        config,
                    )
                    .map_err(|e| {
                        TlsConnectWorkerError::Verification(TlsError::SignatureFail(format!(
                            "connect {}:{}: {}",
                            dial_host_for_worker, port, e
                        )))
                    })?;
                    *dialed_stream_for_worker
                        .lock()
                        .unwrap_or_else(|p| p.into_inner()) = stream.try_clone().ok();
                    let _ = tcp_connected_tx.send(());
                    notify_agent_wake(&wake_for_tcp);
                    Some(TcpTlsTransport::from_tcp(stream))
                }
            };
            let mut session = if let Some(protocols) = alpn_protocols.as_ref() {
                let refs: Vec<&[u8]> = protocols.iter().map(|p| p.as_slice()).collect();
                match supplied_transport {
                    Some(transport) => tls_handshake_with_tcp_transport_and_ticket(
                        transport,
                        &server_name_for_worker,
                        &trust,
                        Some(&refs),
                        config,
                        ticket_offer,
                    ),
                    None => tls_connect_with_server_name_alpn_config_and_ticket(
                        &dial_host_for_worker,
                        port,
                        &server_name_for_worker,
                        &trust,
                        Some(&refs),
                        config,
                        ticket_offer,
                    ),
                }
            } else {
                match supplied_transport {
                    Some(transport) => tls_handshake_with_tcp_transport_and_ticket(
                        transport,
                        &server_name_for_worker,
                        &trust,
                        None,
                        config,
                        ticket_offer,
                    ),
                    None => tls_connect_with_server_name_alpn_config_and_ticket(
                        &dial_host_for_worker,
                        port,
                        &server_name_for_worker,
                        &trust,
                        None,
                        config,
                        ticket_offer,
                    ),
                }
            }
            .map_err(TlsConnectWorkerError::Verification)?;
            append_verified_trust_chain(&mut session, &trust);
            Ok(session)
        })();
        if tx.send(result).is_ok() {
            notify_agent_wake(&wake);
        }
    });
    let mut roots = vec![Value::Object(socket)];
    if let Some(supplied_socket) = supplied_socket {
        roots.push(Value::Object(supplied_socket));
    }
    if let Value::Object(_) = callback {
        roots.push(callback.clone());
    }
    if let Value::Object(_) = check_server_identity {
        roots.push(check_server_identity.clone());
    }
    let root_key = next_pending_tls_connect_root_key();
    rt.retain_host_roots(root_key.clone(), roots);

    let _ = &host;
    let (explicit_host, local_address) = match args.first() {
        Some(Value::Object(o)) => (rt.object_get(*o, "host"), rt.object_get(*o, "localAddress")),
        Some(Value::Number(_)) | Some(Value::String(_)) => match args.get(1) {
            Some(Value::String(h)) => (Value::String(h.clone()), Value::Undefined),
            Some(Value::Object(o)) => {
                (rt.object_get(*o, "host"), rt.object_get(*o, "localAddress"))
            }
            _ => (Value::Undefined, Value::Undefined),
        },
        _ => (Value::Undefined, Value::Undefined),
    };
    rt.set_engine_sentinel(socket, "__tls_connect_host", explicit_host);
    if let Some(Value::Object(o)) = args.first() {
        if let Value::Object(onread) = rt.object_get(*o, "onread") {
            rt.set_engine_sentinel(socket, "__tls_onread", Value::Object(onread));
        }
    }

    let servername = if send_sni {
        js_string(&server_name)
    } else {
        Value::Boolean(false)
    };
    rt.object_set(socket, "servername".into(), servername);
    rt.set_engine_sentinel(socket, "__tls_connect_local_address", local_address);

    rt.set_engine_sentinel(
        socket,
        "__tls_connect_path",
        unix_path
            .as_deref()
            .map(js_string)
            .unwrap_or(Value::Undefined),
    );
    let dialed_port = if supplied_socket.is_some() || unix_path.is_some() {
        Value::Undefined
    } else {
        Value::Number(port as f64)
    };
    if let Some(supplied) = supplied_socket {

        rt.object_set(socket, "connecting".into(), Value::Boolean(false));
        if !matches!(rt.object_get(socket, "_handle"), Value::Object(_)) {
            install_node_js_stream_wrap_shape(rt, socket, Value::Object(supplied));
        }
    }
    rt.set_engine_sentinel(socket, "__tls_connect_port", dialed_port);
    PENDING_TLS_CONNECTS.with(|v| {
        v.borrow_mut().push(Some(PendingTlsConnect {
            agent_id: rt.agent_id(),
            rx,
            start_tx: Some(start_tx),
            tcp_connected_rx: Some(tcp_connected_rx),
            dialed_stream: dialed_stream.clone(),
            socket,
            callback,
            check_server_identity,
            server_name,
            insecure,
            realm,
            root_key: root_key.clone(),
            consumed_session,
            pending_writes: Vec::new(),
        }));
    });
    if let Some(options) = connect_options {
        if let Value::Object(signal) = rt.object_get(options, "signal") {
            if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                let root_key = root_key.clone();
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "tls.connect pre-abort",
                    vec![socket],
                    move |rt| {
                        abort_pending_tls_connect(rt, &root_key);
                        Ok(())
                    },
                );
            } else {
                let root_key = root_key.clone();
                let listener = make_callable(rt, "tls.connect.onAbort", move |rt, _args| {
                    let root_key = root_key.clone();
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "tls.connect abort",
                        Vec::new(),
                        move |rt| {
                            abort_pending_tls_connect(rt, &root_key);
                            Ok(())
                        },
                    );
                    Ok(Value::Undefined)
                });
                let add = rt.object_get(signal, "addEventListener");
                if rt.is_callable(&add) {
                    let _ = rt.call_function(
                        add,
                        Value::Object(signal),
                        vec![js_string("abort"), Value::Object(listener)],
                    );
                }
            }
        }
    }
    Ok(Value::Object(socket))
}

const TLS_REG_SLOT: &str = "__listeners";

fn make_err(rt: &mut Runtime, message: String) -> Value {
    let ctor = rt.global_get("Error");
    match rt.construct(
        ctor,
        vec![Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(message.clone()),
        ))],
    ) {
        Ok(v) => v,
        _ => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message))),
    }
}

fn tls_connect_error_code(message: &str) -> Option<&'static str> {
    let lower = message.to_ascii_lowercase();
    if lower.contains("no admitted tls protocol versions") {
        Some("ERR_SSL_NO_PROTOCOLS_AVAILABLE")
    } else {
        None
    }
}

fn make_tls_connect_err(rt: &mut Runtime, message: String) -> Value {
    let err = make_err(rt, message.clone());
    if let Value::Object(id) = err {
        let lower = message.to_ascii_lowercase();
        if let Some(code) = tls_connect_error_code(&message) {
            rt.object_set(id, "code".into(), js_string(code));
        } else if lower.contains("unable to get local issuer certificate") {
            rt.object_set(
                id,
                "code".into(),
                js_string("UNABLE_TO_GET_ISSUER_CERT_LOCALLY"),
            );
        } else if lower.contains("unable to get issuer certificate") {
            rt.object_set(id, "code".into(), js_string("UNABLE_TO_GET_ISSUER_CERT"));
        } else if lower.contains("self-signed certificate in certificate chain") {
            rt.object_set(id, "code".into(), js_string("SELF_SIGNED_CERT_IN_CHAIN"));
        } else if lower.contains("no issuer found for certificate") {
            rt.object_set(
                id,
                "code".into(),

                js_string("UNABLE_TO_VERIFY_LEAF_SIGNATURE"),
            );
        } else if lower.contains("not valid for tls server authentication") {
            rt.object_set(id, "code".into(), js_string("INVALID_PURPOSE"));
        } else if lower.contains("name constraints") {
            rt.object_set(id, "code".into(), js_string("UNSPECIFIED"));
        } else if lower.contains("self-signed certificate")
            || message.contains("TLS certificate validation failed")
        {
            rt.object_set(id, "code".into(), js_string("DEPTH_ZERO_SELF_SIGNED_CERT"));
        } else if message.contains("handshake failure")
            || message.contains("TLS alert handshake failure")
            || message.contains("server alert: [2, 40]")
            || message.contains("TLS record authentication failed")
        {
            rt.object_set(
                id,
                "code".into(),
                js_string("ERR_SSL_SSL/TLS_ALERT_HANDSHAKE_FAILURE"),
            );
        } else if message.contains("unknown ContentType") {

            rt.object_set(
                id,
                "message".into(),
                js_string(
                    "error:0A00010B:SSL routines:tls_validate_record_header:wrong version number",
                ),
            );
            rt.object_set(id, "code".into(), js_string("ERR_SSL_WRONG_VERSION_NUMBER"));
            rt.object_set(id, "library".into(), js_string("SSL routines"));
            rt.object_set(id, "reason".into(), js_string("wrong version number"));
        } else if message.contains("server alert: [2, 70]") {
            rt.object_set(
                id,
                "code".into(),
                js_string("ERR_SSL_TLSV1_ALERT_PROTOCOL_VERSION"),
            );
        } else if message.contains("server alert: [2, 120]") {
            rt.object_set(
                id,
                "code".into(),
                js_string("ERR_SSL_TLSV1_ALERT_NO_APPLICATION_PROTOCOL"),
            );
        }
        Value::Object(id)
    } else {
        err
    }
}

fn server_handshake_refuse(rt: &mut Runtime, socket: ObjectRef, stream_id: u64, error: &TlsError) {
    let version_refusal = matches!(
        error,
        TlsError::SignatureFail(message) if message == rusty_tls::CLIENT_DID_NOT_OFFER_TLS13
    );
    let alpn_refusal = matches!(
        error,
        TlsError::SignatureFail(message) if message == rusty_tls::NO_APPLICATION_PROTOCOL
    );
    let record_overflow = matches!(error, TlsError::FragmentTooLong(_));
    let alert: [u8; 2] = if version_refusal {
        [2, 70]
    } else if alpn_refusal {

        [2, 120]
    } else if record_overflow {

        [2, 22]
    } else {
        [2, 40]
    };
    let _ = rusty_sockets::stream_write_all(stream_id, &frame_record(21, &alert));
    if version_refusal {
        rt.set_engine_sentinel(
            socket,
            "__tls_client_error",
            js_string("ERR_SSL_UNSUPPORTED_PROTOCOL"),
        );
    }
}

fn make_tls_record_error(rt: &mut Runtime, code: &str, function: &str, reason: &str) -> Value {
    let err = make_err(
        rt,
        format!("error:0A0000{:02X}:SSL routines:{reason}", 0x80),
    );
    if let Value::Object(id) = err {
        rt.object_set(id, "code".into(), js_string(code));
        rt.object_set(id, "library".into(), js_string("SSL routines"));
        rt.object_set(id, "function".into(), js_string(function));
        rt.object_set(id, "reason".into(), js_string(reason));
    }
    err
}

fn add_listener(rt: &mut Runtime, conn: ObjectRef, event: &str, listener: Value) {
    if !rt.is_callable(&listener) {
        return;
    }
    let registry = match rt.object_get(conn, TLS_REG_SLOT) {
        Value::Object(id) => id,
        _ => {
            let r = new_object(rt);
            rt.set_engine_sentinel(conn, TLS_REG_SLOT, Value::Object(r));
            r
        }
    };
    let arr = match rt.object_get(registry, event) {
        Value::Object(a) => a,
        _ => {
            let a = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
            rt.object_set(a, "length".into(), Value::Number(0.0));
            rt.object_set(registry, event.into(), Value::Object(a));
            a
        }
    };
    let len = rt.array_length(arr);
    rt.object_set(arr, len.to_string(), listener);
    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
}

fn make_canonical_conn(rt: &mut Runtime) -> ObjectRef {
    let conn = new_object(rt);
    let registry = new_object(rt);
    rt.set_engine_sentinel(conn, TLS_REG_SLOT, Value::Object(registry));
    rt.object_set(conn, "encrypted".into(), Value::Boolean(true));

    register_method(rt, conn, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let id = match tls_id_of(rt, this) {
            Some(i) => i,
            None => return Ok(Value::Boolean(false)),
        };
        let bytes = write_bytes(rt, args.first());
        let ok = TLS_SESSIONS.with(|v| {
            if let Some(Some(rec)) = v.borrow_mut().get_mut(id) {
                rec.agent_id == rt.agent_id()
                    && !rec.write_shutdown
                    && send_tls_record_application_data(rec, &bytes)
            } else {
                false
            }
        });
        Ok(Value::Boolean(ok))
    });
    register_method(rt, conn, "close", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            if let Some(id) = tls_id_of(rt, this) {
                TLS_SESSIONS.with(|v| {
                    if let Some(s) = v.borrow_mut().get_mut(id) {
                        if let Some(rec) = s.as_mut().filter(|rec| rec.agent_id == rt.agent_id()) {
                            if !rec.write_shutdown {
                                let _ = rec.session.send_close_notify();
                            }
                            *s = None;
                        }
                    }
                });
            }
        }
        Ok(Value::Undefined)
    });
    for (method, event) in [
        ("onData", "data"),
        ("onClose", "close"),
        ("onError", "error"),
    ] {
        register_method(rt, conn, method, move |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let cb = args.first().cloned().unwrap_or(Value::Undefined);
            add_listener(rt, this, event, cb);
            Ok(Value::Object(this))
        });
    }
    conn
}

fn canonical_connect(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    let opts = match args.first() {
        Some(Value::Object(o)) => *o,
        _ => {
            return Err(RuntimeError::TypeError(
                "cruft:tls.connect: an options object with host + port is required".into(),
            ))
        }
    };
    reject_unsupported_revocation_options(rt, opts, "cruft:tls.connect")?;
    reject_unsupported_client_certificate_options(rt, opts, "cruft:tls.connect")?;
    reject_unsupported_canonical_client_policy_options(rt, opts)?;
    let host = match rt.object_get(opts, "host") {
        Value::String(s) => s.as_str().to_string(),
        _ => match rt.object_get(opts, "servername") {
            Value::String(s) => s.as_str().to_string(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "cruft:tls.connect: host required".into(),
                ))
            }
        },
    };
    let port = match rt.object_get(opts, "port") {
        Value::Number(n) => n as u16,
        _ => {
            return Err(RuntimeError::TypeError(
                "cruft:tls.connect: port required".into(),
            ))
        }
    };
    let caller = caller_module_id(rt);
    rt.caps
        .require_net(
            &caps::Net::none(),
            caps::NetOp::Connect {
                host: host.clone(),
                port,
            },
            &caller,
        )
        .map_err(|e| RuntimeError::TypeError(e.to_string()))?;

    let p = new_promise(rt);
    let trust = match default_trust_store(rt) {
        Ok(t) => t,
        Err(e) => {
            let err = make_err(rt, format!("tls: trust store {e:?}"));
            reject_promise(rt, p, err);
            return Ok(Value::Object(p));
        }
    };
    let session = match tls_connect(&host, port, &trust) {
        Ok(s) => s,
        Err(e) => {
            let err = make_err(rt, format!("cruft:tls.connect: {}", e.external_message()));
            reject_promise(rt, p, err);
            return Ok(Value::Object(p));
        }
    };
    if let Err(e) = session.transport.set_nonblocking(true) {
        let err = make_err(rt, format!("tls: set_nonblocking {e:?}"));
        reject_promise(rt, p, err);
        return Ok(Value::Object(p));
    }
    let realm = rt.current_realm;
    let conn = make_canonical_conn(rt);
    let id = register_session(TlsRecord {
        agent_id: rt.agent_id(),
        session,
        accumulator: Vec::new(),
        socket: conn,
        realm,
        max_send_fragment: None,
        server_name: host,
        tls13_ticket_identity: None,
        write_shutdown: false,
        peer_ended: false,
        fin_pending: false,
        close_pending: false,
    });
    rt.set_engine_sentinel(conn, "__tls_id", Value::Number(id as f64));
    resolve_promise(rt, p, Value::Object(conn));
    Ok(Value::Object(p))
}

fn reject_unsupported_canonical_client_policy_options(
    rt: &Runtime,
    opts: ObjectRef,
) -> Result<(), RuntimeError> {
    for key in [
        "ALPNProtocols",
        "ca",
        "checkServerIdentity",
        "ciphers",
        "ecdhCurve",
        "maxVersion",
        "minVersion",
        "rejectUnauthorized",
        "secureContext",
        "secureProtocol",
        "servername",
        "session",
        "socket",
    ] {
        if !matches!(rt.object_get(opts, key), Value::Undefined) {
            return Err(RuntimeError::TypeError(format!(
                "cruft:tls.connect: option `{key}` is not supported by the canonical TLS 1.3 system-trust client"
            )));
        }
    }
    Ok(())
}

pub fn install_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);
    register_method(rt, ns, "connect", |rt, args| canonical_connect(rt, args));
    register_method(rt, ns, "createServer", |rt, args| {
        do_create_tls_server_canonical(rt, args)
    });
    rt.define_global_property("__cruft_tls", Value::Object(ns));
}

use rusty_tls::handshake::{
    aead_decrypt_record, aead_encrypt_record, export_keying_material_tls13, HashAlgorithm,
    Tls13NewSessionTicket, Tls13StoredTicket, TrafficKeys,
};
use rusty_tls::server::{
    parse_cert_chain_pem, parse_ec_p256_private_key_pem, parse_rsa_private_key_crt_pem,
    ServerConfig,
};
use rusty_tls::{ServerHandshakeMachine, GROUP_SECP256R1, GROUP_X25519, GROUP_X25519MLKEM768};

struct TlsServerRec {
    agent_id: AgentId,
    listener_handle: u64,
    config: Option<ServerConfig>,
    sni_contexts: Vec<(String, ServerConfig)>,
    sni_callback: Value,
    server_object: ObjectRef,
    realm: usize,

    http_server_id: Option<usize>,

    canonical: bool,

    tls13_tickets: Vec<Tls13StoredTicket>,
    session_timeout_secs: u32,
}

struct Tls12HandshakeDone {
    write: TrafficKeys,
    read: TrafficKeys,
    cipher_suite: u16,
    local_finished: Vec<u8>,
    peer_finished: Vec<u8>,
    session_id: Vec<u8>,

    session_data: Vec<u8>,
    resumed: bool,

    keylog: Vec<String>,
}

fn tls_listener_count(rt: &mut Runtime, emitter: ObjectRef, name: &str) -> usize {
    let method = rt.object_get(emitter, "listenerCount");
    if !rt.is_callable(&method) {
        return 0;
    }
    match rt.call_function(method, Value::Object(emitter), vec![js_string(name)]) {
        Ok(Value::Number(n)) if n > 0.0 => n as usize,
        _ => 0,
    }
}

fn tls_server_admits_tls12(rt: &Runtime, server_object: ObjectRef) -> bool {
    if std::env::var("CRUFT_TLS_MIN_VERSION").is_ok_and(|v| v == "TLSv1.3") {
        return false;
    }
    match rt.object_get(server_object, "__tls_server_options") {
        Value::Object(options) => !matches!(
            rt.object_get(options, "minVersion"),
            Value::String(v) if v.as_str() == "TLSv1.3"
        ),
        _ => true,
    }
}

fn tls_server_capped_at_tls12(rt: &mut Runtime, server_object: ObjectRef) -> bool {
    let Value::Object(options) = rt.object_get(server_object, "__tls_server_options") else {
        return std::env::var("CRUFT_TLS_MAX_VERSION").is_ok_and(|v| v == "TLSv1.2");
    };
    match rt.object_get(options, "maxVersion") {
        Value::String(v) => return v.as_str() == "TLSv1.2",
        _ => {}
    }
    if let Some((_, Some(max))) = secure_protocol_bounds_from_options(rt, options) {
        return max == 0x0303;
    }
    std::env::var("CRUFT_TLS_MAX_VERSION").is_ok_and(|v| v == "TLSv1.2")
}

fn try_start_tls12_server_handshake(
    rt: &mut Runtime,
    conn: &mut TlsServerConn,
    error: Option<&TlsError>,
    buffered: &[u8],
) -> bool {

    let version_refusal = match error {
        None => true,
        Some(TlsError::SignatureFail(message)) => message == rusty_tls::CLIENT_DID_NOT_OFFER_TLS13,
        Some(_) => false,
    };
    if !version_refusal || !tls_server_admits_tls12(rt, conn.server_object) {
        return false;
    }
    let Some(config) = conn.config.as_ref() else {
        return false;
    };
    if config.cert_chain.is_empty() {
        return false;
    }

    let Some((22, client_hello, used)) = take_record(buffered) else {
        return false;
    };
    if used != buffered.len()
        || !matches!(rusty_tls::handshake::decode_handshake(&client_hello), Ok((_, n)) if n == client_hello.len())
    {
        return false;
    }
    let Ok(clone) = rusty_sockets::stream_clone_any(conn.stream_id) else {
        return false;
    };
    let transport = match clone {
        rusty_sockets::StreamClone::Tcp(stream) => {
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
            TcpTlsTransport::Tcp(stream)
        }
        #[cfg(unix)]
        rusty_sockets::StreamClone::Unix(stream) => {
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
            TcpTlsTransport::from_unix(stream)
        }
    };
    let mut cert_chain = config.cert_chain.clone();
    let mut rsa_key = config.rsa_key.clone();
    let mut signing_key = config.signing_key.clone();

    if let Value::Object(options) = rt.object_get(conn.server_object, "__tls_server_options") {
        let credentials = tls_server_credentials(rt, options);
        if credentials.len() > 1 {
            let keys: Vec<rusty_tls::tls12::Tls12ServerKey<'_>> = credentials
                .iter()
                .map(|c| match c.rsa_key.as_ref() {
                    Some(rsa) => rusty_tls::tls12::Tls12ServerKey::Rsa(rsa),
                    None => rusty_tls::tls12::Tls12ServerKey::EcdsaP256(&c.signing_key),
                })
                .collect();
            if let Some(index) = rusty_tls::tls12::select_tls12_credential(&client_hello, &keys) {
                drop(keys);
                let chosen = credentials.into_iter().nth(index).expect("index in range");
                cert_chain = chosen.chain;
                rsa_key = chosen.rsa_key;
                signing_key = chosen.signing_key;
            }
        }
    }

    let tls13_capable = !tls_server_capped_at_tls12(rt, conn.server_object);

    let (resume_tx, resume_rx) = std::sync::mpsc::channel::<Option<Vec<u8>>>();
    let offered_id = rusty_tls::tls12::tls12_client_hello_session_id(&client_hello);
    match offered_id.as_ref() {
        Some(id) if tls_listener_count(rt, conn.server_object, "resumeSession") > 0 => {
            let sent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let tx = resume_tx.clone();
            let wake_for_cb = rt.agent_wake_handle();
            let cb = make_callable(rt, "tls.Server.resumeSession.cb", move |rt, args| {
                if sent.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return Ok(Value::Undefined);
                }
                let data = match args.get(1) {
                    Some(Value::Object(id)) => rt.typed_array_view_bytes(*id),
                    _ => None,
                };
                let failed = !matches!(args.first(), None | Some(Value::Undefined | Value::Null));
                let _ = tx.send(if failed { None } else { data });
                notify_agent_wake(&wake_for_cb);
                Ok(Value::Undefined)
            });
            let id_buf = net_buffer_from_bytes(rt, id);
            net_emit(
                rt,
                conn.server_object,
                "resumeSession",
                vec![id_buf, Value::Object(cb)],
            );
        }
        _ => {
            let _ = resume_tx.send(None);
        }
    }
    let wake = rt.agent_wake_handle();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let key = match rsa_key.as_ref() {
            Some(rsa) => rusty_tls::tls12::Tls12ServerKey::Rsa(rsa),
            None => rusty_tls::tls12::Tls12ServerKey::EcdsaP256(&signing_key),
        };
        let resume = resume_rx
            .recv_timeout(std::time::Duration::from_secs(30))
            .ok()
            .flatten()
            .filter(|data| data.len() == 50)
            .and_then(|data| {
                Some(rusty_tls::tls12::Tls12ServerResume {
                    session_id: offered_id.clone()?,
                    master_secret: data[..48].to_vec(),
                    cipher_suite: u16::from_be_bytes([data[48], data[49]]),
                })
            });
        let result = rusty_tls::tls12::server_handshake_tls12_session(
            transport,
            &client_hello,
            &cert_chain,
            key,
            tls13_capable,
            resume,
            true,
        )
        .map(|mut session| {

            let keylog = vec![rusty_tls::driver::nss_keylog_line(
                "CLIENT_RANDOM",
                client_hello.get(6..38).unwrap_or(&[]),
                &session.master_secret,
            )];
            let mut session_data = std::mem::take(&mut session.master_secret);
            session_data.extend_from_slice(&session.cipher_suite.to_be_bytes());
            Tls12HandshakeDone {
                write: session.write_keys.clone(),
                read: session.read_keys.clone(),
                cipher_suite: session.cipher_suite,
                local_finished: std::mem::take(&mut session.local_finished),
                peer_finished: std::mem::take(&mut session.peer_finished),
                session_id: std::mem::take(&mut session.session_id),
                session_data,
                resumed: session.resumed,
                keylog,
            }
        })
        .map_err(|e| e.to_string());
        let _ = tx.send(result);
        notify_agent_wake(&wake);
    });
    conn.tls12_pending = Some(rx);
    true
}

fn server_seal_record(
    tls12: bool,
    keys: &TrafficKeys,
    seq: u64,
    content_type: u8,
    plaintext: &[u8],
) -> Result<Vec<u8>, TlsError> {
    if tls12 {
        let frag = rusty_tls::tls12::encrypt_record_tls12(
            &keys.key,
            &keys.iv,
            seq,
            content_type,
            plaintext,
        )?;
        Ok(frame_record(content_type, &frag))
    } else {
        Ok(frame_record(
            23,
            &aead_encrypt_record(keys, seq, content_type, plaintext)?,
        ))
    }
}

fn server_open_record(
    tls12: bool,
    keys: &TrafficKeys,
    seq: u64,
    outer_type: u8,
    frag: &[u8],
) -> Result<(u8, Vec<u8>), TlsError> {
    if tls12 {
        let pt =
            rusty_tls::tls12::decrypt_record_tls12(&keys.key, &keys.iv, seq, outer_type, frag)?;
        Ok((outer_type, pt))
    } else {
        aead_decrypt_record(keys, seq, frag)
    }
}

struct TlsServerConn {
    agent_id: AgentId,
    stream_id: u64,
    machine: Option<ServerHandshakeMachine>,
    config: Option<ServerConfig>,
    sni_contexts: Vec<(String, ServerConfig)>,
    sni_callback: Value,
    server_app: Option<TrafficKeys>,
    client_app: Option<TrafficKeys>,
    server_seq: u64,
    client_seq: u64,
    rbuf: Vec<u8>,
    socket: ObjectRef,
    server_object: ObjectRef,
    realm: usize,
    http_server_id: Option<usize>,
    http_rbuf: Vec<u8>,

    http_idle: bool,

    http_idle_since: Option<std::time::Instant>,
    canonical: bool,

    h2: Option<rusty_http2_conn::Http2Connection>,

    node_h2_mode: bool,

    h2_session: Option<ObjectRef>,
    selected_alpn: Option<Vec<u8>>,
    exporter_master_secret: Option<rusty_tls::TlsSecret>,
    local_finished: Option<Vec<u8>>,
    peer_finished: Option<Vec<u8>>,
    local_certificate_der: Option<Vec<u8>>,
    max_send_fragment: Option<usize>,

    tls13_tickets: Vec<Tls13StoredTicket>,

    pending_tls13_tickets: Vec<Tls13StoredTicket>,

    tls12: bool,

    tls12_pending: Option<std::sync::mpsc::Receiver<Result<Tls12HandshakeDone, String>>>,
    write_shutdown: bool,
    session_timeout_secs: u32,

    wbuf: Vec<u8>,

    fin_sent: bool,

    release_after_drain: bool,

    accepted_at: std::time::Instant,
}

fn server_conn_queue_write(conn: &mut TlsServerConn, framed: &[u8]) -> bool {
    conn.wbuf.extend_from_slice(framed);
    server_conn_flush(conn)
}

fn server_conn_flush(conn: &mut TlsServerConn) -> bool {
    while !conn.wbuf.is_empty() {
        match rusty_sockets::stream_try_write(conn.stream_id, &conn.wbuf) {
            Ok(Some(0)) | Ok(None) => break,
            Ok(Some(written)) => {
                conn.wbuf.drain(0..written);
            }
            Err(_) => {
                conn.wbuf.clear();
                return false;
            }
        }
    }
    if conn.wbuf.is_empty() && conn.write_shutdown && !conn.fin_sent {
        let _ = rusty_sockets::stream_shutdown_write(conn.stream_id);
        conn.fin_sent = true;
    }
    true
}

fn new_server_tls13_ticket(lifetime_secs: u32) -> Result<Tls13NewSessionTicket, RuntimeError> {
    let mut ticket = [0u8; 32];
    let mut nonce = [0u8; 8];
    let mut age_add = [0u8; 4];
    rusty_web_crypto::get_random_values(&mut ticket)
        .and_then(|_| rusty_web_crypto::get_random_values(&mut nonce))
        .and_then(|_| rusty_web_crypto::get_random_values(&mut age_add))
        .map_err(|e| RuntimeError::TypeError(format!("tls ticket RNG: {e}")))?;
    Ok(Tls13NewSessionTicket {
        lifetime_secs,
        age_add: u32::from_be_bytes(age_add),
        nonce: nonce.to_vec(),
        ticket: ticket.to_vec(),
    })
}

fn current_unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

thread_local! {
    static TLS_SERVERS: RefCell<Vec<Option<TlsServerRec>>> = const { RefCell::new(Vec::new()) };
    static TLS_SERVER_CONNS: RefCell<Vec<Option<TlsServerConn>>> = const { RefCell::new(Vec::new()) };
}

const HTTPS_SERVER_SLOT: &str = "__cruft_https_server";

fn retire_tls_http_connections(rt: &mut Runtime, server: ObjectRef, idle_only: bool) {
    let agent_id = rt.agent_id();
    let retired = TLS_SERVER_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let mut closed = Vec::new();
        for slot in connections.iter_mut() {
            let Some(conn) = slot.as_mut() else { continue };
            if conn.agent_id == agent_id
                && conn.server_object == server
                && conn.http_server_id.is_some()
                && (conn.http_idle || !idle_only)
            {
                server_conn_shutdown_write(conn);
                closed.push((conn.stream_id, conn.socket));
                *slot = None;
            }
        }
        closed
    });
    for (stream_id, socket) in retired {
        let _ = rusty_sockets::handle_close(stream_id);
        net_emit(rt, socket, "close", vec![]);
    }
    finish_tls_server_close_if_drained(rt, server);
}

fn finish_tls_server_close_if_drained(rt: &mut Runtime, server: ObjectRef) {
    if !matches!(
        rt.object_get(server, "__tls_close_pending"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(server, "__tls_close_completion_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    let agent_id = rt.agent_id();
    let has_live_connection = TLS_SERVER_CONNS.with(|connections| {
        connections
            .borrow()
            .iter()
            .flatten()
            .any(|conn| conn.agent_id == agent_id && conn.server_object == server)
    });
    if has_live_connection {
        return;
    }

    rt.object_set(
        server,
        "__tls_close_completion_scheduled".into(),
        Value::Boolean(true),
    );
    let callback = rt.object_get(server, "__tls_close_callback");
    let mut roots = vec![server];
    if let Value::Object(callback) = callback {
        roots.push(callback);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "tls.server close completion",
        roots,
        move |rt| {
            if matches!(
                rt.object_get(server, "__tls_close_emitted"),
                Value::Boolean(true)
            ) {
                return Ok(());
            }
            rt.object_set(server, "__tls_close_emitted".into(), Value::Boolean(true));
            net_emit(rt, server, "close", vec![]);
            Ok(())
        },
    );
}

pub fn collect_roots(roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(AgentId::DEFAULT, roots);
}

pub fn collect_roots_for_runtime(rt: &Runtime, roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(rt.agent_id(), roots);
}

fn collect_roots_for_agent(agent_id: AgentId, roots: &mut Vec<ObjectRef>) {
    JS_STREAM_SOCKET_ROOTS.with(|v| {
        for (owner, socket) in v.borrow().iter() {
            if *owner == agent_id {
                roots.push(*socket);
            }
        }
    });
    TLS_SESSIONS.with(|v| {
        for s in v.borrow().iter().flatten() {
            if s.agent_id != agent_id {
                continue;
            }
            roots.push(s.socket);
        }
    });
    TLS_SERVERS.with(|v| {
        for s in v.borrow().iter().flatten() {
            if s.agent_id != agent_id {
                continue;
            }
            roots.push(s.server_object);
            if let Value::Object(cb) = &s.sni_callback {
                roots.push(*cb);
            }
        }
    });
    TLS_SERVER_CONNS.with(|v| {
        for c in v.borrow().iter().flatten() {
            if c.agent_id != agent_id {
                continue;
            }
            roots.push(c.socket);
            roots.push(c.server_object);
            if let Some(session) = c.h2_session {
                roots.push(session);
            }
            if let Value::Object(cb) = &c.sni_callback {
                roots.push(*cb);
            }
        }
    });
}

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

fn tls_sconn_id_of(rt: &Runtime, obj: ObjectRef) -> Option<usize> {
    match rt.object_get(obj, "__tls_sconn_id") {
        Value::Number(n) => Some(n as usize),
        _ => None,
    }
}

fn make_server_tls_socket(rt: &mut Runtime, stream_id: u64) -> ObjectRef {
    let obj = new_object(rt);
    install_emitter(rt, obj);
    rt.set_engine_sentinel(obj, "__tls_ephemeral_key_info", Value::Null);

    rt.object_set(obj, "servername".into(), Value::Boolean(false));
    rt.object_set(obj, "encrypted".into(), Value::Boolean(true));
    rt.object_set(obj, "readable".into(), Value::Boolean(true));
    rt.object_set(obj, "writable".into(), Value::Boolean(true));
    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));

    rt.object_set(obj, "bytesRead".into(), Value::Number(0.0));
    rt.object_set(obj, "bytesWritten".into(), Value::Number(0.0));
    if let Ok(peer) = rusty_sockets::stream_peer_addr(stream_id) {
        let (host, port) = peer.rsplit_once(':').unwrap_or((&peer, "0"));
        rt.object_set(
            obj,
            "remoteAddress".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
        );
        rt.object_set(
            obj,
            "remotePort".into(),
            Value::Number(port.parse::<u16>().unwrap_or(0) as f64),
        );
    }
    if let Ok(local) = rusty_sockets::stream_local_addr(stream_id) {
        let (host, port) = local.rsplit_once(':').unwrap_or((&local, "0"));
        rt.object_set(
            obj,
            "localAddress".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
        );
        rt.object_set(
            obj,
            "localPort".into(),
            Value::Number(port.parse::<u16>().unwrap_or(0) as f64),
        );
    }
    install_tls_socket_introspection_methods(rt, obj);

    register_method(rt, obj, "pause", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.set_engine_sentinel(this, "__tls_paused", Value::Boolean(true));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "isPaused", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        Ok(Value::Boolean(matches!(
            rt.object_get(this, "__tls_paused"),
            Value::Boolean(true)
        )))
    });
    register_method(rt, obj, "resume", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(rt.current_this());
        };
        rt.set_engine_sentinel(this, "__tls_paused", Value::Boolean(false));
        if let Value::Object(queue) = rt.object_get(this, "__tls_paused_queue") {
            rt.set_engine_sentinel(this, "__tls_paused_queue", Value::Undefined);
            for index in 0..rt.array_length(queue) {
                let chunk = rt.object_get(queue, &index.to_string());
                net_emit(rt, this, "data", vec![chunk]);
            }
        }
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let bytes = write_bytes(rt, args.first());
        let ok = match tls_sconn_id_of(rt, this) {
            Some(id) => server_conn_send(rt, id, &bytes),
            None => false,
        };
        if ok {
            account_tls_socket_write(rt, this, bytes.len());
            tls_touch_activity(rt, this);

            if let Some(callback) = args
                .iter()
                .skip(1)
                .rev()
                .find(|value| rt.is_callable(value))
            {
                let set_immediate = rt.global_get("setImmediate");
                if rt.is_callable(&set_immediate) {
                    rt.call_function(set_immediate, Value::Undefined, vec![callback.clone()])?;
                }
            }
        }
        Ok(Value::Boolean(ok))
    });
    register_method(rt, obj, "end", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            let bytes = write_bytes(rt, args.first());
            if let Some(id) = tls_sconn_id_of(rt, this) {
                if !bytes.is_empty() {
                    if server_conn_send(rt, id, &bytes) {
                        account_tls_socket_write(rt, this, bytes.len());
                    }
                }
                let agent_id = rt.agent_id();
                TLS_SERVER_CONNS.with(|conns| {
                    if let Some(conn) = conns
                        .borrow_mut()
                        .get_mut(id)
                        .and_then(|slot| slot.as_mut())
                    {
                        if conn.agent_id != agent_id {
                            return;
                        }
                        server_conn_shutdown_write(conn);
                    }
                });
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "setEncoding", |rt, args| {
        if let (Value::Object(this), Some(Value::String(enc))) = (rt.current_this(), args.first()) {
            rt.set_engine_sentinel(this, "__net_encoding", Value::String(enc.clone()));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "setNoDelay", |rt, _a| Ok(rt.current_this()));
    register_method(rt, obj, "pipe", |rt, args| {
        let source = match rt.current_this() {
            Value::Object(source) => source,
            other => return Ok(other),
        };
        let destination = match args.first() {
            Some(Value::Object(destination)) => *destination,
            _ => return Ok(Value::Object(source)),
        };
        let forward = crate::register::make_callable(rt, "tlsServerPipeData", move |rt, args| {
            let write = rt.object_get(destination, "write");
            if rt.is_callable(&write) {
                let _ = rt.call_function(write, Value::Object(destination), args.to_vec());
            }
            Ok(Value::Undefined)
        });
        let finish = crate::register::make_callable(rt, "tlsServerPipeEnd", move |rt, _args| {
            let end = rt.object_get(destination, "end");
            if rt.is_callable(&end) {
                let _ = rt.call_function(end, Value::Object(destination), Vec::new());
            }
            Ok(Value::Undefined)
        });

        net_emit_add_listener(rt, source, "data", Value::Object(forward));
        net_emit_add_listener(rt, source, "end", Value::Object(finish));
        Ok(Value::Object(destination))
    });
    register_method(rt, obj, "destroy", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            other => return Ok(other),
        };
        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
            return Ok(Value::Object(this));
        }
        let agent_id = rt.agent_id();
        let retired = tls_sconn_id_of(rt, this).and_then(|id| {
            TLS_SERVER_CONNS.with(|connections| {
                let mut connections = connections.borrow_mut();
                let connection = connections.get_mut(id)?.take()?;
                if connection.agent_id != agent_id {
                    connections[id] = Some(connection);
                    return None;
                }
                Some((connection.stream_id, connection.server_object))
            })
        });
        if let Some((stream_id, server_object)) = retired {
            let _ = rusty_sockets::handle_close(stream_id);
            rt.object_set(this, "destroyed".into(), Value::Boolean(true));
            rt.object_set(this, "readable".into(), Value::Boolean(false));
            rt.object_set(this, "writable".into(), Value::Boolean(false));

            let error = args
                .first()
                .filter(|value| matches!(value, Value::Object(_)))
                .cloned();
            let had_error = error.is_some();
            if let Some(error) = error {
                rt.object_set(this, "errored".into(), error.clone());
                net_emit(rt, this, "error", vec![error]);
            }
            net_emit(rt, this, "close", vec![Value::Boolean(had_error)]);
            finish_tls_server_close_if_drained(rt, server_object);
        }
        Ok(Value::Object(this))
    });

    register_method(rt, obj, "onData", |rt, args| {
        if let (Value::Object(this), Some(cb)) = (rt.current_this(), args.first()) {
            rt.set_engine_sentinel(this, "__cruft_ondata", cb.clone());
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "onClose", |rt, args| {
        if let (Value::Object(this), Some(cb)) = (rt.current_this(), args.first()) {
            rt.set_engine_sentinel(this, "__cruft_onclose", cb.clone());
        }
        Ok(rt.current_this())
    });

    register_method(rt, obj, "setTimeout", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            other => return Ok(other),
        };
        let ms = match args.first() {
            Some(Value::Number(ms)) if ms.is_finite() && *ms >= 0.0 => *ms,
            _ => 0.0,
        };
        if let Some(callback) = args.get(1).filter(|value| rt.is_callable(value)).cloned() {
            let once = rt.object_get(this, "once");
            if rt.is_callable(&once) {
                rt.call_function(
                    once,
                    Value::Object(this),
                    vec![js_string("timeout"), callback],
                )?;
            }
        }
        let generation = match rt.object_get(this, "__tls_timeout_generation") {
            Value::Number(n) => n + 1.0,
            _ => 1.0,
        };
        rt.set_engine_sentinel(this, "__tls_timeout_generation", Value::Number(generation));
        rt.object_set(this, "timeout".into(), Value::Number(ms));
        if ms > 0.0 {
            tls_touch_activity(rt, this);
            arm_tls_idle_timer(rt, this, ms, generation)?;
        }
        Ok(Value::Object(this))
    });
    if let Value::Object(tls) = rt.global_get("tls") {
        if let Value::Object(ctor) = rt.object_get(tls, "TLSSocket") {
            if let Value::Object(proto) = rt.object_get(ctor, "prototype") {

                let _ = rt.ordinary_set_prototype_of(obj, Some(proto));
                crate::net::copy_emitter_methods_own(rt, obj);
            }
        }
    }
    obj
}

fn tls_touch_activity(rt: &mut Runtime, socket: ObjectRef) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    rt.set_engine_sentinel(socket, "__tls_last_activity_ms", Value::Number(now));
}

fn arm_tls_idle_timer(
    rt: &mut Runtime,
    socket: ObjectRef,
    delay_ms: f64,
    generation: f64,
) -> Result<(), RuntimeError> {
    let check = make_callable(rt, "tls socket idle timeout", move |rt, _args| {
        if !matches!(rt.object_get(socket, "__tls_timeout_generation"), Value::Number(g) if g == generation)
            || matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true))
        {
            return Ok(Value::Undefined);
        }
        let ms = match rt.object_get(socket, "timeout") {
            Value::Number(ms) if ms > 0.0 => ms,
            _ => return Ok(Value::Undefined),
        };
        let last = match rt.object_get(socket, "__tls_last_activity_ms") {
            Value::Number(last) => last,
            _ => 0.0,
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let idle = now - last;
        if idle + 1.0 >= ms {
            net_emit_result(rt, socket, "timeout", Vec::new())?;
        } else {
            arm_tls_idle_timer(rt, socket, ms - idle, generation)?;
        }
        Ok(Value::Undefined)
    });
    let set_timeout = rt.global_get("setTimeout");
    if rt.is_callable(&set_timeout) {
        rt.call_function(
            set_timeout,
            Value::Undefined,
            vec![Value::Object(check), Value::Number(delay_ms.max(1.0))],
        )?;
    }
    Ok(())
}

fn attach_constructed_server_tls_socket(
    rt: &mut Runtime,
    socket: ObjectRef,
    raw_socket: ObjectRef,
    secure_context: ObjectRef,
    sni_callback: Value,
) -> Result<(), RuntimeError> {

    let has_credentials = ["cert", "__tls_cert", "pfx", "__tls_pfx", "key", "__tls_key"]
        .iter()
        .any(|key| {
            !matches!(
                rt.object_get(secure_context, key),
                Value::Undefined | Value::Null
            )
        });
    let config = if has_credentials {
        Some(server_config_from_context_or_options(rt, secure_context)?)
    } else {
        None
    };
    let initial_input = match rt.object_get(raw_socket, "__net_pending_read") {
        Value::Object(value) => rt.typed_array_view_bytes(value).unwrap_or_default(),
        _ => Vec::new(),
    };

    #[cfg(unix)]
    let stream_id = if is_js_duplex_transport(rt, raw_socket) {
        let (stream_id, bridged) = rusty_sockets::stream_socketpair()
            .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?;
        install_socketpair_bridge(rt, raw_socket, bridged)?;

        rt.set_engine_sentinel(socket, "__tls_js_stream_backed", Value::Boolean(true));
        stream_id
    } else {
        crate::net::take_stream_id_for_tls_server(rt, raw_socket)
            .map_err(RuntimeError::TypeError)?
    };
    #[cfg(not(unix))]
    let stream_id = crate::net::take_stream_id_for_tls_server(rt, raw_socket)
        .map_err(RuntimeError::TypeError)?;
    rusty_sockets::stream_set_nonblocking(stream_id, true)
        .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?;
    let machine = match config.clone() {
        Some(config) => Some(
            ServerHandshakeMachine::new_with_sni_contexts(config, Vec::new())
                .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?,
        ),
        None => None,
    };
    let agent_id = rt.agent_id();
    let realm = rt.current_realm;
    let id = TLS_SERVER_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        connections.push(Some(TlsServerConn {
            agent_id,
            stream_id,
            machine,
            config,
            sni_contexts: Vec::new(),
            sni_callback: if rt.is_callable(&sni_callback) {
                sni_callback.clone()
            } else {
                Value::Undefined
            },
            server_app: None,
            client_app: None,
            server_seq: 0,
            client_seq: 0,
            rbuf: initial_input,
            socket,
            server_object: socket,
            realm,
            http_server_id: None,
            http_rbuf: Vec::new(),
            http_idle: false,
            http_idle_since: None,
            canonical: false,
            h2: None,
            node_h2_mode: false,
            h2_session: None,
            selected_alpn: None,
            exporter_master_secret: None,
            local_finished: None,
            peer_finished: None,
            local_certificate_der: None,
            max_send_fragment: None,
            tls13_tickets: Vec::new(),
            pending_tls13_tickets: Vec::new(),
            tls12: false,
            tls12_pending: None,
            write_shutdown: false,
            session_timeout_secs: 300,
            wbuf: Vec::new(),
            fin_sent: false,
            release_after_drain: false,
            accepted_at: std::time::Instant::now(),
        }));
        connections.len() - 1
    });
    rt.set_engine_sentinel(socket, "__tls_sconn_id", Value::Number(id as f64));
    rt.set_engine_sentinel(socket, "__tls_constructed_server", Value::Boolean(true));
    rt.object_set(socket, "encrypted".into(), Value::Boolean(true));
    Ok(())
}

fn attach_server_owned_raw_socket(
    rt: &mut Runtime,
    server_object: ObjectRef,
    raw_socket: ObjectRef,
) -> Result<(), RuntimeError> {
    let agent_id = rt.agent_id();
    let admission = TLS_SERVERS.with(|servers| {
        servers
            .borrow()
            .iter()
            .flatten()
            .find(|rec| rec.agent_id == agent_id && rec.server_object == server_object)
            .map(|rec| {
                (
                    rec.config.clone(),
                    rec.sni_contexts.clone(),
                    rec.sni_callback.clone(),
                    rec.realm,
                    rec.http_server_id,
                    rec.canonical,
                    server_tickets(rec.agent_id, rec.server_object),
                    rec.session_timeout_secs,
                )
            })
    });
    let (config, sni_contexts, sni_callback, realm, http_server_id, canonical, tickets, timeout) =
        match admission {
            Some(admission) => admission,
            None => {
                let options = match rt.object_get(server_object, "__tls_server_options") {
                    Value::Object(options) => options,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "tls.Server has no secure context".into(),
                        ))
                    }
                };
                (
                    Some(server_config_from_options(rt, options)?),
                    Vec::new(),
                    Value::Undefined,
                    rt.current_realm,
                    None,
                    false,
                    server_tickets(rt.agent_id(), server_object),
                    300,
                )
            }
        };
    let config_for_machine = config
        .clone()
        .ok_or_else(|| RuntimeError::TypeError("tls.Server has no secure context".into()))?;

    #[cfg(unix)]
    let stream_id = if is_js_duplex_transport(rt, raw_socket) {
        let (stream_id, bridged) = rusty_sockets::stream_socketpair()
            .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?;
        install_socketpair_bridge(rt, raw_socket, bridged)?;
        stream_id
    } else {
        crate::net::take_stream_id_for_tls_server(rt, raw_socket)
            .map_err(RuntimeError::TypeError)?
    };
    #[cfg(not(unix))]
    let stream_id = crate::net::take_stream_id_for_tls_server(rt, raw_socket)
        .map_err(RuntimeError::TypeError)?;
    rusty_sockets::stream_set_nonblocking(stream_id, true)
        .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?;
    let machine =
        ServerHandshakeMachine::new_with_sni_contexts(config_for_machine, sni_contexts.clone())
            .map_err(|error| RuntimeError::TypeError(format!("tls server: {error}")))?;
    let socket = make_server_tls_socket(rt, stream_id);
    let id = TLS_SERVER_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        connections.push(Some(TlsServerConn {
            agent_id,
            stream_id,
            machine: Some(machine),
            config,
            sni_contexts,
            sni_callback,
            server_app: None,
            client_app: None,
            server_seq: 0,
            client_seq: 0,
            rbuf: Vec::new(),
            socket,
            server_object,
            realm,
            http_server_id,
            http_rbuf: Vec::new(),
            http_idle: false,
            http_idle_since: None,
            canonical,
            h2: None,
            node_h2_mode: false,
            h2_session: None,
            selected_alpn: None,
            exporter_master_secret: None,
            local_finished: None,
            peer_finished: None,
            local_certificate_der: None,
            max_send_fragment: None,
            tls13_tickets: tickets,
            pending_tls13_tickets: Vec::new(),
            tls12: false,
            tls12_pending: None,
            write_shutdown: false,
            session_timeout_secs: timeout,
            wbuf: Vec::new(),
            fin_sent: false,
            release_after_drain: false,
            accepted_at: std::time::Instant::now(),
        }));
        connections.len() - 1
    });
    rt.set_engine_sentinel(socket, "__tls_sconn_id", Value::Number(id as f64));

    let paired_socket = socket;
    let raw_close = make_callable(rt, "tls.Server.rawConnectionClose", move |rt, _args| {
        let agent_id = rt.agent_id();
        let stream = TLS_SERVER_CONNS.with(|connections| {
            connections.borrow_mut().get_mut(id).and_then(|slot| {
                let connection = slot.as_ref()?;
                if connection.agent_id != agent_id {
                    return None;
                }
                let stream = connection.stream_id;
                *slot = None;
                Some(stream)
            })
        });
        if let Some(stream) = stream {
            let _ = rusty_sockets::handle_close(stream);
            rt.object_set(paired_socket, "destroyed".into(), Value::Boolean(true));
            rt.object_set(paired_socket, "readable".into(), Value::Boolean(false));
            rt.object_set(paired_socket, "writable".into(), Value::Boolean(false));
            net_emit(rt, paired_socket, "close", vec![Value::Boolean(false)]);
            finish_tls_server_close_if_drained(rt, server_object);
        }
        Ok(Value::Undefined)
    });
    net_emit_add_listener(rt, raw_socket, "close", Value::Object(raw_close));
    Ok(())
}

fn server_conn_shutdown_write(conn: &mut TlsServerConn) {
    if conn.write_shutdown {
        return;
    }
    let _ = server_conn_queue_pending_tickets(conn);
    if let Some(keys) = conn.server_app.clone() {
        let alert = rusty_tls::record::encode_alert(
            rusty_tls::record::AlertLevel::Warning,
            rusty_tls::record::AlertDescription::CLOSE_NOTIFY,
        );
        if let Ok(framed) = server_seal_record(conn.tls12, &keys, conn.server_seq, 21, &alert) {
            conn.server_seq += 1;

            conn.wbuf.extend_from_slice(&framed);
        }
    }
    conn.write_shutdown = true;
    let _ = server_conn_flush(conn);
}

fn server_conn_queue_pending_tickets(conn: &mut TlsServerConn) -> bool {
    let Some(keys) = conn.server_app.clone() else {
        return true;
    };
    for ticket in std::mem::take(&mut conn.pending_tls13_tickets) {
        let body = match rusty_tls::handshake::encode_tls13_new_session_ticket(&ticket.ticket) {
            Ok(body) => body,
            Err(_) => return false,
        };
        let message =
            rusty_tls::handshake::encode_handshake(&rusty_tls::handshake::HandshakeMessage {
                msg_type: rusty_tls::handshake::HandshakeType::NewSessionTicket,
                body,
            });
        let framed = match server_seal_record(conn.tls12, &keys, conn.server_seq, 22, &message) {
            Ok(framed) => framed,
            Err(_) => return false,
        };
        conn.server_seq += 1;
        if !server_conn_queue_write(conn, &framed) {
            return false;
        }
    }
    true
}

fn server_conn_fail_protocol(conn: &mut TlsServerConn) {
    if conn.write_shutdown {
        return;
    }
    if let Some(keys) = conn.server_app.clone() {
        let alert = rusty_tls::record::encode_alert(
            rusty_tls::record::AlertLevel::Fatal,
            rusty_tls::record::AlertDescription::UNEXPECTED_MESSAGE,
        );
        if let Ok(framed) = server_seal_record(conn.tls12, &keys, conn.server_seq, 21, &alert) {
            conn.server_seq += 1;
            let _ = rusty_sockets::stream_write_all(conn.stream_id, &framed);
        }
    }
    let _ = rusty_sockets::stream_shutdown_write(conn.stream_id);
    conn.write_shutdown = true;
}

fn server_conn_send(rt: &Runtime, id: usize, bytes: &[u8]) -> bool {
    let agent_id = rt.agent_id();
    TLS_SERVER_CONNS.with(|conns| {
        let mut conns = conns.borrow_mut();
        let conn = match conns.get_mut(id).and_then(|c| c.as_mut()) {
            Some(c) => c,
            None => return false,
        };
        if conn.agent_id != agent_id {
            return false;
        }
        let keys = match conn.server_app.clone() {
            Some(k) => k,
            None => return false,
        };
        let keys = &keys;

        if !server_conn_queue_pending_tickets(conn) {
            return false;
        }
        let max = conn.max_send_fragment.unwrap_or(16384).clamp(1, 16384);
        let chunks: Vec<&[u8]> = if bytes.is_empty() {
            vec![bytes]
        } else {
            bytes.chunks(max).collect()
        };
        for chunk in chunks {
            let framed = match server_seal_record(conn.tls12, keys, conn.server_seq, 23, chunk) {
                Ok(framed) => framed,
                Err(_) => return false,
            };
            conn.server_seq += 1;
            if !server_conn_queue_write(conn, &framed) {
                return false;
            }
        }
        true
    })
}

fn account_tls_socket_write(rt: &mut Runtime, socket: ObjectRef, count: usize) {
    let prior = match rt.object_get(socket, "bytesWritten") {
        Value::Number(value) if value.is_finite() && value >= 0.0 => value,
        _ => 0.0,
    };
    rt.object_set(
        socket,
        "bytesWritten".into(),
        Value::Number(prior + count as f64),
    );
}

pub(crate) fn write_https_response(rt: &Runtime, id: usize, bytes: &[u8]) -> bool {
    server_conn_send(rt, id, bytes)
}

pub(crate) fn finish_https_response(rt: &mut Runtime, id: usize, keep_alive: bool) {
    let agent_id = rt.agent_id();
    let retired_server = TLS_SERVER_CONNS.with(|conns| {
        let mut conns = conns.borrow_mut();
        if let Some(conn) = conns.get_mut(id).and_then(|slot| slot.as_mut()) {
            if conn.agent_id == agent_id {
                if keep_alive {
                    conn.http_idle = true;
                    conn.http_idle_since = Some(std::time::Instant::now());
                } else {
                    let server = conn.server_object;
                    server_conn_shutdown_write(conn);
                    let _ = rusty_sockets::handle_close(conn.stream_id);
                    conns[id] = None;
                    return Some(server);
                }
            }
        }
        None
    });
    if let Some(server) = retired_server {
        finish_tls_server_close_if_drained(rt, server);
    }
}

fn pem_option(rt: &mut Runtime, v: Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.as_str().to_string()),
        Value::Object(id) => {
            let receiver = Value::Object(id);
            let _receiver_roots = rt.push_temporary_value_roots(std::slice::from_ref(&receiver));
            let ts = rt.object_get(id, "toString");
            if rt.is_callable(&ts) {
                let _call_roots = rt.push_temporary_value_roots(&[receiver.clone(), ts.clone()]);
                if let Ok(Value::String(s)) = rt.call_function(ts, receiver, Vec::new()) {
                    return Some(s.as_str().to_string());
                }
            }
            None
        }
        _ => None,
    }
}

struct TlsServerCredential {
    chain: Vec<Vec<u8>>,
    signing_key: Vec<u8>,
    rsa_key: Option<rusty_tls::server::RsaPrivateKey>,
}

fn tls_pem_option_list(rt: &mut Runtime, value: Value) -> Vec<String> {
    match value {
        Value::Object(id) if tls_is_js_array(rt, id) => {
            let length = match rt.object_get(id, "length") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                _ => 0,
            };
            let mut out = Vec::new();
            for index in 0..length {
                let entry = rt.object_get(id, &index.to_string());
                let entry = match entry {
                    Value::Object(obj)
                        if !matches!(rt.object_get(obj, "pem"), Value::Undefined) =>
                    {
                        rt.object_get(obj, "pem")
                    }
                    other => other,
                };
                if let Some(pem) = pem_option(rt, entry) {
                    out.push(pem);
                }
            }
            out
        }
        other => pem_option(rt, other).into_iter().collect(),
    }
}

fn tls_option_bytes(rt: &mut Runtime, value: &Value) -> Option<Vec<u8>> {
    match value {
        Value::String(s) => Some(s.as_str().as_bytes().to_vec()),
        Value::Object(id) => rt.typed_array_view_bytes(*id),
        _ => None,
    }
}

fn tls_pfx_credentials(
    rt: &mut Runtime,
    opts: ObjectRef,
) -> Result<Vec<TlsServerCredential>, RuntimeError> {
    let pfx_v = rt.object_get(opts, "pfx");
    if matches!(pfx_v, Value::Undefined | Value::Null) {
        return Ok(Vec::new());
    }
    let default_pass = match rt.object_get(opts, "passphrase") {
        Value::String(s) => s.as_str().to_string(),
        _ => String::new(),
    };
    let mut entries: Vec<(Value, String)> = Vec::new();
    match &pfx_v {
        Value::Object(id) if tls_is_js_array(rt, *id) => {
            let length = match rt.object_get(*id, "length") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                _ => 0,
            };
            for index in 0..length {
                let entry = rt.object_get(*id, &index.to_string());
                if let Value::Object(obj) = entry {
                    let buf = rt.object_get(obj, "buf");
                    if !matches!(buf, Value::Undefined) {
                        let pass = match rt.object_get(obj, "passphrase") {
                            Value::String(s) => s.as_str().to_string(),
                            _ => default_pass.clone(),
                        };
                        entries.push((buf, pass));
                        continue;
                    }
                }
                entries.push((entry, default_pass.clone()));
            }
        }
        other => entries.push((other.clone(), default_pass.clone())),
    }
    let mut out = Vec::new();
    for (value, pass) in entries {
        let Some(bytes) = tls_option_bytes(rt, &value) else {
            continue;
        };

        let contents = match crate::pkcs12::parse_pkcs12(&bytes, &pass) {
            Ok(contents) => contents,
            Err(e @ crate::pkcs12::Pkcs12Error::Unsupported) => {
                return Err(node_code_error(
                    rt,
                    "ERR_CRYPTO_UNSUPPORTED_OPERATION",
                    e.message(),
                ))
            }
            Err(e) => return Err(RuntimeError::Thrown(make_err(rt, e.message().into()))),
        };
        let Some(key_der) = contents.private_key_der else {
            return Err(RuntimeError::Thrown(make_err(
                rt,
                "Unable to load private key from PFX data".into(),
            )));
        };
        if contents.certificates.is_empty() {
            continue;
        }
        let (signing_key, rsa_key) =
            match rusty_tls::server::parse_ec_p256_private_key_der(&key_der) {
                Ok(k) => (k, None),
                Err(_) => match rusty_tls::server::parse_rsa_private_key_crt_der(&key_der) {
                    Ok(key) => (Vec::new(), Some(key)),
                    Err(_) => continue,
                },
            };
        out.push(TlsServerCredential {
            chain: contents.certificates,
            signing_key,
            rsa_key,
        });
    }
    Ok(out)
}

fn tls_server_credentials(rt: &mut Runtime, opts: ObjectRef) -> Vec<TlsServerCredential> {
    let key_v = rt.object_get(opts, "key");
    let cert_v = rt.object_get(opts, "cert");
    let arrays = [&key_v, &cert_v]
        .iter()
        .any(|v| matches!(v, Value::Object(id) if tls_is_js_array(rt, *id)));

    let pfx = tls_pfx_credentials(rt, opts).unwrap_or_default();
    if !arrays && pfx.is_empty() {
        return Vec::new();
    }
    let keys = tls_pem_option_list(rt, key_v);
    let chains: Vec<Vec<Vec<u8>>> = tls_pem_option_list(rt, cert_v)
        .iter()
        .map(|pem| parse_cert_chain_pem(pem))
        .filter(|chain| !chain.is_empty())
        .collect();
    let leaf_is_rsa = |chain: &Vec<Vec<u8>>| {
        rusty_x509::parse_certificate(&chain[0]).ok().map(|cert| {
            matches!(
                cert.subject_public_key_info.key,
                rusty_x509::PublicKey::Rsa { .. }
            )
        })
    };
    let mut out = Vec::new();
    for pem in keys {
        let (signing_key, rsa_key) = match parse_ec_p256_private_key_pem(&pem) {
            Ok(k) => (k, None),
            Err(_) => match parse_rsa_private_key_crt_pem(&pem) {
                Ok(key) => (Vec::new(), Some(key)),
                Err(_) => continue,
            },
        };
        let want_rsa = rsa_key.is_some();
        if let Some(chain) = chains
            .iter()
            .find(|chain| leaf_is_rsa(chain) == Some(want_rsa))
        {
            out.push(TlsServerCredential {
                chain: chain.clone(),
                signing_key,
                rsa_key,
            });
        }
    }
    out.extend(pfx);
    out
}

fn server_config_from_options(
    rt: &mut Runtime,
    opts: ObjectRef,
) -> Result<ServerConfig, RuntimeError> {
    let opts_v = Value::Object(opts);
    let _opts_roots = rt.push_temporary_value_roots(std::slice::from_ref(&opts_v));
    let cert_v = rt.object_get(opts, "cert");
    let _cert_roots = rt.push_temporary_value_roots(&[opts_v.clone(), cert_v.clone()]);

    let pfx_credentials = tls_pfx_credentials(rt, opts)?;
    if matches!(cert_v, Value::Undefined | Value::Null)
        && matches!(rt.object_get(opts, "key"), Value::Undefined | Value::Null)
    {
        if let Some(primary) = pfx_credentials.into_iter().next() {
            let mut chain = primary.chain;
            if let Some(ca_pem) = ca_option_string(rt, rt.object_get(opts, "ca")) {
                for certificate in parse_cert_chain_pem(&ca_pem) {
                    if !chain.contains(&certificate) {
                        chain.push(certificate);
                    }
                }
            }
            return server_config_finish(rt, opts, chain, primary.signing_key, primary.rsa_key);
        }
    }
    let cert_pem = match pem_option(rt, cert_v) {
        Some(s) => s,
        None => {
            return Err(RuntimeError::TypeError(
                "tls.createServer: `cert` (PEM) required".into(),
            ))
        }
    };
    if !cert_pem.contains("-----BEGIN ") {
        return Err(tls_pem_no_start_line_error(rt));
    }
    let key_v = rt.object_get(opts, "key");
    let _key_roots = rt.push_temporary_value_roots(&[opts_v.clone(), key_v.clone()]);
    let key_pem = match pem_option(rt, key_v) {
        Some(s) => s,
        None => {
            return Err(RuntimeError::TypeError(
                "tls.createServer: `key` (PEM) required".into(),
            ))
        }
    };
    if !key_pem.contains("-----BEGIN ") {
        return Err(tls_pem_no_start_line_error(rt));
    }
    let mut cert_chain = parse_cert_chain_pem(&cert_pem);
    if cert_chain.is_empty() {
        return Err(RuntimeError::TypeError(
            "tls.createServer: no certificate in `cert`".into(),
        ));
    }
    if let Some(ca_pem) = ca_option_string(rt, rt.object_get(opts, "ca")) {
        for certificate in parse_cert_chain_pem(&ca_pem) {
            if !cert_chain.iter().any(|present| present == &certificate) {
                cert_chain.push(certificate);
            }
        }
    }

    let (signing_key, rsa_key) = match parse_ec_p256_private_key_pem(&key_pem) {
        Ok(k) => (k, None),
        Err(ec_err) => match parse_rsa_private_key_crt_pem(&key_pem) {
            Ok(key) => (Vec::new(), Some(key)),
            Err(rsa_err) => {
                return Err(RuntimeError::TypeError(format!(
                    "tls.createServer: key parse: not EC ({ec_err}) nor RSA ({rsa_err})"
                )))
            }
        },
    };

    let (cert_chain, signing_key, rsa_key) =
        match tls_server_credentials(rt, opts).into_iter().next() {
            Some(primary) => {
                let mut chain = primary.chain;
                if let Some(ca_pem) = ca_option_string(rt, rt.object_get(opts, "ca")) {
                    for certificate in parse_cert_chain_pem(&ca_pem) {
                        if !chain.contains(&certificate) {
                            chain.push(certificate);
                        }
                    }
                }
                (chain, primary.signing_key, primary.rsa_key)
            }
            None => (cert_chain, signing_key, rsa_key),
        };

    server_config_finish(rt, opts, cert_chain, signing_key, rsa_key)
}

fn server_config_finish(
    rt: &mut Runtime,
    opts: ObjectRef,
    cert_chain: Vec<Vec<u8>>,
    signing_key: Vec<u8>,
    rsa_key: Option<rusty_tls::server::RsaPrivateKey>,
) -> Result<ServerConfig, RuntimeError> {
    let opts_v = Value::Object(opts);
    let alpn_value = rt.object_get(opts, "ALPNProtocols");
    let _alpn_roots = rt.push_temporary_value_roots(&[opts_v.clone(), alpn_value.clone()]);
    let alpn_protocols = parse_alpn_protocols(rt, alpn_value)?.unwrap_or_default();
    Ok(ServerConfig {
        cert_chain,
        signing_key,
        rsa_key,

        suites: rusty_tls::ADMITTED_SERVER_CIPHER_SUITES.to_vec(),
        groups: match rt.object_get(opts, "ecdhCurve") {
            Value::String(s) if s.as_str() != "" && s.as_str() != "auto" => {
                tls_client_named_groups(rt, opts)
            }

            _ => vec![GROUP_X25519MLKEM768, GROUP_X25519, GROUP_SECP256R1],
        },
        alpn_protocols,
    })
}

fn server_config_from_secure_context(
    rt: &mut Runtime,
    ctx: ObjectRef,
) -> Result<ServerConfig, RuntimeError> {
    let opts = rt.alloc_object(Object::new_ordinary());
    let cert_v = rt.object_get(ctx, "__tls_cert");
    let key_v = rt.object_get(ctx, "__tls_key");
    rt.object_set(opts, "cert".into(), cert_v);
    rt.object_set(opts, "key".into(), key_v);
    server_config_from_options(rt, opts)
}

fn normalize_server_alpn_for_projection(
    config: &mut ServerConfig,
    http_server_id: Option<usize>,
    node_h2_mode: bool,
) {
    if node_h2_mode {
        config.alpn_protocols = vec![b"h2".to_vec()];
    } else if http_server_id.is_some() {
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    }
}

fn server_config_from_context_or_options(
    rt: &mut Runtime,
    ctx: ObjectRef,
) -> Result<ServerConfig, RuntimeError> {
    if !matches!(rt.object_get(ctx, "__tls_cert"), Value::Undefined) {
        server_config_from_secure_context(rt, ctx)
    } else {
        server_config_from_options(rt, ctx)
    }
}

fn invoke_sni_callback(
    rt: &mut Runtime,
    callback: Value,
    server_name: &str,
    http_server_id: Option<usize>,
    node_h2_mode: bool,
) -> Result<Option<ServerConfig>, RuntimeError> {
    if !rt.is_callable(&callback) {
        return Ok(None);
    }
    let selected = Rc::new(RefCell::new(None::<ServerConfig>));
    let selected_for_cb = selected.clone();
    let cb = make_callable(rt, "tls.SNICallback.cb", move |rt, args| {
        let Some(Value::Object(ctx)) = args.get(1) else {
            return Ok(Value::Undefined);
        };
        let mut config = server_config_from_context_or_options(rt, *ctx)?;
        normalize_server_alpn_for_projection(&mut config, http_server_id, node_h2_mode);
        *selected_for_cb.borrow_mut() = Some(config);
        Ok(Value::Undefined)
    });
    let name = js_string(server_name.to_string());
    let _ = rt.call_function(callback, Value::Undefined, vec![name, Value::Object(cb)])?;
    let out = selected.borrow().clone();
    Ok(out)
}

fn sni_callback_from_options(rt: &Runtime, opts: Option<ObjectRef>) -> Value {
    match opts {
        Some(opts) => {
            let cb = rt.object_get(opts, "SNICallback");
            if rt.is_callable(&cb) {
                cb
            } else {
                Value::Undefined
            }
        }
        None => Value::Undefined,
    }
}

fn install_tls_listen(
    rt: &mut Runtime,
    server: ObjectRef,
    config: Option<ServerConfig>,
    https: bool,
    canonical: bool,
) {

    if https {
        rt.set_engine_sentinel(server, "__cruft_https_server", Value::Boolean(true));
    }
    let pending = Rc::new(RefCell::new(Some(config)));
    let pending_sni_contexts = Rc::new(RefCell::new(Vec::<(String, ServerConfig)>::new()));
    let is_https = https;
    let is_canon = canonical;
    let pending_for_secure_context = pending.clone();
    register_method(rt, server, "setSecureContext", move |rt, args| {
        let opts = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => return Ok(Value::Undefined),
        };
        let mut config = if matches!(rt.object_get(opts, "context"), Value::Object(_)) {
            None
        } else {
            match server_config_from_options(rt, opts) {
                Ok(config) => Some(config),
                Err(RuntimeError::TypeError(msg))
                    if msg.contains("`cert` (PEM) required")
                        || msg.contains("`key` (PEM) required") =>
                {
                    return Ok(Value::Undefined);
                }
                Err(err) => return Err(err),
            }
        };
        if is_https {
            if let Some(config) = config.as_mut() {
                config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
            }
        }
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Value::Number(n) = rt.object_get(this, "__tls_server_id") {
            TLS_SERVERS.with(|v| {
                if let Some(Some(rec)) = v.borrow_mut().get_mut(n as usize) {
                    if rec.agent_id == rt.agent_id() {
                        rec.config = config;
                    }
                }
            });
        } else {
            *pending_for_secure_context.borrow_mut() = Some(config);
        }
        Ok(Value::Undefined)
    });
    let pending_for_add_context = pending_sni_contexts.clone();
    register_method(rt, server, "addContext", move |rt, args| {
        let server_name = match args.first().and_then(|v| value_to_string(v.clone())) {
            Some(s) => s.trim_end_matches('.').to_ascii_lowercase(),
            None => return Ok(Value::Undefined),
        };
        let ctx = match args.get(1) {
            Some(Value::Object(id)) => *id,
            _ => return Ok(Value::Undefined),
        };
        let config_result = if !matches!(rt.object_get(ctx, "__tls_cert"), Value::Undefined) {
            server_config_from_secure_context(rt, ctx)
        } else {
            server_config_from_options(rt, ctx)
        };
        let mut config = match config_result {
            Ok(config) => config,
            Err(RuntimeError::TypeError(msg))
                if msg.contains("`cert` (PEM) required")
                    || msg.contains("`key` (PEM) required") =>
            {
                return Ok(Value::Undefined);
            }
            Err(err) => return Err(err),
        };
        if is_https {
            config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        }
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Value::Number(n) = rt.object_get(this, "__tls_server_id") {
            TLS_SERVERS.with(|v| {
                if let Some(Some(rec)) = v.borrow_mut().get_mut(n as usize) {
                    if rec.agent_id == rt.agent_id() {
                        rec.sni_contexts
                            .retain(|(name, _)| name.as_str() != server_name.as_str());
                        rec.sni_contexts.push((server_name.clone(), config.clone()));
                    }
                }
            });
        } else {
            let mut contexts = pending_for_add_context.borrow_mut();
            contexts.retain(|(name, _)| name.as_str() != server_name.as_str());
            contexts.push((server_name, config));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, server, "listen", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        crate::net::require_node_net_permission(rt)?;
        let unix_path = match args.first() {
            Some(Value::String(path)) => Some(path.as_str().to_string()),
            Some(Value::Object(options)) => match rt.object_get(*options, "path") {
                Value::String(path) => Some(path.as_str().to_string()),
                _ => None,
            },
            _ => None,
        };
        let port = match args.first() {
            Some(Value::Number(n)) => *n as u16,
            Some(Value::Object(o)) => match rt.object_get(*o, "port") {
                Value::Number(n) => n as u16,
                _ => 0,
            },
            _ => 0,
        };

        let host = match (args.first(), args.get(1)) {
            (_, Some(Value::String(s))) => s.as_str().to_string(),
            (Some(Value::Object(o)), _) => match rt.object_get(*o, "host") {
                Value::String(s) => s.as_str().to_string(),
                _ => crate::net::NODE_DEFAULT_LISTEN_HOST.to_string(),
            },
            _ => crate::net::NODE_DEFAULT_LISTEN_HOST.to_string(),
        };
        let ipv6_only = matches!(
            args.first(),
            Some(Value::Object(o)) if matches!(rt.object_get(*o, "ipv6Only"), Value::Boolean(true))
        );
        rt.caps
            .require_net(
                &caps::Net::full(),
                caps::NetOp::Listen {
                    host: host.clone(),
                    port,
                },
                &ModuleId::builtin("node:tls"),
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))?;
        let config = match pending.borrow_mut().take() {
            Some(c) => c,
            None => {
                return Err(RuntimeError::TypeError(
                    "tls server already listening".into(),
                ))
            }
        };
        let sni_contexts = pending_sni_contexts.borrow().clone();
        let sni_callback = match rt.object_get(this, "__tls_sni_callback") {
            cb if rt.is_callable(&cb) => cb,
            _ => Value::Undefined,
        };

        match &unix_path {
            Some(path) => rt.set_engine_sentinel(this, "__tls_bound_unix_path", js_string(path)),
            None => rt.set_engine_sentinel(this, "__tls_bound_unix_path", Value::Undefined),
        }
        let (handle, bound_addr) = match unix_path {
            Some(path) => rusty_sockets::listener_bind_async_unix(&path)
                .map_err(|e| RuntimeError::TypeError(format!("tls.listen: {e:?}")))?,
            None => crate::net::listener_bind_tcp(&host, port, ipv6_only, false)
                .map_err(|e| RuntimeError::TypeError(format!("tls.listen: {e:?}")))?,
        };
        rt.set_engine_sentinel(
            this,
            "__tls_bound_addr",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(bound_addr))),
        );
        rt.object_set(this, "listening".into(), Value::Boolean(true));
        if matches!(rt.object_get(this, HTTPS_SERVER_SLOT), Value::Boolean(true)) {
            crate::http::install_server_connections_checking_interval(rt, this);
        }
        let realm = rt.current_realm;
        let session_timeout_secs = match rt.object_get(this, "__tls_session_timeout_secs") {
            Value::Number(seconds) => seconds as u32,
            _ => 300,
        };
        let hid = is_https.then(|| crate::http::https_server_slot(rt, this));
        let server_idx = TLS_SERVERS.with(|v| {
            let mut servers = v.borrow_mut();
            servers.push(Some(TlsServerRec {
                agent_id: rt.agent_id(),
                listener_handle: handle,
                config,
                sni_contexts,
                sni_callback,
                server_object: this,
                realm,
                http_server_id: hid,
                canonical: is_canon,
                tls13_tickets: Vec::new(),
                session_timeout_secs,
            }));
            servers.len() - 1
        });
        rt.set_engine_sentinel(this, "__tls_server_id", Value::Number(server_idx as f64));

        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "tls.server listening",
            vec![this],
            move |rt| {

                net_emit_result(rt, this, "listening", Vec::new())?;
                Ok(())
            },
        );
        if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
            let mut roots = vec![this];
            if let Value::Object(callback) = &cb {
                roots.push(*callback);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "tls.server listen callback",
                roots,
                move |rt| {

                    rt.call_function(cb, Value::Object(this), vec![])?;
                    Ok(())
                },
            );
        }
        Ok(Value::Object(this))
    });
    for (method, refed) in [("ref", true), ("unref", false)] {
        register_method(rt, server, method, move |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                rt.object_set(this, "__tls_server_refed".into(), Value::Boolean(refed));
            }
            Ok(rt.current_this())
        });
    }
    register_method(rt, server, "close", |rt, args| {
        let this = rt.current_this();
        if let Value::Object(id) = this {
            let mut running = false;
            if let Value::Number(n) = rt.object_get(id, "__tls_server_id") {
                let agent_id = rt.agent_id();
                let listener_handle = TLS_SERVERS.with(|v| {
                    if let Some(slot) = v.borrow_mut().get_mut(n as usize) {
                        if slot.as_ref().is_some_and(|rec| rec.agent_id == agent_id) {
                            return slot.take().map(|rec| rec.listener_handle);
                        }
                    }
                    None
                });
                if let Some(listener_handle) = listener_handle {
                    let _ = rusty_sockets::listener_stop_async(listener_handle);
                    running = true;
                }
            }

            if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
                let listener = if running {
                    cb
                } else {
                    let wrapper = crate::register::make_callable(rt, "close", move |rt, _args| {
                        let err = crate::net::net_error_object(
                            rt,
                            "ERR_SERVER_NOT_RUNNING",
                            "Server is not running.",
                        );
                        rt.call_function(cb.clone(), Value::Undefined, vec![err])
                    });
                    Value::Object(wrapper)
                };
                let once = rt.object_get(id, "once");
                if rt.is_callable(&once) {
                    rt.call_function(
                        once,
                        Value::Object(id),
                        vec![Value::String(Rc::new("close".into())), listener],
                    )?;
                }
            }
            rt.object_set(id, "__tls_close_emitted".into(), Value::Boolean(false));
            rt.object_set(
                id,
                "__tls_close_completion_scheduled".into(),
                Value::Boolean(false),
            );

            retire_tls_http_connections(rt, id, true);
            if matches!(rt.object_get(id, HTTPS_SERVER_SLOT), Value::Boolean(true)) {
                crate::http::destroy_server_connections_checking_interval(rt, id);
            }
            rt.object_set(id, "listening".into(), Value::Boolean(false));
            rt.object_set(id, "__tls_close_pending".into(), Value::Boolean(true));
            finish_tls_server_close_if_drained(rt, id);
        }
        Ok(this)
    });
    register_method(rt, server, "address", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        let bound = match rt.object_get(this, "__tls_bound_addr") {
            Value::String(s) => s.as_str().to_string(),
            _ => return Ok(Value::Null),
        };
        if let Value::String(path) = rt.object_get(this, "__tls_bound_unix_path") {
            return Ok(Value::String(path));
        }
        Ok(crate::net::server_address_value(rt, &bound))
    });
}

fn do_create_server(
    rt: &mut Runtime,
    args: &[Value],
    server_proto: Option<ObjectRef>,
) -> Result<Value, RuntimeError> {

    let (opts, listener) = match args.first() {
        Some(value) if rt.is_callable(value) => (None, value.clone()),
        Some(Value::Object(o)) => (Some(*o), args.get(1).cloned().unwrap_or(Value::Undefined)),
        None => (None, Value::Undefined),
        Some(Value::Undefined) => (None, args.get(1).cloned().unwrap_or(Value::Undefined)),
        _ => {
            return Err(RuntimeError::TypeError(
                "tls.createServer: options object required".into(),
            ))
        }
    };
    if let Some(opts) = opts {
        validate_tls_server_options(rt, opts, "tls.createServer")?;
        enforce_security_level(rt, opts)?;

        let _ = extra_ca_certificate_pems();
        if !matches!(rt.object_get(opts, "ALPNCallback"), Value::Undefined)
            && !matches!(rt.object_get(opts, "ALPNProtocols"), Value::Undefined)
        {
            return Err(node_type_code_error(
                rt,
                "ERR_TLS_ALPN_CALLBACK_WITH_PROTOCOLS",
                "The ALPNCallback and ALPNProtocols TLS options are mutually exclusive",
            ));
        }
    }
    let config = match opts {
        Some(opts) => match server_config_from_options(rt, opts) {
            Ok(config) => Some(config),
            Err(RuntimeError::TypeError(msg))
                if msg.contains("`cert` (PEM) required")
                    || msg.contains("`key` (PEM) required") =>
            {
                None
            }
            Err(err) => return Err(err),
        },
        None => None,
    };
    let server = new_object(rt);
    if let Some(proto) = server_proto {
        install_emitter(rt, server);
        rt.set_object_prototype_internal(server, Some(proto));
    } else {
        install_emitter(rt, server);
    }

    install_tls_server_prototype_methods(rt, server);
    if let Some(options) = opts {

        tls_pfx_credentials(rt, options)?;
        rt.set_engine_sentinel(server, "__tls_server_options", Value::Object(options));
        if let Value::Object(keys) = rt.object_get(options, "ticketKeys") {
            if let Some(bytes) = rt.typed_array_view_bytes(keys) {
                if bytes.len() == 48 {
                    set_server_ticket_keys(rt, server, &bytes);
                }
            }
        }
    }
    rt.obj_mut(server)
        .set_own_internal("__tls_server__".into(), Value::Boolean(true));
    if rt.is_callable(&listener) {
        let mut bag = Object::new_dictionary_with_property_capacity(1);
        bag.set_own("secureConnection".into(), listener);
        let bag = rt.alloc_object(bag);
        let obj = rt.obj_mut(server);
        obj.set_own_literal_key("_events", Value::Object(bag));
        obj.set_own_literal_key("_eventsCount", Value::Number(1.0));
        obj.set_own_internal("__listeners".into(), Value::Object(bag));
    }
    let sni_callback = sni_callback_from_options(rt, opts);
    rt.set_engine_sentinel(
        server,
        "__tls_session_timeout_secs",
        Value::Number(tls_session_timeout_secs(rt, opts) as f64),
    );
    rt.set_engine_sentinel(
        server,
        "__tls_handshake_timeout_ms",
        Value::Number(tls_handshake_timeout_ms(rt, opts)),
    );
    if rt.is_callable(&sni_callback) {
        rt.set_engine_sentinel(server, "__tls_sni_callback", sni_callback);
    }
    install_tls_listen(rt, server, config, false, false);
    let admission_server = server;
    let admission = make_callable(rt, "tls.Server.rawConnectionAdmission", move |rt, args| {
        if let Some(Value::Object(raw_socket)) = args.first() {

            let agent_id = rt.agent_id();
            let already_owned = tls_sconn_id_of(rt, *raw_socket).is_some_and(|id| {
                TLS_SERVER_CONNS.with(|conns| {
                    conns
                        .borrow()
                        .get(id)
                        .and_then(|slot| slot.as_ref())
                        .is_some_and(|conn| {
                            conn.agent_id == agent_id && conn.server_object == admission_server
                        })
                })
            });
            if !already_owned {
                attach_server_owned_raw_socket(rt, admission_server, *raw_socket)?;
            }
        }
        Ok(Value::Undefined)
    });
    net_emit_add_listener(rt, server, "connection", Value::Object(admission));

    if let Some(o) = opts {
        let alpn_callback = rt.object_get(o, "ALPNCallback");
        if rt.is_callable(&alpn_callback) {
            rt.object_set(server, "ALPNCallback".into(), alpn_callback);
        }
    }

    for key in ["allowHalfOpen", "pauseOnConnect"] {
        let enabled = opts
            .map(|o| matches!(rt.object_get(o, key), Value::Boolean(true)))
            .unwrap_or(false);
        rt.object_set(server, key.into(), Value::Boolean(enabled));
    }
    Ok(Value::Object(server))
}

pub fn do_create_tls_server_canonical(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let opts = match args.first() {
        Some(Value::Object(o)) => *o,
        _ => {
            return Err(RuntimeError::TypeError(
                "cruft:tls.createServer: options object with cert + key required".into(),
            ))
        }
    };
    validate_tls_server_options(rt, opts, "cruft:tls.createServer")?;
    let config = server_config_from_options(rt, opts)?;
    let server = new_object(rt);
    rt.obj_mut(server)
        .set_own_internal("__tls_server__".into(), Value::Boolean(true));
    if let Some(cb) = args.get(1) {
        if rt.is_callable(cb) {
            rt.set_engine_sentinel(server, "__cruft_oncon", cb.clone());
        }
    }
    let sni_callback = sni_callback_from_options(rt, Some(opts));
    if rt.is_callable(&sni_callback) {
        rt.set_engine_sentinel(server, "__tls_sni_callback", sni_callback);
    }
    register_method(rt, server, "onConnection", |rt, args| {
        if let (Value::Object(this), Some(cb)) = (rt.current_this(), args.first()) {
            rt.set_engine_sentinel(this, "__cruft_oncon", cb.clone());
        }
        Ok(rt.current_this())
    });
    install_tls_listen(rt, server, Some(config), false, true);
    Ok(Value::Object(server))
}

pub fn do_create_https_server(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    do_create_https_server_with_proto(rt, args, None)
}

fn install_https_server_connection_methods(rt: &mut Runtime, server: ObjectRef) {
    register_method(rt, server, "closeIdleConnections", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            retire_tls_http_connections(rt, this, true);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, server, "closeAllConnections", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            retire_tls_http_connections(rt, this, false);
        }
        Ok(Value::Undefined)
    });

    let async_dispose = crate::register::make_callable(rt, "[Symbol.asyncDispose]", |rt, _args| {
        let promise = rusty_js_runtime::promise::new_promise(rt);
        let Value::Object(this) = rt.current_this() else {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
            return Ok(Value::Object(promise));
        };
        let settle = crate::register::make_callable(rt, "", move |rt, args| {
            rt.release_host_roots(&format!("https.server.asyncDispose.{promise:?}"));
            match args.first() {
                Some(err @ Value::Object(_)) => {
                    rusty_js_runtime::promise::reject_promise(rt, promise, err.clone())
                }
                _ => rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined),
            }
            Ok(Value::Undefined)
        });
        rt.retain_host_roots(
            format!("https.server.asyncDispose.{promise:?}"),
            vec![Value::Object(promise), Value::Object(settle)],
        );
        let close = rt.object_get(this, "close");
        if rt.is_callable(&close) {
            rt.call_function(close, Value::Object(this), vec![Value::Object(settle)])?;
        } else {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        }
        Ok(Value::Object(promise))
    });
    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
            rt.obj_mut(server).dict_mut().insert(
                PropertyKey::Symbol(symbol),
                PropertyDescriptor {
                    value: Value::Object(async_dispose),
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
}

pub fn do_create_https_server_with_proto(
    rt: &mut Runtime,
    args: &[Value],
    https_server_proto: Option<ObjectRef>,
) -> Result<Value, RuntimeError> {
    ensure_tls_server_namespace(rt);

    let (opts, handler) = match args.first() {
        Some(Value::Object(o)) if !tls_is_js_array(rt, *o) => {
            (Some(*o), args.get(1).cloned().unwrap_or(Value::Undefined))
        }
        Some(v) if rt.is_callable(v) => (None, v.clone()),
        Some(Value::Undefined) | None => (None, Value::Undefined),
        Some(other) => {
            return Err(node_type_code_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options\" argument must be of type object. Received {}",
                    node_type_name(other)
                ),
            ));
        }
    };
    if let Some(o) = opts {
        validate_tls_server_options(rt, o, "https.createServer")?;
    }

    let config = match opts {

        Some(o)
            if (matches!(pem_option(rt, rt.object_get(o, "cert")), Some(_))
                && matches!(pem_option(rt, rt.object_get(o, "key")), Some(_)))
                || !matches!(rt.object_get(o, "pfx"), Value::Undefined | Value::Null) =>
        {
            let mut c = server_config_from_options(rt, o)?;

            c.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
            Some(c)
        }
        _ => None,
    };
    let server = new_object(rt);
    rt.obj_mut(server)
        .set_own_internal("__tls_server__".into(), Value::Boolean(true));
    install_emitter(rt, server);
    link_https_server_prototype(rt, server, https_server_proto);

    if let Some(options) = opts {
        crate::http::apply_server_options(rt, server, &[Value::Object(options)])?;
    }

    let alpn_callback = opts
        .map(|options| rt.object_get(options, "ALPNCallback"))
        .unwrap_or(Value::Undefined);
    if rt.is_callable(&alpn_callback) {
        rt.object_set(server, "ALPNCallback".into(), alpn_callback);
    } else {
        let protocols = opts
            .map(|options| parse_alpn_protocols(rt, rt.object_get(options, "ALPNProtocols")))
            .transpose()?
            .flatten()
            .unwrap_or_else(|| vec![b"http/1.1".to_vec()]);
        let mut wire = Vec::new();
        for protocol in protocols {
            wire.push(protocol.len() as u8);
            wire.extend_from_slice(&protocol);
        }
        let alpn_protocols = net_buffer_from_bytes(rt, &wire);
        rt.object_set(server, "ALPNProtocols".into(), alpn_protocols);
    }
    let sni_callback = sni_callback_from_options(rt, opts);
    rt.set_engine_sentinel(
        server,
        "__tls_session_timeout_secs",
        Value::Number(tls_session_timeout_secs(rt, opts) as f64),
    );
    rt.set_engine_sentinel(
        server,
        "__tls_handshake_timeout_ms",
        Value::Number(tls_handshake_timeout_ms(rt, opts)),
    );
    if rt.is_callable(&sni_callback) {
        rt.set_engine_sentinel(server, "__tls_sni_callback", sni_callback);
    }

    rt.object_set(server, "listening".into(), Value::Boolean(false));
    rt.object_set(server, "timeout".into(), Value::Number(0.0));
    rt.object_set(server, "keepAliveTimeout".into(), Value::Number(5000.0));
    rt.object_set(server, "requestTimeout".into(), Value::Number(300000.0));
    rt.object_set(server, "headersTimeout".into(), Value::Number(60000.0));
    rt.object_set(server, "maxHeadersCount".into(), Value::Null);
    register_method(rt, server, "setTimeout", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(Value::Number(ms)) = args.first() {
            rt.object_set(this_id, "timeout".into(), Value::Number(*ms));
        }

        if let Some(callback) = args.iter().find(|value| rt.is_callable(value)).cloned() {
            let on = rt.object_get(this_id, "on");
            if rt.is_callable(&on) {
                rt.call_function(
                    on,
                    Value::Object(this_id),
                    vec![js_string("timeout"), callback],
                )?;
            }
        }
        Ok(Value::Object(this_id))
    });
    crate::http::register_https_handler(rt, server, handler)?;
    install_tls_listen(rt, server, config, true, false);
    rt.set_engine_sentinel(server, HTTPS_SERVER_SLOT, Value::Boolean(true));
    install_https_server_connection_methods(rt, server);

    if !matches!(rt.object_get(server, "_events"), Value::Object(_)) {
        if let Some(listener) = args.iter().find(|value| rt.is_callable(value)).cloned() {
            let events = rt.alloc_object(Object::new_dictionary_with_property_capacity(1));
            rt.object_set(events, "request".into(), listener);
            rt.object_set(server, "_events".into(), Value::Object(events));
            rt.object_set(server, "_eventsCount".into(), Value::Number(1.0));
            rt.set_engine_sentinel(server, "__listeners", Value::Object(events));
        }
    }
    Ok(Value::Object(server))
}

fn tls_is_js_array(rt: &mut Runtime, id: ObjectRef) -> bool {
    let Value::Object(array) = rt.global_get("Array") else {
        return false;
    };
    let is_array = rt.object_get(array, "isArray");
    rt.is_callable(&is_array)
        && matches!(
            rt.call_function(is_array, Value::Undefined, vec![Value::Object(id)]),
            Ok(Value::Boolean(true))
        )
}

fn ensure_tls_server_namespace(rt: &mut Runtime) {
    let ready = match rt.global_get("tls") {
        Value::Object(tls) => matches!(rt.object_get(tls, "Server"), Value::Object(_)),
        _ => false,
    };
    if !ready {
        install(rt);
    }
}

fn namespace_ctor_proto(rt: &Runtime, namespace: &str, ctor_name: &str) -> Option<ObjectRef> {
    let ns = match rt.global_get(namespace) {
        Value::Object(id) => id,
        _ => return None,
    };
    let ctor = match rt.object_get(ns, ctor_name) {
        Value::Object(id) => id,
        _ => return None,
    };
    match rt.object_get(ctor, "prototype") {
        Value::Object(id) => Some(id),
        _ => None,
    }
}

fn link_https_server_prototype(
    rt: &mut Runtime,
    server: ObjectRef,
    https_server_proto: Option<ObjectRef>,
) {
    let https_proto = https_server_proto.or_else(|| namespace_ctor_proto(rt, "https", "Server"));
    let tls_proto = namespace_ctor_proto(rt, "tls", "Server");
    let net_proto = match rt.engine_helpers.get("__host_net_server_proto").cloned() {
        Some(Value::Object(id)) => Some(id),
        _ => None,
    }
    .or_else(|| namespace_ctor_proto(rt, "net", "Server"));
    let ee_proto = match crate::events::node_namespace(rt) {
        Value::Object(events) => match rt.object_get(events, "EventEmitter") {
            Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
                Value::Object(id) => Some(id),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    if let (Some(nsp), Some(eep)) = (net_proto, ee_proto) {
        rt.set_object_prototype_internal(nsp, Some(eep));
    }
    let net_proto =
        net_proto.or_else(
            || match rt.engine_helpers.get("__host_net_server_proto").cloned() {
                Some(Value::Object(id)) => Some(id),
                _ => None,
            },
        );
    if let (Some(tsp), Some(nsp)) = (tls_proto, net_proto) {
        rt.set_object_prototype_internal(tsp, Some(nsp));
    }
    if let (Some(hsp), Some(tsp)) = (https_proto, tls_proto) {
        rt.set_object_prototype_internal(hsp, Some(tsp));
    }
    if let Some(hsp) = https_proto {
        rt.set_object_prototype_internal(server, Some(hsp));
    }
}

pub fn do_create_cruft_http2_server(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let opts = match args.first() {
        Some(Value::Object(o)) => *o,
        _ => {
            return Err(RuntimeError::TypeError(
                "cruft:http2.createSecureServer: options object with cert + key required".into(),
            ))
        }
    };
    let mut config = server_config_from_options(rt, opts)?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    let handler = match args.get(1) {
        Some(h) if rt.is_callable(h) => h.clone(),
        _ => Value::Undefined,
    };
    let server = new_object(rt);
    install_emitter(rt, server);
    let sni_callback = sni_callback_from_options(rt, Some(opts));
    if rt.is_callable(&sni_callback) {
        rt.set_engine_sentinel(server, "__tls_sni_callback", sni_callback);
    }

    crate::http::register_https_handler(rt, server, Value::Undefined)?;
    crate::http::set_cruft_fetch_handler(rt, server, handler);
    install_tls_listen(rt, server, Some(config), true, false);
    Ok(Value::Object(server))
}

pub fn do_create_node_http2_secure_server(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let opts = match args.first() {
        Some(Value::Object(o)) => Some(*o),
        None | Some(Value::Undefined) => None,
        _ => {
            return Err(RuntimeError::TypeError(
                "http2.createSecureServer: options object required".into(),
            ))
        }
    };
    let config = match opts {
        Some(opts)
            if matches!(pem_option(rt, rt.object_get(opts, "cert")), Some(_))
                && matches!(pem_option(rt, rt.object_get(opts, "key")), Some(_)) =>
        {
            let mut config = server_config_from_options(rt, opts)?;

            config.alpn_protocols =
                if matches!(rt.object_get(opts, "allowHTTP1"), Value::Boolean(true)) {
                    vec![b"h2".to_vec(), b"http/1.1".to_vec()]
                } else {
                    vec![b"h2".to_vec()]
                };
            Some(config)
        }
        _ => None,
    };
    let server = new_object(rt);
    install_emitter(rt, server);
    let allow_half_open = opts.is_some_and(|options| {
        matches!(
            rt.object_get(options, "allowHalfOpen"),
            Value::Boolean(true)
        )
    });
    rt.obj_mut(server)
        .set_own("allowHalfOpen".into(), Value::Boolean(allow_half_open));
    rt.object_set(server, "timeout".into(), Value::Number(0.0));
    rt.set_engine_sentinel(server, "__h2_node_mode", Value::Boolean(true));
    let sni_callback = sni_callback_from_options(rt, opts);
    if rt.is_callable(&sni_callback) {
        rt.set_engine_sentinel(server, "__tls_sni_callback", sni_callback);
    }

    let handler = args
        .get(1)
        .filter(|handler| rt.is_callable(handler))
        .cloned()
        .unwrap_or(Value::Undefined);
    crate::http::register_https_handler(rt, server, handler)?;
    install_tls_listen(rt, server, config, true, false);
    register_method(rt, server, "setTimeout", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(server) => server,
            _ => return Ok(Value::Undefined),
        };
        if let Some(Value::Number(timeout)) = args.first() {
            rt.object_set(this, "timeout".into(), Value::Number(*timeout));
        }
        if let Some(callback) = args.get(1) {
            if !matches!(callback, Value::Undefined) && !rt.is_callable(callback) {
                return Err(node_type_code_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"callback\" argument must be of type function.",
                ));
            }
            if rt.is_callable(callback) {
                let on = rt.object_get(this, "on");
                if rt.is_callable(&on) {
                    let _ = rt.call_function(
                        on,
                        Value::Object(this),
                        vec![js_string("timeout"), callback.clone()],
                    );
                }
            }
        }
        Ok(Value::Object(this))
    });
    Ok(Value::Object(server))
}

pub fn install_http2_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);
    register_method(rt, ns, "createSecureServer", |rt, args| {
        do_create_cruft_http2_server(rt, args)
    });
    rt.define_global_property("__cruft_http2", Value::Object(ns));
}

fn net_emit_add_listener(rt: &mut Runtime, obj: ObjectRef, event: &str, cb: Value) {
    let on = rt.object_get(obj, "on");
    let _ = rt.call_function(
        on,
        Value::Object(obj),
        vec![
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event))),
            cb,
        ],
    );
}

pub fn server_poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {

    let agent_id = rt.agent_id();
    let accepted: Option<(
        u64,
        ObjectRef,
        usize,
        Option<ServerConfig>,
        Vec<(String, ServerConfig)>,
        Value,
        Option<usize>,
        bool,
        Vec<Tls13StoredTicket>,
        u32,
    )> = TLS_SERVERS.with(|v| {
        for rec in v.borrow().iter().flatten() {
            if rec.agent_id != agent_id {
                continue;
            }
            if let Ok(Some(rusty_sockets::AsyncEvent::Connection { stream_id, .. })) =
                rusty_sockets::listener_poll(rec.listener_handle, 0)
            {
                return Some((
                    stream_id,
                    rec.server_object,
                    rec.realm,
                    rec.config.clone(),
                    rec.sni_contexts.clone(),
                    rec.sni_callback.clone(),
                    rec.http_server_id,
                    rec.canonical,
                    server_tickets(rec.agent_id, rec.server_object)
                        .iter()
                        .filter(|ticket| ticket.is_live_at(current_unix_millis()))
                        .cloned()
                        .collect(),
                    rec.session_timeout_secs,
                ));
            }
        }
        None
    });
    if let Some((
        stream_id,
        server_object,
        realm,
        config,
        sni_contexts,
        sni_callback,
        http_server_id,
        canonical,
        tls13_tickets,
        session_timeout_secs,
    )) = accepted
    {

        let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
        let prior = rt.enter_realm(realm);
        let socket = make_server_tls_socket(rt, stream_id);
        let node_h2_mode = matches!(
            rt.object_get(server_object, "__h2_node_mode"),
            Value::Boolean(true)
        );

        let alpn_callback = rt.object_get(server_object, "ALPNCallback");
        let machine = if rt.is_callable(&sni_callback) || rt.is_callable(&alpn_callback) {
            None
        } else if let Some(config) = config.clone() {
            let machine =
                ServerHandshakeMachine::new_with_sni_contexts(config, sni_contexts.clone())
                    .map_err(|e| RuntimeError::TypeError(format!("tls server: {e}")))?;
            Some(if tls13_tickets.is_empty() {
                machine
            } else {
                machine
                    .with_tls13_psks(
                        tls13_tickets
                            .iter()
                            .map(|ticket| (ticket.ticket.ticket.clone(), ticket.psk.clone()))
                            .collect(),
                    )
                    .map_err(|e| RuntimeError::TypeError(format!("tls server ticket: {e}")))?
            })
        } else {
            None
        };
        let id = TLS_SERVER_CONNS.with(|c| {
            let mut c = c.borrow_mut();
            c.push(Some(TlsServerConn {
                agent_id,
                stream_id,
                machine,
                config,
                sni_contexts,
                sni_callback,
                server_app: None,
                client_app: None,
                server_seq: 0,
                client_seq: 0,
                rbuf: Vec::new(),
                socket,
                server_object,
                realm,
                http_server_id,
                http_rbuf: Vec::new(),
                http_idle: false,
                http_idle_since: None,
                canonical,
                h2: None,
                node_h2_mode,
                h2_session: None,
                selected_alpn: None,
                exporter_master_secret: None,
                local_finished: None,
                peer_finished: None,
                local_certificate_der: None,
                max_send_fragment: None,
                tls13_tickets,
                pending_tls13_tickets: Vec::new(),
                tls12: false,
                tls12_pending: None,
                write_shutdown: false,
                session_timeout_secs,
                wbuf: Vec::new(),
                fin_sent: false,
                release_after_drain: false,
                accepted_at: std::time::Instant::now(),
            }));
            c.len() - 1
        });
        rt.set_engine_sentinel(socket, "__tls_sconn_id", Value::Number(id as f64));

        if !canonical {
            rt.object_set(socket, "server".into(), Value::Object(server_object));
            let half_open = matches!(
                rt.object_get(server_object, "allowHalfOpen"),
                Value::Boolean(true)
            );
            rt.object_set(socket, "allowHalfOpen".into(), Value::Boolean(half_open));
            if matches!(
                rt.object_get(server_object, "pauseOnConnect"),
                Value::Boolean(true)
            ) {
                rt.set_engine_sentinel(socket, "__tls_paused", Value::Boolean(true));
            }
            net_emit(rt, server_object, "connection", vec![Value::Object(socket)]);
            if matches!(
                rt.object_get(server_object, HTTPS_SERVER_SLOT),
                Value::Boolean(true)
            ) {
                arm_https_connection_timeout(rt, server_object, socket)?;
            }
        }
        rt.exit_realm(prior);
        return Ok(true);
    }

    enum Out {
        Secure(
            ObjectRef,
            ObjectRef,
            usize,
            bool,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
        ),
        Data(ObjectRef, usize, Vec<u8>, bool),
        Close(usize, ObjectRef, usize),
        ProtocolError(usize, ObjectRef, usize),
        Https(usize, usize, Vec<u8>),
        Http2(usize, Vec<u8>),

        Released(ObjectRef, ObjectRef, usize),

        HandshakeTimeout(ObjectRef, ObjectRef, usize),

        CertlessRefused(ObjectRef, ObjectRef, usize, &'static str),

        CallbackThrew(ObjectRef, ObjectRef, usize, Value),
    }
    let out = TLS_SERVER_CONNS.with(|conns| -> Result<Option<Out>, RuntimeError> {
        let mut conns = conns.borrow_mut();
        for i in 0..conns.len() {
            let conn = match conns[i].as_mut() {
                Some(c) => c,
                None => continue,
            };
            if conn.agent_id != agent_id {
                continue;
            }

            if let Some(rx) = conn.tls12_pending.as_ref() {
                match rx.try_recv() {
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Ok(Ok(mut done)) => {
                        conn.tls12_pending = None;
                        conn.tls12 = true;
                        rt.set_engine_sentinel(
                            conn.socket,
                            "__tls_session_reused",
                            Value::Boolean(done.resumed),
                        );
                        if !done.keylog.is_empty() {
                            let lines = std::mem::take(&mut done.keylog);
                            PENDING_SERVER_KEYLOG.with(|pending| {
                                pending.borrow_mut().push((conn.socket, lines))
                            });
                        }

                        if !done.resumed
                            && !done.session_id.is_empty()
                            && tls_listener_count(rt, conn.server_object, "newSession") > 0
                        {
                            let id_buf = net_buffer_from_bytes(rt, &done.session_id);
                            let data_buf = net_buffer_from_bytes(rt, &done.session_data);
                            let done_cb = make_callable(rt, "tls.Server.newSession.done", |_rt, _a| {
                                Ok(Value::Undefined)
                            });
                            net_emit(
                                rt,
                                conn.server_object,
                                "newSession",
                                vec![id_buf, data_buf, Value::Object(done_cb)],
                            );
                        }

                        for byte in done.session_data.iter_mut() {

                            unsafe { std::ptr::write_volatile(byte, 0) };
                        }
                        let _ = rusty_sockets::stream_set_nonblocking(conn.stream_id, true);
                        conn.server_app = Some(done.write);
                        conn.client_app = Some(done.read);
                        conn.server_seq = 1;
                        conn.client_seq = 1;
                        conn.local_finished = Some(done.local_finished);
                        conn.peer_finished = Some(done.peer_finished);
                        conn.local_certificate_der =
                            conn.config.as_ref().and_then(|c| c.cert_chain.first().cloned());
                        conn.machine = None;
                        rt.set_engine_sentinel(
                            conn.socket,
                            "__tls_server_suite",
                            Value::Number(done.cipher_suite as f64),
                        );
                        return Ok(Some(Out::Secure(
                            conn.socket,
                            conn.server_object,
                            conn.realm,
                            conn.canonical,
                            None,
                            conn.local_finished.clone(),
                            conn.peer_finished.clone(),
                            conn.local_certificate_der.clone(),
                        )));
                    }
                    Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        conn.tls12_pending = None;
                        let _ = rusty_sockets::stream_write_all(
                            conn.stream_id,
                            &frame_record(21, &[2, 40]),
                        );
                        return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                    }
                }
            }

            if !conn.wbuf.is_empty() || (conn.write_shutdown && !conn.fin_sent) {
                let _ = server_conn_flush(conn);
            }
            if conn.server_app.is_none() && !conn.release_after_drain {
                let limit_ms = match rt.object_get(conn.server_object, "__tls_handshake_timeout_ms") {
                    Value::Number(ms) => ms,
                    _ => 120_000.0,
                };
                if limit_ms > 0.0 && conn.accepted_at.elapsed().as_secs_f64() * 1000.0 >= limit_ms {
                    let (socket, server_object, realm) =
                        (conn.socket, conn.server_object, conn.realm);
                    let _ = rusty_sockets::handle_close(conn.stream_id);
                    conns[i] = None;
                    return Ok(Some(Out::HandshakeTimeout(socket, server_object, realm)));
                }
            }
            if conn.release_after_drain {

                if conn.wbuf.is_empty() {
                    let (socket, server_object, realm) =
                        (conn.socket, conn.server_object, conn.realm);
                    let _ = rusty_sockets::handle_close(conn.stream_id);
                    conns[i] = None;
                    return Ok(Some(Out::Released(socket, server_object, realm)));
                }
                continue;
            }
            if conn.write_shutdown {
                conn.pending_tls13_tickets.clear();
            } else if !conn.pending_tls13_tickets.is_empty() {
                let ticket = conn.pending_tls13_tickets.remove(0);
                let body = rusty_tls::handshake::encode_tls13_new_session_ticket(&ticket.ticket)
                    .map_err(|e| RuntimeError::TypeError(format!("tls ticket: {e}")))?;
                let message = rusty_tls::handshake::encode_handshake(
                    &rusty_tls::handshake::HandshakeMessage {
                        msg_type: rusty_tls::handshake::HandshakeType::NewSessionTicket,
                        body,
                    },
                );
                let Some(keys) = conn.server_app.as_ref() else {
                    return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                };
                let framed = server_seal_record(conn.tls12, keys, conn.server_seq, 22, &message)
                    .map_err(|e| RuntimeError::TypeError(format!("tls ticket: {e}")))?;
                if rusty_sockets::stream_write_all(conn.stream_id, &framed)
                    .is_err()
                {
                    return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                }
                conn.server_seq += 1;

                continue;
            }

            let read = match rusty_sockets::stream_try_read(conn.stream_id, 65536) {
                Ok(read) => read,
                Err(_) => Some(Vec::new()),
            };
            let closed = matches!(&read, Some(b) if b.is_empty());

            if closed
                && !(conn.machine.is_none() && conn.server_app.is_some() && !conn.rbuf.is_empty())
            {
                return Ok(Some(
                    if conn.machine.is_none() && conn.server_app.is_some() && !conn.rbuf.is_empty()
                    {
                        Out::ProtocolError(i, conn.socket, conn.realm)
                    } else {
                        Out::Close(i, conn.socket, conn.realm)
                    },
                ));
            }
            if conn.machine.is_none()
                && conn.config.is_none()
                && conn.server_app.is_none()
                && conn.client_app.is_none()
                && !rt.is_callable(&conn.sni_callback)
            {

                if let Some(bytes) = &read {
                    conn.rbuf.extend_from_slice(bytes);
                }
                if conn.rbuf.len() < 5 {
                    continue;
                }
                let header_ok = (20..=23).contains(&conn.rbuf[0]) && conn.rbuf[1] == 3;
                let (alert, code) = if header_ok {
                    ([2u8, 40u8], "ERR_SSL_NO_SUITABLE_SIGNATURE_ALGORITHM")
                } else {
                    ([2u8, 70u8], "ERR_SSL_WRONG_VERSION_NUMBER")
                };
                let _ = rusty_sockets::stream_write_all(conn.stream_id, &frame_record(21, &alert));
                let (socket, server_object, realm) = (conn.socket, conn.server_object, conn.realm);
                let _ = rusty_sockets::handle_close(conn.stream_id);
                conns[i] = None;
                return Ok(Some(Out::CertlessRefused(socket, server_object, realm, code)));
            }
            let alpn_callback = rt.object_get(conn.server_object, "ALPNCallback");
            if conn.machine.is_none()
                && conn.server_app.is_none()
                && conn.client_app.is_none()
                && (rt.is_callable(&conn.sni_callback) || rt.is_callable(&alpn_callback))
            {
                if let Some(bytes) = &read {
                    conn.rbuf.extend_from_slice(bytes);
                }
                if let Some((ct, frag, _used)) = take_record(&conn.rbuf) {
                    if ct == 22 {
                        let server_name = rusty_tls::server::client_hello_server_name(&frag)
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                        let selected = if rt.is_callable(&conn.sni_callback) {
                            match invoke_sni_callback(
                                rt,
                                conn.sni_callback.clone(),
                                &server_name,
                                conn.http_server_id,
                                conn.node_h2_mode,
                            ) {
                                Ok(selected) => selected,
                                Err(RuntimeError::Thrown(thrown)) => {
                                    let (socket, server_object, realm) =
                                        (conn.socket, conn.server_object, conn.realm);
                                    let _ = rusty_sockets::handle_close(conn.stream_id);
                                    conns[i] = None;
                                    return Ok(Some(Out::CallbackThrew(
                                        socket,
                                        server_object,
                                        realm,
                                        thrown,
                                    )));
                                }
                                Err(other) => return Err(other),
                            }
                        } else {
                            None
                        };
                        let selected_by_callback = selected.is_some();
                        let config = selected.or_else(|| conn.config.clone());
                        let Some(mut config) = config else {
                            return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                        };

                        if rt.is_callable(&alpn_callback) {
                            let offered = rusty_tls::server::client_hello_alpn_protocols(&frag)
                                .unwrap_or_default();
                            if !offered.is_empty() {
                                let arg = new_object(rt);
                                let servername = if server_name.is_empty() {
                                    Value::Boolean(false)
                                } else {
                                    js_string(&server_name)
                                };
                                rt.object_set(arg, "servername".into(), servername);
                                let list = rt.alloc_object(Object::new_array());
                                for (index, protocol) in offered.iter().enumerate() {
                                    rt.object_set(
                                        list,
                                        index.to_string(),
                                        js_string(String::from_utf8_lossy(protocol).into_owned()),
                                    );
                                }
                                rt.object_set(list, "length".into(), Value::Number(offered.len() as f64));
                                rt.object_set(arg, "protocols".into(), Value::Object(list));

                                let chosen = match rt.call_function(
                                    alpn_callback.clone(),
                                    Value::Object(conn.socket),
                                    vec![Value::Object(arg)],
                                ) {
                                    Ok(chosen) => chosen,
                                    Err(RuntimeError::Thrown(thrown)) => {
                                        let (socket, server_object, realm) =
                                            (conn.socket, conn.server_object, conn.realm);
                                        let _ = rusty_sockets::handle_close(conn.stream_id);
                                        conns[i] = None;
                                        return Ok(Some(Out::CallbackThrew(
                                            socket,
                                            server_object,
                                            realm,
                                            thrown,
                                        )));
                                    }
                                    Err(other) => return Err(other),
                                };
                                if let Value::Object(context) =
                                    rt.object_get(conn.socket, "__tls_set_key_cert")
                                {
                                    rt.set_engine_sentinel(
                                        conn.socket,
                                        "__tls_set_key_cert",
                                        Value::Undefined,
                                    );
                                    let alpn = std::mem::take(&mut config.alpn_protocols);
                                    config = server_config_from_context_or_options(rt, context)?;
                                    config.alpn_protocols = alpn;
                                }
                                let chosen = match chosen {
                                    Value::String(s) => Some(s.as_str().as_bytes().to_vec()),
                                    _ => None,
                                };

                                if let Some(bad) = chosen.as_ref().filter(|c| !offered.contains(c)) {
                                    let offered_text = offered
                                        .iter()
                                        .map(|p| String::from_utf8_lossy(p).into_owned())
                                        .collect::<Vec<_>>()
                                        .join(", ");
                                    rt.set_engine_sentinel(
                                        conn.socket,
                                        "__tls_alpn_invalid_message",
                                        js_string(format!(
                                            "ALPN callback returned a value ({}) that did not match any of the client's offered protocols ({})",
                                            String::from_utf8_lossy(bad),
                                            offered_text
                                        )),
                                    );
                                    let (socket, server_object, realm) =
                                        (conn.socket, conn.server_object, conn.realm);
                                    let _ = rusty_sockets::handle_close(conn.stream_id);
                                    conns[i] = None;
                                    return Ok(Some(Out::CertlessRefused(
                                        socket,
                                        server_object,
                                        realm,
                                        "ERR_TLS_ALPN_CALLBACK_INVALID_RESULT",
                                    )));
                                }
                                match chosen {
                                    Some(protocol) => config.alpn_protocols = vec![protocol],
                                    None => {
                                        let _ = rusty_sockets::stream_write_all(
                                            conn.stream_id,
                                            &frame_record(21, &[2, 120]),
                                        );
                                        let (socket, server_object, realm) =
                                            (conn.socket, conn.server_object, conn.realm);
                                        let _ = rusty_sockets::handle_close(conn.stream_id);
                                        conns[i] = None;
                                        return Ok(Some(Out::CertlessRefused(
                                            socket,
                                            server_object,
                                            realm,
                                            "ERR_SSL_NO_APPLICATION_PROTOCOL",
                                        )));
                                    }
                                }
                            }
                        }
                        let sni_contexts = if selected_by_callback {
                            Vec::new()
                        } else {
                            conn.sni_contexts.clone()
                        };
                        let mut machine =
                            ServerHandshakeMachine::new_with_sni_contexts(config, sni_contexts)
                                .map_err(|e| RuntimeError::TypeError(format!("tls server: {e}")))?;
                        if !conn.tls13_tickets.is_empty() {
                            machine = machine
                                .with_tls13_psks(
                                    conn.tls13_tickets
                                        .iter()
                                        .map(|ticket| {
                                            (ticket.ticket.ticket.clone(), ticket.psk.clone())
                                        })
                                        .collect(),
                                )
                                .map_err(|e| {
                                    RuntimeError::TypeError(format!("tls server ticket: {e}"))
                                })?;
                        }
                        let buffered = std::mem::take(&mut conn.rbuf);
                        if tls_server_capped_at_tls12(rt, conn.server_object)
                            && try_start_tls12_server_handshake(rt, conn, None, &buffered)
                        {
                            conn.machine = None;
                            continue;
                        }
                        match machine.feed(&buffered) {
                            Ok(outb) => {
                                if !outb.is_empty() {
                                    let _ = rusty_sockets::stream_write_all(conn.stream_id, &outb);
                                }
                                if machine.is_complete() {
                                    rt.set_engine_sentinel(
                                        conn.socket,
                                        "__tls_server_suite",
                                        Value::Number(machine.selected_suite.unwrap_or(rusty_tls::CIPHER_AES_128_GCM_SHA256) as f64),
                                    );
                                    if conn.tls13_tickets.is_empty() && machine.issues_tls13_tickets() {
                                        let issued_at = current_unix_millis();
                                        let tickets = vec![
                                            machine
                                                .issue_tls13_ticket(
                                                    new_server_tls13_ticket(
                                                        conn.session_timeout_secs,
                                                    )?,
                                                    issued_at,
                                                )
                                                .map_err(|e| {
                                                    RuntimeError::TypeError(format!(
                                                        "tls ticket: {e}"
                                                    ))
                                                })?,
                                            machine
                                                .issue_tls13_ticket(
                                                    new_server_tls13_ticket(
                                                        conn.session_timeout_secs,
                                                    )?,
                                                    issued_at,
                                                )
                                                .map_err(|e| {
                                                    RuntimeError::TypeError(format!(
                                                        "tls ticket: {e}"
                                                    ))
                                                })?,
                                        ];
                                        conn.tls13_tickets = tickets.clone();
                                        conn.pending_tls13_tickets = tickets.clone();
                                        store_server_tickets(conn.agent_id, conn.server_object, tickets.clone());
                                        TLS_SERVERS.with(|servers| {
                                            if let Some(server) =
                                                servers.borrow_mut().iter_mut().flatten().find(
                                                    |server| {
                                                        server.agent_id == conn.agent_id
                                                            && server.server_object
                                                                == conn.server_object
                                                    },
                                                )
                                            {
                                                server.tls13_tickets = tickets;
                                            }
                                        });
                                    }
                                    conn.server_app = machine.server_app.take();
                                    conn.client_app = machine.client_app.take();
                                    conn.selected_alpn = machine.negotiated_alpn.clone();
                                    conn.exporter_master_secret =
                                        machine.exporter_master_secret.clone();
                                    conn.local_finished = machine.local_finished.clone();
                                    conn.peer_finished = machine.peer_finished.clone();
                                    conn.local_certificate_der =
                                        machine.local_certificate_der.clone();
                                    if (conn.http_server_id.is_some() || conn.node_h2_mode)
                                        && machine.negotiated_alpn.as_deref() == Some(b"h2")
                                    {
                                        conn.h2 = Some(if conn.node_h2_mode { crate::http2_client::new_server_h2_connection(rt, conn.server_object) } else { rusty_http2_conn::Http2Connection::new() });
                                        if conn.node_h2_mode {
                                            conn.h2_session =
                                                Some(crate::http2_client::make_server_session(
                                                    rt,
                                                    conn.stream_id,
                                                ));
                                            if let Some(session) = conn.h2_session { crate::http2_client::mark_secure_server_session(rt, session, conn.socket); }
                                        }
                                    }
                                    conn.rbuf = machine.drain_buffered();
                                    return Ok(Some(Out::Secure(
                                        conn.socket,
                                        conn.server_object,
                                        conn.realm,
                                        conn.canonical,
                                        conn.selected_alpn.clone(),
                                        conn.local_finished.clone(),
                                        conn.peer_finished.clone(),
                                        conn.local_certificate_der.clone(),
                                    )));
                                }
                                conn.machine = Some(machine);
                            }
                            Err(error) => {
                                if try_start_tls12_server_handshake(rt, conn, Some(&error), &buffered) {
                                    conn.machine = None;
                                    continue;
                                }
                                server_handshake_refuse(rt, conn.socket, conn.stream_id, &error);
                                return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                            }
                        }
                    }
                } else if closed {
                    return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                }
                continue;
            }
            if conn.machine.is_some() {
                if let Some(bytes) = &read {
                    conn.rbuf.extend_from_slice(bytes);
                }
                if !conn.rbuf.is_empty() {
                    let buffered = std::mem::take(&mut conn.rbuf);

                    if let Some((22, client_hello, _)) = take_record(&buffered) {
                        if let Ok(Some(server_name)) =
                            rusty_tls::server::client_hello_server_name(&client_hello)
                        {
                            rt.object_set(conn.socket, "servername".into(), js_string(server_name));
                        }
                    }
                    if tls_server_capped_at_tls12(rt, conn.server_object)
                        && try_start_tls12_server_handshake(rt, conn, None, &buffered)
                    {
                        conn.machine = None;
                        continue;
                    }
                    let m = conn.machine.as_mut().unwrap();
                    match m.feed(&buffered) {
                        Ok(outb) => {
                            if !outb.is_empty() {
                                let _ = rusty_sockets::stream_write_all(conn.stream_id, &outb);
                            }
                            if m.is_complete() {
                                rt.set_engine_sentinel(
                                    conn.socket,
                                    "__tls_server_suite",
                                    Value::Number(m.selected_suite.unwrap_or(rusty_tls::CIPHER_AES_128_GCM_SHA256) as f64),
                                );
                                if conn.tls13_tickets.is_empty() && m.issues_tls13_tickets() {
                                    let issued_at = current_unix_millis();
                                    let tickets = vec![
                                        m.issue_tls13_ticket(
                                            new_server_tls13_ticket(conn.session_timeout_secs)?,
                                            issued_at,
                                        )
                                        .map_err(|e| {
                                            RuntimeError::TypeError(format!("tls ticket: {e}"))
                                        })?,
                                        m.issue_tls13_ticket(
                                            new_server_tls13_ticket(conn.session_timeout_secs)?,
                                            issued_at,
                                        )
                                        .map_err(|e| {
                                            RuntimeError::TypeError(format!("tls ticket: {e}"))
                                        })?,
                                    ];
                                    conn.tls13_tickets = tickets.clone();
                                    conn.pending_tls13_tickets = tickets.clone();
                                    store_server_tickets(conn.agent_id, conn.server_object, tickets.clone());
                                    TLS_SERVERS.with(|servers| {
                                        if let Some(server) = servers
                                            .borrow_mut()
                                            .iter_mut()
                                            .flatten()
                                            .find(|server| {
                                                server.agent_id == conn.agent_id
                                                    && server.server_object == conn.server_object
                                            })
                                        {
                                            server.tls13_tickets = tickets;
                                        }
                                    });
                                }
                                conn.server_app = m.server_app.take();
                                conn.client_app = m.client_app.take();
                                conn.selected_alpn = m.negotiated_alpn.clone();
                                conn.exporter_master_secret = m.exporter_master_secret.clone();

                                if !m.keylog.is_empty() {
                                    let lines = std::mem::take(&mut m.keylog);
                                    PENDING_SERVER_KEYLOG.with(|pending| {
                                        pending.borrow_mut().push((conn.socket, lines))
                                    });
                                }
                                conn.local_finished = m.local_finished.clone();
                                conn.peer_finished = m.peer_finished.clone();
                                conn.local_certificate_der = m.local_certificate_der.clone();

                                if (conn.http_server_id.is_some() || conn.node_h2_mode)
                                    && m.negotiated_alpn.as_deref() == Some(b"h2")
                                {
                                    conn.h2 = Some(if conn.node_h2_mode { crate::http2_client::new_server_h2_connection(rt, conn.server_object) } else { rusty_http2_conn::Http2Connection::new() });
                                    if conn.node_h2_mode {
                                        conn.h2_session =
                                            Some(crate::http2_client::make_server_session(
                                                rt,
                                                conn.stream_id,
                                            ));
                                        if let Some(session) = conn.h2_session { crate::http2_client::mark_secure_server_session(rt, session, conn.socket); }
                                    }
                                }
                                let leftover = m.drain_buffered();
                                conn.machine = None;
                                conn.rbuf = leftover;
                                return Ok(Some(Out::Secure(
                                    conn.socket,
                                    conn.server_object,
                                    conn.realm,
                                    conn.canonical,
                                    conn.selected_alpn.clone(),
                                    conn.local_finished.clone(),
                                    conn.peer_finished.clone(),
                                    conn.local_certificate_der.clone(),
                                )));
                            }
                        }
                        Err(error) => {
                            if try_start_tls12_server_handshake(rt, conn, Some(&error), &buffered) {
                                conn.machine = None;
                                continue;
                            }
                            server_handshake_refuse(rt, conn.socket, conn.stream_id, &error);
                            return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                        }
                    }
                } else if closed {
                    return Ok(Some(Out::Close(i, conn.socket, conn.realm)));
                }
                continue;
            }

            if let Some(bytes) = &read {
                conn.rbuf.extend_from_slice(bytes);
            }
            if let Some((ct, frag, used)) = take_record(&conn.rbuf) {
                conn.rbuf.drain(0..used);

                if ct == 23 || (conn.tls12 && ct == 21) {
                    let keys = conn.client_app.clone();
                    if let Some(keys) = keys {
                        match server_open_record(conn.tls12, &keys, conn.client_seq, ct, &frag) {
                            Ok((inner_ct, pt)) => {
                                conn.client_seq += 1;
                                match inner_ct {
                                    23 => {
                                        if conn.h2.is_some() {

                                            return Ok(Some(Out::Http2(i, pt)));
                                        } else if let Some(http_id) = conn.http_server_id {

                                            conn.http_idle = false;
                                            conn.http_idle_since = None;

                                            if crate::http::feed_tls_request_body(agent_id, i, &pt) {
                                                continue;
                                            }
                                            conn.http_rbuf.extend_from_slice(&pt);

                                            let max_header_bytes =
                                                crate::http::server_object_max_header_bytes(rt, conn.server_object);
                                            if crate::http::request_complete_with_limit(&conn.http_rbuf, max_header_bytes)
                                                || crate::http::incomplete_body_decoder_with_limit(&conn.http_rbuf, max_header_bytes).is_some()
                                            {
                                                let req = std::mem::take(&mut conn.http_rbuf);
                                                return Ok(Some(Out::Https(i, http_id, req)));
                                            }

                                        } else {
                                            return Ok(Some(Out::Data(
                                                conn.socket,
                                                conn.realm,
                                                pt,
                                                conn.canonical,
                                            )));
                                        }
                                    }
                                    21 => return Ok(Some(Out::Close(i, conn.socket, conn.realm))),
                                    _ => {}
                                }
                            }
                            Err(_) => return Ok(Some(Out::Close(i, conn.socket, conn.realm))),
                        }
                    }
                }

            } else if closed {
                return Ok(Some(if conn.rbuf.is_empty() {
                    Out::Close(i, conn.socket, conn.realm)
                } else {
                    Out::ProtocolError(i, conn.socket, conn.realm)
                }));
            }
        }
        Ok(None)
    })?;
    match out {
        Some(Out::Secure(
            socket,
            server_object,
            realm,
            canonical,
            selected_alpn,
            local_finished,
            peer_finished,
            local_certificate_der,
        )) => {
            let prior = rt.enter_realm(realm);
            apply_server_tls_session_metadata(
                rt,
                socket,
                selected_alpn,
                local_finished,
                peer_finished,
                local_certificate_der,
            );

            let keylog_lines = PENDING_SERVER_KEYLOG.with(|pending| {
                let mut pending = pending.borrow_mut();
                let index = pending.iter().position(|(s, _)| *s == socket)?;
                Some(pending.swap_remove(index).1)
            });
            if let Some(lines) = keylog_lines {
                tls_emit_keylog(rt, server_object, Some(socket), &lines);
            }
            let h2_session = TLS_SERVER_CONNS.with(|connections| {
                connections
                    .borrow()
                    .iter()
                    .flatten()
                    .find(|connection| {
                        connection.agent_id == agent_id && connection.socket == socket
                    })
                    .and_then(|connection| connection.h2_session)
            });
            if let Some(session) = h2_session {
                net_emit(rt, server_object, "session", vec![Value::Object(session)]);
            }
            if canonical {

                let h = rt.object_get(server_object, "__cruft_oncon");
                if rt.is_callable(&h) {
                    let _ = rt.call_function(
                        h,
                        Value::Object(server_object),
                        vec![Value::Object(socket)],
                    );
                }
            } else if matches!(
                rt.object_get(socket, "__tls_constructed_server"),
                Value::Boolean(true)
            ) {

                net_emit(rt, socket, "secure", vec![]);
            } else {
                net_emit(rt, socket, "secureConnect", vec![]);
                net_emit(
                    rt,
                    server_object,
                    "secureConnection",
                    vec![Value::Object(socket)],
                );
            }
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::Data(socket, realm, chunk, canonical)) => {
            tls_touch_activity(rt, socket);

            if socketpair_bridge_take_data(rt, socket, &chunk) {
                return Ok(true);
            }
            let prior = rt.enter_realm(realm);
            let buf = if canonical {
                net_buffer_from_bytes(rt, &chunk)
            } else {
                tls_data_value(rt, socket, &chunk)
            };
            if canonical {

                let h = rt.object_get(socket, "__cruft_ondata");
                if rt.is_callable(&h) {
                    let _ = rt.call_function(h, Value::Object(socket), vec![buf]);
                }
            } else if matches!(rt.object_get(socket, "__tls_paused"), Value::Boolean(true)) {

                tls_paused_queue_push(rt, socket, buf);
            } else {
                net_emit(rt, socket, "data", vec![buf]);
            }
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::Close(idx, socket, realm)) => {
            let prior = rt.enter_realm(realm);
            net_emit(rt, socket, "end", vec![]);

            let pre_handshake_close = TLS_SERVER_CONNS.with(|c| {
                if let Some(s) = c.borrow_mut().get_mut(idx) {
                    if let Some(conn) = s.as_mut().filter(|conn| conn.agent_id == agent_id) {
                        let pre_handshake_close = conn.machine.is_some()
                            || (conn.server_app.is_none() && conn.client_app.is_none());
                        let server_object = conn.server_object;
                        let canonical = conn.canonical;
                        server_conn_shutdown_write(conn);
                        if !conn.wbuf.is_empty() {

                            conn.release_after_drain = true;
                            return Some((false, server_object, canonical, true));
                        }
                        let _ = rusty_sockets::handle_close(conn.stream_id);
                        *s = None;
                        return Some((pre_handshake_close, server_object, canonical, false));
                    }
                }
                None
            });

            if let Some((_, _, _, true)) = pre_handshake_close {

                rt.exit_realm(prior);
                return Ok(true);
            }
            if let Some((true, server_object, false, _)) = pre_handshake_close {
                let err = match rt.object_get(socket, "__tls_client_error") {
                    Value::String(code) if code.as_str() == "ERR_SSL_UNSUPPORTED_PROTOCOL" => {
                        make_tls_record_error(
                            rt,
                            "ERR_SSL_UNSUPPORTED_PROTOCOL",
                            "tls_early_post_process_client_hello",
                            "unsupported protocol",
                        )
                    }
                    _ => make_err(rt, "TLS client closed before handshake completion".into()),
                };
                if matches!(
                    rt.object_get(server_object, "__tls_constructed_server"),
                    Value::Boolean(true)
                ) {
                    net_emit(rt, socket, "_tlsError", vec![err]);
                } else {
                    tls_emit_client_error(rt, server_object, err, socket);
                }
            }
            if let Some((_, server_object, _, _)) = pre_handshake_close {
                finish_tls_server_close_if_drained(rt, server_object);
            }
            net_emit(rt, socket, "close", vec![]);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::CallbackThrew(socket, server_object, realm, thrown)) => {
            let prior = rt.enter_realm(realm);
            tls_emit_client_error(rt, server_object, thrown, socket);
            finish_tls_server_close_if_drained(rt, server_object);
            net_emit(rt, socket, "close", vec![]);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::CertlessRefused(socket, server_object, realm, code)) => {
            let prior = rt.enter_realm(realm);
            let (function, reason) = if code == "ERR_SSL_WRONG_VERSION_NUMBER" {
                ("tls_validate_record_header", "wrong version number")
            } else if code == "ERR_SSL_NO_APPLICATION_PROTOCOL" {
                ("tls_handle_alpn", "no application protocol")
            } else {
                ("tls_choose_sigalg", "no suitable signature algorithm")
            };
            let err = if code == "ERR_TLS_ALPN_CALLBACK_INVALID_RESULT" {
                let message = match rt.object_get(socket, "__tls_alpn_invalid_message") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => "ALPN callback returned an invalid result".to_string(),
                };
                match node_type_code_error(rt, code, &message) {
                    RuntimeError::Thrown(value) => value,
                    _ => make_err(rt, message),
                }
            } else {
                let err = make_err(
                    rt,
                    format!("error:0A0000{:02X}:SSL routines:{function}:{reason}", 0x80),
                );
                if let Value::Object(id) = err {
                    rt.object_set(id, "code".into(), js_string(code));
                    rt.object_set(id, "library".into(), js_string("SSL routines"));
                    rt.object_set(id, "reason".into(), js_string(reason));
                }
                err
            };
            if matches!(
                rt.object_get(server_object, "__tls_constructed_server"),
                Value::Boolean(true)
            ) {
                net_emit(rt, socket, "_tlsError", vec![err]);
            } else {
                tls_emit_client_error(rt, server_object, err, socket);
            }
            finish_tls_server_close_if_drained(rt, server_object);
            net_emit(rt, socket, "close", vec![]);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::HandshakeTimeout(socket, server_object, realm)) => {
            let prior = rt.enter_realm(realm);
            let err = make_err(rt, "TLS handshake timeout".into());
            if let Value::Object(id) = err {
                rt.object_set(id, "code".into(), js_string("ERR_TLS_HANDSHAKE_TIMEOUT"));
            }
            if matches!(
                rt.object_get(server_object, "__tls_constructed_server"),
                Value::Boolean(true)
            ) {
                net_emit(rt, socket, "_tlsError", vec![err]);
            } else {
                tls_emit_client_error(rt, server_object, err, socket);
            }
            finish_tls_server_close_if_drained(rt, server_object);
            net_emit(rt, socket, "close", vec![]);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::Released(socket, server_object, realm)) => {
            let prior = rt.enter_realm(realm);
            finish_tls_server_close_if_drained(rt, server_object);
            net_emit(rt, socket, "close", vec![]);
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::ProtocolError(idx, socket, realm)) => {
            let prior = rt.enter_realm(realm);
            TLS_SERVER_CONNS.with(|connections| {
                if let Some(slot) = connections.borrow_mut().get_mut(idx) {
                    if let Some(connection) = slot.as_mut().filter(|conn| conn.agent_id == agent_id)
                    {
                        server_conn_fail_protocol(connection);
                        let _ = rusty_sockets::handle_close(connection.stream_id);
                        *slot = None;
                    }
                }
            });
            let err = make_tls_record_error(
                rt,
                "ERR_SSL_WRONG_VERSION_NUMBER",
                "ssl3_get_record",
                "wrong version number",
            );
            net_emit(rt, socket, "error", vec![err]);
            net_emit(rt, socket, "close", Vec::new());
            rt.exit_realm(prior);
            Ok(true)
        }
        Some(Out::Https(idx, http_id, req)) => {

            let socket = TLS_SERVER_CONNS.with(|conns| {
                conns
                    .borrow()
                    .get(idx)
                    .and_then(|slot| slot.as_ref())
                    .filter(|conn| conn.agent_id == agent_id)
                    .map(|conn| conn.socket)
            });
            let server_object = TLS_SERVER_CONNS.with(|conns| {
                conns
                    .borrow()
                    .get(idx)
                    .and_then(|slot| slot.as_ref())
                    .map(|conn| conn.server_object)
            });
            let max_header_bytes = match server_object {
                Some(server) => crate::http::server_object_max_header_bytes(rt, server),
                None => rusty_http_codec::MAX_HEADER_SECTION_BYTES,
            };
            let request_decoder =
                crate::http::incomplete_body_decoder_with_limit(&req, max_header_bytes);
            let (response, keep_alive) = crate::http::process_request_bytes(
                rt,
                http_id,
                &req,
                None,
                Some(idx),
                socket,
                true,
                request_decoder,
            );
            if crate::http::take_async_response_handoff() {

                return Ok(true);
            }
            let mut dropped_socket: Option<ObjectRef> = None;
            TLS_SERVER_CONNS.with(|c| {
                let mut conns = c.borrow_mut();
                if let Some(conn) = conns.get_mut(idx).and_then(|x| x.as_mut()) {
                    if conn.agent_id != agent_id {
                        return;
                    }
                    if let Some(keys) = conn.server_app.clone() {
                        for chunk in response.chunks(16384) {
                            if let Ok(framed) =
                                server_seal_record(conn.tls12, &keys, conn.server_seq, 23, chunk)
                            {
                                conn.server_seq += 1;
                                let _ = rusty_sockets::stream_write_all(conn.stream_id, &framed);
                            }
                        }
                    }

                    if !keep_alive {
                        let sid = conn.stream_id;
                        dropped_socket = Some(conn.socket);
                        conns[idx] = None;
                        let _ = rusty_sockets::handle_close(sid);
                    } else {
                        conn.http_idle = true;
                        conn.http_idle_since = Some(std::time::Instant::now());
                    }
                }
            });
            Ok(true)
        }
        Some(Out::Http2(idx, bytes)) => {

            let (http_id, server_obj, h2_stream_mode, h2_session, h2_socket, h2_realm, requests) =
                TLS_SERVER_CONNS.with(|c| {
                    let mut conns = c.borrow_mut();
                    let conn = match conns.get_mut(idx).and_then(|x| x.as_mut()) {
                        Some(c) => c,
                        None => return (None, None, false, None, None, 0usize, Vec::new()),
                    };
                    if conn.agent_id != agent_id {
                        return (None, None, false, None, None, 0usize, Vec::new());
                    }
                    let so = conn.server_object;
                    let nm = conn.node_h2_mode;
                    let session = conn.h2_session;
                    let rlm = conn.realm;
                    let feed = match conn.h2.as_mut().unwrap().feed(&bytes) {
                        Ok(f) => f,
                        Err(_) => {
                            return (
                                conn.http_server_id,
                                Some(so),
                                nm,
                                session,
                                Some(conn.socket),
                                rlm,
                                Vec::new(),
                            )
                        }
                    };
                    if !feed.outbound.is_empty() {
                        encrypt_write_app(conn, &feed.outbound);
                    }
                    (
                        conn.http_server_id,
                        Some(so),
                        nm,
                        session,
                        Some(conn.socket),
                        rlm,
                        feed.requests,
                    )
                });

            if h2_stream_mode {
                let so = server_obj.unwrap();
                let socket = h2_socket.unwrap();
                let prior = rt.enter_realm(h2_realm);
                for req in requests {
                    let (status, headers, body) =
                        crate::http2_client::dispatch_server_compat_request(
                            rt,
                            so,
                            h2_session,
                            socket,
                            &req.headers,
                            req.stream_id,
                        )?;
                    let sid = req.stream_id;
                    TLS_SERVER_CONNS.with(|c| {
                        if let Some(conn) = c.borrow_mut().get_mut(idx).and_then(|x| x.as_mut()) {
                            if conn.agent_id != agent_id {
                                return;
                            }
                            let frames = conn
                                .h2
                                .as_mut()
                                .unwrap()
                                .respond(sid, status, &headers, &body);
                            encrypt_write_app(conn, &frames);
                        }
                    });
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            if let Some(http_id) = http_id {
                for req in requests {
                    let h1 = synthesize_http1_request(&req);
                    let (resp_bytes, _keep) = crate::http::process_request_bytes(
                        rt, http_id, &h1, None, None, None, true, None,
                    );
                    let (status, headers, body) = parse_http1_response(&resp_bytes);
                    TLS_SERVER_CONNS.with(|c| {
                        if let Some(conn) = c.borrow_mut().get_mut(idx).and_then(|x| x.as_mut()) {
                            if conn.agent_id != agent_id {
                                return;
                            }
                            let frames = conn.h2.as_mut().unwrap().respond(
                                req.stream_id,
                                status,
                                &headers,
                                &body,
                            );
                            encrypt_write_app(conn, &frames);
                        }
                    });
                }
            }
            Ok(true)
        }
        None => {
            let has_open = TLS_SERVERS.with(|v| {
                v.borrow()
                    .iter()
                    .any(|s| s.as_ref().is_some_and(|rec| rec.agent_id == agent_id))
            }) || TLS_SERVER_CONNS.with(|c| {
                c.borrow()
                    .iter()
                    .any(|s| s.as_ref().is_some_and(|rec| rec.agent_id == agent_id))
            });
            Ok(has_open && false)
        }
    }
}

fn encrypt_write_app(conn: &mut TlsServerConn, bytes: &[u8]) {
    if let Some(keys) = conn.server_app.clone() {
        let max = conn.max_send_fragment.unwrap_or(16384).clamp(1, 16384);
        for chunk in bytes.chunks(max) {
            if let Ok(framed) = server_seal_record(conn.tls12, &keys, conn.server_seq, 23, chunk) {
                conn.server_seq += 1;
                let _ = rusty_sockets::stream_write_all(conn.stream_id, &framed);
            }
        }
    }
}

fn synthesize_http1_request(req: &rusty_http2_conn::Http2Request) -> Vec<u8> {
    let method = req.method().unwrap_or("GET");
    let path = req.path().unwrap_or("/");
    let mut s = format!("{method} {path} HTTP/1.1\r\n");
    let mut has_host = false;
    for (n, v) in &req.headers {
        if n.starts_with(':') {
            if n == ":authority" {
                s.push_str(&format!("host: {v}\r\n"));
                has_host = true;
            }
            continue;
        }
        let l = n.to_ascii_lowercase();
        if l == "content-length" || l == "host" {
            continue;
        }
        if l == "host" {
            has_host = true;
        }
        s.push_str(&format!("{n}: {v}\r\n"));
    }
    if !has_host {
        s.push_str("host: localhost\r\n");
    }
    s.push_str(&format!("content-length: {}\r\n\r\n", req.body.len()));
    let mut out = s.into_bytes();
    out.extend_from_slice(&req.body);
    out
}

fn parse_http1_response(bytes: &[u8]) -> (u16, Vec<(String, String)>, Vec<u8>) {
    match rusty_http_codec::parse_response(bytes) {
        Ok(r) => {
            let headers = r
                .headers
                .into_iter()
                .filter(|(n, _)| {
                    let l = n.to_ascii_lowercase();
                    l != "connection"
                        && l != "transfer-encoding"
                        && l != "keep-alive"
                        && l != "upgrade"
                        && l != "content-length"
                })
                .collect();
            (r.status, headers, r.body)
        }
        Err(_) => (502, Vec::new(), Vec::new()),
    }
}

pub fn install(rt: &mut Runtime) {
    if matches!(namespace_ctor_proto(rt, "tls", "Server"), Some(_)) {
        return;
    }
    let ns = new_object(rt);
    register_method(rt, ns, "connect", |rt, args| do_connect(rt, args));
    let secure_context_proto = {
        let proto = new_object(rt);
        let ctor = crate::register::make_callable(rt, "SecureContext", move |rt, _a| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => make_secure_context_instance(rt, proto, None),
            };
            if matches!(rt.object_get(this, "context"), Value::Undefined) {
                let mut context = Object::new_ordinary();
                context.proto = Some(proto);
                let context_id = rt.alloc_object(context);
                rt.object_set(this, "context".into(), Value::Object(context_id));
            }
            Ok(Value::Object(this))
        });
        rt.object_set(proto, "constructor".into(), Value::Object(ctor));
        rt.object_set(ctor, "prototype".into(), Value::Object(proto));
        rt.object_set(ns, "SecureContext".into(), Value::Object(ctor));
        proto
    };
    register_method(rt, ns, "createSecureContext", move |rt, args| {
        validate_secure_context_options(rt, args)?;
        let opts = match args.first() {
            Some(Value::Object(id)) => Some(*id),
            _ => None,
        };
        if let Some(opts) = opts {
            reject_mismatched_key_and_cert(rt, opts)?;
            enforce_security_level(rt, opts)?;

            tls_pfx_credentials(rt, opts)?;
        }
        Ok(Value::Object(make_secure_context_instance(
            rt,
            secure_context_proto,
            opts,
        )))
    });

    let mut server_proto = None;
    for cls in &["TLSSocket", "Server"] {
        let class_name = (*cls).to_string();
        let cid = crate::register::make_callable(rt, cls, move |rt, args| {
            if class_name == "TLSSocket" {
                let stream = args.first().cloned().unwrap_or(Value::Undefined);
                let options = args.get(1).cloned().unwrap_or(Value::Undefined);
                let no_underlying_stream = matches!(stream, Value::Undefined | Value::Null);
                if let Value::Object(raw) = stream {

                    if !rt.is_callable(&rt.object_get(raw, "write")) {
                        return Err(RuntimeError::TypeError(
                            "TLSSocket: stream must be a writable stream".into(),
                        ));
                    }
                }
                if let Value::Object(options) = options {
                    validate_sni_callback_option(rt, options)?;
                }
                let inst = make_tls_socket(rt, rt.current_realm);
                install_node_js_stream_wrap_shape(rt, inst, stream.clone());
                install_constructed_tls_socket_stream_shape(rt, inst);
                rt.set_engine_sentinel(inst, "__tls_constructed_stream", stream);
                rt.set_engine_sentinel(inst, "__tls_constructed_options", options);
                rt.object_set(inst, "authorized".into(), Value::Boolean(false));

                rt.object_set(inst, "connecting".into(), Value::Boolean(false));

                if no_underlying_stream {
                    if let Value::Object(options) = rt.object_get(inst, "__tls_constructed_options")
                    {
                        if matches!(
                            rt.object_get(options, "allowHalfOpen"),
                            Value::Boolean(true)
                        ) {
                            rt.object_set(inst, "allowHalfOpen".into(), Value::Boolean(true));
                        }
                    }
                }
                if let (Value::Object(raw), Value::Object(options)) = (
                    rt.object_get(inst, "__tls_constructed_stream"),
                    rt.object_get(inst, "__tls_constructed_options"),
                ) {
                    if matches!(rt.object_get(options, "isServer"), Value::Boolean(true)) {
                        rt.set_engine_sentinel(
                            inst,
                            "__tls_constructed_server",
                            Value::Boolean(true),
                        );
                        if matches!(rt.object_get(raw, "__net_stream_id"), Value::Number(_))
                            || (cfg!(unix) && is_js_duplex_transport(rt, raw))
                        {
                            let secure_context = match rt.object_get(options, "secureContext") {
                                Value::Object(context) => context,
                                _ => options,
                            };

                            let sni_callback = rt.object_get(options, "SNICallback");
                            attach_constructed_server_tls_socket(
                                rt,
                                inst,
                                raw,
                                secure_context,
                                sni_callback,
                            )?;
                        }
                    }
                }
                if let Value::Object(options) = rt.object_get(inst, "__tls_constructed_options") {
                    if let Value::Object(signal) = rt.object_get(options, "signal") {
                        let emit_abort = move |rt: &mut Runtime, socket: ObjectRef| {
                            let err = tls_abort_error(rt);
                            net_emit(rt, socket, "error", vec![err]);
                            net_emit(rt, socket, "close", vec![Value::Boolean(true)]);
                        };
                        if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                            rt.enqueue_host_phase_rooted(
                                HostEnqueuePhase::HostCompletionMacrotask,
                                "tls.socket pre-abort",
                                vec![inst],
                                move |rt| {
                                    emit_abort(rt, inst);
                                    Ok(())
                                },
                            );
                        } else {
                            let listener = crate::register::make_callable_rooted(
                                rt,
                                "tls.socket.onAbort",
                                vec![inst],
                                move |rt, _args| {
                                    rt.enqueue_host_phase_rooted(
                                        HostEnqueuePhase::HostCompletionMacrotask,
                                        "tls.socket abort",
                                        vec![inst],
                                        move |rt| {
                                            emit_abort(rt, inst);
                                            Ok(())
                                        },
                                    );
                                    Ok(Value::Undefined)
                                },
                            );
                            let add = rt.object_get(signal, "addEventListener");
                            if rt.is_callable(&add) {
                                let _ = rt.call_function(
                                    add,
                                    Value::Object(signal),
                                    vec![js_string("abort"), Value::Object(listener)],
                                );
                            }
                        }
                    }
                }
                register_method(rt, inst, "_start", |rt, _args| {
                    let this = match rt.current_this() {
                        Value::Object(id) => id,
                        _ => return Ok(Value::Undefined),
                    };
                    if matches!(
                        rt.object_get(this, "__tls_constructed_started"),
                        Value::Boolean(true)
                    ) {
                        return Ok(Value::Undefined);
                    }
                    let raw = match rt.object_get(this, "__tls_constructed_stream") {
                        Value::Object(id) => id,
                        _ => {
                            return Err(RuntimeError::TypeError(
                                "TLSSocket._start: a connected net.Socket is required".into(),
                            ))
                        }
                    };
                    let staged = new_object(rt);
                    if let Value::Object(options) = rt.object_get(this, "__tls_constructed_options")
                    {
                        for key in [
                            "ALPNProtocols",
                            "ca",
                            "checkServerIdentity",
                            "ecdhCurve",
                            "maxVersion",
                            "minVersion",
                            "rejectUnauthorized",
                            "secureContext",
                            "secureProtocol",
                            "servername",
                        ] {
                            let value = rt.object_get(options, key);
                            if !matches!(value, Value::Undefined) {
                                rt.object_set(staged, key.into(), value);
                            }
                        }
                    }
                    if let Value::Object(session) = rt.object_get(this, "__tls_pending_session") {
                        rt.object_set(staged, "session".into(), Value::Object(session));
                    }
                    rt.object_set(staged, "socket".into(), Value::Object(raw));
                    rt.set_engine_sentinel(
                        staged,
                        "__cruft_tls_existing_socket",
                        Value::Object(this),
                    );
                    rt.set_engine_sentinel(this, "__tls_constructed_started", Value::Boolean(true));
                    let _ = do_connect(rt, &[Value::Object(staged)])?;
                    Ok(Value::Undefined)
                });
                register_method(rt, inst, "connect", |rt, args| {
                    let this = match rt.current_this() {
                        Value::Object(id) => id,
                        _ => return Ok(Value::Undefined),
                    };
                    if matches!(
                        rt.object_get(this, "__tls_constructed_started"),
                        Value::Boolean(true)
                    ) {
                        return Ok(Value::Object(this));
                    }
                    let port = match args.first() {
                        Some(Value::Number(port)) if port.is_finite() && *port >= 0.0 => *port,
                        Some(Value::Object(options)) => match rt.object_get(*options, "port") {
                            Value::Number(port) if port.is_finite() && port >= 0.0 => port,
                            _ => 443.0,
                        },
                        _ => {
                            return Err(RuntimeError::TypeError(
                                "TLSSocket.connect: port or options required".into(),
                            ))
                        }
                    };
                    let staged = new_object(rt);
                    if let Value::Object(options) = rt.object_get(this, "__tls_constructed_options")
                    {
                        for key in [
                            "ALPNProtocols",
                            "allowHalfOpen",
                            "ca",
                            "checkServerIdentity",
                            "ecdhCurve",
                            "maxVersion",
                            "minVersion",
                            "rejectUnauthorized",
                            "secureContext",
                            "secureProtocol",
                            "servername",
                        ] {
                            let value = rt.object_get(options, key);
                            if !matches!(value, Value::Undefined) {
                                rt.object_set(staged, key.into(), value);
                            }
                        }
                    }
                    rt.object_set(staged, "port".into(), Value::Number(port));
                    if let Some(Value::String(host)) = args.get(1) {
                        rt.object_set(staged, "host".into(), Value::String(host.clone()));
                    }
                    rt.set_engine_sentinel(
                        staged,
                        "__cruft_tls_existing_socket",
                        Value::Object(this),
                    );
                    rt.set_engine_sentinel(this, "__tls_constructed_started", Value::Boolean(true));
                    rt.set_engine_sentinel(this, "__tls_constructed_client", Value::Boolean(true));

                    if let Some(callback) = args
                        .iter()
                        .skip(1)
                        .find(|value| rt.is_callable(value))
                        .cloned()
                    {
                        net_emit_add_listener(rt, this, "connect", callback);
                    }
                    let _ = do_connect(rt, &[Value::Object(staged)])?;
                    Ok(Value::Object(this))
                });
                return Ok(Value::Object(inst));
            }
            do_create_server(rt, args, None)
        });
        let proto = new_object(rt);
        if *cls == "TLSSocket" {
            install_tls_socket_introspection_methods(rt, proto);

            if let Value::Object(net) = rt.global_get("net") {
                if let Value::Object(socket_ctor) = rt.object_get(net, "Socket") {
                    if let Value::Object(socket_proto) = rt.object_get(socket_ctor, "prototype") {
                        let _ = rt.ordinary_set_prototype_of(proto, Some(socket_proto));
                    }
                    let _ = rt.ordinary_set_prototype_of(cid, Some(socket_ctor));
                }
            }
        }
        if *cls == "Server" {
            install_emitter(rt, proto);
            install_tls_server_prototype_methods(rt, proto);
            server_proto = Some(proto);
        }
        rt.object_set(proto, "constructor".into(), Value::Object(cid));
        rt.object_set(cid, "prototype".into(), Value::Object(proto));
        rt.object_set(ns, (*cls).into(), Value::Object(cid));
    }
    let node_server_proto = server_proto;
    register_method(rt, ns, "createServer", move |rt, args| {
        do_create_server(rt, args, node_server_proto)
    });
    rt.object_set(ns, "CLIENT_RENEG_LIMIT".into(), Value::Number(3f64));
    rt.object_set(ns, "CLIENT_RENEG_WINDOW".into(), Value::Number(600f64));

    rt.object_set(
        ns,
        "DEFAULT_CIPHERS".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            crate::crypto::default_cipher_list(),
        ))),
    );
    rt.object_set(
        ns,
        "DEFAULT_ECDH_CURVE".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "auto".to_string(),
        ))),
    );
    let default_min_version =
        std::env::var("CRUFT_TLS_MIN_VERSION").unwrap_or_else(|_| "TLSv1.2".to_string());
    let default_max_version =
        std::env::var("CRUFT_TLS_MAX_VERSION").unwrap_or_else(|_| "TLSv1.3".to_string());
    rt.object_set(
        ns,
        "DEFAULT_MAX_VERSION".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            default_max_version,
        ))),
    );
    rt.object_set(
        ns,
        "DEFAULT_MIN_VERSION".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            default_min_version,
        ))),
    );
    {

        let roots = frozen_pem_array(rt, bundled_root_certificate_pems());
        rt.obj_mut(ns)
            .set_own_frozen("rootCertificates".into(), roots);
    }
    register_method(rt, ns, "convertALPNProtocols", |rt, args| {

        let out = match args.get(1) {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Cannot set properties of undefined (setting 'ALPNProtocols')".into(),
                ));
            }
        };
        let stored: Option<Value> = match args.first() {
            Some(Value::Object(pid)) => {
                let pid = *pid;
                if rt.obj(pid).is_buffer {
                    let bytes = rt.typed_array_view_bytes(pid).unwrap_or_else(|| {
                        (0..rt.array_length(pid))
                            .filter_map(|index| match rt.object_get(pid, &index.to_string()) {
                                Value::Number(byte) => Some(byte as u8),
                                _ => None,
                            })
                            .collect()
                    });
                    Some(net_buffer_from_bytes(rt, &bytes))
                } else if let Some(bytes) = rt.typed_array_view_bytes(pid) {
                    Some(net_buffer_from_bytes(rt, &bytes))
                } else {
                    let mut wire = Vec::new();
                    let len = rt.array_length(pid);
                    for i in 0..len {
                        match rt.object_get(pid, &i.to_string()) {
                            Value::String(s) => {
                                let b = s.as_bytes();
                                if b.len() > 255 {
                                    return Err(node_range_code_error(
                                        rt,
                                        "ERR_OUT_OF_RANGE",
                                        &format!(
                                            "The byte length of the protocol at index {i} exceeds the maximum length. It must be <= 255. Received {}",
                                            b.len()
                                        ),
                                    ));
                                }
                                wire.push(b.len() as u8);
                                wire.extend_from_slice(b);
                            }
                            other => {
                                return Err(node_type_code_error(
                                    rt,
                                    "ERR_INVALID_ARG_TYPE",
                                    &format!(
                                        "The \"string\" argument must be of type string or an instance of Buffer or ArrayBuffer. Received {}",
                                        node_type_name(&other)
                                    ),
                                ));
                            }
                        }
                    }
                    Some(net_buffer_from_bytes(rt, &wire))
                }
            }
            _ => None,
        };
        if let Some(v) = stored {
            rt.object_set(out, "ALPNProtocols".into(), v);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, ns, "getCACertificates", get_ca_certificates_value);
    register_method(
        rt,
        ns,
        "setDefaultCACertificates",
        set_default_ca_certificates_value,
    );
    register_method(rt, ns, "checkServerIdentity", check_server_identity_value);
    register_method(rt, ns, "getCertificateCompressionAlgorithms", |rt, _a| {
        let arr = rt.alloc_object(Object::new_array());
        rt.object_set(arr, "length".into(), Value::Number(0.0));
        Ok(Value::Object(arr))
    });
    register_method(rt, ns, "getCiphers", |rt, _a| {

        let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        for (i, suite) in rusty_tls::client::ADMITTED_CLIENT_CIPHER_SUITES
            .iter()
            .enumerate()
        {
            let (name, _) = tls_cipher_suite_names(*suite);
            rt.object_set(
                arr,
                i.to_string(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    name.to_ascii_lowercase(),
                ))),
            );
        }
        rt.object_set(
            arr,
            "length".into(),
            Value::Number(rusty_tls::client::ADMITTED_CLIENT_CIPHER_SUITES.len() as f64),
        );
        Ok(Value::Object(arr))
    });
    rt.define_global_property("tls", Value::Object(ns));
}

#[cfg(test)]
mod tests {
    use super::{
        canonical_connect, check_server_identity_value, collect_roots_for_runtime,
        default_ca_override, has_pending_tls_connect, install, notify_agent_wake,
        poll_pending_tls_connect, set_default_ca_certificates_value, tls_client_protocol_bounds,
        tls_connect_error_code, validate_tls_connect_options, PendingTlsConnect, TlsServerConn,
        TlsServerRec, PENDING_TLS_CONNECTS, TLS_SERVERS, TLS_SERVER_CONNS,
    };
    use rusty_js_runtime::{AgentId, Object, Runtime, RuntimeError, Value};
    use std::sync::{mpsc, Mutex};

    #[test]
    fn default_ca_override_is_owned_by_its_runtime() {
        let roots = super::platform_root_certificate_pems();
        assert!(
            roots.len() >= 2,
            "test host needs two system root certificates"
        );

        let set_default = |rt: &mut Runtime, pem: String| {
            let certs = rt.alloc_object(Object::new_array());
            rt.object_set(
                certs,
                "0".into(),
                Value::String(std::rc::Rc::new(pem.into())),
            );
            set_default_ca_certificates_value(rt, &[Value::Object(certs)])
                .expect("accepts a system root certificate");
        };

        let mut first = Runtime::new();
        let mut second = Runtime::new();
        install(&mut first);
        install(&mut second);
        set_default(&mut first, roots[0].clone());
        set_default(&mut second, roots[1].clone());

        assert_eq!(default_ca_override(&first), Some(vec![roots[0].clone()]));
        assert_eq!(default_ca_override(&second), Some(vec![roots[1].clone()]));
    }

    #[test]
    fn check_server_identity_rejects_noncanonical_ip_spellings() {
        for hostname in [
            "0127.0.0.1",
            "0177.0.0.1",
            "0x7f.0.0.1",
            "2130706433",
            "127.1",
            "\u{ff11}\u{ff12}\u{ff17}.0.0.1",
            "127\u{3002}0.0.1",
        ] {
            let mut rt = Runtime::new();
            let cert = rt.alloc_object(Object::new_ordinary());
            let result = check_server_identity_value(
                &mut rt,
                &[
                    Value::String(std::rc::Rc::new(hostname.into())),
                    Value::Object(cert),
                ],
            )
            .expect("identity check returns an error value");
            let Value::Object(err) = result else {
                panic!("noncanonical IP accepted: {hostname}")
            };
            assert!(matches!(
                rt.object_get(err, "reason"),
                Value::String(reason) if reason.as_str() == "Host is a non-canonical IP address"
            ));
        }
    }

    #[test]
    fn tls_connect_refuses_direct_and_context_client_certificate_options() {
        let mut rt = Runtime::new();
        let direct = rt.alloc_object(Object::new_ordinary());
        rt.object_set(direct, "cert".into(), Value::Number(1.0));
        assert!(matches!(
            validate_tls_connect_options(&mut rt, direct, "tls.connect"),
            Err(RuntimeError::TypeError(message)) if message.contains("client certificate authentication")
        ));

        let context = rt.alloc_object(Object::new_ordinary());
        rt.object_set(context, "__tls_key".into(), Value::Number(1.0));
        let via_context = rt.alloc_object(Object::new_ordinary());
        rt.object_set(via_context, "secureContext".into(), Value::Object(context));
        assert!(matches!(
            validate_tls_connect_options(&mut rt, via_context, "tls.connect"),
            Err(RuntimeError::TypeError(message)) if message.contains("client certificate authentication")
        ));
    }

    #[test]
    fn tls_connect_refuses_an_explicit_empty_ca_before_connection_work() {
        let mut rt = Runtime::new();
        let options = rt.alloc_object(Object::new_ordinary());
        let empty_ca = rt.alloc_object(Object::new_array());
        rt.object_set(empty_ca, "length".into(), Value::Number(0.0));
        rt.object_set(options, "ca".into(), Value::Object(empty_ca));

        assert!(matches!(
            validate_tls_connect_options(&mut rt, options, "tls.connect"),
            Err(RuntimeError::TypeError(message)) if message.contains("`ca` must contain")
        ));
    }

    #[test]
    fn tls_client_protocol_bounds_preserve_legacy_version_limits() {
        let mut rt = Runtime::new();
        let options = rt.alloc_object(Object::new_ordinary());
        rt.object_set(
            options,
            "minVersion".into(),
            Value::String(std::rc::Rc::new("TLSv1".into())),
        );
        rt.object_set(
            options,
            "maxVersion".into(),
            Value::String(std::rc::Rc::new("TLSv1.1".into())),
        );

        assert_eq!(
            tls_client_protocol_bounds(&mut rt, options),
            (0x0301, 0x0302)
        );

        assert_eq!(
            tls_connect_error_code(
                "tls.connect: SignatureFail(\"no admitted TLS protocol versions\")"
            ),
            Some("ERR_SSL_NO_PROTOCOLS_AVAILABLE")
        );
    }

    #[test]
    fn canonical_tls_connect_refuses_client_certificate_options() {
        let mut rt = Runtime::new();
        let opts = rt.alloc_object(Object::new_ordinary());
        rt.object_set(opts, "host".into(), Value::Number(1.0));
        rt.object_set(opts, "port".into(), Value::Number(1.0));
        rt.object_set(opts, "cert".into(), Value::Number(1.0));
        assert!(matches!(
            canonical_connect(&mut rt, &[Value::Object(opts)]),
            Err(RuntimeError::TypeError(message)) if message.contains("client certificate authentication")
        ));
    }

    #[test]
    fn canonical_tls_connect_refuses_unsupported_policy_options() {
        for key in [
            "ALPNProtocols",
            "ca",
            "checkServerIdentity",
            "ciphers",
            "ecdhCurve",
            "maxVersion",
            "minVersion",
            "rejectUnauthorized",
            "secureContext",
            "secureProtocol",
            "servername",
            "session",
            "socket",
        ] {
            let mut rt = Runtime::new();
            let opts = rt.alloc_object(Object::new_ordinary());
            rt.object_set(opts, "host".into(), Value::Number(1.0));
            rt.object_set(opts, "port".into(), Value::Number(1.0));
            rt.object_set(opts, key.into(), Value::Null);
            assert!(matches!(
                canonical_connect(&mut rt, &[Value::Object(opts)]),
                Err(RuntimeError::TypeError(message)) if message.contains(key)
            ));
        }
    }

    #[test]
    fn tls_pending_connect_completion_notifies_owner_wake() {
        let rt = Runtime::new_with_agent_id(AgentId::from_raw(1021));
        let observed = rt.agent_wake_generation();
        let wake = rt.agent_wake_handle();
        let (tx, rx) = mpsc::channel();

        std::thread::spawn(move || {
            tx.send(()).expect("send synthetic tls completion");
            notify_agent_wake(&wake);
        });

        rx.recv().expect("receive synthetic tls completion");
        assert!(
            rt.wait_agent_wake_timeout(observed, std::time::Duration::from_secs(1)),
            "TLS pending-connect producer must wake the owning runtime"
        );
    }

    #[test]
    fn pending_tls_connect_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(1001));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(1002));
        let socket_b = rt_b.alloc_object(Object::new_ordinary());
        let (_tx, rx) = mpsc::channel();

        PENDING_TLS_CONNECTS.with(|pending| {
            pending.borrow_mut().clear();
            pending.borrow_mut().push(Some(PendingTlsConnect {
                agent_id: rt_b.agent_id(),
                rx,
                start_tx: None,
                tcp_connected_rx: None,
                dialed_stream: std::sync::Arc::new(Mutex::new(None)),
                socket: socket_b,
                callback: Value::Undefined,
                check_server_identity: Value::Undefined,
                server_name: "fixture.cruft.test".to_string(),
                insecure: false,
                realm: rt_b.current_realm,
                root_key: "tls-connect:test-agent-b".to_string(),
                consumed_session: None,
                pending_writes: Vec::new(),
            }));
        });

        assert!(!has_pending_tls_connect(&rt_a));
        assert!(has_pending_tls_connect(&rt_b));
        assert!(
            !poll_pending_tls_connect(&mut rt_a).expect("poll agent A"),
            "agent A must not harvest agent B's pending TLS connect"
        );
        assert!(has_pending_tls_connect(&rt_b));

        PENDING_TLS_CONNECTS.with(|pending| pending.borrow_mut().clear());
    }

    #[test]
    fn tls_server_roots_are_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(1011));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(1012));
        let server_b = rt_b.alloc_object(Object::new_ordinary());
        let socket_b = rt_b.alloc_object(Object::new_ordinary());

        TLS_SERVERS.with(|servers| {
            servers.borrow_mut().clear();
            servers.borrow_mut().push(Some(TlsServerRec {
                agent_id: rt_b.agent_id(),
                listener_handle: 0,
                config: None,
                sni_contexts: Vec::new(),
                sni_callback: Value::Undefined,
                server_object: server_b,
                realm: rt_b.current_realm,
                http_server_id: None,
                canonical: false,
                tls13_tickets: Vec::new(),
                session_timeout_secs: 300,
            }));
        });
        TLS_SERVER_CONNS.with(|conns| {
            conns.borrow_mut().clear();
            conns.borrow_mut().push(Some(TlsServerConn {
                agent_id: rt_b.agent_id(),
                stream_id: 0,
                machine: None,
                config: None,
                sni_contexts: Vec::new(),
                sni_callback: Value::Undefined,
                server_app: None,
                client_app: None,
                server_seq: 0,
                client_seq: 0,
                rbuf: Vec::new(),
                socket: socket_b,
                server_object: server_b,
                realm: rt_b.current_realm,
                http_server_id: None,
                http_rbuf: Vec::new(),
                http_idle: false,
                http_idle_since: None,
                canonical: false,
                h2: None,
                node_h2_mode: false,
                h2_session: None,
                selected_alpn: None,
                exporter_master_secret: None,
                local_finished: None,
                peer_finished: None,
                local_certificate_der: None,
                max_send_fragment: None,
                tls13_tickets: Vec::new(),
                pending_tls13_tickets: Vec::new(),
                tls12: false,
                tls12_pending: None,
                write_shutdown: false,
                session_timeout_secs: 300,
                wbuf: Vec::new(),
                fin_sent: false,
                release_after_drain: false,
                accepted_at: std::time::Instant::now(),
            }));
        });

        let mut roots_a = Vec::new();
        collect_roots_for_runtime(&rt_a, &mut roots_a);
        assert!(!roots_a.contains(&server_b));
        assert!(!roots_a.contains(&socket_b));

        let mut roots_b = Vec::new();
        collect_roots_for_runtime(&rt_b, &mut roots_b);
        assert!(roots_b.contains(&server_b));
        assert!(roots_b.contains(&socket_b));

        TLS_SERVERS.with(|servers| servers.borrow_mut().clear());
        TLS_SERVER_CONNS.with(|conns| conns.borrow_mut().clear());
    }

    #[test]
    fn tls13_cipher_suites_limit_the_clienthello_offer() {
        let mut rt = Runtime::new();
        let opts = rt.alloc_object(Object::new_ordinary());
        rt.object_set(
            opts,
            "ciphersuites".into(),
            super::js_string("TLS_AES_256_GCM_SHA384"),
        );

        let mask = super::tls_client_tls13_cipher_exclusion_mask(&mut rt, opts);
        assert_eq!(mask & 0b0000_0011, 0b0000_0010);
    }
}
