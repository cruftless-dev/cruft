
use crate::client::*;
use crate::handshake::*;
use crate::record::{
    check_record_sequence, decode_record, encode_record, ContentType, ProtocolVersion, TlsError,
    TlsRecord, MAX_CIPHERTEXT_LEN,
};
use crate::store::*;

use rusty_x509::{Certificate as X509Cert, PublicKey, SubjectPublicKeyInfo};

pub(crate) fn volatile_wipe_secret_bytes(bytes: &mut [u8]) {
    for byte in bytes {
        unsafe { std::ptr::write_volatile(byte, 0) }
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

const MAX_POST_HANDSHAKE_MESSAGE_LEN: usize =
    4 + 4 + 4 + 1 + (u8::MAX as usize) + 2 + (u16::MAX as usize) + 2 + (u16::MAX as usize);
const MAX_TLS13_POST_HANDSHAKE_TICKETS: usize = 2;

const MAX_HANDSHAKE_MESSAGE_LEN: usize = 4 + ((1 << 24) - 1);

#[derive(Clone, PartialEq, Eq)]
pub struct TlsSecret(Vec<u8>);

impl TlsSecret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn wipe(&mut self) {
        volatile_wipe_secret_bytes(&mut self.0);
    }
}

impl AsRef<[u8]> for TlsSecret {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl std::ops::Deref for TlsSecret {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<Vec<u8>> for TlsSecret {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes)
    }
}

impl Drop for TlsSecret {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl std::fmt::Debug for TlsSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("TlsSecret").field(&"[redacted]").finish()
    }
}

pub enum TcpTlsTransport {
    Tcp(std::net::TcpStream),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),

    Channel(ChannelTransport),
}

pub struct ChannelTransport {
    outbound: std::sync::mpsc::Sender<Vec<u8>>,
    inbound: std::sync::Mutex<ChannelInbound>,
}

struct ChannelInbound {
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
    nonblocking: bool,
    read_timeout: Option<std::time::Duration>,
    eof: bool,
}

pub struct ChannelPeer {
    pub to_tls: std::sync::mpsc::Sender<Vec<u8>>,
    pub from_tls: std::sync::mpsc::Receiver<Vec<u8>>,
}

impl TcpTlsTransport {
    pub fn from_tcp(stream: std::net::TcpStream) -> Self {
        Self::Tcp(stream)
    }

    pub fn channel_pair() -> (Self, ChannelPeer) {
        let (to_tls, rx) = std::sync::mpsc::channel();
        let (outbound, from_tls) = std::sync::mpsc::channel();
        (
            Self::Channel(ChannelTransport {
                outbound,
                inbound: std::sync::Mutex::new(ChannelInbound {
                    rx,
                    nonblocking: false,
                    read_timeout: None,
                    eof: false,
                }),
            }),
            ChannelPeer { to_tls, from_tls },
        )
    }

    fn channel_read(channel: &ChannelTransport, buf: &mut Vec<u8>) -> Result<usize, TlsError> {
        let mut inbound = channel
            .inbound
            .lock()
            .map_err(|_| TlsError::SignatureFail("transport read: channel poisoned".into()))?;
        if inbound.eof {
            return Err(TlsError::UnexpectedEnd);
        }
        let chunk = if inbound.nonblocking {
            match inbound.rx.try_recv() {
                Ok(chunk) => chunk,
                Err(std::sync::mpsc::TryRecvError::Empty) => return Err(TlsError::WouldBlock),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Vec::new(),
            }
        } else {
            let received = match inbound.read_timeout {
                Some(timeout) => inbound
                    .rx
                    .recv_timeout(timeout)
                    .map_err(|error| match error {
                        std::sync::mpsc::RecvTimeoutError::Timeout => {
                            TlsError::SignatureFail("transport read: timed out".into())
                        }
                        std::sync::mpsc::RecvTimeoutError::Disconnected => TlsError::UnexpectedEnd,
                    }),
                None => inbound.rx.recv().map_err(|_| TlsError::UnexpectedEnd),
            };
            match received {
                Ok(chunk) => chunk,
                Err(TlsError::UnexpectedEnd) => Vec::new(),
                Err(error) => return Err(error),
            }
        };
        if chunk.is_empty() {
            inbound.eof = true;
            return Err(TlsError::UnexpectedEnd);
        }
        buf.extend_from_slice(&chunk);
        Ok(chunk.len())
    }

    #[cfg(unix)]
    pub fn from_unix(stream: std::os::unix::net::UnixStream) -> Self {
        Self::Unix(stream)
    }
}

impl TlsTransport for TcpTlsTransport {
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), TlsError> {
        use std::io::Write;
        match self {
            Self::Tcp(stream) => stream.write_all(bytes),
            #[cfg(unix)]
            Self::Unix(stream) => stream.write_all(bytes),
            Self::Channel(channel) => {
                if bytes.is_empty() {
                    return Ok(());
                }
                return channel.outbound.send(bytes.to_vec()).map_err(|_| {
                    TlsError::SignatureFail("transport write: channel closed".into())
                });
            }
        }
        .map_err(|e| TlsError::SignatureFail(format!("transport write: {}", e)))
    }
    fn try_write(&mut self, bytes: &[u8]) -> Result<usize, TlsError> {
        use std::io::Write;
        if let Self::Channel(_) = self {
            self.write_all(bytes)?;
            return Ok(bytes.len());
        }
        match match self {
            Self::Tcp(stream) => stream.write(bytes),
            #[cfg(unix)]
            Self::Unix(stream) => stream.write(bytes),
            Self::Channel(_) => unreachable!("channel writes return above"),
        } {
            Ok(n) => Ok(n),
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::Interrupted =>
            {
                Ok(0)
            }
            Err(e) => Err(TlsError::SignatureFail(format!("transport write: {}", e))),
        }
    }
    fn read_some(&mut self, buf: &mut Vec<u8>) -> Result<usize, TlsError> {
        use std::io::Read;
        if let Self::Channel(channel) = self {
            return Self::channel_read(channel, buf);
        }
        let mut tmp = [0u8; 8192];
        let n = match match self {
            Self::Tcp(stream) => stream.read(&mut tmp),
            #[cfg(unix)]
            Self::Unix(stream) => stream.read(&mut tmp),
            Self::Channel(_) => unreachable!("channel reads return above"),
        } {
            Ok(n) => n,

            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                return Err(TlsError::WouldBlock)
            }
            Err(e) => return Err(TlsError::SignatureFail(format!("transport read: {}", e))),
        };
        if n == 0 {
            return Err(TlsError::UnexpectedEnd);
        }
        buf.extend_from_slice(&tmp[..n]);
        Ok(n)
    }
}

impl TcpTlsTransport {
    pub fn apply_blocking_timeouts(&self, config: TlsClientConfig) -> Result<(), TlsError> {
        use std::time::Duration;
        let handshake = Duration::from_millis(config.handshake_timeout_ms);
        let io = Duration::from_millis(config.io_timeout_ms);
        if let Self::Channel(channel) = self {
            if let Ok(mut inbound) = channel.inbound.lock() {
                inbound.read_timeout = Some(handshake);
            }
            let _ = io;
            return Ok(());
        }
        match self {
            Self::Tcp(stream) => stream.set_read_timeout(Some(handshake)),
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_read_timeout(Some(handshake)),
            Self::Channel(_) => unreachable!(),
        }
        .map_err(|e| TlsError::SignatureFail(format!("tls set_read_timeout: {}", e)))?;
        match self {
            Self::Tcp(stream) => stream.set_write_timeout(Some(io)),
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_write_timeout(Some(io)),
            Self::Channel(_) => unreachable!(),
        }
        .map_err(|e| TlsError::SignatureFail(format!("tls set_write_timeout: {}", e)))
    }

    pub fn set_nonblocking(&self, on: bool) -> Result<(), TlsError> {
        match self {
            Self::Tcp(stream) => stream.set_nonblocking(on),
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_nonblocking(on),
            Self::Channel(channel) => {
                if let Ok(mut inbound) = channel.inbound.lock() {
                    inbound.nonblocking = on;
                }
                Ok(())
            }
        }
        .map_err(|e| TlsError::SignatureFail(format!("tls set_nonblocking: {}", e)))
    }

    pub fn try_clone_tcp_for_readiness(&self) -> Result<Option<std::net::TcpStream>, TlsError> {
        match self {
            Self::Tcp(stream) => stream
                .try_clone()
                .map(Some)
                .map_err(|e| TlsError::SignatureFail(format!("tls readiness clone: {}", e))),
            #[cfg(unix)]
            Self::Unix(_) | Self::Channel(_) => Ok(None),
            #[cfg(not(unix))]
            Self::Channel(_) => Ok(None),
        }
    }

    #[cfg(unix)]
    pub fn raw_fd(&self) -> std::os::unix::io::RawFd {
        use std::os::unix::io::AsRawFd;
        match self {
            Self::Tcp(stream) => stream.as_raw_fd(),
            Self::Unix(stream) => stream.as_raw_fd(),

            Self::Channel(_) => -1,
        }
    }

    pub fn tcp_peer_addr(&self) -> Option<std::net::SocketAddr> {
        match self {
            Self::Tcp(stream) => stream.peer_addr().ok(),
            #[cfg(unix)]
            Self::Unix(_) => None,
            Self::Channel(_) => None,
        }
    }

    pub fn tcp_local_addr(&self) -> Option<std::net::SocketAddr> {
        match self {
            Self::Tcp(stream) => stream.local_addr().ok(),
            #[cfg(unix)]
            Self::Unix(_) => None,
            Self::Channel(_) => None,
        }
    }

    pub fn shutdown_write(&self) -> Result<(), TlsError> {
        use std::net::Shutdown;
        match self {
            Self::Tcp(stream) => stream.shutdown(Shutdown::Write),
            #[cfg(unix)]
            Self::Unix(stream) => stream.shutdown(Shutdown::Write),
            Self::Channel(channel) => {

                let _ = channel.outbound.send(Vec::new());
                return Ok(());
            }
        }
        .map_err(|e| TlsError::SignatureFail(format!("tls shutdown write: {e}")))
    }
}

fn read_handshake_record<T: TlsTransport>(
    transport: &mut T,
    accumulator: &mut Vec<u8>,
) -> Result<(TlsRecord, usize), TlsError> {
    loop {
        match decode_record(accumulator) {
            Ok(record) => return Ok(record),
            Err(TlsError::UnexpectedEnd) => {
                transport.read_some(accumulator)?;
            }
            Err(error) => return Err(error),
        }
    }
}

fn take_buffered_record(accumulator: &[u8]) -> Result<Option<(TlsRecord, usize)>, TlsError> {
    match decode_record(accumulator) {
        Ok(record) => Ok(Some(record)),
        Err(TlsError::UnexpectedEnd) => Ok(None),
        Err(error) => Err(error),
    }
}

fn append_handshake_fragment(
    handshake_buffer: &mut Vec<u8>,
    plaintext: &[u8],
) -> Result<(), TlsError> {
    if plaintext.len() > MAX_HANDSHAKE_MESSAGE_LEN.saturating_sub(handshake_buffer.len()) {
        return Err(TlsError::SignatureFail(
            "TLS handshake message exceeds wire limit".into(),
        ));
    }
    handshake_buffer.extend_from_slice(plaintext);
    Ok(())
}

thread_local! {

    static TLS_INSECURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[deprecated(note = "use per-handshake TlsClientConfig instead of ambient TLS policy")]
pub fn set_tls_insecure(v: bool) {
    TLS_INSECURE.with(|c| c.set(v));
}

pub const DEFAULT_KEY_SHARE_GROUP: u16 = GROUP_X25519MLKEM768;
pub const DEFAULT_KEY_SHARE_FALLBACK: u16 = GROUP_X25519;
pub const DEFAULT_ADVERTISED_GROUPS: &[u16] =
    &[GROUP_X25519MLKEM768, GROUP_X25519, GROUP_SECP256R1];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TlsClientConfig {
    pub insecure_skip_certificate_validation: bool,

    pub defer_strict_verification_error: bool,
    pub connect_timeout_ms: u64,
    pub connect_stagger_ms: u64,
    pub handshake_timeout_ms: u64,
    pub io_timeout_ms: u64,
    pub min_protocol_version: u16,
    pub max_protocol_version: u16,
    pub skip_hostname_validation: bool,

    pub named_group: u16,

    pub fallback_named_group: Option<u16>,

    pub advertised_groups: Option<&'static [u16]>,

    pub send_sni: bool,

    pub excluded_cipher_suite_mask: u8,

    pub local_bind: Option<(Option<std::net::IpAddr>, Option<u16>)>,
}

pub fn offered_client_cipher_suites(config: &TlsClientConfig) -> Vec<u16> {
    ADMITTED_CLIENT_CIPHER_SUITES
        .iter()
        .enumerate()
        .filter(|(index, _)| config.excluded_cipher_suite_mask & (1 << index) == 0)
        .map(|(_, suite)| *suite)
        .collect()
}

impl TlsClientConfig {
    pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 10_000;
    pub const DEFAULT_CONNECT_STAGGER_MS: u64 = 50;
    pub const DEFAULT_HANDSHAKE_TIMEOUT_MS: u64 = 30_000;
    pub const DEFAULT_IO_TIMEOUT_MS: u64 = 30_000;

    pub const fn secure() -> Self {
        Self {
            insecure_skip_certificate_validation: false,
            defer_strict_verification_error: false,
            connect_timeout_ms: Self::DEFAULT_CONNECT_TIMEOUT_MS,
            connect_stagger_ms: Self::DEFAULT_CONNECT_STAGGER_MS,
            handshake_timeout_ms: Self::DEFAULT_HANDSHAKE_TIMEOUT_MS,
            io_timeout_ms: Self::DEFAULT_IO_TIMEOUT_MS,
            min_protocol_version: 0x0303,
            max_protocol_version: 0x0304,
            skip_hostname_validation: false,
            send_sni: true,
            named_group: DEFAULT_KEY_SHARE_GROUP,
            fallback_named_group: Some(DEFAULT_KEY_SHARE_FALLBACK),
            advertised_groups: Some(DEFAULT_ADVERTISED_GROUPS),
            excluded_cipher_suite_mask: 0,
            local_bind: None,
        }
    }

    pub const fn insecure_no_verify() -> Self {
        Self {
            insecure_skip_certificate_validation: true,
            defer_strict_verification_error: false,
            connect_timeout_ms: Self::DEFAULT_CONNECT_TIMEOUT_MS,
            connect_stagger_ms: Self::DEFAULT_CONNECT_STAGGER_MS,
            handshake_timeout_ms: Self::DEFAULT_HANDSHAKE_TIMEOUT_MS,
            io_timeout_ms: Self::DEFAULT_IO_TIMEOUT_MS,
            min_protocol_version: 0x0303,
            max_protocol_version: 0x0304,
            skip_hostname_validation: false,
            send_sni: true,
            named_group: DEFAULT_KEY_SHARE_GROUP,
            fallback_named_group: Some(DEFAULT_KEY_SHARE_FALLBACK),
            advertised_groups: Some(DEFAULT_ADVERTISED_GROUPS),
            excluded_cipher_suite_mask: 0,
            local_bind: None,
        }
    }

    pub const fn from_reject_unauthorized(reject_unauthorized: bool) -> Self {
        Self {
            insecure_skip_certificate_validation: !reject_unauthorized,
            defer_strict_verification_error: false,
            connect_timeout_ms: Self::DEFAULT_CONNECT_TIMEOUT_MS,
            connect_stagger_ms: Self::DEFAULT_CONNECT_STAGGER_MS,
            handshake_timeout_ms: Self::DEFAULT_HANDSHAKE_TIMEOUT_MS,
            io_timeout_ms: Self::DEFAULT_IO_TIMEOUT_MS,
            min_protocol_version: 0x0303,
            max_protocol_version: 0x0304,
            skip_hostname_validation: false,
            send_sni: true,
            named_group: DEFAULT_KEY_SHARE_GROUP,
            fallback_named_group: Some(DEFAULT_KEY_SHARE_FALLBACK),
            advertised_groups: Some(DEFAULT_ADVERTISED_GROUPS),
            excluded_cipher_suite_mask: 0,
            local_bind: None,
        }
    }

    pub const fn with_timeouts(
        mut self,
        connect_timeout_ms: u64,
        connect_stagger_ms: u64,
        handshake_timeout_ms: u64,
        io_timeout_ms: u64,
    ) -> Self {
        self.connect_timeout_ms = connect_timeout_ms;
        self.connect_stagger_ms = connect_stagger_ms;
        self.handshake_timeout_ms = handshake_timeout_ms;
        self.io_timeout_ms = io_timeout_ms;
        self
    }

    pub const fn with_deferred_strict_verification_error(mut self) -> Self {
        self.defer_strict_verification_error = true;
        self
    }

    pub const fn with_protocol_bounds(mut self, min: u16, max: u16) -> Self {
        self.min_protocol_version = min;
        self.max_protocol_version = max;
        self
    }

    pub const fn with_excluded_cipher_suite_mask(mut self, mask: u8) -> Self {
        self.excluded_cipher_suite_mask = mask;
        self
    }

    pub const fn with_send_sni(mut self, send_sni: bool) -> Self {
        self.send_sni = send_sni;
        self
    }

    pub const fn with_named_group(mut self, named_group: u16) -> Self {
        self.named_group = named_group;
        self.fallback_named_group = None;
        if let Some(groups) = hybrid_policy_advertised_groups(named_group, None) {
            self.advertised_groups = Some(groups);
        }
        self
    }

    pub const fn with_named_group_fallback(mut self, named_group: u16, fallback: u16) -> Self {
        self.named_group = named_group;
        self.fallback_named_group = if named_group == fallback {
            None
        } else {
            Some(fallback)
        };
        if let Some(groups) =
            hybrid_policy_advertised_groups(named_group, self.fallback_named_group)
        {
            self.advertised_groups = Some(groups);
        }
        self
    }

    pub const fn with_advertised_groups(mut self, groups: &'static [u16]) -> Self {
        self.advertised_groups = Some(groups);
        self
    }

    pub const fn without_hostname_validation(mut self) -> Self {
        self.skip_hostname_validation = true;
        self
    }

    fn admits_protocol_version(self, version: u16) -> bool {
        version >= self.min_protocol_version && version <= self.max_protocol_version
    }
}

fn client_supported_versions(config: TlsClientConfig) -> Vec<u16> {
    let mut versions = Vec::new();
    for version in [0x0304, 0x0303] {
        if config.admits_protocol_version(version) {
            versions.push(version);
        }
    }
    versions
}

pub fn tls_connect(
    host: &str,
    port: u16,
    trust_store: &TrustStore,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    tls_connect_with_alpn_config(host, port, trust_store, None, TlsClientConfig::secure())
}

pub fn tls_connect_with_alpn(
    host: &str,
    port: u16,
    trust_store: &TrustStore,
    alpn: Option<&[&[u8]]>,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    tls_connect_with_alpn_config(host, port, trust_store, alpn, TlsClientConfig::secure())
}

pub fn tls_connect_with_config(
    host: &str,
    port: u16,
    trust_store: &TrustStore,
    config: TlsClientConfig,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    tls_connect_with_alpn_config(host, port, trust_store, None, config)
}

pub fn tls_connect_with_alpn_config(
    host: &str,
    port: u16,
    trust_store: &TrustStore,
    alpn: Option<&[&[u8]]>,
    config: TlsClientConfig,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    tls_connect_with_server_name_alpn_config(host, port, host, trust_store, alpn, config)
}

pub fn tls_connect_with_server_name_alpn_config(
    host: &str,
    port: u16,
    server_name: &str,
    trust_store: &TrustStore,
    alpn: Option<&[&[u8]]>,
    config: TlsClientConfig,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    tls_connect_with_server_name_alpn_config_and_ticket(
        host,
        port,
        server_name,
        trust_store,
        alpn,
        config,
        Tls12TicketOffer::Lookup,
    )
}

pub enum Tls12TicketOffer {
    Lookup,
    Explicit(crate::tls12::StoredTicket),

    Tls13Explicit(Tls13StoredTicket),
    Disabled,
}

pub fn tls_connect_with_server_name_alpn_config_and_ticket(
    host: &str,
    port: u16,
    server_name: &str,
    trust_store: &TrustStore,
    alpn: Option<&[&[u8]]>,
    config: TlsClientConfig,
    ticket_offer: Tls12TicketOffer,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    let stream = happy_eyeballs_connect(host, port, config)
        .map_err(|e| TlsError::SignatureFail(format!("connect {}:{}: {}", host, port, e)))?;

    stream
        .set_nodelay(true)
        .map_err(|e| TlsError::SignatureFail(format!("tcp nodelay: {}", e)))?;
    tls_handshake_with_tcp_transport_and_ticket(
        TcpTlsTransport::from_tcp(stream),
        server_name,
        trust_store,
        alpn,
        config,
        ticket_offer,
    )
}

pub fn tls_handshake_with_tcp_transport_and_ticket(
    transport: TcpTlsTransport,
    server_name: &str,
    trust_store: &TrustStore,
    alpn: Option<&[&[u8]]>,
    config: TlsClientConfig,
    ticket_offer: Tls12TicketOffer,
) -> Result<TlsSession<TcpTlsTransport>, TlsError> {
    transport.apply_blocking_timeouts(config)?;
    tls_handshake_with_transport_and_ticket(
        transport,
        server_name,
        trust_store,
        alpn,
        config,
        ticket_offer,
    )
}

pub fn tls_handshake_with_transport_and_ticket<T: TlsTransport>(
    mut transport: T,
    server_name: &str,
    trust_store: &TrustStore,
    alpn: Option<&[&[u8]]>,
    config: TlsClientConfig,
    ticket_offer: Tls12TicketOffer,
) -> Result<TlsSession<T>, TlsError> {
    let mut ephemerals = vec![ClientEphemeral::generate(config.named_group)?];
    if let Some(fallback) = config.fallback_named_group {
        ephemerals.push(ClientEphemeral::generate(fallback)?);
    }
    let mut client_random = [0u8; 32];
    rusty_web_crypto::get_random_values(&mut client_random)
        .map_err(|e| TlsError::SignatureFail(format!("RNG: {}", e)))?;

    let mut legacy_session_id = [0u8; 32];
    rusty_web_crypto::get_random_values(&mut legacy_session_id)
        .map_err(|e| TlsError::SignatureFail(format!("RNG: {}", e)))?;

    let now_unix_millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let (offered, offered_tls13_ticket) = match ticket_offer {
        Tls12TicketOffer::Lookup => (crate::tls12::lookup_ticket(server_name), None),
        Tls12TicketOffer::Explicit(ticket) => (Some(ticket), None),
        Tls12TicketOffer::Tls13Explicit(ticket) if ticket.is_live_at(now_unix_millis) => {
            (None, Some(ticket))
        }
        Tls12TicketOffer::Tls13Explicit(_) => (None, None),
        Tls12TicketOffer::Disabled => (None, None),
    };
    let offered_ticket_bytes: &[u8] = offered.as_ref().map(|t| t.ticket.as_slice()).unwrap_or(&[]);

    if let Some(stored) = offered.as_ref() {
        if stored.ticket.is_empty() && stored.session_id.len() == 32 {
            legacy_session_id.copy_from_slice(&stored.session_id);
        }
    }

    let empty_session_id = !config.admits_protocol_version(0x0304) && offered.is_none();
    let legacy_session_id: &[u8] = if empty_session_id {
        &[]
    } else {
        &legacy_session_id
    };
    let supported_versions = client_supported_versions(config);
    if supported_versions.is_empty() {
        return Err(TlsError::SignatureFail(
            "no admitted TLS protocol versions".into(),
        ));
    }
    let key_share_groups = ephemerals
        .iter()
        .map(ClientEphemeral::group)
        .collect::<Vec<_>>();
    let supported_groups = config
        .advertised_groups
        .map(|groups| groups.to_vec())
        .unwrap_or_else(|| key_share_groups.clone());
    let key_shares = ephemerals
        .iter()
        .map(|ephemeral| (ephemeral.group(), ephemeral.public_point().to_vec()))
        .collect::<Vec<_>>();
    let tls13_psk_offer = offered_tls13_ticket.as_ref().map(|ticket| {
        (
            ticket.ticket.ticket.clone(),
            ticket.obfuscated_ticket_age(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis() as u64)
                    .unwrap_or(0),
            ),
            ticket.psk.clone(),
        )
    });
    let offered_cipher_suites = offered_client_cipher_suites(&config);
    let hello_retry_context = HelloRetryContext {
        random: client_random,
        legacy_session_id: legacy_session_id.to_vec(),
        server_name: server_name.to_owned(),
        send_sni: config.send_sni,
        supported_groups: supported_groups.clone(),
        signature_algorithms: ADMITTED_CLIENT_SIGNATURE_ALGORITHMS.to_vec(),
        supported_versions: supported_versions.clone(),
        session_ticket: offered_ticket_bytes.to_vec(),
        alpn: alpn.map(|protos| protos.iter().map(|proto| proto.to_vec()).collect()),
        initial_key_share_groups: key_share_groups,
        tls13_psk_offer: tls13_psk_offer.clone(),
        cipher_suites: offered_cipher_suites.clone(),
    };
    let ch_params = ClientHelloParams {
        random: &client_random,
        legacy_session_id: &legacy_session_id,
        cipher_suites: &offered_cipher_suites,
        server_name: config.send_sni.then_some(server_name),
        supported_groups: &supported_groups,
        signature_algorithms: ADMITTED_CLIENT_SIGNATURE_ALGORITHMS,
        key_shares: &key_shares,
        alpn,
        supported_versions: &supported_versions,
        session_ticket: Some(offered_ticket_bytes),
    };
    let ch_bytes = match tls13_psk_offer.as_ref() {
        Some((identity, age, psk)) => encode_client_hello_with_resumption(
            &ch_params,
            &Tls13PskOffer {
                identity,
                obfuscated_ticket_age: *age,
                psk,
            },
        )?,
        None => encode_client_hello(&ch_params)?,
    };
    let record = TlsRecord {
        content_type: ContentType::Handshake,
        version: ProtocolVersion::LEGACY,
        fragment: ch_bytes.clone(),
    };
    transport.write_all(&encode_record(&record)?)?;
    complete_handshake_with_hello_retry_and_psk(
        transport,
        ephemerals,
        &ch_bytes,
        trust_store,
        server_name,
        &legacy_session_id,
        offered,
        offered_tls13_ticket,
        Some(hello_retry_context),
        config,
    )
}

pub fn happy_eyeballs_connect(
    host: &str,
    port: u16,
    config: TlsClientConfig,
) -> std::io::Result<std::net::TcpStream> {
    use std::net::{TcpStream, ToSocketAddrs};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    if let Some((local_ip, local_port)) = config.local_bind {
        let local = local_ip.map(|ip| ip.to_string());
        let peer = if host.contains(':') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        };
        let (peer, local) = rusty_sockets::resolve_bound_pair(&peer, local.as_deref(), local_port)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("{e:?}")))?;
        return rusty_sockets::tcp_connect_bound_std(local, peer)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("{e:?}")));
    }
    let resolved: Vec<std::net::SocketAddr> = (host, port).to_socket_addrs()?.collect();
    if resolved.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no addresses resolved",
        ));
    }
    if resolved.len() == 1 {
        return TcpStream::connect_timeout(
            &resolved[0],
            Duration::from_millis(config.connect_timeout_ms),
        );
    }

    let (v4, v6): (Vec<_>, Vec<_>) = resolved.into_iter().partition(|a| a.is_ipv4());
    let (mut i4, mut i6) = (v4.into_iter(), v6.into_iter());
    let mut ordered = Vec::new();
    loop {
        let (a, b) = (i4.next(), i6.next());
        if a.is_none() && b.is_none() {
            break;
        }
        ordered.extend(a);
        ordered.extend(b);
    }
    ordered.truncate(8);

    let stagger = Duration::from_millis(config.connect_stagger_ms);

    let attempt_timeout = Duration::from_millis(config.connect_timeout_ms);
    let done = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<TcpStream>();
    for (i, addr) in ordered.into_iter().enumerate() {
        let done = Arc::clone(&done);
        let tx = tx.clone();
        std::thread::spawn(move || {
            if i > 0 {
                std::thread::sleep(stagger * i as u32);
            }
            if done.load(Ordering::Acquire) {
                return;
            }
            if let Ok(s) = TcpStream::connect_timeout(&addr, attempt_timeout) {
                if !done.swap(true, Ordering::AcqRel) {
                    let _ = tx.send(s);
                }
            }
        });
    }
    drop(tx);
    match rx.recv() {
        Ok(s) => Ok(s),
        Err(_) => Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "happy-eyeballs: all connect attempts failed",
        )),
    }
}

fn verify_certificate_verify_signature(
    scheme: u16,
    spki: &SubjectPublicKeyInfo,
    tbs: &[u8],
    signature: &[u8],
) -> Result<(), TlsError> {
    match scheme {

        SIG_RSA_PKCS1_SHA256 | SIG_RSA_PKCS1_SHA384 | SIG_RSA_PKCS1_SHA512 => {
            let (n, e) = match &spki.key {
                PublicKey::Rsa { n, e } => (n, e),
                _ => {
                    return Err(TlsError::SignatureFail(
                        "RSA scheme but leaf is not RSA".into(),
                    ))
                }
            };
            let (hash, name) = match scheme {
                SIG_RSA_PKCS1_SHA256 => (rusty_web_crypto::digest_sha256(tbs).to_vec(), "SHA-256"),
                SIG_RSA_PKCS1_SHA384 => (rusty_web_crypto::digest_sha384(tbs).to_vec(), "SHA-384"),
                SIG_RSA_PKCS1_SHA512 => (rusty_web_crypto::digest_sha512(tbs).to_vec(), "SHA-512"),
                _ => unreachable!(),
            };
            rusty_web_crypto::rsa_pkcs1_v15_verify(n, e, &hash, signature, name)
                .map_err(TlsError::SignatureFail)
        }

        SIG_RSA_PSS_RSAE_SHA256 | SIG_RSA_PSS_RSAE_SHA384 => {
            let (n, e) = match &spki.key {
                PublicKey::Rsa { n, e } => (n, e),
                _ => {
                    return Err(TlsError::SignatureFail(
                        "RSA-PSS scheme but leaf is not RSA".into(),
                    ))
                }
            };
            let (hlen, hash_fn): (usize, fn(&[u8]) -> Vec<u8>) = match scheme {
                SIG_RSA_PSS_RSAE_SHA256 => (32, |d| rusty_web_crypto::digest_sha256(d).to_vec()),
                SIG_RSA_PSS_RSAE_SHA384 => (48, |d| rusty_web_crypto::digest_sha384(d).to_vec()),
                _ => unreachable!(),
            };

            rusty_web_crypto::rsa_pss_verify(n, e, tbs, signature, hlen, hash_fn, hlen)
                .map_err(TlsError::SignatureFail)
        }

        SIG_ECDSA_SECP256R1_SHA256 | SIG_ECDSA_SECP384R1_SHA384 => {
            let (curve_oid, point) = match &spki.key {
                PublicKey::Ec { curve_oid, point } => (curve_oid, point),
                _ => {
                    return Err(TlsError::SignatureFail(
                        "ECDSA scheme but leaf is not EC".into(),
                    ))
                }
            };
            let curve = match curve_oid.as_str() {
                rusty_x509::OID_P256_CURVE => rusty_web_crypto::curve_p256(),
                rusty_x509::OID_P384_CURVE => rusty_web_crypto::curve_p384(),
                _ => {
                    return Err(TlsError::SignatureFail(format!(
                        "unsupported EC curve {}",
                        curve_oid
                    )))
                }
            };
            if point.is_empty() || point[0] != 0x04 || point.len() != 1 + 2 * curve.coord_bytes {
                return Err(TlsError::SignatureFail("malformed EC pubkey".into()));
            }
            let coord = curve.coord_bytes;
            let qx = &point[1..1 + coord];
            let qy = &point[1 + coord..];
            let hash = match scheme {
                SIG_ECDSA_SECP256R1_SHA256 => rusty_web_crypto::digest_sha256(tbs).to_vec(),
                SIG_ECDSA_SECP384R1_SHA384 => rusty_web_crypto::digest_sha384(tbs).to_vec(),
                _ => unreachable!(),
            };
            let dbg_der = std::env::var("CRUFT_TLS_DEBUG").is_ok();
            if dbg_der {
                let hex = |b: &[u8]| b.iter().map(|x| format!("{:02x}", x)).collect::<String>();
                eprintln!(
                    "[ecdsa-der] signature ({} bytes)={}",
                    signature.len(),
                    hex(signature)
                );
                eprintln!("[ecdsa-der] → parse_single...");
            }

            let sig_seq = rusty_asn1_der::parse_single(signature)
                .map_err(|e| TlsError::SignatureFail(format!("ECDSA sig DER: {}", e)))?;
            if dbg_der {
                eprintln!("[ecdsa-der]   parse_single OK; tag={}", sig_seq.tag);
            }
            if sig_seq.tag != rusty_asn1_der::TAG_SEQUENCE {
                return Err(TlsError::SignatureFail("ECDSA sig not SEQUENCE".into()));
            }
            let mut reader = rusty_asn1_der::DerReader::new(sig_seq.content);
            if dbg_der {
                eprintln!("[ecdsa-der] → read r...");
            }
            let r_val = reader
                .read_tag(rusty_asn1_der::TAG_INTEGER)
                .map_err(|e| TlsError::SignatureFail(format!("ECDSA r: {}", e)))?;
            if dbg_der {
                eprintln!("[ecdsa-der] → read s...");
            }
            let s_val = reader
                .read_tag(rusty_asn1_der::TAG_INTEGER)
                .map_err(|e| TlsError::SignatureFail(format!("ECDSA s: {}", e)))?;
            if dbg_der {
                eprintln!("[ecdsa-der] → r/s as_unsigned_integer...");
            }
            let r = r_val
                .as_unsigned_integer()
                .map_err(|e| TlsError::SignatureFail(format!("ECDSA r unsigned: {}", e)))?;
            let s = s_val
                .as_unsigned_integer()
                .map_err(|e| TlsError::SignatureFail(format!("ECDSA s unsigned: {}", e)))?;
            if dbg_der {
                eprintln!("[ecdsa-der]   r.len()={} s.len()={}", r.len(), s.len());
            }
            let mut sig_raw = vec![0u8; 2 * coord];
            sig_raw[coord - r.len()..coord].copy_from_slice(r);
            sig_raw[2 * coord - s.len()..].copy_from_slice(s);
            if std::env::var("CRUFT_TLS_DEBUG").is_ok() {
                let hex = |b: &[u8]| b.iter().map(|x| format!("{:02x}", x)).collect::<String>();
                eprintln!("[hs-cv-fixture] qx={}", hex(qx));
                eprintln!("[hs-cv-fixture] qy={}", hex(qy));
                eprintln!("[hs-cv-fixture] hash={}", hex(&hash));
                eprintln!("[hs-cv-fixture] sig_raw={}", hex(&sig_raw));
                eprintln!("[hs-cv-fixture] → calling rusty_web_crypto::ecdsa_verify ...");
            }
            rusty_web_crypto::ecdsa_verify(&curve, qx, qy, &hash, &sig_raw)
                .map_err(TlsError::SignatureFail)
        }
        _ => Err(TlsError::SignatureFail(format!(
            "unsupported SignatureScheme 0x{:04x}",
            scheme
        ))),
    }
}

pub trait TlsTransport {
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), TlsError>;
    fn read_some(&mut self, buf: &mut Vec<u8>) -> Result<usize, TlsError>;

    fn try_write(&mut self, bytes: &[u8]) -> Result<usize, TlsError> {
        self.write_all(bytes).map(|()| bytes.len())
    }
}

pub struct EphemeralEcdh {
    pub private_scalar: Vec<u8>,
    pub public_point: Vec<u8>,
}

pub struct EphemeralEcdh384 {
    pub private_scalar: Vec<u8>,
    pub public_point: Vec<u8>,
}

impl Drop for EphemeralEcdh {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.private_scalar);
    }
}

impl Drop for EphemeralEcdh384 {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.private_scalar);
    }
}

impl EphemeralEcdh384 {
    pub fn generate() -> Result<Self, TlsError> {
        let mut scalar_bytes = [0u8; 48];
        rusty_web_crypto::get_random_values(&mut scalar_bytes)
            .map_err(|e| TlsError::SignatureFail(format!("RNG: {e}")))?;
        scalar_bytes[0] &= 0x7f;
        if scalar_bytes == [0u8; 48] {
            scalar_bytes[47] = 1;
        }
        use rusty_web_crypto::{BigUInt, P256Point};
        let curve = rusty_web_crypto::curve_p384();
        let point = rusty_web_crypto::ec_scalar_mul(
            &curve,
            &BigUInt::from_be_bytes(&scalar_bytes),
            &curve.g,
        );
        let (x, y) = match point {
            P256Point::Affine { x, y } => (x.to_be_bytes(48), y.to_be_bytes(48)),
            P256Point::Identity => {
                return Err(TlsError::SignatureFail(
                    "P-384 ephemeral produced identity point".into(),
                ))
            }
        };
        let mut public_point = Vec::with_capacity(97);
        public_point.push(0x04);
        public_point.extend_from_slice(&x);
        public_point.extend_from_slice(&y);
        Ok(Self {
            private_scalar: scalar_bytes.to_vec(),
            public_point,
        })
    }

    pub fn shared_secret(&self, peer: &[u8]) -> Result<Vec<u8>, TlsError> {
        if peer.len() != 97 || peer[0] != 0x04 {
            return Err(TlsError::SignatureFail(
                "server key_share not uncompressed P-384".into(),
            ));
        }
        rusty_web_crypto::ecdh(
            &rusty_web_crypto::curve_p384(),
            &self.private_scalar,
            &peer[1..49],
            &peer[49..97],
        )
        .map_err(TlsError::SignatureFail)
    }
}

impl EphemeralEcdh {
    pub fn into_private_scalar(mut self) -> Vec<u8> {
        std::mem::take(&mut self.private_scalar)
    }

    pub fn generate() -> Result<Self, TlsError> {
        let mut sk = [0u8; 32];
        rusty_web_crypto::get_random_values(&mut sk)
            .map_err(|e| TlsError::SignatureFail(format!("RNG: {}", e)))?;

        sk[0] &= 0x7F;
        if sk == [0u8; 32] {
            sk[31] = 1;
        }

        use rusty_web_crypto::{p256_scalar_mul_base_solinas, BigUInt};
        let scalar = BigUInt::from_be_bytes(&sk);
        let pubpt = p256_scalar_mul_base_solinas(&scalar);
        let (px, py) = match pubpt {
            rusty_web_crypto::P256Point::Affine { x, y } => (x.to_be_bytes(32), y.to_be_bytes(32)),
            rusty_web_crypto::P256Point::Identity => {
                return Err(TlsError::SignatureFail(
                    "ECDH ephemeral produced identity point".into(),
                ))
            }
        };
        let mut public_point = Vec::with_capacity(65);
        public_point.push(0x04);
        public_point.extend_from_slice(&px);
        public_point.extend_from_slice(&py);
        Ok(EphemeralEcdh {
            private_scalar: sk.to_vec(),
            public_point,
        })
    }

    pub fn shared_secret(&self, server_pubkey: &[u8]) -> Result<Vec<u8>, TlsError> {
        if server_pubkey.len() != 65 || server_pubkey[0] != 0x04 {
            return Err(TlsError::SignatureFail(
                "server key_share not uncompressed P-256".into(),
            ));
        }
        rusty_web_crypto::ecdh_p256(
            &self.private_scalar,
            &server_pubkey[1..33],
            &server_pubkey[33..65],
        )
        .map_err(TlsError::SignatureFail)
    }
}

pub struct X25519EphemeralScalar([u8; 32]);

impl X25519EphemeralScalar {
    pub(crate) fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for X25519EphemeralScalar {
    fn drop(&mut self) {
        volatile_wipe_secret_bytes(&mut self.0);
    }
}

pub const fn hybrid_policy_advertised_groups(
    named_group: u16,
    fallback: Option<u16>,
) -> Option<&'static [u16]> {
    const H: u16 = GROUP_X25519MLKEM768;
    const X: u16 = GROUP_X25519;
    const P: u16 = GROUP_SECP256R1;
    const Q: u16 = GROUP_SECP384R1;
    match (named_group, fallback) {
        (H, None) => Some(&[H]),
        (H, Some(X)) => Some(&[H, X]),
        (H, Some(P)) => Some(&[H, P]),
        (H, Some(Q)) => Some(&[H, Q]),
        (X, Some(H)) => Some(&[X, H]),
        (P, Some(H)) => Some(&[P, H]),
        (Q, Some(H)) => Some(&[Q, H]),
        _ => None,
    }
}

pub enum ClientEphemeral {
    P256(EphemeralEcdh),
    P384(EphemeralEcdh384),
    X25519 {
        scalar: X25519EphemeralScalar,
        public: Vec<u8>,
    },

    X25519MlKem768(Box<rusty_web_crypto::X25519MlKem768ClientKeyShare>),
}

pub(crate) fn hybrid_key_share_error(e: rusty_web_crypto::MlKemError) -> TlsError {
    TlsError::SignatureFail(format!("X25519MLKEM768 key_share refused: {e:?}"))
}

pub(crate) fn hybrid_shared_secret_bytes(
    secret: &rusty_web_crypto::X25519MlKem768SharedSecret,
) -> Vec<u8> {
    secret.as_bytes().to_vec()
}

pub(crate) fn x25519_shared_secret(scalar: &[u8; 32], peer: &[u8]) -> Result<Vec<u8>, TlsError> {
    if peer.len() != 32 {
        return Err(TlsError::SignatureFail(
            "X25519 key_share not 32 bytes".into(),
        ));
    }
    let peer: [u8; 32] = peer.try_into().expect("length checked above");
    let mut shared_secret = rusty_web_crypto::x25519_fixed(scalar, &peer);
    if rusty_web_crypto::x25519_all_zero_mask(&shared_secret) == 0xff {
        volatile_wipe_secret_bytes(&mut shared_secret);
        return Err(TlsError::SignatureFail(
            "X25519 key_share produced all-zero shared secret".into(),
        ));
    }
    let output = shared_secret.to_vec();
    volatile_wipe_secret_bytes(&mut shared_secret);
    Ok(output)
}

impl ClientEphemeral {
    pub fn generate(group: u16) -> Result<Self, TlsError> {
        match group {
            GROUP_SECP256R1 => Ok(Self::P256(EphemeralEcdh::generate()?)),
            GROUP_SECP384R1 => Ok(Self::P384(EphemeralEcdh384::generate()?)),
            GROUP_X25519 => {
                let mut scalar = [0u8; 32];
                rusty_web_crypto::get_random_values(&mut scalar)
                    .map_err(|e| TlsError::SignatureFail(format!("RNG: {e}")))?;
                let public = rusty_web_crypto::x25519_base(&scalar);
                Ok(Self::X25519 {
                    scalar: X25519EphemeralScalar::new(scalar),
                    public,
                })
            }
            GROUP_X25519MLKEM768 => Ok(Self::X25519MlKem768(Box::new(
                rusty_web_crypto::X25519MlKem768ClientKeyShare::generate()
                    .map_err(hybrid_key_share_error)?,
            ))),
            _ => Err(TlsError::SignatureFail(format!(
                "unsupported client key-share group 0x{group:04x}"
            ))),
        }
    }

    pub fn group(&self) -> u16 {
        match self {
            Self::P256(_) => GROUP_SECP256R1,
            Self::P384(_) => GROUP_SECP384R1,
            Self::X25519 { .. } => GROUP_X25519,
            Self::X25519MlKem768(_) => GROUP_X25519MLKEM768,
        }
    }

    pub fn public_point(&self) -> &[u8] {
        match self {
            Self::P256(key) => &key.public_point,
            Self::P384(key) => &key.public_point,
            Self::X25519 { public, .. } => public,
            Self::X25519MlKem768(share) => share.public_share(),
        }
    }

    pub fn shared_secret(&self, peer: &[u8]) -> Result<Vec<u8>, TlsError> {
        match self {
            Self::P256(key) => key.shared_secret(peer),
            Self::P384(key) => key.shared_secret(peer),
            Self::X25519 { scalar, .. } if peer.len() == 32 => {
                x25519_shared_secret(scalar.as_bytes(), peer)
            }
            Self::X25519 { .. } => Err(TlsError::SignatureFail(
                "server key_share not 32-byte X25519".into(),
            )),
            Self::X25519MlKem768(share) => share
                .shared_secret(peer)
                .map(|secret| hybrid_shared_secret_bytes(&secret))
                .map_err(hybrid_key_share_error),
        }
    }
}

pub fn nss_keylog_line(label: &str, client_random: &[u8], secret: &[u8]) -> String {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!("{label} {} {}", hex(client_random), hex(secret))
}

pub struct TlsSession<T: TlsTransport> {
    pub transport: T,
    pub client_app_keys: TrafficKeys,
    pub server_app_keys: TrafficKeys,
    pub client_app_seq: u64,
    pub server_app_seq: u64,

    pub hash: HashAlgorithm,

    pub tls12: bool,

    pub cipher_suite: u16,

    pub selected_group: u16,

    pub selected_alpn: Option<Vec<u8>>,

    pub peer_certificate: Option<rusty_x509::Certificate>,

    pub peer_certificate_chain: Vec<rusty_x509::Certificate>,

    pub peer_chain_verified: bool,

    pub peer_verification_error: Option<TlsError>,

    pub exporter_master_secret: Option<TlsSecret>,

    pub keylog: Vec<String>,

    pub local_finished: Option<Vec<u8>>,

    pub peer_finished: Option<Vec<u8>>,

    pub session_reused: bool,

    pub session_ticket: Option<crate::tls12::StoredTicket>,

    pub tls13_resumption_master_secret: Option<TlsSecret>,

    pub tls13_new_session_ticket: Option<Tls13NewSessionTicket>,

    pub tls13_new_session_tickets: Vec<Tls13NewSessionTicket>,

    pub(crate) post_handshake_buffer: Vec<u8>,

    pub(crate) pending_out: Vec<u8>,
}

#[derive(Clone)]
pub struct HelloRetryContext {
    random: [u8; 32],
    legacy_session_id: Vec<u8>,
    server_name: String,
    send_sni: bool,
    supported_groups: Vec<u16>,
    signature_algorithms: Vec<u16>,
    supported_versions: Vec<u16>,
    session_ticket: Vec<u8>,
    alpn: Option<Vec<Vec<u8>>>,
    initial_key_share_groups: Vec<u16>,
    tls13_psk_offer: Option<(Vec<u8>, u32, TlsSecret)>,

    cipher_suites: Vec<u16>,
}

impl HelloRetryContext {
    pub fn new(
        random: [u8; 32],
        legacy_session_id: Vec<u8>,
        server_name: String,
        supported_groups: Vec<u16>,
        signature_algorithms: Vec<u16>,
        supported_versions: Vec<u16>,
        session_ticket: Vec<u8>,
        alpn: Option<Vec<Vec<u8>>>,
        initial_key_share_groups: Vec<u16>,
    ) -> Self {
        Self {
            random,
            legacy_session_id,
            server_name,
            send_sni: true,
            supported_groups,
            signature_algorithms,
            supported_versions,
            session_ticket,
            alpn,
            initial_key_share_groups,
            tls13_psk_offer: None,
            cipher_suites: ADMITTED_CLIENT_CIPHER_SUITES.to_vec(),
        }
    }

    pub fn with_tls13_psk_offer(
        mut self,
        identity: Vec<u8>,
        obfuscated_ticket_age: u32,
        psk: Vec<u8>,
    ) -> Result<Self, TlsError> {
        if identity.is_empty() || identity.len() > u16::MAX as usize {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 PSK identity must be non-empty and fit u16".into(),
            ));
        }
        if HashAlgorithm::for_secret_len(psk.len()).is_none() {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 PSK must match the negotiated hash length".into(),
            ));
        }
        self.tls13_psk_offer = Some((identity, obfuscated_ticket_age, psk.into()));
        Ok(self)
    }

    fn encode_retry(
        &self,
        key_shares: &[(u16, Vec<u8>)],
        cookie: Option<&[u8]>,
        transcript_prefix: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        let alpn_refs = self
            .alpn
            .as_ref()
            .map(|protos| protos.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let params = ClientHelloParams {
            random: &self.random,
            legacy_session_id: &self.legacy_session_id,
            cipher_suites: &self.cipher_suites,
            server_name: self.send_sni.then_some(self.server_name.as_str()),
            supported_groups: &self.supported_groups,
            signature_algorithms: &self.signature_algorithms,
            key_shares: &[],
            alpn: alpn_refs.as_deref(),
            supported_versions: &self.supported_versions,
            session_ticket: Some(&self.session_ticket),
        };
        match self.tls13_psk_offer.as_ref() {
            Some((identity, age, psk)) => encode_hello_retry_client_hello_with_resumption(
                &params,
                key_shares[0].0,
                &key_shares[0].1,
                cookie,
                &Tls13PskOffer {
                    identity,
                    obfuscated_ticket_age: *age,
                    psk,
                },
                transcript_prefix,
            ),
            None => {
                encode_hello_retry_client_hello(&params, key_shares[0].0, &key_shares[0].1, cookie)
            }
        }
    }

    fn encode_cookie_retry(
        &self,
        key_shares: &[(u16, Vec<u8>)],
        cookie: &[u8],
        transcript_prefix: &[u8],
    ) -> Result<Vec<u8>, TlsError> {
        let alpn_refs = self
            .alpn
            .as_ref()
            .map(|protos| protos.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let params = ClientHelloParams {
            random: &self.random,
            legacy_session_id: &self.legacy_session_id,
            cipher_suites: &self.cipher_suites,
            server_name: self.send_sni.then_some(self.server_name.as_str()),
            supported_groups: &self.supported_groups,
            signature_algorithms: &self.signature_algorithms,
            key_shares: &[],
            alpn: alpn_refs.as_deref(),
            supported_versions: &self.supported_versions,
            session_ticket: Some(&self.session_ticket),
        };
        match self.tls13_psk_offer.as_ref() {
            Some((identity, age, psk)) => encode_hello_retry_cookie_client_hello_with_resumption(
                &params,
                key_shares,
                cookie,
                &Tls13PskOffer {
                    identity,
                    obfuscated_ticket_age: *age,
                    psk,
                },
                transcript_prefix,
            ),
            None => encode_hello_retry_cookie_client_hello(&params, key_shares, cookie),
        }
    }
}

impl<T: TlsTransport> TlsSession<T> {

    pub fn tls13_stored_ticket(
        &self,
        issued_unix_millis: u64,
    ) -> Result<Option<Tls13StoredTicket>, TlsError> {

        if self.tls12 || !matches!(self.cipher_suite, 0x1301 | 0x1302) {
            return Ok(None);
        }
        let (ticket, resumption_master_secret) = match (
            self.tls13_new_session_ticket.as_ref(),
            self.tls13_resumption_master_secret.as_ref(),
        ) {
            (Some(ticket), Some(secret)) => (ticket, secret),
            _ => return Ok(None),
        };
        Ok(Some(Tls13StoredTicket {
            ticket: ticket.clone(),
            issued_unix_millis,
            psk: ticket
                .derive_resumption_psk(self.hash, resumption_master_secret)?
                .into(),
        }))
    }

    pub fn take_tls13_stored_ticket(
        &mut self,
        issued_unix_millis: u64,
    ) -> Result<Option<Tls13StoredTicket>, TlsError> {

        if self.tls12 || !matches!(self.cipher_suite, 0x1301 | 0x1302) {
            return Ok(None);
        }
        let (ticket, resumption_master_secret) = match (
            self.tls13_new_session_tickets.first(),
            self.tls13_resumption_master_secret.as_ref(),
        ) {
            (Some(ticket), Some(secret)) => (ticket.clone(), secret),
            _ => return Ok(None),
        };
        self.tls13_new_session_tickets.remove(0);
        Ok(Some(Tls13StoredTicket {
            psk: ticket
                .derive_resumption_psk(self.hash, resumption_master_secret)?
                .into(),
            ticket,
            issued_unix_millis,
        }))
    }

    fn consume_post_handshake(&mut self, plaintext: &[u8]) -> Result<(), TlsError> {
        if self.tls12 {
            return Ok(());
        }
        if plaintext.len()
            > MAX_POST_HANDSHAKE_MESSAGE_LEN.saturating_sub(self.post_handshake_buffer.len())
        {
            self.post_handshake_buffer.clear();
            return Err(TlsError::SignatureFail(
                "TLS post-handshake message exceeds admitted limit".into(),
            ));
        }
        self.post_handshake_buffer.extend_from_slice(plaintext);
        loop {
            let (message, used) = match decode_handshake(&self.post_handshake_buffer) {
                Ok(decoded) => decoded,
                Err(TlsError::UnexpectedEnd) => return Ok(()),
                Err(error) => return Err(error),
            };
            self.post_handshake_buffer.drain(..used);
            match message.msg_type {
                HandshakeType::NewSessionTicket => {
                    let ticket = parse_tls13_new_session_ticket(&message.body)?;
                    if self.tls13_new_session_tickets.len() >= MAX_TLS13_POST_HANDSHAKE_TICKETS {
                        return Err(TlsError::SignatureFail(
                            "TLS 1.3 post-handshake ticket limit exceeded".into(),
                        ));
                    }
                    self.tls13_new_session_ticket = Some(ticket.clone());
                    self.tls13_new_session_tickets.push(ticket);
                }

                HandshakeType::KeyUpdate => {
                    return Err(TlsError::SignatureFail(
                        "TLS 1.3 KeyUpdate is not supported".into(),
                    ))
                }
                _ => {
                    return Err(TlsError::SignatureFail(format!(
                        "unexpected TLS 1.3 post-handshake message {:?}",
                        message.msg_type
                    )))
                }
            }
        }
    }

    pub fn send_application_data(&mut self, data: &[u8]) -> Result<(), TlsError> {
        self.send_protected(ContentType::ApplicationData, data)
    }

    pub fn send_close_notify(&mut self) -> Result<(), TlsError> {
        let alert = crate::record::encode_alert(
            crate::record::AlertLevel::Warning,
            crate::record::AlertDescription::CLOSE_NOTIFY,
        );
        self.send_protected(ContentType::Alert, &alert)
    }

    fn send_protected(&mut self, content_type: ContentType, data: &[u8]) -> Result<(), TlsError> {
        check_record_sequence(self.client_app_seq)?;
        let ct = if self.tls12 {
            crate::tls12::encrypt_record_tls12(
                &self.client_app_keys.key,
                &self.client_app_keys.iv,
                self.client_app_seq,
                content_type as u8,
                data,
            )?
        } else {
            aead_encrypt_record(
                &self.client_app_keys,
                self.client_app_seq,
                content_type as u8,
                data,
            )?
        };
        self.client_app_seq += 1;
        let record = TlsRecord {
            content_type: if self.tls12 {
                content_type
            } else {
                ContentType::ApplicationData
            },
            version: ProtocolVersion::LEGACY,
            fragment: ct,
        };

        self.pending_out.extend_from_slice(&encode_record(&record)?);
        self.flush_pending().map(|_| ())
    }

    pub fn flush_pending(&mut self) -> Result<bool, TlsError> {
        while !self.pending_out.is_empty() {
            let written = self.transport.try_write(&self.pending_out)?;
            if written == 0 {
                return Ok(false);
            }
            self.pending_out.drain(0..written);
        }
        Ok(true)
    }

    pub fn pending_output_len(&self) -> usize {
        self.pending_out.len()
    }

    pub fn try_receive_application_data(
        &mut self,
        accumulator: &mut Vec<u8>,
    ) -> Result<Option<Vec<u8>>, TlsError> {
        loop {
            if let Some((rec, n)) = take_buffered_record(accumulator)? {
                accumulator.drain(..n);

                if !self.tls12 && rec.content_type != ContentType::ApplicationData {
                    if rec.content_type == ContentType::ChangeCipherSpec {
                        continue;
                    }
                    return Err(TlsError::SignatureFail(
                        "unexpected plaintext record post-handshake".into(),
                    ));
                }
                check_record_sequence(self.server_app_seq)?;
                let (inner_ct, plaintext) = if self.tls12 {
                    let pt = crate::tls12::decrypt_record_tls12(
                        &self.server_app_keys.key,
                        &self.server_app_keys.iv,
                        self.server_app_seq,
                        rec.content_type as u8,
                        &rec.fragment,
                    )?;
                    (rec.content_type as u8, pt)
                } else {
                    aead_decrypt_record(&self.server_app_keys, self.server_app_seq, &rec.fragment)?
                };
                self.server_app_seq += 1;
                match inner_ct {
                    23 => return Ok(Some(plaintext)),
                    21 => return Err(crate::record::classify_alert(&plaintext)),
                    22 => {
                        self.consume_post_handshake(&plaintext)?;
                        continue;
                    }
                    _ => {
                        return Err(TlsError::SignatureFail(format!(
                            "unknown inner content type {}",
                            inner_ct
                        )))
                    }
                }
            } else {
                match self.transport.read_some(accumulator) {
                    Ok(_) => {
                        if accumulator.len() > MAX_CIPHERTEXT_LEN + 5 + 16
                            && decode_record(accumulator).is_err()
                        {
                            return Err(TlsError::SignatureFail(
                                "record buffer overflow without progress".into(),
                            ));
                        }
                    }
                    Err(TlsError::WouldBlock) => return Ok(None),
                    Err(e) => return Err(e),
                }
            }
        }
    }

    pub fn receive_application_data(
        &mut self,
        accumulator: &mut Vec<u8>,
    ) -> Result<Vec<u8>, TlsError> {
        loop {

            if let Some((rec, n)) = take_buffered_record(accumulator)? {
                let dbg = std::env::var("CRUFT_TLS_DEBUG").is_ok();
                if dbg {
                    eprintln!(
                        "[tls-c-new-1] record: ct={:?} frag_len={} seq={}",
                        rec.content_type,
                        rec.fragment.len(),
                        self.server_app_seq
                    );
                }
                accumulator.drain(..n);

                if !self.tls12 && rec.content_type != ContentType::ApplicationData {

                    if rec.content_type == ContentType::ChangeCipherSpec {
                        if dbg {
                            eprintln!("[tls-c-new-1]   ignored: ChangeCipherSpec");
                        }
                        continue;
                    }
                    return Err(TlsError::SignatureFail(
                        "unexpected plaintext record post-handshake".into(),
                    ));
                }
                check_record_sequence(self.server_app_seq)?;
                let dec = if self.tls12 {
                    crate::tls12::decrypt_record_tls12(
                        &self.server_app_keys.key,
                        &self.server_app_keys.iv,
                        self.server_app_seq,
                        rec.content_type as u8,
                        &rec.fragment,
                    )
                    .map(|pt| (rec.content_type as u8, pt))
                } else {
                    aead_decrypt_record(&self.server_app_keys, self.server_app_seq, &rec.fragment)
                };
                let (inner_ct, plaintext) = match dec {
                    Ok(x) => x,
                    Err(e) => {
                        if dbg {
                            eprintln!("[tls-c-new-1]   DECRYPT FAILED: {:?}", e);
                        }
                        return Err(e);
                    }
                };
                if dbg {
                    eprintln!(
                        "[tls-c-new-1]   decrypt OK: inner_ct={} pt_len={}",
                        inner_ct,
                        plaintext.len()
                    );
                }
                self.server_app_seq += 1;
                match inner_ct {
                    23   => return Ok(plaintext),
                    21   => return Err(crate::record::classify_alert(&plaintext)),
                    22   => {
                        self.consume_post_handshake(&plaintext)?;
                        if dbg {
                            let ht = plaintext.first().copied().unwrap_or(0);
                            eprintln!("[tls-c-new-1]   post-handshake handshake_type=0x{:02x} (4=NewSessionTicket, 24=KeyUpdate)", ht);
                        }
                        continue;
                    }
                    _ => return Err(TlsError::SignatureFail(
                        format!("unknown inner content type {}", inner_ct))),
                }
            } else {
                let dbg = std::env::var("CRUFT_TLS_DEBUG").is_ok();
                if dbg {
                    eprintln!(
                        "[tls-c-new-1] need more bytes; calling transport.read_some (acc={})",
                        accumulator.len()
                    );
                }
                let n = match self.transport.read_some(accumulator) {
                    Ok(n) => n,
                    Err(e) => {
                        if dbg {
                            eprintln!("[tls-c-new-1]   read_some FAILED: {:?}", e);
                        }
                        return Err(e);
                    }
                };
                if dbg {
                    eprintln!(
                        "[tls-c-new-1] transport.read_some → {} bytes (accumulator now {})",
                        n,
                        accumulator.len()
                    );
                }
                if accumulator.len() > MAX_CIPHERTEXT_LEN + 5 + 16
                    && decode_record(accumulator).is_err()
                {
                    return Err(TlsError::SignatureFail(
                        "record buffer overflow without progress".into(),
                    ));
                }
            }
        }
    }
}

pub fn initiate_handshake<T: TlsTransport>(
    transport: &mut T,
    hostname: &str,
    _trust_store: &TrustStore,
) -> Result<EphemeralEcdh, TlsError> {
    let ephemeral = EphemeralEcdh::generate()?;
    let mut client_random = [0u8; 32];
    rusty_web_crypto::get_random_values(&mut client_random)
        .map_err(|e| TlsError::SignatureFail(format!("RNG: {}", e)))?;
    let ch = ClientHelloParams {
        random: &client_random,
        legacy_session_id: &[],
        cipher_suites: ADMITTED_SERVER_CIPHER_SUITES,
        server_name: Some(hostname),
        supported_groups: ADMITTED_CLIENT_GROUPS,
        signature_algorithms: ADMITTED_CLIENT_SIGNATURE_ALGORITHMS,
        key_shares: &[(GROUP_SECP256R1, ephemeral.public_point.clone())],
        alpn: None,
        supported_versions: &[0x0304, 0x0303],
        session_ticket: None,
    };
    let ch_bytes = encode_client_hello(&ch)?;
    let record = TlsRecord {
        content_type: ContentType::Handshake,
        version: ProtocolVersion::LEGACY,
        fragment: ch_bytes,
    };
    transport.write_all(&encode_record(&record)?)?;
    Ok(ephemeral)
}

pub fn complete_handshake<T: TlsTransport>(
    transport: T,
    ephemerals: Vec<ClientEphemeral>,
    client_hello_handshake_msg: &[u8],
    trust_store: &TrustStore,
    hostname: &str,
    client_session_id: &[u8],
    offered_ticket: Option<crate::tls12::StoredTicket>,
    config: TlsClientConfig,
) -> Result<TlsSession<T>, TlsError> {
    complete_handshake_with_hello_retry(
        transport,
        ephemerals,
        client_hello_handshake_msg,
        trust_store,
        hostname,
        client_session_id,
        offered_ticket,
        None,
        config,
    )
}

pub fn complete_handshake_with_hello_retry<T: TlsTransport>(
    transport: T,
    ephemerals: Vec<ClientEphemeral>,
    client_hello_handshake_msg: &[u8],
    trust_store: &TrustStore,
    hostname: &str,
    client_session_id: &[u8],
    offered_ticket: Option<crate::tls12::StoredTicket>,
    hello_retry_context: Option<HelloRetryContext>,
    config: TlsClientConfig,
) -> Result<TlsSession<T>, TlsError> {
    complete_handshake_with_hello_retry_and_psk(
        transport,
        ephemerals,
        client_hello_handshake_msg,
        trust_store,
        hostname,
        client_session_id,
        offered_ticket,
        None,
        hello_retry_context,
        config,
    )
}

pub fn complete_handshake_with_hello_retry_and_psk<T: TlsTransport>(
    mut transport: T,
    mut ephemerals: Vec<ClientEphemeral>,
    client_hello_handshake_msg: &[u8],
    trust_store: &TrustStore,
    hostname: &str,
    client_session_id: &[u8],
    offered_ticket: Option<crate::tls12::StoredTicket>,
    offered_tls13_ticket: Option<Tls13StoredTicket>,
    hello_retry_context: Option<HelloRetryContext>,
    config: TlsClientConfig,
) -> Result<TlsSession<T>, TlsError> {
    let hash = HashAlgorithm::Sha256;
    let mut transcript = Vec::new();
    transcript.extend_from_slice(client_hello_handshake_msg);

    let dbg_hs = std::env::var("CRUFT_TLS_DEBUG").is_ok();
    let mut accumulator: Vec<u8> = Vec::new();
    let mut server_hello: Option<ServerHello> = None;
    let mut server_hello_handshake_msg: Vec<u8> = Vec::new();

    let mut server_hello_trailing: Vec<u8> = Vec::new();
    let mut saw_hello_retry_request = false;
    let mut phase1_iter = 0u32;
    while server_hello.is_none() {
        phase1_iter += 1;
        if dbg_hs {
            eprintln!(
                "[hs-phase1] iter={} acc_len={}",
                phase1_iter,
                accumulator.len()
            );
        }
        let (rec, n) = read_handshake_record(&mut transport, &mut accumulator)?;
        if dbg_hs {
            eprintln!(
                "[hs-phase1]   got record ct={:?} frag_len={}",
                rec.content_type,
                rec.fragment.len()
            );
        }
        accumulator.drain(..n);
        match rec.content_type {
            ContentType::ChangeCipherSpec => continue,
            ContentType::Handshake => {
                let mut pos = 0;
                while pos < rec.fragment.len() {
                    let (msg, used) = decode_handshake(&rec.fragment[pos..])?;
                    let msg_bytes = &rec.fragment[pos..pos + used];
                    pos += used;
                    if msg.msg_type == HandshakeType::ServerHello {
                        let decoded = decode_server_hello(&msg.body)?;

                        if decoded.is_hello_retry_request() {
                            if saw_hello_retry_request {
                                return Err(TlsError::SignatureFail(
                                    "received a second HelloRetryRequest".into(),
                                ));
                            }
                            let context = hello_retry_context.as_ref().ok_or_else(|| {
                                TlsError::SignatureFail("HelloRetryRequest is not supported".into())
                            })?;
                            if decoded.selected_version() != Some(0x0304) {
                                return Err(TlsError::SignatureFail(
                                    "HelloRetryRequest did not select TLS 1.3".into(),
                                ));
                            }
                            if decoded.find_extension(EXT_COOKIE).is_some()
                                && decoded.hello_retry_cookie().is_none()
                            {
                                return Err(TlsError::SignatureFail(
                                    "HelloRetryRequest has a malformed cookie".into(),
                                ));
                            }

                            let retry_hash = crate::server::suite_params(decoded.cipher_suite)
                                .map(|(retry_hash, _)| retry_hash)
                                .unwrap_or(hash);
                            let mut retry_prefix = hello_retry_transcript_prefix(
                                retry_hash,
                                client_hello_handshake_msg,
                            );
                            retry_prefix.extend_from_slice(msg_bytes);
                            let retry = match decoded.hello_retry_requested_group() {
                                Some(group) => {
                                    if context.initial_key_share_groups.contains(&group) {
                                        return Err(TlsError::SignatureFail("HelloRetryRequest requested an already-offered key share".into()));
                                    }
                                    let retry_ephemeral = ClientEphemeral::generate(group)?;
                                    let shares = vec![(
                                        retry_ephemeral.group(),
                                        retry_ephemeral.public_point().to_vec(),
                                    )];
                                    let retry = context.encode_retry(
                                        &shares,
                                        decoded.hello_retry_cookie(),
                                        &retry_prefix,
                                    )?;
                                    ephemerals = vec![retry_ephemeral];
                                    retry
                                }
                                None => {
                                    let cookie = decoded.hello_retry_cookie().ok_or_else(|| {
                                        TlsError::SignatureFail("HelloRetryRequest must request a group or carry a cookie".into())
                                    })?;
                                    let shares = ephemerals
                                        .iter()
                                        .map(|ephemeral| {
                                            (ephemeral.group(), ephemeral.public_point().to_vec())
                                        })
                                        .collect::<Vec<_>>();
                                    context.encode_cookie_retry(&shares, cookie, &retry_prefix)?
                                }
                            };
                            transport.write_all(&encode_record(&TlsRecord {
                                content_type: ContentType::Handshake,
                                version: ProtocolVersion::LEGACY,
                                fragment: retry.clone(),
                            })?)?;
                            transcript = retry_prefix;
                            transcript.extend_from_slice(&retry);
                            saw_hello_retry_request = true;
                            continue;
                        }
                        server_hello = Some(decoded);
                        server_hello_handshake_msg = msg_bytes.to_vec();
                        transcript.extend_from_slice(msg_bytes);
                        server_hello_trailing = rec.fragment[pos..].to_vec();
                        break;
                    } else {
                        return Err(TlsError::SignatureFail(format!(
                            "unexpected handshake type {:?} before ServerHello",
                            msg.msg_type
                        )));
                    }
                }
            }
            ContentType::Alert => {
                return Err(crate::record::classify_alert(&rec.fragment));
            }
            _ => {
                return Err(TlsError::SignatureFail(
                    "unexpected content type before ServerHello".into(),
                ))
            }
        }
    }
    let sh = server_hello.ok_or(TlsError::SignatureFail(
        "peer closed before ServerHello".into(),
    ))?;
    let _ = server_hello_handshake_msg;

    if saw_hello_retry_request && sh.selected_version() != Some(0x0304) {
        return Err(TlsError::SignatureFail(
            "post-HelloRetryRequest ServerHello did not select TLS 1.3".into(),
        ));
    }

    match sh.selected_version() {
        Some(0x0304) if config.admits_protocol_version(0x0304) => {   }
        Some(0x0304) => {
            return Err(TlsError::SignatureFail(
                "server selected TLS version outside configured bounds".into(),
            ));
        }
        Some(0x0303) => {
            if !config.admits_protocol_version(0x0303) {
                return Err(TlsError::SignatureFail(
                    "server selected TLS version outside configured bounds".into(),
                ));
            }

            if config.admits_protocol_version(0x0304) && sh.has_tls13_downgrade_sentinel() {
                return Err(TlsError::SignatureFail(
                    "TLS 1.3 downgrade sentinel present in TLS 1.2 ServerHello".into(),
                ));
            }

            if client_hello_handshake_msg.len() < 38 {
                return Err(TlsError::SignatureFail(
                    "ClientHello too short for client_random".into(),
                ));
            }
            let mut cr = [0u8; 32];
            cr.copy_from_slice(&client_hello_handshake_msg[6..38]);

            return crate::tls12::complete_handshake_tls12(
                transport,
                &sh,
                ephemerals,
                &cr,
                transcript,
                accumulator,
                server_hello_trailing,
                trust_store,
                hostname,
                client_session_id,
                offered_ticket,
                config,
            );
        }
        other => {
            return Err(TlsError::SignatureFail(format!(
                "server selected unsupported TLS version {other:?}"
            )));
        }
    }

    if !is_admitted_client_cipher_suite(sh.cipher_suite) {
        return Err(TlsError::SignatureFail(format!(
            "server selected unsupported cipher 0x{:04x}",
            sh.cipher_suite
        )));
    }
    let (hash, key_len) = crate::server::suite_params(sh.cipher_suite).map_err(|_| {
        TlsError::SignatureFail(format!(
            "server selected unsupported cipher 0x{:04x}",
            sh.cipher_suite
        ))
    })?;
    let (group, server_pub) = sh.server_key_share().ok_or(TlsError::SignatureFail(
        "ServerHello missing key_share".into(),
    ))?;
    let ephemeral = ephemerals
        .into_iter()
        .find(|ephemeral| ephemeral.group() == group)
        .ok_or_else(|| {
            TlsError::SignatureFail(format!(
                "server selected group 0x{group:04x} without a matching client key_share"
            ))
        })?;
    let profile_sh = std::env::var("CRUFT_TLS_PROFILE").is_ok();
    let t_sh = std::time::Instant::now();
    let mut dhe = ephemeral.shared_secret(server_pub)?;
    if profile_sh {
        eprintln!("[wc-ext-14] ECDH shared_secret: {:?}", t_sh.elapsed());
    }
    let offered_psk = match (offered_tls13_ticket.as_ref(), sh.selected_psk_identity()) {
        (Some(ticket), Some(0)) => Some(ticket.psk.as_ref()),
        (Some(_), Some(_)) => {
            return Err(TlsError::SignatureFail(
                "server selected an unoffered TLS 1.3 PSK identity".into(),
            ))
        }
        (Some(_), None) => None,
        (None, Some(_)) => {
            return Err(TlsError::SignatureFail(
                "server selected TLS 1.3 PSK without an offer".into(),
            ))
        }
        (None, None) => None,
    };
    let schedule_result = match offered_psk {
        Some(psk) => KeySchedule::new_with_psk(hash, psk, &dhe, &hash.digest(&transcript)),
        None => KeySchedule::new(hash, &dhe, &hash.digest(&transcript)),
    };
    volatile_wipe_secret_bytes(&mut dhe);
    let schedule = schedule_result?;
    let resumed_psk = offered_psk.is_some();
    let transcript_hash_sh = hash.digest(&transcript);
    let server_hs_secret = schedule.server_handshake_traffic(&transcript_hash_sh)?;
    let client_hs_secret = schedule.client_handshake_traffic(&transcript_hash_sh)?;
    let server_hs_keys = derive_traffic_keys(hash, &server_hs_secret, key_len, 12)?;
    let client_hs_keys = derive_traffic_keys(hash, &client_hs_secret, key_len, 12)?;

    let mut server_seq: u64 = 0;
    let mut handshake_buffer: Vec<u8> = Vec::new();
    let mut server_certs: Vec<rusty_x509::Certificate> = Vec::new();
    let mut selected_alpn: Option<Vec<u8>> = None;
    let mut got_finished = false;
    let mut transcript_through_cv: Option<Vec<u8>> = None;
    let mut transcript_through_finished: Option<Vec<u8>> = None;
    let mut peer_finished: Option<Vec<u8>> = None;

    let mut phase3_iter = 0u32;
    'outer: while !got_finished {
        phase3_iter += 1;
        if dbg_hs {
            eprintln!(
                "[hs-phase3] iter={} acc_len={} hb_len={} seq={}",
                phase3_iter,
                accumulator.len(),
                handshake_buffer.len(),
                server_seq
            );
        }
        let (rec, n) = read_handshake_record(&mut transport, &mut accumulator)?;
        if dbg_hs {
            eprintln!(
                "[hs-phase3]   record ct={:?} frag_len={}",
                rec.content_type,
                rec.fragment.len()
            );
        }
        accumulator.drain(..n);
        if rec.content_type == ContentType::ChangeCipherSpec {
            continue;
        }
        if rec.content_type != ContentType::ApplicationData {
            return Err(TlsError::SignatureFail(
                "unexpected plaintext in handshake phase".into(),
            ));
        }
        let (inner_ct, plaintext) =
            aead_decrypt_record(&server_hs_keys, server_seq, &rec.fragment)?;
        if dbg_hs {
            eprintln!(
                "[hs-phase3]   decrypted: inner_ct={} pt_len={}",
                inner_ct,
                plaintext.len()
            );
        }
        server_seq += 1;
        if inner_ct != 22

        {
            return Err(TlsError::SignatureFail(format!(
                "expected Handshake inner type, got {}",
                inner_ct
            )));
        }
        append_handshake_fragment(&mut handshake_buffer, &plaintext)?;

        let mut drain_iter = 0u32;
        loop {
            drain_iter += 1;
            if dbg_hs {
                eprintln!(
                    "[hs-phase3-drain] iter={} hb_len={}",
                    drain_iter,
                    handshake_buffer.len()
                );
            }
            let (msg, used) = match decode_handshake(&handshake_buffer) {
                Ok(p) => p,
                Err(TlsError::UnexpectedEnd) => {
                    if dbg_hs {
                        eprintln!("[hs-phase3-drain]   incomplete handshake (continue 'outer for more bytes)");
                    }
                    continue 'outer;
                }
                Err(error) => return Err(error),
            };
            if dbg_hs {
                eprintln!(
                    "[hs-phase3-drain]   msg_type={:?} used={}",
                    msg.msg_type, used
                );
            }
            let msg_bytes = handshake_buffer[..used].to_vec();
            handshake_buffer.drain(..used);
            transcript.extend_from_slice(&msg_bytes);
            match msg.msg_type {
                HandshakeType::EncryptedExtensions => {
                    selected_alpn = parse_encrypted_extensions_alpn(&msg.body)?;
                }
                HandshakeType::Certificate => {
                    if resumed_psk {
                        return Err(TlsError::SignatureFail(
                            "TLS 1.3 PSK-resumed server sent Certificate".into(),
                        ));
                    }
                    server_certs = parse_certificate_message(&msg.body)?;
                    if server_certs.is_empty() {
                        return Err(TlsError::SignatureFail("server sent zero certs".into()));
                    }

                    if !config.insecure_skip_certificate_validation {
                        let leaf = server_certs
                            .first()
                            .ok_or(TlsError::SignatureFail("server sent zero certs".into()))?;
                        let intermediates: Vec<_> = server_certs.iter().skip(1).cloned().collect();
                        if config.skip_hostname_validation {
                            crate::store::chain_walk(leaf, &intermediates, trust_store, 8)
                                .and_then(|_| {
                                    crate::store::validate_certificate_time(
                                        leaf,
                                        std::time::SystemTime::now(),
                                    )
                                })
                                .and_then(|_| crate::store::validate_server_auth_eku(leaf))?;
                        } else {
                            crate::store::validate_server_certificate(
                                leaf,
                                &intermediates,
                                trust_store,
                                8,
                                hostname,
                                std::time::SystemTime::now(),
                            )?;
                        }
                    }
                }
                HandshakeType::CertificateVerify => {
                    if resumed_psk {
                        return Err(TlsError::SignatureFail(
                            "TLS 1.3 PSK-resumed server sent CertificateVerify".into(),
                        ));
                    }

                    if msg.body.len() < 4 {
                        return Err(TlsError::SignatureFail(
                            "CertificateVerify body too short".into(),
                        ));
                    }
                    let scheme = ((msg.body[0] as u16) << 8) | (msg.body[1] as u16);
                    let sig_len = ((msg.body[2] as usize) << 8) | (msg.body[3] as usize);
                    if msg.body.len() < 4 + sig_len {
                        return Err(TlsError::SignatureFail(
                            "CertificateVerify truncated".into(),
                        ));
                    }
                    let signature = &msg.body[4..4 + sig_len];

                    let mut tbs = Vec::new();
                    tbs.extend_from_slice(&[0x20u8; 64]);
                    tbs.extend_from_slice(b"TLS 1.3, server CertificateVerify");
                    tbs.push(0x00);

                    let cv_len = msg_bytes.len();
                    let mut transcript_through_cert = transcript.clone();
                    transcript_through_cert.truncate(transcript.len() - cv_len);
                    tbs.extend_from_slice(&hash.digest(&transcript_through_cert));

                    let leaf = server_certs.first().ok_or(TlsError::SignatureFail(
                        "CertificateVerify before Certificate".into(),
                    ))?;
                    if dbg_hs {
                        eprintln!("[hs-cv] scheme=0x{:04x} sig_len={}", scheme, sig_len);
                    }
                    let profile_cv = std::env::var("CRUFT_TLS_PROFILE").is_ok();
                    let t_cv = std::time::Instant::now();
                    verify_certificate_verify_signature(
                        scheme,
                        &leaf.subject_public_key_info,
                        &tbs,
                        signature,
                    )?;
                    if profile_cv {
                        eprintln!(
                            "[wc-ext-14] CertificateVerify scheme=0x{:04x}: {:?}",
                            scheme,
                            t_cv.elapsed()
                        );
                    }
                    transcript_through_cv = Some(transcript.clone());
                }
                HandshakeType::Finished => {

                    let th_through_cv = if resumed_psk {
                        let mut transcript_before_finished = transcript.clone();
                        transcript_before_finished.truncate(transcript.len() - msg_bytes.len());
                        transcript_before_finished
                    } else {
                        transcript_through_cv
                            .clone()
                            .ok_or(TlsError::SignatureFail(
                                "Finished before CertificateVerify".into(),
                            ))?
                    };

                    let th = hash.digest(&th_through_cv);
                    let expected = finished_mac(hash, &server_hs_secret, &th)?;
                    if !finished_verify_data_equal(&msg.body, &expected) {
                        return Err(TlsError::SignatureFail(
                            "server Finished MAC mismatch".into(),
                        ));
                    }
                    peer_finished = Some(msg.body.clone());
                    transcript_through_finished = Some(transcript.clone());
                    got_finished = true;
                    break;
                }
                _ => {
                    return Err(TlsError::SignatureFail(format!(
                        "unexpected handshake type {:?} in encrypted phase",
                        msg.msg_type
                    )));
                }
            }
        }
    }

    let mut peer_chain_verified = resumed_psk;
    let mut peer_verification_error = None;
    if !resumed_psk {
        let leaf = server_certs
            .first()
            .ok_or(TlsError::SignatureFail("no leaf cert".into()))?;
        let intermediates: Vec<_> = server_certs.iter().skip(1).cloned().collect();
        let profile = std::env::var("CRUFT_TLS_PROFILE").is_ok();
        let t0 = std::time::Instant::now();

        if config.insecure_skip_certificate_validation {
            let chain_verdict = crate::store::chain_walk(leaf, &intermediates, trust_store, 8)
                .and_then(|_| {
                    crate::store::validate_certificate_time(leaf, std::time::SystemTime::now())
                })
                .and_then(|_| crate::store::validate_server_auth_eku(leaf));
            peer_chain_verified = chain_verdict.is_ok();
            peer_verification_error = chain_verdict.err();
            if peer_verification_error.is_none() && !config.skip_hostname_validation {
                peer_verification_error = validate_server_certificate(
                    leaf,
                    &intermediates,
                    trust_store,
                    8,
                    hostname,
                    std::time::SystemTime::now(),
                )
                .err();
            }
        } else {
            let chain_verdict = if config.skip_hostname_validation {
                crate::store::chain_walk(leaf, &intermediates, trust_store, 8)
                    .and_then(|_| {
                        crate::store::validate_certificate_time(leaf, std::time::SystemTime::now())
                    })
                    .and_then(|_| crate::store::validate_server_auth_eku(leaf))
            } else {
                validate_server_certificate(
                    leaf,
                    &intermediates,
                    trust_store,
                    8,
                    hostname,
                    std::time::SystemTime::now(),
                )
            };
            peer_chain_verified = chain_verdict.is_ok();
            peer_verification_error = chain_verdict.err();
            if !config.defer_strict_verification_error {
                if let Some(error) = peer_verification_error.as_ref() {
                    return Err(error.clone());
                }
            }
        }
        if profile {
            eprintln!(
                "[wc-ext-14] chain_walk total: {:?} ({} intermediates + 1 leaf)",
                t0.elapsed(),
                intermediates.len()
            );
        }
    }

    let transcript_sf = transcript_through_finished.ok_or(TlsError::SignatureFail(
        "encrypted handshake ended before Finished".into(),
    ))?;
    let th_sf = hash.digest(&transcript_sf);
    let client_app_secret = schedule.client_application_traffic(&th_sf)?;
    let server_app_secret = schedule.server_application_traffic(&th_sf)?;
    let exporter_master_secret = schedule.exporter_master_secret(&th_sf)?;
    let client_app_keys = derive_traffic_keys(hash, &client_app_secret, key_len, 12)?;
    let server_app_keys = derive_traffic_keys(hash, &server_app_secret, key_len, 12)?;

    let client_finished_mac = finished_mac(hash, &client_hs_secret, &th_sf)?;
    let local_finished = client_finished_mac.clone();
    let cf_msg = HandshakeMessage {
        msg_type: HandshakeType::Finished,
        body: client_finished_mac,
    };
    let cf_bytes = encode_handshake(&cf_msg);
    let mut transcript_through_client_finished = transcript_sf;
    transcript_through_client_finished.extend_from_slice(&cf_bytes);
    let tls13_resumption_master_secret =
        schedule.resumption_master_secret(&hash.digest(&transcript_through_client_finished))?;
    let cf_ct = aead_encrypt_record(&client_hs_keys, 0, ContentType::Handshake as u8, &cf_bytes)?;
    let cf_record = TlsRecord {
        content_type: ContentType::ApplicationData,
        version: ProtocolVersion::LEGACY,
        fragment: cf_ct,
    };
    transport.write_all(&encode_record(&cf_record)?)?;

    Ok(TlsSession {
        transport,
        client_app_keys,
        server_app_keys,
        client_app_seq: 0,
        server_app_seq: 0,
        hash,
        tls12: false,
        cipher_suite: sh.cipher_suite,
        selected_group: group,
        selected_alpn,
        peer_certificate: server_certs.first().cloned(),
        peer_certificate_chain: server_certs,
        peer_chain_verified,
        peer_verification_error,
        keylog: {

            let client_random = client_hello_handshake_msg
                .get(6..38)
                .unwrap_or(&[])
                .to_vec();
            vec![
                nss_keylog_line(
                    "CLIENT_HANDSHAKE_TRAFFIC_SECRET",
                    &client_random,
                    &client_hs_secret,
                ),
                nss_keylog_line(
                    "SERVER_HANDSHAKE_TRAFFIC_SECRET",
                    &client_random,
                    &server_hs_secret,
                ),
                nss_keylog_line(
                    "CLIENT_TRAFFIC_SECRET_0",
                    &client_random,
                    &client_app_secret,
                ),
                nss_keylog_line(
                    "SERVER_TRAFFIC_SECRET_0",
                    &client_random,
                    &server_app_secret,
                ),
                nss_keylog_line("EXPORTER_SECRET", &client_random, &exporter_master_secret),
            ]
        },
        exporter_master_secret: Some(exporter_master_secret.into()),
        local_finished: Some(local_finished),
        peer_finished,
        session_reused: resumed_psk,
        session_ticket: None,
        tls13_resumption_master_secret: Some(tls13_resumption_master_secret.into()),
        tls13_new_session_ticket: None,
        tls13_new_session_tickets: Vec::new(),
        post_handshake_buffer: Vec::new(),
        pending_out: Vec::new(),
    })
}

fn parse_encrypted_extensions_alpn(body: &[u8]) -> Result<Option<Vec<u8>>, TlsError> {
    if body.len() < 2 {
        return Err(TlsError::UnexpectedEnd);
    }
    let ext_len = ((body[0] as usize) << 8) | body[1] as usize;
    if body.len() < 2 + ext_len {
        return Err(TlsError::UnexpectedEnd);
    }
    if body.len() != 2 + ext_len {
        return Err(TlsError::SignatureFail(
            "trailing bytes after TLS 1.3 EncryptedExtensions".into(),
        ));
    }
    let exts = crate::client::decode_extensions(&body[2..2 + ext_len])?;
    for (typ, data) in exts {
        if typ != crate::client::EXT_ALPN {
            continue;
        }
        if data.len() < 3 {
            return Err(TlsError::UnexpectedEnd);
        }
        let list_len = ((data[0] as usize) << 8) | data[1] as usize;
        if data.len() < 2 + list_len || list_len == 0 {
            return Err(TlsError::UnexpectedEnd);
        }
        if data.len() != 2 + list_len {
            return Err(TlsError::SignatureFail(
                "trailing bytes after TLS 1.3 ALPN list".into(),
            ));
        }
        let name_len = data[2] as usize;
        if data.len() < 3 + name_len {
            return Err(TlsError::UnexpectedEnd);
        }
        if data.len() != 3 + name_len {
            return Err(TlsError::SignatureFail(
                "TLS 1.3 ALPN must select exactly one protocol".into(),
            ));
        }
        return Ok(Some(data[3..3 + name_len].to_vec()));
    }
    Ok(None)
}

pub fn parse_certificate_message(body: &[u8]) -> Result<Vec<X509Cert>, TlsError> {
    if body.is_empty() {
        return Err(TlsError::UnexpectedEnd);
    }
    let ctx_len = body[0] as usize;
    if body.len() < 1 + ctx_len + 3 {
        return Err(TlsError::UnexpectedEnd);
    }
    let list_start = 1 + ctx_len;
    let list_len = ((body[list_start] as usize) << 16)
        | ((body[list_start + 1] as usize) << 8)
        | (body[list_start + 2] as usize);
    let mut pos = list_start + 3;
    let list_end = pos + list_len;
    if body.len() < list_end {
        return Err(TlsError::UnexpectedEnd);
    }
    if body.len() != list_end {
        return Err(TlsError::SignatureFail(
            "trailing bytes after TLS 1.3 Certificate list".into(),
        ));
    }
    let mut certs = Vec::new();
    while pos < list_end {
        if body.len() < pos + 3 {
            return Err(TlsError::UnexpectedEnd);
        }
        let cert_len = ((body[pos] as usize) << 16)
            | ((body[pos + 1] as usize) << 8)
            | (body[pos + 2] as usize);
        pos += 3;
        if body.len() < pos + cert_len {
            return Err(TlsError::UnexpectedEnd);
        }
        let cert =
            rusty_x509::parse_certificate(&body[pos..pos + cert_len]).map_err(TlsError::X509)?;
        certs.push(cert);
        pos += cert_len;

        if body.len() < pos + 2 {
            return Err(TlsError::UnexpectedEnd);
        }
        let ext_len = ((body[pos] as usize) << 8) | (body[pos + 1] as usize);
        let ext_end = pos + 2 + ext_len;
        if ext_end > list_end {
            return Err(TlsError::UnexpectedEnd);
        }
        pos = ext_end;
    }
    Ok(certs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_extensions_alpn_requires_exact_vectors() {
        assert!(parse_encrypted_extensions_alpn(&[0, 0]).is_ok());
        assert!(parse_encrypted_extensions_alpn(&[0, 0, 0]).is_err());
        let alpn_tail = [0, 9, 0, 16, 0, 5, 0, 3, 2, b'h', b'2', 0];
        assert!(parse_encrypted_extensions_alpn(&alpn_tail).is_err());
    }

    #[test]
    fn certificate_message_requires_exact_list_consumption() {
        assert!(parse_certificate_message(&[0, 0, 0, 0]).is_ok());
        assert!(parse_certificate_message(&[0, 0, 0, 0, 0]).is_err());
    }

    struct TestTransport;

    impl TlsTransport for TestTransport {
        fn write_all(&mut self, _bytes: &[u8]) -> Result<(), TlsError> {
            Ok(())
        }

        fn read_some(&mut self, _buf: &mut Vec<u8>) -> Result<usize, TlsError> {
            Err(TlsError::WouldBlock)
        }
    }

    struct BytesThenStopTransport {
        bytes: Option<Vec<u8>>,
        reads: usize,
    }

    impl TlsTransport for BytesThenStopTransport {
        fn write_all(&mut self, _bytes: &[u8]) -> Result<(), TlsError> {
            Ok(())
        }

        fn read_some(&mut self, buf: &mut Vec<u8>) -> Result<usize, TlsError> {
            self.reads += 1;
            match self.bytes.take() {
                Some(bytes) => {
                    let len = bytes.len();
                    buf.extend_from_slice(&bytes);
                    Ok(len)
                }
                None => Err(TlsError::WouldBlock),
            }
        }
    }

    #[test]
    fn handshake_record_reader_rejects_oversized_header_without_retrying() {
        let mut transport = BytesThenStopTransport {

            bytes: Some(vec![22, 3, 3, 0x41, 0x01]),
            reads: 0,
        };
        let err = read_handshake_record(&mut transport, &mut Vec::new()).unwrap_err();
        assert!(matches!(err, TlsError::FragmentTooLong(16_641)));
        assert_eq!(transport.reads, 1);
    }

    #[test]
    fn handshake_fragment_reassembly_refuses_excess_before_append() {
        let mut fragments = vec![0; MAX_HANDSHAKE_MESSAGE_LEN - 1];
        let err = append_handshake_fragment(&mut fragments, &[0, 0]).unwrap_err();
        assert!(matches!(
            err,
            TlsError::SignatureFail(message) if message == "TLS handshake message exceeds wire limit"
        ));
        assert_eq!(fragments.len(), MAX_HANDSHAKE_MESSAGE_LEN - 1);
    }

    #[test]
    fn application_record_reader_rejects_malformed_header_without_transport_retry() {
        let oversized_header = vec![23, 3, 3, 0x41, 0x01];
        let mut nonblocking = tls13_session();
        assert!(matches!(
            nonblocking.try_receive_application_data(&mut oversized_header.clone()),
            Err(TlsError::FragmentTooLong(16_641))
        ));

        let mut blocking = tls13_session();
        assert!(matches!(
            blocking.receive_application_data(&mut oversized_header.clone()),
            Err(TlsError::FragmentTooLong(16_641))
        ));
    }

    struct ClientHelloProbeTransport {
        writes: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    }

    impl TlsTransport for ClientHelloProbeTransport {
        fn write_all(&mut self, bytes: &[u8]) -> Result<(), TlsError> {
            self.writes.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }

        fn read_some(&mut self, _buf: &mut Vec<u8>) -> Result<usize, TlsError> {
            Err(TlsError::WouldBlock)
        }
    }

    #[test]
    fn caller_owned_transport_emits_client_hello_before_waiting_for_peer() {
        let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let err = match tls_handshake_with_transport_and_ticket(
            ClientHelloProbeTransport {
                writes: writes.clone(),
            },
            "fixture.cruft.test",
            &TrustStore::new(),
            None,
            TlsClientConfig::insecure_no_verify(),
            Tls12TicketOffer::Disabled,
        ) {
            Err(err) => err,
            Ok(_) => panic!("probe transport cannot complete without a peer"),
        };

        assert!(matches!(err, TlsError::WouldBlock));
        let (record, used) = decode_record(&writes.lock().unwrap()).unwrap();
        assert_eq!(used, writes.lock().unwrap().len());
        assert_eq!(record.content_type, ContentType::Handshake);
    }

    fn probe_client_hello(config: TlsClientConfig) -> crate::server::ClientHello {
        let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let _ = tls_handshake_with_transport_and_ticket(
            ClientHelloProbeTransport {
                writes: writes.clone(),
            },
            "fixture.cruft.test",
            &TrustStore::new(),
            None,
            config,
            Tls12TicketOffer::Disabled,
        );
        let (record, _) = decode_record(&writes.lock().unwrap()).unwrap();
        crate::server::decode_client_hello(&decode_handshake(&record.fragment).unwrap().0.body)
            .unwrap()
    }

    #[test]
    fn hybrid_policy_and_default_advertise_their_groups_in_order() {
        let ch = probe_client_hello(
            TlsClientConfig::insecure_no_verify()
                .with_named_group_fallback(GROUP_X25519MLKEM768, GROUP_SECP256R1),
        );
        assert_eq!(
            ch.supported_groups(),
            vec![GROUP_X25519MLKEM768, GROUP_SECP256R1]
        );
        let shares = ch.key_shares();
        assert_eq!(
            shares.iter().map(|(group, _)| *group).collect::<Vec<_>>(),
            vec![GROUP_X25519MLKEM768, GROUP_SECP256R1]
        );
        assert_eq!(shares[0].1.len(), 1216);

        let ch = probe_client_hello(
            TlsClientConfig::insecure_no_verify().with_named_group(GROUP_X25519MLKEM768),
        );
        assert_eq!(ch.supported_groups(), vec![GROUP_X25519MLKEM768]);

        let ch = probe_client_hello(TlsClientConfig::insecure_no_verify());
        assert_eq!(ch.supported_groups(), DEFAULT_ADVERTISED_GROUPS.to_vec());
        assert_eq!(
            ch.key_shares()
                .iter()
                .map(|(group, _)| *group)
                .collect::<Vec<_>>(),
            vec![GROUP_X25519MLKEM768, GROUP_X25519]
        );

        let ch = probe_client_hello(
            TlsClientConfig::insecure_no_verify().with_named_group(GROUP_X25519),
        );
        assert_eq!(
            ch.key_shares()
                .iter()
                .map(|(group, _)| *group)
                .collect::<Vec<_>>(),
            vec![GROUP_X25519]
        );
    }

    fn tls13_session() -> TlsSession<TestTransport> {
        tls13_session_with(TestTransport)
    }

    struct ThrottledTransport {
        budget: usize,
        wire: Vec<u8>,
    }

    impl TlsTransport for ThrottledTransport {
        fn write_all(&mut self, _bytes: &[u8]) -> Result<(), TlsError> {
            unreachable!("protected records use try_write")
        }
        fn read_some(&mut self, _buf: &mut Vec<u8>) -> Result<usize, TlsError> {
            Err(TlsError::WouldBlock)
        }
        fn try_write(&mut self, bytes: &[u8]) -> Result<usize, TlsError> {
            let n = bytes.len().min(self.budget);
            self.budget -= n;
            self.wire.extend_from_slice(&bytes[..n]);
            Ok(n)
        }
    }

    #[test]
    fn channel_transport_round_trips_and_reports_would_block_and_eof() {
        let (mut transport, peer) = TcpTlsTransport::channel_pair();

        assert_eq!(transport.try_write(b"hello").unwrap(), 5);
        assert_eq!(peer.from_tls.try_recv().unwrap(), b"hello".to_vec());

        peer.to_tls.send(b"abc".to_vec()).unwrap();
        let mut buf = Vec::new();
        assert_eq!(transport.read_some(&mut buf).unwrap(), 3);
        assert_eq!(buf, b"abc");

        transport.set_nonblocking(true).unwrap();
        assert!(matches!(
            transport.read_some(&mut buf),
            Err(TlsError::WouldBlock)
        ));

        peer.to_tls.send(Vec::new()).unwrap();
        assert!(matches!(
            transport.read_some(&mut buf),
            Err(TlsError::UnexpectedEnd)
        ));
        assert!(matches!(
            transport.read_some(&mut buf),
            Err(TlsError::UnexpectedEnd)
        ));

        transport.shutdown_write().unwrap();
        assert!(peer.from_tls.try_recv().unwrap().is_empty());
    }

    #[test]
    fn channel_transport_disconnect_is_eof() {
        let (mut transport, peer) = TcpTlsTransport::channel_pair();
        transport.set_nonblocking(true).unwrap();
        drop(peer);
        let mut buf = Vec::new();
        assert!(matches!(
            transport.read_some(&mut buf),
            Err(TlsError::UnexpectedEnd)
        ));
    }

    #[test]
    fn would_block_queues_protected_records_in_wire_order() {
        let mut session = tls13_session_with(ThrottledTransport {
            budget: 30,
            wire: Vec::new(),
        });
        session.send_application_data(&[1; 100]).unwrap();
        session.send_application_data(&[2; 100]).unwrap();

        assert_eq!(session.transport.wire.len(), 30);
        let queued = session.pending_output_len();
        assert!(queued > 0);
        assert!(!session.flush_pending().unwrap());
        session.transport.budget = usize::MAX;
        assert!(session.flush_pending().unwrap());
        assert_eq!(session.pending_output_len(), 0);
        assert_eq!(session.transport.wire.len(), 30 + queued);

        let first_len =
            u16::from_be_bytes([session.transport.wire[3], session.transport.wire[4]]) as usize;
        let second = &session.transport.wire[5 + first_len..];
        let second_len = u16::from_be_bytes([second[3], second[4]]) as usize;
        assert_eq!(second.len(), 5 + second_len);
    }

    fn tls13_session_with<T: TlsTransport>(transport: T) -> TlsSession<T> {
        TlsSession {
            transport,
            client_app_keys: TrafficKeys {
                key: vec![0; 16],
                iv: vec![0; 12],
            },
            server_app_keys: TrafficKeys {
                key: vec![0; 16],
                iv: vec![0; 12],
            },
            client_app_seq: 0,
            server_app_seq: 0,
            hash: HashAlgorithm::Sha256,
            tls12: false,
            cipher_suite: CIPHER_AES_128_GCM_SHA256,
            selected_group: GROUP_X25519,
            selected_alpn: None,
            peer_certificate: None,
            peer_certificate_chain: Vec::new(),
            peer_chain_verified: false,
            peer_verification_error: None,
            exporter_master_secret: None,
            keylog: Vec::new(),
            local_finished: None,
            peer_finished: None,
            session_reused: false,
            session_ticket: None,
            tls13_resumption_master_secret: Some(vec![0; 32].into()),
            tls13_new_session_ticket: None,
            tls13_new_session_tickets: Vec::new(),
            post_handshake_buffer: Vec::new(),
            pending_out: Vec::new(),
        }
    }

    #[test]
    fn post_handshake_ticket_reassembles_before_retention() {
        let body = [0, 0, 0, 60, 1, 2, 3, 4, 2, 0xaa, 0xbb, 0, 3, 1, 2, 3, 0, 0];
        let encoded = encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::NewSessionTicket,
            body: body.to_vec(),
        });
        let mut session = tls13_session();

        session.consume_post_handshake(&encoded[..5]).unwrap();
        assert!(session.tls13_new_session_ticket.is_none());
        session.consume_post_handshake(&encoded[5..]).unwrap();
        assert_eq!(
            session.tls13_new_session_ticket.as_ref().unwrap().ticket,
            [1, 2, 3]
        );
    }

    #[test]
    fn post_handshake_reassembly_refuses_chunked_oversized_message() {
        let mut session = tls13_session();
        let announced = MAX_POST_HANDSHAKE_MESSAGE_LEN as u32;
        session
            .consume_post_handshake(&[
                HandshakeType::NewSessionTicket as u8,
                (announced >> 16) as u8,
                (announced >> 8) as u8,
                announced as u8,
            ])
            .unwrap();
        session
            .consume_post_handshake(&vec![0; MAX_POST_HANDSHAKE_MESSAGE_LEN - 4])
            .unwrap();
        assert!(matches!(
            session.consume_post_handshake(&[0]),
            Err(TlsError::SignatureFail(message)) if message == "TLS post-handshake message exceeds admitted limit"
        ));
        assert!(session.post_handshake_buffer.is_empty());
    }

    #[test]
    fn post_handshake_key_update_fails_closed() {
        let mut session = tls13_session();
        let key_update = encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::KeyUpdate,
            body: vec![0],
        });
        assert!(matches!(
            session.consume_post_handshake(&key_update),
            Err(TlsError::SignatureFail(message)) if message == "TLS 1.3 KeyUpdate is not supported"
        ));
        assert!(session.post_handshake_buffer.is_empty());
    }

    #[test]
    fn post_handshake_tickets_remain_queued_in_wire_order() {
        let mut session = tls13_session();
        for ticket in [vec![1], vec![2]] {
            let message = encode_handshake(&HandshakeMessage {
                msg_type: HandshakeType::NewSessionTicket,
                body: encode_tls13_new_session_ticket(&Tls13NewSessionTicket {
                    lifetime_secs: 60,
                    age_add: 7,
                    nonce: vec![9],
                    ticket,
                })
                .unwrap(),
            });
            session.consume_post_handshake(&message).unwrap();
        }
        assert_eq!(session.tls13_new_session_tickets.len(), 2);
        assert_eq!(session.tls13_new_session_tickets[0].ticket, [1]);
        assert_eq!(session.tls13_new_session_tickets[1].ticket, [2]);
    }

    #[test]
    fn post_handshake_ticket_queue_refuses_third_ticket() {
        let mut session = tls13_session();
        for ticket in [vec![1], vec![2]] {
            let message = encode_handshake(&HandshakeMessage {
                msg_type: HandshakeType::NewSessionTicket,
                body: encode_tls13_new_session_ticket(&Tls13NewSessionTicket {
                    lifetime_secs: 60,
                    age_add: 7,
                    nonce: vec![9],
                    ticket,
                })
                .unwrap(),
            });
            session.consume_post_handshake(&message).unwrap();
        }
        let third = encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::NewSessionTicket,
            body: encode_tls13_new_session_ticket(&Tls13NewSessionTicket {
                lifetime_secs: 60,
                age_add: 7,
                nonce: vec![9],
                ticket: vec![3],
            })
            .unwrap(),
        });
        assert!(matches!(
            session.consume_post_handshake(&third),
            Err(TlsError::SignatureFail(message)) if message == "TLS 1.3 post-handshake ticket limit exceeded"
        ));
        assert_eq!(session.tls13_new_session_tickets.len(), 2);
    }

    #[test]
    fn post_handshake_ticket_precedes_and_preserves_application_data() {
        let mut session = tls13_session();
        let ticket = encode_handshake(&HandshakeMessage {
            msg_type: HandshakeType::NewSessionTicket,
            body: encode_tls13_new_session_ticket(&Tls13NewSessionTicket {
                lifetime_secs: 60,
                age_add: 7,
                nonce: vec![1],
                ticket: vec![2, 3, 4],
            })
            .unwrap(),
        });
        let ticket_ct = aead_encrypt_record(&session.server_app_keys, 0, 22, &ticket).unwrap();
        let app_ct = aead_encrypt_record(&session.server_app_keys, 1, 23, b"ok").unwrap();
        let mut records = encode_record(&TlsRecord {
            content_type: ContentType::ApplicationData,
            version: ProtocolVersion::LEGACY,
            fragment: ticket_ct,
        })
        .unwrap();
        records.extend_from_slice(
            &encode_record(&TlsRecord {
                content_type: ContentType::ApplicationData,
                version: ProtocolVersion::LEGACY,
                fragment: app_ct,
            })
            .unwrap(),
        );

        assert_eq!(
            session.try_receive_application_data(&mut records).unwrap(),
            Some(b"ok".to_vec())
        );
        assert_eq!(
            session.tls13_new_session_ticket.as_ref().unwrap().ticket,
            [2, 3, 4]
        );
        assert!(records.is_empty());
    }

    #[test]
    fn stored_ticket_requires_live_ticket_and_resumption_secret() {
        let mut session = tls13_session();
        assert!(session.tls13_stored_ticket(123).unwrap().is_none());
        session.tls13_new_session_ticket = Some(Tls13NewSessionTicket {
            lifetime_secs: 60,
            age_add: 7,
            nonce: vec![1, 2],
            ticket: vec![3, 4, 5],
        });
        let stored = session.tls13_stored_ticket(123).unwrap().unwrap();
        assert_eq!(stored.issued_unix_millis, 123);
        assert_eq!(stored.ticket.ticket, [3, 4, 5]);
        assert_eq!(stored.psk.len(), 32);
    }

    #[test]
    fn x25519_rejects_wrong_length_and_all_zero_shared_secrets() {
        let ephemeral = ClientEphemeral::X25519 {
            scalar: X25519EphemeralScalar([0x5a; 32]),
            public: Vec::new(),
        };
        assert!(matches!(
            ephemeral.shared_secret(&[0; 31]),
            Err(TlsError::SignatureFail(message)) if message == "server key_share not 32-byte X25519"
        ));
        assert!(matches!(
            ephemeral.shared_secret(&[0; 32]),
            Err(TlsError::SignatureFail(message)) if message == "X25519 key_share produced all-zero shared secret"
        ));
    }

    #[test]
    fn p256_rejects_off_curve_peer_key_share_before_derivation() {
        let ephemeral = EphemeralEcdh::generate().unwrap();
        let mut off_curve = [0u8; 65];
        off_curve[0] = 0x04;
        assert!(matches!(
            ephemeral.shared_secret(&off_curve),
            Err(TlsError::SignatureFail(message)) if message == "ECDH: peer public key not on curve"
        ));
    }

    #[test]
    fn volatile_secret_wipe_clears_stack_bytes() {
        let mut secret = [0xa5u8; 32];
        volatile_wipe_secret_bytes(&mut secret);
        assert_eq!(secret, [0u8; 32]);
    }

    #[test]
    fn retained_tls_secret_wipes_before_release() {
        let mut secret = TlsSecret::new(vec![0xa5; 32]);
        secret.wipe();
        assert!(secret.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn ephemeral_private_scalars_wipe_on_owned_cleanup() {
        let mut p256 = EphemeralEcdh::generate().unwrap();
        let mut p384 = EphemeralEcdh384::generate().unwrap();
        p256.private_scalar.fill(0xa5);
        p384.private_scalar.fill(0x5a);
        volatile_wipe_secret_bytes(&mut p256.private_scalar);
        volatile_wipe_secret_bytes(&mut p384.private_scalar);
        assert!(p256.private_scalar.iter().all(|byte| *byte == 0));
        assert!(p384.private_scalar.iter().all(|byte| *byte == 0));
    }
}
