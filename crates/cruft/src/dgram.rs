
use crate::net::{install_emitter, net_buffer_from_bytes, net_emit};
use crate::register::{make_callable, make_callable_rooted, new_object, register_method};
use rusty_js_runtime::abstract_ops;
use rusty_js_runtime::caps::{self, ModuleId, ModuleProvenance};
use rusty_js_runtime::promise::{new_promise, resolve_promise};
use rusty_js_runtime::value::{ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_DGRAM_LOOKUP_ID: AtomicU64 = AtomicU64::new(1);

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

struct DgramSock {
    agent_id: AgentId,
    handle: u64,
    socket_object: ObjectRef,
    realm: usize,
}

fn agent_wake(rt: &Runtime) -> rusty_sockets::AsyncListenerWake {
    let wake = rt.agent_wake_handle();
    Arc::new(move || {
        let (lock, cv) = &*wake;
        if let Ok(mut generation) = lock.lock() {
            *generation = generation.wrapping_add(1);
            cv.notify_all();
        }
    })
}

thread_local! {
    static DGRAM_SOCKETS: RefCell<Vec<Option<DgramSock>>> = const { RefCell::new(Vec::new()) };
}

fn dgram_root_key(handle: u64) -> String {
    format!("dgram:socket:{handle}")
}

fn register_socket(rt: &mut Runtime, socket: ObjectRef, handle: u64, realm: usize) {
    rt.retain_host_roots(dgram_root_key(handle), vec![Value::Object(socket)]);
    DGRAM_SOCKETS.with(|sockets| {
        sockets.borrow_mut().push(Some(DgramSock {
            agent_id: rt.agent_id(),
            handle,
            socket_object: socket,
            realm,
        }));
    });
}

pub(crate) fn close_cluster_worker_sockets(rt: &mut Runtime, done: ObjectRef) {

    if let Value::Object(process) = crate::process::canonical_process(rt) {
        rt.set_engine_sentinel(
            process,
            "__cruft_cluster_dgram_retired",
            Value::Boolean(true),
        );
    }
    let agent_id = rt.agent_id();
    let sockets: Vec<ObjectRef> = DGRAM_SOCKETS.with(|entries| {
        entries
            .borrow()
            .iter()
            .flatten()
            .filter(|socket| socket.agent_id == agent_id)
            .map(|socket| socket.socket_object)
            .collect()
    });
    if sockets.is_empty() {
        let _ = rt.call_function(Value::Object(done), Value::Undefined, Vec::new());
        return;
    }

    let remaining = Rc::new(std::cell::Cell::new(sockets.len()));
    for socket in sockets {
        let callback_remaining = remaining.clone();
        let close_done = make_callable_rooted(
            rt,
            "cluster.worker.dgram-close",
            vec![done],
            move |rt, _args| {
                let left = callback_remaining.get().saturating_sub(1);
                callback_remaining.set(left);
                if left == 0 {
                    let _ = rt.call_function(Value::Object(done), Value::Undefined, Vec::new());
                }
                Ok(Value::Undefined)
            },
        );
        let close = rt.object_get(socket, "close");
        if rt.is_callable(&close) {
            let _ = rt.call_function(
                close,
                Value::Object(socket),
                vec![Value::Object(close_done)],
            );
        }
    }
}

fn sval(s: &str) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        s.to_string(),
    )))
}

fn dgram_error(rt: &mut Runtime, name: &str, code: &str, message: &str) -> RuntimeError {
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, name, message)
        .map(|id| {
            rt.object_set(id, "code".into(), sval(code));
            Value::Object(id)
        })
        .unwrap_or_else(|| sval(message));
    RuntimeError::Thrown(error)
}

fn dgram_bind_error_value(
    rt: &mut Runtime,
    error: impl std::fmt::Display,
    address: &str,
    port: u16,
) -> Value {
    let text = error.to_string();

    let errno = text
        .rsplit_once("(os error ")
        .and_then(|(_, rest)| rest.trim_end_matches(')').parse::<i32>().ok());
    let code = match errno {
        Some(libc::EADDRNOTAVAIL) => "EADDRNOTAVAIL",
        Some(libc::EADDRINUSE) => "EADDRINUSE",
        Some(libc::EAFNOSUPPORT) => "EAFNOSUPPORT",
        Some(libc::EPROTONOSUPPORT) => "EPROTONOSUPPORT",
        Some(libc::EACCES) => "EACCES",
        _ if text.contains("Address already in use") || text.contains("EADDRINUSE") => "EADDRINUSE",
        _ => "EINVAL",
    };

    let message = if port == 0 {
        format!("bind {code} {address}")
    } else {
        format!("bind {code} {address}:{port}")
    };
    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
        .map(|id| {
            rt.object_set(id, "code".into(), sval(code));
            rt.object_set(id, "syscall".into(), sval("bind"));
            if let Some(errno) = errno {
                rt.object_set(id, "errno".into(), Value::Number(-(errno as f64)));
            }
            rt.object_set(id, "address".into(), sval(address));
            if port != 0 {
                rt.object_set(id, "port".into(), Value::Number(port as f64));
            }
            Value::Object(id)
        })
        .unwrap_or_else(|| sval(&message))
}

fn dgram_bind_error(
    rt: &mut Runtime,
    error: impl std::fmt::Display,
    address: &str,
    port: u16,
) -> RuntimeError {
    RuntimeError::Thrown(dgram_bind_error_value(rt, error, address, port))
}

fn dgram_ip_blocked_error(rt: &mut Runtime) -> Value {
    let message = "IP address is blocked";
    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
        .map(|id| {
            rt.object_set(id, "code".into(), sval("ERR_IP_BLOCKED"));
            Value::Object(id)
        })
        .unwrap_or_else(|| sval(message))
}

fn dgram_blocked(
    rt: &mut Runtime,
    socket: ObjectRef,
    property: &str,
    address: &str,
) -> Result<bool, RuntimeError> {
    let Value::Object(block_list) = rt.object_get(socket, property) else {
        return Ok(false);
    };
    let check = rt.object_get(block_list, "check");
    if !rt.is_callable(&check) {
        return Ok(false);
    }
    Ok(matches!(
        rt.call_function(check, Value::Object(block_list), vec![sval(address)])?,
        Value::Boolean(true)
    ))
}

fn dgram_buffer_size_system_error(rt: &mut Runtime, operation: &str, errno: i32) -> RuntimeError {
    let (code, detail) = match errno {
        libc::EBADF => ("EBADF", "bad file descriptor"),
        libc::EINVAL => ("EINVAL", "invalid argument"),
        _ => ("UNKNOWN", "unknown error"),
    };
    let syscall = format!("uv_{operation}_buffer_size");
    let message = format!("Could not get or set buffer size: {syscall} returned {code} ({detail})");
    let Some(error) = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
    else {
        return RuntimeError::Thrown(sval(&message));
    };
    rt.object_set(error, "name".into(), sval("SystemError"));
    rt.object_set(error, "code".into(), sval("ERR_SOCKET_BUFFER_SIZE"));
    rt.set_engine_sentinel(
        error,
        "__cruft_node_error_code",
        sval("ERR_SOCKET_BUFFER_SIZE"),
    );
    let info = new_object(rt);
    rt.object_set(info, "errno".into(), Value::Number((-errno) as f64));
    rt.object_set(info, "code".into(), sval(code));
    rt.object_set(info, "message".into(), sval(detail));
    rt.object_set(info, "syscall".into(), sval(&syscall));
    rt.object_set(error, "info".into(), Value::Object(info));

    for (field, value) in [
        ("errno", Value::Number((-errno) as f64)),
        ("syscall", sval(&syscall)),
    ] {
        let getter_value = value.clone();
        let getter = make_callable(rt, &format!("get {field}"), move |_rt, _args| {
            Ok(getter_value.clone())
        });
        let setter = make_callable(rt, &format!("set {field}"), |_rt, _args| {
            Ok(Value::Undefined)
        });
        rt.obj_mut(error).dict_mut().insert(
            PropertyKey::String(field.into()),
            PropertyDescriptor {

                value,
                writable: false,
                enumerable: true,
                configurable: true,
                getter: Some(Value::Object(getter)),
                setter: Some(Value::Object(setter)),
            },
        );
    }
    RuntimeError::Thrown(Value::Object(error))
}

fn dgram_bad_buffer_size(rt: &mut Runtime) -> RuntimeError {
    dgram_error(
        rt,
        "TypeError",
        "ERR_SOCKET_BAD_BUFFER_SIZE",
        "Buffer size must be a positive integer",
    )
}

fn dgram_not_running(rt: &mut Runtime) -> RuntimeError {
    dgram_error(rt, "Error", "ERR_SOCKET_DGRAM_NOT_RUNNING", "Not running")
}

fn dgram_connected_error(rt: &mut Runtime) -> RuntimeError {
    dgram_error(
        rt,
        "Error",
        "ERR_SOCKET_DGRAM_IS_CONNECTED",
        "Already connected",
    )
}

fn dgram_not_connected_error(rt: &mut Runtime) -> RuntimeError {
    dgram_error(
        rt,
        "Error",
        "ERR_SOCKET_DGRAM_NOT_CONNECTED",
        "Not connected",
    )
}

fn dgram_valid_port(value: Option<&Value>) -> Option<u16> {
    match value {
        Some(Value::Number(port))
            if port.is_finite() && port.fract() == 0.0 && *port > 0.0 && *port < 65536.0 =>
        {
            Some(*port as u16)
        }
        _ => None,
    }
}

fn dgram_send_port_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => Some(*number),
        Value::String(_) => Some(abstract_ops::to_number(value)),
        _ => None,
    }
    .filter(|number| number.is_finite() && number.fract() == 0.0)
}

fn dgram_buffer_size_option(
    rt: &mut Runtime,
    options: ObjectRef,
    name: &str,
) -> Result<Option<i32>, RuntimeError> {
    match rt.object_get(options, name) {
        Value::Undefined => Ok(None),
        Value::Number(value)
            if value.is_finite()
                && value.fract() == 0.0
                && value > 0.0
                && value <= i32::MAX as f64 =>
        {
            Ok(Some(value as i32))
        }
        value => Err(dgram_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"options.{name}\" property must be of type number. Received {}",
                dgram_value_description(&value)
            ),
        )),
    }
}

#[cfg(unix)]
fn dgram_socket_buffer_size(handle: u64, option: libc::c_int, set: Option<i32>) -> Option<i32> {
    let fd = rusty_sockets::udp_duplicate_fd(handle).ok()?;
    let result = unsafe {
        if let Some(value) = set {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                option,
                (&value as *const libc::c_int).cast(),
                std::mem::size_of_val(&value) as libc::socklen_t,
            )
        } else {
            let mut value: libc::c_int = 0;
            let mut length = std::mem::size_of_val(&value) as libc::socklen_t;
            let rc = libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                option,
                (&mut value as *mut libc::c_int).cast(),
                &mut length,
            );
            libc::close(fd);
            return (rc == 0).then_some(value);
        }
    };
    unsafe { libc::close(fd) };
    (result == 0).then_some(set.unwrap())
}

#[cfg(not(unix))]
fn dgram_socket_buffer_size(_handle: u64, _option: i32, _set: Option<i32>) -> Option<i32> {
    None
}

fn apply_dgram_buffer_options(rt: &mut Runtime, socket: ObjectRef, handle: u64) {
    #[cfg(unix)]
    for (field, option) in [
        ("__dgram_recv_buffer_size", libc::SO_RCVBUF),
        ("__dgram_send_buffer_size", libc::SO_SNDBUF),
    ] {
        if let Value::Number(value) = rt.object_get(socket, field) {
            let _ = dgram_socket_buffer_size(handle, option, Some(value as i32));
        }
    }
}

#[cfg(unix)]
const DGRAM_SO_RCVBUF: i32 = libc::SO_RCVBUF;
#[cfg(unix)]
const DGRAM_SO_SNDBUF: i32 = libc::SO_SNDBUF;
#[cfg(not(unix))]
const DGRAM_SO_RCVBUF: i32 = 0x1002;
#[cfg(not(unix))]
const DGRAM_SO_SNDBUF: i32 = 0x1001;

fn dgram_value_description(value: &Value) -> String {
    match value {
        Value::Undefined => "undefined".into(),
        Value::Null => "null".into(),
        Value::Number(value) => format!("type number ({value})"),
        Value::Boolean(value) => format!("type boolean ({value})"),
        Value::String(value) => format!("type string ('{}')", value.as_str()),
        Value::Symbol(_) => "type symbol".into(),
        Value::Object(_) => "an instance of Object".into(),
        _ => "an invalid value".into(),
    }
}

fn dgram_endpoint(address: &str, port: u16) -> String {

    let host = address.split_once('%').map_or(address, |(host, _)| host);
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn dgram_is_ip_literal(address: &str) -> bool {
    address
        .split_once('%')
        .map_or(address, |(host, _)| host)
        .parse::<std::net::IpAddr>()
        .is_ok()
}

fn resolve_for_family(address: &str, port: u16, ipv6: bool) -> String {
    use std::net::ToSocketAddrs;
    if let Ok(addrs) = (address, port).to_socket_addrs() {
        let all: Vec<_> = addrs.collect();
        if let Some(a) = all.iter().find(|a| a.is_ipv6() == ipv6) {
            return a.to_string();
        }
        if let Some(a) = all.first() {
            return a.to_string();
        }
    }
    dgram_endpoint(address, port)
}

fn handle_of(rt: &Runtime, obj: ObjectRef) -> Option<u64> {
    match rt.object_get(obj, "__dgram_handle") {
        Value::Number(n) => Some(n as u64),
        _ => None,
    }
}

pub(crate) fn is_ipc_transferable(rt: &Runtime, obj: ObjectRef) -> bool {
    handle_of(rt, obj).is_some()
}

#[cfg(unix)]
pub(crate) fn duplicate_for_ipc_transfer(
    rt: &Runtime,
    socket: ObjectRef,
) -> Result<(std::os::fd::RawFd, String), String> {
    let handle = handle_of(rt, socket).ok_or_else(|| "dgram socket is not bound".to_string())?;
    let sock_type = match rt.object_get(socket, "__dgram_type") {
        Value::String(kind) => kind.as_str().to_string(),
        _ => "udp4".to_string(),
    };
    rusty_sockets::udp_duplicate_fd(handle)
        .map(|fd| (fd, sock_type))
        .map_err(|error| error.to_string())
}

#[cfg(unix)]
pub(crate) fn adopt_for_ipc_transfer(
    rt: &mut Runtime,
    fd: std::os::fd::RawFd,
    sock_type: &str,
    realm: usize,
) -> Result<ObjectRef, String> {
    let handle = unsafe { rusty_sockets::udp_adopt_fd(fd) }.map_err(|error| error.to_string())?;
    let socket = make_socket(rt, sock_type);
    rt.object_set(
        socket,
        "__dgram_handle".into(),
        Value::Number(handle as f64),
    );
    rt.object_set(socket, "_bindState".into(), Value::Number(2.0));
    publish_internal_state(rt, socket, Some(handle));
    register_socket(rt, socket, handle, realm);
    Ok(socket)
}

pub(crate) fn bind_for_cluster(
    rt: &mut Runtime,
    address: &str,
    port: u16,
    sock_type: &str,
    fd: Option<i64>,
    ipv6_only: bool,
) -> Result<ObjectRef, String> {
    let handle = match fd {
        #[cfg(unix)]
        Some(fd) if fd >= 0 => {
            let duplicate = unsafe { libc::dup(fd as libc::c_int) };
            if duplicate < 0 {
                return Err("unable to duplicate cluster UDP fd".into());
            }
            unsafe { rusty_sockets::udp_adopt_fd(duplicate) }.map_err(|error| error.to_string())?
        }
        #[cfg(not(unix))]
        Some(_) => return Err("cluster UDP fd adoption is unavailable on this platform".into()),
        #[cfg(unix)]
        _ if ipv6_only && address.contains(':') => {
            rusty_sockets::udp_bind_v6only(&dgram_endpoint(address, port))
                .map_err(|error| error.to_string())?
                .0
        }
        #[cfg(not(unix))]
        _ if ipv6_only && address.contains(':') => {
            return Err("cluster UDP ipv6Only is unavailable on this platform".into());
        }
        _ => {
            rusty_sockets::udp_bind(&dgram_endpoint(address, port))
                .map_err(|error| error.to_string())?
                .0
        }
    };
    let socket = make_socket(rt, sock_type);
    rt.object_set(
        socket,
        "__dgram_handle".into(),
        Value::Number(handle as f64),
    );

    rt.set_engine_sentinel(
        socket,
        "__dgram_cluster_primary_owner",
        Value::Boolean(true),
    );
    rt.set_engine_sentinel(socket, "__dgram_unref", Value::Boolean(true));
    apply_dgram_buffer_options(rt, socket, handle);
    publish_internal_state(rt, socket, Some(handle));
    register_socket(rt, socket, handle, rt.current_realm);
    Ok(socket)
}

fn adopt_cluster_transfer(
    rt: &mut Runtime,
    socket: ObjectRef,
    received: ObjectRef,
    callback: Option<Value>,
) -> Result<(), RuntimeError> {
    let handle = handle_of(rt, received).ok_or_else(|| {
        RuntimeError::TypeError("cluster UDP reply carried an unbound socket".into())
    })?;
    let agent_id = rt.agent_id();
    DGRAM_SOCKETS.with(|entries| {
        for entry in entries.borrow_mut().iter_mut() {
            if entry.as_ref().is_some_and(|entry| {
                entry.agent_id == agent_id
                    && entry.handle == handle
                    && entry.socket_object == received
            }) {
                *entry = None;
            }
        }
    });
    rt.release_host_roots(&dgram_root_key(handle));
    rt.object_set(received, "__dgram_handle".into(), Value::Undefined);

    let retired = match crate::process::canonical_process(rt) {
        Value::Object(process) => matches!(
            rt.object_get(process, "__cruft_cluster_dgram_retired"),
            Value::Boolean(true)
        ),
        _ => false,
    };
    if retired
        || matches!(
            rt.object_get(socket, "__dgram_closed"),
            Value::Boolean(true)
        )
    {
        let _ = rusty_sockets::handle_close(handle);
        return Ok(());
    }
    rt.object_set(
        socket,
        "__dgram_handle".into(),
        Value::Number(handle as f64),
    );
    apply_dgram_buffer_options(rt, socket, handle);
    publish_internal_state(rt, socket, Some(handle));
    register_socket(rt, socket, handle, rt.current_realm);

    rt.object_set(socket, "_bindState".into(), Value::Number(2.0));
    let mut roots = vec![socket];
    if let Some(Value::Object(callback)) = callback.as_ref() {
        roots.push(*callback);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "dgram cluster bind completion",
        roots,
        move |rt| {
            if matches!(
                rt.object_get(socket, "__dgram_closed"),
                Value::Boolean(true)
            ) {
                return Ok(());
            }
            net_emit(rt, socket, "listening", Vec::new());
            if let Some(callback) = callback {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Object(socket),
                    Vec::new(),
                    None,
                )?;
            }
            let address = rt.object_get(socket, "address");
            if rt.is_callable(&address) {
                let address = rt.call_function(address, Value::Object(socket), Vec::new())?;
                crate::node_stubs::report_cluster_listening(rt, address)?;
            }
            Ok(())
        },
    );
    Ok(())
}

fn finish_bind(
    rt: &mut Runtime,
    socket: ObjectRef,
    port: u16,
    addr: String,
    reuse_port: bool,
    cb: Option<Value>,
) -> Result<(), RuntimeError> {
    let caller = caller_module_id(rt);
    let gate = rt.caps.require_net(
        &caps::Net::none(),
        caps::NetOp::Listen {
            host: addr.clone(),
            port,
        },
        &caller,
    );
    if let Err(e) = gate {
        net_emit(rt, socket, "error", vec![sval(&e.to_string())]);
        return Ok(());
    }
    let ipv6_only = matches!(
        rt.object_get(socket, "__dgram_ipv6_only"),
        Value::Boolean(true)
    );
    match if ipv6_only && addr.contains(':') {
        #[cfg(unix)]
        {
            rusty_sockets::udp_bind_v6only(&dgram_endpoint(&addr, port))
        }
        #[cfg(not(unix))]
        {
            rusty_sockets::udp_bind(&dgram_endpoint(&addr, port))
        }
    } else if reuse_port {
        rusty_sockets::udp_bind_reuseport(&dgram_endpoint(&addr, port))
    } else {
        rusty_sockets::udp_bind(&dgram_endpoint(&addr, port))
    } {
        Ok((handle, _local)) => {
            rt.object_set(
                socket,
                "__dgram_handle".into(),
                Value::Number(handle as f64),
            );
            rt.object_set(socket, "_bindState".into(), Value::Number(2.0));
            apply_dgram_buffer_options(rt, socket, handle);
            publish_internal_state(rt, socket, Some(handle));
            let realm = rt.current_realm;
            register_socket(rt, socket, handle, realm);

            let mut roots = vec![socket];
            if let Some(Value::Object(cb)) = cb.as_ref() {
                roots.push(*cb);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "dgram bind completion",
                roots,
                move |rt| {
                    net_emit(rt, socket, "listening", Vec::new());
                    if let Some(cb) = cb {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            cb,
                            Value::Object(socket),
                            Vec::new(),
                            None,
                        )?;
                    }
                    Ok(())
                },
            );
        }
        Err(e) => {
            rt.object_set(socket, "_bindState".into(), Value::Number(0.0));
            let error = dgram_bind_error_value(rt, e, &addr, port as u16);
            if crate::net::net_listener_count(rt, socket, "error") == 0 {

                if crate::process::has_process_listener(rt, "uncaughtException") {
                    crate::process::emit_process_event_checked(
                        rt,
                        "uncaughtException",
                        vec![error, Value::Undefined],
                    )?;
                } else {
                    return Err(RuntimeError::Thrown(error));
                }
            } else {
                crate::net::net_emit_result(rt, socket, "error", vec![error])?;
            }
        }
    }
    Ok(())
}

fn request_cluster_bind(
    rt: &mut Runtime,
    socket: ObjectRef,
    address: &str,
    port: u16,
    callback: Option<Value>,
    fd: Option<i64>,
) -> Result<bool, RuntimeError> {
    if !crate::node_stubs::is_cluster_worker_bootstrap() {
        return Ok(false);
    }

    rt.materialize_lazy_host_module("cluster");
    let cluster = match rt.global_get("cluster") {
        Value::Object(cluster) => cluster,
        _ => match crate::root_builtin_module(rt, "cluster") {
            Some(cluster) => cluster,
            None => return Ok(false),
        },
    };
    let get_server = rt.object_get(cluster, "_getServer");
    if !rt.is_callable(&get_server) {
        return Ok(false);
    }
    let bind_address = address.to_string();
    rt.object_set(socket, "_bindState".into(), Value::Number(1.0));
    let options = new_object(rt);
    rt.object_set(options, "address".into(), sval(address));
    rt.object_set(options, "port".into(), Value::Number(port as f64));
    rt.object_set(
        options,
        "addressType".into(),
        rt.object_get(socket, "__dgram_type"),
    );
    rt.object_set(
        options,
        "ipv6Only".into(),
        rt.object_get(socket, "__dgram_ipv6_only"),
    );
    rt.object_set(options, "fd".into(), Value::Number(fd.unwrap_or(-1) as f64));
    let mut roots = vec![socket];
    if let Some(Value::Object(callback)) = callback.as_ref() {
        roots.push(*callback);
    }
    let completion =
        make_callable_rooted(rt, "dgram.cluster-bind-reply", roots, move |rt, values| {
            if matches!(
                rt.object_get(socket, "__dgram_closed"),
                Value::Boolean(true)
            ) {

                if let Some(Value::Object(received)) = values.get(1) {
                    let close = rt.object_get(*received, "close");
                    if rt.is_callable(&close) {
                        rt.call_function(close, Value::Object(*received), Vec::new())?;
                    }
                }
                return Ok(Value::Undefined);
            }
            let failed = matches!(values.first(), Some(Value::Number(code)) if *code != 0.0)
                || matches!(
                    values.first(),
                    Some(Value::String(_)) | Some(Value::Object(_))
                );
            if failed {
                rt.object_set(socket, "_bindState".into(), Value::Number(0.0));
                let error = match values.first() {
                    Some(Value::Number(code)) => {
                        cluster_bind_error(rt, *code as i32, &bind_address)
                    }
                    Some(error) => error.clone(),
                    None => cluster_bind_error(rt, -4094, &bind_address),
                };
                net_emit(rt, socket, "error", vec![error]);
                return Ok(Value::Undefined);
            }
            let Some(Value::Object(received)) = values.get(1) else {
                net_emit(
                    rt,
                    socket,
                    "error",
                    vec![sval("cluster UDP bind reply missing handle")],
                );
                return Ok(Value::Undefined);
            };
            adopt_cluster_transfer(rt, socket, *received, callback.clone())?;
            Ok(Value::Undefined)
        });
    rt.call_function(
        get_server,
        Value::Object(cluster),
        vec![
            Value::Object(socket),
            Value::Object(options),
            Value::Object(completion),
        ],
    )?;
    Ok(true)
}

fn cluster_bind_error(rt: &mut Runtime, code: i32, address: &str) -> Value {
    let name = match code {
        -4094 => "UNKNOWN",
        -13 => "EACCES",
        -98 => "EADDRINUSE",
        -99 => "EADDRNOTAVAIL",
        -1 => "EPERM",
        _ => "UNKNOWN",
    };
    let message = format!("bind {name} {address}");
    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
        .map(|error| {
            rt.object_set(error, "code".into(), sval(name));
            rt.object_set(error, "errno".into(), Value::Number(code as f64));
            rt.object_set(error, "syscall".into(), sval("bind"));
            rt.object_set(error, "address".into(), sval(address));
            Value::Object(error)
        })
        .unwrap_or_else(|| sval(&message))
}

fn state_symbol(rt: &mut Runtime) -> Option<Rc<String>> {
    match rt.symbol_for_via(&[sval("nodejs.dgram.state")]) {
        Ok(Value::Symbol(symbol)) => Some(symbol),
        _ => None,
    }
}

fn publish_internal_state(rt: &mut Runtime, socket: ObjectRef, handle: Option<u64>) {
    let Some(symbol) = state_symbol(rt) else {
        return;
    };
    let handle_state = match rt.object_get(socket, "__dgram_internal_handle") {
        Value::Object(handle_state) => handle_state,
        _ => {
            let handle_state = new_object(rt);
            let lookup_socket = socket;
            let lookup = make_callable(rt, "dgram.handle.lookup", move |rt, args| {
                let address = match args.first() {
                    Some(Value::String(address)) => address.as_str().to_string(),
                    _ => return Ok(Value::Undefined),
                };
                let Some(callback) = args.get(1).filter(|value| rt.is_callable(value)).cloned()
                else {
                    return Ok(Value::Undefined);
                };
                let family = if matches!(rt.object_get(lookup_socket, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6")
                {
                    6.0
                } else {
                    4.0
                };
                let lookup = rt
                    .load_module("node:dns")
                    .ok()
                    .map(|dns| rt.object_get(dns, "lookup"))
                    .filter(|lookup| rt.is_callable(lookup));
                if let Some(lookup) = lookup {
                    let _ = rt.call_function(
                        lookup,
                        Value::Undefined,
                        vec![sval(&address), Value::Number(family), callback],
                    );
                }
                Ok(Value::Undefined)
            });
            rt.object_set(handle_state, "lookup".into(), Value::Object(lookup));

            let bind_socket = socket;
            let bind = make_callable(rt, "dgram.handle.bind", move |rt, args| {
                let address = match args.first() {
                    Some(Value::String(address)) => address.as_str().to_string(),
                    _ => return Ok(Value::Undefined),
                };
                let port = match args.get(1) {
                    Some(Value::Number(port)) => *port as u16,
                    _ => return Ok(Value::Undefined),
                };
                let reuse_port = matches!(
                    rt.object_get(bind_socket, "__dgram_reuse_port"),
                    Value::Boolean(true)
                );
                let callback = rt.object_get(bind_socket, "__dgram_bind_callback");
                rt.object_set(
                    bind_socket,
                    "__dgram_bind_callback".into(),
                    Value::Undefined,
                );
                finish_bind(
                    rt,
                    bind_socket,
                    port,
                    address,
                    reuse_port,
                    rt.is_callable(&callback).then_some(callback),
                )?;
                Ok(Value::Undefined)
            });
            rt.object_set(handle_state, "bind".into(), Value::Object(bind));
            let message_socket = socket;
            let onmessage = make_callable(rt, "dgram.handle.onmessage", move |rt, args| {
                if matches!(args.first(), Some(Value::Number(status)) if *status < 0.0) {
                    let error =
                        rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "recvmsg")
                            .map(|id| {
                                rt.object_set(id, "syscall".into(), sval("recvmsg"));
                                Value::Object(id)
                            })
                            .unwrap_or_else(|| sval("recvmsg"));
                    net_emit(rt, message_socket, "error", vec![error]);
                }
                Ok(Value::Undefined)
            });
            rt.object_set(handle_state, "onmessage".into(), Value::Object(onmessage));

            let handle_socket = socket;
            register_method(rt, handle_state, "hasRef", move |rt, _args| {
                Ok(Value::Boolean(
                    !matches!(
                        rt.object_get(handle_socket, "__dgram_unref"),
                        Value::Boolean(true)
                    ) && !matches!(
                        rt.object_get(handle_socket, "__dgram_closed"),
                        Value::Boolean(true)
                    ),
                ))
            });
            let handle_socket = socket;
            register_method(rt, handle_state, "ref", move |rt, _args| {
                let method = rt.object_get(handle_socket, "ref");
                if rt.is_callable(&method) {
                    let _ = rt.call_function(method, Value::Object(handle_socket), Vec::new());
                }
                Ok(Value::Object(handle_socket))
            });
            let handle_socket = socket;
            register_method(rt, handle_state, "unref", move |rt, _args| {
                let method = rt.object_get(handle_socket, "unref");
                if rt.is_callable(&method) {
                    let _ = rt.call_function(method, Value::Object(handle_socket), Vec::new());
                }
                Ok(Value::Object(handle_socket))
            });
            let handle_socket = socket;
            register_method(rt, handle_state, "close", move |rt, args| {
                let method = rt.object_get(handle_socket, "close");
                if rt.is_callable(&method) {
                    rt.call_function(method, Value::Object(handle_socket), args.to_vec())?;
                }
                Ok(Value::Undefined)
            });
            rt.object_set(
                socket,
                "__dgram_internal_handle".into(),
                Value::Object(handle_state),
            );
            handle_state
        }
    };
    rt.object_set(
        handle_state,
        "fd".into(),
        handle
            .and_then(|handle| rusty_sockets::udp_raw_fd(handle).ok())
            .map(|fd| Value::Number(fd as f64))
            .unwrap_or(Value::Undefined),
    );
    let state = match rt.object_get(socket, "__dgram_internal_state") {
        Value::Object(state) => state,
        _ => {
            let state = new_object(rt);
            rt.object_set(
                socket,
                "__dgram_internal_state".into(),
                Value::Object(state),
            );
            state
        }
    };
    rt.object_set(state, "handle".into(), Value::Object(handle_state));
    rt.obj_mut(socket).dict_mut().insert(
        PropertyKey::Symbol(symbol),
        PropertyDescriptor {
            value: Value::Object(state),
            writable: true,
            enumerable: false,
            configurable: true,
            getter: None,
            setter: None,
        },
    );
}

pub fn make_internal_dgram_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    if let Some(symbol) = state_symbol(rt) {
        rt.object_set(module, "kStateSymbol".into(), Value::Symbol(symbol));
    }
    register_method(rt, module, "_createSocketHandle", |rt, args| {
        let kind = match args.get(2) {
            Some(Value::String(kind)) if matches!(kind.as_str(), "udp4" | "udp6") => kind.as_str(),
            _ => return Ok(Value::Number(-22.0)),
        };
        #[cfg(unix)]
        {
            let fd = match args.get(3) {
                Some(Value::Number(fd)) if fd.is_finite() && fd.fract() == 0.0 && *fd >= 0.0 => {
                    let fd = *fd as libc::c_int;
                    let mut socket_type: libc::c_int = 0;
                    let mut length = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
                    let valid = unsafe {
                        libc::getsockopt(
                            fd,
                            libc::SOL_SOCKET,
                            libc::SO_TYPE,
                            (&mut socket_type as *mut libc::c_int).cast(),
                            &mut length,
                        )
                    } == 0
                        && socket_type == libc::SOCK_DGRAM;
                    if !valid {
                        return Ok(Value::Number(-22.0));
                    }
                    let duplicate = unsafe { libc::dup(fd) };
                    if duplicate < 0 {
                        return Ok(Value::Number(-22.0));
                    }
                    duplicate
                }
                Some(_) => return Ok(Value::Number(-22.0)),
                None => {
                    let address = match (args.first(), args.get(1)) {
                        (Some(Value::String(host)), Some(Value::Number(port)))
                            if port.is_finite()
                                && port.fract() == 0.0
                                && *port >= 0.0
                                && *port <= 65535.0 =>
                        {
                            if host.as_str().parse::<std::net::IpAddr>().is_err() {
                                return Ok(Value::Number(-22.0));
                            }
                            if host.contains(':') {
                                format!("[{}]:{}", host.as_str(), *port as u16)
                            } else {
                                format!("{}:{}", host.as_str(), *port as u16)
                            }
                        }
                        (
                            Some(Value::Null | Value::Undefined),
                            Some(Value::Null | Value::Undefined),
                        ) => {
                            return Ok(Value::Object(
                                crate::node_stubs::make_internal_test_udp_handle(rt, -1),
                            ));
                        }
                        _ => return Ok(Value::Number(-22.0)),
                    };
                    let Ok((handle, _)) = rusty_sockets::udp_bind(&address) else {
                        return Ok(Value::Number(-22.0));
                    };
                    let duplicate = rusty_sockets::udp_duplicate_fd(handle).ok();
                    let _ = rusty_sockets::handle_close(handle);
                    let Some(duplicate) = duplicate else {
                        return Ok(Value::Number(-22.0));
                    };
                    duplicate
                }
            };
            let _ = kind;
            return Ok(Value::Object(
                crate::node_stubs::make_internal_test_udp_handle(rt, fd),
            ));
        }
        #[cfg(not(unix))]
        {
            let _ = kind;
            Ok(Value::Number(-22.0))
        }
    });
    module
}

fn dgram_is_js_array(rt: &mut Runtime, id: ObjectRef) -> bool {
    if let Value::Object(arr) = rt.global_get("Array") {
        let f = rt.object_get(arr, "isArray");
        if rt.is_callable(&f) {
            if let Ok(Value::Boolean(b)) =
                rt.call_function(f, Value::Undefined, vec![Value::Object(id)])
            {
                return b;
            }
        }
    }
    false
}

fn msg_bytes(rt: &mut Runtime, v: &Value) -> Vec<u8> {
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) => {

            if dgram_is_js_array(rt, *id) {
                let len = match rt.object_get(*id, "length") {
                    Value::Number(n) => n as usize,
                    _ => 0,
                };
                let mut out = Vec::new();
                for i in 0..len {
                    let el = rt.object_get(*id, &i.to_string());
                    out.extend(msg_bytes(rt, &el));
                }
                return out;
            }
            let len = match rt.object_get(*id, "length") {
                Value::Number(n) => n as usize,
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

fn dgram_message_valid(rt: &mut Runtime, value: &Value) -> bool {
    match value {
        Value::String(_) => true,
        Value::Object(id) if dgram_is_js_array(rt, *id) => {
            let len = match rt.object_get(*id, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            (0..len).all(|index| dgram_message_valid(rt, &rt.object_get(*id, &index.to_string())))
        }
        Value::Object(id) => matches!(rt.object_get(*id, "length"), Value::Number(_)),
        _ => false,
    }
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let agent_id = rt.agent_id();
    let socks: Vec<(u64, ObjectRef, usize)> = DGRAM_SOCKETS.with(|v| {
        v.borrow()
            .iter()
            .filter_map(|s| {
                s.as_ref().and_then(|s| {
                    (s.agent_id == agent_id
                        && !matches!(
                            rt.object_get(s.socket_object, "__dgram_cluster_primary_owner"),
                            Value::Boolean(true)
                        ))
                    .then_some((s.handle, s.socket_object, s.realm))
                })
            })
            .collect()
    });
    for (handle, sock, realm) in socks {
        match rusty_sockets::udp_try_recv(handle, 65536) {
            Ok(Some((bytes, from))) => {
                let prior = rt.enter_realm(realm);
                let buf = net_buffer_from_bytes(rt, &bytes);

                let (addr, port) = match from.rsplit_once(':') {
                    Some((a, p)) => (
                        a.trim_matches(['[', ']']).to_string(),
                        p.parse::<f64>().unwrap_or(0.0),
                    ),
                    None => (from.clone(), 0.0),
                };
                let blocked = match dgram_blocked(rt, sock, "__dgram_receive_block_list", &addr) {
                    Ok(blocked) => blocked,
                    Err(error) => {
                        rt.exit_realm(prior);
                        return Err(error);
                    }
                };
                if blocked {
                    rt.exit_realm(prior);
                    return Ok(true);
                }
                let family = if addr.contains(':') { "IPv6" } else { "IPv4" };
                let rinfo = new_object(rt);
                rt.object_set(rinfo, "address".into(), sval(&addr));
                rt.object_set(rinfo, "family".into(), sval(family));
                rt.object_set(rinfo, "port".into(), Value::Number(port));
                rt.object_set(rinfo, "size".into(), Value::Number(bytes.len() as f64));
                net_emit(rt, sock, "message", vec![buf, Value::Object(rinfo)]);
                rt.exit_realm(prior);
                return Ok(true);
            }
            Ok(None) => {

                let _ = rusty_sockets::udp_register_readable_with_waker(handle, agent_wake(rt));
            }
            Err(_) => {}
        }
    }
    Ok(false)
}

pub fn has_refed_handles(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    DGRAM_SOCKETS.with(|sockets| {
        sockets.borrow().iter().flatten().any(|socket| {
            socket.agent_id == agent_id
                && !matches!(
                    rt.object_get(socket.socket_object, "__dgram_unref"),
                    Value::Boolean(true)
                )
        })
    })
}

fn make_socket(rt: &mut Runtime, sock_type: &str) -> ObjectRef {
    let obj = new_object(rt);
    install_emitter(rt, obj);
    rt.object_set(obj, "__dgram_type".into(), sval(sock_type));
    rt.object_set(obj, "__dgram_send_queue_size".into(), Value::Number(0.0));
    rt.object_set(obj, "__dgram_send_queue_count".into(), Value::Number(0.0));
    rt.object_set(obj, "_bindState".into(), Value::Number(0.0));

    rt.object_set(obj, "type".into(), sval(sock_type));
    publish_internal_state(rt, obj, None);

    register_method(rt, obj, "getSendQueueSize", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Number(0.0)),
        };
        Ok(rt.object_get(this, "__dgram_send_queue_size"))
    });
    register_method(rt, obj, "getSendQueueCount", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Number(0.0)),
        };
        Ok(rt.object_get(this, "__dgram_send_queue_count"))
    });

    register_method(rt, obj, "bind", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };

        if handle_of(rt, this).is_some() {
            let error = rusty_js_runtime::intrinsics::make_error_instance(
                rt,
                "Error",
                "Socket is already bound",
            )
            .expect("Error intrinsic");
            rt.object_set(error, "code".into(), sval("ERR_SOCKET_ALREADY_BOUND"));
            return Err(RuntimeError::Thrown(Value::Object(error)));
        }
        let cb = args.iter().rev().find(|v| rt.is_callable(v)).cloned();

        if crate::permission::enabled() && !crate::permission::has("net", None) {
            let error = rusty_js_runtime::intrinsics::make_error_instance(
                rt,
                "Error",
                "Access to this API has been restricted. Use --allow-net to manage permissions.",
            )
            .map(|error| {
                rt.object_set(error, "code".into(), sval("ERR_ACCESS_DENIED"));
                Value::Object(error)
            })
            .unwrap_or_else(|| sval("Access to this API has been restricted. Use --allow-net to manage permissions."));
            let mut roots = vec![this];
            if let Value::Object(error_object) = &error {
                roots.push(*error_object);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "dgram permission denial",
                roots,
                move |rt| {
                    net_emit(rt, this, "error", vec![error]);
                    Ok(())
                },
            );
            return Ok(rt.current_this());
        }
        let requested_fd = match args.first() {
            Some(Value::Object(o)) => match rt.object_get(*o, "fd") {
                Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 => Some(fd as i64),
                _ => None,
            },
            _ => None,
        };
        if let Some(fd) = requested_fd {
            if request_cluster_bind(rt, this, "0.0.0.0", 0, cb.clone(), Some(fd))? {
                return Ok(rt.current_this());
            }
            let dgram_owns_fd = DGRAM_SOCKETS.with(|sockets| {
                sockets.borrow().iter().flatten().any(|entry| {
                    entry.agent_id == rt.agent_id()
                        && rusty_sockets::udp_raw_fd(entry.handle).ok() == Some(fd as i32)
                })
            });
            let err = if dgram_owns_fd {
                let id =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "open EEXIST")
                        .expect("Error intrinsic");
                rt.object_set(id, "code".into(), sval("EEXIST"));
                Value::Object(id)
            } else if crate::node_stubs::internal_test_fd_is_tcp(fd) {
                let id = rusty_js_runtime::intrinsics::make_error_instance(
                    rt,
                    "TypeError",
                    "Unsupported fd type: TCP",
                )
                .expect("Error intrinsic");
                rt.object_set(id, "code".into(), sval("ERR_INVALID_FD_TYPE"));
                Value::Object(id)
            } else if fd < 0 {
                let id = rusty_js_runtime::intrinsics::make_error_instance(
                    rt,
                    "TypeError",
                    "The \"fd\" argument must be a non-negative integer",
                )
                .expect("Error intrinsic");
                rt.object_set(id, "code".into(), sval("ERR_INVALID_ARG_VALUE"));
                Value::Object(id)
            } else {
                #[cfg(unix)]
                {

                    let duplicate = unsafe { libc::dup(fd as libc::c_int) };
                    if duplicate >= 0 {
                        if let Ok(handle) = unsafe { rusty_sockets::udp_adopt_fd(duplicate) } {
                            rt.object_set(
                                this,
                                "__dgram_handle".into(),
                                Value::Number(handle as f64),
                            );
                            apply_dgram_buffer_options(rt, this, handle);
                            publish_internal_state(rt, this, Some(handle));
                            register_socket(rt, this, handle, rt.current_realm);
                            let mut roots = vec![this];
                            if let Some(Value::Object(callback)) = cb.as_ref() {
                                roots.push(*callback);
                            }
                            rt.enqueue_host_phase_rooted(
                                HostEnqueuePhase::HostCompletionMacrotask,
                                "dgram fd bind completion",
                                roots,
                                move |rt| {
                                    net_emit(rt, this, "listening", Vec::new());
                                    if let Some(callback) = cb {
                                        rt.call_function(
                                            callback,
                                            Value::Object(this),
                                            Vec::new(),
                                        )?;
                                    }
                                    Ok(())
                                },
                            );
                            return Ok(rt.current_this());
                        }
                    }
                }
                let id = rusty_js_runtime::intrinsics::make_error_instance(
                    rt,
                    "Error",
                    "Unable to bind UDP socket to the supplied fd",
                )
                .expect("Error intrinsic");
                rt.object_set(id, "code".into(), sval("EINVAL"));
                Value::Object(id)
            };
            return Err(RuntimeError::Thrown(err));
        }
        let port = match args.first() {
            Some(Value::Number(n)) => *n as u16,
            Some(Value::Object(o)) => match rt.object_get(*o, "port") {
                Value::Number(n) => n as u16,
                _ => 0,
            },
            _ => 0,
        };
        let explicit_address = matches!(args.get(1), Some(Value::String(_)))
            || matches!(args.first(), Some(Value::Object(options)) if matches!(rt.object_get(*options, "address"), Value::String(_)));
        let addr = match args.get(1) {
            Some(Value::String(s)) => s.as_str().to_string(),
            _ => match args.first() {
                Some(Value::Object(options)) => match rt.object_get(*options, "address") {
                    Value::String(address) => address.as_str().to_string(),
                    _ => "0.0.0.0".to_string(),
                },
                _ if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6") => {
                    "::".to_string()
                }
                _ => "0.0.0.0".to_string(),
            },
        };
        let reuse_port = matches!(
            rt.object_get(this, "__dgram_reuse_port"),
            Value::Boolean(true)
        );

        if !reuse_port && request_cluster_bind(rt, this, &addr, port, cb.clone(), None)? {
            return Ok(rt.current_this());
        }

        if explicit_address && addr.parse::<std::net::IpAddr>().is_ok() {
            finish_bind(rt, this, port, addr, reuse_port, cb)?;
            return Ok(rt.current_this());
        }
        let state_handle = match rt.object_get(this, "__dgram_internal_handle") {
            Value::Object(handle) => handle,
            _ => {
                publish_internal_state(rt, this, handle_of(rt, this));
                match rt.object_get(this, "__dgram_internal_handle") {
                    Value::Object(handle) => handle,
                    _ => return Ok(rt.current_this()),
                }
            }
        };
        let custom_lookup = rt.object_get(this, "__dgram_lookup");
        let lookup = if rt.is_callable(&custom_lookup) {
            custom_lookup.clone()
        } else {
            rt.object_get(state_handle, "lookup")
        };
        if !rt.is_callable(&lookup) {
            finish_bind(rt, this, port, addr, reuse_port, cb)?;
            return Ok(rt.current_this());
        }
        let family = if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6")
        {
            6.0
        } else {
            4.0
        };
        let lookup_id = NEXT_DGRAM_LOOKUP_ID.fetch_add(1, Ordering::Relaxed);
        let root_key = format!("dgram:bind-lookup:{lookup_id}");
        let callback_key = root_key.clone();
        let callback_addr = addr.clone();
        let callback_cb = cb.clone();
        let callback = make_callable(rt, "dgram.bind.lookup", move |rt, values| {
            rt.release_host_roots(&callback_key);

            if matches!(rt.object_get(this, "__dgram_closed"), Value::Boolean(true)) {
                return Ok(Value::Undefined);
            }
            if let Some(error) = values
                .first()
                .filter(|value| !matches!(value, Value::Null | Value::Undefined))
            {
                net_emit(rt, this, "error", vec![error.clone()]);
                return Ok(Value::Undefined);
            }
            let resolved = match values.get(1) {
                Some(Value::String(address)) => address.as_str().to_string(),
                _ => {
                    net_emit(
                        rt,
                        this,
                        "error",
                        vec![sval("dgram lookup returned no address")],
                    );
                    return Ok(Value::Undefined);
                }
            };
            rt.object_set(
                this,
                "__dgram_bind_callback".into(),
                callback_cb.clone().unwrap_or(Value::Undefined),
            );
            let state_handle = match rt.object_get(this, "__dgram_internal_handle") {
                Value::Object(handle) => handle,
                _ => return Ok(Value::Undefined),
            };
            let bind = rt.object_get(state_handle, "bind");
            if !rt.is_callable(&bind) {
                return Ok(Value::Undefined);
            }
            rt.call_function(
                bind,
                Value::Object(state_handle),
                vec![
                    sval(&resolved),
                    Value::Number(port as f64),
                    Value::Number(if reuse_port { 1.0 } else { 0.0 }),
                ],
            )?;
            Ok(Value::Undefined)
        });
        rt.retain_host_roots(
            root_key.clone(),
            vec![
                Value::Object(this),
                Value::Object(callback),
                cb.clone().unwrap_or(Value::Undefined),
            ],
        );
        let lookup_args = if rt.is_callable(&custom_lookup) {
            vec![
                sval(&callback_addr),
                Value::Number(family),
                Value::Object(callback),
            ]
        } else {
            vec![sval(&callback_addr), Value::Object(callback)]
        };
        if let Err(error) = rt.call_function(lookup, Value::Object(state_handle), lookup_args) {
            rt.release_host_roots(&root_key);
            return Err(error);
        }
        Ok(rt.current_this())
    });

    register_method(rt, obj, "send", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let message = args.first().cloned().unwrap_or(Value::Undefined);
        if !dgram_message_valid(rt, &message) {
            return Err(dgram_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"buffer\" argument must be of type string or an instance of Buffer, TypedArray, or DataView. Received {}",
                    dgram_value_description(&message)
                ),
            ));
        }

        if matches!(rt.object_get(this, "_bindState"), Value::Number(state) if state == 1.0) {
            let queued_args = args.to_vec();
            let mut roots = vec![this];
            roots.extend(queued_args.iter().filter_map(|value| match value {
                Value::Object(id) => Some(*id),
                _ => None,
            }));
            let resend = make_callable_rooted(rt, "dgramQueuedSend", roots, move |rt, _| {
                let send = rt.object_get(this, "send");
                if rt.is_callable(&send) {
                    rt.call_function(send, Value::Object(this), queued_args.clone())?;
                }
                Ok(Value::Undefined)
            });
            let once = rt.object_get(this, "once");
            if rt.is_callable(&once) {
                rt.call_function(
                    once,
                    Value::Object(this),
                    vec![sval("listening"), Value::Object(resend)],
                )?;
                return Ok(Value::Undefined);
            }
        }
        let mut bytes = msg_bytes(rt, &message);

        let tail = args.get(1..).unwrap_or(&[]);
        let connected = matches!(
            rt.object_get(this, "__dgram_connected"),
            Value::Boolean(true)
        );
        let positional: Vec<&Value> = tail.iter().filter(|value| !rt.is_callable(value)).collect();
        let address_candidate = match positional.as_slice() {
            [Value::Number(_), address] => Some(*address),
            [Value::Number(_), Value::Number(_), Value::Number(_), address] => Some(*address),
            _ => None,
        };

        if !connected {
            if let Some(address) = address_candidate {
                if !matches!(address, Value::String(_) | Value::Null | Value::Undefined) {
                    return Err(dgram_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"address\" argument must be of type string. Received {}",
                            dgram_value_description(address)
                        ),
                    ));
                }
            }
        }
        let string_port = tail
            .first()
            .filter(|value| matches!(value, Value::String(_)))
            .and_then(|value| dgram_send_port_number(value));
        let nums: Vec<f64> = tail
            .iter()
            .enumerate()
            .filter_map(|(index, value)| match value {
                Value::Number(number) => Some(*number),
                Value::String(_) if index == 0 => string_port,
                _ => None,
            })
            .collect();
        let address = tail
            .iter()
            .skip(usize::from(string_port.is_some()))
            .find_map(|v| {
                if let Value::String(s) = v {
                    Some(s.as_str().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let port = if nums.len() >= 2 {
            let (off, len) = (nums[0] as usize, nums[1] as usize);
            if off > bytes.len() {
                return Err(dgram_error(
                    rt,
                    "RangeError",
                    "ERR_BUFFER_OUT_OF_BOUNDS",
                    "\"offset\" is outside of buffer bounds",
                ));
            }
            let end = off.saturating_add(len);
            if end > bytes.len() {
                return Err(dgram_error(
                    rt,
                    "RangeError",
                    "ERR_BUFFER_OUT_OF_BOUNDS",
                    "\"length\" is outside of buffer bounds",
                ));
            }
            bytes = bytes[off..end].to_vec();
            nums.get(2)
                .copied()
                .or_else(|| {
                    connected.then(|| match rt.object_get(this, "__dgram_remote_port") {
                        Value::Number(port) => port,
                        _ => 0.0,
                    })
                })
                .unwrap_or(0.0) as u16
        } else {
            nums.last()
                .copied()
                .or_else(|| {
                    connected.then(|| match rt.object_get(this, "__dgram_remote_port") {
                        Value::Number(port) => port,
                        _ => 0.0,
                    })
                })
                .unwrap_or(0.0) as u16
        };
        if nums.len() >= 3
            && !matches!(
                rt.object_get(this, "__dgram_connected"),
                Value::Boolean(true)
            )
            && (nums[2] <= 0.0 || nums[2] >= 65536.0)
        {
            return Err(dgram_error(
                rt,
                "RangeError",
                "ERR_SOCKET_BAD_PORT",
                "Port should be > 0 and < 65536",
            ));
        }
        let has_explicit_destination = nums.len() >= 3
            || (nums.len() == 1 && tail.iter().any(|value| matches!(value, Value::String(_))));
        if connected && has_explicit_destination {
            return Err(dgram_connected_error(rt));
        }
        let cb = args.iter().rev().find(|v| rt.is_callable(v)).cloned();
        let address = if connected && !has_explicit_destination {
            match rt.object_get(this, "__dgram_remote_address") {
                Value::String(address) => address.as_str().to_string(),
                _ => address,
            }
        } else {
            address
        };

        if !dgram_is_ip_literal(&address) {
            let state_handle = match rt.object_get(this, "__dgram_internal_handle") {
                Value::Object(handle) => handle,
                _ => {
                    publish_internal_state(rt, this, handle_of(rt, this));
                    match rt.object_get(this, "__dgram_internal_handle") {
                        Value::Object(handle) => handle,
                        _ => return Ok(Value::Undefined),
                    }
                }
            };
            let custom_lookup = rt.object_get(this, "__dgram_lookup");
            let lookup = if rt.is_callable(&custom_lookup) {
                custom_lookup.clone()
            } else {
                rt.object_get(state_handle, "lookup")
            };
            if rt.is_callable(&lookup) {
                let lookup_id = NEXT_DGRAM_LOOKUP_ID.fetch_add(1, Ordering::Relaxed);
                let root_key = format!("dgram:send-lookup:{lookup_id}");
                let callback_key = root_key.clone();
                let callback_address = address.clone();
                let callback_args = args.to_vec();
                let callback_cb = cb.clone();
                let callback = make_callable(rt, "dgram.send.lookup", move |rt, values| {
                    rt.release_host_roots(&callback_key);
                    if let Some(error) = values
                        .first()
                        .filter(|value| !matches!(value, Value::Null | Value::Undefined))
                    {
                        if let Some(callback) = callback_cb.clone() {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                callback,
                                Value::Undefined,
                                vec![error.clone()],
                                None,
                            )?;
                        } else {
                            net_emit(rt, this, "error", vec![error.clone()]);
                        }
                        return Ok(Value::Undefined);
                    }
                    let Some(Value::String(resolved)) = values.get(1) else {
                        let error = rusty_js_runtime::intrinsics::make_error_instance(
                            rt,
                            "Error",
                            "dgram lookup returned no address",
                        )
                        .map(Value::Object)
                        .unwrap_or_else(|| sval("dgram lookup returned no address"));
                        if let Some(callback) = callback_cb.clone() {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                callback,
                                Value::Undefined,
                                vec![error],
                                None,
                            )?;
                        } else {
                            net_emit(rt, this, "error", vec![error]);
                        }
                        return Ok(Value::Undefined);
                    };
                    let mut resolved_args = callback_args.clone();
                    let Some(destination) = resolved_args.iter_mut().skip(1).find(|value| {
                        matches!(value, Value::String(value) if value.as_str() == callback_address)
                    }) else {
                        return Ok(Value::Undefined);
                    };
                    *destination = sval(resolved.as_str());
                    let send = rt.object_get(this, "send");
                    if rt.is_callable(&send) {
                        rt.call_function(send, Value::Object(this), resolved_args)?;
                    }
                    Ok(Value::Undefined)
                });
                rt.retain_host_roots(
                    root_key.clone(),
                    vec![
                        Value::Object(this),
                        Value::Object(callback),
                        cb.clone().unwrap_or(Value::Undefined),
                    ],
                );
                let family = if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6")
                {
                    6.0
                } else {
                    4.0
                };
                let lookup_args = if rt.is_callable(&custom_lookup) {
                    vec![
                        sval(&address),
                        Value::Number(family),
                        Value::Object(callback),
                    ]
                } else {
                    vec![sval(&address), Value::Object(callback)]
                };
                if let Err(error) =
                    rt.call_function(lookup, Value::Object(state_handle), lookup_args)
                {
                    rt.release_host_roots(&root_key);
                    return Err(error);
                }
                return Ok(Value::Undefined);
            }
        }
        let blocked = dgram_blocked(rt, this, "__dgram_send_block_list", &address)?;
        let ipv6 = matches!(rt.object_get(this, "__dgram_type"), Value::String(ref t) if t.as_str() == "udp6");

        if !blocked && handle_of(rt, this).is_none() {
            let implicit_bind = if ipv6 { "[::]:0" } else { "0.0.0.0:0" };
            if let Ok((handle, _)) = rusty_sockets::udp_bind(implicit_bind) {
                rt.object_set(this, "__dgram_handle".into(), Value::Number(handle as f64));
                publish_internal_state(rt, this, Some(handle));
                let realm = rt.current_realm;
                register_socket(rt, this, handle, realm);
                let socket = this;
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "dgram implicit bind completion",
                    vec![socket],
                    move |rt| {
                        net_emit(rt, socket, "listening", Vec::new());
                        Ok(())
                    },
                );
            }
        }
        let target = resolve_for_family(&address, port, ipv6);
        let byte_count = bytes.len();

        let send_succeeded = if blocked || bytes.len() > 65_507 {
            false
        } else {
            handle_of(rt, this)
                .and_then(|handle| rusty_sockets::udp_send_to(handle, &bytes, &target).ok())
                .is_some()
        };
        if std::env::var_os("CRUFT_DGRAM_SEND_TRACE").is_some() {
            static SENDS: AtomicU64 = AtomicU64::new(0);
            let sends = SENDS.fetch_add(1, Ordering::Relaxed) + 1;
            if sends <= 4 {
                eprintln!(
                    "[dgram-send-trace pid={}] send={sends} target={target} succeeded={send_succeeded} unrefed={}",
                    std::process::id(),
                    matches!(rt.object_get(this, "__dgram_unref"), Value::Boolean(true)),
                );
            }
        }
        let queue_size = match rt.object_get(this, "__dgram_send_queue_size") {
            Value::Number(size) => size,
            _ => 0.0,
        };
        let queue_count = match rt.object_get(this, "__dgram_send_queue_count") {
            Value::Number(count) => count,
            _ => 0.0,
        };
        rt.object_set(
            this,
            "__dgram_send_queue_size".into(),
            Value::Number(queue_size + byte_count as f64),
        );
        rt.object_set(
            this,
            "__dgram_send_queue_count".into(),
            Value::Number(queue_count + 1.0),
        );
        let mut roots = vec![this];
        if let Some(Value::Object(callback)) = cb.as_ref() {
            roots.push(*callback);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "dgram send completion",
            roots,
            move |rt| {
                let queued_size = match rt.object_get(this, "__dgram_send_queue_size") {
                    Value::Number(size) => size,
                    _ => 0.0,
                };
                let queued_count = match rt.object_get(this, "__dgram_send_queue_count") {
                    Value::Number(count) => count,
                    _ => 0.0,
                };
                rt.object_set(
                    this,
                    "__dgram_send_queue_size".into(),
                    Value::Number((queued_size - byte_count as f64).max(0.0)),
                );
                rt.object_set(
                    this,
                    "__dgram_send_queue_count".into(),
                    Value::Number((queued_count - 1.0).max(0.0)),
                );
                if let Some(callback) = cb {
                    let error = if send_succeeded {
                        Value::Null
                    } else if blocked {
                        dgram_ip_blocked_error(rt)
                    } else {
                        rusty_js_runtime::intrinsics::make_error_instance(
                            rt,
                            "Error",
                            &format!("send EMSGSIZE {address}:{port}"),
                        )
                        .map(|id| {
                            rt.object_set(id, "code".into(), sval("EMSGSIZE"));
                            rt.object_set(id, "address".into(), sval(&address));
                            rt.object_set(id, "port".into(), Value::Number(port as f64));
                            Value::Object(id)
                        })
                        .unwrap_or_else(|| sval("EMSGSIZE"))
                    };
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Undefined,
                        vec![error, Value::Number(byte_count as f64)],
                        None,
                    )?;
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });

    register_method(rt, obj, "address", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };

        let Some(h) = handle_of(rt, this) else {
            if matches!(rt.object_get(this, "__dgram_closed"), Value::Boolean(true)) {
                let err =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "Not running")
                        .map(|id| {
                            rt.object_set(id, "code".into(), sval("ERR_SOCKET_DGRAM_NOT_RUNNING"));
                            Value::Object(id)
                        })
                        .unwrap_or_else(|| sval("ERR_SOCKET_DGRAM_NOT_RUNNING"));
                return Err(RuntimeError::Thrown(err));
            }
            let err =
                rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "getsockname EBADF")
                    .map(Value::Object)
                    .unwrap_or_else(|| sval("getsockname EBADF"));
            return Err(RuntimeError::Thrown(err));
        };
        let out = new_object(rt);
        if let Ok(local) = rusty_sockets::udp_local_addr(h) {
            let (addr, port) = match local.rsplit_once(':') {
                Some((a, p)) => (
                    a.trim_matches(['[', ']']).to_string(),
                    p.parse::<f64>().unwrap_or(0.0),
                ),
                None => (local, 0.0),
            };
            let family = if addr.contains(':') { "IPv6" } else { "IPv4" };
            rt.object_set(out, "address".into(), sval(&addr));
            rt.object_set(out, "family".into(), sval(family));
            rt.object_set(out, "port".into(), Value::Number(port));
        }
        Ok(Value::Object(out))
    });

    register_method(rt, obj, "close", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        if let Some(h) = handle_of(rt, this) {
            let agent_id = rt.agent_id();
            DGRAM_SOCKETS.with(|v| {
                for s in v.borrow_mut().iter_mut() {
                    if s.as_ref()
                        .is_some_and(|x| x.agent_id == agent_id && x.handle == h)
                    {
                        *s = None;
                    }
                }
            });
            rt.release_host_roots(&dgram_root_key(h));
            let _ = rusty_sockets::handle_close(h);
        }
        rt.object_set(this, "__dgram_handle".into(), Value::Undefined);
        rt.object_set(this, "__dgram_closed".into(), Value::Boolean(true));
        let callback = args.iter().find(|v| rt.is_callable(v)).cloned();
        let mut roots = vec![this];
        if let Some(Value::Object(callback)) = callback.as_ref() {
            roots.push(*callback);
        }

        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "dgram close completion",
            roots,
            move |rt| {
                net_emit(rt, this, "close", Vec::new());
                if let Some(callback) = callback {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });

    let async_dispose = make_callable(rt, "[Symbol.asyncDispose]", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let close = rt.object_get(this, "close");
        if rt.is_callable(&close) {
            let _ = rt.call_function(close, Value::Object(this), Vec::new());
        }
        let promise = new_promise(rt);
        resolve_promise(rt, promise, Value::Undefined);
        Ok(Value::Object(promise))
    });
    rt.object_set(obj, "@@asyncDispose".into(), Value::Object(async_dispose));
    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
            rt.obj_mut(obj).dict_mut().insert(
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

    register_method(rt, obj, "bindSync", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if handle_of(rt, this).is_some() {
            return Err(dgram_error(
                rt,
                "Error",
                "ERR_SOCKET_ALREADY_BOUND",
                "Socket is already bound",
            ));
        }
        let (port, address) = match args.first() {
            Some(Value::Object(options)) => {
                let port = match rt.object_get(*options, "port") {
                    Value::Number(port)
                        if port.is_finite()
                            && port.fract() == 0.0
                            && (0.0..65536.0).contains(&port) =>
                    {
                        port as u16
                    }
                    Value::Undefined => 0,
                    _ => {
                        return Err(dgram_error(
                            rt,
                            "RangeError",
                            "ERR_SOCKET_BAD_PORT",
                            "Port should be >= 0 and < 65536",
                        ));
                    }
                };
                let address = match rt.object_get(*options, "address") {
                    Value::String(address) => address.as_str().to_string(),
                    Value::Undefined if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6") => {
                        "::".to_string()
                    }
                    Value::Undefined => "0.0.0.0".to_string(),
                    value => {
                        return Err(dgram_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!(
                                "The \"address\" argument must be of type string. Received {}",
                                dgram_value_description(&value)
                            ),
                        ));
                    }
                };
                (port, address)
            }
            None => (
                0,
                if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6")
                {
                    "::".to_string()
                } else {
                    "0.0.0.0".to_string()
                },
            ),
            _ => {
                return Err(dgram_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object",
                ));
            }
        };
        if !dgram_is_ip_literal(&address) {
            return Err(dgram_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "The \"address\" argument must be a valid IP address",
            ));
        }
        let (handle, _) = rusty_sockets::udp_bind(&dgram_endpoint(&address, port))
            .map_err(|error| dgram_bind_error(rt, error, &address, port as u16))?;
        rt.object_set(this, "__dgram_handle".into(), Value::Number(handle as f64));
        rt.object_set(this, "_bindState".into(), Value::Number(2.0));
        rt.object_set(
            this,
            "__dgram_connect_sync_ready".into(),
            Value::Boolean(true),
        );
        apply_dgram_buffer_options(rt, this, handle);
        publish_internal_state(rt, this, Some(handle));
        register_socket(rt, this, handle, rt.current_realm);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "dgram bindSync listening",
            vec![this],
            move |rt| {

                if !matches!(rt.object_get(this, "__dgram_closed"), Value::Boolean(true)) {
                    net_emit(rt, this, "listening", Vec::new());
                }
                Ok(())
            },
        );

        let address_method = rt.object_get(this, "address");
        rt.call_function(address_method, Value::Object(this), Vec::new())
    });

    register_method(rt, obj, "connectSync", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if matches!(
            rt.object_get(this, "__dgram_connected"),
            Value::Boolean(true)
        ) {
            return Err(dgram_connected_error(rt));
        }

        if handle_of(rt, this).is_some()
            && !matches!(
                rt.object_get(this, "__dgram_connect_sync_ready"),
                Value::Boolean(true)
            )
        {
            return Err(dgram_error(
                rt,
                "Error",
                "ERR_SOCKET_ALREADY_BOUND",
                "Socket is already bound",
            ));
        }
        let Some(port) = dgram_valid_port(args.first()) else {
            return Err(dgram_error(
                rt,
                "RangeError",
                "ERR_SOCKET_BAD_PORT",
                "Port should be > 0 and < 65536",
            ));
        };
        let ipv6 = matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6");
        let address = match args.get(1) {
            None | Some(Value::Undefined) => {
                if ipv6 {
                    "::1".to_string()
                } else {
                    "127.0.0.1".to_string()
                }
            }
            Some(Value::String(address)) => address.as_str().to_string(),
            Some(value) => {
                return Err(dgram_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"address\" argument must be of type string. Received {}",
                        dgram_value_description(value)
                    ),
                ))
            }
        };
        if !dgram_is_ip_literal(&address) {
            return Err(dgram_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "The \"address\" argument must be a valid IP address",
            ));
        }
        if dgram_blocked(rt, this, "__dgram_send_block_list", &address)? {
            return Err(RuntimeError::Thrown(dgram_ip_blocked_error(rt)));
        }
        if handle_of(rt, this).is_none() {
            let bind_address = if ipv6 { "[::]:0" } else { "0.0.0.0:0" };
            let (handle, _) = rusty_sockets::udp_bind(bind_address).map_err(|error| {
                dgram_error(rt, "Error", "EINVAL", &format!("bind EINVAL: {error}"))
            })?;
            rt.object_set(this, "__dgram_handle".into(), Value::Number(handle as f64));
            rt.object_set(this, "_bindState".into(), Value::Number(2.0));
            rt.object_set(
                this,
                "__dgram_connect_sync_ready".into(),
                Value::Boolean(true),
            );
            apply_dgram_buffer_options(rt, this, handle);
            publish_internal_state(rt, this, Some(handle));
            register_socket(rt, this, handle, rt.current_realm);
        }
        rt.object_set(this, "__dgram_connected".into(), Value::Boolean(true));
        rt.object_set(this, "__dgram_remote_address".into(), sval(&address));
        rt.object_set(
            this,
            "__dgram_remote_port".into(),
            Value::Number(port as f64),
        );
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "dgram connectSync completion",
            vec![this],
            move |rt| {
                if !matches!(rt.object_get(this, "__dgram_closed"), Value::Boolean(true)) {
                    net_emit(rt, this, "connect", Vec::new());
                }
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });

    register_method(rt, obj, "connect", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if matches!(
            rt.object_get(this, "__dgram_connected"),
            Value::Boolean(true)
        ) || matches!(
            rt.object_get(this, "__dgram_connecting"),
            Value::Boolean(true)
        ) {
            return Err(dgram_connected_error(rt));
        }
        let Some(port) = dgram_valid_port(args.first()) else {
            return Err(dgram_error(
                rt,
                "RangeError",
                "ERR_SOCKET_BAD_PORT",
                "Port should be > 0 and < 65536",
            ));
        };
        let address = args
            .get(1)
            .and_then(|value| match value {
                Value::String(value) => Some(value.as_str().to_string()),
                _ => None,
            })
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let callback = args.iter().find(|value| rt.is_callable(value)).cloned();
        if dgram_blocked(rt, this, "__dgram_send_block_list", &address)? {
            let mut roots = vec![this];
            if let Some(Value::Object(callback)) = callback.as_ref() {
                roots.push(*callback);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "dgram blocked connect completion",
                roots,
                move |rt| {
                    if let Some(callback) = callback {
                        let error = dgram_ip_blocked_error(rt);
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Object(this),
                            vec![error],
                            None,
                        )?;
                    }
                    Ok(())
                },
            );
            return Ok(Value::Object(this));
        }
        if handle_of(rt, this).is_none() {
            let bind_addr = if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6")
            {
                "[::]:0"
            } else {
                "0.0.0.0:0"
            };
            if let Ok((handle, _)) = rusty_sockets::udp_bind(bind_addr) {
                rt.object_set(this, "__dgram_handle".into(), Value::Number(handle as f64));
                publish_internal_state(rt, this, Some(handle));
                let realm = rt.current_realm;
                register_socket(rt, this, handle, realm);
            }
        }
        rt.object_set(this, "__dgram_connecting".into(), Value::Boolean(true));
        rt.object_set(this, "__dgram_remote_address".into(), sval(&address));
        rt.object_set(
            this,
            "__dgram_remote_port".into(),
            Value::Number(port as f64),
        );
        let mut roots = vec![this];
        if let Some(Value::Object(callback)) = callback.as_ref() {
            roots.push(*callback);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "dgram connect completion",
            roots,
            move |rt| {
                rt.object_set(this, "__dgram_connected".into(), Value::Boolean(true));
                rt.object_set(this, "__dgram_connecting".into(), Value::Boolean(false));
                net_emit(rt, this, "connect", Vec::new());
                if let Some(callback) = callback {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });

    register_method(rt, obj, "disconnect", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if !matches!(
            rt.object_get(this, "__dgram_connected"),
            Value::Boolean(true)
        ) {
            return Err(dgram_not_connected_error(rt));
        }
        rt.object_set(this, "__dgram_connected".into(), Value::Boolean(false));
        rt.object_set(this, "__dgram_remote_address".into(), Value::Undefined);
        rt.object_set(this, "__dgram_remote_port".into(), Value::Undefined);
        Ok(Value::Object(this))
    });

    register_method(rt, obj, "remoteAddress", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if !matches!(
            rt.object_get(this, "__dgram_connected"),
            Value::Boolean(true)
        ) {
            return Err(dgram_not_connected_error(rt));
        }
        let out = new_object(rt);
        let address = rt.object_get(this, "__dgram_remote_address");
        rt.object_set(out, "address".into(), address.clone());
        rt.object_set(
            out,
            "port".into(),
            rt.object_get(this, "__dgram_remote_port"),
        );
        rt.object_set(out, "family".into(), sval(if matches!(rt.object_get(this, "__dgram_type"), Value::String(ref kind) if kind.as_str() == "udp6") { "IPv6" } else { "IPv4" }));
        Ok(Value::Object(out))
    });

    for membership in ["addMembership", "dropMembership"] {
        let operation = membership.to_string();
        register_method(rt, obj, membership, move |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            if matches!(rt.object_get(this, "__dgram_closed"), Value::Boolean(true)) {
                return Err(dgram_not_running(rt));
            }
            let Some(Value::String(address)) = args.first() else {
                return Err(dgram_error(
                    rt,
                    "TypeError",
                    "ERR_MISSING_ARGS",
                    "The \"multicastAddress\" argument must be specified",
                ));
            };
            if address.as_str().parse::<std::net::IpAddr>().is_err() {
                return Err(dgram_error(
                    rt,
                    "Error",
                    "EINVAL",
                    &format!("{operation} EINVAL"),
                ));
            }
            Ok(Value::Object(this))
        });
    }

    for source_membership in [
        "addSourceSpecificMembership",
        "dropSourceSpecificMembership",
    ] {
        let operation = source_membership.to_string();
        register_method(rt, obj, source_membership, move |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let source = args.first().cloned().unwrap_or(Value::Undefined);
            let group = args.get(1).cloned().unwrap_or(Value::Undefined);
            let Value::String(source) = source else {
                return Err(dgram_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"sourceAddress\" argument must be of type string. Received {}",
                        dgram_value_description(&source)
                    ),
                ));
            };
            let Value::String(group) = group else {
                return Err(dgram_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"groupAddress\" argument must be of type string. Received {}",
                        dgram_value_description(&group)
                    ),
                ));
            };
            if source.as_str().parse::<std::net::IpAddr>().is_err()
                || group.as_str().parse::<std::net::IpAddr>().is_err()
            {
                return Err(dgram_error(
                    rt,
                    "Error",
                    "EINVAL",
                    &format!("{operation} EINVAL"),
                ));
            }
            Ok(Value::Object(this))
        });
    }

    register_method(rt, obj, "unref", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.object_set(this, "__dgram_unref".into(), Value::Boolean(true));
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "ref", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.object_set(this, "__dgram_unref".into(), Value::Boolean(false));
        Ok(Value::Object(this))
    });

    register_method(rt, obj, "setBroadcast", |rt, args| {
        let Value::Object(socket) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Some(handle) = handle_of(rt, socket) else {
            return Err(dgram_error(rt, "Error", "EBADF", "setBroadcast EBADF"));
        };
        let enabled = matches!(args.first(), Some(Value::Boolean(true)));
        rusty_sockets::udp_set_broadcast(handle, enabled)
            .map_err(|_| dgram_error(rt, "Error", "EINVAL", "setBroadcast EINVAL"))?;
        Ok(Value::Undefined)
    });
    register_method(rt, obj, "setMulticastLoopback", |rt, args| {
        let Value::Object(socket) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Some(handle) = handle_of(rt, socket) else {
            return Err(dgram_error(
                rt,
                "Error",
                "EBADF",
                "setMulticastLoopback EBADF",
            ));
        };
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let Value::Number(value) = value else {
            return Err(dgram_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"flag\" argument must be of type number. Received {}",
                    dgram_value_description(&value)
                ),
            ));
        };

        rusty_sockets::udp_set_multicast_loopback(handle, value != 0.0)
            .map_err(|_| dgram_error(rt, "Error", "EINVAL", "setMulticastLoopback EINVAL"))?;
        Ok(Value::Number(value))
    });
    register_method(rt, obj, "setMulticastInterface", |rt, args| {
        let Value::Object(socket) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Some(handle) = handle_of(rt, socket) else {
            return Err(dgram_not_running(rt));
        };
        let interface = args.first().cloned().unwrap_or(Value::Undefined);
        let Value::String(interface) = interface else {
            return Err(dgram_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"multicastInterface\" argument must be of type string. Received {}",
                    dgram_value_description(&interface)
                ),
            ));
        };
        rusty_sockets::udp_set_multicast_interface(handle, interface.as_str())
            .map_err(|_| dgram_error(rt, "Error", "EINVAL", "setMulticastInterface EINVAL"))?;
        Ok(Value::Undefined)
    });
    for (method, apply) in [
        (
            "setTTL",
            rusty_sockets::udp_set_ttl as fn(u64, u32) -> Result<(), rusty_sockets::SocketError>,
        ),
        (
            "setMulticastTTL",
            rusty_sockets::udp_set_multicast_ttl
                as fn(u64, u32) -> Result<(), rusty_sockets::SocketError>,
        ),
    ] {
        let method = method.to_string();
        let registration_name = method.clone();
        register_method(rt, obj, &registration_name, move |rt, args| {
            let Value::Object(socket) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            let Some(handle) = handle_of(rt, socket) else {
                return Err(dgram_error(
                    rt,
                    "Error",
                    "EBADF",
                    &format!("{method} EBADF"),
                ));
            };
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let Value::Number(ttl) = value else {
                return Err(dgram_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"ttl\" argument must be of type number. Received {}",
                        dgram_value_description(&value)
                    ),
                ));
            };
            if !ttl.is_finite() || ttl.fract() != 0.0 || !(1.0..256.0).contains(&ttl) {
                return Err(dgram_error(
                    rt,
                    "Error",
                    "EINVAL",
                    &format!("{method} EINVAL"),
                ));
            }
            apply(handle, ttl as u32)
                .map_err(|_| dgram_error(rt, "Error", "EINVAL", &format!("{method} EINVAL")))?;
            Ok(Value::Number(ttl))
        });
    }
    for (setter, getter, field, option) in [
        (
            "setRecvBufferSize",
            "getRecvBufferSize",
            "__dgram_recv_buffer_size",
            DGRAM_SO_RCVBUF,
        ),
        (
            "setSendBufferSize",
            "getSendBufferSize",
            "__dgram_send_buffer_size",
            DGRAM_SO_SNDBUF,
        ),
    ] {
        let field = field.to_string();
        let setter_field = field.clone();
        register_method(rt, obj, setter, move |rt, args| {
            let Value::Number(value) = args.first().cloned().unwrap_or(Value::Undefined) else {
                return Err(dgram_bad_buffer_size(rt));
            };
            if !value.is_finite() || value.fract() != 0.0 || value <= 0.0 {
                return Err(dgram_bad_buffer_size(rt));
            }
            let Value::Object(socket) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            let operation = if option == DGRAM_SO_RCVBUF {
                "recv"
            } else {
                "send"
            };
            let Some(handle) = handle_of(rt, socket) else {
                return Err(dgram_buffer_size_system_error(rt, operation, libc::EBADF));
            };
            if value > i32::MAX as f64 {
                return Err(dgram_buffer_size_system_error(rt, operation, libc::EINVAL));
            }
            rt.object_set(socket, setter_field.clone().into(), Value::Number(value));
            let _ = dgram_socket_buffer_size(handle, option, Some(value as i32));
            Ok(Value::Object(socket))
        });
        register_method(rt, obj, getter, move |rt, _args| {
            let Value::Object(socket) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            let operation = if option == DGRAM_SO_RCVBUF {
                "recv"
            } else {
                "send"
            };
            let Some(handle) = handle_of(rt, socket) else {
                return Err(dgram_buffer_size_system_error(rt, operation, libc::EBADF));
            };
            Ok(dgram_socket_buffer_size(handle, option, None)
                .map(|value| Value::Number(value as f64))
                .unwrap_or_else(|| rt.object_get(socket, field.as_str())))
        });
    }
    obj
}

pub fn install(rt: &mut Runtime) {
    let ns = new_object(rt);
    register_method(rt, ns, "createSocket", |rt, args| {
        if let Some(Value::Object(options)) = args.first() {
            match rt.object_get(*options, "lookup") {
                Value::Undefined => {}
                lookup if rt.is_callable(&lookup) => {}
                value => {
                    let received = rusty_js_runtime::node_received::received_suffix(
                        rt,
                        Some(&(value).clone()),
                    )
                    .trim_start()
                    .to_string();
                    let message =
                        format!("The \"lookup\" argument must be of type function. {received}");
                    let error = rusty_js_runtime::intrinsics::make_error_instance(
                        rt,
                        "TypeError",
                        &message,
                    )
                    .map(|id| {
                        rt.object_set(id, "code".into(), sval("ERR_INVALID_ARG_TYPE"));
                        Value::Object(id)
                    })
                    .unwrap_or_else(|| sval(&message));
                    return Err(RuntimeError::Thrown(error));
                }
            }
        }
        let bad_socket_type = |rt: &mut Runtime| {
            dgram_error(
                rt,
                "TypeError",
                "ERR_SOCKET_BAD_TYPE",
                "Bad socket type specified. Valid types are: udp4, udp6",
            )
        };
        let sock_type = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Object(o)) => match rt.object_get(*o, "type") {
                Value::String(s) => s.as_str().to_string(),
                _ => return Err(bad_socket_type(rt)),
            },
            _ => return Err(bad_socket_type(rt)),
        };

        if sock_type != "udp4" && sock_type != "udp6" {
            return Err(bad_socket_type(rt));
        }
        let sock = make_socket(rt, &sock_type);
        if let Some(Value::Object(options)) = args.first() {
            if let Some(value) = dgram_buffer_size_option(rt, *options, "recvBufferSize")? {
                rt.object_set(
                    sock,
                    "__dgram_recv_buffer_size".into(),
                    Value::Number(value as f64),
                );
            }
            if let Some(value) = dgram_buffer_size_option(rt, *options, "sendBufferSize")? {
                rt.object_set(
                    sock,
                    "__dgram_send_buffer_size".into(),
                    Value::Number(value as f64),
                );
            }
            let lookup = rt.object_get(*options, "lookup");
            if rt.is_callable(&lookup) {
                rt.object_set(sock, "__dgram_lookup".into(), lookup);
            }
            let signal = rt.object_get(*options, "signal");
            if !matches!(signal, Value::Undefined) {
                let Value::Object(signal) = signal else {
                    return Err(dgram_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.signal\" property must be an instance of AbortSignal.",
                    ));
                };
                let add_listener = rt.object_get(signal, "addEventListener");
                if !rt.is_callable(&add_listener) {
                    return Err(dgram_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.signal\" property must be an instance of AbortSignal.",
                    ));
                }
                let close_socket = sock;
                let abort = crate::register::make_callable_rooted(
                    rt,
                    "dgram.abort",
                    vec![close_socket],
                    move |rt, _args| {
                        let close = rt.object_get(close_socket, "close");
                        if rt.is_callable(&close) {
                            let _ =
                                rt.call_function(close, Value::Object(close_socket), Vec::new());
                        }
                        Ok(Value::Undefined)
                    },
                );
                let _ = rt.call_function(
                    add_listener,
                    Value::Object(signal),
                    vec![sval("abort"), Value::Object(abort)],
                );
                if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                    let close = rt.object_get(sock, "close");
                    if rt.is_callable(&close) {
                        let _ = rt.call_function(close, Value::Object(sock), Vec::new());
                    }
                }
            }
            if matches!(rt.object_get(*options, "reusePort"), Value::Boolean(true))
                || matches!(rt.object_get(*options, "reuseAddr"), Value::Boolean(true))
            {
                rt.set_engine_sentinel(sock, "__dgram_reuse_port", Value::Boolean(true));
            }
            if matches!(rt.object_get(*options, "ipv6Only"), Value::Boolean(true)) {
                rt.set_engine_sentinel(sock, "__dgram_ipv6_only", Value::Boolean(true));
            }
            for (option, field) in [
                ("sendBlockList", "__dgram_send_block_list"),
                ("receiveBlockList", "__dgram_receive_block_list"),
            ] {
                if let Value::Object(block_list) = rt.object_get(*options, option) {
                    rt.object_set(sock, field.into(), Value::Object(block_list));
                }
            }
        }

        if let Some(cb) = args.get(1) {
            if rt.is_callable(cb) {
                let on = rt.object_get(sock, "on");
                if rt.is_callable(&on) {
                    let _ = rt.call_function(
                        on,
                        Value::Object(sock),
                        vec![sval("message"), cb.clone()],
                    );
                }
            }
        }
        Ok(Value::Object(sock))
    });

    let socket_proto = new_object(rt);
    let socket_ctor = make_callable_rooted(rt, "Socket", vec![socket_proto], move |rt, args| {
        let socket_type = match args.first() {
            Some(Value::String(kind)) if kind.as_str() == "udp6" => "udp6",
            _ => "udp4",
        };
        let socket = make_socket(rt, socket_type);
        rt.ordinary_set_prototype_of(socket, Some(socket_proto));
        Ok(Value::Object(socket))
    });
    rt.object_set(
        socket_proto,
        "constructor".into(),
        Value::Object(socket_ctor),
    );
    rt.object_set(socket_ctor, "prototype".into(), Value::Object(socket_proto));
    rt.object_set(ns, "Socket".into(), Value::Object(socket_ctor));
    rt.define_global_property("dgram", Value::Object(ns));
}

#[cfg(test)]
mod tests {
    use super::{DgramSock, DGRAM_SOCKETS};
    use rusty_js_runtime::{AgentId, Object, Runtime};

    #[test]
    fn dgram_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(901));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(902));
        let sock_b = rt_b.alloc_object(Object::new_ordinary());

        DGRAM_SOCKETS.with(|sockets| {
            sockets.borrow_mut().clear();
            sockets.borrow_mut().push(Some(DgramSock {
                agent_id: rt_b.agent_id(),
                handle: 0,
                socket_object: sock_b,
                realm: rt_b.current_realm,
            }));
        });

        assert!(
            !super::poll_io(&mut rt_a).expect("poll agent A"),
            "agent A must not observe or keep alive agent B's UDP socket"
        );
        assert!(
            !super::has_refed_handles(&rt_a),
            "agent A does not own UDP socket liveness"
        );
        assert!(
            super::has_refed_handles(&rt_b),
            "agent B owns UDP socket liveness"
        );
        assert!(
            !super::poll_io(&mut rt_b).expect("poll idle agent B"),
            "an idle live UDP handle must not claim I/O progress"
        );

        DGRAM_SOCKETS.with(|sockets| sockets.borrow_mut().clear());
    }
}
