
use crate::register::{new_object, register_method, set_constant};
use rusty_js_runtime::caps::{self, ModuleId, ModuleProvenance};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Object, Runtime, RuntimeError, Value};
use std::cell::RefCell;
use std::net::{IpAddr, ToSocketAddrs};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

static NEXT_RESOLVER_ID: AtomicU64 = AtomicU64::new(1);

struct ResolverQuery {
    agent_id: AgentId,
    resolver_id: u64,
    handle: u64,
    hostname: String,
    syscall: String,
    qtype: u16,
    with_ttl: bool,
    packet: Vec<u8>,
    server: String,
    attempts: usize,
    tries: usize,
    timeout_ms: usize,
    max_timeout_ms: Option<usize>,
    next_deadline: Instant,
    callback: Value,
    callback_root: String,
}

enum LookupDelivery {
    Promise(rusty_js_runtime::ObjectRef),
    Callback(Value),
}

struct PendingLookup {
    agent_id: AgentId,
    hostname: String,
    all: bool,
    delivery: LookupDelivery,
    root_key: String,
    rx: Receiver<Result<Vec<(String, u8)>, String>>,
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

thread_local! {
    static NEXT_DNS_CALLBACK_ID: RefCell<u64> = RefCell::new(1);

    static DNS_RESULT_ORDER: RefCell<String> = RefCell::new(String::from("verbatim"));

    static DNS_SERVERS: RefCell<Vec<String>> = RefCell::new(Vec::new());
    static DNS_SERVERS_PROMISES: RefCell<Vec<String>> = RefCell::new(Vec::new());
    static RESOLVER_QUERIES: RefCell<Vec<ResolverQuery>> = const { RefCell::new(Vec::new()) };
    static PENDING_LOOKUPS: RefCell<Vec<PendingLookup>> = const { RefCell::new(Vec::new()) };
}

fn dns_servers_get(rt: &mut Runtime, promises: bool) -> Value {
    let arr = rt.alloc_object(Object::new_array());
    let servers = if promises {
        DNS_SERVERS_PROMISES.with(|v| v.borrow().clone())
    } else {
        DNS_SERVERS.with(|v| v.borrow().clone())
    };
    for (i, s) in servers.iter().enumerate() {
        rt.object_set(
            arr,
            i.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s.clone()))),
        );
    }
    rt.object_set(arr, "length".into(), Value::Number(servers.len() as f64));
    Value::Object(arr)
}

fn dns_initialize_default_servers() {
    let server = dns_proto::system_resolver();
    let Some(server) = dns_normalize_server(&server) else {
        return;
    };
    DNS_SERVERS.with(|servers| {
        if servers.borrow().is_empty() {
            servers.borrow_mut().push(server.clone());
        }
    });
    DNS_SERVERS_PROMISES.with(|servers| {
        if servers.borrow().is_empty() {
            servers.borrow_mut().push(server);
        }
    });
}

fn dns_normalize_server(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_prefix('[') {
        let (inner, after) = rest.split_once(']')?;
        inner.parse::<std::net::Ipv6Addr>().ok()?;
        if let Some(port) = after.strip_prefix(':') {
            let port: u16 = port.parse().ok()?;
            return Some(if matches!(port, 0 | 53) {
                inner.to_string()
            } else {
                format!("[{inner}]:{port}")
            });
        }
        return if after.is_empty() {
            Some(inner.to_string())
        } else {
            None
        };
    }
    let colons = s.matches(':').count();
    if colons == 0 {
        s.parse::<std::net::Ipv4Addr>().ok()?;
        return Some(s.to_string());
    }
    if colons == 1 {
        let (ip, port) = s.split_once(':')?;
        ip.parse::<std::net::Ipv4Addr>().ok()?;
        let port: u16 = port.parse().ok()?;
        return Some(if matches!(port, 0 | 53) {
            ip.to_string()
        } else {
            format!("{ip}:{port}")
        });
    }
    s.parse::<std::net::Ipv6Addr>().ok()?;
    Some(s.to_string())
}

fn dns_received_suffix(rt: &Runtime, v: Option<&Value>) -> String {
    rusty_js_runtime::node_received::received_suffix(rt, (v).map(|v| v))
}

fn dns_arg_type_error(rt: &mut Runtime, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_ARG_TYPE",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn dns_invalid_ip_error(rt: &mut Runtime, ip: &str) -> RuntimeError {
    let msg = format!("Invalid IP address: {ip}");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_IP_ADDRESS",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg),
    }
}

fn dns_set_servers(
    rt: &mut Runtime,
    args: &[Value],
    promises: bool,
) -> Result<Value, RuntimeError> {
    let arr = match args.first() {
        Some(Value::Object(id)) if is_js_array(rt, *id) => *id,
        other => {
            return Err(dns_arg_type_error(
                rt,
                &format!(
                    "The \"servers\" argument must be an instance of Array.{}",
                    dns_received_suffix(rt, other)
                ),
            ))
        }
    };
    let mut normalized = Vec::with_capacity(rt.array_length(arr));
    let mut i = 0;
    while i < rt.array_length(arr) {
        let key = i.to_string();

        if !rt.obj(arr).has_own_str(&key) {
            i += 1;
            continue;
        }
        let el = rt.read_property(arr, &key)?;
        let s = match &el {
            Value::String(s) => s.as_str().to_string(),
            _ => {
                return Err(dns_arg_type_error(
                    rt,
                    &format!(
                        "The \"servers[{i}]\" argument must be of type string.{}",
                        dns_received_suffix(rt, Some(&el))
                    ),
                ))
            }
        };
        match dns_normalize_server(&s) {
            Some(n) => normalized.push(n),
            None => return Err(dns_invalid_ip_error(rt, &s)),
        }
        i += 1;
    }
    DNS_SERVERS_PROMISES.with(|v| *v.borrow_mut() = normalized.clone());
    if !promises {
        DNS_SERVERS.with(|v| *v.borrow_mut() = normalized);
    }
    Ok(Value::Undefined)
}

fn resolver_set_local_address(
    rt: &mut Runtime,
    resolver: rusty_js_runtime::ObjectRef,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let parse = |rt: &mut Runtime, value: Option<&Value>, name: &str, required: bool| match value {
        None | Some(Value::Undefined) if !required => Ok(None),
        Some(Value::String(address)) => address
            .as_str()
            .parse::<IpAddr>()
            .map(Some)
            .map_err(|_| dns_invalid_arg_value(rt, "Invalid IP address.")),
        other => Err(dns_arg_type_error(
            rt,
            &format!(
                "The \"{name}\" argument must be of type string.{}",
                dns_received_suffix(rt, other)
            ),
        )),
    };
    let first = parse(rt, args.first(), "ipv4", true)?;
    let second = parse(rt, args.get(1), "ipv6", false)?;
    let mut ipv4 = None;
    let mut ipv6 = None;
    for address in [first, second].into_iter().flatten() {
        match address {
            IpAddr::V4(address) if ipv4.replace(address).is_some() => {
                return Err(dns_invalid_arg_value(
                    rt,
                    "Cannot specify two IPv4 addresses.",
                ));
            }
            IpAddr::V6(address) if ipv6.replace(address).is_some() => {
                return Err(dns_invalid_arg_value(
                    rt,
                    "Cannot specify two IPv6 addresses.",
                ));
            }
            IpAddr::V4(address) => ipv4 = Some(address),
            IpAddr::V6(address) => ipv6 = Some(address),
        }
    }
    rt.object_set(
        resolver,
        "__dns_local_ipv4".into(),
        ipv4.map(|address| dns_sval(rt, &address.to_string()))
            .unwrap_or(Value::Undefined),
    );
    rt.object_set(
        resolver,
        "__dns_local_ipv6".into(),
        ipv6.map(|address| dns_sval(rt, &address.to_string()))
            .unwrap_or(Value::Undefined),
    );
    Ok(Value::Undefined)
}

fn dns_required_callback(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    match args.last().cloned().filter(|value| rt.is_callable(value)) {
        Some(callback) => Ok(callback),
        None => Err(dns_arg_type_error(
            rt,
            &format!(
                "The \"callback\" argument must be of type function.{}",
                dns_received_suffix(rt, args.last())
            ),
        )),
    }
}

fn is_js_array(rt: &mut Runtime, id: rusty_js_runtime::ObjectRef) -> bool {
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

fn dns_result_order_get() -> String {
    DNS_RESULT_ORDER.with(|o| o.borrow().clone())
}

pub fn set_default_result_order_from_cli(order: &str) -> Result<(), &'static str> {
    if !matches!(order, "verbatim" | "ipv4first" | "ipv6first") {
        return Err("must be one of: 'verbatim', 'ipv4first', 'ipv6first'");
    }
    DNS_RESULT_ORDER.with(|slot| *slot.borrow_mut() = order.to_string());
    Ok(())
}

fn dns_set_result_order(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    let (order, received) = match args.first() {
        Some(Value::String(s)) => (Some(s.as_str().to_string()), format!("'{}'", s.as_str())),
        Some(Value::Number(n)) => (None, rusty_js_runtime::abstract_ops::number_to_string(*n)),
        other => (
            None,
            match other {
                Some(Value::Boolean(b)) => b.to_string(),
                Some(Value::Undefined) | None => "undefined".to_string(),
                Some(Value::Null) => "null".to_string(),
                _ => "value".to_string(),
            },
        ),
    };
    if let Some(o) = order {
        if matches!(o.as_str(), "verbatim" | "ipv4first" | "ipv6first") {
            DNS_RESULT_ORDER.with(|slot| *slot.borrow_mut() = o);
            return Ok(Value::Undefined);
        }
    }
    Err(dns_invalid_arg_value(
        rt,
        &format!(
            "The argument 'dnsOrder' must be one of: 'verbatim', 'ipv4first', 'ipv6first'. Received {received}"
        ),
    ))
}

fn dns_callback_root_key(id: u64) -> String {
    format!("dns:callback:{id}")
}

fn retain_dns_callback(rt: &mut Runtime, cb: &Value) -> String {
    let id = NEXT_DNS_CALLBACK_ID.with(|c| {
        let mut c = c.borrow_mut();
        let id = *c;
        *c += 1;
        id
    });
    let key = dns_callback_root_key(id);
    rt.retain_host_roots(key.clone(), vec![cb.clone()]);
    key
}

fn resolve_one(host: &str, family: u8) -> Result<(String, u8), String> {
    let (mut v4, mut v6, mut first) = (None, None, None);
    for a in (host, 0u16).to_socket_addrs().map_err(|e| format!("{e}"))? {
        let entry = match a.ip() {
            IpAddr::V4(ip) => (ip.to_string(), 4u8),
            IpAddr::V6(ip) => (ip.to_string(), 6u8),
        };
        if first.is_none() {
            first = Some(entry.clone());
        }
        match a.ip() {
            IpAddr::V4(_) if v4.is_none() => v4 = Some(entry),
            IpAddr::V6(_) if v6.is_none() => v6 = Some(entry),
            _ => {}
        }
    }

    let pick = match family {
        6 => v6.or(v4),
        4 => v4.or(v6),
        _ => first,
    };
    pick.ok_or_else(|| format!("getaddrinfo ENOTFOUND {host}"))
}

fn resolve_all(host: &str, family: u8) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for a in (host, 0u16).to_socket_addrs().map_err(|e| format!("{e}"))? {
        match (a.ip(), family) {
            (IpAddr::V4(ip), 4) => out.push(ip.to_string()),
            (IpAddr::V6(ip), 6) => out.push(ip.to_string()),
            _ => {}
        }
    }
    if out.is_empty() {
        return Err(format!("queryA ENODATA {host}"));
    }
    Ok(out)
}

fn resolve_all_pairs(host: &str, family: u8) -> Result<Vec<(String, u8)>, String> {
    let mut out: Vec<(String, u8)> = Vec::new();
    for a in (host, 0u16).to_socket_addrs().map_err(|e| format!("{e}"))? {
        let (ip, fam) = match a.ip() {
            IpAddr::V4(ip) => (ip.to_string(), 4u8),
            IpAddr::V6(ip) => (ip.to_string(), 6u8),
        };
        if (family == 0 || family == fam) && !out.iter().any(|(a, f)| *a == ip && *f == fam) {
            out.push((ip, fam));
        }
    }
    if out.is_empty() {
        return Err(format!("getaddrinfo ENOTFOUND {host}"));
    }
    Ok(out)
}

fn start_lookup(rt: &mut Runtime, host: String, family: u8, all: bool, delivery: LookupDelivery) {
    let id = NEXT_DNS_CALLBACK_ID.with(|counter| {
        let mut counter = counter.borrow_mut();
        let id = *counter;
        *counter += 1;
        id
    });
    let root_key = format!("dns.lookup.worker.{id}");
    let roots = match &delivery {
        LookupDelivery::Promise(promise) => vec![Value::Object(*promise)],
        LookupDelivery::Callback(callback) => vec![callback.clone()],
    };
    rt.retain_host_roots(root_key.clone(), roots);
    let (tx, rx) = mpsc::channel();
    let wake = rt.agent_wake_handle();
    let worker_host = host.clone();
    std::thread::spawn(move || {
        let _ = tx.send(resolve_all_pairs(&worker_host, family));
        let (lock, cv) = &*wake;
        if let Ok(mut generation) = lock.lock() {
            *generation = generation.wrapping_add(1);
            cv.notify_all();
        }
    });
    PENDING_LOOKUPS.with(|pending| {
        pending.borrow_mut().push(PendingLookup {
            agent_id: rt.agent_id(),
            hostname: host,
            all,
            delivery,
            root_key,
            rx,
        });
    });
}

fn enqueue_lookup_completion(
    rt: &mut Runtime,
    pending: PendingLookup,
    result: Result<Vec<(String, u8)>, String>,
) {
    let PendingLookup {
        hostname,
        all,
        delivery,
        root_key,
        ..
    } = pending;
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::ResolverCompletionMacrotask,
        "dns.lookup worker completion",
        Vec::new(),
        move |rt| {
            match delivery {
                LookupDelivery::Promise(promise) => match result {
                    Ok(pairs) if all => {
                        let value = dns_lookup_all_array(rt, pairs);
                        resolve_promise(rt, promise, value);
                    }
                    Ok(mut pairs) => match pairs.drain(..).next() {
                        Some((address, family)) => {
                            let value = dns_lookup_object(rt, address, family);
                            resolve_promise(rt, promise, value);
                        }
                        None => {
                            let error =
                                dns_error_host(rt, "getaddrinfo ENOTFOUND", "ENOTFOUND", &hostname);
                            reject_promise(rt, promise, error);
                        }
                    },
                    Err(error) => {
                        let error = dns_error_host(rt, &error, "ENOTFOUND", &hostname);
                        reject_promise(rt, promise, error);
                    }
                },
                LookupDelivery::Callback(callback) => match result {
                    Ok(pairs) if all => {
                        let value = dns_lookup_all_array(rt, pairs);
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Undefined,
                            vec![Value::Null, value],
                            None,
                        )?;
                    }
                    Ok(mut pairs) => match pairs.drain(..).next() {
                        Some((address, family)) => {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                callback,
                                Value::Undefined,
                                vec![
                                    Value::Null,
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from(address),
                                    )),
                                    Value::Number(family as f64),
                                ],
                                None,
                            )?;
                        }
                        None => {
                            let error =
                                dns_error_host(rt, "getaddrinfo ENOTFOUND", "ENOTFOUND", &hostname);
                            crate::host_callback::deliver_user_callback(
                                rt,
                                callback,
                                Value::Undefined,
                                vec![error],
                                None,
                            )?;
                        }
                    },
                    Err(error) => {
                        let error = dns_error_host(rt, &error, "ENOTFOUND", &hostname);
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Undefined,
                            vec![error],
                            None,
                        )?;
                    }
                },
            }
            rt.release_host_roots(&root_key);
            Ok(())
        },
    );
}

fn dns_lookup_all_array(rt: &mut Runtime, pairs: Vec<(String, u8)>) -> Value {
    let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    for (i, (addr, fam)) in pairs.into_iter().enumerate() {
        let entry = dns_lookup_object(rt, addr, fam);
        rt.object_set(arr, i.to_string(), entry);
    }
    Value::Object(arr)
}

fn gate(rt: &Runtime, host: &str) -> Result<(), RuntimeError> {
    let caller = caller_module_id(rt);
    rt.caps
        .require_net(
            &caps::Net::none(),
            caps::NetOp::Connect {
                host: host.to_string(),
                port: 0,
            },
            &caller,
        )
        .map_err(|e| RuntimeError::TypeError(e.to_string()))
}

fn node_permission_denied(
    rt: &mut Runtime,
    host: &str,
    lookup_literal_is_local: bool,
) -> Option<Value> {
    if !crate::permission::enabled()
        || crate::permission::has("net", None)
        || (lookup_literal_is_local && host.parse::<IpAddr>().is_ok())
    {
        return None;
    }
    let RuntimeError::Thrown(error) = crate::node_stubs::node_code_error(
        rt,
        "Error",
        "ERR_ACCESS_DENIED",
        "Access to this API has been restricted. Use --allow-net to manage permissions.",
    ) else {
        unreachable!("node permission errors are JavaScript exceptions");
    };
    Some(error)
}

fn dns_error(rt: &mut Runtime, msg: &str, code: &str) -> Value {
    dns_error_host(rt, msg, code, "")
}

fn dns_error_host(rt: &mut Runtime, msg: &str, code: &str, host: &str) -> Value {
    let ctor = rt.global_get("Error");
    let err = match rt.construct(
        ctor,
        vec![Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(msg.to_string()),
        ))],
    ) {
        Ok(Value::Object(id)) => id,
        _ => new_object(rt),
    };
    rt.object_set(
        err,
        "code".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            code.to_string(),
        ))),
    );
    let errno = match code {
        "ENOTFOUND" => -3008,
        "ENOMEM" => -12,
        "ENODATA" => -3007,
        "EAI_AGAIN" => -3001,
        "ESERVFAIL" => -3002,
        "EREFUSED" => -3010,
        _ => -3008,
    };
    rt.object_set(err, "errno".into(), Value::Number(errno as f64));
    rt.object_set(
        err,
        "syscall".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "getaddrinfo",
        ))),
    );
    if !host.is_empty() {
        rt.object_set(
            err,
            "hostname".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                host.to_string(),
            ))),
        );
    }
    Value::Object(err)
}

fn internal_test_getaddrinfo_error(rt: &mut Runtime, host: &str) -> Option<Value> {

    if host.parse::<IpAddr>().is_ok() {
        return None;
    }
    let Some(Value::Object(cares)) = rt
        .engine_helpers
        .get("__cruft_internal_cares_binding")
        .cloned()
    else {
        return None;
    };
    let override_fn = rt.object_get(cares, "getaddrinfo");
    if !rt.is_callable(&override_fn) {
        return None;
    }
    let result = rt
        .call_function(
            override_fn,
            Value::Object(cares),
            vec![Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(host.to_string()),
            ))],
        )
        .ok()?;
    match result {
        Value::Number(code) if code == -12.0 => Some(dns_error_host(
            rt,
            &format!("getaddrinfo ENOMEM {host}"),
            "ENOMEM",
            host,
        )),
        _ => None,
    }
}

fn internal_test_getaddrinfo_completion(
    rt: &mut Runtime,
    host: &str,
) -> (bool, Option<Result<Vec<String>, Value>>) {
    if host.parse::<IpAddr>().is_ok() {
        return (false, None);
    }
    let Some(Value::Object(cares)) = rt
        .engine_helpers
        .get("__cruft_internal_cares_binding")
        .cloned()
    else {
        return (false, None);
    };
    let override_fn = rt.object_get(cares, "getaddrinfo");
    if !rt.is_callable(&override_fn) {
        return (false, None);
    }
    let completion = Rc::new(RefCell::new(None::<Vec<Value>>));
    let completion_slot = completion.clone();
    let request = new_object(rt);
    let oncomplete =
        crate::register::make_callable(rt, "cares.getaddrinfo.oncomplete", move |_rt, args| {
            *completion_slot.borrow_mut() = Some(args.to_vec());
            Ok(Value::Undefined)
        });
    rt.object_set(request, "oncomplete".into(), Value::Object(oncomplete));
    let _roots = rt.push_temporary_value_roots(&[
        override_fn.clone(),
        Value::Object(cares),
        Value::Object(request),
    ]);
    let result = rt.call_function(
        override_fn,
        Value::Object(cares),
        vec![Value::Object(request)],
    );

    if matches!(result, Ok(Value::Number(code)) if code == -12.0) {
        return (
            true,
            Some(Err(dns_error_host(
                rt,
                &format!("getaddrinfo ENOMEM {host}"),
                "ENOMEM",
                host,
            ))),
        );
    }
    let Some(args) = completion.borrow_mut().take() else {

        return (true, None);
    };
    if matches!(args.first(), Some(Value::Number(code)) if *code == -12.0) {
        return (
            true,
            Some(Err(dns_error_host(
                rt,
                &format!("getaddrinfo ENOMEM {host}"),
                "ENOMEM",
                host,
            ))),
        );
    }
    if !matches!(args.first(), Some(Value::Null | Value::Undefined)) {
        return (true, None);
    }
    let Some(Value::Object(addresses)) = args.get(1) else {
        return (true, None);
    };
    let mut out = Vec::new();
    for index in 0..rt.array_length(*addresses) {
        if let Value::String(address) = rt.object_get(*addresses, &index.to_string()) {
            out.push(address.as_str().to_string());
        }
    }
    (true, Some(Ok(out)))
}

fn internal_test_getnameinfo_error(rt: &mut Runtime, ip: &str, port: u16) -> Option<Value> {
    let Some(Value::Object(cares)) = rt
        .engine_helpers
        .get("__cruft_internal_cares_binding")
        .cloned()
    else {
        return None;
    };
    let override_fn = rt.object_get(cares, "getnameinfo");
    if !rt.is_callable(&override_fn) {
        return None;
    }
    let result = rt
        .call_function(
            override_fn,
            Value::Object(cares),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    ip.to_string(),
                ))),
                Value::Number(port as f64),
            ],
        )
        .ok()?;
    let Value::Number(code) = result else {
        return None;
    };
    if code != -2.0 {
        return None;
    }
    let error = dns_error(rt, &format!("getnameinfo ENOENT {ip}"), "ENOENT");
    let Value::Object(error) = error else {
        return None;
    };
    rt.object_set(error, "errno".into(), Value::Number(-2.0));
    rt.object_set(error, "syscall".into(), dns_sval(rt, "getnameinfo"));
    Some(Value::Object(error))
}

fn dns_lookup_object(rt: &mut Runtime, addr: String, fam: u8) -> Value {
    let o = new_object(rt);
    let out_v = Value::Object(o);
    let _roots = rt.push_temporary_value_roots(std::slice::from_ref(&out_v));
    rt.object_set(
        o,
        "address".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(addr))),
    );
    rt.object_set(o, "family".into(), Value::Number(fam as f64));
    out_v
}

fn dns_string_array(rt: &mut Runtime, ips: &[String]) -> Value {
    let arr = rt.alloc_object(Object::new_array());
    let arr_v = Value::Object(arr);
    let _roots = rt.push_temporary_value_roots(std::slice::from_ref(&arr_v));
    for (i, ip) in ips.iter().enumerate() {
        rt.object_set(
            arr,
            i.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(ip.clone()))),
        );
    }
    rt.object_set(arr, "length".into(), Value::Number(ips.len() as f64));
    arr_v
}

fn dns_invalid_arg_value(rt: &mut Runtime, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_ARG_VALUE",
                ))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn host_arg(args: &[Value]) -> Result<String, RuntimeError> {
    match args.first() {
        Some(Value::String(s)) => Ok(s.to_string()),
        _ => Err(RuntimeError::TypeError(
            "dns: hostname must be a string".into(),
        )),
    }
}

fn node_host_arg(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    match args.first() {
        Some(Value::String(s)) => Ok(s.to_string()),
        value => Err(dns_arg_type_error(
            rt,
            &format!(
                "The \"hostname\" argument must be of type string.{}",
                dns_received_suffix(rt, value)
            ),
        )),
    }
}

fn node_dns_name_arg(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    let name = node_host_arg(rt, args)?;
    if name.contains('\0') {
        return Err(dns_invalid_arg_value(
            rt,
            &format!(
                "The argument 'name' must be a string without null bytes. Received {:?}",
                name
            ),
        ));
    }
    Ok(name)
}

fn lookup_hostname_rejects_promise(args: &[Value]) -> bool {
    match args.first() {
        Some(Value::Null | Value::Boolean(false)) => true,
        Some(Value::String(value)) => value.is_empty(),
        Some(Value::Undefined) => true,
        Some(Value::Number(value)) => *value == 0.0 || value.is_nan(),
        _ => false,
    }
}

fn node_lookup_host_arg(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    if lookup_hostname_rejects_promise(args) {
        let received = match args.first() {
            Some(Value::String(value)) => format!("'{value}'"),
            Some(Value::Boolean(false)) => "false".to_string(),
            Some(Value::Null) => "null".to_string(),
            Some(Value::Undefined) => "undefined".to_string(),
            Some(Value::Number(value)) if value.is_nan() => "NaN".to_string(),
            Some(Value::Number(_)) => "0".to_string(),
            _ => unreachable!("only invalid lookup hostname values reach this branch"),
        };
        return Err(dns_invalid_arg_value(
            rt,
            &format!("The argument 'hostname' must be a non-empty string. Received {received}"),
        ));
    }
    let host = node_host_arg(rt, args)?;
    if host.contains('\0') {
        return Err(dns_invalid_arg_value(
            rt,
            &format!(
                "The argument 'hostname' must be a string without null bytes. Received {:?}",
                host
            ),
        ));
    }
    Ok(host)
}

fn node_lookup_options(
    rt: &mut Runtime,
    args: &[Value],
    callback_form: bool,
) -> Result<(u8, bool), RuntimeError> {
    let Some(option) = args.get(1) else {
        return Ok((0, false));
    };
    if matches!(option, Value::Undefined) {
        return Ok((0, false));
    }
    if rt.is_callable(option) {
        return if callback_form {
            Ok((0, false))
        } else {
            Err(dns_arg_type_error(
                rt,
                "The \"options\" argument must be of type number or object",
            ))
        };
    }
    if let Value::Number(family) = option {
        return node_lookup_family(rt, *family, "options").map(|family| (family, false));
    }
    let Value::Object(options) = option else {
        return Err(dns_arg_type_error(
            rt,
            "The \"options\" argument must be of type number or object",
        ));
    };

    let family = match rt.object_get(*options, "family") {
        Value::Undefined => 0,
        Value::Number(value) => node_lookup_family(rt, value, "options.family")?,
        _ => {
            return Err(dns_invalid_arg_value(
                rt,
                "The property 'options.family' must be one of: 0, 4, 6",
            ));
        }
    };
    match rt.object_get(*options, "hints") {
        Value::Undefined => {}
        Value::Number(value)
            if value.is_finite()
                && value.fract() == 0.0
                && value >= 0.0
                && ((value as u32 == 1) || (value as u32 & !0x38) == 0) => {}
        Value::Number(value) => {
            return Err(dns_invalid_arg_value(
                rt,
                &format!("The argument 'hints' is invalid. Received {value}"),
            ));
        }
        _ => {
            return Err(dns_arg_type_error(
                rt,
                "The \"hints\" argument must be of type number",
            ))
        }
    }
    for key in ["all", "verbatim"] {
        match rt.object_get(*options, key) {
            Value::Undefined | Value::Boolean(_) => {}
            _ => {
                return Err(dns_arg_type_error(
                    rt,
                    &format!("The \"{key}\" argument must be of type boolean"),
                ));
            }
        }
    }
    match rt.object_get(*options, "order") {
        Value::Undefined => {}
        Value::String(order)
            if matches!(order.as_str(), "verbatim" | "ipv4first" | "ipv6first") => {}
        _ => {
            return Err(dns_invalid_arg_value(
                rt,
                "The property 'options.order' is invalid",
            ))
        }
    }
    Ok((
        family,
        matches!(rt.object_get(*options, "all"), Value::Boolean(true)),
    ))
}

fn node_lookup_family(rt: &mut Runtime, value: f64, label: &str) -> Result<u8, RuntimeError> {
    if value.is_finite()
        && value.fract() == 0.0
        && (0.0..=6.0).contains(&value)
        && matches!(value as u8, 0 | 4 | 6)
    {
        return Ok(value as u8);
    }
    Err(dns_invalid_arg_value(
        rt,
        &format!("The property '{label}' must be one of: 0, 4, 6. Received {value}"),
    ))
}

pub fn install_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);

    register_method(rt, ns, "lookup", |rt, args| {
        let host = host_arg(args)?;
        let family = match args.get(1) {
            Some(Value::Number(n)) => *n as u8,
            _ => 0,
        };
        gate(rt, &host)?;
        let p = new_promise(rt);
        start_lookup(rt, host, family, false, LookupDelivery::Promise(p));
        Ok(Value::Object(p))
    });

    for fam in [4u8, 6u8] {
        let name = if fam == 4 { "resolve4" } else { "resolve6" };
        register_method(rt, ns, name, move |rt, args| {
            let host = host_arg(args)?;
            gate(rt, &host)?;
            let p = new_promise(rt);
            match resolve_all(&host, fam) {
                Ok(ips) => {
                    let out = dns_string_array(rt, &ips);
                    let _promise_roots =
                        rt.push_temporary_value_roots(&[Value::Object(p), out.clone()]);
                    resolve_promise(rt, p, out);
                }
                Err(e) => {
                    let err = dns_error(rt, &e, "ENODATA");
                    reject_promise(rt, p, err);
                }
            }
            Ok(Value::Object(p))
        });
    }

    rt.define_global_property("__cruft_dns", Value::Object(ns));
}

use crate::dns_proto::{self, Rr};

fn dns_sval(rt: &Runtime, s: &str) -> Value {
    let _ = rt;
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        s.to_string(),
    )))
}

fn dns_build(rt: &mut Runtime, qtype: u16, with_ttl: bool, rrs: Vec<Rr>) -> Value {

    if matches!(rrs.first(), Some(Rr::Soa { .. })) {
        if let Some(Rr::Soa {
            nsname,
            hostmaster,
            serial,
            refresh,
            retry,
            expire,
            minttl,
            ..
        }) = rrs.into_iter().next()
        {
            let o = new_object(rt);
            rt.object_set(o, "nsname".into(), dns_sval(rt, &nsname));
            rt.object_set(o, "hostmaster".into(), dns_sval(rt, &hostmaster));
            rt.object_set(o, "serial".into(), Value::Number(serial as f64));
            rt.object_set(o, "refresh".into(), Value::Number(refresh as f64));
            rt.object_set(o, "retry".into(), Value::Number(retry as f64));
            rt.object_set(o, "expire".into(), Value::Number(expire as f64));
            rt.object_set(o, "minttl".into(), Value::Number(minttl as f64));
            rt.object_set(o, "type".into(), dns_sval(rt, "SOA"));
            return Value::Object(o);
        }
        return Value::Undefined;
    }
    let arr = rt.alloc_object(Object::new_array());
    let mut i = 0usize;
    for rr in rrs {
        let v = match rr {
            Rr::A { address, ttl } if qtype == dns_proto::T_ANY => {
                let o = new_object(rt);
                rt.object_set(o, "address".into(), dns_sval(rt, &address));
                rt.object_set(o, "type".into(), dns_sval(rt, "A"));
                rt.object_set(o, "ttl".into(), Value::Number(ttl as f64));
                Value::Object(o)
            }
            Rr::Aaaa { address, ttl } if qtype == dns_proto::T_ANY => {
                let o = new_object(rt);
                rt.object_set(o, "address".into(), dns_sval(rt, &address));
                rt.object_set(o, "type".into(), dns_sval(rt, "AAAA"));
                rt.object_set(o, "ttl".into(), Value::Number(ttl as f64));
                Value::Object(o)
            }
            Rr::A { address, ttl } | Rr::Aaaa { address, ttl } if with_ttl => {
                let o = new_object(rt);
                rt.object_set(o, "address".into(), dns_sval(rt, &address));
                rt.object_set(o, "ttl".into(), Value::Number(ttl as f64));
                Value::Object(o)
            }
            Rr::A { address, .. } | Rr::Aaaa { address, .. } => dns_sval(rt, &address),
            Rr::Name { value, kind, .. } if qtype == dns_proto::T_ANY => {
                let o = new_object(rt);
                rt.object_set(
                    o,
                    "type".into(),
                    dns_sval(
                        rt,
                        match kind {
                            dns_proto::T_CNAME => "CNAME",
                            dns_proto::T_NS => "NS",
                            _ => "PTR",
                        },
                    ),
                );
                rt.object_set(o, "value".into(), dns_sval(rt, &value));
                Value::Object(o)
            }
            Rr::Name { value, .. } => dns_sval(rt, &value),
            Rr::Mx {
                priority, exchange, ..
            } => {
                let o = new_object(rt);
                rt.object_set(o, "exchange".into(), dns_sval(rt, &exchange));
                rt.object_set(o, "priority".into(), Value::Number(priority as f64));
                rt.object_set(o, "type".into(), dns_sval(rt, "MX"));
                Value::Object(o)
            }
            Rr::Txt { entries, .. } if qtype == dns_proto::T_ANY => {
                let o = new_object(rt);
                let values = rt.alloc_object(Object::new_array());
                for (j, entry) in entries.iter().enumerate() {
                    rt.object_set(values, j.to_string(), dns_sval(rt, entry));
                }
                rt.object_set(values, "length".into(), Value::Number(entries.len() as f64));
                rt.object_set(o, "entries".into(), Value::Object(values));
                rt.object_set(o, "type".into(), dns_sval(rt, "TXT"));
                Value::Object(o)
            }
            Rr::Txt { entries, .. } => {
                let ta = rt.alloc_object(Object::new_array());
                for (j, st) in entries.iter().enumerate() {
                    rt.object_set(ta, j.to_string(), dns_sval(rt, st));
                }
                rt.object_set(ta, "length".into(), Value::Number(entries.len() as f64));
                Value::Object(ta)
            }
            Rr::Srv {
                priority,
                weight,
                port,
                name,
                ..
            } => {
                let o = new_object(rt);
                rt.object_set(o, "priority".into(), Value::Number(priority as f64));
                rt.object_set(o, "weight".into(), Value::Number(weight as f64));
                rt.object_set(o, "port".into(), Value::Number(port as f64));
                rt.object_set(o, "name".into(), dns_sval(rt, &name));
                if qtype == dns_proto::T_ANY {
                    rt.object_set(o, "type".into(), dns_sval(rt, "SRV"));
                }
                Value::Object(o)
            }
            Rr::Soa {
                nsname,
                hostmaster,
                serial,
                refresh,
                retry,
                expire,
                minttl,
                ..
            } if qtype == dns_proto::T_ANY => {
                let o = new_object(rt);
                rt.object_set(o, "type".into(), dns_sval(rt, "SOA"));
                rt.object_set(o, "nsname".into(), dns_sval(rt, &nsname));
                rt.object_set(o, "hostmaster".into(), dns_sval(rt, &hostmaster));
                rt.object_set(o, "serial".into(), Value::Number(serial as f64));
                rt.object_set(o, "refresh".into(), Value::Number(refresh as f64));
                rt.object_set(o, "retry".into(), Value::Number(retry as f64));
                rt.object_set(o, "expire".into(), Value::Number(expire as f64));
                rt.object_set(o, "minttl".into(), Value::Number(minttl as f64));
                Value::Object(o)
            }
            Rr::Caa {
                critical,
                tag,
                value,
                ..
            } if qtype == dns_proto::T_ANY => {
                let o = new_object(rt);
                rt.object_set(o, "type".into(), dns_sval(rt, "CAA"));
                rt.object_set(o, "critical".into(), Value::Number(critical as f64));
                rt.object_set(o, tag, dns_sval(rt, &value));
                Value::Object(o)
            }
            Rr::Soa { .. } | Rr::Caa { .. } => continue,
        };
        rt.object_set(arr, i.to_string(), v);
        i += 1;
    }
    rt.object_set(arr, "length".into(), Value::Number(i as f64));
    Value::Object(arr)
}

fn dns_qtype(rt: &mut Runtime, rrtype: &str) -> Result<u16, RuntimeError> {
    let qtype = match rrtype {
        "A" => dns_proto::T_A,
        "AAAA" => dns_proto::T_AAAA,
        "CNAME" => dns_proto::T_CNAME,
        "MX" => dns_proto::T_MX,
        "TXT" => dns_proto::T_TXT,
        "NS" => dns_proto::T_NS,
        "SOA" => dns_proto::T_SOA,
        "SRV" => dns_proto::T_SRV,
        "PTR" => dns_proto::T_PTR,
        "ANY" => dns_proto::T_ANY,
        _ => {
            return Err(dns_invalid_arg_value(
                rt,
                &format!("The argument 'rrtype' is invalid. Received '{rrtype}'"),
            ))
        }
    };
    Ok(qtype)
}

fn dns_resolve_qtype(rt: &mut Runtime, args: &[Value]) -> Result<u16, RuntimeError> {
    match args.get(1) {
        None | Some(Value::Undefined) => Ok(dns_proto::T_A),
        Some(Value::String(rrtype)) => dns_qtype(rt, rrtype.as_str()),
        Some(value) if rt.is_callable(value) => Ok(dns_proto::T_A),
        Some(value) => {
            let received = match value {
                Value::Object(id) if is_js_array(rt, *id) => {
                    " Received an instance of Array".to_string()
                }
                _ => dns_received_suffix(rt, Some(value)),
            };
            Err(dns_arg_type_error(
                rt,
                &format!("The \"rrtype\" argument must be of type string.{received}"),
            ))
        }
    }
}

fn dns_query_label(qtype: u16) -> &'static str {
    match qtype {
        dns_proto::T_A => "queryA",
        dns_proto::T_AAAA => "queryAaaa",
        dns_proto::T_CNAME => "queryCname",
        dns_proto::T_MX => "queryMx",
        dns_proto::T_TXT => "queryTxt",
        dns_proto::T_NS => "queryNs",
        dns_proto::T_SOA => "querySoa",
        dns_proto::T_SRV => "querySrv",
        dns_proto::T_PTR => "queryPtr",
        dns_proto::T_ANY => "queryAny",
        _ => "query",
    }
}

fn dns_query_error(rt: &mut Runtime, host: &str, qtype: u16, code: &str) -> Value {
    let error = dns_error(
        rt,
        &format!("{} {code} {host}", dns_query_label(qtype)),
        code,
    );
    if let Value::Object(error) = error {
        rt.object_set(
            error,
            "syscall".into(),
            dns_sval(rt, dns_query_label(qtype)),
        );
        rt.object_set(error, "hostname".into(), dns_sval(rt, host));
        Value::Object(error)
    } else {
        error
    }
}

fn internal_test_query_error(rt: &mut Runtime, host: &str, qtype: u16) -> Option<String> {
    let Some(Value::Object(cares)) = rt
        .engine_helpers
        .get("__cruft_internal_cares_binding")
        .cloned()
    else {
        return None;
    };
    let Value::Object(channel_wrap) = rt.object_get(cares, "ChannelWrap") else {
        return None;
    };
    let Value::Object(prototype) = rt.object_get(channel_wrap, "prototype") else {
        return None;
    };
    let query = rt.object_get(prototype, dns_query_label(qtype));
    if !rt.is_callable(&query) {
        return None;
    }
    let result = rt
        .call_function(query, Value::Object(prototype), vec![dns_sval(rt, host)])
        .ok()?;
    match result {
        Value::Number(-1.0) => Some("EPERM".to_string()),
        Value::Number(-2.0) => Some("ENOENT".to_string()),
        Value::Number(-12.0) => Some("ENOMEM".to_string()),
        _ => None,
    }
}

fn dns_cancelled_error(rt: &mut Runtime, host: &str, qtype: u16) -> Value {
    let err = dns_query_error(rt, host, qtype, "ECANCELLED");
    if let Value::Object(obj) = err {
        rt.object_set(obj, "syscall".into(), dns_sval(rt, dns_query_label(qtype)));
        rt.object_set(obj, "hostname".into(), dns_sval(rt, host));
        Value::Object(obj)
    } else {
        err
    }
}

fn resolver_server(rt: &mut Runtime, resolver: rusty_js_runtime::ObjectRef) -> String {
    match rt.object_get(resolver, "__dns_resolver_server") {
        Value::String(s) => s.as_str().to_string(),
        _ => format!("{}:53", dns_proto::system_resolver()),
    }
}

fn default_resolver_owner(rt: &mut Runtime, promises: bool) -> rusty_js_runtime::ObjectRef {
    let resolver = new_object(rt);
    let resolver_id = NEXT_RESOLVER_ID.fetch_add(1, Ordering::Relaxed);
    rt.object_set(
        resolver,
        "__dns_resolver_id".into(),
        Value::Number(resolver_id as f64),
    );
    let server = if promises {
        DNS_SERVERS_PROMISES.with(|servers| servers.borrow().first().cloned())
    } else {
        DNS_SERVERS.with(|servers| servers.borrow().first().cloned())
    }
    .unwrap_or_else(|| format!("{}:53", dns_proto::system_resolver()));
    rt.object_set(
        resolver,
        "__dns_resolver_server".into(),
        dns_sval(rt, &server),
    );
    resolver
}

fn resolver_servers_get(rt: &mut Runtime, resolver: rusty_js_runtime::ObjectRef) -> Value {
    let servers = rt.alloc_object(Object::new_array());
    let server = resolver_server(rt, resolver);
    let server = dns_normalize_server(&server).unwrap_or(server);
    rt.object_set(servers, "0".into(), dns_sval(rt, &server));
    rt.object_set(servers, "length".into(), Value::Number(1.0));
    Value::Object(servers)
}

fn resolver_set_servers(
    rt: &mut Runtime,
    resolver: rusty_js_runtime::ObjectRef,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let resolver_id = match rt.object_get(resolver, "__dns_resolver_id") {
        Value::Number(id) => id as u64,
        _ => 0,
    };
    let has_pending = RESOLVER_QUERIES.with(|queries| {
        queries
            .borrow()
            .iter()
            .any(|query| query.agent_id == rt.agent_id() && query.resolver_id == resolver_id)
    });
    if has_pending {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_DNS_SET_SERVERS_FAILED",
            "c-ares failed to set servers: \"There are pending queries.\"",
        ));
    }
    let Value::Object(servers) = args.first().cloned().unwrap_or(Value::Undefined) else {
        return Err(dns_invalid_arg_value(
            rt,
            "The argument 'servers' must be an array.",
        ));
    };
    let Value::String(server) = rt.object_get(servers, "0") else {
        return Err(dns_invalid_arg_value(
            rt,
            "The argument 'servers' must contain an IP address.",
        ));
    };
    rt.object_set(
        resolver,
        "__dns_resolver_server".into(),
        dns_sval(rt, server.as_str()),
    );
    Ok(Value::Undefined)
}

fn resolver_option_positive_int(
    rt: &mut Runtime,
    options: rusty_js_runtime::ObjectRef,
    name: &str,
) -> Result<Option<usize>, RuntimeError> {
    let value = rt.object_get(options, name);
    if matches!(value, Value::Undefined) {
        return Ok(None);
    }

    if name == "timeout" {
        return match value {
            Value::Number(value)
                if value.is_finite()
                    && value.fract() == 0.0
                    && (-1.0..(i32::MAX as f64)).contains(&value) =>
            {
                Ok(Some(if value == -1.0 {
                    usize::MAX
                } else {
                    value as usize
                }))
            }
            Value::Number(_) => Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"{name}\" is out of range. It must be an integer between -1 and {}.",
                    i32::MAX - 1
                ),
            )),
            value => Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"{name}\" option must be an integer.{}",
                    dns_received_suffix(rt, Some(&value))
                ),
            )),
        };
    }
    match value {

        Value::Number(value)
            if value.is_finite()
                && value.fract() == 0.0
                && (value > 0.0 || (value == 0.0 && value.is_sign_negative())) =>
        {
            Ok(Some(value as usize))
        }
        Value::Number(_) => Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!("The value of \"{name}\" is out of range. It must be a positive integer."),
        )),
        value => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"{name}\" option must be a positive integer.{}",
                dns_received_suffix(rt, Some(&value))
            ),
        )),
    }
}

fn resolver_start_query(
    rt: &mut Runtime,
    resolver: rusty_js_runtime::ObjectRef,
    args: &[Value],
    qtype: u16,
) -> Result<Value, RuntimeError> {
    let host = node_dns_name_arg(rt, args)?;
    let Some(callback) = args
        .iter()
        .rev()
        .find(|value| rt.is_callable(value))
        .cloned()
    else {
        return Err(dns_invalid_arg_value(
            rt,
            "The argument 'callback' must be a function.",
        ));
    };
    if let Some(error) = node_permission_denied(rt, &host, false) {
        crate::host_callback::deliver_user_callback(
            rt,
            callback,
            Value::Undefined,
            vec![error],
            None,
        )?;
        return Ok(Value::Undefined);
    }
    gate(rt, &host)?;
    let resolver_id = match rt.object_get(resolver, "__dns_resolver_id") {
        Value::Number(id) => id as u64,
        _ => return Ok(Value::Undefined),
    };
    let with_ttl = matches!(args.get(1), Some(Value::Object(options)) if matches!(rt.object_get(*options, "ttl"), Value::Boolean(true)));
    let (handle, _) = rusty_sockets::udp_bind("0.0.0.0:0")
        .map_err(|error| RuntimeError::TypeError(error.to_string()))?;
    let packet = dns_proto::build_query(&host, qtype, resolver_id as u16);
    let server = resolver_server(rt, resolver);
    if let Err(error) = rusty_sockets::udp_send_to(handle, &packet, &server) {
        let _ = rusty_sockets::handle_close(handle);

        let callback_root = retain_dns_callback(rt, &callback);
        let detail = error.to_string();
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::ResolverCompletionMacrotask,
            "dns resolver query start failure",
            Vec::new(),
            move |rt| {
                let error = dns_query_error(rt, &host, qtype, "EAI_FAIL");
                if let Value::Object(error) = &error {
                    rt.object_set(*error, "cause".into(), dns_sval(rt, &detail));
                }
                let _roots = rt.push_temporary_value_roots(&[callback.clone(), error.clone()]);
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Undefined,
                    vec![error],
                    None,
                )?;
                rt.release_host_roots(&callback_root);
                Ok(())
            },
        );
        return Ok(Value::Undefined);
    }
    let callback_root = retain_dns_callback(rt, &callback);
    let timeout_ms = match rt.object_get(resolver, "__dns_resolver_timeout") {
        Value::Number(value) => value as usize,
        _ => 4_000,
    };
    let tries = match rt.object_get(resolver, "__dns_resolver_tries") {
        Value::Number(value) => value as usize,
        _ => 4,
    };
    let max_timeout_ms = match rt.object_get(resolver, "__dns_resolver_maxTimeout") {
        Value::Number(value) => Some(value as usize),
        _ => None,
    };
    RESOLVER_QUERIES.with(|queries| {
        queries.borrow_mut().push(ResolverQuery {
            agent_id: rt.agent_id(),
            resolver_id,
            handle,
            hostname: host,
            syscall: dns_query_label(qtype).to_string(),
            qtype,
            with_ttl,
            packet,
            server,
            attempts: 1,
            tries,
            timeout_ms,
            max_timeout_ms,
            next_deadline: Instant::now() + Duration::from_millis(timeout_ms as u64),
            callback,
            callback_root,
        });
    });
    Ok(Value::Undefined)
}

fn resolver_promise_query(
    rt: &mut Runtime,
    resolver: rusty_js_runtime::ObjectRef,
    args: &[Value],
    qtype: u16,
    label: &'static str,
) -> Result<Value, RuntimeError> {
    let promise = new_promise(rt);
    let callback = crate::register::make_callable_rooted(
        rt,
        label,
        vec![promise],
        move |rt, callback_args| {
            match callback_args.first() {
                Some(Value::Null) | None => resolve_promise(
                    rt,
                    promise,
                    callback_args.get(1).cloned().unwrap_or(Value::Undefined),
                ),
                Some(error) => reject_promise(rt, promise, error.clone()),
            }
            Ok(Value::Undefined)
        },
    );
    let mut query_args = args.to_vec();
    query_args.push(Value::Object(callback));
    resolver_start_query(rt, resolver, &query_args, qtype)?;
    Ok(Value::Object(promise))
}

fn enqueue_resolver_callback(
    rt: &mut Runtime,
    query: ResolverQuery,
    result: Result<Vec<Rr>, String>,
) {
    let ResolverQuery {
        handle,
        hostname,
        syscall,
        qtype,
        with_ttl,
        callback,
        callback_root,
        ..
    } = query;
    let _ = rusty_sockets::handle_close(handle);
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::ResolverCompletionMacrotask,
        "dns resolver query completion",
        Vec::new(),
        move |rt| {
            let cb = callback.clone();
            match result {
                Ok(records) => {
                    let value = dns_build(rt, qtype, with_ttl, records);
                    let _roots = rt.push_temporary_value_roots(&[cb.clone(), value.clone()]);
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![Value::Null, value],
                        None,
                    )?;
                }
                Err(code) if code == "ECANCELLED" => {
                    let error = dns_cancelled_error(rt, &hostname, qtype);
                    if let Value::Object(error) = &error {
                        rt.object_set(*error, "syscall".into(), dns_sval(rt, &syscall));
                    }
                    let _roots = rt.push_temporary_value_roots(&[cb.clone(), error.clone()]);
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![error],
                        None,
                    )?;
                }
                Err(code) => {
                    let error = dns_query_error(rt, &hostname, qtype, &code);
                    let _roots = rt.push_temporary_value_roots(&[cb.clone(), error.clone()]);
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![error],
                        None,
                    )?;
                }
            }
            rt.release_host_roots(&callback_root);
            Ok(())
        },
    );
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let mut completed_lookups = Vec::new();
    PENDING_LOOKUPS.with(|pending| {
        let mut retained = Vec::new();
        for lookup in std::mem::take(&mut *pending.borrow_mut()) {
            if lookup.agent_id != rt.agent_id() {
                retained.push(lookup);
                continue;
            }
            match lookup.rx.try_recv() {
                Ok(result) => completed_lookups.push((lookup, result)),
                Err(mpsc::TryRecvError::Empty) => retained.push(lookup),
                Err(mpsc::TryRecvError::Disconnected) => completed_lookups
                    .push((lookup, Err("getaddrinfo worker disconnected".to_string()))),
            }
        }
        *pending.borrow_mut() = retained;
    });
    let mut ready = Vec::new();
    RESOLVER_QUERIES.with(|queries| {
        let mut retained = Vec::new();
        for mut query in std::mem::take(&mut *queries.borrow_mut()) {
            if query.agent_id != rt.agent_id() {
                retained.push(query);
                continue;
            }

            match rusty_sockets::udp_try_recv(query.handle, 65536) {
                Ok(Some((packet, _))) => {
                    let qtype = query.qtype;
                    ready.push((query, dns_proto::parse_response(&packet, qtype)))
                }
                Ok(None) if Instant::now() >= query.next_deadline => {
                    if query.attempts >= query.tries {
                        ready.push((query, Err("ETIMEOUT".to_string())));
                    } else {
                        let exponent = query.attempts.saturating_sub(1).min(20) as u32;
                        let delay = query.timeout_ms.saturating_mul(1usize << exponent);
                        let delay = query.max_timeout_ms.map_or(delay, |cap| delay.min(cap));
                        match rusty_sockets::udp_send_to(query.handle, &query.packet, &query.server)
                        {
                            Ok(_) => {
                                query.attempts += 1;
                                query.next_deadline =
                                    Instant::now() + Duration::from_millis(delay as u64);
                                retained.push(query);
                            }
                            Err(error) => ready.push((query, Err(error.to_string()))),
                        }
                    }
                }
                Ok(None) => retained.push(query),
                Err(error) => ready.push((query, Err(error.to_string()))),
            }
        }
        *queries.borrow_mut() = retained;
    });

    let progressed = !ready.is_empty()
        || !completed_lookups.is_empty()
        || has_pending_resolver_queries(rt)
        || PENDING_LOOKUPS.with(|pending| {
            pending
                .borrow()
                .iter()
                .any(|lookup| lookup.agent_id == rt.agent_id())
        });
    for (lookup, result) in completed_lookups {
        enqueue_lookup_completion(rt, lookup, result);
    }
    for (query, result) in ready {
        enqueue_resolver_callback(rt, query, result);
    }
    Ok(progressed)
}

pub fn has_pending_resolver_queries(rt: &Runtime) -> bool {
    RESOLVER_QUERIES.with(|queries| {
        queries
            .borrow()
            .iter()
            .any(|query| query.agent_id == rt.agent_id())
    }) || PENDING_LOOKUPS.with(|pending| {
        pending
            .borrow()
            .iter()
            .any(|lookup| lookup.agent_id == rt.agent_id())
    })
}

fn resolver_cancel(rt: &mut Runtime, resolver_id: u64) {
    let mut cancelled = Vec::new();
    RESOLVER_QUERIES.with(|queries| {
        let mut retained = Vec::new();
        for query in std::mem::take(&mut *queries.borrow_mut()) {
            if query.agent_id == rt.agent_id() && query.resolver_id == resolver_id {
                cancelled.push(query);
            } else {
                retained.push(query);
            }
        }
        *queries.borrow_mut() = retained;
    });
    for query in cancelled {
        enqueue_resolver_callback(rt, query, Err("ECANCELLED".to_string()));
    }
}

fn dns_reverse_name(ip: &str) -> String {
    if ip.contains(':') {

        return format!("{ip}.ip6.arpa");
    }
    let parts: Vec<&str> = ip.split('.').collect();
    let mut r: Vec<&str> = parts.clone();
    r.reverse();
    format!("{}.in-addr.arpa", r.join("."))
}

fn dns_reverse_empty_ok(ip: &str, err: &str) -> bool {
    matches!(ip, "127.0.0.1" | "::1") && matches!(err, "ENOTFOUND" | "ENODATA")
}

fn dns_service_name(port: u16) -> String {
    match port {
        21 => "ftp",
        22 => "ssh",
        25 => "smtp",
        53 => "domain",
        80 => "http",
        110 => "pop3",
        143 => "imap",
        443 => "https",
        587 => "submission",
        993 => "imaps",
        995 => "pop3s",
        _ => return port.to_string(),
    }
    .to_string()
}

fn dns_lookup_service(ip: &str, port: u16) -> Result<(String, String), String> {
    let host = match ip {
        "127.0.0.1" | "::1" => "localhost".to_string(),
        _ => return Err(format!("getHostByAddr ENOTFOUND {ip}")),
    };
    Ok((host, dns_service_name(port)))
}

fn dns_lookup_service_address(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    let address = node_host_arg(rt, args)?;
    if address.parse::<IpAddr>().is_ok() {
        Ok(address)
    } else {
        Err(dns_invalid_arg_value(
            rt,
            &format!("The argument 'address' is invalid. Received '{address}'"),
        ))
    }
}

fn dns_lookup_service_port(rt: &mut Runtime, args: &[Value]) -> Result<u16, RuntimeError> {
    match args.get(1) {
        Some(Value::Number(port))
            if port.is_finite()
                && port.fract() == 0.0
                && (0.0..=u16::MAX as f64).contains(port) =>
        {
            Ok(*port as u16)
        }
        _ => Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_SOCKET_BAD_PORT",
            "Port should be >= 0 and < 65536",
        )),
    }
}

fn dns_special_use_not_found(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    host.eq_ignore_ascii_case("onion") || host.to_ascii_lowercase().ends_with(".onion")
}

fn dns_query(rt: &mut Runtime, host: &str, qtype: u16) -> Result<Value, String> {
    if let Some(error) = internal_test_query_error(rt, host, qtype) {
        return Err(error);
    }

    if dns_special_use_not_found(host) {
        return Err("ENOTFOUND".to_string());
    }
    let server = dns_proto::system_resolver();
    let rrs = dns_proto::query(&server, host, qtype)?;
    Ok(dns_build(rt, qtype, false, rrs))
}

fn dns_install_constants(rt: &mut Runtime, obj: rusty_js_runtime::value::ObjectRef) {
    let strs: &[(&str, &str)] = &[
        ("ADDRGETNETWORKPARAMS", "EADDRGETNETWORKPARAMS"),
        ("BADFAMILY", "EBADFAMILY"),
        ("BADFLAGS", "EBADFLAGS"),
        ("BADHINTS", "EBADHINTS"),
        ("BADNAME", "EBADNAME"),
        ("BADQUERY", "EBADQUERY"),
        ("BADRESP", "EBADRESP"),
        ("BADSTR", "EBADSTR"),
        ("CANCELLED", "ECANCELLED"),
        ("CONNREFUSED", "ECONNREFUSED"),
        ("DESTRUCTION", "EDESTRUCTION"),
        ("EOF", "EOF"),
        ("FILE", "EFILE"),
        ("FORMERR", "EFORMERR"),
        ("LOADIPHLPAPI", "ELOADIPHLPAPI"),
        ("NODATA", "ENODATA"),
        ("NOMEM", "ENOMEM"),
        ("NONAME", "ENONAME"),
        ("NOTFOUND", "ENOTFOUND"),
        ("NOTIMP", "ENOTIMP"),
        ("NOTINITIALIZED", "ENOTINITIALIZED"),
        ("REFUSED", "EREFUSED"),
        ("SERVFAIL", "ESERVFAIL"),
        ("TIMEOUT", "ETIMEOUT"),
    ];
    for (k, v) in strs {
        rt.object_set(
            obj,
            (*k).to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                (*v).to_string(),
            ))),
        );
    }
}

pub fn install(rt: &mut Runtime) {
    dns_initialize_default_servers();
    let ns = new_object(rt);

    register_method(rt, ns, "lookup", |rt, args| {
        let (family, all) = node_lookup_options(rt, args, true)?;
        let host = node_lookup_host_arg(rt, args)?;
        let cb = args.iter().rev().cloned().find(|v| rt.is_callable(v));
        dns_required_callback(rt, args)?;
        if let Some(error) = node_permission_denied(rt, &host, true) {
            crate::host_callback::deliver_user_callback(
                rt,
                cb.expect("dns.lookup callback was validated"),
                Value::Undefined,
                vec![error],
                None,
            )?;
            return Ok(Value::Undefined);
        }
        gate(rt, &host)?;
        if let Some(error) = internal_test_getaddrinfo_error(rt, &host) {
            if let Some(cb) = cb {
                let cb_root = retain_dns_callback(rt, &cb);
                let error_roots = match &error {
                    Value::Object(id) => vec![*id],
                    _ => Vec::new(),
                };
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::ResolverCompletionMacrotask,
                    "dns.lookup injected err",
                    error_roots,
                    move |rt| {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            cb.clone(),
                            Value::Undefined,
                            vec![error.clone()],
                            None,
                        )?;
                        rt.release_host_roots(&cb_root);
                        Ok(())
                    },
                );
            }
            return Ok(Value::Undefined);
        }
        if let Some(callback) = cb {
            start_lookup(rt, host, family, all, LookupDelivery::Callback(callback));
        }
        return Ok(Value::Undefined);

        if all {
            let res = resolve_all_pairs(&host, family);
            if let Some(cb) = cb {
                let cb_root = retain_dns_callback(rt, &cb);
                match res {
                    Ok(pairs) => rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::ResolverCompletionMacrotask,
                        "dns.lookup all cb",
                        Vec::new(),
                        move |rt| {
                            let cb_v = cb.clone();
                            let arr = dns_lookup_all_array(rt, pairs.clone());
                            let _call_roots =
                                rt.push_temporary_value_roots(&[cb_v.clone(), arr.clone()]);
                            let _ =
                                rt.call_function(cb_v, Value::Undefined, vec![Value::Null, arr]);
                            rt.release_host_roots(&cb_root);
                            Ok(())
                        },
                    ),
                    Err(e) => rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::ResolverCompletionMacrotask,
                        "dns.lookup all err",
                        Vec::new(),
                        move |rt| {
                            let cb_v = cb.clone();
                            let err = dns_error_host(rt, &e, "ENOTFOUND", &host);
                            let _call_roots =
                                rt.push_temporary_value_roots(&[cb_v.clone(), err.clone()]);
                            let _ = rt.call_function(cb_v, Value::Undefined, vec![err]);
                            rt.release_host_roots(&cb_root);
                            Ok(())
                        },
                    ),
                }
            }
            return Ok(Value::Undefined);
        }
        let res = resolve_one(&host, family);
        if let Some(cb) = cb {
            let cb_root = retain_dns_callback(rt, &cb);
            match res {
                Ok((addr, fam)) => rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::ResolverCompletionMacrotask,
                    "dns.lookup cb",
                    Vec::new(),
                    move |rt| {
                        let cb_v = cb.clone();
                        let _call_roots =
                            rt.push_temporary_value_roots(std::slice::from_ref(&cb_v));
                        let _ = rt.call_function(
                            cb_v,
                            Value::Undefined,
                            vec![
                                Value::Null,
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    addr,
                                ))),
                                Value::Number(fam as f64),
                            ],
                        );
                        rt.release_host_roots(&cb_root);
                        Ok(())
                    },
                ),
                Err(e) => rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::ResolverCompletionMacrotask,
                    "dns.lookup err",
                    Vec::new(),
                    move |rt| {
                        let cb_v = cb.clone();
                        let err = dns_error_host(rt, &e, "ENOTFOUND", &host);
                        let _call_roots =
                            rt.push_temporary_value_roots(&[cb_v.clone(), err.clone()]);
                        let _ = rt.call_function(cb_v, Value::Undefined, vec![err]);
                        rt.release_host_roots(&cb_root);
                        Ok(())
                    },
                ),
            }
        }
        Ok(Value::Undefined)
    });

    for (name, qtype) in [
        ("resolve4", dns_proto::T_A),
        ("resolve6", dns_proto::T_AAAA),
    ] {
        register_method(rt, ns, name, move |rt, args| {
            let resolver = default_resolver_owner(rt, false);
            resolver_start_query(rt, resolver, args, qtype)
        });
    }

    let promises = new_object(rt);
    register_method(rt, promises, "lookup", |rt, args| {

        let lookup_options = node_lookup_options(rt, args, false)?;

        if lookup_hostname_rejects_promise(args) {
            let p = new_promise(rt);
            let error = node_lookup_host_arg(rt, args).expect_err("invalid lookup hostname");
            let RuntimeError::Thrown(reason) = error else {
                unreachable!("dns invalid-value errors are JS exceptions");
            };
            reject_promise(rt, p, reason);
            return Ok(Value::Object(p));
        }
        let host = node_lookup_host_arg(rt, args)?;
        let (family, all) = lookup_options;
        let p = new_promise(rt);
        if let Some(error) = node_permission_denied(rt, &host, true) {
            reject_promise(rt, p, error);
            return Ok(Value::Object(p));
        }
        gate(rt, &host)?;
        let (internal_hook_called, completion) = internal_test_getaddrinfo_completion(rt, &host);
        if let Some(completion) = completion {
            match completion {
                Err(error) => reject_promise(rt, p, error),
                Ok(addresses) => {
                    let pairs = addresses
                        .into_iter()
                        .map(|address| {
                            let inferred = address
                                .parse::<IpAddr>()
                                .map(|ip| if ip.is_ipv4() { 4 } else { 6 })
                                .unwrap_or(0);
                            (address, if family == 0 { inferred } else { family })
                        })
                        .collect::<Vec<_>>();
                    if all {
                        let out = dns_lookup_all_array(rt, pairs);
                        let _promise_roots =
                            rt.push_temporary_value_roots(&[Value::Object(p), out.clone()]);
                        resolve_promise(rt, p, out);
                    } else if let Some((address, family)) = pairs.into_iter().next() {
                        let out = dns_lookup_object(rt, address, family);
                        let _promise_roots =
                            rt.push_temporary_value_roots(&[Value::Object(p), out.clone()]);
                        resolve_promise(rt, p, out);
                    } else {
                        let error = dns_error_host(rt, "getaddrinfo ENOTFOUND", "ENOTFOUND", &host);
                        reject_promise(rt, p, error);
                    }
                }
            }
            return Ok(Value::Object(p));
        }
        if !internal_hook_called {
            if let Some(error) = internal_test_getaddrinfo_error(rt, &host) {
                reject_promise(rt, p, error);
                return Ok(Value::Object(p));
            }
        }
        start_lookup(rt, host, family, all, LookupDelivery::Promise(p));
        return Ok(Value::Object(p));

        if all {
            match resolve_all_pairs(&host, family) {
                Ok(pairs) => {
                    let out = dns_lookup_all_array(rt, pairs);
                    let _promise_roots =
                        rt.push_temporary_value_roots(&[Value::Object(p), out.clone()]);
                    resolve_promise(rt, p, out);
                }
                Err(e) => {
                    let err = dns_error_host(rt, &e, "ENOTFOUND", &host);
                    reject_promise(rt, p, err);
                }
            }
            return Ok(Value::Object(p));
        }
        match resolve_one(&host, family) {
            Ok((addr, fam)) => {
                let out = dns_lookup_object(rt, addr, fam);
                let _promise_roots =
                    rt.push_temporary_value_roots(&[Value::Object(p), out.clone()]);
                resolve_promise(rt, p, out);
            }
            Err(e) => {
                let err = dns_error_host(rt, &e, "ENOTFOUND", &host);
                reject_promise(rt, p, err);
            }
        }
        Ok(Value::Object(p))
    });

    for (name, qtype) in [
        ("resolve4", dns_proto::T_A),
        ("resolve6", dns_proto::T_AAAA),
    ] {
        register_method(rt, promises, name, move |rt, args| {
            let resolver = default_resolver_owner(rt, true);
            resolver_promise_query(rt, resolver, args, qtype, "dns.promises.resolve completion")
        });
    }
    register_method(rt, promises, "getServers", |rt, _a| {
        Ok(dns_servers_get(rt, true))
    });
    register_method(rt, promises, "setServers", |rt, args| {
        dns_set_servers(rt, args, true)
    });
    register_method(rt, promises, "getDefaultResultOrder", |_rt, _a| {
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(dns_result_order_get()),
        )))
    });
    register_method(rt, promises, "setDefaultResultOrder", |rt, args| {
        dns_set_result_order(rt, args)
    });

    for (m, qt) in [
        ("resolveCname", dns_proto::T_CNAME),
        ("resolveMx", dns_proto::T_MX),
        ("resolveTxt", dns_proto::T_TXT),
        ("resolveNs", dns_proto::T_NS),
        ("resolveSoa", dns_proto::T_SOA),
        ("resolveSrv", dns_proto::T_SRV),
        ("resolvePtr", dns_proto::T_PTR),
    ] {
        register_method(rt, promises, m, move |rt, args| {
            let resolver = default_resolver_owner(rt, true);
            resolver_promise_query(rt, resolver, args, qt, "dns.promises.resolve completion")
        });
    }
    register_method(rt, promises, "resolve", |rt, args| {
        let host = node_dns_name_arg(rt, args)?;
        let qtype = dns_resolve_qtype(rt, args)?;
        let p = new_promise(rt);
        if let Some(error) = node_permission_denied(rt, &host, false) {
            reject_promise(rt, p, error);
            return Ok(Value::Object(p));
        }
        gate(rt, &host)?;
        match dns_query(rt, &host, qtype) {
            Ok(v) => resolve_promise(rt, p, v),
            Err(e) => {
                let err = dns_query_error(rt, &host, qtype, &e);
                reject_promise(rt, p, err);
            }
        }
        Ok(Value::Object(p))
    });
    register_method(rt, promises, "reverse", |rt, args| {
        let ip = node_dns_name_arg(rt, args)?;
        let p = new_promise(rt);
        if let Some(error) = node_permission_denied(rt, &ip, false) {
            reject_promise(rt, p, error);
            return Ok(Value::Object(p));
        }
        gate(rt, &ip)?;
        match dns_query(rt, &dns_reverse_name(&ip), dns_proto::T_PTR) {
            Ok(v) => resolve_promise(rt, p, v),
            Err(e) => {
                if dns_reverse_empty_ok(&ip, &e) {
                    let out = dns_string_array(rt, &[]);
                    resolve_promise(rt, p, out);
                } else {
                    let err = dns_error(rt, &e, &e);
                    reject_promise(rt, p, err);
                }
            }
        }
        Ok(Value::Object(p))
    });
    register_method(rt, promises, "lookupService", |rt, args| {
        let ip = dns_lookup_service_address(rt, args)?;
        let port = dns_lookup_service_port(rt, args)?;
        let p = new_promise(rt);
        if let Some(error) = node_permission_denied(rt, &ip, false) {
            reject_promise(rt, p, error);
            return Ok(Value::Object(p));
        }
        gate(rt, &ip)?;
        if let Some(error) = internal_test_getnameinfo_error(rt, &ip, port) {
            reject_promise(rt, p, error);
            return Ok(Value::Object(p));
        }
        match dns_lookup_service(&ip, port) {
            Ok((host, service)) => {
                let out = new_object(rt);
                rt.object_set(out, "hostname".into(), dns_sval(rt, &host));
                rt.object_set(out, "service".into(), dns_sval(rt, &service));
                resolve_promise(rt, p, Value::Object(out));
            }
            Err(e) => {
                let err = dns_error(rt, &e, "ENOTFOUND");
                reject_promise(rt, p, err);
            }
        }
        Ok(Value::Object(p))
    });
    register_method(rt, promises, "resolveAny", |rt, args| {
        let resolver = default_resolver_owner(rt, true);
        resolver_promise_query(
            rt,
            resolver,
            args,
            dns_proto::T_ANY,
            "dns.promises.resolveAny completion",
        )
    });
    for m in ["resolveCaa", "resolveNaptr", "resolveTlsa"] {
        let name = m;
        register_method(rt, promises, m, move |rt, args| {
            node_dns_name_arg(rt, args)?;
            let p = new_promise(rt);
            let err = dns_error(rt, &format!("{name}: not implemented"), "ENOTIMP");
            reject_promise(rt, p, err);
            Ok(Value::Object(p))
        });
    }

    install_dns_resolver_class(rt, promises, true);

    set_constant(rt, ns, "promises", Value::Object(promises));

    dns_install_constants(rt, promises);
    rt.define_global_property("dns_promises", Value::Object(promises));

    register_method(rt, ns, "getServers", |rt, _a| {
        Ok(dns_servers_get(rt, false))
    });
    register_method(rt, ns, "setServers", |rt, args| {
        dns_set_servers(rt, args, false)
    });

    register_method(rt, ns, "getDefaultResultOrder", |_rt, _a| {
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(dns_result_order_get()),
        )))
    });
    register_method(rt, ns, "setDefaultResultOrder", |rt, args| {
        dns_set_result_order(rt, args)
    });

    for (m, qt) in [
        ("resolveCname", dns_proto::T_CNAME),
        ("resolveMx", dns_proto::T_MX),
        ("resolveTxt", dns_proto::T_TXT),
        ("resolveNs", dns_proto::T_NS),
        ("resolveSoa", dns_proto::T_SOA),
        ("resolveSrv", dns_proto::T_SRV),
        ("resolvePtr", dns_proto::T_PTR),
    ] {
        register_method(rt, ns, m, move |rt, args| {
            let resolver = default_resolver_owner(rt, false);
            resolver_start_query(rt, resolver, args, qt)
        });
    }
    register_method(rt, ns, "resolve", |rt, args| {
        let host = node_dns_name_arg(rt, args)?;
        let qtype = dns_resolve_qtype(rt, args)?;
        let cb = args.iter().rev().cloned().find(|v| rt.is_callable(v));
        if let Some(error) = node_permission_denied(rt, &host, false) {
            if let Some(cb) = cb {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    vec![error],
                    None,
                )?;
                return Ok(Value::Undefined);
            }
            return Err(RuntimeError::Thrown(error));
        }
        gate(rt, &host)?;
        let res = dns_query(rt, &host, qtype);
        if let Some(cb) = cb {
            match res {
                Ok(v) => {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![Value::Null, v],
                        None,
                    )?;
                }
                Err(e) => {
                    let err = dns_query_error(rt, &host, qtype, &e);
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![err],
                        None,
                    )?;
                }
            }
        }
        Ok(Value::Undefined)
    });
    register_method(rt, ns, "reverse", |rt, args| {
        let ip = node_dns_name_arg(rt, args)?;
        let cb = args.iter().rev().cloned().find(|v| rt.is_callable(v));
        if let Some(error) = node_permission_denied(rt, &ip, false) {
            if let Some(cb) = cb {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    vec![error],
                    None,
                )?;
                return Ok(Value::Undefined);
            }
            return Err(RuntimeError::Thrown(error));
        }
        gate(rt, &ip)?;
        let res = dns_query(rt, &dns_reverse_name(&ip), dns_proto::T_PTR);
        if let Some(cb) = cb {
            match res {
                Ok(v) => {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![Value::Null, v],
                        None,
                    )?;
                }
                Err(e) => {
                    if dns_reverse_empty_ok(&ip, &e) {
                        let out = dns_string_array(rt, &[]);
                        crate::host_callback::deliver_user_callback(
                            rt,
                            cb,
                            Value::Undefined,
                            vec![Value::Null, out],
                            None,
                        )?;
                    } else {
                        let err = dns_error(rt, &e, &e);
                        crate::host_callback::deliver_user_callback(
                            rt,
                            cb,
                            Value::Undefined,
                            vec![err],
                            None,
                        )?;
                    }
                }
            }
        }
        Ok(Value::Undefined)
    });

    dns_install_constants(rt, ns);
    for (k, v) in [("ADDRCONFIG", 32.0), ("ALL", 16.0), ("V4MAPPED", 8.0)] {
        rt.object_set(ns, k.to_string(), Value::Number(v));
    }
    register_method(rt, ns, "lookupService", |rt, args| {
        let ip = dns_lookup_service_address(rt, args)?;
        let port = dns_lookup_service_port(rt, args)?;
        let cb = args.iter().rev().cloned().find(|v| rt.is_callable(v));
        dns_required_callback(rt, args)?;
        if let Some(error) = node_permission_denied(rt, &ip, false) {
            crate::host_callback::deliver_user_callback(
                rt,
                cb.expect("dns.lookupService callback was validated"),
                Value::Undefined,
                vec![error],
                None,
            )?;
            return Ok(Value::Undefined);
        }
        gate(rt, &ip)?;
        if let Some(error) = internal_test_getnameinfo_error(rt, &ip, port) {
            return Err(RuntimeError::Thrown(error));
        }
        let res = dns_lookup_service(&ip, port);
        if let Some(cb) = cb {
            match res {
                Ok((host, service)) => {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![Value::Null, dns_sval(rt, &host), dns_sval(rt, &service)],
                        None,
                    )?;
                }
                Err(e) => {
                    let err = dns_error(rt, &e, "ENOTFOUND");
                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Undefined,
                        vec![err],
                        None,
                    )?;
                }
            }
        }
        Ok(Value::Undefined)
    });
    register_method(rt, ns, "resolveAny", |rt, args| {
        let resolver = default_resolver_owner(rt, false);
        resolver_start_query(rt, resolver, args, dns_proto::T_ANY)
    });
    for m in ["resolveCaa", "resolveNaptr", "resolveTlsa"] {
        let nm = m;
        register_method(rt, ns, m, move |rt, args| {
            node_dns_name_arg(rt, args)?;
            if let Some(cb) = args.iter().rev().find(|v| rt.is_callable(v)).cloned() {
                let err = dns_error(rt, &format!("{nm}: not implemented"), "ENOTIMP");
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    vec![err],
                    None,
                )?;
            }
            Ok(Value::Undefined)
        });
    }

    install_dns_resolver_class(rt, ns, false);
    rt.define_global_property("dns", Value::Object(ns));
}

fn install_dns_resolver_class(
    rt: &mut Runtime,
    host_ns: rusty_js_runtime::ObjectRef,
    promise_mode: bool,
) {
    let resolver =
        crate::register::make_callable_rooted(rt, "Resolver", vec![host_ns], move |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(rt.current_this()),
            };
            let options = match args.first() {
                None | Some(Value::Undefined) => None,
                Some(Value::Object(options)) => Some(*options),
                Some(value) => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options\" argument must be of type object.{}",
                            dns_received_suffix(rt, Some(value))
                        ),
                    ));
                }
            };
            if let Some(options) = options {
                for name in ["timeout", "tries", "maxTimeout"] {
                    if let Some(value) = resolver_option_positive_int(rt, options, name)? {
                        rt.object_set(
                            this,
                            format!("__dns_resolver_{name}").into(),
                            Value::Number(value as f64),
                        );
                    }
                }
            }
            for m in [
                "resolve",
                "resolve4",
                "resolve6",
                "resolveAny",
                "resolveMx",
                "resolveTxt",
                "resolveSrv",
                "resolveNs",
                "resolveCname",
                "resolveSoa",
                "resolvePtr",
                "resolveCaa",
                "resolveNaptr",
                "reverse",
                "getServers",
                "setServers",
            ] {
                let f = rt.object_get(host_ns, m);
                if rt.is_callable(&f) {
                    rt.object_set(this, m.to_string(), f);
                }
            }
            let resolver_id = NEXT_RESOLVER_ID.fetch_add(1, Ordering::Relaxed);
            rt.object_set(
                this,
                "__dns_resolver_id".into(),
                Value::Number(resolver_id as f64),
            );

            let handle = new_object(rt);
            let handle_get_servers = crate::register::make_callable_rooted(
                rt,
                "ResolverHandle.getServers",
                vec![this],
                move |rt, _args| Ok(resolver_servers_get(rt, this)),
            );
            rt.object_set(
                handle,
                "getServers".into(),
                Value::Object(handle_get_servers),
            );
            rt.object_set(this, "_handle".into(), Value::Object(handle));
            register_method(rt, this, "getServers", |rt, _args| {
                let Value::Object(resolver) = rt.current_this() else {
                    return Ok(Value::Object(rt.alloc_object(Object::new_array())));
                };
                let Value::Object(handle) = rt.object_get(resolver, "_handle") else {
                    return Ok(Value::Object(rt.alloc_object(Object::new_array())));
                };
                let get_servers = rt.object_get(handle, "getServers");
                if rt.is_callable(&get_servers) {
                    if let Value::Object(servers) =
                        rt.call_function(get_servers, Value::Object(handle), Vec::new())?
                    {
                        if is_js_array(rt, servers) {
                            return Ok(Value::Object(servers));
                        }
                    }
                }
                Ok(Value::Object(rt.alloc_object(Object::new_array())))
            });
            register_method(rt, this, "setServers", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(obj) => obj,
                    _ => return Ok(Value::Undefined),
                };
                resolver_set_servers(rt, this, args)
            });
            for (method, qtype) in [
                ("resolve4", dns_proto::T_A),
                ("resolve6", dns_proto::T_AAAA),
            ] {
                register_method(rt, this, method, move |rt, args| {
                    let this = match rt.current_this() {
                        Value::Object(obj) => obj,
                        _ => return Ok(Value::Undefined),
                    };
                    if promise_mode {
                        let promise = new_promise(rt);
                        let callback = crate::register::make_callable_rooted(
                            rt,
                            "Resolver promise completion",
                            vec![promise],
                            move |rt, callback_args| {
                                match callback_args.first() {
                                    Some(Value::Null) | None => resolve_promise(
                                        rt,
                                        promise,
                                        callback_args.get(1).cloned().unwrap_or(Value::Undefined),
                                    ),
                                    Some(error) => reject_promise(rt, promise, error.clone()),
                                }
                                Ok(Value::Undefined)
                            },
                        );
                        let mut query_args = args.to_vec();
                        query_args.push(Value::Object(callback));
                        resolver_start_query(rt, this, &query_args, qtype)?;
                        Ok(Value::Object(promise))
                    } else {
                        resolver_start_query(rt, this, args, qtype)
                    }
                });
            }
            for (method, qtype) in [
                ("resolveAny", dns_proto::T_ANY),
                ("resolveCname", dns_proto::T_CNAME),
                ("resolveMx", dns_proto::T_MX),
                ("resolveTxt", dns_proto::T_TXT),
                ("resolveNs", dns_proto::T_NS),
                ("resolveSoa", dns_proto::T_SOA),
                ("resolveSrv", dns_proto::T_SRV),
                ("resolvePtr", dns_proto::T_PTR),
            ] {
                register_method(rt, this, method, move |rt, args| {
                    let this = match rt.current_this() {
                        Value::Object(obj) => obj,
                        _ => return Ok(Value::Undefined),
                    };
                    if promise_mode {
                        resolver_promise_query(rt, this, args, qtype, "Resolver promise completion")
                    } else {
                        resolver_start_query(rt, this, args, qtype)
                    }
                });
            }
            register_method(rt, this, "resolve", move |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(obj) => obj,
                    _ => return Ok(Value::Undefined),
                };
                let qtype = dns_resolve_qtype(rt, args)?;
                if promise_mode {
                    resolver_promise_query(rt, this, args, qtype, "Resolver promise completion")
                } else {
                    resolver_start_query(rt, this, args, qtype)
                }
            });
            if !promise_mode {
                register_method(rt, this, "reverse", |rt, args| {
                    let this = match rt.current_this() {
                        Value::Object(obj) => obj,
                        _ => return Ok(Value::Undefined),
                    };
                    let hostname = node_dns_name_arg(rt, args)?;
                    let mut query_args = args.to_vec();
                    if let Some(first) = query_args.first_mut() {
                        *first = dns_sval(rt, &dns_reverse_name(&hostname));
                    }
                    resolver_start_query(rt, this, &query_args, dns_proto::T_PTR)?;
                    let resolver_id = match rt.object_get(this, "__dns_resolver_id") {
                        Value::Number(id) => id as u64,
                        _ => return Ok(Value::Undefined),
                    };
                    RESOLVER_QUERIES.with(|queries| {
                        if let Some(query) = queries.borrow_mut().iter_mut().rev().find(|query| {
                            query.agent_id == rt.agent_id()
                                && query.resolver_id == resolver_id
                                && query.qtype == dns_proto::T_PTR
                        }) {
                            query.hostname = hostname;
                            query.syscall = "getHostByAddr".to_string();
                        }
                    });
                    Ok(Value::Undefined)
                });
            }
            register_method(rt, this, "cancel", |rt, _a| {
                if let Value::Object(this) = rt.current_this() {
                    if let Value::Number(id) = rt.object_get(this, "__dns_resolver_id") {
                        resolver_cancel(rt, id as u64);
                    }
                }
                Ok(Value::Undefined)
            });
            register_method(rt, this, "setLocalAddress", |rt, args| {
                let Value::Object(resolver) = rt.current_this() else {
                    return Ok(Value::Undefined);
                };
                resolver_set_local_address(rt, resolver, args)
            });
            Ok(rt.current_this())
        });
    let proto = new_object(rt);
    rt.object_set(proto, "constructor".into(), Value::Object(resolver));
    rt.object_set(resolver, "prototype".into(), Value::Object(proto));
    rt.object_set(host_ns, "Resolver".into(), Value::Object(resolver));
}
