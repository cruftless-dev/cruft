
use crate::register::{
    make_callable_rooted, native_function, new_object, register_method, set_constant,
};
use rusty_js_runtime::caps::{self, ModuleId, ModuleProvenance};
use rusty_js_runtime::value::{InternalKind, ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HTTP_WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const HTTP_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn notify_agent_wake(wake: &std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>) {
    let (lock, cv) = &**wake;
    if let Ok(mut generation) = lock.lock() {
        *generation = generation.wrapping_add(1);
        cv.notify_all();
    }
}

fn stream_readiness_wake(rt: &Runtime) -> rusty_sockets::AsyncListenerWake {
    let wake = rt.agent_wake_handle();
    Arc::new(move || notify_agent_wake(&wake))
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

const SERVER_SLOT: &str = "__cruft_http_server_id";

const SERVER_CONNECTIONS_CHECKING_INTERVAL_SLOT: &str =
    "__cruft_http_connections_checking_interval";
const BODY_SLOT: &str = "__cruft_http_body";
const HEADERS_SLOT: &str = "__cruft_http_headers";

const WH_WIRE_SLOT: &str = "__cruft_http_wh_wire_headers";

const WRITEHEAD_STATUS_SLOT: &str = "__cruft_http_writehead_status";

const HEADER_CASE_SLOT: &str = "__cruft_http_header_case";
const HEADER_VALIDATION_SLOT: &str = "__cruft_http_header_validation";
const SERVER_MAX_HEADER_SLOT: &str = "__cruft_http_server_max_header_size";

const EXTERNAL_CONNECTION_SOCKET_SLOT: &str = "__cruft_http_external_connection_socket";

const SERVER_INCOMING_MESSAGE_CTOR_SLOT: &str = "__cruft_http_server_incoming_message_ctor";

const SERVER_RESPONSE_CTOR_SLOT: &str = "__cruft_http_server_response_ctor";
const SERVER_HIGH_WATER_MARK_SLOT: &str = "__cruft_http_server_high_water_mark";
const SERVER_OPTIMIZE_EMPTY_REQUESTS_SLOT: &str = "__cruft_http_server_optimize_empty_requests";
const REMOVED_CONNECTION_HEADER_SLOT: &str = "__cruft_http_removed_connection_header";

const REMOVED_CONTENT_LENGTH_HEADER_SLOT: &str = "__cruft_http_removed_content_length_header";
const REMOVED_TRANSFER_ENCODING_HEADER_SLOT: &str = "__cruft_http_removed_transfer_encoding_header";
const REQUEST_LISTENERS_SLOT: &str = "__cruft_http_request_listeners";

const CRUFT_FETCH_HANDLER_SLOT: &str = "__cruft_fetch_handler";
const REQUEST_ONCE_SLOT: &str = "__cruft_http_once";
const REQ_BODY_BUF_SLOT: &str = "__cruft_http_req_body";
const REQ_DATA_LISTENERS_SLOT: &str = "__cruft_http_req_data_listeners";
const REQ_END_LISTENERS_SLOT: &str = "__cruft_http_req_end_listeners";

const REQ_BODY_DELIVERED_SLOT: &str = "__cruft_http_req_body_delivered";

const REQ_BODY_INCREMENTAL_SLOT: &str = "__cruft_http_req_body_incremental";
const REQ_CLOSE_LISTENERS_SLOT: &str = "__cruft_http_req_close_listeners";
const REQ_ABORTED_LISTENERS_SLOT: &str = "__cruft_http_req_aborted_listeners";
const REQ_ERROR_LISTENERS_SLOT: &str = "__cruft_http_req_error_listeners";
const REQ_TIMEOUT_LISTENERS_SLOT: &str = "__cruft_http_req_timeout_listeners";
const RES_LISTENERS_SLOT: &str = "__cruft_http_res_listeners";
const BOUNDARY_CALLABLE_FACADE_SLOT: &str = "__cruft_boundary_callable_facade";

const AGENT_SOCKET_SLOT: &str = "__cruft_http_agent_socket";

const AGENT_KEYLOG_ENABLED_SLOT: &str = "__cruft_http_agent_keylog_enabled";
const AGENT_KEYLOG_SOCKET_LISTENER_SLOT: &str = "__cruft_http_agent_keylog_listener";

pub(crate) const AGENT_DEFAULT_CREATE_CONNECTION_SLOT: &str =
    "__cruft_http_agent_default_create_connection";

const AGENT_DEFAULT_CREATE_SOCKET_SLOT: &str = "__cruft_http_agent_default_create_socket";
const AGENT_CREATING_SOCKET_SLOT: &str = "__cruft_http_agent_creating_socket";

const AGENT_CUSTOM_TRANSPORT_SLOT: &str = "__cruft_http_agent_custom_transport";

const AGENT_DEFAULT_BRIDGE_STREAM_SLOT: &str = "__cruft_http_agent_default_bridge_stream";

const SOCKET_FREE_SLOT: &str = "__cruft_http_agent_socket_free";

const SOCKET_POOL_NAME_SLOT: &str = "__cruft_http_agent_pool_name";
const CLIENT_SOCKET_SLOT: &str = "__cruft_http_client_socket";

const CLIENT_RAW_HEADERS_SLOT: &str = "__cruft_http_client_raw_headers";
const SERVER_SHOULD_UPGRADE_SLOT: &str = "__cruft_http_server_should_upgrade";
const SERVER_REQUIRE_HOST_SLOT: &str = "__cruft_http_server_require_host";
const INTERIM_PREFIX_SLOT: &str = "__cruft_http_interim_prefix";
const CONNECTION_REQUEST_COUNT_SLOT: &str = "__cruft_http_connection_requests";
const RES_MAX_REQUESTS_SLOT: &str = "__cruft_http_res_max_requests";
const RES_LIMIT_CLOSE_SLOT: &str = "__cruft_http_res_limit_close";
const SOCKET_INCOMING_SLOT: &str = "__cruft_http_socket_incoming";

pub(crate) fn http_socket_on_timeout(
    rt: &mut Runtime,
    socket: ObjectRef,
    server: Option<ObjectRef>,
) -> Result<bool, RuntimeError> {
    let mut handled = false;
    if let Value::Object(req) = rt.object_get(socket, SOCKET_INCOMING_SLOT) {
        if !matches!(rt.object_get(req, "complete"), Value::Boolean(true)) {
            handled |= emit_via_method(rt, req, "timeout", Value::Object(socket))?;
        }
    }
    if let Value::Object(res) = rt.object_get(socket, "_httpMessage") {
        if !matches!(rt.object_get(res, "writableFinished"), Value::Boolean(true))
            && !matches!(
                rt.object_get(res, "__cruft_http_ended"),
                Value::Boolean(true)
            )
        {
            handled |= emit_via_method(rt, res, "timeout", Value::Object(socket))?;
        }
    }
    if let Some(server) = server {
        if has_named_event_listener(rt, server, "timeout") {
            handled = true;
            emit_named_event_checked(rt, server, "timeout", vec![Value::Object(socket)])?;
        }
    }
    Ok(handled)
}

fn emit_via_method(
    rt: &mut Runtime,
    target: ObjectRef,
    event: &str,
    arg: Value,
) -> Result<bool, RuntimeError> {
    let emit = rt
        .spec_get(&Value::Object(target), "emit")
        .unwrap_or(Value::Undefined);
    if !rt.is_callable(&emit) {

        if event == "timeout" {
            if let Value::Object(listeners) = rt.object_get(target, REQ_TIMEOUT_LISTENERS_SLOT) {
                let len = rt.array_length(listeners);
                for i in 0..len {
                    let listener = rt.object_get(listeners, &i.to_string());
                    crate::host_callback::deliver_user_callback(
                        rt,
                        listener,
                        Value::Object(target),
                        vec![arg.clone()],
                        None,
                    )?;
                }
                return Ok(len > 0);
            }
        }
        return emit_res_event(rt, target, event, vec![arg]);
    }
    Ok(matches!(
        crate::host_callback::deliver_user_callback(
            rt,
            emit,
            Value::Object(target),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event))),
                arg
            ],
            None,
        )?,
        Value::Boolean(true)
    ))
}

fn keep_alive_header_value(rt: &mut Runtime, res: ObjectRef) -> String {
    let timeout = response_keep_alive_timeout_ms(rt, res) / 1_000;
    match rt.object_get(res, RES_MAX_REQUESTS_SLOT) {
        Value::Number(max) if max >= 1.0 => format!("timeout={timeout}, max={}", max as u64),
        _ => format!("timeout={timeout}"),
    }
}

thread_local! {

    static UPGRADE_TRAILING_BYTES: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
}

const REQUEST_CUSTOM_CONNECTION_SLOT: &str = "__cruft_http_request_create_connection";
const REQUEST_CUSTOM_CONNECTION_PENDING_SLOT: &str =
    "__cruft_http_request_create_connection_pending";
const REQUEST_CUSTOM_CONNECTION_RESOLVED_SLOT: &str =
    "__cruft_http_request_create_connection_resolved";
const REQUEST_CUSTOM_TRANSPORT_SLOT: &str = "__cruft_http_request_custom_transport";
const SOCKET_LAST_ASYNC_ID_SLOT: &str = "__cruft_http_socket_last_async_id";
const SERVER_RESPONSE_REQUEST_SLOT: &str = "__cruft_http_server_response_request";
const SERVER_REQUEST_RESPONSE_SLOT: &str = "__cruft_http_server_request_response";
const SERVER_ACCEPTED_SOCKETS_SLOT: &str = "__cruft_http_accepted_sockets";
const HTTP_RESOURCE_DESTROYED_SLOT: &str = "__cruft_http_resource_destroyed";
const STATIC_DIR_ROOT_SLOT: &str = "__cruft_static_dir_root";
const STATIC_DIR_INDEX_SLOT: &str = "__cruft_static_dir_index";

fn emitter_event_key(rt: &mut Runtime, v: &Value) -> Result<String, RuntimeError> {
    match v {
        Value::Symbol(sym) => Ok(format!("@@event-symbol:{}", sym.as_str())),
        other => value_to_string(rt, other),
    }
}

fn emit_res_event(
    rt: &mut Runtime,
    obj: ObjectRef,
    event: &str,
    args: Vec<Value>,
) -> Result<bool, RuntimeError> {
    let listeners = match rt.object_get(obj, RES_LISTENERS_SLOT) {
        Value::Object(id) => id,
        _ => return Ok(false),
    };
    let arr = match rt.object_get(listeners, event) {
        Value::Object(a) => a,
        _ if event == "error" => {
            let Value::Object(domain) = rt.object_get(obj, "domain") else {
                return Ok(false);
            };
            let Some(error) = args.first().cloned() else {
                return Ok(false);
            };
            if let Value::Object(error_object) = error.clone() {
                rt.object_set(error_object, "domain".into(), Value::Object(domain));
                rt.object_set(error_object, "domainEmitter".into(), Value::Object(obj));
                rt.object_set(error_object, "domainThrown".into(), Value::Boolean(false));
            }
            let handler = rt.object_get(domain, "__cruft_domain_error_listener");
            if !rt.is_callable(&handler) {
                return Ok(false);
            }
            rt.call_function(handler, Value::Object(domain), vec![error])?;
            return Ok(true);
        }
        _ => return Ok(false),
    };
    let len = rt.array_length(arr);
    let mut fns = Vec::new();
    for i in 0..len {
        let f = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&f) {
            fns.push(f);
        }
    }
    let had = !fns.is_empty();

    let mut roots = Vec::with_capacity(fns.len() + args.len() + 1);
    roots.push(Value::Object(obj));
    roots.extend(fns.iter().cloned());
    roots.extend(args.iter().cloned());
    let _roots = rt.push_temporary_value_roots(&roots);
    for f in fns {
        let result = rt.call_function(f, Value::Object(obj), args.clone())?;
        capture_http_outgoing_listener_rejection(rt, obj, event, &args, result);
    }
    Ok(had)
}

fn capture_http_outgoing_listener_rejection(
    rt: &mut Runtime,
    outgoing: ObjectRef,
    _event: &str,
    _args: &[Value],
    result: Value,
) {
    let capture = matches!(
        crate::events::node_namespace(rt),
        Value::Object(events)
            if matches!(rt.spec_get(&Value::Object(events), "captureRejections"), Ok(Value::Boolean(true)))
    ) || matches!(
        rt.object_get(outgoing, "__cruft_capture_rejections__"),
        Value::Boolean(true)
    );
    if !capture {
        return;
    }
    rt.set_engine_sentinel(
        outgoing,
        "__cruft_capture_rejections__",
        Value::Boolean(true),
    );
    let Value::Object(thenable) = result else {
        return;
    };
    let then = rt.object_get(thenable, "then");
    if !rt.is_callable(&then) {
        return;
    }
    let rejection = make_callable_rooted(
        rt,
        "http.outgoing.captureRejection",
        vec![outgoing],
        move |rt, rejection_args| {
            let error = rejection_args.first().cloned().unwrap_or(Value::Undefined);
            if matches!(
                rt.object_get(outgoing, SERVER_RESPONSE_REQUEST_SLOT),
                Value::Object(_)
            ) {
                if let Value::Object(socket) = rt.object_get(outgoing, "socket") {
                    crate::net::net_emit(rt, socket, "error", vec![error.clone()]);
                }
                let destroy = rt.object_get(outgoing, "destroy");
                if rt.is_callable(&destroy) {
                    let _ = rt.call_function(destroy, Value::Object(outgoing), vec![error]);
                }
            } else {
                client_destroy(rt, outgoing, error, false);
            }
            Ok(Value::Undefined)
        },
    );
    let _ = rt.call_function(
        then,
        Value::Object(thenable),
        vec![Value::Undefined, Value::Object(rejection)],
    );
}
const MAX_REQUEST_BYTES: usize = rusty_http_codec::MAX_DECODED_BODY_BYTES + 64 * 1024;

const REQUEST_BODY_CARRIER_READ_QUANTUM: usize = 256 * 1024;

fn client_abort_error(rt: &mut Runtime) -> Value {
    let s = |v: &str| Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(v)));
    let ctor = rt.global_get("Error");
    let msg = s("The operation was aborted");
    match rt.construct(ctor, vec![msg.clone()]) {
        Ok(Value::Object(e)) => {
            rt.object_set(e, "name".into(), s("AbortError"));
            rt.object_set(e, "code".into(), s("ABORT_ERR"));
            Value::Object(e)
        }
        _ => msg,
    }
}

fn client_invalid_arg_type(rt: &mut Runtime, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message) {
        Some(error) => {
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_ARG_TYPE",
                ))),
            );
            RuntimeError::Thrown(Value::Object(error))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn client_option_string_property_invalid_arg_type(
    rt: &mut Runtime,
    property: &str,
    value: &Value,
) -> RuntimeError {
    let suffix = match value {
        Value::String(s) => format!(" Received type string ('{}')", s.as_str()),
        Value::Number(_) => format!(
            " Received type number ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Boolean(value) => format!(" Received type boolean ({value})"),
        Value::Symbol(_) => format!(
            " Received type symbol ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Null => " Received null".to_string(),
        Value::Undefined => " Received undefined".to_string(),
        Value::Object(id) => {
            let name = match &rt.obj(*id).internal_kind {
                InternalKind::Array => "Array",
                _ => "Object",
            };
            format!(" Received an instance of {name}")
        }
        _ => " Received an invalid value".to_string(),
    };
    client_invalid_arg_type(
        rt,
        &format!("The \"options.{property}\" property must be of type string.{suffix}"),
    )
}

fn client_agent_invalid_arg_type(rt: &mut Runtime, value: &Value) -> RuntimeError {
    let suffix = match value {
        Value::String(value) => format!(" Received type string ('{}')", value.as_str()),
        Value::Number(_) => format!(
            " Received type number ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Boolean(value) => format!(" Received type boolean ({value})"),
        Value::Symbol(_) => format!(
            " Received type symbol ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Object(id) if rt.is_callable(value) => " Received function".to_string(),
        Value::Object(id) => {
            let name = match &rt.obj(*id).internal_kind {
                InternalKind::Array => "Array",
                _ => "Object",
            };
            format!(" Received an instance of {name}")
        }
        Value::Null => " Received null".to_string(),
        Value::Undefined => " Received undefined".to_string(),
        _ => " Received an invalid value".to_string(),
    };
    client_invalid_arg_type(
        rt,
        &format!(
            "The \"options.agent\" property must be one of Agent-like Object, undefined, or false.{suffix}"
        ),
    )
}

fn client_boolean_option_invalid_arg_type(
    rt: &mut Runtime,
    property: &str,
    value: &Value,
) -> RuntimeError {
    let suffix = match value {
        Value::String(value) => format!(" Received type string ('{}')", value.as_str()),
        Value::Number(_) => format!(
            " Received type number ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Boolean(value) => format!(" Received type boolean ({value})"),
        Value::Symbol(_) => format!(
            " Received type symbol ({})",
            rusty_js_runtime::abstract_ops::to_string(value).as_str()
        ),
        Value::Object(id) => {
            let name = match &rt.obj(*id).internal_kind {
                InternalKind::Array => "Array",
                _ => "Object",
            };
            format!(" Received an instance of {name}")
        }
        Value::Null => " Received null".to_string(),
        Value::Undefined => " Received undefined".to_string(),
        _ => " Received an invalid value".to_string(),
    };
    client_invalid_arg_type(
        rt,
        &format!("The \"options.{property}\" property must be of type boolean.{suffix}"),
    )
}

fn client_fire_abort(rt: &mut Runtime, req: ObjectRef) {
    if matches!(
        rt.object_get(req, "__cruft_abort_fired"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(req, "__cruft_abort_fired", Value::Boolean(true));
    rt.set_engine_sentinel(req, "__cruft_aborted", Value::Boolean(true));
    rt.object_set(req, "destroyed".into(), Value::Boolean(true));

    cancel_pending_client(req);
    if let Value::Object(socket) = rt.object_get(req, CLIENT_SOCKET_SLOT) {
        let destroy = rt.object_get(socket, "destroy");
        if rt.is_callable(&destroy) {
            let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
        }
    }
    let err = client_abort_error(rt);
    let _ = emit_res_event(rt, req, "error", vec![err]);

    let _ = emit_res_event(rt, req, "close", Vec::new());
}

fn client_schedule_abort(rt: &mut Runtime, req: ObjectRef) {
    if matches!(
        rt.object_get(req, "__cruft_abort_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(req, "__cruft_abort_scheduled", Value::Boolean(true));

    rt.set_engine_sentinel(req, "__cruft_aborted", Value::Boolean(true));

    rt.object_set(req, "destroyed".into(), Value::Boolean(true));
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http.request.abort",
        vec![req],
        move |rt| {
            client_fire_abort(rt, req);
            Ok(())
        },
    );
}

fn client_econnreset_error(rt: &mut Runtime) -> Value {
    let s = |v: &str| Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(v)));
    let ctor = rt.global_get("Error");
    let msg = s("socket hang up");
    match rt.construct(ctor, vec![msg.clone()]) {
        Ok(Value::Object(e)) => {
            rt.object_set(e, "code".into(), s("ECONNRESET"));
            Value::Object(e)
        }
        _ => msg,
    }
}

fn incoming_aborted_error(rt: &mut Runtime) -> Value {
    let message = Value::String(Rc::new(rusty_js_runtime::value::JsString::from("aborted")));
    let ctor = rt.global_get("Error");
    match rt.construct(ctor, vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ECONNRESET",
                ))),
            );
            Value::Object(error)
        }
        _ => message,
    }
}

fn invalid_method_parse_error(rt: &mut Runtime, raw_packet: &[u8]) -> Value {
    let s = |value: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(value)));
    let message = s("Parse Error: Invalid method encountered");
    let ctor = rt.global_get("Error");
    match rt.construct(ctor, vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(error, "code".into(), s("HPE_INVALID_METHOD"));

            rt.object_set(error, "bytesParsed".into(), Value::Number(1.0));
            let packet = http_buffer_from_bytes(rt, raw_packet);
            rt.object_set(error, "rawPacket".into(), packet);
            Value::Object(error)
        }
        _ => message,
    }
}

fn invalid_eof_state_parse_error(rt: &mut Runtime, raw_packet: &[u8]) -> Value {
    let s = |value: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(value)));
    let message = s("Parse Error");
    let ctor = rt.global_get("Error");
    match rt.construct(ctor, vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(error, "code".into(), s("HPE_INVALID_EOF_STATE"));
            rt.object_set(
                error,
                "bytesParsed".into(),
                Value::Number(raw_packet.len() as f64),
            );
            let packet = http_buffer_from_bytes(rt, raw_packet);
            rt.object_set(error, "rawPacket".into(), packet);
            Value::Object(error)
        }
        _ => message,
    }
}

fn header_overflow_parse_error(rt: &mut Runtime, raw_packet: &[u8]) -> Value {
    let s = |value: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(value)));
    let message = s("Parse Error: Header overflow");
    let ctor = rt.global_get("Error");
    match rt.construct(ctor, vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(error, "code".into(), s("HPE_HEADER_OVERFLOW"));
            rt.object_set(
                error,
                "bytesParsed".into(),
                Value::Number(raw_packet.len() as f64),
            );
            let packet = http_buffer_from_bytes(rt, raw_packet);
            rt.object_set(error, "rawPacket".into(), packet);
            Value::Object(error)
        }
        _ => message,
    }
}

fn invalid_response_start_parse_error(rt: &mut Runtime) -> Value {
    let message = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        "Parse Error: Expected HTTP/, RTSP/ or ICE/",
    )));
    let ctor = rt.global_get("Error");
    match rt.construct(ctor, vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "HPE_INVALID_CONSTANT",
                ))),
            );
            Value::Object(error)
        }
        _ => message,
    }
}

fn client_response_parse_error(rt: &mut Runtime, detail: &str) -> Option<Value> {
    let (reason, code) = if detail.contains("content-length with transfer-encoding") {
        (
            "Transfer-Encoding can't be present with Content-Length",
            "HPE_INVALID_TRANSFER_ENCODING",
        )
    } else if detail.contains("conflicting content-length headers") {
        ("Duplicate Content-Length", "HPE_UNEXPECTED_CONTENT_LENGTH")
    } else if detail.contains("invalid header value byte") {
        ("Missing expected LF after header value", "HPE_LF_EXPECTED")
    } else if detail.contains("header overflow") {
        ("Header overflow", "HPE_HEADER_OVERFLOW")
    } else if detail.contains("invalid header value char") {
        ("Invalid header value char", "HPE_INVALID_HEADER_TOKEN")
    } else {
        return None;
    };
    let message = format!("Parse Error: {reason}");
    let message = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)));
    match rt.construct(rt.global_get("Error"), vec![message.clone()]) {
        Ok(Value::Object(error)) => {
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
            );
            rt.object_set(
                error,
                "reason".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(reason))),
            );
            Some(Value::Object(error))
        }
        _ => Some(message),
    }
}

fn client_response_parse_error_with_packet(
    rt: &mut Runtime,
    detail: &str,
    raw_packet: &[u8],
) -> Option<Value> {
    let error = client_response_parse_error(rt, detail)?;
    let Value::Object(error) = error else {
        return Some(error);
    };
    let bytes_parsed = if detail.contains("content-length with transfer-encoding") {
        raw_packet
            .windows(b"transfer-encoding".len())
            .position(|window| window.eq_ignore_ascii_case(b"transfer-encoding"))
            .and_then(|header_start| {
                raw_packet[header_start..]
                    .iter()
                    .position(|byte| *byte == b':')
                    .map(|colon| header_start + colon + 1)
            })
            .unwrap_or(raw_packet.len())
    } else {
        raw_packet.len()
    };
    rt.object_set(
        error,
        "bytesParsed".into(),
        Value::Number(bytes_parsed as f64),
    );
    let raw_packet = http_buffer_from_bytes(rt, raw_packet);
    rt.object_set(error, "rawPacket".into(), raw_packet);
    Some(Value::Object(error))
}

fn client_destroy(rt: &mut Runtime, req: ObjectRef, err: Value, is_abort: bool) {
    if matches!(
        rt.object_get(req, "__cruft_destroyed"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(req, "__cruft_abort_fired"),
        Value::Boolean(true)
    ) {
        return;
    }

    if matches!(
        rt.object_get(req, "__cruft_completed"),
        Value::Boolean(true)
    ) {
        rt.object_set(req, "destroyed".into(), Value::Boolean(true));
        if is_abort {
            rt.object_set(req, "aborted".into(), Value::Boolean(true));
        }
        return;
    }

    let response_started = matches!(
        rt.object_get(req, "__cruft_response_started"),
        Value::Boolean(true)
    );
    rt.set_engine_sentinel(req, "__cruft_destroyed", Value::Boolean(true));
    rt.set_engine_sentinel(req, "__cruft_abort_fired", Value::Boolean(true));
    rt.set_engine_sentinel(req, "__cruft_aborted", Value::Boolean(true));
    rt.object_set(req, "destroyed".into(), Value::Boolean(true));
    cancel_pending_client(req);

    if let Value::Object(socket) = rt.object_get(req, CLIENT_SOCKET_SLOT) {
        let destroy = rt.object_get(socket, "destroy");
        if rt.is_callable(&destroy) {
            let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
        }
    }
    if is_abort {
        rt.object_set(req, "aborted".into(), Value::Boolean(true));
    }
    let response = match rt.object_get(req, "__cruft_client_response") {
        Value::Object(response) => Some(response),
        _ => None,
    };

    let was_queued = matches!(rt.object_get(req, "__cruft_queued"), Value::Boolean(true));
    if !was_queued {
        if let (Value::Object(agent), Value::String(origin)) = (
            rt.object_get(req, "__cruft_http_agent"),
            rt.object_get(req, "__cruft_agent_origin"),
        ) {
            let socket = match rt.object_get(req, CLIENT_SOCKET_SLOT) {
                Value::Object(socket) => Some(socket),
                _ => None,
            };
            let preserve_unstarted_keep_alive =
                matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true))
                    && !matches!(
                        rt.object_get(req, "__cruft_dispatched"),
                        Value::Boolean(true)
                    );
            rt.set_engine_sentinel(req, "__cruft_agent_slot_released", Value::Boolean(true));

            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "http.agent.release",
                socket.into_iter().chain(std::iter::once(agent)).collect(),
                move |rt| {
                    if let Some(socket) = socket {
                        if preserve_unstarted_keep_alive {
                            http_agent_mark_socket_free(rt, socket);
                        } else {
                            agent_forget_socket_member(rt, agent, origin.as_str(), socket);
                        }
                    }
                    let active_same_origin =
                        active_agent_socket_count(rt, agent, Some(origin.as_str())) > 0;
                    agent_pool_key_present(
                        rt,
                        agent,
                        "sockets",
                        origin.as_str(),
                        active_same_origin,
                    );
                    agent_pool_key_present(
                        rt,
                        agent,
                        "freeSockets",
                        origin.as_str(),
                        preserve_unstarted_keep_alive,
                    );
                    dispatch_next_queued_client_request(rt, agent, origin.as_str())?;
                    dispatch_next_agent_queued_client_request(rt, agent)
                },
            );
        }
    }
    let mut destroy_roots: Vec<ObjectRef> =
        response.into_iter().chain(std::iter::once(req)).collect();
    if let Value::Object(error) = &err {
        destroy_roots.push(*error);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http.request.destroy",
        destroy_roots,
        move |rt| {
            if is_abort {
                let _ = emit_res_event(rt, req, "abort", Vec::new());
            }
            if !response_started {
                let _ = emit_res_event(rt, req, "error", vec![err.clone()]);
            } else if let Some(response) = response {
                rt.object_set(response, "aborted".into(), Value::Boolean(true));

                abort_incoming_signal(rt, response);
                let _ = emit_res_event(rt, response, "aborted", Vec::new());
                let error = incoming_aborted_error(rt);
                res_fail(rt, response, error.clone());
                let _ = emit_res_event(rt, response, "error", vec![error]);
            }
            let _ = emit_res_event(rt, req, "close", Vec::new());
            Ok(())
        },
    );
}

fn client_emit_timeout_once(rt: &mut Runtime, request: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(request, "__cruft_request_timeout_emitted"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(request, "__cruft_completed"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(request, "__cruft_destroyed"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    rt.set_engine_sentinel(
        request,
        "__cruft_request_timeout_emitted",
        Value::Boolean(true),
    );

    emit_res_event(rt, request, "timeout", Vec::new())?;
    Ok(())
}

fn set_async_id_symbol_property(rt: &mut Runtime, object: ObjectRef, value: f64) {
    let symbol = match rt.global_get("__cruft_internal_async_hooks") {
        Value::Object(internal) => match rt.object_get(internal, "symbols") {
            Value::Object(symbols) => match rt.object_get(symbols, "async_id_symbol") {
                Value::Symbol(sym) => Some(sym),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    if let Some(sym) = symbol {
        rt.obj_mut(object).properties.insert(
            PropertyKey::Symbol(sym),
            rusty_js_runtime::value::PropertyDescriptor {
                value: Value::Number(value),
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
    }
}

fn agent_socket_map(rt: &mut Runtime, agent: ObjectRef) -> ObjectRef {
    match rt.object_get(agent, AGENT_SOCKET_SLOT) {
        Value::Object(map) => map,
        _ => {
            let map = new_object(rt);
            rt.set_engine_sentinel(agent, AGENT_SOCKET_SLOT, Value::Object(map));
            map
        }
    }
}

fn agent_socket_pool(rt: &mut Runtime, agent: ObjectRef, pool_name: &str) -> ObjectRef {
    let map = agent_socket_map(rt, agent);
    match rt.object_get(map, pool_name) {
        Value::Object(pool) => pool,
        _ => {
            let pool = rt.alloc_object(rusty_js_runtime::Object::new_array());
            rt.object_set(pool, "length".into(), Value::Number(0.0));
            rt.object_set(map, pool_name.into(), Value::Object(pool));
            pool
        }
    }
}

fn agent_forget_socket(rt: &mut Runtime, agent: ObjectRef, pool_name: &str) {
    if let Value::Object(map) = rt.object_get(agent, AGENT_SOCKET_SLOT) {
        let _ = rt.delete_own_via(
            &Value::Object(map),
            &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(pool_name))),
        );
    }
}

fn agent_forget_socket_member(
    rt: &mut Runtime,
    agent: ObjectRef,
    pool_name: &str,
    socket: ObjectRef,
) {
    let Value::Object(map) = rt.object_get(agent, AGENT_SOCKET_SLOT) else {
        return;
    };
    let Value::Object(pool) = rt.object_get(map, pool_name) else {
        return;
    };
    let len = rt.array_length(pool);
    for index in 0..len {
        if matches!(rt.object_get(pool, &index.to_string()), Value::Object(member) if member == socket)
        {
            rt.object_set(pool, index.to_string(), Value::Undefined);
            break;
        }
    }
}

fn agent_forget_all_sockets(rt: &mut Runtime, agent: ObjectRef) -> Result<(), RuntimeError> {
    if let Value::Object(map) = rt.object_get(agent, AGENT_SOCKET_SLOT) {
        if let Value::Object(names) = rt.own_enumerable_string_keys_via(&Value::Object(map))? {
            let len = match rt.object_get(names, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            for i in 0..len {
                if let Value::String(name) = rt.object_get(names, &i.to_string()) {
                    if let Value::Object(pool) = rt.object_get(map, name.as_str()) {
                        for index in 0..rt.array_length(pool) {
                            if let Value::Object(socket) = rt.object_get(pool, &index.to_string()) {

                                let destroy = rt.object_get(socket, "destroy");
                                if rt.is_callable(&destroy) {
                                    let _ = rt.call_function(
                                        destroy,
                                        Value::Object(socket),
                                        Vec::new(),
                                    );
                                }
                                rt.set_engine_sentinel(
                                    socket,
                                    SOCKET_FREE_SLOT,
                                    Value::Boolean(false),
                                );
                                rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
                                rt.object_set(socket, "readable".into(), Value::Boolean(false));
                                rt.object_set(socket, "writable".into(), Value::Boolean(false));
                            }
                        }
                    }
                }
            }
        }
    }
    rt.set_engine_sentinel(agent, AGENT_SOCKET_SLOT, Value::Undefined);
    Ok(())
}

fn agent_attach_keylog_socket_listener(
    rt: &mut Runtime,
    agent: ObjectRef,
    socket: ObjectRef,
) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(socket, AGENT_KEYLOG_SOCKET_LISTENER_SLOT),
        Value::Object(_)
    ) {
        return Ok(());
    }
    let forward_agent = agent;
    let forward = make_callable_rooted(
        rt,
        "http.agent.onSocketKeylog",
        vec![agent, socket],
        move |rt, args| {
            let emit = rt.object_get(forward_agent, "emit");
            if rt.is_callable(&emit) {
                let mut forwarded = Vec::with_capacity(args.len() + 1);
                forwarded.push(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from("keylog"),
                )));
                forwarded.extend(args.iter().cloned());
                let _ = rt.call_function(emit, Value::Object(forward_agent), forwarded)?;
            }
            Ok(Value::Undefined)
        },
    );
    let on = rt.object_get(socket, "on");
    if rt.is_callable(&on) {
        rt.call_function(
            on,
            Value::Object(socket),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("keylog"))),
                Value::Object(forward),
            ],
        )?;
        rt.set_engine_sentinel(
            socket,
            AGENT_KEYLOG_SOCKET_LISTENER_SLOT,
            Value::Object(forward),
        );
    }
    Ok(())
}

fn agent_attach_keylog_existing_sockets(
    rt: &mut Runtime,
    agent: ObjectRef,
) -> Result<(), RuntimeError> {
    for book in ["sockets", "freeSockets"] {
        let Value::Object(map) = rt.object_get(agent, book) else {
            continue;
        };
        let Value::Object(names) = rt.own_enumerable_string_keys_via(&Value::Object(map))? else {
            continue;
        };
        for name_index in 0..rt.array_length(names) {
            let Value::String(name) = rt.object_get(names, &name_index.to_string()) else {
                continue;
            };
            let Value::Object(bucket) = rt.object_get(map, name.as_str()) else {
                continue;
            };
            for socket_index in 0..rt.array_length(bucket) {
                if let Value::Object(socket) = rt.object_get(bucket, &socket_index.to_string()) {
                    agent_attach_keylog_socket_listener(rt, agent, socket)?;
                }
            }
        }
    }
    Ok(())
}

fn client_agent_pool_name(
    rt: &mut Runtime,
    agent: ObjectRef,
    options: Option<ObjectRef>,
    url: &str,
) -> Result<Option<String>, RuntimeError> {
    let Some((_, host, port, _)) = crate::http_client::parse_url(url) else {
        return Ok(None);
    };
    let get_name = rt.object_get(agent, "getName");
    if !rt.is_callable(&get_name) {
        return Ok(client_request_origin(url));
    }
    let resolved = new_object(rt);
    let _roots = rt.push_temporary_value_roots(&[Value::Object(resolved), get_name.clone()]);
    if let Some(options) = options {
        rt.set_object_prototype_internal(resolved, Some(options));
    }
    rt.object_set(
        resolved,
        "host".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
    );
    rt.object_set(resolved, "port".into(), Value::Number(port as f64));
    if let Value::Object(agent_options) = rt.object_get(agent, "options") {
        if let Value::Object(keys) =
            rt.own_enumerable_string_keys_via(&Value::Object(agent_options))?
        {
            let len = match rt.object_get(keys, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            for i in 0..len {
                if let Value::String(key) = rt.object_get(keys, &i.to_string()) {
                    let value = rt.object_get(agent_options, key.as_str());
                    rt.object_set(resolved, key.as_str().into(), value);
                }
            }
        }
    }
    match rt.call_function(
        get_name,
        Value::Object(agent),
        vec![Value::Object(resolved)],
    )? {
        Value::String(name) => Ok(Some(name.as_str().to_string())),
        _ => Ok(client_request_origin(url)),
    }
}

fn http_agent_socket_for_request(
    rt: &mut Runtime,
    agent: ObjectRef,
    pool_name: &str,
) -> Result<(ObjectRef, bool), RuntimeError> {
    let pool = agent_socket_pool(rt, agent, pool_name);
    let mut reused = false;
    let fifo = matches!(rt.object_get(agent, "scheduling"), Value::String(ref value) if value.as_str() == "fifo");
    let mut indices = (0..rt.array_length(pool)).collect::<Vec<_>>();
    if !fifo {
        indices.reverse();
    }
    let has_reusable_socket = indices.iter().any(|index| {
        matches!(
            rt.object_get(pool, &index.to_string()),
            Value::Object(socket)
                if matches!(rt.object_get(socket, SOCKET_FREE_SLOT), Value::Boolean(true))
                    && !matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true))
        )
    });
    if !has_reusable_socket
        && !matches!(
            rt.object_get(agent, AGENT_CREATING_SOCKET_SLOT),
            Value::Boolean(true)
        )
    {
        let create_socket = rt.object_get(agent, "createSocket");
        if rt.is_callable(&create_socket) {
            let options = new_object(rt);
            rt.object_set(
                options,
                "_agentKey".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(pool_name))),
            );
            let completion = Rc::new(RefCell::new(None::<Result<ObjectRef, Value>>));
            let completion_result = Rc::clone(&completion);
            let callback = crate::register::make_callable(
                rt,
                "http.agent.createSocket.callback",
                move |_rt, args| {
                    let outcome = match args.first() {
                        Some(Value::Null) | Some(Value::Undefined) | None => match args.get(1) {
                            Some(Value::Object(socket)) => Ok(*socket),
                            _ => Err(Value::Undefined),
                        },
                        Some(error) => Err(error.clone()),
                    };
                    *completion_result.borrow_mut() = Some(outcome);
                    Ok(Value::Undefined)
                },
            );
            let returned = rt.call_function(
                create_socket,
                Value::Object(agent),
                vec![
                    Value::Undefined,
                    Value::Object(options),
                    Value::Object(callback),
                ],
            )?;
            return match completion.borrow_mut().take() {
                Some(Ok(socket)) => Ok((socket, false)),
                Some(Err(error)) => Err(RuntimeError::Thrown(error)),
                None => match returned {
                    Value::Object(socket) => Ok((socket, false)),
                    other => Err(RuntimeError::TypeError(format!(
                        "Agent createSocket returned {}, not a socket",
                        value_to_string(rt, &other)?
                    ))),
                },
            };
        }
    }
    let socket = indices
        .into_iter()
        .find_map(|index| match rt.object_get(pool, &index.to_string()) {
            Value::Object(socket)
                if matches!(
                    rt.object_get(socket, SOCKET_FREE_SLOT),
                    Value::Boolean(true)
                ) && !matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) =>
            {
                reused = true;
                Some(socket)
            }
            _ => None,
        })
        .unwrap_or_else(|| {

            rt.materialize_lazy_host_module("net");
            let socket = match rt.global_get("net") {
                Value::Object(net) => match rt.object_get(net, "Socket") {
                    ctor if rt.is_callable(&ctor) => {
                        match rt.call_function(ctor, Value::Undefined, Vec::new()) {
                            Ok(Value::Object(socket)) => socket,
                            _ => new_object(rt),
                        }
                    }
                    _ => new_object(rt),
                },
                _ => new_object(rt),
            };
            rt.object_set(socket, "writable".into(), Value::Boolean(true));
            rt.object_set(socket, "readable".into(), Value::Boolean(true));
            rt.set_engine_sentinel(
                socket,
                SOCKET_POOL_NAME_SLOT,
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(pool_name))),
            );
            let socket_agent = agent;
            let socket_pool_name = pool_name.to_string();
            let socket_ref = socket;
            let on_error =
                crate::register::make_callable(rt, "http.agent.onSocketError", move |rt, _args| {
                    if !matches!(
                        rt.object_get(socket_ref, SOCKET_FREE_SLOT),
                        Value::Boolean(true)
                    ) {

                        return Ok(Value::Undefined);
                    }
                    agent_forget_socket_member(rt, socket_agent, &socket_pool_name, socket_ref);
                    rt.set_engine_sentinel(socket_ref, SOCKET_FREE_SLOT, Value::Boolean(false));
                    rt.object_set(socket_ref, "destroyed".into(), Value::Boolean(true));
                    agent_pool_key_present(rt, socket_agent, "sockets", &socket_pool_name, false);
                    agent_pool_key_present(
                        rt,
                        socket_agent,
                        "freeSockets",
                        &socket_pool_name,
                        false,
                    );
                    refresh_agent_total_socket_count(rt, socket_agent);
                    Ok(Value::Undefined)
                });
            rt.set_engine_sentinel(
                socket,
                "__cruft_http_agent_error_listener",
                Value::Object(on_error),
            );
            let end_agent = agent;
            let end_pool_name = pool_name.to_string();
            let end_socket = socket;
            let on_end = make_callable_rooted(
                rt,
                "http.agent.onSocketEnd",
                vec![agent, socket],
                move |rt, _args| {
                    if !matches!(
                        rt.object_get(end_socket, SOCKET_FREE_SLOT),
                        Value::Boolean(true)
                    ) {

                        return Ok(Value::Undefined);
                    }
                    agent_forget_socket_member(rt, end_agent, &end_pool_name, end_socket);
                    rt.set_engine_sentinel(end_socket, SOCKET_FREE_SLOT, Value::Boolean(false));
                    agent_pool_key_present(rt, end_agent, "sockets", &end_pool_name, false);
                    agent_pool_key_present(rt, end_agent, "freeSockets", &end_pool_name, false);
                    refresh_agent_total_socket_count(rt, end_agent);
                    Ok(Value::Undefined)
                },
            );
            rt.set_engine_sentinel(
                socket,
                "__cruft_http_agent_end_listener",
                Value::Object(on_end),
            );

            let remove_agent = agent;
            let remove_pool_name = pool_name.to_string();
            let remove_socket = socket;
            let on_agent_remove = make_callable_rooted(
                rt,
                "http.agent.onAgentRemove",
                vec![agent, socket],
                move |rt, _args| {
                    agent_forget_socket_member(rt, remove_agent, &remove_pool_name, remove_socket);
                    rt.set_engine_sentinel(remove_socket, SOCKET_FREE_SLOT, Value::Boolean(false));
                    rt.set_engine_sentinel(
                        remove_socket,
                        "__cruft_http_agent_owner",
                        Value::Undefined,
                    );
                    refresh_agent_total_socket_count(rt, remove_agent);
                    Ok(Value::Undefined)
                },
            );
            rt.set_engine_sentinel(
                socket,
                "__cruft_http_agent_remove_listener",
                Value::Object(on_agent_remove),
            );
            let on = rt.object_get(socket, "on");
            if rt.is_callable(&on) {
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(socket),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("error"))),
                        Value::Object(on_error),
                    ],
                );
                let _ = rt.call_function(
                    on,
                    Value::Object(socket),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("end"))),
                        Value::Object(on_end),
                    ],
                );
                let on = rt.object_get(socket, "on");
                if rt.is_callable(&on) {
                    let _ = rt.call_function(
                        on,
                        Value::Object(socket),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "agentRemove",
                            ))),
                            Value::Object(on_agent_remove),
                        ],
                    );
                }
            }
            let len = rt.array_length(pool);
            rt.object_set(pool, len.to_string(), Value::Object(socket));
            rt.object_set(pool, "length".into(), Value::Number((len + 1) as f64));
            socket
        });
    if reused {
        if let Value::Number(old_id) = rt.object_get(socket, SOCKET_LAST_ASYNC_ID_SLOT) {
            crate::node_stubs::async_hooks_emit_destroy_id_for_global(rt, old_id)?;
        }
    }
    let async_id = crate::node_stubs::async_hooks_emit_init_for_global(
        rt,
        "TCPSOCKETWRAP",
        Value::Object(socket),
    )?
    .unwrap_or(0.0);
    if matches!(
        rt.object_get(agent, AGENT_KEYLOG_ENABLED_SLOT),
        Value::Boolean(true)
    ) {
        agent_attach_keylog_socket_listener(rt, agent, socket)?;
    }
    rt.set_engine_sentinel(socket, SOCKET_LAST_ASYNC_ID_SLOT, Value::Number(async_id));
    set_async_id_symbol_property(rt, socket, async_id);
    rt.set_engine_sentinel(socket, SOCKET_FREE_SLOT, Value::Boolean(false));
    if reused {
        let socket_ref = rt.object_get(socket, "ref");
        if rt.is_callable(&socket_ref) {
            rt.call_function(socket_ref, Value::Object(socket), Vec::new())?;
        }
    }
    Ok((socket, reused))
}

fn http_agent_mark_socket_free(rt: &mut Runtime, socket: ObjectRef) {
    set_async_id_symbol_property(rt, socket, -1.0);
    rt.set_engine_sentinel(socket, SOCKET_FREE_SLOT, Value::Boolean(true));

    rt.object_set(socket, "parser".into(), Value::Null);

    let socket_unref = rt.object_get(socket, "unref");
    if rt.is_callable(&socket_unref) {
        let _ = rt.call_function(socket_unref, Value::Object(socket), Vec::new());
    }

    if let (Value::Object(agent), Value::String(pool_name)) = (
        rt.object_get(socket, "__cruft_http_agent_owner"),
        rt.object_get(socket, SOCKET_POOL_NAME_SLOT),
    ) {
        let pool = agent_socket_pool(rt, agent, pool_name.as_str());
        for index in 0..rt.array_length(pool) {
            if matches!(rt.object_get(pool, &index.to_string()), Value::Object(member) if member == socket)
            {
                rt.object_set(pool, index.to_string(), Value::Undefined);
                break;
            }
        }
        let len = rt.array_length(pool);
        rt.object_set(pool, len.to_string(), Value::Object(socket));
        rt.object_set(pool, "length".into(), Value::Number((len + 1) as f64));
    }
}

fn http_agent_watch_idle_plain_stream(
    rt: &mut Runtime,
    agent: ObjectRef,
    socket: ObjectRef,
    pool_name: String,
    stream_id: u64,
) {

    crate::net::remove_socket_by_stream(rt, stream_id);
    rt.set_engine_sentinel(
        socket,
        "__cruft_http_agent_idle_stream",
        Value::Number(stream_id as f64),
    );
    let keep_alive_timeout_ms = match rt.object_get(agent, "keepAliveMsecs") {
        Value::Number(ms) if ms.is_finite() && ms >= 0.0 => ms as u64,
        _ => 1_000,
    };
    if rusty_sockets::stream_register_readable_with_waker(
        stream_id,
        keep_alive_timeout_ms,
        stream_readiness_wake(rt),
    )
    .is_ok()
    {
        if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
            eprintln!("[http-agent-watch] stream_id={stream_id}");
        }
        let root_key = format!("http:agent-idle:{stream_id}");
        rt.retain_host_roots(
            root_key.clone(),
            vec![Value::Object(agent), Value::Object(socket)],
        );

        if matches!(
            rusty_sockets::stream_try_read(stream_id, 1),
            Ok(Some(_)) | Err(_)
        ) {
            let _ = rusty_sockets::stream_deregister_readable(stream_id);
            schedule_http_agent_idle_retirement(rt, agent, socket, pool_name, stream_id);
            return;
        }
        READINESS_OWNERS.with(|owners| {
            owners.borrow_mut().insert(
                stream_id,
                ReadinessOwner::AgentIdle {
                    agent_id: rt.agent_id(),
                    agent,
                    socket,
                    pool_name,
                },
            );
        });
    } else {
        crate::http_client::discard_plain_idle_stream(stream_id);
        agent_forget_socket_member(rt, agent, &pool_name, socket);
        rt.set_engine_sentinel(socket, SOCKET_FREE_SLOT, Value::Boolean(false));
    }
}

fn http_agent_claim_idle_plain_stream(
    rt: &mut Runtime,
    socket: ObjectRef,
    realm: usize,
) -> Result<bool, RuntimeError> {

    if matches!(
        rt.object_get(socket, AGENT_DEFAULT_BRIDGE_STREAM_SLOT),
        Value::Boolean(true)
    ) {
        return Ok(true);
    }
    let Value::Number(stream_id) = rt.object_get(socket, "__cruft_http_agent_idle_stream") else {
        return Ok(false);
    };
    let stream_id = stream_id as u64;
    let owned = READINESS_OWNERS.with(|owners| {
        matches!(
            owners.borrow().get(&stream_id),
            Some(ReadinessOwner::AgentIdle { agent_id, socket: owner_socket, .. })
                if *agent_id == rt.agent_id() && *owner_socket == socket
        )
    });
    if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
        eprintln!("[http-agent-claim] stream_id={stream_id} owned={owned}");
    }
    if !owned {
        return Ok(false);
    }
    let _ = rusty_sockets::stream_deregister_readable(stream_id);
    READINESS_OWNERS.with(|owners| {
        owners.borrow_mut().remove(&stream_id);
    });
    rt.release_host_roots(&format!("http:agent-idle:{stream_id}"));
    crate::net::register_existing_socket_for_poll(rt, socket, realm)
        .map_err(RuntimeError::TypeError)?;
    rt.set_engine_sentinel(socket, "__cruft_http_agent_idle_stream", Value::Undefined);
    Ok(true)
}

fn schedule_http_agent_idle_retirement(
    rt: &mut Runtime,
    agent: ObjectRef,
    socket: ObjectRef,
    pool_name: String,
    stream_id: u64,
) {
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http agent idle socket retirement",
        vec![agent, socket],
        move |rt| {
            crate::http_client::discard_plain_idle_stream(stream_id);
            rt.release_host_roots(&format!("http:agent-idle:{stream_id}"));
            rt.set_engine_sentinel(socket, SOCKET_FREE_SLOT, Value::Boolean(false));
            rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
            rt.object_set(socket, "readable".into(), Value::Boolean(false));
            rt.object_set(socket, "writable".into(), Value::Boolean(false));
            crate::net::net_emit(rt, socket, "end", Vec::new());
            agent_forget_socket_member(rt, agent, &pool_name, socket);
            agent_pool_key_present(rt, agent, "freeSockets", &pool_name, false);
            refresh_agent_total_socket_count(rt, agent);
            Ok(())
        },
    );
}

fn http_agent_emit_socket_free(rt: &mut Runtime, socket: ObjectRef) {

    crate::net::net_emit(rt, socket, "free", Vec::new());
    if let Value::Object(agent) = rt.object_get(socket, "__cruft_http_agent_owner") {
        crate::net::net_emit(rt, agent, "free", vec![Value::Object(socket)]);
    }
}

fn emit_http_resource_destroy_once(
    rt: &mut Runtime,
    resource: ObjectRef,
) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(resource, HTTP_RESOURCE_DESTROYED_SLOT),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    rt.set_engine_sentinel(resource, HTTP_RESOURCE_DESTROYED_SLOT, Value::Boolean(true));
    crate::node_stubs::async_hooks_emit_destroy_for_global(rt, Value::Object(resource))
}

pub(crate) fn http_buffer_from_bytes(rt: &mut Runtime, bytes: &[u8]) -> Value {

    crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
}

#[derive(Clone)]
struct ActiveHttpServer {
    agent_id: AgentId,
    listener_handle: u64,
    bound_addr: String,
    handler_realm: usize,
    continuation_policy: Option<rusty_js_runtime::interp::CompartmentContinuationPolicy>,
    server_object: ObjectRef,
    refed: bool,
}

thread_local! {
    static HTTP_SERVERS: RefCell<Vec<Option<ActiveHttpServer>>> = RefCell::new(Vec::new());
static HTTP_SERVER_POLICIES: RefCell<HashMap<(AgentId, ObjectRef), rusty_js_runtime::interp::CompartmentContinuationPolicy>> = RefCell::new(HashMap::new());
    static HTTP_SERVER_DRAINS: RefCell<HashMap<(AgentId, usize), Vec<Value>>> = RefCell::new(HashMap::new());
    static HTTP_REQUEST_DISPATCH: RefCell<std::collections::HashSet<(AgentId, u64)>> = RefCell::new(std::collections::HashSet::new());

    static ACCEPTED_HTTP_SOCKETS: RefCell<HashMap<(AgentId, u64), ObjectRef>> = RefCell::new(HashMap::new());

    static INJECTED_HTTP_SOCKET_READS: RefCell<HashMap<(AgentId, u64), VecDeque<Vec<u8>>>> = RefCell::new(HashMap::new());
}

pub(crate) fn inject_http_owned_socket_data(rt: &Runtime, stream_id: u64, bytes: Vec<u8>) {
    if bytes.is_empty() {
        return;
    }
    INJECTED_HTTP_SOCKET_READS.with(|reads| {
        reads
            .borrow_mut()
            .entry((rt.agent_id(), stream_id))
            .or_default()
            .push_back(bytes);
    });
}

fn take_injected_http_owned_socket_data(rt: &Runtime, stream_id: u64) -> Option<Vec<u8>> {
    INJECTED_HTTP_SOCKET_READS.with(|reads| {
        let mut reads = reads.borrow_mut();
        let key = (rt.agent_id(), stream_id);
        let bytes = reads.get_mut(&key).and_then(VecDeque::pop_front);
        if reads.get(&key).is_some_and(VecDeque::is_empty) {
            reads.remove(&key);
        }
        bytes
    })
}

fn cancel_pending_client(request: ObjectRef) {
    PENDING_CLIENT_REQS.with(|pending| {
        for entry in pending.borrow().iter().flatten() {
            if entry.request == request {
                entry.cancel.store(true, Ordering::SeqCst);
            }
        }
    });
}

fn retire_pending_client_response(rt: &mut Runtime, request: ObjectRef) {
    let root_key = PENDING_CLIENT_REQS.with(|pending| {
        let mut entries = pending.borrow_mut();
        for entry in entries.iter_mut() {
            let Some(current) = entry.as_ref() else {
                continue;
            };
            if current.request == request {
                current.cancel.store(true, Ordering::SeqCst);
                return entry.take().map(|retired| retired.root_key);
            }
        }
        None
    });
    if let Some(root_key) = root_key {
        rt.release_host_roots(&root_key);
    }
}

fn destroy_client_response(rt: &mut Runtime, response: ObjectRef, error: Option<Value>) {
    if matches!(rt.object_get(response, "destroyed"), Value::Boolean(true)) {
        return;
    }
    rt.object_set(response, "destroyed".into(), Value::Boolean(true));
    rt.object_set(response, "readable".into(), Value::Boolean(false));
    rt.object_set(response, "readableAborted".into(), Value::Boolean(true));
    abort_incoming_signal(rt, response);
    if let Some(error) = &error {
        rt.object_set(response, "errored".into(), error.clone());
        res_fail(rt, response, error.clone());
    }

    let terminal_after_end = matches!(
        rt.object_get(response, RES_END_EMITTED),
        Value::Boolean(true)
    );
    if !terminal_after_end {
        if let Value::Object(request) = rt.object_get(response, "__cruft_client_request") {
            retire_pending_client_response(rt, request);
            if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
                clear_custom_agent_transport(rt, request, socket);
                if let (Value::Object(agent), Value::String(pool_name)) = (
                    rt.object_get(socket, "__cruft_http_agent_owner"),
                    rt.object_get(socket, SOCKET_POOL_NAME_SLOT),
                ) {
                    agent_forget_socket_member(rt, agent, pool_name.as_str(), socket);
                    refresh_agent_total_socket_count(rt, agent);
                }
                let reset = rt.object_get(socket, "resetAndDestroy");
                if rt.is_callable(&reset) {
                    let _ = rt.call_function(reset, Value::Object(socket), Vec::new());
                }
            }
        }
    }
    let mut roots = vec![response];
    if let Some(Value::Object(error)) = &error {
        roots.push(*error);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http.client.response.destroy",
        roots,
        move |rt| {
            if let Some(error) = error {
                if !emit_res_event(rt, response, "error", vec![error.clone()])?
                    && crate::process::has_process_listener(rt, "uncaughtException")
                {
                    crate::process::emit_process_event(
                        rt,
                        "uncaughtException",
                        vec![error, Value::Undefined],
                    );
                }
            }
            rt.object_set(response, "closed".into(), Value::Boolean(true));
            emit_res_event(rt, response, "close", Vec::new())?;
            Ok(())
        },
    );
}

fn server_accepted_sockets(rt: &mut Runtime, server: ObjectRef) -> ObjectRef {
    match rt.object_get(server, SERVER_ACCEPTED_SOCKETS_SLOT) {
        Value::Object(sockets) => sockets,
        _ => {
            let sockets = new_object(rt);
            rt.set_engine_sentinel(server, SERVER_ACCEPTED_SOCKETS_SLOT, Value::Object(sockets));
            sockets
        }
    }
}

fn retain_accepted_socket(rt: &mut Runtime, server: ObjectRef, stream_id: u64, socket: ObjectRef) {
    rt.retain_host_roots(
        format!("http:accepted:{stream_id}"),
        vec![Value::Object(socket)],
    );
    let sockets = server_accepted_sockets(rt, server);
    rt.object_set(sockets, stream_id.to_string(), Value::Object(socket));
}

fn release_accepted_socket(rt: &mut Runtime, server: ObjectRef, stream_id: u64) {
    if let Value::Object(sockets) = rt.object_get(server, SERVER_ACCEPTED_SOCKETS_SLOT) {
        rt.object_set(sockets, stream_id.to_string(), Value::Undefined);
    }
    rt.release_host_roots(&format!("http:accepted:{stream_id}"));
}

fn install_http_owned_socket_error_cutover(
    rt: &mut Runtime,
    server: ObjectRef,
    stream_id: u64,
    socket: ObjectRef,
) {
    let listener = make_callable_rooted(
        rt,
        "http.server.acceptedSocketError",
        vec![server, socket],
        move |rt, _args| {
            if matches!(
                rt.object_get(socket, "__cruft_http_socket_error_cutover"),
                Value::Boolean(true)
            ) {
                return Ok(Value::Undefined);
            }
            rt.set_engine_sentinel(
                socket,
                "__cruft_http_socket_error_cutover",
                Value::Boolean(true),
            );
            release_accepted_socket(rt, server, stream_id);
            ACCEPTED_HTTP_SOCKETS.with(|sockets| {
                sockets.borrow_mut().remove(&(rt.agent_id(), stream_id));
            });
            INJECTED_HTTP_SOCKET_READS.with(|reads| {
                reads.borrow_mut().remove(&(rt.agent_id(), stream_id));
            });
            PARKED_CONNS.with(|parked| {
                parked.borrow_mut().remove(&stream_id);
            });
            READINESS_OWNERS.with(|owners| {
                owners.borrow_mut().remove(&stream_id);
            });
            clear_http_header_deadline(rt, stream_id);
            clear_http_request_deadline(rt, stream_id);
            clear_http_owned_socket_timeout(rt, stream_id);
            let destroy = rt.object_get(socket, "destroy");
            if rt.is_callable(&destroy) {
                let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
            }
            Ok(Value::Undefined)
        },
    );
    let on = rt.object_get(socket, "on");
    if rt.is_callable(&on) {
        let _ = rt.call_function(
            on,
            Value::Object(socket),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("error"))),
                Value::Object(listener),
            ],
        );
    }
}

fn accepted_server_stream_ids(
    rt: &mut Runtime,
    server: ObjectRef,
) -> Result<Vec<u64>, RuntimeError> {
    let Value::Object(sockets) = rt.object_get(server, SERVER_ACCEPTED_SOCKETS_SLOT) else {
        return Ok(Vec::new());
    };
    let Value::Object(keys) = rt.own_enumerable_string_keys_via(&Value::Object(sockets))? else {
        return Ok(Vec::new());
    };
    Ok((0..rt.array_length(keys))
        .filter_map(|index| match rt.object_get(keys, &index.to_string()) {
            Value::String(key) => key.parse::<u64>().ok(),
            _ => None,
        })
        .collect())
}

fn close_accepted_http_stream(rt: &mut Runtime, stream_id: u64) {

    let socket = ACCEPTED_HTTP_SOCKETS
        .with(|sockets| sockets.borrow_mut().remove(&(rt.agent_id(), stream_id)));
    INJECTED_HTTP_SOCKET_READS.with(|reads| {
        reads.borrow_mut().remove(&(rt.agent_id(), stream_id));
    });
    PARKED_CONNS.with(|parked| {
        parked.borrow_mut().remove(&stream_id);
    });
    READINESS_OWNERS.with(|owners| {
        owners.borrow_mut().remove(&stream_id);
    });
    clear_http_header_deadline(rt, stream_id);
    clear_http_owned_socket_timeout(rt, stream_id);
    let _ = rusty_sockets::stream_deregister_readable(stream_id);
    let _ = rusty_sockets::stream_shutdown_write(stream_id);
    let _ = rusty_sockets::handle_close(stream_id);
    if let Some(socket) = socket {
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "http.transport.close",
            vec![socket],
            move |rt| {
                rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
                rt.object_set(socket, "readable".into(), Value::Boolean(false));
                rt.object_set(socket, "writable".into(), Value::Boolean(false));
                rt.object_set(socket, "_handle".into(), Value::Null);
                crate::net::emit_socket_close_result(rt, socket)
            },
        );
    }
    rt.release_host_roots(&format!("http:accepted:{stream_id}"));
}

fn close_parked_server_connections(rt: &mut Runtime, server_id: usize) {
    let agent_id = rt.agent_id();
    let Some(server) = get_server_for_runtime(rt, server_id) else {
        return;
    };
    let streams = match accepted_server_stream_ids(rt, server.server_object) {
        Ok(streams) => streams,
        Err(error) => {
            report_listener_exception(rt, error);
            return;
        }
    };
    for stream_id in streams {
        let partial = PENDING_HTTP_HEAD_BYTES.with(|heads| {
            heads
                .borrow()
                .get(&stream_id)
                .is_some_and(|bytes| !bytes.is_empty())
        });
        let active_response = STREAMING_CONNS.with(|connections| {
            connections.borrow().iter().any(|connection| {
                connection.agent_id == agent_id && connection.stream_id == Some(stream_id)
            })
        });
        let dispatching = HTTP_REQUEST_DISPATCH
            .with(|dispatch| dispatch.borrow().contains(&(agent_id, stream_id)));
        if partial
            || dispatching
            || active_response
            || has_pending_http_request_deadline(rt, stream_id)
        {
            continue;
        }
        close_accepted_http_stream(rt, stream_id);
    }
}

fn finish_draining_http_servers(rt: &mut Runtime) -> Result<(), RuntimeError> {
    let ids: Vec<usize> = HTTP_SERVER_DRAINS.with(|drains| {
        drains
            .borrow()
            .keys()
            .filter_map(|(agent, id)| (*agent == rt.agent_id()).then_some(*id))
            .collect()
    });
    for id in ids {
        let Some(server) = get_server_for_runtime(rt, id) else {
            continue;
        };
        let streams = accepted_server_stream_ids(rt, server.server_object)?;
        let live = ACCEPTED_HTTP_SOCKETS.with(|sockets| {
            streams
                .iter()
                .any(|stream| sockets.borrow().contains_key(&(rt.agent_id(), *stream)))
        });
        if live {
            continue;
        }
        let callbacks = HTTP_SERVER_DRAINS.with(|drains| {
            drains
                .borrow_mut()
                .remove(&(rt.agent_id(), id))
                .unwrap_or_default()
        });
        remove_server_for_runtime(rt, id);
        let object = server.server_object;
        let mut roots = vec![object];
        roots.extend(callbacks.iter().filter_map(|value| match value {
            Value::Object(object) => Some(*object),
            _ => None,
        }));
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "http.server.drain.close",
            roots,
            move |rt| {
                emit_named_event(rt, object, "close", Vec::new());
                for callback in callbacks {
                    rt.call_function(callback, Value::Object(object), vec![Value::Undefined])?;
                }
                Ok(())
            },
        );
    }
    Ok(())
}

fn close_all_server_connections(
    rt: &mut Runtime,
    server_id: usize,
    server: ObjectRef,
) -> Result<(), RuntimeError> {
    let stream_ids = accepted_server_stream_ids(rt, server)?;
    let stream_set: std::collections::HashSet<u64> = stream_ids.iter().copied().collect();
    let agent_id = rt.agent_id();
    let roots: Vec<String> = STREAMING_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let roots = connections
            .iter()
            .filter(|connection| {
                connection.agent_id == agent_id
                    && connection.server_id == Some(server_id)
                    && connection
                        .stream_id
                        .is_some_and(|stream_id| stream_set.contains(&stream_id))
            })
            .map(|connection| connection.root_key.clone())
            .collect();
        connections.retain(|connection| {
            !(connection.agent_id == agent_id
                && connection.server_id == Some(server_id)
                && connection
                    .stream_id
                    .is_some_and(|stream_id| stream_set.contains(&stream_id)))
        });
        roots
    });
    for root in roots {
        rt.release_host_roots(&root);
    }
    for stream_id in stream_ids {
        close_accepted_http_stream(rt, stream_id);
        release_accepted_socket(rt, server, stream_id);
    }
    Ok(())
}

pub(crate) fn take_async_response_handoff() -> bool {
    WENT_ASYNC.with(|c| c.replace(false))
}

fn next_server_id(server: ActiveHttpServer) -> usize {
    HTTP_SERVERS.with(|servers| {
        let mut servers = servers.borrow_mut();
        if let Some((idx, slot)) = servers.iter_mut().enumerate().find(|(_, s)| s.is_none()) {
            *slot = Some(server);
            idx
        } else {
            servers.push(Some(server));
            servers.len() - 1
        }
    })
}

fn get_server(id: usize) -> Option<ActiveHttpServer> {
    HTTP_SERVERS.with(|servers| servers.borrow().get(id).and_then(|s| s.clone()))
}

fn get_server_for_runtime(rt: &Runtime, id: usize) -> Option<ActiveHttpServer> {
    let agent_id = rt.agent_id();
    get_server(id).filter(|server| server.agent_id == agent_id)
}

fn remove_server(id: usize) -> Option<ActiveHttpServer> {
    HTTP_SERVERS.with(|servers| servers.borrow_mut().get_mut(id).and_then(|s| s.take()))
}

fn remove_server_for_runtime(rt: &Runtime, id: usize) -> Option<ActiveHttpServer> {
    let agent_id = rt.agent_id();
    HTTP_SERVERS.with(|servers| {
        let mut servers = servers.borrow_mut();
        let slot = servers.get_mut(id)?;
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

fn set_server_refed(rt: &Runtime, id: usize, refed: bool) -> bool {
    let agent_id = rt.agent_id();
    HTTP_SERVERS.with(|servers| {
        if let Some(Some(server)) = servers.borrow_mut().get_mut(id) {
            if server.agent_id != agent_id {
                return false;
            }
            server.refed = refed;
            true
        } else {
            false
        }
    })
}

pub(crate) fn has_refed_handles(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    HTTP_SERVERS.with(|servers| {
        servers.borrow().iter().flatten().any(|server| {
            server.agent_id == agent_id && server.refed && server.listener_handle != 0
        })
    })
}

fn set_internal_slot(rt: &mut Runtime, obj: ObjectRef, name: &str, value: Value) {
    rt.set_engine_sentinel(obj, name, value);
}

fn value_to_string(rt: &mut Runtime, v: &Value) -> Result<String, RuntimeError> {
    rt.coerce_to_string(v)
}

fn is_http_token_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

fn is_valid_header_value_text(text: &str, relaxed: bool) -> bool {
    text.chars().all(|character| {
        let unit = character as u32;
        if unit > 0xff {
            return false;
        }
        if relaxed {
            !matches!(unit, 0 | 0x0d | 0x0a)
        } else {
            unit == 0x09 || (0x20..=0x7e).contains(&unit) || (0x80..=0xff).contains(&unit)
        }
    })
}

fn is_valid_header_value(rt: &mut Runtime, value: &Value, relaxed: bool) -> bool {
    let values = match value {
        Value::Object(id) if is_js_array(rt, *id) => (0..rt.array_length(*id))
            .map(|index| rt.object_get(*id, &index.to_string()))
            .collect::<Vec<_>>(),
        _ => vec![value.clone()],
    };
    values.into_iter().all(|value| {
        !matches!(value, Value::Undefined)
            && value_to_string(rt, &value)
                .map(|text| is_valid_header_value_text(&text, relaxed))
                .unwrap_or(false)
    })
}

fn header_value_validation_mode(
    rt: &mut Runtime,
    options: Option<&Value>,
) -> Result<bool, RuntimeError> {
    let Some(options) = options else {
        return Ok(false);
    };
    if matches!(options, Value::Undefined) {
        return Ok(false);
    }
    let Value::Object(options) = options else {
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options\" argument must be of type object.",
        ));
    };
    match rt.object_get(*options, "httpValidation") {
        Value::Undefined => Ok(false),
        Value::String(ref mode) if mode.as_str() == "strict" => Ok(false),
        Value::String(ref mode) if mode.as_str() == "relaxed" => Ok(true),
        _ => Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_ARG_VALUE",
            "The \"httpValidation\" option must be one of 'strict' or 'relaxed'",
        )),
    }
}

fn validate_outgoing_header_value(
    rt: &mut Runtime,
    owner: ObjectRef,
    name: &str,
    value: &Value,
) -> Result<(), RuntimeError> {
    let relaxed = matches!(
        rt.object_get(owner, HEADER_VALIDATION_SLOT),
        Value::String(ref mode) if matches!(mode.as_str(), "relaxed" | "insecure")
    );
    let values = match value {
        Value::Object(id) if is_js_array(rt, *id) => (0..rt.array_length(*id))
            .map(|index| rt.object_get(*id, &index.to_string()))
            .collect::<Vec<_>>(),
        _ => vec![value.clone()],
    };
    for value in values {
        if matches!(value, Value::Undefined) {
            let message = format!("Invalid value \"undefined\" for header \"{name}\"");
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_HTTP_INVALID_HEADER_VALUE",
                &message,
            )));
        }
        let text = value_to_string(rt, &value)?;
        if !is_valid_header_value_text(&text, relaxed) {
            let message = format!("Invalid character in header content [\"{name}\"]");
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_INVALID_CHAR",
                &message,
            )));
        }
    }
    Ok(())
}

fn validate_outgoing_header_name(
    rt: &mut Runtime,
    value: Option<&Value>,
    label: &str,
) -> Result<String, RuntimeError> {
    let name = match value {
        Some(value) => value_to_string(rt, value)?,
        None => "undefined".to_string(),
    };

    let valid = matches!(value, Some(Value::String(_))) && is_http_token_name(&name);
    if valid {
        Ok(name)
    } else {
        Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_HTTP_TOKEN",
            &format!("{label} name must be a valid HTTP token [\"{name}\"]"),
        ))
    }
}

fn outgoing_write_chunk_error(rt: &mut Runtime, chunk: &Value) -> RuntimeError {
    if matches!(chunk, Value::Null) {
        return http2_compat_type_error(
            rt,
            "ERR_STREAM_NULL_VALUES",
            "May not write null values to stream",
        );
    }
    let received = match chunk {
        Value::Undefined => "undefined".to_string(),
        Value::Number(number) => format!("type number ({number})"),
        Value::Boolean(value) => format!("type boolean ({value})"),
        _ => value_to_string(rt, chunk).unwrap_or_else(|_| "an invalid value".to_string()),
    };
    http2_compat_type_error(
        rt,
        "ERR_INVALID_ARG_TYPE",
        &format!(
            "The \"chunk\" argument must be of type string or an instance of Buffer or Uint8Array. Received {received}"
        ),
    )
}

fn outgoing_write_chunk_is_valid(rt: &Runtime, chunk: &Value) -> bool {
    matches!(chunk, Value::String(_))
        || matches!(chunk, Value::Object(id) if rt.typed_array_view_bytes(*id).is_some())
}

fn pem_option_string(rt: &mut Runtime, v: Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.as_str().to_string()),
        Value::Object(id) => {
            if let Some(bytes) = rt.typed_array_view_bytes(id) {
                return Some(String::from_utf8_lossy(&bytes).to_string());
            }
            let receiver = Value::Object(id);
            let _receiver_roots = rt.push_temporary_value_roots(std::slice::from_ref(&receiver));
            let ts = rt.object_get(id, "toString");
            if rt.is_callable(&ts) {
                match rt.call_function(ts, receiver, Vec::new()) {
                    Ok(Value::String(s)) => Some(s.as_str().to_string()),
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn ca_option_string(rt: &mut Runtime, v: Value) -> Option<String> {
    match v {
        Value::Object(id) if is_js_array(rt, id) => {
            let mut parts = Vec::new();
            for i in 0..rt.array_length(id) {
                if let Some(pem) = pem_option_string(rt, rt.object_get(id, &i.to_string())) {
                    parts.push(pem);
                }
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        }
        other => pem_option_string(rt, other),
    }
}

pub(crate) fn is_js_array(rt: &mut Runtime, id: ObjectRef) -> bool {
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

fn value_to_bytes(rt: &mut Runtime, v: &Value) -> Result<Vec<u8>, RuntimeError> {

    if let Value::Object(id) = v {
        if let Some(bytes) = rt.typed_array_view_bytes(*id) {
            return Ok(bytes);
        }
        if let Value::Number(n) = rt.object_get(*id, "length") {
            let len = n.max(0.0) as usize;
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                out.push(match rt.object_get(*id, &i.to_string()) {
                    Value::Number(b) => b as u8,
                    _ => 0,
                });
            }
            return Ok(out);
        }
    }
    Ok(value_to_string(rt, v)?.into_bytes())
}

fn value_to_bytes_with_encoding(
    rt: &mut Runtime,
    v: &Value,
    encoding: Option<&str>,
) -> Result<Vec<u8>, RuntimeError> {
    if matches!(v, Value::Object(_)) {
        return value_to_bytes(rt, v);
    }
    let text = value_to_string(rt, v)?;
    Ok(
        match encoding.unwrap_or("utf8").to_ascii_lowercase().as_str() {
            "latin1" | "binary" => text
                .chars()
                .map(|character| character as u32 as u8)
                .collect(),
            "ascii" => text
                .chars()
                .map(|character| (character as u32 & 0x7f) as u8)
                .collect(),
            "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => text
                .encode_utf16()
                .flat_map(|unit| unit.to_le_bytes())
                .collect(),
            _ => text.into_bytes(),
        },
    )
}

fn client_request_body_bytes(rt: &mut Runtime, request: ObjectRef) -> Vec<u8> {
    match rt.object_get(request, "__cruft_body") {
        Value::Object(body) => rt.typed_array_view_bytes(body).unwrap_or_default(),
        Value::String(body) => body.as_bytes().to_vec(),
        _ => Vec::new(),
    }
}

fn client_request_append_body(
    rt: &mut Runtime,
    request: ObjectRef,
    chunk: &Value,
) -> Result<usize, RuntimeError> {
    let mut body = client_request_body_bytes(rt, request);
    body.extend(value_to_bytes(rt, chunk)?);
    let length = body.len();
    let body_buffer = http_buffer_from_bytes(rt, &body);
    rt.set_engine_sentinel(request, "__cruft_body", body_buffer);
    Ok(length)
}

fn percent_decode_static_path(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hi = (bytes[i + 1] as char).to_digit(16)?;
                let lo = (bytes[i + 2] as char).to_digit(16)?;
                out.push(((hi << 4) | lo) as u8);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn static_request_path(url: &str) -> &str {
    let after_authority = url
        .find("://")
        .and_then(|scheme| url[scheme + 3..].find('/').map(|slash| scheme + 3 + slash))
        .unwrap_or(0);
    let path_and_query = &url[after_authority..];
    let end = path_and_query
        .find(['?', '#'])
        .unwrap_or(path_and_query.len());
    &path_and_query[..end]
}

fn clean_static_relative_path(path: &str) -> Option<PathBuf> {
    if path.contains('\0') || path.contains('\\') {
        return None;
    }
    let decoded = percent_decode_static_path(path)?;
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut rel = PathBuf::new();
    for component in Path::new(decoded.trim_start_matches('/')).components() {
        match component {
            Component::Normal(part) => rel.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(rel)
}

fn mime_for_static_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn make_static_file_response(
    rt: &mut Runtime,
    path: &Path,
    meta: &std::fs::Metadata,
    bytes: Vec<u8>,
    request: ObjectRef,
) -> Result<Value, RuntimeError> {
    let response = new_object(rt);
    let method = match rt.object_get(request, "method") {
        Value::String(s) => s.as_str().to_ascii_uppercase(),
        _ => "GET".to_string(),
    };
    let mtime_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let etag = format!("W/\"{:x}-{:x}\"", meta.len(), mtime_secs);
    let last_modified = format_http_date(mtime_secs);

    let if_match = static_request_header(rt, request, "if-match");
    let if_none_match = static_request_header(rt, request, "if-none-match");
    let if_unmodified_since = static_request_header(rt, request, "if-unmodified-since");
    let if_modified_since = static_request_header(rt, request, "if-modified-since");
    let range = static_request_header(rt, request, "range");
    let mut status = 200u16;
    let mut body_bytes = bytes;
    let mut content_range = None;
    if if_match
        .as_deref()
        .map(|v| !static_etag_list_matches(v, &etag))
        .unwrap_or(false)
        || if_unmodified_since
            .as_deref()
            .and_then(parse_http_date)
            .map(|since| mtime_secs > since)
            .unwrap_or(false)
    {
        status = 412;
        body_bytes = Vec::new();
    } else if if_none_match
        .as_deref()
        .map(|v| static_etag_list_matches(v, &etag))
        .unwrap_or(false)
    {
        status = 304;
        body_bytes = Vec::new();
    } else if if_modified_since
        .as_deref()
        .and_then(parse_http_date)
        .map(|since| mtime_secs <= since)
        .unwrap_or(false)
    {
        status = 304;
        body_bytes = Vec::new();
    } else if method != "HEAD" {
        if let Some(range) = range {
            if let Some((range_status, sliced, header)) =
                apply_single_static_range(&range, &body_bytes)
            {
                status = range_status;
                body_bytes = sliced;
                content_range = Some(header);
            }
        }
    }
    if method == "HEAD" {
        body_bytes = Vec::new();
    }

    rt.object_set(response, "status".into(), Value::Number(status as f64));

    let headers = new_object(rt);
    rt.object_set(
        headers,
        "content-type".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            mime_for_static_path(path),
        ))),
    );
    rt.object_set(
        headers,
        "accept-ranges".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("bytes"))),
    );
    rt.object_set(
        headers,
        "last-modified".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            last_modified,
        ))),
    );
    rt.object_set(
        headers,
        "etag".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(etag))),
    );
    if let Some(content_range) = content_range {
        rt.object_set(
            headers,
            "content-range".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                content_range,
            ))),
        );
    }
    rt.object_set(response, "headers".into(), Value::Object(headers));

    let body = String::from_utf8_lossy(&body_bytes).into_owned();
    rt.object_set(
        response,
        "body".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(body))),
    );
    rt.object_set(
        response,
        "__body_bytes".into(),
        Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from_latin1_bytes(body_bytes),
        )),
    );
    Ok(Value::Object(response))
}

fn make_static_dir_resolver(rt: &mut Runtime, root: String, index: Option<String>) -> ObjectRef {
    let resolver = new_object(rt);
    rt.object_set(
        resolver,
        STATIC_DIR_ROOT_SLOT.into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(root))),
    );
    if let Some(index) = index {
        rt.object_set(
            resolver,
            STATIC_DIR_INDEX_SLOT.into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(index))),
        );
    }
    register_method(rt, resolver, "respond", |rt, args| {
        let resolver = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        let request = args.first().cloned().unwrap_or(Value::Undefined);
        static_dir_respond(rt, resolver, &request)
    });
    resolver
}

fn maybe_push_date_header(rt: &mut Runtime, res: ObjectRef, headers: &mut Vec<(String, String)>) {
    if matches!(rt.object_get(res, "sendDate"), Value::Boolean(false)) {
        return;
    }
    if headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("date")) {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    headers.push(("Date".into(), format_http_date(now)));
}

pub(crate) fn format_http_date_pub(secs: u64) -> String {
    format_http_date(secs)
}

fn format_http_date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    let weekday = HTTP_WEEKDAYS[((days + 4).rem_euclid(7)) as usize];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        weekday,
        day,
        HTTP_MONTHS[(month - 1) as usize],
        year,
        hour,
        minute,
        second
    )
}

fn parse_http_date(s: &str) -> Option<u64> {
    let (_, rest) = s.split_once(',')?;
    let mut parts = rest.trim().split_ascii_whitespace();
    let day = parts.next()?.parse::<u32>().ok()?;
    let month_s = parts.next()?;
    let month = HTTP_MONTHS
        .iter()
        .position(|m| m.eq_ignore_ascii_case(month_s))? as u32
        + 1;
    let year = parts.next()?.parse::<i32>().ok()?;
    let time = parts.next()?;
    if !parts.next()?.eq_ignore_ascii_case("GMT") || parts.next().is_some() {
        return None;
    }
    let mut time_parts = time.split(':');
    let hour = time_parts.next()?.parse::<u32>().ok()?;
    let minute = time_parts.next()?.parse::<u32>().ok()?;
    let second = time_parts.next()?.parse::<u32>().ok()?;
    if time_parts.next().is_some()
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    Some(days as u64 * 86_400 + hour as u64 * 3_600 + minute as u64 * 60 + second as u64)
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let mut y = year as i64;
    let m = month as i64;
    let d = day as i64;
    y -= (m <= 2) as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn static_request_header(rt: &mut Runtime, request: ObjectRef, name: &str) -> Option<String> {
    let headers = match rt.object_get(request, "headers") {
        Value::Object(id) => id,
        _ => return None,
    };
    let bag = match rt.object_get(headers, "__headers") {
        Value::Object(id) => id,
        _ => headers,
    };
    match rt.object_get(bag, name) {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn static_etag_list_matches(value: &str, etag: &str) -> bool {
    value
        .split(',')
        .map(|part| part.trim())
        .any(|part| part == etag || part == "*")
}

fn apply_single_static_range(range: &str, bytes: &[u8]) -> Option<(u16, Vec<u8>, String)> {
    let spec = range.strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let len = bytes.len() as u64;
    let (start, end) = if let Some(suffix) = spec.strip_prefix('-') {
        let n = suffix.parse::<u64>().ok()?;
        if n == 0 || len == 0 {
            return Some((416, Vec::new(), format!("bytes */{len}")));
        }
        (len.saturating_sub(n), len - 1)
    } else {
        let (start_s, end_s) = spec.split_once('-')?;
        let start = start_s.parse::<u64>().ok()?;
        let end = if end_s.is_empty() {
            len.saturating_sub(1)
        } else {
            end_s.parse::<u64>().ok()?
        };
        (start, end)
    };
    if len == 0 || start >= len || end < start {
        return Some((416, Vec::new(), format!("bytes */{len}")));
    }
    let end = end.min(len - 1);
    let sliced = bytes[start as usize..=end as usize].to_vec();
    Some((206, sliced, format!("bytes {start}-{end}/{len}")))
}

fn static_dir_respond(
    rt: &mut Runtime,
    resolver: ObjectRef,
    request: &Value,
) -> Result<Value, RuntimeError> {
    let root = match rt.object_get(resolver, STATIC_DIR_ROOT_SLOT) {
        Value::String(s) => PathBuf::from(s.as_str()),
        _ => return Ok(Value::Null),
    };
    let index = match rt.object_get(resolver, STATIC_DIR_INDEX_SLOT) {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    };
    let request = match request {
        Value::Object(id) => *id,
        _ => return Ok(Value::Null),
    };
    let url = match rt.object_get(request, "url") {
        Value::String(s) => s.as_str().to_string(),
        _ => return Ok(Value::Null),
    };
    let rel = match clean_static_relative_path(static_request_path(&url)) {
        Some(rel) => rel,
        None => return Ok(Value::Null),
    };
    let root_canon = match std::fs::canonicalize(&root) {
        Ok(p) => p,
        Err(_) => return Ok(Value::Null),
    };
    let mut target = root_canon.join(rel);
    let meta = match std::fs::metadata(&target) {
        Ok(m) => m,
        Err(_) => return Ok(Value::Null),
    };
    if meta.is_dir() {
        let Some(index) = index else {
            return Ok(Value::Null);
        };
        target = target.join(index);
    }
    let target_canon = match std::fs::canonicalize(&target) {
        Ok(p) => p,
        Err(_) => return Ok(Value::Null),
    };
    if !target_canon.starts_with(&root_canon) {
        return Ok(Value::Null);
    }
    let meta = match std::fs::metadata(&target_canon) {
        Ok(m) if m.is_file() => m,
        _ => return Ok(Value::Null),
    };
    let bytes = match std::fs::read(&target_canon) {
        Ok(b) => b,
        Err(_) => return Ok(Value::Null),
    };

    make_static_file_response(rt, &target_canon, &meta, bytes, request)
}

fn make_static_adapter_request(rt: &mut Runtime, request: ObjectRef, url: String) -> ObjectRef {
    let adapted = new_object(rt);
    rt.object_set(
        adapted,
        "url".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(url))),
    );
    let method = rt.object_get(request, "method");
    if !matches!(method, Value::Undefined) {
        rt.object_set(adapted, "method".into(), method);
    }
    let headers = rt.object_get(request, "headers");
    if !matches!(headers, Value::Undefined) {
        rt.object_set(adapted, "headers".into(), headers);
    }
    adapted
}

fn make_static_not_found_response(rt: &mut Runtime) -> Value {
    let response = new_object(rt);
    rt.object_set(response, "status".into(), Value::Number(404.0));
    rt.object_set(
        response,
        "body".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "Not Found",
        ))),
    );
    Value::Object(response)
}

fn make_bun_static_routes_handler(
    rt: &mut Runtime,
    routes: ObjectRef,
    fetch: Value,
) -> Result<ObjectRef, RuntimeError> {
    let mut static_routes = Vec::<(String, ObjectRef)>::new();
    for key in rt.ordinary_own_enumerable_string_keys(routes) {
        let Some(prefix) = key.strip_suffix('*') else {
            continue;
        };
        if !prefix.ends_with('/') {
            continue;
        }
        let entry = match rt.object_get(routes, &key) {
            Value::Object(id) => id,
            _ => continue,
        };
        let dir = match rt.object_get(entry, "dir") {
            Value::String(s) => s.as_str().to_string(),
            _ => continue,
        };
        let index = Some("index.html".to_string());
        let resolver = make_static_dir_resolver(rt, dir, index);
        static_routes.push((prefix.to_string(), resolver));
    }
    let mut roots: Vec<ObjectRef> = static_routes
        .iter()
        .map(|(_, resolver)| *resolver)
        .collect();
    if let Value::Object(id) = &fetch {
        roots.push(*id);
    }
    Ok(crate::register::make_callable_rooted(
        rt,
        "Bun.serve.routes.fetch",
        roots,
        move |rt, args| {
            let request = match args.first() {
                Some(Value::Object(id)) => *id,
                _ => return Ok(make_static_not_found_response(rt)),
            };
            let url = match rt.object_get(request, "url") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let path = static_request_path(&url).to_string();
            for (prefix, resolver) in &static_routes {
                if path.starts_with(prefix) {
                    let suffix = format!("/{}", &path[prefix.len()..]);
                    let adapted = make_static_adapter_request(rt, request, suffix);
                    let response = static_dir_respond(rt, *resolver, &Value::Object(adapted))?;
                    if !matches!(response, Value::Null | Value::Undefined) {
                        return Ok(response);
                    }
                }
            }
            if rt.is_callable(&fetch) {
                rt.call_function(fetch.clone(), Value::Undefined, args.to_vec())
            } else {
                Ok(make_static_not_found_response(rt))
            }
        },
    ))
}

fn make_serve_websocket_handler(rt: &mut Runtime, fetch: Value, websocket: ObjectRef) -> ObjectRef {
    let mut roots = vec![websocket];
    if let Value::Object(id) = fetch {
        roots.push(id);
    }
    crate::register::make_callable_rooted(
        rt,
        "cruft:serve.websocket.fetch",
        roots,
        move |rt, args| {
            let request = args.first().cloned().unwrap_or(Value::Undefined);
            if crate::ws::is_upgrade_request(rt, &request)? {
                return crate::ws::accept_websocket(rt, &request, Some(&Value::Object(websocket)));
            }
            if rt.is_callable(&fetch) {
                rt.call_function(fetch.clone(), Value::Undefined, args.to_vec())
            } else {
                Ok(make_static_not_found_response(rt))
            }
        },
    )
}

fn serve_from_options(
    rt: &mut Runtime,
    opts: ObjectRef,
    net_cap: caps::Net,
    label: &str,
) -> Result<Value, RuntimeError> {
    let mut handler = if let Value::Object(routes) = rt.object_get(opts, "routes") {
        let fetch = rt.object_get(opts, "fetch");
        Value::Object(make_bun_static_routes_handler(rt, routes, fetch)?)
    } else {
        rt.object_get(opts, "handler")
    };
    if !rt.is_callable(&handler) {
        handler = rt.object_get(opts, "fetch");
    }
    if let Value::Object(websocket) = rt.object_get(opts, "websocket") {
        handler = Value::Object(make_serve_websocket_handler(rt, handler, websocket));
    }
    if !rt.is_callable(&handler) {
        return Err(RuntimeError::TypeError(format!(
            "{label}: handler/fetch must be callable or routes must include static dir entries"
        )));
    }
    let port = match rt.object_get(opts, "port") {
        Value::Number(n) => Value::Number(n),
        Value::String(s) => Value::String(s),
        _ => return Err(RuntimeError::TypeError(format!("{label}: port required"))),
    };
    let hostname = rt.object_get(opts, "hostname");
    let on_listen = rt.object_get(opts, "onListen");
    let tls = rt.object_get(opts, "tls");

    let server = if matches!(tls, Value::Object(_)) {
        let created = crate::tls::do_create_https_server(rt, &[tls, handler.clone()])?;
        if let Value::Object(sid) = created {
            set_internal_slot(rt, sid, CRUFT_FETCH_HANDLER_SLOT, handler);
            sid
        } else {
            return Err(RuntimeError::TypeError(format!(
                "{label}: createSecureServer did not return a server"
            )));
        }
    } else {
        make_cruft_http_server(rt, handler, net_cap)?
    };

    let mut listen_args = vec![port];
    if matches!(hostname, Value::String(_)) {
        listen_args.push(hostname);
    }
    if rt.is_callable(&on_listen) {
        listen_args.push(on_listen);
    }
    let listen = rt.object_get(server, "listen");
    rt.call_function(listen, Value::Object(server), listen_args)?;
    Ok(Value::Object(server))
}

fn current_body_bytes(rt: &mut Runtime, this: ObjectRef) -> Vec<u8> {
    match rt.object_get(this, BODY_SLOT) {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) => rt.typed_array_view_bytes(id).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn append_body_bytes(rt: &mut Runtime, this: ObjectRef, chunk: &[u8]) {
    let mut bytes = current_body_bytes(rt, this);
    bytes.extend_from_slice(chunk);
    let buf = rt.alloc_uint8_array_from_bytes(&bytes);
    set_internal_slot(rt, this, BODY_SLOT, Value::Object(buf));
}

const STREAM_ID_SLOT: &str = "__cruft_res_stream_id";
const TLS_RESPONSE_CONN_SLOT: &str = "__cruft_res_tls_conn";

const TLS_RESPONSE_PREACCOUNTED_SLOT: &str = "__cruft_res_tls_preaccounted";
const STREAM_HDR_SENT: &str = "__cruft_res_hdr_sent";
const ASYNC_BUFFERED_SLOT: &str = "__cruft_res_async_buffered";
const ASYNC_KEEP_ALIVE_SLOT: &str = "__cruft_res_async_keep_alive";
const ASYNC_HTTP_OWNED_WRITE_SLOT: &str = "__cruft_res_async_http_owned_write";
const ADOPTED_WRITABLE_SLOT: &str = "__cruft_res_adopted_writable";

struct StreamConn {
    agent_id: AgentId,
    server_id: Option<usize>,
    stream_id: Option<u64>,
    tls_conn_id: Option<usize>,
    keep_alive: bool,
    req: ObjectRef,
    res: ObjectRef,
    request_decoder: Option<rusty_http_codec::RequestDecoder>,
    pending_wire: Vec<u8>,
    pending_wire_offset: usize,

    discard_unread_body: bool,
    unread_body_pause_scheduled: bool,
    root_key: String,
}

enum ReadinessOwner {
    ServerParked {
        agent_id: AgentId,
        server_id: usize,
    },
    AgentIdle {
        agent_id: AgentId,
        agent: ObjectRef,
        socket: ObjectRef,
        pool_name: String,
    },
}

struct HttpOwnedSocketTimeout {
    agent_id: AgentId,
    realm: usize,
    policy: Option<rusty_js_runtime::interp::CompartmentContinuationPolicy>,
    socket: ObjectRef,
    timeout_ms: u64,
    last_activity: Instant,
    fired: bool,
}

struct PendingHttpHeaderDeadline {
    agent_id: AgentId,
    server_id: usize,
    deadline: Instant,
}

struct PendingHttpRequestDeadline {
    agent_id: AgentId,
    server_id: usize,
    deadline: Instant,
}

thread_local! {
    static STREAMING_CONNS: std::cell::RefCell<Vec<StreamConn>> =
        std::cell::RefCell::new(Vec::new());

    static PENDING_HTTP_OWNED_WRITES:
        std::cell::RefCell<std::collections::HashMap<(AgentId, ObjectRef), Vec<u8>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());

    static WENT_ASYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };

    static PARKED_CONNS: std::cell::RefCell<std::collections::HashMap<u64, (AgentId, usize)>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static READINESS_OWNERS: std::cell::RefCell<std::collections::HashMap<u64, ReadinessOwner>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static HTTP_OWNED_SOCKET_TIMEOUTS:
        std::cell::RefCell<std::collections::HashMap<u64, HttpOwnedSocketTimeout>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static PENDING_HTTP_HEADER_DEADLINES:
        std::cell::RefCell<std::collections::HashMap<u64, PendingHttpHeaderDeadline>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static PENDING_HTTP_REQUEST_DEADLINES:
        std::cell::RefCell<std::collections::HashMap<u64, PendingHttpRequestDeadline>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static PENDING_HTTP_HEAD_BYTES: std::cell::RefCell<std::collections::HashMap<u64, Vec<u8>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn has_pending_http_header_deadline(rt: &Runtime, stream_id: u64) -> bool {
    PENDING_HTTP_HEADER_DEADLINES.with(|deadlines| {
        deadlines
            .borrow()
            .get(&stream_id)
            .is_some_and(|deadline| deadline.agent_id == rt.agent_id())
    })
}

fn take_pending_http_head(stream_id: u64) -> Vec<u8> {
    PENDING_HTTP_HEAD_BYTES.with(|heads| heads.borrow_mut().remove(&stream_id).unwrap_or_default())
}

fn retain_pending_http_head(stream_id: u64, bytes: Vec<u8>) {
    PENDING_HTTP_HEAD_BYTES.with(|heads| {
        heads.borrow_mut().insert(stream_id, bytes);
    });
}

fn arm_http_header_deadline(rt: &Runtime, server_id: usize, stream_id: u64) {
    let Some(server) = get_server_for_runtime(rt, server_id) else {
        return;
    };
    let Value::Number(timeout) = rt.object_get(server.server_object, "headersTimeout") else {
        return;
    };
    if !timeout.is_finite() || timeout <= 0.0 {
        return;
    }
    PENDING_HTTP_HEADER_DEADLINES.with(|deadlines| {
        deadlines.borrow_mut().insert(
            stream_id,
            PendingHttpHeaderDeadline {
                agent_id: rt.agent_id(),
                server_id,
                deadline: Instant::now() + Duration::from_millis(timeout as u64),
            },
        );
    });
}

fn clear_http_header_deadline(rt: &Runtime, stream_id: u64) {
    PENDING_HTTP_HEADER_DEADLINES.with(|deadlines| {
        let mut deadlines = deadlines.borrow_mut();
        if deadlines
            .get(&stream_id)
            .is_some_and(|deadline| deadline.agent_id == rt.agent_id())
        {
            deadlines.remove(&stream_id);
        }
    });
    PENDING_HTTP_HEAD_BYTES.with(|heads| {
        heads.borrow_mut().remove(&stream_id);
    });
}

fn http_header_deadline_wait_ms(rt: &Runtime, server_id: usize, stream_id: u64) -> Option<u64> {
    PENDING_HTTP_HEADER_DEADLINES.with(|deadlines| {
        deadlines.borrow().get(&stream_id).and_then(|deadline| {
            (deadline.agent_id == rt.agent_id() && deadline.server_id == server_id)
                .then(|| deadline.deadline.saturating_duration_since(Instant::now()))
                .map(|remaining| remaining.as_millis().max(1) as u64)
        })
    })
}

fn http_header_deadline_expired(rt: &Runtime, server_id: usize, stream_id: u64) -> bool {
    PENDING_HTTP_HEADER_DEADLINES.with(|deadlines| {
        deadlines.borrow().get(&stream_id).is_some_and(|deadline| {
            deadline.agent_id == rt.agent_id()
                && deadline.server_id == server_id
                && Instant::now() >= deadline.deadline
        })
    })
}

fn expire_http_header_deadline(rt: &mut Runtime, server_id: usize, stream_id: u64) {
    clear_http_header_deadline(rt, stream_id);
    let _ = rusty_sockets::stream_deregister_readable(stream_id);
    let _ = rusty_sockets::stream_write_all(
        stream_id,
        b"HTTP/1.1 408 Request Timeout\r\nConnection: close\r\n\r\n",
    );
    let _ = rusty_sockets::stream_shutdown_write(stream_id);
    close_accepted_http_stream(rt, stream_id);
    if let Some(server) = get_server_for_runtime(rt, server_id) {
        release_accepted_socket(rt, server.server_object, stream_id);
    }
}

fn arm_http_request_deadline(rt: &Runtime, server_id: usize, stream_id: u64) {
    let Some(server) = get_server_for_runtime(rt, server_id) else {
        return;
    };
    let Value::Number(timeout) = rt.object_get(server.server_object, "requestTimeout") else {
        return;
    };
    if !timeout.is_finite() || timeout <= 0.0 {
        return;
    }
    PENDING_HTTP_REQUEST_DEADLINES.with(|deadlines| {
        deadlines.borrow_mut().insert(
            stream_id,
            PendingHttpRequestDeadline {
                agent_id: rt.agent_id(),
                server_id,
                deadline: Instant::now() + Duration::from_millis(timeout as u64),
            },
        );
    });
}

fn clear_http_request_deadline(rt: &Runtime, stream_id: u64) {
    PENDING_HTTP_REQUEST_DEADLINES.with(|deadlines| {
        let mut deadlines = deadlines.borrow_mut();
        if deadlines
            .get(&stream_id)
            .is_some_and(|deadline| deadline.agent_id == rt.agent_id())
        {
            deadlines.remove(&stream_id);
        }
    });
}

fn has_pending_http_request_deadline(rt: &Runtime, stream_id: u64) -> bool {
    PENDING_HTTP_REQUEST_DEADLINES.with(|deadlines| {
        deadlines
            .borrow()
            .get(&stream_id)
            .is_some_and(|deadline| deadline.agent_id == rt.agent_id())
    })
}

fn http_request_deadline_wait_ms(rt: &Runtime, server_id: usize, stream_id: u64) -> Option<u64> {
    PENDING_HTTP_REQUEST_DEADLINES.with(|deadlines| {
        deadlines.borrow().get(&stream_id).and_then(|deadline| {
            (deadline.agent_id == rt.agent_id() && deadline.server_id == server_id)
                .then(|| deadline.deadline.saturating_duration_since(Instant::now()))
                .map(|remaining| remaining.as_millis().max(1) as u64)
        })
    })
}

fn http_request_admission_wait_ms(rt: &Runtime, server_id: usize, stream_id: u64) -> u64 {
    [
        http_header_deadline_wait_ms(rt, server_id, stream_id),
        http_request_deadline_wait_ms(rt, server_id, stream_id),
    ]
    .into_iter()
    .flatten()
    .min()
    .unwrap_or_else(|| server_park_timeout_ms(rt, server_id))
}

fn expired_http_request_deadlines(rt: &Runtime) -> Vec<(usize, u64)> {
    PENDING_HTTP_REQUEST_DEADLINES.with(|deadlines| {
        deadlines
            .borrow()
            .iter()
            .filter_map(|(&stream_id, deadline)| {
                (deadline.agent_id == rt.agent_id() && Instant::now() >= deadline.deadline)
                    .then_some((deadline.server_id, stream_id))
            })
            .collect()
    })
}

fn expire_http_request_deadline(rt: &mut Runtime, server_id: usize, stream_id: u64) {
    clear_http_request_deadline(rt, stream_id);
    clear_http_header_deadline(rt, stream_id);
    clear_http_owned_socket_timeout(rt, stream_id);
    let reaped: Vec<(ObjectRef, String)> = STREAMING_CONNS.with(|connections| {
        let mut connections = connections.borrow_mut();
        let mut reaped = Vec::new();
        connections.retain(|connection| {
            if connection.agent_id == rt.agent_id() && connection.stream_id == Some(stream_id) {
                reaped.push((connection.req, connection.root_key.clone()));
                false
            } else {
                true
            }
        });
        reaped
    });
    for (request, root_key) in reaped {
        let _ = abort_server_request(rt, request);
        rt.release_host_roots(&root_key);
    }
    let _ = rusty_sockets::stream_deregister_readable(stream_id);
    let _ = rusty_sockets::stream_write_all(
        stream_id,
        b"HTTP/1.1 408 Request Timeout\r\nConnection: close\r\n\r\n",
    );
    let _ = rusty_sockets::stream_shutdown_write(stream_id);
    close_accepted_http_stream(rt, stream_id);
    if let Some(server) = get_server_for_runtime(rt, server_id) {
        release_accepted_socket(rt, server.server_object, stream_id);
    }
}

pub(crate) fn set_http_owned_socket_timeout(
    rt: &Runtime,
    stream_id: u64,
    socket: ObjectRef,
    timeout_ms: u64,
) {
    let policy = rt
        .active_compartment_continuation_policy()
        .or_else(|| rt.compartment_continuation_policy_for_realm(rt.current_realm))
        .or_else(|| {
            let server = match rt.object_get(socket, "server") {
                Value::Object(server) => server,
                _ => match rt.object_get(socket, "__cruft_http_server_timeout_owner") {
                    Value::Object(server) => server,
                    _ => return None,
                },
            };
            if let Some(policy) = HTTP_SERVER_POLICIES
                .with(|policies| policies.borrow().get(&(rt.agent_id(), server)).copied())
            {
                return Some(policy);
            }
            HTTP_SERVERS.with(|servers| {
                servers
                    .borrow()
                    .iter()
                    .filter_map(|entry| entry.as_ref())
                    .find(|entry| entry.agent_id == rt.agent_id() && entry.server_object == server)
                    .and_then(|entry| entry.continuation_policy)
            })
        });
    HTTP_OWNED_SOCKET_TIMEOUTS.with(|timeouts| {
        let mut timeouts = timeouts.borrow_mut();
        if timeout_ms == 0 {
            timeouts.remove(&stream_id);
            return;
        }
        timeouts.insert(
            stream_id,
            HttpOwnedSocketTimeout {
                agent_id: rt.agent_id(),
                realm: rt.current_realm,
                policy,
                socket,
                timeout_ms,
                last_activity: Instant::now(),
                fired: false,
            },
        );
    });
}

fn mark_http_owned_socket_activity(rt: &Runtime, stream_id: u64) {
    HTTP_OWNED_SOCKET_TIMEOUTS.with(|timeouts| {
        if let Some(timeout) = timeouts.borrow_mut().get_mut(&stream_id) {
            if timeout.agent_id == rt.agent_id() {
                timeout.last_activity = Instant::now();
                timeout.fired = false;
            }
        }
    });
}

fn clear_http_owned_socket_timeout(rt: &Runtime, stream_id: u64) {
    HTTP_OWNED_SOCKET_TIMEOUTS.with(|timeouts| {
        let mut timeouts = timeouts.borrow_mut();
        if timeouts
            .get(&stream_id)
            .is_some_and(|timeout| timeout.agent_id == rt.agent_id())
        {
            timeouts.remove(&stream_id);
        }
    });
}

const KEEP_ALIVE_TIMEOUT_MS: u64 = 5000;

pub fn collect_roots(roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(AgentId::DEFAULT, roots);
}

pub fn collect_roots_for_runtime(rt: &Runtime, roots: &mut Vec<ObjectRef>) {
    collect_roots_for_agent(rt.agent_id(), roots);
}

fn collect_roots_for_agent(agent_id: AgentId, roots: &mut Vec<ObjectRef>) {
    HTTP_SERVER_DRAINS.with(|drains| {
        for ((agent, _), callbacks) in drains.borrow().iter() {
            if *agent == agent_id {
                roots.extend(callbacks.iter().filter_map(|value| match value {
                    Value::Object(object) => Some(*object),
                    _ => None,
                }));
            }
        }
    });
    HTTP_SERVERS.with(|v| {
        for s in v.borrow().iter().flatten() {
            if s.agent_id != agent_id {
                continue;
            }
            roots.push(s.server_object);
        }
    });
    STREAMING_CONNS.with(|v| {
        for c in v.borrow().iter() {
            if c.agent_id != agent_id {
                continue;
            }
            roots.push(c.req);
            roots.push(c.res);
        }
    });
}

fn register_streaming_conn(
    rt: &mut Runtime,
    server_id: Option<usize>,
    stream_id: Option<u64>,
    tls_conn_id: Option<usize>,
    keep_alive: bool,
    req: ObjectRef,
    res: ObjectRef,
    request_decoder: Option<rusty_http_codec::RequestDecoder>,
) {
    let agent_id = rt.agent_id();
    let pending_wire = PENDING_HTTP_OWNED_WRITES.with(|writes| {
        writes
            .borrow_mut()
            .remove(&(agent_id, res))
            .unwrap_or_default()
    });
    let carries_request_decoder = request_decoder.is_some();

    let no_body_consumers = match rt.object_get(req, REQ_DATA_LISTENERS_SLOT) {
        Value::Object(listeners) => rt.array_length(listeners) == 0,
        _ => true,
    } && match rt.object_get(req, REQ_END_LISTENERS_SLOT) {
        Value::Object(listeners) => rt.array_length(listeners) == 0,
        _ => true,
    };
    let discard_unread_body = carries_request_decoder
        && no_body_consumers
        && matches!(rt.object_get(res, STREAM_HDR_SENT), Value::Boolean(true));
    if discard_unread_body {
        rt.set_engine_sentinel(
            req,
            "__cruft_defer_close_until_unread_body",
            Value::Boolean(true),
        );
    }
    let root_key = format!("__cruft_stream_conn_{:?}_{:?}", stream_id, tls_conn_id);
    rt.retain_host_roots(
        root_key.clone(),
        vec![Value::Object(req), Value::Object(res)],
    );

    if let Some(stream_id) = stream_id {
        let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
    }
    STREAMING_CONNS.with(|v| {
        v.borrow_mut().push(StreamConn {
            agent_id,
            server_id,
            stream_id,
            tls_conn_id,
            keep_alive,
            req,
            res,
            request_decoder,
            pending_wire,
            pending_wire_offset: 0,
            discard_unread_body,
            unread_body_pause_scheduled: false,
            root_key,
        })
    });
    if carries_request_decoder && std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
        eprintln!("[http-request-carrier] registered stream_id={stream_id:?}");
    }
    WENT_ASYNC.with(|c| c.set(true));
}

fn register_buffered_async_conn(
    rt: &mut Runtime,
    server_id: Option<usize>,
    stream_id: Option<u64>,
    tls_conn_id: Option<usize>,
    req: ObjectRef,
    res: ObjectRef,
    keep_alive: bool,
    request_decoder: Option<rusty_http_codec::RequestDecoder>,
) {
    rt.set_engine_sentinel(res, ASYNC_BUFFERED_SLOT, Value::Boolean(true));
    rt.set_engine_sentinel(res, ASYNC_KEEP_ALIVE_SLOT, Value::Boolean(keep_alive));
    register_streaming_conn(
        rt,
        server_id,
        stream_id,
        tls_conn_id,
        keep_alive,
        req,
        res,
        request_decoder,
    );
}

fn drain_streaming_conns(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    let agent_id = rt.agent_id();

    let mut reap: Vec<(
        Option<usize>,
        Option<u64>,
        Option<usize>,
        bool,
        ObjectRef,
        ObjectRef,
        bool,
        String,
    )> = Vec::new();
    let mut deliveries: Vec<(ObjectRef, Vec<u8>, bool)> = Vec::new();
    let mut pause_unread_bodies: Vec<(ObjectRef, ObjectRef)> = Vec::new();
    let mut complete_unread_bodies: Vec<(ObjectRef, ObjectRef)> = Vec::new();
    STREAMING_CONNS.with(|v| {
        for c in v.borrow_mut().iter_mut() {
            if c.agent_id != agent_id {
                continue;
            }

            if let Some(bytes) = PENDING_HTTP_OWNED_WRITES
                .with(|writes| writes.borrow_mut().remove(&(agent_id, c.res)))
            {
                c.pending_wire.extend_from_slice(&bytes);
            }
            if c.pending_wire_offset < c.pending_wire.len() {
                let Some(stream_id) = c.stream_id else {
                    continue;
                };

                let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
                let write = rusty_sockets::stream_try_write(
                    stream_id,
                    &c.pending_wire[c.pending_wire_offset..],
                );
                let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
                match write {
                    Ok(Some(written)) if written > 0 => {
                        c.pending_wire_offset += written;
                    }
                    Ok(Some(_)) | Ok(None) => continue,
                    Err(_) => {
                        reap.push((
                            c.server_id,
                            c.stream_id,
                            c.tls_conn_id,
                            c.keep_alive,
                            c.req,
                            c.res,
                            true,
                            c.root_key.clone(),
                        ));
                        continue;
                    }
                }
                if c.pending_wire_offset < c.pending_wire.len() {
                    continue;
                }
            }
            if let Some(decoder) = c.request_decoder.as_mut() {
                let mut peer_aborted = false;
                let mut read_unread_body_bytes = false;
                if let Some(stream_id) = c.stream_id {

                    let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
                    let read = rusty_sockets::stream_try_read(
                        stream_id,
                        REQUEST_BODY_CARRIER_READ_QUANTUM,
                    );
                    let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
                    match read {
                        Ok(Some(bytes)) if bytes.is_empty() => {
                            decoder.close();
                            if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
                                eprintln!("[http-request-carrier] eof stream_id={stream_id}");
                            }
                        }
                        Ok(Some(bytes)) => {
                            read_unread_body_bytes = !bytes.is_empty();
                            if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
                                eprintln!(
                                    "[http-request-carrier] read stream_id={stream_id} bytes={}",
                                    bytes.len()
                                );
                            }
                            decoder.push(&bytes);
                        }
                        Ok(None) => {}
                        Err(_) => peer_aborted = true,
                    }
                }

                if c.discard_unread_body && read_unread_body_bytes && !c.unread_body_pause_scheduled
                {
                    c.unread_body_pause_scheduled = true;
                    if let Value::Object(socket) = rt.object_get(c.req, "socket") {
                        pause_unread_bodies.push((c.req, socket));
                    }
                }

                if matches!(
                    rt.object_get(c.req, "__cruft_http_req_paused"),
                    Value::Boolean(true)
                ) {
                    continue;
                }
                match decoder.read_body() {
                    Ok(bytes) => {
                        if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some()
                            && (!bytes.is_empty() || decoder.is_complete())
                        {
                            eprintln!(
                                "[http-request-carrier] decoded bytes={} complete={}",
                                bytes.len(),
                                decoder.is_complete()
                            );
                        }
                        let complete = decoder.is_complete();
                        if !c.discard_unread_body {
                            deliveries.push((c.req, bytes, complete));
                        }

                        if complete {
                            c.request_decoder = None;
                            if let Some(stream_id) = c.stream_id {
                                clear_http_request_deadline(rt, stream_id);
                            }
                            if c.discard_unread_body {
                                if let Value::Object(socket) = rt.object_get(c.req, "socket") {
                                    complete_unread_bodies.push((c.req, socket));
                                }
                            }
                        }
                    }
                    Err(_) => peer_aborted = true,
                }
                if peer_aborted {
                    reap.push((
                        c.server_id,
                        c.stream_id,
                        c.tls_conn_id,
                        c.keep_alive,
                        c.req,
                        c.res,
                        true,
                        c.root_key.clone(),
                    ));
                }
                continue;
            }
            let ended = matches!(
                rt.object_get(c.res, "__cruft_http_ended"),
                Value::Boolean(true)
            );
            let peer_aborted = c.stream_id.is_some_and(|stream_id| {

                let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
                let read = rusty_sockets::stream_try_peek(stream_id, 1);
                let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
                match read {
                    Ok(Some(bytes)) => bytes.is_empty(),
                    Ok(None) => false,
                    Err(_) => true,
                }
            });
            if ended || peer_aborted {
                reap.push((
                    c.server_id,
                    c.stream_id,
                    c.tls_conn_id,
                    c.keep_alive,
                    c.req,
                    c.res,
                    peer_aborted,
                    c.root_key.clone(),
                ));
            }
        }
    });
    for (req, socket) in pause_unread_bodies {
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "http.server.unreadBody.pause",
            vec![req, socket],
            move |rt| {
                if !matches!(
                    rt.object_get(req, "__cruft_unread_body_paused"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(req, "__cruft_unread_body_paused", Value::Boolean(true));
                    rt.object_set(socket, "__net_paused".into(), Value::Boolean(true));
                    crate::net::net_emit(rt, socket, "pause", Vec::new());
                }
                Ok(())
            },
        );
    }

    for (req, bytes, complete) in deliveries {
        if !bytes.is_empty() {
            let body = http_buffer_from_bytes(rt, &bytes);
            emit_request_body_prefix(rt, req, body)?;
        }
        if complete {
            finish_request_body(rt, req)?;
        }
    }
    for (req, socket) in complete_unread_bodies {
        rt.object_set(socket, "__net_paused".into(), Value::Undefined);
        crate::net::net_emit(rt, socket, "resume", Vec::new());
        emit_request_close(rt, req)?;
    }
    if !reap.is_empty() {
        let reaped: std::collections::HashSet<&str> = reap
            .iter()
            .map(|(_, _, _, _, _, _, _, k)| k.as_str())
            .collect();
        STREAMING_CONNS.with(|v| {
            v.borrow_mut()
                .retain(|c| !reaped.contains(c.root_key.as_str()))
        });
        for (server_id, sid, tls_conn_id, keep_alive, req, res, peer_aborted, key) in &reap {
            if *peer_aborted {
                abort_server_request(rt, *req)?;
                close_server_response_for_peer_abort(rt, *res)?;
            }
            if *keep_alive && !*peer_aborted {
                if let (Some(server_id), Some(stream_id)) = (server_id, sid) {
                    arm_http_keepalive_timeout(rt, *server_id, *stream_id);
                    if rusty_sockets::stream_register_readable_indefinitely_with_waker(
                        *stream_id,
                        stream_readiness_wake(rt),
                    )
                    .is_ok()
                    {
                        PARKED_CONNS.with(|m| {
                            m.borrow_mut().insert(*stream_id, (agent_id, *server_id));
                        });
                        READINESS_OWNERS.with(|m| {
                            m.borrow_mut().insert(
                                *stream_id,
                                ReadinessOwner::ServerParked {
                                    agent_id,
                                    server_id: *server_id,
                                },
                            );
                        });
                        rt.release_host_roots(key);
                        continue;
                    }
                }
            }
            if let Some(sid) = sid {
                clear_http_request_deadline(rt, *sid);
                close_accepted_http_stream(rt, *sid);
            }
            if let Some(id) = tls_conn_id {
                crate::tls::finish_https_response(rt, *id, *keep_alive);
            }
            rt.release_host_roots(key);
        }
    }
    Ok(STREAMING_CONNS.with(|v| v.borrow().iter().any(|c| c.agent_id == agent_id)))
}

pub fn has_streaming_conns() -> bool {
    let agent_id = AgentId::DEFAULT;
    STREAMING_CONNS.with(|v| v.borrow().iter().any(|c| c.agent_id == agent_id))
}

pub fn has_streaming_conns_for_runtime(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    STREAMING_CONNS.with(|v| v.borrow().iter().any(|c| c.agent_id == agent_id))
}

fn res_stream_id(rt: &mut Runtime, this: ObjectRef) -> Option<u64> {
    match rt.object_get(this, STREAM_ID_SLOT) {
        Value::Number(n) => Some(n as u64),
        _ => None,
    }
}

fn write_http1_informational(
    rt: &mut Runtime,
    response: ObjectRef,
    status: u16,
    headers: Option<ObjectRef>,
    callback: Option<Value>,
) -> Result<Value, RuntimeError> {
    if matches!(rt.object_get(response, "headersSent"), Value::Boolean(true)) {
        return Err(http2_compat_type_error(
            rt,
            "ERR_HTTP_HEADERS_SENT",
            "Cannot write headers after they are sent to the client",
        ));
    }
    let mut head = format!("HTTP/1.1 {status} {}\r\n", status_reason(status));
    if let Some(pairs) = headers.filter(|headers| is_js_array(rt, *headers)) {
        for index in 0..rt.array_length(pairs) {
            let Value::Object(pair) = rt.object_get(pairs, &index.to_string()) else {
                continue;
            };
            let name = rt.object_get(pair, "0");
            let key = validate_outgoing_header_name(rt, Some(&name), "Header")?;
            let value = rt.object_get(pair, "1");
            validate_outgoing_header_value(rt, response, &key, &value)?;
            head.push_str(&format!("{key}: {}\r\n", value_to_string(rt, &value)?));
        }
    } else if let Some(headers) = headers {
        for key in rt.ordinary_own_enumerable_string_keys(headers) {
            let name = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                key.clone(),
            )));
            let key = validate_outgoing_header_name(rt, Some(&name), "Header")?;
            let value = rt.object_get(headers, &key);
            validate_outgoing_header_value(rt, response, &key, &value)?;
            match value {
                Value::Object(values) if is_js_array(rt, values) => {
                    for index in 0..rt.array_length(values) {
                        let item = rt.object_get(values, &index.to_string());
                        head.push_str(&format!("{key}: {}\r\n", value_to_string(rt, &item)?));
                    }
                }
                value => head.push_str(&format!("{key}: {}\r\n", value_to_string(rt, &value)?)),
            }
        }
    }
    head.push_str("\r\n");

    {
        let queued = match rt.object_get(response, INTERIM_PREFIX_SLOT) {
            Value::String(prefix) => format!("{}{head}", prefix.as_str()),
            _ => head,
        };
        rt.set_engine_sentinel(
            response,
            INTERIM_PREFIX_SLOT,
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(queued))),
        );
    }
    if let Some(callback) = callback.filter(|cb| rt.is_callable(cb)) {
        let roots = crate::timer::roots_for_callback(&callback, &[]);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "http.response.informational.cb",
            roots,
            move |rt| {
                rt.call_function(callback, Value::Undefined, Vec::new())
                    .map(|_| ())
            },
        );
    }
    Ok(Value::Undefined)
}

fn res_write_transport(rt: &mut Runtime, res: ObjectRef, bytes: &[u8]) -> bool {
    if let Value::Object(sink) = rt.object_get(res, ADOPTED_WRITABLE_SLOT) {
        let write = rt.object_get(sink, "write");
        if rt.is_callable(&write) {
            let buffer = http_buffer_from_bytes(rt, bytes);
            return rt
                .call_function(write, Value::Object(sink), vec![buffer])
                .is_ok();
        }
        return false;
    }
    if let Some(sid) = res_stream_id(rt, res) {
        if matches!(
            rt.object_get(res, ASYNC_HTTP_OWNED_WRITE_SLOT),
            Value::Boolean(true)
        ) {
            PENDING_HTTP_OWNED_WRITES.with(|writes| {
                writes
                    .borrow_mut()
                    .entry((rt.agent_id(), res))
                    .or_default()
                    .extend_from_slice(bytes);
            });
            if let Value::Object(socket) = rt.object_get(res, "socket") {
                let prior = match rt.object_get(socket, "bytesWritten") {
                    Value::Number(value) => value,
                    _ => 0.0,
                };
                rt.object_set(
                    socket,
                    "bytesWritten".into(),
                    Value::Number(prior + bytes.len() as f64),
                );
            }
            return true;
        }
        return rusty_sockets::stream_write_all(sid, bytes).is_ok();
    }
    match rt.object_get(res, TLS_RESPONSE_CONN_SLOT) {
        Value::Number(id) => {
            let wrote = crate::tls::write_https_response(rt, id as usize, bytes);
            if wrote {
                account_tls_response_write(rt, res, bytes.len());
            }
            wrote
        }
        _ => false,
    }
}

fn account_tls_response_write(rt: &mut Runtime, res: ObjectRef, count: usize) {
    let prepaid = match rt.object_get(res, TLS_RESPONSE_PREACCOUNTED_SLOT) {
        Value::Number(value) if value.is_finite() && value > 0.0 => value as usize,
        _ => 0,
    };
    let consumed = prepaid.min(count);
    if consumed != 0 {
        rt.set_engine_sentinel(
            res,
            TLS_RESPONSE_PREACCOUNTED_SLOT,
            Value::Number((prepaid - consumed) as f64),
        );
    }
    let unaccounted = count - consumed;
    if unaccounted == 0 {
        return;
    }
    if let Value::Object(socket) = rt.object_get(res, "socket") {
        let prior = match rt.object_get(socket, "bytesWritten") {
            Value::Number(value) if value.is_finite() && value >= 0.0 => value,
            _ => 0.0,
        };
        rt.object_set(
            socket,
            "bytesWritten".into(),
            Value::Number(prior + unaccounted as f64),
        );
    }
}

const HTTP_OUTGOING_HIGH_WATER_MARK: usize = 16 * 1024;

fn http_outgoing_write_admitted(rt: &mut Runtime, outgoing: ObjectRef, bytes: usize) -> bool {
    let prior = match rt.object_get(outgoing, "writableLength") {
        Value::Number(length) if length.is_finite() && length >= 0.0 => length as usize,
        _ => 0,
    };
    let queued = prior.saturating_add(bytes);
    rt.object_set(
        outgoing,
        "writableLength".into(),
        Value::Number(queued as f64),
    );
    rt.object_set(outgoing, "outputSize".into(), Value::Number(queued as f64));
    let high_water_mark = match rt.object_get(outgoing, "__cruft_outgoing_high_water_mark") {
        Value::Number(mark) if mark.is_finite() && mark >= 0.0 => mark as usize,
        _ => HTTP_OUTGOING_HIGH_WATER_MARK,
    };
    let accepted = queued < high_water_mark;
    if !accepted {
        rt.object_set(outgoing, "writableNeedDrain".into(), Value::Boolean(true));
        if !matches!(
            rt.object_get(outgoing, "__cruft_http_drain_scheduled"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(
                outgoing,
                "__cruft_http_drain_scheduled",
                Value::Boolean(true),
            );
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "http.outgoing.queue_clear",
                vec![outgoing],
                move |rt| {
                    rt.set_engine_sentinel(
                        outgoing,
                        "__cruft_http_drain_scheduled",
                        Value::Boolean(false),
                    );
                    if matches!(rt.object_get(outgoing, "destroyed"), Value::Boolean(true))
                        || matches!(rt.object_get(outgoing, "closed"), Value::Boolean(true))
                        || !matches!(
                            rt.object_get(outgoing, "writableNeedDrain"),
                            Value::Boolean(true)
                        )
                    {
                        return Ok(());
                    }
                    rt.object_set(outgoing, "writableLength".into(), Value::Number(0.0));
                    rt.object_set(outgoing, "outputSize".into(), Value::Number(0.0));
                    rt.object_set(outgoing, "writableNeedDrain".into(), Value::Boolean(false));
                    let _ = emit_res_event(rt, outgoing, "drain", Vec::new())?;
                    Ok(())
                },
            );
        }
    }
    accepted
}

fn res_has_stream_transport(rt: &mut Runtime, res: ObjectRef) -> bool {
    matches!(rt.object_get(res, ADOPTED_WRITABLE_SLOT), Value::Object(_))
        || res_stream_id(rt, res).is_some()
        || matches!(rt.object_get(res, TLS_RESPONSE_CONN_SLOT), Value::Number(_))
}

fn response_has_explicit_content_length(rt: &Runtime, res: ObjectRef) -> bool {
    [HEADERS_SLOT, WH_WIRE_SLOT].iter().any(|slot| {
        let Value::Object(headers) = rt.object_get(res, slot) else {
            return false;
        };
        rt.ordinary_own_enumerable_string_keys(headers)
            .into_iter()
            .any(|name| {
                name.eq_ignore_ascii_case("content-length")
                    && !matches!(rt.object_get(headers, &name), Value::Undefined)
            })
    })
}

fn response_uses_close_delimited_framing(
    rt: &Runtime,
    res: ObjectRef,
    headers: &[(String, String)],
) -> bool {
    matches!(
        rt.object_get(res, REMOVED_CONTENT_LENGTH_HEADER_SLOT),
        Value::Boolean(true)
    ) && matches!(
        rt.object_get(res, REMOVED_TRANSFER_ENCODING_HEADER_SLOT),
        Value::Boolean(true)
    ) && !headers.iter().any(|(name, _)| {
        name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("transfer-encoding")
    })
}

fn response_requires_close_delimited_framing(rt: &Runtime, res: ObjectRef) -> bool {
    matches!(
        rt.object_get(res, REMOVED_CONTENT_LENGTH_HEADER_SLOT),
        Value::Boolean(true)
    ) && matches!(
        rt.object_get(res, REMOVED_TRANSFER_ENCODING_HEADER_SLOT),
        Value::Boolean(true)
    ) && [HEADERS_SLOT, WH_WIRE_SLOT].iter().all(|slot| {
        let Value::Object(headers) = rt.object_get(res, slot) else {
            return true;
        };
        !rt.ordinary_own_enumerable_string_keys(headers)
            .into_iter()
            .any(|name| {
                (name.eq_ignore_ascii_case("content-length")
                    || name.eq_ignore_ascii_case("transfer-encoding"))
                    && !matches!(rt.object_get(headers, &name), Value::Undefined)
            })
    })
}

fn strict_content_length_admit(
    rt: &mut Runtime,
    res: ObjectRef,
    additional: usize,
    terminal: bool,
) -> Result<(), RuntimeError> {
    if !matches!(
        rt.object_get(res, "strictContentLength"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    let expected = [HEADERS_SLOT, WH_WIRE_SLOT].iter().find_map(|slot| {
        let Value::Object(headers) = rt.object_get(res, slot) else {
            return None;
        };
        rt.ordinary_own_enumerable_string_keys(headers)
            .into_iter()
            .find(|name| name.eq_ignore_ascii_case("content-length"))
            .and_then(|name| match rt.object_get(headers, &name) {
                Value::String(value) => value.as_str().parse::<usize>().ok(),
                Value::Number(value)
                    if value.is_finite() && value >= 0.0 && value.fract() == 0.0 =>
                {
                    Some(value as usize)
                }
                _ => None,
            })
    });
    let Some(expected) = expected else {
        return Ok(());
    };
    let prior = match rt.object_get(res, "__cruft_http_content_length_bytes") {
        Value::Number(value) if value.is_finite() && value >= 0.0 => value as usize,
        _ => 0,
    };
    let observed = prior.saturating_add(additional);
    if observed > expected || (terminal && observed != expected) {
        return Err(RuntimeError::Thrown(coded_error(
            rt,
            "ERR_HTTP_CONTENT_LENGTH_MISMATCH",
            "Response body's content-length does not match the declared Content-Length.",
        )));
    }
    rt.set_engine_sentinel(
        res,
        "__cruft_http_content_length_bytes",
        Value::Number(observed as f64),
    );
    Ok(())
}

fn chunk_frame(data: &[u8]) -> Vec<u8> {
    let mut out = format!("{:x}\r\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

fn chunked_terminator(rt: &mut Runtime, res: ObjectRef) -> Vec<u8> {
    let mut out = b"0\r\n".to_vec();
    if let Value::Object(tid) = rt.object_get(res, "__trailers") {
        for key in rt.ordinary_own_enumerable_string_keys(tid) {
            match rt.object_get(tid, &key) {
                Value::Undefined => continue,
                v => {
                    if let Ok(s) = value_to_string(rt, &v) {
                        out.extend_from_slice(format!("{}: {}\r\n", key, s).as_bytes());
                    }
                }
            }
        }
    }
    out.extend_from_slice(b"\r\n");
    out
}

fn record_header_case(rt: &mut Runtime, owner: ObjectRef, original: &str) {
    let map = match rt.object_get(owner, HEADER_CASE_SLOT) {
        Value::Object(id) => id,
        _ => {
            let m = rt.alloc_object(rusty_js_runtime::Object::new_ordinary());
            rt.set_engine_sentinel(owner, HEADER_CASE_SLOT, Value::Object(m));
            m
        }
    };
    rt.object_set(
        map,
        original.to_ascii_lowercase(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            original.to_string(),
        ))),
    );
}

fn canonical_header_case(lower: &str) -> String {
    lower
        .split('-')
        .map(|seg| {
            let mut ch = seg.chars();
            match ch.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + ch.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

fn display_header_name(rt: &mut Runtime, owner: ObjectRef, lower: &str) -> String {
    if let Value::Object(map) = rt.object_get(owner, HEADER_CASE_SLOT) {
        if let Value::String(s) = rt.object_get(map, lower) {
            return s.as_str().to_string();
        }
    }
    canonical_header_case(lower)
}

fn collect_wire_headers(
    rt: &mut Runtime,
    res: ObjectRef,
    slot: &str,
    headers: &mut Vec<(String, String)>,
) {
    if let Value::Object(hid) = rt.object_get(res, slot) {
        if is_js_array(rt, hid) {
            let len = rt.array_length(hid);
            for index in 0..len {
                let Value::Object(pair) = rt.object_get(hid, &index.to_string()) else {
                    continue;
                };
                if !is_js_array(rt, pair) {
                    continue;
                }
                let Ok(display) = value_to_string(rt, &rt.object_get(pair, "0")) else {
                    continue;
                };
                match rt.object_get(pair, "1") {
                    Value::Object(id) if is_js_array(rt, id) => {
                        let values_len = rt.array_length(id);
                        for value_index in 0..values_len {
                            let item = rt.object_get(id, &value_index.to_string());
                            if let Ok(value) = value_to_string(rt, &item) {
                                headers.push((display.clone(), value));
                            }
                        }
                    }
                    value => {
                        if let Ok(value) = value_to_string(rt, &value) {
                            headers.push((display, value));
                        }
                    }
                }
            }
            return;
        }
        for key in rt.ordinary_own_enumerable_string_keys(hid) {
            let display = display_header_name(rt, res, &key);
            match rt.object_get(hid, &key) {
                Value::Undefined => continue,
                Value::Object(id) if is_js_array(rt, id) => {
                    let len = rt.array_length(id);
                    for i in 0..len {
                        let item = rt.object_get(id, &i.to_string());
                        if let Ok(v) = value_to_string(rt, &item) {
                            headers.push((display.clone(), v));
                        }
                    }
                }
                v => {
                    if let Ok(s) = value_to_string(rt, &v) {
                        headers.push((display.clone(), s));
                    }
                }
            }
        }
    }
}

fn build_stream_head(rt: &mut Runtime, res: ObjectRef) -> Vec<u8> {
    let status = match rt.object_get(res, "statusCode") {
        Value::Number(n) => n as u16,
        _ => 200,
    };
    let reason = match rt.object_get(res, "statusMessage") {
        Value::String(s) => s.as_str().to_string(),
        _ => status_reason(status).to_string(),
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    collect_wire_headers(rt, res, HEADERS_SLOT, &mut headers);
    collect_wire_headers(rt, res, WH_WIRE_SLOT, &mut headers);
    maybe_push_date_header(rt, res, &mut headers);
    if !matches!(
        rt.object_get(res, REMOVED_CONNECTION_HEADER_SLOT),
        Value::Boolean(true)
    ) && !headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("connection"))
    {
        let keep = matches!(
            rt.object_get(res, ASYNC_KEEP_ALIVE_SLOT),
            Value::Boolean(true)
        ) && !matches!(
            rt.object_get(res, RES_LIMIT_CLOSE_SLOT),
            Value::Boolean(true)
        );
        headers.push((
            "Connection".into(),
            if keep { "keep-alive" } else { "close" }.into(),
        ));
    }
    if matches!(
        rt.object_get(res, ASYNC_KEEP_ALIVE_SLOT),
        Value::Boolean(true)
    ) && !matches!(
        rt.object_get(res, RES_LIMIT_CLOSE_SLOT),
        Value::Boolean(true)
    ) && !headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("keep-alive"))
    {
        headers.push(("Keep-Alive".into(), keep_alive_header_value(rt, res)));
    }
    let has_framing = headers.iter().any(|(n, _)| {
        n.eq_ignore_ascii_case("content-length") || n.eq_ignore_ascii_case("transfer-encoding")
    });

    if !has_framing && !response_is_head(rt, res) && response_can_use_chunked_transfer(rt, res) {
        headers.push(("Transfer-Encoding".into(), "chunked".into()));
    }
    let mut s = format!("HTTP/1.1 {status} {reason}\r\n");
    for (k, v) in &headers {
        s.push_str(&format!("{k}: {v}\r\n"));
    }
    s.push_str("\r\n");
    prepend_queued_interim(rt, res, s.into_bytes())
}

fn response_can_use_chunked_transfer(rt: &Runtime, res: ObjectRef) -> bool {
    let Value::Object(req) = rt.object_get(res, "req") else {
        return true;
    };
    if !matches!(rt.object_get(req, "httpVersion"), Value::String(version) if version.as_str() == "1.0")
    {
        return true;
    }
    matches!(
        rt.object_get(req, "headers"),
        Value::Object(headers) if matches!(rt.object_get(headers, "te"), Value::String(te) if te.as_str().to_ascii_lowercase().contains("chunked"))
    )
}

fn make_listener_record(rt: &mut Runtime, listener: Value, once: bool) -> ObjectRef {
    let record = new_object(rt);
    set_internal_slot(rt, record, "listener", listener);
    set_internal_slot(rt, record, REQUEST_ONCE_SLOT, Value::Boolean(once));
    record
}

fn request_listeners(rt: &mut Runtime, server: ObjectRef) -> ObjectRef {
    match rt.object_get(server, REQUEST_LISTENERS_SLOT) {
        Value::Object(id) => id,
        _ => {
            let arr = rt.alloc_object(rusty_js_runtime::Object::new_array());
            rt.object_set(arr, "length".into(), Value::Number(0.0));
            set_internal_slot(rt, server, REQUEST_LISTENERS_SLOT, Value::Object(arr));
            arr
        }
    }
}

fn add_request_listener(
    rt: &mut Runtime,
    server: ObjectRef,
    listener: Value,
    once: bool,
) -> Result<(), RuntimeError> {
    if !rt.is_callable(&listener) {
        return Err(RuntimeError::TypeError(
            "server.on: listener must be callable".into(),
        ));
    }
    let arr = request_listeners(rt, server);
    let len = rt.array_length(arr);
    let record = make_listener_record(rt, listener, once);
    rt.object_set(arr, len.to_string(), Value::Object(record));
    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
    Ok(())
}

fn prepend_request_listener(
    rt: &mut Runtime,
    server: ObjectRef,
    listener: Value,
    once: bool,
) -> Result<(), RuntimeError> {
    if !rt.is_callable(&listener) {
        return Err(RuntimeError::TypeError(
            "server.prependListener: listener must be callable".into(),
        ));
    }
    if let Value::Object(callback) = listener {
        let policy = rt
            .active_compartment_continuation_policy()
            .or_else(|| rt.compartment_continuation_policy_for_realm(rt.current_realm))
            .or_else(|| {
                HTTP_SERVER_POLICIES
                    .with(|policies| policies.borrow().get(&(rt.agent_id(), server)).copied())
            });
        if let Some(policy) = policy {
            rt.register_compartment_continuation_policy(callback, policy);
        }
    }
    let arr = request_listeners(rt, server);
    let len = rt.array_length(arr);
    for i in (0..len).rev() {
        let v = rt.object_get(arr, &i.to_string());
        rt.object_set(arr, (i + 1).to_string(), v);
    }
    let record = make_listener_record(rt, listener, once);
    rt.object_set(arr, "0".into(), Value::Object(record));
    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
    Ok(())
}

const EVENT_LISTENERS_SLOT: &str = "__cruft_http_event_listeners";

fn add_named_listener(rt: &mut Runtime, server: ObjectRef, event: &str, listener: Value) {
    add_named_listener_at(rt, server, event, listener, false);
}

fn add_named_listener_at(
    rt: &mut Runtime,
    server: ObjectRef,
    event: &str,
    listener: Value,
    prepend: bool,
) {
    if !rt.is_callable(&listener) {
        return;
    }
    if let Value::Object(callback) = listener {
        let policy = rt
            .active_compartment_continuation_policy()
            .or_else(|| rt.compartment_continuation_policy_for_realm(rt.current_realm))
            .or_else(|| {
                HTTP_SERVER_POLICIES
                    .with(|policies| policies.borrow().get(&(rt.agent_id(), server)).copied())
            });
        if let Some(policy) = policy {
            rt.register_compartment_continuation_policy(callback, policy);
        }
    }
    let map = match rt.object_get(server, EVENT_LISTENERS_SLOT) {
        Value::Object(id) => id,
        _ => {
            let m = new_object(rt);
            set_internal_slot(rt, server, EVENT_LISTENERS_SLOT, Value::Object(m));
            m
        }
    };
    let arr = match rt.object_get(map, event) {
        Value::Object(id) => id,
        _ => {
            let a = rt.alloc_object(rusty_js_runtime::Object::new_array());
            rt.object_set(a, "length".into(), Value::Number(0.0));
            rt.object_set(map, event.into(), Value::Object(a));
            a
        }
    };
    let len = rt.array_length(arr);
    if prepend {
        for i in (0..len).rev() {
            let v = rt.object_get(arr, &i.to_string());
            rt.object_set(arr, (i + 1).to_string(), v);
        }
        rt.object_set(arr, "0".into(), listener);
    } else {
        rt.object_set(arr, len.to_string(), listener);
    }
    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
}

fn emit_named_event(rt: &mut Runtime, server: ObjectRef, event: &str, args: Vec<Value>) {
    let map = match rt.object_get(server, EVENT_LISTENERS_SLOT) {
        Value::Object(id) => id,

        _ if matches!(
            rt.object_get(server, "__tls_server__"),
            Value::Boolean(true)
        ) =>
        {
            crate::net::net_emit(rt, server, event, args);
            return;
        }
        _ => return,
    };
    let arr = match rt.object_get(map, event) {
        Value::Object(id) => id,
        _ => return,
    };
    let len = rt.array_length(arr);
    let listeners: Vec<Value> = (0..len)
        .map(|i| rt.object_get(arr, &i.to_string()))
        .collect();
    for cb in listeners {
        if rt.is_callable(&cb) {
            if let Err(err) = rt.call_function(cb, Value::Object(server), args.clone()) {
                report_listener_exception(rt, err);

                return;
            }
        }
    }
}

fn emit_named_event_checked(
    rt: &mut Runtime,
    server: ObjectRef,
    event: &str,
    args: Vec<Value>,
) -> Result<(), RuntimeError> {
    let Value::Object(map) = rt.object_get(server, EVENT_LISTENERS_SLOT) else {
        return Ok(());
    };
    let Value::Object(arr) = rt.object_get(map, event) else {
        return Ok(());
    };
    let len = rt.array_length(arr);
    for i in 0..len {
        let cb = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&cb) {
            if let Value::Object(callback) = cb.clone() {
                let policy = rt
                    .active_compartment_continuation_policy()
                    .or_else(|| {
                        HTTP_SERVER_POLICIES.with(|policies| {
                            policies.borrow().get(&(rt.agent_id(), server)).copied()
                        })
                    })
                    .or_else(|| rt.compartment_continuation_policy_for_realm(rt.current_realm));
                if let Some(policy) = policy {
                    rt.register_compartment_continuation_policy(callback, policy);
                }
            }
            crate::host_callback::deliver_user_callback(
                rt,
                cb,
                Value::Object(server),
                args.clone(),
                None,
            )?;
        }
    }
    Ok(())
}

fn report_listener_exception(rt: &mut Runtime, err: RuntimeError) {
    let roots = match &err {
        RuntimeError::Thrown(Value::Object(error)) => vec![*error],
        _ => Vec::new(),
    };
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "http.listener.uncaught",
        roots,
        move |_rt| Err(err),
    );
}

fn has_named_event_listener(rt: &mut Runtime, server: ObjectRef, event: &str) -> bool {
    let Value::Object(map) = rt.object_get(server, EVENT_LISTENERS_SLOT) else {

        if matches!(
            rt.object_get(server, "__tls_server__"),
            Value::Boolean(true)
        ) {
            let count = rt.object_get(server, "listenerCount");
            if rt.is_callable(&count) {
                return matches!(
                    rt.call_function(
                        count,
                        Value::Object(server),
                        vec![Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event)))],
                    ),
                    Ok(Value::Number(n)) if n > 0.0
                );
            }
        }
        return false;
    };
    let Value::Object(listeners) = rt.object_get(map, event) else {
        return false;
    };
    rt.array_length(listeners) > 0
}

fn attach_external_http_connection(
    rt: &mut Runtime,
    server: ObjectRef,
    stream: ObjectRef,
) -> Result<(), RuntimeError> {

    rt.object_set(stream, "server".into(), Value::Object(server));
    let server_id = match rt.object_get(server, SERVER_SLOT) {
        Value::Number(id) => id as usize,
        _ => {
            let id = next_server_id(ActiveHttpServer {
                agent_id: rt.agent_id(),

                listener_handle: 0,
                bound_addr: String::new(),
                handler_realm: rt.current_realm,
                continuation_policy: rt.active_compartment_continuation_policy(),
                server_object: server,
                refed: false,
            });
            rt.set_engine_sentinel(server, SERVER_SLOT, Value::Number(id as f64));
            id
        }
    };
    let pending = Rc::new(RefCell::new(Vec::<u8>::new()));
    let pending_data = Rc::clone(&pending);
    let on_data =
        crate::register::make_callable(rt, "http.externalConnection.data", move |rt, args| {
            let Some(chunk) = args.first() else {
                return Ok(Value::Undefined);
            };
            pending_data.borrow_mut().extend(value_to_bytes(rt, chunk)?);
            if !request_complete(&pending_data.borrow()) {
                return Ok(Value::Undefined);
            }
            let request_bytes = std::mem::take(&mut *pending_data.borrow_mut());

            let server_object =
                get_server_for_runtime(rt, server_id).map(|server| server.server_object);
            if let Some(server_object) = server_object {
                rt.set_engine_sentinel(
                    server_object,
                    EXTERNAL_CONNECTION_SOCKET_SLOT,
                    Value::Object(stream),
                );
            }
            let (response, _) =
                process_request_bytes(rt, server_id, &request_bytes, None, None, None, true, None);
            if let Some(server_object) = server_object {
                rt.set_engine_sentinel(
                    server_object,
                    EXTERNAL_CONNECTION_SOCKET_SLOT,
                    Value::Undefined,
                );
            }
            let write = rt.object_get(stream, "write");
            if rt.is_callable(&write) {
                let response = http_buffer_from_bytes(rt, &response);
                rt.call_function(write, Value::Object(stream), vec![response])?;
            }
            Ok(Value::Undefined)
        });
    let on = rt.spec_get(&Value::Object(stream), "on")?;
    if !rt.is_callable(&on) {
        return Err(RuntimeError::TypeError(
            "server.emit(connection): stream must implement on()".into(),
        ));
    }
    rt.call_function(
        on,
        Value::Object(stream),
        vec![
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("data"))),
            Value::Object(on_data),
        ],
    )?;
    Ok(())
}

fn current_server_id(rt: &mut Runtime) -> Result<usize, RuntimeError> {
    let this_id = match rt.current_this() {
        Value::Object(id) => id,
        _ => {
            return Err(RuntimeError::TypeError(
                "node:http Server method: invalid receiver".into(),
            ))
        }
    };
    match rt.object_get(this_id, SERVER_SLOT) {
        Value::Number(n) => Ok(n as usize),
        _ => Err(RuntimeError::TypeError(
            "node:http Server method: missing server id".into(),
        )),
    }
}

pub(crate) fn apply_server_options(
    rt: &mut Runtime,
    server: ObjectRef,
    args: &[Value],
) -> Result<(), RuntimeError> {
    let Some(options) = args.iter().find_map(|arg| match arg {
        Value::Object(id) if !rt.is_callable(arg) => Some(*id),
        _ => None,
    }) else {
        return Ok(());
    };

    if let Value::Boolean(false) = rt.object_get(options, "requireHostHeader") {
        rt.set_engine_sentinel(server, SERVER_REQUIRE_HOST_SLOT, Value::Boolean(false));
    }
    let should_upgrade = rt.object_get(options, "shouldUpgradeCallback");
    if rt.is_callable(&should_upgrade) {
        rt.set_engine_sentinel(server, SERVER_SHOULD_UPGRADE_SLOT, should_upgrade);
    }

    if let Value::Number(size) = rt.object_get(options, "maxHeaderSize") {
        if size.is_finite() && size > 0.0 {
            rt.set_engine_sentinel(server, SERVER_MAX_HEADER_SLOT, Value::Number(size));
        }
    }
    let validation =
        match rt.object_get(options, "httpValidation") {

            Value::Undefined => match rt.object_get(options, "insecureHTTPParser") {
                Value::Boolean(true) => "insecure".to_string(),
                Value::Boolean(false) => "strict".to_string(),
                _ if process_exec_argv_has(rt, "--insecure-http-parser") => "insecure".to_string(),
                _ => "strict".to_string(),
            },
            Value::String(mode) if matches!(mode.as_str(), "strict" | "relaxed" | "insecure") => {
                mode.as_str().to_string()
            }
            _ => return Err(http2_compat_type_error(
                rt,
                "ERR_INVALID_ARG_VALUE",
                "The \"httpValidation\" option must be one of 'strict', 'relaxed', or 'insecure'",
            )),
        };
    if !matches!(rt.object_get(options, "httpValidation"), Value::Undefined)
        && matches!(
            rt.object_get(options, "insecureHTTPParser"),
            Value::Boolean(true)
        )
    {
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_ARG_VALUE",
            "The \"httpValidation\" and \"insecureHTTPParser\" options are mutually exclusive",
        ));
    }
    rt.set_engine_sentinel(
        server,
        HEADER_VALIDATION_SLOT,
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(validation))),
    );
    let incoming_message = rt.object_get(options, "IncomingMessage");
    if rt.is_callable(&incoming_message) {
        rt.set_engine_sentinel(server, SERVER_INCOMING_MESSAGE_CTOR_SLOT, incoming_message);
    }
    let server_response = rt.object_get(options, "ServerResponse");
    if rt.is_callable(&server_response) {
        rt.set_engine_sentinel(server, SERVER_RESPONSE_CTOR_SLOT, server_response);
    }
    if let Value::Number(value) = rt.object_get(options, "highWaterMark") {
        if value.is_finite() && value >= 0.0 {
            rt.set_engine_sentinel(server, SERVER_HIGH_WATER_MARK_SLOT, Value::Number(value));
        }
    }
    if matches!(
        rt.object_get(options, "optimizeEmptyRequests"),
        Value::Boolean(true)
    ) {
        rt.set_engine_sentinel(
            server,
            SERVER_OPTIMIZE_EMPTY_REQUESTS_SLOT,
            Value::Boolean(true),
        );
    }
    for name in [
        "headersTimeout",
        "requestTimeout",
        "keepAliveTimeout",
        "keepAliveTimeoutBuffer",
        "connectionsCheckingInterval",
    ] {
        if let Value::Number(value) = rt.object_get(options, name) {
            if value.is_finite() && value >= 0.0 {
                rt.object_set(server, name.into(), Value::Number(value));
                if name == "headersTimeout" {
                    rt.set_engine_sentinel(
                        server,
                        "__cruft_http_headers_timeout_configured",
                        Value::Boolean(true),
                    );
                }
            }
        }
    }
    let configured_headers = matches!(rt.object_get(options, "headersTimeout"), Value::Number(_));
    let configured_request = matches!(rt.object_get(options, "requestTimeout"), Value::Number(_));
    if configured_request {
        let request_timeout = rt.object_get(server, "requestTimeout");
        let headers_timeout = rt.object_get(server, "headersTimeout");
        if let (Value::Number(request_timeout), Value::Number(headers_timeout)) =
            (request_timeout, headers_timeout)
        {

            if request_timeout > 0.0 && request_timeout < headers_timeout {
                if configured_headers {
                    return Err(http2_compat_type_error(
                        rt,
                        "ERR_OUT_OF_RANGE",
                        "The value of \"headersTimeout\" must be less than or equal to requestTimeout",
                    ));
                }
                rt.object_set(
                    server,
                    "headersTimeout".into(),
                    Value::Number(request_timeout),
                );
            }
        }
    }
    Ok(())
}

fn make_server_object(
    rt: &mut Runtime,
    handler: Value,
    net_cap: caps::Net,
) -> Result<ObjectRef, RuntimeError> {
    make_server_object_into(rt, None, handler, net_cap)
}

fn make_server_object_into(
    rt: &mut Runtime,
    target: Option<ObjectRef>,
    handler: Value,
    net_cap: caps::Net,
) -> Result<ObjectRef, RuntimeError> {
    let server = match target {
        Some(target) => target,
        None => new_object(rt),
    };
    if let Some(policy) = rt
        .active_compartment_continuation_policy()
        .or_else(|| rt.compartment_continuation_policy_for_realm(rt.current_realm))
    {
        HTTP_SERVER_POLICIES.with(|policies| {
            policies
                .borrow_mut()
                .insert((rt.agent_id(), server), policy);
        });
    }
    rt.obj_mut(server)
        .set_own_internal("__http_server__".into(), Value::Boolean(true));
    rt.object_set(server, "listening".into(), Value::Boolean(false));

    rt.object_set(server, "noDelay".into(), Value::Boolean(true));
    rt.object_set(server, "keepAliveTimeout".into(), Value::Number(5000.0));
    rt.object_set(
        server,
        "keepAliveTimeoutBuffer".into(),
        Value::Number(1000.0),
    );
    rt.object_set(server, "requestTimeout".into(), Value::Number(300000.0));
    rt.object_set(server, "timeout".into(), Value::Number(0.0));

    rt.object_set(server, "headersTimeout".into(), Value::Number(60000.0));
    rt.object_set(server, "maxRequestsPerSocket".into(), Value::Number(0.0));
    rt.object_set(server, "maxHeadersCount".into(), Value::Null);
    let listeners = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(listeners, "length".into(), Value::Number(0.0));
    set_internal_slot(rt, server, REQUEST_LISTENERS_SLOT, Value::Object(listeners));
    if rt.is_callable(&handler) {
        add_request_listener(rt, server, handler.clone(), false)?;
    }

    register_method(rt, server, "listen", move |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.listen: invalid receiver".into(),
                ))
            }
        };
        if matches!(rt.object_get(this_id, SERVER_SLOT), Value::Number(_)) {
            return Ok(Value::Object(this_id));
        }

        let opts = match args.first() {
            Some(Value::Object(id)) if !rt.is_callable(&Value::Object(*id)) => Some(*id),
            _ => None,
        };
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
            _ => None,
        };
        let (port, host) = if let Some(o) = opts {
            let port = match rt.object_get(o, "port") {
                Value::Number(n) => n as u16,
                Value::String(s) => s.parse::<u16>().unwrap_or(0),
                _ => 0,
            };
            let host = match rt.object_get(o, "host") {
                Value::String(s) => s.as_str().to_string(),
                _ => "::".to_string(),
            };
            (port, host)
        } else {
            let port = match args.first() {
                Some(Value::Number(n)) => *n as u16,
                Some(Value::String(s)) => s.parse::<u16>().unwrap_or(0),
                _ => 0,
            };
            let host = match args.get(1) {
                Some(Value::String(s)) => s.as_str().to_string(),
                _ => "::".to_string(),
            };
            (port, host)
        };
        let callback = args.iter().find(|v| rt.is_callable(v)).cloned();

        crate::net::require_node_net_permission(rt)?;
        rt.caps
            .require_net(
                &net_cap,
                caps::NetOp::Listen {
                    host: host.clone(),
                    port,
                },
                &ModuleId::builtin("node:http"),
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))?;

        #[cfg(unix)]
        let inherited_fd = opts.and_then(|options| match rt.object_get(options, "fd") {
            Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0 => {
                Some(fd as i32)
            }
            _ => None,
        });
        #[cfg(unix)]
        let listener_result = match inherited_fd {
            Some(fd) => unsafe { rusty_sockets::listener_adopt_tcp_fd(fd) },
            None => match unix_path {
                Some(path) => rusty_sockets::listener_bind_async_unix(&path),
                None => {
                    let endpoint = if host.contains(':') && !host.starts_with('[') {
                        format!("[{host}]:{port}")
                    } else {
                        format!("{host}:{port}")
                    };
                    if host == "::" {
                        rusty_sockets::listener_bind_async_v6only(&endpoint, false)
                    } else {
                        rusty_sockets::listener_bind_async(&endpoint)
                    }
                }
            },
        };
        #[cfg(not(unix))]
        let listener_result = match unix_path {
            Some(path) => rusty_sockets::listener_bind_async_unix(&path),
            None => {
                let endpoint = if host.contains(':') && !host.starts_with('[') {
                    format!("[{host}]:{port}")
                } else {
                    format!("{host}:{port}")
                };
                if host == "::" {
                    rusty_sockets::listener_bind_async_v6only(&endpoint, false)
                } else {
                    rusty_sockets::listener_bind_async(&endpoint)
                }
            }
        };
        let (listener_handle, bound_addr) = match listener_result {
            Ok(bound) => bound,
            Err(error) => {
                let detail = format!("{error:?}");
                let lower = detail.to_ascii_lowercase();
                let code =
                    if lower.contains("address already in use") || lower.contains("addrinuse") {
                        "EADDRINUSE"
                    } else if lower.contains("cannot assign requested address")
                        || lower.contains("address not available")
                        || lower.contains("addrnotavail")
                    {
                        "EADDRNOTAVAIL"
                    } else if lower.contains("permission denied") || lower.contains("access") {
                        "EACCES"
                    } else {
                        "ERR_SERVER_LISTEN"
                    };
                let message = format!("listen {code}: {detail}");
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "http.server listen error",
                    vec![this_id],
                    move |rt| {
                        let error = coded_error(rt, code, &message);
                        emit_named_event(rt, this_id, "error", vec![error]);
                        Ok(())
                    },
                );
                return Ok(Value::Object(this_id));
            }
        };

        rusty_sockets::listener_set_waker(listener_handle, stream_readiness_wake(rt))
            .map_err(|error| RuntimeError::TypeError(format!("http listener wake: {error:?}")))?;
        let server_id = next_server_id(ActiveHttpServer {
            agent_id: rt.agent_id(),
            listener_handle,
            bound_addr: bound_addr.clone(),
            handler_realm: rt.current_realm,
            continuation_policy: rt.active_compartment_continuation_policy(),
            server_object: this_id,
            refed: !matches!(
                rt.object_get(this_id, "__cruft_http_server_refed"),
                Value::Boolean(false)
            ),
        });

        rt.set_engine_sentinel(this_id, SERVER_SLOT, Value::Number(server_id as f64));
        rt.set_engine_sentinel(
            this_id,
            "__cruft_http_bound_addr",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(bound_addr))),
        );
        rt.set_engine_sentinel(this_id, "_handle", Value::Boolean(true));
        rt.object_set(this_id, "listening".into(), Value::Boolean(true));

        let mut roots = vec![this_id];
        if let Some(Value::Object(cb_id)) = &callback {
            roots.push(*cb_id);
        }
        rt.enqueue_microtask_rooted("http.server.listening", roots, move |rt| {
            emit_named_event(rt, this_id, "listening", Vec::new());
            if crate::node_stubs::is_cluster_worker_bootstrap() {
                let address_method = rt.object_get(this_id, "address");
                if rt.is_callable(&address_method) {
                    let address =
                        rt.call_function(address_method, Value::Object(this_id), Vec::new())?;
                    crate::node_stubs::report_cluster_listening(rt, address)?;
                }
            }
            if let Some(cb) = callback {
                if rt.is_callable(&cb) {
                    rt.call_function(cb, Value::Object(this_id), Vec::new())?;
                }
            }
            Ok(())
        });
        Ok(Value::Object(this_id))
    });

    register_method(rt, server, "address", |rt, _args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "node:http Server method: invalid receiver".into(),
                ))
            }
        };
        let id = match rt.object_get(this_id, SERVER_SLOT) {
            Value::Number(n) => n as usize,
            _ => return Ok(Value::Null),
        };
        let Some(server) = get_server_for_runtime(rt, id) else {
            return Ok(Value::Null);
        };
        Ok(crate::net::server_address_value(rt, &server.bound_addr))
    });

    register_method(rt, server, "close", |rt, args| {
        let this = rt.current_this();
        if let Value::Object(server) = &this {
            destroy_server_connections_checking_interval(rt, *server);
        }

        let id_opt = match &this {
            Value::Object(id) => match rt.object_get(*id, SERVER_SLOT) {
                Value::Number(n) => Some(n as usize),
                _ => None,
            },
            _ => None,
        };
        let cb = args.iter().find(|v| rt.is_callable(v)).cloned();
        let mut was_running = false;
        if let Some(id) = id_opt {
            if let Some(server) = get_server_for_runtime(rt, id) {
                was_running = true;
                let _ = rusty_sockets::listener_stop_async(server.listener_handle);
                HTTP_SERVERS.with(|servers| {
                    if let Some(Some(server)) = servers.borrow_mut().get_mut(id) {
                        server.listener_handle = 0;
                    }
                });
                HTTP_SERVER_DRAINS.with(|drains| {
                    let mut drains = drains.borrow_mut();
                    let callbacks = drains.entry((rt.agent_id(), id)).or_default();
                    if let Some(callback) = cb.clone() {
                        callbacks.push(callback);
                    }
                });
                close_parked_server_connections(rt, id);
                rt.object_set(
                    server.server_object,
                    "listening".into(),
                    Value::Boolean(false),
                );
                rt.set_engine_sentinel(server.server_object, "_handle", Value::Null);
                finish_draining_http_servers(rt)?;
            }
        }
        if !was_running {
            if let Value::Object(sid) = &this {

                let sid = *sid;
                let mut roots = vec![sid];
                if let Some(Value::Object(cb_id)) = &cb {
                    roots.push(*cb_id);
                }
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "http.server.close",
                    roots,
                    move |rt| {
                        emit_named_event(rt, sid, "close", Vec::new());
                        if let Some(cb) = cb {
                            let err =
                                coded_error(rt, "ERR_SERVER_NOT_RUNNING", "Server is not running.");
                            rt.call_function(cb, Value::Object(sid), vec![err])?;
                        }
                        Ok(())
                    },
                );
            }
        }
        Ok(this)
    });

    let async_dispose = crate::register::make_callable(rt, "[Symbol.asyncDispose]", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let promise = rusty_js_runtime::promise::new_promise(rt);
        let close = rt.object_get(this, "close");
        if rt.is_callable(&close) {
            let _ = rt.call_function(close, Value::Object(this), Vec::new())?;
        }
        rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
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

    register_method(rt, server, "closeAllConnections", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(server) => server,
            _ => return Ok(Value::Undefined),
        };
        if let Value::Number(id) = rt.object_get(this, SERVER_SLOT) {
            if get_server_for_runtime(rt, id as usize).is_some() {
                close_all_server_connections(rt, id as usize, this)?;
            }
        }
        Ok(Value::Undefined)
    });

    register_method(rt, server, "closeIdleConnections", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(server) => server,
            _ => return Ok(Value::Undefined),
        };
        if let Value::Number(id) = rt.object_get(this, SERVER_SLOT) {
            if get_server_for_runtime(rt, id as usize).is_some() {
                close_parked_server_connections(rt, id as usize);
            }
        }
        Ok(Value::Undefined)
    });

    register_method(rt, server, "getConnections", |rt, args| {
        let this = rt.current_this();
        let count = match this {
            Value::Object(server) => match rt.object_get(server, SERVER_ACCEPTED_SOCKETS_SLOT) {
                Value::Object(sockets) => match rt.own_enumerable_string_keys_via(&Value::Object(sockets))? {
                    Value::Object(keys) => {
                        (0..rt.array_length(keys))
                            .filter(|index| {
                                matches!(
                                    rt.object_get(keys, &index.to_string()),
                                    Value::String(key)
                                        if matches!(rt.object_get(sockets, key.as_str()), Value::Object(_))
                                )
                            })
                            .count()
                    }
                    _ => 0,
                },
                _ => 0,
            },
            _ => 0,
        };
        if let Some(callback) = args.first().filter(|value| rt.is_callable(value)).cloned() {
            rt.call_function(
                callback,
                Value::Undefined,
                vec![Value::Null, Value::Number(count as f64)],
            )?;
        }
        Ok(Value::Undefined)
    });

    register_method(rt, server, "unref", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.set_engine_sentinel(this, "__cruft_http_server_refed", Value::Boolean(false));
        if let Value::Number(id) = rt.object_get(this, SERVER_SLOT) {
            let _ = set_server_refed(rt, id as usize, false);
        }
        Ok(rt.current_this())
    });
    register_method(rt, server, "ref", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.set_engine_sentinel(this, "__cruft_http_server_refed", Value::Boolean(true));
        if let Value::Number(id) = rt.object_get(this, SERVER_SLOT) {
            let _ = set_server_refed(rt, id as usize, true);
        }
        Ok(rt.current_this())
    });
    register_method(rt, server, "hasRef", |rt, _args| {
        let id = current_server_id(rt)?;
        let refed = get_server_for_runtime(rt, id)
            .map(|server| server.refed)
            .unwrap_or(false);
        Ok(Value::Boolean(refed))
    });

    register_method(rt, server, "setTimeout", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.setTimeout: invalid receiver".into(),
                ))
            }
        };
        if let Some(Value::Number(ms)) = args.first() {
            rt.object_set(this_id, "timeout".into(), Value::Number(*ms));
        }
        if let Some(callback) = args.get(1).filter(|value| rt.is_callable(value)).cloned() {
            add_named_listener(rt, this_id, "timeout", callback);
        }
        Ok(Value::Object(this_id))
    });

    register_method(rt, server, "on", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.on: invalid receiver".into(),
                ))
            }
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        if event == "request" {
            add_request_listener(
                rt,
                this_id,
                args.get(1).cloned().unwrap_or(Value::Undefined),
                false,
            )?;
        } else {
            add_named_listener(
                rt,
                this_id,
                &event,
                args.get(1).cloned().unwrap_or(Value::Undefined),
            );
        }
        Ok(Value::Object(this_id))
    });
    register_method(rt, server, "addListener", |rt, args| {
        let on = rt.object_get(
            match rt.current_this() {
                Value::Object(id) => id,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "server.addListener: invalid receiver".into(),
                    ))
                }
            },
            "on",
        );
        rt.call_function(on, rt.current_this(), args.to_vec())
    });
    register_method(rt, server, "once", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.once: invalid receiver".into(),
                ))
            }
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        if event == "request" {
            add_request_listener(
                rt,
                this_id,
                args.get(1).cloned().unwrap_or(Value::Undefined),
                true,
            )?;
        } else {

            add_named_listener(
                rt,
                this_id,
                &event,
                args.get(1).cloned().unwrap_or(Value::Undefined),
            );
        }
        Ok(Value::Object(this_id))
    });
    register_method(rt, server, "prependListener", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.prependListener: invalid receiver".into(),
                ))
            }
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        if event == "request" {
            prepend_request_listener(
                rt,
                this_id,
                args.get(1).cloned().unwrap_or(Value::Undefined),
                false,
            )?;
        } else {
            add_named_listener_at(
                rt,
                this_id,
                &event,
                args.get(1).cloned().unwrap_or(Value::Undefined),
                true,
            );
        }
        Ok(Value::Object(this_id))
    });
    register_method(rt, server, "prependOnceListener", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "server.prependOnceListener: invalid receiver".into(),
                ))
            }
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        if event == "request" {
            prepend_request_listener(
                rt,
                this_id,
                args.get(1).cloned().unwrap_or(Value::Undefined),
                true,
            )?;
        } else {
            add_named_listener_at(
                rt,
                this_id,
                &event,
                args.get(1).cloned().unwrap_or(Value::Undefined),
                true,
            );
        }
        Ok(Value::Object(this_id))
    });

    for m in ["removeListener", "off"] {
        register_method(rt, server, m, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, server, "removeAllListeners", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(server) => server,
            _ => return Ok(Value::Undefined),
        };
        let Some(event) = args.first() else {
            return Ok(Value::Object(this));
        };
        let event = emitter_event_key(rt, event)?;
        let Value::Object(map) = rt.object_get(this, EVENT_LISTENERS_SLOT) else {
            return Ok(Value::Object(this));
        };
        let Value::Object(listeners) = rt.object_get(map, &event) else {
            return Ok(Value::Object(this));
        };
        rt.object_set(listeners, "length".into(), Value::Number(0.0));
        Ok(Value::Object(this))
    });
    register_method(rt, server, "emit", |rt, args| {
        let this_id = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => return Ok(Value::Boolean(false)),
        };
        if event == "connection" {
            if let Some(Value::Object(stream)) = args.get(1) {
                attach_external_http_connection(rt, this_id, *stream)?;
            }
        }
        emit_named_event(
            rt,
            this_id,
            &event,
            args.get(1..).map(|s| s.to_vec()).unwrap_or_default(),
        );
        Ok(Value::Boolean(true))
    });

    let setup_connections =
        crate::register::make_callable(rt, "setupConnectionsTracking", |rt, _| {
            if let Value::Object(server) = rt.current_this() {
                install_server_connections_checking_interval(rt, server);
            }
            Ok(Value::Undefined)
        });
    {
        let _roots = rt.push_temporary_value_roots(&[Value::Object(setup_connections)]);
        add_named_listener(rt, server, "listening", Value::Object(setup_connections));
    }
    rt.set_engine_sentinel(server, "__cruft_http_handler", handler);

    rt.materialize_lazy_host_module("net");
    let ee_proto = match crate::events::node_namespace(rt) {
        Value::Object(e) => match rt.object_get(e, "prototype") {
            Value::Object(p) => Some(p),
            _ => None,
        },
        _ => None,
    };
    if let (Some(Value::Object(hsp)), Some(Value::Object(nsp))) = (
        rt.engine_helpers.get("__host_http_server_proto").cloned(),
        rt.engine_helpers.get("__host_net_server_proto").cloned(),
    ) {
        if let Some(eep) = ee_proto {
            if !matches!(rt.obj(nsp).proto, Some(p) if p == eep) {
                rt.set_object_prototype_internal(nsp, Some(eep));
            }
        }
        if !matches!(rt.obj(hsp).proto, Some(p) if p == nsp) {
            rt.set_object_prototype_internal(hsp, Some(nsp));
        }
        if target.is_none() {
            rt.set_object_prototype_internal(server, Some(hsp));
        }
    }
    Ok(server)
}

fn install_incoming_signal(rt: &mut Runtime, incoming: ObjectRef) {
    let controller_ctor = rt.global_get("AbortController");
    let Ok(Value::Object(controller)) = rt.construct(controller_ctor, Vec::new()) else {
        return;
    };
    let signal = rt.object_get(controller, "signal");
    rt.object_set(incoming, "signal".into(), signal);
    rt.set_engine_sentinel(
        incoming,
        "__cruft_incoming_abort_controller",
        Value::Object(controller),
    );
}

fn abort_incoming_signal(rt: &mut Runtime, incoming: ObjectRef) {
    let Value::Object(controller) = rt.object_get(incoming, "__cruft_incoming_abort_controller")
    else {
        return;
    };
    let abort = rt.object_get(controller, "abort");
    if rt.is_callable(&abort) {
        let _ = rt.call_function(abort, Value::Object(controller), Vec::new());
    }
}

fn visible_header_limit(rt: &Runtime, owner: ObjectRef) -> Option<usize> {
    match rt.object_get(owner, "maxHeadersCount") {
        Value::Number(limit) if limit.is_finite() && limit > 0.0 => Some(limit as usize),
        _ => None,
    }
}

fn make_request_object(
    rt: &mut Runtime,
    req: &rusty_http_codec::ParsedRequest,
    visible_header_limit: Option<usize>,
) -> ObjectRef {
    let obj = new_object(rt);
    install_incoming_signal(rt, obj);
    rt.object_set(
        obj,
        "method".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            req.method.clone(),
        ))),
    );
    rt.object_set(
        obj,
        "url".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            req.target.clone(),
        ))),
    );
    rt.object_set(
        obj,
        "httpVersion".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            req.version.trim_start_matches("HTTP/").to_string(),
        ))),
    );

    let ver = req.version.trim_start_matches("HTTP/");
    let (major, minor) = match ver.split_once('.') {
        Some((a, b)) => (
            a.parse::<f64>().unwrap_or(1.0),
            b.parse::<f64>().unwrap_or(1.0),
        ),
        None => (1.0, 1.0),
    };
    rt.object_set(obj, "httpVersionMajor".into(), Value::Number(major));
    rt.object_set(obj, "httpVersionMinor".into(), Value::Number(minor));
    rt.object_set(obj, "aborted".into(), Value::Boolean(false));
    rt.object_set(obj, "complete".into(), Value::Boolean(false));

    let trailers = new_object(rt);
    for (name, value) in &req.trailers {
        rt.object_set(
            trailers,
            name.to_ascii_lowercase(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                value.clone(),
            ))),
        );
    }
    rt.object_set(obj, "trailers".into(), Value::Object(trailers));
    let raw_trailers = rt.alloc_object(rusty_js_runtime::Object::new_array());
    let mut rt_len = 0.0;
    for (name, value) in &req.trailers {
        rt.object_set(
            raw_trailers,
            rt_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                name.clone(),
            ))),
        );
        rt.object_set(
            raw_trailers,
            (rt_len + 1.0).to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                value.clone(),
            ))),
        );
        rt_len += 2.0;
    }
    rt.object_set(raw_trailers, "length".into(), Value::Number(rt_len));
    rt.object_set(obj, "rawTrailers".into(), Value::Object(raw_trailers));
    let headers = new_object(rt);
    for (name, value) in req
        .headers
        .iter()
        .take(visible_header_limit.unwrap_or(usize::MAX))
    {
        let key = name.to_ascii_lowercase();
        let incoming = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            value.clone(),
        )));
        if !rt.obj(headers).has_own_str(&key) {
            rt.object_set(headers, key, incoming);
            continue;
        }

        if matches!(
            key.as_str(),
            "age"
                | "authorization"
                | "content-length"
                | "content-type"
                | "etag"
                | "expires"
                | "from"
                | "host"
                | "if-modified-since"
                | "if-unmodified-since"
                | "last-modified"
                | "location"
                | "max-forwards"
                | "proxy-authorization"
                | "referer"
                | "retry-after"
                | "server"
                | "user-agent"
        ) {
            continue;
        }
        let separator = if key == "cookie" { "; " } else { ", " };
        let prior = value_to_string(rt, &rt.object_get(headers, &key)).unwrap_or_default();
        let next = format!("{prior}{separator}{value}");
        rt.object_set(
            headers,
            key,
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(next))),
        );
    }
    rt.object_set(obj, "headers".into(), Value::Object(headers));

    let raw_headers = rt.alloc_object(rusty_js_runtime::Object::new_array());
    let mut raw_idx = 0usize;
    for (name, value) in req
        .headers
        .iter()
        .take(visible_header_limit.unwrap_or(usize::MAX))
    {
        rt.object_set(
            raw_headers,
            raw_idx.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                name.clone(),
            ))),
        );
        raw_idx += 1;
        rt.object_set(
            raw_headers,
            raw_idx.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                value.clone(),
            ))),
        );
        raw_idx += 1;
    }
    rt.object_set(raw_headers, "length".into(), Value::Number(raw_idx as f64));
    rt.object_set(obj, "rawHeaders".into(), Value::Object(raw_headers));

    let body_buf = http_buffer_from_bytes(rt, &req.body);
    rt.set_engine_sentinel(obj, REQ_BODY_BUF_SLOT, body_buf);
    let data_listeners = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(data_listeners, "length".into(), Value::Number(0.0));
    rt.set_engine_sentinel(obj, REQ_DATA_LISTENERS_SLOT, Value::Object(data_listeners));
    let end_listeners = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(end_listeners, "length".into(), Value::Number(0.0));
    rt.set_engine_sentinel(obj, REQ_END_LISTENERS_SLOT, Value::Object(end_listeners));
    let close_listeners = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(close_listeners, "length".into(), Value::Number(0.0));
    rt.set_engine_sentinel(
        obj,
        REQ_CLOSE_LISTENERS_SLOT,
        Value::Object(close_listeners),
    );
    for slot in [
        REQ_ABORTED_LISTENERS_SLOT,
        REQ_ERROR_LISTENERS_SLOT,
        REQ_TIMEOUT_LISTENERS_SLOT,
    ] {
        let listeners = rt.alloc_object(rusty_js_runtime::Object::new_array());
        rt.object_set(listeners, "length".into(), Value::Number(0.0));
        rt.set_engine_sentinel(obj, slot, Value::Object(listeners));
    }

    let on_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&listener) {
            return Ok(Value::Object(this));
        }
        let slot = match event.as_str() {
            "data" => REQ_DATA_LISTENERS_SLOT,
            "end" => REQ_END_LISTENERS_SLOT,
            "close" => REQ_CLOSE_LISTENERS_SLOT,
            "aborted" => REQ_ABORTED_LISTENERS_SLOT,
            "error" => REQ_ERROR_LISTENERS_SLOT,
            "timeout" => REQ_TIMEOUT_LISTENERS_SLOT,
            _ => return Ok(Value::Object(this)),
        };
        if let Value::Object(arr) = rt.object_get(this, slot) {
            let len = rt.array_length(arr);
            rt.object_set(arr, len.to_string(), listener);
            rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        }

        schedule_request_body_delivery(rt, this);
        Ok(Value::Object(this))
    };
    register_method(rt, obj, "on", on_impl);
    register_method(rt, obj, "addListener", on_impl);
    register_method(rt, obj, "once", on_impl);

    register_method(rt, obj, "resume", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.set_engine_sentinel(this, "__cruft_http_req_paused", Value::Boolean(false));
        schedule_request_body_delivery(rt, this);
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "pause", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.set_engine_sentinel(this, "__cruft_http_req_paused", Value::Boolean(true));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "setEncoding", |rt, args| {
        if let Value::Object(this) = rt.current_this() {
            if let Some(value) = args.first() {
                let encoding = value_to_string(rt, value)?;
                rt.set_engine_sentinel(
                    this,
                    "__cruft_http_req_encoding",
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(encoding))),
                );
            }
        }
        Ok(rt.current_this())
    });

    register_method(rt, obj, "unpipe", |rt, _args| Ok(rt.current_this()));
    register_method(rt, obj, "isPaused", |_rt, _args| Ok(Value::Boolean(false)));
    register_method(rt, obj, "pipe", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let dest = args.first().cloned().unwrap_or(Value::Undefined);
        let s = |rt: &mut Runtime, x: &str| {
            let _ = rt;
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(x)))
        };
        if let Value::Object(dest_id) = dest {
            let on = rt.object_get(this, "on");
            if rt.is_callable(&on) {
                let on_data = crate::register::make_callable_rooted(
                    rt,
                    "req.pipe.onData",
                    vec![dest_id],
                    move |rt, a| {
                        let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                        let w = rt.object_get(dest_id, "write");
                        if rt.is_callable(&w) {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                w,
                                Value::Object(dest_id),
                                vec![chunk],
                                None,
                            )?;
                        }
                        Ok(Value::Undefined)
                    },
                );
                let ev_data = s(rt, "data");
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(this),
                    vec![ev_data, Value::Object(on_data)],
                );
                let on_end = crate::register::make_callable_rooted(
                    rt,
                    "req.pipe.onEnd",
                    vec![dest_id],
                    move |rt, _a| {
                        let e = rt.object_get(dest_id, "end");
                        if rt.is_callable(&e) {
                            crate::host_callback::deliver_user_callback(
                                rt,
                                e,
                                Value::Object(dest_id),
                                Vec::new(),
                                None,
                            )?;
                        }
                        Ok(Value::Undefined)
                    },
                );
                let ev_end = s(rt, "end");
                let _ =
                    rt.call_function(on, Value::Object(this), vec![ev_end, Value::Object(on_end)]);
            }
        }
        Ok(dest)
    });

    for m in ["removeListener", "off", "removeAllListeners"] {
        register_method(rt, obj, m, |rt, _a| Ok(rt.current_this()));
    }

    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));
    let readable_state = new_object(rt);
    rt.object_set(readable_state, "ended".into(), Value::Boolean(false));
    rt.object_set(obj, "_readableState".into(), Value::Object(readable_state));
    register_method(rt, obj, "destroy", |rt, args| {
        if let Value::Object(t) = rt.current_this() {

            if matches!(rt.object_get(t, "complete"), Value::Boolean(true)) {
                rt.object_set(t, "destroyed".into(), Value::Boolean(true));
                schedule_server_request_close(rt, t);
                return Ok(Value::Object(t));
            }

            schedule_server_request_destroy(rt, t, args.first().cloned());
        }
        Ok(rt.current_this())
    });

    link_incoming_prototype(rt, obj);

    crate::stream::install_async_iterator(rt, obj);
    obj
}

fn optimize_empty_server_request(
    rt: &mut Runtime,
    server: ObjectRef,
    req: ObjectRef,
    parsed: &rusty_http_codec::ParsedRequest,
) {
    if !matches!(
        rt.object_get(server, SERVER_OPTIMIZE_EMPTY_REQUESTS_SLOT),
        Value::Boolean(true)
    ) || parsed.headers.iter().any(|(name, _)| {
        name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("transfer-encoding")
    }) {
        return;
    }
    rt.object_set(req, "_dumped".into(), Value::Boolean(true));
    rt.object_set(req, "readable".into(), Value::Boolean(false));
    rt.object_set(req, "readableEnded".into(), Value::Boolean(true));
    rt.object_set(req, "destroyed".into(), Value::Boolean(true));
    if let Value::Object(state) = rt.object_get(req, "_readableState") {
        rt.object_set(state, "ended".into(), Value::Boolean(true));
    }
}

fn link_server_incoming_prototype(rt: &mut Runtime, request: ObjectRef, server: ObjectRef) {
    let Value::Object(ctor) = rt.object_get(server, SERVER_INCOMING_MESSAGE_CTOR_SLOT) else {
        return;
    };
    if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
        rt.set_object_prototype_internal(request, Some(proto));
    }
}

fn link_server_response_prototype(rt: &mut Runtime, response: ObjectRef, server: ObjectRef) {
    let Value::Object(ctor) = rt.object_get(server, SERVER_RESPONSE_CTOR_SLOT) else {
        return;
    };
    if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
        rt.set_object_prototype_internal(response, Some(proto));
    }
}

fn emit_request_close(rt: &mut Runtime, req: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(rt.object_get(req, "closed"), Value::Boolean(true)) {
        return Ok(());
    }
    rt.object_set(req, "destroyed".into(), Value::Boolean(true));

    rt.object_set(req, "closed".into(), Value::Boolean(true));
    let arr = match rt.object_get(req, REQ_CLOSE_LISTENERS_SLOT) {
        Value::Object(arr) => arr,
        _ => return Ok(()),
    };
    let len = rt.array_length(arr);
    for i in 0..len {
        let cb = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&cb) {
            rt.call_function(cb, Value::Object(req), Vec::new())?;
        }
    }
    Ok(())
}

fn emit_request_terminal_event(
    rt: &mut Runtime,
    req: ObjectRef,
    slot: &str,
    args: Vec<Value>,
) -> Result<(), RuntimeError> {
    let Value::Object(arr) = rt.object_get(req, slot) else {
        return Ok(());
    };
    for index in 0..rt.array_length(arr) {
        let callback = rt.object_get(arr, &index.to_string());
        if rt.is_callable(&callback) {
            rt.call_function(callback, Value::Object(req), args.clone())?;
        }
    }
    Ok(())
}

fn abort_server_request(rt: &mut Runtime, req: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(rt.object_get(req, "aborted"), Value::Boolean(true)) {
        return Ok(());
    }
    rt.object_set(req, "aborted".into(), Value::Boolean(true));
    rt.object_set(req, "destroyed".into(), Value::Boolean(true));
    abort_incoming_signal(rt, req);
    emit_request_terminal_event(rt, req, REQ_ABORTED_LISTENERS_SLOT, Vec::new())?;
    let error = incoming_aborted_error(rt);
    emit_request_terminal_event(rt, req, REQ_ERROR_LISTENERS_SLOT, vec![error])?;

    emit_request_close(rt, req)
}

fn close_server_response_for_peer_abort(
    rt: &mut Runtime,
    res: ObjectRef,
) -> Result<(), RuntimeError> {
    if matches!(rt.object_get(res, "closed"), Value::Boolean(true)) {
        return Ok(());
    }
    rt.object_set(res, "destroyed".into(), Value::Boolean(true));
    rt.object_set(res, "closed".into(), Value::Boolean(true));
    rt.object_set(res, "writableEnded".into(), Value::Boolean(true));
    emit_res_event(rt, res, "close", Vec::new())?;
    Ok(())
}

fn schedule_server_request_destroy(rt: &mut Runtime, req: ObjectRef, error: Option<Value>) {
    if matches!(rt.object_get(req, "aborted"), Value::Boolean(true)) {
        return;
    }
    rt.object_set(req, "aborted".into(), Value::Boolean(true));
    rt.object_set(req, "destroyed".into(), Value::Boolean(true));
    abort_incoming_signal(rt, req);
    rt.set_engine_sentinel(
        req,
        "__cruft_server_destroy_allows_response",
        Value::Boolean(true),
    );
    let mut roots = vec![req];
    if let Some(Value::Object(error)) = &error {
        roots.push(*error);
    }
    rt.enqueue_microtask_rooted("http.server.request.destroy", roots, move |rt| {
        emit_request_terminal_event(rt, req, REQ_ABORTED_LISTENERS_SLOT, Vec::new())?;
        let error = error.unwrap_or_else(|| incoming_aborted_error(rt));
        emit_request_terminal_event(rt, req, REQ_ERROR_LISTENERS_SLOT, vec![error])?;
        emit_request_close(rt, req)
    });
}

fn schedule_server_request_close(rt: &mut Runtime, req: ObjectRef) {
    if matches!(
        rt.object_get(req, "__cruft_server_request_close_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(
        req,
        "__cruft_server_request_close_scheduled",
        Value::Boolean(true),
    );
    rt.set_engine_sentinel(
        req,
        "__cruft_server_destroy_allows_response",
        Value::Boolean(true),
    );
    rt.enqueue_microtask_rooted("http.server.request.close", vec![req], move |rt| {
        emit_request_close(rt, req)
    });
}

fn schedule_server_response_terminal(rt: &mut Runtime, res: ObjectRef, req: ObjectRef) {
    if matches!(
        rt.object_get(res, "__cruft_http_terminal_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(res, "__cruft_http_terminal_scheduled", Value::Boolean(true));

    let socket = match rt.object_get(res, "socket") {
        Value::Object(socket) => Some(socket),
        _ => None,
    };
    let mut roots = vec![res, req];
    if let Some(socket) = socket {
        roots.push(socket);
    }
    rt.enqueue_microtask_rooted("http.server.response.terminal", roots, move |rt| {

        if matches!(rt.object_get(res, TLS_RESPONSE_CONN_SLOT), Value::Number(_))
            && !matches!(rt.object_get(res, STREAM_HDR_SENT), Value::Boolean(true))
        {
            let keep_alive = matches!(
                rt.object_get(res, ASYNC_KEEP_ALIVE_SLOT),
                Value::Boolean(true)
            );
            if let Ok(wire) = response_to_wire(rt, res, keep_alive) {
                if let Value::Object(socket) = rt.object_get(res, "socket") {
                    let prior = match rt.object_get(socket, "bytesWritten") {
                        Value::Number(value) if value.is_finite() && value >= 0.0 => value,
                        _ => 0.0,
                    };
                    rt.object_set(
                        socket,
                        "bytesWritten".into(),
                        Value::Number(prior + wire.len() as f64),
                    );
                    rt.set_engine_sentinel(
                        res,
                        TLS_RESPONSE_PREACCOUNTED_SLOT,
                        Value::Number(wire.len() as f64),
                    );
                }
            }
        }

        rt.object_set(res, "writableLength".into(), Value::Number(0.0));
        rt.object_set(res, "outputSize".into(), Value::Number(0.0));

        rt.set_engine_sentinel(res, "__cruft_http_finish_emitted", Value::Boolean(true));
        emit_res_event(rt, res, "finish", vec![])?;
        let request_flowing = match rt.object_get(req, REQ_DATA_LISTENERS_SLOT) {
            Value::Object(listeners) => rt.array_length(listeners) > 0,
            _ => false,
        };
        let unread_body_owner = matches!(
            rt.object_get(req, "__cruft_defer_close_until_unread_body"),
            Value::Boolean(true)
        );
        if request_flowing && !unread_body_owner {
            emit_request_close(rt, req)?;
        }

        rt.object_set(res, "closed".into(), Value::Boolean(true));
        emit_res_event(rt, res, "close", vec![])?;
        if !request_flowing && !unread_body_owner {
            emit_request_close(rt, req)?;
        }
        emit_http_resource_destroy_once(rt, req)?;
        Ok(())
    });
}

fn emit_request_body_prefix(
    rt: &mut Runtime,
    req: ObjectRef,
    body: Value,
) -> Result<(), RuntimeError> {
    let body_len = match &body {
        Value::Object(id) => match rt.object_get(*id, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        },
        _ => 0,
    };
    if body_len == 0 {
        return Ok(());
    }
    if let Value::Object(arr) = rt.object_get(req, REQ_DATA_LISTENERS_SLOT) {
        let len = rt.array_length(arr);
        for i in 0..len {
            let cb = rt.object_get(arr, &i.to_string());
            if rt.is_callable(&cb) {
                let delivered = match rt.object_get(req, "__cruft_http_req_encoding") {
                    Value::String(encoding)
                        if encoding.as_str().eq_ignore_ascii_case("utf8")
                            || encoding.as_str().eq_ignore_ascii_case("utf-8") =>
                    {
                        let bytes = value_to_bytes(rt, &body)?;
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            String::from_utf8_lossy(&bytes).to_string(),
                        )))
                    }
                    _ => body.clone(),
                };
                rt.call_function(cb, Value::Object(req), vec![delivered])?;
            }
        }
    }
    Ok(())
}

fn finish_request_body(rt: &mut Runtime, req: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(rt.object_get(req, "complete"), Value::Boolean(true)) {
        return Ok(());
    }

    rt.object_set(req, "complete".into(), Value::Boolean(true));
    if let Value::Object(state) = rt.object_get(req, "_readableState") {
        rt.object_set(state, "ended".into(), Value::Boolean(true));
    }
    if let Value::Object(arr) = rt.object_get(req, REQ_END_LISTENERS_SLOT) {
        let len = rt.array_length(arr);
        for i in 0..len {
            let cb = rt.object_get(arr, &i.to_string());
            if rt.is_callable(&cb) {
                rt.call_function(cb, Value::Object(req), Vec::new())?;
            }
        }
    }
    Ok(())
}

fn drive_request_body(rt: &mut Runtime, req: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(req, REQ_BODY_INCREMENTAL_SLOT),
        Value::Boolean(true)
    ) {
        return Ok(());
    }

    if let Value::Boolean(true) = rt.object_get(req, REQ_BODY_DELIVERED_SLOT) {
        return Ok(());
    }

    let data_count = match rt.object_get(req, REQ_DATA_LISTENERS_SLOT) {
        Value::Object(arr) => rt.array_length(arr),
        _ => 0,
    };
    let end_count = match rt.object_get(req, REQ_END_LISTENERS_SLOT) {
        Value::Object(arr) => rt.array_length(arr),
        _ => 0,
    };
    if data_count == 0 && end_count == 0 {
        return Ok(());
    }

    rt.set_engine_sentinel(req, REQ_BODY_DELIVERED_SLOT, Value::Boolean(true));

    let body = rt.object_get(req, REQ_BODY_BUF_SLOT);
    emit_request_body_prefix(rt, req, body)?;
    finish_request_body(rt, req)
}

fn schedule_request_body_delivery(rt: &mut Runtime, req: ObjectRef) {
    rt.enqueue_microtask_rooted("http.req.flow", vec![req], move |rt| {
        drive_request_body(rt, req)
    });
}

fn ensure_response_proto(rt: &mut Runtime) -> ObjectRef {
    if let Some(Value::Object(p)) = rt.engine_helpers.get("__host_http_res_proto").cloned() {
        return p;
    }
    let proto = new_object(rt);
    register_method(rt, proto, "_renderHeaders", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Object(new_object(rt))),
        };
        if !matches!(
            rt.object_get(this, "_header"),
            Value::Boolean(false) | Value::Undefined
        ) {
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_HTTP_HEADERS_SENT",
                "Cannot render headers after they are sent to the client",
            )));
        }

        let rendered = new_object(rt);
        let Value::Symbol(symbol) = internal_http_out_headers_symbol(rt)? else {
            return Ok(Value::Object(rendered));
        };
        let Value::Object(headers) = rt
            .read_property_pk(this, &PropertyKey::Symbol(symbol))
            .unwrap_or(Value::Undefined)
        else {
            return Ok(Value::Object(rendered));
        };
        for key in rt.ordinary_own_enumerable_string_keys(headers) {
            let Value::Object(pair) = rt.object_get(headers, &key) else {
                continue;
            };
            let name = value_to_string(rt, &rt.object_get(pair, "0"))?;
            let value = rt.object_get(pair, "1");
            rt.object_set(rendered, name, value);
        }
        Ok(Value::Object(rendered))
    });
    register_method(rt, proto, "setHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(e) = headers_sent_error(rt, this, "set") {
            return Err(e);
        }
        let headers = match rt.object_get(this, HEADERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let compat_name = http2_compat_header_name(rt, this, args.first())?;

        let original = match &compat_name {
            Some(name) => name.clone(),
            None => validate_outgoing_header_name(rt, args.first(), "Header")?,
        };
        record_header_case(rt, this, &original);
        let name = compat_name.unwrap_or_else(|| original.to_ascii_lowercase());
        if matches!(
            rt.object_get(this, "__cruft_http2_compat_response"),
            Value::Boolean(true)
        ) && matches!(args.get(1), Some(Value::Null | Value::Undefined) | None)
        {
            let received = args
                .get(1)
                .map(|value| value_to_string(rt, value))
                .transpose()?
                .unwrap_or_else(|| "undefined".to_string());
            return Err(http2_compat_type_error(
                rt,
                "ERR_HTTP2_INVALID_HEADER_VALUE",
                &format!("Invalid value \"{received}\" for header \"{name}\""),
            ));
        }

        let raw_value = args.get(1).cloned().unwrap_or(Value::Undefined);
        validate_outgoing_header_value(rt, this, &name, &raw_value)?;
        rt.object_set(headers, name, raw_value);
        Ok(rt.current_this())
    });
    register_method(rt, proto, "getHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let headers = match rt.object_get(this, HEADERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let compat_name = http2_compat_header_name(rt, this, args.first())?;
        let name = outgoing_header_lookup_name(rt, args.first())?;
        let name = compat_name.unwrap_or(name);
        Ok(rt.object_get(headers, &name))
    });
    register_method(rt, proto, "removeHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(e) = headers_sent_error(rt, this, "remove") {
            return Err(e);
        }
        let headers = match rt.object_get(this, HEADERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let compat_name = http2_compat_header_name(rt, this, args.first())?;
        let name = outgoing_header_lookup_name(rt, args.first())?;
        let name = compat_name.unwrap_or(name);

        let _ = rt.delete_own_via(
            &Value::Object(headers),
            &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                name.clone(),
            ))),
        );
        if name.eq_ignore_ascii_case("connection") {
            rt.set_engine_sentinel(this, REMOVED_CONNECTION_HEADER_SLOT, Value::Boolean(true));
        }
        if name.eq_ignore_ascii_case("content-length") {
            rt.set_engine_sentinel(
                this,
                REMOVED_CONTENT_LENGTH_HEADER_SLOT,
                Value::Boolean(true),
            );
        }
        if name.eq_ignore_ascii_case("transfer-encoding") {
            rt.set_engine_sentinel(
                this,
                REMOVED_TRANSFER_ENCODING_HEADER_SLOT,
                Value::Boolean(true),
            );
        }

        if name.eq_ignore_ascii_case("date") {
            rt.object_set(this, "sendDate".into(), Value::Boolean(false));
        }
        Ok(rt.current_this())
    });
    register_method(rt, proto, "writeHead", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        if matches!(
            rt.object_get(this, "__cruft_http2_compat_response"),
            Value::Boolean(true)
        ) && matches!(rt.object_get(this, "finished"), Value::Boolean(true))
        {
            return Ok(Value::Object(this));
        }

        if let Some(e) = headers_sent_error(rt, this, "write") {
            return Err(e);
        }

        let status_arg = args.first().cloned().unwrap_or(Value::Undefined);

        let status = rusty_js_runtime::abstract_ops::to_number(&status_arg);
        if !status.is_finite() || status.fract() != 0.0 || !(100.0..=999.0).contains(&status) {
            let received = match &status_arg {
                Value::Object(id) if is_js_array(rt, *id) => value_to_string(rt, &status_arg)?,
                Value::Object(id) if rt.ordinary_own_enumerable_string_keys(*id).is_empty() => {
                    "{}".to_string()
                }
                _ => value_to_string(rt, &status_arg)?,
            };
            let message = format!("Invalid status code: {received}");
            let error =
                match rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", &message)
                {
                    Some(id) => {
                        rt.object_set(
                            id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_HTTP_INVALID_STATUS_CODE",
                            ))),
                        );
                        RuntimeError::Thrown(Value::Object(id))
                    }
                    None => RuntimeError::RangeError(message),
                };
            return Err(error);
        }
        rt.object_set(this, "statusCode".into(), Value::Number(status));
        let header_arg = if let Some(Value::String(s)) = args.get(1) {
            rt.object_set(this, "statusMessage".into(), Value::String(s.clone()));
            args.get(2).cloned()
        } else {

            let code = match rt.object_get(this, "statusCode") {
                Value::Number(n) => n as u16,
                _ => 200,
            };
            rt.object_set(
                this,
                "statusMessage".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    status_reason(code),
                ))),
            );

            match args.get(1) {
                Some(Value::Undefined) if args.len() > 2 => args.get(2).cloned(),
                other => other.cloned(),
            }
        };
        if let Some(Value::Object(hid)) = header_arg {
            let headers = match rt.object_get(this, HEADERS_SLOT) {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };

            let had_prior = !rt.ordinary_own_enumerable_string_keys(headers).is_empty();
            let compat = matches!(
                rt.object_get(this, "__cruft_http2_compat_response"),
                Value::Boolean(true)
            );

            if is_js_array(rt, hid)
                && rt.array_length(hid) % 2 == 1
                && !matches!(rt.object_get(hid, "0"), Value::Object(id) if is_js_array(rt, id))
            {
                let received = match rt.global_get("__cruft_util") {
                    Value::Object(util) => {
                        let inspect = rt.object_get(util, "inspect");
                        match rt.call_function(inspect, Value::Undefined, vec![Value::Object(hid)])
                        {
                            Ok(Value::String(text)) => text.as_str().to_string(),
                            _ => String::new(),
                        }
                    }
                    _ => String::new(),
                };
                return Err(http2_compat_type_error(
                    rt,
                    "ERR_INVALID_ARG_VALUE",
                    &format!("The argument 'headers' is invalid. Received {received}"),
                ));
            }
            let entries = if is_js_array(rt, hid) {

                let len = rt.array_length(hid);
                let mut entries = Vec::with_capacity((len + 1) / 2);
                let paired =
                    matches!(rt.object_get(hid, "0"), Value::Object(id) if is_js_array(rt, id));
                if paired {
                    for index in 0..len {
                        let Value::Object(pair) = rt.object_get(hid, &index.to_string()) else {
                            continue;
                        };
                        if !is_js_array(rt, pair) {
                            continue;
                        }
                        let key = value_to_string(rt, &rt.object_get(pair, "0"))?;
                        entries.push((key, rt.object_get(pair, "1")));
                    }
                } else {
                    for index in (0..len).step_by(2) {
                        let key = value_to_string(rt, &rt.object_get(hid, &index.to_string()))?;
                        let raw = rt.object_get(hid, &(index + 1).to_string());
                        entries.push((key, raw));
                    }
                }
                entries
            } else {
                rt.ordinary_own_enumerable_string_keys(hid)
                    .into_iter()
                    .map(|key| {
                        let raw = rt.object_get(hid, &key);
                        (key, raw)
                    })
                    .collect()
            };

            if compat {
                for (key, _) in &entries {
                    let name = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        key.as_str(),
                    )));
                    http2_compat_header_name(rt, this, Some(&name))?;
                }
            }
            if !had_prior && is_js_array(rt, hid) {
                let wire = rt.alloc_object(rusty_js_runtime::Object::new_array());
                for (index, (key, raw)) in entries.into_iter().enumerate() {
                    validate_outgoing_header_value(rt, this, &key, &raw)?;
                    let pair = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.object_set(
                        pair,
                        "0".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key))),
                    );
                    rt.object_set(pair, "1".into(), raw);
                    rt.object_set(wire, index.to_string(), Value::Object(pair));
                }
                rt.set_engine_sentinel(this, WH_WIRE_SLOT, Value::Object(wire));
            } else {

                let flat_raw = is_js_array(rt, hid)
                    && !matches!(rt.object_get(hid, "0"), Value::Object(id) if is_js_array(rt, id));
                if flat_raw {
                    for (key, _) in &entries {
                        let lower = key.to_ascii_lowercase();
                        rt.obj_mut(headers).remove_str(&lower);
                    }
                }
                for (key, raw) in entries {
                    validate_outgoing_header_value(rt, this, &key, &raw)?;
                    record_header_case(rt, this, &key);
                    if flat_raw {
                        let lower = key.to_ascii_lowercase();
                        let incoming = Value::String(Rc::new(
                            rusty_js_runtime::value::JsString::from(value_to_string(rt, &raw)?),
                        ));
                        let merged = match rt.object_get(headers, &lower) {
                            Value::Undefined => incoming,
                            Value::Object(existing) if is_js_array(rt, existing) => {
                                let len = rt.array_length(existing);
                                rt.object_set(existing, len.to_string(), incoming);
                                rt.object_set(
                                    existing,
                                    "length".into(),
                                    Value::Number((len + 1) as f64),
                                );
                                Value::Object(existing)
                            }
                            existing => {
                                let list = rt.alloc_object(rusty_js_runtime::Object::new_array());
                                rt.object_set(list, "0".into(), existing);
                                rt.object_set(list, "1".into(), incoming);
                                rt.object_set(list, "length".into(), Value::Number(2.0));
                                Value::Object(list)
                            }
                        };
                        rt.object_set(headers, lower, merged);
                        continue;
                    }

                    let value = match &raw {
                        Value::Object(id) if is_js_array(rt, *id) => raw,
                        other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            value_to_string(rt, other)?,
                        ))),
                    };
                    rt.object_set(headers, key.to_ascii_lowercase(), value);
                }
            }
        }
        let has_trailer = matches!(rt.object_get(this, HEADERS_SLOT), Value::Object(headers) if !matches!(rt.object_get(headers, "trailer"), Value::Undefined));
        let has_content_length = matches!(rt.object_get(this, HEADERS_SLOT), Value::Object(headers) if !matches!(rt.object_get(headers, "content-length"), Value::Undefined));
        if has_trailer && has_content_length {
            let message = "Trailers are invalid with this transfer encoding";
            let error =
                match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message) {
                    Some(id) => {
                        rt.object_set(
                            id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_HTTP_TRAILER_INVALID",
                            ))),
                        );
                        RuntimeError::Thrown(Value::Object(id))
                    }
                    None => RuntimeError::TypeError(message.into()),
                };
            return Err(error);
        }

        rt.object_set(this, "headersSent".into(), Value::Boolean(true));

        rt.set_engine_sentinel(this, "__cruft_http_writehead", Value::Boolean(true));
        rt.set_engine_sentinel(this, WRITEHEAD_STATUS_SLOT, Value::Number(status));
        Ok(rt.current_this())
    });
    register_method(rt, proto, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let chunk = args.first().cloned().unwrap_or(Value::Undefined);
        if !outgoing_write_chunk_is_valid(rt, &chunk) {
            return Err(outgoing_write_chunk_error(rt, &chunk));
        }

        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true))
            || matches!(rt.object_get(this, "closed"), Value::Boolean(true))
        {
            if let Some(Value::Object(callback)) = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned()
            {
                rt.enqueue_microtask_rooted(
                    "http.outgoing.destroyed.write",
                    vec![this, callback],
                    move |rt| {
                        let error = coded_error(
                            rt,
                            "ERR_STREAM_DESTROYED",
                            "Cannot call write after a stream was destroyed",
                        );
                        rt.call_function(
                            Value::Object(callback),
                            Value::Object(this),
                            vec![error],
                        )?;
                        Ok(())
                    },
                );
            }
            return Ok(Value::Boolean(false));
        }

        if matches!(
            rt.object_get(this, "__cruft_http_outgoing_base"),
            Value::Boolean(true)
        ) && !rt.obj(this).has_own_str("_implicitHeader")
        {
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_METHOD_NOT_IMPLEMENTED",
                "The _implicitHeader() method is not implemented",
            )));
        }

        if matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true)) {
            let err = coded_error(rt, "ERR_STREAM_WRITE_AFTER_END", "write after end");
            if let Some(callback) = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned()
            {
                rt.enqueue_microtask_rooted(
                    "http.server_response.write.after_end.callback",
                    crate::timer::roots_for_callback(&callback, &[err.clone()]),
                    move |rt| {
                        rt.call_function(callback, Value::Object(this), vec![err])?;
                        Ok(())
                    },
                );
            } else {
                emit_res_event(rt, this, "error", vec![err])?;
            }
            return Ok(Value::Boolean(false));
        }
        let encoding = args.get(1).and_then(|value| match value {
            Value::String(encoding) => Some(encoding.as_str()),
            _ => None,
        });
        let strict_bytes = value_to_bytes_with_encoding(rt, &chunk, encoding)?;
        strict_content_length_admit(rt, this, strict_bytes.len(), false)?;

        let mut accepted_bytes = 0usize;
        if res_has_stream_transport(rt, this) {
            let chunked = !response_has_explicit_content_length(rt, this)
                && response_can_use_chunked_transfer(rt, this);
            if !matches!(rt.object_get(this, STREAM_HDR_SENT), Value::Boolean(true)) {
                let head = build_stream_head(rt, this);
                let _ = res_write_transport(rt, this, &head);
                rt.set_engine_sentinel(this, STREAM_HDR_SENT, Value::Boolean(true));
                rt.object_set(this, "headersSent".into(), Value::Boolean(true));
            }
            let bytes = strict_bytes.clone();
            if !bytes.is_empty() {
                let wire = if chunked { chunk_frame(&bytes) } else { bytes };
                accepted_bytes = wire.len();
                let _ = res_write_transport(rt, this, &wire);
            }
        } else {
            accepted_bytes = strict_bytes.len();
            append_body_bytes(rt, this, &strict_bytes);
        }

        rt.set_engine_sentinel(this, "__cruft_http_streamed", Value::Boolean(true));

        if let Some(callback) = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned()
        {
            if matches!(rt.object_get(this, ADOPTED_WRITABLE_SLOT), Value::Object(_)) {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Undefined,
                    Vec::new(),
                    None,
                )?;
                return Ok(Value::Boolean(http_outgoing_write_admitted(
                    rt,
                    this,
                    accepted_bytes,
                )));
            }
            let roots = crate::timer::roots_for_callback(&callback, &[]);
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "http.server_response.write callback",
                roots,
                move |rt| {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Undefined,
                        Vec::new(),
                        None,
                    )?;
                    Ok(())
                },
            );
        }
        Ok(Value::Boolean(http_outgoing_write_admitted(
            rt,
            this,
            accepted_bytes,
        )))
    });
    register_method(rt, proto, "end", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
            return Ok(Value::Object(this));
        }
        if matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true)) {
            let callback = args
                .iter()
                .rev()
                .find(|value| rt.is_callable(value))
                .cloned();
            let data_bearing = args.first().is_some_and(|value| {
                !matches!(value, Value::Undefined | Value::Null) && !rt.is_callable(value)
            });

            if callback.is_none() && !data_bearing {
                return Ok(Value::Object(this));
            }
            let finish_emitted = matches!(
                rt.object_get(this, "__cruft_http_finish_emitted"),
                Value::Boolean(true)
            );
            if !data_bearing && !finish_emitted {
                if let Some(Value::Object(callback_root)) = callback.clone() {
                    rt.enqueue_microtask_rooted(
                        "http.server_response.end.pending_callback",
                        vec![this, callback_root],
                        move |rt| {
                            rt.call_function(
                                Value::Object(callback_root),
                                Value::Object(this),
                                vec![Value::Null],
                            )?;
                            Ok(())
                        },
                    );
                }
                return Ok(Value::Object(this));
            }
            let error = if data_bearing {
                coded_error(rt, "ERR_STREAM_WRITE_AFTER_END", "write after end")
            } else {
                coded_error(rt, "ERR_STREAM_ALREADY_FINISHED", "write after end")
            };
            let mut roots = vec![this];
            if let Value::Object(error_root) = error {
                roots.push(error_root);
            }
            if let Some(Value::Object(callback_root)) = callback.clone() {
                roots.push(callback_root);
            }
            rt.enqueue_microtask_rooted("http.server_response.end.after_end", roots, move |rt| {
                if let Some(callback) = callback {
                    rt.call_function(callback, Value::Object(this), vec![error])?;
                }
                Ok(())
            });
            return Ok(Value::Object(this));
        }

        let streaming = matches!(rt.object_get(this, STREAM_HDR_SENT), Value::Boolean(true));
        let encoding = args.get(1).and_then(|value| match value {
            Value::String(encoding) => Some(encoding.as_str()),
            _ => None,
        });
        let strict_bytes = args
            .first()
            .filter(|chunk| !matches!(chunk, Value::Undefined))
            .map(|chunk| value_to_bytes_with_encoding(rt, chunk, encoding))
            .transpose()?
            .unwrap_or_default();
        strict_content_length_admit(rt, this, strict_bytes.len(), true)?;
        if streaming && res_has_stream_transport(rt, this) {
            let chunked = !response_has_explicit_content_length(rt, this)
                && response_can_use_chunked_transfer(rt, this);
            if !strict_bytes.is_empty() {
                let wire = if chunked {
                    chunk_frame(&strict_bytes)
                } else {
                    strict_bytes.clone()
                };
                if !wire.is_empty() {
                    let _ = res_write_transport(rt, this, &wire);
                }
            }
            if chunked {
                let term = chunked_terminator(rt, this);
                let _ = res_write_transport(rt, this, &term);
            }
        } else if !strict_bytes.is_empty() {
            append_body_bytes(rt, this, &strict_bytes);
        }
        rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
        rt.object_set(this, "writableFinished".into(), Value::Boolean(true));
        rt.object_set(this, "finished".into(), Value::Boolean(true));
        rt.object_set(this, "headersSent".into(), Value::Boolean(true));
        rt.set_engine_sentinel(this, "__cruft_http_ended", Value::Boolean(true));

        if response_requires_close_delimited_framing(rt, this) {
            rt.set_engine_sentinel(this, ASYNC_KEEP_ALIVE_SLOT, Value::Boolean(false));
        }
        if matches!(
            rt.object_get(this, ASYNC_BUFFERED_SLOT),
            Value::Boolean(true)
        ) {
            if res_has_stream_transport(rt, this) {
                let keep = matches!(
                    rt.object_get(this, ASYNC_KEEP_ALIVE_SLOT),
                    Value::Boolean(true)
                );
                match response_to_wire(rt, this, keep) {
                    Ok(resp) => {
                        if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
                            eprintln!(
                                "[http-response-trace pid={}] event=assigned-response-write bytes={}",
                                std::process::id(),
                                resp.len()
                            );
                        }
                        let _ = res_write_transport(rt, this, &resp);
                    }
                    Err(error) if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() => {
                        eprintln!(
                            "[http-response-trace pid={}] event=assigned-response-serialize-error error={error:?}",
                            std::process::id()
                        );
                    }
                    Err(_) => {}
                }

                if let Value::Object(socket) = rt.object_get(this, "socket") {
                    rt.object_set(socket, "_httpMessage".into(), Value::Null);
                }

                if !keep
                    && !matches!(
                        rt.object_get(this, ASYNC_HTTP_OWNED_WRITE_SLOT),
                        Value::Boolean(true)
                    )
                {
                    if let Some(stream_id) = res_stream_id(rt, this) {
                        let _ = rusty_sockets::stream_shutdown_write(stream_id);
                    }
                }
            }
        }

        if matches!(
            rt.object_get(this, ASYNC_KEEP_ALIVE_SLOT),
            Value::Boolean(false)
        ) {
            if let Value::Object(socket) = rt.object_get(this, "socket") {
                rt.object_set(socket, "writableEnded".into(), Value::Boolean(true));
                rt.object_set(socket, "writable".into(), Value::Boolean(false));
            }
        }

        if let Some(callback) = args
            .iter()
            .rev()
            .find(|value| rt.is_callable(value))
            .cloned()
        {
            if let Value::Object(callback_root) = callback {
                rt.enqueue_microtask_rooted(
                    "http.server_response.end.callback",
                    vec![this, callback_root],
                    move |rt| {
                        rt.call_function(
                            Value::Object(callback_root),
                            Value::Object(this),
                            Vec::new(),
                        )?;
                        Ok(())
                    },
                );
            }
        }

        if let Value::Object(req) = rt.object_get(this, SERVER_RESPONSE_REQUEST_SLOT) {
            schedule_server_response_terminal(rt, this, req);
        }
        Ok(Value::Undefined)
    });

    register_method(rt, proto, "destroy", |rt, args| {
        if let Value::Object(this) = rt.current_this() {

            if args.is_empty()
                && matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true))
            {
                return Ok(Value::Object(this));
            }
            if let Some(stream_id) = res_stream_id(rt, this) {

                let _ = rusty_sockets::stream_shutdown_both(stream_id);
                let _ = rusty_sockets::handle_close(stream_id);
            }
            rt.object_set(this, "destroyed".into(), Value::Boolean(true));
            rt.object_set(this, "closed".into(), Value::Boolean(true));
            rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
            if let Some(error) = args
                .first()
                .filter(|value| !matches!(value, Value::Undefined | Value::Null))
            {

                rt.object_set(this, "errored".into(), error.clone());
            }
            if let Value::Object(socket) = rt.object_get(this, "socket") {
                rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
                rt.object_set(socket, "readable".into(), Value::Boolean(false));
                rt.object_set(socket, "writable".into(), Value::Boolean(false));
                crate::net::net_emit(rt, socket, "close", Vec::new());
            }
            let _ = emit_res_event(rt, this, "close", Vec::new());
        }
        Ok(rt.current_this())
    });

    let res_on = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if rt.is_callable(&listener) {
            let listeners = match rt.object_get(this, RES_LISTENERS_SLOT) {
                Value::Object(id) => id,
                _ => {
                    let o = new_object(rt);
                    rt.set_engine_sentinel(this, RES_LISTENERS_SLOT, Value::Object(o));
                    o
                }
            };
            let arr = match rt.object_get(listeners, &event) {
                Value::Object(a) => a,
                _ => {
                    let a = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.object_set(listeners, event.clone(), Value::Object(a));
                    a
                }
            };
            let len = rt.array_length(arr);
            rt.object_set(arr, len.to_string(), listener);
            rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        }
        Ok(Value::Object(this))
    };
    register_method(rt, proto, "on", res_on);
    register_method(rt, proto, "once", res_on);
    register_method(rt, proto, "addListener", res_on);
    register_method(rt, proto, "prependListener", res_on);
    register_method(rt, proto, "removeListener", |rt, _a| Ok(rt.current_this()));
    register_method(rt, proto, "removeAllListeners", |rt, _a| {
        Ok(rt.current_this())
    });
    register_method(rt, proto, "emit", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let event = match args.first() {
            Some(v) => value_to_string(rt, v)?,
            None => String::new(),
        };
        let rest: Vec<Value> = if args.len() > 1 {
            args[1..].to_vec()
        } else {
            vec![]
        };
        Ok(Value::Boolean(emit_res_event(rt, this, &event, rest)?))
    });
    register_method(rt, proto, "listeners", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(v) => value_to_string(rt, v)?,
            None => String::new(),
        };
        if let Value::Object(listeners) = rt.object_get(this, RES_LISTENERS_SLOT) {
            if let Value::Object(a) = rt.object_get(listeners, &event) {
                return Ok(Value::Object(a));
            }
        }
        Ok(Value::Object(
            rt.alloc_object(rusty_js_runtime::Object::new_array()),
        ))
    });

    register_method(rt, proto, "addTrailers", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let input = match args.first() {
            Some(Value::Object(input)) => *input,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Cannot convert undefined or null to object".into(),
                ))
            }
        };
        let trailers = match rt.object_get(this, "__trailers") {
            Value::Object(trailers) => trailers,
            _ => {
                let trailers = new_object(rt);
                rt.object_set(this, "__trailers".into(), Value::Object(trailers));
                trailers
            }
        };
        for key in rt.ordinary_own_enumerable_string_keys(input) {
            let key_value = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                key.clone(),
            )));
            let name = validate_outgoing_header_name(rt, Some(&key_value), "Trailer")?;
            let value = rt.object_get(input, &key);
            validate_outgoing_header_value(rt, this, &name, &value)?;
            rt.object_set(trailers, name, value);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, proto, "setTrailer", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let Some(name) = http2_compat_header_name(rt, this, args.first())? else {
            return Ok(Value::Undefined);
        };
        let value = match args.get(1) {
            Some(Value::Null | Value::Undefined) | None => {
                let received = args
                    .get(1)
                    .map(|value| value_to_string(rt, value))
                    .transpose()?
                    .unwrap_or_else(|| "undefined".to_string());
                return Err(http2_compat_type_error(
                    rt,
                    "ERR_HTTP2_INVALID_HEADER_VALUE",
                    &format!("Invalid value \"{received}\" for header \"{name}\""),
                ));
            }
            Some(value) => value_to_string(rt, value)?,
        };
        let trailers = match rt.object_get(this, "__trailers") {
            Value::Object(trailers) => trailers,
            _ => {
                let trailers = new_object(rt);
                rt.object_set(this, "__trailers".into(), Value::Object(trailers));
                trailers
            }
        };
        rt.object_set(
            trailers,
            name,
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(value))),
        );
        Ok(rt.current_this())
    });
    register_method(rt, proto, "flushHeaders", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            if matches!(
                rt.object_get(this, "__cruft_http2_compat_response"),
                Value::Boolean(true)
            ) {
                rt.object_set(this, "__h2_headers_flushed".into(), Value::Boolean(true));
                rt.object_set(this, "headersSent".into(), Value::Boolean(true));
                rt.object_set(this, "_header".into(), Value::Boolean(true));

                if let Value::Object(headers) = rt.object_get(this, HEADERS_SLOT) {
                    let status = match rt.object_get(this, "__cruft_http_writehead_status") {
                        Value::Number(status) => status,
                        _ => match rt.object_get(this, "__cruft_http2_status_code") {
                            Value::Number(status) => status,
                            _ => 200.0,
                        },
                    };
                    rt.object_set(headers, ":status".into(), Value::Number(status));
                }
            } else if res_has_stream_transport(rt, this)
                && !matches!(rt.object_get(this, STREAM_HDR_SENT), Value::Boolean(true))
            {

                let head = build_stream_head(rt, this);
                let _ = res_write_transport(rt, this, &head);
                rt.set_engine_sentinel(this, STREAM_HDR_SENT, Value::Boolean(true));
                rt.object_set(this, "headersSent".into(), Value::Boolean(true));
            }
        }
        Ok(Value::Undefined)
    });

    register_method(rt, proto, "setTimeout", |rt, args| {
        let this = rt.current_this();
        let Value::Object(response) = this else {
            return Ok(this);
        };
        let Some(Value::Number(delay)) = args.first() else {
            return Ok(Value::Object(response));
        };
        let callback = args.get(1).filter(|cb| rt.is_callable(cb)).cloned();

        if let Value::Object(socket) = rt.object_get(response, "socket") {
            if !matches!(
                rt.object_get(response, "__cruft_http2_compat_response"),
                Value::Boolean(true)
            ) {
                if let Some(callback) = callback.clone() {
                    let on = rt.spec_get(&Value::Object(response), "on")?;
                    if rt.is_callable(&on) {
                        rt.call_function(
                            on,
                            Value::Object(response),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "timeout",
                                ))),
                                callback,
                            ],
                        )?;
                    }
                }
                let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
                if rt.is_callable(&set_timeout) {
                    rt.call_function(
                        set_timeout,
                        Value::Object(socket),
                        vec![Value::Number(*delay)],
                    )?;
                    return Ok(Value::Object(response));
                }
            }
        }
        let mut roots = vec![response];
        if let Some(Value::Object(cb)) = &callback {
            roots.push(*cb);
        }
        let fire = make_callable_rooted(
            rt,
            "http.ServerResponse.timeout",
            roots,
            move |rt, _args| {
                if matches!(
                    rt.object_get(response, "writableEnded"),
                    Value::Boolean(true)
                ) {
                    return Ok(Value::Undefined);
                }
                if let Some(callback) = callback.clone() {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(response),
                        Vec::new(),
                        None,
                    )?;
                }
                crate::net::net_emit(rt, response, "timeout", Vec::new());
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
        Ok(Value::Object(response))
    });
    register_method(rt, proto, "writeContinue", |rt, args| {
        let Value::Object(response) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(response, "__cruft_http2_compat_response"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }
        write_http1_informational(rt, response, 100, None, args.first().cloned())
    });
    register_method(rt, proto, "writeProcessing", |rt, args| {
        let Value::Object(response) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(response, "__cruft_http2_compat_response"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }
        write_http1_informational(rt, response, 102, None, args.first().cloned())
    });
    register_method(rt, proto, "writeInformation", |rt, args| {
        let Value::Object(response) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if !matches!(
            rt.object_get(response, "__cruft_http2_compat_response"),
            Value::Boolean(true)
        ) {

            let status = match args.first() {
                Some(Value::Number(code)) => *code,
                other => {
                    let received = match other {
                        Some(Value::String(text)) => format!("type string ('{}')", text.as_str()),
                        Some(Value::Boolean(flag)) => format!("type boolean ({flag})"),
                        Some(Value::Undefined) | None => "undefined".to_string(),
                        Some(Value::Null) => "null".to_string(),
                        Some(_) => "an instance of Object".to_string(),
                    };
                    return Err(http2_compat_type_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        &format!("The \"statusCode\" argument must be of type number. Received {received}"),
                    ));
                }
            };
            if status == 101.0 {
                return Err(http2_compat_type_error(
                    rt,
                    "ERR_HTTP_INVALID_STATUS_CODE",
                    "Invalid status code: 101",
                ));
            }
            if !(100.0..=199.0).contains(&status) || status.fract() != 0.0 {
                return Err(http2_compat_type_error(
                    rt,
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"statusCode\" is out of range. It must be >= 100 && <= 199. Received {}",
                        rusty_js_runtime::abstract_ops::to_string(&Value::Number(status)).as_str()
                    ),
                ));
            }
            let headers = match args.get(1) {
                Some(Value::Object(headers)) if !rt.is_callable(&Value::Object(*headers)) => {
                    Some(*headers)
                }
                _ => None,
            };
            let callback = args
                .iter()
                .skip(1)
                .find(|value| rt.is_callable(value))
                .cloned();
            return write_http1_informational(rt, response, status as u16, headers, callback);
        }
        let status_arg = args.first().cloned().unwrap_or(Value::Undefined);
        let status = match status_arg {
            Value::Number(value) if value.is_finite() && value.fract() == 0.0 => value,
            _ => {
                return Err(RuntimeError::Thrown(coded_error(
                    rt,
                    "ERR_HTTP2_STATUS_INVALID",
                    "Invalid HTTP/2 status code",
                )));
            }
        };

        if !(102.0..200.0).contains(&status) {
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_HTTP2_STATUS_INVALID",
                "Invalid HTTP/2 status code",
            )));
        }
        let fields = match args.get(1) {
            Some(Value::Object(fields)) => *fields,
            Some(_) => {
                return Err(RuntimeError::Thrown(coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"headers\" argument must be of type object",
                )));
            }
            None => new_object(rt),
        };
        let entry = new_object(rt);
        rt.object_set(entry, "status".into(), Value::Number(status));
        rt.object_set(entry, "headers".into(), Value::Object(fields));
        let entries = match rt.object_get(response, "__cruft_http_informationals") {
            Value::Object(entries) => entries,
            _ => {
                let entries = rt.alloc_object(rusty_js_runtime::Object::new_array());
                rt.set_engine_sentinel(
                    response,
                    "__cruft_http_informationals",
                    Value::Object(entries),
                );
                entries
            }
        };
        let index = rt.array_length(entries);
        rt.object_set(entries, index.to_string(), Value::Object(entry));
        Ok(Value::Undefined)
    });
    register_method(rt, proto, "writeEarlyHints", |rt, args| {
        let Value::Object(response) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let hints = match args.first() {
            Some(Value::Object(hints)) => *hints,
            _ => {
                return Err(http2_compat_type_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"hints\" argument must be of type object",
                ));
            }
        };

        for key in rt.ordinary_own_enumerable_string_keys(hints) {
            let key_value = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                key.clone(),
            )));
            let _ = http2_compat_header_name(rt, response, Some(&key_value))?;
            let value = rt.object_get(hints, &key);
            match value {
                Value::Undefined | Value::Null => {
                    return Err(http2_compat_type_error(
                        rt,
                        "ERR_HTTP2_INVALID_HEADER_VALUE",
                        &format!("Invalid value \"undefined\" for header \"{key}\""),
                    ));
                }
                Value::BigInt(_) => {
                    return Err(http2_compat_type_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        &format!("The argument '{key}' is invalid"),
                    ));
                }
                Value::Object(array) if is_js_array(rt, array) => {
                    for index in 0..rt.array_length(array) {
                        let entry = rt.object_get(array, &index.to_string());
                        if matches!(entry, Value::Undefined | Value::Null | Value::BigInt(_)) {
                            return Err(http2_compat_type_error(
                                rt,
                                "ERR_INVALID_ARG_VALUE",
                                &format!("The argument '{key}' is invalid"),
                            ));
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(cb) = args.get(1) {
            if rt.is_callable(cb) {
                let cb = cb.clone();
                let roots = crate::timer::roots_for_callback(&cb, &[]);
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "writeEarlyHints callback",
                    roots,
                    move |rt| {
                        crate::host_callback::deliver_user_callback(
                            rt,
                            cb,
                            Value::Undefined,
                            Vec::new(),
                            None,
                        )?;
                        Ok(())
                    },
                );
            }
        }
        Ok(Value::Undefined)
    });
    register_method(rt, proto, "assignSocket", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(response) => response,
            _ => return Ok(Value::Undefined),
        };
        if matches!(rt.object_get(this, STREAM_ID_SLOT), Value::Number(_))
            || matches!(rt.object_get(this, ADOPTED_WRITABLE_SLOT), Value::Object(_))
        {
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_HTTP_SOCKET_ASSIGNED",
                "ServerResponse has an already assigned socket",
            )));
        }
        let socket = match args.first() {
            Some(Value::Object(socket)) => *socket,
            _ => return Ok(Value::Undefined),
        };
        let stream_id = match rt.object_get(socket, "__net_stream_id") {
            Value::Number(stream_id) => Some(stream_id),
            _ if rt.is_callable(&rt.object_get(socket, "write")) => None,
            _ => {
                return Err(RuntimeError::TypeError(
                    "ServerResponse.assignSocket requires a connected socket or writable sink"
                        .into(),
                ))
            }
        };

        rt.object_set(this, "socket".into(), Value::Object(socket));
        rt.object_set(this, "connection".into(), Value::Object(socket));
        rt.object_set(socket, "_httpMessage".into(), Value::Object(this));
        rt.object_set(socket, "parser".into(), Value::Null);
        if let Some(stream_id) = stream_id {
            rt.set_engine_sentinel(this, STREAM_ID_SLOT, Value::Number(stream_id));
        } else {
            rt.set_engine_sentinel(this, ADOPTED_WRITABLE_SLOT, Value::Object(socket));
        }
        rt.set_engine_sentinel(this, ASYNC_BUFFERED_SLOT, Value::Boolean(true));
        rt.set_engine_sentinel(this, ASYNC_KEEP_ALIVE_SLOT, Value::Boolean(false));
        if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
            eprintln!(
                "[http-response-trace pid={}] event=assign-socket stream_id={stream_id:?}",
                std::process::id()
            );
        }
        Ok(Value::Undefined)
    });
    register_method(rt, proto, "detachSocket", |_rt, _a| Ok(Value::Undefined));
    register_method(rt, proto, "_implicitHeader", |_rt, _a| Ok(Value::Undefined));
    register_method(rt, proto, "cork", |_rt, _a| Ok(Value::Undefined));
    register_method(rt, proto, "uncork", |_rt, _a| Ok(Value::Undefined));
    register_method(rt, proto, "hasHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let compat_name = http2_compat_header_name(rt, this, args.first())?;
        let name = outgoing_header_lookup_name(rt, args.first())?;
        let name = compat_name.unwrap_or(name);
        if let Value::Object(h) = rt.object_get(this, HEADERS_SLOT) {
            return Ok(Value::Boolean(!matches!(
                rt.object_get(h, &name),
                Value::Undefined
            )));
        }
        Ok(Value::Boolean(false))
    });
    register_method(rt, proto, "getHeaderNames", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let out = rt.alloc_object(rusty_js_runtime::Object::new_array());
        let mut length = 0usize;
        if let Value::Object(h) = rt.object_get(this, HEADERS_SLOT) {
            for (i, key) in rt
                .ordinary_own_enumerable_string_keys(h)
                .into_iter()
                .enumerate()
            {
                rt.object_set(
                    out,
                    i.to_string(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key))),
                );
                length = i + 1;
            }
        }
        rt.object_set(out, "length".into(), Value::Number(length as f64));
        Ok(Value::Object(out))
    });

    register_method(rt, proto, "getRawHeaderNames", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let case_map = match rt.object_get(this, HEADER_CASE_SLOT) {
            Value::Object(id) => Some(id),
            _ => None,
        };
        let out = rt.alloc_object(rusty_js_runtime::Object::new_array());
        let mut length = 0usize;
        if let Value::Object(h) = rt.object_get(this, HEADERS_SLOT) {
            for (i, key) in rt
                .ordinary_own_enumerable_string_keys(h)
                .into_iter()
                .enumerate()
            {
                let raw = case_map
                    .and_then(|m| match rt.object_get(m, &key) {
                        Value::String(s) => Some(s.as_str().to_string()),
                        _ => None,
                    })
                    .unwrap_or_else(|| key.clone());
                rt.object_set(
                    out,
                    i.to_string(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(raw))),
                );
                length = i + 1;
            }
        }
        rt.object_set(out, "length".into(), Value::Number(length as f64));
        Ok(Value::Object(out))
    });

    register_method(rt, proto, "getHeaders", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let out = new_object(rt);

        rt.set_object_prototype_internal(out, None);
        if let Value::Object(h) = rt.object_get(this, HEADERS_SLOT) {
            for key in rt.ordinary_own_enumerable_string_keys(h) {
                let v = rt.object_get(h, &key);
                if !matches!(v, Value::Undefined) {
                    rt.object_set(out, key, v);
                }
            }
        }
        Ok(Value::Object(out))
    });

    register_method(rt, proto, "appendHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(e) = headers_sent_error(rt, this, "append") {
            return Err(e);
        }
        let headers = match rt.object_get(this, HEADERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let original = match args.first() {
            Some(v) => value_to_string(rt, v)?,
            None => String::new(),
        };
        record_header_case(rt, this, &original);
        let name = original.to_ascii_lowercase();
        let new_val = match args.get(1) {
            Some(v) => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                value_to_string(rt, v)?,
            ))),
            None => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                String::new(),
            ))),
        };
        validate_outgoing_header_value(rt, this, &name, &new_val)?;
        match rt.object_get(headers, &name) {
            Value::Undefined => {
                rt.object_set(headers, name, new_val);
            }
            Value::Object(eid) if is_js_array(rt, eid) => {
                let len = match rt.object_get(eid, "length") {
                    Value::Number(n) => n as usize,
                    _ => 0,
                };
                rt.object_set(eid, len.to_string(), new_val);
                rt.object_set(eid, "length".into(), Value::Number((len + 1) as f64));
            }
            other => {
                let arr = rt.alloc_object(rusty_js_runtime::Object::new_array());
                rt.object_set(arr, "0".into(), other);
                rt.object_set(arr, "1".into(), new_val);
                rt.object_set(arr, "length".into(), Value::Number(2.0));
                rt.object_set(headers, name, Value::Object(arr));
            }
        }
        Ok(rt.current_this())
    });

    register_method(rt, proto, "setHeaders", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let Some(e) = headers_sent_error(rt, this, "set") {
            return Err(e);
        }
        let arg = args.first().cloned().unwrap_or(Value::Undefined);
        let for_each = match &arg {
            Value::Object(id) => rt.object_get(*id, "forEach"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&for_each) {
            return Err(RuntimeError::TypeError(
                "The \"headers\" argument must be an instance of Headers or Map".to_string(),
            ));
        }
        let cb = crate::register::make_callable_rooted(
            rt,
            "ServerResponse.setHeaders.cb",
            vec![this],
            move |rt, cbargs| {
                let value = cbargs.first().cloned().unwrap_or(Value::Undefined);
                let key = cbargs.get(1).cloned().unwrap_or(Value::Undefined);
                let headers = match rt.object_get(this, HEADERS_SLOT) {
                    Value::Object(id) => id,
                    _ => return Ok(Value::Undefined),
                };
                let original = value_to_string(rt, &key)?;
                record_header_case(rt, this, &original);
                let name = original.to_ascii_lowercase();

                let stored = match &value {
                    Value::Object(id) if is_js_array(rt, *id) => value.clone(),
                    other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        value_to_string(rt, other)?,
                    ))),
                };
                rt.object_set(headers, name, stored);
                Ok(Value::Undefined)
            },
        );
        rt.call_function(for_each, arg.clone(), vec![Value::Object(cb)])?;
        Ok(rt.current_this())
    });
    rt.engine_helpers
        .insert("__host_http_res_proto".into(), Value::Object(proto));
    proto
}

fn make_response_object(rt: &mut Runtime) -> ObjectRef {
    let obj = new_object(rt);
    let headers = new_object(rt);
    rt.object_set(obj, "statusCode".into(), Value::Number(200.0));

    rt.object_set(obj, "statusMessage".into(), Value::Undefined);
    rt.object_set(obj, "headersSent".into(), Value::Boolean(false));
    rt.object_set(obj, "_header".into(), Value::Boolean(false));

    rt.object_set(obj, "sendDate".into(), Value::Boolean(true));
    rt.object_set(obj, "strictContentLength".into(), Value::Boolean(false));

    rt.object_set(obj, "writable".into(), Value::Boolean(true));
    rt.object_set(obj, "writableFinished".into(), Value::Boolean(false));
    rt.object_set(obj, "writableLength".into(), Value::Number(0.0));
    rt.object_set(obj, "writableCorked".into(), Value::Number(0.0));
    rt.set_engine_sentinel(obj, "__cruft_http_content_length_bytes", Value::Number(0.0));

    rt.set_engine_sentinel(obj, HEADERS_SLOT, Value::Object(headers));
    rt.set_engine_sentinel(
        obj,
        HEADER_VALIDATION_SLOT,
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("strict"))),
    );
    rt.set_engine_sentinel(
        obj,
        BODY_SLOT,
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            String::new(),
        ))),
    );

    let __res_proto = ensure_response_proto(rt);
    rt.set_object_prototype_internal(obj, Some(__res_proto));
    let res_listeners = new_object(rt);
    rt.set_engine_sentinel(obj, RES_LISTENERS_SLOT, Value::Object(res_listeners));
    rt.object_set(obj, "writableEnded".into(), Value::Boolean(false));
    rt.object_set(obj, "finished".into(), Value::Boolean(false));
    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));
    rt.object_set(obj, "closed".into(), Value::Boolean(false));
    rt.object_set(obj, "errored".into(), Value::Undefined);

    let socket = new_object(rt);
    rt.object_set(obj, "socket".into(), Value::Object(socket));
    rt.object_set(obj, "connection".into(), Value::Object(socket));

    obj
}

pub(crate) fn install_compat_response_surface(rt: &mut Runtime, obj: ObjectRef) {
    let headers = new_object(rt);

    rt.set_engine_sentinel(obj, "__cruft_http2_status_code", Value::Number(200.0));
    let status_getter = crate::register::make_callable(
        rt,
        "http2.ServerHttp2Stream.statusCode.get",
        move |rt, _args| match rt.current_this() {
            Value::Object(id) => Ok(rt.object_get(id, "__cruft_http2_status_code")),
            _ => Ok(Value::Undefined),
        },
    );
    let status_setter = crate::register::make_callable(
        rt,
        "http2.ServerHttp2Stream.statusCode.set",
        move |rt, args| {
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let status = rusty_js_runtime::abstract_ops::to_number(&value);
            let (code, message) = if !status.is_finite()
                || status.fract() != 0.0
                || !(100.0..=599.0).contains(&status)
            {
                (
                    "ERR_HTTP2_STATUS_INVALID",
                    format!("Invalid HTTP/2 status code: {status}"),
                )
            } else if (100.0..200.0).contains(&status) {
                (
                    "ERR_HTTP2_INFO_STATUS_NOT_ALLOWED",
                    format!("Invalid HTTP/2 status code: {status}"),
                )
            } else {
                let this = match rt.current_this() {
                    Value::Object(id) => id,
                    _ => return Ok(Value::Undefined),
                };
                rt.set_engine_sentinel(this, "__cruft_http2_status_code", Value::Number(status));
                return Ok(Value::Undefined);
            };
            let error =
                rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", &message)
                    .map(|id| {
                        rt.object_set(
                            id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
                        );
                        RuntimeError::Thrown(Value::Object(id))
                    })
                    .unwrap_or_else(|| RuntimeError::RangeError(message));
            Err(error)
        },
    );
    rt.obj_mut(obj).properties.insert(
        PropertyKey::String("statusCode".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: true,
            configurable: true,
            getter: Some(Value::Object(status_getter)),
            setter: Some(Value::Object(status_setter)),
        },
    );
    rt.object_set(obj, "statusMessage".into(), Value::Undefined);
    rt.object_set(obj, "headersSent".into(), Value::Boolean(false));
    rt.object_set(obj, "_header".into(), Value::Boolean(false));
    rt.object_set(obj, "sendDate".into(), Value::Boolean(true));
    rt.object_set(obj, "strictContentLength".into(), Value::Boolean(false));
    rt.object_set(obj, "writable".into(), Value::Boolean(true));
    rt.object_set(obj, "writableFinished".into(), Value::Boolean(false));
    rt.object_set(obj, "writableLength".into(), Value::Number(0.0));
    rt.object_set(obj, "writableCorked".into(), Value::Number(0.0));
    rt.object_set(obj, "writableEnded".into(), Value::Boolean(false));
    rt.object_set(obj, "finished".into(), Value::Boolean(false));
    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));
    rt.object_set(obj, "closed".into(), Value::Boolean(false));
    rt.object_set(obj, "errored".into(), Value::Undefined);
    rt.set_engine_sentinel(obj, HEADERS_SLOT, Value::Object(headers));
    let proto = ensure_response_proto(rt);
    rt.set_object_prototype_internal(obj, Some(proto));
}

pub(crate) fn compat_response_headers(
    rt: &mut Runtime,
    response: ObjectRef,
) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    collect_wire_headers(rt, response, HEADERS_SLOT, &mut headers);
    collect_wire_headers(rt, response, WH_WIRE_SLOT, &mut headers);

    headers.retain(|(name, _)| !name.starts_with(':'));
    maybe_push_date_header(rt, response, &mut headers);
    headers
}

pub(crate) fn compat_response_informationals(
    rt: &mut Runtime,
    response: ObjectRef,
) -> Vec<(u16, Vec<(String, String)>)> {
    let Value::Object(entries) = rt.object_get(response, "__cruft_http_informationals") else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for index in 0..rt.array_length(entries) {
        let Value::Object(entry) = rt.object_get(entries, &index.to_string()) else {
            continue;
        };
        let Value::Number(status) = rt.object_get(entry, "status") else {
            continue;
        };
        let Value::Object(fields) = rt.object_get(entry, "headers") else {
            continue;
        };
        let mut headers = Vec::new();
        for name in rt.ordinary_own_enumerable_string_keys(fields) {
            let value = match value_to_string(rt, &rt.object_get(fields, &name)) {
                Ok(value) => value,
                Err(_) => continue,
            };
            headers.push((name.to_ascii_lowercase(), value));
        }
        result.push((status as u16, headers));
    }
    result
}

pub(crate) fn compat_response_trailers(
    rt: &mut Runtime,
    response: ObjectRef,
) -> Vec<(String, String)> {
    let mut trailers = Vec::new();
    if let Value::Object(value) = rt.object_get(response, "__trailers") {
        for key in rt.ordinary_own_enumerable_string_keys(value) {
            let field = match rt.object_get(value, &key) {
                Value::String(field) => field.as_str().to_string(),
                Value::Number(field) => {
                    if field.fract() == 0.0 {
                        format!("{}", field as i64)
                    } else {
                        format!("{field}")
                    }
                }
                Value::Boolean(field) => field.to_string(),
                _ => continue,
            };
            trailers.push((key.to_ascii_lowercase(), field));
        }
    }
    trailers
}

fn incoming_add_header_line(
    rt: &mut Runtime,
    field: &Value,
    value: Value,
    dest: ObjectRef,
    join_duplicate_headers: bool,
) -> Result<(), RuntimeError> {
    let key = value_to_string(rt, field)?.to_ascii_lowercase();
    let singleton = matches!(
        key.as_str(),
        "age"
            | "authorization"
            | "content-length"
            | "content-type"
            | "etag"
            | "expires"
            | "from"
            | "host"
            | "if-modified-since"
            | "if-unmodified-since"
            | "last-modified"
            | "location"
            | "max-forwards"
            | "proxy-authorization"
            | "referer"
            | "retry-after"
            | "server"
            | "user-agent"
    );
    if !rt.obj(dest).has_own_str(&key) {
        if key == "set-cookie" {
            let values = rt.alloc_object(rusty_js_runtime::Object::new_array());
            rt.object_set(values, "0".into(), value);
            rt.object_set(values, "length".into(), Value::Number(1.0));
            rt.object_set(dest, key.into(), Value::Object(values));
        } else {
            rt.object_set(dest, key.into(), value);
        }
        return Ok(());
    }
    if singleton && !join_duplicate_headers {
        return Ok(());
    }
    if key == "set-cookie" {
        let values = match rt.object_get(dest, &key) {
            Value::Object(values) => values,
            existing => {
                let values = rt.alloc_object(rusty_js_runtime::Object::new_array());
                rt.object_set(values, "0".into(), existing);
                rt.object_set(values, "length".into(), Value::Number(1.0));
                values
            }
        };
        let len = rt.array_length(values);
        rt.object_set(values, len.to_string(), value);
        rt.object_set(values, "length".into(), Value::Number((len + 1) as f64));
        rt.object_set(dest, key.into(), Value::Object(values));
        return Ok(());
    }
    let prior = value_to_string(rt, &rt.object_get(dest, &key))?;
    let next = value_to_string(rt, &value)?;
    let separator = if key == "cookie" { "; " } else { ", " };
    rt.object_set(
        dest,
        key.into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
            "{prior}{separator}{next}"
        )))),
    );
    Ok(())
}

fn make_constructed_incoming_message(rt: &mut Runtime) -> ObjectRef {
    let req = new_object(rt);
    install_incoming_signal(rt, req);
    rt.object_set(req, "method".into(), Value::Null);
    rt.object_set(
        req,
        "url".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            String::new(),
        ))),
    );
    let headers = new_object(rt);
    rt.object_set(req, "headers".into(), Value::Object(headers));
    let raw_headers = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(req, "rawHeaders".into(), Value::Object(raw_headers));
    rt.object_set(req, "httpVersion".into(), Value::Null);
    rt.object_set(req, "complete".into(), Value::Boolean(false));
    rt.object_set(req, "readable".into(), Value::Boolean(true));
    rt.object_set(req, "readableEnded".into(), Value::Boolean(false));
    rt.object_set(req, "statusCode".into(), Value::Null);
    rt.object_set(req, "statusMessage".into(), Value::Null);
    rt.set_engine_sentinel(req, "__cruft_constructed_incoming_socket", Value::Undefined);
    let socket_getter =
        crate::register::make_callable(rt, "IncomingMessage.socket.get", move |rt, _args| match rt
            .current_this()
        {
            Value::Object(id) => Ok(rt.object_get(id, "__cruft_constructed_incoming_socket")),
            _ => Ok(Value::Undefined),
        });
    let connection_getter =
        crate::register::make_callable(rt, "IncomingMessage.connection.get", move |rt, _args| {
            match rt.current_this() {
                Value::Object(id) => Ok(rt.object_get(id, "__cruft_constructed_incoming_socket")),
                _ => Ok(Value::Undefined),
            }
        });
    let connection_setter =
        crate::register::make_callable(rt, "IncomingMessage.connection.set", move |rt, args| {
            if let Value::Object(id) = rt.current_this() {
                rt.set_engine_sentinel(
                    id,
                    "__cruft_constructed_incoming_socket",
                    args.first().cloned().unwrap_or(Value::Undefined),
                );
            }
            Ok(Value::Undefined)
        });
    for (name, getter, setter) in [
        ("socket", socket_getter, None),
        ("connection", connection_getter, Some(connection_setter)),
    ] {
        rt.obj_mut(req).properties.insert(
            PropertyKey::String(name.into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: true,
                configurable: true,
                getter: Some(Value::Object(getter)),
                setter: setter.map(Value::Object),
            },
        );
    }
    let listeners = new_object(rt);
    rt.set_engine_sentinel(req, RES_LISTENERS_SLOT, Value::Object(listeners));
    attach_emitter(rt, req);
    register_method(rt, req, "emit", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let event = match args.first() {
            Some(v) => value_to_string(rt, v)?,
            None => return Ok(Value::Boolean(false)),
        };
        let rest = args.get(1..).map(|s| s.to_vec()).unwrap_or_default();
        Ok(Value::Boolean(emit_res_event(rt, this, &event, rest)?))
    });
    register_method(rt, req, "_addHeaderLine", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(Value::Undefined),
        };
        let field = args.first().cloned().unwrap_or(Value::Undefined);
        let value = args.get(1).cloned().unwrap_or(Value::Undefined);
        let dest = match args.get(2) {
            Some(Value::Object(dest)) => *dest,
            _ => return Ok(Value::Undefined),
        };
        let join_duplicate_headers = matches!(
            rt.object_get(this, "joinDuplicateHeaders"),
            Value::Boolean(true)
        );
        incoming_add_header_line(rt, &field, value, dest, join_duplicate_headers)?;
        Ok(Value::Undefined)
    });

    register_method(rt, req, "_addHeaderLines", |rt, args| {
        let Value::Object(lines) = args.first().cloned().unwrap_or(Value::Undefined) else {
            return Ok(Value::Undefined);
        };
        let count = match args.get(1) {
            Some(Value::Number(count)) if count.is_finite() && *count > 0.0 => *count as usize,
            _ => 0,
        };
        let this = match rt.current_this() {
            Value::Object(this) => this,
            _ => return Ok(Value::Undefined),
        };
        let Value::Object(headers) = rt.object_get(this, "headers") else {
            return Ok(Value::Undefined);
        };
        let available = rt.array_length(lines).min(count);
        let join_duplicate_headers = matches!(
            rt.object_get(this, "joinDuplicateHeaders"),
            Value::Boolean(true)
        );
        for index in (0..available.saturating_sub(1)).step_by(2) {
            let field = rt.object_get(lines, &index.to_string());
            let value = rt.object_get(lines, &(index + 1).to_string());
            incoming_add_header_line(rt, &field, value, headers, join_duplicate_headers)?;
        }
        Ok(Value::Undefined)
    });
    for noop in ["resume", "pause", "setEncoding"] {
        register_method(rt, req, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, req, "destroy", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "destroyed".into(), Value::Boolean(true));
            abort_incoming_signal(rt, this);
        }
        Ok(rt.current_this())
    });
    req
}

fn request_keep_alive(parsed: &rusty_http_codec::ParsedRequest) -> bool {
    let conn = parsed
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("connection"))
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    match conn.as_deref() {
        Some(c) if c.contains("close") => false,
        Some(c) if c.contains("keep-alive") => true,
        _ => parsed.version.trim() == "HTTP/1.1",
    }
}

fn server_keep_alive_timeout_ms(rt: &Runtime, server: ObjectRef) -> u64 {
    match rt.object_get(server, "keepAliveTimeout") {
        Value::Number(ms) if ms.is_finite() && ms >= 0.0 => ms as u64,
        _ => KEEP_ALIVE_TIMEOUT_MS,
    }
}

fn server_park_timeout_ms(rt: &Runtime, server_id: usize) -> u64 {
    let Some(server) = get_server_for_runtime(rt, server_id) else {
        return KEEP_ALIVE_TIMEOUT_MS;
    };

    if let Value::Number(ms) = rt.object_get(server.server_object, "timeout") {
        if ms.is_finite() && ms > 0.0 {
            return ms as u64;
        }
    }
    let idle = server_keep_alive_timeout_ms(rt, server.server_object);
    if idle == 0 {
        return match rt.object_get(server.server_object, "timeout") {
            Value::Number(ms) if ms.is_finite() && ms > 0.0 => ms as u64,
            _ => 0,
        };
    }
    let buffer = match rt.object_get(server.server_object, "keepAliveTimeoutBuffer") {
        Value::Number(ms) if ms.is_finite() && ms >= 0.0 => ms as u64,
        _ => 1000,
    };
    idle.saturating_add(buffer)
}

pub(crate) fn continuation_policy_for_timeout_socket(
    rt: &Runtime,
    socket: ObjectRef,
) -> Option<rusty_js_runtime::interp::CompartmentContinuationPolicy> {
    let server = match rt.object_get(socket, "server") {
        Value::Object(server) => server,
        _ => match rt.object_get(socket, "__cruft_http_server_timeout_owner") {
            Value::Object(server) => server,
            _ => return None,
        },
    };
    HTTP_SERVER_POLICIES.with(|policies| policies.borrow().get(&(rt.agent_id(), server)).copied())
}

fn arm_http_keepalive_timeout(rt: &Runtime, server_id: usize, stream_id: u64) -> u64 {
    let timeout = server_park_timeout_ms(rt, server_id);
    let socket = ACCEPTED_HTTP_SOCKETS
        .with(|sockets| sockets.borrow().get(&(rt.agent_id(), stream_id)).copied());
    if let Some(socket) = socket {
        set_http_owned_socket_timeout(rt, stream_id, socket, timeout);
    }
    timeout
}

fn response_keep_alive_timeout_ms(rt: &Runtime, res: ObjectRef) -> u64 {
    match rt.object_get(res, "__cruft_http_response_server") {
        Value::Object(server) => server_keep_alive_timeout_ms(rt, server),
        _ => KEEP_ALIVE_TIMEOUT_MS,
    }
}

fn request_is_upgrade(parsed: &rusty_http_codec::ParsedRequest) -> bool {
    let has_upgrade_token = parsed
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("connection"))
        .map(|(_, v)| {
            v.split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
        })
        .unwrap_or(false);
    let has_upgrade_header = parsed
        .headers
        .iter()
        .any(|(n, v)| n.eq_ignore_ascii_case("upgrade") && !v.trim().is_empty());
    has_upgrade_token && has_upgrade_header
}

fn response_says_close(resp: &[u8]) -> bool {
    let head_end = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .unwrap_or(resp.len());
    String::from_utf8_lossy(&resp[..head_end])
        .lines()
        .any(|l| match l.split_once(':') {
            Some((n, v)) => {
                n.trim().eq_ignore_ascii_case("connection")
                    && v.trim().to_ascii_lowercase().contains("close")
            }
            None => false,
        })
}

fn response_to_wire(
    rt: &mut Runtime,
    res: ObjectRef,
    keep_alive: bool,
) -> Result<Vec<u8>, RuntimeError> {
    let final_bytes = response_to_wire_final(rt, res, keep_alive)?;
    Ok(prepend_queued_interim(rt, res, final_bytes))
}

fn prepend_queued_interim(rt: &mut Runtime, res: ObjectRef, final_bytes: Vec<u8>) -> Vec<u8> {
    match rt.object_get(res, INTERIM_PREFIX_SLOT) {
        Value::String(prefix) => {
            rt.set_engine_sentinel(res, INTERIM_PREFIX_SLOT, Value::Undefined);
            let mut out = prefix.as_str().as_bytes().to_vec();
            out.extend_from_slice(&final_bytes);
            out
        }
        _ => final_bytes,
    }
}

fn response_to_wire_final(
    rt: &mut Runtime,
    res: ObjectRef,
    keep_alive: bool,
) -> Result<Vec<u8>, RuntimeError> {
    let keep_alive = keep_alive
        && !matches!(
            rt.object_get(res, RES_LIMIT_CLOSE_SLOT),
            Value::Boolean(true)
        );
    let status = match rt.object_get(res, WRITEHEAD_STATUS_SLOT) {
        Value::Number(n) => n as u16,
        _ => match rt.object_get(res, "statusCode") {
            Value::Number(n) => n as u16,
            _ => 200,
        },
    };
    let reason = match rt.object_get(res, "statusMessage") {
        Value::String(s) => s.as_str().to_string(),
        _ => status_reason(status).to_string(),
    };
    let body = match rt.object_get(res, BODY_SLOT) {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Undefined => Vec::new(),
        v => value_to_bytes(rt, &v)?,
    };
    let http_1_0 = matches!(
        rt.object_get(res, "req"),
        Value::Object(req) if matches!(rt.object_get(req, "httpVersion"), Value::String(version) if version.as_str() == "1.0")
    );
    let http_1_0_accepts_chunked = matches!(
        rt.object_get(res, "req"),
        Value::Object(req) if matches!(rt.object_get(req, "headers"), Value::Object(headers) if matches!(rt.object_get(headers, "te"), Value::String(te) if te.as_str().to_ascii_lowercase().contains("chunked")))
    );
    let mut headers = Vec::new();
    collect_wire_headers(rt, res, HEADERS_SLOT, &mut headers);
    collect_wire_headers(rt, res, WH_WIRE_SLOT, &mut headers);
    maybe_push_date_header(rt, res, &mut headers);
    if !matches!(
        rt.object_get(res, REMOVED_CONNECTION_HEADER_SLOT),
        Value::Boolean(true)
    ) && !headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("connection"))
    {
        headers.push((
            "Connection".into(),
            if keep_alive { "keep-alive" } else { "close" }.into(),
        ));
    }
    let response_closes_connection = headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("connection")
            && value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("close"))
    });
    let close_delimited = response_uses_close_delimited_framing(rt, res, &headers);
    if keep_alive
        && !close_delimited
        && !response_closes_connection
        && !headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("keep-alive"))
    {
        headers.push(("Keep-Alive".into(), keep_alive_header_value(rt, res)));
    }

    if response_is_head(rt, res) || matches!(status, 204 | 304) {
        return rusty_http_codec::try_serialize_response_head(status, &reason, &headers)
            .map_err(|e| RuntimeError::TypeError(e.to_string()));
    }
    if close_delimited {
        let mut wire = rusty_http_codec::try_serialize_response_head(status, &reason, &headers)
            .map_err(|e| RuntimeError::TypeError(e.to_string()))?;
        wire.extend_from_slice(&body);
        return Ok(wire);
    }

    let streamed = matches!(
        rt.object_get(res, "__cruft_http_streamed"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(res, "__cruft_http_writehead"),
        Value::Boolean(true)
    );
    let has_cl = headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("content-length"));
    let explicit_chunked = headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("transfer-encoding")
            && value
                .split(',')
                .any(|coding| coding.trim().eq_ignore_ascii_case("chunked"))
    });

    if explicit_chunked && !has_cl {
        let mut chunked = Vec::new();
        if !body.is_empty() {
            chunked.extend_from_slice(&chunk_frame(&body));
        }
        chunked.extend_from_slice(&chunked_terminator(rt, res));
        return rusty_http_codec::try_serialize_response(status, &reason, &headers, &chunked)
            .map_err(|e| RuntimeError::TypeError(e.to_string()));
    }
    if streamed && !has_cl && (!http_1_0 || http_1_0_accepts_chunked) {
        headers.push(("Transfer-Encoding".into(), "chunked".into()));
        let mut chunked = Vec::new();
        if !body.is_empty() {
            chunked.extend_from_slice(&chunk_frame(&body));
        }
        chunked.extend_from_slice(&chunked_terminator(rt, res));
        return rusty_http_codec::try_serialize_response(status, &reason, &headers, &chunked)
            .map_err(|e| RuntimeError::TypeError(e.to_string()));
    }
    if http_1_0 && !has_cl {
        headers.retain(|(name, _)| !name.eq_ignore_ascii_case("connection"));
        headers.push(("Connection".into(), "close".into()));
    }
    rusty_http_codec::try_serialize_response(status, &reason, &headers, &body)
        .map_err(|e| RuntimeError::TypeError(e.to_string()))
}

fn response_is_head(rt: &mut Runtime, res: ObjectRef) -> bool {
    if let Value::Object(req) = rt.object_get(res, "req") {
        if let Value::String(m) = rt.object_get(req, "method") {
            return m.as_str().eq_ignore_ascii_case("HEAD");
        }
    }
    false
}

fn parser_limit_response() -> Vec<u8> {
    b"HTTP/1.1 413 Payload Too Large\r\nConnection: close\r\n\r\n".to_vec()
}

fn parser_header_overflow_response() -> Vec<u8> {
    b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n".to_vec()
}

struct ReadRequest {
    request: Vec<u8>,
    leftover: Vec<u8>,
}

enum ReadRequestError {
    WouldBlock(Vec<u8>),
    Other(String),
    HeaderOverflow(Vec<u8>),
    Eof(Vec<u8>),
}

fn completed_invalid_request_line(mut buf: &[u8]) -> bool {
    while let Some(rest) = buf.strip_prefix(b"\r\n") {
        buf = rest;
    }

    if buf.is_empty() || buf == b"\r" {
        return false;
    }
    const METHODS: &[&str] = &[
        "ACL",
        "BIND",
        "CHECKOUT",
        "CONNECT",
        "COPY",
        "DELETE",
        "GET",
        "HEAD",
        "LINK",
        "LOCK",
        "M-SEARCH",
        "MERGE",
        "MKACTIVITY",
        "MKCALENDAR",
        "MKCOL",
        "MOVE",
        "NOTIFY",
        "OPTIONS",
        "PATCH",
        "POST",
        "PROPFIND",
        "PROPPATCH",
        "PURGE",
        "PUT",
        "QUERY",
        "REBIND",
        "REPORT",
        "SEARCH",
        "SOURCE",
        "SUBSCRIBE",
        "TRACE",
        "UNBIND",
        "UNLINK",
        "UNLOCK",
        "UNSUBSCRIBE",
    ];
    let Some(end) = buf.windows(2).position(|window| window == b"\r\n") else {
        let method = buf.split(|byte| *byte == b' ').next().unwrap_or_default();
        return !method.is_empty()
            && !METHODS
                .iter()
                .any(|known| known.as_bytes().starts_with(method));
    };
    let Ok(line) = std::str::from_utf8(&buf[..end]) else {
        return true;
    };
    let mut fields = line.split(' ');
    let Some(method) = fields.next() else {
        return true;
    };
    !METHODS.contains(&method)
}

fn read_request(
    rt: &Runtime,
    stream_id: u64,
    idle: Duration,
    mut buf: Vec<u8>,
    max_header_bytes: usize,
    admit_incomplete_body: bool,
) -> Result<ReadRequest, ReadRequestError> {

    let _ = rusty_sockets::stream_set_nonblocking(stream_id, true);
    let start = Instant::now();
    let overall = if idle.is_zero() {
        Duration::ZERO
    } else {
        Duration::from_millis(500)
    };

    let mut expect_100_handled = false;
    let out = loop {

        while buf.starts_with(b"\r\n") {
            buf.drain(..2);
        }
        match rusty_http_codec::message_consumed_len_with_limit(&buf, max_header_bytes) {
            Ok(n) if buf.len() >= n => {
                let leftover = buf.split_off(n);
                break Ok(ReadRequest {
                    request: buf,
                    leftover,
                });
            }
            Err(rusty_http_codec::CodecError::Truncated)
                if completed_invalid_request_line(&buf) =>
            {
                break Ok(ReadRequest {
                    request: buf,
                    leftover: Vec::new(),
                });
            }
            Err(rusty_http_codec::CodecError::Truncated)
            | Err(rusty_http_codec::CodecError::ContentLengthMismatch) => {}
            Err(rusty_http_codec::CodecError::LimitExceeded(e)) => {
                if e.contains("header section exceeds") || e.contains("header line exceeds") {
                    break Err(ReadRequestError::HeaderOverflow(buf));
                }
                break Err(ReadRequestError::Other(e));
            }
            Err(_) => {
                break Ok(ReadRequest {
                    request: buf,
                    leftover: Vec::new(),
                })
            }
            _ => {}
        }

        if !expect_100_handled {
            if let Some(hdr_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                expect_100_handled = true;
                let head = buf[..hdr_end].to_ascii_lowercase();
                if head.windows(12).any(|w| w == b"100-continue") {
                    let _ = rusty_sockets::stream_write_all(
                        stream_id,
                        b"HTTP/1.1 100 Continue\r\n\r\n",
                    );
                }
            }
        }

        if admit_incomplete_body
            && matches!(
                rusty_http_codec::message_consumed_len_with_limit(&buf, max_header_bytes),
                Err(rusty_http_codec::CodecError::Truncated)
                    | Err(rusty_http_codec::CodecError::ContentLengthMismatch)
            )
        {
            let mut decoder = rusty_http_codec::RequestDecoder::new();
            decoder.set_max_header_bytes(max_header_bytes);
            decoder.push(&buf);
            if matches!(decoder.head(), Ok(Some(_))) {
                break Ok(ReadRequest {
                    request: buf,
                    leftover: Vec::new(),
                });
            }
        }
        if let Some(chunk) = take_injected_http_owned_socket_data(rt, stream_id) {
            buf.extend_from_slice(&chunk);
            mark_http_owned_socket_activity(rt, stream_id);
            if buf.len() > MAX_REQUEST_BYTES {
                break Err(ReadRequestError::Other("request too large".to_string()));
            }
            if !buf.windows(4).any(|window| window == b"\r\n\r\n")
                && buf.len().saturating_sub(3) > rusty_http_codec::MAX_HEADER_SECTION_BYTES
            {
                break Err(ReadRequestError::HeaderOverflow(buf));
            }
            if completed_invalid_request_line(&buf) {
                break Ok(ReadRequest {
                    request: buf,
                    leftover: Vec::new(),
                });
            }
            continue;
        }
        let elapsed = start.elapsed();
        if elapsed >= overall {

            if !admit_incomplete_body
                && matches!(
                    rusty_http_codec::message_consumed_len_with_limit(&buf, max_header_bytes),
                    Err(rusty_http_codec::CodecError::Truncated)
                        | Err(rusty_http_codec::CodecError::ContentLengthMismatch)
                )
            {
                break Err(ReadRequestError::WouldBlock(buf));
            }
            break if buf.is_empty() {
                Ok(ReadRequest {
                    request: Vec::new(),
                    leftover: Vec::new(),
                })
            } else {

                Ok(ReadRequest {
                    request: buf,
                    leftover: Vec::new(),
                })
            };
        }
        if buf.is_empty() && elapsed >= idle {
            break Ok(ReadRequest {
                request: Vec::new(),
                leftover: Vec::new(),
            });
        }
        match rusty_sockets::stream_try_read(stream_id, 8192) {
            Ok(Some(chunk)) if chunk.is_empty() => {
                break if buf.is_empty() {
                    Ok(ReadRequest {
                        request: Vec::new(),
                        leftover: Vec::new(),
                    })
                } else {
                    Err(ReadRequestError::Eof(buf))
                }
            }
            Ok(Some(chunk)) => {
                buf.extend_from_slice(&chunk);
                mark_http_owned_socket_activity(rt, stream_id);
                if buf.len() > MAX_REQUEST_BYTES {
                    break Err(ReadRequestError::Other("request too large".to_string()));
                }

                if !buf.windows(4).any(|window| window == b"\r\n\r\n")
                    && buf.len().saturating_sub(3) > rusty_http_codec::MAX_HEADER_SECTION_BYTES
                {
                    break Err(ReadRequestError::HeaderOverflow(buf));
                }

                if completed_invalid_request_line(&buf) {
                    break Ok(ReadRequest {
                        request: buf,
                        leftover: Vec::new(),
                    });
                }
            }
            Ok(None) => break Err(ReadRequestError::WouldBlock(buf)),
            Err(e) => break Err(ReadRequestError::Other(format!("{e:?}"))),
        }
    };
    let _ = rusty_sockets::stream_set_nonblocking(stream_id, false);
    out
}

fn process_server_upgrade(
    rt: &mut Runtime,
    server: &ActiveHttpServer,
    parsed: &rusty_http_codec::ParsedRequest,
    request_bytes: &[u8],
    stream_id: u64,
    prebuilt_req: Option<ObjectRef>,
) -> Result<bool, RuntimeError> {
    let Some(head_start) = find_header_end(request_bytes) else {
        return Ok(false);
    };
    let req = match prebuilt_req {
        Some(req) => req,
        None => {
            let req =
                make_request_object(rt, parsed, visible_header_limit(rt, server.server_object));
            link_server_incoming_prototype(rt, req, server.server_object);
            req
        }
    };

    let socket = ACCEPTED_HTTP_SOCKETS
        .with(|sockets| sockets.borrow_mut().remove(&(rt.agent_id(), stream_id)))
        .unwrap_or_else(|| crate::net::make_socket(rt, stream_id, server.handler_realm));
    release_accepted_socket(rt, server.server_object, stream_id);
    clear_http_owned_socket_timeout(rt, stream_id);
    rt.set_engine_sentinel(socket, "__cruft_http_owned_socket", Value::Undefined);
    crate::net::register_existing_socket_for_poll(rt, socket, server.handler_realm)
        .map_err(RuntimeError::TypeError)?;

    rt.object_set(socket, "parser".into(), Value::Null);
    rt.object_set(req, "socket".into(), Value::Object(socket));
    rt.object_set(req, "connection".into(), Value::Object(socket));

    let has_framed_body = !parsed.body.is_empty()
        || parsed.headers.iter().any(|(name, _)| {
            name.eq_ignore_ascii_case("content-length")
                || name.eq_ignore_ascii_case("transfer-encoding")
        });
    let mut head_bytes = if has_framed_body {
        Vec::new()
    } else {
        request_bytes[head_start..].to_vec()
    };
    if let Some(trailing) = UPGRADE_TRAILING_BYTES.with(|slot| slot.borrow_mut().take()) {
        head_bytes.extend_from_slice(&trailing);
    }
    let head = http_buffer_from_bytes(rt, &head_bytes);
    let prior = rt.enter_realm(server.handler_realm);
    emit_named_event(
        rt,
        server.server_object,
        "upgrade",
        vec![Value::Object(req), Value::Object(socket), head],
    );
    if has_framed_body {

        if parsed.body.is_empty() {
            let mut decoder = rusty_http_codec::RequestDecoder::new();
            decoder.set_max_header_bytes(server_object_max_header_bytes(rt, server.server_object));
            decoder.push(request_bytes);
            if matches!(decoder.head(), Ok(Some(_))) {
                if let Ok(body) = decoder.read_body() {
                    let body = http_buffer_from_bytes(rt, &body);
                    rt.set_engine_sentinel(req, REQ_BODY_BUF_SLOT, body);
                }
            }
        }
        drive_request_body(rt, req)?;
    }
    rt.exit_realm(prior);
    WENT_ASYNC.with(|c| c.set(true));
    Ok(true)
}

fn process_server_connect(
    rt: &mut Runtime,
    server: &ActiveHttpServer,
    parsed: &rusty_http_codec::ParsedRequest,
    request_bytes: &[u8],
    stream_id: u64,
) -> Result<bool, RuntimeError> {
    let Some(head_start) = find_header_end(request_bytes) else {
        return Ok(false);
    };
    let req = make_request_object(rt, parsed, visible_header_limit(rt, server.server_object));
    link_server_incoming_prototype(rt, req, server.server_object);

    let socket = ACCEPTED_HTTP_SOCKETS
        .with(|sockets| sockets.borrow_mut().remove(&(rt.agent_id(), stream_id)))
        .unwrap_or_else(|| crate::net::make_socket(rt, stream_id, server.handler_realm));
    release_accepted_socket(rt, server.server_object, stream_id);
    clear_http_owned_socket_timeout(rt, stream_id);
    crate::net::register_existing_socket_for_poll(rt, socket, server.handler_realm)
        .map_err(RuntimeError::TypeError)?;

    rt.object_set(socket, "allowHalfOpen".into(), Value::Boolean(true));
    let on_end =
        crate::register::make_callable(rt, "http.server.connectSocketEnd", move |rt, _args| {
            rt.set_engine_sentinel(
                socket,
                "__cruft_http_connect_peer_ended",
                Value::Boolean(true),
            );
            Ok(Value::Undefined)
        });
    let once = rt.spec_get(&Value::Object(socket), "once")?;
    if rt.is_callable(&once) {
        rt.call_function(
            once,
            Value::Object(socket),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("end"))),
                Value::Object(on_end),
            ],
        )?;
    }
    rt.object_set(req, "socket".into(), Value::Object(socket));
    rt.object_set(req, "connection".into(), Value::Object(socket));
    let head = http_buffer_from_bytes(rt, &request_bytes[head_start..]);
    let prior = rt.enter_realm(server.handler_realm);
    emit_named_event(
        rt,
        server.server_object,
        "connect",
        vec![Value::Object(req), Value::Object(socket), head],
    );
    rt.exit_realm(prior);
    WENT_ASYNC.with(|c| c.set(true));
    Ok(true)
}

pub(crate) fn feed_tls_request_body(agent_id: AgentId, tls_conn_id: usize, bytes: &[u8]) -> bool {
    STREAMING_CONNS.with(|conns| {
        for conn in conns.borrow_mut().iter_mut() {
            if conn.agent_id == agent_id && conn.tls_conn_id == Some(tls_conn_id) {
                if let Some(decoder) = conn.request_decoder.as_mut() {
                    decoder.push(bytes);
                    return true;
                }
            }
        }
        false
    })
}

pub(crate) fn incomplete_body_decoder(buf: &[u8]) -> Option<rusty_http_codec::RequestDecoder> {
    incomplete_body_decoder_with_limit(buf, rusty_http_codec::MAX_HEADER_SECTION_BYTES)
}

pub(crate) fn incomplete_body_decoder_with_limit(
    buf: &[u8],
    max_header_bytes: usize,
) -> Option<rusty_http_codec::RequestDecoder> {
    let mut decoder = rusty_http_codec::RequestDecoder::new();
    decoder.set_max_header_bytes(max_header_bytes);
    decoder.push(buf);
    let head_admitted = matches!(decoder.head(), Ok(Some(_)));
    (head_admitted && !decoder.is_complete()).then_some(decoder)
}

pub(crate) fn request_complete(buf: &[u8]) -> bool {
    request_complete_with_limit(buf, rusty_http_codec::MAX_HEADER_SECTION_BYTES)
}

pub(crate) fn request_complete_with_limit(buf: &[u8], max_header_bytes: usize) -> bool {
    match rusty_http_codec::message_consumed_len_with_limit(buf, max_header_bytes) {
        Ok(n) => buf.len() >= n,
        Err(rusty_http_codec::CodecError::Truncated)
        | Err(rusty_http_codec::CodecError::ContentLengthMismatch) => false,
        Err(_) => true,
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|idx| idx + 4)
}

fn poll_io_inner(
    rt: &mut Runtime,
    listener_wait_ms_override: Option<u64>,
    sticky_active: bool,
) -> Result<bool, RuntimeError> {
    finish_draining_http_servers(rt)?;

    let expired_request_deadlines = expired_http_request_deadlines(rt);
    if !expired_request_deadlines.is_empty() {
        for (server_id, stream_id) in expired_request_deadlines {
            expire_http_request_deadline(rt, server_id, stream_id);
        }
        return Ok(true);
    }
    let now = Instant::now();
    let timed_out: Vec<(
        usize,
        ObjectRef,
        Option<rusty_js_runtime::interp::CompartmentContinuationPolicy>,
    )> = HTTP_OWNED_SOCKET_TIMEOUTS.with(|timeouts| {
        let mut timed_out = Vec::new();
        for timeout in timeouts.borrow_mut().values_mut() {
            if timeout.agent_id == rt.agent_id()
                && !timeout.fired
                && now.duration_since(timeout.last_activity).as_millis() as u64
                    >= timeout.timeout_ms
            {
                timeout.fired = true;
                timed_out.push((timeout.realm, timeout.socket, timeout.policy));
            }
        }
        timed_out
    });
    if !timed_out.is_empty() {
        for (realm, socket, policy) in timed_out {
            let prior = rt.enter_realm(realm);

            let prior_policy = rt.set_active_compartment_continuation_policy(None);
            let net_result = crate::net::net_emit_result(rt, socket, "timeout", Vec::new());
            if let Err(error) = net_result {
                rt.set_active_compartment_continuation_policy(prior_policy);
                rt.exit_realm(prior);
                return Err(error);
            }

            let owner = match rt.object_get(socket, "__cruft_http_server_timeout_owner") {
                Value::Object(server) => Some(server),
                _ => None,
            };
            let handled = match http_socket_on_timeout(rt, socket, owner) {
                Ok(handled) => handled,
                Err(error) => {
                    rt.set_active_compartment_continuation_policy(prior_policy);
                    rt.exit_realm(prior);
                    return Err(error);
                }
            };
            if !handled {
                let destroy = rt.object_get(socket, "destroy");
                if rt.is_callable(&destroy) {
                    let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
                }
            }
            rt.set_active_compartment_continuation_policy(prior_policy);
            rt.exit_realm(prior);
        }
        return Ok(true);
    }
    let agent_id = rt.agent_id();
    let ids: Vec<(usize, u64, bool)> = HTTP_SERVERS.with(|servers| {
        servers
            .borrow()
            .iter()
            .enumerate()
            .filter_map(|(idx, s)| {
                s.as_ref().and_then(|srv| {
                    if srv.agent_id == agent_id {
                        Some((idx, srv.listener_handle, srv.refed))
                    } else {
                        None
                    }
                })
            })
            .collect()
    });

    let streaming = drain_streaming_conns(rt)?;

    let parked_pending =
        PARKED_CONNS.with(|m| m.borrow().values().any(|(owner, _)| *owner == agent_id));

    let has_progress_liveness = ids.iter().any(|(_, h, refed)| *h != 0 && *refed) || parked_pending;
    let listener_wait_ms = listener_wait_ms_override.unwrap_or_else(|| {
        if streaming || crate::timer::has_pending(rt) || crate::fetch::has_pending_fetch(rt) {
            0
        } else {

            1
        }
    });

    loop {
        match rusty_sockets::readiness_poll(0) {
            Ok(Some(rusty_sockets::AsyncEvent::Readable {
                stream_id,
                timed_out,
            })) => {
                let owner = READINESS_OWNERS.with(|m| m.borrow_mut().remove(&stream_id));
                if let Some(ReadinessOwner::ServerParked {
                    agent_id: owner_agent_id,
                    server_id,
                }) = owner
                {
                    if owner_agent_id != agent_id {
                        PARKED_CONNS.with(|m| {
                            m.borrow_mut()
                                .insert(stream_id, (owner_agent_id, server_id))
                        });
                        READINESS_OWNERS.with(|m| {
                            m.borrow_mut().insert(
                                stream_id,
                                ReadinessOwner::ServerParked {
                                    agent_id: owner_agent_id,
                                    server_id,
                                },
                            )
                        });
                        continue;
                    }
                    PARKED_CONNS.with(|m| {
                        m.borrow_mut().remove(&stream_id);
                    });
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "http server keep-alive resume",
                        Vec::new(),
                        move |rt| {
                            resume_connection(rt, server_id, stream_id, timed_out);
                            Ok(())
                        },
                    );
                    return Ok(true);
                }
                if let Some(ReadinessOwner::AgentIdle {
                    agent_id: owner_agent_id,
                    agent,
                    socket,
                    pool_name,
                }) = owner
                {
                    if owner_agent_id != agent_id {
                        READINESS_OWNERS.with(|m| {
                            m.borrow_mut().insert(
                                stream_id,
                                ReadinessOwner::AgentIdle {
                                    agent_id: owner_agent_id,
                                    agent,
                                    socket,
                                    pool_name,
                                },
                            )
                        });
                        continue;
                    }
                    let free_projected = matches!(
                        rt.object_get(agent, "freeSockets"),
                        Value::Object(free) if matches!(rt.object_get(free, &pool_name), Value::Object(_))
                    );
                    if !free_projected {

                        let _ = rusty_sockets::stream_register_readable_with_waker(
                            stream_id,
                            1_000,
                            stream_readiness_wake(rt),
                        );
                        READINESS_OWNERS.with(|m| {
                            m.borrow_mut().insert(
                                stream_id,
                                ReadinessOwner::AgentIdle {
                                    agent_id: owner_agent_id,
                                    agent,
                                    socket,
                                    pool_name,
                                },
                            )
                        });
                        return Ok(true);
                    }
                    schedule_http_agent_idle_retirement(rt, agent, socket, pool_name, stream_id);
                    return Ok(true);
                }

                continue;
            }
            _ => break,
        }
    }
    for (server_id, listener_handle, _) in ids {

        if listener_handle == 0 {
            continue;
        }
        match rusty_sockets::listener_poll(listener_handle, listener_wait_ms) {
            Ok(Some(rusty_sockets::AsyncEvent::Connection { stream_id, .. })) => {
                if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
                    eprintln!("[http-server-accept] server_id={server_id} stream_id={stream_id}");
                }
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "http server request",
                    Vec::new(),
                    move |rt| {
                        if let Some(server) = get_server_for_runtime(rt, server_id) {
                            let socket = crate::net::make_http_owned_socket(
                                rt,
                                stream_id,
                                server.handler_realm,
                            );
                            ACCEPTED_HTTP_SOCKETS.with(|sockets| {
                                sockets
                                    .borrow_mut()
                                    .insert((rt.agent_id(), stream_id), socket);
                            });
                            retain_accepted_socket(rt, server.server_object, stream_id, socket);

                            register_method(rt, socket, "setEncoding", |rt, _args| {
                                Err(crate::node_stubs::node_code_error(
                                    rt,
                                    "Error",
                                    "ERR_HTTP_SOCKET_ENCODING",
                                    "Changing the socket encoding is not allowed per RFC7230 Section 3.",
                                ))
                            });
                            install_http_owned_socket_error_cutover(
                                rt,
                                server.server_object,
                                stream_id,
                                socket,
                            );

                            rt.set_engine_sentinel(
                                socket,
                                "__cruft_http_server_timeout_owner",
                                Value::Object(server.server_object),
                            );
                            if let Value::Number(timeout) =
                                rt.object_get(server.server_object, "timeout")
                            {
                                if timeout.is_finite() && timeout > 0.0 {
                                    set_http_owned_socket_timeout(
                                        rt,
                                        stream_id,
                                        socket,
                                        timeout as u64,
                                    );
                                }
                            }
                            let prior = rt.enter_realm(server.handler_realm);
                            emit_named_event(
                                rt,
                                server.server_object,
                                "connection",
                                vec![Value::Object(socket)],
                            );
                            rt.exit_realm(prior);
                            if !ACCEPTED_HTTP_SOCKETS.with(|sockets| {
                                sockets.borrow().contains_key(&(rt.agent_id(), stream_id))
                            }) {
                                return Ok(());
                            }
                            arm_http_header_deadline(rt, server_id, stream_id);
                            arm_http_request_deadline(rt, server_id, stream_id);
                        }
                        handle_connection(rt, server_id, stream_id);
                        Ok(())
                    },
                );
                return Ok(true);
            }
            Ok(Some(rusty_sockets::AsyncEvent::Closed)) => {
                let _ = remove_server_for_runtime(rt, server_id);
            }
            Ok(Some(rusty_sockets::AsyncEvent::Error(_))) => {
                let _ = remove_server_for_runtime(rt, server_id);
            }

            Ok(Some(rusty_sockets::AsyncEvent::Readable { .. })) => {}
            Ok(None) => {}

            Err(rusty_sockets::SocketError::NotFound) => {
                let _ = remove_server_for_runtime(rt, server_id);
            }
            Err(e) => return Err(RuntimeError::TypeError(format!("http poll_io: {e:?}"))),
        }
    }
    Ok(sticky_active && has_progress_liveness)
}

pub fn poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    poll_io_inner(rt, None, true)
}

pub fn poll_io_nonsticky(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    poll_io_inner(rt, Some(0), false)
}

fn handle_connection(rt: &mut Runtime, server_id: usize, stream_id: u64) {
    if get_server_for_runtime(rt, server_id).is_none() {
        close_accepted_http_stream(rt, stream_id);
        return;
    }

    let _ = crate::net::remove_socket_by_stream(rt, stream_id);

    serve_connection(rt, server_id, stream_id, Vec::new(), true);
}

fn resume_connection(rt: &mut Runtime, server_id: usize, stream_id: u64, timed_out: bool) {
    if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
        eprintln!("[http-server-resume] stream_id={stream_id} timed_out={timed_out}");
    }
    if get_server_for_runtime(rt, server_id).is_none() {
        close_accepted_http_stream(rt, stream_id);
        return;
    }
    if (timed_out && has_pending_http_header_deadline(rt, stream_id))
        || http_header_deadline_expired(rt, server_id, stream_id)
    {
        expire_http_header_deadline(rt, server_id, stream_id);
        return;
    }
    if timed_out && has_pending_http_request_deadline(rt, stream_id) {
        expire_http_request_deadline(rt, server_id, stream_id);
        return;
    }
    if timed_out {
        close_accepted_http_stream(rt, stream_id);
        return;
    }
    if !timed_out && !has_pending_http_header_deadline(rt, stream_id) {
        arm_http_header_deadline(rt, server_id, stream_id);
    }
    if !timed_out && !has_pending_http_request_deadline(rt, stream_id) {
        arm_http_request_deadline(rt, server_id, stream_id);
    }
    serve_connection(
        rt,
        server_id,
        stream_id,
        take_pending_http_head(stream_id),
        false,
    );
}

fn park_client_error_connection(rt: &mut Runtime, server_id: usize, stream_id: u64) {
    if rusty_sockets::stream_register_readable_indefinitely_with_waker(
        stream_id,
        stream_readiness_wake(rt),
    )
    .is_ok()
    {
        PARKED_CONNS.with(|connections| {
            connections
                .borrow_mut()
                .insert(stream_id, (rt.agent_id(), server_id));
        });
        READINESS_OWNERS.with(|owners| {
            owners.borrow_mut().insert(
                stream_id,
                ReadinessOwner::ServerParked {
                    agent_id: rt.agent_id(),
                    server_id,
                },
            );
        });
        WENT_ASYNC.with(|handoff| handoff.set(true));
    }
}

fn serve_connection(
    rt: &mut Runtime,
    server_id: usize,
    stream_id: u64,
    mut pending: Vec<u8>,
    first_dispatch: bool,
) {

    if first_dispatch && pending.is_empty() {
        arm_http_keepalive_timeout(rt, server_id, stream_id);
        if rusty_sockets::stream_register_readable_indefinitely_with_waker(
            stream_id,
            stream_readiness_wake(rt),
        )
        .is_ok()
        {
            PARKED_CONNS.with(|connections| {
                connections
                    .borrow_mut()
                    .insert(stream_id, (rt.agent_id(), server_id));
            });
            READINESS_OWNERS.with(|owners| {
                owners.borrow_mut().insert(
                    stream_id,
                    ReadinessOwner::ServerParked {
                        agent_id: rt.agent_id(),
                        server_id,
                    },
                );
            });
            WENT_ASYNC.with(|handoff| handoff.set(true));
            return;
        }
    }
    loop {

        let idle = if first_dispatch && pending.is_empty() {
            Duration::ZERO
        } else {
            Duration::from_millis(50)
        };
        let max_header_bytes = server_max_header_bytes(rt, server_id);

        let admit_incomplete_body = get_server_for_runtime(rt, server_id)
            .map(|server| {
                !rt.is_callable(&rt.object_get(server.server_object, CRUFT_FETCH_HANDLER_SLOT))
            })
            .unwrap_or(true);
        let bytes = match read_request(
            rt,
            stream_id,
            idle,
            pending,
            max_header_bytes,
            admit_incomplete_body,
        ) {
            Err(ReadRequestError::WouldBlock(partial)) => {
                let wait_ms = if partial.is_empty() {

                    clear_http_header_deadline(rt, stream_id);
                    clear_http_request_deadline(rt, stream_id);

                    arm_http_keepalive_timeout(rt, server_id, stream_id);
                    0
                } else {
                    retain_pending_http_head(stream_id, partial);
                    http_request_admission_wait_ms(rt, server_id, stream_id)
                };
                let parked = if wait_ms == 0 {
                    rusty_sockets::stream_register_readable_indefinitely_with_waker(
                        stream_id,
                        stream_readiness_wake(rt),
                    )
                } else {
                    rusty_sockets::stream_register_readable_with_waker(
                        stream_id,
                        wait_ms,
                        stream_readiness_wake(rt),
                    )
                };
                if parked.is_ok() {
                    PARKED_CONNS.with(|connections| {
                        connections
                            .borrow_mut()
                            .insert(stream_id, (rt.agent_id(), server_id));
                    });
                    READINESS_OWNERS.with(|owners| {
                        owners.borrow_mut().insert(
                            stream_id,
                            ReadinessOwner::ServerParked {
                                agent_id: rt.agent_id(),
                                server_id,
                            },
                        );
                    });
                    return;
                }
                break;
            }
            Ok(ReadRequest { request, leftover }) if !request.is_empty() => {
                if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
                    eprintln!(
                        "[http-server-request] stream_id={stream_id} bytes={}",
                        request.len()
                    );
                }
                if (has_pending_http_header_deadline(rt, stream_id)
                    || has_pending_http_request_deadline(rt, stream_id))
                    && !request.windows(4).any(|window| window == b"\r\n\r\n")
                    && !completed_invalid_request_line(&request)
                {
                    retain_pending_http_head(stream_id, request);
                    let park_timeout_ms = http_request_admission_wait_ms(rt, server_id, stream_id);
                    if rusty_sockets::stream_register_readable_with_waker(
                        stream_id,
                        park_timeout_ms,
                        stream_readiness_wake(rt),
                    )
                    .is_ok()
                    {
                        PARKED_CONNS
                            .with(|m| m.borrow_mut().insert(stream_id, (rt.agent_id(), server_id)));
                        READINESS_OWNERS.with(|m| {
                            m.borrow_mut().insert(
                                stream_id,
                                ReadinessOwner::ServerParked {
                                    agent_id: rt.agent_id(),
                                    server_id,
                                },
                            )
                        });
                        return;
                    }
                    break;
                }
                pending = leftover;

                while pending.starts_with(b"\r\n") {
                    pending.drain(..2);
                }
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    clear_http_header_deadline(rt, stream_id);
                }
                request
            }
            Ok(_) if first_dispatch => {
                let park_timeout_ms = http_request_admission_wait_ms(rt, server_id, stream_id);
                if rusty_sockets::stream_register_readable_with_waker(
                    stream_id,
                    park_timeout_ms,
                    stream_readiness_wake(rt),
                )
                .is_ok()
                {
                    PARKED_CONNS.with(|m| {
                        m.borrow_mut().insert(stream_id, (rt.agent_id(), server_id));
                    });
                    READINESS_OWNERS.with(|m| {
                        m.borrow_mut().insert(
                            stream_id,
                            ReadinessOwner::ServerParked {
                                agent_id: rt.agent_id(),
                                server_id,
                            },
                        )
                    });
                    return;
                }
                break;
            }
            Ok(_) => {
                if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
                    eprintln!("[http-server-empty-read-close] stream_id={stream_id}");
                }
                break;
            }
            Err(ReadRequestError::Other(e))
                if e.contains("request too large")
                    || e.contains("decoded body exceeds")
                    || e.contains("chunk extension exceeds") =>
            {
                let response = parser_limit_response();
                let _ = rusty_sockets::stream_write_all(stream_id, &response);
                break;
            }
            Err(ReadRequestError::HeaderOverflow(raw_packet)) => {
                if let Some(socket) = ACCEPTED_HTTP_SOCKETS
                    .with(|sockets| sockets.borrow().get(&(rt.agent_id(), stream_id)).copied())
                {
                    let error = header_overflow_parse_error(rt, &raw_packet);
                    if let Some(server) = get_server_for_runtime(rt, server_id) {
                        if has_named_event_listener(rt, server.server_object, "clientError") {
                            let prior = rt.enter_realm(server.handler_realm);
                            emit_named_event(
                                rt,
                                server.server_object,
                                "clientError",
                                vec![error, Value::Object(socket)],
                            );
                            rt.exit_realm(prior);
                            break;
                        }
                    }
                    crate::net::net_emit(rt, socket, "error", vec![error]);
                }
                let response = parser_header_overflow_response();
                let _ = rusty_sockets::stream_write_all(stream_id, &response);
                break;
            }
            Err(ReadRequestError::Eof(raw_packet)) => {
                if let Some(socket) = ACCEPTED_HTTP_SOCKETS
                    .with(|sockets| sockets.borrow().get(&(rt.agent_id(), stream_id)).copied())
                {
                    let error = invalid_eof_state_parse_error(rt, &raw_packet);
                    if let Some(server) = get_server_for_runtime(rt, server_id) {
                        if has_named_event_listener(rt, server.server_object, "clientError") {
                            let prior = rt.enter_realm(server.handler_realm);
                            emit_named_event(
                                rt,
                                server.server_object,
                                "clientError",
                                vec![error, Value::Object(socket)],
                            );
                            rt.exit_realm(prior);
                            break;
                        }
                    }
                    crate::net::net_emit(rt, socket, "error", vec![error]);
                }
                let _ = rusty_sockets::stream_write_all(
                    stream_id,
                    b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n",
                );
                break;
            }
            Err(ReadRequestError::Other(_)) => break,
        };

        let allow_async_handoff = pending.is_empty();

        let request_decoder = {
            let mut decoder = rusty_http_codec::RequestDecoder::new();
            decoder.set_max_header_bytes(max_header_bytes);
            decoder.push(&bytes);
            let head_admitted = matches!(decoder.head(), Ok(Some(_)));

            let complete =
                rusty_http_codec::message_consumed_len_with_limit(&bytes, max_header_bytes).is_ok();
            (head_admitted && !complete).then_some(decoder)
        };
        if request_decoder.is_none() {

            clear_http_request_deadline(rt, stream_id);
        }

        UPGRADE_TRAILING_BYTES.with(|slot| *slot.borrow_mut() = Some(pending.clone()));
        if let Some(server) = get_server_for_runtime(rt, server_id) {
            let socket = ACCEPTED_HTTP_SOCKETS
                .with(|sockets| sockets.borrow().get(&(rt.agent_id(), stream_id)).copied());
            if let Some(socket) = socket {
                let timeout = match rt.object_get(server.server_object, "timeout") {
                    Value::Number(ms) if ms.is_finite() && ms > 0.0 => ms as u64,
                    _ => 0,
                };
                set_http_owned_socket_timeout(rt, stream_id, socket, timeout);
            }
        }

        HTTP_REQUEST_DISPATCH.with(|dispatch| {
            dispatch.borrow_mut().insert((rt.agent_id(), stream_id));
        });
        let (response, keep_alive) = process_request_bytes(
            rt,
            server_id,
            &bytes,
            Some(stream_id),
            None,
            None,
            allow_async_handoff,
            request_decoder,
        );
        HTTP_REQUEST_DISPATCH.with(|dispatch| {
            dispatch.borrow_mut().remove(&(rt.agent_id(), stream_id));
        });
        if UPGRADE_TRAILING_BYTES
            .with(|slot| slot.borrow_mut().take())
            .is_none()
        {

            pending.clear();
        }
        if take_async_response_handoff() {

            return;
        }

        let _ = crate::net::remove_socket_by_stream(rt, stream_id);
        if rusty_sockets::stream_write_all(stream_id, &response).is_err() {
            break;
        }
        mark_http_owned_socket_activity(rt, stream_id);

        if let Some(socket) = ACCEPTED_HTTP_SOCKETS
            .with(|sockets| sockets.borrow().get(&(rt.agent_id(), stream_id)).copied())
        {
            if let Value::Object(parser) = rt.object_get(socket, "parser") {
                if !matches!(
                    rt.object_get(parser, "__cruft_http_parser_freed"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(
                        parser,
                        "__cruft_http_parser_freed",
                        Value::Boolean(true),
                    );
                    let free = rt.object_get(parser, "free");
                    if rt.is_callable(&free) {
                        let _ = rt.call_function(free, Value::Object(parser), Vec::new());
                    }
                }
            }
        }

        if get_server_for_runtime(rt, server_id).is_none() {
            break;
        }
        if !keep_alive {

            let _ = rusty_sockets::stream_shutdown_write(stream_id);
            break;
        }

        if pending.is_empty() {
            arm_http_keepalive_timeout(rt, server_id, stream_id);

            let parked = rusty_sockets::stream_register_readable_indefinitely_with_waker(
                stream_id,
                stream_readiness_wake(rt),
            );
            if parked.is_ok() {
                PARKED_CONNS.with(|m| m.borrow_mut().insert(stream_id, (rt.agent_id(), server_id)));
                READINESS_OWNERS.with(|m| {
                    m.borrow_mut().insert(
                        stream_id,
                        ReadinessOwner::ServerParked {
                            agent_id: rt.agent_id(),
                            server_id,
                        },
                    )
                });
                return;
            }

            break;
        }

        arm_http_header_deadline(rt, server_id, stream_id);
        arm_http_request_deadline(rt, server_id, stream_id);
    }
    clear_http_owned_socket_timeout(rt, stream_id);
    clear_http_header_deadline(rt, stream_id);
    clear_http_request_deadline(rt, stream_id);
    close_accepted_http_stream(rt, stream_id);
    if let Some(server) = get_server_for_runtime(rt, server_id) {
        release_accepted_socket(rt, server.server_object, stream_id);
    }
}

fn request_ended_normally(rt: &Runtime, request: ObjectRef) -> bool {
    matches!(
        rt.object_get(request, "readableEnded"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(request, "_readableState"),
        Value::Object(state) if matches!(rt.object_get(state, "ended"), Value::Boolean(true))
    )
}

fn request_aborted_before_end(rt: &Runtime, request: ObjectRef) -> bool {
    matches!(rt.object_get(request, "destroyed"), Value::Boolean(true))
        && !request_ended_normally(rt, request)
        && !matches!(
            rt.object_get(request, "__cruft_server_destroy_allows_response"),
            Value::Boolean(true)
        )
}

fn request_destroyed_without_response(
    rt: &Runtime,
    request: ObjectRef,
    response: ObjectRef,
) -> bool {
    matches!(rt.object_get(request, "aborted"), Value::Boolean(true))
        && !matches!(
            rt.object_get(response, "__cruft_http_ended"),
            Value::Boolean(true)
        )
}

pub(crate) fn process_request_bytes(
    rt: &mut Runtime,
    server_id: usize,
    request_bytes: &[u8],

    stream_id: Option<u64>,
    tls_conn_id: Option<usize>,

    tls_socket: Option<ObjectRef>,
    allow_async_handoff: bool,
    mut request_decoder: Option<rusty_http_codec::RequestDecoder>,
) -> (Vec<u8>, bool) {
    let Some(server) = get_server_for_runtime(rt, server_id) else {
        return (
            rusty_http_codec::serialize_response(
                500,
                "Internal Server Error",
                &[("connection".into(), "close".into())],
                b"",
            ),
            false,
        );
    };
    let parsed_request = if let Some(decoder) = request_decoder.as_mut() {
        decoder
            .head()
            .map_err(|e| e.to_string())
            .and_then(|head| {
                head.cloned()
                    .ok_or_else(|| "incomplete request head".to_string())
            })
            .map(|head| rusty_http_codec::ParsedRequest {
                method: head.method,
                target: head.target,
                version: head.version,
                headers: head.headers,
                body: Vec::new(),
                trailers: Vec::new(),
            })
    } else {
        rusty_http_codec::parse_request_with_limit(
            request_bytes,
            server_max_header_bytes(rt, server_id),
        )
        .map_err(|e| e.to_string())
    };
    match parsed_request {
        Ok(parsed) => {
            let strict_headers = !matches!(
                rt.object_get(server.server_object, HEADER_VALIDATION_SLOT),
                Value::String(mode) if matches!(mode.as_str(), "relaxed" | "insecure")
            );
            if strict_headers && headers_have_strictly_invalid_value(&parsed.headers) {

                let socket = tls_socket
                    .or_else(|| {
                        stream_id.and_then(|id| {
                            ACCEPTED_HTTP_SOCKETS
                                .with(|sockets| sockets.borrow().get(&(rt.agent_id(), id)).copied())
                        })
                    })
                    .or_else(|| {
                        match rt.object_get(server.server_object, EXTERNAL_CONNECTION_SOCKET_SLOT) {
                            Value::Object(stream) => Some(stream),
                            _ => None,
                        }
                    });
                if let (Some(socket), true) = (
                    socket,
                    has_named_event_listener(rt, server.server_object, "clientError"),
                ) {
                    if let Some(error) =
                        client_response_parse_error(rt, "invalid header value char")
                    {
                        let prior = rt.enter_realm(server.handler_realm);
                        emit_named_event(
                            rt,
                            server.server_object,
                            "clientError",
                            vec![error, Value::Object(socket)],
                        );
                        rt.exit_realm(prior);
                        if let Some(id) = stream_id {
                            park_client_error_connection(rt, server_id, id);
                        }
                        return (Vec::new(), false);
                    }
                }
                return (
                    b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n".to_vec(),
                    false,
                );
            }

            let is_upgrade_or_connect = parsed.method.eq_ignore_ascii_case("CONNECT")
                || (parsed
                    .headers
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("upgrade"))
                    && parsed.headers.iter().any(|(name, value)| {
                        name.eq_ignore_ascii_case("connection")
                            && value
                                .split(',')
                                .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
                    }));
            if parsed.version.eq_ignore_ascii_case("HTTP/1.1")
                && !is_upgrade_or_connect
                && !parsed
                    .headers
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("host"))
                && !matches!(
                    rt.object_get(server.server_object, SERVER_REQUIRE_HOST_SLOT),
                    Value::Boolean(false)
                )
            {
                return (
                    b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n".to_vec(),
                    false,
                );
            }

            let max_requests = match rt.object_get(server.server_object, "maxRequestsPerSocket") {
                Value::Number(n) if n.is_finite() && n >= 1.0 => n as u64,
                _ => 0,
            };
            let mut at_request_limit = false;
            if max_requests > 0 {
                let connection = stream_id
                    .and_then(|id| {
                        ACCEPTED_HTTP_SOCKETS
                            .with(|sockets| sockets.borrow().get(&(rt.agent_id(), id)).copied())
                    })
                    .or(tls_socket);
                if let Some(connection) = connection {
                    let count = match rt.object_get(connection, CONNECTION_REQUEST_COUNT_SLOT) {
                        Value::Number(n) => n as u64 + 1,
                        _ => 1,
                    };
                    rt.set_engine_sentinel(
                        connection,
                        CONNECTION_REQUEST_COUNT_SLOT,
                        Value::Number(count as f64),
                    );
                    if count > max_requests {
                        let req = make_request_object(
                            rt,
                            &parsed,
                            visible_header_limit(rt, server.server_object),
                        );
                        link_server_incoming_prototype(rt, req, server.server_object);
                        let prior = rt.enter_realm(server.handler_realm);
                        emit_named_event(
                            rt,
                            server.server_object,
                            "dropRequest",
                            vec![Value::Object(req), Value::Object(connection)],
                        );
                        rt.exit_realm(prior);
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        return (
                            format!(
                                "HTTP/1.1 503 Service Unavailable\r\nDate: {}\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
                                format_http_date(now)
                            )
                            .into_bytes(),
                            false,
                        );
                    }
                    at_request_limit = count == max_requests;
                }
            }
            let keep = request_keep_alive(&parsed);

            let pure = rt.object_get(server.server_object, CRUFT_FETCH_HANDLER_SLOT);
            if rt.is_callable(&pure) {
                return process_request_pure(rt, &server, &parsed, pure, keep, stream_id);
            }
            if parsed.method.eq_ignore_ascii_case("CONNECT") {
                if let Some(sid) = stream_id {
                    match process_server_connect(rt, &server, &parsed, request_bytes, sid) {
                        Ok(true) => return (Vec::new(), true),
                        Ok(false) => {}
                        Err(_) => {
                            return (
                                rusty_http_codec::serialize_response(
                                    500,
                                    "Internal Server Error",
                                    &[("connection".into(), "close".into())],
                                    b"",
                                ),
                                false,
                            )
                        }
                    }
                }
            }

            let mut upgrade_req: Option<ObjectRef> = None;
            let upgrade_decision = if request_is_upgrade(&parsed) {
                match rt.object_get(server.server_object, SERVER_SHOULD_UPGRADE_SLOT) {
                    callback if rt.is_callable(&callback) => {
                        let req = make_request_object(
                            rt,
                            &parsed,
                            visible_header_limit(rt, server.server_object),
                        );
                        link_server_incoming_prototype(rt, req, server.server_object);
                        upgrade_req = Some(req);
                        let prior = rt.enter_realm(server.handler_realm);
                        let decided = rt.call_function(
                            callback,
                            Value::Object(server.server_object),
                            vec![Value::Object(req)],
                        );
                        rt.exit_realm(prior);
                        match decided {
                            Ok(value) => Some(rusty_js_runtime::abstract_ops::to_boolean(&value)),
                            Err(err) => {
                                report_listener_exception(rt, err);
                                return (Vec::new(), false);
                            }
                        }
                    }
                    _ => Some(has_named_event_listener(
                        rt,
                        server.server_object,
                        "upgrade",
                    )),
                }
            } else {
                None
            };
            if upgrade_decision == Some(true)
                && !has_named_event_listener(rt, server.server_object, "upgrade")
            {
                return (Vec::new(), false);
            }
            if upgrade_decision == Some(true) {
                if let Some(sid) = stream_id {
                    match process_server_upgrade(
                        rt,
                        &server,
                        &parsed,
                        request_bytes,
                        sid,
                        upgrade_req,
                    ) {
                        Ok(true) => return (Vec::new(), true),
                        Ok(false) => {}
                        Err(_) => {
                            return (
                                rusty_http_codec::serialize_response(
                                    500,
                                    "Internal Server Error",
                                    &[("connection".into(), "close".into())],
                                    b"",
                                ),
                                false,
                            )
                        }
                    }
                }
            }
            let req =
                make_request_object(rt, &parsed, visible_header_limit(rt, server.server_object));
            link_server_incoming_prototype(rt, req, server.server_object);
            optimize_empty_server_request(rt, server.server_object, req, &parsed);
            if request_decoder.is_some() {
                rt.set_engine_sentinel(req, REQ_BODY_INCREMENTAL_SLOT, Value::Boolean(true));
            }
            let res = make_response_object(rt);
            if max_requests > 0 {
                rt.set_engine_sentinel(
                    res,
                    RES_MAX_REQUESTS_SLOT,
                    Value::Number(max_requests as f64),
                );
            }

            if at_request_limit {
                rt.set_engine_sentinel(res, RES_LIMIT_CLOSE_SLOT, Value::Boolean(true));
            }
            link_server_response_prototype(rt, res, server.server_object);
            let hwm = match rt.object_get(server.server_object, SERVER_HIGH_WATER_MARK_SLOT) {
                Value::Number(hwm) => hwm,
                _ => 64.0 * 1024.0,
            };
            if let Value::Object(state) = rt.object_get(req, "_readableState") {
                rt.object_set(state, "highWaterMark".into(), Value::Number(hwm));
            }
            rt.object_set(req, "readableHighWaterMark".into(), Value::Number(hwm));
            rt.object_set(res, "writableHighWaterMark".into(), Value::Number(hwm));
            if let Value::Symbol(symbol) = internal_http_outgoing_high_water_mark_symbol(rt) {
                rt.obj_mut(res).dict_mut().insert(
                    PropertyKey::Symbol(symbol),
                    PropertyDescriptor {
                        value: Value::Number(hwm),
                        writable: true,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
            }
            let validation = rt.object_get(server.server_object, HEADER_VALIDATION_SLOT);
            rt.set_engine_sentinel(res, HEADER_VALIDATION_SLOT, validation);
            rt.set_engine_sentinel(res, SERVER_RESPONSE_REQUEST_SLOT, Value::Object(req));
            rt.set_engine_sentinel(
                res,
                "__cruft_http_response_server",
                Value::Object(server.server_object),
            );
            rt.set_engine_sentinel(req, SERVER_REQUEST_RESPONSE_SLOT, Value::Object(res));

            rt.object_set(res, "req".into(), Value::Object(req));

            if stream_id.is_some() || tls_socket.is_some() {
                let socket = tls_socket.unwrap_or_else(|| {
                    let stream_id = stream_id.expect("plaintext socket requires stream id");
                    ACCEPTED_HTTP_SOCKETS
                        .with(|sockets| sockets.borrow().get(&(rt.agent_id(), stream_id)).copied())
                        .unwrap_or_else(|| {
                            crate::net::make_socket(rt, stream_id, server.handler_realm)
                        })
                });
                rt.object_set(req, "socket".into(), Value::Object(socket));
                rt.object_set(req, "connection".into(), Value::Object(socket));
                rt.object_set(res, "socket".into(), Value::Object(socket));
                rt.object_set(res, "connection".into(), Value::Object(socket));

                let current_unfinished = match rt.object_get(socket, "_httpMessage") {
                    Value::Object(prior) => {
                        !matches!(rt.object_get(prior, "writableEnded"), Value::Boolean(true))
                            && !matches!(
                                rt.object_get(prior, "__cruft_http_ended"),
                                Value::Boolean(true)
                            )
                    }
                    _ => false,
                };
                if !current_unfinished {
                    rt.object_set(socket, "_httpMessage".into(), Value::Object(res));
                    rt.set_engine_sentinel(socket, SOCKET_INCOMING_SLOT, Value::Object(req));
                }
                if !matches!(rt.object_get(socket, "parser"), Value::Object(_)) {
                    let parser = new_object(rt);
                    let parser_socket = socket;
                    register_method(rt, parser, "close", move |rt, _args| {
                        let destroy = rt.object_get(parser_socket, "destroy");
                        if rt.is_callable(&destroy) {
                            let _ =
                                rt.call_function(destroy, Value::Object(parser_socket), Vec::new());
                        }
                        Ok(rt.current_this())
                    });
                    register_method(rt, parser, "free", |rt, _args| Ok(rt.current_this()));
                    rt.object_set(socket, "parser".into(), Value::Object(parser));
                }
            }

            if let Some(sid) = stream_id {
                rt.set_engine_sentinel(res, STREAM_ID_SLOT, Value::Number(sid as f64));
                rt.set_engine_sentinel(res, ASYNC_KEEP_ALIVE_SLOT, Value::Boolean(keep));
                rt.set_engine_sentinel(
                    res,
                    ASYNC_HTTP_OWNED_WRITE_SLOT,
                    Value::Boolean(allow_async_handoff),
                );
            }
            if let Some(id) = tls_conn_id {
                rt.set_engine_sentinel(res, TLS_RESPONSE_CONN_SLOT, Value::Number(id as f64));
                rt.set_engine_sentinel(res, ASYNC_KEEP_ALIVE_SLOT, Value::Boolean(keep));
            }
            let prior = rt.enter_realm(server.handler_realm);

            let check_expectation = parsed.headers.iter().any(|(name, value)| {
                name.eq_ignore_ascii_case("expect") && !value.eq_ignore_ascii_case("100-continue")
            });
            let mut call_result = if check_expectation {
                if has_named_event_listener(rt, server.server_object, "checkExpectation") {
                    emit_named_event(
                        rt,
                        server.server_object,
                        "checkExpectation",
                        vec![Value::Object(req), Value::Object(res)],
                    );
                } else {
                    rt.object_set(res, "statusCode".into(), Value::Number(417.0));
                    let end = rt.object_get(res, "end");
                    if rt.is_callable(&end) {
                        let _ = rt.call_function(end, Value::Object(res), Vec::new());
                    }
                }
                Ok(())
            } else {
                dispatch_request(rt, server.server_object, req, res).and_then(|listener_results| {
                    drive_request_body(rt, req)?;

                    drop(listener_results);
                    Ok(())
                })
            };

            if call_result.is_ok()
                && matches!(rt.object_get(res, STREAM_HDR_SENT), Value::Boolean(true))
                && !matches!(
                    rt.object_get(res, "__cruft_http_ended"),
                    Value::Boolean(true)
                )
                && (stream_id.is_some() || tls_conn_id.is_some())
                && allow_async_handoff
            {

                register_streaming_conn(
                    rt,
                    Some(server_id),
                    stream_id,
                    tls_conn_id,
                    keep,
                    req,
                    res,
                    request_decoder.take(),
                );
            } else if call_result.is_ok() && !request_aborted_before_end(rt, req) {
                let mut ticks = 0u32;
                loop {
                    let ended = matches!(
                        rt.object_get(res, "__cruft_http_ended"),
                        Value::Boolean(true)
                    );
                    if ended {
                        break;
                    }
                    match rusty_js_runtime::job_queue::pump_one_tick(rt) {
                        Ok(true) => {}
                        Ok(false) => {

                            let napi = rusty_js_runtime::napi::drain_main_inbox(rt) > 0;
                            let due = crate::timer::drain_due_pairs_for_runtime(rt);
                            if !due.is_empty() {
                                for (id, cb, args, repeat, async_context, async_resource, _) in due
                                {
                                    let roots = crate::timer::roots_for_callback_with_resource(
                                        &cb,
                                        &args,
                                        async_resource,
                                    );
                                    rt.enqueue_host_phase_rooted_with_async_context(
                                        HostEnqueuePhase::TimerCallbackMacrotask,
                                        "timer callback",
                                        roots,
                                        async_context,
                                        move |rt| {
                                            if let Some(resource) = async_resource {
                                                let _ = crate::node_stubs::async_hooks_call_with_global_resource_and_microtasks(
                                                    rt,
                                                    resource,
                                                    cb,
                                                    Value::Undefined,
                                                    args,
                                                );
                                            } else {
                                                crate::host_callback::deliver_user_callback(
                                                    rt,
                                                    cb,
                                                    Value::Undefined,
                                                    args,
                                                    None,
                                                )?;
                                            }
                                            if repeat {
                                                crate::timer::rearm_admitted_repeat(rt, id);
                                            }
                                            if !repeat {
                                                if let Some(resource) = async_resource {
                                                crate::node_stubs::async_hooks_emit_destroy_for_global(
                                                    rt,
                                                    Value::Object(resource),
                                                )?;
                                                }
                                            }
                                            Ok(())
                                        },
                                    );
                                    if !repeat {
                                        crate::timer::release_roots(rt, id);
                                    }
                                }
                                continue;
                            }
                            if napi {
                                continue;
                            }

                            if (stream_id.is_some() || tls_conn_id.is_some()) && allow_async_handoff
                            {
                                if matches!(
                                    rt.object_get(res, STREAM_HDR_SENT),
                                    Value::Boolean(true)
                                ) {
                                    register_streaming_conn(
                                        rt,
                                        Some(server_id),
                                        stream_id,
                                        tls_conn_id,
                                        keep,
                                        req,
                                        res,
                                        request_decoder.take(),
                                    );
                                    break;
                                }
                                register_buffered_async_conn(
                                    rt,
                                    Some(server_id),
                                    stream_id,
                                    tls_conn_id,
                                    req,
                                    res,
                                    keep,
                                    request_decoder.take(),
                                );
                                break;
                            }
                            if crate::timer::has_pending(rt) {

                                let wait = crate::timer::next_due_ms(rt).unwrap_or(1).clamp(1, 25);
                                std::thread::sleep(std::time::Duration::from_millis(wait));
                                continue;
                            }
                            break;
                        }
                        Err(e) => {
                            call_result = Err(e);
                            break;
                        }
                    }
                    if request_destroyed_without_response(rt, req, res) {
                        break;
                    }
                    ticks += 1;
                    if ticks > 500_000 {
                        break;
                    }
                }
            }
            rt.exit_realm(prior);
            let defer_to_buffered_successor = !allow_async_handoff
                && call_result.is_ok()
                && !matches!(
                    rt.object_get(res, "__cruft_http_ended"),
                    Value::Boolean(true)
                )
                && !request_aborted_before_end(rt, req)
                && !matches!(rt.object_get(res, "destroyed"), Value::Boolean(true));
            if let Err(err) = &call_result {

                report_listener_exception(rt, err.clone());
                (Vec::new(), false)
            } else if matches!(
                rt.object_get(res, "__cruft_http_ended"),
                Value::Boolean(true)
            ) && matches!(rt.object_get(res, STREAM_HDR_SENT), Value::Boolean(true))
                && stream_id.is_some()
                && allow_async_handoff
            {

                register_streaming_conn(
                    rt,
                    Some(server_id),
                    stream_id,
                    None,
                    keep,
                    req,
                    res,
                    request_decoder.take(),
                );
                (Vec::new(), keep)
            } else if matches!(
                rt.object_get(res, "__cruft_http_ended"),
                Value::Boolean(true)
            ) {

                let resp = response_to_wire(rt, res, keep).unwrap_or_else(|_| {
                    rusty_http_codec::serialize_response(
                        500,
                        "Internal Server Error",
                        &[("connection".into(), "close".into())],
                        b"",
                    )
                });

                let limit_close = matches!(
                    rt.object_get(res, RES_LIMIT_CLOSE_SLOT),
                    Value::Boolean(true)
                );
                let keep = keep
                    && (limit_close || !response_says_close(&resp))
                    && !response_requires_close_delimited_framing(rt, res);
                (resp, keep)
            } else if request_aborted_before_end(rt, req)
                || request_destroyed_without_response(rt, req, res)
            {

                (Vec::new(), false)
            } else if matches!(rt.object_get(res, "destroyed"), Value::Boolean(true)) {

                (Vec::new(), false)
            } else if defer_to_buffered_successor {

                (Vec::new(), true)
            } else if matches!(rt.object_get(res, STREAM_HDR_SENT), Value::Boolean(true))
                || WENT_ASYNC.with(|c| c.get())
            {

                (Vec::new(), keep)
            } else {
                let resp = response_to_wire(rt, res, keep).unwrap_or_else(|_| {
                    rusty_http_codec::serialize_response(
                        500,
                        "Internal Server Error",
                        &[("connection".into(), "close".into())],
                        b"",
                    )
                });

                let limit_close = matches!(
                    rt.object_get(res, RES_LIMIT_CLOSE_SLOT),
                    Value::Boolean(true)
                );
                let keep = keep
                    && (limit_close || !response_says_close(&resp))
                    && !response_requires_close_delimited_framing(rt, res);
                (resp, keep)
            }
        }
        Err(e) if e.contains("limit exceeded") => {

            let socket = tls_socket
                .or_else(|| {
                    stream_id.and_then(|id| {
                        ACCEPTED_HTTP_SOCKETS
                            .with(|sockets| sockets.borrow().get(&(rt.agent_id(), id)).copied())
                    })
                })
                .or_else(|| {
                    match rt.object_get(server.server_object, EXTERNAL_CONNECTION_SOCKET_SLOT) {
                        Value::Object(stream) => Some(stream),
                        _ => None,
                    }
                });
            if let (Some(socket), true, Some(error)) = (
                socket,
                has_named_event_listener(rt, server.server_object, "clientError"),
                client_response_parse_error(rt, "header overflow"),
            ) {
                let prior = rt.enter_realm(server.handler_realm);
                emit_named_event(
                    rt,
                    server.server_object,
                    "clientError",
                    vec![error, Value::Object(socket)],
                );
                rt.exit_realm(prior);
                if let Some(id) = stream_id {
                    park_client_error_connection(rt, server_id, id);
                }
                return (Vec::new(), false);
            }
            (parser_limit_response(), false)
        }
        Err(error_detail) => {

            let response = b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n".to_vec();

            let parser_error = client_response_parse_error(rt, &error_detail);
            if completed_invalid_request_line(request_bytes) || parser_error.is_some() {
                if let Some(socket) = stream_id.and_then(|id| {
                    ACCEPTED_HTTP_SOCKETS
                        .with(|sockets| sockets.borrow().get(&(rt.agent_id(), id)).copied())
                }) {
                    let error = parser_error
                        .unwrap_or_else(|| invalid_method_parse_error(rt, request_bytes));
                    if has_named_event_listener(rt, server.server_object, "clientError") {
                        let prior = rt.enter_realm(server.handler_realm);
                        emit_named_event(
                            rt,
                            server.server_object,
                            "clientError",
                            vec![error, Value::Object(socket)],
                        );
                        rt.exit_realm(prior);

                        if let Some(id) = stream_id {
                            park_client_error_connection(rt, server_id, id);
                        }
                        return (Vec::new(), false);
                    }

                    if let Some(id) = stream_id {
                        let _ = rusty_sockets::stream_write_all(id, &response);
                    }
                    crate::net::net_emit(rt, socket, "error", vec![error]);
                    return (Vec::new(), false);
                }
            }

            if let Some(id) = stream_id {
                let _ = rusty_sockets::stream_write_all(id, &response);
                (Vec::new(), false)
            } else {
                (response, false)
            }
        }
    }
}

pub(crate) fn register_https_handler(
    rt: &mut Runtime,
    server_object: ObjectRef,
    handler: Value,
) -> Result<(), RuntimeError> {
    let listeners = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(listeners, "length".into(), Value::Number(0.0));
    set_internal_slot(
        rt,
        server_object,
        REQUEST_LISTENERS_SLOT,
        Value::Object(listeners),
    );
    if rt.is_callable(&handler) {
        add_request_listener(rt, server_object, handler, false)?;
    }
    rt.set_engine_sentinel(
        server_object,
        HTTPS_HANDLER_REALM_SLOT,
        Value::Number(rt.current_realm as f64),
    );
    Ok(())
}

const HTTPS_HANDLER_REALM_SLOT: &str = "__cruft_https_handler_realm";
const HTTPS_SERVER_ID_SLOT: &str = "__cruft_https_http_id";

pub(crate) fn https_server_slot(rt: &mut Runtime, server_object: ObjectRef) -> usize {
    if let Value::Number(id) = rt.object_get(server_object, HTTPS_SERVER_ID_SLOT) {
        return id as usize;
    }
    let handler_realm = match rt.object_get(server_object, HTTPS_HANDLER_REALM_SLOT) {
        Value::Number(realm) => realm as usize,
        _ => rt.current_realm,
    };
    let id = next_server_id(ActiveHttpServer {
        agent_id: rt.agent_id(),
        listener_handle: 0,
        bound_addr: String::new(),
        handler_realm,
        continuation_policy: rt.active_compartment_continuation_policy(),
        server_object,
        refed: false,
    });
    rt.set_engine_sentinel(
        server_object,
        HTTPS_SERVER_ID_SLOT,
        Value::Number(id as f64),
    );
    id
}

pub(crate) fn dispatch_request(
    rt: &mut Runtime,
    server_object: ObjectRef,
    req: ObjectRef,
    res: ObjectRef,
) -> Result<Vec<Value>, RuntimeError> {
    let arr = request_listeners(rt, server_object);
    let len = rt.array_length(arr);
    let mut calls = Vec::new();
    let mut keep = Vec::new();
    for i in 0..len {
        let item = rt.object_get(arr, &i.to_string());
        let Value::Object(record) = item else {
            continue;
        };
        let listener = rt.object_get(record, "listener");
        if !rt.is_callable(&listener) {
            continue;
        }
        let once = matches!(
            rt.object_get(record, REQUEST_ONCE_SLOT),
            Value::Boolean(true)
        );
        calls.push(listener);
        if !once {
            keep.push(Value::Object(record));
        }
    }
    for (i, v) in keep.iter().enumerate() {
        rt.object_set(arr, i.to_string(), v.clone());
    }
    for i in keep.len()..(len as usize) {
        rt.object_set(arr, i.to_string(), Value::Undefined);
    }
    rt.object_set(arr, "length".into(), Value::Number(keep.len() as f64));
    let _ = crate::node_stubs::async_hooks_emit_init_for_global(
        rt,
        "HTTPINCOMINGMESSAGE",
        Value::Object(req),
    )?;
    let mut results = Vec::new();
    for listener in calls {
        let result = crate::node_stubs::async_hooks_call_with_global_resource(
            rt,
            req,
            listener,
            Value::Object(server_object),
            vec![Value::Object(req), Value::Object(res)],
        )?;
        capture_http_request_rejection(rt, server_object, req, res, result.clone());
        results.push(result);
    }
    Ok(results)
}

fn capture_http_request_rejection(
    rt: &mut Runtime,
    server: ObjectRef,
    req: ObjectRef,
    res: ObjectRef,
    result: Value,
) {
    let capture = matches!(
        crate::events::node_namespace(rt),
        Value::Object(events)
            if matches!(rt.spec_get(&Value::Object(events), "captureRejections"), Ok(Value::Boolean(true)))
    ) || matches!(
        rt.object_get(server, "__cruft_capture_rejections__"),
        Value::Boolean(true)
    );
    if !capture {
        return;
    }
    let Value::Object(thenable) = result else {
        return;
    };
    let then = rt.object_get(thenable, "then");
    if !rt.is_callable(&then) {
        return;
    }
    let rejection = make_callable_rooted(
        rt,
        "http.Server.captureRejection",
        vec![server, req, res],
        move |rt, _args| {
            let committed = matches!(rt.object_get(res, "headersSent"), Value::Boolean(true))
                || matches!(rt.object_get(res, STREAM_HDR_SENT), Value::Boolean(true));
            if committed {
                let destroy = rt.object_get(res, "destroy");
                if rt.is_callable(&destroy) {
                    let _ = rt.call_function(destroy, Value::Object(res), Vec::new());
                }
                return Ok(Value::Undefined);
            }

            let headers = new_object(rt);
            let header_case = new_object(rt);
            rt.set_engine_sentinel(res, HEADERS_SLOT, Value::Object(headers));
            rt.set_engine_sentinel(res, WH_WIRE_SLOT, Value::Undefined);
            rt.set_engine_sentinel(res, HEADER_CASE_SLOT, Value::Object(header_case));
            rt.object_set(res, "statusCode".into(), Value::Number(500.0));
            let end = rt.object_get(res, "end");
            if rt.is_callable(&end) {
                let _ = rt.call_function(
                    end,
                    Value::Object(res),
                    vec![Value::String(Rc::new(
                        rusty_js_runtime::value::JsString::from("Internal Server Error"),
                    ))],
                );
            }
            Ok(Value::Undefined)
        },
    );
    let _ = rt.call_function(
        then,
        Value::Object(thenable),
        vec![Value::Undefined, Value::Object(rejection)],
    );
}

fn attach_emitter(rt: &mut Runtime, obj: ObjectRef) {
    let on = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if rt.is_callable(&listener) {
            let listeners = match rt.object_get(this, RES_LISTENERS_SLOT) {
                Value::Object(id) => id,
                _ => {
                    let o = new_object(rt);
                    rt.set_engine_sentinel(this, RES_LISTENERS_SLOT, Value::Object(o));
                    o
                }
            };
            let arr = match rt.object_get(listeners, &event) {
                Value::Object(a) => a,
                _ => {
                    let a = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.object_set(listeners, event.clone(), Value::Object(a));
                    a
                }
            };
            let len = rt.array_length(arr);
            rt.object_set(arr, len.to_string(), listener);
            rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        }
        Ok(Value::Object(this))
    };
    register_method(rt, obj, "on", on);
    register_method(rt, obj, "once", on);
    register_method(rt, obj, "addListener", on);
    register_method(rt, obj, "emit", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let event = match args.first() {
            Some(value) => emitter_event_key(rt, value)?,
            None => return Ok(Value::Boolean(false)),
        };
        let emitted_args = args.get(1..).map_or_else(Vec::new, |rest| rest.to_vec());
        Ok(Value::Boolean(emit_res_event(
            rt,
            this,
            &event,
            emitted_args,
        )?))
    });
    let remove_listener = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(value) => emitter_event_key(rt, value)?,
            None => return Ok(Value::Object(this)),
        };
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        let Value::Object(listeners) = rt.object_get(this, RES_LISTENERS_SLOT) else {
            return Ok(Value::Object(this));
        };
        let Value::Object(arr) = rt.object_get(listeners, &event) else {
            return Ok(Value::Object(this));
        };
        let len = rt.array_length(arr);
        let remove_at = (0..len)
            .rev()
            .find(|index| rt.object_get(arr, &index.to_string()) == listener);
        if let Some(index) = remove_at {
            for cursor in index..len.saturating_sub(1) {
                let next = rt.object_get(arr, &(cursor + 1).to_string());
                rt.object_set(arr, cursor.to_string(), next);
            }
            if len > 0 {
                rt.object_set(arr, (len - 1).to_string(), Value::Undefined);
                rt.object_set(arr, "length".into(), Value::Number((len - 1) as f64));
            }
        }
        Ok(Value::Object(this))
    };
    register_method(rt, obj, "removeListener", remove_listener);
    let remove_listener = rt.object_get(obj, "removeListener");
    rt.object_set(obj, "off".into(), remove_listener);

    let prepend = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(v) => emitter_event_key(rt, v)?,
            None => String::new(),
        };
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if rt.is_callable(&listener) {
            let listeners = match rt.object_get(this, RES_LISTENERS_SLOT) {
                Value::Object(id) => id,
                _ => {
                    let o = new_object(rt);
                    rt.set_engine_sentinel(this, RES_LISTENERS_SLOT, Value::Object(o));
                    o
                }
            };
            let arr = match rt.object_get(listeners, &event) {
                Value::Object(a) => a,
                _ => {
                    let a = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.object_set(listeners, event.clone(), Value::Object(a));
                    a
                }
            };

            let len = rt.array_length(arr);
            for i in (0..len).rev() {
                let v = rt.object_get(arr, &i.to_string());
                rt.object_set(arr, (i + 1).to_string(), v);
            }
            rt.object_set(arr, "0".into(), listener);
            rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        }
        Ok(Value::Object(this))
    };
    register_method(rt, obj, "prependListener", prepend);
    register_method(rt, obj, "prependOnceListener", prepend);
}

const RES_CHUNKS: &str = "__cruft_res_chunks";

const RES_ENDED: &str = "__cruft_res_ended";

const RES_DATA_IDX: &str = "__cruft_res_data_idx";

const RES_END_EMITTED: &str = "__cruft_res_end_emitted";

const RES_WAITERS: &str = "__cruft_res_waiters";

const RES_ERROR: &str = "__cruft_res_error";

fn res_array_slot(rt: &mut Runtime, res: ObjectRef, slot: &str) -> ObjectRef {
    match rt.object_get(res, slot) {
        Value::Object(a) => a,
        _ => {
            let a = rt.alloc_object(rusty_js_runtime::Object::new_array());
            rt.set_engine_sentinel(res, slot, Value::Object(a));
            a
        }
    }
}

fn array_push(rt: &mut Runtime, arr: ObjectRef, v: Value) {
    let len = rt.array_length(arr);
    rt.object_set(arr, len.to_string(), v);
    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
}

fn res_num(rt: &mut Runtime, res: ObjectRef, slot: &str) -> usize {
    match rt.object_get(res, slot) {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => 0,
    }
}

fn res_push_chunk(rt: &mut Runtime, res: ObjectRef, bytes: &[u8]) {
    let buf = http_buffer_from_bytes(rt, bytes);
    let chunks = res_array_slot(rt, res, RES_CHUNKS);
    array_push(rt, chunks, buf);
    let _ = emit_res_event(rt, res, "readable", vec![]);
    if matches!(
        rt.object_get(res, "__cruft_res_flowing"),
        Value::Boolean(true)
    ) {
        deliver_res_body(rt, res);
    }
    res_wake_waiters(rt, res);
}

fn res_mark_ended(rt: &mut Runtime, res: ObjectRef) {
    rt.set_engine_sentinel(res, RES_ENDED, Value::Boolean(true));
    if matches!(
        rt.object_get(res, "__cruft_res_flowing"),
        Value::Boolean(true)
    ) {
        deliver_res_body(rt, res);
    }
    res_wake_waiters(rt, res);
}

fn res_fail(rt: &mut Runtime, res: ObjectRef, error: Value) {
    if !matches!(rt.object_get(res, RES_ERROR), Value::Undefined) {
        return;
    }
    rt.set_engine_sentinel(res, RES_ERROR, error.clone());
    rt.object_set(res, "readable".into(), Value::Boolean(false));
    let waiters = res_array_slot(rt, res, RES_WAITERS);
    for i in 0..rt.array_length(waiters) {
        let Value::Object(waiter) = rt.object_get(waiters, &i.to_string()) else {
            continue;
        };
        if let Value::Object(promise) = rt.object_get(waiter, "__p") {
            rusty_js_runtime::promise::reject_promise(rt, promise, error.clone());
        }
    }
    let empty_waiters = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.set_engine_sentinel(res, RES_WAITERS, Value::Object(empty_waiters));
}

fn deliver_res_body(rt: &mut Runtime, res: ObjectRef) {
    let chunks = res_array_slot(rt, res, RES_CHUNKS);
    loop {
        let len = rt.array_length(chunks);
        let idx = res_num(rt, res, RES_DATA_IDX);
        if idx >= len {
            break;
        }
        let chunk = rt.object_get(chunks, &idx.to_string());

        rt.set_engine_sentinel(res, RES_DATA_IDX, Value::Number((idx + 1) as f64));
        let _ = emit_res_event(rt, res, "data", vec![chunk]);
    }
    let ended = matches!(rt.object_get(res, RES_ENDED), Value::Boolean(true));
    let end_emitted = matches!(rt.object_get(res, RES_END_EMITTED), Value::Boolean(true));
    if ended && !end_emitted {
        rt.set_engine_sentinel(res, RES_END_EMITTED, Value::Boolean(true));
        rt.object_set(res, "readableEnded".into(), Value::Boolean(true));

        rt.object_set(res, "readable".into(), Value::Boolean(false));
        let _ = emit_res_event(rt, res, "end", vec![]);

        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "http.client.response.end.close",
            vec![res],
            move |rt| {
                if matches!(rt.object_get(res, "closed"), Value::Boolean(true)) {
                    return Ok(());
                }
                rt.object_set(res, "destroyed".into(), Value::Boolean(true));
                rt.object_set(res, "closed".into(), Value::Boolean(true));
                emit_res_event(rt, res, "close", Vec::new())?;
                Ok(())
            },
        );
    }
}

fn res_wake_waiters(rt: &mut Runtime, res: ObjectRef) {
    let waiters = res_array_slot(rt, res, RES_WAITERS);
    let len = rt.array_length(waiters);
    if len == 0 {
        return;
    }
    let mut still_waiting: Vec<Value> = Vec::new();
    for i in 0..len {
        let w = match rt.object_get(waiters, &i.to_string()) {
            Value::Object(w) => w,
            _ => continue,
        };
        let p = match rt.object_get(w, "__p") {
            Value::Object(p) => p,
            _ => continue,
        };
        let it = match rt.object_get(w, "__it") {
            Value::Object(it) => it,
            _ => continue,
        };
        match res_iter_result(rt, res, it) {
            Some(result) => rusty_js_runtime::promise::resolve_promise(rt, p, result),
            None => still_waiting.push(Value::Object(w)),
        }
    }
    let fresh = rt.alloc_object(rusty_js_runtime::Object::new_array());
    for w in still_waiting {
        array_push(rt, fresh, w);
    }
    rt.set_engine_sentinel(res, RES_WAITERS, Value::Object(fresh));
}

fn res_iter_result(rt: &mut Runtime, res: ObjectRef, it: ObjectRef) -> Option<Value> {
    let chunks = res_array_slot(rt, res, RES_CHUNKS);
    let len = rt.array_length(chunks);
    let idx = match rt.object_get(it, "__idx") {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => 0,
    };
    let result = new_object(rt);
    if idx < len {
        let chunk = rt.object_get(chunks, &idx.to_string());
        rt.set_engine_sentinel(it, "__idx", Value::Number((idx + 1) as f64));
        rt.object_set(result, "value".into(), chunk);
        rt.object_set(result, "done".into(), Value::Boolean(false));
        return Some(Value::Object(result));
    }
    if matches!(rt.object_get(res, RES_ENDED), Value::Boolean(true)) {
        rt.object_set(result, "value".into(), Value::Undefined);
        rt.object_set(result, "done".into(), Value::Boolean(true));
        return Some(Value::Object(result));
    }
    None
}

fn res_on_with_flow(rt: &mut Runtime, args: &[Value]) -> Result<Value, RuntimeError> {
    let this = match rt.current_this() {
        Value::Object(id) => id,
        _ => return Ok(Value::Undefined),
    };
    let event = match args.first() {
        Some(v) => emitter_event_key(rt, v)?,
        None => String::new(),
    };
    let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
    if rt.is_callable(&listener) {
        let listeners = match rt.object_get(this, RES_LISTENERS_SLOT) {
            Value::Object(id) => id,
            _ => {
                let o = new_object(rt);
                rt.set_engine_sentinel(this, RES_LISTENERS_SLOT, Value::Object(o));
                o
            }
        };
        let arr = match rt.object_get(listeners, &event) {
            Value::Object(a) => a,
            _ => {
                let a = rt.alloc_object(rusty_js_runtime::Object::new_array());
                rt.object_set(listeners, event.clone(), Value::Object(a));
                a
            }
        };
        let len = rt.array_length(arr);
        rt.object_set(arr, len.to_string(), listener);
        rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
    }
    if event == "data" || event == "readable" {
        rt.object_set(this, "__cruft_res_flowing".into(), Value::Boolean(true));
        rt.enqueue_microtask_rooted("http.res.flow", vec![this], move |rt| {
            deliver_res_body(rt, this);
            Ok(())
        });
    } else if event == "end"
        && matches!(rt.object_get(this, RES_ENDED), Value::Boolean(true))
        && !matches!(rt.object_get(this, RES_END_EMITTED), Value::Boolean(true))
    {
        rt.enqueue_microtask_rooted("http.res.end-late", vec![this], move |rt| {
            deliver_res_body(rt, this);
            Ok(())
        });
    }
    Ok(Value::Object(this))
}

fn response_header_discards_duplicate(name: &str) -> bool {
    matches!(
        name,
        "content-type"
            | "user-agent"
            | "referer"
            | "host"
            | "authorization"
            | "proxy-authorization"
            | "if-modified-since"
            | "if-unmodified-since"
            | "from"
            | "location"
            | "max-forwards"
            | "retry-after"
            | "etag"
            | "last-modified"
            | "server"
            | "age"
            | "expires"
    )
}

fn make_incoming(
    rt: &mut Runtime,
    pr: &rusty_http_codec::ResponseHead,
    visible_header_limit: Option<usize>,
) -> ObjectRef {
    let res = new_object(rt);
    install_incoming_signal(rt, res);
    rt.object_set(res, "aborted".into(), Value::Boolean(false));
    rt.object_set(res, "statusCode".into(), Value::Number(pr.status as f64));
    rt.object_set(
        res,
        "statusMessage".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            pr.reason.clone(),
        ))),
    );
    let headers = new_object(rt);
    let raw_headers = rt.alloc_object(rusty_js_runtime::Object::new_array());
    for (n, v) in pr
        .headers
        .iter()
        .take(visible_header_limit.unwrap_or(usize::MAX))
    {
        let len = rt.array_length(raw_headers);
        rt.object_set(
            raw_headers,
            len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(n.clone()))),
        );
        rt.object_set(
            raw_headers,
            (len + 1).to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone()))),
        );
        rt.object_set(
            raw_headers,
            "length".into(),
            Value::Number((len + 2) as f64),
        );
        let key = n.to_ascii_lowercase();

        let existing = rt.object_get(headers, &key);
        let new_v = match existing {
            Value::Undefined => {
                if key == "set-cookie" {
                    let arr = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.object_set(
                        arr,
                        "0".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone()))),
                    );
                    rt.object_set(arr, "length".into(), Value::Number(1.0));
                    Value::Object(arr)
                } else {
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone())))
                }
            }
            Value::String(prev) if key == "set-cookie" => {
                let arr = rt.alloc_object(rusty_js_runtime::Object::new_array());
                rt.object_set(arr, "0".into(), Value::String(prev));
                rt.object_set(
                    arr,
                    "1".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone()))),
                );
                rt.object_set(arr, "length".into(), Value::Number(2.0));
                Value::Object(arr)
            }
            Value::Object(arr) if key == "set-cookie" => {
                let len = rt.array_length(arr);
                rt.object_set(
                    arr,
                    len.to_string(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone()))),
                );
                rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
                Value::Object(arr)
            }

            Value::String(prev) if response_header_discards_duplicate(&key) => Value::String(prev),
            Value::String(prev) => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                format!("{}, {}", prev.as_str(), v),
            ))),
            other => other,
        };
        rt.object_set(headers, key, new_v);
    }
    rt.object_set(res, "headers".into(), Value::Object(headers));
    rt.object_set(res, "rawHeaders".into(), Value::Object(raw_headers));
    rt.object_set(
        res,
        "httpVersion".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            pr.version.trim_start_matches("HTTP/").to_string(),
        ))),
    );
    rt.object_set(res, "complete".into(), Value::Boolean(true));

    rt.object_set(
        res,
        "readableHighWaterMark".into(),
        Value::Number(64.0 * 1024.0),
    );

    let trailers = new_object(rt);
    rt.object_set(res, "trailers".into(), Value::Object(trailers));
    let raw_trailers = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.object_set(raw_trailers, "length".into(), Value::Number(0.0));
    rt.object_set(res, "rawTrailers".into(), Value::Object(raw_trailers));
    let l = new_object(rt);
    rt.set_engine_sentinel(res, RES_LISTENERS_SLOT, Value::Object(l));
    attach_emitter(rt, res);
    register_method(rt, res, "setTimeout", |rt, args| {
        let response = match rt.current_this() {
            Value::Object(response) => response,
            other => return Ok(other),
        };
        let delay = args.first().cloned().unwrap_or(Value::Undefined);
        let callback = args.get(1).filter(|value| rt.is_callable(value)).cloned();
        let Value::Object(socket) = rt.object_get(response, "socket") else {
            return Ok(Value::Object(response));
        };
        let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
        if rt.is_callable(&set_timeout) {
            rt.call_function(set_timeout, Value::Object(socket), vec![delay])?;
        }
        if let Some(callback) = callback {
            let once = rt.spec_get(&Value::Object(response), "once")?;
            if rt.is_callable(&once) {
                rt.call_function(
                    once,
                    Value::Object(response),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("timeout"))),
                        callback,
                    ],
                )?;
            }
        }
        if !matches!(
            rt.object_get(response, "__cruft_response_timeout_listener"),
            Value::Boolean(true)
        ) {
            let timed_response = response;
            let forward = crate::register::make_callable_rooted(
                rt,
                "http.response.onSocketTimeout",
                vec![timed_response],
                move |rt, _args| {
                    if let Value::Object(request) =
                        rt.object_get(timed_response, "__cruft_client_request")
                    {
                        cancel_pending_client(request);
                    }
                    emit_res_event(rt, timed_response, "timeout", Vec::new())?;
                    Ok(Value::Undefined)
                },
            );
            let on = rt.spec_get(&Value::Object(socket), "on")?;
            if rt.is_callable(&on) {
                rt.call_function(
                    on,
                    Value::Object(socket),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("timeout"))),
                        Value::Object(forward),
                    ],
                )?;
            }
            rt.set_engine_sentinel(
                response,
                "__cruft_response_timeout_listener",
                Value::Boolean(true),
            );
        }
        Ok(Value::Object(response))
    });
    for noop in ["setEncoding", "pause"] {
        register_method(rt, res, noop, |rt, _a| Ok(rt.current_this()));
    }
    register_method(rt, res, "destroy", |rt, args| {
        if let Value::Object(response) = rt.current_this() {
            let error = args
                .first()
                .cloned()
                .filter(|value| !matches!(value, Value::Undefined | Value::Null));
            destroy_client_response(rt, response, error);
        }
        Ok(rt.current_this())
    });

    register_method(rt, res, "resume", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "__cruft_res_flowing".into(), Value::Boolean(true));
            rt.enqueue_microtask_rooted("http.res.resume", vec![this], move |rt| {
                deliver_res_body(rt, this);
                Ok(())
            });
        }
        Ok(rt.current_this())
    });

    register_method(rt, res, "on", res_on_with_flow);
    register_method(rt, res, "once", res_on_with_flow);
    register_method(rt, res, "addListener", res_on_with_flow);

    let chunks = rt.alloc_object(rusty_js_runtime::Object::new_array());
    rt.set_engine_sentinel(res, RES_CHUNKS, Value::Object(chunks));
    rt.set_engine_sentinel(res, RES_ENDED, Value::Boolean(false));
    rt.set_engine_sentinel(res, RES_ERROR, Value::Undefined);
    rt.set_engine_sentinel(res, RES_DATA_IDX, Value::Number(0.0));
    rt.set_engine_sentinel(res, RES_END_EMITTED, Value::Boolean(false));
    rt.object_set(res, "readable".into(), Value::Boolean(true));
    rt.object_set(res, "destroyed".into(), Value::Boolean(false));
    rt.object_set(res, "closed".into(), Value::Boolean(false));
    rt.object_set(res, "errored".into(), Value::Null);

    register_method(rt, res, "pipe", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let dest = match args.first() {
            Some(Value::Object(d)) => *d,
            _ => return Ok(rt.current_this()),
        };
        let s = |rt: &mut Runtime, x: &str| {
            let _ = rt;
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(x)))
        };
        let on = rt.object_get(this, "on");
        if !rt.is_callable(&on) {
            return Ok(Value::Object(dest));
        }
        let on_end = crate::register::make_callable_rooted(
            rt,
            "res.pipe.onEnd",
            vec![dest],
            move |rt, _a| {
                let e = rt.object_get(dest, "end");
                if rt.is_callable(&e) {
                    let _ = rt.call_function(e, Value::Object(dest), Vec::new());
                }
                Ok(Value::Undefined)
            },
        );
        let ev_end = s(rt, "end");
        let _ = rt.call_function(
            on.clone(),
            Value::Object(this),
            vec![ev_end, Value::Object(on_end)],
        );
        let on_data = crate::register::make_callable_rooted(
            rt,
            "res.pipe.onData",
            vec![dest],
            move |rt, a| {
                let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                let w = rt.object_get(dest, "write");
                if rt.is_callable(&w) {
                    let _ = rt.call_function(w, Value::Object(dest), vec![chunk]);
                }
                Ok(Value::Undefined)
            },
        );
        let ev_data = s(rt, "data");
        let _ = rt.call_function(
            on,
            Value::Object(this),
            vec![ev_data, Value::Object(on_data)],
        );
        let d_emit = rt.object_get(dest, "emit");
        if rt.is_callable(&d_emit) {
            let ev_pipe = s(rt, "pipe");
            let _ = rt.call_function(
                d_emit,
                Value::Object(dest),
                vec![ev_pipe, Value::Object(this)],
            );
        }

        rt.object_set(this, "__cruft_res_flowing".into(), Value::Boolean(true));
        rt.enqueue_microtask_rooted("http.res.pipe.flow", vec![this], move |rt| {
            deliver_res_body(rt, this);
            Ok(())
        });
        Ok(Value::Object(dest))
    });

    register_method(rt, res, "read", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Null),
        };

        let chunks = res_array_slot(rt, this, RES_CHUNKS);
        let len = rt.array_length(chunks);
        let idx = res_num(rt, this, "__cruft_res_read_idx");
        if idx >= len {
            return Ok(Value::Null);
        }
        let mut bytes: Vec<u8> = Vec::new();
        for i in idx..len {
            let c = rt.object_get(chunks, &i.to_string());
            bytes.extend(value_to_bytes(rt, &c)?);
        }
        rt.set_engine_sentinel(this, "__cruft_res_read_idx", Value::Number(len as f64));
        Ok(http_buffer_from_bytes(rt, &bytes))
    });
    register_method(rt, res, "toArray", |rt, _args| {
        use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};

        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let promise = new_promise(rt);
        let chunks = rt.alloc_object(rusty_js_runtime::Object::new_array());
        rt.object_set(chunks, "length".into(), Value::Number(0.0));

        let on_data = crate::register::make_callable_rooted(
            rt,
            "http.res.toArray.data",
            vec![chunks],
            move |rt, a| {
                let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                let len = rt.array_length(chunks);
                rt.object_set(chunks, len.to_string(), chunk);
                rt.object_set(chunks, "length".into(), Value::Number((len + 1) as f64));
                Ok(Value::Undefined)
            },
        );
        let on_end = crate::register::make_callable_rooted(
            rt,
            "http.res.toArray.end",
            vec![promise, chunks],
            move |rt, _a| {
                resolve_promise(rt, promise, Value::Object(chunks));
                Ok(Value::Undefined)
            },
        );
        let on_error = crate::register::make_callable_rooted(
            rt,
            "http.res.toArray.error",
            vec![promise],
            move |rt, a| {
                let error = a.first().cloned().unwrap_or(Value::Undefined);
                reject_promise(rt, promise, error);
                Ok(Value::Undefined)
            },
        );
        let _listener_roots = rt.push_temporary_value_roots(&[
            Value::Object(this),
            Value::Object(promise),
            Value::Object(chunks),
            Value::Object(on_data),
            Value::Object(on_end),
            Value::Object(on_error),
        ]);
        let sv = |s: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)));
        let on = rt.object_get(this, "on");
        if rt.is_callable(&on) {
            rt.call_function(
                on.clone(),
                Value::Object(this),
                vec![sv("error"), Value::Object(on_error)],
            )?;
            rt.call_function(
                on.clone(),
                Value::Object(this),
                vec![sv("end"), Value::Object(on_end)],
            )?;
            rt.call_function(
                on,
                Value::Object(this),
                vec![sv("data"), Value::Object(on_data)],
            )?;
        }
        Ok(Value::Object(promise))
    });

    register_method(rt, res, "@@asyncIterator", move |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let iter = new_object(rt);
        rt.set_engine_sentinel(iter, "__res", Value::Object(this));
        rt.set_engine_sentinel(iter, "__idx", Value::Number(0.0));
        register_method(rt, iter, "next", |rt, _a| {
            let it = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let res = match rt.object_get(it, "__res") {
                Value::Object(r) => r,
                _ => return Ok(Value::Undefined),
            };
            let p = rusty_js_runtime::promise::new_promise(rt);
            let _next_roots = rt.push_temporary_value_roots(&[
                Value::Object(res),
                Value::Object(it),
                Value::Object(p),
            ]);
            if let error @ Value::Object(_) = rt.object_get(res, RES_ERROR) {
                rusty_js_runtime::promise::reject_promise(rt, p, error);
            } else {
                match res_iter_result(rt, res, it) {
                    Some(result) => rusty_js_runtime::promise::resolve_promise(rt, p, result),
                    None => {

                        let w = new_object(rt);
                        rt.set_engine_sentinel(w, "__p", Value::Object(p));
                        rt.set_engine_sentinel(w, "__it", Value::Object(it));
                        let waiters = res_array_slot(rt, res, RES_WAITERS);
                        array_push(rt, waiters, Value::Object(w));
                    }
                }
            }
            Ok(Value::Object(p))
        });
        register_method(rt, iter, "return", |rt, _a| {
            let p = rusty_js_runtime::promise::new_promise(rt);
            let result = new_object(rt);
            rt.object_set(result, "value".into(), Value::Undefined);
            rt.object_set(result, "done".into(), Value::Boolean(true));
            rusty_js_runtime::promise::resolve_promise(rt, p, Value::Object(result));
            Ok(Value::Object(p))
        });
        register_method(rt, iter, "@@asyncIterator", |rt, _a| Ok(rt.current_this()));
        Ok(Value::Object(iter))
    });

    link_incoming_prototype(rt, res);
    res
}

fn apply_client_response_high_water_mark(
    rt: &mut Runtime,
    response: ObjectRef,
    request: ObjectRef,
) {
    if let Value::Number(high_water_mark) =
        rt.object_get(request, "__cruft_response_high_water_mark")
    {
        rt.object_set(
            response,
            "readableHighWaterMark".into(),
            Value::Number(high_water_mark),
        );
    }
}

fn client_error_value(rt: &mut Runtime, msg: String) -> Value {
    let m = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg)));
    let ctor = rt.global_get("Error");
    if rt.is_callable(&ctor) {
        if let Ok(e) = rt.construct(ctor, vec![m.clone()]) {
            return e;
        }
    }
    m
}

pub(crate) const NODE_ALTNAME_MESSAGE_PREFIX: &str =
    "Hostname/IP does not match certificate's altnames: ";

fn client_connect_error_value(rt: &mut Runtime, msg: &str, request: ObjectRef) -> Value {

    if let Some(at) = msg.find(NODE_ALTNAME_MESSAGE_PREFIX) {
        let message = &msg[at..];
        let reason = &message[NODE_ALTNAME_MESSAGE_PREFIX.len()..];
        if let Some(err) = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message) {
            rt.object_set(
                err,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_TLS_CERT_ALTNAME_INVALID",
                ))),
            );
            rt.object_set(
                err,
                "reason".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(reason))),
            );
            return Value::Object(err);
        }
    }

    let normalized = msg.to_ascii_lowercase();
    if normalized.contains("closed before response head") || normalized == "socket hang up" {
        return client_econnreset_error(rt);
    }
    let s = |x: &str| {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            x.to_string(),
        )))
    };
    let lower = msg.to_ascii_lowercase();
    let classify = if lower.contains("connection refused") || lower.contains("os error 111") {
        Some(("ECONNREFUSED", -111i64, "connect"))
    } else if lower.contains("os error 110") || lower.contains("timed out") {
        Some(("ETIMEDOUT", -110, "connect"))
    } else if lower.contains("certificate name does not match host") {
        Some(("ERR_TLS_CERT_ALTNAME_INVALID", 0, "connect"))
    } else if lower.contains("default ca certificate override is empty")
        || lower.contains("unable to verify leaf signature")
    {

        Some(("UNABLE_TO_VERIFY_LEAF_SIGNATURE", 0, "connect"))
    } else if lower.contains("tls certificate validation failed") {
        Some(("DEPTH_ZERO_SELF_SIGNED_CERT", 0, "connect"))
    } else if lower.contains("server selected tls version outside configured bounds")
        || lower.contains("no admitted tls protocol versions")
        || lower.contains("tls record authentication failed")
    {
        Some(("EPROTO", 0, "connect"))
    } else if lower.contains("wrong version number") {

        Some(("EPROTO", 0, "write"))
    } else if lower.contains("not known")
        || lower.contains("failed to lookup")
        || lower.contains("name or service")
    {
        Some(("ENOTFOUND", -3008, "getaddrinfo"))
    } else {
        None
    };
    let Some((code, errno, syscall)) = classify else {
        return client_error_value(rt, msg.to_string());
    };
    let url = match rt.object_get(request, "__cruft_url") {
        Value::String(u) => u.to_string(),
        _ => String::new(),
    };
    let (host, port) = match crate::http_client::parse_url(&url) {
        Some((_scheme, host, port, _target)) => (host, port),
        None => (String::new(), 0u16),
    };
    let node_msg = if syscall == "getaddrinfo" {
        format!("getaddrinfo {code} {host}")
    } else if syscall == "write" {

        let detail = msg.find("error:").map(|at| &msg[at..]).unwrap_or(msg);
        format!("write {code} {detail}")
    } else {
        format!("connect {code} {host}:{port}")
    };
    let ctor = rt.global_get("Error");
    let err = match rt.construct(ctor, vec![s(&node_msg)]) {
        Ok(Value::Object(id)) => id,
        _ => return s(&node_msg),
    };
    rt.object_set(err, "code".into(), s(code));
    rt.object_set(err, "errno".into(), Value::Number(errno as f64));
    rt.object_set(err, "syscall".into(), s(syscall));
    if syscall == "connect" {
        rt.object_set(err, "address".into(), s(&host));
        rt.object_set(err, "port".into(), Value::Number(port as f64));
    } else {
        rt.object_set(err, "hostname".into(), s(&host));
    }
    Value::Object(err)
}

fn tls_protocol_version_code(value: &str) -> Option<u16> {
    match value {
        "TLSv1.2" => Some(0x0303),
        "TLSv1.3" => Some(0x0304),
        _ => None,
    }
}

fn https_protocol_bound_option(rt: &mut Runtime, opts: ObjectRef, key: &str) -> Option<u16> {
    match rt.object_get(opts, key) {
        Value::String(s) => tls_protocol_version_code(s.as_str()),
        _ => None,
    }
}

fn https_protocol_bounds(rt: &mut Runtime, opts: Option<ObjectRef>) -> Option<(u16, u16)> {
    let opts = opts?;
    let mut min = 0x0303;
    let mut max = 0x0304;
    let mut touched = false;
    if let Some(v) = https_protocol_bound_option(rt, opts, "minVersion") {
        min = v;
        touched = true;
    }
    if let Some(v) = https_protocol_bound_option(rt, opts, "maxVersion") {
        max = v;
        touched = true;
    }
    if let Some((method_min, method_max)) =
        crate::tls::secure_protocol_bounds_from_options(rt, opts)
    {
        if matches!(rt.object_get(opts, "minVersion"), Value::Undefined) {
            if let Some(v) = method_min {
                min = v;
                touched = true;
            }
        }
        if matches!(rt.object_get(opts, "maxVersion"), Value::Undefined) {
            if let Some(v) = method_max {
                max = v;
                touched = true;
            }
        }
    }
    if let Value::Object(ctx) = rt.object_get(opts, "secureContext") {
        if matches!(rt.object_get(opts, "minVersion"), Value::Undefined) {
            if let Value::Number(v) = rt.object_get(ctx, "__tls_min_version") {
                min = v as u16;
                touched = true;
            }
        }
        if matches!(rt.object_get(opts, "maxVersion"), Value::Undefined) {
            if let Value::Number(v) = rt.object_get(ctx, "__tls_max_version") {
                max = v as u16;
                touched = true;
            }
        }
    }
    touched.then_some((min, max))
}

pub(crate) fn http_agent_reflect_options(rt: &mut Runtime, id: ObjectRef, opts: Option<&Value>) {
    let get_num = |rt: &mut Runtime, key: &str, default: f64| -> f64 {
        if let Some(Value::Object(o)) = opts {
            if let Value::Number(n) = rt.object_get(*o, key) {
                return n;
            }
        }
        default
    };
    let get_bool = |rt: &mut Runtime, key: &str| -> bool {
        if let Some(Value::Object(o)) = opts {
            return matches!(rt.object_get(*o, key), Value::Boolean(true));
        }
        false
    };
    let keep_alive = get_bool(rt, "keepAlive");
    let keep_alive_msecs = get_num(rt, "keepAliveMsecs", 1000.0);
    let max_sockets = get_num(rt, "maxSockets", f64::INFINITY);

    let max_free_sockets = match opts {
        Some(Value::Object(o)) => match rt.object_get(*o, "maxFreeSockets") {
            Value::Number(value) if value == 0.0 || value.is_nan() => 256.0,
            Value::Number(value) => value,
            _ => 256.0,
        },
        _ => 256.0,
    };
    let max_total_sockets = get_num(rt, "maxTotalSockets", f64::INFINITY);
    let agent_keep_alive_timeout_buffer = match opts {
        Some(Value::Object(o)) => match rt.object_get(*o, "agentKeepAliveTimeoutBuffer") {
            Value::Number(value) if value.is_finite() && value >= 0.0 => value,
            _ => 1000.0,
        },
        _ => 1000.0,
    };
    let scheduling = match opts {
        Some(Value::Object(o)) => match rt.object_get(*o, "scheduling") {
            Value::String(value) if value.as_str() == "fifo" => "fifo",
            _ => "lifo",
        },
        _ => "lifo",
    };
    rt.object_set(id, "keepAlive".into(), Value::Boolean(keep_alive));
    rt.object_set(id, "keepAliveMsecs".into(), Value::Number(keep_alive_msecs));
    rt.object_set(id, "maxSockets".into(), Value::Number(max_sockets));
    rt.object_set(id, "maxFreeSockets".into(), Value::Number(max_free_sockets));
    rt.object_set(
        id,
        "maxTotalSockets".into(),
        Value::Number(max_total_sockets),
    );
    rt.object_set(
        id,
        "scheduling".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(scheduling))),
    );
    rt.object_set(id, "totalSocketCount".into(), Value::Number(0.0));
    rt.object_set(
        id,
        "protocol".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("http:"))),
    );
    rt.object_set(id, "defaultPort".into(), Value::Number(80.0));
    let options = new_object(rt);
    if let Some(Value::Object(source)) = opts {
        for key in rt.ordinary_own_enumerable_string_keys(*source) {
            rt.object_set(options, key.clone(), rt.object_get(*source, &key));
        }
    }
    rt.object_set(options, "noDelay".into(), Value::Boolean(true));
    rt.object_set(options, "path".into(), Value::Null);
    rt.object_set(id, "options".into(), Value::Object(options));
    rt.object_set(
        id,
        "agentKeepAliveTimeoutBuffer".into(),
        Value::Number(agent_keep_alive_timeout_buffer),
    );
    for slot in ["sockets", "freeSockets", "requests"] {
        let bag = new_object(rt);
        rt.object_set(id, slot.into(), Value::Object(bag));
    }

    crate::net::copy_emitter_methods_own(rt, id);

    let keylog_agent = id;
    let on_new_listener =
        make_callable_rooted(rt, "http.agent.onNewListener", vec![id], move |rt, args| {
            if matches!(args.first(), Some(Value::String(name)) if name.as_str() == "keylog") {
                rt.set_engine_sentinel(
                    keylog_agent,
                    AGENT_KEYLOG_ENABLED_SLOT,
                    Value::Boolean(true),
                );
                agent_attach_keylog_existing_sockets(rt, keylog_agent)?;
            }
            Ok(Value::Undefined)
        });
    let on = rt.object_get(id, "on");
    if rt.is_callable(&on) {
        let _ = rt.call_function(
            on,
            Value::Object(id),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "newListener",
                ))),
                Value::Object(on_new_listener),
            ],
        );
    }

    register_method(rt, id, "destroy", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            agent_forget_all_sockets(rt, this)?;
            crate::http_client::discard_idle_sessions_for_scope(this.0);
            for slot in ["sockets", "freeSockets", "requests"] {
                let bag = new_object(rt);
                rt.object_set(this, slot.into(), Value::Object(bag));
            }
        }
        Ok(Value::Undefined)
    });

    register_method(rt, id, "createSocket", |rt, args| {
        let agent = match rt.current_this() {
            Value::Object(agent) => agent,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Agent createSocket called on invalid receiver".into(),
                ))
            }
        };
        let pool_name = match args.get(1) {
            Some(Value::Object(options)) => match rt.object_get(*options, "_agentKey") {
                Value::String(name) => name.as_str().to_string(),
                _ => "localhost::".to_string(),
            },
            _ => "localhost::".to_string(),
        };
        rt.set_engine_sentinel(agent, AGENT_CREATING_SOCKET_SLOT, Value::Boolean(true));
        let result = http_agent_socket_for_request(rt, agent, &pool_name);
        rt.set_engine_sentinel(agent, AGENT_CREATING_SOCKET_SLOT, Value::Boolean(false));
        let (socket, _) = result?;
        if let Some(callback) = args.get(2).filter(|value| rt.is_callable(value)).cloned() {
            rt.call_function(
                callback,
                Value::Undefined,
                vec![Value::Null, Value::Object(socket)],
            )?;
        }
        Ok(Value::Object(socket))
    });
    rt.set_engine_sentinel(
        id,
        AGENT_DEFAULT_CREATE_SOCKET_SLOT,
        rt.object_get(id, "createSocket"),
    );

    register_method(rt, id, "createConnection", |rt, args| {
        rt.materialize_lazy_host_module("net");
        let net = rt.global_get("net");
        let create_connection = match net {
            Value::Object(net) => rt.object_get(net, "createConnection"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&create_connection) {
            return Err(RuntimeError::TypeError(
                "net.createConnection is not available".into(),
            ));
        }
        rt.call_function(create_connection, rt.current_this(), args.to_vec())
    });
    rt.set_engine_sentinel(
        id,
        AGENT_DEFAULT_CREATE_CONNECTION_SLOT,
        rt.object_get(id, "createConnection"),
    );

    register_method(rt, id, "getName", |rt, args| {
        let opts = match args.first() {
            Some(Value::Object(o)) => *o,
            _ => {
                return Ok(Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from("localhost::"),
                )))
            }
        };
        let host = match rt.object_get(opts, "host") {
            Value::String(s) if !s.as_str().is_empty() => s.as_str().to_string(),
            _ => "localhost".to_string(),
        };
        let port = match rt.object_get(opts, "port") {
            Value::Number(n) => format!("{}", n as u64),
            Value::String(s) => s.as_str().to_string(),
            _ => String::new(),
        };
        let local = match rt.object_get(opts, "localAddress") {
            Value::String(s) => s.as_str().to_string(),
            _ => String::new(),
        };
        let mut name = format!("{host}:{port}:{local}");
        if let Value::Number(f) = rt.object_get(opts, "family") {
            let fam = f as i64;
            if fam == 4 || fam == 6 {
                name.push_str(&format!(":{fam}"));
            }
        }
        if let Value::String(path) = rt.object_get(opts, "socketPath") {
            name.push_str(&format!(":{}", path.as_str()));
        }
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(name),
        )))
    });

    register_method(rt, id, "addRequest", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(agent) => agent,
            _ => return Ok(Value::Undefined),
        };
        let request = match args.first() {
            Some(Value::Object(request)) => *request,
            _ => return Ok(Value::Undefined),
        };
        let options = match args.get(1) {
            Some(Value::Object(options)) => *options,
            host => {
                let options = new_object(rt);
                if let Some(Value::String(host)) = host {
                    rt.object_set(options, "host".into(), Value::String(host.clone()));
                }
                if let Some(port) = args.get(2) {
                    rt.object_set(options, "port".into(), port.clone());
                }
                if let Some(Value::String(local)) = args.get(3) {
                    rt.object_set(options, "localAddress".into(), Value::String(local.clone()));
                }
                options
            }
        };
        let get_name = rt.object_get(this, "getName");
        let origin =
            match rt.call_function(get_name, Value::Object(this), vec![Value::Object(options)])? {
                Value::String(name) => name.as_str().to_string(),
                _ => return Ok(Value::Undefined),
            };
        rt.set_engine_sentinel(
            request,
            "__cruft_agent_origin",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(origin))),
        );
        rt.set_engine_sentinel(request, "__cruft_http_agent", Value::Object(this));
        let max_sockets = match rt.object_get(this, "maxSockets") {
            Value::Number(value) => value,
            _ => f64::INFINITY,
        };
        if max_sockets <= 0.0 {
            if matches!(
                rt.object_get(request, "__cruft_dispatch_on_write"),
                Value::Boolean(true)
            ) {
                queue_client_request(rt, request, this);
            } else if let Value::Object(requests) = rt.object_get(this, "requests") {
                let origin = match rt.object_get(request, "__cruft_agent_origin") {
                    Value::String(origin) => origin.as_str().to_string(),
                    _ => String::new(),
                };
                let queue = match rt.object_get(requests, &origin) {
                    Value::Object(queue) => queue,
                    _ => {
                        let queue = rt.alloc_object(rusty_js_runtime::Object::new_array());
                        rt.object_set(requests, origin, Value::Object(queue));
                        queue
                    }
                };
                let length = rt.array_length(queue);
                rt.object_set(queue, length.to_string(), Value::Object(request));
                rt.object_set(queue, "length".into(), Value::Number((length + 1) as f64));
            }
        }
        Ok(Value::Undefined)
    });
}

fn link_incoming_prototype(rt: &mut Runtime, obj: ObjectRef) {
    if let Some(Value::Object(proto)) = rt.engine_helpers.get("__host_http_im_proto").cloned() {
        rt.set_object_prototype_internal(obj, Some(proto));
    }
}

fn headers_sent_error(rt: &mut Runtime, this: ObjectRef, verb: &str) -> Option<RuntimeError> {

    let headers_materialized = !matches!(
        rt.object_get(this, "_header"),
        Value::Undefined | Value::Null | Value::Boolean(false)
    );
    if matches!(rt.object_get(this, "headersSent"), Value::Boolean(true)) || headers_materialized {
        if matches!(
            rt.object_get(this, "__cruft_http2_compat_response"),
            Value::Boolean(true)
        ) {
            return Some(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_HTTP2_HEADERS_SENT",
                "Response has already been initiated.",
            )));
        }
        Some(RuntimeError::Thrown(coded_error(
            rt,
            "ERR_HTTP_HEADERS_SENT",
            &format!("Cannot {verb} headers after they are sent to the client"),
        )))
    } else {
        None
    }
}

fn http2_compat_header_name(
    rt: &mut Runtime,
    this: ObjectRef,
    arg: Option<&Value>,
) -> Result<Option<String>, RuntimeError> {
    if !matches!(
        rt.object_get(this, "__cruft_http2_compat_response"),
        Value::Boolean(true)
    ) {
        return Ok(None);
    }
    let value = arg.cloned().unwrap_or(Value::Undefined);
    let Value::String(name) = value else {
        let message = format!(
            "The \"name\" argument must be of type string. Received {}",
            value_to_string(rt, &value)?
        );
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            &message,
        ));
    };
    let normalized = name
        .as_str()
        .trim_matches(|c: char| c.is_ascii_whitespace())
        .to_ascii_lowercase();
    if normalized.starts_with(':') {
        return Err(http2_compat_type_error(
            rt,
            "ERR_HTTP2_PSEUDOHEADER_NOT_ALLOWED",
            "Cannot set HTTP/2 pseudo-headers",
        ));
    }
    if normalized.is_empty()
        || normalized.bytes().any(|b| !matches!(b, b'!'..=b'\'' | b'*'..=b'+' | b'-'..=b'.' | b'0'..=b'9' | b'A'..=b'Z' | b'^'..=b'~' | b'a'..=b'z'))
    {
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_HTTP_TOKEN",
            &format!("Header name must be a valid HTTP token [\"{}\"]", name.as_str()),
        ));
    }
    Ok(Some(normalized))
}

fn outgoing_header_lookup_name(
    rt: &mut Runtime,
    arg: Option<&Value>,
) -> Result<String, RuntimeError> {
    let value = arg.cloned().unwrap_or(Value::Undefined);
    let Value::String(name) = value else {
        let received = match value {
            Value::Undefined => "undefined".to_string(),
            Value::Null => "null".to_string(),
            Value::Boolean(value) => format!("type boolean ({value})"),
            Value::Number(value) => format!("type number ({value})"),
            Value::Object(_) => "an instance of Object".to_string(),
            Value::Symbol(_) => "type symbol".to_string(),
            _ => "an invalid value".to_string(),
        };
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"name\" argument must be of type string. Received {received}"),
        ));
    };
    Ok(name.as_str().to_ascii_lowercase())
}

fn http2_compat_type_error(rt: &mut Runtime, code: &str, message: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
            );
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

fn coded_error(rt: &mut Runtime, code: &str, msg: &str) -> Value {
    let m = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        msg.to_string(),
    )));
    let ctor = rt.global_get("Error");
    if rt.is_callable(&ctor) {
        if let Ok(Value::Object(id)) = rt.construct(ctor, vec![m.clone()]) {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    code.to_string(),
                ))),
            );
            return Value::Object(id);
        }
    }
    m
}

fn object_string_prop(rt: &Runtime, obj: ObjectRef, key: &str) -> Option<String> {
    match rt.object_get(obj, key) {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn client_request_origin(url: &str) -> Option<String> {
    crate::http_client::parse_url(url)
        .map(|(scheme, host, port, _)| format!("{scheme}://{host}:{port}"))
}

fn client_agent_max_sockets(rt: &Runtime, request: ObjectRef) -> Option<(ObjectRef, usize)> {
    let Value::Object(agent) = rt.object_get(request, "__cruft_http_agent") else {
        return None;
    };
    let Value::Number(limit) = rt.object_get(agent, "maxSockets") else {
        return None;
    };
    (limit.is_finite() && limit > 0.0).then_some((agent, limit.floor() as usize))
}

fn client_agent_max_total_sockets(rt: &Runtime, request: ObjectRef) -> Option<(ObjectRef, usize)> {
    let Value::Object(agent) = rt.object_get(request, "__cruft_http_agent") else {
        return None;
    };
    let Value::Number(limit) = rt.object_get(agent, "maxTotalSockets") else {
        return None;
    };
    (limit.is_finite() && limit > 0.0).then_some((agent, limit.floor() as usize))
}

fn active_agent_client_requests(rt: &Runtime, agent: ObjectRef) -> usize {
    PENDING_CLIENT_REQS.with(|v| {
        v.borrow()
            .iter()
            .flatten()
            .filter(|pending| {
                pending.agent_id == rt.agent_id()
                    && matches!(rt.object_get(pending.request, "__cruft_http_agent"), Value::Object(owner) if owner == agent)
                    && !matches!(rt.object_get(pending.request, "__cruft_agent_slot_released"), Value::Boolean(true))
            })
            .count()
    })
}

fn active_agent_socket_count(rt: &mut Runtime, agent: ObjectRef, origin: Option<&str>) -> usize {
    let Value::Object(map) = rt.object_get(agent, AGENT_SOCKET_SLOT) else {
        return 0;
    };
    let names = origin
        .map(|name| vec![name.to_string()])
        .unwrap_or_else(|| rt.ordinary_own_enumerable_string_keys(map));
    let mut live = std::collections::HashSet::new();
    for name in names {
        let Value::Object(pool) = rt.object_get(map, &name) else {
            continue;
        };
        for index in 0..rt.array_length(pool) {
            if let Value::Object(socket) = rt.object_get(pool, &index.to_string()) {
                if !matches!(
                    rt.object_get(socket, SOCKET_FREE_SLOT),
                    Value::Boolean(true)
                ) && !matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true))
                {
                    live.insert(socket);
                }
            }
        }
    }
    live.len()
}

fn refresh_agent_total_socket_count(rt: &mut Runtime, agent: ObjectRef) {
    let mut live = std::collections::HashSet::new();
    if let Value::Object(map) = rt.object_get(agent, AGENT_SOCKET_SLOT) {
        for name in rt.ordinary_own_enumerable_string_keys(map) {
            let Value::Object(pool) = rt.object_get(map, &name) else {
                continue;
            };
            for index in 0..rt.array_length(pool) {
                if let Value::Object(socket) = rt.object_get(pool, &index.to_string()) {
                    if !matches!(rt.object_get(socket, "destroyed"), Value::Boolean(true)) {
                        live.insert(socket);
                    }
                }
            }
        }
    }
    rt.object_set(
        agent,
        "totalSocketCount".into(),
        Value::Number(live.len() as f64),
    );
}

fn request_says_connection_close(rt: &Runtime, request: ObjectRef) -> bool {
    let Value::Object(headers) = rt.object_get(request, "__cruft_headers") else {
        return false;
    };
    rt.ordinary_own_enumerable_string_keys(headers).iter().any(|name| {
        name.eq_ignore_ascii_case("connection")
            && matches!(rt.object_get(headers, name), Value::String(ref value) if value.as_str().to_ascii_lowercase().contains("close"))
    })
}

fn client_request_is_upgrade(rt: &Runtime, request: ObjectRef) -> bool {
    let Value::Object(headers) = rt.object_get(request, "__cruft_headers") else {
        return false;
    };
    let mut has_connection_upgrade = false;
    let mut has_upgrade_header = false;
    for name in rt.ordinary_own_enumerable_string_keys(headers) {
        let Value::String(value) = rt.object_get(headers, &name) else {
            continue;
        };
        if name.eq_ignore_ascii_case("connection") {
            has_connection_upgrade = value
                .as_str()
                .split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("upgrade"));
        } else if name.eq_ignore_ascii_case("upgrade") {
            has_upgrade_header = !value.as_str().trim().is_empty();
        }
    }
    has_connection_upgrade && has_upgrade_header
}

fn response_says_connection_close(rt: &Runtime, response: ObjectRef) -> bool {
    let Value::Object(headers) = rt.object_get(response, "headers") else {
        return false;
    };
    matches!(rt.object_get(headers, "connection"), Value::String(ref value) if value.as_str().to_ascii_lowercase().contains("close"))
}

fn response_should_keep_alive(rt: &Runtime, response: ObjectRef) -> bool {
    let version = match rt.object_get(response, "httpVersion") {
        Value::String(version) => version.as_str().to_string(),
        _ => "1.1".to_string(),
    };
    let connection = match rt.object_get(response, "headers") {
        Value::Object(headers) => match rt.object_get(headers, "connection") {
            Value::String(value) => value.as_str().to_ascii_lowercase(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    if connection.split(',').any(|value| value.trim() == "close") {
        false
    } else if version == "1.0" {
        connection
            .split(',')
            .any(|value| value.trim() == "keep-alive")
    } else {
        true
    }
}

fn response_uses_eof_framing(rt: &Runtime, response: ObjectRef) -> bool {
    let status = match rt.object_get(response, "statusCode") {
        Value::Number(status) => status as u16,
        _ => return false,
    };
    if status < 200 || status == 204 || status == 304 {
        return false;
    }
    let Value::Object(headers) = rt.object_get(response, "headers") else {
        return true;
    };
    !matches!(rt.object_get(headers, "content-length"), Value::String(_))
        && !matches!(
            rt.object_get(headers, "transfer-encoding"),
            Value::String(_)
        )
}

fn agent_pool_key_present(
    rt: &mut Runtime,
    agent: ObjectRef,
    bag: &str,
    origin: &str,
    present: bool,
) {
    let Value::Object(entries) = rt.object_get(agent, bag) else {
        return;
    };
    if present {
        let marker = rt.alloc_object(rusty_js_runtime::Object::new_array());
        let want_free = bag == "freeSockets";
        let mut length = 0usize;
        if let Value::Object(map) = rt.object_get(agent, AGENT_SOCKET_SLOT) {
            if let Value::Object(pool) = rt.object_get(map, origin) {
                for index in 0..rt.array_length(pool) {
                    if let Value::Object(socket) = rt.object_get(pool, &index.to_string()) {
                        let is_free = matches!(
                            rt.object_get(socket, SOCKET_FREE_SLOT),
                            Value::Boolean(true)
                        );
                        if is_free == want_free {
                            rt.object_set(marker, length.to_string(), Value::Object(socket));
                            length += 1;
                        }
                    }
                }
            }
        }
        rt.object_set(marker, "length".into(), Value::Number(length as f64));
        rt.object_set(entries, origin.into(), Value::Object(marker));
    } else {
        let _ = rt.delete_own_via(
            &Value::Object(entries),
            &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(origin))),
        );
    }
}

fn queue_client_request(rt: &mut Runtime, request: ObjectRef, agent: ObjectRef) {
    if matches!(
        rt.object_get(request, "__cruft_queued"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(request, "__cruft_queued", Value::Boolean(true));
    let async_context = rt.als_context_snapshot();
    let mut roots = vec![Value::Object(request), Value::Object(agent)];
    roots.extend(async_context.keys().copied().map(Value::Object));
    roots.extend(async_context.values().cloned());
    let root_key = next_queued_client_req_root_key();
    rt.retain_host_roots(root_key.clone(), roots);
    let origin = match rt.object_get(request, "__cruft_agent_origin") {
        Value::String(value) => value.to_string(),
        _ => String::new(),
    };
    if let Value::Object(requests) = rt.object_get(agent, "requests") {
        let queue = match rt.object_get(requests, &origin) {
            Value::Object(queue) => queue,
            _ => {
                let queue = rt.alloc_object(rusty_js_runtime::Object::new_array());
                rt.object_set(requests, origin.clone(), Value::Object(queue));
                queue
            }
        };
        let len = rt.array_length(queue);
        rt.object_set(queue, len.to_string(), Value::Object(request));
        rt.object_set(queue, "length".into(), Value::Number((len + 1) as f64));
    }
    QUEUED_CLIENT_REQS.with(|v| {
        v.borrow_mut().push(QueuedClientReq {
            agent_id: rt.agent_id(),
            agent,
            origin,
            request,
            realm: rt.current_realm,
            root_key,
            async_context,
        });
    });
}

fn admit_client_request_if_saturated(rt: &mut Runtime, request: ObjectRef) {
    if matches!(
        rt.object_get(request, "__cruft_queued"),
        Value::Boolean(true)
    ) {
        return;
    }

    if matches!(rt.object_get(request, CLIENT_SOCKET_SLOT), Value::Object(_)) {
        return;
    }
    let origin = match rt.object_get(request, "__cruft_agent_origin") {
        Value::String(origin) => origin.to_string(),
        _ => return,
    };
    if let Some((agent, limit)) = client_agent_max_sockets(rt, request) {

        let pending_same_origin = PENDING_CLIENT_REQS.with(|requests| {
            requests.borrow().iter().flatten().filter(|pending| {
                pending.agent_id == rt.agent_id()
                    && pending.request != request
                    && matches!(rt.object_get(pending.request, "__cruft_http_agent"), Value::Object(owner) if owner == agent)
                    && matches!(rt.object_get(pending.request, "__cruft_agent_origin"), Value::String(ref name) if name.as_str() == origin)
                    && !matches!(rt.object_get(pending.request, "__cruft_completed"), Value::Boolean(true))
            }).count()
        });
        let active = active_agent_socket_count(rt, agent, Some(&origin)).max(pending_same_origin);
        if active >= limit {
            queue_client_request(rt, request, agent);
            return;
        }
    }
    if let Some((agent, limit)) = client_agent_max_total_sockets(rt, request) {
        if active_agent_socket_count(rt, agent, None) >= limit {
            queue_client_request(rt, request, agent);
        }
    }
}

fn dispatch_next_queued_client_request(
    rt: &mut Runtime,
    agent: ObjectRef,
    origin: &str,
) -> Result<(), RuntimeError> {
    let agent_id = rt.agent_id();
    let queued = QUEUED_CLIENT_REQS.with(|v| {
        let mut v = v.borrow_mut();
        v.iter()
            .position(|q| q.agent_id == agent_id && q.agent == agent && q.origin == origin)
            .map(|idx| v.remove(idx))
    });
    let Some(queued) = queued else {
        return Ok(());
    };
    let still_queued = QUEUED_CLIENT_REQS.with(|v| {
        v.borrow()
            .iter()
            .any(|q| q.agent_id == agent_id && q.agent == agent && q.origin == queued.origin)
    });
    if !still_queued {
        if let Value::Object(requests) = rt.object_get(agent, "requests") {
            let _ = rt.delete_own_via(
                &Value::Object(requests),
                &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    queued.origin.clone(),
                ))),
            );
        }
    }
    rt.set_engine_sentinel(queued.request, "__cruft_queued", Value::Boolean(false));
    if matches!(
        rt.object_get(queued.request, "__cruft_destroyed"),
        Value::Boolean(true)
    ) {
        rt.release_host_roots(&queued.root_key);
        return dispatch_next_queued_client_request(rt, agent, origin);
    }
    let prior = rt.enter_realm(queued.realm);
    let saved_async_context = rt.als_context_replace(queued.async_context);
    let result = client_request_dispatch(rt, queued.request);
    rt.als_context_replace(saved_async_context);
    rt.exit_realm(prior);
    rt.release_host_roots(&queued.root_key);
    result
}

fn dispatch_next_agent_queued_client_request(
    rt: &mut Runtime,
    agent: ObjectRef,
) -> Result<(), RuntimeError> {
    let agent_id = rt.agent_id();
    let queued = QUEUED_CLIENT_REQS.with(|v| {
        let v = v.borrow();
        v.iter()
            .find(|q| q.agent_id == agent_id && q.agent == agent)
            .map(|q| (q.origin.clone(), q.request))
    });
    let Some((origin, request)) = queued else {
        return Ok(());
    };
    if let Some((_, limit)) = client_agent_max_sockets(rt, request) {
        let active_origin = active_agent_socket_count(rt, agent, Some(&origin));
        if active_origin >= limit {
            return Ok(());
        }
    }
    dispatch_next_queued_client_request(rt, agent, &origin)
}

fn client_emit_socket_once(
    rt: &mut Runtime,
    request: ObjectRef,
    socket: ObjectRef,
) -> Result<(), RuntimeError> {

    if matches!(
        rt.object_get(request, "__cruft_aborted"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    if matches!(
        rt.object_get(request, "__cruft_socket_emitted"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    rt.object_set(socket, "_httpMessage".into(), Value::Object(request));
    rt.set_engine_sentinel(request, "__cruft_socket_emitted", Value::Boolean(true));
    let _ = emit_res_event(rt, request, "socket", vec![Value::Object(socket)])?;
    Ok(())
}

fn client_install_request_connect_timeout(
    rt: &mut Runtime,
    request: ObjectRef,
    socket: ObjectRef,
) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(request, "__cruft_http_connect_timeout_listener"),
        Value::Object(_)
    ) {
        return Ok(());
    }

    if matches!(rt.object_get(socket, "connecting"), Value::Boolean(false)) {
        rt.set_engine_sentinel(
            request,
            "__cruft_http_socket_connected",
            Value::Boolean(true),
        );
        if let Value::Number(timeout) = rt.object_get(request, "__cruft_request_timeout_value") {
            let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
            if rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(socket),
                    vec![Value::Number(timeout)],
                )?;
            }
        }
        return Ok(());
    }
    let on_connect = crate::register::make_callable(
        rt,
        "http.request.applyTimeoutOnConnect",
        move |rt, _args| {
            rt.set_engine_sentinel(
                request,
                "__cruft_http_socket_connected",
                Value::Boolean(true),
            );
            if let Value::Number(timeout) = rt.object_get(request, "__cruft_request_timeout_value")
            {
                let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
                if rt.is_callable(&set_timeout) {
                    rt.call_function(
                        set_timeout,
                        Value::Object(socket),
                        vec![Value::Number(timeout)],
                    )?;
                }
            }
            Ok(Value::Undefined)
        },
    );
    let once = rt.spec_get(&Value::Object(socket), "once")?;
    if rt.is_callable(&once) {
        rt.call_function(
            once,
            Value::Object(socket),
            vec![
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("connect"))),
                Value::Object(on_connect),
            ],
        )?;
    }
    rt.set_engine_sentinel(
        request,
        "__cruft_http_connect_timeout_listener",
        Value::Object(on_connect),
    );
    Ok(())
}

fn client_schedule_socket_once(
    rt: &mut Runtime,
    request: ObjectRef,
    socket: ObjectRef,
) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(request, "__cruft_socket_emitted"),
        Value::Boolean(true)
    ) || matches!(
        rt.object_get(request, "__cruft_socket_emission_scheduled"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    rt.set_engine_sentinel(
        request,
        "__cruft_socket_emission_scheduled",
        Value::Boolean(true),
    );
    rt.enqueue_microtask_rooted("http.client.socket", vec![request, socket], move |rt| {
        rt.set_engine_sentinel(
            request,
            "__cruft_socket_emission_scheduled",
            Value::Boolean(false),
        );
        client_emit_socket_once(rt, request, socket)
    });
    Ok(())
}

fn client_adopt_request_custom_transport(
    rt: &mut Runtime,
    request: ObjectRef,
    socket: ObjectRef,
) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(request, "__cruft_destroyed"),
        Value::Boolean(true)
    ) {
        let destroy = rt.spec_get(&Value::Object(socket), "destroy")?;
        if rt.is_callable(&destroy) {
            let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
        }
        return Ok(());
    }
    if matches!(
        rt.object_get(request, REQUEST_CUSTOM_CONNECTION_RESOLVED_SLOT),
        Value::Boolean(true)
    ) {
        return Ok(());
    }
    rt.set_engine_sentinel(
        request,
        REQUEST_CUSTOM_CONNECTION_RESOLVED_SLOT,
        Value::Boolean(true),
    );
    rt.set_engine_sentinel(
        request,
        REQUEST_CUSTOM_CONNECTION_PENDING_SLOT,
        Value::Boolean(false),
    );
    rt.set_engine_sentinel(request, REQUEST_CUSTOM_TRANSPORT_SLOT, Value::Boolean(true));
    rt.object_set(request, "socket".into(), Value::Object(socket));
    rt.object_set(request, "connection".into(), Value::Object(socket));
    rt.set_engine_sentinel(request, CLIENT_SOCKET_SLOT, Value::Object(socket));
    Ok(())
}

fn clear_custom_agent_transport(rt: &mut Runtime, request: ObjectRef, socket: ObjectRef) {
    let end_listener = rt.object_get(request, "__cruft_http_transport_end_listener");
    let remove = rt.spec_get(&Value::Object(socket), "removeListener");
    if let (Ok(remove), Value::Object(listener)) = (remove, end_listener) {
        if rt.is_callable(&remove) {
            let _ = rt.call_function(
                remove,
                Value::Object(socket),
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("end"))),
                    Value::Object(listener),
                ],
            );
        }
    }
    for slot in [
        "__cruft_http_transport_private_data",
        "__cruft_http_transport_private_error",
        "__cruft_http_transport_private_close",
    ] {
        rt.set_engine_sentinel(socket, slot, Value::Undefined);
    }
}

fn client_request_start_custom_connection(
    rt: &mut Runtime,
    this: ObjectRef,
) -> Result<bool, RuntimeError> {
    let Value::Object(create_connection) = rt.object_get(this, REQUEST_CUSTOM_CONNECTION_SLOT)
    else {
        return Ok(true);
    };
    if matches!(
        rt.object_get(this, REQUEST_CUSTOM_CONNECTION_RESOLVED_SLOT),
        Value::Boolean(true)
    ) {
        return Ok(true);
    }
    if matches!(
        rt.object_get(this, REQUEST_CUSTOM_CONNECTION_PENDING_SLOT),
        Value::Boolean(true)
    ) {
        return Ok(false);
    }
    let url = match rt.object_get(this, "__cruft_url") {
        Value::String(url) => url.to_string(),
        _ => String::new(),
    };
    let Some((_, host, port, _)) = crate::http_client::parse_url(&url) else {
        let error = client_error_value(rt, format!("invalid URL '{url}'"));
        client_destroy(rt, this, error, false);
        return Ok(false);
    };
    let options = new_object(rt);
    rt.object_set(
        options,
        "host".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
    );
    rt.object_set(options, "port".into(), Value::Number(port as f64));
    let request = this;
    let callback = crate::register::make_callable(
        rt,
        "http.request.createConnection.callback",
        move |rt, args| {
            let error = args.first().cloned().unwrap_or(Value::Undefined);
            if !matches!(error, Value::Undefined | Value::Null) {
                client_destroy(rt, request, error, false);
                return Ok(Value::Undefined);
            }
            if let Value::Object(socket) = args.get(1).cloned().unwrap_or(Value::Undefined) {
                client_adopt_request_custom_transport(rt, request, socket)?;
                if !matches!(
                    rt.object_get(request, "__cruft_destroyed"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(request, "__cruft_dispatched", Value::Boolean(false));
                    client_request_dispatch(rt, request)?;
                }
            }
            Ok(Value::Undefined)
        },
    );
    rt.set_engine_sentinel(
        this,
        REQUEST_CUSTOM_CONNECTION_PENDING_SLOT,
        Value::Boolean(true),
    );
    rt.set_engine_sentinel(
        this,
        "__cruft_http_request_create_connection_callback",
        Value::Object(callback),
    );
    match rt.call_function(
        Value::Object(create_connection),
        Value::Undefined,
        vec![Value::Object(options), Value::Object(callback)],
    ) {
        Ok(Value::Object(socket)) => {
            client_adopt_request_custom_transport(rt, this, socket)?;
            Ok(true)
        }
        Ok(Value::Undefined | Value::Null) => Ok(false),
        Ok(other) => {
            let returned = value_to_string(rt, &other)?;
            let error = client_error_value(
                rt,
                format!("createConnection returned {returned}, not a socket"),
            );
            client_destroy(rt, this, error, false);
            Ok(false)
        }
        Err(RuntimeError::Thrown(error)) => {
            client_destroy(rt, this, error, false);
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

fn https_server_name_from_host_header(
    rt: &mut Runtime,
    request: ObjectRef,
) -> Result<Option<String>, RuntimeError> {
    let get_header = rt.object_get(request, "getHeader");
    if !rt.is_callable(&get_header) {
        return Ok(None);
    }
    let host = rt.call_function(
        get_header,
        Value::Object(request),
        vec![Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from("host"),
        ))],
    )?;
    let Value::String(host) = host else {
        return Ok(None);
    };
    let host = host.as_str();
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("").to_string()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    if name.is_empty() || name.parse::<std::net::IpAddr>().is_ok() {
        return Ok(None);
    }
    Ok(Some(name))
}

fn client_request_dispatch(rt: &mut Runtime, this: ObjectRef) -> Result<(), RuntimeError> {
    if matches!(
        rt.object_get(this, "__cruft_dispatched"),
        Value::Boolean(true)
    ) {
        return Ok(());
    }

    if matches!(rt.object_get(this, "__cruft_aborted"), Value::Boolean(true)) {
        rt.set_engine_sentinel(this, "__cruft_dispatched", Value::Boolean(true));
        return Ok(());
    }
    let url = match rt.object_get(this, "__cruft_url") {
        Value::String(s) => s.to_string(),
        _ => String::new(),
    };
    let origin = match client_request_origin(&url) {
        Some(origin) => origin,
        None => {
            rt.set_engine_sentinel(this, "__cruft_dispatched", Value::Boolean(true));
            emit_res_event(
                rt,
                this,
                "error",
                vec![Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(format!("invalid URL '{url}'")),
                ))],
            )?;
            return Ok(());
        }
    };

    let origin = match rt.object_get(this, "__cruft_agent_origin") {
        Value::String(name) => name.as_str().to_string(),
        _ => origin,
    };
    admit_client_request_if_saturated(rt, this);
    if matches!(rt.object_get(this, "__cruft_queued"), Value::Boolean(true)) {
        return Ok(());
    }
    rt.set_engine_sentinel(this, "__cruft_dispatched", Value::Boolean(true));

    if let Value::Object(timer_handle) = rt.object_get(this, "__cruft_request_pre_dispatch_timeout")
    {
        let clear_timeout = rt.global_get("clearTimeout");
        if rt.is_callable(&clear_timeout) {
            let _ = rt.call_function(
                clear_timeout,
                Value::Undefined,
                vec![Value::Object(timer_handle)],
            );
        }
        rt.set_engine_sentinel(
            this,
            "__cruft_request_pre_dispatch_timeout",
            Value::Undefined,
        );
    }

    if !client_request_start_custom_connection(rt, this)? {
        return Ok(());
    }
    let mut custom_agent_transport: Option<(ObjectRef, ObjectRef)> = None;
    if let Value::Object(agent) = rt.object_get(this, "__cruft_http_agent") {
        let keep_alive = matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true));
        let (mut socket, reused_socket) = match rt.object_get(this, CLIENT_SOCKET_SLOT) {

            Value::Object(socket) => (
                socket,
                matches!(rt.object_get(this, "reusedSocket"), Value::Boolean(true)),
            ),
            _ => {
                if !keep_alive {
                    crate::http_client::discard_idle_sessions_for_scope(agent.0);
                    agent_forget_socket(rt, agent, &origin);
                }
                let (socket, reused_socket) = http_agent_socket_for_request(rt, agent, &origin)?;
                rt.set_engine_sentinel(socket, "__cruft_http_agent_owner", Value::Object(agent));
                rt.object_set(this, "socket".into(), Value::Object(socket));
                rt.object_set(this, "connection".into(), Value::Object(socket));
                rt.set_engine_sentinel(this, CLIENT_SOCKET_SLOT, Value::Object(socket));
                agent_pool_key_present(rt, agent, "sockets", &origin, true);
                agent_pool_key_present(rt, agent, "freeSockets", &origin, false);
                (socket, reused_socket)
            }
        };

        let create_connection = rt.object_get(agent, "createConnection");
        let default_create_connection = rt.object_get(agent, AGENT_DEFAULT_CREATE_CONNECTION_SLOT);
        let is_default_hook = matches!(
            (&create_connection, &default_create_connection),
            (Value::Object(left), Value::Object(right)) if left == right
        );
        if !reused_socket && rt.is_callable(&create_connection) && !is_default_hook {
            if let Some((_, host, port, _)) = crate::http_client::parse_url(&url) {
                let options = new_object(rt);
                let _roots = rt.push_temporary_value_roots(&[
                    Value::Object(agent),
                    Value::Object(options),
                    create_connection.clone(),
                ]);
                rt.object_set(
                    options,
                    "host".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
                );
                rt.object_set(options, "port".into(), Value::Number(port as f64));
                rt.object_set(options, "keepAlive".into(), Value::Boolean(keep_alive));
                if keep_alive {
                    let initial_delay = match rt.object_get(agent, "keepAliveMsecs") {
                        Value::Number(delay) if delay.is_finite() && delay >= 0.0 => delay,
                        _ => 1_000.0,
                    };
                    rt.object_set(
                        options,
                        "keepAliveInitialDelay".into(),
                        Value::Number(initial_delay),
                    );
                }
                match rt.call_function(
                    create_connection,
                    Value::Object(agent),
                    vec![Value::Object(options)],
                )? {
                    Value::Object(custom_socket) => {
                        agent_forget_socket_member(rt, agent, &origin, socket);

                        let destroy = rt.spec_get(&Value::Object(socket), "destroy")?;
                        if rt.is_callable(&destroy) {
                            let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
                        }
                        rt.set_engine_sentinel(
                            custom_socket,
                            "__cruft_http_agent_owner",
                            Value::Object(agent),
                        );
                        rt.set_engine_sentinel(
                            custom_socket,
                            SOCKET_POOL_NAME_SLOT,
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                origin.clone(),
                            ))),
                        );
                        rt.set_engine_sentinel(
                            custom_socket,
                            SOCKET_FREE_SLOT,
                            Value::Boolean(false),
                        );
                        rt.set_engine_sentinel(
                            custom_socket,
                            AGENT_CUSTOM_TRANSPORT_SLOT,
                            Value::Boolean(true),
                        );
                        let pool = agent_socket_pool(rt, agent, &origin);
                        let len = rt.array_length(pool);
                        rt.object_set(pool, len.to_string(), Value::Object(custom_socket));
                        rt.object_set(pool, "length".into(), Value::Number((len + 1) as f64));
                        socket = custom_socket;
                        custom_agent_transport = Some((agent, socket));
                    }
                    other => {
                        return Err(RuntimeError::TypeError(format!(
                            "Agent createConnection returned {}, not a socket",
                            value_to_string(rt, &other)?
                        )));
                    }
                }
            }
        }
        rt.set_engine_sentinel(socket, "__cruft_http_agent_owner", Value::Object(agent));
        rt.object_set(this, "socket".into(), Value::Object(socket));
        rt.object_set(this, "connection".into(), Value::Object(socket));
        rt.set_engine_sentinel(this, CLIENT_SOCKET_SLOT, Value::Object(socket));

        agent_pool_key_present(rt, agent, "sockets", &origin, true);
        agent_pool_key_present(rt, agent, "freeSockets", &origin, false);
        if matches!(
            rt.object_get(socket, AGENT_CUSTOM_TRANSPORT_SLOT),
            Value::Boolean(true)
        ) {
            custom_agent_transport = Some((agent, socket));
        }
        rt.object_set(this, "reusedSocket".into(), Value::Boolean(reused_socket));

        let timeout_ms = match rt.object_get(this, "__cruft_request_option_timeout") {
            Value::Number(timeout) if timeout.is_finite() && timeout > 0.0 => timeout,
            _ => match rt.object_get(agent, "options") {
                Value::Object(options) => match rt.spec_get(&Value::Object(options), "timeout")? {
                    Value::Number(timeout) if timeout.is_finite() && timeout > 0.0 => timeout,
                    _ => 0.0,
                },
                _ => 0.0,
            },
        };
        let request_timeout = matches!(
            rt.object_get(this, "__cruft_request_timeout_value"),
            Value::Number(timeout) if timeout > 0.0
        );

        if let Value::Number(timeout) = rt.object_get(this, "__cruft_request_option_timeout") {
            let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
            if rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(socket),
                    vec![Value::Number(timeout)],
                )?;
            }

            let request_set_timeout = rt.spec_get(&Value::Object(this), "setTimeout")?;
            if rt.is_callable(&request_set_timeout) {
                rt.call_function(
                    request_set_timeout,
                    Value::Object(this),
                    vec![Value::Number(timeout)],
                )?;
            }
        }

        if request_timeout {
            client_install_request_connect_timeout(rt, this, socket)?;
        }
        if timeout_ms > 0.0 {
            let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
            if rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(socket),
                    vec![Value::Number(timeout_ms)],
                )?;
            }
            if timeout_ms > 0.0
                && !matches!(
                    rt.object_get(socket, "__cruft_agent_timeout_listener"),
                    Value::Object(_)
                )
            {
                let timeout_agent = agent;
                let timeout_socket = socket;
                let timeout_origin = origin.clone();
                let on_timeout =
                    crate::register::make_callable(rt, "http.agent.onTimeout", move |rt, _args| {
                        agent_forget_socket_member(
                            rt,
                            timeout_agent,
                            &timeout_origin,
                            timeout_socket,
                        );
                        let destroy = rt.spec_get(&Value::Object(timeout_socket), "destroy")?;
                        if rt.is_callable(&destroy) {
                            let _ = rt.call_function(
                                destroy,
                                Value::Object(timeout_socket),
                                Vec::new(),
                            );
                        }
                        Ok(Value::Undefined)
                    });
                let on = rt.spec_get(&Value::Object(socket), "on")?;
                if rt.is_callable(&on) {
                    rt.call_function(
                        on,
                        Value::Object(socket),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "timeout",
                            ))),
                            Value::Object(on_timeout),
                        ],
                    )?;
                }
                rt.set_engine_sentinel(
                    socket,
                    "__cruft_agent_timeout_listener",
                    Value::Object(on_timeout),
                );
            }

            let provisional_forwarder = rt.object_get(this, "__cruft_request_timeout_forwarder");
            if rt.is_callable(&provisional_forwarder) {
                let remove_listener = rt.spec_get(&Value::Object(socket), "removeListener")?;
                if rt.is_callable(&remove_listener) {
                    rt.call_function(
                        remove_listener,
                        Value::Object(socket),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "timeout",
                            ))),
                            provisional_forwarder,
                        ],
                    )?;
                }
                rt.set_engine_sentinel(this, "__cruft_request_timeout_forwarder", Value::Undefined);
                rt.set_engine_sentinel(
                    this,
                    "__cruft_request_timeout_listener",
                    Value::Boolean(false),
                );
            }
            let request = this;
            let timeout_cb = crate::register::make_callable(
                rt,
                "http.request.emitRequestTimeout",
                move |rt, _args| {
                    client_emit_timeout_once(rt, request)?;
                    Ok(Value::Undefined)
                },
            );
            rt.object_set(this, "timeoutCb".into(), Value::Object(timeout_cb));
            let on = rt.spec_get(&Value::Object(socket), "on")?;
            if rt.is_callable(&on) {
                rt.call_function(
                    on,
                    Value::Object(socket),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("timeout"))),
                        Value::Object(timeout_cb),
                    ],
                )?;
            }
        }

        if !matches!(rt.object_get(this, "__cruft_http_agent"), Value::Object(_)) {
            client_emit_socket_once(rt, this, socket)?;
        }
    } else if !matches!(rt.object_get(this, CLIENT_SOCKET_SLOT), Value::Object(_)) {

        rt.materialize_lazy_host_module("net");
        let socket = match rt.global_get("net") {
            Value::Object(net) => match rt.spec_get(&Value::Object(net), "Socket")? {
                ctor if rt.is_callable(&ctor) => {
                    match rt.call_function(ctor, Value::Undefined, Vec::new())? {
                        Value::Object(socket) => socket,
                        _ => new_object(rt),
                    }
                }
                _ => new_object(rt),
            },
            _ => new_object(rt),
        };
        rt.object_set(this, "socket".into(), Value::Object(socket));
        rt.object_set(this, "connection".into(), Value::Object(socket));
        rt.set_engine_sentinel(this, CLIENT_SOCKET_SLOT, Value::Object(socket));
        rt.object_set(socket, "_httpMessage".into(), Value::Object(this));
        if let Value::Number(timeout) = rt.object_get(this, "__cruft_request_option_timeout") {
            let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
            if rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(socket),
                    vec![Value::Number(timeout)],
                )?;
            }
        }
        rt.set_engine_sentinel(this, "__cruft_socket_emitted", Value::Boolean(true));
        emit_res_event(rt, this, "socket", vec![Value::Object(socket)])?;
        let request = this;
        rt.enqueue_microtask_rooted(
            "http.client.socket.connect",
            vec![request, socket],
            move |rt| {
                rt.set_engine_sentinel(
                    request,
                    "__cruft_http_socket_connected",
                    Value::Boolean(true),
                );
                if let Value::Number(timeout) =
                    rt.object_get(request, "__cruft_request_timeout_value")
                {
                    let set_timeout = rt.spec_get(&Value::Object(request), "setTimeout")?;
                    if rt.is_callable(&set_timeout) {
                        rt.call_function(
                            set_timeout,
                            Value::Object(request),
                            vec![Value::Number(timeout)],
                        )?;
                    }
                }
                crate::net::net_emit(rt, socket, "connect", Vec::new());
                Ok(())
            },
        );
    }
    let method = match rt.object_get(this, "__cruft_method") {
        Value::String(s) => s.to_string(),
        _ => "GET".to_string(),
    };
    let body = client_request_body_bytes(rt, this);
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Value::Object(raw) = rt.object_get(this, CLIENT_RAW_HEADERS_SLOT) {
        for index in 0..rt.array_length(raw) {
            let Value::Object(pair) = rt.object_get(raw, &index.to_string()) else {
                continue;
            };
            let name = rt.object_get(pair, "0");
            let value = rt.object_get(pair, "1");
            if !matches!(name, Value::Undefined) && !matches!(value, Value::Undefined) {
                headers.push((value_to_string(rt, &name)?, value_to_string(rt, &value)?));
            }
        }
    } else if let Value::Object(h) = rt.object_get(this, "__cruft_headers") {

        let mut emitted = std::collections::HashSet::new();
        for k in rt.ordinary_own_enumerable_string_keys(h) {
            if !emitted.insert(k.to_ascii_lowercase()) {
                continue;
            }
            let v = rt.object_get(h, &k);
            match v {
                Value::Undefined => {}

                Value::Object(values) if is_js_array(rt, values) => {
                    for index in 0..rt.array_length(values) {
                        let item = rt.object_get(values, &index.to_string());
                        if !matches!(item, Value::Undefined) {
                            headers.push((k.clone(), value_to_string(rt, &item)?));
                        }
                    }
                }
                v => headers.push((k, value_to_string(rt, &v)?)),
            }
        }
    }

    if matches!(
        rt.object_get(this, "__cruft_agent_disabled"),
        Value::Boolean(true)
    ) && !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("connection"))
    {
        headers.push(("Connection".into(), "close".into()));
    }

    let stream_request_body = matches!(rt.object_get(this, "__cruft_http_agent"), Value::Object(_))
        && !method.eq_ignore_ascii_case("CONNECT")
        && !matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true))
        && !headers.iter().any(|(name, _)| {
            name.eq_ignore_ascii_case("content-length")
                || name.eq_ignore_ascii_case("transfer-encoding")
        });
    if stream_request_body {
        headers.push(("Transfer-Encoding".into(), "chunked".into()));
    }
    let (mut scheme, mut host, mut port, parsed_target) = match crate::http_client::parse_url(&url)
    {
        Some(t) => t,
        None => {
            emit_res_event(
                rt,
                this,
                "error",
                vec![Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(format!("invalid URL '{url}'")),
                ))],
            )?;
            return Ok(());
        }
    };

    let target = match rt.object_get(this, "__cruft_client_path") {
        Value::String(path) => path.to_string(),
        _ => parsed_target,
    };
    if let Value::String(path) = rt.object_get(this, "__cruft_socket_path") {
        scheme = "unix".to_string();
        host = path.to_string();
        port = 0;
    }
    if let Value::Object(lookup) = rt.object_get(this, "__cruft_lookup") {
        if !matches!(
            rt.object_get(this, "__cruft_lookup_started"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(this, "__cruft_lookup_started", Value::Boolean(true));
            let request = this;
            let auto_select = matches!(
                rt.object_get(request, "__cruft_auto_select_family"),
                Value::Boolean(true)
            );
            let lookup_root_key = next_pending_client_req_root_key();
            let callback_root_key = lookup_root_key.clone();
            let callback =
                crate::register::make_callable(rt, "http.request.lookup", move |rt, args| {
                    let error = args.first().cloned().unwrap_or(Value::Undefined);
                    if !matches!(error, Value::Undefined | Value::Null) {

                        rt.release_host_roots(&callback_root_key);
                        let emit = crate::register::make_callable(
                            rt,
                            "http.request.lookupError",
                            move |rt, _args| {
                                emit_res_event(rt, request, "error", vec![error.clone()])?;
                                Ok(Value::Undefined)
                            },
                        );
                        let process = match rt.global_get("__cruft_node_process") {
                            Value::Object(process) => Some(process),
                            _ => match rt.global_get("process") {
                                Value::Object(process) => Some(process),
                                _ => None,
                            },
                        };
                        let next_tick = process
                            .map(|process| rt.object_get(process, "nextTick"))
                            .unwrap_or(Value::Undefined);
                        if rt.is_callable(&next_tick) {
                            rt.call_function(
                                next_tick,
                                Value::Undefined,
                                vec![Value::Object(emit)],
                            )?;
                        } else {
                            rt.call_function(Value::Object(emit), Value::Undefined, Vec::new())?;
                        }
                        return Ok(Value::Undefined);
                    }

                    let address = if matches!(args.get(1), Some(Value::Object(_))) {
                        let Value::Object(entries) =
                            args.get(1).cloned().unwrap_or(Value::Undefined)
                        else {
                            let error = client_error_value(
                                rt,
                                "lookup callback returned no address candidates".into(),
                            );
                            emit_res_event(rt, request, "error", vec![error])?;
                            rt.release_host_roots(&callback_root_key);
                            return Ok(Value::Undefined);
                        };
                        let values = rt.alloc_object(rusty_js_runtime::Object::new_array());
                        let mut count = 0usize;
                        for index in 0..16 {
                            let Value::Object(entry) = rt.object_get(entries, &index.to_string())
                            else {
                                break;
                            };
                            let Value::String(address) = rt.object_get(entry, "address") else {
                                let error = client_error_value(
                                    rt,
                                    "lookup callback returned an invalid address candidate".into(),
                                );
                                emit_res_event(rt, request, "error", vec![error])?;
                                rt.release_host_roots(&callback_root_key);
                                return Ok(Value::Undefined);
                            };
                            rt.object_set(values, count.to_string(), Value::String(address));
                            count += 1;
                        }
                        if count == 0 {
                            let error = client_error_value(
                                rt,
                                "lookup callback returned no address candidates".into(),
                            );
                            emit_res_event(rt, request, "error", vec![error])?;
                            rt.release_host_roots(&callback_root_key);
                            return Ok(Value::Undefined);
                        }
                        rt.object_set(values, "length".into(), Value::Number(count as f64));
                        Value::Object(values)
                    } else {
                        let Value::String(address) =
                            args.get(1).cloned().unwrap_or(Value::Undefined)
                        else {
                            let error = client_error_value(
                                rt,
                                "lookup callback returned no address".into(),
                            );
                            emit_res_event(rt, request, "error", vec![error])?;
                            rt.release_host_roots(&callback_root_key);
                            return Ok(Value::Undefined);
                        };
                        Value::String(address)
                    };
                    rt.set_engine_sentinel(request, "__cruft_lookup_address", address);
                    rt.set_engine_sentinel(request, "__cruft_dispatched", Value::Boolean(false));
                    rt.release_host_roots(&callback_root_key);
                    client_request_dispatch(rt, request)?;
                    Ok(Value::Undefined)
                });

            let lookup_options = new_object(rt);
            let family = match rt.object_get(request, "__cruft_lookup_family") {
                Value::Number(f) if f == 4.0 || f == 6.0 => Some(f),
                _ => None,
            };
            let mut hints = match rt.object_get(request, "__cruft_lookup_hints") {
                Value::Number(h) if h.is_finite() => h,
                _ => 0.0,
            };
            if let Some(family) = family {
                rt.object_set(lookup_options, "family".into(), Value::Number(family));
            } else if hints == 0.0 {
                hints = 32.0;
            }
            rt.object_set(lookup_options, "hints".into(), Value::Number(hints));
            let auto_select_off = matches!(
                rt.object_get(request, "__cruft_auto_select_family_off"),
                Value::Boolean(true)
            );
            if auto_select || (family.is_none() && !auto_select_off) {
                rt.object_set(lookup_options, "all".into(), Value::Boolean(true));
            }
            rt.retain_host_roots(
                lookup_root_key,
                vec![Value::Object(request), Value::Object(callback)],
            );
            rt.call_function(
                Value::Object(lookup),
                Value::Undefined,
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        host.clone(),
                    ))),
                    Value::Object(lookup_options),
                    Value::Object(callback),
                ],
            )?;
            return Ok(());
        }
    }
    crate::net::require_node_net_permission(rt)?;
    let caller = caller_module_id(rt);
    if let Err(e) = rt.caps.require_net(
        &caps::Net::none(),
        caps::NetOp::Connect {
            host: host.clone(),
            port,
        },
        &caller,
    ) {
        let ev = client_error_value(rt, e.to_string());
        emit_res_event(rt, this, "error", vec![ev])?;
        return Ok(());
    }
    let wire_body = if stream_request_body {
        chunk_frame(&body)
    } else {
        body.clone()
    };

    let mut headers = headers;
    let set_default_headers = !matches!(
        rt.object_get(this, "__cruft_set_default_headers"),
        Value::Boolean(false)
    );
    let set_host = !matches!(
        rt.object_get(this, "__cruft_set_host"),
        Value::Boolean(false)
    );
    if set_host && scheme != "unix" && !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("host"))
    {
        let default_port = if scheme == "https" { 443 } else { 80 };

        let host_value = if method.eq_ignore_ascii_case("CONNECT") && !target.starts_with('/') {
            target.clone()
        } else if port == default_port {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        headers.push(("Host".to_string(), host_value));
    }
    let reqbytes = match crate::http_client::try_build_request_with_defaults(
        &method,
        &target,
        &host,
        port,
        &headers,
        &wire_body,
        set_default_headers,
        set_host,
    ) {
        Ok(bytes) => bytes,
        Err(e) => {
            let ev = client_error_value(rt, e);
            emit_res_event(rt, this, "error", vec![ev])?;
            return Ok(());
        }
    };
    if stream_request_body {
        rt.set_engine_sentinel(
            this,
            "__cruft_client_chunked_body_open",
            Value::Boolean(true),
        );
    }
    let transport_hosts = match rt.object_get(this, "__cruft_lookup_address") {
        Value::Object(addresses) => (0..16)
            .filter_map(|index| match rt.object_get(addresses, &index.to_string()) {
                Value::String(address) => Some(address.to_string()),
                _ => None,
            })
            .collect(),
        Value::String(address) => vec![address.to_string()],
        _ => vec![host.clone()],
    };
    let transport_host = transport_hosts
        .first()
        .cloned()
        .unwrap_or_else(|| host.clone());
    let use_candidate_transport = transport_hosts.len() > 1;
    let insecure = matches!(
        rt.object_get(this, "__cruft_insecure"),
        Value::Boolean(true)
    );
    let ca_pem = match rt.object_get(this, "__cruft_ca") {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    };
    let server_name = match rt.object_get(this, "__cruft_servername") {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => https_server_name_from_host_header(rt, this)?,
    };
    let protocol_bounds = match (
        rt.object_get(this, "__cruft_tls_min_version"),
        rt.object_get(this, "__cruft_tls_max_version"),
    ) {
        (Value::Number(min), Value::Number(max)) => Some((min as u16, max as u16)),
        _ => None,
    };
    let (named_group, fallback_named_group) = match (
        rt.object_get(this, "__cruft_tls_named_group"),
        rt.object_get(this, "__cruft_tls_fallback_named_group"),
    ) {
        (Value::Number(group), Value::Number(fallback)) => (group as u16, Some(fallback as u16)),
        (Value::Number(group), _) => (group as u16, None),
        _ => (
            rusty_tls::driver::DEFAULT_KEY_SHARE_GROUP,
            Some(rusty_tls::driver::DEFAULT_KEY_SHARE_FALLBACK),
        ),
    };
    let default_hrr_profile = matches!(
        rt.object_get(this, "__cruft_tls_default_hrr_profile"),
        Value::Boolean(true)
    );
    let excluded_cipher_suite_mask =
        match rt.object_get(this, "__cruft_tls_excluded_cipher_suite_mask") {
            Value::Number(mask) if mask.is_finite() && (0.0..=u8::MAX as f64).contains(&mask) => {
                mask as u8
            }
            _ => 0,
        };
    let cache_tls13_ticket = !matches!(
        rt.object_get(this, "__cruft_tls_session_cache"),
        Value::Boolean(false)
    );
    let tls13_cache_capacity = match rt.object_get(this, "__cruft_tls_session_cache_capacity") {
        Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => {
            capacity.floor() as usize
        }
        _ => 100,
    };
    let tls13_cache_scope = match rt.object_get(this, "__cruft_tls_session_cache_scope") {
        Value::Number(scope) if scope.is_finite() && scope >= 0.0 => scope as u32,
        _ => 0,
    };
    let max_idle_per_host = match rt.object_get(this, "__cruft_http_agent") {

        Value::Object(agent)
            if !matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true)) =>
        {
            0
        }
        Value::Object(agent) => match rt.object_get(agent, "maxFreeSockets") {
            Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => {
                capacity.floor() as usize
            }
            _ => 16,
        },
        _ => 16,
    };
    let max_total_idle = match rt.object_get(this, "__cruft_http_agent") {
        Value::Object(agent) => match rt.object_get(agent, "maxTotalSockets") {
            Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => {
                capacity.floor() as usize
            }
            _ => usize::MAX,
        },
        _ => usize::MAX,
    };
    let (http_agent_scope, http_keep_alive) = match rt.object_get(this, "__cruft_http_agent") {
        Value::Object(agent) => (
            agent.0,
            matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true)),
        ),
        _ => (0, false),
    };
    let http_agent_socket_id = match rt.object_get(this, CLIENT_SOCKET_SLOT) {
        Value::Object(socket) => socket.0,
        _ => 0,
    };

    let max_header_bytes = client_max_header_bytes(rt, this);

    let local_bind = {
        let local_ip = match rt.object_get(this, "__cruft_local_address") {
            Value::String(text) => text.as_str().parse::<std::net::IpAddr>().ok(),
            _ => None,
        };
        let local_port = match rt.object_get(this, "__cruft_local_port") {
            Value::Number(port) if port.is_finite() && (0.0..=65535.0).contains(&port) => {
                Some(port as u16)
            }
            _ => None,
        };
        (local_ip.is_some() || local_port.is_some()).then_some((local_ip, local_port))
    };
    let idle_reuse_fifo = matches!(
        rt.object_get(this, "__cruft_http_agent"),
        Value::Object(agent) if matches!(rt.object_get(agent, "scheduling"), Value::String(ref scheduling) if scheduling.as_str() == "fifo")
    );
    let check_server_identity = rt.object_get(this, "__cruft_check_server_identity");
    let alpn_protocols = match rt.object_get(this, "__cruft_alpn_protocols") {
        Value::String(s) => {
            let protocols = s
                .as_str()
                .split('\n')
                .filter(|protocol| !protocol.is_empty())
                .map(|protocol| protocol.as_bytes().to_vec())
                .collect::<Vec<_>>();
            (!protocols.is_empty()).then_some(protocols)
        }
        _ => None,
    };
    let realm = rt.current_realm;
    let strict_response_headers = !matches!(
        rt.object_get(this, HEADER_VALIDATION_SLOT),
        Value::String(mode) if matches!(mode.as_str(), "relaxed" | "insecure")
    );

    let is_head = method.eq_ignore_ascii_case("HEAD");
    if let Some((agent, socket)) = custom_agent_transport {

        start_custom_agent_transport(rt, this, socket, reqbytes, realm, strict_response_headers)?;
        client_schedule_socket_once(rt, this, socket)?;
        refresh_agent_total_socket_count(rt, agent);
        return Ok(());
    }
    if matches!(
        rt.object_get(this, REQUEST_CUSTOM_TRANSPORT_SLOT),
        Value::Boolean(true)
    ) {
        if let Value::Object(socket) = rt.object_get(this, CLIENT_SOCKET_SLOT) {
            start_custom_agent_transport(
                rt,
                this,
                socket,
                reqbytes,
                realm,
                strict_response_headers,
            )?;
            client_schedule_socket_once(rt, this, socket)?;
            return Ok(());
        }
    }

    if std::env::var_os("CRUFT_HTTP_CLIENT_READ_TRACE").is_some() {
        eprintln!(
            "[http-agent-bridge-gate] scheme={scheme} has_agent={}",
            matches!(rt.object_get(this, "__cruft_http_agent"), Value::Object(_))
        );
    }
    if (scheme == "http" || scheme == "unix") && !use_candidate_transport {
        if let (Value::Object(agent), Value::Object(socket)) = (
            rt.object_get(this, "__cruft_http_agent"),
            rt.object_get(this, CLIENT_SOCKET_SLOT),
        ) {
            let reused = matches!(rt.object_get(this, "reusedSocket"), Value::Boolean(true));
            let bridge_ready = if reused {
                http_agent_claim_idle_plain_stream(rt, socket, realm)?
            } else if matches!(
                rt.object_get(this, "__cruft_http_agent_connect_started"),
                Value::Boolean(true)
            ) {
                true
            } else {
                let options = new_object(rt);
                if let Value::String(socket_path) = rt.object_get(this, "__cruft_socket_path") {
                    rt.object_set(options, "path".into(), Value::String(socket_path));
                } else {
                    rt.object_set(
                        options,
                        "host".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            transport_host.clone(),
                        ))),
                    );
                    rt.object_set(options, "port".into(), Value::Number(port as f64));
                }
                let connect = rt.spec_get(&Value::Object(socket), "connect")?;
                if !rt.is_callable(&connect) {
                    return Err(RuntimeError::TypeError(
                        "default Agent socket has no connect()".into(),
                    ));
                }
                rt.call_function(connect, Value::Object(socket), vec![Value::Object(options)])?;
                true
            };
            if bridge_ready {
                rt.set_engine_sentinel(
                    socket,
                    AGENT_DEFAULT_BRIDGE_STREAM_SLOT,
                    Value::Boolean(true),
                );
                rt.set_engine_sentinel(
                    this,
                    "__cruft_http_default_agent_transport",
                    Value::Boolean(true),
                );
                start_custom_agent_transport(
                    rt,
                    this,
                    socket,
                    reqbytes,
                    realm,
                    strict_response_headers,
                )?;
                client_schedule_socket_once(rt, this, socket)?;
                refresh_agent_total_socket_count(rt, agent);
                return Ok(());
            }
        }
    }
    if let Value::Object(socket) = rt.object_get(this, CLIENT_SOCKET_SLOT) {
        client_emit_socket_once(rt, this, socket)?;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let wake = rt.agent_wake_handle();
    let has_custom_check_server_identity = rt.is_callable(&check_server_identity);
    let default_ca_override = crate::tls::default_ca_override(rt);
    std::thread::spawn(move || {
        let identity_tx = tx.clone();
        let identity_wake = wake.clone();
        let identity_gate = |cert: Option<rusty_x509::Certificate>| -> Result<(), String> {
            let (decision_tx, decision_rx) = std::sync::mpsc::channel();
            identity_tx
                .send(ClientMsg::TlsPeerCertificate(cert, decision_tx))
                .map_err(|_| "https checkServerIdentity channel closed".to_string())?;
            notify_agent_wake(&identity_wake);
            decision_rx
                .recv()
                .unwrap_or_else(|_| Err("https checkServerIdentity decision channel closed".into()))
        };
        let gate: Option<&dyn Fn(Option<rusty_x509::Certificate>) -> Result<(), String>> =
            has_custom_check_server_identity.then_some(&identity_gate);
        let mut result = Err("no HTTP transport candidates".to_string());
        for (index, candidate) in transport_hosts.iter().enumerate() {
            result = crate::http_client::with_dial_options(local_bind, max_header_bytes, || {
                crate::http_client::round_trip_streaming_with_identity_gate_and_default_ca_override(
                    &scheme,
                    candidate,
                    port,
                    &reqbytes,
                    insecure,
                    ca_pem.as_deref(),
                    server_name.as_deref(),
                    protocol_bounds,
                    gate,
                    alpn_protocols.clone(),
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
                    excluded_cipher_suite_mask,
                    default_ca_override.as_deref(),
                    Some(worker_cancel.as_ref()),
                )
            });
            match &result {
                Ok(_) => break,
                Err(error)
                    if index + 1 < transport_hosts.len()
                        && (error.starts_with("connect:")
                            || error == "tls connect: TLS record authentication failed") => {}
                Err(_) => break,
            }
        }
        match result {
            Ok(mut s) => {
                if strict_response_headers && response_head_has_strictly_invalid_value(&s.head) {
                    let _ = tx.send(ClientMsg::Err(
                        "invalid header value byte".to_string(),
                        None,
                    ));
                    notify_agent_wake(&wake);
                    return;
                }
                for interim in s.take_informational() {
                    let _ = tx.send(ClientMsg::Information(interim));
                }
                if s.head.status == 101 {
                    if let Some(stream_id) = s.take_plain_upgrade_stream() {
                        let _ = tx.send(ClientMsg::Upgrade(s.head.clone(), stream_id, Vec::new()));
                        notify_agent_wake(&wake);
                        return;
                    }
                }
                if tx
                    .send(ClientMsg::Head(
                        s.head.clone(),
                        s.selected_alpn.clone(),
                        s.session_material.clone(),
                        s.take_tls13_session_materials(),
                        s.tls12,
                        s.session_reused,
                        s.cipher_suite,
                        s.selected_group,
                        s.local_finished.clone(),
                        s.peer_finished.clone(),
                        s.peer_certificate.clone(),
                        s.peer_verification_error,
                        s.peer_addr,
                    ))
                    .is_err()
                {
                    return;
                }
                if !s.keylog.is_empty() {
                    let _ = tx.send(ClientMsg::Keylog(std::mem::take(&mut s.keylog)));
                }
                notify_agent_wake(&wake);
                if is_head {
                    let _ = tx.send(ClientMsg::End(None));
                    notify_agent_wake(&wake);
                    return;
                }
                loop {
                    match s.next_chunk_cancelled(Some(worker_cancel.as_ref())) {
                        Ok(Some(c)) => {
                            if tx.send(ClientMsg::Chunk(c)).is_err() {
                                return;
                            }
                            notify_agent_wake(&wake);
                        }
                        Ok(None) => {
                            let tr = s.trailers();
                            if !tr.is_empty() {
                                let _ = tx.send(ClientMsg::Trailers(tr));
                                notify_agent_wake(&wake);
                            }
                            let _ = tx.send(ClientMsg::End(s.take_plain_idle_stream()));
                            notify_agent_wake(&wake);
                            return;
                        }
                        Err(e) => {
                            let _ = tx.send(if e == crate::http_client::INVALID_RESPONSE_START {
                                ClientMsg::ParserErr
                            } else {
                                ClientMsg::Err(e, None)
                            });
                            notify_agent_wake(&wake);
                            return;
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(if e == crate::http_client::INVALID_RESPONSE_START {
                    ClientMsg::ParserErr
                } else {
                    ClientMsg::Err(e, None)
                });
                notify_agent_wake(&wake);
            }
        }
    });
    let async_context = rt.als_context_snapshot();
    let mut roots = vec![Value::Object(this)];
    if rt.is_callable(&check_server_identity) {
        roots.push(check_server_identity);
    }
    roots.extend(async_context.keys().copied().map(Value::Object));
    roots.extend(async_context.values().cloned());
    let root_key = next_pending_client_req_root_key();
    rt.retain_host_roots(root_key.clone(), roots);
    PENDING_CLIENT_REQS.with(|v| {
        v.borrow_mut().push(Some(PendingClientReq {
            agent_id: rt.agent_id(),
            rx,
            request: this,
            realm,
            root_key,
            res: None,
            async_context,
            cancel,
        }));
    });
    if let Value::Object(agent) = rt.object_get(this, "__cruft_http_agent") {
        refresh_agent_total_socket_count(rt, agent);
    }
    Ok(())
}

fn ensure_client_request_proto(rt: &mut Runtime) -> ObjectRef {
    if let Some(Value::Object(p)) = rt.engine_helpers.get("__host_http_creq_proto").cloned() {
        return p;
    }
    let proto = new_object(rt);
    register_method(rt, proto, "_implicitHeader", |_rt, _args| {
        Ok(Value::Undefined)
    });
    register_method(rt, proto, "write", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };

        if let Some(v) = args.first() {
            if !matches!(v, Value::Null | Value::Undefined) {
                let bytes = value_to_bytes(rt, v)?;
                let chunked_open = matches!(
                    rt.object_get(this, "__cruft_client_chunked_body_open"),
                    Value::Boolean(true)
                );
                if chunked_open {
                    if let Value::Object(socket) = rt.object_get(this, CLIENT_SOCKET_SLOT) {
                        let write = rt.spec_get(&Value::Object(socket), "write")?;
                        if rt.is_callable(&write) {
                            let frame = http_buffer_from_bytes(rt, &chunk_frame(&bytes));
                            rt.call_function(write, Value::Object(socket), vec![frame])?;
                        }
                    }
                    let accepted = http_outgoing_write_admitted(rt, this, bytes.len());
                    if let Some(callback) = args
                        .iter()
                        .rev()
                        .find(|value| rt.is_callable(value))
                        .cloned()
                    {
                        let callback_root = match callback {
                            Value::Object(root) => root,
                            _ => return Ok(Value::Boolean(accepted)),
                        };
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "http.client_request.write callback",
                            vec![this, callback_root],
                            move |rt| {
                                rt.call_function(
                                    Value::Object(callback_root),
                                    Value::Object(this),
                                    Vec::new(),
                                )?;
                                Ok(())
                            },
                        );
                    }
                    return Ok(Value::Boolean(accepted));
                }
                let body_len = client_request_append_body(rt, this, v)?;

                let declared_cl = match rt.object_get(this, "__cruft_headers") {
                    Value::Object(headers) => {
                        let cl = match rt.object_get(headers, "Content-Length") {
                            Value::Undefined => rt.object_get(headers, "content-length"),
                            v => v,
                        };
                        match cl {
                            Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n as usize),
                            Value::String(s) => s.as_str().trim().parse::<usize>().ok(),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let body_complete = declared_cl.is_some_and(|cl| body_len >= cl);
                let dispatch_on_write = matches!(
                    rt.object_get(this, "__cruft_dispatch_on_write"),
                    Value::Boolean(true)
                );
                if body_complete || dispatch_on_write {
                    client_request_dispatch(rt, this)?;
                }
                let accepted = http_outgoing_write_admitted(rt, this, bytes.len());
                if let Some(callback) = args
                    .iter()
                    .rev()
                    .find(|value| rt.is_callable(value))
                    .cloned()
                {
                    let callback_root = match callback {
                        Value::Object(root) => root,
                        _ => return Ok(Value::Boolean(accepted)),
                    };
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "http.client_request.write callback",
                        vec![this, callback_root],
                        move |rt| {
                            rt.call_function(
                                Value::Object(callback_root),
                                Value::Object(this),
                                Vec::new(),
                            )?;
                            Ok(())
                        },
                    );
                }
                return Ok(Value::Boolean(accepted));
            }
        }
        Ok(Value::Boolean(true))
    });
    register_method(rt, proto, "setHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        if let (Some(n), Some(v)) = (args.first(), args.get(1)) {
            rt.set_engine_sentinel(this, CLIENT_RAW_HEADERS_SLOT, Value::Undefined);
            let name = value_to_string(rt, n)?;
            validate_outgoing_header_value(rt, this, &name, v)?;

            let value = match v {
                Value::Object(values) if is_js_array(rt, *values) => v.clone(),
                _ => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    value_to_string(rt, v)?,
                ))),
            };
            if let Value::Object(h) = rt.object_get(this, "__cruft_headers") {
                let lower = name.to_ascii_lowercase();
                rt.object_set(h, name, value.clone());
                rt.object_set(h, lower, value);
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, proto, "appendHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let (Some(name), Some(value)) = (args.first(), args.get(1)) else {
            return Ok(rt.current_this());
        };
        rt.set_engine_sentinel(this, CLIENT_RAW_HEADERS_SLOT, Value::Undefined);
        let name = value_to_string(rt, name)?;
        validate_outgoing_header_value(rt, this, &name, value)?;
        let value = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            value_to_string(rt, value)?,
        )));
        if let Value::Object(headers) = rt.object_get(this, "__cruft_headers") {
            let lower = name.to_ascii_lowercase();
            match rt.object_get(headers, &lower) {
                Value::Undefined => {
                    rt.object_set(headers, name.clone(), value.clone());
                    rt.object_set(headers, lower, value);
                }
                Value::Object(values) if is_js_array(rt, values) => {
                    let index = rt.array_length(values);
                    rt.object_set(values, index.to_string(), value);
                    rt.object_set(values, "length".into(), Value::Number((index + 1) as f64));
                }
                current => {
                    let values = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.object_set(values, "0".into(), current);
                    rt.object_set(values, "1".into(), value);
                    rt.object_set(values, "length".into(), Value::Number(2.0));
                    rt.object_set(headers, name, Value::Object(values));
                    rt.object_set(headers, lower, Value::Object(values));
                }
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, proto, "getHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let name = match args.first() {
            Some(v) => value_to_string(rt, v)?,
            None => return Ok(Value::Undefined),
        };
        let headers = match rt.object_get(this, "__cruft_headers") {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let direct = rt.object_get(headers, &name);
        if !matches!(direct, Value::Undefined) {
            return Ok(direct);
        }
        Ok(rt.object_get(headers, &name.to_ascii_lowercase()))
    });

    register_method(rt, proto, "getHeaderNames", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Ok(Value::Object(
                    rt.alloc_object(rusty_js_runtime::Object::new_array()),
                ))
            }
        };
        let names = rt.alloc_object(rusty_js_runtime::Object::new_array());
        let Value::Symbol(symbol) = internal_http_out_headers_symbol(rt)? else {
            return Ok(Value::Object(names));
        };
        let Value::Object(headers) = rt
            .read_property_pk(this, &PropertyKey::Symbol(symbol))
            .unwrap_or(Value::Undefined)
        else {
            return Ok(Value::Object(names));
        };
        let mut length = 0usize;
        for name in rt.ordinary_own_enumerable_string_keys(headers) {
            if matches!(rt.object_get(headers, &name), Value::Object(_)) {
                rt.object_set(
                    names,
                    length.to_string(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(name))),
                );
                length += 1;
            }
        }
        rt.object_set(names, "length".into(), Value::Number(length as f64));
        Ok(Value::Object(names))
    });
    register_method(rt, proto, "getRawHeaderNames", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Ok(Value::Object(
                    rt.alloc_object(rusty_js_runtime::Object::new_array()),
                ))
            }
        };
        let names = rt.alloc_object(rusty_js_runtime::Object::new_array());
        let Value::Symbol(symbol) = internal_http_out_headers_symbol(rt)? else {
            return Ok(Value::Object(names));
        };
        let Value::Object(headers) = rt
            .read_property_pk(this, &PropertyKey::Symbol(symbol))
            .unwrap_or(Value::Undefined)
        else {
            return Ok(Value::Object(names));
        };
        let mut length = 0usize;
        for lower in rt.ordinary_own_enumerable_string_keys(headers) {
            let Value::Object(pair) = rt.object_get(headers, &lower) else {
                continue;
            };
            let raw = value_to_string(rt, &rt.object_get(pair, "0"))?;
            rt.object_set(
                names,
                length.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(raw))),
            );
            length += 1;
        }
        rt.object_set(names, "length".into(), Value::Number(length as f64));
        Ok(Value::Object(names))
    });
    register_method(rt, proto, "hasHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };
        let name = value_to_string(rt, args.first().unwrap_or(&Value::Undefined))?;
        let present = matches!(
            rt.object_get(this, "__cruft_headers"),
            Value::Object(headers) if !matches!(rt.object_get(headers, &name.to_ascii_lowercase()), Value::Undefined)
        );
        Ok(Value::Boolean(present))
    });

    register_method(rt, proto, "removeHeader", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let name = match args.first() {
            Some(v) => value_to_string(rt, v)?,
            None => return Ok(Value::Undefined),
        };
        rt.set_engine_sentinel(this, CLIENT_RAW_HEADERS_SLOT, Value::Undefined);
        if let Value::Object(headers) = rt.object_get(this, "__cruft_headers") {
            rt.object_set(headers, name.clone(), Value::Undefined);
            rt.object_set(headers, name.to_ascii_lowercase(), Value::Undefined);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, proto, "setTimeout", |rt, args| {
        let request = match rt.current_this() {
            Value::Object(request) => request,
            other => return Ok(other),
        };
        let delay = match args.first() {
            Some(Value::Number(delay)) if delay.is_finite() && *delay >= 0.0 => *delay,
            _ => return Ok(Value::Object(request)),
        };
        rt.set_engine_sentinel(
            request,
            "__cruft_request_timeout_value",
            Value::Number(delay),
        );
        let callback = args.get(1).filter(|value| rt.is_callable(value)).cloned();
        if let Some(callback) = callback {
            let once = rt.spec_get(&Value::Object(request), "once")?;
            if rt.is_callable(&once) {
                rt.call_function(
                    once,
                    Value::Object(request),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("timeout"))),
                        callback,
                    ],
                )?;
            }
        }
        if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
            let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;

            let socket_connected = matches!(
                rt.object_get(request, "__cruft_http_socket_connected"),
                Value::Boolean(true)
            );

            let response_started = matches!(
                rt.object_get(request, "__cruft_response_started"),
                Value::Boolean(true)
            );
            if (socket_connected || response_started) && rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(socket),
                    vec![Value::Number(delay)],
                )?;
            }
            if delay > 0.0 && !socket_connected && !response_started {
                client_install_request_connect_timeout(rt, request, socket)?;
            }
            if !matches!(
                rt.object_get(request, "__cruft_request_timeout_listener"),
                Value::Boolean(true)
            ) {
                let forward_request = request;
                let forward = crate::register::make_callable(
                    rt,
                    "http.request.onSocketTimeout",
                    move |rt, _args| {
                        client_emit_timeout_once(rt, forward_request)?;
                        Ok(Value::Undefined)
                    },
                );
                let on = rt.spec_get(&Value::Object(socket), "on")?;
                if rt.is_callable(&on) {
                    rt.call_function(
                        on,
                        Value::Object(socket),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "timeout",
                            ))),
                            Value::Object(forward),
                        ],
                    )?;
                }
                rt.set_engine_sentinel(
                    request,
                    "__cruft_request_timeout_forwarder",
                    Value::Object(forward),
                );
                rt.set_engine_sentinel(
                    request,
                    "__cruft_request_timeout_listener",
                    Value::Boolean(true),
                );
            }
        }
        if delay > 0.0
            && !matches!(
                rt.object_get(request, "__cruft_dispatched"),
                Value::Boolean(true)
            )
            && !matches!(
                rt.object_get(request, "__cruft_request_pre_dispatch_timeout"),
                Value::Object(_)
            )
        {
            let timed_request = request;
            let timeout_callback = crate::register::make_callable(
                rt,
                "http.request.preDispatchTimeout",
                move |rt, _args| {
                    client_emit_timeout_once(rt, timed_request)?;
                    Ok(Value::Undefined)
                },
            );
            let timer = rt.global_get("setTimeout");
            if rt.is_callable(&timer) {
                if let Ok(Value::Object(handle)) = rt.call_function(
                    timer,
                    Value::Undefined,
                    vec![Value::Object(timeout_callback), Value::Number(delay)],
                ) {
                    let unref = rt.object_get(handle, "unref");
                    if rt.is_callable(&unref) {
                        let _ = rt.call_function(unref, Value::Object(handle), Vec::new());
                    }
                    rt.set_engine_sentinel(
                        request,
                        "__cruft_request_pre_dispatch_timeout",
                        Value::Object(handle),
                    );
                }
            }
        }
        Ok(Value::Object(request))
    });
    for noop in [
        "clearTimeout",
        "flushHeaders",
        "setNoDelay",
        "setSocketKeepAlive",

        "cork",
        "uncork",
    ] {
        register_method(rt, proto, noop, |rt, _a| Ok(rt.current_this()));
    }

    register_method(rt, proto, "abort", |rt, _a| {
        if let Value::Object(this) = rt.current_this() {
            let err = client_econnreset_error(rt);
            client_destroy(rt, this, err, true);
        }
        Ok(rt.current_this())
    });

    register_method(rt, proto, "destroy", |rt, a| {
        if let Value::Object(this) = rt.current_this() {
            let err = match a.first() {
                Some(v @ Value::Object(_)) => v.clone(),
                _ => client_econnreset_error(rt),
            };
            client_destroy(rt, this, err, false);
        }
        Ok(rt.current_this())
    });
    register_method(rt, proto, "end", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        rt.object_set(this, "writableEnded".into(), Value::Boolean(true));

        if let Some(v) = args.first() {
            if !rt.is_callable(v) && !matches!(v, Value::Null | Value::Undefined) {
                let bytes = value_to_bytes(rt, v)?;
                let chunked_open = matches!(
                    rt.object_get(this, "__cruft_client_chunked_body_open"),
                    Value::Boolean(true)
                );
                if chunked_open {
                    if let Value::Object(socket) = rt.object_get(this, CLIENT_SOCKET_SLOT) {
                        let write = rt.spec_get(&Value::Object(socket), "write")?;
                        if rt.is_callable(&write) {
                            let frame = http_buffer_from_bytes(rt, &chunk_frame(&bytes));
                            rt.call_function(write, Value::Object(socket), vec![frame])?;
                        }
                    }
                } else {
                    let _ = client_request_append_body(rt, this, v)?;
                }
            }
        }
        if matches!(
            rt.object_get(this, "__cruft_client_chunked_body_open"),
            Value::Boolean(true)
        ) {
            if let Value::Object(socket) = rt.object_get(this, CLIENT_SOCKET_SLOT) {
                let write = rt.spec_get(&Value::Object(socket), "write")?;
                if rt.is_callable(&write) {
                    let term = http_buffer_from_bytes(rt, b"0\r\n\r\n");
                    rt.call_function(write, Value::Object(socket), vec![term])?;
                }
            }
            rt.set_engine_sentinel(
                this,
                "__cruft_client_chunked_body_open",
                Value::Boolean(false),
            );
        }
        client_request_dispatch(rt, this)?;
        if !matches!(
            rt.object_get(this, "__cruft_client_finish_scheduled"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(
                this,
                "__cruft_client_finish_scheduled",
                Value::Boolean(true),
            );
            let callback = args.iter().find(|value| rt.is_callable(value)).cloned();
            let mut roots = vec![this];
            if let Some(Value::Object(callback_root)) = &callback {
                roots.push(*callback_root);
            }
            rt.enqueue_microtask_rooted("http.client.end.finish", roots, move |rt| {
                rt.object_set(this, "writableFinished".into(), Value::Boolean(true));
                emit_res_event(rt, this, "finish", vec![])?;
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

        Ok(Value::Object(this))
    });
    rt.engine_helpers
        .insert("__host_http_creq_proto".into(), Value::Object(proto));
    proto
}

fn percent_decode_lossy(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() + 0 && i + 2 <= bytes.len() - 1 + 1 {
            if let (Some(h), Some(l)) = (
                (bytes.get(i + 1).copied()).and_then(|b| (b as char).to_digit(16)),
                (bytes.get(i + 2).copied()).and_then(|b| (b as char).to_digit(16)),
            ) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn client_request_url_auth(rt: &mut Runtime, target: Option<&Value>) -> Option<String> {
    let (user, pass) = match target? {
        Value::Object(id) => {
            let read = |rt: &mut Runtime, key: &str| match rt.spec_get(&Value::Object(*id), key) {
                Ok(Value::String(s)) => s.to_string(),
                _ => String::new(),
            };
            if !matches!(
                rt.spec_get(&Value::Object(*id), "href"),
                Ok(Value::String(_))
            ) {
                return None;
            }
            (read(rt, "username"), read(rt, "password"))
        }
        Value::String(text) => {
            let text = text.as_str();
            let rest = &text[text.find("://")? + 3..];
            let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
            let userinfo = &authority[..authority.rfind('@')?];
            match userinfo.split_once(':') {
                Some((user, pass)) => (user.to_string(), pass.to_string()),
                None => (userinfo.to_string(), String::new()),
            }
        }
        _ => return None,
    };
    if user.is_empty() && pass.is_empty() {
        return None;
    }
    Some(format!(
        "{}:{}",
        percent_decode_lossy(&user),
        percent_decode_lossy(&pass)
    ))
}

pub(crate) fn client_request(
    rt: &mut Runtime,
    default_https: bool,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let mut url = String::new();
    let mut method = "GET".to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut opt: Option<ObjectRef> = None;
    let mut agent_opt: Option<ObjectRef> = None;
    let mut agent_disabled = false;
    let mut socket_path: Option<String> = None;
    let mut explicit_request_target: Option<String> = None;
    let get_string = |rt: &mut Runtime, id: ObjectRef, key: &str| -> Option<String> {
        match rt.spec_get(&Value::Object(id), key) {
            Ok(Value::String(s)) => Some(s.to_string()),
            _ => None,
        }
    };
    match args.first() {
        Some(Value::String(s)) => url = s.to_string(),
        Some(Value::Object(id)) => {

            opt = Some(*id);
            if let Some(href) = get_string(rt, *id, "href") {
                url = href;
            }
        }
        _ => {}
    }

    if let Some(v @ Value::Object(id)) = args.get(1) {
        if !rt.is_callable(v) {
            opt = Some(*id);

            if !url.is_empty() {
                if let Some((scheme, url_host, url_port, url_target)) =
                    crate::http_client::parse_url(&url)
                {
                    let id = *id;
                    let string_option =
                        |rt: &mut Runtime, key: &str| match rt.spec_get(&Value::Object(id), key) {
                            Ok(Value::String(text)) if !text.is_empty() => Some(text.to_string()),
                            _ => None,
                        };
                    let hostname = string_option(rt, "hostname");
                    let port = match rt.spec_get(&Value::Object(id), "port") {
                        Ok(Value::Number(n)) if n.is_finite() && n >= 0.0 => Some(n as u16),
                        Ok(Value::String(text)) => text.as_str().parse::<u16>().ok(),
                        _ => None,
                    };
                    let path = string_option(rt, "path");
                    let protocol = string_option(rt, "protocol")
                        .map(|p| p.trim_end_matches(':').to_ascii_lowercase());
                    if hostname.is_some() || port.is_some() || path.is_some() || protocol.is_some()
                    {
                        let scheme = protocol.unwrap_or(scheme);
                        let host = hostname.unwrap_or(url_host);
                        let host = if host.contains(':') && !host.starts_with('[') {
                            format!("[{host}]")
                        } else {
                            host
                        };
                        let port = port.unwrap_or(url_port);
                        let target = path.unwrap_or(url_target);
                        url = format!("{scheme}://{host}:{port}{target}");
                    }
                }
            }
        }
    }
    let mut cb = Value::Undefined;
    for a in args {
        if rt.is_callable(a) {
            cb = a.clone();
            break;
        }
    }
    if let Some(o) = opt {
        if default_https {
            crate::tls::validate_tls_connect_options(rt, o, "https.request")?;
        }
        match rt.spec_get(&Value::Object(o), "insecureHTTPParser")? {
            Value::Undefined | Value::Boolean(_) => {}
            value => {
                return Err(client_boolean_option_invalid_arg_type(
                    rt,
                    "insecureHTTPParser",
                    &value,
                ));
            }
        }
        match rt.spec_get(&Value::Object(o), "httpValidation")? {
            Value::Undefined => {}
            Value::String(mode) if matches!(mode.as_str(), "strict" | "relaxed" | "insecure") => {
                if matches!(
                    rt.spec_get(&Value::Object(o), "insecureHTTPParser")?,
                    Value::Boolean(true)
                ) {
                    return Err(http2_compat_type_error(rt, "ERR_INVALID_ARG_VALUE", "The \"httpValidation\" and \"insecureHTTPParser\" options are mutually exclusive"));
                }
            }
            _ => return Err(http2_compat_type_error(
                rt,
                "ERR_INVALID_ARG_VALUE",
                "The \"httpValidation\" option must be one of 'strict', 'relaxed', or 'insecure'",
            )),
        }
        match rt.spec_get(&Value::Object(o), "method")? {
            Value::Undefined | Value::Null => {}
            Value::String(m) if !m.is_empty() => method = m.to_uppercase(),
            Value::String(_) => {}
            value => {
                return Err(client_option_string_property_invalid_arg_type(
                    rt, "method", &value,
                ));
            }
        }
        if let Value::Object(h) = rt.object_get(o, "headers") {
            let array_len = rt.array_length(h);

            let flat_raw = array_len > 0 && matches!(rt.object_get(h, "0"), Value::String(_));
            let header_fields = if flat_raw {
                (0..array_len / 2)
                    .map(|pair| {
                        (
                            rt.object_get(h, &(pair * 2).to_string()),
                            rt.object_get(h, &(pair * 2 + 1).to_string()),
                        )
                    })
                    .collect::<Vec<_>>()
            } else if array_len > 0 {
                (0..array_len)
                    .filter_map(|index| match rt.object_get(h, &index.to_string()) {
                        Value::Object(pair) => {
                            Some((rt.object_get(pair, "0"), rt.object_get(pair, "1")))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            } else {
                rt.ordinary_own_enumerable_string_keys(h)
                    .into_iter()
                    .map(|name| {
                        let value = rt.object_get(h, &name);
                        (
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(name))),
                            value,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let header_fields = header_fields
                .into_iter()
                .map(|(name, value)| Ok((value_to_string(rt, &name)?, value)))
                .collect::<Result<Vec<_>, RuntimeError>>()?;
            let mut push_header = |name: String, value: Value| -> Result<(), RuntimeError> {
                let valid_name = !name.is_empty()
                    && name.chars().all(|c| {
                        c.is_ascii_alphanumeric()
                            || matches!(
                                c,
                                '!' | '#'
                                    | '$'
                                    | '%'
                                    | '&'
                                    | '\''
                                    | '*'
                                    | '+'
                                    | '-'
                                    | '.'
                                    | '^'
                                    | '_'
                                    | '`'
                                    | '|'
                                    | '~'
                            )
                    });
                if !valid_name {
                    return Err(http2_compat_type_error(
                        rt,
                        "ERR_INVALID_HTTP_TOKEN",
                        &format!("Header name must be a valid HTTP token [\"{name}\"]"),
                    ));
                }

                if name.eq_ignore_ascii_case("host")
                    && !matches!(
                        value,
                        Value::String(_) | Value::Boolean(false) | Value::Null | Value::Undefined
                    )
                {
                    return Err(client_option_string_property_invalid_arg_type(
                        rt,
                        "headers.host",
                        &value,
                    ));
                }
                if let Value::Object(values) = value {
                    if is_js_array(rt, values) {
                        for index in 0..rt.array_length(values) {
                            let item = rt.object_get(values, &index.to_string());
                            if !matches!(item, Value::Undefined) {
                                headers.push((name.clone(), value_to_string(rt, &item)?));
                            }
                        }
                        return Ok(());
                    }
                    headers.push((name, value_to_string(rt, &Value::Object(values))?));
                } else if !matches!(value, Value::Undefined) {
                    headers.push((name, value_to_string(rt, &value)?));
                }
                Ok(())
            };
            for (name, value) in header_fields {
                push_header(name, value)?;
            }
        }

        let raw_array_headers =
            matches!(rt.object_get(o, "headers"), Value::Object(h) if is_js_array(rt, h));
        let auth = if raw_array_headers {
            None
        } else {
            match get_string(rt, o, "auth") {
                Some(auth) => Some(auth),
                None => client_request_url_auth(rt, args.first()),
            }
        };
        if let Some(auth) = auth {
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            {
                headers.push((
                    "Authorization".to_string(),
                    format!(
                        "Basic {}",
                        crate::node_stubs::base64_encode(auth.as_bytes())
                    ),
                ));
            }
        }
        match rt.spec_get(&Value::Object(o), "agent")? {
            Value::Object(agent) if rt.is_callable(&rt.object_get(agent, "addRequest")) => {
                agent_opt = Some(agent)
            }
            Value::Boolean(false) => agent_disabled = true,
            Value::Undefined | Value::Null => {}
            value => return Err(client_agent_invalid_arg_type(rt, &value)),
        }
        match rt.spec_get(&Value::Object(o), "socketPath")? {
            Value::Undefined => {}
            Value::String(path) => socket_path = Some(path.to_string()),
            value => {
                return Err(client_option_string_property_invalid_arg_type(
                    rt,
                    "socketPath",
                    &value,
                ))
            }
        }
        if url.is_empty() {
            let scheme = get_string(rt, o, "protocol")
                .map(|s| s.trim_end_matches(':').to_string())
                .unwrap_or_else(|| if default_https { "https" } else { "http" }.to_string());
            let host = get_string(rt, o, "hostname")
                .or_else(|| get_string(rt, o, "host"))
                .unwrap_or_else(|| "localhost".to_string());
            let port = match rt.object_get(o, "port") {
                Value::Number(n) => format!(":{}", n as u64),
                Value::String(s) => format!(":{}", s),
                _ => {

                    let agent = agent_opt.or_else(|| {
                        (!agent_disabled)
                            .then(|| {
                                let module = if default_https { "https" } else { "http" };
                                match rt.global_get(module) {
                                    Value::Object(module) => {
                                        match rt.object_get(module, "globalAgent") {
                                            Value::Object(agent) => Some(agent),
                                            _ => None,
                                        }
                                    }
                                    _ => None,
                                }
                            })
                            .flatten()
                    });
                    match agent.map(|agent| rt.object_get(agent, "defaultPort")) {
                        Some(Value::Number(port)) if port.is_finite() && port >= 0.0 => {
                            format!(":{}", port as u64)
                        }
                        Some(Value::String(port)) => format!(":{}", port.as_str()),
                        _ => String::new(),
                    }
                }
            };
            let path = match rt.object_get(o, "path") {
                Value::String(s) if !s.is_empty() => s.to_string(),
                _ => {
                    let pathname = get_string(rt, o, "pathname").unwrap_or_else(|| "/".to_string());
                    let search = get_string(rt, o, "search").unwrap_or_default();
                    format!("{pathname}{search}")
                }
            };
            if path
                .chars()
                .any(|character| character <= ' ' || character > '\u{00ff}')
            {
                return Err(RuntimeError::Thrown(coded_error(
                    rt,
                    "ERR_UNESCAPED_CHARACTERS",
                    "Request path contains unescaped characters",
                )));
            }
            explicit_request_target = Some(path.clone());

            let transport_path = if path.starts_with('/') {
                path
            } else {
                "/".to_string()
            };
            url = format!("{scheme}://{host}{port}{transport_path}");
        }
    }
    if !is_http_token_name(&method) {
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_HTTP_TOKEN",
            &format!("Method must be a valid HTTP token [\"{method}\"]"),
        ));
    }

    let expected_scheme = if default_https { "https" } else { "http" };

    if crate::http_client::parse_url(&url).is_none() {
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_URL",
            "Invalid URL",
        ));
    }
    let actual_scheme = url.split_once(':').map(|(scheme, _)| scheme);
    if actual_scheme != Some(expected_scheme) {
        return Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_PROTOCOL",
            &format!(
                "Protocol \"{}:\" not supported. Expected \"{}:\"",
                actual_scheme.unwrap_or(""),
                expected_scheme
            ),
        ));
    }

    let req = new_object(rt);

    let header_validation = opt
        .and_then(|options| match rt.object_get(options, "httpValidation") {
            Value::String(mode) if matches!(mode.as_str(), "relaxed" | "insecure") => {
                Some(mode.as_str().to_string())
            }
            _ => match rt.object_get(options, "insecureHTTPParser") {
                Value::Boolean(true) => Some("insecure".to_string()),
                Value::Boolean(false) => Some("strict".to_string()),
                _ => None,
            },
        })
        .or_else(|| {
            process_exec_argv_has(rt, "--insecure-http-parser").then(|| "insecure".to_string())
        })
        .unwrap_or_else(|| "strict".to_string());
    rt.set_engine_sentinel(
        req,
        HEADER_VALIDATION_SLOT,
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            header_validation,
        ))),
    );
    for (name, value) in &headers {
        let value = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            value.clone(),
        )));
        validate_outgoing_header_value(rt, req, name, &value)?;
    }
    if let Some(path) = socket_path {
        rt.set_engine_sentinel(
            req,
            "__cruft_socket_path",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
        );
    }
    let l = new_object(rt);
    rt.set_engine_sentinel(req, RES_LISTENERS_SLOT, Value::Object(l));
    attach_emitter(rt, req);

    rt.object_set(req, "aborted".into(), Value::Boolean(false));
    rt.object_set(req, "destroyed".into(), Value::Boolean(false));

    if let Some(o) = opt {
        let create_connection = rt.spec_get(&Value::Object(o), "createConnection")?;
        if rt.is_callable(&create_connection) {
            rt.set_engine_sentinel(req, REQUEST_CUSTOM_CONNECTION_SLOT, create_connection);
        }
        if let Value::Object(sig) = rt.object_get(o, "signal") {
            rt.set_engine_sentinel(req, "__cruft_signal", Value::Object(sig));
            if matches!(rt.object_get(sig, "aborted"), Value::Boolean(true)) {
                client_schedule_abort(rt, req);
            } else {
                let req_ref = req;
                let listener =
                    crate::register::make_callable(rt, "http.request.onAbort", move |rt, _a| {
                        client_schedule_abort(rt, req_ref);
                        Ok(Value::Undefined)
                    });
                let add = rt.object_get(sig, "addEventListener");
                if rt.is_callable(&add) {
                    let ev = Value::String(std::rc::Rc::new(
                        rusty_js_runtime::value::JsString::from("abort"),
                    ));
                    let _ = rt.call_function(
                        add,
                        Value::Object(sig),
                        vec![ev, Value::Object(listener)],
                    );
                }
            }
        }
        let lookup = rt.spec_get(&Value::Object(o), "lookup")?;
        if rt.is_callable(&lookup) {
            rt.set_engine_sentinel(req, "__cruft_lookup", lookup);
        }
        if let Value::Number(size) = rt.spec_get(&Value::Object(o), "maxHeaderSize")? {
            rt.set_engine_sentinel(req, "__cruft_max_header_size", Value::Number(size));
        }
        if let Value::String(local) = rt.spec_get(&Value::Object(o), "localAddress")? {
            rt.set_engine_sentinel(req, "__cruft_local_address", Value::String(local));
        }
        if let Value::Number(port) = rt.spec_get(&Value::Object(o), "localPort")? {
            rt.set_engine_sentinel(req, "__cruft_local_port", Value::Number(port));
        }
        for (key, slot) in [
            ("family", "__cruft_lookup_family"),
            ("hints", "__cruft_lookup_hints"),
        ] {
            if let Value::Number(n) = rt.spec_get(&Value::Object(o), key)? {
                rt.set_engine_sentinel(req, slot, Value::Number(n));
            }
        }
        match rt.spec_get(&Value::Object(o), "autoSelectFamily")? {
            Value::Undefined => {}
            Value::Boolean(false) => {
                rt.set_engine_sentinel(req, "__cruft_auto_select_family_off", Value::Boolean(true))
            }
            Value::Boolean(true) => {
                rt.set_engine_sentinel(req, "__cruft_auto_select_family", Value::Boolean(true))
            }
            _ => {
                return Err(client_invalid_arg_type(
                    rt,
                    "The \"options.autoSelectFamily\" property must be of type boolean",
                ));
            }
        }
        match rt.spec_get(&Value::Object(o), "timeout")? {
            Value::Undefined => {}
            Value::Number(timeout) if timeout.is_finite() && timeout >= 0.0 => {
                rt.set_engine_sentinel(
                    req,
                    "__cruft_request_option_timeout",
                    Value::Number(timeout),
                );
                rt.set_engine_sentinel(
                    req,
                    "__cruft_request_timeout_value",
                    Value::Number(timeout),
                );
            }
            _ => {
                return Err(client_invalid_arg_type(
                    rt,
                    "The \"timeout\" argument must be of type number",
                ));
            }
        }
        match rt.spec_get(&Value::Object(o), "highWaterMark")? {
            Value::Undefined => {}
            Value::Number(high_water_mark)
                if high_water_mark.is_finite() && high_water_mark >= 0.0 =>
            {
                rt.set_engine_sentinel(
                    req,
                    "__cruft_response_high_water_mark",
                    Value::Number(high_water_mark),
                );
                rt.set_engine_sentinel(
                    req,
                    "__cruft_outgoing_high_water_mark",
                    Value::Number(high_water_mark),
                );
                if let Value::Symbol(symbol) = internal_http_outgoing_high_water_mark_symbol(rt) {
                    rt.obj_mut(req).dict_mut().insert(
                        PropertyKey::Symbol(symbol),
                        PropertyDescriptor {
                            value: Value::Number(high_water_mark),
                            writable: true,
                            enumerable: false,
                            configurable: true,
                            getter: None,
                            setter: None,
                        },
                    );
                }
            }
            _ => {
                return Err(client_invalid_arg_type(
                    rt,
                    "The \"options.highWaterMark\" property must be a non-negative number",
                ));
            }
        }
    }

    rt.object_set(req, "writable".into(), Value::Boolean(true));
    rt.object_set(req, "writableEnded".into(), Value::Boolean(false));
    rt.object_set(req, "writableFinished".into(), Value::Boolean(false));

    rt.object_set(
        req,
        "method".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            method.clone(),
        ))),
    );
    let req_path = explicit_request_target.unwrap_or_else(|| {
        crate::http_client::parse_url(&url)
            .map(|(_, _, _, target)| target)
            .unwrap_or_else(|| "/".to_string())
    });
    rt.set_engine_sentinel(
        req,
        "__cruft_client_path",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(req_path))),
    );
    let path_getter = native_function(rt, "get ClientRequest.path", |rt, _args| {
        match rt.current_this() {
            Value::Object(request) => Ok(rt.object_get(request, "__cruft_client_path")),
            _ => Ok(Value::Undefined),
        }
    });
    let path_setter = native_function(rt, "set ClientRequest.path", |rt, args| {
        let Value::Object(request) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let path = value_to_string(rt, &value)?;
        if path
            .chars()
            .any(|character| character <= ' ' || character > '\u{00ff}')
        {
            return Err(http2_compat_type_error(
                rt,
                "ERR_UNESCAPED_CHARACTERS",
                "Request path contains unescaped characters",
            ));
        }
        rt.set_engine_sentinel(
            request,
            "__cruft_client_path",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
        );
        Ok(Value::Undefined)
    });
    rt.obj_mut(req).dict_mut().insert(
        PropertyKey::String("path".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: true,
            configurable: true,
            getter: Some(path_getter),
            setter: Some(path_setter),
        },
    );
    rt.set_engine_sentinel(
        req,
        "__cruft_url",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            url.clone(),
        ))),
    );

    if let Some((scheme, host, _, _)) = crate::http_client::parse_url(&url) {
        rt.object_set(
            req,
            "host".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(host))),
        );
        rt.object_set(
            req,
            "protocol".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "{scheme}:"
            )))),
        );
    }
    rt.set_engine_sentinel(
        req,
        "__cruft_method",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(method))),
    );
    let hdrs = new_object(rt);
    let out_headers = new_object(rt);
    let mut has_host_header = false;
    let header_string =
        |value: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(value)));
    for (n, v) in &headers {
        rt.object_set(
            hdrs,
            n.clone(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone()))),
        );
        let pair = rt.alloc_object(rusty_js_runtime::Object::new_array());
        rt.object_set(pair, "0".into(), header_string(n));
        rt.object_set(pair, "1".into(), header_string(v));
        rt.object_set(pair, "length".into(), Value::Number(2.0));
        rt.object_set(out_headers, n.to_ascii_lowercase(), Value::Object(pair));
        has_host_header |= n.eq_ignore_ascii_case("host");
    }

    let construct_set_host = match opt {
        Some(o) => match rt.object_get(o, "setHost") {
            Value::Undefined => {
                !matches!(rt.object_get(o, "setDefaultHeaders"), Value::Boolean(false))
            }
            flag => rusty_js_runtime::abstract_ops::to_boolean(&flag),
        },
        None => true,
    };
    if !has_host_header && construct_set_host {
        if let Some((_, host, _, _)) = crate::http_client::parse_url(&url) {
            let pair = rt.alloc_object(rusty_js_runtime::Object::new_array());
            rt.object_set(pair, "0".into(), header_string("Host"));
            rt.object_set(pair, "1".into(), header_string(&host.replace("%60", "`")));
            rt.object_set(pair, "length".into(), Value::Number(2.0));
            rt.object_set(out_headers, "host".into(), Value::Object(pair));
        }
    }
    if let Ok(Value::Symbol(symbol)) = internal_http_out_headers_symbol(rt) {
        rt.obj_mut(req).properties.insert(
            PropertyKey::Symbol(symbol),
            rusty_js_runtime::value::PropertyDescriptor {
                value: Value::Object(out_headers),
                writable: true,
                enumerable: false,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
    }
    rt.set_engine_sentinel(req, "__cruft_headers", Value::Object(hdrs));
    let raw_headers = rt.alloc_object(rusty_js_runtime::Object::new_array());
    for (index, (name, value)) in headers.iter().enumerate() {
        let pair = rt.alloc_object(rusty_js_runtime::Object::new_array());
        rt.object_set(
            pair,
            "0".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                name.clone(),
            ))),
        );
        rt.object_set(
            pair,
            "1".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                value.clone(),
            ))),
        );
        rt.object_set(pair, "length".into(), Value::Number(2.0));
        rt.object_set(raw_headers, index.to_string(), Value::Object(pair));
    }
    rt.object_set(
        raw_headers,
        "length".into(),
        Value::Number(headers.len() as f64),
    );
    rt.set_engine_sentinel(req, CLIENT_RAW_HEADERS_SLOT, Value::Object(raw_headers));
    let empty_body = http_buffer_from_bytes(rt, &[]);
    rt.set_engine_sentinel(req, "__cruft_body", empty_body);
    let _ = crate::node_stubs::async_hooks_emit_init_for_global(
        rt,
        "HTTPCLIENTREQUEST",
        Value::Object(req),
    )?;

    let request_insecure = opt.and_then(|o| match rt.object_get(o, "rejectUnauthorized") {
        Value::Boolean(value) => Some(!value),
        _ => None,
    });

    let agent_insecure = agent_opt.and_then(|agent| match rt.object_get(agent, "options") {
        Value::Object(options) => match rt.object_get(options, "rejectUnauthorized") {
            Value::Boolean(value) => Some(!value),
            _ => None,
        },
        _ => None,
    });

    let insecure = match request_insecure.or(agent_insecure) {
        Some(insecure) => insecure,
        None => crate::tls::tls_allow_unauthorized_from_env(rt),
    };
    rt.set_engine_sentinel(req, "__cruft_insecure", Value::Boolean(insecure));

    if let Some(o) = opt {
        let set_default_headers =
            !matches!(rt.object_get(o, "setDefaultHeaders"), Value::Boolean(false));

        let set_host = match rt.object_get(o, "setHost") {
            Value::Undefined => set_default_headers,
            flag => rusty_js_runtime::abstract_ops::to_boolean(&flag),
        };
        rt.set_engine_sentinel(
            req,
            "__cruft_set_default_headers",
            Value::Boolean(set_default_headers),
        );
        rt.set_engine_sentinel(req, "__cruft_set_host", Value::Boolean(set_host));
    }

    let request_ca = opt.map(|o| rt.object_get(o, "ca"));
    let agent_ca = agent_opt.and_then(|agent| match rt.object_get(agent, "options") {
        Value::Object(options) => Some(rt.object_get(options, "ca")),
        _ => None,
    });
    let request_secure_context_ca = opt.and_then(|o| match rt.object_get(o, "secureContext") {
        Value::Object(ctx) => Some(rt.object_get(ctx, "__tls_ca")),
        _ => None,
    });
    let agent_secure_context_ca =
        agent_opt.and_then(|agent| match rt.object_get(agent, "options") {
            Value::Object(options) => match rt.object_get(options, "secureContext") {
                Value::Object(ctx) => Some(rt.object_get(ctx, "__tls_ca")),
                _ => None,
            },
            _ => None,
        });
    let ca_pem = request_ca
        .filter(|value| !matches!(value, Value::Undefined))
        .or(agent_ca)
        .and_then(|value| ca_option_string(rt, value))
        .or_else(|| {
            request_secure_context_ca
                .filter(|value| !matches!(value, Value::Undefined))
                .or(agent_secure_context_ca)
                .and_then(|value| ca_option_string(rt, value))
        });
    if let Some(pem) = ca_pem {
        rt.set_engine_sentinel(
            req,
            "__cruft_ca",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(pem))),
        );
    }

    if let Some(o) = opt {
        if let Value::String(servername) = rt.object_get(o, "servername") {
            rt.set_engine_sentinel(
                req,
                "__cruft_servername",
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    servername.as_str().to_string(),
                ))),
            );
        }
        if let Some((min, max)) = https_protocol_bounds(rt, Some(o)) {
            rt.set_engine_sentinel(req, "__cruft_tls_min_version", Value::Number(min as f64));
            rt.set_engine_sentinel(req, "__cruft_tls_max_version", Value::Number(max as f64));
        }
        let excluded_cipher_suite_mask = crate::tls::tls_client_cipher_exclusion_mask(rt, o)
            | crate::tls::tls_client_tls13_cipher_exclusion_mask(rt, o);
        rt.set_engine_sentinel(
            req,
            "__cruft_tls_excluded_cipher_suite_mask",
            Value::Number(excluded_cipher_suite_mask as f64),
        );
        rt.set_engine_sentinel(
            req,
            "__cruft_tls_named_group",
            Value::Number(crate::tls::tls_client_named_group(rt, o) as f64),
        );
        if crate::tls::tls_client_uses_default_hrr_profile(rt, o) {
            rt.set_engine_sentinel(req, "__cruft_tls_default_hrr_profile", Value::Boolean(true));
        }
        let named_groups = crate::tls::tls_client_named_groups(rt, o);
        if let Some(fallback) = named_groups.get(1) {
            rt.set_engine_sentinel(
                req,
                "__cruft_tls_fallback_named_group",
                Value::Number(*fallback as f64),
            );
        }
        let alpn_value = rt.object_get(o, "ALPNProtocols");
        let _alpn_roots = rt.push_temporary_value_roots(&[Value::Object(o), alpn_value.clone()]);
        if let Some(protocols) = crate::tls::parse_alpn_protocols(rt, alpn_value)? {
            let encoded = protocols
                .into_iter()
                .map(|protocol| String::from_utf8_lossy(&protocol).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            rt.set_engine_sentinel(
                req,
                "__cruft_alpn_protocols",
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(encoded))),
            );
        }
        let check_server_identity = rt.object_get(o, "checkServerIdentity");
        if rt.is_callable(&check_server_identity) {
            rt.set_engine_sentinel(req, "__cruft_check_server_identity", check_server_identity);
        }
    }
    rt.set_engine_sentinel(req, "__cruft_cb", cb);
    if default_https && agent_disabled {

        rt.set_engine_sentinel(req, "__cruft_tls_session_cache", Value::Boolean(false));
        rt.set_engine_sentinel(req, "__cruft_agent_disabled", Value::Boolean(true));
    }

    let has_request_custom_connection = matches!(
        rt.object_get(req, REQUEST_CUSTOM_CONNECTION_SLOT),
        Value::Object(_)
    );
    if agent_opt.is_none() && !agent_disabled && !has_request_custom_connection {
        let module = if default_https { "https" } else { "http" };
        if let Value::Object(module) = rt.global_get(module) {
            if let Value::Object(global_agent) = rt.object_get(module, "globalAgent") {
                agent_opt = Some(global_agent);
            }
        }
    }

    if default_https {
        let agent_tls_options = agent_opt.and_then(|agent| match rt.object_get(agent, "options") {
            Value::Object(options) => Some(options),
            _ => None,
        });
        let has_cipher_policy = |rt: &Runtime, options: ObjectRef| {
            !matches!(rt.object_get(options, "ciphers"), Value::Undefined)
                || !matches!(rt.object_get(options, "ciphersuites"), Value::Undefined)
                || matches!(rt.object_get(options, "secureContext"), Value::Object(context)
                    if !matches!(rt.object_get(context, "__tls_ciphers"), Value::Undefined)
                    || !matches!(rt.object_get(context, "__tls_ciphersuites"), Value::Undefined))
        };
        let cipher_options = opt
            .filter(|options| has_cipher_policy(rt, *options))
            .or_else(|| agent_tls_options.filter(|options| has_cipher_policy(rt, *options)))
            .or(opt)
            .or(agent_tls_options);
        if let Some(options) = cipher_options {
            let excluded_cipher_suite_mask =
                crate::tls::tls_client_cipher_exclusion_mask(rt, options)
                    | crate::tls::tls_client_tls13_cipher_exclusion_mask(rt, options);
            rt.set_engine_sentinel(
                req,
                "__cruft_tls_excluded_cipher_suite_mask",
                Value::Number(excluded_cipher_suite_mask as f64),
            );
        }
    }
    if let Some(agent) = agent_opt {
        let agent_keep_alive = matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true));
        if default_https {
            let tls13_cache_capacity = match rt.object_get(agent, "maxCachedSessions") {
                Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => {
                    capacity.floor()
                }
                _ => 100.0,
            };
            rt.set_engine_sentinel(
                req,
                "__cruft_tls_session_cache_scope",
                Value::Number(agent.0 as f64),
            );
            rt.set_engine_sentinel(
                req,
                "__cruft_tls_session_cache_capacity",
                Value::Number(tls13_cache_capacity),
            );
        }
        rt.set_engine_sentinel(
            req,
            "__cruft_agent_keep_alive",
            Value::Boolean(agent_keep_alive),
        );
        rt.set_engine_sentinel(req, "__cruft_http_agent", Value::Object(agent));

        rt.object_set(req, "agent".into(), Value::Object(agent));

        let pool_name = client_agent_pool_name(rt, agent, opt, &url)?;
        if let Some(name) = &pool_name {
            rt.set_engine_sentinel(
                req,
                "__cruft_agent_origin",
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    name.as_str(),
                ))),
            );

            agent_pool_key_present(rt, agent, "sockets", name.as_str(), true);
            agent_pool_key_present(rt, agent, "freeSockets", name.as_str(), false);

            admit_client_request_if_saturated(rt, req);
            if !matches!(rt.object_get(req, "__cruft_queued"), Value::Boolean(true)) {

                let socket_result = {
                    let roots = [Value::Object(req)];
                    let _request_root = rt.push_temporary_value_roots(&roots);
                    http_agent_socket_for_request(rt, agent, name.as_str())
                };
                match socket_result {
                    Ok((socket, reused)) => {
                        rt.set_engine_sentinel(
                            socket,
                            "__cruft_http_agent_owner",
                            Value::Object(agent),
                        );
                        rt.object_set(req, "socket".into(), Value::Object(socket));
                        rt.object_set(req, "connection".into(), Value::Object(socket));
                        rt.set_engine_sentinel(req, CLIENT_SOCKET_SLOT, Value::Object(socket));
                        rt.object_set(req, "reusedSocket".into(), Value::Boolean(reused));

                        if let Value::Number(high_water_mark) =
                            rt.object_get(req, "__cruft_outgoing_high_water_mark")
                        {
                            rt.object_set(
                                socket,
                                "writableHighWaterMark".into(),
                                Value::Number(high_water_mark),
                            );
                            if let Value::Object(state) = rt.object_get(socket, "_writableState") {
                                rt.object_set(
                                    state,
                                    "highWaterMark".into(),
                                    Value::Number(high_water_mark),
                                );
                            }
                        }

                        let has_request_lookup =
                            matches!(rt.object_get(req, "__cruft_lookup"), Value::Object(_));
                        if !reused && !default_https && !has_request_lookup {
                            let connect = rt.spec_get(&Value::Object(socket), "connect")?;
                            if rt.is_callable(&connect) {
                                let options = new_object(rt);
                                if let Value::String(path) =
                                    rt.object_get(req, "__cruft_socket_path")
                                {
                                    rt.object_set(
                                        options,
                                        "path".into(),
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(path.as_str()),
                                        )),
                                    );
                                } else {
                                    let (connect_host, connect_port) =
                                        match rt.object_get(req, "__cruft_url") {
                                            Value::String(url) => {
                                                crate::http_client::parse_url(url.as_str())
                                                    .map(|(_, host, port, _)| (host, port))
                                                    .unwrap_or_else(|| (String::new(), 0))
                                            }
                                            _ => (String::new(), 0),
                                        };
                                    rt.object_set(
                                        options,
                                        "host".into(),
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(connect_host),
                                        )),
                                    );
                                    rt.object_set(
                                        options,
                                        "port".into(),
                                        Value::Number(connect_port as f64),
                                    );

                                    for (slot, key) in [
                                        ("__cruft_local_address", "localAddress"),
                                        ("__cruft_local_port", "localPort"),
                                    ] {
                                        let value = rt.object_get(req, slot);
                                        if !matches!(value, Value::Undefined) {
                                            rt.object_set(options, key.into(), value);
                                        }
                                    }
                                }
                                rt.call_function(
                                    connect,
                                    Value::Object(socket),
                                    vec![Value::Object(options)],
                                )?;
                                rt.set_engine_sentinel(
                                    req,
                                    "__cruft_http_agent_connect_started",
                                    Value::Boolean(true),
                                );
                            }
                        }
                        rt.enqueue_microtask_rooted(
                            "http.agent.socket",
                            vec![req, socket],
                            move |rt| client_emit_socket_once(rt, req, socket),
                        );
                    }
                    Err(RuntimeError::Thrown(error)) => {
                        let request = req;
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "http.agent.createSocket error",
                            vec![request],
                            move |rt| {
                                client_destroy(rt, request, error, false);
                                Ok(())
                            },
                        );
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        let _ = pool_name;
        rt.set_engine_sentinel(req, "__cruft_dispatch_on_write", Value::Boolean(true));
    }

    let creq_proto = ensure_client_request_proto(rt);
    rt.set_object_prototype_internal(req, Some(creq_proto));
    if let Value::Number(timeout) = rt.object_get(req, "__cruft_request_timeout_value") {
        if timeout > 0.0 {
            let set_timeout = rt.spec_get(&Value::Object(req), "setTimeout")?;
            if rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(req),
                    vec![Value::Number(timeout)],
                )?;
            }
        }
    }

    let _ = client_request_start_custom_connection(rt, req)?;
    admit_client_request_if_saturated(rt, req);
    Ok(Value::Object(req))
}

enum ClientMsg {

    Keylog(Vec<String>),
    TlsPeerCertificate(
        Option<rusty_x509::Certificate>,
        std::sync::mpsc::Sender<Result<(), String>>,
    ),
    Head(
        rusty_http_codec::ResponseHead,
        Option<String>,
        Option<Vec<u8>>,
        Vec<Vec<u8>>,
        Option<bool>,
        Option<bool>,
        Option<u16>,
        Option<u16>,
        Option<Vec<u8>>,
        Option<Vec<u8>>,
        Option<rusty_x509::Certificate>,
        Option<&'static str>,
        Option<std::net::SocketAddr>,
    ),
    Upgrade(rusty_http_codec::ResponseHead, u64, Vec<u8>),

    Information(rusty_http_codec::ResponseHead),
    BridgeTunnel(rusty_http_codec::ResponseHead, Vec<u8>),
    Chunk(Vec<u8>),
    Trailers(Vec<(String, String)>),
    End(Option<u64>),
    ParserErr,
    Err(String, Option<Vec<u8>>),
}

pub(crate) fn server_object_max_header_bytes(rt: &mut Runtime, server_object: ObjectRef) -> usize {
    match rt.object_get(server_object, SERVER_MAX_HEADER_SLOT) {
        Value::Number(size) if size.is_finite() && size > 0.0 => size as usize,
        _ => std::env::var("CRUFT_HTTP_MAX_HEADER_SIZE")
            .ok()
            .and_then(|size| size.parse().ok())
            .unwrap_or(rusty_http_codec::MAX_HEADER_SECTION_BYTES),
    }
}

fn server_max_header_bytes(rt: &mut Runtime, server_id: usize) -> usize {
    match get_server_for_runtime(rt, server_id) {
        Some(server) => server_object_max_header_bytes(rt, server.server_object),
        None => rusty_http_codec::MAX_HEADER_SECTION_BYTES,
    }
}

fn client_max_header_bytes(rt: &mut Runtime, request: ObjectRef) -> Option<usize> {
    match rt.object_get(request, "__cruft_max_header_size") {
        Value::Number(size) if size.is_finite() && size > 0.0 => Some(size as usize),
        _ => std::env::var("CRUFT_HTTP_MAX_HEADER_SIZE")
            .ok()
            .and_then(|size| size.parse().ok()),
    }
}

fn process_exec_argv_has(rt: &mut Runtime, flag: &str) -> bool {
    let Value::Object(process) = rt.global_get("process") else {
        return false;
    };
    let Value::Object(argv) = rt.object_get(process, "execArgv") else {
        return false;
    };
    (0..rt.array_length(argv)).any(|i| {
        matches!(rt.object_get(argv, &i.to_string()), Value::String(arg) if arg.as_str() == flag)
    })
}

fn headers_have_strictly_invalid_value(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(_, value)| {
        value
            .bytes()
            .any(|byte| (byte < 0x20 && byte != b'\t') || byte == 0x7f)
    })
}

fn response_head_has_strictly_invalid_value(head: &rusty_http_codec::ResponseHead) -> bool {
    headers_have_strictly_invalid_value(&head.headers)
}

fn custom_agent_transport_drain(
    decoder: &Rc<RefCell<rusty_http_codec::ResponseDecoder>>,
    head_sent: &Rc<Cell<bool>>,
    finished: &Rc<Cell<bool>>,
    tx: &std::sync::mpsc::Sender<ClientMsg>,
    wake: &std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>,
    is_connect: bool,
    is_upgrade: bool,
    upgrade_stream_id: Option<u64>,
    strict_headers: bool,
    eof: bool,
) {
    if finished.get() {
        return;
    }
    let result = (|| -> Result<(), String> {
        let mut decoder = decoder.borrow_mut();
        if !head_sent.get() {
            if rusty_http_codec::ResponseDecoder::validate_start_prefix(decoder.unconsumed_bytes())
                .is_err()
            {
                let _ = tx.send(ClientMsg::ParserErr);
                finished.set(true);
                notify_agent_wake(wake);
                return Ok(());
            }
            let ready = decoder.head().map_err(|error| error.to_string())?.is_some();
            for interim in decoder.take_informational() {
                tx.send(ClientMsg::Information(interim))
                    .map_err(|_| "custom Agent response consumer closed".to_string())?;
                notify_agent_wake(wake);
            }
            if let (true, Some(head)) = (ready, decoder.head().map_err(|error| error.to_string())?)
            {
                if strict_headers && response_head_has_strictly_invalid_value(head) {
                    let _ = tx.send(ClientMsg::Err(
                        "invalid header value byte".to_string(),
                        None,
                    ));
                    finished.set(true);
                    notify_agent_wake(wake);
                    return Ok(());
                }
                if is_connect && (200..300).contains(&head.status) {
                    let head = head.clone();
                    let head_bytes = decoder.unconsumed_bytes().to_vec();
                    tx.send(ClientMsg::BridgeTunnel(head, head_bytes))
                        .map_err(|_| "custom Agent response consumer closed".to_string())?;
                    head_sent.set(true);
                    finished.set(true);
                    notify_agent_wake(wake);
                    return Ok(());
                }
                if is_upgrade && head.status == 101 {
                    let stream_id = upgrade_stream_id
                        .ok_or_else(|| "upgrade transport has no stream identity".to_string())?;
                    let head = head.clone();
                    let head_bytes = decoder.unconsumed_bytes().to_vec();
                    tx.send(ClientMsg::Upgrade(head, stream_id, head_bytes))
                        .map_err(|_| "custom Agent response consumer closed".to_string())?;
                    head_sent.set(true);
                    finished.set(true);
                    notify_agent_wake(wake);
                    return Ok(());
                }
                tx.send(ClientMsg::Head(
                    head.clone(),
                    None,
                    None,
                    Vec::new(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ))
                .map_err(|_| "custom Agent response consumer closed".to_string())?;
                head_sent.set(true);
                notify_agent_wake(wake);
            }
        }
        if head_sent.get() {
            let body = decoder.read_body().map_err(|error| error.to_string())?;
            if !body.is_empty() {
                tx.send(ClientMsg::Chunk(body))
                    .map_err(|_| "custom Agent response consumer closed".to_string())?;
                notify_agent_wake(wake);
            }
            if decoder.is_complete() {
                if rusty_http_codec::ResponseDecoder::validate_start_prefix(
                    decoder.unconsumed_bytes(),
                )
                .is_err()
                {
                    let _ = tx.send(ClientMsg::ParserErr);
                    finished.set(true);
                    notify_agent_wake(wake);
                    return Ok(());
                }
                let trailers = decoder.trailers().to_vec();
                if !trailers.is_empty() {
                    let _ = tx.send(ClientMsg::Trailers(trailers));
                }
                let _ = tx.send(ClientMsg::End(None));
                finished.set(true);
                notify_agent_wake(wake);
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        let error = if eof && head_sent.get() {
            crate::http_client::TRUNCATED_RESPONSE_BODY.to_string()
        } else {
            error
        };
        let raw_packet = decoder.borrow().unconsumed_bytes().to_vec();
        let _ = tx.send(ClientMsg::Err(error, Some(raw_packet)));
        finished.set(true);
        notify_agent_wake(wake);
    }
}

fn start_custom_agent_transport(
    rt: &mut Runtime,
    request: ObjectRef,
    socket: ObjectRef,
    reqbytes: Vec<u8>,
    realm: usize,
    strict_headers: bool,
) -> Result<(), RuntimeError> {
    let (tx, rx) = std::sync::mpsc::channel();
    let decoder = Rc::new(RefCell::new({
        let mut decoder = rusty_http_codec::ResponseDecoder::new();
        if let Some(limit) = client_max_header_bytes(rt, request) {
            decoder.set_max_header_bytes(limit);
        }
        decoder
    }));
    let head_sent = Rc::new(Cell::new(false));
    let finished = Rc::new(Cell::new(false));
    let wake = rt.agent_wake_handle();
    let is_connect = matches!(rt.object_get(request, "__cruft_method"), Value::String(ref method) if method.as_str().eq_ignore_ascii_case("CONNECT"));
    let is_upgrade = client_request_is_upgrade(rt, request);

    let on_data_decoder = Rc::clone(&decoder);
    let on_data_head_sent = Rc::clone(&head_sent);
    let on_data_finished = Rc::clone(&finished);
    let on_data_tx = tx.clone();
    let on_data_wake = wake.clone();
    let on_data_is_connect = is_connect;
    let on_data_is_upgrade = is_upgrade;
    let on_data_strict_headers = strict_headers;
    let on_data_socket = socket;
    let on_data = crate::register::make_callable(
        rt,
        "http.agent.customTransport.data",
        move |rt, args| {
            if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
                eprintln!(
                    "[http-response-trace pid={}] event=client-transport-data args={}",
                    std::process::id(),
                    args.len()
                );
            }
            if let Some(value) = args.first() {
                match value_to_bytes(rt, value) {
                    Ok(bytes) => {
                        if std::env::var_os("CRUFT_IPC_TRANSFER_TRACE").is_some() {
                            eprintln!(
                                "[http-response-trace pid={}] event=client-transport-decode bytes={}",
                                std::process::id(),
                                bytes.len()
                            );
                        }
                        on_data_decoder.borrow_mut().push(&bytes)
                    }
                    Err(error) => {
                        let _ = on_data_tx.send(ClientMsg::Err(
                            format!("custom Agent socket data: {error:?}"),
                            None,
                        ));
                        on_data_finished.set(true);
                        notify_agent_wake(&on_data_wake);
                        return Ok(Value::Undefined);
                    }
                }
            }
            custom_agent_transport_drain(
                &on_data_decoder,
                &on_data_head_sent,
                &on_data_finished,
                &on_data_tx,
                &on_data_wake,
                on_data_is_connect,
                on_data_is_upgrade,
                match rt.object_get(on_data_socket, "__net_stream_id") {
                    Value::Number(stream_id) => Some(stream_id as u64),
                    _ => None,
                },
                on_data_strict_headers,
                false,
            );
            Ok(Value::Undefined)
        },
    );
    let on_end_decoder = Rc::clone(&decoder);
    let on_end_head_sent = Rc::clone(&head_sent);
    let on_end_finished = Rc::clone(&finished);
    let on_end_tx = tx.clone();
    let on_end_wake = wake.clone();
    let on_end_is_connect = is_connect;
    let on_end_is_upgrade = is_upgrade;
    let on_end_strict_headers = strict_headers;
    let on_end_socket = socket;
    let on_end =
        crate::register::make_callable(rt, "http.agent.customTransport.end", move |rt, _args| {
            on_end_decoder.borrow_mut().close();
            custom_agent_transport_drain(
                &on_end_decoder,
                &on_end_head_sent,
                &on_end_finished,
                &on_end_tx,
                &on_end_wake,
                on_end_is_connect,
                on_end_is_upgrade,
                match rt.object_get(on_end_socket, "__net_stream_id") {
                    Value::Number(stream_id) => Some(stream_id as u64),
                    _ => None,
                },
                on_end_strict_headers,
                true,
            );

            if !on_end_finished.get() {
                let terminal = if on_end_head_sent.get() {
                    crate::http_client::TRUNCATED_RESPONSE_BODY
                } else {
                    "socket hang up"
                };
                on_end_finished.set(true);
                let _ = on_end_tx.send(ClientMsg::Err(terminal.to_string(), None));
                notify_agent_wake(&on_end_wake);
            }
            Ok(Value::Undefined)
        });
    let on_error_finished = Rc::clone(&finished);
    let on_error_tx = tx.clone();
    let on_error_wake = wake.clone();
    let on_error =
        crate::register::make_callable(rt, "http.agent.customTransport.error", move |rt, args| {
            if !on_error_finished.replace(true) {
                let detail = args
                    .first()
                    .map(|value| {
                        value_to_string(rt, value)
                            .unwrap_or_else(|_| "custom Agent socket error".to_string())
                    })
                    .unwrap_or_else(|| "custom Agent socket error".to_string());
                let _ = on_error_tx.send(ClientMsg::Err(detail, None));
                notify_agent_wake(&on_error_wake);
            }
            Ok(Value::Undefined)
        });

    let on_close_head_sent = Rc::clone(&head_sent);
    let on_close_finished = Rc::clone(&finished);
    let on_close_tx = tx.clone();
    let on_close_wake = wake.clone();
    let on_close = crate::register::make_callable(
        rt,
        "http.agent.customTransport.close",
        move |_rt, _args| {
            if !on_close_finished.replace(true) {
                let terminal = if on_close_head_sent.get() {
                    crate::http_client::TRUNCATED_RESPONSE_BODY
                } else {
                    "socket hang up"
                };
                let _ = on_close_tx.send(ClientMsg::Err(terminal.to_string(), None));
                notify_agent_wake(&on_close_wake);
            }
            Ok(Value::Undefined)
        },
    );
    let on = rt.spec_get(&Value::Object(socket), "on")?;
    if !rt.is_callable(&on) {
        return Err(RuntimeError::TypeError(
            "Agent createConnection returned a non-EventEmitter socket".into(),
        ));
    }

    rt.set_engine_sentinel(
        request,
        "__cruft_http_transport_end_listener",
        Value::Object(on_end),
    );
    rt.set_engine_sentinel(
        socket,
        "__cruft_http_transport_private_data",
        Value::Object(on_data),
    );
    rt.set_engine_sentinel(
        socket,
        "__cruft_http_transport_private_error",
        Value::Object(on_error),
    );
    rt.set_engine_sentinel(
        socket,
        "__cruft_http_transport_private_close",
        Value::Object(on_close),
    );
    rt.call_function(
        on.clone(),
        Value::Object(socket),
        vec![
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("end"))),
            rt.object_get(request, "__cruft_http_transport_end_listener"),
        ],
    )?;
    if !matches!(
        rt.object_get(socket, "__cruft_net_socket"),
        Value::Boolean(true)
    ) {
        for (event, listener) in [("data", on_data), ("error", on_error), ("close", on_close)] {
            rt.call_function(
                on.clone(),
                Value::Object(socket),
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event))),
                    Value::Object(listener),
                ],
            )?;
        }
    }

    let async_context = rt.als_context_snapshot();
    let mut roots = vec![Value::Object(request), Value::Object(socket)];
    roots.extend(async_context.keys().copied().map(Value::Object));
    roots.extend(async_context.values().cloned());
    let root_key = next_pending_client_req_root_key();
    rt.retain_host_roots(root_key.clone(), roots);
    PENDING_CLIENT_REQS.with(|v| {
        v.borrow_mut().push(Some(PendingClientReq {
            agent_id: rt.agent_id(),
            rx,
            request,
            realm,
            root_key,
            res: None,
            async_context,
            cancel: Arc::new(AtomicBool::new(false)),
        }));
    });
    let write = rt.spec_get(&Value::Object(socket), "write")?;
    if !rt.is_callable(&write) {
        return Err(RuntimeError::TypeError(
            "Agent createConnection returned a socket without write()".into(),
        ));
    }
    let request_bytes = http_buffer_from_bytes(rt, &reqbytes);
    rt.call_function(write, Value::Object(socket), vec![request_bytes])?;
    Ok(())
}

struct PendingClientReq {
    agent_id: AgentId,
    rx: std::sync::mpsc::Receiver<ClientMsg>,
    request: ObjectRef,
    realm: usize,
    root_key: String,

    res: Option<ObjectRef>,

    async_context: HashMap<ObjectRef, Value>,

    cancel: Arc<AtomicBool>,
}

struct QueuedClientReq {
    agent_id: AgentId,
    agent: ObjectRef,
    origin: String,
    request: ObjectRef,
    realm: usize,
    root_key: String,
    async_context: HashMap<ObjectRef, Value>,
}

thread_local! {
    static PENDING_CLIENT_REQS: RefCell<Vec<Option<PendingClientReq>>> =
        const { RefCell::new(Vec::new()) };
    static NEXT_PENDING_CLIENT_REQ_ID: RefCell<u64> = const { RefCell::new(1) };
    static QUEUED_CLIENT_REQS: RefCell<Vec<QueuedClientReq>> = const { RefCell::new(Vec::new()) };
    static NEXT_QUEUED_CLIENT_REQ_ID: RefCell<u64> = const { RefCell::new(1) };
}

fn next_pending_client_req_root_key() -> String {
    let id = NEXT_PENDING_CLIENT_REQ_ID.with(|next| {
        let mut next = next.borrow_mut();
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    });
    format!("http-client:{id}")
}

fn next_queued_client_req_root_key() -> String {
    let id = NEXT_QUEUED_CLIENT_REQ_ID.with(|next| {
        let mut next = next.borrow_mut();
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    });
    format!("http-client-queue:{id}")
}

pub fn client_poll_io(rt: &mut Runtime) -> Result<bool, RuntimeError> {
    use std::sync::mpsc::TryRecvError;
    let agent_id = rt.agent_id();

    let ready: Option<(
        usize,
        ObjectRef,
        usize,
        String,
        Option<ObjectRef>,
        HashMap<ObjectRef, Value>,
        Vec<ClientMsg>,
    )> = PENDING_CLIENT_REQS.with(|v| {
        let mut vv = v.borrow_mut();
        for (i, slot) in vv.iter_mut().enumerate() {
            let Some(p) = slot.as_mut() else { continue };
            if p.agent_id != agent_id {
                continue;
            }
            let msgs = match p.rx.try_recv() {
                Ok(m) => vec![m],
                Err(TryRecvError::Empty) => Vec::new(),
                Err(TryRecvError::Disconnected) => {
                    vec![ClientMsg::Err(
                        "client request thread terminated".to_string(),
                        None,
                    )]
                }
            };
            if !msgs.is_empty() {
                return Some((
                    i,
                    p.request,
                    p.realm,
                    p.root_key.clone(),
                    p.res,
                    p.async_context.clone(),
                    msgs,
                ));
            }
        }
        None
    });

    let Some((idx, request, realm, root_key, mut res, async_context, msgs)) = ready else {

        return Ok(false);
    };

    let prior = rt.enter_realm(realm);
    let saved_async_context = rt.als_context_replace(async_context);
    let mut finished = false;
    let mut result: Result<(), RuntimeError> = Ok(());

    let mut idle_plain_watch: Option<(ObjectRef, ObjectRef, String, u64)> = None;

    if matches!(
        rt.object_get(request, "__cruft_aborted"),
        Value::Boolean(true)
    ) {
        finished = true;
    }
    for m in msgs {
        if finished {
            break;
        }
        match m {
            ClientMsg::TlsPeerCertificate(cert, decision_tx) => {
                let callback = rt.object_get(request, "__cruft_check_server_identity");
                let server_name = match rt.object_get(request, "__cruft_servername") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => match crate::http_client::parse_url(&match rt
                        .object_get(request, "__cruft_url")
                    {
                        Value::String(s) => s.to_string(),
                        _ => String::new(),
                    }) {
                        Some((_, host, _, _)) => host,
                        None => String::new(),
                    },
                };
                let decision = if rt.is_callable(&callback) {
                    let peer = crate::tls::peer_certificate_object(rt, cert.as_ref());
                    match rt.call_function(
                        callback,
                        Value::Undefined,
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                server_name,
                            ))),
                            peer,
                        ],
                    ) {

                        Ok(Value::Undefined) | Ok(Value::Null) | Ok(Value::Boolean(false)) => {
                            Ok(())
                        }
                        Ok(Value::Number(n)) if n == 0.0 || n.is_nan() => Ok(()),
                        Ok(Value::String(s)) if s.as_str().is_empty() => Ok(()),
                        Ok(Value::Object(obj)) => Err(object_string_prop(rt, obj, "message")
                            .unwrap_or_else(|| "checkServerIdentity rejected".to_string())),
                        Ok(Value::String(s)) => Err(s.as_str().to_string()),
                        Ok(_) => Err("checkServerIdentity rejected".to_string()),
                        Err(e) => Err(format!("https.request: checkServerIdentity threw: {e:?}")),
                    }
                } else {
                    Ok(())
                };
                let _ = decision_tx.send(decision);
            }
            ClientMsg::Information(head) => {

                let info = make_incoming(rt, &head, visible_header_limit(rt, request));
                let _ = emit_res_event(rt, request, "information", vec![Value::Object(info)]);
            }
            ClientMsg::Upgrade(head, stream_id, head_bytes) => {
                let r = make_incoming(rt, &head, visible_header_limit(rt, request));
                apply_client_response_high_water_mark(rt, r, request);
                let socket = if matches!(
                    rt.object_get(request, "__cruft_http_default_agent_transport"),
                    Value::Boolean(true)
                ) {
                    let socket = match rt.object_get(request, CLIENT_SOCKET_SLOT) {
                        Value::Object(socket) => socket,
                        _ => {
                            return Err(RuntimeError::TypeError(
                                "upgrade missing client socket".into(),
                            ))
                        }
                    };

                    clear_custom_agent_transport(rt, request, socket);
                    if let (Value::Object(agent), Value::String(name)) = (
                        rt.object_get(socket, "__cruft_http_agent_owner"),
                        rt.object_get(socket, SOCKET_POOL_NAME_SLOT),
                    ) {
                        agent_forget_socket_member(rt, agent, name.as_str(), socket);
                        refresh_agent_total_socket_count(rt, agent);
                    }
                    rt.set_engine_sentinel(
                        socket,
                        AGENT_DEFAULT_BRIDGE_STREAM_SLOT,
                        Value::Boolean(false),
                    );
                    rt.object_set(socket, "_httpMessage".into(), Value::Null);
                    socket
                } else {
                    crate::net::make_socket(rt, stream_id, realm)
                };

                rt.object_set(socket, "parser".into(), Value::Null);
                let head = crate::net::net_buffer_from_bytes(rt, &head_bytes);
                let _ = emit_res_event(
                    rt,
                    request,
                    "upgrade",
                    vec![Value::Object(r), Value::Object(socket), head],
                );
                finished = true;
            }
            ClientMsg::BridgeTunnel(head, head_bytes) => {
                let r = make_incoming(rt, &head, visible_header_limit(rt, request));
                apply_client_response_high_water_mark(rt, r, request);
                let socket = match rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    Value::Object(socket) => socket,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "CONNECT missing client socket".into(),
                        ))
                    }
                };

                let decoder_end_listener =
                    rt.object_get(request, "__cruft_http_transport_end_listener");
                clear_custom_agent_transport(rt, request, socket);
                let remove = rt.spec_get(&Value::Object(socket), "removeListener")?;
                if rt.is_callable(&remove) {
                    for (event, slot) in [
                        ("data", "__cruft_http_transport_data_listener"),
                        ("end", "__cruft_http_transport_end_listener"),
                        ("error", "__cruft_http_transport_error_listener"),
                        ("close", "__cruft_http_transport_close_listener"),
                        ("error", "__cruft_http_agent_error_listener"),
                        ("end", "__cruft_http_agent_end_listener"),
                        ("agentRemove", "__cruft_http_agent_remove_listener"),
                        ("connect", "__cruft_http_connect_timeout_listener"),
                        ("timeout", "__cruft_agent_timeout_listener"),
                        ("timeout", "timeoutCb"),
                        ("timeout", "__cruft_request_timeout_forwarder"),
                    ] {
                        let listener = if slot.starts_with("__cruft_http_agent_") {
                            rt.object_get(socket, slot)
                        } else {
                            rt.object_get(request, slot)
                        };
                        if rt.is_callable(&listener) {
                            rt.call_function(
                                remove.clone(),
                                Value::Object(socket),
                                vec![
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from(event),
                                    )),
                                    listener,
                                ],
                            )?;
                        }
                    }
                }

                if rt.is_callable(&decoder_end_listener) {
                    let on = rt.spec_get(&Value::Object(socket), "on")?;
                    if rt.is_callable(&on) {
                        rt.call_function(
                            on,
                            Value::Object(socket),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "end",
                                ))),
                                decoder_end_listener,
                            ],
                        )?;
                    }
                }
                if let (Value::Object(agent), Value::String(name)) = (
                    rt.object_get(socket, "__cruft_http_agent_owner"),
                    rt.object_get(socket, SOCKET_POOL_NAME_SLOT),
                ) {
                    agent_forget_socket_member(rt, agent, name.as_str(), socket);
                    refresh_agent_total_socket_count(rt, agent);
                }
                rt.set_engine_sentinel(socket, SOCKET_FREE_SLOT, Value::Boolean(false));
                rt.object_set(socket, "_httpMessage".into(), Value::Null);
                let head = crate::net::net_buffer_from_bytes(rt, &head_bytes);
                let _ = emit_res_event(
                    rt,
                    request,
                    "connect",
                    vec![Value::Object(r), Value::Object(socket), head],
                );
                finished = true;
            }
            ClientMsg::Keylog(lines) => {

                if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    rt.object_set(socket, "encrypted".into(), Value::Boolean(true));
                    let agent = match rt.object_get(request, "agent") {
                        Value::Object(agent) => Some(agent),
                        _ => None,
                    };
                    match agent {
                        Some(agent) => crate::tls::tls_emit_keylog(rt, agent, Some(socket), &lines),
                        None => crate::tls::tls_emit_keylog(rt, socket, None, &lines),
                    }
                }
            }
            ClientMsg::Head(
                head,
                selected_alpn,
                session_material,
                tls13_session_materials,
                tls12,
                session_reused,
                cipher_suite,
                selected_group,
                local_finished,
                peer_finished,
                peer_certificate,
                peer_verification_error,
                peer_addr,
            ) => {
                let socket = match rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    Value::Object(socket) => socket,
                    _ => {
                        let socket = new_object(rt);
                        rt.object_set(socket, "writable".into(), Value::Boolean(true));
                        rt.object_set(socket, "readable".into(), Value::Boolean(true));
                        rt.object_set(request, "socket".into(), Value::Object(socket));
                        rt.object_set(request, "connection".into(), Value::Object(socket));
                        rt.set_engine_sentinel(request, CLIENT_SOCKET_SLOT, Value::Object(socket));
                        socket
                    }
                };
                match selected_alpn {
                    Some(protocol) => rt.object_set(
                        socket,
                        "alpnProtocol".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(protocol))),
                    ),
                    None => rt.object_set(socket, "alpnProtocol".into(), Value::Boolean(false)),
                }
                crate::net::install_emitter(rt, socket);
                crate::tls::install_tls_socket_introspection_methods(rt, socket);
                if let Some(tls12) = tls12 {
                    rt.set_engine_sentinel(
                        socket,
                        "__tls_protocol",
                        crate::tls::tls_protocol_value(tls12),
                    );
                }
                rt.set_engine_sentinel(
                    socket,
                    "__tls_session_reused",
                    Value::Boolean(session_reused.unwrap_or(false)),
                );
                if let (Some(tls12), Some(cipher_suite)) = (tls12, cipher_suite) {
                    let cipher = crate::tls::tls_cipher_descriptor(rt, cipher_suite, tls12);
                    rt.set_engine_sentinel(socket, "__tls_cipher", cipher);
                }
                if let Some(selected_group) = selected_group {
                    crate::tls::set_tls_ephemeral_key_info(rt, socket, selected_group);
                }
                if let Some(material) = session_material.as_deref() {
                    crate::tls::set_tls_session_material_bytes(rt, socket, material);
                }
                if !matches!(
                    rt.object_get(request, "__cruft_aborted"),
                    Value::Boolean(true)
                ) && !matches!(
                    rt.object_get(request, "__cruft_socket_emitted"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(request, "__cruft_socket_emitted", Value::Boolean(true));
                    let _ = emit_res_event(rt, request, "socket", vec![Value::Object(socket)]);
                }
                for material in tls13_session_materials {
                    let emitted = match rt.object_get(socket, "__tls_http_session_event_count") {
                        Value::Number(count) => count as usize,
                        _ => 0,
                    };
                    if emitted >= 2 {
                        break;
                    }
                    rt.set_engine_sentinel(
                        socket,
                        "__tls_http_session_event_count",
                        Value::Number((emitted + 1) as f64),
                    );
                    crate::tls::set_tls_session_material_bytes(rt, socket, &material);
                    let buffer = crate::net::net_buffer_from_bytes(rt, &material);
                    crate::net::net_emit(rt, socket, "session", vec![buffer]);
                }
                crate::tls::set_tls_finished_material(
                    rt,
                    socket,
                    local_finished.as_deref(),
                    peer_finished.as_deref(),
                );
                crate::tls::set_tls_peer_certificate(rt, socket, peer_certificate.as_ref());
                let insecure = matches!(
                    rt.object_get(request, "__cruft_insecure"),
                    Value::Boolean(true)
                );
                rt.object_set(socket, "encrypted".into(), Value::Boolean(true));
                if let Some(addr) = peer_addr {
                    let (address, family) = match addr.ip() {
                        std::net::IpAddr::V4(ip) => (ip.to_string(), "IPv4"),
                        std::net::IpAddr::V6(ip) => (ip.to_string(), "IPv6"),
                    };
                    let js = |text: &str| {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(text)))
                    };
                    rt.object_set(socket, "remoteAddress".into(), js(&address));
                    rt.object_set(
                        socket,
                        "remotePort".into(),
                        Value::Number(addr.port() as f64),
                    );
                    rt.object_set(socket, "remoteFamily".into(), js(family));
                }

                rt.object_set(
                    socket,
                    "authorized".into(),
                    Value::Boolean(!insecure && peer_verification_error.is_none()),
                );
                rt.object_set(
                    socket,
                    "authorizationError".into(),
                    match peer_verification_error {
                        Some(code) => {
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code)))
                        }
                        None => Value::Null,
                    },
                );
                let r = make_incoming(rt, &head, visible_header_limit(rt, request));
                apply_client_response_high_water_mark(rt, r, request);
                rt.object_set(
                    request,
                    "shouldKeepAlive".into(),
                    Value::Boolean(response_should_keep_alive(rt, r)),
                );
                rt.set_engine_sentinel(r, "__cruft_client_request", Value::Object(request));

                rt.object_set(r, "req".into(), Value::Object(request));
                if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    rt.object_set(r, "socket".into(), Value::Object(socket));
                    rt.object_set(r, "connection".into(), Value::Object(socket));
                }
                res = Some(r);
                rt.set_engine_sentinel(request, "__cruft_client_response", Value::Object(r));
                rt.set_engine_sentinel(request, "__cruft_response_started", Value::Boolean(true));

                rt.retain_host_roots(
                    root_key.clone(),
                    vec![Value::Object(request), Value::Object(r)],
                );
                let cb = rt.object_get(request, "__cruft_cb");
                if rt.is_callable(&cb) {

                    crate::host_callback::deliver_user_callback(
                        rt,
                        cb,
                        Value::Object(request),
                        vec![Value::Object(r)],
                        None,
                    )?;
                }
                let _ = emit_res_event(rt, request, "response", vec![Value::Object(r)]);

                if matches!(
                    rt.object_get(r, "__cruft_res_flowing"),
                    Value::Boolean(true)
                ) {
                    deliver_res_body(rt, r);
                }
            }
            ClientMsg::Chunk(bytes) => {
                if let Some(r) = res {
                    res_push_chunk(rt, r, &bytes);
                }
            }
            ClientMsg::Trailers(pairs) => {

                if let Some(r) = res {
                    let trailers = new_object(rt);
                    let raw = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    let mut n = 0.0;
                    for (name, value) in &pairs {
                        rt.object_set(
                            trailers,
                            name.to_ascii_lowercase(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                value.clone(),
                            ))),
                        );
                        rt.object_set(
                            raw,
                            n.to_string(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                name.clone(),
                            ))),
                        );
                        rt.object_set(
                            raw,
                            (n + 1.0).to_string(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                value.clone(),
                            ))),
                        );
                        n += 2.0;
                    }
                    rt.object_set(raw, "length".into(), Value::Number(n));
                    rt.object_set(r, "trailers".into(), Value::Object(trailers));
                    rt.object_set(r, "rawTrailers".into(), Value::Object(raw));
                }
            }
            ClientMsg::End(_idle_plain_stream) => {
                if let Some(r) = res {

                    if !matches!(
                        rt.object_get(request, "__cruft_completed"),
                        Value::Boolean(true)
                    ) {
                        rt.set_engine_sentinel(request, "__cruft_completed", Value::Boolean(true));
                        rt.object_set(request, "destroyed".into(), Value::Boolean(true));
                    }
                    if let Value::Object(socket) = rt.object_get(r, "socket") {

                        clear_custom_agent_transport(rt, request, socket);

                        let remove_listener =
                            rt.spec_get(&Value::Object(socket), "removeListener")?;
                        if rt.is_callable(&remove_listener) {
                            for listener in [
                                rt.object_get(request, "timeoutCb"),
                                rt.object_get(request, "__cruft_request_timeout_forwarder"),
                            ] {
                                if rt.is_callable(&listener) {
                                    rt.call_function(
                                        remove_listener.clone(),
                                        Value::Object(socket),
                                        vec![
                                            Value::String(Rc::new(
                                                rusty_js_runtime::value::JsString::from("timeout"),
                                            )),
                                            listener,
                                        ],
                                    )?;
                                }
                            }
                        }
                        if request_says_connection_close(rt, request)
                            || response_says_connection_close(rt, r)
                            || response_uses_eof_framing(rt, r)
                            || !response_should_keep_alive(rt, r)
                        {
                            if let (Value::Object(agent), Value::String(name)) = (
                                rt.object_get(socket, "__cruft_http_agent_owner"),
                                rt.object_get(socket, SOCKET_POOL_NAME_SLOT),
                            ) {
                                agent_forget_socket_member(rt, agent, name.as_str(), socket);
                            }
                        } else if let Value::Object(agent) =
                            rt.object_get(socket, "__cruft_http_agent_owner")
                        {
                            let keep_socket_alive =
                                rt.spec_get(&Value::Object(agent), "keepSocketAlive")?;
                            let keep_socket_alive = if rt.is_callable(&keep_socket_alive) {
                                !matches!(
                                    rt.call_function(
                                        keep_socket_alive,
                                        Value::Object(agent),
                                        vec![Value::Object(socket)],
                                    )?,
                                    Value::Boolean(false) | Value::Undefined | Value::Null
                                )
                            } else {
                                matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true))
                            };

                            crate::net::progress_pending_socket_write(rt, socket);

                            let transport_drained = matches!(
                                rt.object_get(socket, "writableLength"),
                                Value::Number(length) if length <= 0.0
                            );
                            let keep = keep_socket_alive && transport_drained;
                            rt.set_engine_sentinel(
                                request,
                                "__cruft_agent_keep_socket_alive",
                                Value::Boolean(keep),
                            );
                            if keep {
                                http_agent_mark_socket_free(rt, socket);
                                if matches!(
                                    rt.object_get(request, "__cruft_http_default_agent_transport"),
                                    Value::Boolean(true)
                                ) {

                                    rt.set_engine_sentinel(
                                        socket,
                                        AGENT_DEFAULT_BRIDGE_STREAM_SLOT,
                                        Value::Boolean(false),
                                    );
                                    if let (Value::Number(stream_id), Value::String(pool_name)) = (
                                        rt.object_get(socket, "__net_stream_id"),
                                        rt.object_get(socket, SOCKET_POOL_NAME_SLOT),
                                    ) {
                                        idle_plain_watch = Some((
                                            agent,
                                            socket,
                                            pool_name.as_str().to_string(),
                                            stream_id as u64,
                                        ));
                                    }
                                }
                            } else if keep_socket_alive {

                                let free_agent = agent;
                                let free_socket = socket;
                                let free_name = match rt.object_get(socket, SOCKET_POOL_NAME_SLOT) {
                                    Value::String(name) => name.as_str().to_string(),
                                    _ => String::new(),
                                };
                                let on_queue_empty = crate::register::make_callable(
                                    rt,
                                    "http.agent.freeAfterWriteDrain",
                                    move |rt, _args| {
                                        if !matches!(
                                            rt.object_get(free_socket, "destroyed"),
                                            Value::Boolean(true)
                                        ) && matches!(
                                            rt.object_get(free_socket, "writableLength"),
                                            Value::Number(length) if length <= 0.0
                                        ) {
                                            http_agent_mark_socket_free(rt, free_socket);
                                            agent_pool_key_present(
                                                rt,
                                                free_agent,
                                                "freeSockets",
                                                free_name.as_str(),
                                                true,
                                            );
                                            refresh_agent_total_socket_count(rt, free_agent);
                                        }
                                        Ok(Value::Undefined)
                                    },
                                );
                                let once = rt.spec_get(&Value::Object(socket), "once")?;
                                if rt.is_callable(&once) {
                                    rt.call_function(
                                        once,
                                        Value::Object(socket),
                                        vec![
                                            Value::String(Rc::new(
                                                rusty_js_runtime::value::JsString::from(
                                                    "__cruft_net_write_queue_empty",
                                                ),
                                            )),
                                            Value::Object(on_queue_empty),
                                        ],
                                    )?;
                                }
                            } else if let Value::String(name) =
                                rt.object_get(socket, SOCKET_POOL_NAME_SLOT)
                            {
                                agent_forget_socket_member(rt, agent, name.as_str(), socket);
                            }
                        }
                        if !response_should_keep_alive(rt, r)
                            || matches!(
                                rt.object_get(request, "__cruft_agent_keep_alive"),
                                Value::Boolean(false)
                            )
                        {

                            rt.object_set(request, "destroyed".into(), Value::Boolean(true));
                            let destroy = rt.object_get(socket, "destroy");
                            if rt.is_callable(&destroy) {
                                let _ =
                                    rt.call_function(destroy, Value::Object(socket), Vec::new());
                            }
                        }
                    }

                    res_mark_ended(rt, r);
                }
                if let Err(e) = emit_http_resource_destroy_once(rt, request) {
                    result = Err(e);
                    break;
                }
                finished = true;
            }
            ClientMsg::ParserErr => {
                if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    clear_custom_agent_transport(rt, request, socket);
                    let remove = rt.spec_get(&Value::Object(socket), "removeListener")?;
                    if rt.is_callable(&remove) {
                        for (event, slot) in [
                            ("data", "__cruft_http_transport_data_listener"),
                            ("end", "__cruft_http_transport_end_listener"),
                        ] {
                            let listener = rt.object_get(request, slot);
                            if rt.is_callable(&listener) {
                                rt.call_function(
                                    remove.clone(),
                                    Value::Object(socket),
                                    vec![
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(event),
                                        )),
                                        listener,
                                    ],
                                )?;
                            }
                        }
                    }
                }
                let error = invalid_response_start_parse_error(rt);
                let _ = emit_res_event(rt, request, "error", vec![error]);
                finished = true;
            }
            ClientMsg::Err(e, raw_packet) => {
                if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    clear_custom_agent_transport(rt, request, socket);

                    let destroy = rt.object_get(socket, "destroy");
                    if rt.is_callable(&destroy) {
                        let _ = rt.call_function(destroy, Value::Object(socket), Vec::new());
                    }
                }

                match res {
                    Some(r) => {
                        if matches!(
                            rt.object_get(request, "__cruft_destroyed"),
                            Value::Boolean(true)
                        ) {

                            finished = true;
                            continue;
                        }
                        let truncated = e == crate::http_client::TRUNCATED_RESPONSE_BODY;
                        let ev = if truncated {
                            incoming_aborted_error(rt)
                        } else {
                            client_error_value(rt, e)
                        };
                        if truncated {
                            rt.object_set(r, "aborted".into(), Value::Boolean(true));
                            let _ = emit_res_event(rt, r, "aborted", Vec::new());
                        }
                        res_fail(rt, r, ev.clone());
                        let _ = emit_res_event(rt, r, "error", vec![ev]);
                    }
                    None => {

                        let ev = raw_packet
                            .as_deref()
                            .and_then(|packet| {
                                client_response_parse_error_with_packet(rt, &e, packet)
                            })
                            .or_else(|| client_response_parse_error(rt, &e))
                            .unwrap_or_else(|| client_connect_error_value(rt, &e, request));
                        let _ = emit_res_event(rt, request, "error", vec![ev]);

                        if let (Value::Object(socket), Value::Object(agent), Value::String(name)) = (
                            rt.object_get(request, CLIENT_SOCKET_SLOT),
                            rt.object_get(request, "__cruft_http_agent"),
                            rt.object_get(request, "__cruft_agent_origin"),
                        ) {
                            agent_forget_socket_member(rt, agent, name.as_str(), socket);
                            rt.set_engine_sentinel(socket, SOCKET_FREE_SLOT, Value::Boolean(false));
                            rt.object_set(socket, "destroyed".into(), Value::Boolean(true));
                        }
                    }
                }
                finished = true;
            }
        }
    }
    rt.als_context_replace(saved_async_context);
    rt.exit_realm(prior);
    result?;

    if finished {

        if !matches!(
            rt.object_get(request, "__cruft_aborted"),
            Value::Boolean(true)
        ) {
            if !matches!(
                rt.object_get(request, "__cruft_completed"),
                Value::Boolean(true)
            ) {
                rt.set_engine_sentinel(request, "__cruft_completed", Value::Boolean(true));
                rt.object_set(request, "destroyed".into(), Value::Boolean(true));
            }
            if !matches!(
                rt.object_get(request, "__cruft_close_emitted"),
                Value::Boolean(true)
            ) {
                rt.set_engine_sentinel(request, "__cruft_close_emitted", Value::Boolean(true));
                let _ = emit_res_event(rt, request, "close", Vec::new());
            }
        }
        rt.release_host_roots(&root_key);
        PENDING_CLIENT_REQS.with(|v| {
            let mut vv = v.borrow_mut();
            if let Some(slot) = vv.get_mut(idx) {
                *slot = None;
            }
            vv.retain(|x| x.is_some());
        });
        let slot_released = matches!(
            rt.object_get(request, "__cruft_agent_slot_released"),
            Value::Boolean(true)
        );
        if let (Value::Object(agent), Value::String(origin)) = (
            rt.object_get(request, "__cruft_http_agent"),
            rt.object_get(request, "__cruft_agent_origin"),
        ) {
            let active_same_origin = PENDING_CLIENT_REQS.with(|v| {
                v.borrow().iter().flatten().any(|pending| {
                    pending.agent_id == agent_id
                        && matches!(rt.object_get(pending.request, "__cruft_http_agent"), Value::Object(owner) if owner == agent)
                        && !matches!(rt.object_get(pending.request, "__cruft_agent_slot_released"), Value::Boolean(true))
                        && matches!(rt.object_get(pending.request, "__cruft_agent_origin"), Value::String(ref value) if value.as_str() == origin.as_str())
                })
            });
            agent_pool_key_present(rt, agent, "sockets", origin.as_str(), active_same_origin);
            let keep_alive = matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true));
            let max_free_sockets = match rt.object_get(agent, "maxFreeSockets") {
                Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => capacity,
                _ => 256.0,
            };
            let max_total_sockets = match rt.object_get(agent, "maxTotalSockets") {
                Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => {
                    capacity as usize
                }
                _ => usize::MAX,
            };
            if let Value::Object(free) = rt.object_get(agent, "freeSockets") {
                while rt.ordinary_own_enumerable_string_keys(free).len() >= max_total_sockets
                    && max_total_sockets != usize::MAX
                {
                    let Some(evicted) = rt
                        .ordinary_own_enumerable_string_keys(free)
                        .into_iter()
                        .find(|key| key != origin.as_str())
                    else {
                        break;
                    };
                    let _ = rt.delete_own_via(
                        &Value::Object(free),
                        &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(evicted))),
                    );
                }
            }
            let keep_socket_alive = matches!(
                rt.object_get(request, "__cruft_agent_keep_socket_alive"),
                Value::Boolean(true)
            );
            agent_pool_key_present(
                rt,
                agent,
                "freeSockets",
                origin.as_str(),
                keep_alive
                    && keep_socket_alive
                    && max_free_sockets > 0.0
                    && !active_same_origin
                    && !slot_released,
            );
            if !slot_released && keep_socket_alive {
                if let Value::Object(socket) = rt.object_get(request, CLIENT_SOCKET_SLOT) {
                    http_agent_emit_socket_free(rt, socket);
                }
            }
            refresh_agent_total_socket_count(rt, agent);
        }
        if let Some((agent, socket, pool_name, stream_id)) = idle_plain_watch.take() {
            http_agent_watch_idle_plain_stream(rt, agent, socket, pool_name, stream_id);
        }

        if !slot_released {
            if let (Some((agent, _)), Value::String(origin)) = (
                client_agent_max_sockets(rt, request),
                rt.object_get(request, "__cruft_agent_origin"),
            ) {
                dispatch_next_queued_client_request(rt, agent, origin.as_str())?;
            }
            if let Some((agent, _)) = client_agent_max_total_sockets(rt, request) {
                dispatch_next_agent_queued_client_request(rt, agent)?;
            }
        }
    } else {

        PENDING_CLIENT_REQS.with(|v| {
            let mut vv = v.borrow_mut();
            if let Some(Some(p)) = vv.get_mut(idx) {
                if p.agent_id == agent_id {
                    p.res = res;
                }
            }
        });
    }
    Ok(true)
}

pub fn has_pending_client(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    PENDING_CLIENT_REQS.with(|v| {
        v.borrow()
            .iter()
            .any(|x| x.as_ref().is_some_and(|p| p.agent_id == agent_id))
    }) || QUEUED_CLIENT_REQS.with(|v| v.borrow().iter().any(|q| q.agent_id == agent_id))
}

fn validate_server_constructor_options(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(), RuntimeError> {
    match args.first() {
        None | Some(Value::Undefined) => Ok(()),
        Some(value) if rt.is_callable(value) => Ok(()),
        Some(Value::Object(id)) if !is_js_array(rt, *id) => Ok(()),
        _ => Err(http2_compat_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options\" argument must be of type object.",
        )),
    }
}

fn make_http_namespace(rt: &mut Runtime, net_cap: caps::Net) -> ObjectRef {
    let http = new_object(rt);
    let high_water_mark_symbol = internal_http_outgoing_high_water_mark_symbol(rt);
    rt.object_set(http, "kHighWaterMark".into(), high_water_mark_symbol);

    register_method(rt, http, "request", |rt, args| {
        client_request(rt, false, args)
    });
    register_method(rt, http, "get", |rt, args| {
        let req = client_request(rt, false, args)?;
        if let Value::Object(id) = &req {

            let end = rt.spec_get(&Value::Object(*id), "end")?;
            if rt.is_callable(&end) {
                rt.call_function(end, Value::Object(*id), Vec::new())?;
            }
        }
        Ok(req)
    });
    let create_server_net_cap = net_cap.clone();
    register_method(rt, http, "createServer", move |rt, args| {
        validate_server_constructor_options(rt, args)?;
        let handler = match args {
            [first, ..] if rt.is_callable(first) => first.clone(),
            [_, second, ..] if rt.is_callable(second) => second.clone(),
            _ => Value::Undefined,
        };
        let server = make_server_object(rt, handler, create_server_net_cap.clone())?;
        apply_server_options(rt, server, args)?;
        Ok(Value::Object(server))
    });

    let agent_proto = new_object(rt);
    if let Some(parent_proto) = crate::net::ee_proto(rt) {
        rt.set_object_prototype_internal(agent_proto, Some(parent_proto));
    }
    register_method(rt, http, "Agent", move |rt, args| {

        let id = rt.alloc_object(rusty_js_runtime::Object::new_ordinary());
        if let Some(Value::Object(options)) = args.first() {
            match rt.object_get(*options, "maxTotalSockets") {
                Value::Undefined => {}
                Value::Number(value)
                    if value == f64::INFINITY || (value.is_finite() && value >= 1.0) => {}
                Value::Number(value) => {
                    let message = format!(
                        "The value of \"maxTotalSockets\" is out of range. It must be >= 1. Received {}",
                        value
                    );
                    let error = rusty_js_runtime::intrinsics::make_error_instance(
                        rt,
                        "RangeError",
                        &message,
                    )
                    .map(|error| {
                        rt.object_set(
                            error,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_OUT_OF_RANGE",
                            ))),
                        );
                        Value::Object(error)
                    })
                    .unwrap_or_else(|| {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            message.clone(),
                        )))
                    });
                    return Err(RuntimeError::Thrown(error));
                }
                value => {
                    let received = value_to_string(rt, &value)?;
                    return Err(client_invalid_arg_type(
                        rt,
                        &format!(
                            "The \"maxTotalSockets\" argument must be of type number. Received type {} ('{}')",
                            match value {
                                Value::String(_) => "string",
                                Value::Boolean(_) => "boolean",
                                Value::Null => "object",
                                _ => "unknown",
                            },
                            received
                        ),
                    ));
                }
            }
            if let Value::String(value) = rt.object_get(*options, "scheduling") {
                if !matches!(value.as_str(), "fifo" | "lifo") {
                    let message = format!(
                        "The argument 'scheduling' must be one of: 'fifo', 'lifo'. Received '{}'",
                        value.as_str()
                    );
                    let error = rusty_js_runtime::intrinsics::make_error_instance(
                        rt,
                        "TypeError",
                        &message,
                    )
                    .map(|id| {
                        rt.object_set(
                            id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_INVALID_ARG_VALUE",
                            ))),
                        );
                        Value::Object(id)
                    })
                    .unwrap_or_else(|| {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
                    });
                    return Err(RuntimeError::Thrown(error));
                }
            }
        }

        http_agent_reflect_options(rt, id, args.first());

        let proto = rt.prototype_from_new_target_or(agent_proto)?;
        rt.set_object_prototype_internal(id, Some(proto));

        if proto != agent_proto && rt.obj(proto).has_own_str("createConnection") {
            let default_create_connection = rt.object_get(id, "createConnection");
            if !rt.obj(agent_proto).has_own_str("createConnection") {
                rt.object_set(
                    agent_proto,
                    "createConnection".into(),
                    default_create_connection,
                );
            }
            let _ = rt.delete_own_via(
                &Value::Object(id),
                &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "createConnection",
                ))),
            );
        }
        Ok(Value::Object(id))
    });

    if let Value::Object(agent) = rt.object_get(http, "Agent") {
        rt.object_set(agent_proto, "constructor".into(), Value::Object(agent));
        rt.object_set(agent, "prototype".into(), Value::Object(agent_proto));
        crate::register::register_method(rt, agent_proto, "keepSocketAlive", |rt, args| {
            let socket_is_destroyed = matches!(
                args.first(),
                Some(Value::Object(socket))
                    if matches!(rt.object_get(*socket, "destroyed"), Value::Boolean(true))
            );
            let keep_alive = matches!(
                rt.current_this(),
                Value::Object(agent) if matches!(rt.object_get(agent, "keepAlive"), Value::Boolean(true))
            );
            Ok(Value::Boolean(keep_alive && !socket_is_destroyed))
        });
    }

    let codes = new_object(rt);
    for (code, msg) in &[
        (100, "Continue"),
        (101, "Switching Protocols"),
        (102, "Processing"),
        (103, "Early Hints"),
        (200, "OK"),
        (201, "Created"),
        (202, "Accepted"),
        (203, "Non-Authoritative Information"),
        (204, "No Content"),
        (205, "Reset Content"),
        (206, "Partial Content"),
        (207, "Multi-Status"),
        (208, "Already Reported"),
        (226, "IM Used"),
        (300, "Multiple Choices"),
        (301, "Moved Permanently"),
        (302, "Found"),
        (303, "See Other"),
        (304, "Not Modified"),
        (305, "Use Proxy"),
        (307, "Temporary Redirect"),
        (308, "Permanent Redirect"),
        (400, "Bad Request"),
        (401, "Unauthorized"),
        (402, "Payment Required"),
        (403, "Forbidden"),
        (404, "Not Found"),
        (405, "Method Not Allowed"),
        (406, "Not Acceptable"),
        (407, "Proxy Authentication Required"),
        (408, "Request Timeout"),
        (409, "Conflict"),
        (410, "Gone"),
        (411, "Length Required"),
        (412, "Precondition Failed"),
        (413, "Payload Too Large"),
        (414, "URI Too Long"),
        (415, "Unsupported Media Type"),
        (416, "Range Not Satisfiable"),
        (417, "Expectation Failed"),
        (418, "I'm a Teapot"),
        (421, "Misdirected Request"),
        (422, "Unprocessable Entity"),
        (423, "Locked"),
        (424, "Failed Dependency"),
        (425, "Too Early"),
        (426, "Upgrade Required"),
        (428, "Precondition Required"),
        (429, "Too Many Requests"),
        (431, "Request Header Fields Too Large"),
        (451, "Unavailable For Legal Reasons"),
        (500, "Internal Server Error"),
        (501, "Not Implemented"),
        (502, "Bad Gateway"),
        (503, "Service Unavailable"),
        (504, "Gateway Timeout"),
        (505, "HTTP Version Not Supported"),
        (506, "Variant Also Negotiates"),
        (507, "Insufficient Storage"),
        (508, "Loop Detected"),
        (509, "Bandwidth Limit Exceeded"),
        (510, "Not Extended"),
        (511, "Network Authentication Required"),
    ] {
        set_constant(
            rt,
            codes,
            &code.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from((*msg)))),
        );
    }
    set_constant(rt, http, "STATUS_CODES", Value::Object(codes));

    let methods = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    let names = [
        "ACL",
        "BIND",
        "CHECKOUT",
        "CONNECT",
        "COPY",
        "DELETE",
        "GET",
        "HEAD",
        "LINK",
        "LOCK",
        "M-SEARCH",
        "MERGE",
        "MKACTIVITY",
        "MKCALENDAR",
        "MKCOL",
        "MOVE",
        "NOTIFY",
        "OPTIONS",
        "PATCH",
        "POST",
        "PROPFIND",
        "PROPPATCH",
        "PURGE",
        "PUT",
        "QUERY",
        "REBIND",
        "REPORT",
        "SEARCH",
        "SOURCE",
        "SUBSCRIBE",
        "TRACE",
        "UNBIND",
        "UNLINK",
        "UNLOCK",
        "UNSUBSCRIBE",
    ];
    for (i, n) in names.iter().enumerate() {
        rt.object_set(
            methods,
            i.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from((*n)))),
        );
    }
    rt.object_set(methods, "length".into(), Value::Number(names.len() as f64));
    set_constant(rt, http, "METHODS", Value::Object(methods));

    let sr_proto = ensure_response_proto(rt);
    let sr_ctor = crate::register::make_callable_rooted(
        rt,
        "ServerResponse",
        vec![sr_proto],
        move |rt, args| {
            match args.first() {
                None | Some(Value::Undefined) => {
                    return Err(RuntimeError::TypeError(
                        "Cannot read properties of undefined (reading 'method')".into(),
                    ));
                }
                Some(Value::Null) => {
                    return Err(RuntimeError::TypeError(
                        "Cannot read properties of null (reading 'method')".into(),
                    ));
                }
                _ => {}
            }
            let obj = make_response_object(rt);
            rt.set_object_prototype_internal(obj, Some(sr_proto));

            if let Some(v @ Value::Object(_)) = args.first() {
                rt.object_set(obj, "req".into(), v.clone());
            }
            Ok(Value::Object(obj))
        },
    );
    rt.set_own_frozen_property(sr_ctor, "prototype".into(), Value::Object(sr_proto));
    rt.obj_mut(sr_proto)
        .set_own_internal("constructor".into(), Value::Object(sr_ctor));
    set_constant(rt, http, "ServerResponse", Value::Object(sr_ctor));

    let im_proto = new_object(rt);

    register_method(rt, im_proto, "setTimeout", |rt, args| {
        let this = rt.current_this();
        let Value::Object(message) = this else {
            return Ok(this);
        };
        if let Some(callback) = args.get(1).filter(|cb| rt.is_callable(cb)).cloned() {
            let on = rt.spec_get(&Value::Object(message), "on")?;
            if rt.is_callable(&on) {
                rt.call_function(
                    on,
                    Value::Object(message),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("timeout"))),
                        callback,
                    ],
                )?;
            }
        }
        if let Value::Object(socket) = rt.object_get(message, "socket") {
            let set_timeout = rt.spec_get(&Value::Object(socket), "setTimeout")?;
            if rt.is_callable(&set_timeout) {
                rt.call_function(
                    set_timeout,
                    Value::Object(socket),
                    vec![args.first().cloned().unwrap_or(Value::Undefined)],
                )?;
            }
        }
        Ok(Value::Object(message))
    });
    let im_ctor = crate::register::make_callable_rooted(
        rt,
        "IncomingMessage",
        vec![im_proto],
        move |rt, _args| {
            let obj = make_constructed_incoming_message(rt);
            rt.set_object_prototype_internal(obj, Some(im_proto));
            Ok(Value::Object(obj))
        },
    );
    rt.set_own_frozen_property(im_ctor, "prototype".into(), Value::Object(im_proto));
    rt.obj_mut(im_proto)
        .set_own_internal("constructor".into(), Value::Object(im_ctor));
    set_constant(rt, http, "IncomingMessage", Value::Object(im_ctor));

    rt.engine_helpers
        .insert("__host_http_im_proto".into(), Value::Object(im_proto));

    let server_proto = new_object(rt);
    let server_net_cap = net_cap.clone();
    let server_ctor = crate::register::make_callable(rt, "Server", move |rt, args| {
        validate_server_constructor_options(rt, args)?;
        let handler = args
            .iter()
            .find(|arg| rt.is_callable(arg))
            .cloned()
            .unwrap_or(Value::Undefined);

        let receiver = match rt.current_this() {
            Value::Object(this) => {
                let mut cur = rt.obj(this).proto;
                let mut inherits = false;
                while let Some(proto) = cur {
                    if proto == server_proto {
                        inherits = true;
                        break;
                    }
                    cur = rt.obj(proto).proto;
                }
                inherits.then_some(this)
            }
            _ => None,
        };
        let server = make_server_object_into(rt, receiver, handler, server_net_cap.clone())?;
        apply_server_options(rt, server, args)?;
        Ok(Value::Object(server))
    });
    rt.set_own_frozen_property(server_ctor, "prototype".into(), Value::Object(server_proto));
    rt.obj_mut(server_proto)
        .set_own_internal("constructor".into(), Value::Object(server_ctor));

    rt.engine_helpers.insert(
        "__host_http_server_proto".into(),
        Value::Object(server_proto),
    );
    set_constant(rt, http, "Server", Value::Object(server_ctor));

    let client_request_proto = ensure_client_request_proto(rt);
    let client_request_ctor = crate::register::make_callable(rt, "ClientRequest", |rt, args| {
        client_request(rt, false, args)
    });
    rt.set_own_frozen_property(
        client_request_ctor,
        "prototype".into(),
        Value::Object(client_request_proto),
    );
    rt.obj_mut(client_request_proto)
        .set_own_internal("constructor".into(), Value::Object(client_request_ctor));
    set_constant(
        rt,
        http,
        "ClientRequest",
        Value::Object(client_request_ctor),
    );

    http
}

fn process_request_pure(
    rt: &mut Runtime,
    server: &ActiveHttpServer,
    parsed: &rusty_http_codec::ParsedRequest,
    handler: Value,
    keep: bool,

    stream_id: Option<u64>,
) -> (Vec<u8>, bool) {
    let prior = rt.enter_realm(server.handler_realm);

    let request = new_object(rt);
    rt.object_set(
        request,
        "method".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            parsed.method.clone(),
        ))),
    );

    let host_hdr = parsed
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| "localhost".to_string());
    let abs_url = format!("http://{}{}", host_hdr, parsed.target);
    rt.object_set(
        request,
        "url".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(abs_url))),
    );

    let headers_init = new_object(rt);
    for (n, v) in &parsed.headers {
        rt.object_set(
            headers_init,
            n.to_ascii_lowercase(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(v.clone()))),
        );
    }
    let headers_ctor = rt.global_get("Headers");
    let headers_val = if rt.is_callable(&headers_ctor) {
        rt.construct(headers_ctor, vec![Value::Object(headers_init)])
            .unwrap_or(Value::Object(headers_init))
    } else {
        Value::Object(headers_init)
    };
    rt.object_set(request, "headers".into(), headers_val);
    let body_str = String::from_utf8_lossy(&parsed.body).into_owned();
    rt.object_set(
        request,
        "body".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(body_str))),
    );

    register_method(rt, request, "text", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let body = rt.object_get(this, "body");
        let p = rusty_js_runtime::promise::new_promise(rt);
        rusty_js_runtime::promise::resolve_promise(rt, p, body);
        Ok(Value::Object(p))
    });
    register_method(rt, request, "json", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let body = rt.object_get(this, "body");
        let parsed_v = if let Value::Object(json) = rt.global_get("JSON") {
            let parse = rt.object_get(json, "parse");
            if rt.is_callable(&parse) {
                rt.call_function(parse, Value::Undefined, vec![body])?
            } else {
                Value::Undefined
            }
        } else {
            Value::Undefined
        };
        let p = rusty_js_runtime::promise::new_promise(rt);
        rusty_js_runtime::promise::resolve_promise(rt, p, parsed_v);
        Ok(Value::Object(p))
    });

    let handler_res = rt.call_function(handler, Value::Undefined, vec![Value::Object(request)]);

    if let (Ok(Value::Object(pid)), Some(sid)) = (&handler_res, stream_id) {
        let pending = matches!(
            &rt.obj(*pid).internal_kind,
            rusty_js_runtime::value::InternalKind::Promise(ps)
                if ps.status == rusty_js_runtime::value::PromiseStatus::Pending
        );
        if pending {
            let pid = *pid;
            let handler_realm = server.handler_realm;
            let on_ok = native_function(rt, "cruftHttpAsyncResponse", move |rt, args| {
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                let accepted_ws = crate::ws::take_pending_accept_for_request(rt, request)
                    .map(|(_, handlers, config)| (handlers, config));
                let (status, headers, body) = interpret_pure_response(rt, v);
                let resp = finalize_pure_response(status, headers, body, false);
                let _ = rusty_sockets::stream_write_all(sid, &resp);
                if status == 101 {
                    let (handlers, config) = accepted_ws.unwrap_or((None, Default::default()));
                    let _ = crate::ws::register_server_session(
                        rt,
                        sid,
                        handler_realm,
                        handlers,
                        config,
                    );
                } else {
                    let _ = rusty_sockets::handle_close(sid);
                }
                Ok(Value::Undefined)
            });
            let on_err = native_function(rt, "cruftHttpAsyncReject", move |_rt, _args| {
                let resp = finalize_pure_response(
                    500,
                    Vec::new(),
                    b"Internal Server Error".to_vec(),
                    false,
                );
                let _ = rusty_sockets::stream_write_all(sid, &resp);
                let _ = rusty_sockets::handle_close(sid);
                Ok(Value::Undefined)
            });
            let then = rt.object_get(pid, "then");
            let _ = rt.call_function(then, Value::Object(pid), vec![on_ok, on_err]);
            WENT_ASYNC.with(|c| c.set(true));
            rt.exit_realm(prior);
            return (Vec::new(), false);
        }
    }

    let result = handler_res.and_then(|v| settle_value(rt, v));
    let accepted_ws = result.as_ref().ok().and_then(|_| {
        crate::ws::take_pending_accept_for_request(rt, request)
            .map(|(_, handlers, config)| (handlers, config))
    });
    let (status, headers, body) = match result {
        Ok(v) => interpret_pure_response(rt, v),
        Err(_) => (500, Vec::new(), b"Internal Server Error".to_vec()),
    };
    rt.exit_realm(prior);
    let resp = finalize_pure_response(status, headers, body, keep);
    if status == 101 {
        if let Some(sid) = stream_id {
            let _ = rusty_sockets::stream_write_all(sid, &resp);
            let (handlers, config) = accepted_ws.unwrap_or((None, Default::default()));
            let _ =
                crate::ws::register_server_session(rt, sid, server.handler_realm, handlers, config);
            WENT_ASYNC.with(|c| c.set(true));
            return (Vec::new(), false);
        }
        return (resp, false);
    }
    let keep = keep && !response_says_close(&resp);
    (resp, keep)
}

fn finalize_pure_response(
    status: u16,
    mut headers: Vec<(String, String)>,
    body: Vec<u8>,
    keep: bool,
) -> Vec<u8> {
    if !headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("connection"))
    {
        headers.push((
            "connection".into(),
            if keep { "keep-alive" } else { "close" }.into(),
        ));
    }
    let reason = status_reason(status);
    rusty_http_codec::serialize_response(status, reason, &headers, &body)
}

fn status_reason(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        101 => "Switching Protocols",
        102 => "Processing",
        103 => "Early Hints",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        203 => "Non-Authoritative Information",
        204 => "No Content",
        205 => "Reset Content",
        206 => "Partial Content",
        207 => "Multi-Status",
        208 => "Already Reported",
        226 => "IM Used",
        300 => "Multiple Choices",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        305 => "Use Proxy",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        418 => "I'm a Teapot",
        421 => "Misdirected Request",
        422 => "Unprocessable Entity",
        423 => "Locked",
        424 => "Failed Dependency",
        425 => "Too Early",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        506 => "Variant Also Negotiates",
        507 => "Insufficient Storage",
        508 => "Loop Detected",
        509 => "Bandwidth Limit Exceeded",
        510 => "Not Extended",
        511 => "Network Authentication Required",
        _ => "unknown",
    }
}

fn settle_value(rt: &mut Runtime, v: Value) -> Result<Value, RuntimeError> {
    use rusty_js_runtime::value::{InternalKind, PromiseStatus};
    let id = match &v {
        Value::Object(id) if matches!(rt.obj(*id).internal_kind, InternalKind::Promise(_)) => *id,
        _ => return Ok(v),
    };
    let mut ticks = 0u32;
    loop {
        if let InternalKind::Promise(ps) = &rt.obj(id).internal_kind {
            match ps.status {
                PromiseStatus::Fulfilled => return Ok(ps.value.clone()),
                PromiseStatus::Rejected => {
                    return Err(RuntimeError::TypeError(
                        "cruft:http: handler promise rejected".into(),
                    ))
                }
                PromiseStatus::Pending => {}
            }
        }
        match rusty_js_runtime::job_queue::pump_one_tick(rt) {
            Ok(true) => {}
            Ok(false) => {

                let napi = rusty_js_runtime::napi::drain_main_inbox(rt) > 0;
                let due = crate::timer::drain_due_pairs_for_runtime(rt);
                if !due.is_empty() {
                    for (id, cb, args, repeat, async_context, async_resource, _) in due {
                        let roots = crate::timer::roots_for_callback_with_resource(
                            &cb,
                            &args,
                            async_resource,
                        );
                        rt.enqueue_host_phase_rooted_with_async_context(
                            HostEnqueuePhase::TimerCallbackMacrotask,
                            "timer callback",
                            roots,
                            async_context,
                            move |rt| {
                                if let Some(resource) = async_resource {
                                    let _ = crate::node_stubs::async_hooks_call_with_global_resource_and_microtasks(
                                        rt,
                                        resource,
                                        cb,
                                        Value::Undefined,
                                        args,
                                    );
                                } else {
                                    crate::host_callback::deliver_user_callback(
                                        rt,
                                        cb,
                                        Value::Undefined,
                                        args,
                                        None,
                                    )?;
                                }
                                if repeat {
                                    crate::timer::rearm_admitted_repeat(rt, id);
                                }
                                if !repeat {
                                    if let Some(resource) = async_resource {
                                    crate::node_stubs::async_hooks_emit_destroy_for_global(
                                        rt,
                                        Value::Object(resource),
                                    )?;
                                    }
                                }
                                Ok(())
                            },
                        );
                        if !repeat {
                            crate::timer::release_roots(rt, id);
                        }
                    }
                } else if !napi {

                }
            }
            Err(e) => return Err(e),
        }
        ticks += 1;
        if ticks > 500_000 {
            return Err(RuntimeError::TypeError(
                "cruft:http: handler did not settle".into(),
            ));
        }
    }
}

fn interpret_pure_response(rt: &mut Runtime, v: Value) -> (u16, Vec<(String, String)>, Vec<u8>) {
    match v {
        Value::String(s) => (
            200,
            vec![("content-type".into(), "text/plain; charset=utf-8".into())],
            s.as_bytes().to_vec(),
        ),
        Value::Object(o) => {
            let status = match rt.object_get(o, "status") {
                Value::Number(n) => n as u16,
                _ => 200,
            };

            let body = match rt.object_get(o, "__body_bytes") {
                Value::String(s) => s.as_str().chars().map(|c| c as u8).collect(),
                _ => match rt.object_get(o, "body") {
                    Value::String(s) => s.as_bytes().to_vec(),
                    Value::Undefined => Vec::new(),
                    other => value_to_bytes(rt, &other).unwrap_or_default(),
                },
            };
            let mut headers = Vec::new();
            if let Value::Object(hid) = rt.object_get(o, "headers") {

                let bag = match rt.object_get(hid, "__headers") {
                    Value::Object(b) => b,
                    _ => hid,
                };
                for key in rt.ordinary_own_enumerable_string_keys(bag) {
                    let val = rt.object_get(bag, &key);
                    if let Ok(s) = value_to_string(rt, &val) {
                        headers.push((key.clone(), s));
                    }
                }
            }
            (status, headers, body)
        }
        _ => (200, Vec::new(), Vec::new()),
    }
}

pub(crate) fn set_cruft_fetch_handler(rt: &mut Runtime, server_object: ObjectRef, handler: Value) {
    set_internal_slot(rt, server_object, CRUFT_FETCH_HANDLER_SLOT, handler);
}

fn make_cruft_http_server(
    rt: &mut Runtime,
    handler: Value,
    net_cap: caps::Net,
) -> Result<ObjectRef, RuntimeError> {
    let server = make_server_object(rt, Value::Undefined, net_cap)?;
    set_internal_slot(rt, server, CRUFT_FETCH_HANDLER_SLOT, handler);
    Ok(server)
}

pub fn install_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);

    let net_cap = caps::Net::none();
    let cap = net_cap.clone();
    register_method(rt, ns, "createServer", move |rt, args| {
        let handler = match args.first() {
            Some(h) if rt.is_callable(h) => h.clone(),
            _ => Value::Undefined,
        };
        let server = make_cruft_http_server(rt, handler, cap.clone())?;
        Ok(Value::Object(server))
    });

    register_method(rt, ns, "createSecureServer", |rt, args| {
        let handler = args.get(1).cloned().unwrap_or(Value::Undefined);
        let server = crate::tls::do_create_https_server(rt, args)?;
        if let Value::Object(sid) = server {
            set_internal_slot(rt, sid, CRUFT_FETCH_HANDLER_SLOT, handler);
        }
        Ok(server)
    });

    register_method(rt, ns, "request", |rt, args| {
        client_request(rt, false, args)
    });
    rt.define_global_property("__cruft_http", Value::Object(ns));

    let serve_ns = new_object(rt);
    register_method(rt, serve_ns, "staticDir", |rt, args| {
        let root = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "cruft:serve.staticDir: root path string required".into(),
                ))
            }
        };
        let options = args.get(1).cloned().unwrap_or(Value::Undefined);
        let index = match options {
            Value::Object(id) => match rt.object_get(id, "index") {
                Value::String(s) => Some(s.as_str().to_string()),
                Value::Boolean(false) | Value::Null => None,
                _ => Some("index.html".to_string()),
            },
            _ => Some("index.html".to_string()),
        };
        let resolver = make_static_dir_resolver(rt, root, index);
        Ok(Value::Object(resolver))
    });
    let serve_cap = net_cap.clone();
    register_method(rt, serve_ns, "serve", move |rt, args| {
        let opts = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "cruft:serve.serve: options object required".into(),
                ))
            }
        };
        serve_from_options(rt, opts, serve_cap.clone(), "cruft:serve.serve")
    });
    rt.define_global_property("__cruft_serve", Value::Object(serve_ns));
}

pub fn install_bun_global(rt: &mut Runtime) {
    let bun_ns = new_object(rt);
    let bun_cap = caps::Net::full();
    register_method(rt, bun_ns, "serve", move |rt, args| {
        let opts = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Bun.serve: options object required".into(),
                ))
            }
        };
        serve_from_options(rt, opts, bun_cap.clone(), "Bun.serve")
    });
    rt.define_global_property("Bun", Value::Object(bun_ns));
}

fn internal_http_out_headers_symbol(rt: &mut Runtime) -> Result<Value, RuntimeError> {
    rt.symbol_for_via(&[Value::String(Rc::new(
        rusty_js_runtime::value::JsString::from("nodejs.http.kOutHeaders"),
    ))])
}

fn internal_http_outgoing_high_water_mark_symbol(rt: &mut Runtime) -> Value {
    const GLOBAL: &str = "__cruft_http_outgoing_high_water_mark_symbol";
    match rt.global_get(GLOBAL) {
        symbol @ Value::Symbol(_) => symbol,
        _ => {
            let symbol = Value::Symbol(Rc::new("kHighWaterMark".to_string()));
            rt.define_global_property(GLOBAL, symbol.clone());
            symbol
        }
    }
}

fn internal_http_server_connections_checking_interval_symbol(rt: &mut Runtime) -> Value {
    const KEY: &str = "__host_http_server_connections_checking_interval_symbol";
    match rt.engine_helpers.get(KEY).cloned() {
        Some(existing @ Value::Symbol(_)) => existing,
        _ => {
            let symbol = Value::Symbol(Rc::new(
                "http.server.connectionsCheckingInterval".to_string(),
            ));

            rt.engine_helpers.insert(KEY.to_string(), symbol.clone());
            symbol
        }
    }
}

pub(crate) fn install_server_connections_checking_interval(rt: &mut Runtime, server: ObjectRef) {
    destroy_server_connections_checking_interval(rt, server);
    let timer = new_object(rt);

    rt.object_set(timer, "_idleTimeout".into(), Value::Number(30_000.0));
    rt.object_set(timer, "_repeat".into(), Value::Number(30_000.0));
    rt.object_set(timer, "_destroyed".into(), Value::Boolean(false));
    rt.set_engine_sentinel(
        server,
        SERVER_CONNECTIONS_CHECKING_INTERVAL_SLOT,
        Value::Object(timer),
    );
    let Value::Symbol(symbol) = internal_http_server_connections_checking_interval_symbol(rt)
    else {
        return;
    };
    rt.obj_mut(server).dict_mut().insert(
        PropertyKey::Symbol(symbol),
        PropertyDescriptor {
            value: Value::Object(timer),
            writable: true,
            enumerable: false,
            configurable: true,
            getter: None,
            setter: None,
        },
    );
}

pub(crate) fn destroy_server_connections_checking_interval(rt: &mut Runtime, server: ObjectRef) {
    if let Value::Object(timer) = rt.object_get(server, SERVER_CONNECTIONS_CHECKING_INTERVAL_SLOT) {
        rt.object_set(timer, "_destroyed".into(), Value::Boolean(true));
    }
}

pub fn make_internal_http_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    if let Ok(symbol) = internal_http_out_headers_symbol(rt) {
        rt.object_set(module, "kOutHeaders".into(), symbol);
    }
    module
}

pub fn make_internal_http_server_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    let symbol = internal_http_server_connections_checking_interval_symbol(rt);
    rt.object_set(module, "kConnectionsCheckingInterval".into(), symbol);
    module
}

pub fn install(rt: &mut Runtime) {
    let mut install_phase_start = std::time::Instant::now();
    macro_rules! http_install_phase {
        ($name:literal) => {
            if std::env::var("CRUFT_BOOT_TRACE").is_ok() {
                eprintln!(
                    "[boot-trace]   http {:<28} = {:.2} ms",
                    $name,
                    install_phase_start.elapsed().as_secs_f64() * 1000.0
                );
            }
            install_phase_start = std::time::Instant::now();
        };
    }
    let http = make_http_namespace(rt, caps::Net::none());
    register_method(rt, http, "__cruft_makeLoopbackFacade", |rt, _args| {
        let ns = make_http_namespace(rt, caps::Net::loopback_server());
        rt.set_engine_sentinel(ns, BOUNDARY_CALLABLE_FACADE_SLOT, Value::Boolean(true));
        Ok(Value::Object(ns))
    });
    let facade_factory =
        crate::register::make_callable(rt, "__cruft_makeHttpFacade", |rt, _args| {
            let ns = make_http_namespace(rt, caps::Net::loopback_server());
            rt.set_engine_sentinel(ns, BOUNDARY_CALLABLE_FACADE_SLOT, Value::Boolean(true));
            Ok(Value::Object(ns))
        });
    rt.define_global_property("__cruft_makeHttpFacade", Value::Object(facade_factory));
    http_install_phase!("namespace-facade");

    for name in ["CloseEvent", "MessageEvent"] {
        rt.object_set(http, name.into(), rt.global_get(name));
    }
    {
        let c = crate::register::make_callable(rt, "OutgoingMessage", |rt, _a| {
            let this = rt.current_this();
            if let Value::Object(message) = this {
                let headers = new_object(rt);
                let listeners = new_object(rt);
                rt.set_engine_sentinel(message, HEADERS_SLOT, Value::Object(headers));
                rt.set_engine_sentinel(message, RES_LISTENERS_SLOT, Value::Object(listeners));
                rt.set_engine_sentinel(
                    message,
                    HEADER_VALIDATION_SLOT,
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("strict"))),
                );
                rt.set_engine_sentinel(
                    message,
                    BODY_SLOT,
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        String::new(),
                    ))),
                );
                rt.object_set(message, "headersSent".into(), Value::Boolean(false));
                rt.object_set(message, "writableLength".into(), Value::Number(0.0));
                rt.object_set(message, "writableCorked".into(), Value::Number(0.0));
                rt.object_set(message, "writableObjectMode".into(), Value::Boolean(false));
                rt.object_set(message, "outputSize".into(), Value::Number(0.0));
                rt.object_set(
                    message,
                    "writableHighWaterMark".into(),
                    Value::Number(HTTP_OUTGOING_HIGH_WATER_MARK as f64),
                );
                rt.object_set(message, "writableEnded".into(), Value::Boolean(false));
                rt.object_set(message, "finished".into(), Value::Boolean(false));
                rt.object_set(message, "closed".into(), Value::Boolean(false));
                rt.object_set(message, "errored".into(), Value::Undefined);
                rt.set_engine_sentinel(message, "__cruft_http_outgoing_base", Value::Boolean(true));
                let proto = ensure_response_proto(rt);
                rt.set_object_prototype_internal(message, Some(proto));
                rt.object_set(message, "destroyed".into(), Value::Boolean(false));
                let destroy = crate::register::make_callable(rt, "destroy", |rt, args| {
                    if let Value::Object(message) = rt.current_this() {
                        if matches!(rt.object_get(message, "destroyed"), Value::Boolean(true)) {
                            return Ok(Value::Object(message));
                        }
                        rt.object_set(message, "destroyed".into(), Value::Boolean(true));
                        rt.object_set(message, "closed".into(), Value::Boolean(true));
                        if let Some(error) = args
                            .first()
                            .filter(|value| !matches!(value, Value::Undefined | Value::Null))
                        {
                            rt.object_set(message, "errored".into(), error.clone());
                        }
                        let _ = emit_res_event(rt, message, "close", Vec::new());
                    }
                    Ok(rt.current_this())
                });
                rt.object_set(message, "destroy".into(), Value::Object(destroy));
                let pipe = crate::register::make_callable(rt, "pipe", |rt, _a| {
                    Err(RuntimeError::TypeError("ERR_STREAM_CANNOT_PIPE".into()))
                });
                rt.object_set(message, "pipe".into(), Value::Object(pipe));
            }
            Ok(this)
        });
        let p = new_object(rt);
        rt.object_set(p, "constructor".into(), Value::Object(c));
        rt.object_set(c, "prototype".into(), Value::Object(p));

        let response_proto = ensure_response_proto(rt);
        let inherited = rt.obj(response_proto).proto;
        if inherited != Some(p) {
            rt.set_object_prototype_internal(p, inherited);
            rt.set_object_prototype_internal(response_proto, Some(p));
        }
        rt.object_set(http, "OutgoingMessage".into(), Value::Object(c));
    }
    http_install_phase!("outgoing-message");
    {

        let o = new_object(rt);
        if let Value::Object(agent_ctor) = rt.object_get(http, "Agent") {
            if let Value::Object(agent_proto) = rt.object_get(agent_ctor, "prototype") {
                rt.set_object_prototype_internal(o, Some(agent_proto));
            }
        }
        http_agent_reflect_options(rt, o, None);

        rt.object_set(o, "keepAlive".into(), Value::Boolean(true));
        rt.object_set(
            o,
            "protocol".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("http:"))),
        );
        rt.object_set(http, "globalAgent".into(), Value::Object(o));
    }
    http_install_phase!("global-agent");
    let max_header_size = std::env::var("CRUFT_HTTP_MAX_HEADER_SIZE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(16384);
    rt.object_set(
        http,
        "maxHeaderSize".into(),
        Value::Number(max_header_size as f64),
    );
    register_method(rt, http, "_connectionListener", |_rt, _a| {
        Ok(Value::Undefined)
    });
    register_method(rt, http, "setGlobalProxyFromEnv", |_rt, _a| {
        Ok(Value::Undefined)
    });
    register_method(rt, http, "setMaxIdleHTTPParsers", |_rt, _a| {
        Ok(Value::Undefined)
    });
    register_method(rt, http, "isValidHeaderName", |_rt, a| {
        let valid = matches!(a.first(), Some(Value::String(name)) if is_http_token_name(name));
        Ok(Value::Boolean(valid))
    });
    register_method(rt, http, "isValidHeaderValue", |rt, a| {
        let relaxed = header_value_validation_mode(rt, a.get(1))?;
        let valid = a
            .first()
            .map(|value| is_valid_header_value(rt, value, relaxed))
            .unwrap_or(false);
        Ok(Value::Boolean(valid))
    });
    register_method(rt, http, "validateHeaderName", |rt, a| {

        let name = match a.first() {
            Some(Value::String(s)) => s.to_string(),
            _ => String::new(),
        };
        let is_string = matches!(a.first(), Some(Value::String(_)));
        let valid = is_string && is_http_token_name(&name);
        if !valid {
            let msg = format!("Header name must be a valid HTTP token [\"{name}\"]");
            return Err(RuntimeError::Thrown(coded_error(
                rt,
                "ERR_INVALID_HTTP_TOKEN",
                &msg,
            )));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, http, "validateHeaderValue", |rt, a| {

        let name = match a.first() {
            Some(Value::String(s)) => s.to_string(),
            _ => String::new(),
        };
        match a.get(1) {
            None | Some(Value::Undefined) => {
                let msg = format!("Invalid value \"undefined\" for header \"{name}\"");
                Err(RuntimeError::Thrown(coded_error(
                    rt,
                    "ERR_HTTP_INVALID_HEADER_VALUE",
                    &msg,
                )))
            }
            Some(value) if !is_valid_header_value(rt, value, false) => {
                let msg = format!("Invalid character in header content [\"{name}\"]");
                Err(RuntimeError::Thrown(coded_error(
                    rt,
                    "ERR_INVALID_CHAR",
                    &msg,
                )))
            }
            Some(_) => Ok(Value::Undefined),
        }
    });
    http_install_phase!("header-validation");
    {
        let common = new_object(rt);
        let parser_ctor = crate::register::make_callable(rt, "HTTPParser", |rt, _args| {
            Ok(Value::Object(new_object(rt)))
        });
        rt.object_set(parser_ctor, "REQUEST".into(), Value::Number(0.0));
        rt.object_set(parser_ctor, "RESPONSE".into(), Value::Number(1.0));
        let parsers = new_object(rt);
        register_method(rt, parsers, "alloc", |rt, _args| {
            let parser = new_object(rt);
            register_method(rt, parser, "initialize", |rt, _args| Ok(rt.current_this()));
            register_method(rt, parser, "close", |rt, _args| Ok(rt.current_this()));
            Ok(Value::Object(parser))
        });
        register_method(rt, common, "freeParser", |_rt, _args| Ok(Value::Undefined));
        register_method(rt, common, "_checkIsHttpToken", |_rt, args| {
            let valid = matches!(args.first(), Some(Value::String(name))
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '!' | '#' | '$' | '%' | '&' | '\'' | '*' | '+' | '-' | '.' | '^' | '_' | '`' | '|' | '~')));
            Ok(Value::Boolean(valid))
        });
        register_method(rt, common, "_checkInvalidHeaderChar", |_rt, args| {

            let relaxed = matches!(args.get(1), Some(Value::Boolean(true)));
            let invalid = matches!(args.first(), Some(Value::String(value))
            if value.chars().any(|c| {
                let code = c as u32;
                if code > 0xff {
                    true
                } else if relaxed {
                    matches!(code, 0 | 0x0d | 0x0a)
                } else {
                    !(code == 0x09 || (0x20..=0x7e).contains(&code) || (0x80..=0xff).contains(&code))
                }
            }));
            Ok(Value::Boolean(invalid))
        });
        rt.object_set(common, "parsers".into(), Value::Object(parsers));
        rt.object_set(common, "HTTPParser".into(), Value::Object(parser_ctor));
        rt.define_global_property("_http_common", Value::Object(common));
    }
    http_install_phase!("http-common");
    let _ = rt.delete_own_via(
        &Value::Object(http),
        &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "__cruft_makeLoopbackFacade".to_string(),
        ))),
    );
    rt.define_global_property("http", Value::Object(http));
    http_install_phase!("publication");
}

#[cfg(test)]
mod tests {
    use super::{
        drain_streaming_conns, get_server_for_runtime, has_streaming_conns_for_runtime,
        notify_agent_wake, remove_server_for_runtime, request_complete, set_server_refed,
        ActiveHttpServer, PendingClientReq, StreamConn, HTTP_SERVERS, PENDING_CLIENT_REQS,
        STREAMING_CONNS,
    };
    use rusty_js_runtime::{AgentId, Object, Runtime};
    use std::collections::HashMap;

    #[test]
    fn http_client_completion_notify_wakes_owner_runtime() {
        let rt = Runtime::new_with_agent_id(AgentId::from_raw(403));
        let wake = rt.agent_wake_handle();
        let before = rt.agent_wake_generation();

        notify_agent_wake(&wake);

        assert_ne!(
            rt.agent_wake_generation(),
            before,
            "HTTP client completion producer must advance the owner runtime wake"
        );
    }

    #[test]
    fn request_complete_uses_codec_framing_for_smuggling_rejection() {
        let cl_te = b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\nG";
        assert!(request_complete(cl_te));

        let dup_cl =
            b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\nContent-Length: 5\r\n\r\nhello";
        assert!(request_complete(dup_cl));
    }

    #[test]
    fn request_complete_waits_for_incomplete_content_length_body() {
        let partial = b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhe";
        assert!(!request_complete(partial));

        let complete = b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhello";
        assert!(request_complete(complete));
    }

    #[test]
    fn request_complete_waits_for_incomplete_chunked_body() {
        let partial = b"POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhe";
        assert!(!request_complete(partial));

        let complete =
            b"POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
        assert!(request_complete(complete));
    }

    #[test]
    fn pending_client_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(401));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(402));
        let request_b = rt_b.alloc_object(Object::new_ordinary());
        let (_tx_b, rx_b) = std::sync::mpsc::channel();

        PENDING_CLIENT_REQS.with(|v| {
            v.borrow_mut().clear();
            v.borrow_mut().push(Some(PendingClientReq {
                agent_id: rt_b.agent_id(),
                rx: rx_b,
                request: request_b,
                realm: rt_b.current_realm,
                root_key: "http-client:test-agent-b".to_string(),
                res: None,
                async_context: HashMap::new(),
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            }));
        });

        assert!(!super::has_pending_client(&rt_a));
        assert!(super::has_pending_client(&rt_b));
        assert!(
            !super::client_poll_io(&mut rt_a).expect("poll agent A"),
            "agent A must not harvest agent B's pending client request"
        );
        assert!(
            super::has_pending_client(&rt_b),
            "agent B pending client request must remain after agent A poll"
        );

        PENDING_CLIENT_REQS.with(|v| v.borrow_mut().clear());
        rt_b.release_host_roots("http-client:test-agent-b");
    }

    #[test]
    fn server_registry_is_scoped_by_runtime_agent_id() {
        let rt_a = Runtime::new_with_agent_id(AgentId::from_raw(601));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(602));
        let server_b = rt_b.alloc_object(Object::new_ordinary());

        HTTP_SERVERS.with(|v| {
            v.borrow_mut().clear();
            v.borrow_mut().push(Some(ActiveHttpServer {
                agent_id: rt_b.agent_id(),
                listener_handle: 0,
                bound_addr: "127.0.0.1:0".to_string(),
                handler_realm: rt_b.current_realm,
                continuation_policy: rt_b.active_compartment_continuation_policy(),
                server_object: server_b,
                refed: true,
            }));
        });

        assert!(get_server_for_runtime(&rt_a, 0).is_none());
        assert!(get_server_for_runtime(&rt_b, 0).is_some());
        assert!(!set_server_refed(&rt_a, 0, false));
        assert!(
            get_server_for_runtime(&rt_b, 0)
                .expect("agent B server")
                .refed
        );
        assert!(set_server_refed(&rt_b, 0, false));
        assert!(
            !get_server_for_runtime(&rt_b, 0)
                .expect("agent B server")
                .refed
        );
        assert!(remove_server_for_runtime(&rt_a, 0).is_none());
        assert!(remove_server_for_runtime(&rt_b, 0).is_some());

        HTTP_SERVERS.with(|v| v.borrow_mut().clear());
    }

    #[test]
    fn streaming_registry_is_scoped_by_runtime_agent_id() {
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(611));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(612));
        let res_b = rt_b.alloc_object(Object::new_ordinary());
        let req_b = rt_b.alloc_object(Object::new_ordinary());
        rt_b.object_set(
            res_b,
            "__cruft_http_ended".into(),
            rusty_js_runtime::Value::Boolean(true),
        );

        STREAMING_CONNS.with(|v| {
            v.borrow_mut().clear();
            v.borrow_mut().push(StreamConn {
                agent_id: rt_b.agent_id(),
                server_id: None,
                stream_id: Some(0),
                tls_conn_id: None,
                keep_alive: false,
                req: req_b,
                res: res_b,
                request_decoder: None,
                pending_wire: Vec::new(),
                pending_wire_offset: 0,
                discard_unread_body: false,
                unread_body_pause_scheduled: false,
                root_key: "http-stream:test-agent-b".to_string(),
            });
        });

        assert!(!has_streaming_conns_for_runtime(&rt_a));
        assert!(has_streaming_conns_for_runtime(&rt_b));
        assert!(
            !drain_streaming_conns(&mut rt_a).unwrap(),
            "agent A must not reap or observe agent B streaming registry"
        );
        assert!(has_streaming_conns_for_runtime(&rt_b));

        STREAMING_CONNS.with(|v| v.borrow_mut().clear());
    }
}
