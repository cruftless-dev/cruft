
use crate::register::{
    make_callable, make_callable_rooted, new_object, register_method, register_method_internal,
};
use rusty_js_runtime::caps::{self, ModuleId, ModuleProvenance};
use rusty_js_runtime::promise::{new_promise, resolve_promise};
use rusty_js_runtime::value::{InternalKind, JsString, ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Object, Runtime, RuntimeError, Value};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, Ipv6Addr};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

static NEXT_CLUSTER_TCP_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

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

pub(crate) fn require_node_net_permission(rt: &mut Runtime) -> Result<(), RuntimeError> {
    if crate::permission::enabled() && !crate::permission::has("net", None) {
        let error = crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_ACCESS_DENIED",
            "Access to this API has been restricted. Use --allow-net to manage permissions.",
        );
        if let RuntimeError::Thrown(Value::Object(error_object)) = &error {
            rt.object_set(
                *error_object,
                "permission".into(),
                Value::String(Rc::new(JsString::from("Net"))),
            );
        }
        return Err(error);
    }
    Ok(())
}

fn listener_wake(rt: &Runtime) -> rusty_sockets::AsyncListenerWake {
    let wake = rt.agent_wake_handle();
    std::sync::Arc::new(move || {
        let (lock, cv) = &*wake;
        if let Ok(mut generation) = lock.lock() {
            *generation = generation.wrapping_add(1);
            cv.notify_all();
        }
    })
}

const NET_LISTENERS_SLOT: &str = "__listeners";
const BLOCKLIST_RULES_SLOT: &str = "__blocklist_rules";

#[cfg(unix)]
fn fd_is_listening_socket(fd: i32) -> bool {
    let mut accepting: libc::c_int = 0;
    let mut length = std::mem::size_of_val(&accepting) as libc::socklen_t;
    unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_ACCEPTCONN,
            (&mut accepting as *mut libc::c_int).cast(),
            &mut length,
        ) == 0
            && accepting != 0
    }
}

#[derive(Default)]
struct NetPerfStats {
    poll_calls: u64,
    harvest_calls: u64,
    active_socket_polls: u64,
    reads: u64,
    read_bytes: u64,
    writes: u64,
    write_bytes: u64,
    read_ns: u64,
    materialize_ns: u64,
    readable_emit_ns: u64,
    data_emit_ns: u64,
    emit_registry_ns: u64,
    emit_collect_ns: u64,
    emit_arg_clone_ns: u64,
    emit_call_ns: u64,
    emit_once_cleanup_ns: u64,
    write_ns: u64,
    would_block: u64,
}

thread_local! {
    static NET_PERF: RefCell<NetPerfStats> = RefCell::new(NetPerfStats::default());
}

static NET_PERF_ENABLED: OnceLock<bool> = OnceLock::new();
static NET_PERF_EVERY: OnceLock<u64> = OnceLock::new();
static NET_EMIT_CALLBACK_TRACE_COUNT: AtomicU64 = AtomicU64::new(0);
static NET_READ_DISPATCH_TRACE_COUNT: AtomicU64 = AtomicU64::new(0);

fn net_read_dispatch_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_NET_READ_DISPATCH_TRACE").is_some())
}

fn net_perf_enabled() -> bool {
    *NET_PERF_ENABLED.get_or_init(|| std::env::var_os("CRUFT_NET_PERF_TRACE").is_some())
}

fn net_perf_every() -> u64 {
    *NET_PERF_EVERY.get_or_init(|| {
        std::env::var("CRUFT_NET_PERF_TRACE_EVERY")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v| *v > 0)
            .unwrap_or(100)
    })
}

fn elapsed_ns(start: Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn net_perf_add(update: impl FnOnce(&mut NetPerfStats)) {
    if !net_perf_enabled() {
        return;
    }
    NET_PERF.with(|stats| update(&mut stats.borrow_mut()));
}

fn net_perf_note_read() {
    if !net_perf_enabled() {
        return;
    }
    let every = net_perf_every();
    NET_PERF.with(|stats| {
        let stats = stats.borrow();
        if stats.reads > 0 && stats.reads % every == 0 {
            eprintln!(
                "CRUFT_NET_PERF poll_calls={} harvest_calls={} active_socket_polls={} reads={} read_bytes={} writes={} write_bytes={} read_ns={} materialize_ns={} readable_emit_ns={} data_emit_ns={} emit_registry_ns={} emit_collect_ns={} emit_arg_clone_ns={} emit_call_ns={} emit_once_cleanup_ns={} write_ns={} would_block={}",
                stats.poll_calls,
                stats.harvest_calls,
                stats.active_socket_polls,
                stats.reads,
                stats.read_bytes,
                stats.writes,
                stats.write_bytes,
                stats.read_ns,
                stats.materialize_ns,
                stats.readable_emit_ns,
                stats.data_emit_ns,
                stats.emit_registry_ns,
                stats.emit_collect_ns,
                stats.emit_arg_clone_ns,
                stats.emit_call_ns,
                stats.emit_once_cleanup_ns,
                stats.write_ns,
                stats.would_block
            );
        }
    });
}

fn net_emit_callback_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_NET_EMIT_CALLBACK_TRACE").is_some())
}

fn net_callback_name(rt: &Runtime, cb: &Value) -> String {
    match cb {
        Value::Object(id) => match &rt.obj(*id).internal_kind {
            rusty_js_runtime::value::InternalKind::Closure(c)
                if !c.proto.display_name.is_empty() =>
            {
                c.proto.display_name.clone()
            }
            rusty_js_runtime::value::InternalKind::Function(f) if !f.name.is_empty() => {
                f.name.clone()
            }
            other => other.kind_name().to_string(),
        },
        other => format!("{other:?}"),
    }
}

fn trace_net_emit_callback(rt: &Runtime, event: &str, cb: &Value, elapsed_ns: u64) {
    if !net_emit_callback_trace_enabled() {
        return;
    }
    let n = NET_EMIT_CALLBACK_TRACE_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 32 || n.is_power_of_two() {
        let name = net_callback_name(rt, cb);
        eprintln!(
            "[net-emit-callback] calls={n} event={event} name={name} elapsed_ns={elapsed_ns}"
        );
    }
}

fn js_string(s: &str) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)))
}

fn publish_socket_diagnostic(rt: &mut Runtime, channel_name: &str, socket: ObjectRef) {
    rt.materialize_lazy_host_module("diagnostics_channel");
    let Some(module) = crate::root_builtin_module(rt, "diagnostics_channel") else {
        return;
    };
    let channel = rt.object_get(module, "channel");
    if !rt.is_callable(&channel) {
        return;
    }
    let Ok(Value::Object(channel)) = rt.call_function(
        channel,
        Value::Object(module),
        vec![js_string(channel_name)],
    ) else {
        return;
    };
    let publish = rt.object_get(channel, "publish");
    if !rt.is_callable(&publish) {
        return;
    }
    let message = new_object(rt);
    rt.object_set(message, "socket".into(), Value::Object(socket));
    let _ = rt.call_function(
        publish,
        Value::Object(channel),
        vec![Value::Object(message)],
    );
}

fn enqueue_server_socket_diagnostic(rt: &mut Runtime, socket: ObjectRef) {
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "net.server.socket diagnostics",
        vec![socket],
        move |rt| {
            publish_socket_diagnostic(rt, "net.server.socket", socket);
            Ok(())
        },
    );
}

fn set_timeout_handle_projection(rt: &mut Runtime, socket: ObjectRef, timeout: Option<u64>) {
    let value = match timeout {
        Some(timeout) => {
            let handle = new_object(rt);
            rt.object_set(handle, "_idleTimeout".into(), Value::Number(timeout as f64));
            Value::Object(handle)
        }
        None => Value::Null,
    };
    let timeout_symbol = crate::timer::internal_timeout_symbol(rt);
    let projected = value.clone();
    rt.obj_mut(socket).properties.insert(
        PropertyKey::Symbol(timeout_symbol.clone()),
        PropertyDescriptor {
            value,
            writable: true,
            enumerable: false,
            configurable: true,
            getter: None,
            setter: None,
        },
    );

    if let Value::Object(session) = rt.object_get(socket, "__h2_session") {
        rt.obj_mut(session).properties.insert(
            PropertyKey::Symbol(timeout_symbol),
            PropertyDescriptor {
                value: projected,
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
    }
}

fn normalized_args_symbol(rt: &mut Runtime) -> Rc<String> {
    match rt.global_get("__cruft_net_normalized_args_symbol") {
        Value::Symbol(symbol) => symbol,
        _ => {
            let symbol = Rc::new("@@sym:1:nodejs.internal.net.normalizedArgs".to_string());
            rt.define_global_property(
                "__cruft_net_normalized_args_symbol",
                Value::Symbol(symbol.clone()),
            );
            symbol
        }
    }
}

pub(crate) fn internal_option_symbol(rt: &mut Runtime, name: &str) -> Rc<String> {
    let global_key = format!("__cruft_net_{name}");
    match rt.global_get(&global_key) {
        Value::Symbol(symbol) => symbol,
        _ => {
            let symbol = Rc::new(format!("nodejs.internal.net.{name}"));
            rt.define_global_property(&global_key, Value::Symbol(symbol.clone()));
            symbol
        }
    }
}

fn blocklist_handle_symbol(rt: &mut Runtime) -> Rc<String> {
    match rt.global_get("__cruft_net_blocklist_handle_symbol") {
        Value::Symbol(symbol) => symbol,
        _ => {
            let symbol = Rc::new("nodejs.internal.blocklist.kHandle".to_string());
            rt.define_global_property(
                "__cruft_net_blocklist_handle_symbol",
                Value::Symbol(symbol.clone()),
            );
            symbol
        }
    }
}

fn socket_address_handle_symbol(rt: &mut Runtime) -> Rc<String> {
    match rt.global_get("__cruft_net_socket_address_handle_symbol") {
        Value::Symbol(symbol) => symbol,
        _ => {
            let symbol = Rc::new("nodejs.internal.socketaddress.kHandle".to_string());
            rt.define_global_property(
                "__cruft_net_socket_address_handle_symbol",
                Value::Symbol(symbol.clone()),
            );
            symbol
        }
    }
}

pub fn make_internal_net_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    let is_loopback = make_callable(rt, "isLoopback", |rt, args| {
        let text = net_address_text(rt, args.first())?;
        let candidate = text
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .unwrap_or(&text);
        let is_loopback = candidate.eq_ignore_ascii_case("localhost")
            || candidate
                .parse::<Ipv4Addr>()
                .is_ok_and(|address| address.is_loopback())
            || candidate
                .parse::<Ipv6Addr>()
                .is_ok_and(|address| address.is_loopback());
        Ok(Value::Boolean(is_loopback))
    });
    rt.object_set(module, "isLoopback".into(), Value::Object(is_loopback));
    let symbol = normalized_args_symbol(rt);
    rt.object_set(module, "normalizedArgsSymbol".into(), Value::Symbol(symbol));
    for name in ["kSetNoDelay", "kSetKeepAlive", "kSetKeepAliveInitialDelay"] {
        let symbol = internal_option_symbol(rt, name);
        rt.object_set(module, name.into(), Value::Symbol(symbol));
    }
    module
}

pub fn make_internal_socketaddress_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    let handle_symbol = socket_address_handle_symbol(rt);
    if let Value::Object(net) = rt.global_get("net") {
        rt.object_set(
            module,
            "SocketAddress".into(),
            rt.object_get(net, "SocketAddress"),
        );
    }
    rt.object_set(module, "kHandle".into(), Value::Symbol(handle_symbol));
    let internal = crate::register::make_callable(rt, "InternalSocketAddress", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => new_object(rt),
        };
        let Value::Object(handle) = args.first().cloned().unwrap_or(Value::Undefined) else {
            return Err(invalid_arg_type(
                rt,
                "handle must be a SocketAddress handle",
            ));
        };
        if !rt.obj(handle).has_own_str("__native_socket_address_handle") {
            return Err(invalid_arg_type(
                rt,
                "handle must be a SocketAddress handle",
            ));
        }
        let address = match rt.object_get(handle, "address") {
            Value::String(address) => address.as_str().to_string(),
            _ => return Err(invalid_arg_value(rt, "invalid SocketAddress handle")),
        };
        let family = match rt.object_get(handle, "family") {
            Value::String(family) if family.as_str().eq_ignore_ascii_case("ipv6") => {
                BlockFamily::V6
            }
            _ => BlockFamily::V4,
        };
        let Some((family, _, address)) = normalize_addr(&address, family) else {
            return Err(invalid_arg_value(rt, "invalid SocketAddress handle"));
        };
        let port = match rt.object_get(handle, "port") {
            Value::Number(port)
                if port.is_finite() && port.fract() == 0.0 && (0.0..=65535.0).contains(&port) =>
            {
                port
            }
            _ => return Err(invalid_arg_value(rt, "invalid SocketAddress handle")),
        };
        let flowlabel = match rt.object_get(handle, "flowlabel") {
            Value::Number(flowlabel)
                if flowlabel.is_finite() && flowlabel.fract() == 0.0 && flowlabel >= 0.0 =>
            {
                flowlabel
            }
            _ => return Err(invalid_arg_value(rt, "invalid SocketAddress handle")),
        };
        if let Value::Object(net) = rt.global_get("net") {
            if let Value::Object(socket_address) = rt.object_get(net, "SocketAddress") {
                if let Value::Object(proto) = rt.object_get(socket_address, "prototype") {
                    let _ = rt.ordinary_set_prototype_of(this, Some(proto));
                }
            }
        }
        rt.set_engine_sentinel(this, "__socket_address", Value::Boolean(true));
        rt.object_set(this, "address".into(), js_string(&address));
        rt.object_set(this, "port".into(), Value::Number(port));
        rt.object_set(this, "flowlabel".into(), Value::Number(flowlabel));
        rt.object_set(
            this,
            "family".into(),
            js_string(if family == BlockFamily::V6 {
                "ipv6"
            } else {
                "ipv4"
            }),
        );
        Ok(Value::Object(this))
    });
    rt.object_set(
        module,
        "InternalSocketAddress".into(),
        Value::Object(internal),
    );
    module
}

pub fn make_internal_blocklist_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    let handle_symbol = blocklist_handle_symbol(rt);
    rt.object_set(module, "kHandle".into(), Value::Symbol(handle_symbol));
    module
}

fn net_address_text(rt: &mut Runtime, value: Option<&Value>) -> Result<String, RuntimeError> {
    let value = value.cloned().unwrap_or(Value::Undefined);
    let primitive = rt.to_primitive(&value, "string")?;
    Ok(rusty_js_runtime::abstract_ops::to_string(&primitive)
        .as_str()
        .to_string())
}

fn is_node_ipv6(text: &str) -> bool {
    let (address, zone) = match text.split_once('%') {
        Some((address, zone)) => (address, Some(zone)),
        None => (text, None),
    };
    Ipv6Addr::from_str(address).is_ok()
        && zone.is_none_or(|zone| {
            !zone.is_empty()
                && zone
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        })
}

pub(crate) const NODE_DEFAULT_LISTEN_HOST: &str = "::";

pub(crate) fn listener_bind_tcp(
    host: &str,
    port: u16,
    ipv6_only: bool,
    reuse_port: bool,
) -> Result<(u64, String), rusty_sockets::SocketError> {
    let endpoint = socket_address(host, port);
    if ipv6_only && host.contains(':') {
        return rusty_sockets::listener_bind_async_v6only(&endpoint, true);
    }
    if reuse_port {
        return rusty_sockets::listener_bind_async_reuseport(&endpoint);
    }
    if host == "::" {
        return match rusty_sockets::listener_bind_async_v6only(&endpoint, false) {
            Err(rusty_sockets::SocketError::Bind(detail)) if ipv6_unavailable(&detail) => {
                rusty_sockets::listener_bind_async(&socket_address("0.0.0.0", port))
            }
            other => other,
        };
    }
    rusty_sockets::listener_bind_async(&endpoint)
}

fn ipv6_unavailable(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("address family not supported")
        || lower.contains("eafnosupport")
        || lower.contains("can't assign requested address")
        || lower.contains("cannot assign requested address")
        || lower.contains("eaddrnotavail")
}

fn socket_address(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn attempted_address(host: &str, port: u16) -> String {
    format!("{host}:{port}")
}

fn net_error(rt: &mut Runtime, name: &str, code: &str, msg: &str) -> RuntimeError {
    let message = format!("{code}: {msg}");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, name, &message) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string(code));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message),
    }
}

fn h2_proxy_socket_manipulation_error(rt: &mut Runtime) -> RuntimeError {
    const CODE: &str = "ERR_HTTP2_NO_SOCKET_MANIPULATION";
    const MESSAGE: &str =
        "HTTP/2 sockets should not be directly manipulated (e.g. read and written)";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", MESSAGE) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string(CODE));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(MESSAGE.into()),
    }
}

fn invalid_arg_type(rt: &mut Runtime, msg: &str) -> RuntimeError {
    net_error(rt, "TypeError", "ERR_INVALID_ARG_TYPE", msg)
}

fn invalid_arg_value(rt: &mut Runtime, msg: &str) -> RuntimeError {
    net_error(rt, "TypeError", "ERR_INVALID_ARG_VALUE", msg)
}

fn missing_connect_args(rt: &mut Runtime) -> RuntimeError {
    let message = "The \"options\" or \"port\" or \"path\" argument must be specified";
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string("ERR_MISSING_ARGS"));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message.into()),
    }
}

fn out_of_range(rt: &mut Runtime, msg: &str) -> RuntimeError {
    net_error(rt, "RangeError", "ERR_OUT_OF_RANGE", msg)
}

fn normalize_auto_select_family_attempt_timeout(
    rt: &mut Runtime,
    value: &Value,
    name: &str,
) -> Result<u64, RuntimeError> {
    let Value::Number(timeout) = value else {
        return Err(invalid_arg_type(
            rt,
            &format!("The \"{name}\" property must be of type number"),
        ));
    };
    if !timeout.is_finite() || *timeout <= 0.0 {
        return Err(out_of_range(
            rt,
            &format!("The value of \"{name}\" is out of range. It must be > 0. Received {timeout}"),
        ));
    }

    Ok((*timeout as u64).max(10))
}

fn make_string_array(rt: &mut Runtime, values: &[String]) -> ObjectRef {
    let mut arr = Object::new_array();
    for (idx, value) in values.iter().enumerate() {
        arr.set_own(idx.to_string(), js_string(value));
    }
    arr.set_own("length".into(), Value::Number(values.len() as f64));
    rt.alloc_object(arr)
}

fn blocklist_rules(rt: &Runtime, id: ObjectRef) -> Vec<String> {
    match rt.object_get(id, BLOCKLIST_RULES_SLOT) {
        Value::String(s) => s
            .as_str()
            .split('\n')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn set_blocklist_rules(rt: &mut Runtime, id: ObjectRef, rules: Vec<String>) {
    let joined = rules.join("\n");
    let arr = make_string_array(rt, &rules);
    rt.set_engine_sentinel(id, BLOCKLIST_RULES_SLOT, js_string(&joined));
    rt.object_set(id, "rules".into(), Value::Object(arr));
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BlockFamily {
    V4,
    V6,
}

fn family_from_arg(
    rt: &mut Runtime,
    v: Option<&Value>,
    default: BlockFamily,
) -> Result<BlockFamily, RuntimeError> {
    match v {
        None | Some(Value::Undefined) => Ok(default),
        Some(Value::String(s)) => match s.as_str().to_ascii_lowercase().as_str() {
            "ipv4" => Ok(BlockFamily::V4),
            "ipv6" => Ok(BlockFamily::V6),
            _ => Err(invalid_arg_value(rt, "invalid IP family")),
        },
        _ => Err(invalid_arg_type(rt, "family must be a string")),
    }
}

fn socket_address_parts(rt: &Runtime, id: ObjectRef) -> Option<(String, BlockFamily)> {
    if !rt.obj(id).has_own_str("__socket_address") {
        return None;
    }
    let address = match rt.object_get(id, "address") {
        Value::String(s) => s.as_str().to_string(),
        _ => return None,
    };
    let family = match rt.object_get(id, "family") {
        Value::String(s) if s.as_str().eq_ignore_ascii_case("ipv6") => BlockFamily::V6,
        _ => BlockFamily::V4,
    };
    Some((address, family))
}

fn address_arg(rt: &mut Runtime, v: Option<&Value>) -> Result<(String, BlockFamily), RuntimeError> {
    match v {
        Some(Value::String(s)) => {
            let raw = s.as_str().to_string();
            if Ipv4Addr::from_str(&raw).is_ok() {
                Ok((raw, BlockFamily::V4))
            } else if Ipv6Addr::from_str(&raw).is_ok() {
                Ok((raw, BlockFamily::V6))
            } else {
                Err(invalid_arg_value(rt, "invalid IP address"))
            }
        }
        Some(Value::Object(id)) => socket_address_parts(rt, *id)
            .ok_or_else(|| invalid_arg_type(rt, "address must be a string or SocketAddress")),
        _ => Err(invalid_arg_type(
            rt,
            "address must be a string or SocketAddress",
        )),
    }
}

fn normalize_addr(raw: &str, family: BlockFamily) -> Option<(BlockFamily, u128, String)> {
    match family {
        BlockFamily::V4 => Ipv4Addr::from_str(raw)
            .ok()
            .map(|ip| (BlockFamily::V4, u32::from(ip) as u128, ip.to_string())),
        BlockFamily::V6 => Ipv6Addr::from_str(raw)
            .ok()
            .map(|ip| (BlockFamily::V6, u128::from(ip), ip.to_string())),
    }
}

fn blocklist_mapped_v4(raw: &str, family: BlockFamily) -> Option<u128> {
    match family {
        BlockFamily::V4 => Ipv4Addr::from_str(raw).ok().map(|ip| u32::from(ip) as u128),
        BlockFamily::V6 => Ipv6Addr::from_str(raw)
            .ok()?
            .to_ipv4_mapped()
            .map(|ip| u32::from(ip) as u128),
    }
}

fn blocklist_cidr_rule(rt: &mut Runtime, value: Option<&Value>) -> Result<String, RuntimeError> {
    let raw = match value {
        Some(Value::String(value)) => value.as_str(),
        _ => return Err(invalid_arg_type(rt, "cidr must be a string")),
    };
    let Some((address, prefix)) = raw.rsplit_once('/') else {
        return Err(invalid_arg_value(rt, "invalid CIDR"));
    };
    if address.is_empty() || prefix.is_empty() || prefix.contains('/') {
        return Err(invalid_arg_value(rt, "invalid CIDR"));
    }
    let Ok(prefix) = prefix.parse::<i32>() else {
        return Err(invalid_arg_value(rt, "invalid CIDR"));
    };
    let inferred = if Ipv4Addr::from_str(address).is_ok() {
        BlockFamily::V4
    } else if Ipv6Addr::from_str(address).is_ok() {
        BlockFamily::V6
    } else {
        return Err(invalid_arg_value(rt, "invalid CIDR"));
    };
    let max = if inferred == BlockFamily::V4 { 32 } else { 128 };
    if prefix < 0 || prefix > max {
        return Err(out_of_range(rt, "prefix is out of range"));
    }
    let Some((family, _, canonical)) = normalize_addr(address, inferred) else {
        return Err(invalid_arg_value(rt, "invalid CIDR"));
    };
    Ok(format!(
        "Subnet: {} {}/{}",
        family_label(family),
        canonical,
        prefix
    ))
}

fn parse_legacy_ipv4(raw: &str) -> Option<String> {
    let components: Vec<_> = raw.split('.').collect();
    if components.is_empty()
        || components.len() > 4
        || components.iter().any(|part| part.is_empty())
    {
        return None;
    }
    let parse_component = |part: &str| -> Option<u64> {
        if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            if hex.is_empty() {
                Some(0)
            } else {
                u64::from_str_radix(hex, 16).ok()
            }
        } else if part.len() > 1 && part.starts_with('0') {
            u64::from_str_radix(&part[1..], 8).ok()
        } else {
            part.parse::<u64>().ok()
        }
    };
    let values: Option<Vec<_>> = components
        .iter()
        .map(|part| parse_component(part))
        .collect();
    let values = values?;
    let packed = match values.as_slice() {
        [value] if *value <= u32::MAX as u64 => *value as u32,
        [first, last] if *first <= 0xff && *last <= 0x00ff_ffff => {
            ((*first as u32) << 24) | *last as u32
        }
        [first, second, last] if *first <= 0xff && *second <= 0xff && *last <= 0xffff => {
            ((*first as u32) << 24) | ((*second as u32) << 16) | *last as u32
        }
        [first, second, third, last]
            if [first, second, third, last]
                .iter()
                .all(|part| **part <= 0xff) =>
        {
            ((*first as u32) << 24)
                | ((*second as u32) << 16)
                | ((*third as u32) << 8)
                | *last as u32
        }
        _ => return None,
    };
    Some(Ipv4Addr::from(packed).to_string())
}

pub(crate) fn server_address_value(rt: &mut Runtime, bound: &str) -> Value {
    let (host, port) = match bound.rsplit_once(':') {
        Some((host, port)) => (
            host.trim_matches(['[', ']']),
            port.parse::<u16>().unwrap_or(0),
        ),
        None => (bound, 0),
    };
    let family = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(_)) => "IPv6",
        _ => "IPv4",
    };
    let out = new_object(rt);
    rt.object_set(out, "address".into(), js_string(host));
    rt.object_set(out, "family".into(), js_string(family));
    rt.object_set(out, "port".into(), Value::Number(port as f64));
    Value::Object(out)
}

fn socket_address_value(
    rt: &mut Runtime,
    address: &str,
    port: f64,
    family: BlockFamily,
    flowlabel: f64,
) -> Value {
    let value = new_object(rt);
    rt.set_engine_sentinel(value, "__socket_address", Value::Boolean(true));
    rt.object_set(value, "address".into(), js_string(address));
    rt.object_set(value, "port".into(), Value::Number(port));
    rt.object_set(value, "flowlabel".into(), Value::Number(flowlabel));
    rt.object_set(
        value,
        "family".into(),
        js_string(if family == BlockFamily::V6 {
            "ipv6"
        } else {
            "ipv4"
        }),
    );
    Value::Object(value)
}

fn family_label(family: BlockFamily) -> &'static str {
    match family {
        BlockFamily::V4 => "IPv4",
        BlockFamily::V6 => "IPv6",
    }
}

fn parse_rule(rule: &str) -> Option<(&str, BlockFamily, &str)> {
    let (kind, rest) = rule.split_once(": ")?;
    let (family_s, body) = rest.split_once(' ')?;
    let family = match family_s {
        "IPv4" => BlockFamily::V4,
        "IPv6" => BlockFamily::V6,
        _ => return None,
    };
    Some((kind, family, body))
}

fn blocklist_rule_matches(rule: &str, raw: &str, family: BlockFamily) -> bool {
    let Some((kind, rule_family, body)) = parse_rule(rule) else {
        return false;
    };
    let Some((input_family, input_num, _)) = normalize_addr(raw, family) else {
        return false;
    };
    match kind {
        "Address" => {
            if input_family == rule_family {
                normalize_addr(body, rule_family)
                    .map(|(_, n, _)| n == input_num)
                    .unwrap_or(false)
            } else {
                blocklist_mapped_v4(body, rule_family)
                    .zip(blocklist_mapped_v4(raw, family))
                    .map(|(rule, input)| rule == input)
                    .unwrap_or(false)
            }
        }
        "Range" => {
            let Some((start, end)) = body.split_once('-') else {
                return false;
            };
            if input_family == rule_family {
                let Some((_, start_n, _)) = normalize_addr(start, rule_family) else {
                    return false;
                };
                let Some((_, end_n, _)) = normalize_addr(end, rule_family) else {
                    return false;
                };
                input_num >= start_n && input_num <= end_n
            } else {
                let Some(start_n) = blocklist_mapped_v4(start, rule_family) else {
                    return false;
                };
                let Some(end_n) = blocklist_mapped_v4(end, rule_family) else {
                    return false;
                };
                let Some(input_n) = blocklist_mapped_v4(raw, family) else {
                    return false;
                };
                input_n >= start_n && input_n <= end_n
            }
        }
        "Subnet" => {
            let Some((base, prefix_s)) = body.split_once('/') else {
                return false;
            };
            let Ok(prefix) = prefix_s.parse::<u32>() else {
                return false;
            };
            if input_family == rule_family {
                let bits = if rule_family == BlockFamily::V4 {
                    32
                } else {
                    128
                };
                if prefix > bits {
                    return false;
                }
                let Some((_, base_n, _)) = normalize_addr(base, rule_family) else {
                    return false;
                };
                let mask = if prefix == 0 {
                    0
                } else {
                    u128::MAX << (128 - prefix)
                };
                let shift = 128 - bits;
                ((input_num << shift) & mask) == ((base_n << shift) & mask)
            } else {
                let Some(base_n) = blocklist_mapped_v4(base, rule_family) else {
                    return false;
                };
                let Some(input_n) = blocklist_mapped_v4(raw, family) else {
                    return false;
                };
                let prefix = if rule_family == BlockFamily::V6 {
                    prefix.saturating_sub(96)
                } else {
                    prefix
                };
                if prefix > 32 {
                    return false;
                }
                let mask = if prefix == 0 {
                    0
                } else {
                    (u32::MAX as u128) << (32 - prefix)
                };
                (input_n & mask) == (base_n & mask)
            }
        }
        _ => false,
    }
}

fn parse_json_string_array(input: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut chars = input.trim().chars().peekable();
    if chars.next()? != '[' {
        return None;
    }
    loop {
        while matches!(chars.peek(), Some(c) if c.is_whitespace() || *c == ',') {
            chars.next();
        }
        match chars.peek() {
            Some(']') => {
                chars.next();
                break;
            }
            Some('"') => {
                chars.next();
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => {
                            let next = chars.next()?;
                            s.push(match next {
                                '"' => '"',
                                '\\' => '\\',
                                '/' => '/',
                                'n' => '\n',
                                'r' => '\r',
                                't' => '\t',
                                other => other,
                            });
                        }
                        other => s.push(other),
                    }
                }
                out.push(s);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn parse_connect_port(rt: &mut Runtime, value: Value) -> Result<u16, RuntimeError> {
    let n = match value {
        Value::Number(n) => n,
        Value::String(s) => {
            if s.as_str().trim().is_empty() {
                return Err(net_error(
                    rt,
                    "RangeError",
                    "ERR_SOCKET_BAD_PORT",
                    "Port should be >= 0 and < 65536",
                ));
            }
            rusty_js_runtime::abstract_ops::to_number(&Value::String(s))
        }
        Value::Undefined => return Err(missing_connect_args(rt)),
        _ => {
            return Err(invalid_arg_type(
                rt,
                "The \"options.port\" property must be of type number or string",
            ))
        }
    };
    if !n.is_finite() || n < 0.0 || n > u16::MAX as f64 {
        return Err(net_error(
            rt,
            "RangeError",
            "ERR_SOCKET_BAD_PORT",
            "Port should be >= 0 and < 65536",
        ));
    }
    Ok(n as u16)
}

#[derive(Clone)]
struct ActiveNetServer {
    agent_id: AgentId,
    listener_handle: u64,
    realm: usize,
    server_object: ObjectRef,
    refed: bool,
}

#[derive(Clone)]
struct ActiveNetSocket {
    agent_id: AgentId,
    stream_id: u64,
    realm: usize,
    continuation_policy: Option<rusty_js_runtime::interp::CompartmentContinuationPolicy>,
    socket_object: ObjectRef,
    encoding: Option<String>,

    timeout_ms: Option<u64>,
    last_activity: std::time::Instant,
    timeout_fired: bool,
    write_queue: VecDeque<PendingNetWrite>,
    finish_after_drain: bool,
    refed: bool,

    eof_seen: bool,
}

#[derive(Clone)]
struct PendingNetWrite {
    bytes: Vec<u8>,
    offset: usize,
}

#[derive(Clone)]
struct IpcSocketTombstone {
    agent_id: AgentId,
    server: ObjectRef,
    token: u64,
}

fn socket_mark_activity(rt: &Runtime, stream_id: u64) {
    let agent_id = rt.agent_id();
    NET_SOCKETS.with(|v| {
        for slot in v.borrow_mut().iter_mut().flatten() {
            if slot.agent_id == agent_id && slot.stream_id == stream_id {
                slot.last_activity = std::time::Instant::now();
                slot.timeout_fired = false;
            }
        }
    });
}

fn socket_set_refed(rt: &Runtime, socket: ObjectRef, refed: bool) {
    let agent_id = rt.agent_id();
    NET_SOCKETS.with(|v| {
        for entry in v.borrow_mut().iter_mut().flatten() {
            if entry.agent_id == agent_id && entry.socket_object == socket {
                entry.refed = refed;
                break;
            }
        }
    });
}

fn server_set_refed(rt: &Runtime, server: ObjectRef, refed: bool) {
    let agent_id = rt.agent_id();
    NET_SERVERS.with(|v| {
        for entry in v.borrow_mut().iter_mut().flatten() {
            if entry.agent_id == agent_id && entry.server_object == server {
                entry.refed = refed;
                break;
            }
        }
    });
}

#[cfg(unix)]
fn reset_stream(stream_id: u64) {
    if let Ok(fd) = rusty_sockets::stream_raw_fd(stream_id) {
        let linger = libc::linger {
            l_onoff: 1,
            l_linger: 0,
        };
        unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_LINGER,
                &linger as *const libc::linger as *const libc::c_void,
                std::mem::size_of::<libc::linger>() as libc::socklen_t,
            );
        }
    }
    let _ = rusty_sockets::handle_close(stream_id);
}

#[cfg(not(unix))]
fn reset_stream(stream_id: u64) {
    let _ = rusty_sockets::handle_close(stream_id);
}

fn socket_set_timeout(rt: &Runtime, stream_id: u64, ms: u64) {
    let agent_id = rt.agent_id();
    NET_SOCKETS.with(|v| {
        for slot in v.borrow_mut().iter_mut().flatten() {
            if slot.agent_id == agent_id && slot.stream_id == stream_id {
                slot.timeout_ms = if ms == 0 { None } else { Some(ms) };
                slot.continuation_policy = rt.active_compartment_continuation_policy();
                slot.last_activity = std::time::Instant::now();
                slot.timeout_fired = false;
            }
        }
    });
}

fn socket_enqueue_write(rt: &mut Runtime, stream_id: u64, bytes: Vec<u8>, socket: ObjectRef) {
    socket_enqueue_write_with_accounting(rt, stream_id, bytes, socket, true);
}

fn socket_enqueue_preaccounted_write(
    rt: &mut Runtime,
    stream_id: u64,
    bytes: Vec<u8>,
    socket: ObjectRef,
) {
    socket_enqueue_write_with_accounting(rt, stream_id, bytes, socket, false);
}

fn socket_enqueue_write_with_accounting(
    rt: &mut Runtime,
    stream_id: u64,
    bytes: Vec<u8>,
    socket: ObjectRef,
    account: bool,
) {
    let count = bytes.len();
    let mut bytes = Some(bytes);
    let agent_id = rt.agent_id();
    let registered = NET_SOCKETS.with(|v| {
        for entry in v.borrow_mut().iter_mut().flatten() {
            if entry.agent_id == agent_id && entry.stream_id == stream_id {
                entry.write_queue.push_back(PendingNetWrite {
                    bytes: bytes.take().expect("write buffer is available"),
                    offset: 0,
                });
                return true;
            }
        }
        false
    });

    if !registered
        && !matches!(
            rt.object_get(socket, "__cruft_http_owned_socket"),
            Value::Boolean(true)
        )
    {
        if register_existing_socket_for_poll(rt, socket, rt.current_realm).is_ok() {
            socket_enqueue_write_with_accounting(
                rt,
                stream_id,
                bytes.take().expect("write buffer is available"),
                socket,
                account,
            );
            return;
        }
    }

    if !registered
        && matches!(
            rt.object_get(socket, "__cruft_http_owned_socket"),
            Value::Boolean(true)
        )
    {
        let _ = rusty_sockets::stream_write_all(
            stream_id,
            bytes
                .as_deref()
                .expect("HTTP-owned write retains its buffer"),
        );
    }
    if account {
        let prior = num_prop(rt, socket, "bytesWritten");
        rt.object_set(
            socket,
            "bytesWritten".into(),
            Value::Number(prior + count as f64),
        );
    }
    let queued = num_prop(rt, socket, "bufferSize");
    rt.object_set(
        socket,
        "bufferSize".into(),
        Value::Number(queued + count as f64),
    );
    rt.object_set(
        socket,
        "writableLength".into(),
        Value::Number(queued + count as f64),
    );
}

fn value_is_truthy(value: &Value) -> bool {
    match value {
        Value::Undefined | Value::Null | Value::Boolean(false) => false,
        Value::Number(number) => *number != 0.0 && !number.is_nan(),
        Value::String(text) => !text.as_str().is_empty(),
        _ => true,
    }
}

fn append_pending_write(
    rt: &mut Runtime,
    socket: ObjectRef,
    value: Value,
    callback: Option<Value>,
) {
    let queue = match rt.object_get(socket, "__net_pending_writes") {
        Value::Object(queue) => queue,
        _ => {
            let queue = rt.alloc_object(Object::new_array());
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.object_set(socket, "__net_pending_writes".into(), Value::Object(queue));
            queue
        }
    };
    let entry = new_object(rt);
    rt.object_set(entry, "value".into(), value.clone());
    if let Some(callback) = callback {
        rt.object_set(entry, "callback".into(), callback);
    }
    let len = rt.array_length(queue);
    rt.object_set(queue, len.to_string(), Value::Object(entry));
    rt.object_set(queue, "length".into(), Value::Number((len + 1) as f64));

    let bytes = value_to_bytes(rt, &value, encoding_of(rt, socket).as_deref());
    let prior = num_prop(rt, socket, "bytesWritten");
    rt.object_set(
        socket,
        "bytesWritten".into(),
        Value::Number(prior + bytes.len() as f64),
    );
    let queued = num_prop(rt, socket, "bufferSize");
    rt.object_set(
        socket,
        "bufferSize".into(),
        Value::Number(queued + bytes.len() as f64),
    );
    rt.object_set(
        socket,
        "writableLength".into(),
        Value::Number(queued + bytes.len() as f64),
    );
}

fn flush_pending_writes(rt: &mut Runtime, socket: ObjectRef, stream_id: u64) -> Vec<Value> {
    let mut callbacks = Vec::new();
    if let Value::Object(queue) = rt.object_get(socket, "__net_pending_writes") {
        for index in 0..rt.array_length(queue) {
            let Value::Object(entry) = rt.object_get(queue, &index.to_string()) else {
                continue;
            };
            let value = rt.object_get(entry, "value");
            let bytes = value_to_bytes(rt, &value, encoding_of(rt, socket).as_deref());
            socket_enqueue_preaccounted_write(rt, stream_id, bytes, socket);
            let callback = rt.object_get(entry, "callback");
            if rt.is_callable(&callback) {
                callbacks.push(callback);
            }
        }
    }
    rt.object_set(socket, "__net_pending_writes".into(), Value::Undefined);
    callbacks
}

thread_local! {
    static NET_SERVERS: RefCell<Vec<Option<ActiveNetServer>>> = const { RefCell::new(Vec::new()) };
    static NET_SOCKETS: RefCell<Vec<Option<ActiveNetSocket>>> = const { RefCell::new(Vec::new()) };

    static NET_WRITE_CURSOR: Cell<usize> = const { Cell::new(0) };
    static IPC_SOCKET_TOMBSTONES: RefCell<Vec<IpcSocketTombstone>> = const { RefCell::new(Vec::new()) };
}

pub fn collect_roots(roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(AgentId::DEFAULT, roots);
}

pub fn collect_roots_for_runtime(rt: &Runtime, roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(rt.agent_id(), roots);
}

pub fn active_handle_objects(rt: &Runtime) -> Vec<ObjectRef> {
    let agent_id = rt.agent_id();
    let mut handles = Vec::new();
    NET_SERVERS.with(|servers| {
        handles.extend(
            servers
                .borrow()
                .iter()
                .flatten()
                .filter(|server| server.agent_id == agent_id)
                .map(|server| server.server_object),
        );
    });
    NET_SOCKETS.with(|sockets| {
        handles.extend(
            sockets
                .borrow()
                .iter()
                .flatten()
                .filter(|socket| socket.agent_id == agent_id)
                .map(|socket| socket.socket_object),
        );
    });
    handles
}

fn collect_roots_for_agent(agent_id: AgentId, roots: &mut Vec<ObjectRef>) {
    NET_SERVERS.with(|v| {
        for s in v.borrow().iter().flatten() {
            if s.agent_id != agent_id {
                continue;
            }
            roots.push(s.server_object);
        }
    });
    NET_SOCKETS.with(|v| {
        for s in v.borrow().iter().flatten() {
            if s.agent_id != agent_id {
                continue;
            }
            roots.push(s.socket_object);
        }
    });
}

pub fn has_refed_handles(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    NET_SERVERS.with(|servers| {
        servers
            .borrow()
            .iter()
            .flatten()
            .any(|server| server.agent_id == agent_id && server.refed)
    }) || NET_SOCKETS.with(|sockets| {
        sockets
            .borrow()
            .iter()
            .flatten()

            .any(|socket| {
                socket.agent_id == agent_id
                    && socket.refed
                    && !matches!(
                        rt.object_get(socket.socket_object, "__net_paused"),
                        Value::Boolean(true)
                    )
            })
    }) || match rt.global_get("process") {
        Value::Object(process) => Some(process),
        _ => match rt.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(process)) => Some(*process),
            _ => None,
        },
    }
    .is_some_and(|process| {
        matches!(
            rt.object_get(process, "__cruft_cluster_tcp_server"),
            Value::Object(server)
                if matches!(
                    rt.object_get(server, "__cruft_cluster_primary_listener"),
                    Value::Boolean(true)
                ) && !matches!(rt.object_get(server, "__net_refed"), Value::Boolean(false))
        )
    })
}

pub(crate) fn active_resource_types(rt: &Runtime) -> Vec<&'static str> {
    let agent_id = rt.agent_id();
    let mut resources = NET_SERVERS.with(|servers| {
        servers
            .borrow()
            .iter()
            .flatten()
            .filter(|server| server.agent_id == agent_id)
            .map(|_| "TCPServerWrap")
            .collect::<Vec<_>>()
    });
    resources.extend(NET_SOCKETS.with(|sockets| {
        sockets
            .borrow()
            .iter()
            .flatten()
            .filter(|socket| socket.agent_id == agent_id)
            .map(|_| "TCPSocketWrap")
            .collect::<Vec<_>>()
    }));
    resources
}

fn put_server(s: ActiveNetServer) -> usize {
    NET_SERVERS.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(s));
        v.len() - 1
    })
}
fn get_server(id: usize) -> Option<ActiveNetServer> {
    NET_SERVERS.with(|v| v.borrow().get(id).and_then(|s| s.clone()))
}
fn get_server_for_runtime(rt: &Runtime, id: usize) -> Option<ActiveNetServer> {
    let agent_id = rt.agent_id();
    get_server(id).filter(|server| server.agent_id == agent_id)
}
fn remove_server(id: usize) -> Option<ActiveNetServer> {
    NET_SERVERS.with(|v| v.borrow_mut().get_mut(id).and_then(|slot| slot.take()))
}
fn remove_server_for_runtime(rt: &Runtime, id: usize) -> Option<ActiveNetServer> {
    let agent_id = rt.agent_id();
    NET_SERVERS.with(|v| {
        let mut v = v.borrow_mut();
        let slot = v.get_mut(id)?;
        if slot
            .as_ref()
            .is_some_and(|server| server.agent_id == agent_id)
        {
            slot.take()
        } else {
            None
        }
    })
}

#[cfg(unix)]
pub(crate) fn duplicate_server_for_ipc_transfer(
    rt: &Runtime,
    handle: ObjectRef,
) -> Result<i32, String> {
    let server = match rt.object_get(handle, "__net_server_owner") {
        Value::Object(server) => server,
        _ => handle,
    };
    let listener = NET_SERVERS
        .with(|servers| {
            servers
                .borrow()
                .iter()
                .flatten()
                .find(|entry| entry.agent_id == rt.agent_id() && entry.server_object == server)
                .map(|entry| entry.listener_handle)
        })
        .ok_or_else(|| "server transfer requires a live listener".to_string())?;
    let fd = rusty_sockets::listener_raw_fd(listener).map_err(|error| error.to_string())?;
    let duplicated = unsafe { libc::dup(fd) };
    if duplicated < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let flags = unsafe { libc::fcntl(duplicated, libc::F_GETFD) };
    if flags < 0 || unsafe { libc::fcntl(duplicated, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0
    {
        let error = std::io::Error::last_os_error().to_string();
        unsafe { libc::close(duplicated) };
        return Err(error);
    }
    Ok(duplicated)
}

#[cfg(unix)]
pub(crate) fn take_bound_socket_for_ipc_transfer(
    rt: &mut Runtime,
    bound_socket: ObjectRef,
) -> Result<i32, String> {
    let Value::Object(server) = rt.object_get(bound_socket, "__net_bound_socket_server") else {
        return Err("Socket handle has been adopted".to_string());
    };
    let fd = duplicate_server_for_ipc_transfer(rt, server)?;
    let entry = NET_SERVERS.with(|servers| {
        servers
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(index, entry)| {
                entry
                    .as_ref()
                    .filter(|entry| {
                        entry.agent_id == rt.agent_id() && entry.server_object == server
                    })
                    .map(|entry| (index, entry.listener_handle))
            })
    });
    let Some((index, listener)) = entry else {
        unsafe { libc::close(fd) };
        return Err("BoundSocket no longer has a live listener".to_string());
    };
    rusty_sockets::listener_stop_async(listener).map_err(|error| error.to_string())?;
    remove_server_for_runtime(rt, index);
    rt.object_set(server, "listening".into(), Value::Boolean(false));
    rt.set_engine_sentinel(server, "__net_bound_addr", Value::Undefined);
    rt.set_engine_sentinel(bound_socket, "__net_bound_socket_server", Value::Undefined);
    Ok(fd)
}

#[cfg(unix)]
pub(crate) fn adopt_server_for_ipc_transfer(
    rt: &mut Runtime,
    fd: i32,
    realm: usize,
) -> Result<ObjectRef, String> {
    let server = match rt.global_get("net") {
        Value::Object(net) => match rt.construct(rt.object_get(net, "Server"), Vec::new()) {
            Ok(Value::Object(server)) => server,
            _ => return Err("server transfer could not construct net.Server".to_string()),
        },
        _ => return Err("server transfer requires node:net".to_string()),
    };
    adopt_server_fd_into(rt, server, fd, realm)?;
    Ok(server)
}

#[cfg(unix)]
pub(crate) fn make_bound_socket_for_ipc_transfer(
    rt: &mut Runtime,
    fd: i32,
    realm: usize,
) -> Result<ObjectRef, String> {
    let server = adopt_server_for_ipc_transfer(rt, fd, realm)?;
    let bound_socket = new_object(rt);
    if let Value::Object(net) = rt.global_get("net") {
        if let Value::Object(constructor) = rt.object_get(net, "BoundSocket") {
            if let Value::Object(prototype) = rt.object_get(constructor, "prototype") {
                let _ = rt.ordinary_set_prototype_of(bound_socket, Some(prototype));
            }
        }
    }
    rt.set_engine_sentinel(
        bound_socket,
        "__net_bound_socket_server",
        Value::Object(server),
    );
    rt.set_engine_sentinel(bound_socket, "__net_bound_socket", Value::Boolean(true));
    install_bound_socket_methods(rt, bound_socket);
    Ok(bound_socket)
}

fn install_bound_socket_methods(rt: &mut Runtime, bound_socket: ObjectRef) {
    register_method(rt, bound_socket, "address", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let Value::Object(server) = rt.object_get(this, "__net_bound_socket_server") else {
            return Err(net_error(
                rt,
                "Error",
                "ERR_SOCKET_HANDLE_ADOPTED",
                "Socket handle has been adopted",
            ));
        };
        let address = rt.object_get(server, "address");
        rt.call_function(address, Value::Object(server), Vec::new())
    });
    register_method(rt, bound_socket, "fd", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let Value::Object(server) = rt.object_get(this, "__net_bound_socket_server") else {
            return Err(net_error(
                rt,
                "Error",
                "ERR_SOCKET_HANDLE_ADOPTED",
                "Socket handle has been adopted",
            ));
        };
        #[cfg(unix)]
        {
            let listener = NET_SERVERS
                .with(|servers| {
                    servers
                        .borrow()
                        .iter()
                        .flatten()
                        .find(|entry| {
                            entry.agent_id == rt.agent_id() && entry.server_object == server
                        })
                        .map(|entry| entry.listener_handle)
                })
                .ok_or_else(|| {
                    net_error(
                        rt,
                        "Error",
                        "ERR_SOCKET_HANDLE_ADOPTED",
                        "Socket handle has been adopted",
                    )
                })?;
            let fd = rusty_sockets::listener_raw_fd(listener).map_err(|error| {
                net_error(rt, "Error", "ERR_SOCKET_HANDLE_ADOPTED", &error.to_string())
            })?;
            return Ok(Value::Number(fd as f64));
        }
        #[cfg(not(unix))]
        Ok(Value::Undefined)
    });
    register_method(rt, bound_socket, "close", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let Value::Object(server) = rt.object_get(this, "__net_bound_socket_server") else {
            return Err(net_error(
                rt,
                "Error",
                "ERR_SOCKET_HANDLE_ADOPTED",
                "Socket handle has been adopted",
            ));
        };
        let close = rt.object_get(server, "close");
        let result = rt.call_function(close, Value::Object(server), Vec::new())?;
        rt.set_engine_sentinel(this, "__net_bound_socket_server", Value::Undefined);
        Ok(result)
    });
}

#[cfg(unix)]
pub(crate) fn adopt_server_fd_into(
    rt: &mut Runtime,
    server: ObjectRef,
    fd: i32,
    realm: usize,
) -> Result<(), String> {
    let (listener_handle, bound_addr) =
        unsafe { rusty_sockets::listener_adopt_tcp_fd(fd) }.map_err(|error| error.to_string())?;
    rusty_sockets::listener_set_waker(listener_handle, listener_wake(rt))
        .map_err(|error| error.to_string())?;
    rt.set_engine_sentinel(
        server,
        "__net_bound_addr",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(bound_addr))),
    );
    rt.object_set(server, "listening".into(), Value::Boolean(true));
    put_server(ActiveNetServer {
        agent_id: rt.agent_id(),
        listener_handle,
        realm,
        server_object: server,
        refed: !matches!(rt.object_get(server, "__net_refed"), Value::Boolean(false)),
    });
    Ok(())
}
fn put_socket(s: ActiveNetSocket) -> usize {
    NET_SOCKETS.with(|v| {
        let mut v = v.borrow_mut();
        v.push(Some(s));
        v.len() - 1
    })
}
fn remove_socket(id: usize) -> Option<ActiveNetSocket> {
    NET_SOCKETS.with(|v| v.borrow_mut().get_mut(id).and_then(|slot| slot.take()))
}

pub(crate) fn remove_socket_by_stream(rt: &Runtime, stream_id: u64) -> Vec<usize> {
    let agent_id = rt.agent_id();
    NET_SOCKETS.with(|v| {
        let mut removed = Vec::new();
        for (idx, slot) in v.borrow_mut().iter_mut().enumerate() {
            if slot
                .as_ref()
                .map(|s| s.agent_id == agent_id && s.stream_id == stream_id)
                .unwrap_or(false)
            {
                *slot = None;
                removed.push(idx);
            }
        }
        removed
    })
}

pub(crate) fn register_existing_socket_for_poll(
    rt: &Runtime,
    socket: ObjectRef,
    realm: usize,
) -> Result<u64, String> {
    let stream_id =
        stream_id_of(rt, socket).ok_or_else(|| "net socket has no connected stream".to_string())?;
    let agent_id = rt.agent_id();
    let already_registered = NET_SOCKETS.with(|sockets| {
        sockets
            .borrow()
            .iter()
            .flatten()
            .any(|entry| entry.agent_id == agent_id && entry.stream_id == stream_id)
    });
    if already_registered {
        return Ok(stream_id);
    }
    put_socket(ActiveNetSocket {
        agent_id,
        stream_id,
        realm,
        continuation_policy: rt.active_compartment_continuation_policy(),
        socket_object: socket,
        encoding: None,
        timeout_ms: None,
        last_activity: std::time::Instant::now(),
        timeout_fired: false,
        write_queue: VecDeque::new(),
        finish_after_drain: false,
        refed: !matches!(rt.object_get(socket, "__net_refed"), Value::Boolean(false)),
        eof_seen: false,
    });
    Ok(stream_id)
}

fn finish_pending_server_closes(rt: &mut Runtime) -> Result<(), RuntimeError> {
    let agent_id = rt.agent_id();
    let ready: Vec<(usize, ObjectRef)> = NET_SERVERS.with(|servers| {
        let sockets = NET_SOCKETS.with(|sockets| sockets.borrow().clone());
        let tombstones = IPC_SOCKET_TOMBSTONES.with(|tombstones| tombstones.borrow().clone());
        servers
            .borrow()
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let server = entry.as_ref()?;
                (server.agent_id == agent_id
                    && matches!(rt.object_get(server.server_object, "__net_close_pending"), Value::Boolean(true))
                    && matches!(
                        rt.object_get(server.server_object, "__net_close_listener_stopped"),
                        Value::Boolean(true)
                    )
                    && !sockets.iter().flatten().any(|socket| {
                        socket.agent_id == agent_id
                            && matches!(rt.object_get(socket.socket_object, "server"), Value::Object(owner) if owner == server.server_object)
                    })
                    && !tombstones.iter().any(|tombstone| {
                        tombstone.agent_id == agent_id && tombstone.server == server.server_object
                    }))
                .then_some((index, server.server_object))
            })
            .collect()
    });
    for (index, server) in ready {
        remove_server_for_runtime(rt, index);
        rt.set_engine_sentinel(server, "__net_close_pending", Value::Undefined);
        rt.set_engine_sentinel(server, "__net_close_listener_stopped", Value::Undefined);
        let callback = rt.object_get(server, "__net_close_callback");
        rt.set_engine_sentinel(server, "__net_close_callback", Value::Undefined);
        if rt.is_callable(&callback) {
            crate::host_callback::deliver_user_callback(
                rt,
                callback,
                Value::Object(server),
                vec![Value::Undefined],
                None,
            )?;
        }
        net_emit(rt, server, "close", Vec::new());
    }
    Ok(())
}

pub(crate) fn close_cluster_worker_servers(rt: &mut Runtime, done: ObjectRef) {
    let agent_id = rt.agent_id();
    let servers: Vec<ObjectRef> = NET_SERVERS.with(|entries| {
        entries
            .borrow()
            .iter()
            .flatten()
            .filter(|server| server.agent_id == agent_id)
            .map(|server| server.server_object)
            .collect()
    });
    if servers.is_empty() {
        let _ = rt.call_function(Value::Object(done), Value::Undefined, Vec::new());
        return;
    }

    let remaining = Rc::new(Cell::new(servers.len()));
    for server in servers {
        let callback_remaining = remaining.clone();
        let close_done = make_callable_rooted(
            rt,
            "cluster.worker.server-close",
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
        let close = rt.object_get(server, "close");
        if rt.is_callable(&close) {
            let _ = rt.call_function(
                close,
                Value::Object(server),
                vec![Value::Object(close_done)],
            );
        } else {
            let left = remaining.get().saturating_sub(1);
            remaining.set(left);
            if left == 0 {
                let _ = rt.call_function(Value::Object(done), Value::Undefined, Vec::new());
            }
        }
    }
}

pub(crate) fn close_cluster_worker_primary_listener(rt: &mut Runtime, process: ObjectRef) {
    let Value::Object(server) = rt.object_get(process, "__cruft_cluster_tcp_server") else {
        return;
    };
    if !matches!(
        rt.object_get(server, "__cruft_cluster_primary_listener"),
        Value::Boolean(true)
    ) {
        return;
    }
    let close = rt.object_get(server, "close");
    if rt.is_callable(&close) {
        let _ = rt.call_function(close, Value::Object(server), Vec::new());
    }
}

pub(crate) fn unref_cluster_worker_primary_connections(rt: &Runtime, process: ObjectRef) {
    let Value::Object(server) = rt.object_get(process, "__cruft_cluster_tcp_server") else {
        return;
    };
    let agent_id = rt.agent_id();
    NET_SOCKETS.with(|entries| {
        for socket in entries.borrow_mut().iter_mut().flatten() {
            if socket.agent_id == agent_id
                && matches!(rt.object_get(socket.socket_object, "server"), Value::Object(owner) if owner == server)
            {
                socket.refed = false;
            }
        }
    });
}

pub(crate) fn complete_socket_ipc_transfer(
    rt: &mut Runtime,
    token: u64,
) -> Result<(), RuntimeError> {
    let agent_id = rt.agent_id();
    IPC_SOCKET_TOMBSTONES.with(|tombstones| {
        let mut tombstones = tombstones.borrow_mut();
        if let Some(index) = tombstones
            .iter()
            .position(|tombstone| tombstone.agent_id == agent_id && tombstone.token == token)
        {
            tombstones.swap_remove(index);
        }
    });
    finish_pending_server_closes(rt)
}

pub(crate) fn server_for_socket_ipc_transfer(rt: &Runtime, token: u64) -> Option<ObjectRef> {
    let agent_id = rt.agent_id();
    IPC_SOCKET_TOMBSTONES.with(|tombstones| {
        tombstones
            .borrow()
            .iter()
            .find(|tombstone| tombstone.agent_id == agent_id && tombstone.token == token)
            .map(|tombstone| tombstone.server)
    })
}

pub(crate) fn register_socket_ipc_transfer_tombstone(rt: &Runtime, source: ObjectRef, token: u64) {
    let Value::Object(server) = rt.object_get(source, "server") else {
        return;
    };
    IPC_SOCKET_TOMBSTONES.with(|tombstones| {
        tombstones.borrow_mut().push(IpcSocketTombstone {
            agent_id: rt.agent_id(),
            server,
            token,
        });
    });
}

pub(crate) fn ee_proto(rt: &Runtime) -> Option<ObjectRef> {
    match crate::events::node_namespace(rt) {
        Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
            Value::Object(p) => Some(p),
            _ => None,
        },
        _ => None,
    }
}

fn emitter_unwrap(rt: &Runtime, slot: &Value) -> Option<(Value, bool)> {
    match slot {
        Value::Object(id) => {
            let once = rt.object_get(*id, "__once");
            if rt.is_callable(&once) {
                Some((once, true))
            } else if rt.is_callable(slot) {
                Some((slot.clone(), false))
            } else {
                None
            }
        }
        v if rt.is_callable(v) => Some((v.clone(), false)),
        _ => None,
    }
}

pub(crate) fn install_emitter(rt: &mut Runtime, obj: ObjectRef) {
    if let Some(p) = ee_proto(rt) {
        let _ = rt.ordinary_set_prototype_of(obj, Some(p));
    }
}

pub(crate) fn install_emitter_methods_own(rt: &mut Runtime, obj: ObjectRef) {
    install_emitter(rt, obj);
    copy_emitter_methods_own(rt, obj);
}

pub(crate) fn copy_emitter_methods_own(rt: &mut Runtime, obj: ObjectRef) {
    if let Some(p) = ee_proto(rt) {
        for m in [
            "on",
            "once",
            "emit",
            "addListener",
            "removeListener",
            "removeAllListeners",
            "prependListener",
            "prependOnceListener",
            "off",
            "listeners",
            "rawListeners",
            "listenerCount",
            "eventNames",
            "setMaxListeners",
            "getMaxListeners",
        ] {
            let v = rt.object_get(p, m);
            if rt.is_callable(&v) {
                rt.object_set(obj, m.to_string(), v);
            }
        }
    }
}

fn make_ctor_subclassable_ee(rt: &mut Runtime, ctor: ObjectRef) {
    let proto = new_object(rt);
    if let Some(p) = ee_proto(rt) {
        rt.set_object_prototype_internal(proto, Some(p));
    }
    rt.object_set(proto, "constructor".into(), Value::Object(ctor));
    rt.object_set(ctor, "prototype".into(), Value::Object(proto));
}

thread_local! {

    static NET_LISTENER_THROW: std::cell::RefCell<Option<RuntimeError>> =
        const { std::cell::RefCell::new(None) };
}

fn take_net_listener_throw() -> Result<(), RuntimeError> {
    match NET_LISTENER_THROW.with(|slot| slot.borrow_mut().take()) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub(crate) fn net_emit(rt: &mut Runtime, obj: ObjectRef, event: &str, args: Vec<Value>) -> bool {
    match net_emit_result(rt, obj, event, args) {
        Ok(handled) => handled,
        Err(error) => {
            if matches!(error, RuntimeError::Thrown(_)) {
                NET_LISTENER_THROW.with(|slot| {
                    let mut slot = slot.borrow_mut();
                    if slot.is_none() {
                        *slot = Some(error);
                    }
                });
            }
            false
        }
    }
}

pub(crate) fn net_listener_count(rt: &mut Runtime, obj: ObjectRef, event: &str) -> usize {
    let Value::Object(registry) = rt.object_get(obj, NET_LISTENERS_SLOT) else {
        return 0;
    };
    match rt.object_get(registry, event) {
        Value::Object(list)
            if matches!(
                rt.obj(list).internal_kind,
                rusty_js_runtime::value::InternalKind::Array
            ) =>
        {
            rt.array_length(list)
        }
        Value::Object(_) => 1,
        _ => 0,
    }
}

pub(crate) fn net_emit_result(
    rt: &mut Runtime,
    obj: ObjectRef,
    event: &str,
    args: Vec<Value>,
) -> Result<bool, RuntimeError> {

    let capture_rejections = matches!(
        crate::events::node_namespace(rt),
        Value::Object(events) if matches!(rt.spec_get(&Value::Object(events), "captureRejections"), Ok(Value::Boolean(true)))
    ) || matches!(
        rt.object_get(obj, "__cruft_capture_rejections__"),
        Value::Boolean(true)
    );
    if capture_rejections {
        rt.set_engine_sentinel(obj, "__cruft_capture_rejections__", Value::Boolean(true));
    }

    if capture_rejections {
        let closes_accepted_socket = event == "connection"
            || (event == "secureConnection"
                && matches!(rt.object_get(obj, "__tls_server__"), Value::Boolean(true)));
        let rejection_handler =
            make_callable(rt, "net.Server.captureRejection", move |rt, args| {
                let error = args.first().cloned().unwrap_or(Value::Undefined);
                if closes_accepted_socket {
                    if let Some(Value::Object(socket)) = args.get(2) {
                        let destroy = rt.object_get(*socket, "destroy");
                        if rt.is_callable(&destroy) {
                            let _ = rt.call_function(destroy, Value::Object(*socket), vec![error]);
                            return Ok(Value::Undefined);
                        }
                    }
                }
                net_emit(rt, obj, "error", vec![error]);
                Ok(Value::Undefined)
            });
        if let Ok(Value::Symbol(rejection_symbol)) =
            rt.symbol_for_via(&[js_string("nodejs.rejection")])
        {
            rt.obj_mut(obj).dict_mut().insert(
                PropertyKey::Symbol(rejection_symbol),
                PropertyDescriptor {
                    value: Value::Object(rejection_handler),
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
    let registry_start = net_perf_enabled().then(Instant::now);
    let registry = match rt.object_get(obj, NET_LISTENERS_SLOT) {
        Value::Object(id) => {
            if let Some(start) = registry_start {
                net_perf_add(|stats| stats.emit_registry_ns += elapsed_ns(start));
            }
            id
        }
        _ => {
            if let Some(start) = registry_start {
                net_perf_add(|stats| stats.emit_registry_ns += elapsed_ns(start));
            }
            return Ok(false);
        }
    };
    let collect_start = net_perf_enabled().then(Instant::now);
    let mut to_call: Vec<(Value, Option<ObjectRef>)> = Vec::new();

    let mut dispatched_once_wrappers: Vec<ObjectRef> = Vec::new();
    let slot = rt.object_get(registry, event);
    match slot {
        Value::Object(arr)
            if matches!(
                rt.obj(arr).internal_kind,
                rusty_js_runtime::value::InternalKind::Array
            ) =>
        {
            let len = rt.array_length(arr);
            for i in 0..len {
                let slot = rt.object_get(arr, &i.to_string());
                if let Some(pair) = emitter_unwrap(rt, &slot) {
                    if pair.1 {
                        if let Value::Object(wrapper) = &slot {
                            dispatched_once_wrappers.push(*wrapper);
                        }
                    }
                    let once_wrapper = if pair.1 {
                        match &slot {
                            Value::Object(wrapper) => Some(*wrapper),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    to_call.push((pair.0, once_wrapper));
                }
            }
        }
        other => {
            if let Some(pair) = emitter_unwrap(rt, &other) {
                if pair.1 {
                    if let Value::Object(wrapper) = &other {
                        dispatched_once_wrappers.push(*wrapper);
                    }
                }
                let once_wrapper = if pair.1 {
                    match &other {
                        Value::Object(wrapper) => Some(*wrapper),
                        _ => None,
                    }
                } else {
                    None
                };
                to_call.push((pair.0, once_wrapper));
            }
        }
    }
    if let Some(start) = collect_start {
        net_perf_add(|stats| stats.emit_collect_ns += elapsed_ns(start));
    }
    if to_call.is_empty() {
        return Ok(false);
    }
    for (cb, once_wrapper) in &to_call {

        if let Some(wrapper) = once_wrapper {
            let remove = rt.object_get(obj, "removeListener");
            if rt.is_callable(&remove) {
                rt.call_function(
                    remove,
                    Value::Object(obj),
                    vec![js_string(event), Value::Object(*wrapper)],
                )?;
            }
        }
        let arg_clone_start = net_perf_enabled().then(Instant::now);
        let call_args = args.clone();
        if let Some(start) = arg_clone_start {
            net_perf_add(|stats| stats.emit_arg_clone_ns += elapsed_ns(start));
        }
        let call_start = net_perf_enabled().then(Instant::now);
        let ret = crate::host_callback::deliver_user_callback(
            rt,
            cb.clone(),
            Value::Object(obj),
            call_args,
            None,
        )?;
        crate::events::capture_listener_rejection(rt, obj, &js_string(event), &args, ret);
        if let Some(start) = call_start {
            let elapsed = elapsed_ns(start);
            net_perf_add(|stats| stats.emit_call_ns += elapsed);
            trace_net_emit_callback(rt, event, cb, elapsed);
        }
    }

    if !dispatched_once_wrappers.is_empty() {
        let cleanup_start = net_perf_enabled().then(Instant::now);
        let current = rt.object_get(registry, event);
        match current {
            Value::Object(arr)
                if matches!(
                    rt.obj(arr).internal_kind,
                    rusty_js_runtime::value::InternalKind::Array
                ) =>
            {
                let len = rt.array_length(arr);
                let mut kept: Vec<Value> = Vec::new();
                for i in 0..len {
                    let slot = rt.object_get(arr, &i.to_string());
                    let was_dispatched =
                        matches!(&slot, Value::Object(id) if dispatched_once_wrappers.contains(id));
                    if !was_dispatched {
                        kept.push(slot);
                    }
                }
                for (i, v) in kept.iter().enumerate() {
                    rt.object_set(arr, i.to_string(), v.clone());
                }
                for i in kept.len()..(len as usize) {
                    rt.object_set(arr, i.to_string(), Value::Undefined);
                }
                rt.object_set(arr, "length".into(), Value::Number(kept.len() as f64));
            }
            Value::Object(id) if dispatched_once_wrappers.contains(&id) => {
                rt.object_set(registry, event.to_string(), Value::Undefined);
            }
            _ => {}
        }
        if let Some(start) = cleanup_start {
            net_perf_add(|stats| stats.emit_once_cleanup_ns += elapsed_ns(start));
        }
    }
    Ok(true)
}

thread_local! {
    static CLUSTER_LISTEN_INDEXES: std::cell::RefCell<std::collections::HashMap<String, u32>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn request_cluster_tcp_listener(
    rt: &mut Runtime,
    server: ObjectRef,
    host: &str,
    port: u16,
    ipv6_only: bool,
    unix_path: Option<&str>,
    readable_all: bool,
    writable_all: bool,
    callback: Option<Value>,
) -> Result<bool, RuntimeError> {
    if !crate::node_stubs::is_cluster_worker_bootstrap() {
        return Ok(false);
    }
    let is_round_robin = matches!(
        rt.global_get("cluster"),
        Value::Object(cluster)
            if matches!(rt.object_get(cluster, "schedulingPolicy"), Value::Number(policy) if policy == 2.0)
    );
    if !is_round_robin {
        return Ok(false);
    }
    let process = match rt.global_get("process") {
        Value::Object(process) => process,
        _ => match rt.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(process)) => *process,
            _ => return Ok(false),
        },
    };
    let send = rt.object_get(process, "send");
    if !rt.is_callable(&send) {
        return Ok(false);
    }
    let request_id = NEXT_CLUSTER_TCP_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
    rt.set_engine_sentinel(
        process,
        &format!("__cruft_cluster_tcp_server_{request_id}"),
        Value::Object(server),
    );
    rt.set_engine_sentinel(
        server,
        "__cruft_cluster_primary_listener",
        Value::Boolean(true),
    );

    rt.set_engine_sentinel(
        server,
        "__cruft_cluster_listen_request_id",
        Value::Number(request_id as f64),
    );
    let initial_max_connections = rt.object_get(server, "maxConnections");
    rt.set_engine_sentinel(
        server,
        "__cruft_cluster_tcp_max_connections",
        initial_max_connections,
    );
    let max_connections_getter = make_callable_rooted(
        rt,
        "net.clusterServer.maxConnections.get",
        vec![server],
        move |rt, _args| {
            let Value::Object(this) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            Ok(rt.object_get(this, "__cruft_cluster_tcp_max_connections"))
        },
    );
    let max_connections_setter = make_callable_rooted(
        rt,
        "net.clusterServer.maxConnections.set",
        vec![server, process],
        move |rt, args| {
            let Value::Object(this) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            let limit = args.first().cloned().unwrap_or(Value::Undefined);
            rt.set_engine_sentinel(this, "__cruft_cluster_tcp_max_connections", limit.clone());
            let send = rt.object_get(process, "send");
            if rt.is_callable(&send) {
                let control = new_object(rt);
                rt.object_set(
                    control,
                    "__cruft_cluster_control".into(),
                    js_string("tcp-max-connections-update"),
                );
                rt.object_set(control, "maxConnections".into(), limit);
                let _ =
                    rt.call_function(send, Value::Object(process), vec![Value::Object(control)]);
            }
            Ok(Value::Undefined)
        },
    );
    rt.obj_mut(server).properties.insert(
        PropertyKey::String("maxConnections".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: true,
            configurable: true,
            getter: Some(Value::Object(max_connections_getter)),
            setter: Some(Value::Object(max_connections_setter)),
        },
    );
    if let Some(callback) = callback {
        rt.set_engine_sentinel(server, "__cruft_cluster_listen_callback", callback);
    }
    let control = new_object(rt);
    rt.object_set(
        control,
        "__cruft_cluster_control".into(),
        js_string("tcp-listen-request"),
    );
    rt.object_set(control, "host".into(), js_string(host));
    rt.object_set(control, "port".into(), Value::Number(port as f64));

    let index_key = match unix_path {
        Some(path) => format!("unix:{path}"),
        None => format!("tcp:{host}:{port}:{ipv6_only}"),
    };
    let listen_index = CLUSTER_LISTEN_INDEXES.with(|indexes| {
        let mut indexes = indexes.borrow_mut();
        let next = indexes.entry(index_key).or_insert(0);
        let current = *next;
        *next += 1;
        current
    });
    rt.object_set(control, "index".into(), Value::Number(listen_index as f64));
    rt.object_set(
        control,
        "requestId".into(),
        Value::Number(request_id as f64),
    );
    rt.object_set(control, "ipv6Only".into(), Value::Boolean(ipv6_only));
    if let Some(path) = unix_path {
        rt.object_set(control, "path".into(), js_string(path));
        rt.object_set(control, "readableAll".into(), Value::Boolean(readable_all));
        rt.object_set(control, "writableAll".into(), Value::Boolean(writable_all));
        if !path.starts_with('\0') && !std::path::Path::new(path).is_absolute() {
            if let Ok(cwd) = std::env::current_dir() {
                rt.object_set(control, "cwd".into(), js_string(&cwd.to_string_lossy()));
            }
        }
    }
    rt.call_function(send, Value::Object(process), vec![Value::Object(control)])?;
    Ok(true)
}

pub(crate) fn activate_cluster_tcp_listener(
    rt: &mut Runtime,
    process: ObjectRef,
    request_id: u64,
    bound_addr: &str,
) -> Result<(), RuntimeError> {
    let key = format!("__cruft_cluster_tcp_server_{request_id}");
    let Value::Object(server) = rt.object_get(process, &key) else {
        return Ok(());
    };
    rt.set_engine_sentinel(process, &key, Value::Undefined);

    if matches!(rt.object_get(server, "listening"), Value::Boolean(true)) {
        return Ok(());
    }

    rt.set_engine_sentinel(process, "__cruft_cluster_tcp_server", Value::Object(server));
    rt.set_engine_sentinel(
        server,
        "__net_bound_addr",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(bound_addr))),
    );
    rt.object_set(server, "listening".into(), Value::Boolean(true));
    let native_handle = new_object(rt);
    let onconnection = make_callable(rt, "net.clusterServer.onconnection", move |rt, args| {
        let client_handle = match args.get(1) {
            Some(Value::Object(handle)) => *handle,
            _ => return Ok(Value::Undefined),
        };
        let socket = match rt.object_get(client_handle, "__net_socket_owner") {
            Value::Object(socket) => socket,
            _ => return Ok(Value::Undefined),
        };
        net_emit(rt, server, "connection", vec![Value::Object(socket)]);
        Ok(Value::Undefined)
    });
    rt.object_set(
        native_handle,
        "onconnection".into(),
        Value::Object(onconnection),
    );
    install_server_handle_liveness(rt, native_handle, server);
    rt.set_engine_sentinel(native_handle, "__net_server_owner", Value::Object(server));
    rt.object_set(server, "_handle".into(), Value::Object(native_handle));
    let callback = rt.object_get(server, "__cruft_cluster_listen_callback");
    rt.set_engine_sentinel(server, "__cruft_cluster_listen_callback", Value::Undefined);
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "net.cluster server listening",
        vec![server],
        move |rt| {
            net_emit(rt, server, "listening", Vec::new());
            let address = rt.call_function(
                rt.object_get(server, "address"),
                Value::Object(server),
                Vec::new(),
            )?;
            crate::node_stubs::report_cluster_listening(rt, address)?;
            if rt.is_callable(&callback) {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Object(server),
                    Vec::new(),
                    None,
                )?;
            }
            Ok(())
        },
    );
    Ok(())
}

pub(crate) fn bind_cluster_tcp_listener(
    rt: &mut Runtime,
    child: ObjectRef,
    host: &str,
    port: u16,
    ipv6_only: bool,
    unix_path: Option<&str>,
    unix_dir: Option<&str>,
    readable_all: bool,
    writable_all: bool,
    listen_index: u32,
) -> Result<String, String> {
    let key = match unix_path {
        Some(path) => format!(
            "unix:{}:{path}:index={listen_index}",
            unix_dir.unwrap_or("")
        ),
        None => format!("tcp:{host}:{port}:ipv6Only={ipv6_only}:index={listen_index}"),
    };
    if let Some((server, bound_addr)) = NET_SERVERS.with(|servers| {
        servers.borrow().iter().flatten().find_map(|entry| {
            (entry.agent_id == rt.agent_id()
                && matches!(rt.object_get(entry.server_object, "__cruft_cluster_listener_key"), Value::String(ref existing) if existing.as_str() == key))
            .then(|| {
                match rt.object_get(entry.server_object, "__net_bound_addr") {
                    Value::String(bound) => Some((entry.server_object, bound.as_str().to_string())),
                    _ => None,
                }
            })
            .flatten()
        })
    }) {
        if let Value::Object(children) = rt.object_get(server, "__cruft_cluster_rr_children") {
            let length = rt.array_length(children);
            rt.object_set(children, length.to_string(), Value::Object(child));
            rt.object_set(children, "length".into(), Value::Number((length + 1) as f64));
        }
        return Ok(bound_addr);
    }
    let bound = if let Some(path) = unix_path {
        #[cfg(unix)]
        {
            match unix_dir {
                Some(directory) => rusty_sockets::listener_bind_async_unix_in_dir(directory, path),
                None => rusty_sockets::listener_bind_async_unix(path),
            }
        }
        #[cfg(not(unix))]
        {
            return Err(format!(
                "Unix-domain sockets are unavailable on this platform: {path}"
            ));
        }
    } else {
        listener_bind_tcp(host, port, ipv6_only, false)
    }
    .map_err(|error| format!("{error:?}"))?;
    #[cfg(unix)]
    if let Some(path) = unix_path {
        if readable_all || writable_all {
            use std::os::unix::fs::PermissionsExt;
            let mode = match (readable_all, writable_all) {
                (true, true) => 0o777,
                (true, false) => 0o555,
                (false, true) => 0o333,
                (false, false) => unreachable!(),
            };
            let filesystem_path = unix_dir
                .map(|directory| std::path::Path::new(directory).join(path))
                .unwrap_or_else(|| std::path::PathBuf::from(path));
            if let Ok(metadata) = std::fs::metadata(&filesystem_path) {
                let mut permissions = metadata.permissions();
                permissions.set_mode(mode);
                let _ = std::fs::set_permissions(filesystem_path, permissions);
            }
        }
    }
    rusty_sockets::listener_set_waker(bound.0, listener_wake(rt))
        .map_err(|error| format!("{error:?}"))?;
    let primary_server = new_object(rt);
    rt.set_engine_sentinel(
        primary_server,
        "__cruft_cluster_listener_key",
        js_string(&key),
    );
    rt.set_engine_sentinel(primary_server, "__net_bound_addr", js_string(&bound.1));
    let children = rt.alloc_object(Object::new_array());
    rt.object_set(children, "0".into(), Value::Object(child));
    rt.object_set(children, "length".into(), Value::Number(1.0));
    rt.set_engine_sentinel(
        primary_server,
        "__cruft_cluster_rr_children",
        Value::Object(children),
    );
    rt.set_engine_sentinel(
        primary_server,
        "__cruft_cluster_rr_cursor",
        Value::Number(0.0),
    );
    put_server(ActiveNetServer {
        agent_id: rt.agent_id(),
        listener_handle: bound.0,
        realm: rt.current_realm,
        server_object: primary_server,
        refed: true,
    });
    Ok(bound.1)
}

pub(crate) fn close_cluster_tcp_listener(rt: &mut Runtime, child: ObjectRef) {
    let agent_id = rt.agent_id();
    let listeners: Vec<(usize, u64)> = NET_SERVERS.with(|servers| {
        servers.borrow().iter().enumerate().filter_map(|(index, entry)| {
            let entry = entry.as_ref()?;
            if entry.agent_id != agent_id {
                return None;
            }
            let Value::Object(children) = rt.object_get(entry.server_object, "__cruft_cluster_rr_children") else {
                return None;
            };
            let mut found = false;
            let length = rt.array_length(children);
            for slot in 0..length {
                if matches!(rt.object_get(children, &slot.to_string()), Value::Object(owner) if owner == child) {
                    rt.object_set(children, slot.to_string(), Value::Undefined);
                    found = true;
                }
            }
            let live = (0..length).any(|slot| matches!(rt.object_get(children, &slot.to_string()), Value::Object(_)));
            (found && !live).then_some((index, entry.listener_handle))
        }).collect()
    });
    for (index, listener) in listeners {
        let _ = rusty_sockets::listener_stop_async(listener);
        remove_server_for_runtime(rt, index);
    }
}

fn next_cluster_tcp_worker(rt: &mut Runtime, server: ObjectRef) -> Option<ObjectRef> {
    let Value::Object(children) = rt.object_get(server, "__cruft_cluster_rr_children") else {
        return None;
    };
    let length = rt.array_length(children);
    if length == 0 {
        return None;
    }
    let cursor = match rt.object_get(server, "__cruft_cluster_rr_cursor") {
        Value::Number(cursor) if cursor >= 0.0 => cursor as usize,
        _ => 0,
    };
    for offset in 0..length {
        let index = (cursor + offset) % length;
        if let Value::Object(child) = rt.object_get(children, &index.to_string()) {
            let limit = match rt.object_get(child, "__cruft_cluster_tcp_max_connections") {
                Value::Number(limit) if limit.is_finite() && limit >= 0.0 => Some(limit as usize),
                _ => None,
            };
            let inflight = match rt.object_get(child, "__cruft_cluster_tcp_inflight_connections") {
                Value::Number(count) if count.is_finite() && count >= 0.0 => count as usize,
                _ => 0,
            };
            if matches!(rt.object_get(child, "connected"), Value::Boolean(true))
                && limit.is_none_or(|limit| inflight < limit)
            {
                rt.set_engine_sentinel(
                    child,
                    "__cruft_cluster_tcp_inflight_connections",
                    Value::Number((inflight + 1) as f64),
                );
                rt.set_engine_sentinel(
                    server,
                    "__cruft_cluster_rr_cursor",
                    Value::Number(((index + 1) % length) as f64),
                );
                return Some(child);
            }
        }
    }
    None
}

pub(crate) fn complete_cluster_tcp_connection(rt: &mut Runtime, child: ObjectRef) {
    let inflight = match rt.object_get(child, "__cruft_cluster_tcp_inflight_connections") {
        Value::Number(count) if count.is_finite() && count > 0.0 => count as usize,
        _ => return,
    };
    rt.set_engine_sentinel(
        child,
        "__cruft_cluster_tcp_inflight_connections",
        Value::Number(inflight.saturating_sub(1) as f64),
    );
}

pub(crate) fn deliver_cluster_tcp_connection(
    rt: &mut Runtime,
    process: ObjectRef,
    socket: ObjectRef,
) {
    let Value::Object(server) = rt.object_get(process, "__cruft_cluster_tcp_server") else {
        return;
    };
    rt.object_set(socket, "server".into(), Value::Object(server));
    let on_close = make_callable_rooted(
        rt,
        "net.clusterServer.connectionClose",
        vec![process],
        move |rt, _args| {
            let send = rt.object_get(process, "send");
            if rt.is_callable(&send) {
                let control = new_object(rt);
                rt.object_set(
                    control,
                    "__cruft_cluster_control".into(),
                    js_string("tcp-connection-close"),
                );
                let _ =
                    rt.call_function(send, Value::Object(process), vec![Value::Object(control)]);
            }
            Ok(Value::Undefined)
        },
    );
    let once = rt.object_get(socket, "once");
    if rt.is_callable(&once) {
        let _ = rt.call_function(
            once,
            Value::Object(socket),
            vec![js_string("close"), Value::Object(on_close)],
        );
    }
    if let Value::Object(client_handle) = rt.object_get(socket, "_handle") {
        rt.set_engine_sentinel(client_handle, "__net_socket_owner", Value::Object(socket));

        let message = new_object(rt);
        rt.object_set(message, "act".into(), js_string("newconn"));
        crate::process::emit_process_event(
            rt,
            "internalMessage",
            vec![Value::Object(message), Value::Object(client_handle)],
        );
        if !matches!(rt.object_get(server, "listening"), Value::Boolean(true)) {
            let close = rt.object_get(client_handle, "close");
            if rt.is_callable(&close) {
                let _ = rt.call_function(close, Value::Object(client_handle), Vec::new());
            }
            return;
        }
        if let Value::Object(server_handle) = rt.object_get(server, "_handle") {
            let onconnection = rt.object_get(server_handle, "onconnection");
            if rt.is_callable(&onconnection) {
                let _ = rt.call_function(
                    onconnection,
                    Value::Object(server_handle),
                    vec![Value::Null, Value::Object(client_handle)],
                );
            }
        }
    }
}

pub(crate) fn net_has_listener(rt: &Runtime, obj: ObjectRef, event: &str) -> bool {
    let Value::Object(registry) = rt.object_get(obj, NET_LISTENERS_SLOT) else {
        return false;
    };
    match rt.object_get(registry, event) {
        Value::Object(arr)
            if matches!(
                rt.obj(arr).internal_kind,
                rusty_js_runtime::value::InternalKind::Array
            ) =>
        {
            let length = match rt.object_get(arr, "length") {
                Value::Number(length) if length.is_finite() && length >= 0.0 => length as usize,
                _ => 0,
            };
            (0..length)
                .any(|index| emitter_unwrap(rt, &rt.object_get(arr, &index.to_string())).is_some())
        }
        value => emitter_unwrap(rt, &value).is_some(),
    }
}

fn string_arg(rt: &Runtime, args: &[Value], i: usize) -> String {
    match args.get(i) {
        Some(Value::String(s)) => s.as_str().to_string(),
        Some(v) => rusty_js_runtime::abstract_ops::to_string(v)
            .as_str()
            .to_string(),
        None => String::new(),
    }
}

pub(crate) fn net_buffer_from_bytes(rt: &mut Runtime, bytes: &[u8]) -> Value {
    crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
}

fn value_to_bytes(rt: &Runtime, v: &Value, encoding: Option<&str>) -> Vec<u8> {
    match v {
        Value::String(s) => match encoding.map(|encoding| encoding.to_ascii_lowercase()) {
            Some(encoding) if matches!(encoding.as_str(), "latin1" | "binary" | "ascii") => s
                .as_str()
                .chars()
                .map(|character| character as u32 as u8)
                .collect(),
            _ => s.as_str().as_bytes().to_vec(),
        },
        Value::Object(id) => {

            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return bytes;
            }
            let len = match rt.object_get(*id, "length") {
                Value::Number(n) if n >= 0.0 => n as usize,
                _ => 0,
            };
            (0..len)
                .map(|i| match rt.object_get(*id, &i.to_string()) {
                    Value::Number(n) => n as i64 as u8,
                    _ => 0,
                })
                .collect()
        }
        _ if encoding.is_some() => rusty_js_runtime::abstract_ops::to_string(v)
            .as_str()
            .as_bytes()
            .to_vec(),
        _ => Vec::new(),
    }
}

fn socket_write_bytes(
    rt: &mut Runtime,
    value: &Value,
    encoding: Option<&str>,
) -> Result<Vec<u8>, RuntimeError> {
    match value {
        Value::Null => Err(net_error(
            rt,
            "TypeError",
            "ERR_STREAM_NULL_VALUES",
            "May not write null values to stream",
        )),
        Value::String(_) => Ok(value_to_bytes(rt, value, encoding)),
        Value::Object(id) if rt.typed_array_views.contains_key(id) => {
            Ok(value_to_bytes(rt, value, encoding))
        }
        _ => Err(invalid_arg_type(
            rt,
            "The \"chunk\" argument must be of type string or an instance of Buffer, TypedArray, or DataView",
        )),
    }
}

fn emit_socket_close(rt: &mut Runtime, sock: ObjectRef) {
    if let Err(error) = emit_socket_close_result(rt, sock) {
        if matches!(error, RuntimeError::Thrown(_)) {
            NET_LISTENER_THROW.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.is_none() {
                    *slot = Some(error);
                }
            });
        }
    }
}

pub(crate) fn emit_socket_close_result(
    rt: &mut Runtime,
    sock: ObjectRef,
) -> Result<(), RuntimeError> {

    if matches!(
        rt.object_get(sock, "__net_close_emitted"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    rt.object_set(sock, "__net_close_emitted".into(), Value::Boolean(true));
    invoke_private_http_transport(rt, sock, "close", Vec::new());
    let had_error = matches!(rt.object_get(sock, "__net_had_error"), Value::Boolean(true));
    let result = net_emit_result(rt, sock, "close", vec![Value::Boolean(had_error)]);
    rt.release_host_roots(&format!("net:socket-end-enforcer:{}", sock.0));
    crate::ipc::notify_socket_transfer_closed(rt, sock);
    result.map(|_| ())
}

fn release_socket_handle_projection(rt: &mut Runtime, socket: ObjectRef) {
    rt.object_set(socket, "_handle".into(), Value::Null);
}

pub(crate) fn invoke_private_http_transport(
    rt: &mut Runtime,
    socket: ObjectRef,
    event: &str,
    args: Vec<Value>,
) -> bool {
    let slot = match event {
        "data" => "__cruft_http_transport_private_data",
        "error" => "__cruft_http_transport_private_error",
        "close" => "__cruft_http_transport_private_close",
        _ => return false,
    };
    let listener = rt.object_get(socket, slot);
    if !rt.is_callable(&listener) {
        return false;
    }
    let _ = rt.call_function(listener, Value::Object(socket), args);
    true
}

pub(crate) fn net_error_object(rt: &mut Runtime, code: &str, message: &str) -> Value {

    let message_value = js_string(message);
    match rt.construct(rt.global_get("Error"), vec![message_value.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(error, "code".into(), js_string(code));
            Value::Object(error)
        }

        _ => {
            let o = new_object(rt);
            rt.object_set(o, "message".into(), message_value);
            rt.object_set(o, "code".into(), js_string(code));
            Value::Object(o)
        }
    }
}

fn net_abort_error(rt: &mut Runtime) -> Value {
    let message = js_string("The operation was aborted");
    match rt.construct(rt.global_get("Error"), vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(error, "name".into(), js_string("AbortError"));
            rt.object_set(error, "code".into(), js_string("ABORT_ERR"));
            Value::Object(error)
        }
        _ => message,
    }
}

fn schedule_socket_abort(rt: &mut Runtime, socket: ObjectRef) {
    if matches!(
        rt.object_get(socket, "__net_abort_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(socket, "__net_abort_scheduled", Value::Boolean(true));
    rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "net.socket.abort",
        vec![socket],
        move |rt| {
            rt.object_set(socket, "connecting".into(), Value::Boolean(false));
            rt.object_set(socket, "pending".into(), Value::Boolean(false));
            rt.object_set(socket, "readable".into(), Value::Boolean(false));
            rt.object_set(socket, "writable".into(), Value::Boolean(false));
            rt.object_set(socket, "__net_had_error".into(), Value::Boolean(true));
            if let Some(stream_id) = stream_id_of(rt, socket) {
                remove_socket_by_stream(rt, stream_id);
                let _ = rusty_sockets::handle_close(stream_id);
            }
            let error = net_abort_error(rt);
            net_emit(rt, socket, "error", vec![error]);
            emit_socket_close(rt, socket);
            Ok(())
        },
    );
}

fn install_socket_abort_signal(rt: &mut Runtime, socket: ObjectRef, signal: ObjectRef) {
    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
        schedule_socket_abort(rt, socket);
        return;
    }
    let abort_socket = socket;
    let on_abort = crate::register::make_callable_rooted(
        rt,
        "net.Socket.abort",
        vec![abort_socket],
        move |rt, _args| {
            schedule_socket_abort(rt, abort_socket);
            Ok(Value::Undefined)
        },
    );
    let add = rt.object_get(signal, "addEventListener");
    if rt.is_callable(&add) {
        let _ = rt.call_function(
            add,
            Value::Object(signal),
            vec![js_string("abort"), Value::Object(on_abort)],
        );
    }
}

fn socket_reject_terminal_write(
    rt: &mut Runtime,
    socket: ObjectRef,
    callback: Option<Value>,
    emit_error: bool,
) {
    let error = net_error_object(rt, "EPIPE", "This socket has been ended by the other party");
    let mut roots = vec![socket];
    if let Value::Object(error_object) = error {
        roots.push(error_object);
    }
    if let Some(Value::Object(callback_object)) = callback.as_ref() {
        roots.push(*callback_object);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "net.socket terminal write error",
        roots,
        move |rt| {
            if emit_error {
                net_emit(rt, socket, "error", vec![error.clone()]);
            }
            if let Some(callback) = callback {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Object(socket),
                    vec![error],
                    None,
                )?;
            }
            Ok(())
        },
    );
}

fn emit_lookup_success(rt: &mut Runtime, socket: ObjectRef, address: &str, hostname: &str) {
    let family = if Ipv6Addr::from_str(address).is_ok() {
        6.0
    } else {
        4.0
    };
    net_emit(
        rt,
        socket,
        "lookup",
        vec![
            Value::Null,
            js_string(address),
            Value::Number(family),
            js_string(hostname),
        ],
    );
}

pub(crate) fn net_listen_error_code(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    if lower.contains("address already in use") || lower.contains("addrinuse") {
        "EADDRINUSE"
    } else if lower.contains("cannot assign requested address")
        || lower.contains("address not available")
        || lower.contains("addrnotavail")
    {
        "EADDRNOTAVAIL"
    } else if lower.contains("permission denied") || lower.contains("access") {
        "EACCES"
    } else if lower.contains("shorter than")
        || lower.contains("invalid argument")
        || lower.contains("invalidinput")
    {

        "EINVAL"
    } else {
        "ERR_SERVER_LISTEN"
    }
}

pub(crate) fn net_listen_pipe_error(rt: &mut Runtime, code: &str, path: &str) -> Value {
    let (errno, detail) = net_listen_errno(code);
    let message = format!("listen {code}: {detail} {path}");
    let err = net_error_object(rt, code, &message);
    if let Value::Object(error) = err {
        rt.object_set(error, "errno".into(), Value::Number(errno));
        rt.object_set(error, "syscall".into(), js_string("listen"));
        rt.object_set(error, "address".into(), js_string(path));
    }
    err
}

fn net_listen_errno(code: &str) -> (f64, &'static str) {
    match code {
        "EADDRINUSE" => (-98.0, "address already in use"),
        "EADDRNOTAVAIL" => (-99.0, "address not available"),
        "EACCES" => (-13.0, "permission denied"),
        "EINVAL" => (-22.0, "invalid argument"),
        _ => (-4094.0, "unknown error"),
    }
}

pub(crate) fn net_listen_error(rt: &mut Runtime, code: &str, host: &str, port: u16) -> Value {
    let (errno, detail) = net_listen_errno(code);
    let endpoint = if host.contains(':') {
        format!("{host}:{port}")
    } else {
        format!("{host}:{port}")
    };
    let message = format!("listen {code}: {detail} {endpoint}");
    let err = net_error_object(rt, code, &message);
    if let Value::Object(error) = err {
        rt.object_set(error, "errno".into(), Value::Number(errno));
        rt.object_set(error, "syscall".into(), js_string("listen"));
        rt.object_set(error, "address".into(), js_string(host));
        rt.object_set(error, "port".into(), Value::Number(port as f64));
    }
    err
}

fn split_host_port(addr: &str) -> (String, u16) {
    match addr.rsplit_once(':') {
        Some((h, p)) => (
            h.strip_prefix('[')
                .and_then(|host| host.strip_suffix(']'))
                .unwrap_or(h)
                .to_string(),
            p.parse().unwrap_or(0),
        ),
        None => (addr.to_string(), 0),
    }
}

pub(crate) fn make_socket(rt: &mut Runtime, stream_id: u64, realm: usize) -> ObjectRef {
    let obj = new_object(rt);
    make_socket_into(rt, stream_id, realm, obj, true)
}

pub(crate) fn make_http_owned_socket(rt: &mut Runtime, stream_id: u64, realm: usize) -> ObjectRef {
    let obj = new_object(rt);
    let socket = make_socket_into(rt, stream_id, realm, obj, false);
    rt.set_engine_sentinel(socket, "__cruft_http_owned_socket", Value::Boolean(true));
    socket
}

pub(crate) fn make_protocol_owned_socket(
    rt: &mut Runtime,
    stream_id: u64,
    realm: usize,
) -> ObjectRef {
    let obj = new_object(rt);
    make_socket_into(rt, stream_id, realm, obj, false)
}

fn attach_socket_prototype(rt: &mut Runtime, socket: ObjectRef) {
    if let Value::Object(proto) = rt.global_get("__cruft_net_socket_proto") {
        let _ = rt.ordinary_set_prototype_of(socket, Some(proto));
    }
}

fn ensure_socket_handle(rt: &mut Runtime, socket: ObjectRef) {
    if !matches!(
        rt.object_get(socket, "_handle"),
        Value::Undefined | Value::Null
    ) {
        return;
    }
    let handle = new_object(rt);
    crate::node_stubs::install_tcp_wrap_handle_prototype(rt, handle);
    if let Value::Number(fd) = rt.object_get(socket, "__net_pending_fd") {
        rt.object_set(handle, "fd".into(), Value::Number(fd));
    }
    rt.object_set(socket, "_handle".into(), Value::Object(handle));
}

fn install_socket_unref_timer(rt: &mut Runtime, socket: ObjectRef) {
    register_method(rt, socket, "_unrefTimer", |rt, _args| {
        let mut current = rt.current_this();
        while let Value::Object(socket) = current {
            if let Value::Object(timeout) = rt.object_get(socket, "__net_pending_timeout") {
                let refresh = rt.object_get(timeout, "refresh");
                if rt.is_callable(&refresh) {
                    let _ = rt.call_function(refresh, Value::Object(timeout), Vec::new());
                }
            }

            current = rt.object_get(socket, "_parent");
        }
        Ok(Value::Undefined)
    });
}

fn install_socket_high_water_marks(
    rt: &mut Runtime,
    socket: ObjectRef,
    options: Option<ObjectRef>,
) {
    const DEFAULT_HIGH_WATER_MARK: f64 = 65536.0;
    let option_number = |rt: &mut Runtime, key: &str| -> Option<f64> {
        let options = options?;
        match rt.object_get(options, key) {
            Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n.floor()),
            _ => None,
        }
    };
    let shared = option_number(rt, "highWaterMark");
    for (key, specific) in [
        ("writableHighWaterMark", "writableHighWaterMark"),
        ("readableHighWaterMark", "readableHighWaterMark"),
    ] {
        if !matches!(rt.object_get(socket, key), Value::Undefined) && options.is_none() {
            continue;
        }
        let value = option_number(rt, specific)
            .or(shared)
            .unwrap_or(DEFAULT_HIGH_WATER_MARK);
        rt.object_set(socket, key.into(), Value::Number(value));
    }
    for key in ["writableObjectMode", "readableObjectMode"] {
        if matches!(rt.object_get(socket, key), Value::Undefined) {
            rt.object_set(socket, key.into(), Value::Boolean(false));
        }
    }
}

fn make_socket_into(
    rt: &mut Runtime,
    stream_id: u64,
    realm: usize,
    obj: ObjectRef,
    register_poll: bool,
) -> ObjectRef {
    install_emitter(rt, obj);
    attach_socket_prototype(rt, obj);
    install_socket_unref_timer(rt, obj);
    install_socket_high_water_marks(rt, obj, None);
    rt.set_engine_sentinel(obj, "__cruft_net_socket", Value::Boolean(true));
    set_timeout_handle_projection(rt, obj, None);
    rt.object_set(
        obj,
        "readyState".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("open"))),
    );
    rt.object_set(obj, "readable".into(), Value::Boolean(true));
    rt.object_set(obj, "writable".into(), Value::Boolean(true));

    rt.object_set(obj, "__net_close_emitted".into(), Value::Undefined);
    rt.object_set(obj, "__net_had_error".into(), Value::Undefined);
    if matches!(rt.object_get(obj, "__net_refed"), Value::Undefined) {
        rt.object_set(obj, "__net_refed".into(), Value::Boolean(true));
    }
    if matches!(rt.object_get(obj, "bytesRead"), Value::Undefined) {
        rt.object_set(obj, "bytesRead".into(), Value::Number(0.0));
    }
    if matches!(rt.object_get(obj, "bytesWritten"), Value::Undefined) {
        rt.object_set(obj, "bytesWritten".into(), Value::Number(0.0));
    }
    if matches!(rt.object_get(obj, "highWaterMark"), Value::Undefined) {
        rt.object_set(obj, "highWaterMark".into(), Value::Number(16.0 * 1024.0));
    }
    if matches!(rt.object_get(obj, "bufferSize"), Value::Undefined) {
        rt.object_set(obj, "bufferSize".into(), Value::Number(0.0));
    }
    if matches!(rt.object_get(obj, "writableLength"), Value::Undefined) {
        rt.object_set(obj, "writableLength".into(), Value::Number(0.0));
    }

    let readable_state = rt.alloc_object(Object::new_ordinary());
    rt.object_set(readable_state, "endEmitted".into(), Value::Boolean(false));
    rt.object_set(readable_state, "length".into(), Value::Number(0.0));
    rt.object_set(obj, "_readableState".into(), Value::Object(readable_state));
    let writable_state = rt.alloc_object(Object::new_ordinary());
    rt.object_set(writable_state, "ended".into(), Value::Boolean(false));
    rt.object_set(writable_state, "finished".into(), Value::Boolean(false));
    rt.object_set(obj, "_writableState".into(), Value::Object(writable_state));
    ensure_socket_handle(rt, obj);
    if let Value::Object(handle) = rt.object_get(obj, "_handle") {
        let socket = obj;
        register_method(rt, handle, "close", move |rt, args| {
            if let Some(stream_id) = stream_id_of(rt, socket) {
                remove_socket_by_stream(rt, stream_id);
                let _ = rusty_sockets::handle_close(stream_id);
            }
            rt.object_set(socket, "__net_handle_closed".into(), Value::Boolean(true));

            if let Some(callback) = args.iter().find(|value| rt.is_callable(value)).cloned() {
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "net.socket.handle.close",
                    vec![socket],
                    move |rt| {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Object(socket),
                            Vec::new(),
                            None,
                        )?;
                        Ok(())
                    },
                );
            }
            Ok(Value::Undefined)
        });
    }
    register_method_internal(rt, obj, "setKeepAlive", move |rt, args| {
        let this = obj;
        let enable = args.first().cloned().unwrap_or(Value::Boolean(false));
        let delay = args.get(1).cloned().unwrap_or(Value::Undefined);
        rt.object_set(this, "__net_keepalive".into(), enable.clone());
        rt.object_set(this, "__net_keepalive_delay".into(), delay.clone());
        if let Value::Object(handle) = rt.object_get(this, "_handle") {
            let set_keep_alive = rt.object_get(handle, "setKeepAlive");
            if rt.is_callable(&set_keep_alive) {
                let _ =
                    rt.call_function(set_keep_alive, Value::Object(handle), vec![enable, delay]);
            }
        }
        Ok(Value::Object(this))
    });

    let is_pipe = rusty_sockets::stream_is_unix(stream_id);
    rt.set_engine_sentinel(obj, "__net_is_pipe", Value::Boolean(is_pipe));
    if is_pipe {
        for key in [
            "remoteAddress",
            "remotePort",
            "remoteFamily",
            "localAddress",
            "localPort",
            "localFamily",
        ] {
            rt.object_set(obj, key.into(), Value::Undefined);
        }
    }
    if let Ok(peer) = rusty_sockets::stream_peer_addr(stream_id)
        .map_err(|_| ())
        .and_then(|p| if is_pipe { Err(()) } else { Ok(p) })
    {
        let (h, p) = split_host_port(&peer);
        rt.object_set(
            obj,
            "remoteAddress".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(h))),
        );
        rt.object_set(obj, "remotePort".into(), Value::Number(p as f64));
        rt.object_set(
            obj,
            "remoteFamily".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("IPv4"))),
        );
    }
    if let Ok(local) = rusty_sockets::stream_local_addr(stream_id)
        .map_err(|_| ())
        .and_then(|l| if is_pipe { Err(()) } else { Ok(l) })
    {
        let (h, p) = split_host_port(&local);
        let family = if h.contains(':') { "IPv6" } else { "IPv4" };
        rt.object_set(
            obj,
            "localAddress".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(h))),
        );
        rt.object_set(obj, "localPort".into(), Value::Number(p as f64));
        rt.object_set(
            obj,
            "localFamily".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(family))),
        );
    }
    rt.set_engine_sentinel(obj, "__net_stream_id", Value::Number(stream_id as f64));

    rt.object_set(obj, "__net_close_emitted".into(), Value::Undefined);
    rt.object_set(obj, "__net_had_error".into(), Value::Undefined);

    rt.object_set(obj, "connecting".into(), Value::Boolean(false));
    rt.object_set(obj, "pending".into(), Value::Boolean(false));
    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));

    register_method(rt, obj, "address", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if matches!(rt.object_get(this, "__net_is_pipe"), Value::Boolean(true)) {
            return Ok(Value::Object(new_object(rt)));
        }
        let addr = rt.object_get(this, "localAddress");
        let port = rt.object_get(this, "localPort");
        let family = match &addr {
            Value::String(s) if s.as_str().contains(':') => "IPv6",
            _ => "IPv4",
        };
        let o = new_object(rt);
        rt.object_set(o, "address".into(), addr);
        rt.object_set(
            o,
            "family".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(family))),
        );
        rt.object_set(o, "port".into(), port);
        Ok(Value::Object(o))
    });

    register_method(rt, obj, "write", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        if matches!(
            rt.object_get(this, "__h2_compat_proxy_socket"),
            Value::Boolean(true)
        ) {
            return Err(h2_proxy_socket_manipulation_error(rt));
        }
        if matches!(
            rt.object_get(this, "__net_handle_closed"),
            Value::Boolean(true)
        ) {
            let detached = matches!(
                rt.object_get(this, "_handle"),
                Value::Null | Value::Undefined
            );
            let message = if detached {
                "Socket is closed"
            } else {
                "write EBADF"
            };
            let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
                .map(Value::Object)
                .unwrap_or_else(|| net_error_object(rt, "ERR_SOCKET_CLOSED", message));
            if detached {
                if let Value::Object(error_object) = &error {
                    rt.object_set(*error_object, "code".into(), js_string("ERR_SOCKET_CLOSED"));
                }
            }
            net_emit(rt, this, "error", vec![error]);
            return Ok(Value::Boolean(false));
        }
        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
            if let Some(callback) = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned()
            {
                let error = net_error_object(
                    rt,
                    "ERR_STREAM_DESTROYED",
                    "Cannot call write after a stream was destroyed",
                );
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Undefined,
                    vec![error],
                    None,
                )?;
            }
            return Ok(Value::Boolean(false));
        }
        if matches!(
            rt.object_get(this, "__net_peer_ended"),
            Value::Boolean(true)
        ) && !matches!(rt.object_get(this, "allowHalfOpen"), Value::Boolean(true))
        {
            let callback = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();
            socket_reject_terminal_write(
                rt,
                this,
                callback,
                matches!(rt.object_get(this, "__net_local_end"), Value::Boolean(true)),
            );
            return Ok(Value::Boolean(false));
        }
        let sid = stream_id_of(rt, this);
        let enc = match args.get(1) {
            Some(Value::String(encoding)) => Some(encoding.as_str().to_string()),
            _ => encoding_of(rt, this),
        };
        let bytes = match args.first() {
            Some(v) => socket_write_bytes(rt, v, enc.as_deref())?,
            None => Vec::new(),
        };
        if let Some(sid) = sid {
            if matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {
                let _ = rusty_sockets::stream_write_all(sid, &bytes);
            } else {
                socket_enqueue_write(rt, sid, bytes, this);
                socket_mark_activity(rt, sid);
            }
        } else if let Some(value) = args.first() {
            let callback = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();
            append_pending_write(rt, this, value.clone(), callback);
        }

        if sid.is_some() {
            if let Some(cb) = args.iter().rev().find(|v| rt.is_callable(v)).cloned() {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    Vec::new(),
                    None,
                )?;
            }
        }
        Ok(Value::Boolean(
            num_prop(rt, this, "bufferSize") < num_prop(rt, this, "highWaterMark"),
        ))
    });
    register_method(rt, obj, "end", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let sid = stream_id_of(rt, this);
        let enc = match args.get(1) {
            Some(Value::String(encoding)) => Some(encoding.as_str().to_string()),
            _ => encoding_of(rt, this),
        };
        if let Some(v) = args.first() {
            if !rt.is_callable(v) {
                let bytes = socket_write_bytes(rt, v, enc.as_deref())?;
                if let Some(sid) = sid {
                    if matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {
                        let _ = rusty_sockets::stream_write_all(sid, &bytes);
                    } else {
                        socket_enqueue_write(rt, sid, bytes, this);
                    }
                }
            }
        }

        let mut finish_deferred = false;
        if let Some(sid) = sid {
            if matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {
                let _ = rusty_sockets::stream_shutdown_write(sid);
                let _ = rusty_sockets::handle_close(sid);
                rt.set_engine_sentinel(this, "__net_stream_id", Value::Undefined);
            } else {
                let agent_id = rt.agent_id();
                finish_deferred = NET_SOCKETS.with(|v| {
                    for entry in v.borrow_mut().iter_mut().flatten() {
                        if entry.agent_id == agent_id && entry.stream_id == sid {
                            entry.finish_after_drain = true;
                            return true;
                        }
                    }
                    let _ = rusty_sockets::stream_shutdown_write(sid);
                    false
                });
            }
        }
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "__net_local_end".into(), Value::Boolean(true));
            rt.object_set(this, "writable".into(), Value::Boolean(false));
            if let Value::Object(ws) = rt.object_get(this, "_writableState") {
                rt.object_set(ws, "ended".into(), Value::Boolean(true));
                rt.object_set(ws, "finished".into(), Value::Boolean(true));
            }
        }
        if sid.is_none() {
            net_emit(rt, this, "finish", Vec::new());
        }
        if let Some(callback) = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned()
        {

            let once = rt.object_get(this, "once");
            if finish_deferred && rt.is_callable(&once) {
                rt.call_function(
                    once,
                    Value::Object(this),
                    vec![js_string("finish"), callback],
                )?;
            } else {
                let set_immediate = rt.global_get("setImmediate");
                if rt.is_callable(&set_immediate) {
                    let socket = this;
                    let deferred = make_callable(rt, "net end callback", move |rt, _args| {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback.clone(),
                            Value::Object(socket),
                            Vec::new(),
                            None,
                        )?;
                        Ok(Value::Undefined)
                    });
                    rt.call_function(
                        set_immediate,
                        Value::Undefined,
                        vec![Value::Object(deferred)],
                    )?;
                } else {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                }
            }
        }
        Ok(Value::Undefined)
    });
    register_method(rt, obj, "destroy", |rt, a| {
        if let Value::Object(this) = rt.current_this() {
            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                return Ok(rt.current_this());
            }
            if matches!(
                rt.object_get(this, "__h2_compat_proxy_socket"),
                Value::Boolean(true)
            ) {

                if let Some(stream_id) = stream_id_of(rt, this) {
                    remove_socket_by_stream(rt, stream_id);
                }
                rt.object_set(
                    this,
                    "readyState".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
                );
                rt.object_set(this, "readable".into(), Value::Boolean(false));
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                rt.object_set(this, "destroyed".into(), Value::Boolean(true));
                if let Value::Object(state) = rt.object_get(this, "_readableState") {
                    rt.object_set(state, "endEmitted".into(), Value::Boolean(true));
                    rt.object_set(state, "length".into(), Value::Number(0.0));
                }
                if let Value::Object(state) = rt.object_get(this, "_writableState") {
                    rt.object_set(state, "ended".into(), Value::Boolean(true));
                    rt.object_set(state, "finished".into(), Value::Boolean(true));
                }

                crate::http2_client::destroy_compat_proxy_socket(rt, this)?;
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "http2.compat.socket.destroy.close",
                    vec![this],
                    move |rt| {
                        emit_socket_close(rt, this);
                        Ok(())
                    },
                );
                return Ok(Value::Object(this));
            }

            let destroy_error = match a.first() {
                Some(v @ Value::Object(_)) => Some(v.clone()),
                _ => None,
            };
            if destroy_error.is_some() {
                rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
            }

            if !matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {
                if let Some(sid) = stream_id_of(rt, this) {

                    remove_socket_by_stream(rt, sid);

                    if matches!(
                        rt.object_get(this, "__cruft_http_owned_socket"),
                        Value::Boolean(true)
                    ) {
                        let _ = rusty_sockets::stream_shutdown_both(sid);
                    } else {
                        let _ = rusty_sockets::stream_shutdown_write(sid);
                    }
                    let _ = rusty_sockets::handle_close(sid);
                }
            }
            rt.object_set(
                this,
                "readyState".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
            );
            rt.object_set(this, "readable".into(), Value::Boolean(false));
            rt.object_set(this, "writable".into(), Value::Boolean(false));
            rt.object_set(this, "destroyed".into(), Value::Boolean(true));
            if let Value::Object(rs) = rt.object_get(this, "_readableState") {
                rt.object_set(rs, "endEmitted".into(), Value::Boolean(true));
                rt.object_set(rs, "length".into(), Value::Number(0.0));
            }
            if let Value::Object(ws) = rt.object_get(this, "_writableState") {
                rt.object_set(ws, "ended".into(), Value::Boolean(true));
                rt.object_set(ws, "finished".into(), Value::Boolean(true));
            }
            if let Some(err) = destroy_error {
                net_emit(rt, this, "error", vec![err]);
            }
            if matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {

                let close = make_callable(rt, "net.tlsTransferred.close", move |rt, _args| {
                    let close_now =
                        make_callable(rt, "net.tlsTransferred.closeNow", move |rt, _args| {
                            emit_socket_close(rt, this);
                            Ok(Value::Undefined)
                        });
                    let immediate = rt.global_get("setImmediate");
                    let _ = rt.call_function(
                        immediate,
                        Value::Undefined,
                        vec![Value::Object(close_now)],
                    );
                    Ok(Value::Undefined)
                });
                let immediate = rt.global_get("setImmediate");
                let _ = rt.call_function(immediate, Value::Undefined, vec![Value::Object(close)]);
            } else {

                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "net.socket.destroy.close",
                    vec![this],
                    move |rt| emit_socket_close_result(rt, this),
                );
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "resetAndDestroy", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                return Ok(rt.current_this());
            }
            if let Some(sid) = stream_id_of(rt, this) {
                remove_socket_by_stream(rt, sid);
                reset_stream(sid);
            }
            rt.object_set(this, "readable".into(), Value::Boolean(false));
            rt.object_set(this, "writable".into(), Value::Boolean(false));
            rt.object_set(this, "destroyed".into(), Value::Boolean(true));
            rt.object_set(
                this,
                "readyState".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
            );
            emit_socket_close(rt, this);
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "setEncoding", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            let enc = string_arg(rt, args, 0);
            rt.set_engine_sentinel(
                this,
                "__net_encoding",
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(enc))),
            );
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "setTimeout", |rt, args| {

        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(rt.current_this()),
        };
        let ms = match args.first() {
            Some(Value::Number(n)) => *n as u64,
            _ => 0,
        };
        rt.object_set(this, "timeout".into(), Value::Number(ms as f64));
        if let Some(sid) = stream_id_of(rt, this) {
            socket_set_timeout(rt, sid, ms);
            set_timeout_handle_projection(rt, this, (ms > 0).then_some(ms));
            if matches!(
                rt.object_get(this, "__cruft_http_owned_socket"),
                Value::Boolean(true)
            ) {
                crate::http::set_http_owned_socket_timeout(rt, sid, this, ms);
            }
        }
        if let Some(cb) = args.iter().skip(1).find(|v| rt.is_callable(v)).cloned() {
            if let Value::Object(callback) = cb {
                if let Some(policy) = rt.active_compartment_continuation_policy() {
                    rt.register_compartment_continuation_policy(callback, policy);
                }
            }

            let registry = match rt.object_get(this, NET_LISTENERS_SLOT) {
                Value::Object(registry) => registry,
                _ => {
                    let registry = rt.alloc_object(Object::new_ordinary());
                    rt.object_set(this, "_events".into(), Value::Object(registry));
                    rt.set_engine_sentinel(this, NET_LISTENERS_SLOT, Value::Object(registry));
                    rt.object_set(this, "_eventsCount".into(), Value::Number(0.0));
                    registry
                }
            };
            let arr = match rt.object_get(registry, "timeout") {
                Value::Object(a) => a,
                _ => {
                    let a = rt.alloc_object(Object::new_array());
                    rt.object_set(a, "length".into(), Value::Number(0.0));
                    rt.object_set(registry, "timeout".into(), Value::Object(a));
                    a
                }
            };
            let len = rt.array_length(arr);
            rt.object_set(arr, len.to_string(), cb);
            rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "read", |rt, _args| {

        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        if matches!(
            rt.object_get(this, "__h2_compat_proxy_socket"),
            Value::Boolean(true)
        ) {
            return Err(h2_proxy_socket_manipulation_error(rt));
        }

        let flowing = net_listener_count(rt, this, "data") > 0
            && !matches!(rt.object_get(this, "__net_paused"), Value::Boolean(true));
        if flowing {
            rt.object_set(this, "__net_pending_read".into(), Value::Undefined);
            return Ok(Value::Null);
        }
        match rt.object_get(this, "__net_pending_read") {
            Value::Object(chunk) => {
                rt.object_set(this, "__net_pending_read".into(), Value::Undefined);
                if let Value::Object(rs) = rt.object_get(this, "_readableState") {
                    rt.object_set(rs, "length".into(), Value::Number(0.0));
                }
                Ok(Value::Object(chunk))
            }
            _ => Ok(Value::Null),
        }
    });
    register_method(rt, obj, "unshift", |rt, args| {

        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let Some(chunk) = args.first().cloned() else {
            return Ok(Value::Object(this));
        };
        if matches!(chunk, Value::Null) {
            return Ok(Value::Object(this));
        }
        let length = match &chunk {
            Value::Object(value) => rt
                .typed_array_view_bytes(*value)
                .map(|bytes| bytes.len() as f64)
                .unwrap_or(0.0),
            Value::String(value) => value.as_str().len() as f64,
            _ => 0.0,
        };
        rt.object_set(this, "__net_pending_read".into(), chunk.clone());
        if let Value::Object(rs) = rt.object_get(this, "_readableState") {
            rt.object_set(rs, "length".into(), Value::Number(length));
        }
        net_emit(rt, this, "readable", Vec::new());
        net_emit(rt, this, "data", vec![chunk]);
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "push", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let Some(chunk) = args.first().cloned() else {
            return Ok(Value::Boolean(false));
        };
        if matches!(chunk, Value::Null) {
            rt.object_set(this, "readable".into(), Value::Boolean(false));
            if let Value::Object(state) = rt.object_get(this, "_readableState") {
                rt.object_set(state, "endEmitted".into(), Value::Boolean(true));
            }
            net_emit(rt, this, "end", Vec::new());
            return Ok(Value::Boolean(false));
        }
        let bytes = match &chunk {
            Value::Object(value) => rt
                .typed_array_view_bytes(*value)
                .map(|bytes| bytes.to_vec()),
            Value::String(value) => Some(value.as_str().as_bytes().to_vec()),
            _ => None,
        };
        if matches!(
            rt.object_get(this, "__cruft_http_owned_socket"),
            Value::Boolean(true)
        ) {
            if let (Some(stream_id), Some(bytes)) = (stream_id_of(rt, this), bytes.as_ref()) {
                crate::http::inject_http_owned_socket_data(rt, stream_id, bytes.clone());
                return Ok(Value::Boolean(true));
            }
        }
        let length = bytes.as_ref().map_or(0.0, |bytes| bytes.len() as f64);
        rt.object_set(this, "__net_pending_read".into(), chunk.clone());
        if let Value::Object(state) = rt.object_get(this, "_readableState") {
            rt.object_set(state, "length".into(), Value::Number(length));
        }
        net_emit(rt, this, "readable", Vec::new());
        net_emit(rt, this, "data", vec![chunk]);
        Ok(Value::Boolean(true))
    });
    for noop in ["pause", "resume", "cork", "uncork", "ref", "unref"] {
        register_method(rt, obj, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, obj, "setNoDelay", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            other => return Ok(other),
        };
        let enable = args.first().cloned().unwrap_or(Value::Boolean(true));
        let already_installed = rt.object_get(this, "__net_nodelay") == enable;
        rt.object_set(this, "__net_nodelay".into(), enable.clone());
        if !already_installed {
            if let Value::Object(handle) = rt.object_get(this, "_handle") {
                let method = rt.object_get(handle, "setNoDelay");
                if rt.is_callable(&method) {
                    let _ = rt.call_function(method, Value::Object(handle), vec![enable]);
                }
            }
        }
        Ok(Value::Object(this))
    });

    register_method(rt, obj, "setKeepAlive", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            other => return Ok(other),
        };
        let enable = args.first().cloned().unwrap_or(Value::Boolean(false));
        let delay = args.get(1).cloned().unwrap_or(Value::Undefined);
        let already_installed = rt.object_get(this, "__net_keepalive") == enable
            && rt.object_get(this, "__net_keepalive_delay") == delay;
        rt.object_set(this, "__net_keepalive".into(), enable.clone());
        rt.object_set(this, "__net_keepalive_delay".into(), delay.clone());
        if !already_installed {
            if let Value::Object(handle) = rt.object_get(this, "_handle") {
                let method = rt.object_get(handle, "setKeepAlive");
                if rt.is_callable(&method) {
                    let _ = rt.call_function(method, Value::Object(handle), vec![enable, delay]);
                }
            }
        }
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "pause", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            if matches!(
                rt.object_get(this, "__h2_compat_proxy_socket"),
                Value::Boolean(true)
            ) {
                return Err(h2_proxy_socket_manipulation_error(rt));
            }
            rt.object_set(this, "__net_paused".into(), Value::Boolean(true));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "resume", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            if matches!(
                rt.object_get(this, "__h2_compat_proxy_socket"),
                Value::Boolean(true)
            ) {
                return Err(h2_proxy_socket_manipulation_error(rt));
            }
            rt.object_set(this, "__net_paused".into(), Value::Boolean(false));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "ref", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "__net_refed".into(), Value::Boolean(true));
            socket_set_refed(rt, this, true);
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "unref", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "__net_refed".into(), Value::Boolean(false));
            socket_set_refed(rt, this, false);
        }
        Ok(rt.current_this())
    });

    if register_poll {
        let _socket_idx = put_socket(ActiveNetSocket {
            agent_id: rt.agent_id(),
            stream_id,
            realm,
            continuation_policy: rt.active_compartment_continuation_policy(),
            socket_object: obj,
            encoding: None,
            timeout_ms: None,
            last_activity: std::time::Instant::now(),
            timeout_fired: false,
            write_queue: VecDeque::new(),
            finish_after_drain: false,
            refed: !matches!(rt.object_get(obj, "__net_refed"), Value::Boolean(false)),
            eof_seen: false,
        });
    }

    if let Value::Number(ms) = rt.object_get(obj, "timeout") {
        if ms.is_finite() && ms >= 0.0 {
            socket_set_timeout(rt, stream_id, ms as u64);
            set_timeout_handle_projection(rt, obj, (ms > 0.0).then_some(ms as u64));
        }
    }

    crate::stream::install_async_iterator(rt, obj);
    let pending_callbacks = flush_pending_writes(rt, obj, stream_id);
    if matches!(
        rt.object_get(obj, "__net_pending_end"),
        Value::Boolean(true)
    ) {
        let agent_id = rt.agent_id();
        NET_SOCKETS.with(|sockets| {
            for entry in sockets.borrow_mut().iter_mut().flatten() {
                if entry.agent_id == agent_id && entry.stream_id == stream_id {
                    entry.finish_after_drain = true;
                    break;
                }
            }
        });
        rt.object_set(obj, "__net_pending_end".into(), Value::Undefined);
    }
    for callback in pending_callbacks {
        let mut roots = vec![obj];
        if let Value::Object(callback_obj) = callback {
            roots.push(callback_obj);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "net.socket pending write callback",
            roots,
            move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Object(obj),
                    Vec::new(),
                    None,
                )?;
                Ok(())
            },
        );
    }
    obj
}

fn socket_call_handle_liveness(rt: &mut Runtime, socket: ObjectRef, method_name: &str) {
    if let Value::Object(handle) = rt.object_get(socket, "_handle") {
        let method = rt.object_get(handle, method_name);
        let _ = rt.call_function(method, Value::Object(handle), Vec::new());
    }
}

fn install_server_handle_liveness(rt: &mut Runtime, handle: ObjectRef, server: ObjectRef) {
    register_method(rt, handle, "hasRef", move |rt, _args| {
        Ok(Value::Boolean(
            !matches!(rt.object_get(server, "__net_refed"), Value::Boolean(false))
                && matches!(rt.object_get(server, "listening"), Value::Boolean(true)),
        ))
    });
    register_method(rt, handle, "ref", move |rt, _args| {
        let method = rt.object_get(server, "ref");
        if rt.is_callable(&method) {
            let _ = rt.call_function(method, Value::Object(server), Vec::new());
        }
        Ok(Value::Object(server))
    });
    register_method(rt, handle, "unref", move |rt, _args| {
        let method = rt.object_get(server, "unref");
        if rt.is_callable(&method) {
            let _ = rt.call_function(method, Value::Object(server), Vec::new());
        }
        Ok(Value::Object(server))
    });
    register_method(rt, handle, "close", move |rt, args| {
        rt.object_set(server, "__net_refed".into(), Value::Boolean(false));
        server_set_refed(rt, server, false);
        let method = rt.object_get(server, "close");
        if rt.is_callable(&method) {
            rt.call_function(method, Value::Object(server), args.to_vec())?;
        }
        Ok(Value::Undefined)
    });
}

fn enqueue_unix_connect_error(
    rt: &mut Runtime,
    socket: ObjectRef,
    path: String,
    error_code: &'static str,
) {
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "net.unix connect error",
        vec![socket],
        move |rt| {
            rt.object_set(
                socket,
                "readyState".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
            );
            rt.object_set(socket, "connecting".into(), Value::Boolean(false));
            let err = net_error_object(rt, error_code, &format!("connect {error_code} {path}"));
            rt.object_set(socket, "__net_had_error".into(), Value::Boolean(true));
            net_emit(rt, socket, "error", vec![err]);
            Ok(())
        },
    );
}

fn make_pending_unix_socket(rt: &mut Runtime, path: String, error_code: &'static str) -> ObjectRef {
    let obj = new_object(rt);
    install_emitter(rt, obj);
    attach_socket_prototype(rt, obj);
    rt.set_engine_sentinel(obj, "__cruft_net_socket", Value::Boolean(true));
    rt.object_set(
        obj,
        "readyState".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("opening"))),
    );
    rt.object_set(obj, "connecting".into(), Value::Boolean(true));
    rt.object_set(obj, "bytesRead".into(), Value::Number(0.0));
    rt.object_set(obj, "bytesWritten".into(), Value::Number(0.0));
    rt.object_set(
        obj,
        "path".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            path.clone(),
        ))),
    );
    for noop in [
        "write",
        "end",
        "pause",
        "resume",
        "setNoDelay",
        "setKeepAlive",
        "ref",
        "unref",
    ] {
        register_method(rt, obj, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, obj, "destroy", |rt, a| {
        if let Value::Object(this) = rt.current_this() {
            let destroy_error = match a.first() {
                Some(v @ Value::Object(_)) => Some(v.clone()),
                _ => None,
            };
            if destroy_error.is_some() {
                rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
            }
            rt.object_set(
                this,
                "readyState".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
            );
            rt.object_set(this, "connecting".into(), Value::Boolean(false));
            if let Some(err) = destroy_error {
                net_emit(rt, this, "error", vec![err]);
            }
            emit_socket_close(rt, this);
        }
        Ok(rt.current_this())
    });
    enqueue_unix_connect_error(rt, obj, path, error_code);
    obj
}

fn unix_connect_error_code(error: &str) -> &'static str {

    if error.contains("os error 2") || error.contains("No such file") {
        "ENOENT"
    } else if error.contains("os error 13") || error.contains("Permission denied") {
        "EACCES"
    } else if error.contains("os error 88") || error.contains("Socket operation on non-socket") {
        "ENOTSOCK"
    } else if error.contains("os error 111") || error.contains("Connection refused") {
        "ECONNREFUSED"
    } else if error.contains("shorter than")
        || error.contains("os error 22")
        || error.contains("InvalidInput")
        || error.contains("Invalid argument")
    {

        "EINVAL"
    } else {
        "ECONNREFUSED"
    }
}

fn stream_id_of(rt: &Runtime, obj: ObjectRef) -> Option<u64> {
    match rt.object_get(obj, "__net_stream_id") {
        Value::Number(n) => Some(n as u64),
        _ => None,
    }
}

#[cfg(unix)]
pub(crate) fn detach_socket_for_ipc_transfer(
    rt: &mut Runtime,
    socket: ObjectRef,
) -> Result<std::os::fd::RawFd, String> {
    let stream_id =
        stream_id_of(rt, socket).ok_or_else(|| "net socket has no connected stream".to_string())?;
    let raw_fd = rusty_sockets::stream_raw_fd(stream_id).map_err(|error| error.to_string())?;
    let duplicate = unsafe { libc::dup(raw_fd) };
    if duplicate < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let removed_from_net = !remove_socket_by_stream(rt, stream_id).is_empty();

    let owned_by_http = matches!(
        rt.object_get(socket, "__cruft_http_owned_socket"),
        Value::Boolean(true)
    );
    if !removed_from_net && !owned_by_http {
        unsafe { libc::close(duplicate) };
        return Err("net socket is not registered for this runtime".to_string());
    }
    let _ = rusty_sockets::handle_close(stream_id);
    rt.set_engine_sentinel(socket, "__net_stream_id", Value::Undefined);
    rt.set_engine_sentinel(socket, "__net_ipc_transferred", Value::Boolean(true));
    rt.object_set(socket, "readable".into(), Value::Boolean(false));
    rt.object_set(socket, "writable".into(), Value::Boolean(false));
    rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
    Ok(duplicate)
}

#[cfg(unix)]
pub(crate) fn duplicate_socket_for_ipc_transfer(
    rt: &Runtime,
    socket: ObjectRef,
) -> Result<std::os::fd::RawFd, String> {
    let stream_id =
        stream_id_of(rt, socket).ok_or_else(|| "net socket has no connected stream".to_string())?;
    let raw_fd = rusty_sockets::stream_raw_fd(stream_id).map_err(|error| error.to_string())?;
    let duplicate = unsafe { libc::dup(raw_fd) };
    if duplicate < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(duplicate)
}

#[cfg(unix)]
pub(crate) fn adopt_socket_for_ipc_transfer(
    rt: &mut Runtime,
    fd: std::os::fd::RawFd,
    realm: usize,
) -> Result<ObjectRef, String> {
    let stream_id =
        unsafe { rusty_sockets::stream_adopt_tcp_fd(fd) }.map_err(|error| error.to_string())?;
    Ok(make_socket(rt, stream_id, realm))
}

#[cfg(unix)]
pub(crate) fn adopt_unix_socket_for_fork_stdio(
    rt: &mut Runtime,
    fd: std::os::fd::RawFd,
    realm: usize,
) -> Result<ObjectRef, String> {
    let stream_id =
        unsafe { rusty_sockets::stream_adopt_unix_fd(fd) }.map_err(|error| error.to_string())?;
    Ok(make_socket(rt, stream_id, realm))
}

pub(crate) fn take_stream_for_tls(
    rt: &mut Runtime,
    socket: ObjectRef,
) -> Result<rusty_sockets::StreamClone, String> {
    if matches!(
        rt.object_get(socket, "__net_tls_taken"),
        Value::Boolean(true)
    ) {
        return Err("net socket transport already transferred".into());
    }
    let stream_id =
        stream_id_of(rt, socket).ok_or_else(|| "net socket has no connected stream".to_string())?;
    let stream = rusty_sockets::stream_clone_any(stream_id).map_err(|error| error.to_string())?;
    if remove_socket_by_stream(rt, stream_id).is_empty() {
        return Err("net socket is not registered for this runtime".into());
    }
    rt.set_engine_sentinel(socket, "__net_tls_taken", Value::Boolean(true));
    rt.object_set(socket, "readable".into(), Value::Boolean(false));
    rt.object_set(socket, "writable".into(), Value::Boolean(false));
    Ok(stream)
}

pub(crate) fn take_stream_id_for_tls_server(
    rt: &mut Runtime,
    socket: ObjectRef,
) -> Result<u64, String> {
    if matches!(
        rt.object_get(socket, "__net_tls_taken"),
        Value::Boolean(true)
    ) {
        return Err("net socket transport already transferred".into());
    }
    let stream_id =
        stream_id_of(rt, socket).ok_or_else(|| "net socket has no connected stream".to_string())?;
    if remove_socket_by_stream(rt, stream_id).is_empty() {
        return Err("net socket is not registered for this runtime".into());
    }
    rt.set_engine_sentinel(socket, "__net_tls_taken", Value::Boolean(true));
    rt.object_set(socket, "readable".into(), Value::Boolean(false));
    rt.object_set(socket, "writable".into(), Value::Boolean(false));
    Ok(stream_id)
}

fn encoding_of(rt: &Runtime, obj: ObjectRef) -> Option<String> {
    match rt.object_get(obj, "__net_encoding") {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}
fn num_prop(rt: &Runtime, obj: ObjectRef, key: &str) -> f64 {
    match rt.object_get(obj, key) {
        Value::Number(n) => n,
        _ => 0.0,
    }
}

fn make_server(
    rt: &mut Runtime,
    connection_listener: Value,
    allow_half_open: bool,
    block_list: Option<ObjectRef>,
    net_cap: caps::Net,
) -> ObjectRef {
    let obj = new_object(rt);
    install_emitter(rt, obj);

    rt.set_engine_sentinel(
        obj,
        "__cruft_startup_snapshot_unbound_net_server",
        Value::Boolean(true),
    );
    rt.object_set(obj, "__net_refed".into(), Value::Boolean(true));

    rt.object_set(obj, "_unref".into(), Value::Boolean(false));

    if let Some(Value::Object(sp)) = rt.engine_helpers.get("__host_net_server_proto").cloned() {
        if let Some(ee) = ee_proto(rt) {
            if !matches!(rt.obj(sp).proto, Some(p) if p == ee) {
                rt.set_object_prototype_internal(sp, Some(ee));
            }
        }
        let _ = rt.ordinary_set_prototype_of(obj, Some(sp));
    }
    rt.object_set(obj, "listening".into(), Value::Boolean(false));
    rt.object_set(obj, "allowHalfOpen".into(), Value::Boolean(allow_half_open));
    if let Some(block_list) = block_list {
        rt.set_engine_sentinel(obj, "__net_server_block_list", Value::Object(block_list));
    }
    if matches!(
        crate::events::node_namespace(rt),
        Value::Object(events) if matches!(rt.spec_get(&Value::Object(events), "captureRejections"), Ok(Value::Boolean(true)))
    ) {
        rt.set_engine_sentinel(obj, "__cruft_capture_rejections__", Value::Boolean(true));
    }
    if rt.is_callable(&connection_listener) {

        let registry = match rt.object_get(obj, NET_LISTENERS_SLOT) {
            Value::Object(id) => id,
            _ => {
                let bag = rt.alloc_object(Object::new_ordinary());
                rt.object_set(obj, NET_LISTENERS_SLOT.into(), Value::Object(bag));
                bag
            }
        };
        let arr = rt.alloc_object(Object::new_array());
        rt.object_set(arr, "0".into(), connection_listener);
        rt.object_set(arr, "length".into(), Value::Number(1.0));
        rt.object_set(registry, "connection".into(), Value::Object(arr));
    }

    let cap = net_cap;
    register_method(rt, obj, "listen", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.listen: invalid receiver".into(),
                ))
            }
        };
        if matches!(rt.object_get(this, "listening"), Value::Boolean(true)) {
            return Err(net_error(
                rt,
                "Error",
                "ERR_SERVER_ALREADY_LISTEN",
                "Listen method has been called more than once without closing.",
            ));
        }
        require_node_net_permission(rt)?;
        #[cfg(unix)]
        if let Some(Value::Object(bound_socket)) = args.first() {
            if matches!(
                rt.object_get(*bound_socket, "__net_bound_socket"),
                Value::Boolean(true)
            ) {
                let fd =
                    take_bound_socket_for_ipc_transfer(rt, *bound_socket).map_err(|message| {
                        net_error(rt, "Error", "ERR_SOCKET_HANDLE_ADOPTED", &message)
                    })?;
                let realm = rt.current_realm;
                adopt_server_fd_into(rt, this, fd, realm)
                    .map_err(|message| RuntimeError::TypeError(message))?;
                if let Some(cb) = args.iter().find(|value| rt.is_callable(value)).cloned() {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "net.server BoundSocket listen cb",
                        vec![this],
                        move |rt| {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                cb,
                                Value::Object(this),
                                Vec::new(),
                                None,
                            )?;
                            Ok(())
                        },
                    );
                }
                return Ok(Value::Object(this));
            }
        }
        let unix_path = match args.first() {
            Some(Value::String(path)) if path.as_str().parse::<u16>().is_err() => {
                Some(path.as_str().to_string())
            }
            Some(Value::Object(options)) if !rt.obj(*options).has_own_str("port") => {
                match rt.object_get(*options, "path") {
                    Value::String(path) => Some(path.as_str().to_string()),
                    _ => None,
                }
            }
            Some(Value::Object(_)) => None,
            _ => None,
        };
        #[cfg(unix)]
        let mut inherited_listener_fd = None;
        if let Some(Value::Object(options)) = args.first() {
            if matches!(rt.object_get(*options, "fd"), Value::Number(0.0)) {
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "net.server stdin fd listen error",
                    vec![this],
                    move |rt| {
                        let error = match rusty_js_runtime::intrinsics::make_error_instance(
                            rt,
                            "Error",
                            "listen EINVAL: fd is not a socket",
                        ) {
                            Some(error) => {
                                rt.object_set(error, "code".into(), js_string("EINVAL"));
                                Value::Object(error)
                            }
                            None => net_error_object(rt, "EINVAL", "fd is not a socket"),
                        };
                        rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
                        net_emit(rt, this, "error", vec![error]);
                        Ok(())
                    },
                );
                return Ok(Value::Object(this));
            }
            #[cfg(unix)]
            if let Value::Number(fd) = rt.object_get(*options, "fd") {
                if fd.is_finite() && fd.fract() == 0.0 && fd > 0.0 {
                    let fd = fd as i32;

                    let is_virtual_fs_fd = rt.node_fs_fd_contains(fd);
                    if is_virtual_fs_fd || !fd_is_listening_socket(fd) {
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "net.server non-socket fd listen error",
                            vec![this],
                            move |rt| {
                                let err = net_error_object(
                                    rt,
                                    "EINVAL",
                                    "listen EINVAL: invalid argument",
                                );
                                rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
                                net_emit(rt, this, "error", vec![err]);
                                Ok(())
                            },
                        );
                        return Ok(Value::Object(this));
                    }
                    inherited_listener_fd = Some(fd);
                }
            }
        }
        if let Some(path) = unix_path.as_deref() {
            let readable_all = match args.first() {
                Some(Value::Object(options)) => {
                    value_is_truthy(&rt.object_get(*options, "readableAll"))
                }
                _ => false,
            };
            let writable_all = match args.first() {
                Some(Value::Object(options)) => {
                    value_is_truthy(&rt.object_get(*options, "writableAll"))
                }
                _ => false,
            };

            if path.starts_with('\0') && (readable_all || writable_all) {
                return Err(RuntimeError::TypeError(
                    "can not set readableAll or writableAllt to true when path is abstract unix socket"
                        .into(),
                ));
            }
            let path = path.to_string();

            let parent = std::path::Path::new(&path)
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."));
            let parent_exists = parent.exists();
            if !parent_exists {

                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "net.server unix listen error",
                    vec![this],
                    move |rt| {
                        let err = net_error_object(rt, "ENOENT", &format!("listen ENOENT {path}"));
                        if let Value::Object(error) = err {
                            rt.object_set(error, "address".into(), js_string(&path));
                        }
                        rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
                        net_emit(rt, this, "error", vec![err]);
                        Ok(())
                    },
                );
                return Ok(Value::Object(this));
            }
        }

        let (port, host) = parse_listen_args(rt, args)?;
        let signal = match args.first() {
            Some(Value::Object(options)) => match rt.object_get(*options, "signal") {
                Value::Undefined => None,
                Value::Object(signal)
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(_)) =>
                {
                    Some(signal)
                }
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"options.signal\" property must be an AbortSignal",
                    ))
                }
            },
            _ => None,
        };
        rt.caps
            .require_net(
                &cap,
                caps::NetOp::Listen {
                    host: host.clone(),
                    port,
                },
                &ModuleId::builtin("node:net"),
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))?;
        let ipv6_only = match args.first() {
            Some(Value::Object(options)) => value_is_truthy(&rt.object_get(*options, "ipv6Only")),
            _ => false,
        };
        let reuse_port = match args.first() {
            Some(Value::Object(options)) => value_is_truthy(&rt.object_get(*options, "reusePort")),
            _ => false,
        };

        let exclusive = match args.first() {
            Some(Value::Object(options)) => value_is_truthy(&rt.object_get(*options, "exclusive")),
            _ => false,
        };

        #[cfg(unix)]
        let has_inherited_listener = inherited_listener_fd.is_some();
        #[cfg(not(unix))]
        let has_inherited_listener = false;
        if !reuse_port && !exclusive && !has_inherited_listener {
            let callback = args.iter().find(|v| rt.is_callable(v)).cloned();
            let (readable_all, writable_all) = match args.first() {
                Some(Value::Object(options)) => (
                    value_is_truthy(&rt.object_get(*options, "readableAll")),
                    value_is_truthy(&rt.object_get(*options, "writableAll")),
                ),
                _ => (false, false),
            };
            if request_cluster_tcp_listener(
                rt,
                this,
                &host,
                port,
                ipv6_only,
                unix_path.as_deref(),
                readable_all,
                writable_all,
                callback,
            )? {
                return Ok(Value::Object(this));
            }
        }
        #[cfg(unix)]
        let listener_result = match inherited_listener_fd {
            Some(fd) => unsafe { rusty_sockets::listener_adopt_tcp_fd(fd) },
            None => match unix_path.as_deref() {
                Some(path) => rusty_sockets::listener_bind_async_unix(path),
                None => listener_bind_tcp(&host, port, ipv6_only, reuse_port),
            },
        };
        #[cfg(not(unix))]
        let listener_result = match unix_path.as_deref() {
            Some(path) => rusty_sockets::listener_bind_async_unix(path),
            None => listener_bind_tcp(&host, port, ipv6_only, reuse_port),
        };
        let (listener_handle, bound_addr) = match listener_result {
            Ok(bound) => bound,
            Err(e) => {
                let message = format!("server.listen: {e:?}");
                let code = net_listen_error_code(&message);
                let pipe_path = unix_path.clone();
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "net.server listen error",
                    vec![this],
                    move |rt| {
                        let err = match pipe_path.as_deref() {
                            Some(path) => net_listen_pipe_error(rt, code, path),
                            None => net_listen_error(rt, code, &host, port),
                        };
                        rt.object_set(this, "__net_had_error".into(), Value::Boolean(true));
                        net_emit(rt, this, "error", vec![err]);
                        Ok(())
                    },
                );
                return Ok(Value::Object(this));
            }
        };
        #[cfg(unix)]
        if let (Some(path), Some(Value::Object(options))) = (unix_path.as_deref(), args.first()) {
            let readable_all = value_is_truthy(&rt.object_get(*options, "readableAll"));
            let writable_all = value_is_truthy(&rt.object_get(*options, "writableAll"));
            if readable_all || writable_all {
                use std::os::unix::fs::PermissionsExt;

                let mode = match (readable_all, writable_all) {
                    (true, true) => 0o777,
                    (true, false) => 0o555,
                    (false, true) => 0o333,
                    (false, false) => unreachable!(),
                };
                if let Ok(metadata) = std::fs::metadata(path) {
                    let mut permissions = metadata.permissions();
                    permissions.set_mode(mode);
                    let _ = std::fs::set_permissions(path, permissions);
                }
            }
        }
        rusty_sockets::listener_set_waker(listener_handle, listener_wake(rt))
            .map_err(|e| RuntimeError::TypeError(format!("server.listen wake: {e:?}")))?;
        rt.set_engine_sentinel(
            this,
            "__net_bound_addr",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(bound_addr))),
        );

        rt.set_engine_sentinel(
            this,
            "__net_bound_unix_path",
            match unix_path.as_deref() {
                Some(path) => js_string(path),
                None => Value::Undefined,
            },
        );
        if unix_path.is_none() {
            let family = if host.contains(':') { "6" } else { "4" };
            rt.object_set(
                this,
                "_connectionKey".into(),
                js_string(&format!("{family}:{host}:{port}")),
            );
        }
        rt.object_set(this, "listening".into(), Value::Boolean(true));
        let native_handle = new_object(rt);
        install_server_handle_liveness(rt, native_handle, this);

        let onconnection = make_callable(rt, "net.Server.onconnection", move |rt, args| {
            let client_handle = match args.get(1) {
                Some(Value::Object(handle)) => *handle,
                _ => return Ok(Value::Undefined),
            };
            let socket = match rt.object_get(client_handle, "__net_socket_owner") {
                Value::Object(socket) => socket,
                _ => return Ok(Value::Undefined),
            };
            if matches!(rt.object_get(this, "keepAlive"), Value::Boolean(true)) {
                let delay = rt.object_get(this, "keepAliveInitialDelay");

                rt.object_set(socket, "__net_keepalive".into(), Value::Boolean(true));
                rt.object_set(socket, "__net_keepalive_delay".into(), delay.clone());
                let set_keep_alive = rt.object_get(client_handle, "setKeepAlive");
                if rt.is_callable(&set_keep_alive) {
                    let _ = rt.call_function(
                        set_keep_alive,
                        Value::Object(client_handle),
                        vec![Value::Boolean(true), delay],
                    );
                }
            }
            if matches!(rt.object_get(this, "noDelay"), Value::Boolean(true)) {
                rt.object_set(socket, "__net_nodelay".into(), Value::Boolean(true));
                let method = rt.object_get(client_handle, "setNoDelay");
                if rt.is_callable(&method) {
                    let _ = rt.call_function(
                        method,
                        Value::Object(client_handle),
                        vec![Value::Boolean(true)],
                    );
                }
            }
            net_emit(rt, this, "connection", vec![Value::Object(socket)]);
            Ok(Value::Undefined)
        });
        rt.object_set(
            native_handle,
            "onconnection".into(),
            Value::Object(onconnection),
        );
        let server = this;
        register_method(rt, native_handle, "close", move |rt, args| {
            rt.object_set(server, "__net_refed".into(), Value::Boolean(false));
            server_set_refed(rt, server, false);
            let close = rt.object_get(server, "close");
            if rt.is_callable(&close) {
                rt.call_function(close, Value::Object(server), args.to_vec())
            } else {
                Ok(Value::Undefined)
            }
        });

        rt.set_engine_sentinel(native_handle, "__net_server_owner", Value::Object(this));
        rt.object_set(this, "_handle".into(), Value::Object(native_handle));
        let realm = rt.current_realm;
        let server_idx = put_server(ActiveNetServer {
            agent_id: rt.agent_id(),
            listener_handle,
            realm,
            server_object: this,
            refed: !matches!(rt.object_get(this, "__net_refed"), Value::Boolean(false)),
        });
        if let Some(signal) = signal {
            let server = this;
            let on_abort = make_callable(rt, "net.Server.listen.onAbort", move |rt, _args| {
                let close = rt.object_get(server, "close");
                if rt.is_callable(&close) {
                    let _ = rt.call_function(close, Value::Object(server), Vec::new());
                }
                Ok(Value::Undefined)
            });
            let add = rt.object_get(signal, "addEventListener");
            if rt.is_callable(&add) {
                let _ = rt.call_function(
                    add,
                    Value::Object(signal),
                    vec![js_string("abort"), Value::Object(on_abort)],
                );
            }
            if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                let close = rt.object_get(this, "close");
                if rt.is_callable(&close) {
                    let _ = rt.call_function(close, Value::Object(this), Vec::new());
                }
            }
        }

        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "net.server listening",
            vec![this],
            move |rt| {
                net_emit(rt, this, "listening", Vec::new());

                if crate::node_stubs::is_cluster_worker_bootstrap() {
                    let address_method = rt.object_get(this, "address");
                    if rt.is_callable(&address_method) {
                        let address =
                            rt.call_function(address_method, Value::Object(this), Vec::new())?;
                        crate::node_stubs::report_cluster_listening(rt, address)?;
                    }
                }
                Ok(())
            },
        );
        if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
            let mut roots = vec![this];
            if let Value::Object(o) = &cb {
                roots.push(*o);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "net.server listen cb",
                roots,
                move |rt| {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                    Ok(())
                },
            );
        }
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "address", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        if let Value::Object(handle) = rt.object_get(this, "_handle") {
            let getsockname = rt.object_get(handle, "getsockname");
            if rt.is_callable(&getsockname) {
                let out = new_object(rt);
                let result =
                    rt.call_function(getsockname, Value::Object(handle), vec![Value::Object(out)])?;
                if matches!(result, Value::Number(code) if code == 0.0) {
                    return Ok(Value::Object(out));
                }
                let error =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "address EPERM")
                        .map(Value::Object)
                        .unwrap_or_else(|| js_string("address EPERM"));
                if let Value::Object(error_object) = &error {
                    rt.object_set(*error_object, "code".into(), js_string("EPERM"));
                }
                return Err(RuntimeError::Thrown(error));
            }
        }
        let bound = match rt.object_get(this, "__net_bound_addr") {
            Value::String(s) => s.as_str().to_string(),
            _ => return Ok(Value::Null),
        };
        if let Value::String(path) = rt.object_get(this, "__net_bound_unix_path") {
            return Ok(Value::String(path));
        }
        let (host, port) = split_host_port(&bound);
        let family = if host.contains(':') { "IPv6" } else { "IPv4" };
        let out = new_object(rt);
        rt.object_set(
            out,
            "address".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
        );
        rt.object_set(
            out,
            "family".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(family))),
        );
        rt.object_set(out, "port".into(), Value::Number(port as f64));
        Ok(Value::Object(out))
    });

    register_method(rt, obj, "getConnections", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&cb) {
            return Ok(Value::Undefined);
        }
        let socket_objs: Vec<ObjectRef> = NET_SOCKETS.with(|v| {
            let agent_id = rt.agent_id();
            v.borrow()
                .iter()
                .filter_map(|s| {
                    s.as_ref()
                        .and_then(|s| (s.agent_id == agent_id).then_some(s.socket_object))
                })
                .collect()
        });
        let local_count = socket_objs
            .iter()
            .filter(|&&so| matches!(rt.object_get(so, "server"), Value::Object(srv) if srv == this))
            .count();

        let transferred_count = IPC_SOCKET_TOMBSTONES.with(|tombstones| {
            tombstones
                .borrow()
                .iter()
                .filter(|tombstone| tombstone.agent_id == rt.agent_id() && tombstone.server == this)
                .count()
        });
        let count = local_count + transferred_count;
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "net.server getConnections cb",
            vec![this],
            move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Null,
                    vec![Value::Null, Value::Number(count as f64)],
                    None,
                )?;
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "close", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        let handle = NET_SERVERS.with(|v| {
            let agent_id = rt.agent_id();
            v.borrow()
                .iter()
                .flatten()
                .find(|s| s.agent_id == agent_id && s.server_object == this)
                .map(|s| s.listener_handle)
        });
        let was_running = handle.is_some();
        let primary_owned_cluster_listener = matches!(
            rt.object_get(this, "__cruft_cluster_primary_listener"),
            Value::Boolean(true)
        );
        if primary_owned_cluster_listener && !was_running {

            if let Value::Object(process) = crate::process::canonical_process(rt) {
                if let Value::Number(request_id) =
                    rt.object_get(this, "__cruft_cluster_listen_request_id")
                {
                    rt.set_engine_sentinel(
                        process,
                        &format!("__cruft_cluster_tcp_server_{}", request_id as u64),
                        Value::Undefined,
                    );
                }
                let send = rt.object_get(process, "send");
                if rt.is_callable(&send) {
                    let control = new_object(rt);
                    rt.object_set(
                        control,
                        "__cruft_cluster_control".into(),
                        js_string("tcp-listen-close"),
                    );

                    rt.object_set(control, "cmd".into(), js_string("NODE_CLUSTER"));
                    rt.object_set(control, "act".into(), js_string("close"));
                    let _ = rt.call_function(
                        send,
                        Value::Object(process),
                        vec![Value::Object(control)],
                    );
                }
            }
            rt.object_set(this, "listening".into(), Value::Boolean(false));
            rt.set_engine_sentinel(this, "__net_bound_addr", Value::Undefined);
            rt.set_engine_sentinel(this, "__cruft_cluster_primary_listener", Value::Undefined);
            if let Value::Object(process) = rt.global_get("process") {
                if matches!(
                    rt.object_get(process, "__cruft_cluster_tcp_server"),
                    Value::Object(server) if server == this
                ) {
                    rt.set_engine_sentinel(process, "__cruft_cluster_tcp_server", Value::Undefined);
                }
            }
            if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Object(this),
                    vec![Value::Undefined],
                    None,
                )?;
            }
            net_emit(rt, this, "close", Vec::new());
            return Ok(Value::Object(this));
        }
        rt.object_set(this, "listening".into(), Value::Boolean(false));
        rt.set_engine_sentinel(this, "__net_bound_addr", Value::Undefined);
        if !was_running {
            if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
                let err = net_error_object(rt, "ERR_SERVER_NOT_RUNNING", "Server is not running.");
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Object(this),
                    vec![err],
                    None,
                )?;
            }
            net_emit(rt, this, "close", Vec::new());
            return Ok(Value::Object(this));
        }
        if let Some(cb) = args.iter().find(|v| rt.is_callable(v)).cloned() {
            rt.set_engine_sentinel(this, "__net_close_callback", cb);
        }

        if let Some(handle) = handle {
            let _ = rusty_sockets::listener_release_unix_path(handle);
        }
        rt.set_engine_sentinel(this, "__net_close_pending", Value::Boolean(true));
        finish_pending_server_closes(rt)?;
        Ok(Value::Object(this))
    });
    let async_dispose = make_callable(rt, "[Symbol.asyncDispose]", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let promise = new_promise(rt);
        let close = rt.object_get(this, "close");
        if rt.is_callable(&close) {
            let _ = rt.call_function(close, Value::Object(this), Vec::new());
        }
        resolve_promise(rt, promise, Value::Undefined);
        Ok(Value::Object(promise))
    });
    rt.object_set(obj, "@@asyncDispose".into(), Value::Object(async_dispose));
    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
        if let Value::Symbol(async_dispose_symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
            rt.obj_mut(obj).dict_mut().insert(
                PropertyKey::Symbol(async_dispose_symbol),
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
    register_method(rt, obj, "ref", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            socket_call_handle_liveness(rt, this, "ref");
            rt.object_set(this, "__net_refed".into(), Value::Boolean(true));
            rt.object_set(this, "_unref".into(), Value::Boolean(false));
            server_set_refed(rt, this, true);
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "unref", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            socket_call_handle_liveness(rt, this, "unref");
            rt.object_set(this, "__net_refed".into(), Value::Boolean(false));
            rt.object_set(this, "_unref".into(), Value::Boolean(true));
            server_set_refed(rt, this, false);
        }
        Ok(rt.current_this())
    });
    obj
}

fn apply_server_options(rt: &mut Runtime, server: ObjectRef, args: &[Value]) {
    if let Some(Value::Object(options)) =
        args.iter().find(|value| matches!(value, Value::Object(_)))
    {
        if let Value::Number(hwm) = rt.object_get(*options, "highWaterMark") {
            if hwm.is_finite() && hwm >= 0.0 {
                rt.set_engine_sentinel(
                    server,
                    "__net_server_high_water_mark",
                    Value::Number(hwm.floor()),
                );
            }
        }
    }
    let Some(Value::Object(options)) = args.iter().find(|value| matches!(value, Value::Object(_)))
    else {
        return;
    };
    for key in [
        "keepAlive",
        "keepAliveInitialDelay",
        "noDelay",
        "pauseOnConnect",
    ] {
        let value = rt.object_get(*options, key);
        if !matches!(value, Value::Undefined) {
            rt.object_set(server, key.into(), value);
        }
    }
}

fn parse_listen_args(rt: &mut Runtime, args: &[Value]) -> Result<(u16, String), RuntimeError> {

    if args.first().is_some_and(|value| rt.is_callable(value)) {
        return Ok((0, NODE_DEFAULT_LISTEN_HOST.to_string()));
    }
    let parse_port = |rt: &mut Runtime, value: Value| -> Result<u16, RuntimeError> {
        let port = match value {
            Value::Number(port) => port,
            Value::String(port) => rusty_js_runtime::abstract_ops::to_number(&Value::String(port)),
            Value::Undefined | Value::Null => 0.0,
            _ => {
                return Err(net_error(
                    rt,
                    "RangeError",
                    "ERR_SOCKET_BAD_PORT",
                    "options.port should be >= 0 and < 65536",
                ))
            }
        };
        if !port.is_finite() || port.fract() != 0.0 || !(0.0..=u16::MAX as f64).contains(&port) {
            return Err(net_error(
                rt,
                "RangeError",
                "ERR_SOCKET_BAD_PORT",
                "options.port should be >= 0 and < 65536",
            ));
        }
        Ok(port as u16)
    };
    match args.first() {
        Some(Value::String(port)) if port.as_str().parse::<u16>().is_ok() => Ok((
            parse_port(rt, Value::String(port.clone()))?,
            NODE_DEFAULT_LISTEN_HOST.to_string(),
        )),
        Some(Value::String(_)) => Ok((0, NODE_DEFAULT_LISTEN_HOST.to_string())),
        Some(Value::Number(n)) => {
            let host = match args.get(1) {
                Some(Value::String(s)) => s.as_str().to_string(),
                _ => NODE_DEFAULT_LISTEN_HOST.to_string(),
            };
            Ok((parse_port(rt, Value::Number(*n))?, host))
        }
        Some(Value::Object(o)) => {
            let port_value = rt.object_get(*o, "port");
            let path_value = rt.object_get(*o, "path");
            let fd_value = rt.object_get(*o, "fd");
            let has_handle = !matches!(rt.object_get(*o, "_handle"), Value::Undefined);
            if matches!(port_value, Value::Undefined) && !rt.obj(*o).has_own_str("port") {
                match path_value {
                    Value::Undefined => match fd_value {
                        Value::Number(fd) if fd >= 0.0 && fd.fract() == 0.0 => {}
                        Value::Undefined if has_handle => {}
                        _ => {
                            return Err(invalid_arg_value(
                                rt,
                                "The argument 'options' must have the property \"port\" or \"path\". Received options",
                            ))
                        }
                    },
                    Value::Number(_) => {
                        return Err(invalid_arg_value(
                            rt,
                            "The argument 'options' is invalid. Received options",
                        ))
                    }
                    _ => {}
                }
            }
            if !matches!(
                port_value,
                Value::Undefined | Value::Null | Value::Number(_) | Value::String(_)
            ) {
                return Err(invalid_arg_value(
                    rt,
                    "The argument 'options' is invalid. Received options",
                ));
            }
            let port = parse_port(rt, port_value)?;
            let host = match rt.object_get(*o, "host") {
                Value::String(s) => s.as_str().to_string(),
                _ => NODE_DEFAULT_LISTEN_HOST.to_string(),
            };
            Ok((port, host))
        }
        Some(Value::Undefined | Value::Null) => Ok((0, NODE_DEFAULT_LISTEN_HOST.to_string())),
        Some(_) => Err(invalid_arg_value(
            rt,
            "The argument 'options' is invalid. Received options",
        )),
        None => Ok((0, NODE_DEFAULT_LISTEN_HOST.to_string())),
    }
}

fn make_lookup_pending_socket(rt: &mut Runtime) -> ObjectRef {
    let socket = new_object(rt);
    install_emitter(rt, socket);
    rt.set_engine_sentinel(socket, "__cruft_net_socket", Value::Boolean(true));
    rt.object_set(socket, "connecting".into(), Value::Boolean(true));
    rt.object_set(socket, "pending".into(), Value::Boolean(true));
    rt.object_set(socket, "destroyed".into(), Value::Boolean(false));
    rt.object_set(socket, "readable".into(), Value::Boolean(true));
    rt.object_set(socket, "writable".into(), Value::Boolean(true));
    rt.object_set(socket, "bytesRead".into(), Value::Number(0.0));
    rt.object_set(socket, "bytesWritten".into(), Value::Number(0.0));
    rt.object_set(
        socket,
        "readyState".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("opening"))),
    );
    register_method(rt, socket, "write", |rt, args| {
        if let (Value::Object(this), Some(value)) = (rt.current_this(), args.first()) {
            let callback = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();
            append_pending_write(rt, this, value.clone(), callback);
        }
        Ok(Value::Boolean(true))
    });
    register_method(rt, socket, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(rt.current_this()),
        };
        if let Some(value) = args.first().filter(|value| !rt.is_callable(value)) {
            append_pending_write(rt, this, value.clone(), None);
        }
        rt.object_set(this, "__net_pending_end".into(), Value::Boolean(true));
        rt.object_set(this, "__net_local_end".into(), Value::Boolean(true));
        rt.object_set(this, "writable".into(), Value::Boolean(false));
        Ok(rt.current_this())
    });
    register_method(rt, socket, "setEncoding", |rt, args| {
        if let (Value::Object(this), Some(Value::String(encoding))) =
            (rt.current_this(), args.first())
        {
            rt.set_engine_sentinel(this, "__net_encoding", Value::String(encoding.clone()));
        }
        Ok(rt.current_this())
    });
    socket
}

fn blocklist_blocks(rt: &Runtime, block_list: Option<ObjectRef>, address: &str) -> bool {
    let Some(block_list) = block_list else {
        return false;
    };
    let family = if Ipv6Addr::from_str(address).is_ok() {
        BlockFamily::V6
    } else {
        BlockFamily::V4
    };
    blocklist_rules(rt, block_list)
        .iter()
        .any(|rule| blocklist_rule_matches(rule, address, family))
}

fn emit_ip_blocked(rt: &mut Runtime, socket: ObjectRef, address: &str) {
    rt.object_set(socket, "connecting".into(), Value::Boolean(false));
    rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
    let error = net_error_object(rt, "ERR_IP_BLOCKED", &format!("IP {address} is blocked"));
    net_emit(rt, socket, "error", vec![error]);
    emit_socket_close(rt, socket);
}

fn enqueue_connect_notifications(
    rt: &mut Runtime,
    socket: ObjectRef,
    callback: Option<Value>,
) -> Result<(), RuntimeError> {
    if let Value::Object(handle) = rt.object_get(socket, "_handle") {
        if matches!(
            rt.object_get(socket, "__net_keepalive"),
            Value::Boolean(true)
        ) {
            let delay = rt.object_get(socket, "__net_keepalive_delay");
            let method = rt.object_get(handle, "setKeepAlive");
            let _ = rt.call_function(
                method,
                Value::Object(handle),
                vec![Value::Boolean(true), delay],
            );
        }
        if matches!(rt.object_get(socket, "__net_nodelay"), Value::Boolean(true)) {
            let method = rt.object_get(handle, "setNoDelay");
            let _ = rt.call_function(method, Value::Object(handle), vec![Value::Boolean(true)]);
        }
    }

    if let Some(callback) = callback {
        crate::host_callback::deliver_user_callback(
            rt,
            callback,
            Value::Object(socket),
            Vec::new(),
            None,
        )?;
    }

    if matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) {
        return Ok(());
    }
    publish_socket_diagnostic(rt, "net.client.socket", socket);
    net_emit(rt, socket, "connect", Vec::new());
    net_emit(rt, socket, "ready", Vec::new());
    Ok(())
}

fn deny_net_connect(
    rt: &mut Runtime,
    target: Option<ObjectRef>,
    host: String,
    port: u16,
    message: String,
) -> Result<Value, RuntimeError> {

    let socket = target.unwrap_or_else(|| make_lookup_pending_socket(rt));
    rt.object_set(socket, "connecting".into(), Value::Boolean(true));
    rt.object_set(socket, "pending".into(), Value::Boolean(true));
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "net.socket capability denial",
        vec![socket],
        move |rt| {
            rt.object_set(socket, "connecting".into(), Value::Boolean(false));
            rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
            rt.object_set(socket, "readable".into(), Value::Boolean(false));
            rt.object_set(socket, "writable".into(), Value::Boolean(false));
            rt.object_set(
                socket,
                "readyState".into(),
                Value::String(Rc::new(JsString::from("closed"))),
            );
            let error = net_error_object(rt, "ERR_ACCESS_DENIED", &message);
            if let Value::Object(error_object) = error {
                rt.object_set(error_object, "syscall".into(), js_string("connect"));
                rt.object_set(error_object, "address".into(), js_string(&host));
                rt.object_set(error_object, "port".into(), Value::Number(port as f64));
                net_emit(rt, socket, "error", vec![Value::Object(error_object)]);
            } else {
                net_emit(rt, socket, "error", vec![error]);
            }
            emit_socket_close(rt, socket);
            Ok(())
        },
    );
    Ok(Value::Object(socket))
}

fn do_connect(
    rt: &mut Runtime,
    args: &[Value],
    net_cap: &caps::Net,
    target: Option<ObjectRef>,
) -> Result<Value, RuntimeError> {

    let normalized_symbol = normalized_args_symbol(rt);
    let normalized_args = args.first().and_then(|value| match value {
        Value::Object(array)
            if rt
                .obj(*array)
                .properties
                .contains_key(&PropertyKey::Symbol(normalized_symbol.clone())) =>
        {
            Some(vec![rt.object_get(*array, "0"), rt.object_get(*array, "1")])
        }
        _ => None,
    });
    let args = normalized_args.as_deref().unwrap_or(args);
    let (port, host) = match args.first() {
        Some(Value::String(path)) => return connect_unix(rt, path.as_str(), args, target),
        Some(Value::Number(n)) => {
            let host = match args.get(1) {
                Some(Value::String(s)) => s.as_str().to_string(),
                _ => "127.0.0.1".to_string(),
            };
            (*n as u16, host)
        }
        Some(Value::Object(o)) => {
            for key in ["objectMode", "readableObjectMode", "writableObjectMode"] {
                if value_is_truthy(&rt.object_get(*o, key)) {
                    return Err(invalid_arg_value(
                        rt,
                        &format!("The property 'options.{key}' is not supported. Received true"),
                    ));
                }
            }
            match rt.object_get(*o, "path") {
                Value::String(path) => {
                    return connect_unix(rt, path.as_str(), args, target);
                }
                Value::Undefined => {}
                _ => return Err(invalid_arg_type(rt, "path must be a string")),
            }
            match rt.object_get(*o, "autoSelectFamily") {
                Value::Undefined | Value::Boolean(_) => {}
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"options.autoSelectFamily\" property must be of type boolean",
                    ))
                }
            }
            let attempt_timeout = rt.object_get(*o, "autoSelectFamilyAttemptTimeout");
            if !matches!(attempt_timeout, Value::Undefined) {
                normalize_auto_select_family_attempt_timeout(
                    rt,
                    &attempt_timeout,
                    "options.autoSelectFamilyAttemptTimeout",
                )?;
            }
            let custom_lookup = rt.is_callable(&rt.object_get(*o, "lookup"));
            if let Value::Number(hints) = rt.object_get(*o, "hints") {

                const DNS_HINT_MASK: u32 = 32 | 8 | 256;
                let invalid = !hints.is_finite()
                    || hints.fract() != 0.0
                    || hints < 0.0
                    || (hints as u32 & !DNS_HINT_MASK) != 0;

                if invalid && !custom_lookup {
                    return Err(invalid_arg_value(
                        rt,
                        &format!("The argument 'hints' is invalid. Received {hints}"),
                    ));
                }
            }
            if let Value::String(local_address) = rt.object_get(*o, "localAddress") {
                let address = local_address.as_str();
                if Ipv4Addr::from_str(address).is_err() && Ipv6Addr::from_str(address).is_err() {
                    return Err(net_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_IP_ADDRESS",
                        &format!("Invalid IP address: {address}"),
                    ));
                }
            }
            if !matches!(
                rt.object_get(*o, "localPort"),
                Value::Undefined | Value::Number(_)
            ) {
                return Err(invalid_arg_type(
                    rt,
                    "The \"options.localPort\" property must be of type number",
                ));
            }
            let port = parse_connect_port(rt, rt.object_get(*o, "port"))?;
            let host = match rt.object_get(*o, "host") {
                Value::String(s) => s.as_str().to_string(),
                Value::Undefined => match rt.object_get(*o, "address") {

                    Value::String(address) => address.as_str().to_string(),
                    Value::Undefined => "127.0.0.1".to_string(),
                    _ => {
                        return Err(invalid_arg_type(
                            rt,
                            "The \"options.address\" property must be of type string",
                        ))
                    }
                },
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"options.host\" property must be of type string",
                    ))
                }
            };
            if host.contains('\0') {
                return Err(invalid_arg_value(
                    rt,
                    "The property 'options.host' must be a string without null bytes.",
                ));
            }
            (port, host)
        }
        _ => return Err(missing_connect_args(rt)),
    };
    let caller = caller_module_id(rt);
    if let Err(error) = rt.caps.require_net(
        net_cap,
        caps::NetOp::Connect {
            host: host.clone(),
            port,
        },
        &caller,
    ) {
        return deny_net_connect(rt, target, host, port, error.to_string());
    }
    let block_list = args.first().and_then(|value| match value {
        Value::Object(options) => match rt.object_get(*options, "blockList") {
            Value::Object(block_list) if rt.obj(block_list).has_own_str("__block_list") => {
                Some(block_list)
            }
            _ => None,
        },
        _ => None,
    });
    if let Some(Value::Object(options)) = args.first() {
        let lookup = rt.object_get(*options, "lookup");
        if !matches!(lookup, Value::Undefined) && !rt.is_callable(&lookup) {
            return Err(invalid_arg_type(
                rt,
                "The \"options.lookup\" property must be of type function",
            ));
        }
    }
    if let Some(lookup) = args.first().and_then(|value| match value {
        Value::Object(options) => {
            let lookup = rt.object_get(*options, "lookup");
            rt.is_callable(&lookup).then_some(lookup)
        }
        _ => None,
    }) {

        let socket = target.unwrap_or_else(|| make_lookup_pending_socket(rt));
        rt.object_set(socket, "connecting".into(), Value::Boolean(true));
        rt.object_set(socket, "pending".into(), Value::Boolean(true));
        rt.object_set(
            socket,
            "readyState".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("opening"))),
        );

        if matches!(args.first(), Some(Value::Object(options)) if value_is_truthy(&rt.object_get(*options, "allowHalfOpen")))
        {
            rt.object_set(socket, "allowHalfOpen".into(), Value::Boolean(true));
        }
        let callback_socket = socket;
        let callback_host = host.clone();
        let callback_cap = net_cap.clone();
        let callback_caller = caller.clone();
        let callback_block_list = block_list;
        let auto_select = match args.first() {
            Some(Value::Object(options)) => match rt.object_get(*options, "autoSelectFamily") {
                Value::Boolean(value) => value,
                _ => std::env::var("CRUFT_NETWORK_FAMILY_AUTOSELECT")
                    .map(|value| value != "0")
                    .unwrap_or(true),
            },
            _ => true,
        };
        let attempt_timeout_ms = match args.first() {
            Some(Value::Object(options)) => {
                match rt.object_get(*options, "autoSelectFamilyAttemptTimeout") {
                    Value::Number(value) => (value as u64).max(10),
                    _ => std::env::var("CRUFT_NETWORK_FAMILY_AUTOSELECT_ATTEMPT_TIMEOUT")
                        .ok()
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(500),
                }
            }
            _ => 500,
        };
        let lookup_roots: Vec<ObjectRef> = target.into_iter().collect();
        let callback =
            make_callable_rooted(rt, "netLookupCallback", lookup_roots, move |rt, values| {
                if !matches!(
                    values.first(),
                    Some(Value::Null) | Some(Value::Undefined) | None
                ) {
                    let error = values[0].clone();
                    let lookup_host = callback_host.clone();
                    let mut roots = vec![callback_socket];
                    if let Value::Object(error_object) = &error {
                        roots.push(*error_object);
                    }
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "net.lookup error",
                        roots,
                        move |rt| {
                            rt.object_set(
                                callback_socket,
                                "connecting".into(),
                                Value::Boolean(false),
                            );
                            rt.object_set(
                                callback_socket,
                                "destroyed".into(),
                                Value::Boolean(true),
                            );
                            net_emit(
                                rt,
                                callback_socket,
                                "lookup",
                                vec![
                                    error.clone(),
                                    Value::Undefined,
                                    Value::Undefined,
                                    js_string(&lookup_host),
                                ],
                            );
                            net_emit(rt, callback_socket, "error", vec![error]);
                            emit_socket_close(rt, callback_socket);
                            Ok(())
                        },
                    );
                    return Ok(Value::Undefined);
                }
                let mut invalid_address = false;
                let mut invalid_family = None;
                let addresses = match values.get(1) {
                    Some(Value::Object(entries)) if auto_select => {
                        let mut resolved = Vec::new();
                        for index in 0..16 {
                            match rt.object_get(*entries, &index.to_string()) {
                                Value::Undefined => break,
                                Value::Object(entry) => match rt.object_get(entry, "address") {
                                    Value::String(address) => {
                                        match rt.object_get(entry, "family") {
                                            Value::Number(4.0) => {
                                                resolved.push((address.as_str().to_string(), false))
                                            }
                                            Value::Number(6.0) => {
                                                resolved.push((address.as_str().to_string(), true))
                                            }
                                            Value::Number(family) => invalid_family = Some(family),
                                            _ => invalid_family = Some(0.0),
                                        }
                                    }
                                    _ => invalid_address = true,
                                },
                                _ => invalid_address = true,
                            }
                        }
                        if resolved.is_empty() {
                            invalid_address = true;
                        }
                        resolved
                    }
                    Some(Value::String(address)) => {
                        vec![(address.as_str().to_string(), address.as_str().contains(':'))]
                    }
                    _ => {
                        invalid_address = true;
                        Vec::new()
                    }
                };
                if let Some(family) = invalid_family {
                    let lookup_host = callback_host.clone();
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "net.lookup invalid family",
                        vec![callback_socket],
                        move |rt| {
                            rt.object_set(
                                callback_socket,
                                "connecting".into(),
                                Value::Boolean(false),
                            );
                            rt.object_set(
                                callback_socket,
                                "destroyed".into(),
                                Value::Boolean(true),
                            );
                            let error = net_error_object(
                                rt,
                                "ERR_INVALID_ADDRESS_FAMILY",
                                &format!("Invalid address family: {family} {lookup_host}:{port}"),
                            );
                            if let Value::Object(error_object) = error {
                                rt.object_set(error_object, "host".into(), js_string(&lookup_host));
                                rt.object_set(
                                    error_object,
                                    "port".into(),
                                    Value::Number(port as f64),
                                );
                                net_emit(
                                    rt,
                                    callback_socket,
                                    "error",
                                    vec![Value::Object(error_object)],
                                );
                            } else {
                                net_emit(rt, callback_socket, "error", vec![error]);
                            }
                            emit_socket_close(rt, callback_socket);
                            Ok(())
                        },
                    );
                    return Ok(Value::Undefined);
                }
                if invalid_address {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "net.lookup invalid address",
                        vec![callback_socket],
                        move |rt| {
                            rt.object_set(
                                callback_socket,
                                "connecting".into(),
                                Value::Boolean(false),
                            );
                            rt.object_set(
                                callback_socket,
                                "destroyed".into(),
                                Value::Boolean(true),
                            );
                            let error = net_error_object(
                                rt,
                                "ERR_INVALID_IP_ADDRESS",
                                "Invalid IP address returned from lookup",
                            );
                            net_emit(rt, callback_socket, "error", vec![error]);
                            emit_socket_close(rt, callback_socket);
                            Ok(())
                        },
                    );
                    return Ok(Value::Undefined);
                }
                let addresses = if auto_select {

                    let first_is_v6 = addresses.first().is_some_and(|(_, is_v6)| *is_v6);
                    let mut v6 = addresses
                        .iter()
                        .filter(|(_, is_v6)| *is_v6)
                        .map(|(address, _)| address.clone())
                        .collect::<Vec<_>>();
                    let mut v4 = addresses
                        .iter()
                        .filter(|(_, is_v6)| !*is_v6)
                        .map(|(address, _)| address.clone())
                        .collect::<Vec<_>>();
                    let mut ordered = Vec::with_capacity(addresses.len());
                    while !v6.is_empty() || !v4.is_empty() {
                        if first_is_v6 {
                            if !v6.is_empty() {
                                ordered.push(v6.remove(0));
                            }
                            if !v4.is_empty() {
                                ordered.push(v4.remove(0));
                            }
                        } else {
                            if !v4.is_empty() {
                                ordered.push(v4.remove(0));
                            }
                            if !v6.is_empty() {
                                ordered.push(v6.remove(0));
                            }
                        }
                    }
                    ordered
                } else {
                    vec![addresses[0].0.clone()]
                };
                let mut attempted = Vec::new();
                let mut connected = None;
                let mut last_address = callback_host.clone();
                for address in addresses {
                    attempted.push(attempted_address(&address, port));
                    last_address = address.clone();
                    if blocklist_blocks(rt, callback_block_list, &address) {
                        if auto_select {
                            let attempted_array = make_string_array(rt, &attempted);
                            rt.object_set(
                                callback_socket,
                                "autoSelectFamilyAttemptedAddresses".into(),
                                Value::Object(attempted_array),
                            );
                        }
                        let blocked_address = address.clone();
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "net.lookup blocked address",
                            vec![callback_socket],
                            move |rt| {
                                emit_ip_blocked(rt, callback_socket, &blocked_address);
                                Ok(())
                            },
                        );
                        return Ok(Value::Undefined);
                    }
                    if let Err(error) = rt.caps.require_net(
                        &callback_cap,
                        caps::NetOp::Connect {
                            host: address.clone(),
                            port,
                        },
                        &callback_caller,
                    ) {
                        let message = error.to_string();
                        let denied_address = address.clone();
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "net.lookup capability denial",
                            vec![callback_socket],
                            move |rt| {
                                rt.object_set(
                                    callback_socket,
                                    "connecting".into(),
                                    Value::Boolean(false),
                                );
                                rt.object_set(
                                    callback_socket,
                                    "destroyed".into(),
                                    Value::Boolean(true),
                                );
                                let denied = net_error_object(rt, "ERR_ACCESS_DENIED", &message);
                                if let Value::Object(error_object) = denied {
                                    rt.object_set(
                                        error_object,
                                        "syscall".into(),
                                        js_string("connect"),
                                    );
                                    rt.object_set(
                                        error_object,
                                        "address".into(),
                                        js_string(&denied_address),
                                    );
                                    rt.object_set(
                                        error_object,
                                        "port".into(),
                                        Value::Number(port as f64),
                                    );
                                    net_emit(
                                        rt,
                                        callback_socket,
                                        "error",
                                        vec![Value::Object(error_object)],
                                    );
                                } else {
                                    net_emit(rt, callback_socket, "error", vec![denied]);
                                }
                                emit_socket_close(rt, callback_socket);
                                Ok(())
                            },
                        );
                        return Ok(Value::Undefined);
                    }
                    let endpoint = if address.contains(':') {
                        format!("[{address}]:{port}")
                    } else {
                        socket_address(&address, port)
                    };
                    if let Ok(stream_id) =
                        rusty_sockets::stream_connect_timeout(&endpoint, attempt_timeout_ms)
                    {
                        connected = Some(stream_id);
                        break;
                    }
                    if !auto_select {
                        break;
                    }
                }
                if auto_select {
                    let attempted_array = make_string_array(rt, &attempted);
                    rt.object_set(
                        callback_socket,
                        "autoSelectFamilyAttemptedAddresses".into(),
                        Value::Object(attempted_array),
                    );
                }
                match connected {
                    Some(stream_id) => {

                        let realm = rt.current_realm;
                        let completion_address = last_address.clone();
                        let completion_host = callback_host.clone();
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "net.lookup connect completion",
                            vec![callback_socket],
                            move |rt| {
                                if matches!(
                                    rt.object_get(callback_socket, "destroyed"),
                                    Value::Boolean(true)
                                ) {
                                    reset_stream(stream_id);
                                    return Ok(());
                                }
                                make_socket_into(rt, stream_id, realm, callback_socket, true);
                                emit_lookup_success(
                                    rt,
                                    callback_socket,
                                    &completion_address,
                                    &completion_host,
                                );
                                net_emit(rt, callback_socket, "connect", Vec::new());
                                let connect_callback =
                                    rt.object_get(callback_socket, "__net_lookup_connect_callback");
                                rt.object_set(
                                    callback_socket,
                                    "__net_lookup_connect_callback".into(),
                                    Value::Undefined,
                                );
                                if rt.is_callable(&connect_callback) {
                                    let _ = rt.call_function(
                                        connect_callback,
                                        Value::Object(callback_socket),
                                        Vec::new(),
                                    );
                                }
                                net_emit(rt, callback_socket, "ready", Vec::new());
                                Ok(())
                            },
                        );
                    }
                    None => {
                        rt.object_set(callback_socket, "connecting".into(), Value::Boolean(false));
                        rt.object_set(callback_socket, "destroyed".into(), Value::Boolean(true));
                        let error = if auto_select {
                            let errors = rt.alloc_object(Object::new_array());
                            for (index, address) in attempted.iter().enumerate() {
                                let attempt_error = net_error_object(
                                    rt,
                                    "ECONNREFUSED",
                                    &format!("connect ECONNREFUSED {address}"),
                                );
                                rt.object_set(errors, index.to_string().into(), attempt_error);
                            }
                            rt.object_set(
                                errors,
                                "length".into(),
                                Value::Number(attempted.len() as f64),
                            );
                            rt.construct(
                                rt.global_get("AggregateError"),
                                vec![Value::Object(errors)],
                            )
                            .unwrap_or_else(|_| {
                                net_error_object(
                                    rt,
                                    "ECONNREFUSED",
                                    &format!("connect ECONNREFUSED {last_address}:{port}"),
                                )
                            })
                        } else {
                            net_error_object(
                                rt,
                                "ECONNREFUSED",
                                &format!("connect ECONNREFUSED {last_address}:{port}"),
                            )
                        };
                        net_emit(rt, callback_socket, "error", vec![error]);
                        emit_socket_close(rt, callback_socket);
                    }
                }
                Ok(Value::Undefined)
            });
        let lookup_options = new_object(rt);
        rt.object_set(lookup_options, "all".into(), Value::Boolean(auto_select));
        if let Some(Value::Object(options)) = args.first() {
            if let Value::Number(family) = rt.object_get(*options, "family") {
                rt.object_set(lookup_options, "family".into(), Value::Number(family));
            }
        }
        if let Some(connect_callback) = args.iter().find(|value| rt.is_callable(value)).cloned() {
            rt.object_set(
                socket,
                "__net_lookup_connect_callback".into(),
                connect_callback,
            );
        }
        let _ = rt.call_function(
            lookup,
            Value::Undefined,
            vec![
                js_string(&host),
                Value::Object(lookup_options),
                Value::Object(callback),
            ],
        );
        return Ok(Value::Object(socket));
    }
    if blocklist_blocks(rt, block_list, &host) {
        let socket = make_lookup_pending_socket(rt);
        let blocked_host = host.clone();
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "net.socket blocked address",
            vec![socket],
            move |rt| {
                emit_ip_blocked(rt, socket, &blocked_host);
                Ok(())
            },
        );
        return Ok(Value::Object(socket));
    }
    if let Some(socket) = target {
        if let Some(Value::Object(options)) = args.first() {
            if let Value::Object(onread) = rt.object_get(*options, "onread") {
                rt.object_set(socket, "__net_onread".into(), Value::Object(onread));
            }
        }
        rt.object_set(socket, "connecting".into(), Value::Boolean(true));
        rt.object_set(socket, "pending".into(), Value::Boolean(true));
        rt.object_set(
            socket,
            "readyState".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("opening"))),
        );
        ensure_socket_handle(rt, socket);
    }
    let lookup_hostname = (Ipv4Addr::from_str(&host).is_err()
        && Ipv6Addr::from_str(&host).is_err())
    .then(|| host.clone());

    let (local_address, local_port) = match args.first() {
        Some(Value::Object(options)) => (
            match rt.object_get(*options, "localAddress") {
                Value::String(address) => Some(address.as_str().to_string()),
                _ => None,
            },
            match rt.object_get(*options, "localPort") {
                Value::Number(port)
                    if port.is_finite() && port >= 0.0 && port <= u16::MAX as f64 =>
                {
                    Some(port as u16)
                }
                _ => None,
            },
        ),
        _ => (None, None),
    };
    let endpoint = socket_address(&host, port);
    let connect_result = rusty_sockets::stream_connect_options(
        &endpoint,
        local_address.as_deref(),
        local_port,
        None,
    );
    let stream_id = match connect_result {
        Ok(id) => id,
        Err(e) => {

            let dbg = format!("{e:?}").to_ascii_lowercase();
            let (code, errno) =
                if dbg.contains("address already in use") || dbg.contains("addrinuse") {
                    ("EADDRINUSE", -98)
                } else if dbg.contains("refused") {
                    ("ECONNREFUSED", -111)
                } else if dbg.contains("not found") || dbg.contains("resolve") {
                    ("ENOTFOUND", -3008)
                } else if dbg.contains("timed out") || dbg.contains("timeout") {
                    ("ETIMEDOUT", -110)
                } else {
                    ("ECONNREFUSED", -111)
                };
            let sock = target.unwrap_or_else(|| new_object(rt));
            install_emitter(rt, sock);
            rt.object_set(sock, "connecting".into(), Value::Boolean(true));
            for noop in [
                "write",
                "end",
                "pause",
                "resume",
                "setNoDelay",
                "setKeepAlive",
                "ref",
                "unref",
            ] {
                register_method(rt, sock, noop, |rt, _a| Ok(rt.current_this()));
            }
            register_method(rt, sock, "destroy", |rt, _a| Ok(rt.current_this()));
            let host2 = host.clone();
            let lookup_hostname = lookup_hostname.clone();
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "net.socket connect error",
                vec![sock],
                move |rt| {
                    rt.object_set(sock, "connecting".into(), Value::Boolean(false));
                    rt.object_set(
                        sock,
                        "readyState".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
                    );
                    let err = net_error_object(rt, code, &format!("connect {code} {host2}:{port}"));
                    if let Value::Object(eid) = err {
                        rt.object_set(eid, "errno".into(), Value::Number(errno as f64));
                        rt.object_set(eid, "syscall".into(), js_string("connect"));
                        rt.object_set(eid, "address".into(), js_string(&host2));
                        rt.object_set(eid, "port".into(), Value::Number(port as f64));
                    }
                    rt.object_set(sock, "__net_had_error".into(), Value::Boolean(true));
                    rt.object_set(sock, "destroyed".into(), Value::Boolean(true));
                    rt.object_set(sock, "readable".into(), Value::Boolean(false));
                    rt.object_set(sock, "writable".into(), Value::Boolean(false));
                    if let Some(hostname) = lookup_hostname {
                        net_emit(
                            rt,
                            sock,
                            "lookup",
                            vec![
                                err.clone(),
                                Value::Undefined,
                                Value::Undefined,
                                js_string(&hostname),
                            ],
                        );
                    }
                    net_emit(rt, sock, "error", vec![err]);

                    emit_socket_close(rt, sock);
                    Ok(())
                },
            );
            return Ok(Value::Object(sock));
        }
    };
    let realm = rt.current_realm;
    let (sock, attach_pending_target) = match target {

        Some(socket) => (socket, true),
        None => (make_socket(rt, stream_id, realm), false),
    };
    if let Some(Value::Object(options)) = args.first() {
        if value_is_truthy(&rt.object_get(*options, "allowHalfOpen")) {
            rt.object_set(sock, "allowHalfOpen".into(), Value::Boolean(true));
        }
        if value_is_truthy(&rt.object_get(*options, "keepAlive")) {
            let delay = match rt.object_get(*options, "keepAliveInitialDelay") {
                Value::Number(value) if value.is_finite() && value > 0.0 => {
                    Value::Number((value / 1000.0).floor())
                }
                _ => Value::Number(0.0),
            };
            rt.object_set(sock, "__net_keepalive".into(), Value::Boolean(true));
            rt.object_set(sock, "__net_keepalive_delay".into(), delay);
        }
        if value_is_truthy(&rt.object_get(*options, "noDelay")) {
            rt.object_set(sock, "__net_nodelay".into(), Value::Boolean(true));
        }
        if let Value::Object(signal) = rt.object_get(*options, "signal") {
            install_socket_abort_signal(rt, sock, signal);
        }
    }
    let connect_callback = args.iter().find(|v| rt.is_callable(v)).cloned();
    if attach_pending_target {

        let attach = make_callable_rooted(
            rt,
            "net.socket attach pending target",
            vec![sock],
            move |rt, _args| {

                if matches!(rt.object_get(sock, "destroyed"), Value::Boolean(true)) {
                    reset_stream(stream_id);
                    return Ok(Value::Undefined);
                }
                make_socket_into(rt, stream_id, realm, sock, true);
                crate::node_stubs::record_net_connect(rt, &host, port);
                if let Some(hostname) = &lookup_hostname {
                    let address = match rt.object_get(sock, "remoteAddress") {
                        Value::String(address) => address.as_str().to_string(),
                        _ => hostname.clone(),
                    };
                    emit_lookup_success(rt, sock, &address, hostname);
                }
                let callback = rt.object_get(sock, "__net_pending_connect_callback");
                rt.object_set(
                    sock,
                    "__net_pending_connect_callback".into(),
                    Value::Undefined,
                );
                enqueue_connect_notifications(
                    rt,
                    sock,
                    rt.is_callable(&callback).then_some(callback),
                )?;
                Ok(Value::Undefined)
            },
        );

        if let Some(callback) = connect_callback {
            rt.object_set(sock, "__net_pending_connect_callback".into(), callback);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "net.socket attach pending target",
            vec![sock, attach],
            move |rt| {
                rt.call_function(Value::Object(attach), Value::Undefined, Vec::new())?;
                Ok(())
            },
        );
    } else {
        if let Some(hostname) = &lookup_hostname {
            let address = match rt.object_get(sock, "remoteAddress") {
                Value::String(address) => address.as_str().to_string(),
                _ => hostname.clone(),
            };
            emit_lookup_success(rt, sock, &address, hostname);
        }

        let notify = make_callable(
            rt,
            "net.socket direct connect notification",
            move |rt, _args| {
                if !matches!(rt.object_get(sock, "destroyed"), Value::Boolean(true)) {
                    enqueue_connect_notifications(rt, sock, connect_callback.clone())?;
                }
                Ok(Value::Undefined)
            },
        );
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "net.socket direct connect notification",
            vec![sock, notify],
            move |rt| {
                rt.call_function(Value::Object(notify), Value::Undefined, Vec::new())?;
                Ok(())
            },
        );
    }
    Ok(Value::Object(sock))
}

fn connect_unix(
    rt: &mut Runtime,
    path: &str,
    args: &[Value],
    target: Option<ObjectRef>,
) -> Result<Value, RuntimeError> {
    let path = path.to_string();
    let fd = args
        .first()
        .and_then(|value| match value {
            Value::Object(options) => match rt.object_get(*options, "fd") {
                Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0 => {
                    Some(fd as i32)
                }
                _ => None,
            },
            _ => None,
        })
        .or_else(|| {
            target.and_then(|socket| match rt.object_get(socket, "__net_pending_fd") {
                Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0 => {
                    Some(fd as i32)
                }
                _ => None,
            })
        });
    let connect_result = match fd {
        #[cfg(unix)]
        Some(fd) => unix_connect_adopt_fd(fd, &path),
        #[cfg(not(unix))]
        Some(_) => Err("Unix fd adoption is unavailable on this platform".to_string()),
        None => rusty_sockets::stream_connect_unix(&path).map_err(|e| e.to_string()),
    };
    let stream_id = match connect_result {
        Ok(stream_id) => stream_id,
        Err(error) => {
            let code = unix_connect_error_code(&error);
            if let Some(socket) = target {
                rt.object_set(socket, "connecting".into(), Value::Boolean(true));
                rt.object_set(socket, "pending".into(), Value::Boolean(true));
                rt.object_set(socket, "path".into(), js_string(&path));
                enqueue_unix_connect_error(rt, socket, path, code);
                return Ok(Value::Object(socket));
            }
            return Ok(Value::Object(make_pending_unix_socket(rt, path, code)));
        }
    };
    let realm = rt.current_realm;
    let socket = target.unwrap_or_else(|| make_socket(rt, stream_id, realm));
    if target.is_some() {
        rt.object_set(socket, "connecting".into(), Value::Boolean(true));
        rt.object_set(socket, "pending".into(), Value::Boolean(true));
        make_socket_into(rt, stream_id, realm, socket, true);
    }
    rt.object_set(socket, "path".into(), js_string(&path));
    if let Some(fd) = fd {
        rt.object_set(socket, "__net_pending_fd".into(), Value::Undefined);
        if let Value::Object(handle) = rt.object_get(socket, "_handle") {
            rt.object_set(handle, "fd".into(), Value::Number(fd as f64));
        }
    }
    let callback = args.iter().find(|value| rt.is_callable(value)).cloned();

    let set_immediate = rt.global_get("setImmediate");
    if rt.is_callable(&set_immediate) {
        let mut deferred_roots = vec![socket];
        if let Some(Value::Object(cb)) = callback.as_ref() {
            deferred_roots.push(*cb);
        }
        let deferred = make_callable_rooted(
            rt,
            "net unix connect notifications",
            deferred_roots,
            move |rt, _args| {
                enqueue_connect_notifications(rt, socket, callback.clone())?;
                Ok(Value::Undefined)
            },
        );
        rt.call_function(
            set_immediate,
            Value::Undefined,
            vec![Value::Object(deferred)],
        )?;
    } else {
        enqueue_connect_notifications(rt, socket, callback)?;
    }
    Ok(Value::Object(socket))
}

#[cfg(unix)]
fn unix_connect_adopt_fd(fd: i32, path: &str) -> Result<u64, String> {
    let bytes = std::path::Path::new(path).as_os_str().as_bytes();
    let max = std::mem::size_of::<libc::sockaddr_un>() - std::mem::size_of::<libc::sa_family_t>();
    if bytes.is_empty() || bytes.len() >= max {
        return Err("invalid Unix socket path".into());
    }
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (slot, byte) in address.sun_path.iter_mut().zip(bytes.iter().copied()) {
        *slot = byte as libc::c_char;
    }
    let length = (std::mem::size_of::<libc::sa_family_t>() + bytes.len() + 1) as libc::socklen_t;
    let result = unsafe {
        libc::connect(
            fd,
            &address as *const libc::sockaddr_un as *const libc::sockaddr,
            length,
        )
    };
    if result != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    unsafe { rusty_sockets::stream_adopt_unix_fd(fd) }.map_err(|e| e.to_string())
}

pub fn harvest_socket_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    net_perf_add(|stats| stats.harvest_calls += 1);
    poll_active_sockets(rt, false)
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let progressed = poll_io_dispatch(rt);
    take_net_listener_throw()?;
    progressed
}

fn poll_io_dispatch(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    net_perf_add(|stats| stats.poll_calls += 1);
    finish_pending_server_closes(rt)?;

    let agent_id = rt.agent_id();
    let servers: Vec<(usize, u64, usize, ObjectRef, bool)> = NET_SERVERS.with(|v| {
        v.borrow()
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                s.as_ref().and_then(|s| {

                    (s.agent_id == agent_id
                        && !matches!(
                            rt.object_get(s.server_object, "__net_close_listener_stopped"),
                            Value::Boolean(true)
                        ))
                    .then_some((
                        i,
                        s.listener_handle,
                        s.realm,
                        s.server_object,
                        s.refed,
                    ))
                })
            })
            .collect()
    });
    for (sid, handle, realm, server_object, server_refed) in servers {
        match rusty_sockets::listener_poll(handle, 0) {
            Ok(Some(rusty_sockets::AsyncEvent::Connection { stream_id, peer })) => {
                let prior = rt.enter_realm(realm);
                let (peer_address, _) = split_host_port(&peer);
                let block_list = match rt.object_get(server_object, "__net_server_block_list") {
                    Value::Object(block_list) => Some(block_list),
                    _ => None,
                };
                if blocklist_blocks(rt, block_list, &peer_address) {

                    reset_stream(stream_id);
                    remove_socket_by_stream(rt, stream_id);
                    rt.exit_realm(prior);
                    return Ok(true);
                }
                let socket = make_socket(rt, stream_id, realm);
                rt.object_set(socket, "server".into(), Value::Object(server_object));

                rt.object_set(socket, "__net_refed".into(), Value::Boolean(server_refed));
                socket_set_refed(rt, socket, server_refed);
                rt.object_set(
                    socket,
                    "allowHalfOpen".into(),
                    rt.object_get(server_object, "allowHalfOpen"),
                );

                if let Value::Number(hwm) =
                    rt.object_get(server_object, "__net_server_high_water_mark")
                {
                    rt.object_set(socket, "writableHighWaterMark".into(), Value::Number(hwm));
                    rt.object_set(socket, "readableHighWaterMark".into(), Value::Number(hwm));
                }
                if matches!(
                    rt.object_get(server_object, "pauseOnConnect"),
                    Value::Boolean(true)
                ) {
                    rt.object_set(socket, "__net_paused".into(), Value::Boolean(true));
                }
                let max_connections = match rt.object_get(server_object, "maxConnections") {
                    Value::Number(value) if value.is_finite() && value >= 0.0 => {
                        Some(value as usize)
                    }
                    _ => None,
                };
                let active_connections = NET_SOCKETS.with(|sockets| {
                    sockets
                        .borrow()
                        .iter()
                        .flatten()
                        .filter(|entry| {
                            entry.agent_id == rt.agent_id()
                                && matches!(rt.object_get(entry.socket_object, "server"), Value::Object(server) if server == server_object)
                                && !matches!(rt.object_get(entry.socket_object, "destroyed"), Value::Boolean(true))
                        })
                        .count()
                });
                if max_connections.is_some_and(|limit| active_connections > limit) {
                    let dropped = new_object(rt);
                    for key in [
                        "localAddress",
                        "localPort",
                        "remoteAddress",
                        "remotePort",
                        "remoteFamily",
                    ] {
                        rt.object_set(dropped, key.into(), rt.object_get(socket, key));
                    }
                    let _ = rusty_sockets::handle_close(stream_id);
                    rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
                    net_emit(rt, server_object, "drop", vec![Value::Object(dropped)]);
                    rt.exit_realm(prior);
                    return Ok(true);
                }
                if let Value::Object(client_handle) = rt.object_get(socket, "_handle") {
                    rt.set_engine_sentinel(
                        client_handle,
                        "__net_socket_owner",
                        Value::Object(socket),
                    );

                    if matches!(
                        rt.object_get(server_object, "__cruft_cluster_rr_children"),
                        Value::Object(_)
                    ) {
                        if let Value::Object(handle) =
                            rt.global_get("__cruft_cluster_round_robin_handle")
                        {
                            let prototype = rt.object_get(handle, "prototype");
                            let distribute = rt.object_get(
                                match prototype {
                                    Value::Object(prototype) => prototype,
                                    _ => handle,
                                },
                                "distribute",
                            );
                            if rt.is_callable(&distribute) {
                                let _ = rt.call_function(
                                    distribute,
                                    prototype,
                                    vec![Value::Number(0.0), Value::Object(client_handle)],
                                );
                            }
                        }
                        if !matches!(
                            rt.object_get(socket, "__net_handle_closed"),
                            Value::Boolean(true)
                        ) {
                            if let Some(child) = next_cluster_tcp_worker(rt, server_object) {
                                let send = rt.object_get(child, "send");
                                if rt.is_callable(&send) {
                                    let control = new_object(rt);
                                    rt.object_set(
                                        control,
                                        "__cruft_cluster_control".into(),
                                        js_string("tcp-accept"),
                                    );
                                    let _ = rt.call_function(
                                        send,
                                        Value::Object(child),
                                        vec![Value::Object(control), Value::Object(socket)],
                                    );
                                }
                            }
                        }
                        rt.exit_realm(prior);
                        return Ok(true);
                    }
                    enqueue_server_socket_diagnostic(rt, socket);
                    if let Value::Object(server_handle) = rt.object_get(server_object, "_handle") {
                        let onconnection = rt.object_get(server_handle, "onconnection");
                        if rt.is_callable(&onconnection) {
                            let _ = rt.call_function(
                                onconnection,
                                Value::Object(server_handle),
                                vec![Value::Null, Value::Object(client_handle)],
                            );
                        } else {
                            net_emit(rt, server_object, "connection", vec![Value::Object(socket)]);
                        }
                    } else {
                        net_emit(rt, server_object, "connection", vec![Value::Object(socket)]);
                    }
                } else {
                    enqueue_server_socket_diagnostic(rt, socket);
                    net_emit(rt, server_object, "connection", vec![Value::Object(socket)]);
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            Ok(Some(rusty_sockets::AsyncEvent::Closed))
            | Ok(Some(rusty_sockets::AsyncEvent::Error(_))) => {
                if matches!(
                    rt.object_get(server_object, "__net_close_pending"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(
                        server_object,
                        "__net_close_listener_stopped",
                        Value::Boolean(true),
                    );
                } else {
                    remove_server_for_runtime(rt, sid);
                }
            }

            Ok(Some(rusty_sockets::AsyncEvent::Readable { .. })) => {}
            Ok(None) => {
                if matches!(
                    rt.object_get(server_object, "__net_close_pending"),
                    Value::Boolean(true)
                ) {
                    let _ = rusty_sockets::listener_stop_async(handle);
                    rt.set_engine_sentinel(
                        server_object,
                        "__net_close_listener_stopped",
                        Value::Boolean(true),
                    );
                    return Ok(true);
                }
            }
            Err(_) => {
                if matches!(
                    rt.object_get(server_object, "__net_close_pending"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(
                        server_object,
                        "__net_close_listener_stopped",
                        Value::Boolean(true),
                    );
                } else {
                    remove_server_for_runtime(rt, sid);
                }
            }
        }
    }

    poll_active_sockets(rt, true)
}

pub(crate) fn progress_pending_socket_write(rt: &mut Runtime, socket: ObjectRef) -> bool {
    let agent_id = rt.agent_id();

    if let Some(stream_id) = stream_id_of(rt, socket) {
        let _ = flush_pending_writes(rt, socket, stream_id);
    }
    let queued = NET_SOCKETS.with(|entries| {
        entries.borrow_mut().iter_mut().flatten().find_map(|entry| {
            (entry.agent_id == agent_id && entry.socket_object == socket)
                .then(|| {
                    entry
                        .write_queue
                        .pop_front()
                        .map(|write| (entry.stream_id, write))
                })
                .flatten()
        })
    });
    let Some((stream_id, mut write)) = queued else {

        let registered_empty = NET_SOCKETS.with(|entries| {
            entries.borrow().iter().flatten().any(|entry| {
                entry.agent_id == agent_id
                    && entry.socket_object == socket
                    && entry.write_queue.is_empty()
            })
        });
        if registered_empty {
            rt.object_set(socket, "bufferSize".into(), Value::Number(0.0));
            rt.object_set(socket, "writableLength".into(), Value::Number(0.0));
        }
        return false;
    };
    let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
    let result = rusty_sockets::stream_try_write(stream_id, &write.bytes[write.offset..]);
    let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
    match result {
        Ok(Some(count)) if count > 0 => {
            write.offset += count;
            if write.offset < write.bytes.len() {
                NET_SOCKETS.with(|entries| {
                    if let Some(entry) =
                        entries.borrow_mut().iter_mut().flatten().find(|entry| {
                            entry.agent_id == agent_id && entry.stream_id == stream_id
                        })
                    {
                        entry.write_queue.push_front(write);
                    }
                });
            }
            let remaining = NET_SOCKETS.with(|entries| {
                entries
                    .borrow()
                    .iter()
                    .flatten()
                    .filter(|entry| entry.agent_id == agent_id && entry.stream_id == stream_id)
                    .flat_map(|entry| entry.write_queue.iter())
                    .map(|queued| queued.bytes.len().saturating_sub(queued.offset))
                    .sum::<usize>() as f64
            });
            rt.object_set(socket, "bufferSize".into(), Value::Number(remaining));
            rt.object_set(socket, "writableLength".into(), Value::Number(remaining));
            let empty = NET_SOCKETS.with(|entries| {
                !entries.borrow().iter().flatten().any(|entry| {
                    entry.agent_id == agent_id
                        && entry.stream_id == stream_id
                        && !entry.write_queue.is_empty()
                })
            });
            if empty {
                net_emit(rt, socket, "__cruft_net_write_queue_empty", Vec::new());
            }
            socket_mark_activity(rt, stream_id);
            true
        }
        Ok(Some(_)) | Ok(None) | Err(_) => {
            NET_SOCKETS.with(|entries| {
                if let Some(entry) = entries
                    .borrow_mut()
                    .iter_mut()
                    .flatten()
                    .find(|entry| entry.agent_id == agent_id && entry.stream_id == stream_id)
                {
                    entry.write_queue.push_front(write);
                }
            });
            false
        }
    }
}

fn poll_active_sockets(rt: &mut Runtime, sticky_idle: bool) -> Result<bool, RuntimeError> {
    net_perf_add(|stats| stats.active_socket_polls += 1);

    let agent_id = rt.agent_id();
    let mut write_progressed = false;
    let queued = NET_SOCKETS.with(|sockets| {
        NET_WRITE_CURSOR.with(|cursor| {
            let mut sockets = sockets.borrow_mut();
            let len = sockets.len();
            if len == 0 {
                return None;
            }
            let start = cursor.get() % len;
            for offset in 0..len {
                let index = (start + offset) % len;
                let Some(entry) = sockets[index].as_mut() else {
                    continue;
                };

                if entry.agent_id != agent_id {
                    continue;
                }
                if let Some(write) = entry.write_queue.pop_front() {
                    cursor.set((index + 1) % len);
                    return Some((entry.stream_id, entry.socket_object, write));
                }
            }
            None
        })
    });
    if let Some((stream_id, socket, mut write)) = queued {
        let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
        let written = rusty_sockets::stream_try_write(stream_id, &write.bytes[write.offset..]);
        let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
        match written {
            Ok(Some(count)) => {
                write_progressed = count > 0;
                write.offset += count;
                if write.offset < write.bytes.len() {
                    NET_SOCKETS.with(|v| {
                        if let Some(entry) = v.borrow_mut().iter_mut().flatten().find(|entry| {
                            entry.agent_id == agent_id && entry.stream_id == stream_id
                        }) {
                            entry.write_queue.push_front(write);
                        }
                    });
                }
                let prior_queued = num_prop(rt, socket, "bufferSize");
                let queued = NET_SOCKETS.with(|entries| {
                    entries
                        .borrow()
                        .iter()
                        .flatten()
                        .filter(|entry| entry.agent_id == agent_id && entry.stream_id == stream_id)
                        .flat_map(|entry| entry.write_queue.iter())
                        .map(|queued| queued.bytes.len().saturating_sub(queued.offset))
                        .sum::<usize>() as f64
                });
                rt.object_set(socket, "bufferSize".into(), Value::Number(queued));
                rt.object_set(socket, "writableLength".into(), Value::Number(queued));
                if prior_queued >= num_prop(rt, socket, "highWaterMark")
                    && queued < num_prop(rt, socket, "highWaterMark")
                {
                    net_emit(rt, socket, "drain", Vec::new());
                }
                let queue_empty = NET_SOCKETS.with(|v| {
                    !v.borrow().iter().flatten().any(|entry| {
                        entry.agent_id == agent_id
                            && entry.stream_id == stream_id
                            && !entry.write_queue.is_empty()
                    })
                });
                if queue_empty {

                    net_emit(rt, socket, "__cruft_net_write_queue_empty", Vec::new());
                }
                socket_mark_activity(rt, stream_id);
            }
            Ok(None) => NET_SOCKETS.with(|v| {
                if let Some(entry) = v
                    .borrow_mut()
                    .iter_mut()
                    .flatten()
                    .find(|entry| entry.agent_id == agent_id && entry.stream_id == stream_id)
                {
                    entry.write_queue.push_front(write);
                }
            }),
            Err(_) => {}
        }
    }
    let finished = NET_SOCKETS.with(|v| {
        v.borrow_mut().iter_mut().flatten().find_map(|entry| {
            (entry.agent_id == agent_id && entry.finish_after_drain && entry.write_queue.is_empty())
                .then(|| {
                    entry.finish_after_drain = false;
                    (entry.stream_id, entry.socket_object, entry.eof_seen)
                })
        })
    });
    if let Some((stream_id, socket, eof_seen)) = finished {
        let _ = rusty_sockets::stream_shutdown_write(stream_id);
        net_emit(rt, socket, "finish", Vec::new());
        if eof_seen {
            rt.object_set(
                socket,
                "readyState".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
            );
            rt.object_set(socket, "writable".into(), Value::Boolean(false));
            emit_socket_close(rt, socket);
            let _ = rusty_sockets::handle_close(stream_id);
            remove_socket_by_stream(rt, stream_id);
        }
        return Ok(true);
    }

    if net_read_dispatch_trace_enabled() && {
        let n = NET_READ_DISPATCH_TRACE_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        n <= 32 || n.is_power_of_two()
    } {
        let inventory = NET_SOCKETS.with(|entries| {
            entries
                .borrow()
                .iter()
                .flatten()
                .filter(|entry| entry.agent_id == agent_id)
                .map(|entry| {
                    let refed = entry.refed;
                    let paused = matches!(
                        rt.object_get(entry.socket_object, "__net_paused"),
                        Value::Boolean(true)
                    );
                    format!("{}:refed={refed}:paused={paused}", entry.stream_id)
                })
                .collect::<Vec<_>>()
                .join(",")
        });
        eprintln!("[net-read-inventory] {inventory}");
    }

    let sockets: Vec<(usize, u64, usize, ObjectRef, Option<String>, bool)> =
        NET_SOCKETS.with(|v| {
            v.borrow()
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    s.as_ref().and_then(|s| {
                        (s.agent_id == agent_id
                            && !s.eof_seen
                            && !matches!(
                                rt.object_get(s.socket_object, "__net_paused"),
                                Value::Boolean(true)
                            ))
                        .then_some((
                            i,
                            s.stream_id,
                            s.realm,
                            s.socket_object,
                            s.encoding.clone(),
                            s.refed,
                        ))
                    })
                })
                .collect()
        });
    let has_refed_sockets = sockets.iter().any(|(_, _, _, _, _, refed)| *refed);
    for (idx, stream_id, realm, socket_object, _enc, _refed) in sockets {

        let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
        let read_start = net_perf_enabled().then(Instant::now);
        let read = rusty_sockets::stream_try_read(stream_id, 65536);
        if let Some(start) = read_start {
            net_perf_add(|stats| stats.read_ns += elapsed_ns(start));
        }
        let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
        match read {
            Ok(Some(bytes)) if !bytes.is_empty() => {
                let prior = rt.enter_realm(realm);
                let n = bytes.len();
                if net_read_dispatch_trace_enabled() {
                    let prefix_len = bytes.len().min(32);
                    let prefix = String::from_utf8_lossy(&bytes[..prefix_len])
                        .escape_default()
                        .to_string();
                    let onread = matches!(
                        rt.object_get(socket_object, "__net_onread"),
                        Value::Object(_)
                    );
                    let default_agent_bridge = matches!(
                        rt.object_get(socket_object, "__cruft_http_agent_default_bridge_stream"),
                        Value::Boolean(true)
                    );
                    let data_listener = net_has_listener(rt, socket_object, "data");
                    eprintln!(
                        "[net-read-dispatch] stream_id={stream_id} bytes={n} onread={onread} data_listener={data_listener} default_agent_bridge={default_agent_bridge} prefix={prefix}"
                    );
                }
                let materialize_start = net_perf_enabled().then(Instant::now);
                let prior_read = num_prop(rt, socket_object, "bytesRead");
                rt.object_set(
                    socket_object,
                    "bytesRead".into(),
                    Value::Number(prior_read + n as f64),
                );
                let enc = encoding_of(rt, socket_object);
                if let Value::Object(destination) =
                    rt.object_get(socket_object, "__net_pipe_destination")
                {
                    if let Some(destination_stream) = stream_id_of(rt, destination) {
                        socket_enqueue_write(rt, destination_stream, bytes.clone(), destination);
                    }
                }
                let chunk = match enc {
                    Some(e)
                        if matches!(
                            e.as_str().to_ascii_lowercase().as_str(),
                            "utf8" | "utf-8" | "ascii"
                        ) =>
                    {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            String::from_utf8_lossy(&bytes).into_owned(),
                        )))
                    }
                    _ => net_buffer_from_bytes(rt, &bytes),
                };
                rt.object_set(socket_object, "__net_pending_read".into(), chunk.clone());
                if let Value::Object(rs) = rt.object_get(socket_object, "_readableState") {
                    rt.object_set(rs, "length".into(), Value::Number(n as f64));
                }
                if let Some(start) = materialize_start {
                    net_perf_add(|stats| {
                        stats.reads += 1;
                        stats.read_bytes += n as u64;
                        stats.materialize_ns += elapsed_ns(start);
                    });
                }
                let readable_emit_start = net_perf_enabled().then(Instant::now);
                net_emit(rt, socket_object, "readable", Vec::new());
                if let Some(start) = readable_emit_start {
                    net_perf_add(|stats| stats.readable_emit_ns += elapsed_ns(start));
                }
                let onread = match rt.object_get(socket_object, "__net_onread") {
                    Value::Object(onread) => Some(onread),
                    _ => None,
                };
                if let Some(onread) = onread {
                    let buffer = match rt.object_get(onread, "buffer") {
                        callable if rt.is_callable(&callable) => rt
                            .call_function(callable, Value::Object(onread), Vec::new())
                            .unwrap_or(Value::Undefined),
                        value => value,
                    };
                    if let Value::Object(buffer) = &buffer {
                        for (index, byte) in bytes.iter().enumerate() {
                            let _ = rt.object_set_checked(
                                *buffer,
                                index.to_string(),
                                Value::Number(*byte as f64),
                            );
                        }
                    }
                    let callback = rt.object_get(onread, "callback");
                    let keep_reading = if rt.is_callable(&callback) {
                        !matches!(
                            rt.call_function(
                                callback,
                                Value::Object(socket_object),
                                vec![Value::Number(n as f64), buffer],
                            ),
                            Ok(Value::Boolean(false))
                        )
                    } else {
                        true
                    };
                    if !keep_reading {
                        rt.object_set(socket_object, "__net_refed".into(), Value::Boolean(false));
                        socket_set_refed(rt, socket_object, false);
                    }
                } else if !invoke_private_http_transport(
                    rt,
                    socket_object,
                    "data",
                    vec![chunk.clone()],
                ) {
                    let data_emit_start = net_perf_enabled().then(Instant::now);
                    net_emit(rt, socket_object, "data", vec![chunk]);
                    if let Some(start) = data_emit_start {
                        net_perf_add(|stats| stats.data_emit_ns += elapsed_ns(start));
                    }
                }
                net_perf_note_read();
                rt.exit_realm(prior);
                socket_mark_activity(rt, stream_id);
                return Ok(true);
            }
            Ok(Some(_)) => {

                let prior = rt.enter_realm(realm);

                let pending_outbound = NET_SOCKETS.with(|sockets| {
                    sockets
                        .borrow()
                        .get(idx)
                        .and_then(Option::as_ref)
                        .is_some_and(|entry| !entry.write_queue.is_empty())
                });
                if net_read_dispatch_trace_enabled() {
                    eprintln!(
                        "[net-read-eof] stream_id={stream_id} pending_outbound={pending_outbound}"
                    );
                }
                if pending_outbound {
                    rt.object_set(socket_object, "readable".into(), Value::Boolean(false));
                    rt.object_set(socket_object, "writable".into(), Value::Boolean(false));
                    rt.object_set(
                        socket_object,
                        "__net_had_error".into(),
                        Value::Boolean(true),
                    );
                    let error = net_error_object(rt, "ECONNRESET", "read ECONNRESET");
                    invoke_private_http_transport(rt, socket_object, "error", vec![error.clone()]);
                    net_emit(rt, socket_object, "error", vec![error]);
                    release_socket_handle_projection(rt, socket_object);
                    emit_socket_close(rt, socket_object);
                    rt.exit_realm(prior);
                    let _ = rusty_sockets::handle_close(stream_id);
                    remove_socket_by_stream(rt, stream_id);
                    return Ok(true);
                }
                let allow_half_open = matches!(
                    rt.object_get(socket_object, "allowHalfOpen"),
                    Value::Boolean(true)
                );
                rt.object_set(
                    socket_object,
                    "readyState".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        if allow_half_open {
                            "readOnly"
                        } else {
                            "closed"
                        },
                    ))),
                );
                rt.object_set(socket_object, "readable".into(), Value::Boolean(false));
                rt.object_set(
                    socket_object,
                    "__net_peer_ended".into(),
                    Value::Boolean(true),
                );
                if !allow_half_open {
                    rt.object_set(socket_object, "writable".into(), Value::Boolean(false));
                }

                rt.object_set(socket_object, "pending".into(), Value::Boolean(true));
                if let Value::Object(rs) = rt.object_get(socket_object, "_readableState") {
                    rt.object_set(rs, "ended".into(), Value::Boolean(true));
                    rt.object_set(rs, "endEmitted".into(), Value::Boolean(true));
                    rt.object_set(rs, "length".into(), Value::Number(0.0));
                }
                rt.object_set(socket_object, "readableEnded".into(), Value::Boolean(true));

                let auto_finish = !allow_half_open
                    && !matches!(
                        rt.object_get(socket_object, "__net_local_end"),
                        Value::Boolean(true)
                    );
                if !allow_half_open {
                    if let Value::Object(ws) = rt.object_get(socket_object, "_writableState") {
                        rt.object_set(ws, "ended".into(), Value::Boolean(true));
                        rt.object_set(ws, "finished".into(), Value::Boolean(true));
                    }
                    rt.object_set(socket_object, "writableEnded".into(), Value::Boolean(true));
                    rt.object_set(
                        socket_object,
                        "writableFinished".into(),
                        Value::Boolean(true),
                    );
                }
                net_emit(rt, socket_object, "end", Vec::new());
                if auto_finish {
                    rt.object_set(
                        socket_object,
                        "__net_local_end".into(),
                        Value::Boolean(true),
                    );
                    net_emit(rt, socket_object, "finish", Vec::new());
                }
                rt.exit_realm(prior);
                if allow_half_open {
                    let local_end_seen = matches!(
                        rt.object_get(socket_object, "__net_local_end"),
                        Value::Boolean(true)
                    );

                    let pending_outbound = NET_SOCKETS.with(|sockets| {
                        sockets
                            .borrow()
                            .get(idx)
                            .and_then(Option::as_ref)
                            .is_some_and(|entry| !entry.write_queue.is_empty())
                    });
                    if local_end_seen && !pending_outbound {
                        rt.object_set(
                            socket_object,
                            "readyState".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "closed",
                            ))),
                        );
                        rt.object_set(socket_object, "writable".into(), Value::Boolean(false));
                        release_socket_handle_projection(rt, socket_object);
                        emit_socket_close(rt, socket_object);
                        let _ = rusty_sockets::handle_close(stream_id);
                        remove_socket_by_stream(rt, stream_id);
                    } else {
                        NET_SOCKETS.with(|v| {
                            if let Some(entry) =
                                v.borrow_mut().get_mut(idx).and_then(Option::as_mut)
                            {
                                entry.eof_seen = true;

                                entry.refed = false;
                            }
                        });
                    }
                } else {
                    release_socket_handle_projection(rt, socket_object);
                    emit_socket_close(rt, socket_object);
                    let _ = rusty_sockets::handle_close(stream_id);
                    remove_socket_by_stream(rt, stream_id);
                }
                return Ok(true);
            }
            Ok(None) => {
                net_perf_add(|stats| stats.would_block += 1);

                if !matches!(
                    rt.object_get(socket_object, "__cruft_http_agent_default_bridge_stream"),
                    Value::Boolean(true)
                ) && !matches!(
                    rt.object_get(socket_object, "__cruft_http_owned_socket"),
                    Value::Boolean(true)
                ) {
                    let _ = rusty_sockets::stream_register_readable_indefinitely_with_waker(
                        stream_id,
                        listener_wake(rt),
                    );
                }
            }
            Err(error) => {
                if net_read_dispatch_trace_enabled() {
                    eprintln!("[net-read-error] stream_id={stream_id} error={error:?}");
                }
                let prior = rt.enter_realm(realm);
                rt.object_set(socket_object, "readable".into(), Value::Boolean(false));
                rt.object_set(socket_object, "writable".into(), Value::Boolean(false));
                if let Value::Object(rs) = rt.object_get(socket_object, "_readableState") {
                    rt.object_set(rs, "endEmitted".into(), Value::Boolean(true));
                    rt.object_set(rs, "length".into(), Value::Number(0.0));
                }
                if let Value::Object(ws) = rt.object_get(socket_object, "_writableState") {
                    rt.object_set(ws, "ended".into(), Value::Boolean(true));
                    rt.object_set(ws, "finished".into(), Value::Boolean(true));
                }

                rt.object_set(
                    socket_object,
                    "__net_had_error".into(),
                    Value::Boolean(true),
                );
                let error = net_error_object(rt, "ECONNRESET", "read ECONNRESET");
                invoke_private_http_transport(rt, socket_object, "error", vec![error.clone()]);
                net_emit(rt, socket_object, "error", vec![error]);
                release_socket_handle_projection(rt, socket_object);
                emit_socket_close(rt, socket_object);
                rt.exit_realm(prior);
                let _ = rusty_sockets::handle_close(stream_id);
                remove_socket_by_stream(rt, stream_id);
                return Ok(true);
            }
        }
    }

    let now = std::time::Instant::now();
    let timed_out: Vec<(
        usize,
        ObjectRef,
        Option<rusty_js_runtime::interp::CompartmentContinuationPolicy>,
    )> = NET_SOCKETS.with(|v| {
        let mut out = Vec::new();
        for s in v.borrow_mut().iter_mut().flatten() {
            if s.agent_id != agent_id {
                continue;
            }
            if let Some(ms) = s.timeout_ms {
                let elapsed_ms = now.duration_since(s.last_activity).as_millis() as u64;

                if !s.timeout_fired && elapsed_ms >= ms {
                    s.timeout_fired = true;
                    out.push((s.realm, s.socket_object, s.continuation_policy));
                }
            }
        }
        out
    });
    if !timed_out.is_empty() {
        for (realm, socket_object, policy) in timed_out {
            let prior = rt.enter_realm(realm);
            let policy = policy
                .or_else(|| crate::http::continuation_policy_for_timeout_socket(rt, socket_object));
            let prior_policy = rt.set_active_compartment_continuation_policy(policy);
            let result = net_emit_result(rt, socket_object, "timeout", Vec::new());
            rt.set_active_compartment_continuation_policy(prior_policy);
            rt.exit_realm(prior);
            result?;
        }
        return Ok(true);
    }

    if write_progressed {
        return Ok(true);
    }

    if sticky_idle && has_refed_sockets {
        std::thread::sleep(std::time::Duration::from_millis(2));

        return Ok(false);
    }
    Ok(false)
}

fn make_net_namespace(rt: &mut Runtime, net_cap: caps::Net) -> ObjectRef {
    let net = new_object(rt);

    register_method(rt, net, "isIPv4", |rt, args| {
        let s = net_address_text(rt, args.first())?;
        Ok(Value::Boolean(Ipv4Addr::from_str(&s).is_ok()))
    });
    register_method(rt, net, "isIPv6", |rt, args| {
        Ok(Value::Boolean(is_node_ipv6(&net_address_text(
            rt,
            args.first(),
        )?)))
    });
    register_method(rt, net, "isIP", |rt, args| {
        let s = net_address_text(rt, args.first())?;
        let v = if Ipv4Addr::from_str(&s).is_ok() {
            4.0
        } else if is_node_ipv6(&s) {
            6.0
        } else {
            0.0
        };
        Ok(Value::Number(v))
    });

    let cap_for_create = net_cap.clone();
    register_method(rt, net, "createServer", move |rt, args| {

        if let Some(first) = args.first() {
            if !rt.is_callable(first) && !matches!(first, Value::Object(_)) {
                return Err(invalid_arg_type(
                    rt,
                    "The \"options\" argument must be of type object",
                ));
            }
        }
        let listener = args
            .iter()
            .find(|v| rt.is_callable(v))
            .cloned()
            .unwrap_or(Value::Undefined);
        let allow_half_open = args
            .iter()
            .find_map(|value| match value {
                Value::Object(options) => {
                    Some(value_is_truthy(&rt.object_get(*options, "allowHalfOpen")))
                }
                _ => None,
            })
            .unwrap_or(false);
        let block_list = args.iter().find_map(|value| match value {
            Value::Object(options) => match rt.object_get(*options, "blockList") {
                Value::Object(block_list) if rt.obj(block_list).has_own_str("__block_list") => {
                    Some(block_list)
                }
                _ => None,
            },
            _ => None,
        });
        let server = make_server(
            rt,
            listener,
            allow_half_open,
            block_list,
            cap_for_create.clone(),
        );
        apply_server_options(rt, server, args);
        Ok(Value::Object(server))
    });
    let cap_for_server_ctor = net_cap.clone();
    let server_ctor = make_callable(rt, "Server", move |rt, args| {
        let listener = args
            .iter()
            .find(|v| rt.is_callable(v))
            .cloned()
            .unwrap_or(Value::Undefined);
        let allow_half_open = args
            .iter()
            .find_map(|value| match value {
                Value::Object(options) => {
                    Some(value_is_truthy(&rt.object_get(*options, "allowHalfOpen")))
                }
                _ => None,
            })
            .unwrap_or(false);
        let block_list = args.iter().find_map(|value| match value {
            Value::Object(options) => match rt.object_get(*options, "blockList") {
                Value::Object(block_list) if rt.obj(block_list).has_own_str("__block_list") => {
                    Some(block_list)
                }
                _ => None,
            },
            _ => None,
        });
        let server = make_server(
            rt,
            listener,
            allow_half_open,
            block_list,
            cap_for_server_ctor.clone(),
        );
        apply_server_options(rt, server, args);
        Ok(Value::Object(server))
    });
    make_ctor_subclassable_ee(rt, server_ctor);
    rt.object_set(net, "Server".into(), Value::Object(server_ctor));

    if let Value::Object(sp) = rt.object_get(server_ctor, "prototype") {
        rt.engine_helpers
            .insert("__host_net_server_proto".into(), Value::Object(sp));
    }

    let cap_for_bound_socket = net_cap.clone();
    let bound_socket_ctor = make_callable(rt, "BoundSocket", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => new_object(rt),
        };
        let options = match args.first() {
            Some(Value::Object(options)) => *options,
            _ => {
                return Err(invalid_arg_type(
                    rt,
                    "The \"options\" argument must be of type object",
                ))
            }
        };
        let port = match rt.object_get(options, "port") {
            Value::Number(port)
                if port.is_finite() && port.fract() == 0.0 && (0.0..=65535.0).contains(&port) =>
            {
                port
            }
            _ => {
                return Err(invalid_arg_type(
                    rt,
                    "The \"port\" option must be a valid port number",
                ))
            }
        };
        let host = match rt.object_get(options, "host") {
            Value::Undefined => "127.0.0.1".to_string(),
            Value::String(host) => host.to_string(),
            _ => {
                return Err(invalid_arg_type(
                    rt,
                    "The \"host\" option must be of type string",
                ))
            }
        };
        let server = make_server(
            rt,
            Value::Undefined,
            false,
            None,
            cap_for_bound_socket.clone(),
        );
        let listen_options = new_object(rt);
        rt.object_set(listen_options, "port".into(), Value::Number(port));
        rt.object_set(listen_options, "host".into(), js_string(&host));
        let listen = rt.object_get(server, "listen");
        rt.call_function(
            listen,
            Value::Object(server),
            vec![Value::Object(listen_options)],
        )?;
        if let Value::Object(net) = rt.global_get("net") {
            if let Value::Object(constructor) = rt.object_get(net, "BoundSocket") {
                if let Value::Object(prototype) = rt.object_get(constructor, "prototype") {
                    let _ = rt.ordinary_set_prototype_of(this, Some(prototype));
                }
            }
        }
        rt.set_engine_sentinel(this, "__net_bound_socket_server", Value::Object(server));
        rt.set_engine_sentinel(this, "__net_bound_socket", Value::Boolean(true));
        install_bound_socket_methods(rt, this);
        Ok(Value::Object(this))
    });
    let bound_socket_proto = new_object(rt);
    rt.object_set(
        bound_socket_proto,
        "constructor".into(),
        Value::Object(bound_socket_ctor),
    );
    rt.object_set(
        bound_socket_ctor,
        "prototype".into(),
        Value::Object(bound_socket_proto),
    );
    rt.object_set(net, "BoundSocket".into(), Value::Object(bound_socket_ctor));

    let cap_for_connect = net_cap.clone();
    register_method(rt, net, "connect", move |rt, args| {
        do_connect(rt, args, &cap_for_connect, None)
    });
    let cap_for_create_conn = net_cap.clone();
    register_method(rt, net, "createConnection", move |rt, args| {
        do_connect(rt, args, &cap_for_create_conn, None)
    });

    let cap_for_socket = net_cap.clone();
    let socket_ctor = make_callable(rt, "Socket", move |rt, args| {
        if let Some(Value::Object(options)) = args.first() {

            for key in ["objectMode", "readableObjectMode", "writableObjectMode"] {
                if value_is_truthy(&rt.object_get(*options, key)) {
                    return Err(invalid_arg_value(
                        rt,
                        &format!("The property 'options.{key}' is not supported. Received true"),
                    ));
                }
            }
            match rt.object_get(*options, "fd") {
                Value::Undefined => {}
                Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0 => {}
                Value::Number(fd) => {
                    return Err(out_of_range(
                        rt,
                        &format!(
                            "The value of \"options.fd\" is out of range. It must be a non-negative integer. Received {fd}"
                        ),
                    ))
                }
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"options.fd\" property must be of type number",
                    ))
                }
            }
        }
        let obj = new_object(rt);
        install_emitter(rt, obj);
        attach_socket_prototype(rt, obj);
        install_socket_high_water_marks(
            rt,
            obj,
            match args.first() {
                Some(Value::Object(options)) => Some(*options),
                _ => None,
            },
        );
        install_socket_unref_timer(rt, obj);
        rt.set_engine_sentinel(obj, "__cruft_net_socket", Value::Boolean(true));
        set_timeout_handle_projection(rt, obj, None);

        rt.object_set(
            obj,
            "readyState".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("open"))),
        );
        rt.object_set(obj, "connecting".into(), Value::Boolean(false));
        rt.object_set(obj, "pending".into(), Value::Boolean(true));
        rt.object_set(obj, "destroyed".into(), Value::Boolean(false));
        rt.object_set(obj, "readable".into(), Value::Boolean(true));
        rt.object_set(obj, "writable".into(), Value::Boolean(true));
        let allow_half_open = match args.first() {
            Some(Value::Object(options)) => {
                let option = rt.object_get(*options, "allowHalfOpen");
                value_is_truthy(&option)
            }
            _ => false,
        };

        rt.obj_mut(obj)
            .set_own("allowHalfOpen".into(), Value::Boolean(allow_half_open));

        let on_readable_stream_end = make_callable(rt, "onReadableStreamEnd", |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                if !matches!(rt.object_get(this, "allowHalfOpen"), Value::Boolean(true)) {
                    rt.object_set(this, "__net_peer_ended".into(), Value::Boolean(true));
                }
            }
            Ok(Value::Undefined)
        });
        let on = rt.object_get(obj, "on");
        if rt.is_callable(&on) {
            let _ = rt.call_function(
                on,
                Value::Object(obj),
                vec![js_string("end"), Value::Object(on_readable_stream_end)],
            );
        }

        rt.object_set(obj, "__net_refed".into(), Value::Boolean(true));
        rt.object_set(obj, "bytesRead".into(), Value::Number(0.0));
        rt.object_set(obj, "bytesWritten".into(), Value::Number(0.0));
        let high_water_mark = match args.first() {
            Some(Value::Object(options)) => match rt.object_get(*options, "highWaterMark") {
                Value::Number(value) if value.is_finite() && value >= 0.0 => value,
                _ => 16.0 * 1024.0,
            },
            _ => 16.0 * 1024.0,
        };
        if let Some(Value::Object(options)) = args.first() {
            if let Value::Number(fd) = rt.object_get(*options, "fd") {
                if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0 {
                    rt.object_set(obj, "__net_pending_fd".into(), Value::Number(fd));
                    if let Value::Object(handle) = rt.object_get(obj, "_handle") {
                        rt.object_set(handle, "fd".into(), Value::Number(fd));
                    }
                }
            }
        }
        rt.object_set(obj, "highWaterMark".into(), Value::Number(high_water_mark));
        rt.object_set(obj, "bufferSize".into(), Value::Number(0.0));
        rt.object_set(obj, "writableLength".into(), Value::Number(0.0));
        let supplied_handle = match args.first() {
            Some(Value::Object(options)) => match rt.object_get(*options, "handle") {
                Value::Object(handle) => Some(handle),
                _ => None,
            },
            _ => None,
        };
        if let Some(handle) = supplied_handle {
            crate::node_stubs::install_tcp_wrap_handle_prototype(rt, handle);
            rt.object_set(obj, "_handle".into(), Value::Object(handle));
        } else {

            rt.object_set(obj, "_handle".into(), Value::Null);
        }

        register_method(rt, obj, "address", |rt, _a| {
            Ok(Value::Object(new_object(rt)))
        });
        let cap = cap_for_socket.clone();
        register_method(rt, obj, "connect", move |rt, args| {

            let this = match rt.current_this() {
                Value::Object(this) => this,
                _ => return Ok(rt.current_this()),
            };
            let _ = do_connect(rt, args, &cap, Some(this))?;
            Ok(rt.current_this())
        });
        for noop in ["setKeepAlive", "destroySoon"] {
            register_method(rt, obj, noop, |rt, _a| Ok(rt.current_this()));
        }
        register_method(rt, obj, "setNoDelay", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                other => return Ok(other),
            };
            let enable = args.first().map(value_is_truthy).unwrap_or(true);

            let already_installed = matches!(rt.object_get(this, "__net_nodelay"), Value::Boolean(current) if current == enable)
                || (matches!(rt.object_get(this, "__net_nodelay"), Value::Undefined) && !enable);
            rt.object_set(this, "__net_nodelay".into(), Value::Boolean(enable));
            if !already_installed {
                if let Value::Object(handle) = rt.object_get(this, "_handle") {
                    let method = rt.object_get(handle, "setNoDelay");
                    if rt.is_callable(&method) {
                        let _ = rt.call_function(
                            method,
                            Value::Object(handle),
                            vec![Value::Boolean(enable)],
                        );
                    }
                }
            }
            Ok(Value::Object(this))
        });
        register_method(rt, obj, "setTimeout", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                other => return Ok(other),
            };
            let ms = match args.first() {
                Some(Value::Number(ms)) if ms.is_finite() && *ms >= 0.0 => *ms as u64,
                Some(Value::Number(ms)) => {
                    return Err(out_of_range(
                        rt,
                        &format!("The value of \"msecs\" is out of range. Received {ms}"),
                    ))
                }
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"msecs\" argument must be of type number",
                    ))
                }
            };
            if let Some(callback) = args.get(1) {
                if !matches!(callback, Value::Undefined) && !rt.is_callable(callback) {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"callback\" argument must be of type function",
                    ));
                }
            }
            rt.object_set(this, "timeout".into(), Value::Number(ms as f64));
            if let Some(sid) = stream_id_of(rt, this) {
                socket_set_timeout(rt, sid, ms);
                if matches!(
                    rt.object_get(this, "__cruft_http_owned_socket"),
                    Value::Boolean(true)
                ) {
                    crate::http::set_http_owned_socket_timeout(rt, sid, this, ms);
                }
                set_timeout_handle_projection(rt, this, (ms > 0).then_some(ms));
            } else if ms > 0
                && !matches!(
                    rt.object_get(this, "__net_pending_timeout"),
                    Value::Object(_)
                )
            {
                let socket = this;
                let timeout_callback = make_callable(rt, "netSocketTimeout", move |rt, _args| {
                    if stream_id_of(rt, socket).is_none()
                        && !matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true))
                    {
                        net_emit(rt, socket, "timeout", Vec::new());
                    }
                    Ok(Value::Undefined)
                });
                rt.object_set(
                    timeout_callback,
                    "__net_timeout_socket".into(),
                    Value::Object(socket),
                );
                let timer = rt.global_get("setTimeout");
                if rt.is_callable(&timer) {
                    if let Ok(handle) = rt.call_function(
                        timer,
                        Value::Undefined,
                        vec![Value::Object(timeout_callback), Value::Number(ms as f64)],
                    ) {
                        if let Value::Object(handle) = handle {
                            let unref = rt.object_get(handle, "unref");
                            if rt.is_callable(&unref) {
                                let _ = rt.call_function(unref, Value::Object(handle), Vec::new());
                            }
                            rt.object_set(
                                this,
                                "__net_pending_timeout".into(),
                                Value::Object(handle),
                            );
                        }
                    }
                }
            }
            if let Some(callback) = args
                .get(1)
                .filter(|callback| rt.is_callable(callback))
                .cloned()
            {
                let on = rt.object_get(this, "once");
                let _ = rt.call_function(
                    on,
                    Value::Object(this),
                    vec![js_string("timeout"), callback],
                );
            }
            Ok(Value::Object(this))
        });
        register_method(rt, obj, "setTypeOfService", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                other => return Ok(other),
            };
            let tos = match args.first() {
                Some(Value::Number(value)) if value.is_finite() && value.fract() == 0.0 => *value,
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "The \"tos\" argument must be of type number",
                    ))
                }
            };
            if !(0.0..=255.0).contains(&tos) {
                return Err(out_of_range(
                    rt,
                    &format!("The value of \"tos\" is out of range. Received {tos}"),
                ));
            }

            rt.object_set(this, "__net_tos".into(), Value::Number(tos));
            Ok(Value::Object(this))
        });
        register_method(rt, obj, "getTypeOfService", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                _ => return Ok(Value::Number(0.0)),
            };
            Ok(match rt.object_get(this, "__net_tos") {
                Value::Number(tos) => Value::Number(tos),
                _ => Value::Number(0.0),
            })
        });
        register_method(rt, obj, "pause", |rt, _a| {
            if let Value::Object(this) = rt.current_this() {

                rt.object_set(this, "__net_paused".into(), Value::Boolean(true));
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "resume", |rt, _a| {
            if let Value::Object(this) = rt.current_this() {
                rt.object_set(this, "__net_paused".into(), Value::Undefined);
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "ref", |rt, _a| {
            if let Value::Object(this) = rt.current_this() {
                socket_call_handle_liveness(rt, this, "ref");
                rt.object_set(this, "__net_refed".into(), Value::Boolean(true));
                socket_set_refed(rt, this, true);
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "unref", |rt, _a| {
            if let Value::Object(this) = rt.current_this() {
                socket_call_handle_liveness(rt, this, "unref");
                rt.object_set(this, "__net_refed".into(), Value::Boolean(false));
                socket_set_refed(rt, this, false);
            }
            Ok(rt.current_this())
        });

        register_method(rt, obj, "write", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                _ => return Ok(Value::Boolean(false)),
            };
            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                if let Some(callback) = args
                    .iter()
                    .rev()
                    .find(|value| rt.is_callable(value))
                    .cloned()
                {
                    let error = net_error_object(
                        rt,
                        "ERR_STREAM_DESTROYED",
                        "Cannot call write after a stream was destroyed",
                    );
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Undefined,
                        vec![error],
                        None,
                    )?;
                }
                return Ok(Value::Boolean(false));
            }
            if matches!(
                rt.object_get(this, "__net_peer_ended"),
                Value::Boolean(true)
            ) && !matches!(rt.object_get(this, "allowHalfOpen"), Value::Boolean(true))
            {
                let callback = args
                    .iter()
                    .rev()
                    .find(|value| rt.is_callable(value))
                    .cloned();
                socket_reject_terminal_write(
                    rt,
                    this,
                    callback,
                    matches!(rt.object_get(this, "__net_local_end"), Value::Boolean(true)),
                );
                return Ok(Value::Boolean(false));
            }
            if let Some(value) = args.first() {
                let callback = args
                    .iter()
                    .rev()
                    .find(|value| rt.is_callable(value))
                    .cloned();
                let bytes = socket_write_bytes(rt, value, encoding_of(rt, this).as_deref())?;
                if let Some(stream_id) = stream_id_of(rt, this) {
                    socket_enqueue_write(rt, stream_id, bytes, this);
                    socket_mark_activity(rt, stream_id);
                    if let Some(callback) = callback {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Object(this),
                            Vec::new(),
                            None,
                        )?;
                    }
                } else {
                    append_pending_write(rt, this, value.clone(), callback);
                }
            }
            Ok(Value::Boolean(
                num_prop(rt, this, "bufferSize") < num_prop(rt, this, "highWaterMark"),
            ))
        });
        register_method(rt, obj, "end", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                let stream_id = stream_id_of(rt, this);
                if let Some(value) = args.first().filter(|value| !rt.is_callable(value)) {
                    let callback = args
                        .iter()
                        .rev()
                        .find(|value| rt.is_callable(value))
                        .cloned();
                    if let Some(stream_id) = stream_id {
                        let bytes =
                            socket_write_bytes(rt, value, encoding_of(rt, this).as_deref())?;
                        if matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {
                            let _ = rusty_sockets::stream_write_all(stream_id, &bytes);
                        } else {
                            socket_enqueue_write(rt, stream_id, bytes, this);
                            socket_mark_activity(rt, stream_id);
                        }
                        if let Some(callback) = callback {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                callback,
                                Value::Object(this),
                                Vec::new(),
                                None,
                            )?;
                        }
                    } else {
                        append_pending_write(rt, this, value.clone(), callback);
                    }
                }
                rt.object_set(this, "__net_pending_end".into(), Value::Boolean(true));
                rt.object_set(this, "__net_local_end".into(), Value::Boolean(true));
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                if let Some(stream_id) = stream_id {
                    let agent_id = rt.agent_id();
                    NET_SOCKETS.with(|sockets| {
                        if let Some(entry) =
                            sockets.borrow_mut().iter_mut().flatten().find(|entry| {
                                entry.agent_id == agent_id && entry.stream_id == stream_id
                            })
                        {
                            entry.finish_after_drain = true;
                        }
                    });
                    rt.object_set(this, "__net_pending_end".into(), Value::Undefined);
                    if matches!(rt.object_get(this, "__net_tls_taken"), Value::Boolean(true)) {
                        let _ = rusty_sockets::stream_shutdown_write(stream_id);
                        let _ = rusty_sockets::handle_close(stream_id);
                        rt.set_engine_sentinel(this, "__net_stream_id", Value::Undefined);
                    } else if args.is_empty() {
                        let _ = rusty_sockets::stream_shutdown_write(stream_id);
                    }
                }

                if stream_id.is_none() {
                    if let Some(callback) = args
                        .iter()
                        .rev()
                        .find(|value| rt.is_callable(value))
                        .cloned()
                    {
                        let mut roots = vec![this];
                        if let Value::Object(callback_object) = callback {
                            roots.push(callback_object);
                        }
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "net.socket unconnected end callback",
                            roots,
                            move |rt| {
                                net_emit(rt, this, "finish", Vec::new());
                                crate::host_callback::deliver_user_callback(
                                    rt,
                                    callback,
                                    Value::Object(this),
                                    Vec::new(),
                                    None,
                                )?;
                                Ok(())
                            },
                        );
                    }
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "setEncoding", |rt, a| {
            if let (Value::Object(this), Some(Value::String(e))) = (rt.current_this(), a.first()) {
                rt.object_set(this, "__net_encoding".into(), Value::String(e.clone()));
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "cork", |_rt, _a| Ok(Value::Undefined));
        register_method(rt, obj, "uncork", |_rt, _a| Ok(Value::Undefined));
        register_method(rt, obj, "pipe", |rt, a| {
            let source = match rt.current_this() {
                Value::Object(source) => source,
                other => return Ok(other),
            };
            let destination = match a.first() {
                Some(Value::Object(destination)) => *destination,
                _ => return Ok(rt.current_this()),
            };
            rt.object_set(
                source,
                "__net_pipe_destination".into(),
                Value::Object(destination),
            );
            let forward = make_callable(rt, "netPipeData", move |rt, args| {
                let write = rt.object_get(destination, "write");
                if rt.is_callable(&write) {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        write,
                        Value::Object(destination),
                        args.to_vec(),
                        None,
                    )?;
                }
                Ok(Value::Undefined)
            });
            let finish = make_callable(rt, "netPipeEnd", move |rt, _args| {
                let end = rt.object_get(destination, "end");
                if rt.is_callable(&end) {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        end,
                        Value::Object(destination),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(Value::Undefined)
            });
            let on = rt.object_get(source, "on");
            if rt.is_callable(&on) {
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(source),
                    vec![js_string("data"), Value::Object(forward)],
                );
                let _ = rt.call_function(
                    on,
                    Value::Object(source),
                    vec![js_string("end"), Value::Object(finish)],
                );
            }
            Ok(Value::Object(destination))
        });
        register_method(rt, obj, "unpipe", |rt, _a| Ok(rt.current_this()));
        register_method(rt, obj, "destroy", |rt, a| {
            if let Value::Object(this) = rt.current_this() {

                if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                    return Ok(rt.current_this());
                }
                let destroy_error = match a.first() {
                    Some(v @ Value::Object(_)) => Some(v.clone()),
                    _ => None,
                };
                if let Some(sid) = stream_id_of(rt, this) {
                    remove_socket_by_stream(rt, sid);
                    let _ = rusty_sockets::stream_shutdown_write(sid);
                    let _ = rusty_sockets::handle_close(sid);
                }
                let pending_callbacks: Vec<Value> =
                    match rt.object_get(this, "__net_pending_writes") {
                        Value::Object(queue) => (0..rt.array_length(queue))
                            .filter_map(|index| match rt.object_get(queue, &index.to_string()) {
                                Value::Object(entry) => {
                                    let callback = rt.object_get(entry, "callback");
                                    rt.is_callable(&callback).then_some(callback)
                                }
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                rt.object_set(this, "__net_pending_writes".into(), Value::Undefined);
                rt.object_set(
                    this,
                    "readyState".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
                );
                rt.object_set(this, "readable".into(), Value::Boolean(false));
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                rt.object_set(this, "destroyed".into(), Value::Boolean(true));
                for callback in pending_callbacks {
                    let error = net_error_object(
                        rt,
                        "ERR_SOCKET_CLOSED_BEFORE_CONNECTION",
                        "Socket closed before the connection was established",
                    );
                    let mut roots = vec![this];
                    if let Value::Object(callback_object) = callback {
                        roots.push(callback_object);
                    }
                    if let Value::Object(error_object) = error {
                        roots.push(error_object);
                    }
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "net.socket pending write destroy callback",
                        roots,
                        move |rt| {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                callback,
                                Value::Object(this),
                                vec![error],
                                None,
                            )?;
                            Ok(())
                        },
                    );
                }
                if let Some(err) = destroy_error {
                    net_emit(rt, this, "error", vec![err]);
                }
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "net.socket.destroy.close",
                    vec![this],
                    move |rt| emit_socket_close_result(rt, this),
                );
            }
            Ok(rt.current_this())
        });
        register_method(rt, obj, "resetAndDestroy", |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                    return Ok(rt.current_this());
                }
                if let Some(sid) = stream_id_of(rt, this) {
                    remove_socket_by_stream(rt, sid);
                    reset_stream(sid);
                } else {

                    let error = match rusty_js_runtime::intrinsics::make_error_instance(
                        rt,
                        "Error",
                        "Socket is closed",
                    ) {
                        Some(error) => {
                            rt.object_set(error, "code".into(), js_string("ERR_SOCKET_CLOSED"));
                            Value::Object(error)
                        }
                        None => net_error_object(rt, "ERR_SOCKET_CLOSED", "Socket is closed"),
                    };
                    let mut roots = vec![this];
                    if let Value::Object(error_object) = error {
                        roots.push(error_object);
                    }
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "net.socket unconnected reset error",
                        roots,
                        move |rt| {
                            net_emit(rt, this, "error", vec![error]);
                            Ok(())
                        },
                    );
                }
                rt.object_set(this, "readable".into(), Value::Boolean(false));
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                rt.object_set(this, "destroyed".into(), Value::Boolean(true));
                rt.object_set(
                    this,
                    "readyState".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("closed"))),
                );
                emit_socket_close(rt, this);
            }
            Ok(rt.current_this())
        });
        #[cfg(unix)]
        if let Some(Value::Object(options)) = args.first() {
            if let Value::Number(fd) = rt.object_get(*options, "fd") {
                if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0 {
                    let stream_id = unsafe { rusty_sockets::stream_adopt_pipe_fd(fd as i32) }
                        .or_else(|_| unsafe { rusty_sockets::stream_adopt_unix_fd(fd as i32) });
                    if let Ok(stream_id) = stream_id {
                        make_socket_into(rt, stream_id, rt.current_realm, obj, true);
                        rt.set_engine_sentinel(obj, "__net_pending_fd", Value::Undefined);
                    }
                }
            }
        }
        if let Some(Value::Object(options)) = args.first() {
            if let Value::Object(signal) = rt.object_get(*options, "signal") {
                install_socket_abort_signal(rt, obj, signal);
            }
        }
        Ok(Value::Object(obj))
    });
    make_ctor_subclassable_ee(rt, socket_ctor);
    rt.object_set(net, "Socket".into(), Value::Object(socket_ctor));
    if let Value::Object(sp) = rt.object_get(socket_ctor, "prototype") {
        rt.define_global_property("__cruft_net_socket_proto", Value::Object(sp));
    }

    if let Value::Object(socket_proto) = rt.object_get(socket_ctor, "prototype") {
        register_method(rt, socket_proto, "pipe", |rt, args| {
            let source = match rt.current_this() {
                Value::Object(source) => source,
                other => return Ok(other),
            };
            let destination = match args.first() {
                Some(Value::Object(destination)) => *destination,
                _ => return Ok(Value::Object(source)),
            };
            rt.object_set(
                source,
                "__net_pipe_destination".into(),
                Value::Object(destination),
            );
            Ok(Value::Object(destination))
        });
        let cap_for_proto_connect = net_cap.clone();
        register_method(rt, socket_proto, "connect", move |rt, args| {
            let this = match rt.current_this() {
                Value::Object(this) => this,
                _ => return Ok(rt.current_this()),
            };
            let _ = do_connect(rt, args, &cap_for_proto_connect, Some(this))?;
            Ok(rt.current_this())
        });

        let ctor_for_connect = socket_ctor;
        register_method(rt, net, "connect", move |rt, args| {
            let socket = match rt.call_function(
                Value::Object(ctor_for_connect),
                Value::Undefined,
                Vec::new(),
            )? {
                Value::Object(socket) => socket,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "net.Socket did not construct an object".into(),
                    ))
                }
            };
            let connect = rt.object_get(socket_proto, "connect");
            let _ = rt.call_function(connect, Value::Object(socket), args.to_vec())?;
            Ok(Value::Object(socket))
        });

        let ctor_for_create_connection = socket_ctor;
        let cap_for_create_connection = net_cap.clone();
        register_method(rt, net, "createConnection", move |rt, args| {
            let socket = match rt.call_function(
                Value::Object(ctor_for_create_connection),
                Value::Undefined,
                Vec::new(),
            )? {
                Value::Object(socket) => socket,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "net.Socket did not construct an object".into(),
                    ))
                }
            };

            do_connect(rt, args, &cap_for_create_connection, Some(socket))
        });
    }

    net
}

pub fn install(rt: &mut Runtime) {

    let net = make_net_namespace(rt, caps::Net::none());
    {
        let c = crate::register::make_callable(rt, "BlockList", |rt, _a| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => new_object(rt),
            };
            rt.set_engine_sentinel(this, "__block_list", Value::Boolean(true));
            set_blocklist_rules(rt, this, Vec::new());
            let handle = new_object(rt);
            rt.set_engine_sentinel(handle, "__blocklist_owner", Value::Object(this));
            register_method(rt, handle, "check", |rt, args| {
                let owner = match rt.current_this() {
                    Value::Object(handle) => match rt.object_get(handle, "__blocklist_owner") {
                        Value::Object(owner) if rt.obj(owner).has_own_str("__block_list") => owner,
                        _ => return Err(invalid_arg_type(rt, "invalid BlockList handle")),
                    },
                    _ => return Err(invalid_arg_type(rt, "invalid BlockList handle")),
                };
                let Value::Object(address) = args.first().cloned().unwrap_or(Value::Undefined)
                else {
                    return Err(invalid_arg_type(rt, "address must be a SocketAddress"));
                };
                let Some((raw, family)) = socket_address_parts(rt, address) else {
                    return Err(invalid_arg_type(rt, "address must be a SocketAddress"));
                };
                Ok(Value::Boolean(
                    blocklist_rules(rt, owner)
                        .iter()
                        .any(|rule| blocklist_rule_matches(rule, &raw, family)),
                ))
            });
            register_method(rt, handle, "checkString", |rt, args| {
                let owner = match rt.current_this() {
                    Value::Object(handle) => match rt.object_get(handle, "__blocklist_owner") {
                        Value::Object(owner) if rt.obj(owner).has_own_str("__block_list") => owner,
                        _ => return Err(invalid_arg_type(rt, "invalid BlockList handle")),
                    },
                    _ => return Err(invalid_arg_type(rt, "invalid BlockList handle")),
                };
                let Value::String(address) = args.first().cloned().unwrap_or(Value::Undefined)
                else {
                    return Err(invalid_arg_type(rt, "address must be a string"));
                };
                let family = match args.get(1) {
                    Some(Value::Number(family)) if *family == 10.0 => BlockFamily::V6,
                    Some(Value::Number(_)) | None | Some(Value::Undefined) => BlockFamily::V4,
                    _ => return Err(invalid_arg_type(rt, "family must be a number")),
                };
                Ok(Value::Boolean(blocklist_rules(rt, owner).iter().any(
                    |rule| blocklist_rule_matches(rule, address.as_str(), family),
                )))
            });
            let handle_symbol = blocklist_handle_symbol(rt);
            rt.obj_mut(this).properties.insert(
                PropertyKey::Symbol(handle_symbol),
                PropertyDescriptor {
                    value: Value::Object(handle),
                    writable: false,
                    enumerable: false,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
            Ok(Value::Object(this))
        });
        let p = new_object(rt);
        rt.object_set(p, "constructor".into(), Value::Object(c));
        let size_getter = crate::register::make_callable(rt, "get size", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            Ok(Value::Number(blocklist_rules(rt, this).len() as f64))
        });
        rt.obj_mut(p).dict_mut().insert(
            PropertyKey::String("size".into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: false,
                configurable: true,
                getter: Some(Value::Object(size_getter)),
                setter: None,
            },
        );
        register_method(rt, p, "addAddress", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let (raw, inferred) = address_arg(rt, args.first())?;
            let family = family_from_arg(rt, args.get(1), inferred)?;
            let Some((canon_family, _, canon)) = normalize_addr(&raw, family) else {
                return Err(invalid_arg_value(rt, "invalid IP address"));
            };
            let mut rules = blocklist_rules(rt, this);
            let rule = format!("Address: {} {}", family_label(canon_family), canon);

            if !rules.iter().any(|existing| existing == &rule) {
                rules.insert(0, rule);
            }
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "addAddresses", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let Value::Object(addresses) = args.first().cloned().unwrap_or(Value::Undefined) else {
                return Err(invalid_arg_type(rt, "addresses must be an array"));
            };
            if !matches!(rt.obj(addresses).internal_kind, InternalKind::Array) {
                return Err(invalid_arg_type(rt, "addresses must be an array"));
            }
            for index in 0..rt.array_length(addresses) {
                let address = rt.object_get(addresses, &index.to_string());
                let (raw, inferred) = address_arg(rt, Some(&address))?;
                let family = family_from_arg(rt, args.get(1), inferred)?;
                let Some((canon_family, _, canon)) = normalize_addr(&raw, family) else {
                    return Err(invalid_arg_value(rt, "invalid IP address"));
                };
                let mut rules = blocklist_rules(rt, this);
                let rule = format!("Address: {} {}", family_label(canon_family), canon);
                if !rules.iter().any(|existing| existing == &rule) {
                    rules.insert(0, rule);
                }
                set_blocklist_rules(rt, this, rules);
            }
            Ok(Value::Undefined)
        });
        register_method(rt, p, "removeAddress", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let (raw, inferred) = address_arg(rt, args.first())?;
            let family = family_from_arg(rt, args.get(1), inferred)?;
            let Some((canon_family, _, canon)) = normalize_addr(&raw, family) else {
                return Err(invalid_arg_value(rt, "invalid IP address"));
            };
            let rule = format!("Address: {} {}", family_label(canon_family), canon);
            let mut rules = blocklist_rules(rt, this);
            rules.retain(|existing| existing != &rule);
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "addRange", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let (start_raw, inferred) = address_arg(rt, args.first())?;
            let (end_raw, _) = address_arg(rt, args.get(1))?;
            let family = family_from_arg(rt, args.get(2), inferred)?;
            let Some((start_family, start_n, start)) = normalize_addr(&start_raw, family) else {
                return Err(invalid_arg_value(rt, "invalid start address"));
            };
            let Some((end_family, end_n, end)) = normalize_addr(&end_raw, family) else {
                return Err(invalid_arg_value(rt, "invalid end address"));
            };
            if start_family != end_family || start_n > end_n {
                return Err(invalid_arg_value(rt, "invalid address range"));
            }
            let mut rules = blocklist_rules(rt, this);
            rules.insert(
                0,
                format!("Range: {} {}-{}", family_label(start_family), start, end),
            );
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "removeRange", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let (start_raw, inferred) = address_arg(rt, args.first())?;
            let (end_raw, _) = address_arg(rt, args.get(1))?;
            let family = family_from_arg(rt, args.get(2), inferred)?;
            let Some((start_family, start_n, start)) = normalize_addr(&start_raw, family) else {
                return Err(invalid_arg_value(rt, "invalid start address"));
            };
            let Some((end_family, end_n, end)) = normalize_addr(&end_raw, family) else {
                return Err(invalid_arg_value(rt, "invalid end address"));
            };
            if start_family != end_family || start_n > end_n {
                return Err(invalid_arg_value(rt, "invalid address range"));
            }
            let rule = format!("Range: {} {}-{}", family_label(start_family), start, end);
            let mut rules = blocklist_rules(rt, this);
            rules.retain(|existing| existing != &rule);
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "addSubnet", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            if matches!(args.get(2), Some(v) if !matches!(v, Value::Undefined | Value::String(_))) {
                return Err(invalid_arg_type(rt, "family must be a string"));
            }
            let (raw, inferred) = address_arg(rt, args.first())?;
            let prefix = match args.get(1) {
                Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => *n as i32,
                Some(Value::Number(_)) => return Err(out_of_range(rt, "prefix is out of range")),
                _ => return Err(invalid_arg_type(rt, "prefix must be a number")),
            };
            let family = family_from_arg(rt, args.get(2), inferred)?;
            let max = if family == BlockFamily::V4 { 32 } else { 128 };
            if prefix < 0 || prefix > max {
                return Err(out_of_range(rt, "prefix is out of range"));
            }
            let Some((canon_family, _, canon)) = normalize_addr(&raw, family) else {
                return Err(invalid_arg_value(rt, "invalid subnet address"));
            };
            let mut rules = blocklist_rules(rt, this);
            rules.insert(
                0,
                format!(
                    "Subnet: {} {}/{}",
                    family_label(canon_family),
                    canon,
                    prefix
                ),
            );
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "removeSubnet", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            if matches!(args.get(2), Some(v) if !matches!(v, Value::Undefined | Value::String(_))) {
                return Err(invalid_arg_type(rt, "family must be a string"));
            }
            let (raw, inferred) = address_arg(rt, args.first())?;
            let prefix = match args.get(1) {
                Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => *n as i32,
                Some(Value::Number(_)) => return Err(out_of_range(rt, "prefix is out of range")),
                _ => return Err(invalid_arg_type(rt, "prefix must be a number")),
            };
            let family = family_from_arg(rt, args.get(2), inferred)?;
            let max = if family == BlockFamily::V4 { 32 } else { 128 };
            if prefix < 0 || prefix > max {
                return Err(out_of_range(rt, "prefix is out of range"));
            }
            let Some((canon_family, _, canon)) = normalize_addr(&raw, family) else {
                return Err(invalid_arg_value(rt, "invalid subnet address"));
            };
            let rule = format!(
                "Subnet: {} {}/{}",
                family_label(canon_family),
                canon,
                prefix
            );
            let mut rules = blocklist_rules(rt, this);
            rules.retain(|existing| existing != &rule);
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "addCIDR", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let rule = blocklist_cidr_rule(rt, args.first())?;
            let mut rules = blocklist_rules(rt, this);
            if !rules.iter().any(|existing| existing == &rule) {
                rules.insert(0, rule);
            }
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "removeCIDR", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let rule = blocklist_cidr_rule(rt, args.first())?;
            let mut rules = blocklist_rules(rt, this);
            rules.retain(|existing| existing != &rule);
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "addCIDRs", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let Value::Object(cidrs) = args.first().cloned().unwrap_or(Value::Undefined) else {
                return Err(invalid_arg_type(rt, "cidrs must be an array"));
            };
            if !matches!(rt.obj(cidrs).internal_kind, InternalKind::Array) {
                return Err(invalid_arg_type(rt, "cidrs must be an array"));
            }
            let mut additions = Vec::new();
            for index in 0..rt.array_length(cidrs) {
                let cidr = rt.object_get(cidrs, &index.to_string());
                additions.push(blocklist_cidr_rule(rt, Some(&cidr))?);
            }
            let mut rules = blocklist_rules(rt, this);
            for rule in additions.into_iter().rev() {
                if !rules.iter().any(|existing| existing == &rule) {
                    rules.insert(0, rule);
                }
            }
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "check", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            if matches!(args.get(1), Some(v) if !matches!(v, Value::Undefined | Value::String(_))) {
                return Err(invalid_arg_type(rt, "family must be a string"));
            }
            let (raw, inferred) = match args.first() {
                Some(Value::String(address)) => {
                    let raw = address.as_str();

                    let raw = match raw.split_once('%') {
                        Some((host, _)) if host.len() <= 39 && Ipv6Addr::from_str(host).is_ok() => {
                            host.to_string()
                        }
                        Some(_) => return Ok(Value::Boolean(false)),
                        None => raw.to_string(),
                    };
                    let family = if Ipv4Addr::from_str(&raw).is_ok() {
                        BlockFamily::V4
                    } else if Ipv6Addr::from_str(&raw).is_ok() {
                        BlockFamily::V6
                    } else {
                        return Ok(Value::Boolean(false));
                    };
                    (raw, family)
                }
                _ => address_arg(rt, args.first())?,
            };
            let family = match args.get(1) {
                Some(_) => family_from_arg(rt, args.get(1), inferred)?,
                None => match args.first() {
                    Some(Value::Object(_)) => inferred,
                    _ => BlockFamily::V4,
                },
            };
            Ok(Value::Boolean(
                blocklist_rules(rt, this)
                    .iter()
                    .any(|rule| blocklist_rule_matches(rule, &raw, family)),
            ))
        });
        register_method(rt, p, "toJSON", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            Ok(Value::Object(make_string_array(
                rt,
                &blocklist_rules(rt, this),
            )))
        });
        register_method(rt, p, "fromJSON", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };
            let items = match args.first() {
                Some(Value::Object(arr)) => {
                    let len = match rt.object_get(*arr, "length") {
                        Value::Number(n) if n >= 0.0 => n as usize,
                        _ => return Err(invalid_arg_type(rt, "rules must be an array")),
                    };
                    let mut v = Vec::new();
                    for i in 0..len {
                        match rt.object_get(*arr, &i.to_string()) {
                            Value::String(s) => v.push(s.as_str().to_string()),
                            _ => return Err(invalid_arg_type(rt, "rules must be strings")),
                        }
                    }
                    v
                }
                Some(Value::String(s)) => parse_json_string_array(s.as_str())
                    .ok_or_else(|| invalid_arg_type(rt, "rules must be a JSON string array"))?,
                _ => {
                    return Err(invalid_arg_type(
                        rt,
                        "rules must be an array or JSON string",
                    ))
                }
            };
            let mut rules = blocklist_rules(rt, this);
            for item in items {
                if parse_rule(&item).is_some() {
                    rules.push(item);
                }
            }
            set_blocklist_rules(rt, this, rules);
            Ok(Value::Undefined)
        });
        register_method(rt, p, "clear", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(id) if rt.obj(id).has_own_str("__block_list") => id,
                _ => return Err(invalid_arg_type(rt, "invalid BlockList receiver")),
            };

            set_blocklist_rules(rt, this, Vec::new());
            Ok(Value::Undefined)
        });
        let is_block_list = crate::register::make_callable(rt, "isBlockList", |rt, args| {
            Ok(Value::Boolean(matches!(
                args.first(),
                Some(Value::Object(id)) if rt.obj(*id).has_own_str("__block_list")
            )))
        });
        rt.object_set(c, "isBlockList".into(), Value::Object(is_block_list));
        let private_ranges = vec![
            "10.0.0.0/8".to_string(),
            "172.16.0.0/12".to_string(),
            "192.168.0.0/16".to_string(),
            "127.0.0.0/8".to_string(),
            "::1/128".to_string(),
            "169.254.0.0/16".to_string(),
            "fe80::/10".to_string(),
            "fc00::/7".to_string(),
        ];
        let private_ranges = make_string_array(rt, &private_ranges);
        let _ = rt.object_freeze_via(&Value::Object(private_ranges));
        rt.object_set(c, "PRIVATE_RANGES".into(), Value::Object(private_ranges));
        rt.object_set(c, "prototype".into(), Value::Object(p));
        rt.object_set(net, "BlockList".into(), Value::Object(c));
    }
    {
        let c = crate::register::make_callable(rt, "SocketAddress", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => new_object(rt),
            };

            let opts = match args.first() {
                Some(Value::Undefined) | None => None,
                Some(Value::Object(id)) => Some(*id),
                _ => return Err(invalid_arg_type(rt, "options must be an object")),
            };
            let family_arg = opts.map(|o| rt.object_get(o, "family"));
            let requested_family = family_from_arg(rt, family_arg.as_ref(), BlockFamily::V4)?;
            let address = match opts.map(|o| rt.object_get(o, "address")) {
                Some(Value::String(s)) => s.as_str().to_string(),
                Some(Value::Undefined) if requested_family == BlockFamily::V6 => "::".to_string(),
                Some(Value::Undefined) => "127.0.0.1".to_string(),
                _ if requested_family == BlockFamily::V6 => "::".to_string(),
                Some(_) => return Err(invalid_arg_type(rt, "address must be a string")),
                None => "127.0.0.1".to_string(),
            };
            let port = match opts.map(|o| rt.object_get(o, "port")) {
                None | Some(Value::Undefined) => 0.0,
                Some(Value::Number(n))
                    if n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n <= 65535.0 =>
                {
                    n
                }
                _ => {
                    return Err(net_error(
                        rt,
                        "RangeError",
                        "ERR_SOCKET_BAD_PORT",
                        "port must be a valid TCP port",
                    ))
                }
            };
            let flowlabel = match opts.map(|o| rt.object_get(o, "flowlabel")) {
                None | Some(Value::Undefined) => 0.0,
                Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => n,
                _ => return Err(out_of_range(rt, "flowlabel must be a non-negative integer")),
            };
            let family = if matches!(family_arg, Some(Value::String(_))) {
                requested_family
            } else {
                if Ipv6Addr::from_str(&address).is_ok() {
                    BlockFamily::V6
                } else {
                    BlockFamily::V4
                }
            };
            let Some((canon_family, _, canon)) = normalize_addr(&address, family) else {
                return Err(invalid_arg_value(rt, "invalid SocketAddress address"));
            };
            rt.set_engine_sentinel(this, "__socket_address", Value::Boolean(true));
            rt.object_set(this, "address".into(), js_string(&canon));
            rt.object_set(this, "port".into(), Value::Number(port));
            rt.object_set(this, "flowlabel".into(), Value::Number(flowlabel));
            rt.object_set(
                this,
                "family".into(),
                js_string(if canon_family == BlockFamily::V6 {
                    "ipv6"
                } else {
                    "ipv4"
                }),
            );
            let handle_symbol = socket_address_handle_symbol(rt);
            rt.obj_mut(this).properties.insert(
                PropertyKey::Symbol(handle_symbol),
                PropertyDescriptor {
                    value: Value::Object(this),
                    writable: false,
                    enumerable: false,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
            Ok(Value::Object(this))
        });
        let p = new_object(rt);
        rt.object_set(p, "constructor".into(), Value::Object(c));
        rt.object_set(c, "prototype".into(), Value::Object(p));
        let is_socket_address = crate::register::make_callable(
            rt,
            "isSocketAddress",
            |rt, args| {
                Ok(Value::Boolean(
                    matches!(args.first(), Some(Value::Object(id)) if rt.obj(*id).has_own_str("__socket_address")),
                ))
            },
        );
        rt.object_set(
            c,
            "isSocketAddress".into(),
            Value::Object(is_socket_address),
        );
        let parse = crate::register::make_callable(rt, "parse", |rt, args| {
            let Value::String(text) = args.first().cloned().unwrap_or(Value::Undefined) else {
                return Ok(Value::Undefined);
            };
            let text = text.as_str();
            if let Some(bracketed) = text.strip_prefix('[') {
                let Some((address, suffix)) = bracketed.split_once(']') else {
                    return Ok(Value::Undefined);
                };
                let port = match suffix {
                    "" => 0.0,
                    suffix if suffix.starts_with(':') => match suffix[1..].parse::<u16>() {
                        Ok(port) => port as f64,
                        Err(_) => return Ok(Value::Undefined),
                    },
                    _ => return Ok(Value::Undefined),
                };
                let Some((family, _, address)) = normalize_addr(address, BlockFamily::V6) else {
                    return Ok(Value::Undefined);
                };
                return Ok(socket_address_value(rt, &address, port, family, 0.0));
            }
            let (raw_address, port) = match text.rsplit_once(':') {
                Some((host, raw_port)) if !host.contains(':') => match raw_port.parse::<u16>() {
                    Ok(port) => (host, port as f64),
                    Err(_) => return Ok(Value::Undefined),
                },
                Some(_) => return Ok(Value::Undefined),
                None => (text, 0.0),
            };
            let Some(address) = parse_legacy_ipv4(raw_address) else {
                return Ok(Value::Undefined);
            };
            Ok(socket_address_value(
                rt,
                &address,
                port,
                BlockFamily::V4,
                0.0,
            ))
        });
        rt.object_set(c, "parse".into(), Value::Object(parse));
        rt.object_set(net, "SocketAddress".into(), Value::Object(c));
    }

    let socket_ctor = rt.object_get(net, "Socket");
    rt.object_set(net, "Stream".into(), socket_ctor);
    register_method(rt, net, "_createServerHandle", |_rt, _a| {
        Ok(Value::Undefined)
    });
    register_method(rt, net, "_normalizeArgs", |rt, args| {
        let output = rt.alloc_object(Object::new_array());
        let (options, callback) = match args.first() {
            Some(Value::Object(input)) => (
                match rt.object_get(*input, "0") {
                    Value::Object(options) => Value::Object(options),
                    _ => Value::Object(new_object(rt)),
                },
                rt.object_get(*input, "1"),
            ),
            _ => (Value::Object(new_object(rt)), Value::Null),
        };
        rt.object_set(output, "0".into(), options);
        rt.object_set(
            output,
            "1".into(),
            if rt.is_callable(&callback) {
                callback
            } else {
                Value::Null
            },
        );
        rt.object_set(output, "length".into(), Value::Number(2.0));
        let symbol = normalized_args_symbol(rt);
        rt.obj_mut(output).properties.insert(
            PropertyKey::Symbol(symbol),
            PropertyDescriptor {
                value: Value::Boolean(true),
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        Ok(Value::Object(output))
    });
    register_method(rt, net, "setDefaultAutoSelectFamily", |_rt, args| {
        let enabled = !matches!(args.first(), Some(Value::Boolean(false)));
        std::env::set_var(
            "CRUFT_NETWORK_FAMILY_AUTOSELECT",
            if enabled { "1" } else { "0" },
        );
        Ok(Value::Undefined)
    });
    register_method(
        rt,
        net,
        "setDefaultAutoSelectFamilyAttemptTimeout",
        |rt, args| {
            let timeout =
                match args.first() {
                    Some(value) => normalize_auto_select_family_attempt_timeout(
                        rt,
                        value,
                        "autoSelectFamilyAttemptTimeout",
                    )?,
                    None => return Err(invalid_arg_type(
                        rt,
                        "The \"autoSelectFamilyAttemptTimeout\" argument must be of type number",
                    )),
                };
            std::env::set_var(
                "CRUFT_NETWORK_FAMILY_AUTOSELECT_ATTEMPT_TIMEOUT",
                timeout.to_string(),
            );
            Ok(Value::Undefined)
        },
    );
    register_method(rt, net, "getDefaultAutoSelectFamily", |_rt, _a| {
        Ok(Value::Boolean(
            std::env::var("CRUFT_NETWORK_FAMILY_AUTOSELECT")
                .map(|value| value != "0")
                .unwrap_or(true),
        ))
    });
    register_method(
        rt,
        net,
        "getDefaultAutoSelectFamilyAttemptTimeout",
        |_rt, _a| {
            let timeout = std::env::var("CRUFT_NETWORK_FAMILY_AUTOSELECT_ATTEMPT_TIMEOUT")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())

                .unwrap_or(500.0);
            Ok(Value::Number(timeout))
        },
    );
    rt.define_global_property("net", Value::Object(net));
}

pub(crate) fn extract_bytes_pub(rt: &mut Runtime, v: &Value) -> Vec<u8> {
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) => {
            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return bytes;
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

#[cfg(test)]
mod tests {
    use super::{
        adopt_socket_for_ipc_transfer, collect_roots_for_runtime, detach_socket_for_ipc_transfer,
        fd_is_listening_socket, get_server_for_runtime, has_refed_handles, make_socket,
        remove_server_for_runtime, remove_socket_by_stream, socket_mark_activity,
        socket_set_timeout, stream_id_of, take_stream_for_tls, ActiveNetServer, ActiveNetSocket,
        NET_SERVERS, NET_SOCKETS,
    };
    use rusty_js_runtime::{AgentId, Object, Runtime, Value};

    #[cfg(unix)]
    #[test]
    fn listen_fd_admission_requires_a_kernel_listener() {
        use std::net::TcpListener;
        use std::os::fd::AsRawFd;
        use std::os::unix::net::UnixStream;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(fd_is_listening_socket(listener.as_raw_fd()));

        let (stream, _peer) = UnixStream::pair().unwrap();
        assert!(!fd_is_listening_socket(stream.as_raw_fd()));
        assert!(!fd_is_listening_socket(-1));
    }

    #[test]
    fn net_server_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(801));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(802));
        let server_b = rt_b.alloc_object(Object::new_ordinary());

        NET_SERVERS.with(|servers| {
            servers.borrow_mut().clear();
            servers.borrow_mut().push(Some(ActiveNetServer {
                agent_id: rt_b.agent_id(),
                listener_handle: 0,
                realm: rt_b.current_realm,
                server_object: server_b,
                refed: true,
            }));
        });

        assert!(get_server_for_runtime(&rt_a, 0).is_none());
        assert!(get_server_for_runtime(&rt_b, 0).is_some());
        let mut roots_a = Vec::new();
        collect_roots_for_runtime(&rt_a, &mut roots_a);
        assert!(!roots_a.contains(&server_b));
        let mut roots_b = Vec::new();
        collect_roots_for_runtime(&rt_b, &mut roots_b);
        assert!(roots_b.contains(&server_b));
        assert!(remove_server_for_runtime(&rt_a, 0).is_none());
        assert!(remove_server_for_runtime(&rt_b, 0).is_some());

        NET_SERVERS.with(|servers| servers.borrow_mut().clear());
    }

    #[test]
    fn net_socket_registry_is_scoped_by_runtime_agent_id() {
        let rt_a = Runtime::new_with_agent_id(AgentId::from_raw(811));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(812));
        let socket_b = rt_b.alloc_object(Object::new_ordinary());
        let old_activity = std::time::Instant::now() - std::time::Duration::from_secs(10);

        NET_SOCKETS.with(|sockets| {
            sockets.borrow_mut().clear();
            sockets.borrow_mut().push(Some(ActiveNetSocket {
                agent_id: rt_b.agent_id(),
                stream_id: 999,
                realm: rt_b.current_realm,
                continuation_policy: None,
                socket_object: socket_b,
                encoding: None,
                timeout_ms: None,
                last_activity: old_activity,
                timeout_fired: false,
                write_queue: std::collections::VecDeque::new(),
                finish_after_drain: false,
                refed: true,
                eof_seen: false,
            }));
        });

        socket_set_timeout(&rt_a, 999, 1);
        socket_mark_activity(&rt_a, 999);
        NET_SOCKETS.with(|sockets| {
            let sockets = sockets.borrow();
            let socket = sockets[0].as_ref().expect("agent B socket");
            assert!(socket.timeout_ms.is_none());
            assert_eq!(socket.last_activity, old_activity);
        });
        assert!(
            remove_socket_by_stream(&rt_a, 999).is_empty(),
            "agent A must not remove agent B's socket"
        );
        assert_eq!(remove_socket_by_stream(&rt_b, 999), vec![0]);

        NET_SOCKETS.with(|sockets| sockets.borrow_mut().clear());
    }

    #[test]
    fn paused_refed_socket_does_not_retain_event_loop() {
        let mut rt = Runtime::new();
        let socket = rt.alloc_object(Object::new_ordinary());
        let agent_id = rt.agent_id();

        NET_SOCKETS.with(|sockets| {
            sockets.borrow_mut().clear();
            sockets.borrow_mut().push(Some(ActiveNetSocket {
                agent_id,
                stream_id: 1,
                realm: rt.current_realm,
                continuation_policy: None,
                socket_object: socket,
                encoding: None,
                timeout_ms: None,
                last_activity: std::time::Instant::now(),
                timeout_fired: false,
                write_queue: std::collections::VecDeque::new(),
                finish_after_drain: false,
                refed: true,
                eof_seen: false,
            }));
        });

        assert!(has_refed_handles(&rt));
        rt.object_set(socket, "__net_paused".into(), Value::Boolean(true));
        assert!(!has_refed_handles(&rt));
        rt.object_set(socket, "__net_paused".into(), Value::Undefined);
        assert!(has_refed_handles(&rt));

        NET_SOCKETS.with(|sockets| sockets.borrow_mut().clear());
    }

    #[test]
    fn tls_takeover_detaches_the_plaintext_poller_once() {
        let mut rt = Runtime::new();
        let (listener, address) = rusty_sockets::listener_bind("127.0.0.1:0").unwrap();
        let client = rusty_sockets::stream_connect(&address).unwrap();
        let (server, _) = rusty_sockets::listener_accept(listener).unwrap();
        let realm = rt.current_realm;
        let socket = make_socket(&mut rt, client, realm);

        let mut roots = Vec::new();
        collect_roots_for_runtime(&rt, &mut roots);
        assert!(roots.contains(&socket));

        let stream = take_stream_for_tls(&mut rt, socket).unwrap();
        let mut after = Vec::new();
        collect_roots_for_runtime(&rt, &mut after);
        assert!(!after.contains(&socket));
        assert!(take_stream_for_tls(&mut rt, socket).is_err());

        match stream {
            rusty_sockets::StreamClone::Tcp(stream) => {
                let _ = stream.peer_addr().unwrap();
            }
            #[cfg(unix)]
            rusty_sockets::StreamClone::Unix(_) => unreachable!("TCP setup returns a TCP stream"),
        }
        rusty_sockets::handle_close(server).unwrap();
        rusty_sockets::handle_close(listener).unwrap();
        NET_SOCKETS.with(|sockets| sockets.borrow_mut().clear());
    }

    #[cfg(unix)]
    #[test]
    fn ipc_socket_handoff_releases_source_and_registers_receiver() {
        let mut rt = Runtime::new();
        let (listener, address) = rusty_sockets::listener_bind("127.0.0.1:0").unwrap();
        let client_stream = rusty_sockets::stream_connect(&address).unwrap();
        let (server_stream, _) = rusty_sockets::listener_accept(listener).unwrap();
        let realm = rt.current_realm;
        let source = make_socket(&mut rt, client_stream, realm);

        let received_fd = detach_socket_for_ipc_transfer(&mut rt, source).unwrap();
        let mut roots = Vec::new();
        collect_roots_for_runtime(&rt, &mut roots);
        assert!(!roots.contains(&source));

        let receiver = adopt_socket_for_ipc_transfer(&mut rt, received_fd, realm).unwrap();
        let mut roots = Vec::new();
        collect_roots_for_runtime(&rt, &mut roots);
        assert!(roots.contains(&receiver));
        assert!(matches!(
            rt.object_get(source, "destroyed"),
            Value::Boolean(true)
        ));

        rusty_sockets::stream_write_all(server_stream, b"handoff").unwrap();
        let receiver_stream = stream_id_of(&rt, receiver).unwrap();
        assert_eq!(
            rusty_sockets::stream_read(receiver_stream, 16).unwrap(),
            b"handoff"
        );

        rusty_sockets::handle_close(server_stream).unwrap();
        rusty_sockets::handle_close(listener).unwrap();
        let _ = rusty_sockets::handle_close(receiver_stream);
        NET_SOCKETS.with(|sockets| sockets.borrow_mut().clear());
    }
}
