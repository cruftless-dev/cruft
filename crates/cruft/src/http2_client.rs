
use crate::hpack::{HpackDecoder, HpackEncoder};
use crate::net::{install_emitter, net_emit, net_emit_result};
use crate::register::{make_callable, make_callable_rooted, new_object, register_method};
use rusty_js_runtime::value::{Object, ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

fn h2_emit_readable_end(rt: &mut Runtime, readable: ObjectRef) {
    rt.object_set(readable, "readableEnded".into(), Value::Boolean(true));
    if matches!(rt.object_get(readable, "readable"), Value::Boolean(true)) {
        rt.object_set(readable, "readable".into(), Value::Boolean(false));
    }
    net_emit(rt, readable, "end", Vec::new());
}

fn sval(s: &str) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        s.to_string(),
    )))
}

fn h2_type_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message) {
        Some(id) => {
            rt.object_set(id, "code".into(), sval(code));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn h2_range_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", message) {
        Some(id) => {
            rt.object_set(id, "code".into(), sval(code));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn h2_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    RuntimeError::Thrown(h2_coded_error(rt, code, message))
}

fn h2_fd_argument_description(rt: &mut Runtime, value: &Value) -> String {
    format!(
        "Received {}",
        rusty_js_runtime::node_received::specific_type(rt, value)
    )
}

fn altsvc_origin(value: &str) -> Option<String> {
    let (scheme, rest) = value.split_once("://")?;
    if !matches!(scheme, "http" | "https") || rest.is_empty() {
        return None;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    (!authority.is_empty()).then(|| format!("{scheme}://{authority}"))
}

fn altsvc_object_origin(rt: &Runtime, object: ObjectRef) -> Option<String> {
    ["__url_cache_origin__", "origin"]
        .into_iter()
        .find_map(|key| match rt.object_get(object, key) {
            Value::String(origin) => Some(origin.as_str().to_string()),
            _ => None,
        })
}

fn write_h2c_altsvc(session: ObjectRef, stream_id: u32, origin: &[u8], alt: &[u8]) -> bool {
    let frame = match rusty_http2_codec::encode_altsvc(stream_id, origin, alt) {
        Some(frame) => frame,
        None => return false,
    };
    H2C_CONNS.with(|connections| {
        connections
            .borrow()
            .iter()
            .flatten()
            .find(|connection| connection.session == session)
            .map(|connection| h2c_write(connection.stream_id, &frame).is_ok())
            .unwrap_or(false)
    })
}

pub(crate) fn h2_stream_reset_error(rt: &mut Runtime, code: u32) -> Value {
    let name = h2_error_code_name(code);
    h2_coded_error(
        rt,
        "ERR_HTTP2_STREAM_ERROR",
        &format!("Stream closed with error code {name}"),
    )
}

fn h2_raw_headers_array(rt: &mut Runtime, fields: &[(String, String)]) -> ObjectRef {
    let raw = rt.alloc_object(Object::new_array());
    let mut index = 0usize;
    for (name, value) in fields {
        rt.object_set(raw, index.to_string(), sval(name));
        rt.object_set(raw, (index + 1).to_string(), sval(value));
        index += 2;
    }
    rt.object_set(raw, "length".into(), Value::Number(index as f64));
    raw
}

fn h2_sent_headers_record(rt: &mut Runtime, fields: &[(String, Value)]) -> ObjectRef {
    let record = new_object(rt);
    rt.set_object_prototype_internal(record, None);
    for (name, value) in fields {
        rt.object_set(record, name.clone(), value.clone());
    }
    record
}

fn h2_sensitive_symbol(rt: &mut Runtime) -> Option<Rc<String>> {
    let Value::Object(http2) = rt.global_get("http2") else {
        return None;
    };
    match rt.object_get(http2, "sensitiveHeaders") {
        Value::Symbol(symbol) => Some(symbol),
        _ => None,
    }
}

fn h2_set_sensitive_headers(rt: &mut Runtime, headers: ObjectRef, names: &[String]) {
    let Some(symbol) = h2_sensitive_symbol(rt) else {
        return;
    };
    let list = rt.alloc_object(Object::new_array());
    for (index, name) in names.iter().enumerate() {
        rt.object_set(list, index.to_string(), sval(name));
    }
    rt.object_set(list, "length".into(), Value::Number(names.len() as f64));
    rt.obj_mut(headers).dict_mut().insert(
        PropertyKey::Symbol(symbol),
        PropertyDescriptor {
            value: Value::Object(list),
            writable: true,
            enumerable: true,
            configurable: true,
            getter: None,
            setter: None,
        },
    );
}

fn h2_caller_sensitive(rt: &mut Runtime, headers: Option<ObjectRef>) -> Vec<String> {
    let (Some(headers), Some(symbol)) = (headers, h2_sensitive_symbol(rt)) else {
        return Vec::new();
    };
    let Value::Object(list) = rt.object_get_pk(headers, &PropertyKey::Symbol(symbol)) else {
        return Vec::new();
    };
    (0..rt.array_length(list))
        .filter_map(|index| {
            rt.coerce_to_string(&rt.object_get(list, &index.to_string()))
                .ok()
        })
        .map(|name| name.to_ascii_lowercase())
        .collect()
}

pub(crate) fn h2_received_headers_object(rt: &mut Runtime) -> ObjectRef {
    let headers = new_object(rt);
    rt.set_object_prototype_internal(headers, None);
    if let Value::Object(http2) = rt.global_get("http2") {
        if let Value::Symbol(symbol) = rt.object_get(http2, "sensitiveHeaders") {
            let sensitive = rt.alloc_object(Object::new_array());
            rt.object_set(sensitive, "length".into(), Value::Number(0.0));
            rt.obj_mut(headers).dict_mut().insert(
                PropertyKey::Symbol(symbol),
                PropertyDescriptor {
                    value: Value::Object(sensitive),
                    writable: true,
                    enumerable: true,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
    headers
}

fn h2_inspect(rt: &mut Runtime, value: &Value) -> String {
    if let Value::Object(util) = rt.global_get("__cruft_util") {
        let inspect = rt.object_get(util, "inspect");
        if rt.is_callable(&inspect) {
            if let Ok(Value::String(text)) =
                rt.call_function(inspect, Value::Undefined, vec![value.clone()])
            {
                return text.as_str().to_string();
            }
        }
    }
    rt.coerce_to_string(value).unwrap_or_default()
}

fn h2_check_single_value(
    rt: &mut Runtime,
    pairs: &[(String, String)],
    strict: bool,
) -> Result<(), RuntimeError> {
    if !strict {
        return Ok(());
    }
    let mut seen: Vec<String> = Vec::new();
    for (name, _) in pairs {
        let lower = name.to_ascii_lowercase();
        if lower.starts_with(':') || !H2_SINGLE_VALUE_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if seen.contains(&lower) {
            return Err(h2_type_error(
                rt,
                "ERR_HTTP2_HEADER_SINGLE_VALUE",
                &format!("Header field \"{lower}\" must only have a single value"),
            ));
        }
        seen.push(lower);
    }
    Ok(())
}

const H2_SINGLE_VALUE_HEADERS: &[&str] = &[
    ":status",
    ":method",
    ":authority",
    ":scheme",
    ":path",
    ":protocol",
    "access-control-allow-credentials",
    "access-control-max-age",
    "access-control-request-method",
    "age",
    "authorization",
    "content-encoding",
    "content-language",
    "content-length",
    "content-location",
    "content-md5",
    "content-range",
    "content-type",
    "date",
    "dnt",
    "etag",
    "expires",
    "from",
    "host",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "if-range",
    "if-unmodified-since",
    "last-modified",
    "location",
    "max-forwards",
    "proxy-authorization",
    "range",
    "referer",
    "retry-after",
    "tk",
    "upgrade-insecure-requests",
    "user-agent",
    "x-content-type-options",
];

pub(crate) fn h2_set_received_header(
    rt: &mut Runtime,
    headers: ObjectRef,
    name: &str,
    value: Value,
) {
    if !rt.obj(headers).has_own_str(name) {
        if name == "set-cookie" {
            let values = rt.alloc_object(Object::new_array());
            rt.object_set(values, "0".into(), value);
            rt.object_set(values, "length".into(), Value::Number(1.0));
            rt.object_set(headers, name.to_string(), Value::Object(values));
        } else {
            rt.object_set(headers, name.to_string(), value);
        }
        return;
    }
    if H2_SINGLE_VALUE_HEADERS.contains(&name) {
        return;
    }
    let existing = rt.object_get(headers, name);
    if name == "set-cookie" {
        if let Value::Object(values) = existing {
            let index = rt.array_length(values);
            rt.object_set(values, index.to_string(), value);
            rt.object_set(values, "length".into(), Value::Number((index + 1) as f64));
        }
        return;
    }
    let separator = if name == "cookie" { "; " } else { ", " };
    let prior = match &existing {
        Value::String(text) => text.as_str().to_string(),
        _ => String::new(),
    };
    let next = match &value {
        Value::String(text) => text.as_str().to_string(),
        _ => String::new(),
    };
    rt.object_set(
        headers,
        name.to_string(),
        sval(&format!("{prior}{separator}{next}")),
    );
}

pub(crate) fn h2_coded_error(rt: &mut Runtime, code: &str, message: &str) -> Value {
    let ctor = rt.global_get("Error");
    if rt.is_callable(&ctor) {
        if let Ok(Value::Object(error)) = rt.construct(ctor, vec![sval(message)]) {
            rt.object_set(error, "code".into(), sval(code));
            return Value::Object(error);
        }
    }
    sval(message)
}

fn require_live_client_session(rt: &mut Runtime, session: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
        return Err(RuntimeError::Thrown(h2_coded_error(
            rt,
            "ERR_HTTP2_INVALID_SESSION",
            "The session has been destroyed",
        )));
    }
    Ok(())
}

fn publish_client_stream_close(rt: &mut Runtime, stream: ObjectRef) {
    let Some(Value::Object(registry)) = rt.engine_helpers.get("__cruft_dc_registry").cloned()
    else {
        return;
    };
    let Value::Object(holder) = rt.object_get(registry, "string:http2.client.stream.close") else {
        return;
    };
    let Value::Object(channel) = rt.object_get(holder, "__dc_strong_target") else {
        return;
    };
    let publish = rt.object_get(channel, "publish");
    if !rt.is_callable(&publish) {
        return;
    }
    let message = new_object(rt);
    rt.object_set(message, "stream".into(), Value::Object(stream));
    let _ = rt.call_function(
        publish,
        Value::Object(channel),
        vec![Value::Object(message)],
    );
}

fn client_stream_abort_error(rt: &mut Runtime) -> Value {
    let ctor = rt.global_get("Error");
    let message = sval("The operation was aborted");
    match rt.construct(ctor, vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(error, "name".into(), sval("AbortError"));
            rt.object_set(error, "code".into(), sval("ABORT_ERR"));
            Value::Object(error)
        }
        _ => message,
    }
}

fn retire_client_request_transport(rt: &mut Runtime, stream: ObjectRef) {
    let agent_id = rt.agent_id();
    let retired = PENDING_CLIENT_REQS.with(|requests| {
        let mut requests = requests.borrow_mut();
        let mut retired = Vec::new();
        for slot in requests.iter_mut() {
            let Some(request) = slot.as_ref() else {
                continue;
            };
            if request.agent_id == agent_id && request.stream == stream {
                let request = slot.take().expect("pending HTTP/2 request disappeared");
                let transport_id = request.transport_id.load(Ordering::Acquire);
                retired.push((transport_id, request.root_key, request.session));
            }
        }
        requests.retain(Option::is_some);
        retired
    });
    for (transport_id, root_key, session) in retired {

        let shared = transport_id != 0
            && PENDING_CLIENT_SESSIONS.with(|sessions| {
                sessions.borrow().iter().flatten().any(|pending| {
                    pending.agent_id == agent_id
                        && pending.transport_id.load(Ordering::Acquire) == transport_id
                })
            });
        if transport_id != 0 && !shared {
            let _ = rusty_sockets::stream_shutdown_both(transport_id);
        }
        rt.release_host_roots(&root_key);
        finish_graceful_client_close(rt, session);
    }
}

fn client_session_has_inflight(rt: &Runtime, session: ObjectRef) -> bool {
    let agent_id = rt.agent_id();
    let streams: Vec<ObjectRef> = PENDING_CLIENT_REQS.with(|requests| {
        requests
            .borrow()
            .iter()
            .flatten()
            .filter(|request| request.agent_id == agent_id && request.session == session)
            .map(|request| request.stream)
            .collect()
    });
    streams.into_iter().any(|stream| {
        !matches!(
            rt.object_get(stream, "__h2_client_terminal"),
            Value::Boolean(true)
        )
    })
}

fn finish_graceful_client_close(rt: &mut Runtime, session: ObjectRef) {
    if !matches!(
        rt.object_get(session, "__h2_graceful_closing"),
        Value::Boolean(true)
    ) || client_session_has_inflight(rt, session)
    {
        return;
    }
    rt.set_engine_sentinel(session, "__h2_graceful_closing", Value::Boolean(false));
    rt.enqueue_macrotask_rooted("http2.client.session.graceful", vec![session], move |rt| {
        if !matches!(
            rt.object_get(session, "__h2_session_torn_down"),
            Value::Boolean(true)
        ) {
            destroy_client_session_transport(rt, session);
        }
        Ok(())
    });
}

fn set_stream_destroyed(rt: &mut Runtime, target: ObjectRef, value: Value) {
    if matches!(
        rt.object_get(target, "__cruft_stream_destroyed"),
        Value::Undefined
    ) {
        rt.object_set(target, "destroyed".into(), value);
    } else {
        rt.set_engine_sentinel(target, "__cruft_stream_destroyed", value);
    }
}

fn client_stream_send_reset(rt: &mut Runtime, stream: ObjectRef, code: u32) {
    let Value::Number(stream_id) = rt.object_get(stream, "id") else {
        return;
    };
    let agent_id = rt.agent_id();
    let session = PENDING_CLIENT_REQS.with(|requests| {
        requests
            .borrow()
            .iter()
            .flatten()
            .find(|request| request.agent_id == agent_id && request.stream == stream)
            .map(|request| request.session)
    });
    let Some(session) = session else {
        return;
    };
    let request_tx = PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .find(|pending| pending.agent_id == agent_id && pending.session == session)
            .map(|pending| {
                (
                    pending.request_tx.clone(),
                    pending.control_tx.clone(),
                    Arc::clone(&pending.pending_resets),
                )
            })
    });
    let Some((request_tx, control_tx, pending_resets)) = request_tx else {
        return;
    };
    pending_resets.fetch_add(1, Ordering::AcqRel);
    let (reply, _) = std::sync::mpsc::channel();
    let _ = request_tx.send(ClientSessionCommand {
        stream_id: stream_id as u32,
        reset: Some(code),
        raw: None,
        headers: Vec::new(),
        body: None,
        open_only: false,
        sensitive: Vec::new(),
        reply,
    });
    let _ = control_tx.send(ClientSessionWake::Command);
}

fn h2_error_code_name(code: u32) -> String {
    let name = match code {
        0 => "NGHTTP2_NO_ERROR",
        1 => "NGHTTP2_PROTOCOL_ERROR",
        2 => "NGHTTP2_INTERNAL_ERROR",
        3 => "NGHTTP2_FLOW_CONTROL_ERROR",
        4 => "NGHTTP2_SETTINGS_TIMEOUT",
        5 => "NGHTTP2_STREAM_CLOSED",
        6 => "NGHTTP2_FRAME_SIZE_ERROR",
        7 => "NGHTTP2_REFUSED_STREAM",
        8 => "NGHTTP2_CANCEL",
        9 => "NGHTTP2_COMPRESSION_ERROR",
        10 => "NGHTTP2_CONNECT_ERROR",
        11 => "NGHTTP2_ENHANCE_YOUR_CALM",
        12 => "NGHTTP2_INADEQUATE_SECURITY",
        13 => "NGHTTP2_HTTP_1_1_REQUIRED",
        _ => return format!("{code}"),
    };
    name.to_string()
}

fn validate_h2_stream_code(rt: &mut Runtime, arg: Option<&Value>) -> Result<u32, RuntimeError> {
    match arg {
        None | Some(Value::Undefined) => Ok(0),
        Some(Value::Number(code)) => {
            let received = rusty_js_runtime::node_received::out_of_range_number(*code);

            if !(code.is_finite() && code.fract() == 0.0) {
                return Err(h2_range_error(
                    rt,
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"code\" is out of range. It must be an integer. Received {received}"
                    ),
                ));
            }
            if !(*code >= 0.0 && *code <= u32::MAX as f64) {
                return Err(h2_range_error(
                    rt,
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"code\" is out of range. It must be >= 0 && <= 4294967295. Received {received}"
                    ),
                ));
            }
            Ok(*code as u32)
        }
        Some(other) => {
            let received = h2_fd_argument_description(rt, other);
            Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"code\" argument must be of type number. {received}"),
            ))
        }
    }
}

fn client_stream_close(
    rt: &mut Runtime,
    stream: ObjectRef,
    args: &[Value],
) -> Result<(), RuntimeError> {
    let code = validate_h2_stream_code(rt, args.first())?;
    let callback = match args.get(1) {
        None | Some(Value::Undefined) => None,
        Some(value) if rt.is_callable(value) => Some(value.clone()),
        Some(other) => {
            let received = h2_fd_argument_description(rt, other);
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"callback\" argument must be of type function. {received}"),
            ));
        }
    };
    if matches!(rt.object_get(stream, "closed"), Value::Boolean(true))
        || matches!(
            rt.object_get(stream, "__h2_client_terminal"),
            Value::Boolean(true)
        )
    {
        return Ok(());
    }
    rt.object_set(stream, "closed".into(), Value::Boolean(true));
    rt.object_set(stream, "rstCode".into(), Value::Number(code as f64));
    if let Some(callback) = callback {
        let once = rt.object_get(stream, "once");
        if rt.is_callable(&once) {
            rt.call_function(once, Value::Object(stream), vec![sval("close"), callback])?;
        }
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http2 client stream close",
        vec![stream],
        move |rt| {
            if matches!(
                rt.object_get(stream, "__h2_client_terminal"),
                Value::Boolean(true)
            ) {
                return Ok(());
            }
            rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
            client_stream_send_reset(rt, stream, code);
            retire_client_request_transport(rt, stream);
            set_stream_destroyed(rt, stream, Value::Boolean(true));
            h2_emit_readable_end(rt, stream);
            let error = if code != 0 && code != 8 {
                let message = format!("Stream closed with error code {}", h2_error_code_name(code));
                Some(h2_coded_error(rt, "ERR_HTTP2_STREAM_ERROR", &message))
            } else {
                None
            };
            let destroy_hook = rt.object_get(stream, "_destroy");
            if rt.is_callable(&destroy_hook) {
                let done = make_callable(rt, "", |_rt, _args| Ok(Value::Undefined));
                let _ = rt.call_function(
                    destroy_hook,
                    Value::Object(stream),
                    vec![error.clone().unwrap_or(Value::Null), Value::Object(done)],
                );
            }
            if let Some(error) = error {
                net_emit(rt, stream, "error", vec![error]);
            }
            publish_client_stream_close(rt, stream);
            net_emit(rt, stream, "close", Vec::new());
            Ok(())
        },
    );
    Ok(())
}

fn client_remote_settings_defaults(rt: &mut Runtime) -> ObjectRef {
    let settings = new_object(rt);
    for (name, value) in [
        ("headerTableSize", Value::Number(4096.0)),
        ("enablePush", Value::Boolean(true)),
        ("initialWindowSize", Value::Number(65535.0)),
        ("maxFrameSize", Value::Number(16384.0)),
        ("maxConcurrentStreams", Value::Number(u32::MAX as f64)),
        ("maxHeaderListSize", Value::Number(u32::MAX as f64)),
        ("maxHeaderSize", Value::Number(u32::MAX as f64)),
        ("enableConnectProtocol", Value::Boolean(false)),
    ] {
        rt.object_set(settings, name.into(), value);
    }
    settings
}

fn client_session_settings(
    rt: &mut Runtime,
    session: ObjectRef,
    args: &[Value],
) -> Result<(), RuntimeError> {
    let wrapper = new_object(rt);
    rt.object_set(
        wrapper,
        "settings".into(),
        args.first().cloned().unwrap_or(Value::Undefined),
    );
    let mut custom = Vec::new();
    if let Some(Value::Object(input)) = args.first() {
        if let Value::Object(custom_settings) = rt.object_get(*input, "customSettings") {
            let keys = rt.ordinary_own_enumerable_string_keys(custom_settings);
            if keys.len() > 10 {
                return Err(RuntimeError::Thrown(h2_coded_error(
                    rt,
                    "ERR_HTTP2_TOO_MANY_CUSTOM_SETTINGS",
                    "Number of custom settings exceeds MAX_ADDITIONAL_SETTINGS",
                )));
            }
            for key in keys {
                let id = key.as_str().parse::<u32>().ok().filter(|id| *id <= 0xffff);
                let value = match rt.object_get(custom_settings, key.as_str()) {
                    Value::Number(value)
                        if value.fract() == 0.0 && value >= 0.0 && value <= u32::MAX as f64 =>
                    {
                        Some(value as u32)
                    }
                    _ => None,
                };
                let (Some(id), Some(value)) = (id, value) else {
                    let shown = rt.object_get(custom_settings, key.as_str());
                    let shown = h2_fd_argument_description(rt, &shown);
                    return Err(h2_range_error(
                        rt,
                        "ERR_HTTP2_INVALID_SETTING_VALUE",
                        &format!("Invalid value for setting \"customSettings\": {shown}"),
                    ));
                };
                custom.push((id as u16, value));
            }
        }
    }
    let mut settings = crate::node_stubs::http2_connect_settings(rt, Some(wrapper))?;
    for (id, value) in custom {
        if !settings.iter().any(|(existing, _)| *existing == id) {
            settings.push((id, value));
        }
    }
    let callback = match args.get(1) {
        None | Some(Value::Undefined) => None,
        Some(value) if rt.is_callable(value) => Some(value.clone()),
        Some(other) => {
            let received = h2_fd_argument_description(rt, other);
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"callback\" argument must be of type function. {received}"),
            ));
        }
    };
    let agent_id = rt.agent_id();
    let request_tx = PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .find(|pending| pending.agent_id == agent_id && pending.session == session)
            .map(|pending| (pending.request_tx.clone(), pending.control_tx.clone()))
    });
    let Some((request_tx, control_tx)) = request_tx else {
        return Ok(());
    };
    let count = match rt.object_get(session, "__h2_settings_sent") {
        Value::Number(count) => count as usize,
        _ => 0,
    };

    let acked = match rt.object_get(session, "__h2_settings_acked") {
        Value::Number(acked) => acked as usize,
        _ => 0,
    };
    let preface_pending = usize::from(!matches!(
        rt.object_get(session, "__h2_preface_acked"),
        Value::Boolean(true)
    ));
    let max = match rt.object_get(session, "__h2_max_outstanding_settings") {
        Value::Number(limit) => limit as usize,
        _ => 10,
    };
    if count.saturating_sub(acked) + preface_pending >= max {
        rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(true));
        if !matches!(
            rt.object_get(session, "__h2_settings_overflow"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(session, "__h2_settings_overflow", Value::Boolean(true));
            rt.enqueue_macrotask_rooted(
                "http2.client.settings.overflow",
                vec![session],
                move |rt| {
                    let error = h2_coded_error(
                        rt,
                        "ERR_HTTP2_MAX_PENDING_SETTINGS_ACK",
                        "Maximum number of pending settings acknowledgements",
                    );
                    net_emit(rt, session, "error", vec![error]);
                    let destroy = rt.object_get(session, "destroy");
                    if rt.is_callable(&destroy) {
                        let _ = rt.call_function(destroy, Value::Object(session), Vec::new());
                    }
                    Ok(())
                },
            );
        }
        return Ok(());
    }
    let entry = new_object(rt);
    rt.object_set(
        entry,
        "callback".into(),
        callback.unwrap_or(Value::Undefined),
    );
    rt.object_set(entry, "start".into(), Value::Number(h2_now_ms()));
    let projected = new_object(rt);
    for (id, value) in &settings {
        if let Some(name) = crate::node_stubs::http2_setting_name(*id) {
            let value = if matches!(name, "enablePush" | "enableConnectProtocol") {
                Value::Boolean(*value != 0)
            } else {
                Value::Number(*value as f64)
            };
            rt.object_set(projected, name.into(), value);
        }
    }
    rt.object_set(entry, "settings".into(), Value::Object(projected));
    rt.set_engine_sentinel(
        session,
        &format!("__h2_settings_entry_{count}"),
        Value::Object(entry),
    );
    rt.set_engine_sentinel(
        session,
        "__h2_settings_sent",
        Value::Number((count + 1) as f64),
    );
    rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(true));
    let frame_settings: Vec<rusty_http2_codec::Setting> = settings
        .iter()
        .map(|(id, value)| rusty_http2_codec::Setting {
            id: *id,
            value: *value,
        })
        .collect();
    let (reply, _) = std::sync::mpsc::channel();
    let _ = request_tx.send(ClientSessionCommand {
        stream_id: 0,
        reset: None,
        raw: Some(rusty_http2_codec::encode_settings_frame(&frame_settings)),
        headers: Vec::new(),
        body: None,
        open_only: false,
        sensitive: Vec::new(),
        reply,
    });
    let _ = control_tx.send(ClientSessionWake::Command);
    Ok(())
}

fn h2_now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn client_session_settings_acked(rt: &mut Runtime, session: ObjectRef) {

    if !matches!(
        rt.object_get(session, "__h2_preface_acked"),
        Value::Boolean(true)
    ) {
        rt.set_engine_sentinel(session, "__h2_preface_acked", Value::Boolean(true));
        let sent = match rt.object_get(session, "__h2_settings_sent") {
            Value::Number(count) => count as usize,
            _ => 0,
        };
        let acked_calls = match rt.object_get(session, "__h2_settings_acked") {
            Value::Number(count) => count as usize,
            _ => 0,
        };
        if acked_calls >= sent {
            rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(false));
        }
        let local = match rt.object_get(session, "localSettings") {
            Value::Object(local) => local,
            _ => client_remote_settings_defaults(rt),
        };
        rt.object_set(session, "localSettings".into(), Value::Object(local));
        net_emit(rt, session, "localSettings", vec![Value::Object(local)]);
        return;
    }
    let acked = match rt.object_get(session, "__h2_settings_acked") {
        Value::Number(count) => count as usize,
        _ => 0,
    };
    let sent = match rt.object_get(session, "__h2_settings_sent") {
        Value::Number(count) => count as usize,
        _ => 0,
    };
    if acked >= sent {
        return;
    }
    let key = format!("__h2_settings_entry_{acked}");
    rt.set_engine_sentinel(
        session,
        "__h2_settings_acked",
        Value::Number((acked + 1) as f64),
    );
    let Value::Object(entry) = rt.object_get(session, &key) else {
        return;
    };
    rt.set_engine_sentinel(session, &key, Value::Undefined);
    if acked + 1 >= sent {
        rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(false));
    }
    let Value::Object(applied) = rt.object_get(entry, "settings") else {
        return;
    };
    let local = match rt.object_get(session, "localSettings") {
        Value::Object(local) => local,
        _ => client_remote_settings_defaults(rt),
    };
    for name in rt.ordinary_own_enumerable_string_keys(applied) {
        let value = rt.object_get(applied, &name);
        rt.object_set(local, name.as_str().into(), value);
    }
    rt.object_set(session, "localSettings".into(), Value::Object(local));
    let duration = match rt.object_get(entry, "start") {
        Value::Number(start) => (h2_now_ms() - start).max(0.0),
        _ => 0.0,
    };
    let callback = rt.object_get(entry, "callback");
    if rt.is_callable(&callback) {
        let _ = rt.call_function(
            callback,
            Value::Object(session),
            vec![Value::Null, Value::Object(local), Value::Number(duration)],
        );
    }
    net_emit(rt, session, "localSettings", vec![Value::Object(local)]);
}

fn client_session_ping(
    rt: &mut Runtime,
    session: ObjectRef,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let (payload_arg, callback) = match args.first() {
        Some(value) if rt.is_callable(value) => (None, Some(value.clone())),
        other => (other.cloned(), args.get(1).cloned()),
    };
    let payload = match payload_arg {
        None | Some(Value::Undefined) => {
            let mut bytes = [0u8; 8];
            let seed = h2_now_ms().to_bits();
            bytes.copy_from_slice(&seed.to_be_bytes());
            bytes.to_vec()
        }
        Some(Value::Object(view)) if h2_is_array_buffer_view(rt, view) => {
            let bytes = crate::net::extract_bytes_pub(rt, &Value::Object(view));
            if bytes.len() != 8 {
                return Err(h2_range_error(
                    rt,
                    "ERR_HTTP2_PING_LENGTH",
                    "HTTP2 ping payload must be 8 bytes",
                ));
            }
            bytes
        }
        Some(other) => {
            let received = h2_fd_argument_description(rt, &other);
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"payload\" argument must be an instance of Buffer, TypedArray, or DataView. {received}"
                ),
            ));
        }
    };
    let callback = match callback {
        None | Some(Value::Undefined) => None,
        Some(value) if rt.is_callable(&value) => Some(value),
        Some(other) => {
            let received = h2_fd_argument_description(rt, &other);
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"callback\" argument must be of type function. {received}"),
            ));
        }
    };
    let outstanding = match rt.object_get(session, "__h2_ping_outstanding") {
        Value::Number(count) => count as usize,
        _ => 0,
    };
    let limit = match rt.object_get(session, "__h2_max_outstanding_pings") {
        Value::Number(limit) => limit as usize,
        _ => 10,
    };
    if outstanding >= limit {
        if let Some(callback) = callback {

            let error = h2_coded_error(rt, "ERR_HTTP2_PING_CANCEL", "HTTP2 ping cancelled");
            rt.call_function(callback, Value::Object(session), vec![error])?;
        }
        return Ok(Value::Boolean(false));
    }
    let agent_id = rt.agent_id();
    let request_tx = PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .find(|pending| pending.agent_id == agent_id && pending.session == session)
            .map(|pending| (pending.request_tx.clone(), pending.control_tx.clone()))
    });
    let Some((request_tx, control_tx)) = request_tx else {
        return Ok(Value::Boolean(false));
    };
    let hex: String = payload.iter().map(|byte| format!("{byte:02x}")).collect();
    let entry = new_object(rt);
    rt.object_set(
        entry,
        "callback".into(),
        callback.unwrap_or(Value::Undefined),
    );
    rt.object_set(entry, "start".into(), Value::Number(h2_now_ms()));
    rt.set_engine_sentinel(session, &format!("__h2_ping_{hex}"), Value::Object(entry));
    rt.set_engine_sentinel(
        session,
        "__h2_ping_outstanding",
        Value::Number((outstanding + 1) as f64),
    );
    let (reply, _) = std::sync::mpsc::channel();
    let _ = request_tx.send(ClientSessionCommand {
        stream_id: 0,
        reset: None,
        raw: Some(frame(0x6, 0, 0, &payload)),
        headers: Vec::new(),
        body: None,
        open_only: false,
        sensitive: Vec::new(),
        reply,
    });
    let _ = control_tx.send(ClientSessionWake::Command);
    Ok(Value::Boolean(true))
}

fn h2_is_array_buffer_view(rt: &mut Runtime, value: ObjectRef) -> bool {
    let Value::Object(array_buffer) = rt.global_get("ArrayBuffer") else {
        return false;
    };
    let is_view = rt.object_get(array_buffer, "isView");
    rt.is_callable(&is_view)
        && matches!(
            rt.call_function(
                is_view,
                Value::Object(array_buffer),
                vec![Value::Object(value)]
            ),
            Ok(Value::Boolean(true))
        )
}

fn client_session_ping_acked(rt: &mut Runtime, session: ObjectRef, payload: &[u8]) {
    let hex: String = payload.iter().map(|byte| format!("{byte:02x}")).collect();
    let key = format!("__h2_ping_{hex}");
    let Value::Object(entry) = rt.object_get(session, &key) else {
        return;
    };
    rt.set_engine_sentinel(session, &key, Value::Undefined);
    if let Value::Number(count) = rt.object_get(session, "__h2_ping_outstanding") {
        rt.set_engine_sentinel(
            session,
            "__h2_ping_outstanding",
            Value::Number((count - 1.0).max(0.0)),
        );
    }
    let duration = match rt.object_get(entry, "start") {
        Value::Number(start) => (h2_now_ms() - start).max(0.0),
        _ => 0.0,
    };
    let callback = rt.object_get(entry, "callback");
    if rt.is_callable(&callback) {
        let payload = crate::net::net_buffer_from_bytes(rt, payload);
        let _ = rt.call_function(
            callback,
            Value::Object(session),
            vec![Value::Null, Value::Number(duration), payload],
        );
    }
}

fn client_stream_fire_abort(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, "__h2_abort_fired"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_abort_fired", Value::Boolean(true));
    rt.set_engine_sentinel(stream, "__h2_aborted", Value::Boolean(true));
    rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
    client_stream_send_reset(rt, stream, 8);
    retire_client_request_transport(rt, stream);
    set_stream_destroyed(rt, stream, Value::Boolean(true));
    rt.object_set(stream, "closed".into(), Value::Boolean(true));
    rt.object_set(stream, "rstCode".into(), Value::Number(8.0));
    let error = client_stream_abort_error(rt);
    net_emit(rt, stream, "error", vec![error]);
    publish_client_stream_close(rt, stream);
    net_emit(rt, stream, "close", Vec::new());
}

fn finish_client_stream_reset(rt: &mut Runtime, stream: ObjectRef, code: u32, error: Value) {
    if matches!(
        rt.object_get(stream, "__h2_client_terminal"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
    set_stream_destroyed(rt, stream, Value::Boolean(true));
    rt.object_set(stream, "closed".into(), Value::Boolean(true));
    rt.object_set(stream, "rstCode".into(), Value::Number(code as f64));
    emit_client_stream_aborted(rt, stream);

    if code != 8 {
        net_emit(rt, stream, "error", vec![error]);
    }
    publish_client_stream_close(rt, stream);
    net_emit(rt, stream, "close", Vec::new());
}

fn emit_client_stream_aborted(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, "__h2_client_response_ended"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(stream, "__h2_client_aborted_emitted"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_client_aborted_emitted", Value::Boolean(true));
    rt.object_set(stream, "aborted".into(), Value::Boolean(true));
    net_emit(rt, stream, "aborted", Vec::new());
}

fn client_stream_destroy(rt: &mut Runtime, stream: ObjectRef, error: Option<Value>) {
    if matches!(
        rt.object_get(stream, "__h2_client_terminal"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(stream, "__h2_client_destroy_called"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_client_destroy_called", Value::Boolean(true));
    set_stream_destroyed(rt, stream, Value::Boolean(true));
    let code = if error.is_some() {
        rusty_http2_codec::ERR_INTERNAL_ERROR
    } else {
        8
    };
    rt.object_set(stream, "rstCode".into(), Value::Number(code as f64));
    let mut roots = vec![stream];
    if let Some(Value::Object(error)) = &error {
        roots.push(*error);
    }
    rt.enqueue_microtask_rooted("http2.client.stream.destroy", roots, move |rt| {
        if matches!(
            rt.object_get(stream, "__h2_client_terminal"),
            Value::Boolean(true)
        ) {
            return Ok(());
        }
        rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
        rt.object_set(stream, "closed".into(), Value::Boolean(true));
        client_stream_send_reset(rt, stream, code);
        retire_client_request_transport(rt, stream);
        if let Some(error) = error {
            net_emit(rt, stream, "error", vec![error]);
        }
        publish_client_stream_close(rt, stream);
        net_emit(rt, stream, "close", Vec::new());
        Ok(())
    });
}

fn make_client_pushed_stream(rt: &mut Runtime) -> ObjectRef {
    let pushed = new_object(rt);
    install_emitter(rt, pushed);
    for noop in ["pause", "close"] {
        register_method(rt, pushed, noop, |rt, _args| Ok(rt.current_this()));
    }
    register_method(rt, pushed, "setEncoding", |rt, args| {
        if let (Value::Object(this), Some(Value::String(encoding))) =
            (rt.current_this(), args.first())
        {
            rt.set_engine_sentinel(this, "__h2_client_encoding", sval(encoding.as_str()));
        }
        Ok(rt.current_this())
    });
    rt.object_set(pushed, "closed".into(), Value::Boolean(false));
    set_stream_destroyed(rt, pushed, Value::Boolean(false));
    rt.object_set(pushed, "rstCode".into(), Value::Number(0.0));
    let emitter_on = rt.object_get(pushed, "on");
    register_method(rt, pushed, "on", move |rt, args| {
        let result = rt.call_function(emitter_on.clone(), rt.current_this(), args.to_vec())?;
        if matches!(args.first(), Some(Value::String(event)) if event.as_str() == "data") {
            if let Value::Object(this) = rt.current_this() {
                rt.set_engine_sentinel(this, "__h2_push_wants_flow", Value::Boolean(true));
                if matches!(
                    rt.object_get(this, "__h2_push_complete"),
                    Value::Boolean(true)
                ) {
                    h2_client_push_flow(rt, this);
                }
            }
        }
        Ok(result)
    });
    register_method(rt, pushed, "resume", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.set_engine_sentinel(this, "__h2_push_wants_flow", Value::Boolean(true));
            if matches!(
                rt.object_get(this, "__h2_push_complete"),
                Value::Boolean(true)
            ) {
                h2_client_push_flow(rt, this);
            }
        }
        Ok(rt.current_this())
    });
    pushed
}

fn h2_client_push_flow(rt: &mut Runtime, pushed: ObjectRef) {
    if matches!(
        rt.object_get(pushed, "__h2_push_flowing"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(pushed, "__h2_push_flowing", Value::Boolean(true));
    rt.enqueue_microtask_rooted("http2.client.push.flow", vec![pushed], move |rt| {
        if matches!(
            rt.object_get(pushed, "__h2_push_has_body"),
            Value::Boolean(true)
        ) {
            let buf = rt.object_get(pushed, "__h2_push_body");
            let chunk = match rt.object_get(pushed, "__h2_client_encoding") {
                Value::String(encoding)
                    if matches!(
                        encoding.as_str().to_ascii_lowercase().as_str(),
                        "utf8" | "utf-8" | "ascii"
                    ) =>
                {
                    decode_client_stream_utf8(rt, pushed, &buf)
                }
                _ => buf,
            };
            net_emit(rt, pushed, "data", vec![chunk]);
        }
        h2_emit_readable_end(rt, pushed);
        rt.object_set(pushed, "closed".into(), Value::Boolean(true));
        publish_client_stream_close(rt, pushed);
        net_emit(rt, pushed, "close", Vec::new());
        Ok(())
    });
}

fn client_stream_schedule_abort(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, "__h2_abort_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_abort_scheduled", Value::Boolean(true));
    rt.set_engine_sentinel(stream, "__h2_aborted", Value::Boolean(true));
    set_stream_destroyed(rt, stream, Value::Boolean(true));

    client_stream_send_reset(rt, stream, 8);
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http2 client stream abort",
        vec![stream],
        move |rt| {
            client_stream_fire_abort(rt, stream);
            Ok(())
        },
    );
}

fn install_http2_stream_state_projection(rt: &mut Runtime, stream: ObjectRef) {
    rt.set_engine_sentinel(stream, "__h2_state_code", Value::Number(2.0));
    rt.set_engine_sentinel(stream, "__h2_state_weight", Value::Number(16.0));
    rt.set_engine_sentinel(
        stream,
        "__h2_state_sum_dependency_weight",
        Value::Number(0.0),
    );
    rt.set_engine_sentinel(stream, "__h2_state_local_close", Value::Number(0.0));
    rt.set_engine_sentinel(stream, "__h2_state_remote_close", Value::Number(0.0));
    rt.set_engine_sentinel(
        stream,
        "__h2_state_local_window_size",
        Value::Number(65_535.0),
    );
    let getter = make_callable(rt, "get state", |rt, _args| {
        let Value::Object(stream) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let projection = new_object(rt);

        if matches!(
            rt.object_get(stream, "__h2_session_destroyed"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Object(projection));
        }
        for (name, sentinel, default) in [
            ("state", "__h2_state_code", 2.0),
            ("weight", "__h2_state_weight", 16.0),
            (
                "sumDependencyWeight",
                "__h2_state_sum_dependency_weight",
                0.0,
            ),
            ("localClose", "__h2_state_local_close", 0.0),
            ("remoteClose", "__h2_state_remote_close", 0.0),
            ("localWindowSize", "__h2_state_local_window_size", 65_535.0),
        ] {
            let value = match rt.object_get(stream, sentinel) {
                Value::Number(value) => Value::Number(value),
                _ => Value::Number(default),
            };
            rt.object_set(projection, name.into(), value);
        }
        Ok(Value::Object(projection))
    });
    rt.obj_mut(stream).properties.insert(
        PropertyKey::String("state".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: false,
            configurable: true,
            getter: Some(Value::Object(getter)),
            setter: None,
        },
    );
}

fn install_http2_session_state_projection(rt: &mut Runtime, session: ObjectRef) {
    for (name, value) in [
        ("__h2_effective_local_window_size", 65_535.0),
        ("__h2_local_window_size", 65_535.0),
        ("__h2_remote_window_size", 65_535.0),
    ] {
        rt.set_engine_sentinel(session, name.into(), Value::Number(value));
    }
    let getter = make_callable(rt, "get state", |rt, _args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let state = new_object(rt);
        for (name, sentinel) in [
            (
                "effectiveLocalWindowSize",
                "__h2_effective_local_window_size",
            ),
            ("localWindowSize", "__h2_local_window_size"),
            ("remoteWindowSize", "__h2_remote_window_size"),
        ] {
            let value = match rt.object_get(session, sentinel) {
                Value::Number(value) => Value::Number(value),
                _ => Value::Number(65_535.0),
            };
            rt.object_set(state, name.into(), value);
        }

        let next_stream_id = match rt.object_get(session, "__h2_next_stream_id") {
            Value::Number(id) if id >= 1.0 => id,
            _ => 1.0,
        };
        for (name, value) in [
            ("effectiveRecvDataLength", 0.0),
            ("nextStreamID", next_stream_id),
            ("lastProcStreamID", 0.0),
            ("outboundQueueSize", 1.0),
            ("deflateDynamicTableSize", 0.0),
            ("inflateDynamicTableSize", 0.0),
        ] {
            rt.object_set(state, name.into(), Value::Number(value));
        }
        Ok(Value::Object(state))
    });
    rt.obj_mut(session).properties.insert(
        PropertyKey::String("state".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: false,
            configurable: true,
            getter: Some(Value::Object(getter)),
            setter: None,
        },
    );
}

fn make_client_stream(rt: &mut Runtime) -> ObjectRef {
    let stream = make_client_stream_object(rt);
    h2_capture_async_context(rt, stream);
    stream
}

fn make_client_stream_object(rt: &mut Runtime) -> ObjectRef {
    let duplex_proto = match rt.global_get("stream") {
        Value::Object(stream) => match rt.object_get(stream, "Duplex") {
            Value::Object(duplex) => match rt.object_get(duplex, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let stream = crate::stream::make_stream_instance(
        rt,
        None,
        None,
        "Duplex",
        duplex_proto,
        None,
        false,
        None,
    );
    install_http2_stream_state_projection(rt, stream);

    register_method(rt, stream, "_destroy", |rt, args| {
        if let Some(callback) = args.get(1).filter(|value| rt.is_callable(value)).cloned() {
            let error = args.first().cloned().unwrap_or(Value::Null);
            rt.call_function(callback, rt.current_this(), vec![error])?;
        }
        Ok(Value::Undefined)
    });
    register_method(rt, stream, "destroy", |rt, args| {
        if let Value::Object(stream) = rt.current_this() {
            let error = args
                .first()
                .filter(|value| !matches!(value, Value::Undefined | Value::Null))
                .cloned();
            client_stream_destroy(rt, stream, error);
        }
        Ok(rt.current_this())
    });

    crate::net::copy_emitter_methods_own(rt, stream);

    for method in ["on", "once", "addListener"] {
        let emitter_method = rt.object_get(stream, method);
        if !rt.is_callable(&emitter_method) {
            continue;
        }
        register_method(rt, stream, method, move |rt, args| {
            let result =
                rt.call_function(emitter_method.clone(), rt.current_this(), args.to_vec())?;
            if matches!(args.first(), Some(Value::String(event)) if event.as_str() == "data") {
                if let Value::Object(this) = rt.current_this() {
                    rt.set_engine_sentinel(
                        this,
                        "__h2_client_readable_flowing",
                        Value::Boolean(true),
                    );
                    schedule_client_stream_flush(rt, this);
                }
            }
            Ok(result)
        });
    }
    register_method(rt, stream, "priority", |rt, _args| {
        crate::process::emit_deprecation_warning_once(
            rt,
            "__cruft_http2_stream_priority_dep0194",
            "http2Stream.priority is longer supported after priority signalling was deprecated in RFC 9113",
            "DEP0194",
        );
        Ok(rt.current_this())
    });
    if let Some(proto) = duplex_proto {
        let _ = rt.ordinary_set_prototype_of(stream, Some(proto));
    }
    let constructor = new_object(rt);
    rt.object_set(constructor, "name".into(), sval("ClientHttp2Stream"));
    rt.object_set(stream, "constructor".into(), Value::Object(constructor));
    if let Value::Object(state) = rt.object_get(stream, "_writableState") {
        rt.object_set(state, "decodeStrings".into(), Value::Boolean(false));
    }
    stream
}

fn client_write_bytes(rt: &mut Runtime, args: &[Value]) -> Vec<u8> {
    match (args.first(), args.get(1)) {
        (Some(Value::String(value)), Some(Value::String(encoding))) => {
            crate::node_stubs::encode_buffer_write_value(
                value.as_str(),
                &encoding.as_str().to_ascii_lowercase(),
            )
        }
        (Some(Value::String(value)), _) => {
            crate::node_stubs::encode_buffer_write_value(value.as_str(), "utf8")
        }
        (Some(value), _) => crate::net::extract_bytes_pub(rt, value),
        _ => Vec::new(),
    }
}

fn queue_client_stream_body(rt: &mut Runtime, stream: ObjectRef, body: Value) {
    let queue = match rt.object_get(stream, "__h2_client_readable_queue") {
        Value::Object(queue) => queue,
        _ => {
            let queue = rt.alloc_object(Object::new_array());
            rt.object_set(
                stream,
                "__h2_client_readable_queue".into(),
                Value::Object(queue),
            );
            queue
        }
    };
    let index = rt.array_length(queue);
    rt.object_set(queue, index.to_string(), body);
    rt.object_set(queue, "length".into(), Value::Number((index + 1) as f64));
}

fn decode_client_stream_utf8(rt: &mut Runtime, stream: ObjectRef, chunk: &Value) -> Value {
    let mut bytes = match rt.object_get(stream, "__h2_client_decoder_pending") {
        Value::String(pending) => (0..pending.as_str().len() / 2)
            .filter_map(|i| u8::from_str_radix(&pending.as_str()[i * 2..i * 2 + 2], 16).ok())
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    bytes.extend_from_slice(&crate::net::extract_bytes_pub(rt, chunk));
    match std::str::from_utf8(&bytes) {
        Ok(text) => {
            rt.set_engine_sentinel(stream, "__h2_client_decoder_pending", sval(""));
            sval(text)
        }
        Err(error) if error.error_len().is_none() => {
            let valid = error.valid_up_to();
            let pending: String = bytes[valid..]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            rt.set_engine_sentinel(stream, "__h2_client_decoder_pending", sval(&pending));
            sval(std::str::from_utf8(&bytes[..valid]).unwrap_or(""))
        }
        Err(_) => {
            rt.set_engine_sentinel(stream, "__h2_client_decoder_pending", sval(""));
            sval(&String::from_utf8_lossy(&bytes))
        }
    }
}

fn client_stream_readable_drained(rt: &mut Runtime, stream: ObjectRef) -> bool {
    let Value::Object(queue) = rt.object_get(stream, "__h2_client_readable_queue") else {
        return true;
    };
    let cursor = match rt.object_get(stream, "__h2_client_readable_cursor") {
        Value::Number(cursor) if cursor.is_finite() && cursor >= 0.0 => cursor as usize,
        _ => 0,
    };
    cursor >= rt.array_length(queue)
}

fn schedule_client_stream_flush(rt: &mut Runtime, stream: ObjectRef) {
    rt.enqueue_microtask_rooted("http2.client.stream.flow", vec![stream], move |rt| {
        flush_client_stream_readable(rt, stream);
        Ok(())
    });
}

fn flush_client_stream_readable(rt: &mut Runtime, stream: ObjectRef) {

    if !matches!(
        rt.object_get(stream, "__h2_client_readable_flowing"),
        Value::Boolean(true)
    ) && !(matches!(
        rt.object_get(stream, "__h2_client_readable_end_pending"),
        Value::Boolean(true)
    ) && client_stream_readable_drained(rt, stream))
    {
        return;
    }
    if let Value::Object(queue) = rt.object_get(stream, "__h2_client_readable_queue") {
        let cursor = match rt.object_get(stream, "__h2_client_readable_cursor") {
            Value::Number(cursor) if cursor.is_finite() && cursor >= 0.0 => cursor as usize,
            _ => 0,
        };
        let length = rt.array_length(queue);
        for index in cursor..length {
            let chunk = rt.object_get(queue, &index.to_string());
            let chunk = match rt.object_get(stream, "__h2_client_encoding") {
                Value::String(encoding)
                    if matches!(
                        encoding.as_str().to_ascii_lowercase().as_str(),
                        "utf8" | "utf-8" | "ascii"
                    ) =>
                {
                    decode_client_stream_utf8(rt, stream, &chunk)
                }
                _ => chunk,
            };
            net_emit(rt, stream, "data", vec![chunk]);
        }
        rt.set_engine_sentinel(
            stream,
            "__h2_client_readable_cursor",
            Value::Number(length as f64),
        );
    }
    if matches!(
        rt.object_get(stream, "__h2_client_readable_end_pending"),
        Value::Boolean(true)
    ) && !matches!(
        rt.object_get(stream, "__h2_client_terminal"),
        Value::Boolean(true)
    ) {
        rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
        rt.object_set(stream, "closed".into(), Value::Boolean(true));
        set_stream_destroyed(rt, stream, Value::Boolean(false));
        rt.object_set(stream, "rstCode".into(), Value::Number(0.0));
        h2_emit_readable_end(rt, stream);
        publish_client_stream_close(rt, stream);
        net_emit(rt, stream, "close", Vec::new());
        let agent_id = rt.agent_id();
        let session = PENDING_CLIENT_REQS.with(|requests| {
            requests
                .borrow()
                .iter()
                .flatten()
                .find(|request| request.agent_id == agent_id && request.stream == stream)
                .map(|request| request.session)
        });
        if let Some(session) = session {
            finish_graceful_client_close(rt, session);
        }
    }
}

fn frame(ftype: u8, flags: u8, stream_id: u32, payload: &[u8]) -> Vec<u8> {
    let len = payload.len();
    let mut out = Vec::with_capacity(9 + len);
    out.push((len >> 16) as u8);
    out.push((len >> 8) as u8);
    out.push(len as u8);
    out.push(ftype);
    out.push(flags);
    out.extend_from_slice(&(stream_id & 0x7fff_ffff).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn headers_block(payload: &[u8], flags: u8) -> Vec<u8> {
    let mut start = 0usize;
    let mut end = payload.len();
    if flags & 0x08 != 0 && !payload.is_empty() {
        let pad = payload[0] as usize;
        start = 1;
        end = end.saturating_sub(pad);
    }
    if flags & 0x20 != 0 {
        start += 5;
    }
    if start > end {
        return Vec::new();
    }
    payload[start..end].to_vec()
}

fn data_block(payload: &[u8], flags: u8) -> Vec<u8> {
    if flags & 0x08 != 0 && !payload.is_empty() {
        let pad = payload[0] as usize;
        let end = payload.len().saturating_sub(pad);
        if 1 <= end {
            return payload[1..end].to_vec();
        }
        return Vec::new();
    }
    payload.to_vec()
}

fn push_promise_block(payload: &[u8], flags: u8) -> Vec<u8> {
    let (mut start, mut end) = (0usize, payload.len());
    if flags & 0x08 != 0 {
        let Some(&pad) = payload.first() else {
            return Vec::new();
        };
        start = 1;
        end = end.saturating_sub(pad as usize);
    }
    start = start.saturating_add(4);
    if start > end {
        return Vec::new();
    }
    payload[start..end].to_vec()
}

fn push_promise_stream_id(payload: &[u8], flags: u8) -> Option<u32> {
    let offset = if flags & 0x08 != 0 { 1 } else { 0 };
    let bytes: [u8; 4] = payload.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes) & 0x7fff_ffff)
}

struct H2PushedStream {

    promised_stream_id: u32,
    request_headers: Vec<(String, String)>,
    response_headers: Vec<(String, String)>,
    body: Vec<u8>,
}

trait H2Io {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String>;
    fn read(&mut self) -> Result<Vec<u8>, String>;
    fn close(&mut self);
}

struct TcpIo {
    id: u64,
}
impl H2Io for TcpIo {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        rusty_sockets::stream_write_all(self.id, data).map_err(|e| format!("write: {e:?}"))
    }
    fn read(&mut self) -> Result<Vec<u8>, String> {
        rusty_sockets::stream_read(self.id, 65536).map_err(|e| format!("read: {e:?}"))
    }
    fn close(&mut self) {
        let _ = rusty_sockets::handle_close(self.id);
    }
}

struct TlsIo {
    session: rusty_tls::driver::TlsSession<rusty_tls::driver::TcpTlsTransport>,
    acc: Vec<u8>,
}
impl H2Io for TlsIo {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        self.session
            .send_application_data(data)
            .map_err(|e| format!("tls write: {}", e.external_message()))
    }
    fn read(&mut self) -> Result<Vec<u8>, String> {
        match self.session.receive_application_data(&mut self.acc) {
            Ok(chunk) => Ok(chunk.to_vec()),
            Err(rusty_tls::record::TlsError::CloseNotify)
            | Err(rusty_tls::record::TlsError::UnexpectedEnd) => Ok(Vec::new()),
            Err(rusty_tls::record::TlsError::WouldBlock) => Ok(Vec::new()),
            Err(e) => Err(format!("tls read: {}", e.external_message())),
        }
    }
    fn close(&mut self) {}
}

fn h2_exchange(
    io: &mut dyn H2Io,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    trailer_rx: Option<&std::sync::mpsc::Receiver<Vec<(String, String)>>>,
    on_want_trailers: &mut dyn FnMut(),
    on_headers: &mut dyn FnMut(Vec<(String, String)>, u8),
    on_data: &mut dyn FnMut(Vec<u8>),
    on_parent_complete: &mut dyn FnMut(),
    on_push: &mut dyn FnMut(H2PushedStream),
) -> Result<(Vec<(String, String)>, Vec<u8>), String> {
    let mut out = h2_connection_preface(&[]);
    let mut enc = HpackEncoder::new();
    let hblock = enc.encode(headers);
    let wait_for_trailers = trailer_rx.is_some();
    let h_flags = if body.is_none() && !wait_for_trailers {
        0x04 | 0x01
    } else {
        0x04
    };
    out.extend_from_slice(&rusty_http2_codec::encode_headers(
        1,
        &hblock,
        h_flags & 0x01 != 0,
        h_flags & 0x04 != 0,
    ));
    io.write_all(&out)?;

    let mut pending_chunk = Vec::new();
    if let Some(b) = body {
        pending_chunk = io.read()?;
        let mut data = Vec::with_capacity(b.len() + (b.len() / 16_384 + 1) * 9);
        for (index, chunk) in b.chunks(16_384).enumerate() {
            let final_chunk = (index + 1) * 16_384 >= b.len();
            data.extend_from_slice(&frame(
                0x0,
                if final_chunk && !wait_for_trailers {
                    0x01
                } else {
                    0
                },
                1,
                chunk,
            ));
        }
        io.write_all(&data)?;
    }
    if let Some(trailer_rx) = trailer_rx {
        if pending_chunk.is_empty() {
            pending_chunk = io.read()?;
        }
        on_want_trailers();
        let trailers = trailer_rx
            .recv_timeout(std::time::Duration::from_secs(15))
            .map_err(|_| "h2: trailer command was not supplied".to_string())?;
        let block = enc.encode(&trailers);
        io.write_all(&rusty_http2_codec::encode_headers(1, &block, true, true))?;
    }

    let mut buf: Vec<u8> = Vec::new();
    let mut dec = HpackDecoder::new();
    let mut resp_headers: Vec<(String, String)> = Vec::new();
    let mut resp_body: Vec<u8> = Vec::new();
    let mut pending_pushes: HashMap<u32, H2PushedStream> = HashMap::new();
    let mut headers_emitted = false;
    let mut parent_ended = false;
    let mut saw_push = false;
    let mut guard = 0;
    while !parent_ended || !saw_push || !pending_pushes.is_empty() {
        guard += 1;
        if guard > 100_000 {
            return Err("h2: frame loop runaway".into());
        }
        let chunk = if pending_chunk.is_empty() {
            io.read()?
        } else {
            std::mem::take(&mut pending_chunk)
        };
        if chunk.is_empty() && buf.len() < 9 {
            break;
        }
        buf.extend_from_slice(&chunk);
        loop {
            if buf.len() < 9 {
                break;
            }
            let len = ((buf[0] as usize) << 16) | ((buf[1] as usize) << 8) | buf[2] as usize;
            if buf.len() < 9 + len {
                break;
            }
            let ftype = buf[3];
            let fflags = buf[4];
            let stream_id = u32::from_be_bytes([buf[5], buf[6], buf[7], buf[8]]) & 0x7fff_ffff;
            let payload = buf[9..9 + len].to_vec();
            buf.drain(0..9 + len);
            match ftype {
                0x4 => {
                    if fflags & 0x01 == 0 {
                        let _ = io.write_all(&frame(0x4, 0x01, 0, &[]));
                    }
                }
                0x1 if stream_id == 1 => {
                    let hb = headers_block(&payload, fflags);
                    let block = dec.decode(&hb)?;

                    if headers_emitted && !block.iter().any(|(name, _)| name == ":status") {
                        on_headers(block, fflags);
                    } else {
                        resp_headers = block;
                        if !headers_emitted {
                            on_headers(resp_headers.clone(), fflags);
                            headers_emitted = true;
                        }
                    }
                    if fflags & 0x01 != 0 {
                        parent_ended = true;
                        on_parent_complete();
                    }
                }
                0x1 => {
                    if let Some(push) = pending_pushes.get_mut(&stream_id) {
                        push.response_headers = dec.decode(&headers_block(&payload, fflags))?;
                    }
                    if fflags & 0x01 != 0 {
                        if let Some(push) = pending_pushes.remove(&stream_id) {
                            on_push(push);
                        }
                    }
                }
                0x0 if stream_id == 1 => {
                    let data = data_block(&payload, fflags);
                    if !data.is_empty() {
                        on_data(data.clone());
                        resp_body.extend_from_slice(&data);
                    }
                    if fflags & 0x01 != 0 {
                        parent_ended = true;
                        on_parent_complete();
                    }
                }
                0x0 => {
                    if let Some(push) = pending_pushes.get_mut(&stream_id) {
                        push.body.extend_from_slice(&data_block(&payload, fflags));
                    }
                    if fflags & 0x01 != 0 {
                        if let Some(push) = pending_pushes.remove(&stream_id) {
                            on_push(push);
                        }
                    }
                }
                0x3 if stream_id == 1 => {
                    if payload.len() != 4 {
                        return Err("h2: malformed RST_STREAM".into());
                    }
                    let code = u32::from_be_bytes(payload[..4].try_into().unwrap());
                    if code == 0 {
                        parent_ended = true;
                        on_parent_complete();
                    } else {
                        return Err(format!("h2-rst-stream:{code}"));
                    }
                }
                0x6 => {
                    if fflags & 0x01 == 0 {
                        let _ = io.write_all(&frame(0x6, 0x01, 0, &payload));
                    }
                }
                0x7 => {
                    parent_ended = true;
                }
                0x5 => {
                    saw_push = true;
                    let block = push_promise_block(&payload, fflags);
                    let promised = push_promise_stream_id(&payload, fflags)
                        .ok_or_else(|| "h2: malformed PUSH_PROMISE".to_string())?;
                    pending_pushes.insert(
                        promised,
                        H2PushedStream {
                            promised_stream_id: promised,
                            request_headers: dec.decode(&block)?,
                            response_headers: Vec::new(),
                            body: Vec::new(),
                        },
                    );
                }
                _ => {}
            }
        }
    }
    io.close();
    Ok((resp_headers, resp_body))
}

fn h2_connection_preface(settings: &[(u16, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n");

    let mut effective = vec![(0x4u16, 0x7fff_ffffu32)];
    for &(id, value) in settings {
        if let Some(existing) = effective.iter_mut().find(|(known, _)| *known == id) {
            existing.1 = value;
        } else {
            effective.push((id, value));
        }
    }
    let mut payload = Vec::with_capacity(effective.len() * 6);
    for (id, value) in effective {
        payload.extend_from_slice(&id.to_be_bytes());
        payload.extend_from_slice(&value.to_be_bytes());
    }
    out.extend_from_slice(&frame(0x4, 0, 0, &payload));

    out.extend_from_slice(&frame(0x8, 0, 0, &[0x3f, 0xff, 0x00, 0x00]));
    out
}

fn h2_request_tcp(
    host: &str,
    port: u16,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    trailer_rx: Option<&std::sync::mpsc::Receiver<Vec<(String, String)>>>,
    on_want_trailers: &mut dyn FnMut(),
    on_headers: &mut dyn FnMut(Vec<(String, String)>, u8),
    on_data: &mut dyn FnMut(Vec<u8>),
    on_parent_complete: &mut dyn FnMut(),
    on_push: &mut dyn FnMut(H2PushedStream),
    transport_id: &Arc<AtomicU64>,
) -> Result<(Vec<(String, String)>, Vec<u8>), String> {
    let id = rusty_sockets::stream_connect(&format!("{host}:{port}"))
        .map_err(|e| format!("connect: {e:?}"))?;
    transport_id.store(id, Ordering::Release);
    let mut io = TcpIo { id };
    let result = h2_exchange(
        &mut io,
        headers,
        body,
        trailer_rx,
        on_want_trailers,
        on_headers,
        on_data,
        on_parent_complete,
        on_push,
    );
    transport_id.store(0, Ordering::Release);
    result
}

fn h2_tls_connect_session(
    host: &str,
    port: u16,
    policy: &Http2TlsPolicy,
    default_ca_override: Option<&[String]>,
) -> Result<rusty_tls::driver::TlsSession<rusty_tls::driver::TcpTlsTransport>, String> {
    let trust = match policy.ca_pem.as_deref() {
        Some(ca) => {
            let mut trust = rusty_tls::store::TrustStore::new();
            trust
                .add_pem_bundle(ca)
                .map_err(|e| format!("ca bundle: {e:?}"))?;
            trust
        }
        None => crate::tls::default_trust_store_from_override(default_ca_override)
            .map_err(|e| format!("trust: {e:?}"))?,
    };
    let mut config = rusty_tls::driver::TlsClientConfig::from_reject_unauthorized(!policy.insecure)
        .with_protocol_bounds(policy.min_protocol_version, policy.max_protocol_version)
        .with_named_group_fallback(
            policy.named_group,
            policy.fallback_named_group.unwrap_or(policy.named_group),
        );
    if policy.default_hrr_profile {
        config = config.with_advertised_groups(rusty_tls::driver::DEFAULT_ADVERTISED_GROUPS);
    }
    if !policy.default_hrr_profile && policy.fallback_named_group.is_none() {
        config = match policy.named_group {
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
    let session = rusty_tls::driver::tls_connect_with_server_name_alpn_config(
        host,
        port,
        &policy.server_name,
        &trust,
        Some(&[b"h2"]),
        config,
    )
    .map_err(|e| format!("tls: {}", e.external_message()))?;
    Ok(session)
}

fn h2_request_tls(
    host: &str,
    port: u16,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    trailer_rx: Option<&std::sync::mpsc::Receiver<Vec<(String, String)>>>,
    on_want_trailers: &mut dyn FnMut(),
    policy: &Http2TlsPolicy,
    default_ca_override: Option<&[String]>,
    on_headers: &mut dyn FnMut(Vec<(String, String)>, u8),
    on_data: &mut dyn FnMut(Vec<u8>),
    on_parent_complete: &mut dyn FnMut(),
    on_push: &mut dyn FnMut(H2PushedStream),
) -> Result<(Vec<(String, String)>, Vec<u8>), String> {
    let session = h2_tls_connect_session(host, port, policy, default_ca_override)?;
    let mut io = TlsIo {
        session,
        acc: Vec::new(),
    };
    h2_exchange(
        &mut io,
        headers,
        body,
        trailer_rx,
        on_want_trailers,
        on_headers,
        on_data,
        on_parent_complete,
        on_push,
    )
}

fn h2_request(
    host: &str,
    port: u16,
    scheme: &str,
    policy: &Http2TlsPolicy,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    trailer_rx: Option<&std::sync::mpsc::Receiver<Vec<(String, String)>>>,
    on_want_trailers: &mut dyn FnMut(),
    default_ca_override: Option<&[String]>,
    on_headers: &mut dyn FnMut(Vec<(String, String)>, u8),
    on_data: &mut dyn FnMut(Vec<u8>),
    on_parent_complete: &mut dyn FnMut(),
    on_push: &mut dyn FnMut(H2PushedStream),
    transport_id: &Arc<AtomicU64>,
) -> Result<(Vec<(String, String)>, Vec<u8>), String> {
    if scheme == "https" {
        h2_request_tls(
            host,
            port,
            headers,
            body,
            trailer_rx,
            on_want_trailers,
            policy,
            default_ca_override,
            on_headers,
            on_data,
            on_parent_complete,
            on_push,
        )
    } else {
        h2_request_tcp(
            host,
            port,
            headers,
            body,
            trailer_rx,
            on_want_trailers,
            on_headers,
            on_data,
            on_parent_complete,
            on_push,
            transport_id,
        )
    }
}

#[derive(Clone)]
struct Http2TlsPolicy {
    ca_pem: Option<String>,
    server_name: String,
    insecure: bool,
    min_protocol_version: u16,
    max_protocol_version: u16,
    named_group: u16,
    fallback_named_group: Option<u16>,
    default_hrr_profile: bool,
}

fn obj_str(rt: &Runtime, obj: ObjectRef, key: &str) -> Option<String> {
    match rt.object_get(obj, key) {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn header_value_strings(rt: &mut Runtime, value: Value) -> Vec<String> {
    match value {
        Value::String(value) => vec![value.as_str().to_string()],
        Value::Number(value) if value.fract() == 0.0 => vec![(value as i64).to_string()],
        Value::Number(value) => vec![value.to_string()],
        Value::Boolean(value) => vec![value.to_string()],
        Value::Object(values) => (0..rt.array_length(values))
            .flat_map(|index| header_value_strings(rt, rt.object_get(values, &index.to_string())))
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn h2_header_pairs(
    rt: &mut Runtime,
    headers: Option<ObjectRef>,
) -> Vec<(String, String)> {
    let Some(headers) = headers else {
        return Vec::new();
    };
    let mut pairs = Vec::new();
    if is_js_array_object(rt, headers) {
        let length = rt.array_length(headers);
        let mut index = 0;
        while index + 1 < length {
            let name = rt.object_get(headers, &index.to_string());
            let value = rt.object_get(headers, &(index + 1).to_string());
            let name = rt.coerce_to_string(&name).unwrap_or_default();
            for value in header_value_strings(rt, value) {
                pairs.push((name.clone(), value));
            }
            index += 2;
        }
        return pairs;
    }
    for name in rt.ordinary_own_enumerable_string_keys(headers) {
        for value in header_value_strings(rt, rt.object_get(headers, &name)) {
            pairs.push((name.clone(), value));
        }
    }
    pairs
}

fn is_js_array_object(rt: &mut Runtime, object: ObjectRef) -> bool {
    crate::http::is_js_array(rt, object)
}

fn build_headers(
    rt: &mut Runtime,
    session: ObjectRef,
    pairs: &[(String, String)],
) -> Vec<(String, String)> {
    let default_authority = obj_str(rt, session, "__h2_authority").unwrap_or_default();
    let default_scheme = obj_str(rt, session, "__h2_scheme").unwrap_or_else(|| "http".into());

    let mut pseudo: Vec<(String, String)> = Vec::new();
    let mut has_host = false;
    let mut extra: Vec<(String, String)> = Vec::new();
    for (name, value) in pairs {
        if name.is_empty() {
            continue;
        }
        if name.starts_with(':') {
            if let Some(slot) = pseudo.iter_mut().find(|(existing, _)| existing == name) {
                slot.1 = value.clone();
            } else {
                pseudo.push((name.clone(), value.clone()));
            }
        } else {
            has_host |= name.eq_ignore_ascii_case("host");
            extra.push((name.to_ascii_lowercase(), value.clone()));
        }
    }
    let given = |key: &str, pseudo: &Vec<(String, String)>| pseudo.iter().any(|(n, _)| n == key);
    let method = pseudo
        .iter()
        .find(|(n, _)| n == ":method")
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| "GET".to_string());
    let protocol = given(":protocol", &pseudo);

    let plain_connect = method == "CONNECT" && !protocol;
    if plain_connect {
        pseudo.retain(|(n, _)| n != ":scheme" && n != ":path");
    }
    let mut out = pseudo.clone();
    if !given(":method", &pseudo) {
        out.push((":method".to_string(), method));
    }

    if !given(":authority", &pseudo) && !has_host {
        out.push((":authority".to_string(), default_authority));
    }
    if !plain_connect {
        if !given(":scheme", &pseudo) {
            out.push((":scheme".to_string(), default_scheme));
        }
        if !given(":path", &pseudo) {
            out.push((":path".to_string(), "/".to_string()));
        }
    }
    out.extend(extra);
    out
}

fn h2_session_socket_proxy(
    rt: &mut Runtime,
    session: ObjectRef,
    target: ObjectRef,
) -> Option<ObjectRef> {
    let Value::Object(proxy_ctor) = rt.global_get("Proxy") else {
        return None;
    };
    fn unbound(rt: &mut Runtime, session: ObjectRef) -> Result<(), RuntimeError> {
        if matches!(
            rt.object_get(session, "__h2_session_torn_down"),
            Value::Boolean(true)
        ) || matches!(rt.object_get(session, "destroyed"), Value::Boolean(true))
        {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_SOCKET_UNBOUND",
                "The socket has been disconnected from the Http2Session",
            ));
        }
        Ok(())
    }
    let handler = new_object(rt);
    let get = make_callable_rooted(
        rt,
        "http2.socketProxy.get",
        vec![session],
        move |rt, args| {
            unbound(rt, session)?;
            let target = args.first().cloned().unwrap_or(Value::Undefined);
            let key = args.get(1).cloned().unwrap_or(Value::Undefined);
            let value = rt.reflect_get_via(&target, &key)?;

            if rt.is_callable(&value) {
                if let Value::Object(function) = &value {
                    if let Value::Object(bind) = rt.object_get(*function, "bind") {
                        if let Ok(bound) = rt.call_function(
                            Value::Object(bind),
                            value.clone(),
                            vec![target.clone()],
                        ) {
                            return Ok(bound);
                        }
                    }
                }
            }
            Ok(value)
        },
    );
    let set = make_callable_rooted(
        rt,
        "http2.socketProxy.set",
        vec![session],
        move |rt, args| {
            unbound(rt, session)?;
            let target = args.first().cloned().unwrap_or(Value::Undefined);
            let key = args.get(1).cloned().unwrap_or(Value::Undefined);
            let value = args.get(2).cloned().unwrap_or(Value::Undefined);
            rt.reflect_set_via(&target, &key, &value)
        },
    );
    let get_prototype_of = make_callable_rooted(
        rt,
        "http2.socketProxy.getPrototypeOf",
        vec![session],
        move |rt, args| {
            unbound(rt, session)?;
            let target = args.first().cloned().unwrap_or(Value::Undefined);
            rt.reflect_get_prototype_of_via(&target)
        },
    );
    rt.object_set(handler, "get".into(), Value::Object(get));
    rt.object_set(handler, "set".into(), Value::Object(set));
    rt.object_set(
        handler,
        "getPrototypeOf".into(),
        Value::Object(get_prototype_of),
    );
    match rt.construct(
        Value::Object(proxy_ctor),
        vec![Value::Object(target), Value::Object(handler)],
    ) {
        Ok(Value::Object(proxy)) => Some(proxy),
        _ => None,
    }
}

fn h2_compat_socket_proxy(
    rt: &mut Runtime,
    stream: ObjectRef,
    session: Option<ObjectRef>,
    fallback_socket: ObjectRef,
) -> Option<ObjectRef> {
    let Value::Object(proxy_ctor) = rt.global_get("Proxy") else {
        return None;
    };
    let socket = session
        .and_then(|session| match rt.object_get(session, "socket") {
            Value::Object(socket) => Some(socket),
            _ => None,
        })
        .unwrap_or(fallback_socket);
    let session_value = session.map(Value::Object).unwrap_or(Value::Undefined);
    fn route(key: &Value) -> &'static str {
        match key {
            Value::String(name) => match name.as_str() {
                "destroyed" | "readable" | "writable" | "on" | "once" | "end" | "emit"
                | "destroy" => "stream",
                "setTimeout" => "session",
                "read" | "write" | "pause" | "resume" => "refuse",
                _ => "socket",
            },
            _ => "socket",
        }
    }
    fn refuse(rt: &mut Runtime) -> RuntimeError {
        RuntimeError::Thrown(h2_coded_error(
            rt,
            "ERR_HTTP2_NO_SOCKET_MANIPULATION",
            "HTTP/2 sockets should not be directly manipulated (e.g. read and written)",
        ))
    }

    let stream_socket = fallback_socket;
    let mut roots = vec![stream, socket, stream_socket];
    if let Some(session) = session {
        roots.push(session);
    }
    let handler = new_object(rt);
    let session_for_get = session_value.clone();
    let get = make_callable_rooted(
        rt,
        "http2.compatSocket.get",
        roots.clone(),
        move |rt, args| {
            let key = args.get(1).cloned().unwrap_or(Value::Undefined);
            let target = match route(&key) {
                "stream" => Value::Object(stream),
                "session" => session_for_get.clone(),
                "refuse" => return Err(refuse(rt)),
                _ => {
                    let own = rt.reflect_get_via(&Value::Object(stream_socket), &key)?;
                    if !matches!(own, Value::Undefined) || stream_socket == socket {
                        return Ok(own);
                    }
                    Value::Object(socket)
                }
            };
            if matches!(target, Value::Undefined) {
                return Ok(Value::Undefined);
            }
            rt.reflect_get_via(&target, &key)
        },
    );
    let set = make_callable_rooted(rt, "http2.compatSocket.set", roots, move |rt, args| {
        let key = args.get(1).cloned().unwrap_or(Value::Undefined);
        let value = args.get(2).cloned().unwrap_or(Value::Undefined);
        let target = match route(&key) {
            "stream" => Value::Object(stream),
            "session" => session_value.clone(),
            "refuse" => return Err(refuse(rt)),
            _ => Value::Object(socket),
        };
        if matches!(target, Value::Undefined) {
            return Ok(Value::Boolean(true));
        }
        rt.reflect_set_via(&target, &key, &value)
    });
    rt.object_set(handler, "get".into(), Value::Object(get));
    rt.object_set(handler, "set".into(), Value::Object(set));
    match rt.construct(
        Value::Object(proxy_ctor),
        vec![Value::Object(stream), Value::Object(handler)],
    ) {
        Ok(Value::Object(proxy)) => Some(proxy),
        _ => None,
    }
}

pub fn make_session(
    rt: &mut Runtime,
    url: &str,
    options: Option<ObjectRef>,
    insecure: bool,
) -> Result<ObjectRef, RuntimeError> {

    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let scheme = if url.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    let authority = rest.split('/').next().unwrap_or(rest).to_string();
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (mut host, mut port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(default_port)),
        None => (authority.clone(), default_port),
    };

    if let Some(options) = options {
        if let Value::String(option_host) = rt.object_get(options, "host") {
            if !option_host.as_str().is_empty() {
                host = option_host.as_str().to_string();
            }
        }
        match rt.object_get(options, "port") {
            Value::Number(option_port) if (0.0..=65535.0).contains(&option_port) => {
                port = option_port as u16;
            }
            Value::String(option_port) => {
                if let Ok(option_port) = option_port.as_str().parse::<u16>() {
                    port = option_port;
                }
            }
            _ => {}
        }
    }
    let initial_settings = crate::node_stubs::http2_connect_settings(rt, options)?;
    let policy = options
        .map(|options| {
            let named_groups = crate::tls::tls_client_named_groups(rt, options);
            Http2TlsPolicy {

                ca_pem: match rt.object_get(options, "secureContext") {
                    Value::Object(context) => match rt.object_get(context, "__tls_ca") {
                        Value::String(ca) => Some(ca.as_str().to_string()),
                        _ => crate::tls::ca_option_string(rt, rt.object_get(options, "ca")),
                    },
                    _ => crate::tls::ca_option_string(rt, rt.object_get(options, "ca")),
                },

                server_name: match rt.object_get(options, "servername") {
                    Value::String(name) if !name.as_str().is_empty() => name.as_str().to_string(),
                    _ => host.clone(),
                },
                insecure,
                min_protocol_version: crate::tls::tls_client_protocol_bounds(rt, options).0,
                max_protocol_version: crate::tls::tls_client_protocol_bounds(rt, options).1,
                named_group: named_groups[0],
                fallback_named_group: named_groups.get(1).copied(),
                default_hrr_profile: crate::tls::tls_client_uses_default_hrr_profile(rt, options),
            }
        })
        .unwrap_or_else(|| Http2TlsPolicy {
            ca_pem: None,
            server_name: host.clone(),
            insecure,
            min_protocol_version: 0x0303,
            max_protocol_version: 0x0304,
            named_group: rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
            fallback_named_group: Some(rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK),
            default_hrr_profile: true,
        });
    let session = new_object(rt);

    let transport_socket = new_object(rt);
    install_emitter(rt, transport_socket);
    set_stream_destroyed(rt, transport_socket, Value::Boolean(false));
    let destroy_transport = make_callable_rooted(
        rt,
        "http2.client.transport.destroy",
        vec![session],
        move |rt, args| {

            if let Some(error) = args
                .first()
                .filter(|value| !matches!(value, Value::Undefined | Value::Null))
            {
                rt.set_engine_sentinel(session, "__h2_session_error", error.clone());
            }
            destroy_client_session_transport(rt, session);
            Ok(Value::Object(session))
        },
    );
    rt.object_set(
        transport_socket,
        "destroy".into(),
        Value::Object(destroy_transport),
    );
    rt.object_set(
        session,
        "__h2_kSocket".into(),
        Value::Object(transport_socket),
    );

    let public_socket =
        h2_session_socket_proxy(rt, session, transport_socket).unwrap_or(transport_socket);
    rt.object_set(session, "socket".into(), Value::Object(public_socket));
    rt.obj_mut(session)
        .set_own_internal("__http2_client_session__".into(), Value::Boolean(true));
    install_emitter(rt, session);
    if let Some(options) = options {
        if let Value::Object(signal) = rt.object_get(options, "signal") {
            let abort = make_callable_rooted(
                rt,
                "http2.client.session.onAbort",
                vec![session, signal],
                move |rt, _args| {
                    rt.set_engine_sentinel(
                        session,
                        "__h2_destroy_cause",
                        sval("The operation was aborted"),
                    );
                    destroy_client_session_transport(rt, session);
                    let error = client_stream_abort_error(rt);
                    net_emit(rt, session, "error", vec![error]);
                    Ok(Value::Undefined)
                },
            );
            let add = rt.object_get(signal, "addEventListener");
            if rt.is_callable(&add) {
                let _ = rt.call_function(
                    add,
                    Value::Object(signal),
                    vec![sval("abort"), Value::Object(abort)],
                );
            }
        }
    }
    rt.object_set(session, "__h2_host".into(), sval(&host));
    rt.object_set(session, "__h2_port".into(), Value::Number(port as f64));
    rt.object_set(session, "__h2_scheme".into(), sval(scheme));

    let authority = match options.map(|o| rt.object_get(o, "servername")) {
        Some(Value::String(name)) if scheme == "https" && !name.as_str().is_empty() => {
            format!("{}:{port}", name.as_str())
        }
        _ => authority,
    };
    rt.object_set(session, "__h2_authority".into(), sval(&authority));
    rt.object_set(session, "__h2_insecure".into(), Value::Boolean(insecure));
    if let Some(options) = options {
        if matches!(
            rt.object_get(options, "strictSingleValueFields"),
            Value::Boolean(false)
        ) {
            rt.set_engine_sentinel(session, "__h2_lax_single_value", Value::Boolean(true));
        }
    }
    if let Some(ca_pem) = &policy.ca_pem {
        rt.object_set(session, "__h2_ca".into(), sval(ca_pem));
    }
    rt.object_set(session, "__h2_servername".into(), sval(&policy.server_name));
    rt.object_set(
        session,
        "__h2_tls_min_version".into(),
        Value::Number(policy.min_protocol_version as f64),
    );
    rt.object_set(
        session,
        "__h2_tls_max_version".into(),
        Value::Number(policy.max_protocol_version as f64),
    );
    rt.object_set(
        session,
        "__h2_tls_named_group".into(),
        Value::Number(policy.named_group as f64),
    );
    if let Some(group) = policy.fallback_named_group {
        rt.object_set(
            session,
            "__h2_tls_fallback_named_group".into(),
            Value::Number(group as f64),
        );
    }
    rt.object_set(
        session,
        "__h2_tls_default_hrr_profile".into(),
        Value::Boolean(policy.default_hrr_profile),
    );
    rt.object_set(
        session,
        "connecting".into(),
        Value::Boolean(scheme == "http"),
    );

    rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(false));
    rt.object_set(session, "closed".into(), Value::Boolean(false));
    rt.object_set(session, "destroyed".into(), Value::Boolean(false));
    install_http2_session_state_projection(rt, session);

    register_method(rt, session, "request", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };

        if matches!(
            rt.object_get(this, "__h2_session_torn_down"),
            Value::Boolean(true)
        ) {
            let stream = make_client_stream(rt);
            let error = h2_coded_error(
                rt,
                "ERR_HTTP2_INVALID_SESSION",
                "The session has been destroyed",
            );
            client_stream_destroy(rt, stream, Some(error));
            return Ok(Value::Object(stream));
        }
        if let Some(Value::Object(options)) = args.get(1) {
            for name in ["endStream", "exclusive", "silent"] {
                let value = rt.object_get(*options, name);
                if !matches!(value, Value::Undefined | Value::Boolean(_)) {
                    let received = h2_fd_argument_description(rt, &value);
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"options.{name}\" property must be of type boolean. {received}"
                        ),
                    ));
                }
            }
            let parent = rt.object_get(*options, "parent");
            if !matches!(parent, Value::Undefined | Value::Number(_)) {
                let received = h2_fd_argument_description(rt, &parent);
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"options.parent\" property must be of type number. {received}"),
                ));
            }
        }
        let hdrs = match args.first() {
            Some(Value::Object(o)) => Some(*o),
            _ => None,
        };
        let host = obj_str(rt, this, "__h2_host").unwrap_or_default();
        let port = match rt.object_get(this, "__h2_port") {
            Value::Number(n) => n as u16,
            _ => 80,
        };
        let scheme = obj_str(rt, this, "__h2_scheme").unwrap_or_else(|| "http".into());
        let insecure = matches!(rt.object_get(this, "__h2_insecure"), Value::Boolean(true));
        let policy = Http2TlsPolicy {
            ca_pem: obj_str(rt, this, "__h2_ca"),
            server_name: obj_str(rt, this, "__h2_servername").unwrap_or_else(|| host.clone()),
            insecure,
            min_protocol_version: match rt.object_get(this, "__h2_tls_min_version") {
                Value::Number(version) => version as u16,
                _ => 0x0303,
            },
            max_protocol_version: match rt.object_get(this, "__h2_tls_max_version") {
                Value::Number(version) => version as u16,
                _ => 0x0304,
            },
            named_group: match rt.object_get(this, "__h2_tls_named_group") {
                Value::Number(group) => group as u16,
                _ => rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
            },
            fallback_named_group: match rt.object_get(this, "__h2_tls_fallback_named_group") {
                Value::Number(group) => Some(group as u16),
                _ => None,
            },
            default_hrr_profile: matches!(
                rt.object_get(this, "__h2_tls_default_hrr_profile"),
                Value::Boolean(true)
            ),
        };

        let header_pairs = h2_header_pairs(rt, hdrs);
        let strict = !matches!(
            rt.object_get(this, "__h2_lax_single_value"),
            Value::Boolean(true)
        );
        h2_check_single_value(rt, &header_pairs, strict)?;
        {
            let names: Vec<String> = header_pairs.iter().map(|(name, _)| name.clone()).collect();
            for name in names {

                if name.is_empty() {
                    continue;
                }
                if name.starts_with(':') {
                    if !matches!(
                        name.as_str(),
                        ":method" | ":path" | ":authority" | ":scheme" | ":protocol"
                    ) {
                        return Err(h2_type_error(
                            rt,
                            "ERR_HTTP2_INVALID_PSEUDOHEADER",
                            &format!(
                                "\"{name}\" is an invalid pseudoheader or is used incorrectly"
                            ),
                        ));
                    }
                    continue;
                }
                let is_token = !name.is_empty()
                    && name.bytes().all(|b| {
                        matches!(b, b'!' | b'#'..=b'\'' | b'*' | b'+' | b'-' | b'.' | b'^'..=b'`' | b'|' | b'~')
                            || b.is_ascii_alphanumeric()
                    });
                if !is_token {
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_HTTP_TOKEN",
                        &format!("Header name must be a valid HTTP token [\"{name}\"]"),
                    ));
                }
            }
        }
        let headers = build_headers(rt, this, &header_pairs);

        let connect = headers
            .iter()
            .any(|(name, value)| name == ":method" && value.eq_ignore_ascii_case("CONNECT"));

        let extended_connect = connect && headers.iter().any(|(name, _)| name == ":protocol");
        if connect && !extended_connect {
            let supplied_authority = hdrs.is_some_and(|object| {
                !matches!(rt.object_get(object, ":authority"), Value::Undefined)
            });
            if !supplied_authority {
                return Err(h2_error(
                    rt,
                    "ERR_HTTP2_CONNECT_AUTHORITY",
                    ":authority header is required for CONNECT requests",
                ));
            }

            let supplied_scheme = hdrs.is_some_and(|object| {
                !matches!(rt.object_get(object, ":scheme"), Value::Undefined)
            });
            let supplied_path = hdrs
                .is_some_and(|object| !matches!(rt.object_get(object, ":path"), Value::Undefined));
            if supplied_scheme {
                return Err(h2_error(
                    rt,
                    "ERR_HTTP2_CONNECT_SCHEME",
                    "The :scheme header is forbidden for CONNECT requests",
                ));
            }
            if supplied_path {
                return Err(h2_error(
                    rt,
                    "ERR_HTTP2_CONNECT_PATH",
                    "The :path header is forbidden for CONNECT requests",
                ));
            }
        }
        let expects_continue = headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("expect") && value.eq_ignore_ascii_case("100-continue")
        });
        let realm = rt.current_realm;

        let method = headers
            .iter()
            .find(|(key, _)| key == ":method")
            .map(|(_, value)| value.as_str())
            .unwrap_or("GET");
        let default_end_stream = match args.get(1) {
            Some(Value::Object(options)) => match rt.object_get(*options, "endStream") {
                Value::Boolean(end_stream) => end_stream,
                _ => expects_continue || matches!(method, "GET" | "HEAD"),
            },
            _ => expects_continue || matches!(method, "GET" | "HEAD"),
        };
        let wait_for_trailers = matches!(
            args.get(1),
            Some(Value::Object(options))
                if matches!(rt.object_get(*options, "waitForTrailers"), Value::Boolean(true))
        );
        let stream = make_client_stream(rt);
        track_client_session_stream(rt, this, stream);
        rt.object_set(stream, "session".into(), Value::Object(this));

        rt.set_engine_sentinel(stream, "__h2_request_realm", Value::Number(realm as f64));
        let plan_headers = rt.alloc_object(Object::new_array());
        for (index, (name, value)) in headers.iter().enumerate() {
            rt.object_set(plan_headers, (index * 2).to_string(), sval(name));
            rt.object_set(plan_headers, (index * 2 + 1).to_string(), sval(value));
        }
        rt.object_set(
            plan_headers,
            "length".into(),
            Value::Number((headers.len() * 2) as f64),
        );
        rt.set_engine_sentinel(stream, "__h2_request_headers", Value::Object(plan_headers));
        rt.set_engine_sentinel(
            stream,
            "__h2_request_wait_for_trailers",
            Value::Boolean(wait_for_trailers),
        );

        let sent = new_object(rt);
        rt.set_object_prototype_internal(sent, None);
        for (name, value) in headers.iter().filter(|(name, _)| name.starts_with(':')) {
            rt.object_set(sent, name.clone(), sval(value));
        }
        for (name, value) in header_pairs
            .iter()
            .filter(|(name, _)| !name.is_empty() && !name.starts_with(':'))
        {
            if rt.obj(sent).has_own_str(name) {
                let existing = rt.object_get(sent, name);
                let values = match existing {
                    Value::Object(values) => values,
                    other => {
                        let values = rt.alloc_object(Object::new_array());
                        rt.object_set(values, "0".into(), other);
                        rt.object_set(values, "length".into(), Value::Number(1.0));
                        rt.object_set(sent, name.clone(), Value::Object(values));
                        values
                    }
                };
                let index = rt.array_length(values);
                rt.object_set(values, index.to_string(), sval(value));
                rt.object_set(values, "length".into(), Value::Number((index + 1) as f64));
            } else {
                rt.object_set(sent, name.clone(), sval(value));
            }
        }
        let sensitive = h2_caller_sensitive(rt, hdrs);
        if !sensitive.is_empty() {
            rt.set_engine_sentinel(stream, "__h2_sensitive", sval(&sensitive.join(",")));
            h2_set_sensitive_headers(rt, sent, &sensitive);
        }
        rt.object_set(stream, "sentHeaders".into(), Value::Object(sent));
        h2_capture_stream_async_context(rt, stream);

        if headers.iter().any(|(name, value)| {
            name == ":path" && value.bytes().any(|byte| byte <= 0x20 || byte == 0x7f)
        }) {
            let error = h2_coded_error(
                rt,
                "ERR_HTTP2_STREAM_ERROR",
                "Stream closed with error code NGHTTP2_PROTOCOL_ERROR",
            );
            client_stream_destroy(rt, stream, Some(error));
            rt.object_set(stream, "rstCode".into(), Value::Number(1.0));
            return Ok(Value::Object(stream));
        }
        rt.object_set(stream, "closed".into(), Value::Boolean(false));
        set_stream_destroyed(rt, stream, Value::Boolean(false));
        rt.object_set(stream, "aborted".into(), Value::Boolean(false));
        rt.object_set(stream, "rstCode".into(), Value::Number(0.0));
        register_method(rt, stream, "setEncoding", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                if let Some(Value::String(encoding)) = args.first() {
                    rt.set_engine_sentinel(this, "__h2_client_encoding", sval(encoding.as_str()));
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, stream, "pause", |rt, _a| Ok(rt.current_this()));
        register_method(rt, stream, "close", |rt, args| {
            let Value::Object(stream) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            client_stream_close(rt, stream, args)?;
            Ok(Value::Undefined)
        });
        register_method(rt, stream, "resume", |rt, _a| {
            if let Value::Object(stream) = rt.current_this() {
                rt.set_engine_sentinel(
                    stream,
                    "__h2_client_readable_flowing",
                    Value::Boolean(true),
                );
                schedule_client_stream_flush(rt, stream);
            }
            Ok(rt.current_this())
        });

        register_method(rt, stream, "write", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                let mut cur = match rt.object_get(this, "__h2_body") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => String::new(),
                };
                for b in client_write_bytes(rt, args) {
                    cur.push_str(&format!("{b:02x}"));
                }

                rt.object_set(
                    this,
                    "bufferSize".into(),
                    Value::Number((cur.len() / 2) as f64),
                );
                rt.object_set(this, "__h2_body".into(), sval(&cur));

                if let Value::Object(session) = rt.object_get(this, "session") {
                    stream_client_open_body(rt, this, session);
                }

                if let Some(callback) = args
                    .iter()
                    .skip(1)
                    .rev()
                    .find(|value| rt.is_callable(value))
                    .cloned()
                {
                    let mut roots = crate::timer::roots_for_callback(&callback, &[]);
                    roots.push(this);
                    rt.enqueue_microtask_rooted("http2.client.stream.write.cb", roots, move |rt| {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            callback,
                            Value::Object(this),
                            vec![Value::Null],
                            None,
                        )
                        .map(|_| ())
                    });
                }
            }
            Ok(Value::Boolean(true))
        });
        register_method(rt, stream, "sendTrailers", |rt, args| {
            let Value::Object(stream) = rt.current_this() else {
                return Ok(Value::Undefined);
            };

            if matches!(rt.object_get(stream, "destroyed"), Value::Boolean(true))
                || matches!(
                    rt.object_get(stream, "__h2_client_terminal"),
                    Value::Boolean(true)
                )
            {
                return Err(RuntimeError::Thrown(h2_coded_error(
                    rt,
                    "ERR_HTTP2_INVALID_STREAM",
                    "The stream has been destroyed",
                )));
            }
            let Some(Value::Object(trailer_obj)) = args.first() else {
                return Ok(Value::Object(stream));
            };
            let trailers = rt
                .ordinary_own_enumerable_string_keys(*trailer_obj)
                .into_iter()
                .map(|name| {
                    let value = match rt.object_get(*trailer_obj, &name) {
                        Value::String(value) => value.as_str().to_string(),
                        Value::Number(value) => value.to_string(),
                        Value::Boolean(value) => value.to_string(),
                        Value::Null => "null".to_string(),
                        Value::Undefined => "undefined".to_string(),
                        _ => "[object Object]".to_string(),
                    };
                    (name.to_ascii_lowercase(), value)
                })
                .collect::<Vec<_>>();
            let sent = PENDING_CLIENT_REQS.with(|requests| {
                requests
                    .borrow()
                    .iter()
                    .flatten()
                    .find(|pending| pending.stream == stream)
                    .and_then(|pending| pending.trailer_tx.as_ref())
                    .map(|tx| tx.send(trailers).is_ok())
                    .unwrap_or(false)
            });
            if sent {
                rt.set_engine_sentinel(stream, "__h2_trailers_sent", Value::Boolean(true));
            }
            Ok(Value::Object(stream))
        });
        register_method(rt, stream, "end", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                let callback = args
                    .iter()
                    .rev()
                    .find(|value| rt.is_callable(value))
                    .cloned();
                if let Some(v) = args.first() {
                    if !matches!(v, Value::Undefined | Value::Null) && !rt.is_callable(v) {
                        let mut cur = match rt.object_get(this, "__h2_body") {
                            Value::String(s) => s.as_str().to_string(),
                            _ => String::new(),
                        };
                        for b in crate::net::extract_bytes_pub(rt, v) {
                            cur.push_str(&format!("{b:02x}"));
                        }
                        rt.object_set(this, "__h2_body".into(), sval(&cur));
                    }
                }
                rt.set_engine_sentinel(this, "__h2_client_end_called", Value::Boolean(true));

                if !matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true)) {
                    rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
                    rt.enqueue_macrotask_rooted(
                        "http2.client.stream.finish",
                        vec![this],
                        move |rt| {
                            if !matches!(
                                rt.object_get(this, "writableFinished"),
                                Value::Boolean(true)
                            ) {
                                rt.object_set(
                                    this,
                                    "writableFinished".into(),
                                    Value::Boolean(true),
                                );
                                net_emit(rt, this, "finish", Vec::new());
                            }
                            Ok(())
                        },
                    );
                }
                let session = match rt.object_get(this, "session") {
                    Value::Object(session) => session,
                    _ => return Ok(rt.current_this()),
                };
                if !send_client_open_stream_body(rt, this, session) {
                    schedule_client_request(rt, this, false);
                }
                if let Some(callback) = callback {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "http2 client stream finish",
                        vec![this],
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
            Ok(rt.current_this())
        });

        let session_transport_scheme = scheme == "http"
            || (scheme == "https"
                && matches!(
                    rt.object_get(this, "__h2_tls_session"),
                    Value::Boolean(true)
                ));
        let open_early = !default_end_stream && session_transport_scheme && !wait_for_trailers;

        if session_transport_scheme
            && !matches!(rt.object_get(this, "connecting"), Value::Boolean(true))
            && (default_end_stream || open_early)
        {
            let next = match rt.object_get(this, "__h2_next_stream_id") {
                Value::Number(n) if n >= 1.0 => n,
                _ => 1.0,
            };
            if next > 2_147_483_647.0 {
                rt.set_engine_sentinel(stream, "__h2_out_of_streams", Value::Boolean(true));
            } else {
                rt.object_set(stream, "id".into(), Value::Number(next));
                rt.set_engine_sentinel(stream, "__h2_preassigned_id", Value::Number(next));
                rt.set_engine_sentinel(this, "__h2_next_stream_id", Value::Number(next + 2.0));
            }
        }
        if default_end_stream || open_early {
            schedule_client_request(rt, stream, open_early);
        }
        if let Some(Value::Object(options)) = args.get(1) {
            if let Value::Object(signal) = rt.object_get(*options, "signal") {
                if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                    client_stream_schedule_abort(rt, stream);
                } else {
                    let listener = make_callable_rooted(
                        rt,
                        "http2.client.request.onAbort",
                        vec![stream, signal],
                        move |rt, _args| {
                            client_stream_schedule_abort(rt, stream);
                            Ok(Value::Undefined)
                        },
                    );
                    let add = rt.object_get(signal, "addEventListener");
                    if rt.is_callable(&add) {
                        let _ = rt.call_function(
                            add,
                            Value::Object(signal),
                            vec![sval("abort"), Value::Object(listener)],
                        );
                    }
                }
            }
        }
        Ok(Value::Object(stream))
    });
    register_method(rt, session, "close", |rt, args| {
        if let Value::Object(session) = rt.current_this() {

            if let Some(callback) = args.first().filter(|value| rt.is_callable(value)).cloned() {
                let once = rt.object_get(session, "once");
                if rt.is_callable(&once) {
                    rt.call_function(once, Value::Object(session), vec![sval("close"), callback])?;
                }
            }
            if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                rt.object_set(session, "closed".into(), Value::Boolean(true));

                if matches!(rt.object_get(session, "connecting"), Value::Boolean(true)) {
                    for stream in tracked_client_session_streams(rt, session) {
                        if matches!(
                            rt.object_get(stream, "__h2_client_terminal"),
                            Value::Boolean(true)
                        ) || matches!(
                            rt.object_get(stream, "__h2_client_destroy_called"),
                            Value::Boolean(true)
                        ) {
                            continue;
                        }
                        let error = h2_coded_error(
                            rt,
                            "ERR_HTTP2_GOAWAY_SESSION",
                            "New streams cannot be created after receiving a GOAWAY",
                        );
                        client_stream_destroy(rt, stream, Some(error));
                    }
                }
                rt.set_engine_sentinel(session, "__h2_graceful_closing", Value::Boolean(true));
                finish_graceful_client_close(rt, session);
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, session, "destroy", |rt, args| {
        if let Value::Object(session) = rt.current_this() {
            if let Some(Value::Object(error)) = args.first() {
                if let Value::String(message) = rt.object_get(*error, "message") {
                    let message = message.as_str().to_string();
                    rt.set_engine_sentinel(session, "__h2_destroy_cause", sval(&message));
                }
            }
            destroy_client_session_transport(rt, session);
        }
        Ok(rt.current_this())
    });
    register_method(rt, session, "setNextStreamID", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        require_live_client_session(rt, session)?;
        let Some(Value::Number(id)) = args.first() else {
            let received = args
                .first()
                .map(|value| h2_fd_argument_description(rt, value))
                .unwrap_or_else(|| "Received undefined".to_string());
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"id\" argument must be of type number. {received}"),
            ));
        };
        if *id <= 0.0 || *id > u32::MAX as f64 {
            return Err(h2_range_error(
                rt,
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"id\" is out of range. It must be > 0 and <= 4294967295. Received {id}"
                ),
            ));
        }

        if !id.is_nan() {
            rt.set_engine_sentinel(
                session,
                "__h2_next_stream_id".into(),
                Value::Number(*id as u32 as f64),
            );
        }
        Ok(Value::Object(session))
    });
    register_method(rt, session, "setLocalWindowSize", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        require_live_client_session(rt, session)?;
        let Some(Value::Number(window_size)) = args.first() else {
            let received = args
                .first()
                .map(|value| h2_fd_argument_description(rt, value))
                .unwrap_or_else(|| "Received undefined".to_string());
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"windowSize\" argument must be of type number. {received}"),
            ));
        };
        if *window_size < 0.0 || *window_size > i32::MAX as f64 {
            return Err(h2_range_error(rt, "ERR_OUT_OF_RANGE", &format!(
                "The value of \"windowSize\" is out of range. It must be >= 0 && <= 2147483647. Received {window_size}")));
        }
        let requested = *window_size as u32 as f64;
        let local = match rt.object_get(session, "__h2_local_window_size") {
            Value::Number(value) => value,
            _ => 65_535.0,
        };
        rt.set_engine_sentinel(
            session,
            "__h2_effective_local_window_size".into(),
            Value::Number(requested),
        );
        if requested >= local {
            rt.set_engine_sentinel(
                session,
                "__h2_local_window_size".into(),
                Value::Number(requested),
            );
        }
        Ok(Value::Object(session))
    });
    register_method(rt, session, "settings", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        require_live_client_session(rt, session)?;
        client_session_settings(rt, session, args)?;
        Ok(Value::Undefined)
    });
    register_method(rt, session, "ping", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        require_live_client_session(rt, session)?;
        client_session_ping(rt, session, args)
    });
    for method in ["goaway"] {
        register_method(rt, session, method, |rt, _a| {
            if let Value::Object(session) = rt.current_this() {
                require_live_client_session(rt, session)?;
            }
            Ok(rt.current_this())
        });
    }
    for (name, unref) in [("ref", false), ("unref", true)] {
        register_method(rt, session, name, move |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                rt.set_engine_sentinel(this, "__h2_unref", Value::Boolean(unref));
            }
            Ok(rt.current_this())
        });
    }
    register_method(rt, session, "setTimeout", |rt, _a| Ok(rt.current_this()));

    if let Some(options) = options {
        if let Value::Number(limit) = rt.object_get(options, "maxOutstandingPings") {
            if limit >= 0.0 {
                rt.set_engine_sentinel(session, "__h2_max_outstanding_pings", Value::Number(limit));
            }
        }
        if let Value::Number(limit) = rt.object_get(options, "maxOutstandingSettings") {
            if limit >= 1.0 {
                rt.set_engine_sentinel(
                    session,
                    "__h2_max_outstanding_settings",
                    Value::Number(limit),
                );
            }
        }
        if let Value::Number(limit) = rt.object_get(options, "maxSendHeaderBlockLength") {
            if limit >= 0.0 {
                rt.set_engine_sentinel(
                    session,
                    "__h2_max_send_header_block_length",
                    Value::Number(limit),
                );
            }
        }
    }
    let external = match options.map(|options| rt.object_get(options, "createConnection")) {
        Some(create) if rt.is_callable(&create) => {

            let href = format!("{scheme}://{authority}");
            let authority_url = match rt.global_get("URL") {
                Value::Object(url_ctor) => rt
                    .construct(Value::Object(url_ctor), vec![sval(&href)])
                    .unwrap_or_else(|_| sval(&href)),
                _ => sval(&href),
            };
            let connect_options = new_object(rt);
            if let Some(options) = options {
                for key in rt.ordinary_own_enumerable_string_keys(options) {
                    let value = rt.object_get(options, key.as_str());
                    rt.object_set(connect_options, key.as_str().into(), value);
                }
            }
            if matches!(
                rt.object_get(connect_options, "servername"),
                Value::Undefined
            ) && host.parse::<std::net::IpAddr>().is_err()
            {
                rt.object_set(connect_options, "servername".into(), sval(&host));
            }
            let options_value = Value::Object(connect_options);
            match rt.call_function(create, Value::Undefined, vec![authority_url, options_value])? {
                Value::Object(socket) => Some(bridge_client_external_socket(rt, session, socket)),
                _ => None,
            }
        }
        _ => None,
    };
    let local_address = match options.map(|options| rt.object_get(options, "localAddress")) {
        Some(Value::String(local)) if !local.as_str().is_empty() => {
            Some(local.as_str().to_string())
        }
        _ => None,
    };

    let lookup = options.map(|options| rt.object_get(options, "lookup"));
    if let (Some(lookup), true, None) = (
        lookup.filter(|lookup| rt.is_callable(lookup)),
        scheme == "http",
        external.as_ref(),
    ) {
        let realm = rt.current_realm;
        let state = Rc::new(std::cell::RefCell::new(Some((
            initial_settings,
            local_address,
        ))));
        let lookup_host = host.clone();
        let host = host.clone();
        let callback = make_callable_rooted(rt, "", vec![session], move |rt, args| {
            let Some((initial_settings, local_address)) = state.borrow_mut().take() else {
                return Ok(Value::Undefined);
            };
            match args.first() {
                Some(error) if !matches!(error, Value::Undefined | Value::Null) => {
                    let error = error.clone();
                    rt.set_engine_sentinel(session, "__h2_session_error", error);
                    destroy_client_session_transport(rt, session);
                }
                _ => {
                    let address = match args.get(1) {
                        Some(Value::String(address)) => address.as_str().to_string(),
                        Some(Value::Object(list)) => match rt.object_get(*list, "0") {
                            Value::Object(entry) => match rt.object_get(entry, "address") {
                                Value::String(address) => address.as_str().to_string(),
                                _ => host.clone(),
                            },
                            _ => host.clone(),
                        },
                        _ => host.clone(),
                    };
                    start_h2c_client_session_transport(
                        rt,
                        session,
                        realm,
                        address,
                        port,
                        initial_settings,
                        None,
                        local_address,
                        None,
                    );
                }
            }
            Ok(Value::Undefined)
        });
        let lookup_options = new_object(rt);
        let hostname = sval(&lookup_host);
        rt.call_function(
            lookup,
            Value::Undefined,
            vec![
                hostname,
                Value::Object(lookup_options),
                Value::Object(callback),
            ],
        )?;
        return Ok(session);
    }
    if scheme == "http" || external.is_some() {
        start_h2c_client_session_transport(
            rt,
            session,
            rt.current_realm,
            host,
            port,
            initial_settings,
            external,
            local_address,
            None,
        );
    } else if scheme == "https" {

        rt.object_set(session, "connecting".into(), Value::Boolean(true));
        rt.set_engine_sentinel(session, "__h2_tls_session", Value::Boolean(true));

        rt.set_engine_sentinel(
            session,
            "__h2_tls_transport_socket",
            Value::Object(transport_socket),
        );
        let on_secure = make_callable(rt, "onSecureConnect", |_rt, _args| Ok(Value::Undefined));
        rt.set_engine_sentinel(
            session,
            "__h2_tls_secure_listener",
            Value::Object(on_secure),
        );
        h2_add_listener(rt, transport_socket, "secureConnect", on_secure);
        let origin_host = if policy.server_name.is_empty() {
            host.clone()
        } else {
            policy.server_name.clone()
        };
        rt.set_engine_sentinel(
            session,
            "__h2_tls_origin",
            sval(&format!("https://{origin_host}:{port}")),
        );
        let ca_override = crate::tls::default_ca_override(rt);
        start_h2c_client_session_transport(
            rt,
            session,
            rt.current_realm,
            host,
            port,
            initial_settings,
            None,
            local_address,
            Some((policy.clone(), ca_override)),
        );
    }
    Ok(session)
}

fn bridge_client_external_socket(
    rt: &mut Runtime,
    session: ObjectRef,
    socket: ObjectRef,
) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (inbound_tx, inbound_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let sender = Rc::new(std::cell::RefCell::new(Some(inbound_tx)));
    rt.set_engine_sentinel(session, "__h2_external_socket", Value::Object(socket));
    rt.set_engine_sentinel(session, "__h2_adopted", Value::Boolean(true));
    rt.object_set(session, "socket".into(), Value::Object(socket));
    let data_sender = Rc::clone(&sender);
    let on_data = make_callable_rooted(rt, "", vec![session], move |rt, args| {
        if let Some(chunk) = args.first() {
            let bytes = crate::net::extract_bytes_pub(rt, chunk);
            if let Some(tx) = data_sender.borrow().as_ref() {
                let _ = tx.send(bytes);
            }
        }
        Ok(Value::Undefined)
    });
    let eof_sender = Rc::clone(&sender);
    let on_eof = make_callable_rooted(rt, "", vec![session], move |_rt, _args| {
        eof_sender.borrow_mut().take();
        Ok(Value::Undefined)
    });

    let on_error = make_callable_rooted(rt, "", vec![session], move |rt, args| {
        let error = args.first().cloned().unwrap_or(Value::Undefined);
        if !matches!(
            rt.object_get(session, "__h2_session_torn_down"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(session, "__h2_session_error", error);
            destroy_client_session_transport(rt, session);
        }
        Ok(Value::Undefined)
    });
    let on = rt.object_get(socket, "on");
    if rt.is_callable(&on) {
        let _ = rt.call_function(
            on.clone(),
            Value::Object(socket),
            vec![sval("error"), Value::Object(on_error)],
        );
        let _ = rt.call_function(
            on.clone(),
            Value::Object(socket),
            vec![sval("data"), Value::Object(on_data)],
        );
        for event in ["end", "close"] {
            let _ = rt.call_function(
                on.clone(),
                Value::Object(socket),
                vec![sval(event), Value::Object(on_eof)],
            );
        }
    }
    inbound_rx
}

pub fn attach_connect_listener(rt: &mut Runtime, session: ObjectRef, listener: Value) {
    if rt.is_callable(&listener) {
        let Value::Object(listener_id) = listener else {
            return;
        };
        let on = rt.object_get(session, "on");
        if rt.is_callable(&on) {
            let connect_listener = make_callable_rooted(
                rt,
                "http2.connect listener",
                vec![session, listener_id],
                move |rt, _args| {
                    rt.call_function(
                        Value::Object(listener_id),
                        Value::Object(session),
                        vec![Value::Object(session)],
                    )
                },
            );
            let _ = rt.call_function(
                on,
                Value::Object(session),
                vec![sval("connect"), Value::Object(connect_listener)],
            );
        }
    }
}

use std::cell::RefCell;

struct H2Server {
    listener: u64,
    server_obj: ObjectRef,
    realm: usize,
}
thread_local! {
    static H2_SERVERS: RefCell<Vec<Option<H2Server>>> = const { RefCell::new(Vec::new()) };
    static PENDING_CLIENT_REQS: RefCell<Vec<Option<PendingClientReq>>> = const { RefCell::new(Vec::new()) };
    static PENDING_CLIENT_SESSIONS: RefCell<Vec<Option<PendingClientSession>>> = const { RefCell::new(Vec::new()) };
    static NEXT_PENDING_CLIENT_REQ_ID: RefCell<u64> = const { RefCell::new(1) };
    static NEXT_PENDING_CLIENT_SESSION_ID: RefCell<u64> = const { RefCell::new(1) };
}

struct PendingClientReq {
    agent_id: AgentId,
    rx: std::sync::mpsc::Receiver<ClientWorkerEvent>,
    stream: ObjectRef,
    session: ObjectRef,
    realm: usize,
    root_key: String,
    transport_id: Arc<AtomicU64>,
    trailer_tx: Option<std::sync::mpsc::Sender<Vec<(String, String)>>>,
}

struct PendingClientSession {
    agent_id: AgentId,
    rx: std::sync::mpsc::Receiver<ClientSessionEvent>,
    request_tx: std::sync::mpsc::Sender<ClientSessionCommand>,
    control_tx: std::sync::mpsc::Sender<ClientSessionWake>,
    session: ObjectRef,
    realm: usize,
    root_key: String,
    transport_id: Arc<AtomicU64>,

    pending_resets: Arc<AtomicUsize>,
}

struct ClientSessionCommand {
    stream_id: u32,

    reset: Option<u32>,

    raw: Option<Vec<u8>>,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,

    open_only: bool,

    sensitive: Vec<String>,
    reply: std::sync::mpsc::Sender<ClientWorkerEvent>,
}

enum ClientSessionWake {
    Command,

    Readable,
    Close,
}

struct TlsReadinessWatch {
    stop: Arc<AtomicBool>,
    pending: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl TlsReadinessWatch {
    fn start(
        stream: std::net::TcpStream,
        control_tx: std::sync::mpsc::Sender<ClientSessionWake>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let pending = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker_pending = Arc::clone(&pending);
        let join = std::thread::spawn(move || {
            let _ = stream.set_nonblocking(true);
            let mut probe = [0u8; 1];
            while !worker_stop.load(Ordering::Acquire) {
                match stream.peek(&mut probe) {
                    Ok(_) => {
                        if !worker_pending.swap(true, Ordering::AcqRel)
                            && control_tx.send(ClientSessionWake::Readable).is_err()
                        {
                            break;
                        }
                    }
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            || error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => {
                        if !worker_pending.swap(true, Ordering::AcqRel)
                            && control_tx.send(ClientSessionWake::Readable).is_err()
                        {
                            break;
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        Self {
            stop,
            pending,
            join: Some(join),
        }
    }

    fn clear(&self) {
        self.pending.store(false, Ordering::Release);
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

enum ClientWorkerEvent {
    WantTrailers,

    Headers(Vec<(String, String)>, u8, Vec<String>),
    Trailers(Vec<(String, String)>),
    Data(Vec<u8>),
    ParentComplete,

    TerminalResponse {
        headers: Vec<(String, String)>,
        flags: u8,
        never_indexed: Vec<String>,
        body: Vec<u8>,
    },
    Reset(u32),
    Push(H2PushedStream),

    PushPromise(u32, Vec<(String, String)>),
    Complete(Result<(Vec<(String, String)>, Vec<u8>), String>),
}

enum ClientSessionEvent {
    Connected,

    Outbound(Vec<u8>),
    RemoteSettings(Vec<(u16, u32)>),
    SettingsAck,

    ProtocolError,

    Ping(bool, Vec<u8>),
    GoAway {
        error_code: u32,
        last_stream_id: u32,
        debug_data: Vec<u8>,
    },
    AltSvc {
        alt: String,
        origin: String,
        stream_id: u32,
    },
    Closed,
    Failed(String),
}

fn next_pending_client_req_root_key() -> String {
    let id = NEXT_PENDING_CLIENT_REQ_ID.with(|next| {
        let mut next = next.borrow_mut();
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    });
    format!("http2-client:{id}")
}

fn next_pending_client_session_root_key() -> String {
    let id = NEXT_PENDING_CLIENT_SESSION_ID.with(|next| {
        let mut next = next.borrow_mut();
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    });
    format!("http2-session:{id}")
}

fn notify_agent_wake(wake: &std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>) {
    let (lock, cv) = &**wake;
    if let Ok(mut generation) = lock.lock() {
        *generation = generation.wrapping_add(1);
        cv.notify_all();
    }
}

fn pump_client_send(
    wire: &ClientWire,
    queue: &mut std::collections::BTreeMap<u32, (Vec<u8>, bool)>,
    conn_window: &mut i64,
    stream_windows: &mut HashMap<u32, i64>,
) {
    let mut finished = Vec::new();
    for (stream_id, (pending, end)) in queue.iter_mut() {
        let window = stream_windows.entry(*stream_id).or_insert(65_535);
        while !pending.is_empty() && *window > 0 && *conn_window > 0 {
            let take = pending
                .len()
                .min(16_384)
                .min(*window as usize)
                .min(*conn_window as usize);
            let last = take == pending.len() && *end;
            let chunk: Vec<u8> = pending.drain(..take).collect();
            let header = rusty_http2_codec::encode_frame_header(&rusty_http2_codec::FrameHeader {
                length: take as u32,
                frame_type: rusty_http2_codec::FrameType::Data,
                flags: if last { 0x01 } else { 0 },
                stream_id: *stream_id,
            });
            let mut out = header.to_vec();
            out.extend_from_slice(&chunk);
            let _ = wire.write_all(&out);
            *window -= take as i64;
            *conn_window -= take as i64;
            if last {
                finished.push(*stream_id);
            }
        }
        if pending.is_empty() && *end && !finished.contains(stream_id) {
            let header = rusty_http2_codec::encode_frame_header(&rusty_http2_codec::FrameHeader {
                length: 0,
                frame_type: rusty_http2_codec::FrameType::Data,
                flags: 0x01,
                stream_id: *stream_id,
            });
            let _ = wire.write_all(&header);
            finished.push(*stream_id);
        }
    }
    for stream_id in finished {
        queue.remove(&stream_id);
    }
}

enum ClientWire {
    Socket(u64),

    Tls(
        std::sync::Mutex<(
            rusty_tls::driver::TlsSession<rusty_tls::driver::TcpTlsTransport>,
            Vec<u8>,
        )>,
    ),
    Channel {
        events: std::sync::mpsc::Sender<ClientSessionEvent>,
        wake: std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>,
        inbound: std::sync::mpsc::Receiver<Vec<u8>>,
    },
}

impl ClientWire {
    fn write_all(&self, bytes: &[u8]) -> Result<(), ()> {
        match self {
            ClientWire::Socket(id) => rusty_sockets::stream_write_all(*id, bytes).map_err(|_| ()),
            ClientWire::Tls(session) => {
                let mut guard = session.lock().map_err(|_| ())?;
                loop {
                    match guard.0.send_application_data(bytes) {
                        Ok(()) => {

                            while !guard.0.flush_pending().map_err(|_| ())? {
                                std::thread::sleep(std::time::Duration::from_millis(1));
                            }
                            return Ok(());
                        }
                        Err(rusty_tls::record::TlsError::WouldBlock) => {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                        }
                        Err(_) => return Err(()),
                    }
                }
            }
            ClientWire::Channel { events, wake, .. } => {
                events
                    .send(ClientSessionEvent::Outbound(bytes.to_vec()))
                    .map_err(|_| ())?;
                notify_agent_wake(wake);
                Ok(())
            }
        }
    }

    fn try_read(&self, max: usize) -> Result<Option<Vec<u8>>, ()> {
        match self {
            ClientWire::Socket(id) => rusty_sockets::stream_try_read(*id, max).map_err(|_| ()),
            ClientWire::Tls(session) => {
                let _ = max;
                let mut guard = session.lock().map_err(|_| ())?;
                let (session, acc) = &mut *guard;
                match session.receive_application_data(acc) {
                    Ok(chunk) => Ok(Some(chunk.to_vec())),
                    Err(rusty_tls::record::TlsError::WouldBlock) => Ok(None),
                    Err(rusty_tls::record::TlsError::CloseNotify)
                    | Err(rusty_tls::record::TlsError::UnexpectedEnd) => Ok(Some(Vec::new())),
                    Err(_) => Err(()),
                }
            }
            ClientWire::Channel { inbound, .. } => match inbound.try_recv() {
                Ok(bytes) => Ok(Some(bytes)),
                Err(std::sync::mpsc::TryRecvError::Empty) => Ok(None),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Ok(Some(Vec::new())),
            },
        }
    }

    fn tls_readiness_watch(
        &self,
        control_tx: std::sync::mpsc::Sender<ClientSessionWake>,
    ) -> Option<TlsReadinessWatch> {
        let ClientWire::Tls(session) = self else {
            return None;
        };
        let transport = session
            .lock()
            .ok()?
            .0
            .transport
            .try_clone_tcp_for_readiness()
            .ok()??;
        Some(TlsReadinessWatch::start(transport, control_tx))
    }

    fn close(&self) {
        if let ClientWire::Socket(id) = self {
            let _ = rusty_sockets::stream_shutdown_both(*id);
            let _ = rusty_sockets::handle_close(*id);
        }
    }
}

fn start_h2c_client_session_transport(
    rt: &mut Runtime,
    session: ObjectRef,
    realm: usize,
    host: String,
    port: u16,
    initial_settings: Vec<(u16, u32)>,
    external: Option<std::sync::mpsc::Receiver<Vec<u8>>>,
    local_address: Option<String>,
    tls: Option<(Http2TlsPolicy, Option<Vec<String>>)>,
) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (control_tx, control_rx) = std::sync::mpsc::channel::<ClientSessionWake>();
    let worker_control_tx = control_tx.clone();
    let (request_tx, request_rx) = std::sync::mpsc::channel::<ClientSessionCommand>();
    let transport_id = Arc::new(AtomicU64::new(0));
    let worker_transport_id = Arc::clone(&transport_id);
    let pending_resets = Arc::new(AtomicUsize::new(0));
    let worker_pending_resets = Arc::clone(&pending_resets);
    let wake = rt.agent_wake_handle();
    std::thread::spawn(move || {
        let trace_started = std::time::Instant::now();
        let trace = std::env::var_os("CRUFT_H2_SESSION_TIMING").is_some();
        let trace_event = |stage: &str| {
            if trace {
                eprintln!(
                    "[h2-session-timing] {} {}us",
                    stage,
                    trace_started.elapsed().as_micros()
                );
            }
        };
        let send = |event| {
            if tx.send(event).is_ok() {
                notify_agent_wake(&wake);
            }
        };
        let wire = match external {

            Some(inbound) => ClientWire::Channel {
                events: tx.clone(),
                wake: wake.clone(),
                inbound,
            },
            None if tls.is_some() => {

                let (policy, ca_override) = tls.as_ref().unwrap();
                match h2_tls_connect_session(&host, port, policy, ca_override.as_deref()) {
                    Ok(session) => {
                        if session.transport.set_nonblocking(true).is_err() {
                            send(ClientSessionEvent::Failed("tls: nonblocking failed".into()));
                            return;
                        }
                        ClientWire::Tls(std::sync::Mutex::new((session, Vec::new())))
                    }
                    Err(error) => {
                        send(ClientSessionEvent::Failed(error));
                        return;
                    }
                }
            }
            None => {
                let peer = format!("{host}:{port}");

                let connected = match &local_address {
                    Some(local) => {

                        use std::net::ToSocketAddrs;
                        let local_v4 = local
                            .parse::<std::net::IpAddr>()
                            .map(|ip| ip.is_ipv4())
                            .unwrap_or(true);
                        let peer = peer
                            .to_socket_addrs()
                            .ok()
                            .and_then(|mut addrs| addrs.find(|addr| addr.is_ipv4() == local_v4))
                            .map(|addr| addr.to_string())
                            .unwrap_or(peer);
                        let local = if local_v4 {
                            format!("{local}:0")
                        } else {
                            format!("[{local}]:0")
                        };
                        rusty_sockets::stream_connect_bound(&local, &peer)
                    }
                    None => rusty_sockets::stream_connect(&peer),
                };
                let id = match connected {
                    Ok(id) => id,
                    Err(error) => {
                        send(ClientSessionEvent::Failed(format!("connect: {error:?}")));
                        return;
                    }
                };
                worker_transport_id.store(id, Ordering::Release);
                if let Err(error) = rusty_sockets::stream_set_nonblocking(id, true) {
                    worker_transport_id.store(0, Ordering::Release);
                    let _ = rusty_sockets::handle_close(id);
                    send(ClientSessionEvent::Failed(format!(
                        "nonblocking: {error:?}"
                    )));
                    return;
                }
                ClientWire::Socket(id)
            }
        };
        if wire
            .write_all(&h2_connection_preface(&initial_settings))
            .is_err()
        {
            worker_transport_id.store(0, Ordering::Release);
            wire.close();
            send(ClientSessionEvent::Failed("preface: write failed".into()));
            return;
        }
        trace_event("preface-written");
        send(ClientSessionEvent::Connected);
        let mut inbound = Vec::new();
        let mut encoder = HpackEncoder::new();
        let mut decoder = HpackDecoder::new();
        let mut streams: HashMap<u32, std::sync::mpsc::Sender<ClientWorkerEvent>> = HashMap::new();

        let mut deferred_response_headers: HashMap<u32, (Vec<(String, String)>, u8, Vec<String>)> =
            HashMap::new();

        let mut send_conn: i64 = 65_535;
        let mut peer_initial_window: i64 = 65_535;
        let mut send_windows: HashMap<u32, i64> = HashMap::new();
        let mut send_queue: std::collections::BTreeMap<u32, (Vec<u8>, bool)> =
            std::collections::BTreeMap::new();
        let mut pushed_streams: HashMap<
            u32,
            (
                u32,
                std::sync::mpsc::Sender<ClientWorkerEvent>,
                H2PushedStream,
            ),
        > = HashMap::new();
        let mut parent_completion_pending: HashMap<u32, ()> = HashMap::new();
        let mut seen_server_preface = false;

        let tls_readiness = wire.tls_readiness_watch(worker_control_tx.clone());
        let receive_wait = if tls_readiness.is_some() {
            std::time::Duration::from_secs(60)
        } else {
            std::time::Duration::from_millis(5)
        };
        loop {
            match control_rx.recv_timeout(receive_wait) {
                Ok(ClientSessionWake::Close)
                | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {

                    while let Ok(command) = request_rx.try_recv() {
                        if let Some(bytes) = command.raw {
                            let _ = wire.write_all(&bytes);
                        } else if let Some(code) = command.reset {
                            let _ = wire.write_all(&frame(
                                0x3,
                                0,
                                command.stream_id,
                                &code.to_be_bytes(),
                            ));
                            worker_pending_resets.fetch_sub(1, Ordering::AcqRel);
                        }
                    }
                    break;
                }
                Ok(ClientSessionWake::Command) if !seen_server_preface => {}
                Ok(ClientSessionWake::Readable)
                | Ok(ClientSessionWake::Command)
                | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    trace_event("service");
                    while let Ok(command) = request_rx.try_recv() {
                        if let Some(bytes) = command.raw {
                            let _ = wire.write_all(&bytes);
                            continue;
                        }
                        trace_event("command-drained");
                        if let Some(code) = command.reset {
                            let _ = wire.write_all(&frame(
                                0x3,
                                0,
                                command.stream_id,
                                &code.to_be_bytes(),
                            ));
                            worker_pending_resets.fetch_sub(1, Ordering::AcqRel);
                            streams.remove(&command.stream_id);
                            continue;
                        }
                        if command.headers.is_empty() {

                            let body = command.body.unwrap_or_default();
                            let entry = send_queue
                                .entry(command.stream_id)
                                .or_insert_with(|| (Vec::new(), false));
                            entry.0.extend_from_slice(&body);
                            if !command.open_only {
                                entry.1 = true;
                            }
                            continue;
                        }
                        let block =
                            encoder.encode_with_sensitive(&command.headers, &command.sensitive);
                        let has_body = command.open_only
                            || command.body.as_ref().is_some_and(|body| !body.is_empty());

                        let mut outbound = rusty_http2_codec::encode_headers(
                            command.stream_id,
                            &block,
                            !has_body,
                            true,
                        );
                        send_windows.insert(command.stream_id, peer_initial_window);
                        if let Some(body) = command.body.filter(|body| !body.is_empty()) {
                            send_queue.insert(command.stream_id, (body, true));
                        }
                        if wire.write_all(&outbound).is_ok() {
                            streams.insert(command.stream_id, command.reply);
                        } else if command
                            .reply
                            .send(ClientWorkerEvent::Complete(Err(
                                "h2: session write failed".into()
                            )))
                            .is_ok()
                        {
                            notify_agent_wake(&wake);
                        }
                    }
                    pump_client_send(&wire, &mut send_queue, &mut send_conn, &mut send_windows);

                    let received = wire.try_read(65_536);
                    if matches!(&received, Ok(Some(_))) {
                        trace_event("transport-read");
                    }
                    if let Some(readiness) = tls_readiness.as_ref() {

                        readiness.clear();

                        if matches!(&received, Ok(Some(_))) {
                            let _ = worker_control_tx.send(ClientSessionWake::Readable);
                        }
                    }
                    match received {

                        Ok(Some(bytes)) if bytes.is_empty() => {
                            send(ClientSessionEvent::Closed);
                            break;
                        }
                        Ok(Some(bytes)) => {
                            inbound.extend_from_slice(&bytes);

                            if !seen_server_preface && inbound.len() >= 9 {
                                if inbound[3] != 0x4 {
                                    send(ClientSessionEvent::ProtocolError);
                                    break;
                                }
                                seen_server_preface = true;

                                let _ = worker_control_tx.send(ClientSessionWake::Command);
                            }
                            while let Some((frame, used)) = rusty_http2_codec::take_frame(&inbound)
                            {
                                inbound.drain(..used);
                                match frame.header.frame_type {
                                    rusty_http2_codec::FrameType::AltSvc => {
                                        let Some(advertisement) =
                                            rusty_http2_codec::decode_altsvc(&frame.payload)
                                        else {
                                            continue;
                                        };
                                        let Ok(alt) = String::from_utf8(advertisement.field_value)
                                        else {
                                            continue;
                                        };
                                        let Ok(origin) = String::from_utf8(advertisement.origin)
                                        else {
                                            continue;
                                        };
                                        send(ClientSessionEvent::AltSvc {
                                            alt,
                                            origin,
                                            stream_id: frame.header.stream_id,
                                        });
                                    }
                                    rusty_http2_codec::FrameType::GoAway => {
                                        let Some(goaway) =
                                            rusty_http2_codec::decode_goaway(&frame.payload)
                                        else {
                                            continue;
                                        };
                                        send(ClientSessionEvent::GoAway {
                                            error_code: goaway.error_code,
                                            last_stream_id: goaway.last_stream_id,
                                            debug_data: goaway.debug_data,
                                        });
                                    }
                                    rusty_http2_codec::FrameType::Settings
                                        if frame.header.flags & rusty_http2_codec::FLAG_ACK
                                            == 0 =>
                                    {
                                        let _ = wire
                                            .write_all(&rusty_http2_codec::encode_settings_ack());
                                        let settings: Vec<(u16, u32)> =
                                            rusty_http2_codec::decode_settings_payload(
                                                &frame.payload,
                                            )
                                            .into_iter()
                                            .map(|setting| (setting.id, setting.value))
                                            .collect();
                                        if let Some((_, value)) =
                                            settings.iter().find(|(id, _)| *id == 0x4)
                                        {
                                            let delta = *value as i64 - peer_initial_window;
                                            peer_initial_window = *value as i64;
                                            for window in send_windows.values_mut() {
                                                *window += delta;
                                            }
                                            pump_client_send(
                                                &wire,
                                                &mut send_queue,
                                                &mut send_conn,
                                                &mut send_windows,
                                            );
                                        }
                                        send(ClientSessionEvent::RemoteSettings(settings));
                                    }
                                    rusty_http2_codec::FrameType::WindowUpdate => {
                                        if let Some(increment) =
                                            rusty_http2_codec::window_update_increment(
                                                &frame.payload,
                                            )
                                        {
                                            if frame.header.stream_id == 0 {
                                                send_conn += increment as i64;
                                            } else if let Some(window) =
                                                send_windows.get_mut(&frame.header.stream_id)
                                            {
                                                *window += increment as i64;
                                            }
                                            pump_client_send(
                                                &wire,
                                                &mut send_queue,
                                                &mut send_conn,
                                                &mut send_windows,
                                            );
                                        }
                                    }
                                    rusty_http2_codec::FrameType::Settings => {
                                        send(ClientSessionEvent::SettingsAck);
                                    }
                                    rusty_http2_codec::FrameType::Ping
                                        if frame.payload.len() == 8 =>
                                    {
                                        let ack =
                                            frame.header.flags & rusty_http2_codec::FLAG_ACK != 0;
                                        if !ack {

                                            let _ = wire.write_all(&self::frame(
                                                0x6,
                                                0x1,
                                                0,
                                                &frame.payload,
                                            ));
                                        }
                                        send(ClientSessionEvent::Ping(ack, frame.payload.clone()));
                                    }
                                    rusty_http2_codec::FrameType::Headers => {
                                        let Some(block) =
                                            rusty_http2_codec::header_block_fragment(&frame)
                                        else {
                                            continue;
                                        };
                                        let Ok(headers) = decoder.decode(&block) else {
                                            continue;
                                        };
                                        if let Some((parent_stream_id, reply, pushed)) =
                                            pushed_streams.get_mut(&frame.header.stream_id)
                                        {
                                            pushed.response_headers = headers;
                                            if frame.header.flags
                                                & rusty_http2_codec::FLAG_END_STREAM
                                                != 0
                                            {
                                                if let Some((parent_stream_id, reply, pushed)) =
                                                    pushed_streams.remove(&frame.header.stream_id)
                                                {
                                                    let parent_reply = reply.clone();
                                                    if reply
                                                        .send(ClientWorkerEvent::Push(pushed))
                                                        .is_ok()
                                                    {
                                                        notify_agent_wake(&wake);
                                                    }
                                                    if parent_completion_pending
                                                        .remove(&parent_stream_id)
                                                        .is_some()
                                                        && !pushed_streams.values().any(
                                                            |(parent, _, _)| {
                                                                *parent == parent_stream_id
                                                            },
                                                        )
                                                    {
                                                        let _ = parent_reply.send(
                                                            ClientWorkerEvent::Complete(Ok((
                                                                Vec::new(),
                                                                Vec::new(),
                                                            ))),
                                                        );
                                                        streams.remove(&parent_stream_id);
                                                        notify_agent_wake(&wake);
                                                    }
                                                }
                                            }
                                            continue;
                                        }
                                        let Some(reply) = streams.get(&frame.header.stream_id)
                                        else {
                                            continue;
                                        };

                                        let local_limit = initial_settings
                                            .iter()
                                            .find(|(id, _)| *id == 0x6)
                                            .map(|(_, value)| *value as usize)
                                            .unwrap_or(65_535);
                                        let list_size: usize = headers
                                            .iter()
                                            .map(|(name, value)| name.len() + value.len() + 32)
                                            .sum();
                                        if list_size > local_limit {
                                            let sid = frame.header.stream_id;
                                            let _ = wire.write_all(
                                                &rusty_http2_codec::encode_rst_stream(sid, 0x6),
                                            );
                                            let _ = reply.send(ClientWorkerEvent::Reset(0x6));
                                            streams.remove(&sid);
                                            notify_agent_wake(&wake);
                                            continue;
                                        }
                                        let terminal_response =
                                            headers.iter().any(|(name, _)| name == ":status")
                                                && frame.header.flags
                                                    & rusty_http2_codec::FLAG_END_STREAM
                                                    != 0;
                                        if headers.iter().any(|(name, _)| name == ":status") {
                                            if frame.header.flags
                                                & rusty_http2_codec::FLAG_END_STREAM
                                                != 0
                                            {
                                                if reply
                                                    .send(ClientWorkerEvent::TerminalResponse {
                                                        headers,
                                                        flags: frame.header.flags,
                                                        never_indexed: decoder
                                                            .last_never_indexed
                                                            .clone(),
                                                        body: Vec::new(),
                                                    })
                                                    .is_ok()
                                                {
                                                    notify_agent_wake(&wake);
                                                }
                                            } else {
                                                deferred_response_headers.insert(
                                                    frame.header.stream_id,
                                                    (
                                                        headers,
                                                        frame.header.flags,
                                                        decoder.last_never_indexed.clone(),
                                                    ),
                                                );
                                            }
                                        } else {
                                            if let Some((headers, flags, never_indexed)) =
                                                deferred_response_headers
                                                    .remove(&frame.header.stream_id)
                                            {
                                                let _ = reply.send(ClientWorkerEvent::Headers(
                                                    headers,
                                                    flags,
                                                    never_indexed,
                                                ));
                                            }
                                            if reply
                                                .send(ClientWorkerEvent::Trailers(headers))
                                                .is_ok()
                                            {
                                                notify_agent_wake(&wake);
                                            }
                                        }
                                        if frame.header.flags & rusty_http2_codec::FLAG_END_STREAM
                                            != 0
                                        {
                                            if !terminal_response {
                                                let _ =
                                                    reply.send(ClientWorkerEvent::ParentComplete);
                                            }
                                            if pushed_streams.values().any(|(parent, _, _)| {
                                                *parent == frame.header.stream_id
                                            }) {
                                                parent_completion_pending
                                                    .insert(frame.header.stream_id, ());
                                            } else {
                                                let _ = reply.send(ClientWorkerEvent::Complete(
                                                    Ok((Vec::new(), Vec::new())),
                                                ));
                                                streams.remove(&frame.header.stream_id);
                                            }
                                            notify_agent_wake(&wake);
                                        }
                                    }
                                    rusty_http2_codec::FrameType::Data => {

                                        let consumed = frame.header.length;
                                        if consumed > 0 {
                                            let mut credit =
                                                rusty_http2_codec::encode_window_update(
                                                    0, consumed,
                                                );
                                            if frame.header.flags
                                                & rusty_http2_codec::FLAG_END_STREAM
                                                == 0
                                            {
                                                credit.extend_from_slice(
                                                    &rusty_http2_codec::encode_window_update(
                                                        frame.header.stream_id,
                                                        consumed,
                                                    ),
                                                );
                                            }
                                            let _ = wire.write_all(&credit);
                                        }
                                        if let Some((parent_stream_id, reply, pushed)) =
                                            pushed_streams.get_mut(&frame.header.stream_id)
                                        {
                                            if let Some(body) =
                                                rusty_http2_codec::data_payload(&frame)
                                            {
                                                pushed.body.extend_from_slice(&body);
                                            }
                                            if frame.header.flags
                                                & rusty_http2_codec::FLAG_END_STREAM
                                                != 0
                                            {
                                                if let Some((parent_stream_id, reply, pushed)) =
                                                    pushed_streams.remove(&frame.header.stream_id)
                                                {
                                                    let parent_reply = reply.clone();
                                                    if reply
                                                        .send(ClientWorkerEvent::Push(pushed))
                                                        .is_ok()
                                                    {
                                                        notify_agent_wake(&wake);
                                                    }
                                                    if parent_completion_pending
                                                        .remove(&parent_stream_id)
                                                        .is_some()
                                                        && !pushed_streams.values().any(
                                                            |(parent, _, _)| {
                                                                *parent == parent_stream_id
                                                            },
                                                        )
                                                    {
                                                        let _ = parent_reply.send(
                                                            ClientWorkerEvent::Complete(Ok((
                                                                Vec::new(),
                                                                Vec::new(),
                                                            ))),
                                                        );
                                                        streams.remove(&parent_stream_id);
                                                        notify_agent_wake(&wake);
                                                    }
                                                }
                                            }
                                            continue;
                                        }
                                        let Some(reply) = streams.get(&frame.header.stream_id)
                                        else {
                                            continue;
                                        };
                                        let body = rusty_http2_codec::data_payload(&frame)
                                            .unwrap_or_default();
                                        if frame.header.flags & rusty_http2_codec::FLAG_END_STREAM
                                            != 0
                                        {
                                            if let Some((headers, flags, never_indexed)) =
                                                deferred_response_headers
                                                    .remove(&frame.header.stream_id)
                                            {
                                                let _ = reply.send(
                                                    ClientWorkerEvent::TerminalResponse {
                                                        headers,
                                                        flags,
                                                        never_indexed,
                                                        body,
                                                    },
                                                );
                                            } else {
                                                if !body.is_empty() {
                                                    let _ =
                                                        reply.send(ClientWorkerEvent::Data(body));
                                                }
                                                let _ =
                                                    reply.send(ClientWorkerEvent::ParentComplete);
                                            }
                                            if pushed_streams.values().any(|(parent, _, _)| {
                                                *parent == frame.header.stream_id
                                            }) {
                                                parent_completion_pending
                                                    .insert(frame.header.stream_id, ());
                                            } else {
                                                let _ = reply.send(ClientWorkerEvent::Complete(
                                                    Ok((Vec::new(), Vec::new())),
                                                ));
                                                streams.remove(&frame.header.stream_id);
                                            }
                                            notify_agent_wake(&wake);
                                        } else {
                                            if let Some((headers, flags, never_indexed)) =
                                                deferred_response_headers
                                                    .remove(&frame.header.stream_id)
                                            {
                                                let _ = reply.send(ClientWorkerEvent::Headers(
                                                    headers,
                                                    flags,
                                                    never_indexed,
                                                ));
                                            }
                                            if !body.is_empty() {
                                                let _ = reply.send(ClientWorkerEvent::Data(body));
                                                notify_agent_wake(&wake);
                                            }
                                        }
                                    }
                                    rusty_http2_codec::FrameType::RstStream => {
                                        let Some(reply) = streams.remove(&frame.header.stream_id)
                                        else {
                                            continue;
                                        };
                                        if frame.payload.len() != 4 {
                                            let _ = reply.send(ClientWorkerEvent::Complete(Err(
                                                "h2: malformed RST_STREAM".into(),
                                            )));
                                        } else {
                                            let code = u32::from_be_bytes(
                                                frame.payload[..4].try_into().unwrap(),
                                            );
                                            let _ = reply.send(ClientWorkerEvent::Reset(code));
                                        }
                                        notify_agent_wake(&wake);
                                    }
                                    rusty_http2_codec::FrameType::PushPromise => {
                                        let Some(reply) =
                                            streams.get(&frame.header.stream_id).cloned()
                                        else {
                                            continue;
                                        };
                                        let Some(promised_stream_id) = push_promise_stream_id(
                                            &frame.payload,
                                            frame.header.flags,
                                        ) else {
                                            continue;
                                        };
                                        let block =
                                            push_promise_block(&frame.payload, frame.header.flags);
                                        let Ok(request_headers) = decoder.decode(&block) else {
                                            continue;
                                        };

                                        if reply
                                            .send(ClientWorkerEvent::PushPromise(
                                                promised_stream_id,
                                                request_headers.clone(),
                                            ))
                                            .is_ok()
                                        {
                                            notify_agent_wake(&wake);
                                        }
                                        pushed_streams.insert(
                                            promised_stream_id,
                                            (
                                                frame.header.stream_id,
                                                reply,
                                                H2PushedStream {
                                                    promised_stream_id,
                                                    request_headers,
                                                    response_headers: Vec::new(),
                                                    body: Vec::new(),
                                                },
                                            ),
                                        );
                                    }
                                    _ => {}
                                }
                            }

                            for (stream_id, (headers, flags, never_indexed)) in
                                std::mem::take(&mut deferred_response_headers)
                            {
                                if let Some(reply) = streams.get(&stream_id) {
                                    if reply
                                        .send(ClientWorkerEvent::Headers(
                                            headers,
                                            flags,
                                            never_indexed,
                                        ))
                                        .is_ok()
                                    {
                                        notify_agent_wake(&wake);
                                    }
                                }
                            }
                        }
                        Ok(None) | Err(_) => {}
                    }
                }
            }
        }

        if let Some(readiness) = tls_readiness {
            readiness.stop();
        }
        worker_transport_id.store(0, Ordering::Release);
        wire.close();
    });
    let root_key = next_pending_client_session_root_key();
    rt.retain_host_roots(root_key.clone(), vec![Value::Object(session)]);
    PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions.borrow_mut().push(Some(PendingClientSession {
            agent_id: rt.agent_id(),
            rx,
            request_tx,
            control_tx,
            session,
            realm,
            root_key,
            transport_id,
            pending_resets,
        }));
    });
}

#[allow(clippy::too_many_arguments)]
fn start_client_request(
    rt: &mut Runtime,
    stream: ObjectRef,
    session: ObjectRef,
    realm: usize,
    host: String,
    port: u16,
    scheme: String,
    policy: Http2TlsPolicy,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    wait_for_trailers: bool,
    default_ca_override: Option<Vec<String>>,
    open_only: bool,
) {
    let (tx, rx) = std::sync::mpsc::channel();

    let adopted = matches!(
        rt.object_get(session, "__h2_external_socket"),
        Value::Object(_)
    );
    let tls_session_transport = scheme == "https"
        && matches!(
            rt.object_get(session, "__h2_tls_session"),
            Value::Boolean(true)
        );
    if (scheme == "http" || adopted || tls_session_transport) && !wait_for_trailers {
        let session_transport = PENDING_CLIENT_SESSIONS.with(|sessions| {
            sessions
                .borrow()
                .iter()
                .flatten()
                .find(|pending| pending.agent_id == rt.agent_id() && pending.session == session)
                .map(|pending| {
                    (
                        pending.request_tx.clone(),
                        pending.control_tx.clone(),
                        Arc::clone(&pending.transport_id),
                    )
                })
        });
        if let Some((request_tx, control_tx, transport_id)) = session_transport {
            if matches!(
                rt.object_get(stream, "__h2_out_of_streams"),
                Value::Boolean(true)
            ) {

                if matches!(
                    rt.object_get(stream, "__h2_out_of_streams_reported"),
                    Value::Boolean(true)
                ) {
                    return;
                }
                rt.set_engine_sentinel(
                    stream,
                    "__h2_out_of_streams_reported",
                    Value::Boolean(true),
                );

                rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
                rt.object_set(stream, "closed".into(), Value::Boolean(true));
                set_stream_destroyed(rt, stream, Value::Boolean(true));
                let error = h2_coded_error(
                    rt,
                    "ERR_HTTP2_OUT_OF_STREAMS",
                    "No stream ID is available because maximum stream ID has been reached",
                );
                net_emit(rt, stream, "error", vec![error]);
                net_emit(rt, stream, "close", Vec::new());
                return;
            }
            let stream_id = if let Value::Number(id) = rt.object_get(stream, "__h2_preassigned_id")
            {
                id as u32
            } else {
                let stream_id = match rt.object_get(session, "__h2_next_stream_id") {
                    Value::Number(stream_id) if stream_id >= 1.0 => stream_id as u32,
                    _ => 1,
                };
                rt.set_engine_sentinel(
                    session,
                    "__h2_next_stream_id".into(),
                    Value::Number(stream_id.saturating_add(2) as f64),
                );
                stream_id
            };
            rt.object_set(stream, "id".into(), Value::Number(stream_id as f64));

            if matches!(rt.object_get(session, "connecting"), Value::Boolean(true)) {
                rt.set_engine_sentinel(stream, "__h2_ready_deferred", Value::Boolean(true));
            } else {
                net_emit(rt, stream, "ready", Vec::new());
            }
            let root_key = next_pending_client_req_root_key();
            rt.retain_host_roots(
                root_key.clone(),
                vec![Value::Object(stream), Value::Object(session)],
            );
            PENDING_CLIENT_REQS.with(|requests| {
                requests.borrow_mut().push(Some(PendingClientReq {
                    agent_id: rt.agent_id(),
                    rx,
                    stream,
                    session,
                    realm,
                    root_key,
                    transport_id,
                    trailer_tx: None,
                }));
            });

            if let Value::Number(limit) =
                rt.object_get(session, "__h2_max_send_header_block_length")
            {
                let block_len = crate::hpack::HpackEncoder::new().encode(&headers).len();
                if block_len as f64 > limit {

                    let held_reply = tx;
                    rt.enqueue_macrotask_rooted(
                        "http2.client.headerBlockTooLarge",
                        vec![stream],
                        move |rt| {
                            let _held = &held_reply;
                            net_emit(
                                rt,
                                stream,
                                "frameError",
                                vec![
                                    Value::Number(1.0),
                                    Value::Number(6.0),
                                    Value::Number(stream_id as f64),
                                ],
                            );
                            let error = h2_stream_reset_error(rt, 7);
                            finish_client_stream_reset(rt, stream, 7, error);
                            Ok(())
                        },
                    );
                    return;
                }
            }
            if open_only {
                rt.set_engine_sentinel(
                    stream,
                    "__h2_client_open_stream_id",
                    Value::Number(stream_id as f64),
                );
            }
            let _ = request_tx.send(ClientSessionCommand {
                stream_id,
                reset: None,
                raw: None,
                headers,
                body: if open_only { None } else { body },
                open_only,
                sensitive: match rt.object_get(stream, "__h2_sensitive") {
                    Value::String(names) if !names.as_str().is_empty() => {
                        names.as_str().split(',').map(str::to_string).collect()
                    }
                    _ => Vec::new(),
                },
                reply: tx,
            });
            let _ = control_tx.send(ClientSessionWake::Command);
            return;
        }
    }
    let (trailer_tx, trailer_rx) = std::sync::mpsc::channel();
    let transport_id = Arc::new(AtomicU64::new(0));
    let worker_transport_id = Arc::clone(&transport_id);
    let wake = rt.agent_wake_handle();
    std::thread::spawn(move || {
        let header_tx = tx.clone();
        let header_wake = wake.clone();
        let mut on_headers = move |headers: Vec<(String, String)>, flags| {
            let event = if headers.iter().any(|(name, _)| name == ":status") {
                ClientWorkerEvent::Headers(headers, flags, Vec::new())
            } else {
                ClientWorkerEvent::Trailers(headers)
            };
            if header_tx.send(event).is_ok() {
                notify_agent_wake(&header_wake);
            }
        };
        let push_tx = tx.clone();
        let push_wake = wake.clone();
        let mut on_push = move |push| {
            if push_tx.send(ClientWorkerEvent::Push(push)).is_ok() {
                notify_agent_wake(&push_wake);
            }
        };
        let data_tx = tx.clone();
        let data_wake = wake.clone();
        let mut on_data = move |body| {
            if data_tx.send(ClientWorkerEvent::Data(body)).is_ok() {
                notify_agent_wake(&data_wake);
            }
        };
        let parent_tx = tx.clone();
        let parent_wake = wake.clone();
        let mut on_parent_complete = move || {
            if parent_tx.send(ClientWorkerEvent::ParentComplete).is_ok() {
                notify_agent_wake(&parent_wake);
            }
        };
        let trailer_event_tx = tx.clone();
        let trailer_event_wake = wake.clone();
        let mut on_want_trailers = move || {
            if trailer_event_tx
                .send(ClientWorkerEvent::WantTrailers)
                .is_ok()
            {
                notify_agent_wake(&trailer_event_wake);
            }
        };
        let result = h2_request(
            &host,
            port,
            &scheme,
            &policy,
            &headers,
            body.as_deref(),
            wait_for_trailers.then_some(&trailer_rx),
            &mut on_want_trailers,
            default_ca_override.as_deref(),
            &mut on_headers,
            &mut on_data,
            &mut on_parent_complete,
            &mut on_push,
            &worker_transport_id,
        );
        if tx.send(ClientWorkerEvent::Complete(result)).is_ok() {
            notify_agent_wake(&wake);
        }
    });
    let root_key = next_pending_client_req_root_key();
    rt.retain_host_roots(
        root_key.clone(),
        vec![Value::Object(stream), Value::Object(session)],
    );
    PENDING_CLIENT_REQS.with(|v| {
        v.borrow_mut().push(Some(PendingClientReq {
            agent_id: rt.agent_id(),
            rx,
            stream,
            session,
            realm,
            root_key,
            transport_id,
            trailer_tx: wait_for_trailers.then_some(trailer_tx),
        }));
    });
}

fn emit_client_session_close(rt: &mut Runtime, session: ObjectRef) {

    rt.object_set(session, "socket".into(), Value::Undefined);
    net_emit(rt, session, "close", Vec::new());
    if let Value::Object(socket) = rt.object_get(session, "__h2_kSocket") {
        if !matches!(
            rt.object_get(socket, "__h2_socket_closed"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(socket, "__h2_socket_closed", Value::Boolean(true));
            rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
            net_emit(rt, socket, "close", vec![Value::Boolean(false)]);
        }
    }
}

fn client_goaway_frame() -> Vec<u8> {
    frame(0x7, 0, 0, &[0, 0, 0, 0, 0, 0, 0, 0])
}

fn close_client_session_transport(rt: &mut Runtime, session: ObjectRef) {

    if let Value::Object(external) = rt.object_get(session, "__h2_external_socket") {
        rt.set_engine_sentinel(session, "__h2_external_socket", Value::Undefined);
        let write = rt.object_get(external, "write");
        if rt.is_callable(&write) {
            let goaway = crate::net::net_buffer_from_bytes(rt, &client_goaway_frame());
            let _ = rt.call_function(write, Value::Object(external), vec![goaway]);
        }
        let destroy = rt.object_get(external, "destroy");
        if rt.is_callable(&destroy) {
            let _ = rt.call_function(destroy, Value::Object(external), Vec::new());
        }
    }
    rt.object_set(session, "closed".into(), Value::Boolean(true));
    if let Value::Object(socket) = rt.object_get(session, "__h2_kSocket") {
        if !matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) {
            set_stream_destroyed(rt, socket, Value::Boolean(true));
            net_emit(rt, socket, "close", Vec::new());
        }
    }
    let agent_id = rt.agent_id();
    let request_streams = PENDING_CLIENT_REQS.with(|requests| {
        let mut streams = Vec::new();
        for request in requests.borrow().iter().flatten() {
            if request.agent_id == agent_id && request.session == session {
                let id = request.transport_id.load(Ordering::Acquire);
                if id != 0 {
                    let _ = rusty_sockets::stream_shutdown_both(id);
                    let _ = rusty_sockets::handle_close(id);
                }
                streams.push(request.stream);
            }
        }
        streams
    });

    for stream in request_streams {
        retire_client_request_transport(rt, stream);
    }
    let roots: Vec<String> = PENDING_CLIENT_SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let mut roots = Vec::new();
        for pending in sessions.iter_mut() {
            let Some(active) = pending.as_ref() else {
                continue;
            };
            if active.agent_id == agent_id && active.session == session {

                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(100);
                while active.pending_resets.load(Ordering::Acquire) > 0
                    && active.transport_id.load(Ordering::Acquire) != 0
                    && std::time::Instant::now() < deadline
                {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                let _ = active.control_tx.send(ClientSessionWake::Close);
                let id = active.transport_id.load(Ordering::Acquire);
                if id != 0 {

                    let _ = rusty_sockets::stream_write_all(id, &client_goaway_frame());
                    let _ = rusty_sockets::stream_shutdown_both(id);
                    let _ = rusty_sockets::handle_close(id);
                }
                roots.push(active.root_key.clone());
                *pending = None;
            }
        }
        sessions.retain(Option::is_some);
        roots
    });
    for root in roots {
        rt.release_host_roots(&root);
    }
}

fn destroy_client_session_transport(rt: &mut Runtime, session: ObjectRef) {

    if matches!(
        rt.object_get(session, "__h2_session_torn_down"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(session, "__h2_graceful_closing", Value::Boolean(false));
    rt.set_engine_sentinel(session, "__h2_session_torn_down", Value::Boolean(true));
    rt.object_set(session, "destroyed".into(), Value::Boolean(true));
    let cancel = match rt.object_get(session, "__h2_destroy_cause") {
        Value::String(cause) => format!(
            "The pending stream has been canceled (caused by: {})",
            cause.as_str()
        ),
        _ => "The pending stream has been canceled".to_string(),
    };
    close_client_session_transport(rt, session);

    rt.enqueue_macrotask_rooted("http2.client.session.close", vec![session], move |rt| {
        settle_client_session_streams(rt, session, Some(cancel));
        if let Value::Object(error) = rt.object_get(session, "__h2_session_error") {
            net_emit(rt, session, "error", vec![Value::Object(error)]);
        }
        emit_client_session_close(rt, session);
        Ok(())
    });
}

fn track_client_session_stream(rt: &mut Runtime, session: ObjectRef, stream: ObjectRef) {
    let count = match rt.object_get(session, "__h2_stream_slot_count") {
        Value::Number(count) => count as usize,
        _ => 0,
    };
    rt.set_engine_sentinel(
        session,
        &format!("__h2_stream_slot_{count}"),
        Value::Object(stream),
    );
    rt.set_engine_sentinel(
        session,
        "__h2_stream_slot_count",
        Value::Number((count + 1) as f64),
    );
}

fn tracked_client_session_streams(rt: &Runtime, session: ObjectRef) -> Vec<ObjectRef> {
    let count = match rt.object_get(session, "__h2_stream_slot_count") {
        Value::Number(count) => count as usize,
        _ => 0,
    };
    (0..count)
        .filter_map(
            |index| match rt.object_get(session, &format!("__h2_stream_slot_{index}")) {
                Value::Object(stream) => Some(stream),
                _ => None,
            },
        )
        .collect()
}

fn settle_client_session_streams(rt: &mut Runtime, session: ObjectRef, cancel: Option<String>) {
    let agent_id = rt.agent_id();
    let mut streams: Vec<ObjectRef> = PENDING_CLIENT_REQS.with(|requests| {
        requests
            .borrow()
            .iter()
            .flatten()
            .filter(|request| request.agent_id == agent_id && request.session == session)
            .map(|request| request.stream)
            .collect()
    });
    for stream in tracked_client_session_streams(rt, session) {
        if !streams.contains(&stream) {
            streams.push(stream);
        }
    }

    for stream in streams {
        if !matches!(
            rt.object_get(stream, "__h2_client_terminal"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
            rt.object_set(stream, "closed".into(), Value::Boolean(true));

            let pending = !matches!(rt.object_get(stream, "id"), Value::Number(_))
                && !matches!(
                    rt.object_get(stream, "__h2_client_headers_received"),
                    Value::Boolean(true)
                );
            if let Some(message) = cancel.as_ref().filter(|_| pending) {
                set_stream_destroyed(rt, stream, Value::Boolean(true));
                rt.object_set(stream, "rstCode".into(), Value::Number(8.0));
                let error = h2_coded_error(rt, "ERR_HTTP2_STREAM_CANCEL", message);
                net_emit(rt, stream, "error", vec![error]);
            } else if let Value::Object(error) = rt.object_get(session, "__h2_session_error") {
                set_stream_destroyed(rt, stream, Value::Boolean(true));
                net_emit(rt, stream, "error", vec![Value::Object(error)]);
            }

            if cancel.is_none()
                && !matches!(
                    rt.object_get(stream, "__h2_client_response_ended"),
                    Value::Boolean(true)
                )
            {
                emit_client_stream_aborted(rt, stream);
                h2_emit_readable_end(rt, stream);
            }
            publish_client_stream_close(rt, stream);
            net_emit(rt, stream, "close", Vec::new());
        }
        retire_client_request_transport(rt, stream);
    }
}

#[allow(clippy::too_many_arguments)]

fn stream_client_open_body(rt: &mut Runtime, stream: ObjectRef, session: ObjectRef) -> bool {
    let Value::Number(stream_id) = rt.object_get(stream, "__h2_client_open_stream_id") else {
        return false;
    };
    if matches!(
        rt.object_get(stream, "__h2_client_open_body_sent"),
        Value::Boolean(true)
    ) {
        return true;
    }
    let body: Vec<u8> = match rt.object_get(stream, "__h2_body") {
        Value::String(s) => (0..s.as_str().len() / 2)
            .filter_map(|i| u8::from_str_radix(&s.as_str()[i * 2..i * 2 + 2], 16).ok())
            .collect(),
        _ => Vec::new(),
    };
    if body.is_empty() {
        return true;
    }
    rt.object_set(stream, "__h2_body".into(), sval(""));
    rt.object_set(stream, "bufferSize".into(), Value::Number(0.0));
    let agent_id = rt.agent_id();
    let request_tx = PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .find(|pending| pending.agent_id == agent_id && pending.session == session)
            .map(|pending| (pending.request_tx.clone(), pending.control_tx.clone()))
    });
    if let Some((request_tx, control_tx)) = request_tx {
        let (reply, _) = std::sync::mpsc::channel();
        let _ = request_tx.send(ClientSessionCommand {
            stream_id: stream_id as u32,
            reset: None,
            raw: None,
            headers: Vec::new(),
            body: Some(body),
            open_only: true,
            sensitive: Vec::new(),
            reply,
        });
        let _ = control_tx.send(ClientSessionWake::Command);
    }
    true
}

fn send_client_open_stream_body(rt: &mut Runtime, stream: ObjectRef, session: ObjectRef) -> bool {
    let Value::Number(stream_id) = rt.object_get(stream, "__h2_client_open_stream_id") else {
        return false;
    };
    if matches!(
        rt.object_get(stream, "__h2_client_open_body_sent"),
        Value::Boolean(true)
    ) {
        return true;
    }
    rt.set_engine_sentinel(stream, "__h2_client_open_body_sent", Value::Boolean(true));
    rt.object_set(stream, "bufferSize".into(), Value::Number(0.0));
    let body: Vec<u8> = match rt.object_get(stream, "__h2_body") {
        Value::String(s) => (0..s.as_str().len() / 2)
            .filter_map(|i| u8::from_str_radix(&s.as_str()[i * 2..i * 2 + 2], 16).ok())
            .collect(),
        _ => Vec::new(),
    };
    let agent_id = rt.agent_id();
    let request_tx = PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .find(|pending| pending.agent_id == agent_id && pending.session == session)
            .map(|pending| (pending.request_tx.clone(), pending.control_tx.clone()))
    });
    if let Some((request_tx, control_tx)) = request_tx {
        let (reply, _) = std::sync::mpsc::channel();
        let _ = request_tx.send(ClientSessionCommand {
            stream_id: stream_id as u32,
            reset: None,
            raw: None,
            headers: Vec::new(),
            body: Some(body),
            open_only: false,
            sensitive: Vec::new(),
            reply,
        });
        let _ = control_tx.send(ClientSessionWake::Command);
    }
    true
}

fn client_request_plan(
    rt: &mut Runtime,
    stream: ObjectRef,
) -> Option<(
    ObjectRef,
    usize,
    String,
    u16,
    String,
    Http2TlsPolicy,
    Vec<(String, String)>,
    bool,
)> {
    let session = match rt.object_get(stream, "session") {
        Value::Object(session) => session,
        _ => return None,
    };
    let host = obj_str(rt, session, "__h2_host")?;
    let port = match rt.object_get(session, "__h2_port") {
        Value::Number(port) => port as u16,
        _ => return None,
    };
    let scheme = obj_str(rt, session, "__h2_scheme")?;
    let policy = Http2TlsPolicy {
        ca_pem: obj_str(rt, session, "__h2_ca"),
        server_name: obj_str(rt, session, "__h2_servername").unwrap_or_else(|| host.clone()),
        insecure: matches!(
            rt.object_get(session, "__h2_insecure"),
            Value::Boolean(true)
        ),
        min_protocol_version: match rt.object_get(session, "__h2_tls_min_version") {
            Value::Number(version) => version as u16,
            _ => 0x0303,
        },
        max_protocol_version: match rt.object_get(session, "__h2_tls_max_version") {
            Value::Number(version) => version as u16,
            _ => 0x0304,
        },
        named_group: match rt.object_get(session, "__h2_tls_named_group") {
            Value::Number(group) => group as u16,
            _ => rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
        },
        fallback_named_group: match rt.object_get(session, "__h2_tls_fallback_named_group") {
            Value::Number(group) => Some(group as u16),
            _ => None,
        },
        default_hrr_profile: matches!(
            rt.object_get(session, "__h2_tls_default_hrr_profile"),
            Value::Boolean(true)
        ),
    };
    let headers = match rt.object_get(stream, "__h2_request_headers") {
        Value::Object(headers) => (0..rt.array_length(headers) / 2)
            .filter_map(|index| {
                match (
                    rt.object_get(headers, &(index * 2).to_string()),
                    rt.object_get(headers, &(index * 2 + 1).to_string()),
                ) {
                    (Value::String(name), Value::String(value)) => {
                        Some((name.as_str().to_string(), value.as_str().to_string()))
                    }
                    _ => None,
                }
            })
            .collect(),
        _ => return None,
    };
    let realm = match rt.object_get(stream, "__h2_request_realm") {
        Value::Number(realm) if realm >= 0.0 => realm as usize,
        _ => return None,
    };
    let wait_for_trailers = matches!(
        rt.object_get(stream, "__h2_request_wait_for_trailers"),
        Value::Boolean(true)
    );
    Some((
        session,
        realm,
        host,
        port,
        scheme,
        policy,
        headers,
        wait_for_trailers,
    ))
}

fn schedule_client_request(rt: &mut Runtime, stream: ObjectRef, open_only: bool) {
    if matches!(
        rt.object_get(stream, "__h2_request_started"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_request_started", Value::Boolean(true));
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http2 request",
        vec![stream],
        move |rt| {
            if matches!(rt.object_get(stream, "__h2_aborted"), Value::Boolean(true))
                || matches!(
                    rt.object_get(stream, "__h2_client_destroy_called"),
                    Value::Boolean(true)
                )
                || matches!(
                    rt.object_get(stream, "__h2_client_terminal"),
                    Value::Boolean(true)
                )
            {
                return Ok(());
            }
            let Some((session, realm, host, port, scheme, policy, headers, wait_for_trailers)) =
                client_request_plan(rt, stream)
            else {
                return Ok(());
            };
            let prior = rt.enter_realm(realm);
            let body_bytes: Vec<u8> = match rt.object_get(stream, "__h2_body") {
                Value::String(s) => (0..s.as_str().len() / 2)
                    .filter_map(|i| u8::from_str_radix(&s.as_str()[i * 2..i * 2 + 2], 16).ok())
                    .collect(),
                _ => Vec::new(),
            };
            let body = (!body_bytes.is_empty()).then_some(body_bytes);
            rt.object_set(stream, "bufferSize".into(), Value::Number(0.0));
            let default_ca_override = crate::tls::default_ca_override(rt);

            let ended_before_open = matches!(
                rt.object_get(stream, "__h2_client_end_called"),
                Value::Boolean(true)
            );
            start_client_request(
                rt,
                stream,
                session,
                realm,
                host,
                port,
                scheme,
                policy,
                headers,
                body,
                wait_for_trailers,
                default_ca_override,
                open_only,
            );
            if open_only && ended_before_open {
                send_client_open_stream_body(rt, stream, session);
            } else if open_only {

                stream_client_open_body(rt, stream, session);
            }
            rt.exit_realm(prior);
            Ok(())
        },
    );
}

thread_local! {

    static CLIENT_STREAM_ALS: RefCell<HashMap<ObjectRef, HashMap<ObjectRef, Value>>> =
        RefCell::new(HashMap::new());
}

fn h2_capture_stream_async_context(rt: &mut Runtime, stream: ObjectRef) {
    let context = rt.als_context_snapshot();
    if context.is_empty() {
        return;
    }
    let mut roots = vec![Value::Object(stream)];
    for (key, value) in &context {
        roots.push(Value::Object(*key));
        roots.push(value.clone());
    }
    rt.retain_host_roots(format!("http2.client.als.{stream:?}"), roots);
    CLIENT_STREAM_ALS.with(|map| map.borrow_mut().insert(stream, context));
}

fn h2_enter_stream_async_context(
    rt: &mut Runtime,
    stream: ObjectRef,
) -> Option<HashMap<ObjectRef, Value>> {
    let context = CLIENT_STREAM_ALS.with(|map| map.borrow().get(&stream).cloned())?;
    Some(rt.als_context_replace(context))
}

fn h2_exit_stream_async_context(rt: &mut Runtime, previous: Option<HashMap<ObjectRef, Value>>) {
    if let Some(previous) = previous {
        rt.als_context_replace(previous);
    }
}

pub fn client_poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    use std::sync::mpsc::TryRecvError;
    let agent_id = rt.agent_id();
    let ready_session = PENDING_CLIENT_SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        sessions.iter_mut().enumerate().find_map(|(idx, slot)| {
            let session = slot.as_mut()?;
            if session.agent_id != agent_id {
                return None;
            }
            let event = match session.rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    ClientSessionEvent::Failed("http2 session transport terminated".to_string())
                }
            };
            Some((
                idx,
                session.session,
                session.realm,
                session.root_key.clone(),
                event,
            ))
        })
    });
    if let Some((idx, session, realm, root_key, event)) = ready_session {
        let prior = rt.enter_realm(realm);
        match event {
            ClientSessionEvent::Connected => {
                rt.object_set(session, "connecting".into(), Value::Boolean(false));
                if matches!(
                    rt.object_get(session, "__h2_tls_session"),
                    Value::Boolean(true)
                ) {
                    rt.object_set(session, "encrypted".into(), Value::Boolean(true));
                    rt.object_set(session, "alpnProtocol".into(), sval("h2"));
                    let origins = rt.alloc_object(Object::new_array());
                    let origin = rt.object_get(session, "__h2_tls_origin");
                    rt.object_set(origins, "0".into(), origin);
                    rt.object_set(origins, "length".into(), Value::Number(1.0));
                    rt.object_set(session, "originSet".into(), Value::Object(origins));
                    if let Value::Object(socket) =
                        rt.object_get(session, "__h2_tls_transport_socket")
                    {
                        net_emit(rt, socket, "secureConnect", Vec::new());

                        if let (Value::Object(remove), listener @ Value::Object(_)) = (
                            rt.object_get(socket, "removeListener"),
                            rt.object_get(session, "__h2_tls_secure_listener"),
                        ) {
                            let _ = rt.call_function(
                                Value::Object(remove),
                                Value::Object(socket),
                                vec![sval("secureConnect"), listener],
                            );
                        }
                    }
                }
                if !matches!(
                    rt.object_get(session, "__h2_preface_acked"),
                    Value::Boolean(true)
                ) {
                    rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(true));
                }
                if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                    net_emit(rt, session, "connect", Vec::new());

                    for stream in tracked_client_session_streams(rt, session) {
                        if matches!(
                            rt.object_get(stream, "__h2_ready_deferred"),
                            Value::Boolean(true)
                        ) {
                            rt.set_engine_sentinel(
                                stream,
                                "__h2_ready_deferred",
                                Value::Boolean(false),
                            );
                            net_emit(rt, stream, "ready", Vec::new());
                        }
                    }
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::Outbound(bytes) => {
                if let Value::Object(socket) = rt.object_get(session, "__h2_external_socket") {
                    let write = rt.object_get(socket, "write");
                    if rt.is_callable(&write) {
                        let chunk = crate::net::net_buffer_from_bytes(rt, &bytes);
                        let _ = rt.call_function(write, Value::Object(socket), vec![chunk]);
                    }
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::Ping(ack, payload) => {
                if ack {
                    client_session_ping_acked(rt, session, &payload);
                } else {
                    let payload = crate::net::net_buffer_from_bytes(rt, &payload);
                    net_emit(rt, session, "ping", vec![payload]);
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::ProtocolError => {

                let error = h2_coded_error(rt, "ERR_HTTP2_ERROR", "Protocol error");
                if let Value::Object(error) = &error {
                    rt.object_set(*error, "errno".into(), Value::Number(-505.0));
                }
                rt.set_engine_sentinel(session, "__h2_session_error", error);
                destroy_client_session_transport(rt, session);
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::SettingsAck => {
                client_session_settings_acked(rt, session);
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::RemoteSettings(remote) => {

                if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                    let settings = match rt.object_get(session, "remoteSettings") {
                        Value::Object(settings) => settings,
                        _ => client_remote_settings_defaults(rt),
                    };

                    let was_enabled = matches!(
                        rt.object_get(settings, "enableConnectProtocol"),
                        Value::Boolean(true)
                    );
                    if was_enabled && remote.iter().any(|(id, value)| *id == 0x8 && *value == 0) {
                        let error = crate::node_stubs::make_nghttp_error(rt, -505);
                        rt.set_engine_sentinel(session, "__h2_session_error", error);
                        destroy_client_session_transport(rt, session);
                        rt.exit_realm(prior);
                        return Ok(true);
                    }
                    for (id, value) in remote {
                        if let Some(name) = crate::node_stubs::http2_setting_name(id) {
                            let value = if matches!(name, "enablePush" | "enableConnectProtocol") {
                                Value::Boolean(value != 0)
                            } else {
                                Value::Number(value as f64)
                            };
                            if name == "maxHeaderListSize" {
                                rt.object_set(settings, "maxHeaderSize".into(), value.clone());
                            }
                            rt.object_set(settings, name.into(), value);
                        }
                    }
                    rt.object_set(session, "remoteSettings".into(), Value::Object(settings));
                    net_emit(rt, session, "remoteSettings", vec![Value::Object(settings)]);
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::GoAway {
                error_code,
                last_stream_id,
                debug_data,
            } => {
                if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                    let debug_data = crate::net::net_buffer_from_bytes(rt, &debug_data);
                    net_emit(
                        rt,
                        session,
                        "goaway",
                        vec![
                            Value::Number(error_code as f64),
                            Value::Number(last_stream_id as f64),
                            debug_data,
                        ],
                    );

                    if error_code != 0 {
                        let error = h2_coded_error(
                            rt,
                            "ERR_HTTP2_SESSION_ERROR",
                            &format!("Session closed with error code {error_code}"),
                        );
                        rt.set_engine_sentinel(session, "__h2_session_error", error);
                        destroy_client_session_transport(rt, session);
                    }
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::AltSvc {
                alt,
                origin,
                stream_id,
            } => {
                if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                    net_emit(
                        rt,
                        session,
                        "altsvc",
                        vec![sval(&alt), sval(&origin), Value::Number(stream_id as f64)],
                    );
                }
                rt.exit_realm(prior);
                return Ok(true);
            }
            ClientSessionEvent::Failed(error) => {
                while poll_one_client_request(rt, Some(session))? {}
                rt.object_set(session, "connecting".into(), Value::Boolean(false));
                rt.object_set(session, "closed".into(), Value::Boolean(true));
                let error = h2_coded_error(rt, "ERR_HTTP2_ERROR", &format!("http2: {error}"));
                net_emit(rt, session, "error", vec![error]);
                emit_client_session_close(rt, session);
                rt.exit_realm(prior);
                rt.release_host_roots(&root_key);
                PENDING_CLIENT_SESSIONS.with(|sessions| {
                    let mut sessions = sessions.borrow_mut();
                    if let Some(slot) = sessions.get_mut(idx) {
                        *slot = None;
                    }
                    sessions.retain(Option::is_some);
                });
                return Ok(true);
            }
            ClientSessionEvent::Closed => {
                while poll_one_client_request(rt, Some(session))? {}
                rt.object_set(session, "connecting".into(), Value::Boolean(false));
                rt.object_set(session, "closed".into(), Value::Boolean(true));
                rt.set_engine_sentinel(session, "__h2_session_torn_down", Value::Boolean(true));
                rt.set_engine_sentinel(session, "__h2_graceful_closing", Value::Boolean(false));
                settle_client_session_streams(rt, session, None);
                emit_client_session_close(rt, session);
                rt.exit_realm(prior);
                rt.release_host_roots(&root_key);
                PENDING_CLIENT_SESSIONS.with(|sessions| {
                    let mut sessions = sessions.borrow_mut();
                    if let Some(slot) = sessions.get_mut(idx) {
                        *slot = None;
                    }
                    sessions.retain(Option::is_some);
                });
                return Ok(true);
            }
        }
    }
    poll_one_client_request(rt, None)
}

fn poll_one_client_request(
    rt: &mut Runtime,
    only_session: Option<ObjectRef>,
) -> Result<bool, RuntimeError> {
    use std::sync::mpsc::TryRecvError;
    let agent_id = rt.agent_id();
    let ready = PENDING_CLIENT_REQS.with(|v| {
        let mut pending = v.borrow_mut();
        pending.iter_mut().enumerate().find_map(|(idx, slot)| {
            let request = slot.as_mut()?;
            if request.agent_id != agent_id {
                return None;
            }
            if only_session.is_some_and(|session| request.session != session) {
                return None;
            }
            let event = match request.rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => return None,

                Err(TryRecvError::Disconnected) if only_session.is_some() => return None,
                Err(TryRecvError::Disconnected) => {
                    ClientWorkerEvent::Complete(Err("http2 client thread terminated".to_string()))
                }
            };
            Some((
                idx,
                request.stream,
                request.session,
                request.realm,
                request.root_key.clone(),
                event,
            ))
        })
    });
    let Some((idx, stream, session, realm, root_key, event)) = ready else {
        return Ok(false);
    };

    let context = h2_async_context_of(rt, stream);
    let saved = context.map(|context| rt.als_context_replace(context));
    let result = deliver_client_request_event(rt, idx, stream, session, realm, root_key, event);
    if let Some(saved) = saved {
        rt.als_context_replace(saved);
    }
    result
}

fn h2_capture_async_context(rt: &mut Runtime, stream: ObjectRef) {
    let context = rt.als_context_snapshot();
    if context.is_empty() {
        return;
    }
    let pairs = rt.alloc_object(Object::new_array());
    let mut index = 0usize;
    for (store, value) in context {
        let pair = rt.alloc_object(Object::new_array());
        rt.object_set(pair, "0".into(), Value::Object(store));
        rt.object_set(pair, "1".into(), value);
        rt.object_set(pair, "length".into(), Value::Number(2.0));
        rt.object_set(pairs, index.to_string(), Value::Object(pair));
        index += 1;
    }
    rt.object_set(pairs, "length".into(), Value::Number(index as f64));
    rt.set_engine_sentinel(stream, "__h2_async_context", Value::Object(pairs));
}

fn h2_async_context_of(
    rt: &mut Runtime,
    stream: ObjectRef,
) -> Option<std::collections::HashMap<ObjectRef, Value>> {
    let Value::Object(pairs) = rt.object_get(stream, "__h2_async_context") else {
        return None;
    };
    let mut context = std::collections::HashMap::new();
    for i in 0..rt.array_length(pairs) {
        if let Value::Object(pair) = rt.object_get(pairs, &i.to_string()) {
            if let Value::Object(store) = rt.object_get(pair, "0") {
                let value = rt.object_get(pair, "1");
                context.insert(store, value);
            }
        }
    }
    Some(context)
}

fn deliver_client_request_event(
    rt: &mut Runtime,
    idx: usize,
    stream: ObjectRef,
    session: ObjectRef,
    realm: usize,
    root_key: String,
    event: ClientWorkerEvent,
) -> Result<bool, RuntimeError> {
    let prior = rt.enter_realm(realm);

    let mut als_prev = h2_enter_stream_async_context(rt, stream);
    match event {
        ClientWorkerEvent::WantTrailers => {
            net_emit(rt, stream, "wantTrailers", Vec::new());
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::PushPromise(promised_stream_id, request_headers) => {
            let pushed = make_client_pushed_stream(rt);
            rt.object_set(
                pushed,
                "id".into(),
                Value::Number(promised_stream_id as f64),
            );
            rt.set_engine_sentinel(
                session,
                &format!("__h2_promised_push_{promised_stream_id}"),
                Value::Object(pushed),
            );
            let hobj = h2_received_headers_object(rt);
            for (key, value) in request_headers {
                h2_set_received_header(rt, hobj, &key, sval(&value));
            }
            net_emit(
                rt,
                session,
                "stream",
                vec![Value::Object(pushed), Value::Object(hobj)],
            );
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::Push(push) => {

            let key = format!("__h2_promised_push_{}", push.promised_stream_id);
            let pushed = match rt.object_get(session, &key) {
                Value::Object(pushed) if push.promised_stream_id != 0 => {
                    rt.set_engine_sentinel(session, &key, Value::Undefined);
                    pushed
                }
                _ => {
                    let pushed = make_client_pushed_stream(rt);
                    let hobj = h2_received_headers_object(rt);
                    for (key, value) in push.request_headers {
                        h2_set_received_header(rt, hobj, &key, sval(&value));
                    }
                    net_emit(
                        rt,
                        session,
                        "stream",
                        vec![Value::Object(pushed), Value::Object(hobj)],
                    );
                    pushed
                }
            };
            let response_headers = h2_received_headers_object(rt);
            for (key, value) in push.response_headers {
                let value = if key == ":status" {
                    value
                        .parse::<f64>()
                        .map(Value::Number)
                        .unwrap_or_else(|_| sval(&value))
                } else {
                    sval(&value)
                };
                rt.object_set(response_headers, key, value);
            }
            net_emit(
                rt,
                pushed,
                "push",
                vec![Value::Object(response_headers), Value::Number(0.0)],
            );

            let body = crate::net::net_buffer_from_bytes(rt, &push.body);
            rt.set_engine_sentinel(pushed, "__h2_push_body", body);
            rt.set_engine_sentinel(
                pushed,
                "__h2_push_has_body",
                Value::Boolean(!push.body.is_empty()),
            );
            rt.set_engine_sentinel(pushed, "__h2_push_complete", Value::Boolean(true));
            if matches!(
                rt.object_get(pushed, "__h2_push_wants_flow"),
                Value::Boolean(true)
            ) || crate::net::net_listener_count(rt, pushed, "data") > 0
            {
                h2_client_push_flow(rt, pushed);
            }
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::TerminalResponse {
            headers,
            flags,
            never_indexed,
            body,
        } => {

            let _ = deliver_client_request_event(
                rt,
                idx,
                stream,
                session,
                realm,
                root_key.clone(),
                ClientWorkerEvent::Headers(headers, flags, never_indexed),
            )?;
            if !body.is_empty() {
                let _ = deliver_client_request_event(
                    rt,
                    idx,
                    stream,
                    session,
                    realm,
                    root_key.clone(),
                    ClientWorkerEvent::Data(body),
                )?;
            }
            let _ = deliver_client_request_event(
                rt,
                idx,
                stream,
                session,
                realm,
                root_key.clone(),
                ClientWorkerEvent::ParentComplete,
            )?;
            return deliver_client_request_event(
                rt,
                idx,
                stream,
                session,
                realm,
                root_key,
                ClientWorkerEvent::Complete(Ok((Vec::new(), Vec::new()))),
            );
        }
        ClientWorkerEvent::Headers(resp_headers, flags, never_indexed) => {
            rt.set_engine_sentinel(stream, "__h2_client_headers_received", Value::Boolean(true));
            rt.object_set(
                stream,
                "endAfterHeaders".into(),
                Value::Boolean(flags & 0x01 != 0),
            );
            let status = resp_headers.iter().find_map(|(name, value)| {
                (name == ":status")
                    .then(|| value.parse::<u16>().ok())
                    .flatten()
            });
            if status == Some(100) {
                net_emit(rt, stream, "continue", Vec::new());
                h2_exit_stream_async_context(rt, als_prev.take());
                rt.exit_realm(prior);
                return Ok(true);
            }
            let raw_response_headers = resp_headers.clone();
            let hobj = h2_received_headers_object(rt);
            for (k, v) in resp_headers {
                if k != "set-cookie" && k != ":status" {
                    h2_set_received_header(rt, hobj, &k, sval(&v));
                    continue;
                }
                if k == "set-cookie" {
                    let values = match rt.object_get(hobj, &k) {
                        Value::Object(values) => values,
                        _ => {
                            let values = rt.alloc_object(Object::new_array());
                            rt.object_set(hobj, k.clone(), Value::Object(values));
                            values
                        }
                    };
                    let index = rt.array_length(values);
                    rt.object_set(values, index.to_string(), sval(&v));
                    rt.object_set(values, "length".into(), Value::Number((index + 1) as f64));
                    continue;
                }
                let value = if k == ":status" {
                    v.parse::<f64>()
                        .map(Value::Number)
                        .unwrap_or_else(|_| sval(&v))
                } else {
                    sval(&v)
                };
                rt.object_set(hobj, k, value);
            }
            let event = if status.is_some_and(|status| status < 200) {
                "headers"
            } else {
                "response"
            };
            h2_set_sensitive_headers(rt, hobj, &never_indexed);
            let raw_headers = h2_raw_headers_array(rt, &raw_response_headers);
            net_emit(
                rt,
                stream,
                event,
                vec![
                    Value::Object(hobj),
                    Value::Number(flags as f64),
                    Value::Object(raw_headers),
                ],
            );
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::Trailers(trailers) => {
            let hobj = new_object(rt);
            for (name, value) in trailers {
                rt.object_set(hobj, name, sval(&value));
            }
            net_emit(rt, stream, "trailers", vec![Value::Object(hobj)]);
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::Data(body) => {
            let buf = crate::net::net_buffer_from_bytes(rt, &body);
            queue_client_stream_body(rt, stream, buf);
            flush_client_stream_readable(rt, stream);
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::ParentComplete => {
            rt.set_engine_sentinel(
                stream,
                "__h2_client_readable_end_pending",
                Value::Boolean(true),
            );
            flush_client_stream_readable(rt, stream);
            h2_exit_stream_async_context(rt, als_prev.take());
            rt.exit_realm(prior);
            return Ok(true);
        }
        ClientWorkerEvent::Reset(code) => {
            if code == 0 {
                if !matches!(
                    rt.object_get(stream, "__h2_client_terminal"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(stream, "__h2_client_terminal", Value::Boolean(true));
                    set_stream_destroyed(rt, stream, Value::Boolean(true));
                    rt.object_set(stream, "closed".into(), Value::Boolean(true));
                    rt.object_set(stream, "rstCode".into(), Value::Number(0.0));
                    emit_client_stream_aborted(rt, stream);

                    if !matches!(
                        rt.object_get(stream, "__h2_client_response_ended"),
                        Value::Boolean(true)
                    ) && client_stream_readable_drained(rt, stream)
                    {
                        rt.set_engine_sentinel(
                            stream,
                            "__h2_client_response_ended",
                            Value::Boolean(true),
                        );
                        h2_emit_readable_end(rt, stream);
                    }
                    publish_client_stream_close(rt, stream);
                    net_emit(rt, stream, "close", Vec::new());
                }
            } else {
                let error = h2_stream_reset_error(rt, code);
                finish_client_stream_reset(rt, stream, code, error);
            }
        }
        ClientWorkerEvent::Complete(result) => match result {
            Ok((resp_headers, body)) => {
                let terminal = matches!(
                    rt.object_get(stream, "__h2_client_terminal"),
                    Value::Boolean(true)
                );
                if !terminal && !body.is_empty() {
                    let buf = crate::net::net_buffer_from_bytes(rt, &body);
                    queue_client_stream_body(rt, stream, buf);
                }
                if !terminal {
                    rt.set_engine_sentinel(
                        stream,
                        "__h2_client_readable_end_pending",
                        Value::Boolean(true),
                    );
                    flush_client_stream_readable(rt, stream);
                }
            }
            Err(error) => {
                if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                    let reset_code = error
                        .strip_prefix("h2-rst-stream:")
                        .and_then(|code| code.parse::<u32>().ok());
                    let error = match reset_code {
                        Some(code) => h2_stream_reset_error(rt, code),
                        None => h2_coded_error(rt, "ERR_HTTP2_ERROR", &format!("http2: {error}")),
                    };
                    if let Some(code) = reset_code {
                        finish_client_stream_reset(rt, stream, code, error);
                    } else if !matches!(
                        rt.object_get(stream, "__h2_client_terminal"),
                        Value::Boolean(true)
                    ) {

                        rt.set_engine_sentinel(
                            stream,
                            "__h2_client_terminal",
                            Value::Boolean(true),
                        );
                        rt.object_set(stream, "closed".into(), Value::Boolean(true));
                        set_stream_destroyed(rt, stream, Value::Boolean(true));
                        net_emit(rt, stream, "error", vec![error]);
                        net_emit(rt, stream, "close", Vec::new());
                    }
                }
            }
        },
    }

    if matches!(
        rt.object_get(stream, "__h2_client_terminal"),
        Value::Boolean(true)
    ) {
        rt.release_host_roots(&root_key);
        PENDING_CLIENT_REQS.with(|v| {
            let mut pending = v.borrow_mut();
            if let Some(slot) = pending.get_mut(idx) {
                *slot = None;
            }
            pending.retain(Option::is_some);
        });
        finish_graceful_client_close(rt, session);
    }
    h2_exit_stream_async_context(rt, als_prev.take());
    rt.exit_realm(prior);
    Ok(true)
}

pub fn has_pending_client(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();

    let referenced = |session: ObjectRef| {
        !matches!(rt.object_get(session, "__h2_unref"), Value::Boolean(true))
            && !matches!(rt.object_get(session, "__h2_adopted"), Value::Boolean(true))
    };
    PENDING_CLIENT_SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .flatten()
            .any(|session| session.agent_id == agent_id && referenced(session.session))
    }) || PENDING_CLIENT_REQS.with(|v| {
        v.borrow()
            .iter()
            .flatten()
            .any(|request| request.agent_id == agent_id && referenced(request.session))
    })
}

fn h2_server_settings_acked(rt: &mut Runtime, session: ObjectRef) -> Result<(), RuntimeError> {
    if !matches!(
        rt.object_get(session, "__h2_preface_acked"),
        Value::Boolean(true)
    ) {
        rt.set_engine_sentinel(session, "__h2_preface_acked", Value::Boolean(true));
        return Ok(());
    }
    let Value::Object(queue) = rt.object_get(session, "__h2_settings_queue") else {
        return Ok(());
    };
    let head = match rt.object_get(session, "__h2_settings_queue_head") {
        Value::Number(head) => head as usize,
        _ => 0,
    };
    if head >= rt.array_length(queue) {
        return Ok(());
    }
    rt.set_engine_sentinel(
        session,
        "__h2_settings_queue_head",
        Value::Number((head + 1) as f64),
    );
    let Value::Object(entry) = rt.object_get(queue, &head.to_string()) else {
        return Ok(());
    };
    let settings = rt.object_get(entry, "settings");
    rt.object_set(session, "localSettings".into(), settings.clone());
    net_emit(rt, session, "localSettings", vec![settings.clone()]);
    let callback = rt.object_get(entry, "callback");
    if rt.is_callable(&callback) {
        let duration = match rt.object_get(entry, "start") {
            Value::Number(start) => h2_now_ms() - start,
            _ => 0.0,
        };
        crate::host_callback::deliver_user_callback(
            rt,
            callback,
            Value::Undefined,
            vec![Value::Null, settings, Value::Number(duration)],
            None,
        )?;
    }
    Ok(())
}

fn h2_server_session_prototype(rt: &mut Runtime) -> ObjectRef {
    if let Value::Object(proto) = rt.global_get("__cruft_h2_server_session_prototype") {
        return proto;
    }
    let proto = new_object(rt);
    rt.define_global_property("__cruft_h2_server_session_prototype", Value::Object(proto));
    proto
}

pub(crate) fn make_internal_http2_core_module(rt: &mut Runtime) -> ObjectRef {
    let ns = new_object(rt);
    let proto = h2_server_session_prototype(rt);
    let ctor = make_callable(rt, "ServerHttp2Session", |rt, _args| {
        Err(RuntimeError::Thrown(h2_coded_error(
            rt,
            "ERR_ILLEGAL_CONSTRUCTOR",
            "Illegal constructor",
        )))
    });
    rt.object_set(ctor, "prototype".into(), Value::Object(proto));
    rt.set_engine_sentinel(proto, "constructor", Value::Object(ctor));
    rt.object_set(ns, "ServerHttp2Session".into(), Value::Object(ctor));
    ns
}

pub(crate) fn mark_secure_server_session(
    rt: &mut Runtime,
    session: ObjectRef,
    tls_socket: ObjectRef,
) {
    rt.object_set(session, "encrypted".into(), Value::Boolean(true));
    rt.set_engine_sentinel(session, "__h2_secure_socket", Value::Object(tls_socket));

    if matches!(rt.object_get(session, "__h2_kSocket"), Value::Undefined) {
        rt.object_set(session, "__h2_kSocket".into(), Value::Object(tls_socket));
    }
    if matches!(rt.object_get(session, "socket"), Value::Undefined) {
        rt.object_set(session, "socket".into(), Value::Object(tls_socket));
    }
    let alpn_getter = make_callable(rt, "get alpnProtocol", |rt, _args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if let Value::Object(socket) = rt.object_get(session, "__h2_secure_socket") {
            if let alpn @ Value::String(_) = rt.object_get(socket, "alpnProtocol") {
                return Ok(alpn);
            }
        }

        Ok(sval("h2"))
    });
    let origin_getter = make_callable(rt, "get originSet", |rt, _args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if let cached @ Value::Object(_) = rt.object_get(session, "__h2_secure_origin_set") {
            return Ok(cached);
        }
        let Value::Object(socket) = rt.object_get(session, "__h2_secure_socket") else {
            return Ok(Value::Undefined);
        };
        let servername = match rt.object_get(socket, "servername") {
            Value::String(name) => name.as_str().to_string(),
            _ => "undefined".to_string(),
        };
        let port = match rt.object_get(socket, "remotePort") {
            Value::Number(port) => format!("{}", port as u64),
            _ => "undefined".to_string(),
        };
        let origins = rt.alloc_object(Object::new_array());
        rt.object_set(
            origins,
            "0".into(),
            sval(&format!("https://{servername}:{port}")),
        );
        rt.object_set(origins, "length".into(), Value::Number(1.0));
        rt.set_engine_sentinel(session, "__h2_secure_origin_set", Value::Object(origins));
        Ok(Value::Object(origins))
    });
    for (name, getter) in [("alpnProtocol", alpn_getter), ("originSet", origin_getter)] {
        rt.obj_mut(session).dict_mut().insert(
            PropertyKey::String(name.into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: true,
                configurable: true,
                getter: Some(Value::Object(getter)),
                setter: None,
            },
        );
    }
}

pub(crate) fn make_server_session(rt: &mut Runtime, stream_id: u64) -> ObjectRef {
    let session = new_object(rt);

    install_http2_session_state_projection(rt, session);
    rt.set_engine_sentinel(session, "__h2_next_stream_id", Value::Number(2.0));
    install_emitter(rt, session);

    if let Some(ee) = crate::net::ee_proto(rt) {
        let proto = h2_server_session_prototype(rt);
        let _ = rt.ordinary_set_prototype_of(proto, Some(ee));
        let _ = rt.ordinary_set_prototype_of(session, Some(proto));
    }
    rt.object_set(session, "closed".into(), Value::Boolean(false));
    rt.set_engine_sentinel(
        session,
        "__h2_server_session_stream_id",
        Value::Number(stream_id as f64),
    );

    rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(true));
    register_method(rt, session, "settings", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let wrapper = new_object(rt);
        rt.object_set(
            wrapper,
            "settings".into(),
            args.first().cloned().unwrap_or(Value::Undefined),
        );
        let settings = crate::node_stubs::http2_connect_settings(rt, Some(wrapper))?;
        let callback = match args.get(1) {
            None | Some(Value::Undefined) => Value::Undefined,
            Some(value) if rt.is_callable(value) => value.clone(),
            Some(other) => {
                let received = h2_fd_argument_description(rt, other);
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"callback\" argument must be of type function. {received}"),
                ));
            }
        };
        let located = H2C_CONNS.with(|connections| {
            connections
                .borrow()
                .iter()
                .enumerate()
                .find(|(_, slot)| slot.as_ref().is_some_and(|c| c.session == session))
                .map(|(index, slot)| {
                    let connection = slot.as_ref().unwrap();
                    (
                        index,
                        connection.server_obj,
                        connection.conn.pending_settings_acks(),
                    )
                })
        });
        let Some((conn_index, server_obj, pending)) = located else {
            return Ok(Value::Undefined);
        };
        let max = match rt.object_get(server_obj, "__h2_max_outstanding_settings") {
            Value::Number(limit) => limit as usize,
            _ => 10,
        };
        rt.object_set(session, "pendingSettingsAck".into(), Value::Boolean(true));
        if pending >= max {
            if !matches!(
                rt.object_get(session, "__h2_settings_overflow"),
                Value::Boolean(true)
            ) {
                rt.set_engine_sentinel(session, "__h2_settings_overflow", Value::Boolean(true));
                rt.enqueue_macrotask_rooted(
                    "http2.server.settings.overflow",
                    vec![session],
                    move |rt| {
                        let error = h2_coded_error(
                            rt,
                            "ERR_HTTP2_MAX_PENDING_SETTINGS_ACK",
                            "Maximum number of pending settings acknowledgements",
                        );
                        net_emit(rt, session, "error", vec![error]);
                        H2C_CONNS.with(|connections| {
                            if let Some(connection) = connections
                                .borrow_mut()
                                .get_mut(conn_index)
                                .and_then(|slot| slot.as_mut())
                            {
                                let frame = rusty_http2_codec::encode_goaway(0, 2, &[]);
                                let _ = h2c_write(connection.stream_id, &frame);
                            }
                        });
                        destroy_h2c_server_session(rt, session);
                        Ok(())
                    },
                );
            }
            return Ok(Value::Undefined);
        }
        let frame_settings: Vec<rusty_http2_codec::Setting> = settings
            .iter()
            .map(|(id, value)| rusty_http2_codec::Setting {
                id: *id,
                value: *value,
            })
            .collect();
        H2C_CONNS.with(|connections| {
            if let Some(connection) = connections
                .borrow_mut()
                .get_mut(conn_index)
                .and_then(|slot| slot.as_mut())
            {

                let mut frame = connection.conn.take_preface_settings().unwrap_or_default();
                frame.extend_from_slice(&connection.conn.send_settings(&frame_settings));
                let _ = h2c_write(connection.stream_id, &frame);
            }
        });
        let entry = new_object(rt);
        rt.object_set(entry, "callback".into(), callback);
        rt.object_set(entry, "start".into(), Value::Number(h2_now_ms()));
        let projected = new_object(rt);
        for (id, value) in &settings {
            if let Some(name) = crate::node_stubs::http2_setting_name(*id) {
                let value = if matches!(name, "enablePush" | "enableConnectProtocol") {
                    Value::Boolean(*value != 0)
                } else {
                    Value::Number(*value as f64)
                };
                rt.object_set(projected, name.into(), value);
            }
        }
        rt.object_set(entry, "settings".into(), Value::Object(projected));
        let queue = match rt.object_get(session, "__h2_settings_queue") {
            Value::Object(queue) => queue,
            _ => {
                let queue = rt.alloc_object(Object::new_array());
                rt.set_engine_sentinel(session, "__h2_settings_queue", Value::Object(queue));
                queue
            }
        };
        let index = rt.array_length(queue);
        rt.object_set(queue, index.to_string(), Value::Object(entry));
        rt.object_set(queue, "length".into(), Value::Number((index + 1) as f64));
        Ok(Value::Undefined)
    });
    register_method(rt, session, "altsvc", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Some(Value::String(alt)) = args.first() else {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"alt\" argument must be of type string",
            ));
        };
        let alt = alt.as_str();
        if !alt.is_ascii() || alt.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_CHAR",
                "Invalid character in alt",
            ));
        }
        let Some(origin_or_stream) = args.get(1) else {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"originOrStream\" argument must be a string, URL, origin object, or stream id",
            ));
        };
        let (stream_id, origin) = match origin_or_stream {
            Value::Number(number) => {
                if !number.is_finite() || *number <= 0.0 || *number >= 4_294_967_296.0 || number.fract() != 0.0 {
                    return Err(h2_range_error(
                        rt,
                        "ERR_OUT_OF_RANGE",
                        &format!("The value of \"originOrStream\" is out of range. It must be > 0 && < 4294967296. Received {number}"),
                    ));
                }
                (*number as u32, String::new())
            }
            Value::String(origin) => (0, altsvc_origin(origin.as_str()).ok_or_else(|| {
                h2_type_error(rt, "ERR_HTTP2_ALTSVC_INVALID_ORIGIN", "HTTP/2 ALTSVC frames require a valid origin")
            })?),
            Value::Object(object) => {
                let Some(origin) = altsvc_object_origin(rt, *object) else {
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        "The \"originOrStream\" argument must be a string, URL, origin object, or stream id",
                    ));
                };
                (0, altsvc_origin(&origin).ok_or_else(|| {
                    h2_type_error(rt, "ERR_HTTP2_ALTSVC_INVALID_ORIGIN", "HTTP/2 ALTSVC frames require a valid origin")
                })?)
            }
            _ => return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"originOrStream\" argument must be a string, URL, origin object, or stream id",
            )),
        };
        if 2 + origin.len() + alt.len() > 16_384 {
            return Err(h2_type_error(
                rt,
                "ERR_HTTP2_ALTSVC_LENGTH",
                "HTTP/2 ALTSVC frames are limited to 16382 bytes",
            ));
        }

        if stream_id != 0 {
            let exists = H2C_CONNS.with(|connections| {
                connections.borrow().iter().flatten().any(|connection| {
                    connection.session == session
                        && connection.live_streams.contains_key(&stream_id)
                })
            });
            if !exists {
                return Ok(Value::Object(session));
            }
        }
        let _ = write_h2c_altsvc(session, stream_id, origin.as_bytes(), alt.as_bytes());
        Ok(Value::Object(session))
    });
    for method in ["close", "destroy"] {
        register_method(rt, session, method, move |rt, args| {
            if let Value::Object(session) = rt.current_this() {

                let error = if method == "destroy" {
                    args.first()
                        .filter(|v| matches!(v, Value::Object(_)))
                        .cloned()
                } else {
                    None
                };
                if let Some(error) = error {
                    if matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                        return Ok(rt.current_this());
                    }
                    h2_cancel_server_pings(rt, session)?;

                    h2_server_session_goaway(session, 2);
                    rt.object_set(session, "closed".into(), Value::Boolean(true));
                    rt.object_set(session, "destroyed".into(), Value::Boolean(true));
                    if !destroy_h2c_server_session(rt, session) {
                        if let Value::Number(stream_id) =
                            rt.object_get(session, "__h2_server_session_stream_id")
                        {
                            h2c_close(stream_id as u64);
                        }
                    }
                    let mut roots = vec![session];
                    if let Value::Object(error_obj) = &error {
                        roots.push(*error_obj);
                    }
                    rt.enqueue_macrotask_rooted("http2.server.session.destroy", roots, move |rt| {
                        net_emit(rt, session, "error", vec![error]);
                        net_emit(rt, session, "close", Vec::new());
                        Ok(())
                    });
                    return Ok(rt.current_this());
                }

                if method == "close" && h2c_session_has_live_work(session) {
                    if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                        rt.object_set(session, "closed".into(), Value::Boolean(true));
                        rt.set_engine_sentinel(
                            session,
                            "__h2_graceful_close",
                            Value::Boolean(true),
                        );
                    }
                    return Ok(rt.current_this());
                }
                if !destroy_h2c_server_session(rt, session) {
                    if let Value::Number(stream_id) =
                        rt.object_get(session, "__h2_server_session_stream_id")
                    {
                        h2c_close(stream_id as u64);
                    }
                }
                h2_cancel_server_pings(rt, session)?;
                if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
                    rt.object_set(session, "closed".into(), Value::Boolean(true));
                    net_emit(rt, session, "close", Vec::new());
                }
            }
            Ok(rt.current_this())
        });
    }
    register_method(rt, session, "goaway", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(rt.object_get(session, "destroyed"), Value::Boolean(true))
            || matches!(rt.object_get(session, "closed"), Value::Boolean(true))
        {
            return Err(RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_INVALID_SESSION",
                "The session has been destroyed",
            )));
        }

        for (index, name) in [(0, "code"), (1, "lastStreamID")] {
            if let Some(value) = args.get(index) {
                if !matches!(value, Value::Undefined | Value::Number(_)) {
                    let received = h2_fd_argument_description(rt, value);
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        &format!("The \"{name}\" argument must be of type number. {received}"),
                    ));
                }
            }
        }
        if let Some(value) = args.get(2) {

            let is_view = match (value, rt.global_get("ArrayBuffer")) {
                (Value::Object(_), Value::Object(array_buffer)) => {
                    let is_view = rt.object_get(array_buffer, "isView");
                    matches!(
                        rt.call_function(is_view, Value::Object(array_buffer), vec![value.clone()]),
                        Ok(Value::Boolean(true))
                    )
                }
                _ => false,
            };
            if !matches!(value, Value::Undefined) && !is_view {
                let received = h2_fd_argument_description(rt, value);
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"opaqueData\" argument must be an instance of Buffer, TypedArray, or DataView. {received}"),
                ));
            }
        }
        let error_code = match args.first() {
            Some(Value::Number(code)) if code.is_finite() && *code >= 0.0 => *code as u32,
            _ => 0,
        };
        let requested_last_stream_id = match args.get(1) {
            Some(Value::Number(id)) if id.is_finite() && *id >= 0.0 => *id as u32,
            _ => 0,
        };
        let debug_data = args
            .get(2)
            .map(|value| crate::net::extract_bytes_pub(rt, value))
            .unwrap_or_default();
        H2C_CONNS.with(|connections| {
            let connections = connections.borrow();
            let Some(connection) = connections
                .iter()
                .flatten()
                .find(|connection| connection.session == session)
            else {
                return;
            };

            let last_stream_id = if requested_last_stream_id == 0 {
                connection.live_streams.keys().copied().max().unwrap_or(0)
            } else {
                requested_last_stream_id
            };
            let frame = rusty_http2_codec::encode_goaway(last_stream_id, error_code, &debug_data);
            let _ = h2c_write(connection.stream_id, &frame);
        });

        if error_code != 0
            && !matches!(
                rt.object_get(session, "__h2_goaway_teardown_scheduled"),
                Value::Boolean(true)
            )
        {
            rt.set_engine_sentinel(
                session,
                "__h2_goaway_teardown_scheduled",
                Value::Boolean(true),
            );
            rt.enqueue_macrotask_rooted("http2.server.session.goaway", vec![session], move |rt| {
                destroy_h2c_server_session(rt, session);
                Ok(())
            });
        }
        Ok(Value::Object(session))
    });
    for (name, unref) in [("ref", false), ("unref", true)] {
        register_method(rt, session, name, move |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                rt.set_engine_sentinel(this, "__h2_unref", Value::Boolean(unref));
            }
            Ok(rt.current_this())
        });
    }
    register_method(rt, session, "setTimeout", |rt, _args| Ok(rt.current_this()));

    register_method(rt, session, "ping", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        if let Some(callback) = args.iter().rev().find(|v| rt.is_callable(v)).cloned() {
            let queue = match rt.object_get(session, "__h2_server_pending_pings") {
                Value::Object(queue) => queue,
                _ => {
                    let queue = rt.alloc_object(Object::new_array());
                    rt.set_engine_sentinel(
                        session,
                        "__h2_server_pending_pings",
                        Value::Object(queue),
                    );
                    queue
                }
            };
            let len = rt.array_length(queue);
            rt.object_set(queue, len.to_string(), callback);
            rt.object_set(queue, "length".into(), Value::Number((len + 1) as f64));
        }
        Ok(Value::Boolean(true))
    });
    session
}

fn h2_server_session_goaway(session: ObjectRef, code: u32) {
    H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let Some(connection) = connections
            .iter_mut()
            .flatten()
            .find(|c| c.session == session)
        else {
            return;
        };
        let last_stream_id = connection.live_streams.keys().copied().max().unwrap_or(0);
        let mut frame = connection.conn.take_preface_settings().unwrap_or_default();
        frame.extend_from_slice(&rusty_http2_codec::encode_goaway(last_stream_id, code, &[]));
        let _ = h2c_write(connection.stream_id, &frame);
    });
}

fn h2_cancel_server_pings(rt: &mut Runtime, session: ObjectRef) -> Result<(), RuntimeError> {
    let Value::Object(queue) = rt.object_get(session, "__h2_server_pending_pings") else {
        return Ok(());
    };
    rt.set_engine_sentinel(session, "__h2_server_pending_pings", Value::Undefined);
    for i in 0..rt.array_length(queue) {
        let callback = rt.object_get(queue, &i.to_string());
        if rt.is_callable(&callback) {
            let error = h2_coded_error(rt, "ERR_HTTP2_PING_CANCEL", "HTTP2 ping cancelled");
            crate::host_callback::deliver_user_callback(
                rt,
                callback,
                Value::Object(session),
                vec![error],
                None,
            )?;
        }
    }
    Ok(())
}

pub(crate) fn install_h2_server_option_sentinels(
    rt: &mut Runtime,
    server: ObjectRef,
    options: Option<ObjectRef>,
) {
    if let Some(options) = options {
        rt.set_engine_sentinel(server, "__h2_server_options", Value::Object(options));
        if let Value::Object(settings) = rt.object_get(options, "settings") {
            if let Value::Number(max) = rt.object_get(settings, "maxConcurrentStreams") {
                rt.set_engine_sentinel(server, "__h2_max_concurrent_streams", Value::Number(max));
            }
        }
        if let Value::Number(pairs) = rt.object_get(options, "maxHeaderListPairs") {
            if pairs >= 0.0 {
                rt.set_engine_sentinel(server, "__h2_max_header_list_pairs", Value::Number(pairs));
            }
        }
        if let Value::Object(settings) = rt.object_get(options, "settings") {
            for name in ["maxHeaderListSize", "maxHeaderSize"] {
                if let Value::Number(size) = rt.object_get(settings, name) {
                    rt.set_engine_sentinel(
                        server,
                        "__h2_max_header_list_size",
                        Value::Number(size),
                    );
                }
            }
        }
        if let Value::Number(max) = rt.object_get(options, "maxSettings") {
            if max >= 1.0 {
                rt.set_engine_sentinel(server, "__h2_max_settings", Value::Number(max));
            }
        }
        if let Value::Number(limit) = rt.object_get(options, "maxOutstandingSettings") {
            if limit >= 1.0 {
                rt.set_engine_sentinel(
                    server,
                    "__h2_max_outstanding_settings",
                    Value::Number(limit),
                );
            }
        }
    }
}

pub fn make_http2_server(
    rt: &mut Runtime,
    options: Option<ObjectRef>,
    handler: Option<Value>,
) -> ObjectRef {
    let server = new_object(rt);
    rt.obj_mut(server)
        .set_own_internal("__http2_server__".into(), Value::Boolean(true));
    install_h2_server_option_sentinels(rt, server, options);

    if let Some(options) = options {
        for (option, slot) in [
            ("Http2ServerRequest", "__h2_request_class"),
            ("Http2ServerResponse", "__h2_response_class"),
        ] {
            if let Value::Object(class) = rt.object_get(options, option) {
                if rt.is_callable(&Value::Object(class)) {
                    rt.set_engine_sentinel(server, slot, Value::Object(class));
                }
            }
        }
    }
    rt.object_set(server, "timeout".into(), Value::Number(0.0));
    let allow_half_open = options.is_some_and(|options| {
        matches!(
            rt.object_get(options, "allowHalfOpen"),
            Value::Boolean(true)
        )
    });
    rt.obj_mut(server)
        .set_own("allowHalfOpen".into(), Value::Boolean(allow_half_open));
    let strict_field_whitespace_validation = !options.is_some_and(|options| {
        matches!(
            rt.object_get(options, "strictFieldWhitespaceValidation"),
            Value::Boolean(false)
        )
    });
    rt.set_engine_sentinel(
        server,
        "__h2_strict_field_whitespace_validation".into(),
        Value::Boolean(strict_field_whitespace_validation),
    );
    install_emitter(rt, server);

    let creation_realm = rt.current_realm;
    let adopt = make_callable_rooted(
        rt,
        "http2.server.connectionListener",
        vec![server],
        move |rt, args| {
            let Some(Value::Object(socket)) = args.first().cloned() else {
                return Ok(Value::Undefined);
            };
            if !matches!(rt.object_get(socket, "__h2_session"), Value::Undefined) {
                return Ok(Value::Undefined);
            }
            adopt_h2c_external_connection(rt, server, creation_realm, socket);
            Ok(Value::Undefined)
        },
    );
    let on = rt.object_get(server, "on");
    if rt.is_callable(&on) {
        let _ = rt.call_function(
            on,
            Value::Object(server),
            vec![sval("connection"), Value::Object(adopt)],
        );
    }
    if let Some(h) = handler {
        if rt.is_callable(&h) {

            let on = rt.object_get(server, "on");
            if rt.is_callable(&on) {
                let _ = rt.call_function(on, Value::Object(server), vec![sval("request"), h]);
            }
        }
    }
    register_method(rt, server, "listen", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let port = match args.first() {
            Some(Value::Number(n)) => *n as u16,
            _ => 0,
        };
        let cb = args.iter().rev().find(|v| rt.is_callable(v)).cloned();
        match rusty_sockets::listener_bind(&format!("0.0.0.0:{port}")) {
            Ok((lid, addr)) => {
                let _ = rusty_sockets::listener_set_nonblocking(lid, true);
                let realm = rt.current_realm;
                H2_SERVERS.with(|v| {
                    v.borrow_mut().push(Some(H2Server {
                        listener: lid,
                        server_obj: this,
                        realm,
                    }))
                });
                rt.set_engine_sentinel(this, "__h2_listener".into(), Value::Number(lid as f64));
                rt.set_engine_sentinel(this, "__h2_bound_addr".into(), sval(&addr));
                rt.object_set(this, "listening".into(), Value::Boolean(true));

                let mut roots = vec![this];
                if let Some(Value::Object(callback)) = &cb {
                    roots.push(*callback);
                }
                rt.enqueue_microtask_rooted("http2.server.listening", roots, move |rt| {
                    net_emit(rt, this, "listening", Vec::new());
                    if let Some(callback) = cb {
                        if rt.is_callable(&callback) {
                            rt.call_function(callback, Value::Object(this), Vec::new())?;
                        }
                    }
                    Ok(())
                });
            }
            Err(e) => {
                net_emit(rt, this, "error", vec![sval(&format!("listen: {e:?}"))]);
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, server, "address", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Null),
        };
        let Value::String(addr) = rt.object_get(this, "__h2_bound_addr") else {
            return Ok(Value::Null);
        };
        let (host, port) = addr.as_str().rsplit_once(':').unwrap_or(("0.0.0.0", "0"));
        let result = new_object(rt);
        rt.object_set(
            result,
            "address".into(),
            sval(host.trim_matches(['[', ']'])),
        );
        rt.object_set(
            result,
            "port".into(),
            Value::Number(port.parse::<f64>().unwrap_or(0.0)),
        );
        rt.object_set(result, "family".into(), sval("IPv4"));
        Ok(Value::Object(result))
    });
    register_method(rt, server, "close", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        rt.set_engine_sentinel(this, "__h2_server_closed", Value::Boolean(true));
        if let Value::Number(lid) = rt.object_get(this, "__h2_listener") {
            H2_SERVERS.with(|v| {
                for s in v.borrow_mut().iter_mut() {
                    if s.as_ref().is_some_and(|x| x.listener == lid as u64) {
                        *s = None;
                    }
                }
            });
            let _ = rusty_sockets::handle_close(lid as u64);
        }

        let pending_conn_indices: std::collections::HashSet<usize> =
            PENDING_H2_RESPONSES.with(|responses| {
                responses
                    .borrow()
                    .iter()
                    .map(|response| response.conn_index)
                    .collect()
            });
        H2C_CONNS.with(|v| {
            for (index, slot) in v.borrow_mut().iter_mut().enumerate() {
                if !pending_conn_indices.contains(&index)
                    && slot.as_ref().is_some_and(|conn| {
                        conn.server_obj == this
                            && conn.live_streams.is_empty()
                            && !conn.conn.has_pending_send()
                    })
                {
                    if let Some(conn) = slot.take() {
                        h2c_close(conn.stream_id);
                    }
                }
            }
        });
        net_emit(rt, this, "close", Vec::new());
        if let Some(callback) = args.iter().rev().find(|value| rt.is_callable(value)) {
            let _ = rt.call_function(callback.clone(), Value::Object(this), Vec::new());
        }
        Ok(rt.current_this())
    });

    let async_dispose = make_callable(rt, "[Symbol.asyncDispose]", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(server) => server,
            _ => return Ok(Value::Undefined),
        };
        let promise = rusty_js_runtime::promise::new_promise(rt);
        let done = make_callable(rt, "http2.server.asyncDispose.done", move |rt, _args| {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
            Ok(Value::Undefined)
        });
        let close = rt.object_get(this, "close");
        if rt.is_callable(&close) {
            rt.call_function(close, Value::Object(this), vec![Value::Object(done)])?;
        } else {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        }
        Ok(Value::Object(promise))
    });
    rt.object_set(
        server,
        "@@asyncDispose".into(),
        Value::Object(async_dispose),
    );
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
    for (name, unref) in [("ref", false), ("unref", true)] {
        register_method(rt, server, name, move |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                rt.set_engine_sentinel(this, "__h2_unref", Value::Boolean(unref));
            }
            Ok(rt.current_this())
        });
    }
    register_method(rt, server, "setTimeout", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(Value::Undefined),
        };
        if let Some(Value::Number(timeout)) = args.first() {
            rt.object_set(this, "timeout".into(), Value::Number(*timeout));
        }
        if let Some(callback) = args.get(1) {
            if !matches!(callback, Value::Undefined) && !rt.is_callable(callback) {
                return Err(h2_type_error(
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
                        vec![sval("timeout"), callback.clone()],
                    );
                }
            }
        }
        refresh_h2c_server_timeouts(rt);
        Ok(Value::Object(this))
    });
    server
}

fn install_http2_stream_inspect(rt: &mut Runtime, stream: ObjectRef) {
    let inspect_symbol = match rt.symbol_for_via(&[Value::String(Rc::new(
        rusty_js_runtime::value::JsString::from("nodejs.util.inspect.custom"),
    ))]) {
        Ok(Value::Symbol(symbol)) => symbol,
        _ => return,
    };
    let inspect = make_callable(rt, "Http2StreamInspect", |rt, args| {
        let Value::Object(stream) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let inspect_fn = args.get(2).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&inspect_fn) {
            return Ok(Value::Undefined);
        }
        let options = args.get(1).cloned().unwrap_or(Value::Undefined);
        let projection = new_object(rt);
        for (name, source) in [
            ("id", "id"),
            ("closed", "closed"),
            ("destroyed", "destroyed"),
            ("state", "state"),
            ("readableState", "_readableState"),
            ("writableState", "_writableState"),
        ] {

            let value = match rt.spec_get(&Value::Object(stream), source)? {
                Value::Undefined if name.ends_with("State") => Value::Object(new_object(rt)),
                value => value,
            };
            rt.object_set(projection, name.into(), value);
        }
        let Value::String(rendered) = rt.call_function(
            inspect_fn,
            Value::Undefined,
            vec![Value::Object(projection), options],
        )?
        else {
            return Ok(Value::Undefined);
        };
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(format!("Http2Stream {}", rendered.as_str())),
        )))
    });
    rt.obj_mut(stream).dict_mut().insert(
        PropertyKey::Symbol(inspect_symbol),
        PropertyDescriptor {
            value: Value::Object(inspect),
            writable: true,
            enumerable: false,
            configurable: true,
            getter: None,
            setter: None,
        },
    );
}

fn h2_adopt_compat_class(
    rt: &mut Runtime,
    object: ObjectRef,
    class_name: &str,
    custom: Option<ObjectRef>,
) {
    let Value::Object(http2) = rt.global_get("http2") else {
        return;
    };
    let Value::Object(class) = rt.object_get(http2, class_name) else {
        return;
    };
    let Value::Object(class_proto) = rt.object_get(class, "prototype") else {
        return;
    };
    if !matches!(
        rt.object_get(class_proto, "__h2_compat_chain_wired"),
        Value::Boolean(true)
    ) {
        if let Some(host_proto) = rt.obj(object).proto {
            if host_proto != class_proto {
                rt.set_object_prototype_internal(class_proto, Some(host_proto));
            }
        }
        rt.set_engine_sentinel(class_proto, "__h2_compat_chain_wired", Value::Boolean(true));
    }
    let target = custom
        .and_then(|custom| match rt.object_get(custom, "prototype") {
            Value::Object(proto) => Some(proto),
            _ => None,
        })
        .unwrap_or(class_proto);
    rt.set_object_prototype_internal(object, Some(target));
}

fn install_h2_compat_status_message(rt: &mut Runtime, stream: ObjectRef) {
    fn warn(rt: &mut Runtime) {
        let Value::Object(global) = rt.global_get("globalThis") else {
            return;
        };
        if matches!(
            rt.object_get(global, "__cruft_h2_status_message_warned"),
            Value::Boolean(true)
        ) {
            return;
        }
        rt.object_set(
            global,
            "__cruft_h2_status_message_warned".into(),
            Value::Boolean(true),
        );
        let Value::Object(process) = rt.global_get("process") else {
            return;
        };
        let emit_warning = rt.object_get(process, "emitWarning");
        if rt.is_callable(&emit_warning) {
            let _ = rt.call_function(
                emit_warning,
                Value::Object(process),
                vec![
                    sval("Status message is not supported by HTTP/2 (RFC7540 8.1.2.4)"),
                    sval("UnsupportedWarning"),
                ],
            );
        }
    }
    let getter = make_callable(rt, "get statusMessage", |rt, _args| {
        warn(rt);
        Ok(sval(""))
    });
    let setter = make_callable(rt, "set statusMessage", |rt, _args| {
        warn(rt);
        Ok(Value::Undefined)
    });
    rt.obj_mut(stream).dict_mut().insert(
        PropertyKey::String("statusMessage".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: false,
            configurable: true,
            getter: Some(Value::Object(getter)),
            setter: Some(Value::Object(setter)),
        },
    );
}

pub(crate) fn make_server_stream(rt: &mut Runtime) -> ObjectRef {
    let stream = new_object(rt);
    rt.object_set(stream, "aborted".into(), Value::Boolean(false));
    install_http2_stream_inspect(rt, stream);
    install_h2_compat_status_message(rt, stream);
    install_http2_stream_state_projection(rt, stream);
    crate::http::install_compat_response_surface(rt, stream);
    rt.object_set(
        stream,
        "__cruft_http2_compat_response".into(),
        Value::Boolean(true),
    );

    crate::net::copy_emitter_methods_own(rt, stream);

    register_method(rt, stream, "addTrailers", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Some(Value::Object(headers)) = args.first().cloned() else {
            return Err(RuntimeError::TypeError(
                "Cannot convert undefined or null to object".into(),
            ));
        };
        let set_trailer = rt.object_get(this, "setTrailer");
        if !rt.is_callable(&set_trailer) {
            return Ok(Value::Undefined);
        }
        for name in rt.ordinary_own_enumerable_string_keys(headers) {
            let value = rt.object_get(headers, &name);
            rt.call_function(
                set_trailer.clone(),
                Value::Object(this),
                vec![sval(&name), value],
            )?;
        }
        Ok(Value::Undefined)
    });

    for side in ["readable", "writable"] {
        if matches!(rt.object_get(stream, side), Value::Undefined) {
            rt.object_set(stream, side.into(), Value::Boolean(true));
        }
    }

    for (name, value) in [
        ("writableHighWaterMark", Value::Number(65_536.0)),
        ("readableHighWaterMark", Value::Number(65_536.0)),
        ("writableObjectMode", Value::Boolean(false)),
        ("readableObjectMode", Value::Boolean(false)),
        ("writableNeedDrain", Value::Boolean(false)),
    ] {
        rt.object_set(stream, name.into(), value);
    }
    let writable_state = new_object(rt);
    rt.object_set(
        writable_state,
        "highWaterMark".into(),
        Value::Number(65_536.0),
    );
    rt.object_set(writable_state, "length".into(), Value::Number(0.0));
    rt.object_set(
        stream,
        "_writableState".into(),
        Value::Object(writable_state),
    );
    register_method(rt, stream, "respond", |rt, args| {
        if let Value::Object(this) = rt.current_this() {

            if matches!(
                rt.object_get(this, "__h2_session_destroyed"),
                Value::Boolean(true)
            ) {
                return Err(h2_error(
                    rt,
                    "ERR_HTTP2_INVALID_STREAM",
                    "The stream has been destroyed",
                ));
            }

            let header_arg = match args.first() {
                Some(Value::Object(headers)) => Some(*headers),
                _ => None,
            };
            let pairs = h2_header_pairs(rt, header_arg);
            let strict = !h2_stream_server_lax_single_value(rt, this);
            h2_check_single_value(rt, &pairs, strict)?;

            let mut status_value: Option<Value> = None;
            for (name, value) in &pairs {
                if name.starts_with(':') && name != ":status" {
                    return Err(h2_type_error(
                        rt,
                        "ERR_HTTP2_INVALID_PSEUDOHEADER",
                        &format!("\"{name}\" is an invalid pseudoheader or is used incorrectly"),
                    ));
                }
                if name == ":status" {
                    status_value = Some(sval(value));
                }
            }
            if let Some(headers) = header_arg {
                if let Value::Number(status) = rt.object_get(headers, ":status") {
                    status_value = Some(Value::Number(status));
                }
            }
            if let Some(status) = status_value.as_ref() {
                let numeric = match status {
                    Value::Number(status) => *status,
                    Value::String(text) => text.as_str().parse::<f64>().unwrap_or(f64::NAN),
                    _ => f64::NAN,
                };
                if !(100.0..=599.0).contains(&numeric) || numeric.fract() != 0.0 {
                    return Err(h2_range_error(
                        rt,
                        "ERR_HTTP2_STATUS_INVALID",
                        &format!("Invalid status code: {numeric}"),
                    ));
                }
                rt.set_engine_sentinel(this, "__cruft_http2_status_code", Value::Number(numeric));
            }
            rt.set_engine_sentinel(this, "__h2_response_initiated", Value::Boolean(true));
            if let Some(headers) = header_arg {
                if is_js_array_object(rt, headers) {
                    rt.set_engine_sentinel(this, "__resp_h_raw", Value::Object(headers));
                } else {
                    rt.object_set(this, "__resp_h".into(), Value::Object(headers));
                }
            }

            let sent = new_object(rt);
            rt.set_object_prototype_internal(sent, None);
            rt.object_set(
                sent,
                ":status".into(),
                status_value.clone().unwrap_or(Value::Number(200.0)),
            );

            let raw_input = header_arg.is_some_and(|headers| is_js_array_object(rt, headers));
            if !raw_input {
                if let Some(headers) = header_arg {
                    for name in rt.ordinary_own_enumerable_string_keys(headers) {
                        if !name.starts_with(':') {
                            let value = rt.object_get(headers, &name);
                            rt.object_set(sent, name, value);
                        }
                    }
                }
            }
            for (name, value) in pairs
                .iter()
                .filter(|(name, _)| raw_input && !name.starts_with(':'))
            {
                if rt.obj(sent).has_own_str(name) {
                    let values = match rt.object_get(sent, name) {
                        Value::Object(values) => values,
                        other => {
                            let values = rt.alloc_object(Object::new_array());
                            rt.object_set(values, "0".into(), other);
                            rt.object_set(values, "length".into(), Value::Number(1.0));
                            rt.object_set(sent, name.clone(), Value::Object(values));
                            values
                        }
                    };
                    let index = rt.array_length(values);
                    rt.object_set(values, index.to_string(), sval(value));
                    rt.object_set(values, "length".into(), Value::Number((index + 1) as f64));
                } else {
                    rt.object_set(sent, name.clone(), sval(value));
                }
            }
            if !matches!(rt.object_get(this, "sendDate"), Value::Boolean(false))
                && !pairs
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("date"))
            {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                rt.object_set(
                    sent,
                    "date".into(),
                    sval(&crate::http::format_http_date_pub(now)),
                );
            }
            let sensitive = h2_caller_sensitive(rt, header_arg);
            if !sensitive.is_empty() {
                h2_set_sensitive_headers(rt, sent, &sensitive);
                if let (Value::Number(conn_index), Value::Number(stream_id)) = (
                    rt.object_get(this, "__h2_conn_index"),
                    rt.object_get(this, "__h2_stream_id"),
                ) {
                    H2C_CONNS.with(|connections| {
                        if let Some(connection) = connections
                            .borrow_mut()
                            .get_mut(conn_index as usize)
                            .and_then(|slot| slot.as_mut())
                        {
                            connection
                                .conn
                                .set_stream_sensitive(stream_id as u32, sensitive);
                        }
                    });
                }
            }
            rt.object_set(this, "sentHeaders".into(), Value::Object(sent));
            if matches!(
                args.get(1),
                Some(Value::Object(options))
                    if matches!(rt.object_get(*options, "waitForTrailers"), Value::Boolean(true))
            ) {
                rt.set_engine_sentinel(this, "__h2_wait_for_trailers", Value::Boolean(true));
            }
            let mut end_stream = matches!(
                args.get(1),
                Some(Value::Object(options))
                    if matches!(rt.object_get(*options, "endStream"), Value::Boolean(true))
            );
            end_stream |= matches!(
                rt.object_get(this, "__cruft_http2_status_code"),
                Value::Number(status) if matches!(status as u16, 204 | 205 | 304)
            ) && status_value.is_some();
            if end_stream {
                rt.object_set(this, "__resp_ended".into(), Value::Boolean(true));
                rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
                rt.object_set(this, "writableFinished".into(), Value::Boolean(true));
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                rt.object_set(this, "finished".into(), Value::Boolean(true));
                rt.object_set(this, "headersSent".into(), Value::Boolean(true));
                if let Value::Object(state) = rt.object_get(this, "_writableState") {
                    rt.object_set(state, "ended".into(), Value::Boolean(true));
                    rt.object_set(state, "finished".into(), Value::Boolean(true));
                }
                net_emit_result(rt, this, "finish", Vec::new())?;
            }
        }
        Ok(rt.current_this())
    });

    for name in ["pause", "resume"] {
        register_method(rt, stream, name, move |rt, args| {
            let Value::Object(this) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            rt.set_engine_sentinel(
                this,
                "__h2_stream_readable_paused",
                Value::Boolean(name == "pause"),
            );
            if let Value::Object(request) = rt.object_get(this, "__h2_compat_request") {
                let method = rt.object_get(request, name);
                if rt.is_callable(&method) {
                    rt.call_function(method, Value::Object(request), args.to_vec())?;
                }
            }
            Ok(Value::Object(this))
        });
    }

    register_method(rt, stream, "pipe", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if let Value::Object(request) = rt.object_get(this, "__h2_compat_request") {
            let pipe = rt.object_get(request, "pipe");
            if rt.is_callable(&pipe) {
                return rt.call_function(pipe, Value::Object(request), args.to_vec());
            }
        }
        Ok(args.first().cloned().unwrap_or(Value::Undefined))
    });
    register_method(rt, stream, "isPaused", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        Ok(Value::Boolean(matches!(
            rt.object_get(this, "__h2_stream_readable_paused"),
            Value::Boolean(true)
        )))
    });

    rt.object_set(stream, "writableCorked".into(), Value::Number(0.0));
    rt.object_set(stream, "writableLength".into(), Value::Number(0.0));
    for (name, delta) in [("cork", 1.0f64), ("uncork", -1.0f64)] {
        register_method(rt, stream, name, move |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                let depth = match rt.object_get(this, "writableCorked") {
                    Value::Number(depth) => depth,
                    _ => 0.0,
                };
                rt.object_set(
                    this,
                    "writableCorked".into(),
                    Value::Number((depth + delta).max(0.0)),
                );
            }
            Ok(Value::Undefined)
        });
    }

    register_method(rt, stream, "priority", |rt, _args| {
        crate::process::emit_deprecation_warning_once(
            rt,
            "__cruft_http2_stream_priority_dep0194",
            "http2Stream.priority is longer supported after priority signalling was deprecated in RFC 9113",
            "DEP0194",
        );
        if let Value::Object(this) = rt.current_this() {
            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                return Err(h2_error(
                    rt,
                    "ERR_HTTP2_INVALID_STREAM",
                    "The stream has been destroyed",
                ));
            }
        }
        Ok(rt.current_this())
    });

    register_method(rt, stream, "createPushResponse", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&callback) {
            let received = h2_fd_argument_description(rt, &callback);
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"callback\" argument must be of type function. {received}"),
            ));
        }
        let Value::Object(callback_object) = callback.clone() else {
            return Ok(Value::Undefined);
        };
        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true))
            || matches!(
                rt.object_get(this, "__h2_stream_closed"),
                Value::Boolean(true)
            )
            || matches!(
                rt.object_get(this, "__h2_server_stream_terminal"),
                Value::Boolean(true)
            )
        {
            let error = h2_coded_error(
                rt,
                "ERR_HTTP2_INVALID_STREAM",
                "The stream has been destroyed",
            );
            let mut roots = vec![this, callback_object];
            if let Value::Object(error) = &error {
                roots.push(*error);
            }
            rt.enqueue_microtask_rooted(
                "http2.compat.createPushResponse.invalid",
                roots,
                move |rt| {
                    let _ = rt.call_function(
                        Value::Object(callback_object),
                        Value::Undefined,
                        vec![error],
                    );
                    Ok(())
                },
            );
            return Ok(Value::Undefined);
        }
        let headers = args.first().cloned().unwrap_or(Value::Undefined);
        let on_push = make_callable_rooted(
            rt,
            "http2.compat.createPushResponse.onPush",
            vec![callback_object],
            move |rt, args| {
                let error = args.first().cloned().unwrap_or(Value::Undefined);
                if !matches!(error, Value::Undefined | Value::Null) {
                    return rt.call_function(
                        Value::Object(callback_object),
                        Value::Undefined,
                        vec![error],
                    );
                }
                let push = args.get(1).cloned().unwrap_or(Value::Undefined);
                if let Value::Object(push_stream) = &push {
                    rt.object_set(*push_stream, "stream".into(), push.clone());
                }
                rt.call_function(
                    Value::Object(callback_object),
                    Value::Undefined,
                    vec![Value::Null, push],
                )
            },
        );
        let push_stream = rt.object_get(this, "pushStream");
        if rt.is_callable(&push_stream) {
            rt.call_function(
                push_stream,
                Value::Object(this),
                vec![headers, Value::Object(on_push)],
            )?;
        }
        Ok(Value::Undefined)
    });

    let sent_info_headers = rt.alloc_object(Object::new_array());
    rt.object_set(
        stream,
        "sentInfoHeaders".into(),
        Value::Object(sent_info_headers),
    );
    register_method(rt, stream, "additionalHeaders", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true))
            || matches!(
                rt.object_get(this, "__h2_session_destroyed"),
                Value::Boolean(true)
            )
        {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_INVALID_STREAM",
                "The stream has been destroyed",
            ));
        }
        if matches!(
            rt.object_get(this, "__h2_response_initiated"),
            Value::Boolean(true)
        ) || matches!(rt.object_get(this, "headersSent"), Value::Boolean(true))
        {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_HEADERS_AFTER_RESPOND",
                "Cannot specify additional headers after response initiated",
            ));
        }
        let Some(Value::Object(headers)) = args.first().cloned() else {
            return Ok(Value::Undefined);
        };

        let raw_status = rt.object_get(headers, ":status");
        let status = if matches!(raw_status, Value::Undefined | Value::Null) {
            None
        } else {
            let number = match &raw_status {
                Value::Number(value) => *value,
                Value::Boolean(value) => f64::from(u8::from(*value)),
                Value::String(text) => {
                    let text = text.as_str().trim();
                    if text.is_empty() {
                        0.0
                    } else {
                        text.parse::<f64>().unwrap_or(f64::NAN)
                    }
                }
                _ => f64::NAN,
            };

            let status = if number.is_finite() {
                number.trunc() as i64 as i32
            } else {
                0
            };
            if status == 101 {
                return Err(h2_error(
                    rt,
                    "ERR_HTTP2_STATUS_101",
                    "HTTP status code 101 (Switching Protocols) is forbidden in HTTP/2",
                ));
            }
            if !(100..200).contains(&status) {
                return Err(h2_range_error(
                    rt,
                    "ERR_HTTP2_INVALID_INFO_STATUS",
                    &format!("Invalid informational status code: {status}"),
                ));
            }
            Some(f64::from(status))
        };
        for name in rt.ordinary_own_enumerable_string_keys(headers) {
            if name.starts_with(':') && name != ":status" {
                return Err(h2_type_error(
                    rt,
                    "ERR_HTTP2_INVALID_PSEUDOHEADER",
                    &format!("\"{name}\" is an invalid pseudoheader or is used incorrectly"),
                ));
            }
        }

        let Some(status) = status else {
            return Ok(Value::Undefined);
        };
        let fields = new_object(rt);
        let mut sent = vec![(":status".to_string(), Value::Number(status))];
        for name in rt.ordinary_own_enumerable_string_keys(headers) {
            if name.starts_with(':') {
                continue;
            }
            let value = rt.object_get(headers, &name);
            rt.object_set(fields, name.clone(), value.clone());
            sent.push((name, value));
        }
        let entry = new_object(rt);
        rt.object_set(entry, "status".into(), Value::Number(status));
        rt.object_set(entry, "headers".into(), Value::Object(fields));
        let entries = match rt.object_get(this, "__cruft_http_informationals") {
            Value::Object(entries) => entries,
            _ => {
                let entries = rt.alloc_object(Object::new_array());
                rt.set_engine_sentinel(this, "__cruft_http_informationals", Value::Object(entries));
                entries
            }
        };
        let index = rt.array_length(entries);
        rt.object_set(entries, index.to_string(), Value::Object(entry));
        rt.object_set(entries, "length".into(), Value::Number((index + 1) as f64));
        let record = h2_sent_headers_record(rt, &sent);
        if let Value::Object(info) = rt.object_get(this, "sentInfoHeaders") {
            let index = rt.array_length(info);
            rt.object_set(info, index.to_string(), Value::Object(record));
            rt.object_set(info, "length".into(), Value::Number((index + 1) as f64));
        }
        Ok(Value::Undefined)
    });

    register_method(rt, stream, "sendTrailers", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(this, "__h2_trailers_sent"),
            Value::Boolean(true)
        ) {
            return Err(RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_TRAILERS_ALREADY_SENT",
                "Trailing headers have already been sent",
            )));
        }
        if !matches!(
            rt.object_get(this, "__h2_trailers_ready"),
            Value::Boolean(true)
        ) {
            return Err(RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_TRAILERS_NOT_READY",
                "Trailing headers cannot be sent until after the wantTrailers event is emitted",
            )));
        }

        if let Some(Value::Object(trailers)) = args.first() {
            for name in rt.ordinary_own_enumerable_string_keys(*trailers) {
                if name.starts_with(':') {
                    return Err(h2_type_error(
                        rt,
                        "ERR_HTTP2_INVALID_PSEUDOHEADER",
                        &format!("\"{name}\" is an invalid pseudoheader or is used incorrectly"),
                    ));
                }
            }
        }
        rt.set_engine_sentinel(this, "__h2_trailers_sent", Value::Boolean(true));
        let trailers = args.first().cloned().unwrap_or(Value::Undefined);
        if let Value::Object(fields) = &trailers {
            let mut sent = Vec::new();
            for name in rt.ordinary_own_enumerable_string_keys(*fields) {
                let value = rt.object_get(*fields, &name);
                sent.push((name, value));
            }
            let sent = h2_sent_headers_record(rt, &sent);
            rt.object_set(this, "sentTrailers".into(), Value::Object(sent));
        }
        rt.set_engine_sentinel(this, "__h2_sent_trailers", trailers);
        Ok(Value::Undefined)
    });
    register_method(rt, stream, "respondWithFile", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Undefined),
        };
        let path = match args.first() {
            Some(Value::String(path)) => path.as_str().to_string(),
            _ => {
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"path\" argument must be of type string",
                ));
            }
        };
        let headers = match args.get(1) {
            Some(Value::Object(headers)) => *headers,
            _ => new_object(rt),
        };
        let options = match args.get(2) {
            Some(Value::Object(options)) => Some(*options),
            _ => None,
        };

        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true))
            || matches!(
                rt.object_get(this, "__h2_stream_closed"),
                Value::Boolean(true)
            )
        {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_INVALID_STREAM",
                "The stream has been destroyed",
            ));
        }
        if matches!(
            rt.object_get(this, "__h2_response_initiated"),
            Value::Boolean(true)
        ) {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_HEADERS_SENT",
                "Response has already been initiated.",
            ));
        }
        if let Some(options) = options {
            for (option, expected) in [
                ("offset", "number"),
                ("length", "number"),
                ("statCheck", "function"),
            ] {
                let value = rt.object_get(options, option);
                let admitted = match (&value, expected) {
                    (Value::Undefined, _) => true,
                    (Value::Number(_), "number") => true,
                    (_, "function") => rt.is_callable(&value),
                    _ => false,
                };
                if !admitted {
                    let received = h2_inspect(rt, &value);
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        &format!("The property 'options.{option}' is invalid. Received {received}"),
                    ));
                }
            }
        }
        let forbidden_status = match rt.object_get(headers, ":status") {
            Value::Number(status) if matches!(status as u16, 204 | 205 | 304) => {
                Some(status as u16)
            }
            _ => None,
        };
        if let Some(status) = forbidden_status {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_PAYLOAD_FORBIDDEN",
                &format!("Responses with {status} status must not have a payload"),
            ));
        }
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => metadata,
            Ok(_) => {
                let error = h2_coded_error(rt, "ERR_HTTP2_SEND_FILE", "Directories cannot be sent");
                if let Some(options) = options {
                    let on_error = rt.object_get(options, "onError");
                    if rt.is_callable(&on_error) {
                        let _ = rt.call_function(on_error, Value::Object(options), vec![error]);
                        return Ok(Value::Object(this));
                    }
                }
                return Err(RuntimeError::Thrown(error));
            }
            Err(error) => {
                let message = if error.kind() == std::io::ErrorKind::NotFound {
                    format!("ENOENT: no such file or directory, open '{path}'")
                } else {
                    format!("{}", error)
                };
                let error = h2_coded_error(rt, "ENOENT", &message);
                if let Some(options) = options {
                    let on_error = rt.object_get(options, "onError");
                    if rt.is_callable(&on_error) {
                        let _ = rt.call_function(on_error, Value::Object(options), vec![error]);
                        return Ok(Value::Object(this));
                    }
                }

                let destroy = rt.object_get(this, "destroy");
                if rt.is_callable(&destroy) {
                    rt.call_function(destroy, Value::Object(this), vec![error])?;
                    return Ok(Value::Object(this));
                }
                return Err(RuntimeError::Thrown(error));
            }
        };
        if let Some(options) = options {
            let stat_check = rt.object_get(options, "statCheck");
            if rt.is_callable(&stat_check) {
                let stat = crate::fs::stat_object(rt, &metadata);
                let admitted = rt.call_function(
                    stat_check,
                    Value::Object(options),
                    vec![
                        Value::Object(stat),
                        Value::Object(headers),
                        Value::Object(options),
                    ],
                )?;
                if matches!(admitted, Value::Boolean(false)) {
                    return Ok(Value::Object(this));
                }
            }
        }
        let bytes = std::fs::read(&path).map_err(|error| {
            RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_SEND_FILE",
                &error.to_string(),
            ))
        })?;
        let offset = options
            .and_then(|options| match rt.object_get(options, "offset") {
                Value::Number(offset) if offset.is_finite() && offset >= 0.0 => {
                    Some(offset as usize)
                }
                _ => None,
            })
            .unwrap_or(0)
            .min(bytes.len());
        let end = options
            .and_then(|options| match rt.object_get(options, "length") {
                Value::Number(length) if length.is_finite() && length >= 0.0 => {
                    Some(offset.saturating_add(length as usize).min(bytes.len()))
                }
                _ => None,
            })
            .unwrap_or(bytes.len());
        let body: String = bytes[offset..end]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        rt.object_set(this, "__resp_h".into(), Value::Object(headers));
        rt.object_set(this, "__resp_body".into(), sval(&body));
        let end_method = rt.object_get(this, "end");
        if rt.is_callable(&end_method) {
            rt.call_function(end_method, Value::Object(this), Vec::new())?;
        }
        Ok(Value::Object(this))
    });
    register_method(rt, stream, "respondWithFD", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Undefined),
        };
        if matches!(rt.object_get(this, "__h2_destroyed"), Value::Boolean(true)) {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_INVALID_STREAM",
                "The stream has been destroyed",
            ));
        }
        if matches!(
            rt.object_get(this, "__h2_response_initiated"),
            Value::Boolean(true)
        ) {
            return Err(h2_error(
                rt,
                "ERR_HTTP2_HEADERS_SENT",
                "Response has already been initiated.",
            ));
        }
        let fd = match args.first() {
            Some(Value::Number(fd)) => *fd as i32,
            Some(Value::Object(handle)) => match rt.object_get(*handle, "__cruft_fd") {
                Value::Number(fd) => fd as i32,
                _ => {
                    let value = args.first().expect("respondWithFD argument disappeared");
                    let received = h2_fd_argument_description(rt, value);
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        &format!(
                            "The \"fd\" argument must be of type number or an instance of FileHandle. {}",
                            received
                        ),
                    ));
                }
            },
            Some(value) => {
                let received = h2_fd_argument_description(rt, value);
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"fd\" argument must be of type number or an instance of FileHandle. {}",
                        received
                    ),
                ));
            }
            None => {
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"fd\" argument must be of type number or an instance of FileHandle. Received undefined",
                ));
            }
        };
        let Some(file) = rt.node_fs_fd_get(fd) else {
            rt.set_engine_sentinel(this, "__h2_destroyed", Value::Boolean(true));
            rt.set_engine_sentinel(this, "__h2_destroy_error", Value::Boolean(true));
            set_stream_destroyed(rt, this, Value::Boolean(true));
            let _ = commit_server_stream_reset(rt, this, rusty_http2_codec::ERR_INTERNAL_ERROR);
            let error = h2_coded_error(
                rt,
                "ERR_HTTP2_STREAM_ERROR",
                "Stream closed with error code NGHTTP2_INTERNAL_ERROR",
            );
            rt.enqueue_microtask_rooted("http2.respondWithFD.invalid", vec![this], move |rt| {
                net_emit(rt, this, "error", vec![error]);
                Ok(())
            });
            return Ok(Value::Object(this));
        };
        let headers = match args.get(1) {
            Some(Value::Object(headers)) => *headers,
            _ => new_object(rt),
        };
        let options = match args.get(2) {
            Some(Value::Object(options)) => Some(*options),
            _ => None,
        };
        if let Some(options) = options {
            for property in ["offset", "length"] {
                let value = rt.object_get(options, property);
                if !matches!(value, Value::Undefined | Value::Number(_)) {
                    let received = h2_inspect(rt, &value);
                    return Err(h2_type_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        &format!(
                            "The property 'options.{property}' is invalid. Received {}",
                            received
                        ),
                    ));
                }
            }
            let stat_check = rt.object_get(options, "statCheck");
            if !matches!(stat_check, Value::Undefined) && !rt.is_callable(&stat_check) {
                let received = h2_inspect(rt, &stat_check);
                return Err(h2_type_error(
                    rt,
                    "ERR_INVALID_ARG_VALUE",
                    &format!(
                        "The property 'options.statCheck' is invalid. Received {}",
                        received
                    ),
                ));
            }
        }
        if let Value::Object(headers) = args.get(1).cloned().unwrap_or(Value::Undefined) {
            if let Value::Number(status) = rt.object_get(headers, ":status") {
                let status = status as u16;
                if matches!(status, 204 | 205 | 304) {
                    return Err(h2_error(
                        rt,
                        "ERR_HTTP2_PAYLOAD_FORBIDDEN",
                        &format!("Responses with {status} status must not have a payload"),
                    ));
                }
            }
        }
        let metadata = file.lock().unwrap().metadata().map_err(|error| {
            RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_SEND_FILE",
                &error.to_string(),
            ))
        })?;
        if let Some(options) = options {
            let stat_check = rt.object_get(options, "statCheck");
            if rt.is_callable(&stat_check) {
                let stat = crate::fs::stat_object(rt, &metadata);
                let admitted = rt.call_function(
                    stat_check,
                    Value::Object(options),
                    vec![
                        Value::Object(stat),
                        Value::Object(headers),
                        Value::Object(options),
                    ],
                )?;
                if matches!(admitted, Value::Boolean(false)) {
                    return Ok(Value::Object(this));
                }
            }
        }
        let offset = options
            .and_then(|options| match rt.object_get(options, "offset") {
                Value::Number(offset) if offset.is_finite() && offset >= 0.0 => Some(offset as u64),
                _ => None,
            })
            .unwrap_or(0);
        let length = options.and_then(|options| match rt.object_get(options, "length") {
            Value::Number(length) if length.is_finite() && length >= 0.0 => Some(length as usize),
            _ => None,
        });
        let bytes = {
            let mut file = file.lock().unwrap();
            let prior = file.stream_position().ok();
            let result = (|| {
                file.seek(SeekFrom::Start(offset))?;
                let mut bytes = Vec::new();
                match length {
                    Some(length) => {
                        let mut limited = file.by_ref().take(length as u64);
                        limited.read_to_end(&mut bytes)?;
                    }
                    None => {
                        file.read_to_end(&mut bytes)?;
                    }
                }
                Ok::<Vec<u8>, std::io::Error>(bytes)
            })();
            if let Some(prior) = prior {
                let _ = file.seek(SeekFrom::Start(prior));
            }
            result.map_err(|error| {
                RuntimeError::Thrown(h2_coded_error(
                    rt,
                    "ERR_HTTP2_SEND_FILE",
                    &error.to_string(),
                ))
            })?
        };
        let body: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        rt.object_set(this, "__resp_h".into(), Value::Object(headers));
        rt.object_set(this, "__resp_body".into(), sval(&body));
        let end_method = rt.object_get(this, "end");
        if rt.is_callable(&end_method) {
            rt.call_function(end_method, Value::Object(this), Vec::new())?;
        }
        Ok(Value::Object(this))
    });
    register_method(rt, stream, "writeContinue", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Boolean(false)),
        };
        let can_write = !matches!(rt.object_get(this, "__resp_ended"), Value::Boolean(true))
            && !matches!(
                rt.object_get(this, "__h2_headers_committed"),
                Value::Boolean(true)
            )
            && !matches!(
                rt.object_get(this, "__h2_continue_sent"),
                Value::Boolean(true)
            );
        if can_write {
            rt.set_engine_sentinel(this, "__h2_continue_sent", Value::Boolean(true));
        }
        Ok(Value::Boolean(can_write))
    });
    register_method(rt, stream, "pushStream", |rt, args| {
        let parent = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Undefined),
        };

        if matches!(
            rt.object_get(parent, "__h2_session_destroyed"),
            Value::Boolean(true)
        ) {
            return Err(RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_PUSH_DISABLED",
                "HTTP/2 client has disabled push streams",
            )));
        }
        let callback = args
            .get(if args.len() >= 3 { 2 } else { 1 })
            .cloned()
            .unwrap_or(Value::Undefined);
        if !rt.is_callable(&callback) {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function",
            ));
        }
        if matches!(
            rt.object_get(parent, "__h2_promised_stream"),
            Value::Boolean(true)
        ) {
            return Err(RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_NESTED_PUSH",
                "A pushed stream cannot initiate another push stream",
            )));
        }
        let conn_index = match rt.object_get(parent, "__h2_conn_index") {
            Value::Number(value) if value >= 0.0 => value as usize,
            _ => return Ok(Value::Undefined),
        };
        let push_allowed = H2C_CONNS.with(|connections| {
            connections
                .borrow()
                .get(conn_index)
                .and_then(|slot| slot.as_ref())
                .map(|connection| connection.conn.peer_push_enabled())
                .unwrap_or(true)
        });
        if !push_allowed {
            return Err(RuntimeError::Thrown(h2_coded_error(
                rt,
                "ERR_HTTP2_PUSH_DISABLED",
                "HTTP/2 client has disabled push streams",
            )));
        }
        let parent_stream_id = match rt.object_get(parent, "__h2_stream_id") {
            Value::Number(value) if value > 0.0 => value as u32,
            _ => return Ok(Value::Undefined),
        };
        let mut headers = vec![
            (":method".to_string(), "GET".to_string()),
            (":path".to_string(), "/".to_string()),
            (":scheme".to_string(), "http".to_string()),
        ];
        if let Value::String(authority) = rt.object_get(parent, "__h2_request_authority") {
            headers.push((":authority".to_string(), authority.as_str().to_string()));
        }
        if let Some(Value::Object(options)) = args.first() {
            for key in rt.ordinary_own_enumerable_string_keys(*options) {
                let value = match rt.object_get(*options, &key) {
                    Value::String(value) => value.as_str().to_string(),
                    Value::Number(value) => value.to_string(),
                    _ => continue,
                };
                if let Some(entry) = headers.iter_mut().find(|(name, _)| name == &key) {
                    entry.1 = value;
                } else {
                    headers.push((key.to_ascii_lowercase(), value));
                }
            }
        }
        if headers.iter().any(|(name, _)| name == "connection") {
            return Err(h2_type_error(
                rt,
                "ERR_HTTP2_INVALID_CONNECTION_HEADERS",
                "HTTP/1 Connection specific headers are forbidden: \"connection\"",
            ));
        }
        let promised_head = headers
            .iter()
            .any(|(name, value)| name == ":method" && value.eq_ignore_ascii_case("HEAD"));
        let pushed = make_server_stream(rt);
        rt.object_set(pushed, "parent".into(), Value::Object(parent));
        rt.set_engine_sentinel(pushed, "__h2_promised_stream", Value::Boolean(true));
        if promised_head {
            rt.object_set(pushed, "__resp_ended".into(), Value::Boolean(true));
            rt.object_set(pushed, "writableEnded".into(), Value::Boolean(true));
            rt.object_set(pushed, "writableFinished".into(), Value::Boolean(true));
            rt.object_set(pushed, "finished".into(), Value::Boolean(true));
            if let Value::Object(state) = rt.object_get(pushed, "_writableState") {
                rt.object_set(state, "ended".into(), Value::Boolean(true));
            }
        }
        PENDING_H2_PUSHES.with(|pushes| {
            pushes.borrow_mut().push(PendingH2Push {
                agent_id: rt.agent_id(),
                conn_index,
                parent_stream_id,
                promised_stream_id: None,
                stream: pushed,
                headers: headers.clone(),
            });
        });
        let promised_stream_id = H2C_CONNS.with(|connections| {
            let mut connections = connections.borrow_mut();
            let conn = connections
                .get_mut(conn_index)
                .and_then(|slot| slot.as_mut())?;
            let (promised_stream_id, frames) = conn.conn.push_promise(parent_stream_id, &headers);
            let _ = h2c_write(conn.stream_id, &frames);
            Some(promised_stream_id)
        });
        PENDING_H2_PUSHES.with(|pushes| {
            if let Some(pending) = pushes
                .borrow_mut()
                .iter_mut()
                .rev()
                .find(|pending| pending.stream == pushed)
            {
                pending.promised_stream_id = promised_stream_id;
            }
        });

        if let Some(id) = promised_stream_id {
            rt.object_set(pushed, "id".into(), Value::Number(id as f64));
        }
        let mut roots = crate::timer::roots_for_callback(&callback, &[]);
        roots.push(parent);
        roots.push(pushed);
        let deferred = make_callable_rooted(rt, "http2.push.callback", roots, move |rt, _args| {
            let _ = rt.call_function(
                callback.clone(),
                Value::Undefined,
                vec![Value::Undefined, Value::Object(pushed)],
            );
            Ok(Value::Undefined)
        });
        let immediate = rt.global_get("setImmediate");
        rt.call_function(immediate, Value::Undefined, vec![Value::Object(deferred)])?;
        Ok(Value::Object(pushed))
    });
    register_method(rt, stream, "close", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Undefined),
        };
        let code = validate_h2_stream_code(rt, args.first())?;
        rt.object_set(this, "__h2_stream_closed".into(), Value::Boolean(true));
        rt.set_engine_sentinel(this, "__h2_close_code", Value::Number(code as f64));
        rt.object_set(this, "rstCode".into(), Value::Number(code as f64));
        if let Some(callback) = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned()
        {
            let mut roots = crate::timer::roots_for_callback(&callback, &[]);
            roots.push(this);
            rt.enqueue_microtask_rooted("http2.compat.stream.close", roots, move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Object(this),
                    Vec::new(),
                    None,
                )
                .map(|_| ())
            });
        }
        Ok(Value::Object(this))
    });
    register_method(rt, stream, "destroy", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            let first_destroy =
                !matches!(rt.object_get(this, "__h2_destroyed"), Value::Boolean(true));
            set_stream_destroyed(rt, this, Value::Boolean(true));
            rt.object_set(this, "__h2_stream_closed".into(), Value::Boolean(true));
            rt.set_engine_sentinel(this, "__h2_destroyed", Value::Boolean(true));
            rt.set_engine_sentinel(
                this,
                "__h2_destroy_error",
                Value::Boolean(
                    args.first()
                        .is_some_and(|value| !matches!(value, Value::Undefined | Value::Null)),
                ),
            );
            if first_destroy {
                net_emit(rt, this, "finish", Vec::new());
                let error = args
                    .first()
                    .filter(|value| !matches!(value, Value::Undefined | Value::Null))
                    .cloned();
                match error {
                    None => {
                        let _ = commit_server_stream_reset(rt, this, 0);
                    }

                    Some(error) => {
                        rt.set_engine_sentinel(this, "__h2_destroy_deferred", Value::Boolean(true));
                        let mut roots = vec![this];
                        if let Value::Object(error) = &error {
                            roots.push(*error);
                        }
                        rt.enqueue_macrotask_rooted(
                            "http2.server.stream.destroy",
                            roots,
                            move |rt| {
                                flush_server_stream_written_data(rt, this);
                                let wrote = commit_server_stream_reset_quiet(
                                    rt,
                                    this,
                                    rusty_http2_codec::ERR_INTERNAL_ERROR,
                                );
                                let result = match rt.object_get(this, "__h2_compat_mode") {
                                    Value::Object(server) => {
                                        net_emit(
                                            rt,
                                            server,
                                            "streamError",
                                            vec![error, Value::Object(this)],
                                        );
                                        Ok(true)
                                    }
                                    _ => net_emit_result(rt, this, "error", vec![error]),
                                };
                                if wrote {
                                    close_server_stream(rt, this);
                                }
                                result.map(|_| ())
                            },
                        );
                    }
                }
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, stream, "end", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            let first_end = !matches!(rt.object_get(this, "__resp_ended"), Value::Boolean(true));
            if first_end {
                if let Some(v) = args.first() {
                    if !matches!(v, Value::Undefined | Value::Null) {
                        let bytes = crate::net::extract_bytes_pub(rt, v);
                        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                        let prior = match rt.object_get(this, "__resp_body") {
                            Value::String(value) => value.as_str().to_string(),
                            _ => String::new(),
                        };
                        rt.object_set(this, "__resp_body".into(), sval(&(prior + &hex)));
                    }
                }
                rt.object_set(this, "__resp_ended".into(), Value::Boolean(true));
                rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
                rt.object_set(this, "writableFinished".into(), Value::Boolean(true));
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                rt.object_set(this, "finished".into(), Value::Boolean(true));
                rt.object_set(this, "headersSent".into(), Value::Boolean(true));
                rt.object_set(this, "writableLength".into(), Value::Number(0.0));
                if let Value::Object(state) = rt.object_get(this, "_writableState") {
                    rt.object_set(state, "length".into(), Value::Number(0.0));
                }

                rt.object_set(this, "socket".into(), Value::Undefined);
                rt.object_set(this, "connection".into(), Value::Undefined);

            }
            let callback = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();
            let mut roots = vec![this];
            if let Some(Value::Object(callback)) = &callback {
                roots.push(*callback);
            }
            rt.enqueue_microtask_rooted("http2.server.stream.finish", roots, move |rt| {
                if first_end {
                    net_emit_result(rt, this, "finish", Vec::new())?;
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
                Ok(())
            });
        }
        Ok(rt.current_this())
    });
    register_method(rt, stream, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(value) => value,
            _ => return Ok(Value::Boolean(false)),
        };
        let stream_closed = matches!(
            rt.object_get(this, "__h2_stream_closed"),
            Value::Boolean(true)
        );

        if !stream_closed && matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
            return Ok(Value::Boolean(false));
        }

        let failure_code = if matches!(
            rt.object_get(this, "__h2_session_destroyed"),
            Value::Boolean(true)
        ) {
            Some("ERR_STREAM_WRITE_AFTER_END")
        } else if matches!(
            rt.object_get(this, "__h2_stream_closed"),
            Value::Boolean(true)
        ) {
            Some("ERR_HTTP2_INVALID_STREAM")
        } else if matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true)) {
            Some("ERR_STREAM_WRITE_AFTER_END")
        } else {
            None
        };
        if let Some(code) = failure_code {
            let error = h2_coded_error(
                rt,
                code,
                if code == "ERR_HTTP2_INVALID_STREAM" {
                    "The stream has been destroyed"
                } else {
                    "write after end"
                },
            );
            let callback = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();

            if callback.is_none() {
                net_emit(rt, this, "error", vec![error.clone()]);
            }
            if let Some(callback) = callback {
                let mut roots =
                    crate::timer::roots_for_callback(&callback, std::slice::from_ref(&error));
                roots.push(this);
                rt.enqueue_microtask_rooted("http2.compat.write.error", roots, move |rt| {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(this),
                        vec![error],
                        None,
                    )
                    .map(|_| ())
                });
            }
            return Ok(Value::Boolean(false));
        }
        let bytes = args
            .first()
            .map(|value| crate::net::extract_bytes_pub(rt, value))
            .unwrap_or_default();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let prior = match rt.object_get(this, "__resp_body") {
            Value::String(value) => value.as_str().to_string(),
            _ => String::new(),
        };
        rt.object_set(this, "__resp_body".into(), sval(&(prior + &hex)));
        rt.set_engine_sentinel(this, "__h2_headers_flushed", Value::Boolean(true));
        rt.object_set(this, "headersSent".into(), Value::Boolean(true));
        let (length, high_water_mark) = match rt.object_get(this, "_writableState") {
            Value::Object(state) => {
                let length = match rt.object_get(state, "length") {
                    Value::Number(value) => value,
                    _ => 0.0,
                } + bytes.len() as f64;
                let high_water_mark = match rt.object_get(state, "highWaterMark") {
                    Value::Number(value) => value,
                    _ => 65_536.0,
                };
                rt.object_set(state, "length".into(), Value::Number(length));
                (length, high_water_mark)
            }
            _ => (bytes.len() as f64, 65_536.0),
        };

        rt.object_set(this, "writableLength".into(), Value::Number(length));
        let accepted = length < high_water_mark;

        rt.object_set(this, "writableNeedDrain".into(), Value::Boolean(!accepted));
        if !accepted {
            rt.enqueue_microtask_rooted("http2.compat.drain", vec![this], move |rt| {
                if let Value::Object(state) = rt.object_get(this, "_writableState") {
                    rt.object_set(state, "length".into(), Value::Number(0.0));
                }
                rt.object_set(this, "writableNeedDrain".into(), Value::Boolean(false));
                net_emit(rt, this, "drain", Vec::new());
                Ok(())
            });
        }
        if let Some(callback) = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned()
        {
            let mut roots = crate::timer::roots_for_callback(&callback, &[]);
            roots.push(this);
            rt.enqueue_microtask_rooted("http2.compat.write.callback", roots, move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Object(this),
                    Vec::new(),
                    None,
                )
                .map(|_| ())
            });
        }
        Ok(Value::Boolean(accepted))
    });
    register_method(rt, stream, "setEncoding", |rt, _args| Ok(rt.current_this()));
    stream
}

fn notify_server_stream_close(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, "__h2_server_stream_close_emitted"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(
        stream,
        "__h2_server_stream_close_emitted",
        Value::Boolean(true),
    );
    net_emit(rt, stream, "close", Vec::new());
}

fn server_stream_close_code(rt: &Runtime, stream: ObjectRef) -> u32 {
    match rt.object_get(stream, "__h2_close_code") {
        Value::Number(code) if code.is_finite() && code >= 0.0 => code as u32,
        _ => 0,
    }
}

fn report_server_stream_close_code(rt: &mut Runtime, stream: ObjectRef, code: u32) {
    if code != 0 && code != 8 {
        let error = h2_stream_reset_error(rt, code);
        net_emit(rt, stream, "error", vec![error]);
    }
}

fn close_server_stream(rt: &mut Runtime, stream: ObjectRef) {
    if matches!(
        rt.object_get(stream, "__h2_server_stream_terminal"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(stream, "__h2_server_stream_terminal", Value::Boolean(true));
    rt.object_set(stream, "closed".into(), Value::Boolean(true));
    set_stream_destroyed(rt, stream, Value::Boolean(true));
    notify_server_stream_close(rt, stream);
}

fn retire_h2c_live_stream(conn_index: usize, stream_id: u32) {
    let retired = H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let Some(slot) = connections.get_mut(conn_index) else {
            return None;
        };
        let connection = slot.as_mut()?;
        connection.live_streams.remove(&stream_id);

        if !connection.live_streams.is_empty() || connection.conn.has_pending_send() {
            return None;
        }
        let server_is_open = H2_SERVERS.with(|servers| {
            servers
                .borrow()
                .iter()
                .flatten()
                .any(|server| server.server_obj == connection.server_obj)
        });
        (!server_is_open)
            .then(|| slot.take().map(|connection| connection.stream_id))
            .flatten()
    });
    if let Some(stream_id) = retired {
        h2c_close(stream_id);
    }
}

fn flush_server_stream_written_data(rt: &mut Runtime, stream: ObjectRef) {
    let (Value::Number(conn_index), Value::Number(stream_id)) = (
        rt.object_get(stream, "__h2_conn_index"),
        rt.object_get(stream, "__h2_stream_id"),
    ) else {
        return;
    };
    let (conn_index, stream_id) = (conn_index as usize, stream_id as u32);
    let (status, headers, body) = extract_response(rt, stream);
    let flushed = match rt.object_get(stream, "__h2_body_flushed_len") {
        Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
        _ => 0,
    };
    let committed = matches!(
        rt.object_get(stream, "__h2_headers_committed"),
        Value::Boolean(true)
    );
    let suffix = body.get(flushed.min(body.len())..).unwrap_or(&[]).to_vec();
    if committed && suffix.is_empty() || !committed && body.is_empty() {
        return;
    }
    H2C_CONNS.with(|connections| {
        if let Some(connection) = connections
            .borrow_mut()
            .get_mut(conn_index)
            .and_then(|slot| slot.as_mut())
        {
            let mut frames = Vec::new();
            if !committed {
                frames.extend_from_slice(
                    &connection.conn.start_response(stream_id, status, &headers),
                );
            }
            frames.extend_from_slice(&connection.conn.write_response(stream_id, &suffix));
            let _ = h2c_write(connection.stream_id, &frames);
        }
    });
    rt.set_engine_sentinel(stream, "__h2_headers_committed", Value::Boolean(true));
    rt.set_engine_sentinel(
        stream,
        "__h2_body_flushed_len",
        Value::Number(body.len() as f64),
    );
}

fn commit_server_stream_reset_quiet(rt: &mut Runtime, stream: ObjectRef, code: u32) -> bool {
    let conn_index = match rt.object_get(stream, "__h2_conn_index") {
        Value::Number(value) if value >= 0.0 => value as usize,
        _ => return false,
    };
    let stream_id = match rt.object_get(stream, "__h2_stream_id") {
        Value::Number(value) if value > 0.0 => value as u32,
        _ => return false,
    };
    let wrote = H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let Some(connection) = connections
            .get_mut(conn_index)
            .and_then(|slot| slot.as_mut())
        else {
            return false;
        };
        let frame = rusty_http2_codec::encode_rst_stream(stream_id, code);
        h2c_write(connection.stream_id, &frame).is_ok()
    });
    if wrote {
        retire_h2c_live_stream(conn_index, stream_id);
    }
    wrote
}

fn commit_server_stream_reset(rt: &mut Runtime, stream: ObjectRef, code: u32) -> bool {
    let conn_index = match rt.object_get(stream, "__h2_conn_index") {
        Value::Number(value) if value >= 0.0 => value as usize,
        _ => return false,
    };
    let stream_id = match rt.object_get(stream, "__h2_stream_id") {
        Value::Number(value) if value > 0.0 => value as u32,
        _ => return false,
    };
    let wrote = H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let Some(connection) = connections
            .get_mut(conn_index)
            .and_then(|slot| slot.as_mut())
        else {
            return false;
        };
        let frame = rusty_http2_codec::encode_rst_stream(stream_id, code);
        h2c_write(connection.stream_id, &frame).is_ok()
    });
    if wrote {
        close_server_stream(rt, stream);
        retire_h2c_live_stream(conn_index, stream_id);
    }
    wrote
}

pub(crate) fn destroy_compat_proxy_socket(
    rt: &mut Runtime,
    socket: ObjectRef,
) -> Result<bool, RuntimeError> {
    let Value::Object(stream) = rt.object_get(socket, "__h2_compat_stream") else {
        return Ok(false);
    };
    let end = rt.object_get(stream, "end");
    if rt.is_callable(&end) {
        rt.call_function(end, Value::Object(stream), Vec::new())?;
    }
    Ok(true)
}

fn make_compat_request(
    rt: &mut Runtime,
    headers: &[(String, String)],
    socket: ObjectRef,
    strict_field_whitespace_validation: bool,
) -> ObjectRef {
    let request = new_object(rt);
    install_emitter(rt, request);

    rt.object_set(
        request,
        "readableHighWaterMark".into(),
        Value::Number(65_536.0),
    );
    rt.object_set(request, "readableObjectMode".into(), Value::Boolean(false));
    rt.object_set(request, "httpVersion".into(), sval("2.0"));
    rt.object_set(request, "httpVersionMajor".into(), Value::Number(2.0));
    rt.object_set(request, "httpVersionMinor".into(), Value::Number(0.0));

    rt.object_set(request, "aborted".into(), Value::Boolean(false));
    rt.object_set(request, "complete".into(), Value::Boolean(false));
    let header_obj = new_object(rt);
    let raw_headers = rt.alloc_object(Object::new_array());
    let mut method = None;
    let mut path = None;
    let mut scheme = None;
    let mut authority = None;
    let mut host = None;
    for (name, value) in headers {
        if strict_field_whitespace_validation
            && !name.starts_with(':')
            && value.trim_matches([' ', '\t']) != value
        {
            continue;
        }
        rt.object_set(header_obj, name.clone(), sval(value));
        let raw_index = rt.object_get(raw_headers, "length");
        let raw_index = match raw_index {
            Value::Number(index) => index as usize,
            _ => 0,
        };
        rt.object_set(raw_headers, raw_index.to_string(), sval(name));
        rt.object_set(raw_headers, (raw_index + 1).to_string(), sval(value));
        match name.as_str() {
            ":method" => method = Some(value.clone()),
            ":path" => path = Some(value.clone()),
            ":scheme" => scheme = Some(value.clone()),
            ":authority" => authority = Some(value.clone()),
            "host" => host = Some(value.clone()),
            _ => {}
        }
    }
    rt.object_set(request, "headers".into(), Value::Object(header_obj));
    rt.object_set(request, "rawHeaders".into(), Value::Object(raw_headers));
    let trailers = new_object(rt);
    let raw_trailers = rt.alloc_object(Object::new_array());
    rt.object_set(request, "trailers".into(), Value::Object(trailers));
    rt.object_set(request, "rawTrailers".into(), Value::Object(raw_trailers));
    rt.object_set(
        request,
        "url".into(),
        path.as_deref().map(sval).unwrap_or(Value::Undefined),
    );
    rt.object_set(
        request,
        "scheme".into(),
        scheme.as_deref().map(sval).unwrap_or(Value::Undefined),
    );
    rt.object_set(
        request,
        "authority".into(),
        authority
            .as_deref()
            .or(host.as_deref())
            .map(sval)
            .unwrap_or(Value::Undefined),
    );
    rt.object_set(
        request,
        "__h2_method".into(),
        method.as_deref().map(sval).unwrap_or(Value::Undefined),
    );
    let method_getter = make_callable(rt, "get method", |rt, _args| {
        let Value::Object(request) = rt.current_this() else {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_THIS",
                "Invalid Http2ServerRequest receiver",
            ));
        };
        Ok(rt.object_get(request, "__h2_method"))
    });
    let method_setter = make_callable(rt, "set method", |rt, args| {
        let Value::Object(request) = rt.current_this() else {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_THIS",
                "Invalid Http2ServerRequest receiver",
            ));
        };
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let Value::String(method) = value else {
            let received =
                rusty_js_runtime::node_received::received_suffix(rt, Some(&(value).clone()))
                    .trim_start()
                    .to_string();
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"method\" argument must be of type string. {received}"),
            ));
        };
        let method = method.as_str();
        if method.trim().is_empty() {
            return Err(h2_type_error(
                rt,
                "ERR_INVALID_ARG_VALUE",
                &format!("The argument 'method' is invalid. Received '{method}'"),
            ));
        }
        rt.object_set(request, "__h2_method".into(), sval(method));
        Ok(Value::Undefined)
    });
    rt.obj_mut(request).dict_mut().insert(
        PropertyKey::String("method".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: true,
            configurable: true,
            getter: Some(Value::Object(method_getter)),
            setter: Some(Value::Object(method_setter)),
        },
    );
    rt.object_set(request, "socket".into(), Value::Object(socket));
    rt.object_set(request, "connection".into(), Value::Object(socket));
    register_method(rt, request, "pipe", |rt, args| {
        let Value::Object(request) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let Some(Value::Object(destination)) = args.first() else {
            return Ok(Value::Object(request));
        };
        let on = rt.object_get(request, "on");
        if !rt.is_callable(&on) {
            return Ok(Value::Object(*destination));
        }
        let data_destination = *destination;
        let on_data = make_callable_rooted(
            rt,
            "http2.compat.request.pipe.data",
            vec![request, data_destination],
            move |rt, values| {
                let write = rt.object_get(data_destination, "write");
                if rt.is_callable(&write) {
                    let chunk = values.first().cloned().unwrap_or(Value::Undefined);
                    let _ = rt.call_function(write, Value::Object(data_destination), vec![chunk]);
                }
                Ok(Value::Undefined)
            },
        );
        let end_destination = *destination;
        let on_end = make_callable_rooted(
            rt,
            "http2.compat.request.pipe.end",
            vec![request, end_destination],
            move |rt, _values| {
                let end = rt.object_get(end_destination, "end");
                if rt.is_callable(&end) {
                    let _ = rt.call_function(end, Value::Object(end_destination), Vec::new());
                }
                Ok(Value::Undefined)
            },
        );
        let _ = rt.call_function(
            on.clone(),
            Value::Object(request),
            vec![sval("end"), Value::Object(on_end)],
        );
        let _ = rt.call_function(
            on,
            Value::Object(request),
            vec![sval("data"), Value::Object(on_data)],
        );
        Ok(Value::Object(*destination))
    });
    register_method(rt, request, "pause", |rt, _args| {
        if let Value::Object(request) = rt.current_this() {
            rt.set_engine_sentinel(request, "__h2_compat_readable_paused", Value::Boolean(true));
        }
        Ok(rt.current_this())
    });
    register_method(rt, request, "resume", |rt, _args| {
        if let Value::Object(request) = rt.current_this() {
            rt.set_engine_sentinel(
                request,
                "__h2_compat_readable_paused",
                Value::Boolean(false),
            );

            if !matches!(
                rt.object_get(request, "__h2_compat_delivery_scheduled"),
                Value::Boolean(true)
            ) {
                rt.set_engine_sentinel(
                    request,
                    "__h2_compat_delivery_scheduled",
                    Value::Boolean(true),
                );
                rt.enqueue_microtask_rooted(
                    "http2.compat.request.resume",
                    vec![request],
                    move |rt| {
                        rt.set_engine_sentinel(
                            request,
                            "__h2_compat_delivery_scheduled",
                            Value::Boolean(false),
                        );
                        if let Value::Object(stream) = rt.object_get(request, "stream") {
                            deliver_compat_request_body(rt, request, stream);
                        }
                        Ok(())
                    },
                );
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, request, "setEncoding", |rt, args| {
        if let Value::Object(request) = rt.current_this() {
            if let Some(Value::String(encoding)) = args.first() {
                rt.set_engine_sentinel(
                    request,
                    "__h2_compat_readable_encoding",
                    Value::String(encoding.clone()),
                );
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, request, "setTimeout", |rt, args| {
        let Value::Object(request) = rt.current_this() else {
            return Ok(rt.current_this());
        };
        let Some(Value::Number(delay)) = args.first() else {
            return Ok(Value::Object(request));
        };
        let callback = args.get(1).filter(|cb| rt.is_callable(cb)).cloned();
        let mut roots = vec![request];
        if let Some(Value::Object(cb)) = &callback {
            roots.push(*cb);
        }
        let fire = crate::register::make_callable_rooted(
            rt,
            "http2.compat.request.timeout",
            roots,
            move |rt, _args| {
                if matches!(rt.object_get(request, "__h2_compat_response"), Value::Object(response) if matches!(rt.object_get(response, "writableEnded"), Value::Boolean(true)))
                {
                    return Ok(Value::Undefined);
                }
                if let Some(callback) = callback.clone() {
                    let _ = rt.call_function(callback, Value::Object(request), Vec::new());
                }
                net_emit(rt, request, "timeout", Vec::new());
                Ok(Value::Undefined)
            },
        );
        let timer = rt.global_get("setTimeout");
        if rt.is_callable(&timer) {
            let _ = rt.call_function(
                timer,
                Value::Undefined,
                vec![Value::Object(fire), Value::Number(*delay)],
            );
        }
        Ok(Value::Object(request))
    });
    request
}

fn set_compat_request_trailers(
    rt: &mut Runtime,
    request: ObjectRef,
    trailers: &[(String, String)],
) {
    let trailer_obj = new_object(rt);
    let raw = rt.alloc_object(Object::new_array());
    let mut merged: HashMap<String, String> = HashMap::new();
    let mut order = Vec::new();
    for (name, value) in trailers {
        let normalized = name.to_ascii_lowercase();
        if let Some(current) = merged.get_mut(&normalized) {
            current.push_str(", ");
            current.push_str(value);
        } else {
            order.push(normalized.clone());
            merged.insert(normalized.clone(), value.clone());
        }
        let index = match rt.object_get(raw, "length") {
            Value::Number(index) => index as usize,
            _ => 0,
        };
        rt.object_set(raw, index.to_string(), sval(&normalized));
        rt.object_set(raw, (index + 1).to_string(), sval(value));
    }
    for name in order {
        if let Some(value) = merged.get(&name) {
            rt.object_set(trailer_obj, name, sval(value));
        }
    }
    rt.object_set(request, "trailers".into(), Value::Object(trailer_obj));
    rt.object_set(request, "rawTrailers".into(), Value::Object(raw));
}

fn deliver_compat_request_body(rt: &mut Runtime, request: ObjectRef, stream: ObjectRef) {

    if !matches!(
        rt.object_get(request, "__h2_compat_body_ready"),
        Value::Boolean(true)
    ) {
        return;
    }
    if matches!(
        rt.object_get(request, "__h2_compat_body_delivered"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(request, "__h2_compat_readable_paused"),
        Value::Boolean(true)
    ) {
        return;
    }
    let body = rt.object_get(request, "__h2_compat_pending_body");
    if !matches!(body, Value::Undefined) {
        let stream_body = body.clone();
        net_emit(rt, stream, "data", vec![stream_body]);
        let request_body = match rt.object_get(request, "__h2_compat_readable_encoding") {
            Value::String(encoding)
                if encoding.as_str().eq_ignore_ascii_case("utf8")
                    || encoding.as_str().eq_ignore_ascii_case("utf-8") =>
            {
                let bytes = crate::net::extract_bytes_pub(rt, &body);
                sval(&String::from_utf8_lossy(&bytes))
            }
            _ => body,
        };
        net_emit(rt, request, "data", vec![request_body]);
    }
    rt.set_engine_sentinel(request, "__h2_compat_body_delivered", Value::Boolean(true));
    rt.set_engine_sentinel(request, "__h2_compat_pending_body", Value::Undefined);
    h2_emit_readable_end(rt, stream);

    rt.object_set(request, "complete".into(), Value::Boolean(true));
    rt.object_set(stream, "readable".into(), Value::Boolean(false));
    if let Value::Object(socket) = rt.object_get(request, "socket") {
        rt.object_set(socket, "readable".into(), Value::Boolean(false));
    }
    h2_emit_readable_end(rt, request);
}

fn server_trailers_exceed_frame(trailers: &[(String, String)]) -> bool {
    trailers
        .iter()
        .map(|(name, value)| name.len() + value.len())
        .sum::<usize>()
        > 16_384
}

fn fail_server_stream_frame_size(rt: &mut Runtime, stream: ObjectRef, stream_id: u32) {
    rt.object_set(stream, "rstCode".into(), Value::Number(0.0));
    net_emit(
        rt,
        stream,
        "frameError",
        vec![
            Value::Number(1.0),
            Value::Number(6.0),
            Value::Number(stream_id as f64),
        ],
    );
}

fn destroy_h2c_conn_at(rt: &mut Runtime, conn_index: usize) {
    let session = H2C_CONNS.with(|connections| {
        connections
            .borrow()
            .get(conn_index)
            .and_then(|slot| slot.as_ref())
            .map(|connection| connection.session)
    });
    if let Some(session) = session {
        destroy_h2c_server_session(rt, session);
    }
}

fn server_stream_trailers(rt: &mut Runtime, stream: ObjectRef) -> Vec<(String, String)> {
    let mut trailers = crate::http::compat_response_trailers(rt, stream);
    if matches!(
        rt.object_get(stream, "__h2_wait_for_trailers"),
        Value::Boolean(true)
    ) && !matches!(
        rt.object_get(stream, "__h2_trailers_ready"),
        Value::Boolean(true)
    ) {
        rt.set_engine_sentinel(stream, "__h2_trailers_ready", Value::Boolean(true));
        net_emit(rt, stream, "wantTrailers", Vec::new());
        if let Value::Object(sent) = rt.object_get(stream, "__h2_sent_trailers") {
            for name in rt.ordinary_own_enumerable_string_keys(sent) {
                for value in header_value_strings(rt, rt.object_get(sent, &name)) {
                    trailers.push((name.to_ascii_lowercase(), value));
                }
            }
        }
    }
    trailers
}

pub(crate) fn extract_response(
    rt: &mut Runtime,
    stream: ObjectRef,
) -> (u16, Vec<(String, String)>, Vec<u8>) {

    let mut status = match rt.object_get(stream, "__cruft_http_writehead_status") {
        Value::Number(status) => status as u16,
        _ => match rt.object_get(stream, "__cruft_http2_status_code") {
            Value::Number(status) => status as u16,
            _ => 200,
        },
    };
    let mut headers: Vec<(String, String)> = Vec::new();

    if let Value::Object(raw) = rt.object_get(stream, "__resp_h_raw") {
        for (name, value) in h2_header_pairs(rt, Some(raw)) {
            if name == ":status" {
                status = value.parse().unwrap_or(status);
            } else if !name.starts_with(':') && !name.is_empty() {
                headers.push((name.to_ascii_lowercase(), value));
            }
        }
    }
    if let Value::Object(rh) = rt.object_get(stream, "__resp_h") {
        for k in rt.ordinary_own_enumerable_string_keys(rh) {
            let values = header_value_strings(rt, rt.object_get(rh, &k));
            if values.is_empty() {
                continue;
            }
            if k == ":status" {
                status = values[0].parse().unwrap_or(200);
            } else if !k.starts_with(':') {

                let name = k.to_ascii_lowercase();
                headers.extend(values.into_iter().map(|value| (name.clone(), value)));
            }
        }
    }

    let caller_date = headers.iter().any(|(name, _)| name == "date");
    headers.extend(
        crate::http::compat_response_headers(rt, stream)
            .into_iter()
            .map(|(name, value)| (name.to_ascii_lowercase(), value))

            .filter(|(name, _)| !(caller_date && name == "date")),
    );
    let body: Vec<u8> = match rt.object_get(stream, "__resp_body") {
        Value::String(s) => (0..s.as_str().len() / 2)
            .filter_map(|i| u8::from_str_radix(&s.as_str()[i * 2..i * 2 + 2], 16).ok())
            .collect(),
        _ => Vec::new(),
    };
    (status, headers, body)
}

pub(crate) fn dispatch_server_compat_request(
    rt: &mut Runtime,
    server: ObjectRef,
    session: Option<ObjectRef>,
    socket: ObjectRef,
    request_headers: &[(String, String)],
    stream_id: u32,
) -> Result<(u16, Vec<(String, String)>, Vec<u8>), RuntimeError> {
    let headers = h2_received_headers_object(rt);
    for (name, value) in request_headers {
        h2_set_received_header(rt, headers, name, sval(value));
    }
    let stream = make_server_stream(rt);
    if let Some(session) = session {
        rt.object_set(stream, "session".into(), Value::Object(session));
    }
    rt.object_set(stream, "id".into(), Value::Number(stream_id as f64));
    rt.set_engine_sentinel(stream, "__h2_stream_id", Value::Number(stream_id as f64));
    rt.object_set(stream, "socket".into(), Value::Object(socket));
    rt.object_set(stream, "connection".into(), Value::Object(socket));
    let strict_field_whitespace_validation = !matches!(
        rt.object_get(server, "__h2_strict_field_whitespace_validation"),
        Value::Boolean(false)
    );
    let request = make_compat_request(
        rt,
        request_headers,
        socket,
        strict_field_whitespace_validation,
    );
    let custom_response = match rt.object_get(server, "__h2_response_class") {
        Value::Object(class) => Some(class),
        _ => None,
    };
    let custom_request = match rt.object_get(server, "__h2_request_class") {
        Value::Object(class) => Some(class),
        _ => None,
    };
    h2_adopt_compat_class(rt, stream, "Http2ServerResponse", custom_response);
    h2_adopt_compat_class(rt, request, "Http2ServerRequest", custom_request);
    rt.object_set(request, "stream".into(), Value::Object(stream));
    rt.object_set(request, "socket".into(), Value::Object(socket));
    rt.object_set(request, "connection".into(), Value::Object(socket));
    rt.set_engine_sentinel(stream, "__h2_compat_request", Value::Object(request));
    rt.set_engine_sentinel(request, "__h2_compat_response", Value::Object(stream));
    rt.object_set(stream, "stream".into(), Value::Object(stream));
    rt.object_set(stream, "req".into(), Value::Object(request));

    net_emit_result(
        rt,
        server,
        "stream",
        vec![Value::Object(stream), Value::Object(headers)],
    )?;
    if let Some(session) = session {
        net_emit_result(
            rt,
            session,
            "stream",
            vec![Value::Object(stream), Value::Object(headers)],
        )?;
    }
    if crate::net::net_listener_count(rt, server, "request") > 0 {
        rt.set_engine_sentinel(stream, "__h2_compat_mode", Value::Object(server));
    }

    let _ = crate::http::dispatch_request(rt, server, request, stream)?;
    net_emit_result(
        rt,
        server,
        "request",
        vec![Value::Object(request), Value::Object(stream)],
    )?;
    Ok(extract_response(rt, stream))
}

fn response_body_for_stream(rt: &Runtime, stream: ObjectRef, body: Vec<u8>) -> Vec<u8> {
    if matches!(
        rt.object_get(stream, "__h2_request_is_head"),
        Value::Boolean(true)
    ) {
        Vec::new()
    } else {
        body
    }
}

const H2C_EXTERNAL_BASE: u64 = 1 << 62;

struct H2cExternal {
    socket: ObjectRef,
    inbound: std::collections::VecDeque<u8>,
    outbound: Vec<u8>,
    eof: bool,
    closed: bool,
}

thread_local! {
    static H2C_EXTERNALS: RefCell<HashMap<u64, H2cExternal>> = RefCell::new(HashMap::new());
    static NEXT_H2C_EXTERNAL: std::cell::Cell<u64> = const { std::cell::Cell::new(H2C_EXTERNAL_BASE) };
}

fn h2c_write(id: u64, bytes: &[u8]) -> Result<(), ()> {
    if id >= H2C_EXTERNAL_BASE {
        return H2C_EXTERNALS.with(|externals| match externals.borrow_mut().get_mut(&id) {
            Some(external) if !external.closed => {
                external.outbound.extend_from_slice(bytes);
                Ok(())
            }
            _ => Err(()),
        });
    }

    H2C_SOCKET_OUTBOUND.with(|queues| {
        let mut queues = queues.borrow_mut();
        if let Some(queue) = queues.get_mut(&id) {
            if !queue.0.is_empty() {
                queue.0.extend_from_slice(bytes);
                return Ok(());
            }
        }
        let mut written = 0;
        while written < bytes.len() {
            match rusty_sockets::stream_try_write(id, &bytes[written..]) {
                Ok(Some(0)) => return Err(()),
                Ok(Some(count)) => written += count,
                Ok(None) => break,
                Err(_) => return Err(()),
            }
        }
        if written < bytes.len() {
            let queue = queues.entry(id).or_insert_with(|| (Vec::new(), false));
            queue.0.extend_from_slice(&bytes[written..]);
        }
        Ok(())
    })
}

fn h2c_linger_close(id: u64) {
    let _ = rusty_sockets::stream_shutdown_write(id);
    H2C_LINGER.with(|linger| {
        linger.borrow_mut().insert(
            id,
            std::time::Instant::now() + std::time::Duration::from_secs(2),
        );
    });
}

fn drain_h2c_lingering() -> bool {
    let ids: Vec<(u64, std::time::Instant)> =
        H2C_LINGER.with(|l| l.borrow().iter().map(|(id, d)| (*id, *d)).collect());
    let mut progressed = false;
    for (id, deadline) in ids {
        let finished = loop {
            match rusty_sockets::stream_try_read(id, 65_536) {
                Ok(Some(bytes)) if bytes.is_empty() => break true,
                Ok(Some(_)) => {

                    progressed = true;
                    let refreshed = std::time::Instant::now() + std::time::Duration::from_secs(2);
                    H2C_LINGER.with(|l| {
                        if let Some(d) = l.borrow_mut().get_mut(&id) {
                            *d = refreshed;
                        }
                    });
                    continue;
                }
                Ok(None) => {
                    let current = H2C_LINGER
                        .with(|l| l.borrow().get(&id).copied())
                        .unwrap_or(deadline);
                    break std::time::Instant::now() >= current;
                }
                Err(_) => break true,
            }
        };
        if finished {
            let _ = rusty_sockets::handle_close(id);
            H2C_LINGER.with(|l| l.borrow_mut().remove(&id));
            progressed = true;
        }
    }
    progressed
}

thread_local! {
    static H2C_LINGER: std::cell::RefCell<HashMap<u64, std::time::Instant>> =
        std::cell::RefCell::new(HashMap::new());

    static H2C_SOCKET_OUTBOUND: std::cell::RefCell<HashMap<u64, (Vec<u8>, bool)>> =
        std::cell::RefCell::new(HashMap::new());
}

fn flush_h2c_sockets() -> bool {
    let ids: Vec<u64> = H2C_SOCKET_OUTBOUND.with(|q| q.borrow().keys().copied().collect());
    let mut progressed = false;
    for id in ids {
        let (done, close) = H2C_SOCKET_OUTBOUND.with(|queues| {
            let mut queues = queues.borrow_mut();
            let Some(queue) = queues.get_mut(&id) else {
                return (true, false);
            };
            while !queue.0.is_empty() {
                match rusty_sockets::stream_try_write(id, &queue.0) {
                    Ok(Some(count)) if count > 0 => {
                        queue.0.drain(..count);
                        progressed = true;
                    }
                    Ok(None) => break,
                    _ => {
                        queue.0.clear();
                        break;
                    }
                }
            }
            let done = queue.0.is_empty();
            let close = queue.1;
            if done {
                queues.remove(&id);
            }
            (done, close)
        });
        if done && close {
            h2c_linger_close(id);
        }
    }
    progressed |= drain_h2c_lingering();
    progressed
}

fn h2c_sockets_pending() -> bool {
    H2C_SOCKET_OUTBOUND.with(|q| !q.borrow().is_empty())
        || H2C_LINGER.with(|l| !l.borrow().is_empty())
}

fn h2c_try_read(id: u64, max: usize) -> Result<Option<Vec<u8>>, ()> {
    if id >= H2C_EXTERNAL_BASE {
        return H2C_EXTERNALS.with(|externals| {
            let mut externals = externals.borrow_mut();
            let Some(external) = externals.get_mut(&id) else {
                return Err(());
            };
            if !external.inbound.is_empty() {
                let take = external.inbound.len().min(max);
                return Ok(Some(external.inbound.drain(..take).collect()));
            }
            if external.eof {
                return Ok(Some(Vec::new()));
            }
            Ok(None)
        });
    }
    rusty_sockets::stream_try_read(id, max).map_err(|_| ())
}

fn h2c_close(id: u64) {
    if id >= H2C_EXTERNAL_BASE {
        H2C_EXTERNALS.with(|externals| {
            if let Some(external) = externals.borrow_mut().get_mut(&id) {
                external.closed = true;
            }
        });
        return;
    }

    let deferred = H2C_SOCKET_OUTBOUND.with(|queues| {
        let mut queues = queues.borrow_mut();
        match queues.get_mut(&id) {
            Some(queue) if !queue.0.is_empty() => {
                queue.1 = true;
                true
            }
            _ => false,
        }
    });
    if deferred {
        return;
    }
    h2c_linger_close(id);
}

fn flush_h2c_external(rt: &mut Runtime) -> bool {
    let work: Vec<(u64, ObjectRef, Vec<u8>, bool)> = H2C_EXTERNALS.with(|externals| {
        externals
            .borrow_mut()
            .iter_mut()
            .filter(|(_, external)| !external.outbound.is_empty() || external.closed)
            .map(|(id, external)| {
                (
                    *id,
                    external.socket,
                    std::mem::take(&mut external.outbound),
                    external.closed,
                )
            })
            .collect()
    });
    let progressed = !work.is_empty();
    for (id, socket, bytes, closed) in work {
        if !bytes.is_empty() {
            let write = rt.object_get(socket, "write");
            if rt.is_callable(&write) {
                let buffer = crate::net::net_buffer_from_bytes(rt, &bytes);
                let _ = rt.call_function(write, Value::Object(socket), vec![buffer]);
            }
        }
        if closed {
            H2C_EXTERNALS.with(|externals| externals.borrow_mut().remove(&id));
            let end = rt.object_get(socket, "end");
            if rt.is_callable(&end) {
                let _ = rt.call_function(end, Value::Object(socket), Vec::new());
            }
        }
    }
    progressed
}

fn adopt_h2c_external_connection(
    rt: &mut Runtime,
    server_obj: ObjectRef,
    realm: usize,
    socket: ObjectRef,
) {
    let id = NEXT_H2C_EXTERNAL.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    H2C_EXTERNALS.with(|externals| {
        externals.borrow_mut().insert(
            id,
            H2cExternal {
                socket,
                inbound: std::collections::VecDeque::new(),
                outbound: Vec::new(),
                eof: false,
                closed: false,
            },
        )
    });
    let on_data = make_callable_rooted(
        rt,
        "http2.server.external.data",
        vec![socket],
        move |rt, args| {
            let bytes = args
                .first()
                .map(|chunk| crate::net::extract_bytes_pub(rt, chunk))
                .unwrap_or_default();
            H2C_EXTERNALS.with(|externals| {
                if let Some(external) = externals.borrow_mut().get_mut(&id) {
                    external.inbound.extend(bytes);
                }
            });
            Ok(Value::Undefined)
        },
    );
    let on_end = make_callable_rooted(
        rt,
        "http2.server.external.end",
        vec![socket],
        move |_rt, _args| {
            H2C_EXTERNALS.with(|externals| {
                if let Some(external) = externals.borrow_mut().get_mut(&id) {
                    external.eof = true;
                }
            });
            Ok(Value::Undefined)
        },
    );
    let on = rt.object_get(socket, "on");
    if rt.is_callable(&on) {
        for (event, listener) in [("data", on_data), ("end", on_end), ("close", on_end)] {
            let _ = rt.call_function(
                on.clone(),
                Value::Object(socket),
                vec![sval(event), Value::Object(listener)],
            );
        }
    }
    let error_noop = make_callable(rt, "http2.server.external.error", |_rt, _args| {
        Ok(Value::Undefined)
    });
    if rt.is_callable(&on) {
        let _ = rt.call_function(
            on,
            Value::Object(socket),
            vec![sval("error"), Value::Object(error_noop)],
        );
    }
    let prior = rt.enter_realm(realm);
    let session = make_server_session(rt, id);
    rt.object_set(session, "socket".into(), Value::Object(socket));
    rt.object_set(session, "__h2_kSocket".into(), Value::Object(socket));
    let conn = new_server_h2_connection(rt, server_obj);
    H2C_CONNS.with(|v| {
        v.borrow_mut().push(Some(H2cConn {
            stream_id: id,
            conn,
            server_obj,
            session,
            realm,
            timeout_generation: 0,
            timeout_ms: 0,
            live_streams: HashMap::new(),
        }))
    });
    h2_attach_session_error(rt, server_obj, session);
    net_emit(rt, server_obj, "session", vec![Value::Object(session)]);
    rt.exit_realm(prior);
}

fn h2_stream_server_lax_single_value(rt: &mut Runtime, stream: ObjectRef) -> bool {
    let Value::Number(conn_index) = rt.object_get(stream, "__h2_conn_index") else {
        return false;
    };
    let server = H2C_CONNS.with(|connections| {
        connections
            .borrow()
            .get(conn_index as usize)
            .and_then(|slot| slot.as_ref())
            .map(|connection| connection.server_obj)
    });
    let Some(server) = server else { return false };
    let Value::Object(options) = rt.object_get(server, "__h2_server_options") else {
        return false;
    };
    matches!(
        rt.object_get(options, "strictSingleValueFields"),
        Value::Boolean(false)
    )
}

pub(crate) fn new_server_h2_connection(
    rt: &mut Runtime,
    server_obj: ObjectRef,
) -> rusty_http2_conn::Http2Connection {
    let mut conn = rusty_http2_conn::Http2Connection::new();

    let session_memory_mb = match rt.object_get(server_obj, "__h2_server_options") {
        Value::Object(options) => match rt.object_get(options, "maxSessionMemory") {
            Value::Number(mb) if mb.is_finite() && mb >= 0.0 => mb,
            _ => 10.0,
        },
        _ => 10.0,
    };
    conn.set_session_memory_limit(Some((session_memory_mb * 1_000_000.0) as usize));

    if let Value::Object(options) = rt.object_get(server_obj, "__h2_server_options") {
        if let Ok(settings) = crate::node_stubs::http2_connect_settings(rt, Some(options)) {
            let frame_settings: Vec<rusty_http2_codec::Setting> = settings
                .iter()
                .map(|(id, value)| rusty_http2_codec::Setting {
                    id: *id,
                    value: *value,
                })
                .collect();
            conn.set_local_settings(frame_settings);
        }
    }
    if let Value::Number(max) = rt.object_get(server_obj, "__h2_max_settings") {
        conn.set_max_settings(max as usize);
    }
    let list_size = match rt.object_get(server_obj, "__h2_max_header_list_size") {
        Value::Number(size) => Some(size as usize),
        _ => None,
    };
    let pairs = match rt.object_get(server_obj, "__h2_max_header_list_pairs") {
        Value::Number(pairs) => Some(pairs as usize),
        _ => None,
    };
    conn.set_inbound_header_limits(list_size, pairs);
    conn
}

struct H2cConn {
    stream_id: u64,
    conn: rusty_http2_conn::Http2Connection,
    server_obj: ObjectRef,
    session: ObjectRef,
    realm: usize,

    timeout_generation: u64,
    timeout_ms: u64,
    live_streams: HashMap<u32, (ObjectRef, ObjectRef)>,
}
struct PendingH2Response {
    agent_id: AgentId,
    conn_index: usize,
    stream_id: u32,
    stream: ObjectRef,
}
struct PendingH2Push {
    agent_id: AgentId,
    conn_index: usize,
    parent_stream_id: u32,
    promised_stream_id: Option<u32>,
    stream: ObjectRef,
    headers: Vec<(String, String)>,
}
thread_local! {
    static H2C_CONNS: RefCell<Vec<Option<H2cConn>>> = const { RefCell::new(Vec::new()) };
    static PENDING_H2_RESPONSES: RefCell<Vec<PendingH2Response>> = const { RefCell::new(Vec::new()) };
    static PENDING_H2_PUSHES: RefCell<Vec<PendingH2Push>> = const { RefCell::new(Vec::new()) };
}

fn h2_server_timeout_ms(rt: &Runtime, server: ObjectRef) -> u64 {
    match rt.object_get(server, "timeout") {
        Value::Number(timeout) if timeout.is_finite() && timeout > 0.0 => {
            timeout.floor().min(u64::MAX as f64) as u64
        }
        _ => 0,
    }
}

fn arm_h2c_server_timeout(
    rt: &mut Runtime,
    server: ObjectRef,
    session: ObjectRef,
    generation: u64,
    timeout_ms: u64,
) {
    if timeout_ms == 0 {
        return;
    }
    let fire = make_callable_rooted(
        rt,
        "http2.server.timeout",
        vec![server, session],
        move |rt, _args| {
            let current = H2C_CONNS.with(|connections| {
                connections.borrow().iter().flatten().any(|connection| {
                    connection.server_obj == server
                        && connection.session == session
                        && connection.timeout_generation == generation
                        && connection.timeout_ms == timeout_ms
                })
            });
            if current {

                if !net_emit(rt, server, "timeout", vec![Value::Object(session)]) {
                    let _ = destroy_h2c_server_session(rt, session);
                }
            }
            Ok(Value::Undefined)
        },
    );
    let timer = rt.global_get("setTimeout");
    if rt.is_callable(&timer) {
        let _ = rt.call_function(
            timer,
            Value::Undefined,
            vec![Value::Object(fire), Value::Number(timeout_ms as f64)],
        );
    }
}

fn refresh_h2c_server_timeouts(rt: &mut Runtime) {
    let arms = H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        connections
            .iter_mut()
            .flatten()
            .filter_map(|connection| {
                let timeout_ms = h2_server_timeout_ms(rt, connection.server_obj);
                if connection.timeout_ms == timeout_ms {
                    return None;
                }
                connection.timeout_ms = timeout_ms;
                connection.timeout_generation = connection.timeout_generation.wrapping_add(1);
                Some((
                    connection.server_obj,
                    connection.session,
                    connection.timeout_generation,
                    timeout_ms,
                ))
            })
            .collect::<Vec<_>>()
    });
    for (server, session, generation, timeout_ms) in arms {
        arm_h2c_server_timeout(rt, server, session, generation, timeout_ms);
    }
}

fn touch_h2c_server_timeout(rt: &mut Runtime, conn_index: usize) {
    let arm = H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let connection = connections.get_mut(conn_index)?.as_mut()?;
        if connection.timeout_ms == 0 {
            return None;
        }
        connection.timeout_generation = connection.timeout_generation.wrapping_add(1);
        Some((
            connection.server_obj,
            connection.session,
            connection.timeout_generation,
            connection.timeout_ms,
        ))
    });
    if let Some((server, session, generation, timeout_ms)) = arm {
        arm_h2c_server_timeout(rt, server, session, generation, timeout_ms);
    }
}

fn h2_add_listener(rt: &mut Runtime, emitter: ObjectRef, event: &str, listener: ObjectRef) {
    if let Value::Object(on) = rt.object_get(emitter, "on") {
        let _ = rt.call_function(
            Value::Object(on),
            Value::Object(emitter),
            vec![sval(event), Value::Object(listener)],
        );
    }
}

fn h2_attach_session_error(rt: &mut Runtime, server: ObjectRef, session: ObjectRef) {
    rt.set_engine_sentinel(session, "__h2_owning_server", Value::Object(server));
    let listener = make_callable(rt, "sessionOnError", |rt, args| {
        let Value::Object(session) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if let Value::Object(server) = rt.object_get(session, "__h2_owning_server") {
            let error = args.first().cloned().unwrap_or(Value::Undefined);
            net_emit(
                rt,
                server,
                "sessionError",
                vec![error, Value::Object(session)],
            );
        }
        Ok(Value::Undefined)
    });
    h2_add_listener(rt, session, "error", listener);
}

fn make_server_session_socket(rt: &mut Runtime, session: ObjectRef) -> ObjectRef {
    let socket = new_object(rt);
    install_emitter(rt, socket);
    rt.object_set(socket, "destroyed".into(), Value::Boolean(false));
    rt.set_engine_sentinel(socket, "__h2_session", Value::Object(session));
    register_method(rt, socket, "destroy", |rt, args| {
        let Value::Object(socket) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) {
            return Ok(Value::Object(socket));
        }
        rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
        if let Value::Object(session) = rt.object_get(socket, "__h2_session") {
            destroy_h2c_server_session(rt, session);
        }
        let error = args
            .first()
            .filter(|value| !matches!(value, Value::Undefined | Value::Null))
            .cloned();
        rt.enqueue_macrotask_rooted("http2.server.socket.close", vec![socket], move |rt| {
            if let Some(error) = error {
                net_emit(rt, socket, "error", vec![error]);
            }
            net_emit(rt, socket, "close", vec![Value::Boolean(false)]);
            Ok(())
        });
        Ok(Value::Object(socket))
    });
    for noop in ["setTimeout", "setNoDelay", "setKeepAlive", "ref", "unref"] {
        register_method(rt, socket, noop, |rt, _args| Ok(rt.current_this()));
    }

    let on_error = make_callable(rt, "socketOnError", |rt, args| {
        let Value::Object(socket) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if let Value::Object(session) = rt.object_get(socket, "__h2_session") {
            if let Value::Object(destroy) = rt.object_get(session, "destroy") {
                let error = args.first().cloned().unwrap_or(Value::Undefined);
                rt.call_function(Value::Object(destroy), Value::Object(session), vec![error])?;
            }
        }
        Ok(Value::Undefined)
    });
    h2_add_listener(rt, socket, "error", on_error);
    rt.object_set(session, "socket".into(), Value::Object(socket));

    rt.object_set(session, "__h2_kSocket".into(), Value::Object(socket));
    socket
}

fn destroy_h2c_server_session(rt: &mut Runtime, session: ObjectRef) -> bool {
    let removed = H2C_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let index = connections.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|connection| connection.session == session)
        })?;
        let connection = connections[index].take()?;
        Some((
            index,
            connection.stream_id,
            connection.live_streams.into_values().collect::<Vec<_>>(),
        ))
    });
    let Some((index, stream_id, live_streams)) = removed else {
        return false;
    };

    h2c_close(stream_id);
    PENDING_H2_RESPONSES.with(|pending| {
        pending
            .borrow_mut()
            .retain(|response| response.conn_index != index);
    });
    PENDING_H2_PUSHES.with(|pending| {
        pending.borrow_mut().retain(|push| push.conn_index != index);
    });
    for (stream, request) in live_streams {

        if !matches!(rt.object_get(stream, "__resp_ended"), Value::Boolean(true))
            && !matches!(rt.object_get(stream, "aborted"), Value::Boolean(true))
        {
            rt.object_set(stream, "aborted".into(), Value::Boolean(true));
            net_emit(rt, stream, "aborted", Vec::new());
        }
        rt.object_set(stream, "session".into(), Value::Undefined);
        rt.set_engine_sentinel(stream, "__h2_stream_closed", Value::Boolean(true));
        rt.set_engine_sentinel(stream, "__h2_session_destroyed", Value::Boolean(true));
        rt.object_set(stream, "closed".into(), Value::Boolean(true));

        set_stream_destroyed(rt, stream, Value::Boolean(true));
        rt.object_set(request, "stream".into(), Value::Undefined);
        notify_server_stream_close(rt, stream);
    }

    if !matches!(rt.object_get(session, "closed"), Value::Boolean(true)) {
        rt.object_set(session, "closed".into(), Value::Boolean(true));
        rt.object_set(session, "destroyed".into(), Value::Boolean(true));
        rt.enqueue_macrotask_rooted("http2.server.session.close", vec![session], move |rt| {
            net_emit(rt, session, "close", Vec::new());
            Ok(())
        });
    }
    true
}

pub fn collect_roots(roots: &mut Vec<ObjectRef>) {
    H2_SERVERS.with(|v| {
        for s in v.borrow().iter().flatten() {
            roots.push(s.server_obj);
        }
    });
    H2C_CONNS.with(|v| {
        for c in v.borrow().iter().flatten() {
            roots.push(c.server_obj);
            roots.push(c.session);
            for (stream, request) in c.live_streams.values() {
                roots.push(*stream);
                roots.push(*request);
            }
        }
    });
    PENDING_H2_RESPONSES.with(|v| {
        for response in v.borrow().iter() {
            roots.push(response.stream);
        }
    });
    PENDING_H2_PUSHES.with(|v| {
        for push in v.borrow().iter() {
            roots.push(push.stream);
        }
    });
}

pub fn collect_roots_for_runtime(_rt: &Runtime, roots: &mut Vec<ObjectRef>) {
    collect_roots(roots);
}

fn h2c_session_has_live_work(session: ObjectRef) -> bool {
    H2C_CONNS.with(|connections| {
        connections.borrow().iter().flatten().any(|connection| {
            connection.session == session
                && (!connection.live_streams.is_empty() || connection.conn.has_pending_send())
        })
    })
}

fn finish_h2c_graceful_closes(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let sessions: Vec<ObjectRef> = H2C_CONNS.with(|connections| {
        connections
            .borrow()
            .iter()
            .flatten()
            .map(|connection| connection.session)
            .collect()
    });
    let mut fired = false;
    for session in sessions {
        if !matches!(
            rt.object_get(session, "__h2_graceful_close"),
            Value::Boolean(true)
        ) || h2c_session_has_live_work(session)
        {
            continue;
        }
        rt.set_engine_sentinel(session, "__h2_graceful_close", Value::Boolean(false));
        destroy_h2c_server_session(rt, session);
        h2_cancel_server_pings(rt, session)?;
        net_emit(rt, session, "close", Vec::new());
        fired = true;
    }
    Ok(fired)
}

pub fn server_poll(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let mut fired = flush_h2c_external(rt);
    fired |= finish_h2c_graceful_closes(rt)?;
    fired |= flush_h2c_sockets();

    let agent_id = rt.agent_id();
    let completed: Vec<(usize, u32, ObjectRef)> = PENDING_H2_RESPONSES.with(|v| {
        v.borrow()
            .iter()
            .filter(|response| {
                response.agent_id == agent_id
                    && matches!(
                        rt.object_get(response.stream, "__resp_ended"),
                        Value::Boolean(true)
                    )
            })
            .map(|response| (response.conn_index, response.stream_id, response.stream))
            .collect()
    });
    if !completed.is_empty() {
        PENDING_H2_RESPONSES.with(|v| {
            v.borrow_mut().retain(|response| {
                !completed
                    .iter()
                    .any(|(_, _, stream)| *stream == response.stream)
            });
        });
        for (conn_index, stream_id, stream) in completed {
            let (status, headers, body) = extract_response(rt, stream);
            let body = response_body_for_stream(rt, stream, body);
            let trailers = server_stream_trailers(rt, stream);
            H2C_CONNS.with(|v| {
                if let Some(conn) = v
                    .borrow_mut()
                    .get_mut(conn_index)
                    .and_then(|slot| slot.as_mut())
                {
                    let flushed = match rt.object_get(stream, "__h2_body_flushed_len") {
                        Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
                        _ => 0,
                    };
                    let suffix = body.get(flushed.min(body.len())..).unwrap_or(&[]);
                    let committed = matches!(
                        rt.object_get(stream, "__h2_headers_committed"),
                        Value::Boolean(true)
                    );
                    if server_trailers_exceed_frame(&trailers) {
                        let mut frames = if committed {
                            conn.conn.write_response(stream_id, suffix)
                        } else {
                            let mut frames = conn.conn.start_response(stream_id, status, &headers);
                            frames.extend_from_slice(&conn.conn.write_response(stream_id, &body));
                            frames
                        };
                        frames
                            .extend_from_slice(&rusty_http2_codec::encode_rst_stream(stream_id, 0));
                        frames.extend_from_slice(&rusty_http2_codec::encode_goaway(
                            stream_id,
                            0,
                            &[],
                        ));
                        let _ = h2c_write(conn.stream_id, &frames);
                        return;
                    }
                    let head_finished = matches!(
                        rt.object_get(stream, "__h2_head_finished"),
                        Value::Boolean(true)
                    );
                    let frames = if head_finished {
                        Vec::new()
                    } else if matches!(
                        rt.object_get(stream, "__h2_headers_committed"),
                        Value::Boolean(true)
                    ) {
                        if trailers.is_empty() {
                            conn.conn.finish_response(stream_id, suffix)
                        } else {
                            conn.conn
                                .finish_response_with_trailers(stream_id, suffix, &trailers)
                        }
                    } else if trailers.is_empty() {
                        conn.conn.respond(stream_id, status, &headers, &body)
                    } else {
                        let mut frames = conn.conn.start_response(stream_id, status, &headers);
                        frames.extend_from_slice(
                            &conn
                                .conn
                                .finish_response_with_trailers(stream_id, &body, &trailers),
                        );
                        frames
                    };
                    let _ = h2c_write(conn.stream_id, &frames);
                }
            });
            let oversize = server_trailers_exceed_frame(&trailers);
            if oversize {
                fail_server_stream_frame_size(rt, stream, stream_id);
            }
            close_server_stream(rt, stream);
            retire_h2c_live_stream(conn_index, stream_id);
            if oversize {
                destroy_h2c_conn_at(rt, conn_index);
            }
        }
    }

    let servers: Vec<(u64, ObjectRef, usize)> = H2_SERVERS.with(|v| {
        v.borrow()
            .iter()
            .filter_map(|s| s.as_ref().map(|s| (s.listener, s.server_obj, s.realm)))
            .collect()
    });
    for (lid, server_obj, realm) in &servers {
        if let Ok(Some((cid, _))) = rusty_sockets::listener_try_accept(*lid) {
            let _ = rusty_sockets::stream_set_nonblocking(cid, true);
            let prior = rt.enter_realm(*realm);
            let session = make_server_session(rt, cid);
            let conn = new_server_h2_connection(rt, *server_obj);
            H2C_CONNS.with(|v| {
                v.borrow_mut().push(Some(H2cConn {
                    stream_id: cid,
                    conn,
                    server_obj: *server_obj,
                    session,
                    realm: *realm,
                    timeout_generation: 0,
                    timeout_ms: 0,
                    live_streams: HashMap::new(),
                }))
            });
            let socket = make_server_session_socket(rt, session);
            net_emit(rt, *server_obj, "connection", vec![Value::Object(socket)]);
            h2_attach_session_error(rt, *server_obj, session);
            net_emit(rt, *server_obj, "session", vec![Value::Object(session)]);
            rt.exit_realm(prior);
        }
    }

    refresh_h2c_server_timeouts(rt);

    let ids: Vec<usize> = H2C_CONNS.with(|v| {
        (0..v.borrow().len())
            .filter(|i| v.borrow()[*i].is_some())
            .collect()
    });

    for i in ids {
        let cid = H2C_CONNS.with(|v| {
            v.borrow()
                .get(i)
                .and_then(|x| x.as_ref())
                .map(|c| c.stream_id)
        });
        let cid = match cid {
            Some(c) => c,
            None => continue,
        };
        let chunk = match h2c_try_read(cid, 65536) {
            Ok(Some(b)) if b.is_empty() => {

                h2c_close(cid);
                let live_streams = H2C_CONNS.with(|connections| {
                    connections
                        .borrow_mut()
                        .get_mut(i)
                        .and_then(Option::take)
                        .map(|connection| connection.live_streams.into_values().collect::<Vec<_>>())
                        .unwrap_or_default()
                });
                PENDING_H2_RESPONSES.with(|pending| {
                    pending
                        .borrow_mut()
                        .retain(|response| response.conn_index != i);
                });
                PENDING_H2_PUSHES.with(|pending| {
                    pending.borrow_mut().retain(|push| push.conn_index != i);
                });
                for (stream, request) in live_streams {
                    rt.set_engine_sentinel(
                        request,
                        "__h2_compat_body_delivered",
                        Value::Boolean(true),
                    );
                    rt.object_set(request, "aborted".into(), Value::Boolean(true));
                    rt.object_set(request, "complete".into(), Value::Boolean(true));
                    net_emit(rt, request, "aborted", Vec::new());
                    net_emit(rt, request, "close", Vec::new());
                    close_server_stream(rt, stream);
                }
                continue;
            }
            Ok(Some(b)) => b,
            _ => continue,
        };
        fired = true;
        let mut bad_client_magic = false;
        let mut remote_settings_frames = 0u32;
        let mut session_error: Option<i32> = None;
        let mut settings_acks = 0u32;
        let mut data_chunks: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut settings_pending_after = 0usize;
        let mut drained_after_close = false;

        let (
            server_obj,
            realm,
            socket_stream_id,
            session,
            remote_settings,
            header_events,
            requests,
            reset_streams,
        ) = H2C_CONNS.with(|v| {
            let mut b = v.borrow_mut();
            let c = match b.get_mut(i).and_then(|x| x.as_mut()) {
                Some(c) => c,
                None => {
                    return (
                        None,
                        0usize,
                        0u64,
                        None,
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            let feed = match c.conn.feed(&chunk) {
                Ok(f) => f,
                Err(error) => {
                    bad_client_magic = error.contains("connection preface");
                    return (
                        Some(c.server_obj),
                        c.realm,
                        c.stream_id,
                        Some(c.session),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            };
            if !feed.outbound.is_empty() {
                let _ = h2c_write(c.stream_id, &feed.outbound);
            }

            drained_after_close = c.live_streams.is_empty() && !c.conn.has_pending_send();
            remote_settings_frames = feed.remote_settings_frames;
            session_error = feed.session_error;
            settings_acks = feed.settings_acks;
            data_chunks = feed.data_chunks.clone();
            settings_pending_after = c.conn.pending_settings_acks();
            (
                Some(c.server_obj),
                c.realm,
                c.stream_id,
                Some(c.session),
                feed.remote_settings,
                feed.headers,
                feed.requests,
                feed.reset_streams
                    .into_iter()
                    .zip(feed.reset_codes)
                    .collect::<Vec<_>>(),
            )
        });
        let server_obj = match server_obj {
            Some(s) => s,
            None => continue,
        };
        if drained_after_close
            && matches!(
                rt.object_get(server_obj, "__h2_server_closed"),
                Value::Boolean(true)
            )
        {
            let retired = H2C_CONNS.with(|v| {
                let mut b = v.borrow_mut();
                let slot = b.get_mut(i)?;
                let ready = slot
                    .as_ref()
                    .is_some_and(|c| c.live_streams.is_empty() && !c.conn.has_pending_send());
                if ready {
                    slot.take().map(|c| c.stream_id)
                } else {
                    None
                }
            });
            if let Some(stream_id) = retired {
                h2c_close(stream_id);
                continue;
            }
        }

        if let (true, Some(session)) = (settings_acks > 0, session) {
            let prior = rt.enter_realm(realm);
            for _ in 0..settings_acks {
                h2_server_settings_acked(rt, session)?;
            }
            rt.object_set(
                session,
                "pendingSettingsAck".into(),
                Value::Boolean(settings_pending_after > 0),
            );
            rt.exit_realm(prior);
        }

        if let (Some(code), Some(session)) = (session_error, session) {
            let prior = rt.enter_realm(realm);
            let error = crate::node_stubs::make_nghttp_error(rt, code);
            net_emit(rt, session, "error", vec![error]);
            destroy_h2c_server_session(rt, session);
            rt.exit_realm(prior);
            continue;
        }
        if bad_client_magic {
            if let Some(session) = session {
                let prior = rt.enter_realm(realm);
                let error = crate::node_stubs::make_nghttp_error(rt, -903);
                net_emit(rt, session, "error", vec![error]);
                destroy_h2c_server_session(rt, session);
                rt.exit_realm(prior);
            }
            continue;
        }
        if let Some(session) = session {
            if remote_settings_frames > 0 {
                let settings = match rt.object_get(session, "remoteSettings") {
                    Value::Object(settings) => settings,
                    _ => crate::node_stubs::http2_settings_object(rt, true),
                };
                for setting in &remote_settings {
                    if let Some(name) = crate::node_stubs::http2_setting_name(setting.id) {
                        let value = if matches!(name, "enablePush" | "enableConnectProtocol") {
                            Value::Boolean(setting.value != 0)
                        } else {
                            Value::Number(setting.value as f64)
                        };
                        rt.object_set(settings, name.into(), value);
                    }
                }
                rt.object_set(session, "remoteSettings".into(), Value::Object(settings));
                for _ in 0..remote_settings_frames {
                    net_emit(rt, session, "remoteSettings", vec![Value::Object(settings)]);
                }
            }
        }

        let prior = rt.enter_realm(realm);
        touch_h2c_server_timeout(rt, i);
        rt.exit_realm(prior);
        for (stream_id, reset_code) in reset_streams {
            let reset = H2C_CONNS.with(|connections| {
                connections
                    .borrow_mut()
                    .get_mut(i)
                    .and_then(|slot| slot.as_mut())
                    .and_then(|connection| connection.live_streams.remove(&stream_id))
            });
            let Some((stream, request)) = reset else {
                continue;
            };
            rt.set_engine_sentinel(request, "__h2_compat_body_delivered", Value::Boolean(true));
            rt.object_set(request, "aborted".into(), Value::Boolean(true));
            rt.object_set(request, "complete".into(), Value::Boolean(true));
            net_emit(rt, request, "aborted", Vec::new());
            net_emit(rt, request, "close", Vec::new());

            rt.object_set(stream, "rstCode".into(), Value::Number(reset_code as f64));
            if !matches!(rt.object_get(stream, "__resp_ended"), Value::Boolean(true))
                && !matches!(rt.object_get(stream, "aborted"), Value::Boolean(true))
            {
                rt.object_set(stream, "aborted".into(), Value::Boolean(true));
                net_emit(rt, stream, "aborted", Vec::new());
            }
            report_server_stream_close_code(rt, stream, reset_code);
            close_server_stream(rt, stream);
            PENDING_H2_RESPONSES.with(|pending| {
                pending
                    .borrow_mut()
                    .retain(|response| response.stream != stream);
            });
        }
        let server_is_open = H2_SERVERS.with(|servers| {
            servers
                .borrow()
                .iter()
                .flatten()
                .any(|server| server.server_obj == server_obj)
        });

        let server_is_open = server_is_open
            || !matches!(
                rt.object_get(server_obj, "__h2_server_closed"),
                Value::Boolean(true)
            );
        if !server_is_open {
            let retired = H2C_CONNS.with(|connections| {
                let mut connections = connections.borrow_mut();
                let Some(slot) = connections.get_mut(i) else {
                    return None;
                };
                if slot.as_ref().is_some_and(|connection| {
                    connection.live_streams.is_empty() && !connection.conn.has_pending_send()
                }) {
                    slot.take()
                } else {
                    None
                }
            });
            if let Some(connection) = retired {
                h2c_close(connection.stream_id);
            }
        }
        for headers in header_events {

            if let Value::Number(max) = rt.object_get(server_obj, "__h2_max_concurrent_streams") {
                let refused = H2C_CONNS.with(|connections| {
                    let mut connections = connections.borrow_mut();
                    let Some(connection) = connections.get_mut(i).and_then(|slot| slot.as_mut())
                    else {
                        return false;
                    };
                    if connection.live_streams.len() as f64 >= max {
                        let frame = rusty_http2_codec::encode_rst_stream(headers.stream_id, 7);
                        let _ = h2c_write(connection.stream_id, &frame);
                        true
                    } else {
                        false
                    }
                });
                if refused {
                    continue;
                }
            }
            let prior = rt.enter_realm(realm);
            let hobj = h2_received_headers_object(rt);
            for (k, v) in &headers.headers {
                h2_set_received_header(rt, hobj, k, sval(v));
            }
            h2_set_sensitive_headers(rt, hobj, &headers.sensitive);
            let raw_headers = h2_raw_headers_array(rt, &headers.headers);
            let stream = make_server_stream(rt);
            if let Some((_, authority)) = headers
                .headers
                .iter()
                .find(|(name, _)| name == ":authority")
            {
                rt.set_engine_sentinel(stream, "__h2_request_authority", sval(authority));
            }
            let (session, push_allowed) = H2C_CONNS.with(|connections| {
                connections
                    .borrow()
                    .get(i)
                    .and_then(|slot| slot.as_ref())
                    .map(|connection| {
                        (
                            Some(connection.session),
                            connection.conn.peer_push_enabled(),
                        )
                    })
                    .unwrap_or((None, true))
            });
            if let Some(session) = session {
                rt.object_set(stream, "session".into(), Value::Object(session));
            }
            rt.object_set(stream, "pushAllowed".into(), Value::Boolean(push_allowed));
            rt.object_set(stream, "id".into(), Value::Number(headers.stream_id as f64));
            rt.set_engine_sentinel(stream, "__h2_conn_index", Value::Number(i as f64));
            rt.set_engine_sentinel(
                stream,
                "__h2_stream_id",
                Value::Number(headers.stream_id as f64),
            );

            rt.object_set(
                stream,
                "endAfterHeaders".into(),
                Value::Boolean(headers.flags & rusty_http2_codec::FLAG_END_STREAM != 0),
            );
            rt.set_engine_sentinel(
                stream,
                "__h2_request_is_head",
                Value::Boolean(
                    headers.headers.iter().any(|(name, value)| {
                        name == ":method" && value.eq_ignore_ascii_case("HEAD")
                    }),
                ),
            );
            let response_socket =
                crate::net::make_protocol_owned_socket(rt, socket_stream_id, realm);
            rt.set_engine_sentinel(
                response_socket,
                "__h2_compat_proxy_socket",
                Value::Boolean(true),
            );
            rt.set_engine_sentinel(response_socket, "__h2_compat_stream", Value::Object(stream));
            rt.object_set(response_socket, "_server".into(), Value::Object(server_obj));
            if let Some(session) = session {
                rt.set_engine_sentinel(response_socket, "__h2_session", Value::Object(session));
            }
            rt.object_set(stream, "socket".into(), Value::Object(response_socket));
            rt.object_set(stream, "connection".into(), Value::Object(response_socket));
            let strict_field_whitespace_validation = !matches!(
                rt.object_get(server_obj, "__h2_strict_field_whitespace_validation"),
                Value::Boolean(false)
            );
            let request = make_compat_request(
                rt,
                &headers.headers,
                response_socket,
                strict_field_whitespace_validation,
            );

            let custom_response = match rt.object_get(server_obj, "__h2_response_class") {
                Value::Object(class) => Some(class),
                _ => None,
            };
            let custom_request = match rt.object_get(server_obj, "__h2_request_class") {
                Value::Object(class) => Some(class),
                _ => None,
            };
            h2_adopt_compat_class(rt, stream, "Http2ServerResponse", custom_response);
            h2_adopt_compat_class(rt, request, "Http2ServerRequest", custom_request);
            rt.object_set(request, "stream".into(), Value::Object(stream));
            if let Some(proxy) = h2_compat_socket_proxy(rt, stream, session, response_socket) {
                rt.object_set(request, "socket".into(), Value::Object(proxy));
                rt.object_set(request, "connection".into(), Value::Object(proxy));
            }
            rt.set_engine_sentinel(stream, "__h2_compat_request", Value::Object(request));
            rt.set_engine_sentinel(request, "__h2_compat_response", Value::Object(stream));
            rt.object_set(stream, "stream".into(), Value::Object(stream));
            rt.object_set(stream, "req".into(), Value::Object(request));
            H2C_CONNS.with(|v| {
                if let Some(conn) = v.borrow_mut().get_mut(i).and_then(|slot| slot.as_mut()) {
                    conn.live_streams
                        .insert(headers.stream_id, (stream, request));
                }
            });
            let is_connect = headers
                .headers
                .iter()
                .any(|(name, value)| name == ":method" && value == "CONNECT");
            let expects_continue = headers.headers.iter().any(|(name, value)| {
                name.eq_ignore_ascii_case("expect") && value.eq_ignore_ascii_case("100-continue")
            });
            if is_connect {

                let handled = net_emit(
                    rt,
                    server_obj,
                    "connect",
                    vec![Value::Object(request), Value::Object(stream)],
                );
                if !handled && crate::net::net_listener_count(rt, server_obj, "request") > 0 {
                    rt.object_set(
                        stream,
                        "__cruft_http2_status_code".into(),
                        Value::Number(405.0),
                    );
                    let end = rt.object_get(stream, "end");
                    if rt.is_callable(&end) {
                        let _ = rt.call_function(end, Value::Object(stream), Vec::new());
                    }
                }
            }
            net_emit_result(
                rt,
                server_obj,
                "stream",
                vec![
                    Value::Object(stream),
                    Value::Object(hobj),
                    Value::Number(headers.flags as f64),
                    Value::Object(raw_headers),
                ],
            )?;
            if let Some(session) = session {
                net_emit_result(
                    rt,
                    session,
                    "stream",
                    vec![
                        Value::Object(stream),
                        Value::Object(hobj),
                        Value::Number(headers.flags as f64),
                        Value::Object(raw_headers),
                    ],
                )?;
            }

            let other_expectation = headers.headers.iter().any(|(name, value)| {
                name == "expect" && !value.eq_ignore_ascii_case("100-continue")
            });
            let compat_server = crate::net::net_listener_count(rt, server_obj, "request") > 0
                || crate::net::net_listener_count(rt, server_obj, "checkExpectation") > 0;
            if !is_connect && other_expectation && compat_server {
                rt.set_engine_sentinel(stream, "__h2_compat_mode", Value::Object(server_obj));
                if crate::net::net_listener_count(rt, server_obj, "checkExpectation") > 0 {
                    net_emit_result(
                        rt,
                        server_obj,
                        "checkExpectation",
                        vec![Value::Object(request), Value::Object(stream)],
                    )?;
                } else {
                    rt.set_engine_sentinel(
                        stream,
                        "__cruft_http2_status_code",
                        Value::Number(417.0),
                    );
                    let end = rt.object_get(stream, "end");
                    if rt.is_callable(&end) {
                        rt.call_function(end, Value::Object(stream), Vec::new())?;
                    }
                }
            } else if !is_connect
                && expects_continue
                && crate::net::net_listener_count(rt, server_obj, "checkContinue") > 0
            {
                net_emit_result(
                    rt,
                    server_obj,
                    "checkContinue",
                    vec![Value::Object(request), Value::Object(stream)],
                )?;
            } else if !is_connect {
                if expects_continue {
                    let write_continue = rt.object_get(stream, "writeContinue");
                    if rt.is_callable(&write_continue) {
                        let _ = rt.call_function(write_continue, Value::Object(stream), Vec::new());
                    }
                }

                if crate::net::net_listener_count(rt, server_obj, "request") > 0 {
                    rt.set_engine_sentinel(stream, "__h2_compat_mode", Value::Object(server_obj));
                }
                net_emit_result(
                    rt,
                    server_obj,
                    "request",
                    vec![Value::Object(request), Value::Object(stream)],
                )?;

                if matches!(
                    rt.object_get(stream, "__h2_request_is_head"),
                    Value::Boolean(true)
                ) && matches!(rt.object_get(stream, "headersSent"), Value::Boolean(true))
                    && !matches!(rt.object_get(stream, "writableEnded"), Value::Boolean(true))
                    && !matches!(rt.object_get(stream, "destroyed"), Value::Boolean(true))
                {
                    let end = rt.object_get(stream, "end");
                    if rt.is_callable(&end) {
                        rt.call_function(end, Value::Object(stream), Vec::new())?;
                    }
                }
            }
            if matches!(
                rt.object_get(stream, "__h2_continue_sent"),
                Value::Boolean(true)
            ) && !matches!(
                rt.object_get(stream, "__h2_continue_framed"),
                Value::Boolean(true)
            ) {
                H2C_CONNS.with(|connections| {
                    if let Some(connection) = connections
                        .borrow_mut()
                        .get_mut(i)
                        .and_then(|slot| slot.as_mut())
                    {
                        let frames = connection.conn.start_response(headers.stream_id, 100, &[]);
                        let _ = h2c_write(connection.stream_id, &frames);
                    }
                });
                rt.set_engine_sentinel(stream, "__h2_continue_framed", Value::Boolean(true));
            }

            let stream_was_closed = matches!(
                rt.object_get(stream, "__h2_stream_closed"),
                Value::Boolean(true)
            ) && !matches!(
                rt.object_get(stream, "__h2_destroy_deferred"),
                Value::Boolean(true)
            );
            if stream_was_closed {
                let close_code = server_stream_close_code(rt, stream);
                H2C_CONNS.with(|connections| {
                    if let Some(connection) = connections
                        .borrow_mut()
                        .get_mut(i)
                        .and_then(|slot| slot.as_mut())
                    {
                        let frame =
                            rusty_http2_codec::encode_rst_stream(headers.stream_id, close_code);
                        let _ = h2c_write(connection.stream_id, &frame);
                        connection.live_streams.remove(&headers.stream_id);
                    }
                });
                report_server_stream_close_code(rt, stream, close_code);
                close_server_stream(rt, stream);
            }
            if !stream_was_closed {
                let informationals = crate::http::compat_response_informationals(rt, stream);
                if !informationals.is_empty() {
                    H2C_CONNS.with(|connections| {
                        if let Some(connection) = connections
                            .borrow_mut()
                            .get_mut(i)
                            .and_then(|slot| slot.as_mut())
                        {
                            let mut frames = Vec::new();
                            for (status, fields) in informationals {
                                frames.extend_from_slice(&connection.conn.start_response(
                                    headers.stream_id,
                                    status,
                                    &fields,
                                ));
                            }
                            let _ = h2c_write(connection.stream_id, &frames);
                        }
                    });
                }
            }

            if !stream_was_closed
                && matches!(
                    rt.object_get(stream, "__h2_headers_flushed"),
                    Value::Boolean(true)
                )
                && !matches!(
                    rt.object_get(stream, "__h2_headers_committed"),
                    Value::Boolean(true)
                )
            {
                let (status, response_headers, body) = extract_response(rt, stream);
                let is_head = matches!(
                    rt.object_get(stream, "__h2_request_is_head"),
                    Value::Boolean(true)
                );
                if is_head {
                    rt.set_engine_sentinel(stream, "__h2_head_finished", Value::Boolean(true));
                }
                H2C_CONNS.with(|connections| {
                    if let Some(connection) = connections
                        .borrow_mut()
                        .get_mut(i)
                        .and_then(|slot| slot.as_mut())
                    {

                        let frames = if is_head {
                            connection.conn.respond(
                                headers.stream_id,
                                status,
                                &response_headers,
                                &[],
                            )
                        } else {
                            let mut frames = connection.conn.start_response(
                                headers.stream_id,
                                status,
                                &response_headers,
                            );
                            frames.extend_from_slice(
                                &connection.conn.write_response(headers.stream_id, &body),
                            );
                            frames
                        };
                        let _ = h2c_write(connection.stream_id, &frames);
                    }
                });
                rt.set_engine_sentinel(stream, "__h2_headers_committed", Value::Boolean(true));
                rt.set_engine_sentinel(
                    stream,
                    "__h2_body_flushed_len",
                    Value::Number(body.len() as f64),
                );
                PENDING_H2_RESPONSES.with(|pending| {
                    pending.borrow_mut().push(PendingH2Response {
                        agent_id: rt.agent_id(),
                        conn_index: i,
                        stream_id: headers.stream_id,
                        stream,
                    });
                });
            }
            rt.exit_realm(prior);
        }
        let pushes: Vec<PendingH2Push> = PENDING_H2_PUSHES.with(|pending| {
            let mut pending = pending.borrow_mut();
            let mut ready = Vec::new();
            pending.retain(|push| {
                let is_ready = push.agent_id == agent_id
                    && push.conn_index == i
                    && matches!(
                        rt.object_get(push.stream, "__resp_ended"),
                        Value::Boolean(true)
                    );
                if is_ready {
                    ready.push(PendingH2Push {
                        agent_id: push.agent_id,
                        conn_index: push.conn_index,
                        parent_stream_id: push.parent_stream_id,
                        promised_stream_id: push.promised_stream_id,
                        stream: push.stream,
                        headers: push.headers.clone(),
                    });
                }
                !is_ready
            });
            ready
        });
        for push in pushes {
            let (status, headers, body) = extract_response(rt, push.stream);
            H2C_CONNS.with(|connections| {
                if let Some(conn) = connections
                    .borrow_mut()
                    .get_mut(i)
                    .and_then(|slot| slot.as_mut())
                {
                    let frames = if let Some(promised_stream_id) = push.promised_stream_id {
                        conn.conn
                            .respond(promised_stream_id, status, &headers, &body)
                    } else {
                        let (promised_stream_id, mut frames) =
                            conn.conn.push_promise(push.parent_stream_id, &push.headers);
                        frames.extend_from_slice(&conn.conn.respond(
                            promised_stream_id,
                            status,
                            &headers,
                            &body,
                        ));
                        frames
                    };
                    let _ = h2c_write(conn.stream_id, &frames);
                }
            });
            close_server_stream(rt, push.stream);
        }

        for (sid, bytes) in data_chunks {
            let live = H2C_CONNS.with(|v| {
                v.borrow()
                    .get(i)
                    .and_then(|slot| slot.as_ref())
                    .and_then(|conn| conn.live_streams.get(&sid).copied())
            });
            let Some((stream, request)) = live else {
                continue;
            };
            let flowing = (crate::net::net_listener_count(rt, stream, "data") > 0
                || crate::net::net_listener_count(rt, request, "data") > 0)
                && !matches!(
                    rt.object_get(request, "__h2_compat_readable_paused"),
                    Value::Boolean(true)
                );
            if !flowing {
                continue;
            }
            let prior = rt.enter_realm(realm);
            let streamed = match rt.object_get(request, "__h2_compat_streamed_len") {
                Value::Number(len) => len,
                _ => 0.0,
            };
            rt.set_engine_sentinel(
                request,
                "__h2_compat_streamed_len",
                Value::Number(streamed + bytes.len() as f64),
            );
            let chunk = crate::net::net_buffer_from_bytes(rt, &bytes);
            net_emit(rt, stream, "data", vec![chunk.clone()]);
            let request_chunk = match rt.object_get(request, "__h2_compat_readable_encoding") {
                Value::String(encoding)
                    if encoding.as_str().eq_ignore_ascii_case("utf8")
                        || encoding.as_str().eq_ignore_ascii_case("utf-8") =>
                {
                    sval(&String::from_utf8_lossy(&bytes))
                }
                _ => chunk,
            };
            net_emit(rt, request, "data", vec![request_chunk]);
            rt.exit_realm(prior);
        }
        for req in requests {
            let prior = rt.enter_realm(realm);
            let Some((stream, request)) = H2C_CONNS.with(|v| {
                v.borrow()
                    .get(i)
                    .and_then(|slot| slot.as_ref())
                    .and_then(|conn| conn.live_streams.get(&req.stream_id).copied())
            }) else {
                rt.exit_realm(prior);
                continue;
            };
            if !matches!(
                rt.object_get(request, "__h2_compat_body_delivered"),
                Value::Boolean(true)
            ) {
                set_compat_request_trailers(rt, request, &req.trailers);
                let streamed = match rt.object_get(request, "__h2_compat_streamed_len") {
                    Value::Number(len) => len as usize,
                    _ => 0,
                };
                let remainder = req.body.get(streamed.min(req.body.len())..).unwrap_or(&[]);
                if remainder.is_empty() {
                    rt.set_engine_sentinel(request, "__h2_compat_pending_body", Value::Undefined);
                } else {
                    let body = crate::net::net_buffer_from_bytes(rt, remainder);
                    rt.set_engine_sentinel(request, "__h2_compat_pending_body", body);
                }
                rt.set_engine_sentinel(request, "__h2_compat_body_ready", Value::Boolean(true));
                deliver_compat_request_body(rt, request, stream);

                if !req.trailers.is_empty() {
                    let trailers = new_object(rt);
                    for (name, value) in &req.trailers {
                        rt.object_set(trailers, name.to_ascii_lowercase(), sval(value));
                    }
                    net_emit_result(
                        rt,
                        stream,
                        "trailers",
                        vec![Value::Object(trailers), Value::Number(5.0)],
                    )?;
                }
            }
            let sid = req.stream_id;
            if matches!(
                rt.object_get(stream, "__h2_destroy_deferred"),
                Value::Boolean(true)
            ) {

            } else if matches!(
                rt.object_get(stream, "__h2_destroyed"),
                Value::Boolean(true)
            ) {
                let code = if matches!(
                    rt.object_get(stream, "__h2_destroy_error"),
                    Value::Boolean(true)
                ) {
                    rusty_http2_codec::ERR_INTERNAL_ERROR
                } else {
                    0
                };
                H2C_CONNS.with(|v| {
                    if let Some(c) = v.borrow_mut().get_mut(i).and_then(|x| x.as_mut()) {
                        let frame = rusty_http2_codec::encode_rst_stream(sid, code);
                        let _ = h2c_write(c.stream_id, &frame);
                    }
                });
                close_server_stream(rt, stream);
                retire_h2c_live_stream(i, sid);
            } else if matches!(
                rt.object_get(stream, "__h2_stream_closed"),
                Value::Boolean(true)
            ) {

                let close_code = server_stream_close_code(rt, stream);
                H2C_CONNS.with(|v| {
                    if let Some(c) = v.borrow_mut().get_mut(i).and_then(|x| x.as_mut()) {
                        let frame = rusty_http2_codec::encode_rst_stream(sid, close_code);
                        let _ = h2c_write(c.stream_id, &frame);
                    }
                });
                report_server_stream_close_code(rt, stream, close_code);
                close_server_stream(rt, stream);
            } else if matches!(rt.object_get(stream, "__resp_ended"), Value::Boolean(true)) {
                let (status, headers, body) = extract_response(rt, stream);
                let body = response_body_for_stream(rt, stream, body);
                let trailers = server_stream_trailers(rt, stream);
                let oversize = server_trailers_exceed_frame(&trailers);

                let committed = matches!(
                    rt.object_get(stream, "__h2_headers_committed"),
                    Value::Boolean(true)
                );
                let head_finished = matches!(
                    rt.object_get(stream, "__h2_head_finished"),
                    Value::Boolean(true)
                );
                let flushed = match rt.object_get(stream, "__h2_body_flushed_len") {
                    Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
                    _ => 0,
                };
                H2C_CONNS.with(|v| {
                    if let Some(c) = v.borrow_mut().get_mut(i).and_then(|x| x.as_mut()) {
                        let frames = if head_finished {
                            Vec::new()
                        } else if committed && !oversize {
                            let suffix = body.get(flushed.min(body.len())..).unwrap_or(&[]);
                            if trailers.is_empty() {
                                c.conn.finish_response(sid, suffix)
                            } else {
                                c.conn.finish_response_with_trailers(sid, suffix, &trailers)
                            }
                        } else if oversize {
                            let mut frames = c.conn.start_response(sid, status, &headers);
                            frames.extend_from_slice(&c.conn.write_response(sid, &body));
                            frames.extend_from_slice(&rusty_http2_codec::encode_rst_stream(sid, 0));
                            frames.extend_from_slice(&rusty_http2_codec::encode_goaway(
                                sid,
                                0,
                                &[],
                            ));
                            frames
                        } else if trailers.is_empty() {
                            c.conn.respond(sid, status, &headers, &body)
                        } else {
                            let mut frames = c.conn.start_response(sid, status, &headers);
                            frames.extend_from_slice(
                                &c.conn.finish_response_with_trailers(sid, &body, &trailers),
                            );
                            frames
                        };
                        let _ = h2c_write(c.stream_id, &frames);
                    }
                });
                if oversize {
                    fail_server_stream_frame_size(rt, stream, sid);
                }
                close_server_stream(rt, stream);
                retire_h2c_live_stream(i, sid);
                if oversize {
                    destroy_h2c_conn_at(rt, i);
                }
            } else if matches!(
                rt.object_get(stream, "__h2_headers_flushed"),
                Value::Boolean(true)
            ) && !matches!(
                rt.object_get(stream, "__h2_headers_committed"),
                Value::Boolean(true)
            ) {
                let (status, headers, body) = extract_response(rt, stream);
                let is_head = matches!(
                    rt.object_get(stream, "__h2_request_is_head"),
                    Value::Boolean(true)
                );
                if is_head {
                    rt.set_engine_sentinel(stream, "__h2_head_finished", Value::Boolean(true));
                }
                H2C_CONNS.with(|v| {
                    if let Some(c) = v.borrow_mut().get_mut(i).and_then(|x| x.as_mut()) {

                        let frames = if is_head {
                            c.conn.respond(sid, status, &headers, &[])
                        } else {
                            let mut frames = c.conn.start_response(sid, status, &headers);
                            frames.extend_from_slice(&c.conn.write_response(sid, &body));
                            frames
                        };
                        let _ = h2c_write(c.stream_id, &frames);
                    }
                });
                rt.set_engine_sentinel(stream, "__h2_headers_committed", Value::Boolean(true));
                rt.set_engine_sentinel(
                    stream,
                    "__h2_body_flushed_len",
                    Value::Number(body.len() as f64),
                );
                PENDING_H2_RESPONSES.with(|v| {
                    v.borrow_mut().push(PendingH2Response {
                        agent_id: rt.agent_id(),
                        conn_index: i,
                        stream_id: sid,
                        stream,
                    });
                });
            } else if matches!(
                rt.object_get(stream, "__h2_headers_committed"),
                Value::Boolean(true)
            ) {
                let (_, _, body) = extract_response(rt, stream);
                let flushed = match rt.object_get(stream, "__h2_body_flushed_len") {
                    Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
                    _ => 0,
                };
                let head_finished = matches!(
                    rt.object_get(stream, "__h2_head_finished"),
                    Value::Boolean(true)
                );
                if body.len() > flushed && !head_finished {
                    let suffix = &body[flushed..];
                    H2C_CONNS.with(|v| {
                        if let Some(c) = v.borrow_mut().get_mut(i).and_then(|x| x.as_mut()) {
                            let frames = c.conn.write_response(sid, suffix);
                            let _ = h2c_write(c.stream_id, &frames);
                        }
                    });
                    rt.set_engine_sentinel(
                        stream,
                        "__h2_body_flushed_len",
                        Value::Number(body.len() as f64),
                    );
                }
            } else {
                PENDING_H2_RESPONSES.with(|v| {
                    v.borrow_mut().push(PendingH2Response {
                        agent_id: rt.agent_id(),
                        conn_index: i,
                        stream_id: sid,
                        stream,
                    });
                });
            }
            rt.exit_realm(prior);
        }
    }
    fired |= flush_h2c_live_stream_output(rt);
    fired |= flush_h2c_external(rt);
    Ok(fired)
}

fn flush_h2c_live_stream_output(rt: &mut Runtime) -> bool {
    let live: Vec<(usize, u32, ObjectRef)> = H2C_CONNS.with(|connections| {
        connections
            .borrow()
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| slot.as_ref().map(|conn| (index, conn)))
            .flat_map(|(index, conn)| {
                conn.live_streams
                    .iter()
                    .map(move |(sid, (stream, _))| (index, *sid, *stream))
                    .collect::<Vec<_>>()
            })
            .collect()
    });
    let mut progressed = false;
    for (conn_index, sid, stream) in live {
        let flag =
            |rt: &Runtime, name: &str| matches!(rt.object_get(stream, name), Value::Boolean(true));
        if flag(rt, "__resp_ended")
            || flag(rt, "__h2_head_finished")
            || flag(rt, "__h2_request_is_head")
            || flag(rt, "__h2_stream_closed")
            || flag(rt, "__h2_destroyed")
            || !flag(rt, "__h2_headers_flushed")
        {
            continue;
        }
        let committed = flag(rt, "__h2_headers_committed");
        let (status, headers, body) = extract_response(rt, stream);
        let flushed = match rt.object_get(stream, "__h2_body_flushed_len") {
            Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
            _ => 0,
        };
        if committed && body.len() <= flushed {
            continue;
        }
        H2C_CONNS.with(|connections| {
            if let Some(connection) = connections
                .borrow_mut()
                .get_mut(conn_index)
                .and_then(|slot| slot.as_mut())
            {
                let frames = if committed {
                    connection.conn.write_response(sid, &body[flushed..])
                } else {
                    let mut frames = connection.conn.start_response(sid, status, &headers);
                    frames.extend_from_slice(&connection.conn.write_response(sid, &body));
                    frames
                };
                let _ = h2c_write(connection.stream_id, &frames);
            }
        });
        rt.set_engine_sentinel(stream, "__h2_headers_committed", Value::Boolean(true));
        rt.set_engine_sentinel(
            stream,
            "__h2_body_flushed_len",
            Value::Number(body.len() as f64),
        );
        progressed = true;
    }
    progressed
}

pub fn server_liveness(rt: &Runtime) -> bool {

    let referenced =
        |object: ObjectRef| !matches!(rt.object_get(object, "__h2_unref"), Value::Boolean(true));
    let listening = H2_SERVERS.with(|v| {
        v.borrow()
            .iter()
            .flatten()
            .any(|server| referenced(server.server_obj))
    }) || H2C_CONNS.with(|v| {
        v.borrow()
            .iter()
            .flatten()
            .any(|connection| referenced(connection.session) && referenced(connection.server_obj))
    });

    let listening = listening || h2c_sockets_pending();
    if listening {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    listening
}

pub(crate) fn install_connect_promisify(rt: &mut Runtime, ns: ObjectRef) {
    use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
    let Value::Object(connect) = rt.object_get(ns, "connect") else {
        return;
    };
    let custom = make_callable_rooted(rt, "connect", vec![connect], move |rt, args| {
        let promise = new_promise(rt);
        let on_connect = make_callable_rooted(rt, "", vec![promise], move |rt, _| {
            if let Value::Object(session) = rt.current_this() {
                resolve_promise(rt, promise, Value::Object(session));
            }
            Ok(Value::Undefined)
        });
        let mut call_args: Vec<Value> = args.iter().take(2).cloned().collect();
        call_args.push(Value::Object(on_connect));
        match rt.call_function(Value::Object(connect), Value::Undefined, call_args) {
            Ok(Value::Object(session)) => {
                let on_error = make_callable_rooted(rt, "", vec![promise], move |rt, args| {
                    reject_promise(
                        rt,
                        promise,
                        args.first().cloned().unwrap_or(Value::Undefined),
                    );
                    Ok(Value::Undefined)
                });
                let once = rt.object_get(session, "once");
                if rt.is_callable(&once) {
                    rt.call_function(
                        once,
                        Value::Object(session),
                        vec![sval("error"), Value::Object(on_error)],
                    )?;
                }
            }
            Ok(_) => {}
            Err(RuntimeError::Thrown(error)) => reject_promise(rt, promise, error),
            Err(error) => return Err(error),
        }
        Ok(Value::Object(promise))
    });
    rt.set_engine_sentinel(
        connect,
        "@@sym:nodejs.util.promisify.custom",
        Value::Object(custom),
    );
}

pub(crate) fn connect_authority_string(
    rt: &mut Runtime,
    authority: Option<&Value>,
) -> Option<String> {
    let text = |rt: &mut Runtime, object: ObjectRef, name: &str| match rt.object_get(object, name) {
        Value::String(value) if !value.as_str().is_empty() => Some(value.as_str().to_string()),
        Value::Number(value) => Some(format!("{value}")),
        _ => None,
    };
    match authority? {
        Value::String(value) => Some(value.as_str().to_string()),
        Value::Object(object) => {
            let object = *object;
            if let Some(href) = text(rt, object, "href") {
                return Some(href);
            }
            let protocol = text(rt, object, "protocol").unwrap_or_else(|| "https:".to_string());
            let host = match text(rt, object, "host") {
                Some(host) => host,
                None => {
                    let hostname =
                        text(rt, object, "hostname").unwrap_or_else(|| "localhost".to_string());
                    match text(rt, object, "port") {
                        Some(port) => format!("{hostname}:{port}"),
                        None => hostname,
                    }
                }
            };
            Some(format!("{protocol}//{host}"))
        }
        _ => None,
    }
}
