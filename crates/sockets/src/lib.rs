
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

pub type AsyncListenerWake = Arc<dyn Fn() + Send + Sync + 'static>;

pub const MAX_HANDLES: usize = 4096;
pub const MAX_STREAM_HANDLES: usize = 2048;

enum Handle {
    Listener(ListenerHandle),
    Stream(StreamHandle),
    AsyncListener(AsyncListener),
    Udp(std::net::UdpSocket),
}

#[derive(Clone)]
enum StreamHandle {
    Tcp(Arc<TcpStream>),
    #[cfg(unix)]
    Unix(Arc<UnixStream>),
    #[cfg(unix)]
    Pipe(Arc<std::fs::File>),
}

pub enum StreamClone {
    Tcp(TcpStream),
    #[cfg(unix)]
    Unix(UnixStream),
}

impl StreamHandle {
    fn readiness_peek(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.peek(buf),
            #[cfg(unix)]
            Self::Unix(stream) => {
                let read = unsafe {
                    libc::recv(
                        stream.as_raw_fd(),
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        libc::MSG_PEEK,
                    )
                };
                if read < 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(read as usize)
                }
            }
            #[cfg(unix)]
            Self::Pipe(_) => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "readiness polling is only supported for sockets",
            )),
        }
    }

    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Tcp(stream) => {
                let mut stream = &**stream;
                stream.read(buf)
            }
            #[cfg(unix)]
            Self::Unix(stream) => {
                let mut stream = &**stream;
                stream.read(buf)
            }
            #[cfg(unix)]
            Self::Pipe(pipe) => {
                let mut pipe = &**pipe;
                pipe.read(buf)
            }
        }
    }

    fn write(&self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Tcp(stream) => {
                let mut stream = &**stream;
                stream.write(buf)
            }
            #[cfg(unix)]
            Self::Unix(stream) => {
                let mut stream = &**stream;
                stream.write(buf)
            }
            #[cfg(unix)]
            Self::Pipe(pipe) => {
                let mut pipe = &**pipe;
                pipe.write(buf)
            }
        }
    }

    fn write_all(&self, buf: &[u8]) -> std::io::Result<()> {
        match self {
            Self::Tcp(stream) => {
                let mut stream = &**stream;
                stream.write_all(buf)
            }
            #[cfg(unix)]
            Self::Unix(stream) => {
                let mut stream = &**stream;
                stream.write_all(buf)
            }
            #[cfg(unix)]
            Self::Pipe(pipe) => {
                let mut pipe = &**pipe;
                pipe.write_all(buf)
            }
        }
    }

    fn set_nonblocking(&self, on: bool) -> std::io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.set_nonblocking(on),
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_nonblocking(on),
            #[cfg(unix)]
            Self::Pipe(pipe) => {
                let fd = pipe.as_raw_fd();
                let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
                if flags < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let flags = if on {
                    flags | libc::O_NONBLOCK
                } else {
                    flags & !libc::O_NONBLOCK
                };
                if unsafe { libc::fcntl(fd, libc::F_SETFL, flags) } < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            }
        }
    }

    fn shutdown_write(&self) -> std::io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.shutdown(std::net::Shutdown::Write),
            #[cfg(unix)]
            Self::Unix(stream) => stream.shutdown(std::net::Shutdown::Write),
            #[cfg(unix)]
            Self::Pipe(_) => Ok(()),
        }
    }

    fn shutdown_both(&self) -> std::io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.shutdown(std::net::Shutdown::Both),
            #[cfg(unix)]
            Self::Unix(stream) => stream.shutdown(std::net::Shutdown::Both),
            #[cfg(unix)]
            Self::Pipe(_) => Ok(()),
        }
    }
}

struct ListenerHandle {
    socket: Arc<TcpListener>,
    accept_timeout: Option<Duration>,
}

struct AsyncListener {

    socket: Option<Arc<TcpListener>>,

    rx: Arc<Mutex<Receiver<AsyncEvent>>>,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    local_addr: String,

    cleanup_path: Option<(std::path::PathBuf, Option<(u64, u64)>)>,
    wake: Arc<Mutex<Option<AsyncListenerWake>>>,
}

#[derive(Debug, Clone)]
pub enum AsyncEvent {

    Connection { stream_id: u64, peer: String },

    Readable { stream_id: u64, timed_out: bool },

    Closed,

    Error(String),
}

struct Registry {
    next_id: u64,
    handles: HashMap<u64, Handle>,
}

fn registry() -> &'static Mutex<Registry> {
    static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
    REG.get_or_init(|| {
        Mutex::new(Registry {
            next_id: 1,
            handles: HashMap::new(),
        })
    })
}

fn udp_readiness() -> &'static Mutex<HashMap<u64, (std::net::UdpSocket, AsyncListenerWake)>> {
    static READY: OnceLock<Mutex<HashMap<u64, (std::net::UdpSocket, AsyncListenerWake)>>> =
        OnceLock::new();
    READY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn start_udp_readiness_reactor() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        std::thread::spawn(|| loop {
            let snapshot: Vec<(u64, std::net::UdpSocket, AsyncListenerWake)> = udp_readiness()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .filter_map(|(id, (socket, wake))| {
                    socket
                        .try_clone()
                        .ok()
                        .map(|socket| (*id, socket, wake.clone()))
                })
                .collect();
            let mut probe = [0u8; 1];
            let ready: Vec<u64> = snapshot
                .iter()
                .filter_map(|(id, socket, _)| match socket.peek_from(&mut probe) {
                    Ok(_) => Some(*id),
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                        ) =>
                    {
                        None
                    }
                    Err(_) => Some(*id),
                })
                .collect();
            if !ready.is_empty() {
                let mut interests = udp_readiness().lock().unwrap_or_else(|p| p.into_inner());
                for id in ready {
                    if let Some((_, wake)) = interests.remove(&id) {
                        wake();
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        });
    });
}

fn lock_registry() -> MutexGuard<'static, Registry> {
    registry()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

fn lock_rx(rx: &Mutex<Receiver<AsyncEvent>>) -> MutexGuard<'_, Receiver<AsyncEvent>> {
    rx.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn notify_listener_wake(wake: &Arc<Mutex<Option<AsyncListenerWake>>>) {
    let wake = wake
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    if let Some(wake) = wake {
        wake();
    }
}

fn put(h: Handle) -> Result<u64, SocketError> {
    let mut r = lock_registry();
    if r.handles.len() >= MAX_HANDLES {
        return Err(SocketError::ResourceLimit("handle registry full".into()));
    }
    if matches!(h, Handle::Stream(_)) {
        let streams = r
            .handles
            .values()
            .filter(|h| matches!(h, Handle::Stream(_)))
            .count();
        if streams >= MAX_STREAM_HANDLES {
            return Err(SocketError::ResourceLimit(
                "stream handle cap reached".into(),
            ));
        }
    }
    let id = r.next_id;
    r.next_id += 1;
    r.handles.insert(id, h);
    Ok(id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketError {
    Bind(String),
    Connect(String),
    Accept(String),
    Read(String),
    Write(String),
    ResourceLimit(String),
    UnsupportedPlatform,
    NotFound,
    WrongKind,
}

impl std::fmt::Display for SocketError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SocketError::Bind(s) => write!(f, "sockets: bind failed: {}", s),
            SocketError::Connect(s) => write!(f, "sockets: connect failed: {}", s),
            SocketError::Accept(s) => write!(f, "sockets: accept failed: {}", s),
            SocketError::Read(s) => write!(f, "sockets: read failed: {}", s),
            SocketError::Write(s) => write!(f, "sockets: write failed: {}", s),
            SocketError::ResourceLimit(s) => write!(f, "sockets: resource limit: {}", s),
            SocketError::UnsupportedPlatform => write!(f, "sockets: unsupported platform"),
            SocketError::NotFound => write!(f, "sockets: handle not in registry"),
            SocketError::WrongKind => write!(f, "sockets: handle is wrong kind"),
        }
    }
}

pub fn listener_bind(addr: &str) -> Result<(u64, String), SocketError> {
    let listener = TcpListener::bind(addr).map_err(|e| SocketError::Bind(e.to_string()))?;
    let local = listener
        .local_addr()
        .map_err(|e| SocketError::Bind(e.to_string()))?;
    let id = put(Handle::Listener(ListenerHandle {
        socket: Arc::new(listener),
        accept_timeout: None,
    }))?;
    Ok((id, local.to_string()))
}

pub fn listener_accept(id: u64) -> Result<(u64, String), SocketError> {
    let (listener, timeout) = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Listener(l) => (l.socket.clone(), l.accept_timeout),
            _ => return Err(SocketError::WrongKind),
        }
    };
    let (stream, peer) = accept_with_timeout(&listener, timeout)?;
    let stream_id = put(Handle::Stream(StreamHandle::Tcp(Arc::new(stream))))?;
    Ok((stream_id, peer.to_string()))
}

fn accept_with_timeout(
    listener: &TcpListener,
    timeout: Option<Duration>,
) -> Result<(TcpStream, SocketAddr), SocketError> {
    let Some(timeout) = timeout else {
        return listener
            .accept()
            .map_err(|e| SocketError::Accept(e.to_string()));
    };
    listener
        .set_nonblocking(true)
        .map_err(|e| SocketError::Accept(e.to_string()))?;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match listener.accept() {
            Ok(pair) => {
                let _ = listener.set_nonblocking(false);
                return Ok(pair);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if std::time::Instant::now() >= deadline {
                    let _ = listener.set_nonblocking(false);
                    return Err(SocketError::Accept("timed out".into()));
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(e) => {
                let _ = listener.set_nonblocking(false);
                return Err(SocketError::Accept(e.to_string()));
            }
        }
    }
}

pub fn listener_set_accept_timeout(id: u64, ms: u64) -> Result<(), SocketError> {
    let mut r = lock_registry();
    match r.handles.get_mut(&id).ok_or(SocketError::NotFound)? {
        Handle::Listener(l) => {
            l.accept_timeout = Some(Duration::from_millis(ms));
            Ok(())
        }
        _ => Err(SocketError::WrongKind),
    }
}

pub fn stream_connect(addr: &str) -> Result<u64, SocketError> {
    let stream = TcpStream::connect(addr).map_err(|e| SocketError::Connect(e.to_string()))?;
    put(Handle::Stream(StreamHandle::Tcp(Arc::new(stream))))
}

pub fn stream_connect_timeout(addr: &str, timeout_ms: u64) -> Result<u64, SocketError> {
    use std::net::ToSocketAddrs;

    let sa: SocketAddr = addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Connect(e.to_string()))?
        .next()
        .ok_or_else(|| SocketError::Connect("no addresses resolved".into()))?;
    let stream = TcpStream::connect_timeout(&sa, Duration::from_millis(timeout_ms))
        .map_err(|e| SocketError::Connect(e.to_string()))?;
    put(Handle::Stream(StreamHandle::Tcp(Arc::new(stream))))
}

#[cfg(unix)]
pub fn stream_connect_bound(local_addr: &str, peer_addr: &str) -> Result<u64, SocketError> {
    let local = local_addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .next()
        .ok_or_else(|| SocketError::Bind("no local addresses resolved".into()))?;
    let peer = peer_addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Connect(e.to_string()))?
        .next()
        .ok_or_else(|| SocketError::Connect("no peer addresses resolved".into()))?;
    put(Handle::Stream(StreamHandle::Tcp(Arc::new(
        tcp_connect_bound_std(local, peer)?,
    ))))
}

#[cfg(unix)]
pub fn tcp_connect_bound_std(
    local: SocketAddr,
    peer: SocketAddr,
) -> Result<TcpStream, SocketError> {
    if local.is_ipv4() != peer.is_ipv4() {
        return Err(SocketError::Bind(
            "local and peer address families differ".into(),
        ));
    }
    let domain = if local.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    let fd = stream_socket_cloexec(domain).map_err(|e| SocketError::Connect(e.to_string()))?;
    let bind_result = match local {
        SocketAddr::V4(address) => {
            let sockaddr = libc::sockaddr_in {
                #[cfg(target_os = "macos")]
                sin_len: std::mem::size_of::<libc::sockaddr_in>() as u8,
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: address.port().to_be(),
                sin_addr: libc::in_addr {
                    s_addr: u32::from_ne_bytes(address.ip().octets()),
                },
                sin_zero: [0; 8],
            };
            unsafe {
                libc::bind(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
        SocketAddr::V6(address) => {
            let sockaddr = libc::sockaddr_in6 {
                #[cfg(target_os = "macos")]
                sin6_len: std::mem::size_of::<libc::sockaddr_in6>() as u8,
                sin6_family: libc::AF_INET6 as libc::sa_family_t,
                sin6_port: address.port().to_be(),
                sin6_flowinfo: address.flowinfo(),
                sin6_addr: libc::in6_addr {
                    s6_addr: address.ip().octets(),
                },
                sin6_scope_id: address.scope_id(),
            };
            unsafe {
                libc::bind(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in6).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
    };
    if bind_result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let connect_result = match peer {
        SocketAddr::V4(address) => {
            let sockaddr = libc::sockaddr_in {
                #[cfg(target_os = "macos")]
                sin_len: std::mem::size_of::<libc::sockaddr_in>() as u8,
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: address.port().to_be(),
                sin_addr: libc::in_addr {
                    s_addr: u32::from_ne_bytes(address.ip().octets()),
                },
                sin_zero: [0; 8],
            };
            unsafe {
                libc::connect(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
        SocketAddr::V6(address) => {
            let sockaddr = libc::sockaddr_in6 {
                #[cfg(target_os = "macos")]
                sin6_len: std::mem::size_of::<libc::sockaddr_in6>() as u8,
                sin6_family: libc::AF_INET6 as libc::sa_family_t,
                sin6_port: address.port().to_be(),
                sin6_flowinfo: address.flowinfo(),
                sin6_addr: libc::in6_addr {
                    s6_addr: address.ip().octets(),
                },
                sin6_scope_id: address.scope_id(),
            };
            unsafe {
                libc::connect(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in6).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
    };
    if connect_result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Connect(error));
    }
    Ok(unsafe { TcpStream::from_raw_fd(fd) })
}

#[cfg(not(unix))]
pub fn tcp_connect_bound_std(
    _local: SocketAddr,
    peer: SocketAddr,
) -> Result<TcpStream, SocketError> {
    TcpStream::connect(peer).map_err(|e| SocketError::Connect(e.to_string()))
}

pub fn stream_connect_options(
    peer_addr: &str,
    local_address: Option<&str>,
    local_port: Option<u16>,
    timeout_ms: Option<u64>,
) -> Result<u64, SocketError> {
    if local_address.is_none() && local_port.is_none() {
        return match timeout_ms {
            Some(timeout_ms) => stream_connect_timeout(peer_addr, timeout_ms),
            None => stream_connect(peer_addr),
        };
    }
    let (peer, local) = resolve_bound_pair(peer_addr, local_address, local_port)?;
    put(Handle::Stream(StreamHandle::Tcp(Arc::new(
        tcp_connect_bound_std(local, peer)?,
    ))))
}

pub fn resolve_bound_pair(
    peer_addr: &str,
    local_address: Option<&str>,
    local_port: Option<u16>,
) -> Result<(SocketAddr, SocketAddr), SocketError> {
    let local_ip: Option<std::net::IpAddr> = match local_address {
        Some(text) => Some(
            text.parse()
                .map_err(|_| SocketError::Bind(format!("invalid local address {text}")))?,
        ),
        None => None,
    };
    let peers: Vec<SocketAddr> = peer_addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Connect(e.to_string()))?
        .collect();
    let peer = peers
        .iter()
        .copied()
        .find(|peer| local_ip.map_or(true, |ip| ip.is_ipv4() == peer.is_ipv4()))
        .ok_or_else(|| {
            SocketError::Connect("no peer address in the local address family".into())
        })?;
    let ip = local_ip.unwrap_or(if peer.is_ipv4() {
        std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)
    } else {
        std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
    });
    Ok((peer, SocketAddr::new(ip, local_port.unwrap_or(0))))
}

#[cfg(not(unix))]
pub fn stream_connect_bound(_local_addr: &str, peer_addr: &str) -> Result<u64, SocketError> {
    stream_connect(peer_addr)
}

#[cfg(unix)]
pub fn stream_connect_unix(path: &str) -> Result<u64, SocketError> {
    let stream = UnixStream::connect(path).map_err(|e| SocketError::Connect(e.to_string()))?;
    put(Handle::Stream(StreamHandle::Unix(Arc::new(stream))))
}

#[cfg(unix)]
pub fn stream_socketpair() -> Result<(u64, UnixStream), SocketError> {
    let (registered, bridged) =
        UnixStream::pair().map_err(|e| SocketError::Connect(e.to_string()))?;
    let id = put(Handle::Stream(StreamHandle::Unix(Arc::new(registered))))?;
    Ok((id, bridged))
}

#[cfg(unix)]
pub unsafe fn stream_adopt_unix_fd(fd: RawFd) -> Result<u64, SocketError> {
    if fd < 0 {
        return Err(SocketError::NotFound);
    }
    let stream = UnixStream::from_raw_fd(fd);
    put(Handle::Stream(StreamHandle::Unix(Arc::new(stream))))
}

#[cfg(unix)]
pub unsafe fn stream_adopt_tcp_fd(fd: RawFd) -> Result<u64, SocketError> {
    if fd < 0 {
        return Err(SocketError::NotFound);
    }
    let stream = TcpStream::from_raw_fd(fd);
    put(Handle::Stream(StreamHandle::Tcp(Arc::new(stream))))
}

#[cfg(unix)]
pub unsafe fn stream_adopt_pipe_fd(fd: RawFd) -> Result<u64, SocketError> {
    if fd < 0 {
        return Err(SocketError::NotFound);
    }
    let mut stat: libc::stat = std::mem::zeroed();
    if libc::fstat(fd, &mut stat) != 0 || (stat.st_mode & libc::S_IFMT) != libc::S_IFIFO {
        return Err(SocketError::WrongKind);
    }
    let pipe = std::fs::File::from_raw_fd(fd);
    let handle = StreamHandle::Pipe(Arc::new(pipe));
    handle
        .set_nonblocking(true)
        .map_err(|e| SocketError::Read(e.to_string()))?;
    put(Handle::Stream(handle))
}

#[cfg(not(unix))]
pub fn stream_connect_unix(_path: &str) -> Result<u64, SocketError> {
    Err(SocketError::UnsupportedPlatform)
}

pub fn stream_read(id: u64, max: usize) -> Result<Vec<u8>, SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    let mut buf = vec![0u8; max];
    let n = stream
        .read(&mut buf)
        .map_err(|e| SocketError::Read(e.to_string()))?;
    buf.truncate(n);
    Ok(buf)
}

pub fn stream_write(id: u64, data: &[u8]) -> Result<usize, SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    let n = stream
        .write(data)
        .map_err(|e| SocketError::Write(e.to_string()))?;
    Ok(n)
}

pub fn stream_write_all(id: u64, data: &[u8]) -> Result<(), SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    stream
        .write_all(data)
        .map_err(|e| SocketError::Write(e.to_string()))?;
    Ok(())
}

pub fn stream_clone(id: u64) -> Result<TcpStream, SocketError> {
    match stream_clone_any(id)? {
        StreamClone::Tcp(stream) => Ok(stream),
        #[cfg(unix)]
        StreamClone::Unix(_) => Err(SocketError::WrongKind),
    }
}

pub fn stream_clone_any(id: u64) -> Result<StreamClone, SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    match stream {
        StreamHandle::Tcp(stream) => stream
            .try_clone()
            .map(StreamClone::Tcp)
            .map_err(|e| SocketError::Read(e.to_string())),
        #[cfg(unix)]
        StreamHandle::Unix(stream) => stream
            .try_clone()
            .map(StreamClone::Unix)
            .map_err(|e| SocketError::Read(e.to_string())),
        #[cfg(unix)]
        StreamHandle::Pipe(_) => Err(SocketError::WrongKind),
    }
}

pub fn stream_is_unix(id: u64) -> bool {
    let r = lock_registry();
    match r.handles.get(&id) {
        #[cfg(unix)]
        Some(Handle::Stream(StreamHandle::Unix(_))) => true,
        _ => false,
    }
}

pub fn stream_peer_addr(id: u64) -> Result<String, SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Stream(StreamHandle::Tcp(s)) => s
            .peer_addr()
            .map(|a| a.to_string())
            .map_err(|e| SocketError::Read(e.to_string())),
        #[cfg(unix)]
        Handle::Stream(StreamHandle::Unix(s)) => s
            .peer_addr()
            .map(|a| {
                a.as_pathname()
                    .map_or(String::new(), |p| p.display().to_string())
            })
            .map_err(|e| SocketError::Read(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn stream_local_addr(id: u64) -> Result<String, SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Stream(StreamHandle::Tcp(s)) => s
            .local_addr()
            .map(|a| a.to_string())
            .map_err(|e| SocketError::Read(e.to_string())),
        #[cfg(unix)]
        Handle::Stream(StreamHandle::Unix(s)) => s
            .local_addr()
            .map(|a| {
                a.as_pathname()
                    .map_or(String::new(), |p| p.display().to_string())
            })
            .map_err(|e| SocketError::Read(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn stream_set_nonblocking(id: u64, on: bool) -> Result<(), SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    stream
        .set_nonblocking(on)
        .map_err(|e| SocketError::Read(e.to_string()))
}

pub fn stream_try_read(id: u64, max: usize) -> Result<Option<Vec<u8>>, SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    let mut buf = vec![0u8; max];
    match stream.read(&mut buf) {
        Ok(n) => {
            buf.truncate(n);
            Ok(Some(buf))
        }
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(SocketError::Read(e.to_string())),
    }
}

pub fn stream_try_peek(id: u64, max: usize) -> Result<Option<Vec<u8>>, SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    let mut buf = vec![0u8; max];
    match stream.readiness_peek(&mut buf) {
        Ok(n) => {
            buf.truncate(n);
            Ok(Some(buf))
        }
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(SocketError::Read(e.to_string())),
    }
}

pub fn stream_try_write(id: u64, data: &[u8]) -> Result<Option<usize>, SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(s) => s.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    match stream.write(data) {
        Ok(count) => Ok(Some(count)),
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(SocketError::Write(e.to_string())),
    }
}

#[cfg(unix)]
pub fn stream_raw_fd(id: u64) -> Result<std::os::unix::io::RawFd, SocketError> {
    use std::os::unix::io::AsRawFd;
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Stream(StreamHandle::Tcp(s)) => Ok(s.as_raw_fd()),
        Handle::Stream(StreamHandle::Unix(s)) => Ok(s.as_raw_fd()),
        _ => Err(SocketError::WrongKind),
    }
}

#[cfg(not(unix))]
pub fn stream_raw_fd(_id: u64) -> Result<i32, SocketError> {
    Err(SocketError::UnsupportedPlatform)
}

#[cfg(unix)]
pub fn listener_raw_fd(id: u64) -> Result<std::os::unix::io::RawFd, SocketError> {
    use std::os::unix::io::AsRawFd;
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Listener(l) => Ok(l.socket.as_raw_fd()),
        Handle::AsyncListener(l) => l
            .socket
            .as_ref()
            .map(|socket| socket.as_raw_fd())
            .ok_or(SocketError::WrongKind),
        _ => Err(SocketError::WrongKind),
    }
}

#[cfg(not(unix))]
pub fn listener_raw_fd(_id: u64) -> Result<i32, SocketError> {
    Err(SocketError::UnsupportedPlatform)
}

pub fn listener_set_nonblocking(id: u64, on: bool) -> Result<(), SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Listener(l) => l
            .socket
            .set_nonblocking(on)
            .map_err(|e| SocketError::Bind(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn listener_try_accept(id: u64) -> Result<Option<(u64, String)>, SocketError> {
    let listener = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Listener(l) => l.socket.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    match listener.accept() {
        Ok((stream, peer)) => {

            let _ = stream.set_nonblocking(false);
            let stream_id = put(Handle::Stream(StreamHandle::Tcp(Arc::new(stream))))?;
            Ok(Some((stream_id, peer.to_string())))
        }
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(SocketError::Accept(e.to_string())),
    }
}

pub fn handle_close(id: u64) -> Result<(), SocketError> {
    udp_readiness()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&id);
    let mut r = lock_registry();
    r.handles.remove(&id).ok_or(SocketError::NotFound)?;
    Ok(())
}

pub fn udp_bind(addr: &str) -> Result<(u64, String), SocketError> {
    use std::net::ToSocketAddrs;
    let resolved: std::net::SocketAddr = addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .next()
        .ok_or_else(|| SocketError::Bind("no address".into()))?;
    let sock = std::net::UdpSocket::bind(resolved).map_err(|e| SocketError::Bind(e.to_string()))?;
    let local = sock
        .local_addr()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .to_string();
    sock.set_nonblocking(true)
        .map_err(|e| SocketError::Bind(e.to_string()))?;
    Ok((put(Handle::Udp(sock))?, local))
}

#[cfg(unix)]
fn datagram_socket_cloexec(domain: libc::c_int) -> Result<RawFd, std::io::Error> {
    #[cfg(target_os = "macos")]
    let fd = unsafe { libc::socket(domain, libc::SOCK_DGRAM, 0) };
    #[cfg(not(target_os = "macos"))]
    let fd = unsafe { libc::socket(domain, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    #[cfg(target_os = "macos")]
    {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
            let error = std::io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(error);
        }
    }
    Ok(fd)
}

#[cfg(unix)]
pub fn udp_bind_reuseport(addr: &str) -> Result<(u64, String), SocketError> {
    use std::os::fd::FromRawFd;
    let address = addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .next()
        .ok_or_else(|| SocketError::Bind("no address".into()))?;
    let domain = if address.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    let fd = datagram_socket_cloexec(domain).map_err(|e| SocketError::Bind(e.to_string()))?;
    let one: libc::c_int = 1;
    let option = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEPORT,
            (&one as *const libc::c_int).cast(),
            std::mem::size_of_val(&one) as libc::socklen_t,
        )
    };
    if option != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let result = match address {
        SocketAddr::V4(address) => {
            let sockaddr = libc::sockaddr_in {
                #[cfg(target_os = "macos")]
                sin_len: std::mem::size_of::<libc::sockaddr_in>() as u8,
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: address.port().to_be(),
                sin_addr: libc::in_addr {
                    s_addr: u32::from_ne_bytes(address.ip().octets()),
                },
                sin_zero: [0; 8],
            };
            unsafe {
                libc::bind(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
        SocketAddr::V6(address) => {
            let sockaddr = libc::sockaddr_in6 {
                #[cfg(target_os = "macos")]
                sin6_len: std::mem::size_of::<libc::sockaddr_in6>() as u8,
                sin6_family: libc::AF_INET6 as libc::sa_family_t,
                sin6_port: address.port().to_be(),
                sin6_flowinfo: address.flowinfo(),
                sin6_addr: libc::in6_addr {
                    s6_addr: address.ip().octets(),
                },
                sin6_scope_id: address.scope_id(),
            };
            unsafe {
                libc::bind(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in6).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
    };
    if result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let socket = unsafe { std::net::UdpSocket::from_raw_fd(fd) };
    let local = socket
        .local_addr()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .to_string();
    socket
        .set_nonblocking(true)
        .map_err(|e| SocketError::Bind(e.to_string()))?;
    Ok((put(Handle::Udp(socket))?, local))
}

#[cfg(unix)]
pub fn udp_bind_v6only(addr: &str) -> Result<(u64, String), SocketError> {
    use std::os::fd::FromRawFd;
    let address = addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .find(|address| matches!(address, SocketAddr::V6(_)))
        .ok_or_else(|| SocketError::Bind("ipv6Only requires an IPv6 address".into()))?;
    let SocketAddr::V6(address) = address else {
        unreachable!()
    };
    let fd =
        datagram_socket_cloexec(libc::AF_INET6).map_err(|e| SocketError::Bind(e.to_string()))?;
    let one: libc::c_int = 1;
    let set = unsafe {
        libc::setsockopt(
            fd,
            libc::IPPROTO_IPV6,
            libc::IPV6_V6ONLY,
            (&one as *const libc::c_int).cast(),
            std::mem::size_of_val(&one) as libc::socklen_t,
        )
    };
    if set != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let sockaddr = libc::sockaddr_in6 {
        #[cfg(target_os = "macos")]
        sin6_len: std::mem::size_of::<libc::sockaddr_in6>() as u8,
        sin6_family: libc::AF_INET6 as libc::sa_family_t,
        sin6_port: address.port().to_be(),
        sin6_flowinfo: address.flowinfo(),
        sin6_addr: libc::in6_addr {
            s6_addr: address.ip().octets(),
        },
        sin6_scope_id: address.scope_id(),
    };
    if unsafe {
        libc::bind(
            fd,
            (&sockaddr as *const libc::sockaddr_in6).cast(),
            std::mem::size_of_val(&sockaddr) as libc::socklen_t,
        )
    } != 0
    {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let socket = unsafe { std::net::UdpSocket::from_raw_fd(fd) };
    let local = socket
        .local_addr()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .to_string();
    socket
        .set_nonblocking(true)
        .map_err(|e| SocketError::Bind(e.to_string()))?;
    Ok((put(Handle::Udp(socket))?, local))
}

#[cfg(unix)]
pub fn udp_duplicate_fd(id: u64) -> Result<RawFd, SocketError> {
    let r = lock_registry();
    let handle = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    let Handle::Udp(socket) = handle else {
        return Err(SocketError::WrongKind);
    };
    let duplicate = unsafe { libc::dup(socket.as_raw_fd()) };
    if duplicate < 0 {
        return Err(SocketError::Read(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    Ok(duplicate)
}

#[cfg(unix)]
pub fn udp_raw_fd(id: u64) -> Result<RawFd, SocketError> {
    let r = lock_registry();
    let handle = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    let Handle::Udp(socket) = handle else {
        return Err(SocketError::WrongKind);
    };
    Ok(socket.as_raw_fd())
}

#[cfg(not(unix))]
pub fn udp_raw_fd(_id: u64) -> Result<i32, SocketError> {
    Err(SocketError::NotFound)
}

#[cfg(unix)]
pub unsafe fn udp_adopt_fd(fd: RawFd) -> Result<u64, SocketError> {
    if fd < 0 {
        return Err(SocketError::NotFound);
    }
    let socket = std::net::UdpSocket::from_raw_fd(fd);
    if let Err(error) = socket.set_nonblocking(true) {
        return Err(SocketError::Read(error.to_string()));
    }
    put(Handle::Udp(socket))
}

#[cfg(not(unix))]
pub fn udp_bind_reuseport(addr: &str) -> Result<(u64, String), SocketError> {
    udp_bind(addr)
}

pub fn udp_send_to(id: u64, data: &[u8], addr: &str) -> Result<usize, SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Udp(s) => s
            .send_to(data, addr)
            .map_err(|e| SocketError::Write(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn udp_try_recv(id: u64, max: usize) -> Result<Option<(Vec<u8>, String)>, SocketError> {
    let sock = {
        let r = lock_registry();
        match r.handles.get(&id).ok_or(SocketError::NotFound)? {
            Handle::Udp(s) => s
                .try_clone()
                .map_err(|e| SocketError::Read(e.to_string()))?,
            _ => return Err(SocketError::WrongKind),
        }
    };
    let mut buf = vec![0u8; max];
    match sock.recv_from(&mut buf) {
        Ok((n, from)) => {
            buf.truncate(n);
            Ok(Some((buf, from.to_string())))
        }
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(SocketError::Read(e.to_string())),
    }
}

pub fn udp_register_readable_with_waker(
    id: u64,
    wake: AsyncListenerWake,
) -> Result<(), SocketError> {
    let socket = {
        let registry = lock_registry();
        let Handle::Udp(socket) = registry.handles.get(&id).ok_or(SocketError::NotFound)? else {
            return Err(SocketError::WrongKind);
        };
        socket
            .try_clone()
            .map_err(|error| SocketError::Read(error.to_string()))?
    };
    udp_readiness()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(id, (socket, wake));
    start_udp_readiness_reactor();
    Ok(())
}

pub fn udp_deregister_readable(id: u64) {
    udp_readiness()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&id);
}

pub fn udp_local_addr(id: u64) -> Result<String, SocketError> {
    let r = lock_registry();
    match r.handles.get(&id).ok_or(SocketError::NotFound)? {
        Handle::Udp(s) => s
            .local_addr()
            .map(|a| a.to_string())
            .map_err(|e| SocketError::Read(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn udp_set_broadcast(id: u64, enabled: bool) -> Result<(), SocketError> {
    let r = lock_registry();
    let Handle::Udp(socket) = r.handles.get(&id).ok_or(SocketError::NotFound)? else {
        return Err(SocketError::WrongKind);
    };
    socket
        .set_broadcast(enabled)
        .map_err(|e| SocketError::Write(e.to_string()))
}

pub fn udp_set_ttl(id: u64, ttl: u32) -> Result<(), SocketError> {
    let r = lock_registry();
    let Handle::Udp(socket) = r.handles.get(&id).ok_or(SocketError::NotFound)? else {
        return Err(SocketError::WrongKind);
    };
    socket
        .set_ttl(ttl)
        .map_err(|e| SocketError::Write(e.to_string()))
}

pub fn udp_set_multicast_ttl(id: u64, ttl: u32) -> Result<(), SocketError> {
    let r = lock_registry();
    let Handle::Udp(socket) = r.handles.get(&id).ok_or(SocketError::NotFound)? else {
        return Err(SocketError::WrongKind);
    };
    let result = match socket
        .local_addr()
        .map_err(|e| SocketError::Write(e.to_string()))?
    {
        SocketAddr::V4(_) => socket.set_multicast_ttl_v4(ttl),
        SocketAddr::V6(_) => {
            #[cfg(unix)]
            {
                let hops = ttl as libc::c_int;
                let result = unsafe {
                    libc::setsockopt(
                        socket.as_raw_fd(),
                        libc::IPPROTO_IPV6,
                        libc::IPV6_MULTICAST_HOPS,
                        (&hops as *const libc::c_int).cast(),
                        std::mem::size_of_val(&hops) as libc::socklen_t,
                    )
                };
                if result == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            }
            #[cfg(not(unix))]
            {
                socket.set_ttl(ttl)
            }
        }
    };
    result.map_err(|e| SocketError::Write(e.to_string()))
}

pub fn udp_set_multicast_loopback(id: u64, enabled: bool) -> Result<(), SocketError> {
    let r = lock_registry();
    let Handle::Udp(socket) = r.handles.get(&id).ok_or(SocketError::NotFound)? else {
        return Err(SocketError::WrongKind);
    };
    let result = match socket
        .local_addr()
        .map_err(|e| SocketError::Write(e.to_string()))?
    {
        SocketAddr::V4(_) => {
            #[cfg(unix)]
            {
                let loopback = u8::from(enabled);
                let result = unsafe {
                    libc::setsockopt(
                        socket.as_raw_fd(),
                        libc::IPPROTO_IP,
                        libc::IP_MULTICAST_LOOP,
                        (&loopback as *const u8).cast(),
                        std::mem::size_of_val(&loopback) as libc::socklen_t,
                    )
                };
                if result == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            }
            #[cfg(not(unix))]
            {
                socket.set_multicast_loop_v4(enabled)
            }
        }
        SocketAddr::V6(_) => {
            #[cfg(unix)]
            {
                let loopback = i32::from(enabled);
                let result = unsafe {
                    libc::setsockopt(
                        socket.as_raw_fd(),
                        libc::IPPROTO_IPV6,
                        libc::IPV6_MULTICAST_LOOP,
                        (&loopback as *const libc::c_int).cast(),
                        std::mem::size_of_val(&loopback) as libc::socklen_t,
                    )
                };
                if result == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            }
            #[cfg(not(unix))]
            {
                socket.set_multicast_loop_v6(enabled)
            }
        }
    };
    result.map_err(|e| SocketError::Write(e.to_string()))
}

pub fn udp_set_multicast_interface(id: u64, interface: &str) -> Result<(), SocketError> {
    let r = lock_registry();
    let Handle::Udp(socket) = r.handles.get(&id).ok_or(SocketError::NotFound)? else {
        return Err(SocketError::WrongKind);
    };
    let result = match socket
        .local_addr()
        .map_err(|e| SocketError::Write(e.to_string()))?
    {
        SocketAddr::V4(_) => {
            let address = interface
                .parse::<std::net::Ipv4Addr>()
                .map_err(|e| SocketError::Write(e.to_string()))?;
            if address.is_multicast() {
                return Err(SocketError::Write(
                    "multicast interface must be unicast".into(),
                ));
            }
            #[cfg(unix)]
            {
                let address = libc::in_addr {
                    s_addr: u32::from_ne_bytes(address.octets()),
                };
                let result = unsafe {
                    libc::setsockopt(
                        socket.as_raw_fd(),
                        libc::IPPROTO_IP,
                        libc::IP_MULTICAST_IF,
                        (&address as *const libc::in_addr).cast(),
                        std::mem::size_of_val(&address) as libc::socklen_t,
                    )
                };
                if result == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            }
            #[cfg(not(unix))]
            {
                let _ = address;
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "multicast interface",
                ))
            }
        }
        SocketAddr::V6(_) => {
            let (address, scope) = interface.split_once('%').unwrap_or((interface, ""));
            address
                .parse::<std::net::Ipv6Addr>()
                .map_err(|e| SocketError::Write(e.to_string()))?;
            #[cfg(unix)]
            {
                let scope = if scope.is_empty() {
                    0
                } else {
                    let scope = std::ffi::CString::new(scope)
                        .map_err(|e| SocketError::Write(e.to_string()))?;
                    let index = unsafe { libc::if_nametoindex(scope.as_ptr()) };

                    index
                };
                let result = unsafe {
                    libc::setsockopt(
                        socket.as_raw_fd(),
                        libc::IPPROTO_IPV6,
                        libc::IPV6_MULTICAST_IF,
                        (&scope as *const u32).cast(),
                        std::mem::size_of_val(&scope) as libc::socklen_t,
                    )
                };
                if result == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            }
            #[cfg(not(unix))]
            {
                let _ = scope;
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "multicast interface",
                ))
            }
        }
    };
    result.map_err(|e| SocketError::Write(e.to_string()))
}

pub fn stream_shutdown_write(id: u64) -> Result<(), SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Stream(s) => s
            .shutdown_write()
            .map_err(|e| SocketError::Read(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn stream_shutdown_both(id: u64) -> Result<(), SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::Stream(s) => s
            .shutdown_both()
            .map_err(|e| SocketError::Read(e.to_string())),
        _ => Err(SocketError::WrongKind),
    }
}

pub fn handle_kind(id: u64) -> Result<&'static str, SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    Ok(match h {
        Handle::Listener(_) => "listener",
        Handle::Stream(_) => "stream",
        Handle::AsyncListener(_) => "async-listener",
        Handle::Udp(_) => "udp",
    })
}

pub fn listener_bind_async(addr: &str) -> Result<(u64, String), SocketError> {
    let listener = TcpListener::bind(addr).map_err(|e| SocketError::Bind(e.to_string()))?;
    listener_bind_async_from_listener(listener)
}

#[cfg(unix)]
fn stream_socket_cloexec(domain: libc::c_int) -> Result<RawFd, std::io::Error> {
    #[cfg(target_os = "macos")]
    let fd = unsafe { libc::socket(domain, libc::SOCK_STREAM, 0) };
    #[cfg(not(target_os = "macos"))]
    let fd = unsafe { libc::socket(domain, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    #[cfg(target_os = "macos")]
    {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
            let error = std::io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(error);
        }
    }
    Ok(fd)
}

#[cfg(unix)]
pub fn listener_bind_async_reuseport(addr: &str) -> Result<(u64, String), SocketError> {
    use std::os::fd::FromRawFd;

    let address = addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .next()
        .ok_or_else(|| SocketError::Bind("no bind address resolved".to_string()))?;
    let domain = match address {
        SocketAddr::V4(_) => libc::AF_INET,
        SocketAddr::V6(_) => libc::AF_INET6,
    };
    let fd = stream_socket_cloexec(domain).map_err(|error| SocketError::Bind(error.to_string()))?;
    let enabled: libc::c_int = 1;
    let set_result = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEPORT,
            (&enabled as *const libc::c_int).cast(),
            std::mem::size_of_val(&enabled) as libc::socklen_t,
        )
    };
    if set_result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let bind_result = match address {
        SocketAddr::V4(address) => {
            let sockaddr = libc::sockaddr_in {
                #[cfg(target_os = "macos")]
                sin_len: std::mem::size_of::<libc::sockaddr_in>() as u8,
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: address.port().to_be(),
                sin_addr: libc::in_addr {
                    s_addr: u32::from_ne_bytes(address.ip().octets()),
                },
                sin_zero: [0; 8],
            };
            unsafe {
                libc::bind(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
        SocketAddr::V6(address) => {
            let sockaddr = libc::sockaddr_in6 {
                #[cfg(target_os = "macos")]
                sin6_len: std::mem::size_of::<libc::sockaddr_in6>() as u8,
                sin6_family: libc::AF_INET6 as libc::sa_family_t,
                sin6_port: address.port().to_be(),
                sin6_flowinfo: address.flowinfo(),
                sin6_addr: libc::in6_addr {
                    s6_addr: address.ip().octets(),
                },
                sin6_scope_id: address.scope_id(),
            };
            unsafe {
                libc::bind(
                    fd,
                    (&sockaddr as *const libc::sockaddr_in6).cast(),
                    std::mem::size_of_val(&sockaddr) as libc::socklen_t,
                )
            }
        }
    };
    if bind_result != 0 || unsafe { libc::listen(fd, 128) } != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let listener = unsafe { TcpListener::from_raw_fd(fd) };
    listener_bind_async_from_listener(listener)
}

#[cfg(not(unix))]
pub fn listener_bind_async_reuseport(addr: &str) -> Result<(u64, String), SocketError> {
    listener_bind_async(addr)
}

#[cfg(unix)]
pub fn listener_bind_async_v6only(
    addr: &str,
    ipv6_only: bool,
) -> Result<(u64, String), SocketError> {
    use std::os::fd::FromRawFd;

    let socket_addr = addr
        .to_socket_addrs()
        .map_err(|e| SocketError::Bind(e.to_string()))?
        .find(|address| matches!(address, SocketAddr::V6(_)))
        .ok_or_else(|| SocketError::Bind("ipv6Only requires an IPv6 address".to_string()))?;
    let SocketAddr::V6(address) = socket_addr else {
        unreachable!()
    };
    let fd = stream_socket_cloexec(libc::AF_INET6)
        .map_err(|error| SocketError::Bind(error.to_string()))?;
    let v6_only: libc::c_int = i32::from(ipv6_only);
    let set_result = unsafe {
        libc::setsockopt(
            fd,
            libc::IPPROTO_IPV6,
            libc::IPV6_V6ONLY,
            (&v6_only as *const libc::c_int).cast(),
            std::mem::size_of_val(&v6_only) as libc::socklen_t,
        )
    };
    if set_result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }

    let reuse: libc::c_int = 1;
    let reuse_result = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEADDR,
            (&reuse as *const libc::c_int).cast(),
            std::mem::size_of_val(&reuse) as libc::socklen_t,
        )
    };
    if reuse_result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let sockaddr = libc::sockaddr_in6 {
        #[cfg(target_os = "macos")]
        sin6_len: std::mem::size_of::<libc::sockaddr_in6>() as u8,
        sin6_family: libc::AF_INET6 as libc::sa_family_t,
        sin6_port: address.port().to_be(),
        sin6_flowinfo: address.flowinfo(),
        sin6_addr: libc::in6_addr {
            s6_addr: address.ip().octets(),
        },
        sin6_scope_id: address.scope_id(),
    };
    let bind_result = unsafe {
        libc::bind(
            fd,
            (&sockaddr as *const libc::sockaddr_in6).cast(),
            std::mem::size_of_val(&sockaddr) as libc::socklen_t,
        )
    };
    if bind_result != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    if unsafe { libc::listen(fd, 128) } != 0 {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(fd) };
        return Err(SocketError::Bind(error));
    }
    let listener = unsafe { TcpListener::from_raw_fd(fd) };
    listener_bind_async_from_listener(listener)
}

#[cfg(not(unix))]
pub fn listener_bind_async_v6only(
    addr: &str,
    _ipv6_only: bool,
) -> Result<(u64, String), SocketError> {
    listener_bind_async(addr)
}

fn listener_bind_async_from_listener(listener: TcpListener) -> Result<(u64, String), SocketError> {
    let local = listener
        .local_addr()
        .map_err(|e| SocketError::Bind(e.to_string()))?;
    let local_str = local.to_string();
    listener
        .set_nonblocking(true)
        .map_err(|e| SocketError::Bind(e.to_string()))?;
    let socket = Arc::new(
        listener
            .try_clone()
            .map_err(|e| SocketError::Bind(e.to_string()))?,
    );
    let shutdown = Arc::new(AtomicBool::new(false));
    let (tx, rx): (Sender<AsyncEvent>, Receiver<AsyncEvent>) = mpsc::channel();
    let wake = Arc::new(Mutex::new(None));
    let thread_shutdown = shutdown.clone();
    let thread_wake = wake.clone();
    let thread = std::thread::spawn(move || {
        accept_loop(listener, tx, thread_shutdown, thread_wake);
    });
    let async_listener = AsyncListener {
        socket: Some(socket),
        rx: Arc::new(Mutex::new(rx)),
        shutdown,
        thread: Some(thread),
        local_addr: local_str.clone(),
        cleanup_path: None,
        wake,
    };
    let id = put(Handle::AsyncListener(async_listener))?;
    Ok((id, local_str))
}

#[cfg(unix)]
pub unsafe fn listener_adopt_tcp_fd(fd: RawFd) -> Result<(u64, String), SocketError> {
    if fd < 0 {
        return Err(SocketError::NotFound);
    }
    listener_bind_async_from_listener(TcpListener::from_raw_fd(fd))
}

#[cfg(not(unix))]
pub unsafe fn listener_adopt_tcp_fd(_fd: i32) -> Result<(u64, String), SocketError> {
    Err(SocketError::UnsupportedPlatform)
}

#[cfg(unix)]
pub fn listener_bind_async_unix(path: &str) -> Result<(u64, String), SocketError> {
    let listener = UnixListener::bind(path).map_err(|e| SocketError::Bind(e.to_string()))?;
    register_async_unix_listener(listener, path, Some(std::path::PathBuf::from(path)))
}

#[cfg(unix)]
pub fn listener_bind_async_unix_in_dir(
    directory: &str,
    path: &str,
) -> Result<(u64, String), SocketError> {
    let cleanup_path = std::path::Path::new(directory).join(path);
    let parent = cleanup_path
        .parent()
        .ok_or_else(|| SocketError::Bind("Unix socket path has no parent directory".into()))?;
    let name = cleanup_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| SocketError::Bind("Unix socket path has no file name".into()))?;
    let dir = std::fs::File::open(parent).map_err(|e| SocketError::Bind(e.to_string()))?;
    let prefix = if cfg!(target_os = "macos") {
        "/dev/fd"
    } else {
        "/proc/self/fd"
    };
    let bind_path = format!("{prefix}/{}/{name}", dir.as_raw_fd());
    let listener = UnixListener::bind(&bind_path).map_err(|e| SocketError::Bind(e.to_string()))?;
    register_async_unix_listener(listener, path, Some(cleanup_path))
}

#[cfg(unix)]
fn register_async_unix_listener(
    listener: UnixListener,
    local_addr: &str,
    cleanup_path: Option<std::path::PathBuf>,
) -> Result<(u64, String), SocketError> {
    listener
        .set_nonblocking(true)
        .map_err(|e| SocketError::Bind(e.to_string()))?;

    let cleanup_path = cleanup_path.map(|path| {
        use std::os::unix::fs::MetadataExt;
        let identity = std::fs::symlink_metadata(&path)
            .ok()
            .map(|m| (m.dev(), m.ino()));
        (path, identity)
    });
    let shutdown = Arc::new(AtomicBool::new(false));
    let (tx, rx): (Sender<AsyncEvent>, Receiver<AsyncEvent>) = mpsc::channel();
    let wake = Arc::new(Mutex::new(None));
    let thread_shutdown = shutdown.clone();
    let thread_wake = wake.clone();
    let thread = std::thread::spawn(move || {
        unix_accept_loop(listener, tx, thread_shutdown, thread_wake);
    });
    let id = put(Handle::AsyncListener(AsyncListener {
        socket: None,
        rx: Arc::new(Mutex::new(rx)),
        shutdown,
        thread: Some(thread),
        local_addr: local_addr.to_string(),
        cleanup_path,
        wake,
    }))?;
    Ok((id, local_addr.to_string()))
}

#[cfg(not(unix))]
pub fn listener_bind_async_unix(_path: &str) -> Result<(u64, String), SocketError> {
    Err(SocketError::UnsupportedPlatform)
}

fn accept_loop(
    listener: TcpListener,
    tx: Sender<AsyncEvent>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<AsyncListenerWake>>>,
) {

    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, peer)) => {

                if let Err(e) = stream.set_nonblocking(false) {
                    let _ = tx.send(AsyncEvent::Error(format!("set_blocking: {}", e)));
                    continue;
                }
                match put(Handle::Stream(StreamHandle::Tcp(Arc::new(stream)))) {
                    Ok(stream_id) => {
                        if tx
                            .send(AsyncEvent::Connection {
                                stream_id,
                                peer: peer.to_string(),
                            })
                            .is_err()
                        {

                            break;
                        }
                        notify_listener_wake(&wake);
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::Error(format!("accept resource limit: {e}")));
                        notify_listener_wake(&wake);
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                let _ = tx.send(AsyncEvent::Error(format!("accept: {}", e)));
                notify_listener_wake(&wake);
                break;
            }
        }
    }
    let _ = tx.send(AsyncEvent::Closed);
    notify_listener_wake(&wake);
}

#[cfg(unix)]
fn unix_accept_loop(
    listener: UnixListener,
    tx: Sender<AsyncEvent>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<AsyncListenerWake>>>,
) {
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(e) = stream.set_nonblocking(false) {
                    let _ = tx.send(AsyncEvent::Error(format!("set_blocking: {e}")));
                    continue;
                }
                match put(Handle::Stream(StreamHandle::Unix(Arc::new(stream)))) {
                    Ok(stream_id) => {
                        if tx
                            .send(AsyncEvent::Connection {
                                stream_id,
                                peer: String::new(),
                            })
                            .is_err()
                        {
                            break;
                        }
                        notify_listener_wake(&wake);
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::Error(format!("accept resource limit: {e}")));
                        notify_listener_wake(&wake);
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                let _ = tx.send(AsyncEvent::Error(format!("accept: {e}")));
                notify_listener_wake(&wake);
                break;
            }
        }
    }
    let _ = tx.send(AsyncEvent::Closed);
    notify_listener_wake(&wake);
}

pub fn listener_poll(id: u64, max_wait_ms: u64) -> Result<Option<AsyncEvent>, SocketError> {

    let rx = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::AsyncListener(al) => al.rx.clone(),
            _ => return Err(SocketError::WrongKind),
        }
    };
    let guard = lock_rx(&rx);
    match guard.recv_timeout(Duration::from_millis(max_wait_ms)) {
        Ok(ev) => Ok(Some(ev)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Ok(Some(AsyncEvent::Closed)),
    }
}

pub fn listener_set_waker(id: u64, wake: AsyncListenerWake) -> Result<(), SocketError> {
    let mut registry = lock_registry();
    let handle = registry.handles.get_mut(&id).ok_or(SocketError::NotFound)?;
    let Handle::AsyncListener(listener) = handle else {
        return Err(SocketError::WrongKind);
    };
    *listener
        .wake
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = Some(wake);
    Ok(())
}

pub fn listener_release_unix_path(id: u64) -> Result<(), SocketError> {
    let mut registry = lock_registry();
    let handle = registry.handles.get_mut(&id).ok_or(SocketError::NotFound)?;
    let Handle::AsyncListener(listener) = handle else {
        return Err(SocketError::WrongKind);
    };
    if let Some((path, identity)) = listener.cleanup_path.take() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let current = std::fs::symlink_metadata(&path)
                .ok()
                .map(|m| (m.dev(), m.ino()));
            if identity.is_some() && current == identity {
                let _ = std::fs::remove_file(path);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (path, identity);
        }
    }
    Ok(())
}

pub fn listener_stop_async(id: u64) -> Result<(), SocketError> {

    let mut r = lock_registry();
    let h = r.handles.remove(&id).ok_or(SocketError::NotFound)?;
    drop(r);
    match h {
        Handle::AsyncListener(mut al) => {
            al.shutdown.store(true, Ordering::Release);
            if let Some(t) = al.thread.take() {
                let _ = t.join();
            }
            if let Some((path, identity)) = al.cleanup_path.take() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    let current = std::fs::symlink_metadata(&path)
                        .ok()
                        .map(|m| (m.dev(), m.ino()));
                    if identity.is_some() && current == identity {
                        let _ = std::fs::remove_file(path);
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = (path, identity);
                }
            }
            Ok(())
        }
        _ => Err(SocketError::WrongKind),
    }
}

pub fn async_listener_addr(id: u64) -> Result<String, SocketError> {
    let r = lock_registry();
    let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
    match h {
        Handle::AsyncListener(al) => Ok(al.local_addr.clone()),
        _ => Err(SocketError::WrongKind),
    }
}

struct ReadyEntry {
    stream: StreamHandle,
    deadline: Option<std::time::Instant>,

    wake: Arc<Mutex<Option<AsyncListenerWake>>>,
}

struct ReadinessReactor {
    rx: Arc<Mutex<Receiver<AsyncEvent>>>,
    registered: Arc<Mutex<HashMap<u64, ReadyEntry>>>,
}

fn readiness_reactor() -> &'static ReadinessReactor {
    static REACTOR: OnceLock<ReadinessReactor> = OnceLock::new();
    REACTOR.get_or_init(|| {
        let (tx, rx): (Sender<AsyncEvent>, Receiver<AsyncEvent>) = mpsc::channel();
        let registered: Arc<Mutex<HashMap<u64, ReadyEntry>>> = Arc::new(Mutex::new(HashMap::new()));
        let t_registered = registered.clone();

        std::thread::spawn(move || {
            readiness_loop(t_registered, tx);
        });
        ReadinessReactor {
            rx: Arc::new(Mutex::new(rx)),
            registered,
        }
    })
}

fn readiness_loop(registered: Arc<Mutex<HashMap<u64, ReadyEntry>>>, tx: Sender<AsyncEvent>) {
    let mut probe = [0u8; 1];
    loop {

        let snapshot: Vec<(u64, StreamHandle, Option<std::time::Instant>)> = {
            let map = registered.lock().unwrap_or_else(|p| p.into_inner());
            map.iter()
                .map(|(id, entry)| (*id, entry.stream.clone(), entry.deadline))
                .collect()
        };
        if snapshot.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let now = std::time::Instant::now();
        let mut ready: Vec<(u64, bool)> = Vec::new();
        for (id, stream, deadline) in &snapshot {

            if deadline.is_some_and(|deadline| now >= deadline) {
                ready.push((*id, true));
                continue;
            }

            match stream.readiness_peek(&mut probe) {

                Ok(_) => {
                    if std::env::var_os("CRUFT_SOCKET_READINESS_TRACE").is_some() {
                        eprintln!("[socket-readiness-ready] stream_id={id}");
                    }
                    ready.push((*id, false));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}

                Err(_) => ready.push((*id, false)),
            }
        }
        if !ready.is_empty() {
            let mut map = registered.lock().unwrap_or_else(|p| p.into_inner());
            for (id, timed_out) in ready {

                if let Some(entry) = map.remove(&id) {
                    if tx
                        .send(AsyncEvent::Readable {
                            stream_id: id,
                            timed_out,
                        })
                        .is_err()
                    {
                        return;
                    }
                    notify_listener_wake(&entry.wake);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub fn stream_register_readable(id: u64, keep_alive_timeout_ms: u64) -> Result<(), SocketError> {
    stream_register_readable_until(id, Some(Duration::from_millis(keep_alive_timeout_ms)), None)
}

pub fn stream_register_readable_with_waker(
    id: u64,
    keep_alive_timeout_ms: u64,
    wake: AsyncListenerWake,
) -> Result<(), SocketError> {
    stream_register_readable_until(
        id,
        Some(Duration::from_millis(keep_alive_timeout_ms)),
        Some(wake),
    )
}

pub fn stream_register_readable_indefinitely(id: u64) -> Result<(), SocketError> {
    stream_register_readable_until(id, None, None)
}

pub fn stream_register_readable_indefinitely_with_waker(
    id: u64,
    wake: AsyncListenerWake,
) -> Result<(), SocketError> {
    stream_register_readable_until(id, None, Some(wake))
}

fn stream_register_readable_until(
    id: u64,
    timeout: Option<Duration>,
    wake: Option<AsyncListenerWake>,
) -> Result<(), SocketError> {
    let stream = {
        let r = lock_registry();
        let h = r.handles.get(&id).ok_or(SocketError::NotFound)?;
        match h {
            Handle::Stream(StreamHandle::Tcp(s)) => StreamHandle::Tcp(s.clone()),
            #[cfg(unix)]
            Handle::Stream(StreamHandle::Unix(s)) => StreamHandle::Unix(s.clone()),
            _ => return Err(SocketError::WrongKind),
        }
    };
    stream
        .set_nonblocking(true)
        .map_err(|e| SocketError::Read(e.to_string()))?;
    let deadline = timeout.map(|timeout| std::time::Instant::now() + timeout);
    if std::env::var_os("CRUFT_SOCKET_READINESS_TRACE").is_some() {
        eprintln!("[socket-readiness-register] stream_id={id}");
    }
    let reactor = readiness_reactor();
    let mut map = reactor.registered.lock().unwrap_or_else(|p| p.into_inner());
    map.insert(
        id,
        ReadyEntry {
            stream,
            deadline,
            wake: Arc::new(Mutex::new(wake)),
        },
    );
    Ok(())
}

pub fn stream_deregister_readable(id: u64) -> Result<(), SocketError> {
    let reactor = readiness_reactor();
    let mut map = reactor.registered.lock().unwrap_or_else(|p| p.into_inner());
    map.remove(&id);
    Ok(())
}

pub fn readiness_poll(max_wait_ms: u64) -> Result<Option<AsyncEvent>, SocketError> {
    let reactor = readiness_reactor();
    let guard = lock_rx(&reactor.rx);

    if max_wait_ms == 0 {
        return match guard.try_recv() {
            Ok(ev) => Ok(Some(ev)),
            Err(std::sync::mpsc::TryRecvError::Empty) => Ok(None),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Ok(None),
        };
    }
    match guard.recv_timeout(Duration::from_millis(max_wait_ms)) {
        Ok(ev) => Ok(Some(ev)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Ok(None),
    }
}

pub fn readiness_pending() -> bool {
    let reactor = readiness_reactor();
    let map = reactor.registered.lock().unwrap_or_else(|p| p.into_inner());
    !map.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    static REGISTRY_SERIAL: Mutex<()> = Mutex::new(());

    fn tcp_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = TcpStream::connect(addr).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    #[test]
    fn stream_registry_cap_rejects_unbounded_growth() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (client, server) = tcp_pair();
        let shared = Arc::new(client);
        let mut ids = Vec::new();
        for _ in 0..MAX_STREAM_HANDLES {
            ids.push(put(Handle::Stream(StreamHandle::Tcp(shared.clone()))).unwrap());
        }
        let err = put(Handle::Stream(StreamHandle::Tcp(Arc::new(server)))).unwrap_err();
        assert!(matches!(err, SocketError::ResourceLimit(_)));
        for id in ids {
            let _ = handle_close(id);
        }
    }

    #[test]
    fn readiness_reactor_events_bytes_and_auto_deregisters() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());

        let (client, server) = tcp_pair();
        let server_id = put(Handle::Stream(StreamHandle::Tcp(Arc::new(server)))).unwrap();

        stream_register_readable(server_id, 5000).unwrap();
        assert!(readiness_pending(), "stream should be registered");

        assert!(
            readiness_poll(30).unwrap().is_none(),
            "no Readable before the peer writes"
        );

        (&client).write_all(b"PING").unwrap();

        let mut got = None;
        for _ in 0..50 {
            if let Some(ev) = readiness_poll(20).unwrap() {
                got = Some(ev);
                break;
            }
        }
        match got {
            Some(AsyncEvent::Readable { stream_id, .. }) => assert_eq!(stream_id, server_id),
            other => panic!("expected Readable, got {other:?}"),
        }

        assert!(
            !readiness_pending(),
            "stream auto-deregistered after firing"
        );

        let chunk = stream_try_read(server_id, 8).unwrap().unwrap();
        assert_eq!(&chunk, b"PING");
        let _ = handle_close(server_id);

        let (client2, server2) = tcp_pair();
        let id2 = put(Handle::Stream(StreamHandle::Tcp(Arc::new(server2)))).unwrap();
        stream_register_readable(id2, 5000).unwrap();
        stream_deregister_readable(id2).unwrap();
        assert!(!readiness_pending());
        (&client2).write_all(b"X").unwrap();
        assert!(
            readiness_poll(30).unwrap().is_none(),
            "deregistered stream emits no event"
        );
        let _ = handle_close(id2);

        let (_client3, server3) = tcp_pair();
        let id3 = put(Handle::Stream(StreamHandle::Tcp(Arc::new(server3)))).unwrap();
        stream_register_readable(id3, 40).unwrap();
        let mut timed_out = false;
        for _ in 0..50 {
            if let Some(AsyncEvent::Readable { stream_id, .. }) = readiness_poll(20).unwrap() {
                assert_eq!(stream_id, id3);
                timed_out = true;
                break;
            }
        }
        assert!(timed_out, "idle keep-alive timeout should fire Readable");
        assert!(!readiness_pending(), "timed-out stream auto-deregistered");
        let _ = handle_close(id3);
    }

    #[cfg(unix)]
    #[test]
    fn readiness_reactor_watches_unix_streams_without_consuming_bytes() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (client, server) = UnixStream::pair().unwrap();
        let server_id = put(Handle::Stream(StreamHandle::Unix(Arc::new(server)))).unwrap();

        stream_register_readable(server_id, 5000).unwrap();
        (&client).write_all(b"PING").unwrap();

        let mut got = None;
        for _ in 0..50 {
            if let Some(event) = readiness_poll(20).unwrap() {
                got = Some(event);
                break;
            }
        }
        assert!(
            matches!(got, Some(AsyncEvent::Readable { stream_id, .. }) if stream_id == server_id)
        );
        assert!(
            !readiness_pending(),
            "stream auto-deregistered after firing"
        );
        assert_eq!(stream_try_read(server_id, 8).unwrap().unwrap(), b"PING");
        let _ = handle_close(server_id);
    }

    #[test]
    fn stream_clone_keeps_the_os_connection_alive_after_registry_release() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (client, server) = tcp_pair();
        let server_id = put(Handle::Stream(StreamHandle::Tcp(Arc::new(server)))).unwrap();
        let mut transferred = stream_clone(server_id).unwrap();
        handle_close(server_id).unwrap();

        (&client).write_all(b"handoff").unwrap();
        let mut bytes = [0; 7];
        transferred.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"handoff");
    }

    #[test]
    fn stream_shutdown_both_terminates_cloned_endpoint() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (mut client, server) = tcp_pair();
        let server_id = put(Handle::Stream(StreamHandle::Tcp(Arc::new(server)))).unwrap();
        let _retained_clone = stream_clone(server_id).unwrap();

        stream_shutdown_both(server_id).unwrap();
        let mut byte = [0; 1];
        assert_eq!(client.read(&mut byte).unwrap(), 0);
        handle_close(server_id).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn tcp_fd_adoption_registers_the_received_transport() {
        use std::os::fd::IntoRawFd;

        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (client, server) = tcp_pair();
        let received_id = unsafe { stream_adopt_tcp_fd(server.into_raw_fd()) }
            .expect("adopt received TCP descriptor");

        (&client).write_all(b"passed").unwrap();
        let bytes = stream_read(received_id, 16).expect("read adopted descriptor");
        assert_eq!(&bytes, b"passed");
        handle_close(received_id).unwrap();
    }

    #[test]
    fn poisoned_registry_lock_is_recovered() {
        let _ = std::panic::catch_unwind(|| {
            let _guard = registry().lock().unwrap();
            panic!("poison sockets registry for recovery witness");
        });

        let (id, addr) = listener_bind("127.0.0.1:0").unwrap();
        assert!(addr.starts_with("127.0.0.1:"));
        handle_close(id).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn ipv6_only_async_listener_refuses_ipv4_mapped_connect() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (id, address) = listener_bind_async_v6only("[::]:0", true).unwrap();
        let port = address
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse::<u16>().ok())
            .expect("IPv6 listener exposes a port");
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "IPV6_V6ONLY listener must refuse IPv4 admission"
        );
        handle_close(id).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn dual_stack_async_listener_admits_ipv4_mapped_connect() {
        let _serial = REGISTRY_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let (id, address) = listener_bind_async_v6only("[::]:0", false).unwrap();
        let port = address
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse::<u16>().ok())
            .expect("IPv6 listener exposes a port");
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_ok(),
            "IPV6_V6ONLY=false listener must admit IPv4-mapped connections"
        );
        assert!(
            matches!(
                listener_poll(id, 100).unwrap(),
                Some(AsyncEvent::Connection { .. })
            ),
            "an admitted IPv4-mapped connection must reach the async listener queue"
        );
        handle_close(id).unwrap();
    }
}
