
pub use rusty_http_codec::ParsedResponse;

use rusty_tls::driver::{TcpTlsTransport, Tls12TicketOffer, TlsClientConfig, TlsSession};
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

pub const INVALID_RESPONSE_START: &str = "invalid HTTP response start";

fn http_client_read_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some())
}

pub fn parse_url(url: &str) -> Option<(String, String, u16, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
        None => (
            authority.to_string(),
            if scheme == "https" { 443 } else { 80 },
        ),
    };
    if host.is_empty() {
        return None;
    }
    Some((scheme, host, port, path.to_string()))
}

pub fn build_request(
    method: &str,
    target: &str,
    host: &str,
    port: u16,
    headers: &[(String, String)],
    body: &[u8],
) -> Vec<u8> {
    try_build_request(method, target, host, port, headers, body).expect("invalid HTTP request")
}

pub fn try_build_request(
    method: &str,
    target: &str,
    host: &str,
    port: u16,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Vec<u8>, String> {
    try_build_request_with_defaults(method, target, host, port, headers, body, true, true)
}

#[allow(clippy::too_many_arguments)]
pub fn try_build_request_with_defaults(
    method: &str,
    target: &str,
    host: &str,
    port: u16,
    headers: &[(String, String)],
    body: &[u8],
    set_default_headers: bool,
    set_host: bool,
) -> Result<Vec<u8>, String> {
    let mut h = headers.to_vec();
    if set_host
        && method.eq_ignore_ascii_case("CONNECT")
        && !target.starts_with('/')
        && !h.iter().any(|(n, _)| n.eq_ignore_ascii_case("host"))
    {

        h.push(("Host".into(), target.to_string()));
    }
    if set_host && !h.iter().any(|(n, _)| n.eq_ignore_ascii_case("host")) {

        let hv = if port == 80 || port == 443 {
            host.to_string()
        } else {
            format!("{host}:{port}")
        };
        h.push(("Host".into(), hv));
    }
    if set_default_headers && !h.iter().any(|(n, _)| n.eq_ignore_ascii_case("connection")) {
        h.push(("Connection".into(), "keep-alive".into()));
    }

    let auto_content_length = set_default_headers || !body.is_empty();
    rusty_http_codec::try_serialize_request_with(method, target, &h, body, auto_content_length)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod request_tests {
    use super::try_build_request;

    #[test]
    fn connect_implicit_host_is_the_authority_target() {

        let request = try_build_request(
            "CONNECT",
            "target.example.com:443",
            "127.0.0.1",
            3128,
            &[],
            &[],
        )
        .expect("CONNECT request frames");
        let request = String::from_utf8(request).expect("request is ASCII");
        assert!(request.starts_with("CONNECT target.example.com:443 HTTP/1.1\r\n"));
        assert!(request.contains("\r\nHost: target.example.com:443\r\n"));
    }

    #[test]
    fn connect_explicit_host_remains_authoritative() {
        let request = try_build_request(
            "CONNECT",
            "target.example.com:443",
            "127.0.0.1",
            3128,
            &[("Host".into(), "override.example:8443".into())],
            &[],
        )
        .expect("CONNECT request frames");
        let request = String::from_utf8(request).expect("request is ASCII");
        assert!(request.contains("\r\nHost: override.example:8443\r\n"));
        assert!(!request.contains("\r\nHost: target.example.com:443\r\n"));
    }
}

pub fn round_trip(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
) -> Result<ParsedResponse, String> {
    if scheme == "https" {
        tls_round_trip(host, port, req, insecure, ca)
    } else {
        plain_round_trip(&format!("{host}:{port}"), req)
    }
}

fn plain_round_trip(addr: &str, req: &[u8]) -> Result<ParsedResponse, String> {
    let id = rusty_sockets::stream_connect(addr).map_err(|e| format!("connect: {e:?}"))?;
    rusty_sockets::stream_write_all(id, req).map_err(|e| format!("write: {e:?}"))?;
    let mut buf = Vec::new();
    loop {
        let chunk = rusty_sockets::stream_read(id, 65536).map_err(|e| format!("read: {e:?}"))?;
        if chunk.is_empty() {
            break;
        }
        buf.extend_from_slice(&chunk);
        if let Ok(resp) = rusty_http_codec::parse_response(&buf) {
            if resp.status >= 100 {
                return Ok(resp);
            }
        }
    }
    rusty_http_codec::parse_response(&buf).map_err(|e| format!("parse: {e:?}"))
}

const MAX_IDLE_PER_HOST: usize = 16;

type PoolKey = (
    String,
    u16,
    String,
    u8,
    u64,
    Option<(u16, u16)>,
    u16,
    Option<u16>,
    bool,
    Option<Vec<Vec<u8>>>,
    u8,
);

type IdlePool = HashMap<(PoolKey, u32), Vec<TlsSession<TcpTlsTransport>>>;

type PlainIdlePool = HashMap<(String, u32, u32), Vec<u64>>;

type Tls13TicketKey = (PoolKey, u32);

#[derive(Default)]
struct Tls13ResumptionPool {
    tickets: HashMap<Tls13TicketKey, rusty_tls::TlsSecret>,
    least_recently_used: VecDeque<Tls13TicketKey>,
}

fn tls_public_error(stage: &str, err: &rusty_tls::record::TlsError) -> String {
    match err {

        rusty_tls::record::TlsError::UnknownContentType(_) => {
            format!(
                "tls {stage}: error:0A00010B:SSL routines:tls_validate_record_header:wrong version number"
            )
        }
        rusty_tls::record::TlsError::NoIssuerFound
        | rusty_tls::record::TlsError::TrustAnchorNotFound => {
            format!("tls {stage}: unable to verify leaf signature")
        }
        rusty_tls::record::TlsError::SelfSignedNotInTrust => {
            format!("tls {stage}: self signed certificate")
        }
        rusty_tls::record::TlsError::IssuerNotFoundLocally => {
            format!("tls {stage}: unable to get local issuer certificate")
        }
        rusty_tls::record::TlsError::IssuerCertNotFound => {
            format!("tls {stage}: unable to get issuer certificate")
        }
        rusty_tls::record::TlsError::SelfSignedInChain => {
            format!("tls {stage}: self signed certificate in certificate chain")
        }
        rusty_tls::record::TlsError::CertificateNameMismatchWithCertificate {
            host,
            certificate,
        } => {
            format!(
                "tls {stage}: {}{}",
                crate::http::NODE_ALTNAME_MESSAGE_PREFIX,
                crate::tls::tls_altname_reason(host, certificate)
            )
        }
        rusty_tls::record::TlsError::CertificateNameMismatch(_) => {
            format!("tls {stage}: {err}")
        }
        _ => format!("tls {stage}: {}", err.external_message()),
    }
}

fn pool_key(
    host: &str,
    port: u16,
    server_name: Option<&str>,
    insecure: bool,
    ca: Option<&str>,
    default_ca_override: Option<&[String]>,
    protocol_bounds: Option<(u16, u16)>,
    named_group: u16,
    fallback_named_group: Option<u16>,
    default_hrr_profile: bool,
    alpn_protocols: Option<&[Vec<u8>]>,
    excluded_cipher_suite_mask: u8,
) -> PoolKey {
    use std::hash::{Hash, Hasher};
    let (mode, ca_hash) = match (insecure, ca, default_ca_override) {
        (true, _, _) => (1u8, 0u64),
        (false, Some(pem), _) => {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            pem.hash(&mut h);
            (2u8, h.finish())
        }
        (false, None, Some(pems)) => {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            pems.hash(&mut h);
            (3u8, h.finish())
        }
        (false, None, None) => (0u8, 0u64),
    };
    (
        host.to_string(),
        port,
        server_name.unwrap_or(host).to_string(),
        mode,
        ca_hash,
        protocol_bounds,
        named_group,
        fallback_named_group,
        default_hrr_profile,
        alpn_protocols.map(|protocols| protocols.to_vec()),
        excluded_cipher_suite_mask,
    )
}

fn session_pool() -> &'static Mutex<IdlePool> {
    static POOL: OnceLock<Mutex<IdlePool>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

fn plain_session_pool() -> &'static Mutex<PlainIdlePool> {
    static POOL: OnceLock<Mutex<PlainIdlePool>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tls13_resumption_pool() -> &'static Mutex<Tls13ResumptionPool> {
    static POOL: OnceLock<Mutex<Tls13ResumptionPool>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(Tls13ResumptionPool::default()))
}

fn unix_time_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn remember_tls13_ticket(
    key: &PoolKey,
    cache_scope: u32,
    cache_capacity: usize,
    server_name: &str,
    session: &TlsSession<TcpTlsTransport>,
) {
    if cache_capacity == 0 {
        return;
    }
    let Ok(Some(ticket)) = session.tls13_stored_ticket(unix_time_millis()) else {
        return;
    };
    let Some(encoded) = ticket.encode_for_host(server_name) else {
        return;
    };
    if let Ok(mut pool) = tls13_resumption_pool().lock() {
        let ticket_key = (key.clone(), cache_scope);
        pool.tickets.insert(ticket_key.clone(), encoded.into());
        pool.least_recently_used
            .retain(|entry| entry != &ticket_key);
        pool.least_recently_used.push_back(ticket_key);
        while pool
            .least_recently_used
            .iter()
            .filter(|(_, scope)| *scope == cache_scope)
            .count()
            > cache_capacity
        {
            let Some(position) = pool
                .least_recently_used
                .iter()
                .position(|(_, scope)| *scope == cache_scope)
            else {
                break;
            };
            if let Some(evicted) = pool.least_recently_used.remove(position) {
                pool.tickets.remove(&evicted);
            }
        }
    }
}

fn tls13_ticket_offer(key: &PoolKey, cache_scope: u32, server_name: &str) -> Tls12TicketOffer {
    let ticket_key = (key.clone(), cache_scope);
    let Ok(mut pool) = tls13_resumption_pool().lock() else {
        return Tls12TicketOffer::Lookup;
    };
    let Some(encoded) = pool.tickets.get(&ticket_key).cloned() else {
        return Tls12TicketOffer::Lookup;
    };
    pool.least_recently_used
        .retain(|entry| entry != &ticket_key);
    pool.least_recently_used.push_back(ticket_key);
    match rusty_tls::handshake::Tls13StoredTicket::decode_for_host(server_name, &encoded) {
        Ok(ticket) => Tls12TicketOffer::Tls13Explicit(ticket),
        Err(_) => Tls12TicketOffer::Lookup,
    }
}

fn take_pooled(key: &PoolKey, scope: u32, fifo: bool) -> Option<TlsSession<TcpTlsTransport>> {
    let mut pool = session_pool().lock().ok()?;
    pool.get_mut(&(key.clone(), scope)).and_then(|idle| {
        if fifo && !idle.is_empty() {
            Some(idle.remove(0))
        } else {
            idle.pop()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_key_partitions_exact_alpn_offer_order() {
        let common = |alpn: Option<&[Vec<u8>]>| {
            pool_key(
                "example.test",
                443,
                Some("example.test"),
                false,
                None,
                None,
                Some((0x0304, 0x0304)),
                rusty_tls::client::GROUP_X25519,
                Some(rusty_tls::client::GROUP_SECP256R1),
                false,
                alpn,
                0,
            )
        };
        let h2_http1 = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        let http1_h2 = vec![b"http/1.1".to_vec(), b"h2".to_vec()];
        assert_ne!(common(Some(&h2_http1)), common(Some(&http1_h2)));
        assert_ne!(common(Some(&h2_http1)), common(None));
        assert_eq!(common(Some(&h2_http1)), common(Some(&h2_http1)));
    }
}

fn return_pooled(
    key: &PoolKey,
    scope: u32,
    max_idle_per_host: usize,
    max_total_idle: usize,
    session: TlsSession<TcpTlsTransport>,
) {
    if let Ok(mut pool) = session_pool().lock() {
        while pool
            .iter()
            .filter(|((_, entry_scope), _)| *entry_scope == scope)
            .map(|(_, idle)| idle.len())
            .sum::<usize>()
            >= max_total_idle
        {
            let Some(evicted) = pool
                .iter()
                .find(|((entry_key, entry_scope), idle)| *entry_scope == scope && !idle.is_empty())
                .map(|((entry_key, entry_scope), _)| (entry_key.clone(), *entry_scope))
            else {
                break;
            };
            let remove = {
                let idle = pool.get_mut(&evicted).expect("pooled entry exists");
                idle.pop();
                idle.is_empty()
            };
            if remove {
                pool.remove(&evicted);
            }
        }
        let idle = pool.entry((key.clone(), scope)).or_default();
        if idle.len() < max_idle_per_host {
            idle.push(session);
        }

    }
}

fn take_plain_pooled(addr: &str, scope: u32, socket_id: u32) -> Option<u64> {
    let mut pool = plain_session_pool().lock().ok()?;
    pool.get_mut(&(addr.to_string(), scope, socket_id))
        .and_then(Vec::pop)
}

fn return_plain_pooled(
    addr: String,
    scope: u32,
    socket_id: u32,
    max_idle_per_host: usize,
    max_total_idle: usize,
    id: u64,
) -> bool {
    let mut close = Some(id);
    if let Ok(mut pool) = plain_session_pool().lock() {
        while pool
            .iter()
            .filter(|((_, entry_scope, _), _)| *entry_scope == scope)
            .map(|(_, idle)| idle.len())
            .sum::<usize>()
            >= max_total_idle
        {
            let Some(evicted) = pool
                .iter()
                .find(|((_, entry_scope, _), idle)| *entry_scope == scope && !idle.is_empty())
                .map(|((entry_addr, entry_scope, entry_socket), _)| {
                    (entry_addr.clone(), *entry_scope, *entry_socket)
                })
            else {
                break;
            };
            let (evicted_id, remove) = {
                let idle = pool.get_mut(&evicted).expect("pooled entry exists");
                let evicted_id = idle.pop();
                (evicted_id, idle.is_empty())
            };
            if remove {
                pool.remove(&evicted);
            }
            if let Some(evicted_id) = evicted_id {
                let _ = rusty_sockets::handle_close(evicted_id);
            }
        }
        let idle = pool.entry((addr, scope, socket_id)).or_default();
        if idle.len() < max_idle_per_host {
            idle.push(id);
            close = None;
        }
    }
    if let Some(id) = close {
        let _ = rusty_sockets::handle_close(id);
        false
    } else {
        true
    }
}

pub fn discard_idle_sessions_for_scope(scope: u32) {
    if let Ok(mut pool) = session_pool().lock() {
        pool.retain(|(_, entry_scope), _| *entry_scope != scope);
    }
    if let Ok(mut pool) = plain_session_pool().lock() {
        let retained = std::mem::take(&mut *pool);
        let (kept, removed): (PlainIdlePool, PlainIdlePool) = retained
            .into_iter()
            .partition(|((_, entry_scope, _), _)| *entry_scope != scope);
        *pool = kept;
        let ids = removed.into_values().flatten().collect::<Vec<_>>();
        for id in ids {
            let _ = rusty_sockets::handle_close(id);
        }
    }
}

pub fn discard_plain_idle_stream(id: u64) {
    if let Ok(mut pool) = plain_session_pool().lock() {
        for idle in pool.values_mut() {
            idle.retain(|candidate| *candidate != id);
        }
        pool.retain(|_, idle| !idle.is_empty());
    }
    let _ = rusty_sockets::handle_close(id);
}

pub fn idle_session_count(scope: u32) -> usize {
    let tls = session_pool()
        .lock()
        .map(|pool| {
            pool.iter()
                .filter(|((_, entry_scope), _)| *entry_scope == scope)
                .map(|(_, sessions)| sessions.len())
                .sum()
        })
        .unwrap_or(0);
    let plain = plain_session_pool()
        .lock()
        .map(|pool| {
            pool.iter()
                .filter(|((_, entry_scope, _), _)| *entry_scope == scope)
                .map(|(_, sessions)| sessions.len())
                .sum::<usize>()
        })
        .unwrap_or(0);
    tls + plain
}

fn default_trust(
    default_ca_override: Option<&[String]>,
) -> Result<rusty_tls::store::TrustStore, String> {
    crate::tls::default_trust_store_from_override(default_ca_override)
        .map_err(|e| format!("trust store: {e:?}"))
}

fn tls_exchange(
    session: &mut TlsSession<TcpTlsTransport>,
    req: &[u8],
) -> Result<(ParsedResponse, bool), String> {
    session
        .send_application_data(req)
        .map_err(|e| tls_public_error("write", &e))?;
    let mut wire = Vec::new();
    let mut body = Vec::new();
    let mut guard = 0;
    loop {
        guard += 1;
        if guard > 100_000 {
            break;
        }
        match session.receive_application_data(&mut wire) {
            Ok(chunk) => {
                body.extend_from_slice(&chunk);
                if let Ok(resp) = rusty_http_codec::parse_response(&body) {
                    if resp.status >= 100 {
                        return Ok((resp, true));
                    }
                }
            }
            Err(_) => break,
        }
    }
    rusty_http_codec::parse_response(&body)
        .map(|r| (r, false))
        .map_err(|e| format!("parse: {e:?}"))
}

fn server_says_close(resp: &ParsedResponse) -> bool {
    resp.headers.iter().any(|(n, v)| {
        n.eq_ignore_ascii_case("connection") && v.to_ascii_lowercase().contains("close")
    })
}

thread_local! {

    static DIAL_OPTIONS: std::cell::Cell<Option<(Option<std::net::IpAddr>, Option<u16>)>> =
        const { std::cell::Cell::new(None) };
}

pub fn with_dial_options<R>(
    local_bind: Option<(Option<std::net::IpAddr>, Option<u16>)>,
    max_header_bytes: Option<usize>,
    f: impl FnOnce() -> R,
) -> R {
    let previous = DIAL_OPTIONS.with(|cell| cell.replace(local_bind));
    let previous_limit = MAX_HEADER_BYTES.with(|cell| cell.replace(max_header_bytes));
    let out = f();
    DIAL_OPTIONS.with(|cell| cell.set(previous));
    MAX_HEADER_BYTES.with(|cell| cell.set(previous_limit));
    out
}

thread_local! {

    static MAX_HEADER_BYTES: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

fn response_decoder() -> rusty_http_codec::ResponseDecoder {
    let mut decoder = rusty_http_codec::ResponseDecoder::new();
    if let Some(limit) = MAX_HEADER_BYTES.with(|cell| cell.get()) {
        decoder.set_max_header_bytes(limit);
    }
    decoder
}

fn dial_options() -> Option<(Option<std::net::IpAddr>, Option<u16>)> {
    DIAL_OPTIONS.with(|cell| cell.get())
}

fn tls_config(insecure: bool, excluded_cipher_suite_mask: u8) -> TlsClientConfig {
    let mut config = if insecure {
        TlsClientConfig::insecure_no_verify()
    } else {
        TlsClientConfig::secure()
    };
    config.local_bind = dial_options();
    config.with_excluded_cipher_suite_mask(excluded_cipher_suite_mask)
}

fn tls_round_trip(
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
) -> Result<ParsedResponse, String> {

    let key = pool_key(
        host,
        port,
        None,
        insecure,
        ca,
        None,
        None,
        rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
        Some(rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK),
        true,
        None,
        0,
    );
    if let Some(mut session) = take_pooled(&key, 0, false) {
        if let Ok((resp, framed)) = tls_exchange(&mut session, req) {
            if framed && !server_says_close(&resp) {
                return_pooled(&key, 0, MAX_IDLE_PER_HOST, usize::MAX, session);
            }
            return Ok(resp);
        }
    }

    let (resp, framed, session) = match ca {
        Some(ca_pem) => {

            let mut t = rusty_tls::store::TrustStore::new();
            t.add_pem_bundle(ca_pem)
                .map_err(|e| format!("ca parse: {e:?}"))?;
            let mut session =
                rusty_tls::driver::tls_connect_with_config(host, port, &t, tls_config(insecure, 0))
                    .map_err(|e| tls_public_error("connect", &e))?;
            let (resp, framed) = tls_exchange(&mut session, req)?;
            (resp, framed, session)
        }
        None => {
            let trust;
            let trust_ref = if insecure {

                trust = default_trust(None).unwrap_or_else(|_| rusty_tls::store::TrustStore::new());
                &trust
            } else {
                trust = default_trust(None)?;
                &trust
            };
            let mut session = rusty_tls::driver::tls_connect_with_config(
                host,
                port,
                trust_ref,
                tls_config(insecure, 0),
            )
            .map_err(|e| tls_public_error("connect", &e))?;
            let (resp, framed) = tls_exchange(&mut session, req)?;
            (resp, framed, session)
        }
    };
    if framed && !server_says_close(&resp) {
        return_pooled(&key, 0, MAX_IDLE_PER_HOST, usize::MAX, session);
    }
    Ok(resp)
}

pub use rusty_http_codec::{BodyFraming, ResponseHead};
use std::sync::atomic::{AtomicBool, Ordering};

pub const TRUNCATED_RESPONSE_BODY: &str = "__cruft_http_truncated_response_body";

pub struct StreamingResponse {

    pub keylog: Vec<String>,
    pub head: ResponseHead,
    pub selected_alpn: Option<String>,
    pub session_material: Option<Vec<u8>>,
    pub tls12: Option<bool>,
    pub session_reused: Option<bool>,
    pub cipher_suite: Option<u16>,
    pub selected_group: Option<u16>,
    pub local_finished: Option<Vec<u8>>,
    pub peer_finished: Option<Vec<u8>>,
    pub peer_certificate: Option<rusty_x509::Certificate>,

    pub peer_verification_error: Option<&'static str>,

    pub peer_addr: Option<std::net::SocketAddr>,

    tls13_session_materials: Vec<Vec<u8>>,

    plain_idle_stream: Option<u64>,
    dec: rusty_http_codec::ResponseDecoder,
    src: BodySource,
}

impl StreamingResponse {

    pub fn take_informational(&mut self) -> Vec<rusty_http_codec::ResponseHead> {
        self.dec.take_informational()
    }
}

enum BodySource {
    Plain {

        id: u64,
        addr: String,

        framed: bool,
        reuse: bool,
        scope: u32,
        socket_id: u32,
        max_idle_per_host: usize,
        max_total_idle: usize,
    },
    Tls {

        session: Option<TlsSession<TcpTlsTransport>>,
        wire: Vec<u8>,
        key: PoolKey,

        framed: bool,

        cache_tls13_ticket: bool,

        tls13_cache_scope: u32,

        tls13_cache_capacity: usize,
        max_idle_per_host: usize,
        max_total_idle: usize,
        idle_reuse_fifo: bool,
    },

    Done,
}

impl StreamingResponse {
    pub fn take_plain_idle_stream(&mut self) -> Option<u64> {
        self.plain_idle_stream.take()
    }

    pub fn take_tls13_session_materials(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.tls13_session_materials)
    }

    pub fn take_plain_upgrade_stream(&mut self) -> Option<u64> {
        if self.head.status != 101 {
            return None;
        }
        let mut src = BodySource::Done;
        std::mem::swap(&mut self.src, &mut src);
        match src {
            BodySource::Plain { id, .. } => Some(id),
            other => {
                self.src = other;
                None
            }
        }
    }

    pub fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.next_chunk_cancelled(None)
    }

    pub fn trailers(&self) -> Vec<(String, String)> {
        self.dec.trailers().to_vec()
    }

    pub fn next_chunk_cancelled(
        &mut self,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<Vec<u8>>, String> {
        loop {
            if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
                self.release();
                return Err("aborted".into());
            }
            let chunk = match self.dec.read_body() {
                Ok(chunk) => chunk,
                Err(error) => {
                    let detail = format!("{error:?}");
                    if detail.contains("connection closed") {
                        return Err(TRUNCATED_RESPONSE_BODY.into());
                    }
                    return Err(format!("parse: {detail}"));
                }
            };
            if !chunk.is_empty() {
                return Ok(Some(chunk));
            }
            if self.dec.is_complete() {
                if rusty_http_codec::ResponseDecoder::validate_start_prefix(
                    self.dec.unconsumed_bytes(),
                )
                .is_err()
                {
                    self.release();
                    return Err(INVALID_RESPONSE_START.into());
                }
                if http_client_read_trace_enabled() {
                    eprintln!("[http-client-body-complete]");
                }
                self.release();
                return Ok(None);
            }
            match &mut self.src {
                BodySource::Done => return Ok(None),
                BodySource::Plain { id, .. } => {
                    let raw = match cancel {
                        Some(cancel) => loop {
                            if cancel.load(Ordering::SeqCst) {
                                let _ = rusty_sockets::handle_close(*id);
                                return Err("aborted".into());
                            }
                            match rusty_sockets::stream_try_read(*id, 65536)
                                .map_err(|e| format!("read: {e:?}"))?
                            {
                                Some(bytes) => break bytes,
                                None => std::thread::sleep(std::time::Duration::from_millis(1)),
                            }
                        },
                        None => rusty_sockets::stream_read(*id, 65536)
                            .map_err(|e| format!("read: {e:?}"))?,
                    };
                    if raw.is_empty() {
                        if http_client_read_trace_enabled() {
                            eprintln!("[http-client-body-eof] stream_id={id}");
                        }
                        self.dec.close();
                    } else {
                        if http_client_read_trace_enabled() {
                            eprintln!("[http-client-body-read] stream_id={id} bytes={}", raw.len());
                        }
                        self.dec.push(&raw);
                    }
                }
                BodySource::Tls { session, wire, .. } => {
                    let s = match session.as_mut() {
                        Some(s) => s,
                        None => {
                            self.dec.close();
                            continue;
                        }
                    };
                    match s.receive_application_data(wire) {
                        Ok(c) => self.dec.push(&c),
                        Err(_) => self.dec.close(),
                    }
                }
            }
        }
    }

    pub fn read_to_end(&mut self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        while let Some(c) = self.next_chunk()? {
            out.extend_from_slice(&c);
        }
        Ok(out)
    }

    fn release(&mut self) {
        match &mut self.src {
            BodySource::Plain {
                id,
                addr,
                framed,
                reuse,
                scope,
                socket_id,
                max_idle_per_host,
                max_total_idle,
                ..
            } => {
                if *framed && *reuse && !head_says_close(&self.head) {
                    if return_plain_pooled(
                        addr.clone(),
                        *scope,
                        *socket_id,
                        *max_idle_per_host,
                        *max_total_idle,
                        *id,
                    ) {
                        if http_client_read_trace_enabled() {
                            eprintln!("[http-client-release] stream_id={id} pooled=true");
                        }
                        self.plain_idle_stream = Some(*id);
                    }
                } else {
                    if http_client_read_trace_enabled() {
                        eprintln!("[http-client-release] stream_id={id} pooled=false");
                    }
                    let _ = rusty_sockets::handle_close(*id);
                }
            }
            BodySource::Tls {
                session,
                key,
                framed,
                wire,
                cache_tls13_ticket,
                tls13_cache_scope,
                tls13_cache_capacity,
                max_idle_per_host,
                max_total_idle,
                ..
            } => {
                if let Some(mut s) = session.take() {

                    while !wire.is_empty() {
                        if s.receive_application_data(wire).is_err() {
                            break;
                        }
                    }
                    if head_says_close(&self.head) {

                        for _ in 0..16 {
                            if s.receive_application_data(wire).is_err() {
                                break;
                            }
                        }
                    }
                    self.tls13_session_materials
                        .extend(take_tls13_session_materials(&mut s, &key.2));
                    if *cache_tls13_ticket {
                        remember_tls13_ticket(
                            key,
                            *tls13_cache_scope,
                            *tls13_cache_capacity,
                            &key.2,
                            &s,
                        );
                    }
                    if *framed && !head_says_close(&self.head) {
                        return_pooled(
                            key,
                            *tls13_cache_scope,
                            *max_idle_per_host,
                            *max_total_idle,
                            s,
                        );
                    }
                }
            }
            BodySource::Done => {}
        }
        self.src = BodySource::Done;
    }
}

fn head_says_close(head: &ResponseHead) -> bool {
    head.headers.iter().any(|(n, v)| {
        n.eq_ignore_ascii_case("connection") && v.to_ascii_lowercase().contains("close")
    })
}

fn take_tls13_session_materials(
    session: &mut TlsSession<TcpTlsTransport>,
    server_name: &str,
) -> Vec<Vec<u8>> {
    let issued_at = unix_time_millis();
    let mut materials = Vec::new();
    while let Ok(Some(ticket)) = session.take_tls13_stored_ticket(issued_at) {
        if let Some(material) = ticket.encode_for_host(server_name) {
            materials.push(material);
        }
    }
    materials
}

pub fn round_trip_streaming(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
) -> Result<StreamingResponse, String> {
    round_trip_streaming_cancelled(
        scheme,
        host,
        port,
        req,
        insecure,
        ca,
        server_name,
        protocol_bounds,
        None,
    )
}

pub fn round_trip_streaming_with_identity_gate(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
    identity_gate: Option<&dyn Fn(Option<rusty_x509::Certificate>) -> Result<(), String>>,
    alpn_protocols: Option<Vec<Vec<u8>>>,
    named_group: u16,
    fallback_named_group: Option<u16>,
    default_hrr_profile: bool,
    cache_tls13_ticket: bool,
    tls13_cache_scope: u32,
    tls13_cache_capacity: usize,
    max_idle_per_host: usize,
    max_total_idle: usize,
    idle_reuse_fifo: bool,
    http_agent_scope: u32,
    http_keep_alive: bool,
    http_agent_socket_id: u32,
) -> Result<StreamingResponse, String> {
    round_trip_streaming_with_identity_gate_and_default_ca_override(
        scheme,
        host,
        port,
        req,
        insecure,
        ca,
        server_name,
        protocol_bounds,
        identity_gate,
        alpn_protocols,
        named_group,
        fallback_named_group,
        default_hrr_profile,
        cache_tls13_ticket,
        tls13_cache_scope,
        tls13_cache_capacity,
        max_idle_per_host,
        max_total_idle,
        idle_reuse_fifo,
        http_agent_scope,
        http_keep_alive,
        http_agent_socket_id,
        0,
        None,
        None,
    )
}

pub fn round_trip_streaming_with_identity_gate_and_default_ca_override(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
    identity_gate: Option<&dyn Fn(Option<rusty_x509::Certificate>) -> Result<(), String>>,
    alpn_protocols: Option<Vec<Vec<u8>>>,
    named_group: u16,
    fallback_named_group: Option<u16>,
    default_hrr_profile: bool,
    cache_tls13_ticket: bool,
    tls13_cache_scope: u32,
    tls13_cache_capacity: usize,
    max_idle_per_host: usize,
    max_total_idle: usize,
    idle_reuse_fifo: bool,
    http_agent_scope: u32,
    http_keep_alive: bool,
    http_agent_socket_id: u32,
    excluded_cipher_suite_mask: u8,
    default_ca_override: Option<&[String]>,
    cancel: Option<&AtomicBool>,
) -> Result<StreamingResponse, String> {
    if scheme == "https" {
        tls_round_trip_streaming_with_identity_gate(
            host,
            port,
            req,
            insecure,
            ca,
            server_name,
            protocol_bounds,
            identity_gate,
            alpn_protocols,
            named_group,
            fallback_named_group,
            default_hrr_profile,
            cache_tls13_ticket,
            tls13_cache_scope,
            tls13_cache_capacity,
            max_idle_per_host,
            max_total_idle,
            idle_reuse_fifo,
            default_ca_override,
            cancel,
            excluded_cipher_suite_mask,
        )
    } else if scheme == "unix" {
        plain_round_trip_streaming_cancelled(
            host,
            req,
            cancel,
            None,
            http_agent_scope,
            http_keep_alive,
            http_agent_socket_id,
            max_idle_per_host,
            max_total_idle,
            idle_reuse_fifo,
        )
    } else {
        plain_round_trip_streaming_cancelled(
            &format!("{host}:{port}"),
            req,
            cancel,
            None,
            http_agent_scope,
            http_keep_alive,
            http_agent_socket_id,
            max_idle_per_host,
            max_total_idle,
            idle_reuse_fifo,
        )
    }
}

pub fn round_trip_streaming_cancelled(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
    cancel: Option<&AtomicBool>,
) -> Result<StreamingResponse, String> {
    round_trip_streaming_cancelled_with_connect_timeout(
        scheme,
        host,
        port,
        req,
        insecure,
        ca,
        server_name,
        protocol_bounds,
        cancel,
        None,
    )
}

pub fn round_trip_streaming_cancelled_with_connect_timeout(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
    cancel: Option<&AtomicBool>,
    connect_timeout_ms: Option<u64>,
) -> Result<StreamingResponse, String> {
    round_trip_streaming_cancelled_with_connect_timeout_and_default_ca_override(
        scheme,
        host,
        port,
        req,
        insecure,
        ca,
        server_name,
        protocol_bounds,
        cancel,
        connect_timeout_ms,
        None,
    )
}

pub fn round_trip_streaming_cancelled_with_connect_timeout_and_default_ca_override(
    scheme: &str,
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
    cancel: Option<&AtomicBool>,
    connect_timeout_ms: Option<u64>,
    default_ca_override: Option<&[String]>,
) -> Result<StreamingResponse, String> {
    if scheme == "https" {
        tls_round_trip_streaming_with_identity_gate(
            host,
            port,
            req,
            insecure,
            ca,
            server_name,
            protocol_bounds,
            None,
            None,
            rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
            Some(rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK),
            true,
            true,
            0,
            100,
            MAX_IDLE_PER_HOST,
            usize::MAX,
            false,
            default_ca_override,
            cancel,
            0,
        )
    } else {
        plain_round_trip_streaming_cancelled(
            &format!("{host}:{port}"),
            req,
            cancel,
            connect_timeout_ms,
            0,
            false,
            0,
            MAX_IDLE_PER_HOST,
            usize::MAX,
            false,
        )
    }
}

fn plain_round_trip_streaming_cancelled(
    addr: &str,
    req: &[u8],
    cancel: Option<&AtomicBool>,
    connect_timeout_ms: Option<u64>,
    scope: u32,
    reuse: bool,
    socket_id: u32,
    max_idle_per_host: usize,
    max_total_idle: usize,
    idle_reuse_fifo: bool,
) -> Result<StreamingResponse, String> {
    let id = match take_plain_pooled(addr, scope, socket_id) {
        Some(id) => id,
        None if addr.starts_with('/') || !addr.contains(':') => {
            rusty_sockets::stream_connect_unix(addr).map_err(|e| format!("connect: {e:?}"))?
        }
        None => {
            let (local_ip, local_port) = dial_options().unwrap_or((None, None));
            let local_ip = local_ip.map(|ip| ip.to_string());
            rusty_sockets::stream_connect_options(
                addr,
                local_ip.as_deref(),
                local_port,
                connect_timeout_ms,
            )
            .map_err(|e| format!("connect: {e:?}"))?
        }
    };
    if http_client_read_trace_enabled() {
        eprintln!("[http-client-connect] addr={addr} stream_id={id}");
    }
    if let Err(e) = rusty_sockets::stream_write_all(id, req) {
        let _ = rusty_sockets::handle_close(id);
        return Err(format!("write: {e:?}"));
    }
    if http_client_read_trace_enabled() {
        eprintln!("[http-client-write] stream_id={id} bytes={}", req.len());
    }
    if cancel.is_some() {
        let _ = rusty_sockets::stream_set_nonblocking(id, true);
    }
    let mut dec = response_decoder();
    loop {
        if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
            let _ = rusty_sockets::handle_close(id);
            return Err("aborted".into());
        }
        if let Some(head) = dec.head().map_err(|e| format!("parse: {e:?}"))? {
            let head = head.clone();
            let framed = !matches!(
                dec.framing().map_err(|e| format!("parse: {e:?}"))?,
                Some(BodyFraming::Eof)
            );
            if http_client_read_trace_enabled() {
                eprintln!(
                    "[http-client-head] stream_id={id} status={} framed={framed} reuse={reuse} socket_id={socket_id}",
                    head.status
                );
            }
            return Ok(StreamingResponse {
                keylog: Vec::new(),
                head,
                selected_alpn: None,
                session_material: None,
                tls12: None,
                session_reused: None,
                cipher_suite: None,
                selected_group: None,
                local_finished: None,
                peer_finished: None,
                peer_certificate: None,
                peer_verification_error: None,
                peer_addr: None,
                tls13_session_materials: Vec::new(),
                plain_idle_stream: None,
                dec,
                src: BodySource::Plain {
                    id,
                    addr: addr.to_string(),
                    framed,
                    reuse,
                    scope,
                    socket_id,
                    max_idle_per_host,
                    max_total_idle,
                },
            });
        }
        let raw = match cancel {
            Some(_) => match rusty_sockets::stream_try_read(id, 65536)
                .map_err(|e| format!("read: {e:?}"))?
            {
                Some(bytes) => bytes,
                None => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    continue;
                }
            },
            None => rusty_sockets::stream_read(id, 65536).map_err(|e| format!("read: {e:?}"))?,
        };
        if raw.is_empty() {
            if http_client_read_trace_enabled() {
                eprintln!("[http-client-head-eof] stream_id={id}");
            }
            dec.close();

            match dec.head().map_err(|e| format!("parse: {e:?}"))? {
                Some(head) => {
                    let head = head.clone();
                    let framed = !matches!(
                        dec.framing().map_err(|e| format!("parse: {e:?}"))?,
                        Some(BodyFraming::Eof)
                    );
                    return Ok(StreamingResponse {
                        keylog: Vec::new(),
                        head,
                        selected_alpn: None,
                        session_material: None,
                        tls12: None,
                        session_reused: None,
                        cipher_suite: None,
                        selected_group: None,
                        local_finished: None,
                        peer_finished: None,
                        peer_certificate: None,
                        peer_verification_error: None,
                        peer_addr: None,
                        tls13_session_materials: Vec::new(),
                        plain_idle_stream: None,
                        dec,
                        src: BodySource::Plain {
                            id,
                            addr: addr.to_string(),
                            framed,
                            reuse,
                            scope,
                            socket_id,
                            max_idle_per_host,
                            max_total_idle,
                        },
                    });
                }
                None => return Err("read: connection closed before response head".into()),
            }
        }
        if http_client_read_trace_enabled() {
            eprintln!("[http-client-head-read] stream_id={id} bytes={}", raw.len());
        }
        if rusty_http_codec::ResponseDecoder::validate_start_prefix(&raw).is_err() {
            let _ = rusty_sockets::handle_close(id);
            return Err(INVALID_RESPONSE_START.into());
        }
        dec.push(&raw);
    }
}

fn tls_head_exchange(
    session: &mut TlsSession<TcpTlsTransport>,
    req: &[u8],
    wire: &mut Vec<u8>,
    cancel: Option<&AtomicBool>,
) -> Result<(rusty_http_codec::ResponseDecoder, ResponseHead, bool), String> {
    session
        .send_application_data(req)
        .map_err(|e| tls_public_error("write", &e))?;
    if cancel.is_some() {
        let _ = session.transport.set_nonblocking(true);
    }
    let mut dec = response_decoder();
    let mut guard = 0;
    loop {
        if let Some(head) = dec.head().map_err(|e| format!("parse: {e:?}"))? {
            let head = head.clone();
            let framed = !matches!(
                dec.framing().map_err(|e| format!("parse: {e:?}"))?,
                Some(BodyFraming::Eof)
            );
            if cancel.is_some() {
                let _ = session.transport.set_nonblocking(false);
            }
            return Ok((dec, head, framed));
        }
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err("aborted".into());
        }
        match session.receive_application_data(wire) {
            Ok(chunk) => {
                guard += 1;
                if guard > 100_000 {
                    return Err("tls read: head never completed".into());
                }
                dec.push(&chunk)
            }
            Err(rusty_tls::record::TlsError::WouldBlock) if cancel.is_some() => {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(e) => return Err(tls_public_error("read", &e)),
        }
    }
}

fn tls_round_trip_streaming(
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
) -> Result<StreamingResponse, String> {
    tls_round_trip_streaming_with_identity_gate(
        host,
        port,
        req,
        insecure,
        ca,
        server_name,
        protocol_bounds,
        None,
        None,
        rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
        Some(rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK),
        true,
        true,
        0,
        100,
        MAX_IDLE_PER_HOST,
        usize::MAX,
        false,
        None,
        None,
        0,
    )
}

fn tls_round_trip_streaming_with_identity_gate(
    host: &str,
    port: u16,
    req: &[u8],
    insecure: bool,
    ca: Option<&str>,
    server_name: Option<&str>,
    protocol_bounds: Option<(u16, u16)>,
    identity_gate: Option<&dyn Fn(Option<rusty_x509::Certificate>) -> Result<(), String>>,
    alpn_protocols: Option<Vec<Vec<u8>>>,
    named_group: u16,
    fallback_named_group: Option<u16>,
    default_hrr_profile: bool,
    cache_tls13_ticket: bool,
    tls13_cache_scope: u32,
    tls13_cache_capacity: usize,
    max_idle_per_host: usize,
    max_total_idle: usize,
    idle_reuse_fifo: bool,
    default_ca_override: Option<&[String]>,
    cancel: Option<&AtomicBool>,
    excluded_cipher_suite_mask: u8,
) -> Result<StreamingResponse, String> {
    let server_name = server_name.unwrap_or(host);
    let key = pool_key(
        host,
        port,
        Some(server_name),
        insecure,
        ca,
        default_ca_override,
        protocol_bounds,
        named_group,
        fallback_named_group,
        default_hrr_profile,
        alpn_protocols.as_deref(),
        excluded_cipher_suite_mask,
    );
    if identity_gate.is_none() {
        if let Some(mut session) = take_pooled(&key, tls13_cache_scope, idle_reuse_fifo) {
            let mut wire = Vec::new();
            if let Ok((dec, head, framed)) = tls_head_exchange(&mut session, req, &mut wire, cancel)
            {
                let tls13_session_materials = take_tls13_session_materials(&mut session, &key.2);
                return Ok(StreamingResponse {
                    keylog: session.keylog.clone(),
                    head,
                    selected_alpn: session
                        .selected_alpn
                        .as_ref()
                        .map(|alpn| String::from_utf8_lossy(alpn).to_string()),
                    session_material: crate::tls::tls_session_material_bytes(
                        session.tls12,
                        session.cipher_suite,
                        session.local_finished.as_deref(),
                        session.peer_finished.as_deref(),
                    ),
                    tls12: Some(session.tls12),
                    session_reused: Some(session.session_reused),
                    cipher_suite: Some(session.cipher_suite),
                    selected_group: Some(session.selected_group),
                    local_finished: session.local_finished.clone(),
                    peer_finished: session.peer_finished.clone(),
                    peer_certificate: session.peer_certificate.clone(),
                    peer_verification_error: session
                        .peer_verification_error
                        .as_ref()
                        .map(crate::tls::tls_verification_error_code),
                    peer_addr: match &session.transport {
                        TcpTlsTransport::Tcp(stream) => stream.peer_addr().ok(),
                        _ => None,
                    },
                    tls13_session_materials,
                    plain_idle_stream: None,
                    dec,
                    src: BodySource::Tls {
                        session: Some(session),
                        wire,
                        key,
                        framed,
                        cache_tls13_ticket,
                        tls13_cache_scope,
                        tls13_cache_capacity,
                        max_idle_per_host,
                        max_total_idle,
                        idle_reuse_fifo,
                    },
                });
            }

        }
    }

    let alpn_refs = alpn_protocols
        .as_ref()
        .map(|protocols| protocols.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let alpn_ref = alpn_refs.as_deref();
    let mut session = match ca {
        Some(ca_pem) => {
            let mut t = rusty_tls::store::TrustStore::new();
            t.add_pem_bundle(ca_pem)
                .map_err(|e| format!("ca parse: {e:?}"))?;
            let mut config = tls_config(insecure, excluded_cipher_suite_mask);
            config = config.with_named_group_fallback(
                named_group,
                fallback_named_group.unwrap_or(named_group),
            );
            if default_hrr_profile {
                config =
                    config.with_advertised_groups(rusty_tls::driver::DEFAULT_ADVERTISED_GROUPS);
            }
            if identity_gate.is_some() && !insecure {
                config = config.without_hostname_validation();
            }
            if let Some((min, max)) = protocol_bounds {
                config = config.with_protocol_bounds(min, max);
            }
            rusty_tls::driver::tls_connect_with_server_name_alpn_config_and_ticket(
                host,
                port,
                server_name,
                &t,
                alpn_ref,
                config,
                if cache_tls13_ticket {
                    tls13_ticket_offer(&key, tls13_cache_scope, server_name)
                } else {
                    Tls12TicketOffer::Disabled
                },
            )
            .map_err(|e| tls_public_error("connect", &e))?
        }
        None => {
            let trust;
            let trust_ref = if insecure {
                trust = default_trust(default_ca_override)
                    .unwrap_or_else(|_| rusty_tls::store::TrustStore::new());
                &trust
            } else {
                trust = default_trust(default_ca_override)?;
                &trust
            };
            let mut config = tls_config(insecure, excluded_cipher_suite_mask);
            config = config.with_named_group_fallback(
                named_group,
                fallback_named_group.unwrap_or(named_group),
            );
            if default_hrr_profile {
                config =
                    config.with_advertised_groups(rusty_tls::driver::DEFAULT_ADVERTISED_GROUPS);
            }
            if identity_gate.is_some() && !insecure {
                config = config.without_hostname_validation();
            }
            if let Some((min, max)) = protocol_bounds {
                config = config.with_protocol_bounds(min, max);
            }
            rusty_tls::driver::tls_connect_with_server_name_alpn_config_and_ticket(
                host,
                port,
                server_name,
                trust_ref,
                alpn_ref,
                config,
                if cache_tls13_ticket {
                    tls13_ticket_offer(&key, tls13_cache_scope, server_name)
                } else {
                    Tls12TicketOffer::Disabled
                },
            )
            .map_err(|e| tls_public_error("connect", &e))?
        }
    };
    if let Some(gate) = identity_gate {
        gate(session.peer_certificate.clone())?;
    }
    let mut wire = Vec::new();
    let (dec, head, framed) = tls_head_exchange(&mut session, req, &mut wire, cancel)?;
    if cache_tls13_ticket {
        remember_tls13_ticket(
            &key,
            tls13_cache_scope,
            tls13_cache_capacity,
            server_name,
            &session,
        );
    }
    let tls13_session_materials = take_tls13_session_materials(&mut session, server_name);
    Ok(StreamingResponse {
        keylog: std::mem::take(&mut session.keylog),
        head,
        selected_alpn: session
            .selected_alpn
            .as_ref()
            .map(|alpn| String::from_utf8_lossy(alpn).to_string()),
        session_material: crate::tls::tls_session_material_bytes(
            session.tls12,
            session.cipher_suite,
            session.local_finished.as_deref(),
            session.peer_finished.as_deref(),
        ),
        tls12: Some(session.tls12),
        session_reused: Some(session.session_reused),
        cipher_suite: Some(session.cipher_suite),
        selected_group: Some(session.selected_group),
        local_finished: session.local_finished.clone(),
        peer_finished: session.peer_finished.clone(),
        peer_certificate: session.peer_certificate.clone(),
        peer_verification_error: session
            .peer_verification_error
            .as_ref()
            .map(crate::tls::tls_verification_error_code),
        peer_addr: match &session.transport {
            TcpTlsTransport::Tcp(stream) => stream.peer_addr().ok(),
            _ => None,
        },
        tls13_session_materials,
        plain_idle_stream: None,
        dec,
        src: BodySource::Tls {
            session: Some(session),
            wire,
            key,
            framed,
            cache_tls13_ticket,
            tls13_cache_scope,
            tls13_cache_capacity,
            max_idle_per_host,
            max_total_idle,
            idle_reuse_fifo,
        },
    })
}
