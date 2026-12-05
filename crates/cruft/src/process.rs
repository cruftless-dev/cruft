
use crate::register::{
    make_callable, make_callable_rooted, native_function, new_object, register_method, set_constant,
};
use rusty_js_runtime::caps;
use rusty_js_runtime::caps::{ModuleId, ModuleProvenance};
use rusty_js_runtime::value::{
    InternalKind, JsString, Object, ObjectRef, PropertyDescriptor, PropertyKey,
};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::cell::{Cell, RefCell};
#[cfg(unix)]
use std::ffi::CString;
use std::rc::Rc;

pub fn parse_dotenv(source: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut entries = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let mut line = lines[index].trim_start_matches([' ', '\t']);
        index += 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("export") {
            if rest.starts_with([' ', '\t']) {
                line = rest.trim_start_matches([' ', '\t']);
            }
        }
        let Some((key, raw_value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = raw_value.trim_start_matches([' ', '\t']);
        let value = if let Some(quote) = value
            .chars()
            .next()
            .filter(|c| *c == '\'' || *c == '"' || *c == '`')
        {
            let mut value = value[quote.len_utf8()..].to_string();
            let raw_value = format!("{quote}{value}");
            let mut next_index = index;
            loop {
                if let Some(end) = value.find(quote) {
                    value.truncate(end);
                    index = next_index;
                    break if quote == '"' {
                        value.replace("\\n", "\n")
                    } else {
                        value
                    };
                }
                if next_index == lines.len() {
                    break raw_value;
                }
                value.push('\n');
                value.push_str(lines[next_index]);
                next_index += 1;
            }
        } else {
            value
                .split('#')
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_string()
        };
        entries.push((key.to_string(), value));
    }
    entries
}

fn current_caller(rt: &Runtime) -> ModuleId {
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

fn stdio_write_bytes(rt: &Runtime, value: &Value) -> Option<Vec<u8>> {
    match value {
        Value::String(value) => Some(value.as_bytes().to_vec()),
        Value::Object(value) => {
            if let Some(bytes) = rt.typed_array_view_bytes(*value) {
                return Some(bytes);
            }

            if !rt.obj(*value).is_buffer {
                return None;
            }
            let len = match rt.object_get(*value, "length") {
                Value::Number(len) if len.is_finite() && len >= 0.0 => len as usize,
                _ => return None,
            };
            Some(
                (0..len)
                    .map(|index| match rt.object_get(*value, &index.to_string()) {
                        Value::Number(byte) => byte as u8,
                        _ => 0,
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

fn publish_permission_model_event(rt: &mut Runtime, channel: &str, permission: &str, drop: bool) {
    let Some(Value::Object(registry)) = rt.engine_helpers.get("__cruft_dc_registry").cloned()
    else {
        return;
    };
    let key = format!("string:{channel}");
    let Value::Object(holder) = rt.object_get(registry, &key) else {
        return;
    };
    let Value::Object(target) = rt.object_get(holder, "__weakref_target") else {
        return;
    };
    let publish = rt.object_get(target, "publish");
    if !rt.is_callable(&publish) {
        return;
    }
    let event = new_object(rt);
    rt.object_set(
        event,
        "permission".into(),
        Value::String(Rc::new(JsString::from(permission))),
    );
    if drop {
        rt.object_set(event, "drop".into(), Value::Boolean(true));
    }
    let _ = rt.call_function(publish, Value::Object(target), vec![Value::Object(event)]);
}

fn permission_invalid_arg_type(rt: &mut Runtime, argument: &str, received: &str) -> RuntimeError {
    let message =
        format!("The \"{argument}\" argument must be of type string. Received {received}");
    if let Some(error) =
        rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message)
    {
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(JsString::from("ERR_INVALID_ARG_TYPE"))),
        );
        RuntimeError::Thrown(Value::Object(error))
    } else {
        RuntimeError::TypeError(message)
    }
}

fn permission_reference_path(
    rt: &mut Runtime,
    scope: &str,
    reference: Option<&Value>,
) -> Result<Option<std::path::PathBuf>, RuntimeError> {
    let fs_scope = matches!(scope, "fs" | "fs.read" | "fs.write");
    let Some(reference) = reference else {
        return Ok(None);
    };
    match reference {
        Value::Null | Value::Undefined => Ok(None),
        Value::String(path) => Ok(Some(std::path::PathBuf::from(path.as_str()))),
        Value::Object(id) => {
            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return Ok(Some(std::path::PathBuf::from(
                    String::from_utf8_lossy(&bytes).into_owned(),
                )));
            }
            for slot in ["__url_href__", "href"] {
                if let Value::String(href) = rt.object_get(*id, slot) {
                    if let Some(path) = href.as_str().strip_prefix("file://") {
                        let path = path.split_once(['?', '#']).map(|(p, _)| p).unwrap_or(path);
                        return Ok(Some(std::path::PathBuf::from(path)));
                    }
                    if fs_scope {
                        return Err(crate::node_stubs::node_code_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_URL_SCHEME",
                            "The URL must be of scheme file",
                        ));
                    }
                    return Ok(None);
                }
            }
            Err(permission_invalid_arg_type(
                rt,
                "reference",
                "an instance of Object",
            ))
        }
        _ => Err(permission_invalid_arg_type(rt, "reference", "undefined")),
    }
}

fn process_memory_usage_value_bytes(value: &Value) -> usize {
    std::mem::size_of::<Value>()
        + match value {
            Value::String(s) => s.len(),
            Value::BigInt(b) => b.to_string().len(),
            Value::Symbol(s) => s.len(),
            _ => 0,
        }
}

fn process_memory_usage_promise_reaction_bytes(
    reaction: &rusty_js_runtime::value::PromiseReaction,
) -> usize {
    let mut bytes = std::mem::size_of::<rusty_js_runtime::value::PromiseReaction>();
    if let Some(handler) = &reaction.handler {
        bytes = bytes.saturating_add(std::mem::size_of_val(handler));
        match handler {
            rusty_js_runtime::value::PromiseReactionHandler::Callable(value) => {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            rusty_js_runtime::value::PromiseReactionHandler::LazyArrow(handler) => {
                bytes = bytes.saturating_add(std::mem::size_of_val(handler));
                bytes = bytes.saturating_add(
                    handler.upvalues.len()
                        * std::mem::size_of::<rusty_js_runtime::value::UpvalueCell>(),
                );
                bytes = bytes.saturating_add(
                    handler.captured_bindings.len()
                        * std::mem::size_of::<rusty_js_runtime::value::CapturedBinding>(),
                );
                if let Some(value) = &handler.bound_this {
                    bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
                }
                if let Some(value) = &handler.bound_derived_initial_this {
                    bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
                }
                if let Some(value) = &handler.bound_new_target {
                    bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
                }
                bytes = bytes.saturating_add(
                    handler.captured_with_env_stack.len() * std::mem::size_of::<ObjectRef>(),
                );
            }
            rusty_js_runtime::value::PromiseReactionHandler::LazyArrowOneCell(handler) => {
                bytes = bytes.saturating_add(std::mem::size_of_val(handler));
                if let Some(value) = &handler.bound_this {
                    bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
                }
            }
            rusty_js_runtime::value::PromiseReactionHandler::AsyncAwaitContinuation {
                snapshot,
                ..
            } => {
                bytes = bytes.saturating_add(std::mem::size_of_val(snapshot.as_ref()));
            }
        }
    }
    if let Some(value) = &reaction.cap_resolve {
        bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
    }
    if let Some(value) = &reaction.cap_reject {
        bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
    }
    bytes
}

fn process_memory_usage_object_bytes(object: &Object, capacity_view: bool) -> usize {
    let mut bytes = std::mem::size_of::<Object>();

    bytes = bytes.saturating_add(
        object.properties.len()
            * std::mem::size_of::<(rusty_js_runtime::value::PropertyKey, PropertyDescriptor)>(),
    );
    for (key, descriptor) in &object.properties {
        bytes = bytes.saturating_add(key.as_str().len());
        bytes = bytes.saturating_add(process_memory_usage_value_bytes(&descriptor.value));
        if let Some(getter) = &descriptor.getter {
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(getter));
        }
        if let Some(setter) = &descriptor.setter {
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(setter));
        }
    }

    let shape_len = if capacity_view {
        object.shape_values.capacity()
    } else {
        object.shape_values.len()
    };
    bytes = bytes.saturating_add(shape_len * std::mem::size_of::<Value>());
    for value in &object.shape_values {
        bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
    }

    let dense_len = if capacity_view {
        object.dense_elements.capacity()
    } else {
        object.dense_elements.len()
    };
    bytes = bytes.saturating_add(dense_len * std::mem::size_of::<Value>());
    for value in &object.dense_elements {
        bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
    }

    let doubles_len = if capacity_view {
        object.dense_doubles.capacity()
    } else {
        object.dense_doubles.len()
    };
    bytes = bytes.saturating_add(doubles_len * std::mem::size_of::<f64>());
    if let Some(sidecar) = &object.dense_i64_sidecar {
        let sidecar_len = if capacity_view {
            sidecar.capacity()
        } else {
            sidecar.len()
        };
        bytes = bytes.saturating_add(sidecar_len * std::mem::size_of::<i64>());
    }

    if let Some(slots) = &object.regexp_result_slots {
        use rusty_js_runtime::value::RegExpResultSlots;
        match slots.as_ref() {
            RegExpResultSlots::NoCaptures { input, .. } => {
                bytes = bytes.saturating_add(input.len());
            }
            RegExpResultSlots::Captures { input, positions } => {
                bytes = bytes.saturating_add(input.len());
                let position_len = if capacity_view {
                    positions.capacity()
                } else {
                    positions.len()
                };
                bytes = bytes
                    .saturating_add(position_len * std::mem::size_of::<Option<(usize, usize)>>());
            }
        }
    }

    if let Some(private) = &object.private_members {
        bytes = bytes.saturating_add(private.fields.len() * std::mem::size_of::<(String, Value)>());
        for (key, value) in &private.fields {
            bytes = bytes.saturating_add(key.len());
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
        }
        bytes = bytes.saturating_add(private.names.len() * std::mem::size_of::<(String, ())>());
        for key in private.names.keys() {
            bytes = bytes.saturating_add(key.len());
        }
        bytes = bytes.saturating_add(private.methods.len() * std::mem::size_of::<(String, ())>());
        for key in private.methods.keys() {
            bytes = bytes.saturating_add(key.len());
        }
    }

    match &object.internal_kind {
        InternalKind::Function(function) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(function.as_ref()));
            bytes = bytes.saturating_add(function.name.len());
            bytes = bytes.saturating_add(function.roots.len() * std::mem::size_of::<ObjectRef>());
        }
        InternalKind::Closure(closure) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(closure.as_ref()));
            bytes = bytes.saturating_add(
                closure.upvalues.len()
                    * std::mem::size_of::<rusty_js_runtime::value::UpvalueCell>(),
            );
            bytes = bytes.saturating_add(
                closure.captured_bindings.len()
                    * std::mem::size_of::<rusty_js_runtime::value::CapturedBinding>(),
            );
            if let Some(value) = &closure.bound_this {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            if let Some(value) = &closure.bound_derived_initial_this {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            if let Some(value) = &closure.bound_new_target {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            bytes = bytes.saturating_add(
                closure.captured_with_env_stack.len() * std::mem::size_of::<ObjectRef>(),
            );
        }
        InternalKind::BoundFunction(bound) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(bound.as_ref()));
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(&bound.this));
            bytes = bytes.saturating_add(bound.args.len() * std::mem::size_of::<Value>());
            for value in &bound.args {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
        }
        InternalKind::RegExp(regexp) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(regexp.as_ref()));
            bytes = bytes.saturating_add(regexp.source.len());
            bytes = bytes.saturating_add(regexp.flags.len());
        }
        InternalKind::Promise(promise) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(promise.as_ref()));
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(&promise.value));
            bytes = bytes.saturating_add(
                promise.fulfill_reactions.len()
                    * std::mem::size_of::<rusty_js_runtime::value::PromiseReaction>(),
            );
            for reaction in &promise.fulfill_reactions {
                bytes = bytes.saturating_add(process_memory_usage_promise_reaction_bytes(reaction));
            }
            bytes = bytes.saturating_add(
                promise.reject_reactions.len()
                    * std::mem::size_of::<rusty_js_runtime::value::PromiseReaction>(),
            );
            for reaction in &promise.reject_reactions {
                bytes = bytes.saturating_add(process_memory_usage_promise_reaction_bytes(reaction));
            }
        }
        InternalKind::BoundaryWrapper(wrapper) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(wrapper.as_ref()));
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(&wrapper.target));
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(&wrapper.validator));
            bytes = bytes.saturating_add(
                wrapper.sanitize_arg_defaults.len() * std::mem::size_of::<Option<Value>>(),
            );
            for value in wrapper.sanitize_arg_defaults.iter().flatten() {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            if let Some(value) = &wrapper.sanitize_return_default {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
        }
        InternalKind::NumberWrapper(value)
        | InternalKind::StringWrapper(value)
        | InternalKind::BooleanWrapper(value)
        | InternalKind::BigIntWrapper(value) => {
            bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
        }
        InternalKind::Generator(generator) => {
            bytes = bytes.saturating_add(std::mem::size_of_val(generator.as_ref()));
            if let Some(value) = &generator.yielded_value {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            if let Some(value) = &generator.pending_return {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(value));
            }
            if let Some(delegate) = &generator.delegate {
                bytes = bytes.saturating_add(std::mem::size_of_val(delegate));
                bytes =
                    bytes.saturating_add(process_memory_usage_value_bytes(&delegate.next_method));
            }
            bytes = bytes.saturating_add(
                generator.request_queue.len()
                    * std::mem::size_of::<rusty_js_runtime::value::AsyncGenRequest>(),
            );
            for request in &generator.request_queue {
                bytes = bytes.saturating_add(process_memory_usage_value_bytes(&request.value));
            }
        }
        InternalKind::MappedArguments { parameter_map } => {
            bytes = bytes.saturating_add(
                parameter_map.len()
                    * std::mem::size_of::<(String, rusty_js_runtime::value::UpvalueCell)>(),
            );
            for key in parameter_map.keys() {
                bytes = bytes.saturating_add(key.len());
            }
        }
        _ => {}
    }

    bytes
}

fn process_memory_usage_heap_estimate_bytes(rt: &Runtime, capacity_view: bool) -> usize {
    let slot_count = if capacity_view {
        rt.heap.len()
    } else {
        rt.heap.live_len()
    };
    let slot_floor = slot_count.max(1) * std::mem::size_of::<Object>();
    let object_bytes = rt
        .heap
        .live_object_ids()
        .filter_map(|id| rt.heap.get(id))
        .map(|object| process_memory_usage_object_bytes(object, capacity_view))
        .fold(0usize, usize::saturating_add);
    slot_floor.max(object_bytes).max(4096)
}

static PENDING_SIGNALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static SIGINT_WATCHDOG_DEPTH: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static SIGINT_WATCHDOG_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

extern "C" fn cruft_signal_flag(sig: libc::c_int) {
    if (0..64).contains(&sig) {
        PENDING_SIGNALS.fetch_or(1u64 << sig, std::sync::atomic::Ordering::SeqCst);
        if sig == libc::SIGINT
            && SIGINT_WATCHDOG_DEPTH.load(std::sync::atomic::Ordering::Relaxed) != 0
        {
            SIGINT_WATCHDOG_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

pub(crate) fn start_sigint_watchdog() {
    #[cfg(unix)]
    install_signal_flag_handler(libc::SIGINT);
    SIGINT_WATCHDOG_DEPTH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

pub(crate) fn watchdog_has_pending_sigint() -> bool {
    SIGINT_WATCHDOG_PENDING.load(std::sync::atomic::Ordering::SeqCst)
}

pub(crate) fn stop_sigint_watchdog() -> bool {
    let depth = SIGINT_WATCHDOG_DEPTH.load(std::sync::atomic::Ordering::SeqCst);
    if depth != 0 {
        SIGINT_WATCHDOG_DEPTH.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
    SIGINT_WATCHDOG_PENDING.swap(false, std::sync::atomic::Ordering::SeqCst)
}

pub(crate) fn run_with_sigint_interrupt<R>(
    rt: &mut Runtime,
    body: impl FnOnce(&mut Runtime) -> R,
) -> R {
    #[cfg(unix)]
    install_signal_flag_handler(libc::SIGINT);

    rt.run_with_interruptible_fuel(|rt, interrupt| {
        let active = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let observer_active = std::sync::Arc::clone(&active);
        let observer_interrupt = std::sync::Arc::clone(&interrupt);
        let observer = std::thread::spawn(move || {
            let sigint_bit = 1u64 << libc::SIGINT;
            while observer_active.load(std::sync::atomic::Ordering::Acquire) {
                let pending =
                    PENDING_SIGNALS.fetch_and(!sigint_bit, std::sync::atomic::Ordering::AcqRel);
                if pending & sigint_bit != 0 {
                    observer_interrupt.store(true, std::sync::atomic::Ordering::Release);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        let result = body(rt);
        active.store(false, std::sync::atomic::Ordering::Release);
        let _ = observer.join();
        result
    })
}

thread_local! {

    static SIGNAL_LISTENERS: std::cell::RefCell<Vec<(usize, i32, String, Value)>> =
        std::cell::RefCell::new(Vec::new());
    static NEXT_SIGNAL_LISTENER_ID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn install_bootstrap_module_load_list(rt: &mut Runtime, list: ObjectRef) {
    let before_pre_exec = [
        "Internal Binding builtins",
        "Internal Binding modules",
        "Internal Binding errors",
        "Internal Binding util",
        "NativeModule internal/errors",
        "Internal Binding config",
        "Internal Binding timers",
        "Internal Binding async_context_frame",
        "NativeModule internal/async_context_frame",
        "Internal Binding async_wrap",
        "Internal Binding task_queue",
        "Internal Binding symbols",
        "NativeModule internal/async_hooks",
        "Internal Binding constants",
        "Internal Binding types",
        "NativeModule internal/util",
        "NativeModule internal/util/types",
        "NativeModule internal/validators",
        "NativeModule internal/linkedlist",
        "NativeModule internal/priority_queue",
        "NativeModule internal/assert",
        "NativeModule internal/util/inspect",
        "NativeModule internal/util/debuglog",
        "NativeModule internal/streams/utils",
        "NativeModule internal/timers",
        "NativeModule events",
        "Internal Binding buffer",
        "Internal Binding string_decoder",
        "NativeModule util/types",
        "NativeModule internal/buffer",
        "NativeModule buffer",
        "Internal Binding messaging",
        "NativeModule internal/worker/js_transferable",
        "Internal Binding process_methods",
        "NativeModule internal/process/per_thread",
        "Internal Binding credentials",
        "NativeModule internal/process/promises",
        "NativeModule internal/fixed_queue",
        "NativeModule async_hooks",
        "NativeModule internal/process/task_queues",
        "NativeModule timers",
        "Internal Binding trace_events",
        "NativeModule internal/constants",
        "NativeModule path",
        "NativeModule internal/process/execution",
        "NativeModule internal/process/permission",
        "NativeModule internal/process/warning",
        "NativeModule internal/console/constructor",
        "NativeModule internal/console/global",
        "NativeModule internal/querystring",
        "NativeModule querystring",
        "Internal Binding url",
        "Internal Binding url_pattern",
        "Internal Binding blob",
        "NativeModule internal/url",
        "NativeModule util",
        "NativeModule internal/webidl",
        "Internal Binding performance",
        "Internal Binding permission",
        "NativeModule internal/perf/utils",
        "NativeModule internal/event_target",
        "Internal Binding mksnapshot",
        "NativeModule internal/v8/startup_snapshot",
        "NativeModule internal/process/signal",
        "Internal Binding fs",
        "NativeModule internal/fs/utils",
        "NativeModule fs",
        "Internal Binding options",
        "NativeModule internal/options",
        "NativeModule internal/source_map/source_map_cache",
        "Internal Binding contextify",
        "NativeModule internal/vm",
        "NativeModule internal/modules/helpers",
        "NativeModule internal/modules/customization_hooks",
        "NativeModule internal/modules/package_json_reader",
        "Internal Binding module_wrap",
        "NativeModule internal/modules/cjs/loader",
        "NativeModule internal/modules/package_map",
        "NativeModule diagnostics_channel",
        "Internal Binding diagnostics_channel",
        "Internal Binding wasm_web_api",
        "NativeModule internal/events/abort_listener",
        "NativeModule internal/modules/esm/utils",
        "Internal Binding worker",
        "NativeModule internal/modules/run_main",
        "NativeModule internal/trace_events",
        "Internal Binding icu",
    ];
    let mut index = 0usize;
    for name in before_pre_exec {
        rt.object_set(
            list,
            index.to_string(),
            Value::String(Rc::new(JsString::from(name))),
        );
        index += 1;
    }
    rt.object_set(
        list,
        index.to_string(),
        Value::String(Rc::new(JsString::from(
            "NativeModule internal/process/pre_execution",
        ))),
    );
    index += 1;
    rt.object_set(
        list,
        index.to_string(),
        Value::String(Rc::new(JsString::from(
            "NativeModule internal/modules/esm/get_format",
        ))),
    );
    rt.object_set(list, "length".into(), Value::Number((index + 1) as f64));
}

#[cfg(unix)]
pub(crate) fn signal_number(name: &str) -> Option<i32> {
    Some(match name {
        "SIGHUP" => libc::SIGHUP,
        "SIGINT" => libc::SIGINT,
        "SIGQUIT" => libc::SIGQUIT,
        "SIGILL" => libc::SIGILL,
        "SIGTRAP" => libc::SIGTRAP,
        "SIGABRT" => libc::SIGABRT,
        "SIGIOT" => libc::SIGABRT,
        "SIGFPE" => libc::SIGFPE,
        "SIGKILL" => libc::SIGKILL,
        "SIGBUS" => libc::SIGBUS,
        "SIGSEGV" => libc::SIGSEGV,
        "SIGSYS" => libc::SIGSYS,
        "SIGPIPE" => libc::SIGPIPE,
        "SIGALRM" => libc::SIGALRM,
        "SIGTERM" => libc::SIGTERM,
        "SIGURG" => libc::SIGURG,
        "SIGSTOP" => libc::SIGSTOP,
        "SIGTSTP" => libc::SIGTSTP,
        "SIGCONT" => libc::SIGCONT,
        "SIGCHLD" => libc::SIGCHLD,
        "SIGSTKFLT" => {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            {
                libc::SIGSTKFLT
            }
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            {
                return None;
            }
        }
        "SIGTTIN" => libc::SIGTTIN,
        "SIGTTOU" => libc::SIGTTOU,
        "SIGIO" => libc::SIGIO,
        "SIGPOLL" => libc::SIGIO,
        "SIGPWR" => {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            {
                libc::SIGPWR
            }
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            {
                return None;
            }
        }
        "SIGXCPU" => libc::SIGXCPU,
        "SIGXFSZ" => libc::SIGXFSZ,
        "SIGVTALRM" => libc::SIGVTALRM,
        "SIGPROF" => libc::SIGPROF,
        "SIGWINCH" => libc::SIGWINCH,
        "SIGUSR1" => libc::SIGUSR1,
        "SIGUSR2" => libc::SIGUSR2,
        _ => return None,
    })
}

#[cfg(not(unix))]
pub(crate) fn signal_number(name: &str) -> Option<i32> {
    Some(match name {
        "SIGHUP" => 1,
        "SIGINT" => 2,

        "SIGBREAK" => 21,
        "SIGQUIT" => 3,
        "SIGILL" => 4,
        "SIGTRAP" => 5,
        "SIGABRT" => 6,
        "SIGBUS" => 7,
        "SIGFPE" => 8,
        "SIGKILL" => 9,
        "SIGUSR1" => 10,
        "SIGSEGV" => 11,
        "SIGUSR2" => 12,
        "SIGPIPE" => 13,
        "SIGALRM" => 14,
        "SIGTERM" => 15,
        "SIGCHLD" => 17,
        "SIGCONT" => 18,
        "SIGSTOP" => 19,
        "SIGTSTP" => 20,
        "SIGTTIN" => 21,
        "SIGTTOU" => 22,
        "SIGURG" => 23,
        "SIGXCPU" => 24,
        "SIGXFSZ" => 25,
        "SIGVTALRM" => 26,
        "SIGPROF" => 27,
        "SIGWINCH" => 28,
        "SIGIO" => 29,
        "SIGSYS" => 31,
        _ => return None,
    })
}

fn is_known_signal_number(signal: i32) -> bool {
    [
        "SIGHUP",
        "SIGINT",
        "SIGQUIT",
        "SIGILL",
        "SIGTRAP",
        "SIGABRT",
        "SIGIOT",
        "SIGFPE",
        "SIGKILL",
        "SIGBUS",
        "SIGSEGV",
        "SIGSYS",
        "SIGPIPE",
        "SIGALRM",
        "SIGTERM",
        "SIGURG",
        "SIGSTOP",
        "SIGTSTP",
        "SIGCONT",
        "SIGCHLD",
        "SIGSTKFLT",
        "SIGTTIN",
        "SIGTTOU",
        "SIGIO",
        "SIGPOLL",
        "SIGPWR",
        "SIGXCPU",
        "SIGXFSZ",
        "SIGVTALRM",
        "SIGPROF",
        "SIGWINCH",
        "SIGUSR1",
        "SIGUSR2",
        "SIGBREAK",
    ]
    .iter()
    .any(|name| signal_number(name) == Some(signal))
}

#[cfg(unix)]
fn install_signal_flag_handler(sig: i32) {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = cruft_signal_flag as usize;
        sa.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(sig, &sa, std::ptr::null_mut());
    }
}

#[cfg(unix)]
fn restore_default_signal_handler(sig: i32) {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = libc::SIG_DFL;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(sig, &sa, std::ptr::null_mut());
    }
}

#[cfg(not(unix))]
fn restore_default_signal_handler(_sig: i32) {}

#[cfg(windows)]
static LISTENED_SIGNALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(windows)]
unsafe extern "system" fn cruft_console_ctrl_handler(ctrl_type: u32) -> i32 {
    use std::sync::atomic::Ordering;
    const CTRL_C_EVENT: u32 = 0;
    const CTRL_BREAK_EVENT: u32 = 1;

    let sig: u64 = match ctrl_type {
        CTRL_C_EVENT => 2,
        CTRL_BREAK_EVENT => 21,
        _ => return 0,
    };
    if LISTENED_SIGNALS.load(Ordering::SeqCst) & (1u64 << sig) == 0 {
        return 0;
    }
    PENDING_SIGNALS.fetch_or(1u64 << sig, Ordering::SeqCst);
    1
}

#[cfg(windows)]
fn install_signal_flag_handler(sig: i32) {
    use std::sync::atomic::{AtomicBool, Ordering};
    if (0..64).contains(&sig) {
        LISTENED_SIGNALS.fetch_or(1u64 << sig, Ordering::SeqCst);
    }

    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(
            handler: Option<unsafe extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }
    unsafe {
        SetConsoleCtrlHandler(Some(cruft_console_ctrl_handler), 1);
    }
}

#[cfg(not(any(unix, windows)))]
fn install_signal_flag_handler(_sig: i32) {}

#[cfg(windows)]
mod win_kill {
    use std::os::raw::c_void;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn TerminateProcess(handle: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    pub fn kill(pid: i32, sig: i32) -> i32 {

        if pid < 0 {
            return -1;
        }
        unsafe {
            if sig == 0 {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
                if h.is_null() {
                    return -1;
                }
                CloseHandle(h);
                0
            } else {
                let h = OpenProcess(PROCESS_TERMINATE, 0, pid as u32);
                if h.is_null() {
                    return -1;
                }
                let ok = TerminateProcess(h, 1);
                CloseHandle(h);
                if ok != 0 {
                    0
                } else {
                    -1
                }
            }
        }
    }
}

fn report_process_warning(
    rt: &mut Runtime,
    process: ObjectRef,
    warning: ObjectRef,
    hint_shown: &Cell<bool>,
    redirect: Option<&std::path::Path>,
) -> Result<Value, RuntimeError> {
    if !matches!(rt.obj(warning).internal_kind, InternalKind::Error) {
        return Ok(Value::Undefined);
    }
    let name = rusty_js_runtime::abstract_ops::to_string(&rt.read_property(warning, "name")?)
        .as_str()
        .to_owned();
    if name == "DeprecationWarning"
        && matches!(
            rt.object_get(process, "noDeprecation"),
            Value::Boolean(true)
        )
    {
        return Ok(Value::Undefined);
    }
    let message = rusty_js_runtime::abstract_ops::to_string(&rt.read_property(warning, "message")?)
        .as_str()
        .to_owned();
    let code_prefix = match rt.read_property(warning, "code")? {
        Value::String(code) if !code.as_str().is_empty() => format!("[{}] ", code.as_str()),
        _ => String::new(),
    };
    let detail = match rt.read_property(warning, "detail")? {
        Value::String(detail) => Some(detail.as_str().to_owned()),
        _ => None,
    };

    let trace_flag = if name == "DeprecationWarning" {
        "trace-deprecation"
    } else {
        "trace-warnings"
    };

    let first = !hint_shown.replace(true);
    let mut head = format!(
        "(node:{}) {}{}: {}",
        std::process::id(),
        code_prefix,
        name,
        message,
    );

    if let Some(d) = &detail {
        head.push('\n');
        head.push_str(d);
    }

    let trace = if name == "DeprecationWarning" {
        matches!(
            rt.object_get(process, "traceDeprecation"),
            Value::Boolean(true)
        )
    } else {
        matches!(
            rt.engine_helpers.get("__cruft_trace_warnings"),
            Some(Value::Boolean(true))
        )
    };
    let traced_stack = if trace {
        match rt.read_property(warning, "stack")? {
            Value::String(stack) => Some(
                stack
                    .as_str()
                    .lines()
                    .skip_while(|line| !line.trim_start().starts_with("at "))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => None,
        }
    } else {
        None
    };
    let line = match traced_stack {
        Some(stack) if !stack.is_empty() => format!("{head}\n{stack}"),
        _ if first && !trace => {
            format!("{head}\n(Use `node --{trace_flag} ...` to show where the warning was created)")
        }
        _ => head,
    };

    let redirected = redirect.is_some_and(|path| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| {
                std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes())
            })
            .is_ok()
    });
    if !redirected {
        let stderr = rt.object_get(process, "stderr");
        let write = match &stderr {
            Value::Object(stream) => rt.object_get(*stream, "write"),
            _ => Value::Undefined,
        };
        if rt.is_callable(&write) {
            let _ = rt.call_function(
                write,
                stderr,
                vec![Value::String(Rc::new(JsString::from(format!("{line}\n"))))],
            );
        } else {
            rusty_js_runtime::interp::queue_node_warning(line.clone());
        }
    }
    Ok(Value::Undefined)
}

fn proc_events(rt: &mut Runtime, process: ObjectRef, sentinel: &str) -> ObjectRef {
    match rt.object_get(process, sentinel) {
        Value::Object(o) => o,
        _ => {
            let o = new_object(rt);
            rt.set_engine_sentinel(process, sentinel, Value::Object(o));
            o
        }
    }
}

fn proc_event_array(
    rt: &mut Runtime,
    process: ObjectRef,
    sentinel: &str,
    name: &str,
    create: bool,
) -> Option<ObjectRef> {
    let reg = proc_events(rt, process, sentinel);
    match rt.object_get(reg, name) {
        Value::Object(a) => Some(a),
        _ if create => {
            let a = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
            rt.object_set(reg, name.to_string(), Value::Object(a));
            Some(a)
        }
        _ => None,
    }
}

fn proc_event_key(value: &Value) -> Option<String> {
    match value {
        Value::String(name) => Some(name.as_str().to_string()),
        Value::Symbol(symbol) => Some(format!("\0symbol:{:p}", Rc::as_ptr(symbol))),
        _ => None,
    }
}

fn proc_add_listener(
    rt: &mut Runtime,
    process: ObjectRef,
    name: &str,
    cb: Value,
    once: bool,
    prepend: bool,
) {
    let sentinel = if once { "__proc_once" } else { "__proc_events" };
    if let Some(arr) = proc_event_array(rt, process, sentinel, name, true) {
        let len = rt.array_length(arr);
        if prepend {
            for i in (0..len).rev() {
                let v = rt.object_get(arr, &i.to_string());
                rt.object_set(arr, (i + 1).to_string(), v);
            }
            rt.object_set(arr, "0".into(), cb);
        } else {
            rt.object_set(arr, len.to_string(), cb);
        }
        rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
    }
}

fn proc_listener_count(rt: &mut Runtime, process: ObjectRef, name: &str) -> usize {
    let mut n = 0;
    if let Some(a) = proc_event_array(rt, process, "__proc_events", name, false) {
        n += rt.array_length(a);
    }
    if let Some(a) = proc_event_array(rt, process, "__proc_once", name, false) {
        n += rt.array_length(a);
    }
    n
}

fn proc_snapshot(rt: &mut Runtime, process: ObjectRef, sentinel: &str, name: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(a) = proc_event_array(rt, process, sentinel, name, false) {
        let len = rt.array_length(a);
        for i in 0..len {
            out.push(rt.object_get(a, &i.to_string()));
        }
    }
    out
}

fn proc_collect_event_names(rt: &mut Runtime, process: ObjectRef) -> Vec<String> {
    let mut names = Vec::new();
    for builtin in ["newListener", "removeListener", "warning"] {
        names.push(builtin.to_string());
    }
    for sentinel in ["__proc_events", "__proc_once"] {
        let reg = match rt.object_get(process, sentinel) {
            Value::Object(o) => o,
            _ => continue,
        };
        let registry_keys = rt.ordinary_own_enumerable_string_keys(reg);
        for name in registry_keys {
            if proc_listener_count(rt, process, &name) > 0
                && !names.iter().any(|existing| existing == &name)
            {
                names.push(name);
            }
        }
    }
    names
}

pub fn emit_process_event_checked(
    rt: &mut Runtime,
    name: &str,
    args: Vec<Value>,
) -> Result<bool, RuntimeError> {
    let process = match rt.global_get("process") {
        Value::Object(p) => p,
        _ => match rt.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(p)) => *p,
            _ => return Ok(false),
        },
    };
    emit_process_event_checked_for(rt, process, name, args)
}

pub fn emit_process_event_checked_for(
    rt: &mut Runtime,
    process: ObjectRef,
    name: &str,
    args: Vec<Value>,
) -> Result<bool, RuntimeError> {
    let regular = proc_snapshot(rt, process, "__proc_events", name);
    let once = proc_snapshot(rt, process, "__proc_once", name);

    if !once.is_empty() {
        if let Some(a) = proc_event_array(rt, process, "__proc_once", name, false) {
            rt.object_set(a, "length".into(), Value::Number(0.0));
        }
    }
    let mut any = false;
    for cb in regular.into_iter().chain(once.into_iter()) {
        if rt.is_callable(&cb) {
            any = true;
            rt.call_function(cb, Value::Object(process), args.clone())?;
        }
    }
    Ok(any)
}

pub fn emit_process_event(rt: &mut Runtime, name: &str, args: Vec<Value>) -> bool {

    let process = match rt.engine_helpers.get("__cruft_host_process") {
        Some(Value::Object(process)) => *process,
        _ => match rt.global_get("process") {
            Value::Object(process) => process,
            _ => return false,
        },
    };
    emit_process_event_checked_for(rt, process, name, args).unwrap_or(true)
}

pub fn run_process_finalizers(rt: &mut Runtime, event: &str) -> Result<bool, RuntimeError> {
    let process = match rt.engine_helpers.get("__cruft_host_process") {
        Some(Value::Object(process)) => *process,
        _ => match rt.global_get("process") {
            Value::Object(process) => process,
            _ => return Ok(false),
        },
    };
    let Value::Object(finalization) = rt.object_get(process, "finalization") else {
        return Ok(false);
    };
    let Value::Object(records) =
        rt.object_get(finalization, "__cruft_process_finalization_records")
    else {
        return Ok(false);
    };

    let want_before_exit = event == "beforeExit";
    let mut pending = Vec::new();
    for index in 0..rt.array_length(records) {
        let Value::Object(record) = rt.object_get(records, &index.to_string()) else {
            continue;
        };
        if !matches!(rt.object_get(record, "active"), Value::Boolean(true))
            || !matches!(rt.object_get(record, "beforeExit"), Value::Boolean(mode) if mode == want_before_exit)
        {
            continue;
        }

        rt.object_set(record, "active".into(), Value::Boolean(false));
        let Value::Object(weak_ref) = rt.object_get(record, "weakRef") else {
            continue;
        };
        let target = rt.object_get(weak_ref, "__weakref_target");
        if !matches!(target, Value::Object(_)) {
            continue;
        }
        let callback = rt.object_get(record, "callback");
        if rt.is_callable(&callback) {
            pending.push((callback, target));
        }
    }

    let event = Value::String(Rc::new(JsString::from(event.to_string())));
    let ran = !pending.is_empty();
    for (callback, target) in pending {
        rt.call_function(callback, Value::Undefined, vec![target, event.clone()])?;
    }
    Ok(ran)
}

pub fn unhandled_rejection_error(rt: &mut Runtime, reason: &Value) -> Value {
    if matches!(reason, Value::Object(_)) {
        return reason.clone();
    }
    let display = match reason {
        Value::Null => "null".to_string(),
        Value::Undefined => "undefined".to_string(),
        Value::String(value) => format!("\"{}\"", value.as_str()),
        other => format!("{other:?}"),
    };
    let message = format!(
        "This error originated either by throwing inside of an async function without a catch block, or by rejecting a promise which was not handled with .catch(). The promise rejected with the reason \"{display}\"."
    );
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
        .map(Value::Object)
        .unwrap_or_else(|| {
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                message,
            )))
        });
    if let Value::Object(error_id) = error {
        rt.object_set(
            error_id,
            "name".into(),
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                "UnhandledPromiseRejection",
            ))),
        );
        rt.object_set(
            error_id,
            "code".into(),
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_UNHANDLED_REJECTION",
            ))),
        );
    }
    error
}

pub fn unhandled_rejections_strict(rt: &mut Runtime) -> bool {
    unhandled_rejections_policy(rt).as_deref() == Some("strict")
}

pub fn unhandled_rejections_none(rt: &mut Runtime) -> bool {
    matches!(unhandled_rejections_policy(rt).as_deref(), Some("none"))
}

pub fn unhandled_rejections_warn(rt: &mut Runtime) -> bool {
    unhandled_rejections_policy(rt).as_deref() == Some("warn")
}

static UNHANDLED_REJECTION_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    static UNHANDLED_REJECTION_UIDS: std::cell::RefCell<std::collections::HashMap<ObjectRef, u64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

pub fn unhandled_rejection_uid(id: ObjectRef) -> u64 {
    UNHANDLED_REJECTION_UIDS.with(|uids| {
        *uids.borrow_mut().entry(id).or_insert_with(|| {
            UNHANDLED_REJECTION_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
        })
    })
}

pub fn emit_rejection_handled_warning(rt: &mut Runtime, id: ObjectRef) {
    let uid = unhandled_rejection_uid(id);
    UNHANDLED_REJECTION_UIDS.with(|uids| {
        uids.borrow_mut().remove(&id);
    });
    let Value::Object(process) = canonical_process(rt) else {
        return;
    };
    let emit_warning = rt.object_get(process, "emitWarning");
    if !rt.is_callable(&emit_warning) {
        return;
    }
    let message = format!("Promise rejection was handled asynchronously (rejection id: {uid})");
    let _ = rt.call_function(
        emit_warning,
        Value::Object(process),
        vec![
            Value::String(Rc::new(JsString::from(message))),
            Value::String(Rc::new(JsString::from("PromiseRejectionHandledWarning"))),
        ],
    );
}

pub fn deliver_warn_unhandled_rejections(rt: &mut Runtime, unhandled: &[(ObjectRef, Value)]) {
    let Value::Object(process) = canonical_process(rt) else {
        return;
    };
    let emit_warning = rt.object_get(process, "emitWarning");
    let name = Value::String(Rc::new(JsString::from("UnhandledPromiseRejectionWarning")));
    for (id, reason) in unhandled {
        let uid = unhandled_rejection_uid(*id);
        if has_process_listener(rt, "unhandledRejection") {
            emit_process_event(
                rt,
                "unhandledRejection",
                vec![reason.clone(), Value::Object(*id)],
            );
        }
        if !rt.is_callable(&emit_warning) {
            continue;
        }
        let stack = match reason {

            Value::Object(_) => {
                match rt.get_via(reason, &Value::String(Rc::new(JsString::from("stack")))) {
                    Ok(Value::String(stack)) => Some(stack.as_str().to_string()),
                    _ => None,
                }
            }
            _ => None,
        };
        let first = match stack {
            Some(stack) => stack,
            None => rt.diagnostic_no_side_effects_string(reason),
        };
        let _ = rt.call_function(
            emit_warning.clone(),
            Value::Object(process),
            vec![Value::String(Rc::new(JsString::from(first))), name.clone()],
        );
        let note = format!(
            "Unhandled promise rejection. This error originated either by throwing inside of an async function without a catch block, or by rejecting a promise which was not handled with .catch(). To terminate the node process on unhandled promise rejection, use the CLI flag `--unhandled-rejections=strict` (see https://nodejs.org/api/cli.html#cli_unhandled_rejections_mode). (rejection id: {uid})"
        );
        let _ = rt.call_function(
            emit_warning.clone(),
            Value::Object(process),
            vec![Value::String(Rc::new(JsString::from(note))), name.clone()],
        );
    }
}

fn unhandled_rejections_policy(rt: &mut Runtime) -> Option<String> {
    let mut policy: Option<String> = None;
    if let Ok(options) = std::env::var("NODE_OPTIONS") {
        for token in options.split_whitespace() {
            if let Some(value) = token.strip_prefix("--unhandled-rejections=") {
                policy = Some(value.to_string());
            }
        }
    }
    if let Value::Object(process) = canonical_process(rt) {
        if let Value::Object(exec_argv) = rt.object_get(process, "execArgv") {
            let len = rt.array_length(exec_argv);
            for index in 0..len {
                if let Value::String(arg) = rt.object_get(exec_argv, &index.to_string()) {
                    if let Some(value) = arg.as_str().strip_prefix("--unhandled-rejections=") {
                        policy = Some(value.to_string());
                    }
                }
            }
        }
    }
    policy
}

pub fn deliver_strict_unhandled_rejections(
    rt: &mut Runtime,
    unhandled: &[(ObjectRef, Value)],
) -> bool {
    if !has_process_listener(rt, "uncaughtException") {
        return false;
    }
    for (id, reason) in unhandled {
        let error = unhandled_rejection_error(rt, reason);
        let origin = Value::String(Rc::new(JsString::from("unhandledRejection")));
        let _ = emit_process_event_checked(rt, "uncaughtException", vec![error, origin]);
        if has_process_listener(rt, "unhandledRejection") {
            emit_process_event(
                rt,
                "unhandledRejection",
                vec![reason.clone(), Value::Object(*id)],
            );
        }
    }
    true
}

pub fn has_process_listener(rt: &mut Runtime, name: &str) -> bool {
    match rt.engine_helpers.get("__cruft_host_process") {
        Some(Value::Object(p)) => proc_listener_count(rt, *p, name) > 0,
        _ => match rt.global_get("process") {
            Value::Object(p) => proc_listener_count(rt, p, name) > 0,
            _ => false,
        },
    }
}

fn lifecycle_event(name: &str) -> bool {
    matches!(
        name,
        "exit" | "beforeExit" | "uncaughtException" | "unhandledRejection"
    )
}

fn mirror_lifecycle_listener(
    rt: &mut Runtime,
    process: ObjectRef,
    name: &str,
    cb: Value,
    once: bool,
    prepend: bool,
) {
    if !lifecycle_event(name) {
        return;
    }
    let Some(Value::Object(host_process)) = rt.engine_helpers.get("__cruft_host_process") else {
        return;
    };
    if *host_process != process {
        proc_add_listener(rt, *host_process, name, cb, once, prepend);
    }
}

fn proc_remove_listener(rt: &mut Runtime, process: ObjectRef, name: &str, cb: &Value) {
    for sentinel in ["__proc_events", "__proc_once"] {
        if let Some(arr) = proc_event_array(rt, process, sentinel, name, false) {
            let len = rt.array_length(arr);
            let mut kept = Vec::new();
            for i in 0..len {
                let v = rt.object_get(arr, &i.to_string());
                if !rusty_js_runtime::abstract_ops::same_value(&v, cb) {
                    kept.push(v);
                }
            }
            for (i, v) in kept.iter().enumerate() {
                rt.object_set(arr, i.to_string(), v.clone());
            }
            rt.object_set(arr, "length".into(), Value::Number(kept.len() as f64));
        }
    }
}

pub fn has_uncaught_exception_capture_callback(rt: &mut Runtime) -> bool {
    match rt.engine_helpers.get("__cruft_host_process").cloned() {
        Some(Value::Object(process)) => {
            rt.is_callable(&rt.object_get(process, "__cruft_uncaught_exception_capture_callback"))
        }
        _ => false,
    }
}

pub fn emit_uncaught_exception_capture_callback(
    rt: &mut Runtime,
    thrown: Value,
) -> Result<bool, RuntimeError> {
    let Some(Value::Object(process)) = rt.engine_helpers.get("__cruft_host_process").cloned()
    else {
        return Ok(false);
    };
    let callback = rt.object_get(process, "__cruft_uncaught_exception_capture_callback");
    if !rt.is_callable(&callback) {
        return Ok(false);
    }

    let saved = rt
        .uncaught_als_context
        .take()
        .map(|context| rt.als_context_replace(context));
    let result = rt.call_function(callback, Value::Undefined, vec![thrown]);
    if let Some(saved) = saved {
        rt.als_context_replace(saved);
    }
    result?;
    Ok(true)
}

pub fn has_process_listener_readonly(rt: &Runtime, name: &str) -> bool {
    let process = match rt.engine_helpers.get("__cruft_host_process") {
        Some(Value::Object(process)) => *process,
        _ => match rt.global_get("process") {
            Value::Object(process) => process,
            _ => return false,
        },
    };
    ["__proc_events", "__proc_once"].iter().any(|sentinel| {
        matches!(
            rt.object_get(process, sentinel),
            Value::Object(reg) if matches!(
                rt.object_get(reg, name),
                Value::Object(list) if matches!(rt.object_get(list, "length"), Value::Number(length) if length > 0.0)
            )
        )
    })
}

#[derive(Clone, Copy, Default)]
pub(crate) struct DeprecationPolicy {
    pub throw: bool,
    pub silence: bool,
    pub trace: bool,
}

impl DeprecationPolicy {

    pub(crate) fn absorb<'a>(&mut self, tokens: impl IntoIterator<Item = &'a str>) {
        for token in tokens {
            match token {
                "--throw-deprecation" => self.throw = true,
                "--no-deprecation" => self.silence = true,
                "--trace-deprecation" => self.trace = true,
                _ => {}
            }
        }
    }
}

pub(crate) fn apply_deprecation_policy(
    rt: &mut Runtime,
    process: ObjectRef,
    policy: DeprecationPolicy,
) {
    for (name, on) in [
        ("throwDeprecation", policy.throw),
        ("noDeprecation", policy.silence),
        ("traceDeprecation", policy.trace),
    ] {
        if on {
            rt.object_set(process, name.into(), Value::Boolean(true));
        } else if matches!(rt.object_get(process, name), Value::Boolean(true)) {
            rt.object_set(process, name.into(), Value::Undefined);
        }
    }
}

pub(crate) fn pending_deprecation_enabled(_rt: &mut Runtime) -> bool {

    std::env::var("NODE_PENDING_DEPRECATION").is_ok_and(|value| value.starts_with('1'))
}

pub(crate) fn emit_pending_deprecation_warning_once(
    rt: &mut Runtime,
    marker: &str,
    message: &str,
    code: &str,
) {
    if !pending_deprecation_enabled(rt) {
        return;
    }
    emit_deprecation_warning_once(rt, marker, message, code);
}

pub(crate) fn emit_deprecation_warning_once(
    rt: &mut Runtime,
    marker: &str,
    message: &str,
    code: &str,
) {

    let Value::Object(process) = canonical_process(rt) else {
        return;
    };
    if matches!(rt.object_get(process, marker), Value::Boolean(true)) {
        return;
    }
    rt.set_engine_sentinel(process, marker, Value::Boolean(true));
    let emit_warning = rt.object_get(process, "emitWarning");
    if !rt.is_callable(&emit_warning) {
        return;
    }
    let options = new_object(rt);
    rt.object_set(
        options,
        "type".into(),
        Value::String(Rc::new(JsString::from("DeprecationWarning"))),
    );
    rt.object_set(
        options,
        "code".into(),
        Value::String(Rc::new(JsString::from(code))),
    );
    let _ = rt.call_function(
        emit_warning,
        Value::Object(process),
        vec![
            Value::String(Rc::new(JsString::from(message))),
            Value::Object(options),
        ],
    );
}

fn process_on_impl(
    rt: &mut Runtime,
    args: &[Value],
    once: bool,
    prepend: bool,
) -> Result<(), RuntimeError> {
    let (name, cb) = match (args.first(), args.get(1)) {
        (Some(name), Some(cb)) if rt.is_callable(cb) => (proc_event_key(name), cb.clone()),
        _ => return Ok(()),
    };
    let Some(name) = name else { return Ok(()) };
    let process = match rt.current_this() {
        Value::Object(p) => p,
        _ => match rt.global_get("process") {
            Value::Object(p) => p,
            _ => return Ok(()),
        },
    };

    if has_process_listener(rt, "newListener") {
        let event = args.first().cloned().unwrap_or(Value::Undefined);
        emit_process_event_checked(rt, "newListener", vec![event, cb.clone()])?;
    }
    if let Some(sig) = signal_number(&name) {
        install_signal_flag_handler(sig);
        let id = NEXT_SIGNAL_LISTENER_ID.with(|next| {
            let id = next.get();
            next.set(id.wrapping_add(1));
            id
        });
        rt.retain_host_roots(format!("signal:{sig}:{id}"), vec![cb.clone()]);
        SIGNAL_LISTENERS.with(|l| l.borrow_mut().push((id, sig, name.clone(), cb.clone())));
        proc_add_listener(rt, process, &name, cb.clone(), once, prepend);
        mirror_lifecycle_listener(rt, process, &name, cb, once, prepend);
        return Ok(());
    }
    proc_add_listener(rt, process, &name, cb.clone(), once, prepend);
    mirror_lifecycle_listener(rt, process, &name, cb, once, prepend);
    Ok(())
}

fn reconcile_signal_disposition(rt: &mut Runtime, name: &str) {
    let Some(sig) = signal_number(name) else {
        return;
    };
    if has_process_listener(rt, name) {
        return;
    }
    SIGNAL_LISTENERS.with(|listeners| {
        let mut listeners = listeners.borrow_mut();
        for (id, entry_sig, _, _) in listeners.iter() {
            if *entry_sig == sig {
                rt.release_host_roots(&format!("signal:{sig}:{id}"));
            }
        }
        listeners.retain(|(_, entry_sig, _, _)| *entry_sig != sig);
    });
    PENDING_SIGNALS.fetch_and(!(1u64 << sig), std::sync::atomic::Ordering::SeqCst);
    restore_default_signal_handler(sig);
}

fn process_binding_constants(rt: &mut Runtime) -> Value {
    let ns = new_object(rt);
    let fs = new_object(rt);
    let os = new_object(rt);
    let errno = new_object(rt);
    for object_id in [ns, fs, os, errno] {
        rt.obj_mut(object_id)
            .set_own_internal("__process_binding_constants__".into(), Value::Boolean(true));
    }

    let fs_consts: &[(&str, i32)] = &[
        ("O_RDONLY", libc::O_RDONLY),
        ("O_WRONLY", libc::O_WRONLY),
        ("O_RDWR", libc::O_RDWR),
        ("O_CREAT", libc::O_CREAT),
        ("O_EXCL", libc::O_EXCL),
        ("O_TRUNC", libc::O_TRUNC),
        ("O_APPEND", libc::O_APPEND),
    ];
    for (name, value) in fs_consts {
        let v = Value::Number(*value as f64);
        rt.object_set(ns, (*name).into(), v.clone());
        rt.object_set(fs, (*name).into(), v);
    }

    let errno_consts: &[(&str, i32)] = &[
        ("EBADF", libc::EBADF),
        ("ENOENT", libc::ENOENT),
        ("EEXIST", libc::EEXIST),
        ("EACCES", libc::EACCES),
        ("EISDIR", libc::EISDIR),
        ("ENOTDIR", libc::ENOTDIR),
        ("EINVAL", libc::EINVAL),
        ("EPERM", libc::EPERM),
    ];
    for (name, value) in errno_consts {
        let v = Value::Number(*value as f64);
        rt.object_set(ns, (*name).into(), v.clone());
        rt.object_set(errno, (*name).into(), v);
    }

    rt.object_set(os, "errno".into(), Value::Object(errno));
    rt.object_set(ns, "fs".into(), Value::Object(fs));
    rt.object_set(ns, "os".into(), Value::Object(os));
    Value::Object(ns)
}

fn process_binding_fs(rt: &mut Runtime) -> Value {
    let ns = new_object(rt);
    rt.obj_mut(ns)
        .set_own_internal("__process_binding_fs__".into(), Value::Boolean(true));
    register_method(rt, ns, "internalModuleStat", |_rt, args| {
        let path = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(other) => rusty_js_runtime::abstract_ops::to_string(other)
                .as_str()
                .to_string(),
            None => String::new(),
        };
        let code = match std::fs::metadata(path) {
            Ok(md) if md.is_file() => 0.0,
            Ok(md) if md.is_dir() => 1.0,
            Ok(_) => -1.0,
            Err(_) => -2.0,
        };
        Ok(Value::Number(code))
    });
    Value::Object(ns)
}

fn process_resident_set_size_bytes() -> f64 {
    #[cfg(target_os = "linux")]
    {
        return std::fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|s| s.split_whitespace().nth(1).map(|p| p.to_string()))
            .and_then(|pages| pages.parse::<f64>().ok())
            .map(|pages| {
                let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
                let page_size = if page_size > 0 {
                    page_size as f64
                } else {
                    4096.0
                };
                pages * page_size
            })
            .unwrap_or(0.0);
    }

    #[cfg(target_os = "macos")]
    {
        type KernReturn = libc::c_int;
        type MachPort = libc::c_uint;
        type TaskFlavor = libc::c_int;
        type MachMsgTypeNumber = libc::c_uint;
        type Integer = libc::c_int;

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct TimeValue {
            seconds: libc::c_int,
            microseconds: libc::c_int,
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct MachTaskBasicInfo {
            virtual_size: u64,
            resident_size: u64,
            resident_size_max: u64,
            user_time: TimeValue,
            system_time: TimeValue,
            policy: libc::c_int,
            suspend_count: libc::c_int,
        }

        extern "C" {
            fn mach_task_self() -> MachPort;
            fn task_info(
                target_task: MachPort,
                flavor: TaskFlavor,
                task_info_out: *mut Integer,
                task_info_out_count: *mut MachMsgTypeNumber,
            ) -> KernReturn;
        }

        const KERN_SUCCESS: KernReturn = 0;
        const MACH_TASK_BASIC_INFO: TaskFlavor = 20;
        let mut info: MachTaskBasicInfo = unsafe { std::mem::zeroed() };
        let mut count = (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<Integer>())
            as MachMsgTypeNumber;
        let rc = unsafe {
            task_info(
                mach_task_self(),
                MACH_TASK_BASIC_INFO,
                &mut info as *mut MachTaskBasicInfo as *mut Integer,
                &mut count,
            )
        };
        return if rc == KERN_SUCCESS {
            info.resident_size as f64
        } else {
            0.0
        };
    }

    #[cfg(windows)]
    {
        type Bool = i32;
        type Dword = u32;
        type Handle = *mut core::ffi::c_void;
        type SizeT = usize;

        #[repr(C)]
        struct ProcessMemoryCounters {
            cb: Dword,
            page_fault_count: Dword,
            peak_working_set_size: SizeT,
            working_set_size: SizeT,
            quota_peak_paged_pool_usage: SizeT,
            quota_paged_pool_usage: SizeT,
            quota_peak_non_paged_pool_usage: SizeT,
            quota_non_paged_pool_usage: SizeT,
            pagefile_usage: SizeT,
            peak_pagefile_usage: SizeT,
        }

        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> Handle;
        }
        #[link(name = "psapi")]
        extern "system" {
            fn GetProcessMemoryInfo(
                process: Handle,
                counters: *mut ProcessMemoryCounters,
                cb: Dword,
            ) -> Bool;
        }

        let mut counters: ProcessMemoryCounters = unsafe { std::mem::zeroed() };
        counters.cb = std::mem::size_of::<ProcessMemoryCounters>() as Dword;
        let ok = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut counters,
                std::mem::size_of::<ProcessMemoryCounters>() as Dword,
            )
        };
        return if ok != 0 {
            counters.working_set_size as f64
        } else {
            0.0
        };
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        0.0
    }
}

#[cfg(unix)]
fn timeval_to_microseconds(time: libc::timeval) -> f64 {
    (time.tv_sec as f64 * 1_000_000.0) + time.tv_usec as f64
}

fn process_cpu_usage_microseconds() -> (f64, f64) {
    #[cfg(unix)]
    {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } == 0 {
            return (
                timeval_to_microseconds(usage.ru_utime),
                timeval_to_microseconds(usage.ru_stime),
            );
        }
    }
    (0.0, 0.0)
}

fn thread_cpu_usage_microseconds() -> (f64, f64) {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_THREAD, &mut usage) } == 0 {
            return (
                timeval_to_microseconds(usage.ru_utime),
                timeval_to_microseconds(usage.ru_stime),
            );
        }
    }
    process_cpu_usage_microseconds()
}

#[cfg(unix)]
fn resource_usage_max_rss_kib(usage: &libc::rusage) -> f64 {
    #[cfg(target_os = "macos")]
    {

        usage.ru_maxrss as f64 / 1024.0
    }
    #[cfg(not(target_os = "macos"))]
    {

        usage.ru_maxrss as f64
    }
}

fn previous_cpu_usage_arg(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Option<(f64, f64)>, RuntimeError> {
    let Some(value) = args.first() else {
        return Ok(None);
    };
    let Value::Object(obj) = value else {
        let received = match value {
            Value::Number(n) => format!("type number ({n})"),
            Value::String(s) => format!("type string ('{}')", s.as_str()),
            Value::Boolean(b) => format!("type boolean ({b})"),
            Value::Null => "null".to_string(),
            Value::Undefined => "undefined".to_string(),
            _ => "an invalid value".to_string(),
        };
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"prevValue\" argument must be of type object. Received {received}"),
        ));
    };
    let validate = |rt: &mut Runtime, field: &str, value: Value| -> Result<f64, RuntimeError> {
        let Value::Number(number) = value else {
            let received = match value {
                Value::String(s) => format!("type string ('{}')", s.as_str()),
                Value::Null => "null".to_string(),
                Value::Undefined => "undefined".to_string(),
                Value::Boolean(b) => format!("type boolean ({b})"),
                _ => "an instance of Object".to_string(),
            };
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"prevValue.{field}\" property must be of type number. Received {received}"
                ),
            ));
        };
        if !number.is_finite() || number < 0.0 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_INVALID_ARG_VALUE",
                &format!("The property 'prevValue.{field}' is invalid. Received {number}"),
            ));
        }
        Ok(number)
    };
    let user = validate(rt, "user", rt.object_get(*obj, "user"))?;
    let system = validate(rt, "system", rt.object_get(*obj, "system"))?;
    Ok(Some((user, system)))
}

pub fn poll_signals(rt: &mut Runtime) -> bool {
    let bits = PENDING_SIGNALS.swap(0, std::sync::atomic::Ordering::SeqCst);
    if bits == 0 {
        return false;
    }
    let Value::Object(process) = canonical_process(rt) else {
        return false;
    };
    let fired: Vec<String> = SIGNAL_LISTENERS.with(|l| {
        l.borrow()
            .iter()
            .filter(|(_, sig, _, _)| bits & (1u64 << *sig) != 0)
            .map(|(_, _, name, _)| name.clone())
            .collect()
    });
    let mut any = false;
    let mut seen = Vec::new();
    for name in fired {
        if seen.iter().any(|s| s == &name) || !has_process_listener(rt, &name) {
            continue;
        }
        seen.push(name.clone());
        any = true;
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "signal callback",
            vec![process],
            move |rt| {

                let completion = emit_process_event_checked_for(
                    rt,
                    process,
                    &name,
                    vec![Value::String(Rc::new(
                        rusty_js_runtime::value::JsString::from(name.clone()),
                    ))],
                );
                reconcile_signal_disposition(rt, &name);
                completion.map(|_| ())
            },
        );
    }
    any
}

pub fn current_exit_code(rt: &mut Runtime) -> Option<i32> {
    let process = match rt.engine_helpers.get("__cruft_host_process") {
        Some(Value::Object(process)) => Some(*process),
        _ => match rt.global_get("process") {
            Value::Object(process) => Some(process),
            _ => None,
        },
    };
    if let Some(p) = process {
        match rt.read_property(p, "exitCode").unwrap_or(Value::Undefined) {
            Value::Undefined | Value::Null => None,
            v => Some(rusty_js_runtime::abstract_ops::to_number(&v) as i32),
        }
    } else {
        None
    }
}

fn normalize_exit_code(rt: &mut Runtime, value: Value) -> Result<Option<i32>, RuntimeError> {
    let value = match value {
        Value::String(ref text) if !text.as_str().is_empty() => {
            let number = rusty_js_runtime::abstract_ops::to_number(&value);
            if number.is_nan() {
                value
            } else {
                Value::Number(number)
            }
        }
        value => value,
    };
    let invalid = |rt: &mut Runtime, message: String| {
        crate::node_stubs::node_code_error(rt, "TypeError", "ERR_INVALID_ARG_TYPE", &message)
    };
    match value {
        Value::Undefined | Value::Null => Ok(None),
        Value::Number(value)
            if value.is_finite()
                && value.fract() == 0.0
                && value.abs() <= 9_007_199_254_740_991.0 =>
        {
            Ok(Some(rusty_js_runtime::abstract_ops::to_int32(value)))
        }
        Value::Number(value) => {
            let rendered = rusty_js_runtime::abstract_ops::to_string(&Value::Number(value));
            Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!("Received {}", rendered.as_str()),
            ))
        }
        Value::String(value) => Err(invalid(
            rt,
            format!("Received type string ('{}')", value.as_str()),
        )),
        Value::Boolean(value) => Err(invalid(rt, format!("Received type boolean ({value})"))),
        Value::BigInt(value) => Err(invalid(rt, format!("Received type bigint ({value}n)"))),
        Value::Object(id) => {
            let kind = if matches!(rt.obj(id).internal_kind, InternalKind::Array) {
                "Array"
            } else {
                "Object"
            };
            Err(invalid(rt, format!("Received an instance of {kind}")))
        }
        _ => Err(invalid(rt, "Received invalid exit code".into())),
    }
}

fn check_clock(rt: &Runtime, op: caps::ClockOp) -> Result<(), RuntimeError> {
    let url = rt.current_module_url.last().cloned().unwrap_or_default();
    let provenance = if url.contains("/node_modules/") {
        ModuleProvenance::Dependency
    } else if url.starts_with("node:") {
        ModuleProvenance::Builtin
    } else {
        ModuleProvenance::Application
    };
    let caller = ModuleId { url, provenance };
    rt.caps
        .require_clock(&caps::Clock::disabled(), op, &caller)
        .map_err(|e| RuntimeError::TypeError(e.to_string()))
}

fn check_process(rt: &Runtime, op: caps::ProcessOp) -> Result<(), RuntimeError> {
    let url = rt.current_module_url.last().cloned().unwrap_or_default();
    let provenance = if url.contains("/node_modules/") {
        ModuleProvenance::Dependency
    } else if url.starts_with("node:") {
        ModuleProvenance::Builtin
    } else {
        ModuleProvenance::Application
    };
    let caller = ModuleId { url, provenance };
    rt.caps
        .require_process(&caps::Process::none(), op, &caller)
        .map_err(|e| RuntimeError::TypeError(e.to_string()))
}

#[cfg(unix)]
pub(crate) fn install_file_size_limit_write_handler() {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = libc::SIG_IGN;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGXFSZ, &sa, std::ptr::null_mut());
    }
}

#[cfg(not(unix))]
pub(crate) fn install_file_size_limit_write_handler() {}

pub fn install(rt: &mut Runtime, argv: Vec<String>) {
    let mut install_phase_start = std::time::Instant::now();
    macro_rules! process_install_phase {
        ($name:literal) => {
            if std::env::var_os("CRUFT_BOOT_TRACE").is_some() {
                eprintln!(
                    "[boot-trace]   process {:<28} = {:.2} ms",
                    $name,
                    install_phase_start.elapsed().as_secs_f64() * 1000.0
                );
            }
            install_phase_start = std::time::Instant::now();
        };
    }
    install_file_size_limit_write_handler();
    let process = new_object(rt);
    rt.set_engine_helper_with_satb("__cruft_host_process".to_string(), Value::Object(process));
    crate::stream::install_web_stream_transfer_helper(rt);
    let process_proto = new_object(rt);
    let process_ctor = make_callable(rt, "process", |rt, _args| Ok(rt.current_this()));
    rt.obj_mut(process_proto)
        .set_own_internal("constructor".into(), Value::Object(process_ctor));
    rt.set_own_frozen_property(
        process_ctor,
        "prototype".into(),
        Value::Object(process_proto),
    );
    rt.set_object_prototype_internal(process, Some(process_proto));

    rt.define_data_property_attrs(
        process,
        "@@toStringTag",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("process"))),
        false,
        false,
        true,
    );
    let start = std::time::Instant::now();

    let argv_array = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.obj_mut(argv_array)
        .set_own_internal("__process_argv__".into(), Value::Boolean(true));
    for (i, s) in argv.iter().enumerate() {
        rt.object_set(
            argv_array,
            i.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s.clone()))),
        );
    }
    set_constant(rt, process, "argv", Value::Object(argv_array));

    let exec_argv = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.obj_mut(exec_argv)
        .set_own_internal("__process_exec_argv__".into(), Value::Boolean(true));
    let mut exec_argv_len = 0;
    if let Ok(title) = std::env::var("CRUFT_NODE_PROCESS_TITLE") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "--title={title}"
            )))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NO_WARNINGS").is_some()
        || std::env::var_os("CRUFT_NODE_NO_WARNINGS").is_some()
    {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--no-warnings",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_ENABLE_SOURCE_MAPS").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--enable-source-maps",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_PENDING_DEPRECATION").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--pending-deprecation",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPOSE_GC").is_some() {
        let expose_gc_flag = std::env::var("CRUFT_NODE_EXPOSE_GC_FLAG")
            .unwrap_or_else(|_| "--expose-gc".to_string());
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                expose_gc_flag,
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPOSE_EXTERNALIZE_STRING").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--expose_externalize_string",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_NO_CONCURRENT_RECOMPILATION").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--noconcurrent_recompilation",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPOSE_INTERNALS").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--expose-internals",
            ))),
        );
        exec_argv_len += 1;
    }
    if let Ok(mode) = std::env::var("CRUFT_DISABLE_PROTO_MODE") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "--disable-proto={mode}"
            )))),
        );
        exec_argv_len += 1;
    }
    if let Ok(limit) = std::env::var("CRUFT_NODE_STACK_TRACE_LIMIT") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "--stack-trace-limit={limit}"
            )))),
        );
        exec_argv_len += 1;
    }
    if let Ok(flags) = std::env::var("CRUFT_NODE_INERT_EXEC_ARGV") {
        for flag in flags.split('\u{001f}').filter(|flag| !flag.is_empty()) {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
            );
            exec_argv_len += 1;
        }
    }
    if std::env::var_os("CRUFT_NODE_USE_BUNDLED_CA").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--use-bundled-ca",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_USE_SYSTEM_CA").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--use-system-ca",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_NO_USE_SYSTEM_CA").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--no-use-system-ca",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_NO_USE_OPENSSL_CA").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--no-use-openssl-ca",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_PERMISSION_MODE").is_some() {
        let permission_selector = if std::env::var_os("CRUFT_NODE_PERMISSION_AUDIT").is_some() {
            "--permission-audit"
        } else {
            "--permission"
        };
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                permission_selector,
            ))),
        );
        exec_argv_len += 1;
        for (env_name, flag) in [
            ("CRUFT_NODE_ALLOW_FS_READ", "--allow-fs-read="),
            ("CRUFT_NODE_ALLOW_FS_WRITE", "--allow-fs-write="),
        ] {
            if let Ok(grants) = std::env::var(env_name) {
                for grant in grants.split(':').filter(|grant| !grant.is_empty()) {
                    rt.object_set(
                        exec_argv,
                        exec_argv_len.to_string(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                            "{flag}{grant}"
                        )))),
                    );
                    exec_argv_len += 1;
                }
            }
        }
        if std::env::var_os("CRUFT_NODE_ALLOW_CHILD_PROCESS").is_some() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--allow-child-process",
                ))),
            );
            exec_argv_len += 1;
        }
        if std::env::var_os("CRUFT_NODE_ALLOW_WORKER").is_some() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--allow-worker",
                ))),
            );
            exec_argv_len += 1;
        }
        if std::env::var_os("CRUFT_NODE_ALLOW_ADDONS").is_some() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--allow-addons",
                ))),
            );
            exec_argv_len += 1;
        }
        if std::env::var_os("CRUFT_NODE_ALLOW_INSPECTOR").is_some() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--allow-inspector",
                ))),
            );
            exec_argv_len += 1;
        }
        if std::env::var_os("CRUFT_NODE_ALLOW_WASI").is_some() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--allow-wasi",
                ))),
            );
            exec_argv_len += 1;
        }
        if std::env::var_os("CRUFT_NODE_ALLOW_NET").is_some() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--allow-net",
                ))),
            );
            exec_argv_len += 1;
        }
    }
    if std::env::var_os("CRUFT_NODE_ALLOW_NATIVES_SYNTAX").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--allow-natives-syntax",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_DISALLOW_CODE_GENERATION_FROM_STRINGS").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--disallow-code-generation-from-strings",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPERIMENTAL_QUIC").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-quic",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPERIMENTAL_EVENTSOURCE").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-eventsource",
            ))),
        );
        exec_argv_len += 1;
    }
    if let Some(source) = crate::vfs::vfs_load_source() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "--vfs-load={source}"
            )))),
        );
        exec_argv_len += 1;
    }
    if crate::dtls::experimental_dtls_enabled() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-dtls",
            ))),
        );
        exec_argv_len += 1;
    }
    if crate::vfs::experimental_vfs_enabled() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-vfs",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPERIMENTAL_STREAM_ITER").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-stream-iter",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_JS_SOURCE_PHASE_IMPORTS").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--js-source-phase-imports",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPERIMENTAL_VM_MODULES").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-vm-modules",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_EXPERIMENTAL_SHADOW_REALM").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--experimental-shadow-realm",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_HARMONY_STRUCT").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--harmony-struct",
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var_os("CRUFT_NODE_ZERO_FILL_BUFFERS").is_some() {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--zero-fill-buffers",
            ))),
        );
        exec_argv_len += 1;
    }
    if let Ok(version) = std::env::var("CRUFT_TLS_MAX_VERSION") {
        let flag = match version.as_str() {
            "TLSv1.2" => "--tls-max-v1.2",
            "TLSv1.3" => "--tls-max-v1.3",
            _ => "",
        };
        if !flag.is_empty() {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
            );
            exec_argv_len += 1;
        }
    }
    if let Ok(flags) = std::env::var("CRUFT_TLS_MIN_VERSION_FLAGS") {
        for flag in flags.split(',').filter(|flag| !flag.is_empty()) {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
            );
            exec_argv_len += 1;
        }
    }
    if let Ok(async_context_frame_flag) = std::env::var("CRUFT_NODE_ASYNC_CONTEXT_FRAME_FLAG") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                async_context_frame_flag,
            ))),
        );
        exec_argv_len += 1;
    }
    if std::env::var("CRUFT_NETWORK_FAMILY_AUTOSELECT")
        .map(|value| value == "0")
        .unwrap_or(false)
    {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "--no-network-family-autoselection",
            ))),
        );
        exec_argv_len += 1;
    }
    if let Ok(timeout) = std::env::var("CRUFT_NETWORK_FAMILY_AUTOSELECT_ATTEMPT_TIMEOUT") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "--network-family-autoselection-attempt-timeout={timeout}"
            )))),
        );
        exec_argv_len += 1;
    }
    if let Ok(order) = std::env::var("CRUFT_DNS_RESULT_ORDER") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
                "--dns-result-order={order}"
            )))),
        );
        exec_argv_len += 1;
    }
    if let Ok(env_files) = std::env::var("CRUFT_NODE_ENV_FILES") {
        for entry in env_files.split('\u{001f}') {
            let Some((kind, path)) = entry.split_once('=') else {
                continue;
            };
            let flag = match kind {
                "required" => "--env-file",
                "if-exists" => "--env-file-if-exists",
                _ => continue,
            };
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
            );
            exec_argv_len += 1;
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
            );
            exec_argv_len += 1;
        }
    }
    if let Ok(preloads) = std::env::var("CRUFT_NODE_REQUIRE_PRELOADS") {
        for path in preloads.split('\u{001f}').filter(|path| !path.is_empty()) {
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "--require",
                ))),
            );
            exec_argv_len += 1;
            rt.object_set(
                exec_argv,
                exec_argv_len.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
            );
            exec_argv_len += 1;
        }
    }
    if let Ok(flag) = std::env::var("CRUFT_NODE_UNHANDLED_REJECTIONS_FLAG") {
        rt.object_set(
            exec_argv,
            exec_argv_len.to_string(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
        );
        exec_argv_len += 1;
    }
    rt.object_set(
        exec_argv,
        "length".into(),
        Value::Number(exec_argv_len as f64),
    );

    rt.object_set(process, "execArgv".into(), Value::Object(exec_argv));
    process_install_phase!("identity-argv-execargv");

    apply_deprecation_policy(
        rt,
        process,
        DeprecationPolicy {
            throw: std::env::var_os("CRUFT_THROW_DEPRECATION").is_some(),
            silence: std::env::var_os("CRUFT_NO_DEPRECATION").is_some(),
            trace: std::env::var_os("CRUFT_TRACE_DEPRECATION").is_some(),
        },
    );

    let env_obj = new_object(rt);
    rt.obj_mut(env_obj)
        .set_own_internal("__process_env__".into(), Value::Boolean(true));
    let mode = rt.caps.mode;
    let sealed = matches!(
        mode,
        rusty_js_runtime::caps::CapMode::Sealed | rusty_js_runtime::caps::CapMode::SealedDeps
    );
    if !sealed {

        let vars: Vec<(String, String)> = std::env::vars().collect();
        #[cfg(windows)]
        let mut saw_path_upper = false;
        #[cfg(windows)]
        let mut path_value: Option<String> = None;
        for (k, v) in vars {
            #[cfg(windows)]
            {
                if k == "PATH" {
                    saw_path_upper = true;
                }
                if k.eq_ignore_ascii_case("PATH") && path_value.is_none() {
                    path_value = Some(v.clone());
                }
            }
            rt.object_set(env_obj, k, Value::String(Rc::new(JsString::from(v))));
        }
        #[cfg(windows)]
        if !saw_path_upper {
            if let Some(v) = path_value {
                rt.object_set(
                    env_obj,
                    "PATH".into(),
                    Value::String(Rc::new(JsString::from(v))),
                );
            }
        }
    } else {

        let allow: Vec<String> = std::env::var("CRUFT_ENV_ALLOW")
            .ok()
            .map(|s| {
                s.split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let env_cap = caps::Env {
            vars: if allow.is_empty() {
                caps::EnvVarPolicy::None
            } else {
                caps::EnvVarPolicy::Whitelist(allow)
            },
            system_info: false,
        };
        let vars: Vec<(String, String)> = std::env::vars().collect();
        for (k, v) in vars {

            let cell = Rc::new(RefCell::new(v));
            let getter = {
                let name = k.clone();
                let cap = env_cap.clone();
                let cell = Rc::clone(&cell);
                native_function(rt, &format!("get {k}"), move |rt, _args| {
                    let caller = current_caller(rt);
                    rt.caps
                        .require_env(&cap, caps::EnvOp::ReadVar(name.clone()), &caller)
                        .map_err(|e| RuntimeError::TypeError(e.to_string()))?;
                    Ok(Value::String(Rc::new(JsString::from(
                        cell.borrow().clone(),
                    ))))
                })
            };
            let setter = {
                let cell = Rc::clone(&cell);
                native_function(rt, &format!("set {k}"), move |_rt, args| {
                    if let Some(Value::String(s)) = args.first() {
                        *cell.borrow_mut() = s.as_str().to_string();
                    }
                    Ok(Value::Undefined)
                })
            };
            rt.obj_mut(env_obj).insert_str(
                k,
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: true,
                    configurable: true,
                    getter: Some(getter),
                    setter: Some(setter),
                },
            );
        }
    }
    set_constant(rt, process, "env", Value::Object(env_obj));

    if std::env::var_os("CRUFT_NODE_PERMISSION_MODE").is_some() {
        let permission = new_object(rt);
        register_method(rt, permission, "has", |rt, args| {
            let scope = match args.first() {
                Some(Value::String(scope)) => scope.as_str(),
                Some(Value::Null) => {
                    return Err(permission_invalid_arg_type(rt, "scope", "null"));
                }
                _ => {
                    return Err(permission_invalid_arg_type(rt, "scope", "undefined"));
                }
            };
            let resource = permission_reference_path(rt, scope, args.get(1))?;
            let granted = crate::permission::has(scope, resource.as_deref());
            if !granted {
                let (channel, permission) = match scope {
                    "fs.read" => ("node:permission-model:fs", "FileSystemRead"),
                    "fs.write" => ("node:permission-model:fs", "FileSystemWrite"),
                    _ => ("", ""),
                };
                if !channel.is_empty() {
                    publish_permission_model_event(rt, channel, permission, false);
                }
            }
            Ok(Value::Boolean(granted))
        });
        register_method(rt, permission, "drop", |rt, args| {
            let scope = match args.first() {
                Some(Value::String(scope)) => scope.as_str(),
                Some(Value::Null) => {
                    return Err(permission_invalid_arg_type(rt, "scope", "null"));
                }
                _ => {
                    return Err(permission_invalid_arg_type(rt, "scope", "undefined"));
                }
            };
            let resource = permission_reference_path(rt, scope, args.get(1))?;
            crate::permission::drop(scope, resource.as_deref());
            let (channel, permission) = match scope {
                "fs" | "fs.read" | "fs.write" => (
                    "node:permission-model:fs",
                    if scope == "fs.write" {
                        "FileSystemWrite"
                    } else {
                        "FileSystemRead"
                    },
                ),
                "child" => ("node:permission-model:child", "ChildProcess"),
                "worker" => ("node:permission-model:worker", "WorkerThreads"),
                _ => ("", ""),
            };
            if !channel.is_empty() {
                publish_permission_model_event(rt, channel, permission, true);
            }
            Ok(Value::Undefined)
        });
        set_constant(rt, process, "permission", Value::Object(permission));
    }
    process_install_phase!("environment-permission");

    set_constant(
        rt,
        process,
        "platform",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            if cfg!(target_os = "linux") {
                "linux"
            } else if cfg!(target_os = "macos") {
                "darwin"
            } else if cfg!(windows) {
                "win32"
            } else {
                "unknown"
            }
            .to_string(),
        ))),
    );
    set_constant(
        rt,
        process,
        "arch",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            if cfg!(target_arch = "x86_64") {
                "x64"
            } else if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "unknown"
            }
            .to_string(),
        ))),
    );

    const DEFAULT_NODE_VERSION: &str = "26.3.0";
    const DEFAULT_NODE_MODULE_VERSION: f64 = 147.0;
    const DEFAULT_NAPI_VERSION: &str = "10";
    let node_version = std::env::var("CRUFT_NODE_VERSION")
        .ok()
        .map(|v| v.trim().trim_start_matches('v').to_string())
        .filter(|v| {
            let parts: Vec<&str> = v.split('.').collect();
            parts.len() == 3
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        })
        .unwrap_or_else(|| DEFAULT_NODE_VERSION.to_string());
    set_constant(
        rt,
        process,
        "version",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
            "v{node_version}"
        )))),
    );

    let versions = new_object(rt);
    rt.obj_mut(versions)
        .set_own_internal("__process_versions__".into(), Value::Boolean(true));
    rt.define_data_property_attrs(
        versions,
        "node",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            node_version.clone(),
        ))),
        false,
        true,
        true,
    );

    for (name, ver) in [
        ("acorn", "8.16.0"),
        ("ada", "3.4.4"),
        ("ares", "1.34.6"),
        ("brotli", "1.2.0"),
        ("cldr", "48.0"),
        ("icu", "78.3"),
        ("llhttp", "9.4.1"),
        ("merve", "1.2.2"),
        ("modules", "147"),
        ("napi", DEFAULT_NAPI_VERSION),
        ("nbytes", "0.1.4"),
        ("ncrypto", "0.0.1"),
        ("nghttp2", "1.69.0"),
        ("nghttp3", ""),
        ("ngtcp2", ""),

        ("openssl", "3.4.0"),
        ("simdjson", "4.6.4"),
        ("simdutf", "7.7.0"),
        ("sqlite", "3.53.2"),
        ("tz", "2026a"),
        ("unicode", "17.0"),
        ("uv", "1.52.1"),
        ("uvwasi", "0.0.23"),
        ("v8", "14.6.202.34-node.20"),
        ("zlib", "1.2.12"),
        ("zstd", "1.5.7"),
    ] {
        rt.define_data_property_attrs(
            versions,
            name,
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(ver))),
            false,
            true,
            true,
        );
    }

    rt.define_data_property_attrs(
        versions,
        "cruft",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(env!(
            "CARGO_PKG_VERSION"
        )))),
        false,
        true,
        true,
    );
    set_constant(rt, process, "versions", Value::Object(versions));
    set_constant(rt, process, "pid", Value::Number(std::process::id() as f64));
    #[cfg(unix)]
    let ppid = unsafe { libc::getppid() as f64 };
    #[cfg(not(unix))]
    let ppid = 1.0;
    set_constant(rt, process, "ppid", Value::Number(ppid));
    register_method(rt, process, "uptime", move |_rt, _args| {
        Ok(Value::Number(start.elapsed().as_secs_f64()))
    });

    let umask = Rc::new(Cell::new(0o022u32));
    register_method(rt, process, "umask", move |rt, args| {
        let prior = umask.get();
        let Some(value) = args.first() else {
            return Ok(Value::Number(prior as f64));
        };
        let next = match value {
            Value::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => *n as u32,
            Value::String(s) => {
                let text = s.as_str();
                if text.is_empty() || !text.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "RangeError",
                        "ERR_INVALID_ARG_VALUE",
                        &format!("The argument 'mask' is invalid. Received '{text}'"),
                    ));
                }
                u32::from_str_radix(text, 8).unwrap_or(u32::MAX)
            }
            Value::Object(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"mask\" argument must be of type number or string. Received an instance of Object",
                ));
            }
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"mask\" argument must be of type number or string.",
                ));
            }
        };

        umask.set(next & 0o777);
        Ok(Value::Number(prior as f64))
    });
    let features = new_object(rt);
    rt.obj_mut(features)
        .set_own_internal("__process_features__".into(), Value::Boolean(true));
    rt.object_set(features, "require_module".into(), Value::Boolean(true));

    rt.object_set(features, "inspector".into(), Value::Boolean(false));
    rt.object_set(features, "uv".into(), Value::Boolean(false));
    rt.object_set(features, "tls_ocsp".into(), Value::Boolean(false));
    rt.object_set(features, "cached_builtins".into(), Value::Boolean(false));
    rt.object_set(features, "tls".into(), Value::Boolean(true));

    rt.object_set(features, "tls_sni".into(), Value::Boolean(true));
    rt.object_set(features, "tls_alpn".into(), Value::Boolean(true));

    rt.object_set(
        features,
        "dtls".into(),
        Value::Boolean(crate::dtls::DTLS_SUBSTRATE_AVAILABLE),
    );
    rt.object_set(features, "ipv6".into(), Value::Boolean(true));
    rt.object_set(features, "debug".into(), Value::Boolean(false));
    rt.object_set(
        features,
        "openssl_is_boringssl".into(),
        Value::Boolean(false),
    );
    rt.object_set(features, "quic".into(), Value::Boolean(false));

    rt.object_set(
        features,
        "typescript".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("strip"))),
    );
    set_constant(rt, process, "features", Value::Object(features));
    process_install_phase!("persona-features");

    for (name, fd_num) in [("stdout", 1.0), ("stderr", 2.0)] {
        let s = new_object(rt);

        use std::io::IsTerminal;
        let is_tty = if fd_num == 1.0 {
            std::io::stdout().is_terminal()
        } else {
            std::io::stderr().is_terminal()
        };
        rt.object_set(s, "fd".into(), Value::Number(fd_num));
        if is_tty {
            rt.object_set(s, "isTTY".into(), Value::Boolean(true));
            let cols = std::env::var("COLUMNS")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(80.0);
            let rows = std::env::var("LINES")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(24.0);
            rt.object_set(s, "columns".into(), Value::Number(cols));
            rt.object_set(s, "rows".into(), Value::Number(rows));
        }
        let fd = fd_num as u32;
        register_method(rt, s, "write", move |rt, args| {
            if let Some(bytes) = args.first().and_then(|value| stdio_write_bytes(rt, value)) {

                let caller = current_caller(rt);
                let allow = std::env::var("CRUFT_STDIO_ALLOW").unwrap_or_default();
                let grant = caps::Stdio {
                    stdout: allow.split(',').any(|x| x.trim() == "stdout"),
                    stderr: allow.split(',').any(|x| x.trim() == "stderr"),
                };
                let op = if fd == 2 {
                    caps::StdioOp::Stderr(bytes.clone())
                } else {
                    caps::StdioOp::Stdout(bytes.clone())
                };
                rt.caps
                    .require_stdio(&grant, op, &caller)
                    .map_err(|e| RuntimeError::TypeError(e.to_string()))?;
                if fd == 2 {

                    let mut stderr = std::io::stderr();
                    let _ = std::io::Write::write_all(&mut stderr, &bytes);
                    let _ = std::io::Write::flush(&mut stderr);
                } else {
                    let mut stdout = std::io::stdout();
                    if let Err(error) = std::io::Write::write_all(&mut stdout, &bytes) {

                        let code = match error.raw_os_error() {
                            Some(32) => "EPIPE",
                            _ => "UNKNOWN",
                        };
                        let errno = error.raw_os_error().map(|value| -value).unwrap_or(-1);
                        let message = format!("write {code}");
                        if let Some(error_object) =
                            rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
                        {
                            rt.object_set(
                                error_object,
                                "code".into(),
                                Value::String(Rc::new(JsString::from(code))),
                            );
                            rt.object_set(
                                error_object,
                                "errno".into(),
                                Value::Number(errno as f64),
                            );
                            rt.object_set(
                                error_object,
                                "syscall".into(),
                                Value::String(Rc::new(JsString::from("write"))),
                            );
                            if let Value::Object(stream) = rt.current_this() {
                                crate::net::net_emit(
                                    rt,
                                    stream,
                                    "error",
                                    vec![Value::Object(error_object)],
                                );
                            }
                        }
                        return Ok(Value::Boolean(false));
                    }
                    let _ = std::io::Write::flush(&mut stdout);
                }
            }
            Ok(Value::Boolean(true))
        });
        register_method(rt, s, "on", |rt, _args| Ok(rt.current_this()));

        rt.object_set(s, "writable".into(), Value::Boolean(true));
        rt.object_set(s, "writableEnded".into(), Value::Boolean(false));
        rt.object_set(s, "writableFinished".into(), Value::Boolean(false));
        rt.object_set(s, "writableCorked".into(), Value::Number(0.0));
        rt.object_set(s, "writableLength".into(), Value::Number(0.0));
        rt.object_set(s, "writableObjectMode".into(), Value::Boolean(false));
        rt.object_set(s, "writableHighWaterMark".into(), Value::Number(65536.0));
        rt.object_set(s, "destroyed".into(), Value::Boolean(false));
        register_method(rt, s, "cork", |_rt, _a| Ok(Value::Undefined));
        register_method(rt, s, "uncork", |_rt, _a| Ok(Value::Undefined));
        register_method(rt, s, "setDefaultEncoding", |rt, _a| Ok(rt.current_this()));
        register_method(rt, s, "destroy", |rt, _a| {
            if let Value::Object(id) = rt.current_this() {
                rt.object_set(id, "destroyed".into(), Value::Boolean(true));
            }
            Ok(rt.current_this())
        });

        register_method(rt, s, "end", |rt, args| {
            let this = rt.current_this();
            if let Some(chunk @ Value::String(_)) = args.first() {
                let write = match &this {
                    Value::Object(id) => rt.object_get(*id, "write"),
                    _ => Value::Undefined,
                };
                if rt.is_callable(&write) {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        write,
                        this.clone(),
                        vec![chunk.clone()],
                        None,
                    )?;
                }
            }
            if let Some(cb) = args.iter().rev().find(|v| rt.is_callable(v)).cloned() {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    Vec::new(),
                    None,
                )?;
            }
            Ok(this)
        });
        set_constant(rt, process, name, Value::Object(s));
    }
    process_install_phase!("persona-stdio");

    let argv0 = argv.first().cloned().unwrap_or_else(|| "cruft".to_string());
    set_constant(
        rt,
        process,
        "argv0",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(argv0))),
    );

    let exec_path = std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::canonicalize(&path).ok().or(Some(path)))
        .and_then(|p| p.to_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "cruft".to_string());
    set_constant(
        rt,
        process,
        "execPath",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            exec_path.clone(),
        ))),
    );
    set_constant(
        rt,
        process,
        "title",
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            std::env::var("CRUFT_NODE_PROCESS_TITLE").unwrap_or_else(|_| exec_path.clone()),
        ))),
    );

    let release = new_object(rt);
    rt.obj_mut(release)
        .set_own_internal("__process_release__".into(), Value::Boolean(true));
    rt.object_set(
        release,
        "name".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "node".to_string(),
        ))),
    );

    rt.object_set(
        release,
        "sourceUrl".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "https://nodejs.org/download/release/v26.3.0/node-v26.3.0.tar.gz".to_string(),
        ))),
    );
    rt.object_set(
        release,
        "headersUrl".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "https://nodejs.org/download/release/v26.3.0/node-v26.3.0-headers.tar.gz".to_string(),
        ))),
    );
    set_constant(rt, process, "release", Value::Object(release));
    process_install_phase!("persona-identity-release");

    let flags_set = rt.new_process_allowed_flag_set(ALLOWED_NODE_ENVIRONMENT_FLAGS);
    if let Value::Object(flags_id) = flags_set {
        let _ = rt.object_freeze_via(&Value::Object(flags_id));
    }
    set_constant(rt, process, "allowedNodeEnvironmentFlags", flags_set);
    process_install_phase!("persona-flags");

    register_method(rt, process, "cpuUsage", |rt, args| {
        let (mut user, mut system) = process_cpu_usage_microseconds();
        if let Some((prev_user, prev_system)) = previous_cpu_usage_arg(rt, args)? {
            user -= prev_user;
            system -= prev_system;
        }
        let o = new_object(rt);
        rt.obj_mut(o)
            .set_own_internal("__process_cpu_usage__".into(), Value::Boolean(true));
        rt.object_set(o, "user".into(), Value::Number(user));
        rt.object_set(o, "system".into(), Value::Number(system));
        Ok(Value::Object(o))
    });

    if std::env::var_os("CRUFT_NO_WARNINGS").is_none()
        && std::env::var_os("CRUFT_NODE_NO_WARNINGS").is_none()
        && std::env::var("NODE_NO_WARNINGS").as_deref() != Ok("1")
    {
        let hint_shown = Cell::new(false);

        let redirect = std::env::var_os("CRUFT_NODE_REDIRECT_WARNINGS")
            .or_else(|| std::env::var_os("NODE_REDIRECT_WARNINGS"))
            .map(std::path::PathBuf::from);
        let listener = crate::register::make_callable_rooted(
            rt,
            "onWarning",
            vec![process],
            move |rt, args| match args.first() {
                Some(Value::Object(warning)) => {
                    report_process_warning(rt, process, *warning, &hint_shown, redirect.as_deref())
                }
                _ => Ok(Value::Undefined),
            },
        );
        let _listener_root = rt.push_temporary_value_roots(&[Value::Object(listener)]);
        proc_add_listener(
            rt,
            process,
            "warning",
            Value::Object(listener),
            false,
            false,
        );
    }
    register_method(rt, process, "emitWarning", move |rt, args| {
        let invalid = |rt: &mut Runtime| {
            crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"warning\" argument must be of type string or an instance of Error.",
            )
        };
        match args.first() {
            Some(Value::String(_)) => {}
            Some(Value::Object(o))
                if !matches!(rt.obj(*o).internal_kind, InternalKind::Array)
                    && matches!(rt.object_get(*o, "message"), Value::String(_)) => {}
            _ => return Err(invalid(rt)),
        }
        if let Some(kind) = args.get(1) {
            let valid = matches!(kind, Value::String(_))
                || matches!(kind, Value::Object(o) if !matches!(rt.obj(*o).internal_kind, InternalKind::Array));
            if !valid {
                return Err(invalid(rt));
            }
        }
        if let Some(code) = args.get(2) {
            let valid = matches!(code, Value::String(_)) || rt.is_callable(code);
            if !valid {
                return Err(invalid(rt));
            }
        }
        let message = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Object(o)) => match rt.object_get(*o, "message") {
                Value::String(s) => s.as_str().to_string(),
                other => rusty_js_runtime::abstract_ops::to_string(&other)
                    .as_str()
                    .to_string(),
            },
            Some(other) => rusty_js_runtime::abstract_ops::to_string(other)
                .as_str()
                .to_string(),
            None => String::new(),
        };
        let mut name = "Warning".to_string();
        let mut code = Value::Undefined;
        let mut detail: Option<String> = None;
        if let Some(Value::String(s)) = args.get(1) {
            name = s.as_str().to_string();
        } else if let Some(Value::Object(o)) = args.get(1) {
            match rt.object_get(*o, "type") {
                Value::String(s) => name = s.as_str().to_string(),
                _ => {
                    if let Value::String(s) = rt.object_get(*o, "name") {
                        name = s.as_str().to_string();
                    }
                }
            }
            code = rt.object_get(*o, "code");
            if let Value::String(s) = rt.object_get(*o, "detail") {
                detail = Some(s.as_str().to_string());
            }
        }

        if let Some(Value::String(s)) = args.get(2) {
            code = Value::String(s.clone());
        }

        let code_name = match &code {
            Value::String(value) => value.as_str(),
            _ => "",
        };

        let worker_selectors = match rt.engine_helpers.get("__cruft_disabled_warnings") {
            Some(Value::String(selectors)) => selectors.as_str().to_string(),
            _ => String::new(),
        };
        let disabled = std::env::var("CRUFT_DISABLED_WARNINGS")
            .ok()
            .into_iter()
            .chain(std::iter::once(worker_selectors))
            .any(|selectors| {
                selectors.split('\u{1f}').any(|selector| {
                    !selector.is_empty() && (selector == name || selector == code_name)
                })
            });
        if disabled
            || (name == "DeprecationWarning"
                && matches!(
                    rt.object_get(process, "noDeprecation"),
                    Value::Boolean(true)
                ))
        {
            return Ok(Value::Undefined);
        }

        let throw_deprecation = name == "DeprecationWarning"
            && matches!(
                rt.object_get(process, "throwDeprecation"),
                Value::Boolean(true)
            );

        let warning = match rt.construct(
            rt.global_get("Error"),
            vec![Value::String(Rc::new(JsString::from(message.clone())))],
        ) {
            Ok(Value::Object(o)) => o,
            _ => new_object(rt),
        };
        rt.object_set(
            warning,
            "name".into(),
            Value::String(Rc::new(JsString::from(name.clone()))),
        );
        rt.object_set(
            warning,
            "message".into(),
            Value::String(Rc::new(JsString::from(message.clone()))),
        );
        if let Some(detail) = detail {
            rt.object_set(
                warning,
                "detail".into(),
                Value::String(Rc::new(JsString::from(detail))),
            );
        }
        if !matches!(code, Value::Undefined) {
            rt.object_set(warning, "code".into(), code);
        }

        let captured_stack = rt
            .obj(warning)
            .get_own("__error_stack__")
            .map(|descriptor| descriptor.value.clone())
            .unwrap_or_else(|| rt.object_get(warning, "stack"));
        let captured_frames = match captured_stack {
            Value::String(stack) => stack
                .as_str()
                .lines()
                .skip_while(|line| !line.trim_start().starts_with("at "))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let stack = if captured_frames.is_empty() {
            match rt.current_module_url.last() {
                Some(source_url) => format!("{name}: {message}\n    at {source_url}"),
                None => format!("{name}: {message}"),
            }
        } else {
            format!("{name}: {message}\n{captured_frames}")
        };
        rt.object_set(
            warning,
            "stack".into(),
            Value::String(Rc::new(JsString::from(stack))),
        );

        rt.enqueue_nexttick_rooted("process.emitWarning", vec![warning, process], move |rt| {
            if throw_deprecation {
                if emit_process_event_checked_for(
                    rt,
                    process,
                    "uncaughtException",
                    vec![Value::Object(warning)],
                )? {
                    return Ok(());
                }
                return Err(RuntimeError::Thrown(Value::Object(warning)));
            }

            emit_process_event_checked_for(rt, process, "warning", vec![Value::Object(warning)])
                .map(|_| ())
        });
        Ok(Value::Undefined)
    });
    register_method(
        rt,
        process,
        "hasUncaughtExceptionCaptureCallback",
        |rt, _args| Ok(Value::Boolean(has_uncaught_exception_capture_callback(rt))),
    );
    register_method(
        rt,
        process,
        "setUncaughtExceptionCaptureCallback",
        |rt, args| {
            let callback = args.first().cloned().unwrap_or(Value::Undefined);
            let Some(Value::Object(process)) =
                rt.engine_helpers.get("__cruft_host_process").cloned()
            else {
                return Ok(Value::Undefined);
            };
            if matches!(callback, Value::Null) {
                rt.set_engine_sentinel(
                    process,
                    "__cruft_uncaught_exception_capture_callback",
                    Value::Undefined,
                );
                return Ok(Value::Undefined);
            }
            if !rt.is_callable(&callback) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"fn\" argument must be of type function or null.",
                ));
            }
            if has_uncaught_exception_capture_callback(rt) {
                return Err(crate::node_stubs::node_code_error(
                    rt, "Error", "ERR_UNCAUGHT_EXCEPTION_CAPTURE_ALREADY_SET",
                    "setupUncaughtExceptionCapture() called while a capture callback is already set",
                ));
            }
            rt.set_engine_sentinel(
                process,
                "__cruft_uncaught_exception_capture_callback",
                callback,
            );
            Ok(Value::Undefined)
        },
    );

    register_method(rt, process, "on", |rt, args| {
        process_on_impl(rt, args, false, false)?;
        Ok(rt.current_this())
    });

    register_method(rt, process, "_kill", |rt, args| {
        let pid = args
            .first()
            .map(|v| rusty_js_runtime::abstract_ops::to_number(v) as i32)
            .unwrap_or(0);
        let sig = args
            .get(1)
            .map(|v| rusty_js_runtime::abstract_ops::to_number(v) as i32)
            .unwrap_or(libc::SIGTERM);
        #[cfg(unix)]
        let rc = unsafe { libc::kill(pid, sig) };

        #[cfg(windows)]
        let rc = win_kill::kill(pid, sig);
        #[cfg(not(any(unix, windows)))]
        let rc: i32 = {
            let _ = (pid, sig);
            return Err(RuntimeError::TypeError(
                "process.kill is not supported on this platform".into(),
            ));
        };
        if rc != 0 {
            let errno = std::io::Error::last_os_error();
            let code = match errno.raw_os_error() {
                Some(libc::EINVAL) => "EINVAL",
                Some(libc::EPERM) => "EPERM",
                _ => "ESRCH",
            };
            let message = if code == "EINVAL" {
                "kill EINVAL".to_string()
            } else {
                format!("kill {}: {}", code, errno)
            };
            return Err(
                match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message) {
                    Some(id) => {
                        rt.object_set(
                            id,
                            "code".into(),
                            Value::String(Rc::new(JsString::from(code))),
                        );
                        RuntimeError::Thrown(Value::Object(id))
                    }
                    None => RuntimeError::TypeError(message),
                },
            );
        }
        Ok(Value::Undefined)
    });

    register_method(rt, process, "kill", move |rt, args| {
        let pid_value = args.first().cloned().unwrap_or(Value::Undefined);
        let pid_number = rusty_js_runtime::abstract_ops::to_number(&pid_value);
        if matches!(pid_value, Value::Null) || !pid_number.is_finite() || pid_number.fract() != 0.0
        {
            let rendered =
                rusty_js_runtime::node_received::received_suffix(rt, Some(&(&pid_value).clone()))
                    .trim_start()
                    .to_string();
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"pid\" argument must be of type number. {rendered}"),
            ));
        }
        let pid = pid_number as i32;
        let sig = match args.get(1) {
            None | Some(Value::Undefined) => libc::SIGTERM,
            Some(Value::String(s)) => match signal_number(s.as_str()) {
                Some(n) => n,
                None => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_UNKNOWN_SIGNAL",
                        &format!("Unknown signal: {}", s.as_str()),
                    ))
                }
            },
            Some(v) => {
                let n = rusty_js_runtime::abstract_ops::to_number(v);
                if !n.is_finite() || n.fract() != 0.0 || n < 0.0 || n > i32::MAX as f64 {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "Error",
                        "EINVAL",
                        "kill EINVAL",
                    ));
                }
                n as i32
            }
        };
        if sig != 0 && !is_known_signal_number(sig) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "EINVAL",
                "kill EINVAL",
            ));
        }
        let backend = rt.object_get(process, "_kill");
        if !rt.is_callable(&backend) {
            return Err(RuntimeError::TypeError(
                "process._kill is not a function".into(),
            ));
        }
        rt.call_function(
            backend,
            Value::Object(process),
            vec![Value::Number(pid as f64), Value::Number(sig as f64)],
        )?;
        Ok(Value::Boolean(true))
    });
    register_method(rt, process, "abort", |_rt, _args| Ok(Value::Undefined));

    if let Value::Object(abort) = rt.object_get(process, "abort") {
        if let InternalKind::Function(function) = &mut rt.obj_mut(abort).internal_kind {
            function.is_constructor = false;
        }
    }
    register_method(rt, process, "chdir", |rt, args| {
        let directory = match args.first() {
            Some(Value::String(directory)) => directory.as_str().to_string(),
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"directory\" argument must be of type string.",
                ));
            }
        };
        let previous_directory = std::env::current_dir()
            .ok()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Err(error) = std::env::set_current_dir(&directory) {
            let raw_errno = error.raw_os_error().unwrap_or(libc::EINVAL);
            let code = match raw_errno {
                libc::ENOENT => "ENOENT",
                libc::ENOTDIR => "ENOTDIR",
                libc::EACCES => "EACCES",
                libc::ELOOP => "ELOOP",
                _ => "UNKNOWN",
            };

            let reason = match raw_errno {
                libc::ENOENT => "no such file or directory".to_string(),
                libc::ENOTDIR => "not a directory".to_string(),
                libc::EACCES => "permission denied".to_string(),
                libc::ELOOP => "too many symbolic links encountered".to_string(),
                _ => error.to_string(),
            };
            let message =
                format!("{code}: {reason}, chdir '{previous_directory}' -> '{directory}'");
            let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
                .ok_or_else(|| RuntimeError::TypeError(message.clone()))?;
            rt.object_set(error, "errno".into(), Value::Number(-(raw_errno as f64)));
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(JsString::from(code))),
            );
            rt.object_set(
                error,
                "syscall".into(),
                Value::String(Rc::new(JsString::from("chdir"))),
            );
            rt.object_set(
                error,
                "path".into(),
                Value::String(Rc::new(JsString::from(previous_directory))),
            );
            rt.object_set(
                error,
                "dest".into(),
                Value::String(Rc::new(JsString::from(directory))),
            );
            return Err(RuntimeError::Thrown(Value::Object(error)));
        }
        Ok(Value::Undefined)
    });

    fn proc_uid(effective: bool) -> f64 {
        #[cfg(unix)]
        {
            unsafe {
                if effective {
                    libc::geteuid() as f64
                } else {
                    libc::getuid() as f64
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = effective;
            0.0
        }
    }
    register_method(rt, process, "getuid", |_rt, _args| {
        Ok(Value::Number(proc_uid(false)))
    });
    register_method(rt, process, "geteuid", |_rt, _args| {
        Ok(Value::Number(proc_uid(true)))
    });
    register_method(rt, process, "availableMemory", |_rt, _args| {
        Ok(Value::Number(0.0))
    });
    register_method(rt, process, "constrainedMemory", |_rt, _args| {
        Ok(Value::Number(0.0))
    });
    register_method(rt, process, "loadEnvFile", move |rt, args| {
        let path = match args.first() {
            Some(value) => rt.coerce_to_string(value)?,
            None => ".env".to_string(),
        };
        let source = std::fs::read_to_string(&path)
            .map_err(|error| RuntimeError::TypeError(format!("{path}: {}", error.kind())))?;
        let env = match rt.object_get(process, "env") {
            Value::Object(env) => env,
            _ => return Ok(Value::Undefined),
        };
        for (key, value) in parse_dotenv(&source) {
            rt.object_set(
                env,
                key.clone().into(),
                Value::String(Rc::new(JsString::from(value.clone()))),
            );
            std::env::set_var(key, value);
        }
        Ok(Value::Undefined)
    });

    register_method(rt, process, "cwd", |rt, _args| {
        check_process(rt, caps::ProcessOp::ReadCwd)?;
        let cwd = match std::env::current_dir() {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(error) => {
                let message = format!(
                    "ENOENT: process.cwd failed with error no such file or directory, the current working directory was likely removed without changing the working directory, uv_cwd"
                );
                let error =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
                        .map(|id| {
                            rt.object_set(
                                id,
                                "code".into(),
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "ENOENT",
                                ))),
                            );
                            RuntimeError::Thrown(Value::Object(id))
                        })
                        .unwrap_or_else(|| RuntimeError::TypeError(format!("{message}: {error}")));
                return Err(error);
            }
        };
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(cwd),
        )))
    });

    register_method(rt, process, "memoryUsage", |rt, _args| {
        let rss_bytes = process_resident_set_size_bytes();
        let obj = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        rt.obj_mut(obj)
            .set_own_internal("__process_memory_usage__".into(), Value::Boolean(true));
        let array_buffer_bytes = rt
            .array_buffers
            .values()
            .filter(|buf| !buf.detached)
            .map(|buf| buf.byte_len())
            .sum::<usize>() as f64;
        let heap_used = process_memory_usage_heap_estimate_bytes(rt, false) as f64;
        let heap_total = (process_memory_usage_heap_estimate_bytes(rt, true) as f64).max(heap_used);

        rt.host_external_bytes
            .retain(|owner, _| rt.heap.get(*owner).is_some());
        let host_external_bytes = rt.host_external_bytes.values().sum::<usize>();
        let external =
            (std::mem::size_of_val(rt) + array_buffer_bytes as usize + host_external_bytes) as f64;
        rt.object_set(obj, "rss".into(), Value::Number(rss_bytes));
        rt.object_set(obj, "heapTotal".into(), Value::Number(heap_total));
        rt.object_set(obj, "heapUsed".into(), Value::Number(heap_used));
        rt.object_set(obj, "external".into(), Value::Number(external));
        rt.object_set(
            obj,
            "arrayBuffers".into(),
            Value::Number(array_buffer_bytes),
        );
        Ok(Value::Object(obj))
    });
    if let Value::Object(memory_usage) = rt.object_get(process, "memoryUsage") {
        let rss_fn = native_function(rt, "rss", |_rt, _args| {
            Ok(Value::Number(process_resident_set_size_bytes()))
        });
        rt.object_set(memory_usage, "rss".into(), rss_fn);
    }

    let default_really_exit = Rc::new(Cell::new(None));
    let default_really_exit_for_exit = default_really_exit.clone();
    register_method(rt, process, "exit", move |rt, args| {

        let code = match args.first() {
            None => current_exit_code(rt).unwrap_or(0),
            Some(v) => normalize_exit_code(rt, v.clone())?.unwrap_or(0),
        };
        check_process(rt, caps::ProcessOp::Exit(code))?;

        let exit_process = match rt.current_this() {
            Value::Object(p) => Some(p),
            _ => match rt.global_get("process") {
                Value::Object(p) => Some(p),
                _ => None,
            },
        };
        if let Some(p) = exit_process {
            if let Some(value) = args.first() {

                rt.set_or_throw_via(
                    &Value::Object(p),
                    &Value::String(Rc::new(JsString::from("exitCode"))),
                    value,
                )?;
            }

            if matches!(
                rt.object_get(p, "__cruft_process_exit_dispatching"),
                Value::Boolean(true)
            ) {
                rt.report_runtime_churn_trace();
                std::process::exit(code & 0xff);
            }
            if rt.agent_id() != AgentId::DEFAULT {
                if std::env::var_os("CRUFT_NODE_TRACE_EXIT").is_some() {
                    eprintln!(
                        "WARNING: Exited the environment with code {code} (node:{}, thread:{})",
                        std::process::id(),
                        rt.agent_id().raw()
                    );
                }
                rt.set_engine_sentinel(p, "__cruft_worker_exit_requested", Value::Boolean(true));
                return Err(RuntimeError::TypeError("__cruft_worker_exit__".into()));
            }
            let really_exit = rt.object_get(p, "reallyExit");
            if matches!(really_exit, Value::Object(current)
                if Some(current) != default_really_exit_for_exit.get())
            {
                rt.call_function(
                    really_exit,
                    Value::Object(p),
                    vec![Value::Number(code as f64)],
                )?;
            }
            rt.set_engine_sentinel(p, "__cruft_process_exit_dispatching", Value::Boolean(true));
            rt.object_set(p, "_exiting".into(), Value::Boolean(true));
        }
        run_process_finalizers(rt, "exit")?;
        if let Some(process) = exit_process {
            emit_process_event_checked_for(rt, process, "exit", vec![Value::Number(code as f64)])?;
        }
        crate::ipc::terminate_cluster_children(rt);
        let final_code = current_exit_code(rt).unwrap_or(code);
        if std::env::var_os("CRUFT_NODE_TRACE_EXIT").is_some() {
            let limit = std::env::var("CRUFT_NODE_STACK_TRACE_LIMIT")
                .ok()
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(10);
            eprintln!(
                "WARNING: Exited the environment with code {final_code}{}",

                rt.format_call_frames_limited(0, limit.saturating_sub(1))
            );
        }
        rt.report_runtime_churn_trace();
        std::process::exit(final_code & 0xff);
    });

    register_method(rt, process, "reallyExit", |rt, args| {
        let code = match args.first() {
            None | Some(Value::Undefined) => current_exit_code(rt).unwrap_or(0),
            Some(v) => normalize_exit_code(rt, v.clone())?.unwrap_or(0),
        };
        check_process(rt, caps::ProcessOp::Exit(code))?;
        std::process::exit(code & 0xff);
    });
    if let Value::Object(really_exit) = rt.object_get(process, "reallyExit") {
        default_really_exit.set(Some(really_exit));
    }

    register_method(rt, process, "hrtime", move |rt, args| {
        check_clock(rt, caps::ClockOp::HighResolution)?;
        let elapsed = start.elapsed();
        let mut secs = elapsed.as_secs() as i64;
        let mut nanos = elapsed.subsec_nanos() as i64;
        if let Some(previous_value) = args.first() {
            let Value::Object(previous) = previous_value else {
                let received = match previous_value {
                    Value::Number(n) => format!("type number ({n})"),
                    Value::String(s) => format!("type string ('{}')", s.as_str()),
                    Value::Boolean(b) => format!("type boolean ({b})"),
                    Value::Null => "null".to_string(),
                    Value::Undefined => "undefined".to_string(),
                    _ => "an invalid value".to_string(),
                };
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"time\" argument must be an instance of Array. Received {received}"
                    ),
                ));
            };
            if !matches!(rt.obj(*previous).internal_kind, InternalKind::Array) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"time\" argument must be an instance of Array. Received an instance of Object",
                ));
            }
            let length = rt.array_length(*previous);
            if length != 2 {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"time\" is out of range. It must be 2. Received {length}"
                    ),
                ));
            }
            let prev_secs = match rt.object_get(*previous, "0") {
                Value::Number(n) if n.is_finite() => n.trunc() as i64,
                _ => 0,
            };
            let prev_nanos = match rt.object_get(*previous, "1") {
                Value::Number(n) if n.is_finite() => n.trunc() as i64,
                _ => 0,
            };
            secs -= prev_secs;
            nanos -= prev_nanos;
            if nanos < 0 {
                secs -= 1;
                nanos += 1_000_000_000;
            }
            if secs < 0 {
                secs = 0;
                nanos = 0;
            }
        }
        let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.obj_mut(arr)
            .set_own_internal("__process_hrtime__".into(), Value::Boolean(true));
        rt.object_set(arr, "0".into(), Value::Number(secs as f64));
        rt.object_set(arr, "1".into(), Value::Number(nanos as f64));
        Ok(Value::Object(arr))
    });

    if let rusty_js_runtime::Value::Object(hrtime_id) = rt.object_get(process, "hrtime") {
        let bigint_start = start;
        let bigint_fn: rusty_js_runtime::value::NativeFn = std::rc::Rc::new(move |rt, _args| {
            check_clock(rt, caps::ClockOp::HighResolution)?;
            let ns = bigint_start.elapsed().as_nanos() as i64;
            Ok(Value::BigInt(std::rc::Rc::new(
                rusty_js_runtime::bigint::JsBigInt::from_i64(ns),
            )))
        });
        let mut bigint_props = indexmap::IndexMap::new();
        rusty_js_runtime::value::install_function_meta_props(&mut bigint_props, "bigint", 0.0);
        let bigint_obj = rusty_js_runtime::value::Object {
            proto: None,
            extensible: true,
            properties: bigint_props,
            internal_kind: rusty_js_runtime::value::InternalKind::Function(Box::new(
                rusty_js_runtime::value::FunctionInternals {
                    name: "bigint".into(),
                    length: 0,
                    native: bigint_fn,
                    call_effect: rusty_js_runtime::value::NativeCallEffectDescriptor::Opaque,
                    is_constructor: true,
                    creation_realm: 0,
                    roots: Vec::new(),
                },
            )),
            ..Default::default()
        };
        let bigint_id = rt.alloc_object(bigint_obj);
        rt.object_set(hrtime_id, "bigint".into(), Value::Object(bigint_id));
    }

    register_method(rt, process, "binding", |rt, args| {

        if crate::permission::enabled() {
            let message = "Access to this API has been restricted.";
            if let Some(error) =
                rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
            {
                rt.object_set(
                    error,
                    "code".into(),
                    Value::String(Rc::new(JsString::from("ERR_ACCESS_DENIED"))),
                );
                return Err(RuntimeError::Thrown(Value::Object(error)));
            }
            return Err(RuntimeError::TypeError(message.into()));
        }

        let name = match args.first() {
            Some(v) => rusty_js_runtime::abstract_ops::to_string(v)
                .as_str()
                .to_string(),
            None => "undefined".to_string(),
        };
        emit_pending_deprecation_warning_once(
            rt,
            "__cruft_process_binding_dep0111",
            "process.binding() is deprecated. Please use public APIs instead.",
            "DEP0111",
        );
        if name == "constants" {
            return Ok(process_binding_constants(rt));
        }
        if name == "fs" {
            return Ok(process_binding_fs(rt));
        }

        if name == "util" {
            if let Value::Object(util) = rt.global_get("__cruft_util") {
                if let Value::Object(types) = rt.object_get(util, "types") {
                    let binding = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
                    for key in [
                        "isAnyArrayBuffer",
                        "isArrayBuffer",
                        "isArrayBufferView",
                        "isAsyncFunction",
                        "isDataView",
                        "isDate",
                        "isExternal",
                        "isMap",
                        "isMapIterator",
                        "isNativeError",
                        "isPromise",
                        "isRegExp",
                        "isSet",
                        "isSetIterator",
                        "isTypedArray",
                        "isUint8Array",
                    ] {
                        rt.object_set(binding, key.into(), rt.object_get(types, key));
                    }
                    return Ok(Value::Object(binding));
                }
            }
        }
        if name == "uv" {
            rt.engine_helpers
                .insert("__cruft_public_uv_binding".into(), Value::Boolean(true));
            return Ok(Value::Object(crate::node_stubs::make_uv_binding(rt)));
        }

        const KNOWN_BINDINGS: &[&str] = &[
            "natives",
            "buffer",
            "util",
            "config",
            "os",
            "tcp_wrap",
            "udp_wrap",
            "pipe_wrap",
            "process_wrap",
            "fs_event_wrap",
            "cares_wrap",
            "contextify",
            "icu",
            "inspector",
            "js_stream",
            "spawn_sync",
            "stream_wrap",
            "tls_wrap",
            "tty_wrap",
            "zlib",
        ];
        if KNOWN_BINDINGS.contains(&name.as_str()) {
            let o = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
            rt.obj_mut(o)
                .set_own_internal("__process_binding_unknown__".into(), Value::Boolean(true));
            return Ok(Value::Object(o));
        }
        let message = format!("No such module: {name}");
        let ctor = rt.global_get("Error");
        let err = rt
            .construct(
                ctor,
                vec![Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(message.clone()),
                ))],
            )
            .unwrap_or_else(|_| {
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
            });
        Err(RuntimeError::Thrown(err))
    });

    let report = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
    rt.object_set(report, "reportOnFatalError".into(), Value::Boolean(false));
    rt.object_set(report, "reportOnSignal".into(), Value::Boolean(false));
    rt.object_set(
        report,
        "reportOnUncaughtException".into(),
        Value::Boolean(false),
    );
    rt.object_set(
        report,
        "directory".into(),
        Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
            String::new(),
        ))),
    );

    rt.object_set(report, "compact".into(), Value::Boolean(false));
    rt.object_set(
        report,
        "filename".into(),
        Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
            String::new(),
        ))),
    );
    rt.object_set(
        report,
        "signal".into(),
        Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
            "SIGUSR2",
        ))),
    );
    register_method(rt, report, "writeReport", |rt, args| {
        let target = match args.first() {
            Some(Value::String(path)) => std::path::PathBuf::from(path.as_str()),
            _ => std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
        };
        crate::fs::check_fs(rt, caps::FsOp::Write(target))?;
        Ok(Value::String(std::rc::Rc::new(
            rusty_js_runtime::value::JsString::from(String::new()),
        )))
    });
    let report_node_version = node_version.clone();
    register_method(rt, report, "getReport", move |rt, _a| {
        let snapshot = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        rt.obj_mut(snapshot)
            .set_own_internal("__process_report_snapshot__".into(), Value::Boolean(true));

        let mkstr = |s: String| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)));
        let header = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        {
            let ptr = unsafe { libc::gnu_get_libc_version() };
            if !ptr.is_null() {
                let ver = unsafe { std::ffi::CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .into_owned();
                rt.object_set(header, "glibcVersionRuntime".into(), mkstr(ver));
            }
        }
        rt.object_set(header, "wordSize".into(), Value::Number(64.0));
        rt.object_set(
            header,
            "arch".into(),
            mkstr(
                if cfg!(target_arch = "x86_64") {
                    "x64"
                } else if cfg!(target_arch = "aarch64") {
                    "arm64"
                } else {
                    "unknown"
                }
                .to_string(),
            ),
        );
        rt.object_set(
            header,
            "platform".into(),
            mkstr(
                if cfg!(target_os = "linux") {
                    "linux"
                } else if cfg!(target_os = "macos") {
                    "darwin"
                } else if cfg!(windows) {
                    "win32"
                } else {
                    "unknown"
                }
                .to_string(),
            ),
        );
        rt.object_set(
            header,
            "nodejsVersion".into(),
            mkstr(format!("v{report_node_version}")),
        );
        rt.object_set(snapshot, "header".into(), Value::Object(header));

        let libuv = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.object_set(snapshot, "libuv".into(), Value::Object(libuv));
        Ok(Value::Object(snapshot))
    });
    rt.object_set(process, "report".into(), Value::Object(report));

    register_method(rt, process, "nextTick", move |rt, args| {
        rt.require_microtask_cap()?;
        if let Some(cb) = args.first().cloned() {
            if !rt.is_callable(&cb) {
                let message = "The \"callback\" argument must be of type function";
                if let Some(error) =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message)
                {
                    rt.object_set(
                        error,
                        "code".into(),
                        Value::String(Rc::new(JsString::from("ERR_INVALID_ARG_TYPE"))),
                    );
                    return Err(RuntimeError::Thrown(Value::Object(error)));
                }
                return Err(RuntimeError::TypeError(message.into()));
            }
            let rest: Vec<Value> = args.iter().skip(1).cloned().collect();

            let inherited_domain = rt.object_get(process, "domain");
            let cb = match inherited_domain.clone() {
                Value::Object(domain)
                    if matches!(
                        rt.object_get(domain, "__domain_handle__"),
                        Value::Boolean(true)
                    ) =>
                {
                    let bind = rt.object_get(domain, "bind");
                    if rt.is_callable(&bind) {
                        rt.call_function(bind, Value::Object(domain), vec![cb.clone()])
                            .unwrap_or(cb)
                    } else {
                        cb
                    }
                }
                _ => cb,
            };
            let has_domain_carrier = !matches!(inherited_domain, Value::Null | Value::Undefined);
            let resource = new_object(rt);
            let _ = crate::node_stubs::async_hooks_emit_init_for_global(
                rt,
                "TickObject",
                Value::Object(resource),
            )?;
            let mut roots = crate::timer::roots_for_callback(&cb, &rest);
            roots.push(resource);
            rt.enqueue_nexttick_rooted("process.nextTick", roots, move |rt| {

                let previous_domain = rt.object_get(process, "domain");
                if !has_domain_carrier {
                    rt.object_set(process, "domain".into(), Value::Undefined);
                }
                let result = crate::node_stubs::async_hooks_call_with_global_resource(
                    rt,
                    resource,
                    cb,
                    Value::Undefined,
                    rest,
                );
                if !has_domain_carrier {
                    rt.object_set(process, "domain".into(), previous_domain);
                }
                result.map(|_| ())
            });
        }
        Ok(Value::Undefined)
    });
    register_method(rt, process, "emit", |rt, args| {
        let Some(name) = args.first().and_then(proc_event_key) else {
            return Ok(Value::Boolean(false));
        };
        let rest: Vec<Value> = args.iter().skip(1).cloned().collect();
        Ok(Value::Boolean(emit_process_event_checked(rt, &name, rest)?))
    });
    register_method(rt, process, "once", |rt, args| {
        process_on_impl(rt, args, true, false)?;
        Ok(rt.current_this())
    });
    register_method(rt, process, "addListener", |rt, args| {
        process_on_impl(rt, args, false, false)?;
        Ok(rt.current_this())
    });
    register_method(rt, process, "prependListener", |rt, args| {
        process_on_impl(rt, args, false, true)?;
        Ok(rt.current_this())
    });
    register_method(rt, process, "prependOnceListener", |rt, args| {
        process_on_impl(rt, args, true, true)?;
        Ok(rt.current_this())
    });
    let remove_listener = |rt: &mut Runtime, args: &[Value]| {
        if let (Some(Value::String(name)), Some(cb)) = (args.first(), args.get(1)) {
            let process = match rt.current_this() {
                Value::Object(p) => p,
                _ => return,
            };
            proc_remove_listener(rt, process, name.as_str(), cb);
            if lifecycle_event(name.as_str()) {
                if let Some(Value::Object(host_process)) =
                    rt.engine_helpers.get("__cruft_host_process")
                {
                    if *host_process != process {
                        proc_remove_listener(rt, *host_process, name.as_str(), cb);
                    }
                }
            }
            reconcile_signal_disposition(rt, name.as_str());
        }
    };
    register_method(rt, process, "off", move |rt, args| {
        remove_listener(rt, args);
        Ok(rt.current_this())
    });
    register_method(rt, process, "removeListener", move |rt, args| {
        remove_listener(rt, args);
        Ok(rt.current_this())
    });
    register_method(rt, process, "removeAllListeners", |rt, args| {
        let process = match rt.current_this() {
            Value::Object(p) => p,
            _ => return Ok(rt.current_this()),
        };
        for sentinel in ["__proc_events", "__proc_once"] {
            match args.first() {
                Some(Value::String(name)) => {
                    if let Some(arr) = proc_event_array(rt, process, sentinel, name.as_str(), false)
                    {
                        rt.object_set(arr, "length".into(), Value::Number(0.0));
                    }
                }
                _ => {
                    let empty = new_object(rt);
                    rt.set_engine_sentinel(process, sentinel, Value::Object(empty));
                }
            }
        }
        match args.first() {
            Some(Value::String(name)) => reconcile_signal_disposition(rt, name.as_str()),
            _ => {
                let signals: Vec<String> = SIGNAL_LISTENERS.with(|listeners| {
                    listeners
                        .borrow()
                        .iter()
                        .map(|(_, _, name, _)| name.clone())
                        .collect()
                });
                for name in signals {
                    reconcile_signal_disposition(rt, &name);
                }
            }
        }
        Ok(rt.current_this())
    });
    register_method(rt, process, "listeners", |rt, args| {
        let out = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        if let (Value::Object(process), Some(Value::String(name))) =
            (rt.current_this(), args.first())
        {
            let mut all = proc_snapshot(rt, process, "__proc_events", name.as_str());
            all.extend(proc_snapshot(rt, process, "__proc_once", name.as_str()));
            for (i, v) in all.iter().enumerate() {
                rt.object_set(out, i.to_string(), v.clone());
            }
            rt.object_set(out, "length".into(), Value::Number(all.len() as f64));
        }
        Ok(Value::Object(out))
    });
    register_method(rt, process, "rawListeners", |rt, args| {
        let out = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        if let (Value::Object(process), Some(Value::String(name))) =
            (rt.current_this(), args.first())
        {
            let mut all = proc_snapshot(rt, process, "__proc_events", name.as_str());
            all.extend(proc_snapshot(rt, process, "__proc_once", name.as_str()));
            for (i, v) in all.iter().enumerate() {
                rt.object_set(out, i.to_string(), v.clone());
            }
            rt.object_set(out, "length".into(), Value::Number(all.len() as f64));
        }
        Ok(Value::Object(out))
    });
    register_method(rt, process, "listenerCount", |rt, args| {
        if let (Value::Object(process), Some(Value::String(name))) =
            (rt.current_this(), args.first())
        {
            return Ok(Value::Number(
                proc_listener_count(rt, process, name.as_str()) as f64,
            ));
        }
        Ok(Value::Number(0.0))
    });
    register_method(rt, process, "eventNames", |rt, _args| {
        let events = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.obj_mut(events)
            .set_own_internal("__process_event_names__".into(), Value::Boolean(true));
        if let Value::Object(process) = rt.current_this() {
            let names = proc_collect_event_names(rt, process);
            for (i, name) in names.iter().enumerate() {
                rt.object_set(
                    events,
                    i.to_string(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        name.clone(),
                    ))),
                );
            }
            rt.object_set(events, "length".into(), Value::Number(names.len() as f64));
        }
        Ok(Value::Object(events))
    });
    register_method(rt, process, "setMaxListeners", |rt, args| {
        let n = args
            .first()
            .map(rusty_js_runtime::abstract_ops::to_number)
            .unwrap_or(10.0);
        if !n.is_finite() || n < 0.0 {
            return Err(RuntimeError::RangeError(format!(
                "The value of \"setMaxListeners\" is out of range. It must be >= 0. Received {n}"
            )));
        }
        if let Value::Object(process) = rt.current_this() {
            rt.set_engine_sentinel(process, "__proc_max_listeners", Value::Number(n));
        }
        Ok(rt.current_this())
    });
    register_method(rt, process, "getMaxListeners", |rt, _args| {
        if let Value::Object(process) = rt.current_this() {
            if let Value::Number(n) = rt.object_get(process, "__proc_max_listeners") {
                return Ok(Value::Number(n));
            }
        }
        Ok(Value::Number(10.0))
    });

    process_install_phase!("lifecycle-event-methods");

    register_method(rt, process, "getBuiltinModule", |rt, args| {
        let name = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Number(number)) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"id\" argument must be of type string. Received type number ({number})"
                    ),
                ));
            }
            Some(Value::Undefined) | None => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"id\" argument must be of type string. Received undefined",
                ));
            }
            Some(Value::Null) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"id\" argument must be of type string. Received null",
                ));
            }
            Some(Value::Boolean(value)) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"id\" argument must be of type string. Received type boolean ({value})"
                    ),
                ));
            }
            Some(Value::Symbol(value)) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"id\" argument must be of type string. Received type symbol ({value})"
                    ),
                ));
            }
            Some(Value::BigInt(value)) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"id\" argument must be of type string. Received type bigint ({value}n)"
                    ),
                ));
            }
            Some(Value::Object(object)) => {
                let kind = if matches!(rt.obj(*object).internal_kind, InternalKind::Array) {
                    "Array"
                } else {
                    "Object"
                };
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"id\" argument must be of type string. Received an instance of {kind}"
                    ),
                ));
            }
        };
        if !crate::node_stubs::is_public_node_builtin(&name) {
            return Ok(Value::Undefined);
        }
        Ok(rt
            .cjs_require("node:process", &name)
            .unwrap_or(Value::Undefined))
    });

    register_method(rt, process, "execve", move |rt, args| {
        if matches!(
            rt.object_get(process, "__cruft_inprocess_worker"),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_WORKER_UNSUPPORTED_OPERATION",
                "process.execve() is not supported in workers",
            ));
        }
        if crate::permission::enabled() && !crate::permission::has("child", None) {
            let resource = args
                .first()
                .and_then(|value| match value {
                    Value::String(path) => Some(path.as_str().to_owned()),
                    _ => None,
                })
                .unwrap_or_default();
            let error = crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_ACCESS_DENIED",
                "Access to this API has been restricted.",
            );
            if let RuntimeError::Thrown(Value::Object(error_object)) = &error {
                rt.object_set(
                    *error_object,
                    "permission".into(),
                    Value::String(Rc::new(JsString::from("ChildProcess"))),
                );
                rt.object_set(
                    *error_object,
                    "resource".into(),
                    Value::String(Rc::new(JsString::from(resource))),
                );
            }
            return Err(error);
        }
        let received = |value: &Value| match value {
            Value::Number(number) => format!("type number ({number})"),
            Value::String(value) => format!("type string ({:?})", value.as_str()),
            Value::Undefined => "undefined".to_string(),
            Value::Null => "null".to_string(),
            Value::Boolean(value) => format!("type boolean ({value})"),
            Value::BigInt(value) => format!("type bigint ({value}n)"),
            Value::Symbol(value) => format!("type symbol ({value})"),
            Value::Object(_) => "an instance of Object".to_string(),
        };
        let exec_path = match args.first() {
            Some(Value::String(path)) => path.as_str().to_string(),
            Some(value) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"execPath\" argument must be of type string. Received {}",
                        received(value),
                    ),
                ));
            }
            None => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"execPath\" argument must be of type string. Received undefined",
                ));
            }
        };
        let args_id = match args.get(1) {
            Some(Value::Object(id)) if matches!(rt.obj(*id).internal_kind, InternalKind::Array) => {
                *id
            }
            Some(value) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"args\" argument must be an instance of Array. Received {}",
                        received(value),
                    ),
                ));
            }
            None => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"args\" argument must be an instance of Array. Received undefined",
                ));
            }
        };
        let env_id = match args.get(2) {
            Some(Value::Object(id)) => Some(*id),
            Some(value) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"env\" argument must be of type object. Received {}",
                        received(value),
                    ),
                ));
            }
            None => None,
        };
        let invalid_value = |rt: &mut Runtime, message: String| {
            crate::node_stubs::node_code_error(rt, "TypeError", "ERR_INVALID_ARG_VALUE", &message)
        };
        if exec_path.contains('\0') {
            return Err(invalid_value(
                rt,
                "The argument 'execPath' must be a string without null bytes.".into(),
            ));
        }
        let mut argv = Vec::new();
        for index in 0..rt.array_length(args_id) {
            let value = rt.object_get(args_id, &index.to_string());
            let Value::String(value) = value else {
                return Err(invalid_value(
                    rt,
                    format!("The argument 'args[{index}]' must be a string without null bytes. Received {}", received(&value)),
                ));
            };
            if value.as_str().contains('\0') {
                return Err(invalid_value(
                    rt,
                    format!("The argument 'args[{index}]' must be a string without null bytes. Received {:?}", value.as_str()),
                ));
            }
            argv.push(value.as_str().to_string());
        }
        let mut env = Vec::new();
        if let Some(env_id) = env_id {
            let names = match rt.own_property_names_via(&Value::Object(env_id))? {
                Value::Object(names) => names,
                _ => unreachable!("own property names are an array"),
            };
            for index in 0..rt.array_length(names) {
                let Value::String(name) = rt.object_get(names, &index.to_string()) else {
                    continue;
                };

                if name.as_str() == "__process_env__" {
                    continue;
                }
                let value = rt.object_get(env_id, name.as_str());
                let Value::String(value) = value else {
                    return Err(invalid_value(
                        rt,
                        "The argument 'env' must be an object with string keys and values without null bytes.".into(),
                    ));
                };
                if name.as_str().contains('\0') || value.as_str().contains('\0') {
                    return Err(invalid_value(
                        rt,
                        "The argument 'env' must be an object with string keys and values without null bytes.".into(),
                    ));
                }
                env.push(format!("{}={}", name.as_str(), value.as_str()));
            }
        } else {
            env.extend(std::env::vars().map(|(name, value)| format!("{name}={value}")));
        }
        #[cfg(unix)]
        {
            let path = CString::new(exec_path.clone()).expect("validated exec path");
            let argv = argv
                .iter()
                .map(|value| CString::new(value.as_str()).expect("validated argv"))
                .collect::<Vec<_>>();
            let env = env
                .iter()
                .map(|value| CString::new(value.as_str()).expect("validated environment"))
                .collect::<Vec<_>>();
            let mut argv_ptrs = argv.iter().map(|value| value.as_ptr()).collect::<Vec<_>>();
            argv_ptrs.push(std::ptr::null());
            let mut env_ptrs = env.iter().map(|value| value.as_ptr()).collect::<Vec<_>>();
            env_ptrs.push(std::ptr::null());
            unsafe { libc::execve(path.as_ptr(), argv_ptrs.as_ptr(), env_ptrs.as_ptr()) };
            let error = std::io::Error::last_os_error();
            let errno = error.raw_os_error().unwrap_or(libc::EIO);
            let thrown = crate::node_stubs::node_code_error(
                rt,
                "Error",
                match errno {
                    libc::ENOENT => "ENOENT",
                    libc::EACCES => "EACCES",
                    _ => "UNKNOWN",
                },
                &format!("execve {}", exec_path),
            );
            if let RuntimeError::Thrown(Value::Object(error_object)) = &thrown {
                rt.object_set(*error_object, "errno".into(), Value::Number(errno as f64));
                rt.object_set(
                    *error_object,
                    "syscall".into(),
                    Value::String(Rc::new(JsString::from("execve"))),
                );
                rt.object_set(
                    *error_object,
                    "path".into(),
                    Value::String(Rc::new(JsString::from(exec_path))),
                );
            }
            Err(thrown)
        }
        #[cfg(not(unix))]
        {
            Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_FEATURE_UNAVAILABLE_ON_PLATFORM",
                "process.execve is not available on this platform",
            ))
        }
    });

    process_install_phase!("module-exec-native-methods");
    register_method(rt, process, "_getActiveHandles", |rt, _args| {
        let handles = rt.alloc_object(Object::new_array());
        let mut active = crate::net::active_handle_objects(rt);
        active.extend(crate::fs::active_handle_objects(rt));
        let active_len = active.len();
        for (index, handle) in active.into_iter().enumerate() {
            rt.object_set(handles, index.to_string(), Value::Object(handle));
        }
        rt.object_set(handles, "length".into(), Value::Number(active_len as f64));
        Ok(Value::Object(handles))
    });

    register_method(rt, process, "_getActiveRequests", |rt, _args| {
        let requests = rt.alloc_object(Object::new_array());
        let active = crate::fs::active_request_objects(rt);
        for (index, request) in active.iter().enumerate() {
            rt.object_set(requests, index.to_string(), Value::Object(*request));
        }
        rt.object_set(
            requests,
            "length".into(),
            Value::Number(active.len() as f64),
        );
        Ok(Value::Object(requests))
    });

    for f in [
        "_debugEnd",
        "_debugProcess",
        "_fatalException",
        "_rawDebug",
        "_startProfilerIdleNotifier",
        "_stopProfilerIdleNotifier",
        "_tickCallback",
        "addUncaughtExceptionCaptureCallback",
        "openStdin",
    ] {
        register_method(rt, process, f, |_rt, _a| Ok(Value::Undefined));
    }
    register_method(rt, process, "_linkedBinding", |rt, args| {
        let resource = args
            .first()
            .and_then(|value| match value {
                Value::String(name) => Some(name.as_str().to_owned()),
                _ => None,
            })
            .unwrap_or_default();
        if crate::permission::enabled() && !crate::permission::has("addon", None) {
            let error = crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_ACCESS_DENIED",
                "Access to this API has been restricted.",
            );
            if let RuntimeError::Thrown(Value::Object(error_object)) = &error {
                rt.object_set(
                    *error_object,
                    "permission".into(),
                    Value::String(Rc::new(JsString::from("Addon"))),
                );
                rt.object_set(
                    *error_object,
                    "resource".into(),
                    Value::String(Rc::new(JsString::from(resource))),
                );
            }
            return Err(error);
        }
        Ok(Value::Undefined)
    });

    register_method(rt, process, "dlopen", |rt, args| {
        let path = match args.get(1) {
            Some(Value::String(path)) => path.as_str().to_string(),
            Some(value) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"filename\" argument must be of type string. Received {}",
                        match value {
                            Value::Undefined => "undefined".to_string(),
                            Value::Null => "null".to_string(),
                            Value::Boolean(value) => format!("type boolean ({value})"),
                            Value::Number(value) => format!("type number ({value})"),
                            Value::String(value) => format!("type string ('{}')", value.as_str()),
                            Value::Object(_) => "an instance of Object".to_string(),
                            _ => "an invalid value".to_string(),
                        }
                    ),
                ));
            }
            None => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"filename\" argument must be of type string. Received undefined",
                ));
            }
        };

        if crate::permission::enabled() && !crate::permission::has("addon", None) {
            if std::env::var_os("CRUFT_NODE_PERMISSION_AUDIT").is_some() {
                publish_permission_model_event(rt, "node:permission-model:addon", "Addon", false);
            } else {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_DLOPEN_DISABLED",
                    "Cannot load native addon because loading addons is not allowed by the permission model",
                ));
            }
        }
        Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_DLOPEN_FAILED",
            &format!("dlopen({path}): native addon loading is not available in Cruft"),
        ))
    });
    #[cfg(unix)]
    fn credential_error(rt: &mut Runtime, code: &str, message: String) -> RuntimeError {
        match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message) {
            Some(id) => {
                rt.object_set(
                    id,
                    "code".into(),
                    Value::String(Rc::new(JsString::from(code))),
                );
                RuntimeError::Thrown(Value::Object(id))
            }
            None => RuntimeError::TypeError(message),
        }
    }
    #[cfg(unix)]
    fn credential_id(
        rt: &mut Runtime,
        value: Option<&Value>,
        user: bool,
        argument: &str,
    ) -> Result<u32, RuntimeError> {
        match value {
            Some(Value::Number(id)) if id.is_finite() && *id >= 0.0 && id.fract() == 0.0 => {
                Ok(*id as u32)
            }
            Some(Value::String(name)) => {
                let raw = name.as_str();
                let c_name = CString::new(raw).map_err(|_| {
                    credential_error(
                        rt,
                        "ERR_UNKNOWN_CREDENTIAL",
                        format!(
                            "{} identifier does not exist: {raw}",
                            if user { "User" } else { "Group" }
                        ),
                    )
                })?;
                let id = unsafe {
                    if user {
                        libc::getpwnam(c_name.as_ptr())
                            .as_ref()
                            .map(|entry| entry.pw_uid as u32)
                    } else {
                        libc::getgrnam(c_name.as_ptr())
                            .as_ref()
                            .map(|entry| entry.gr_gid as u32)
                    }
                };
                id.ok_or_else(|| {
                    credential_error(
                        rt,
                        "ERR_UNKNOWN_CREDENTIAL",
                        format!(
                            "{} identifier does not exist: {raw}",
                            if user { "User" } else { "Group" }
                        ),
                    )
                })
            }
            invalid => {
                let suffix = match invalid {
                    None | Some(Value::Undefined) => "Received undefined".to_string(),
                    Some(Value::Null) => "Received null".to_string(),
                    Some(Value::Boolean(value)) => format!("Received type boolean ({value})"),
                    Some(value @ Value::Object(_)) if rt.is_callable(value) => {
                        let name = match value {
                            Value::Object(id) => match rt.object_get(*id, "name") {
                                Value::String(name) => name.as_str().to_string(),
                                _ => String::new(),
                            },
                            _ => String::new(),
                        };
                        format!("Received function {name}")
                    }
                    Some(Value::Object(id)) => {
                        let name = match rt.object_get(*id, "constructor") {
                            Value::Object(ctor) => match rt.object_get(ctor, "name") {
                                Value::String(name) if !name.as_str().is_empty() => {
                                    name.as_str().to_string()
                                }
                                _ => "Object".to_string(),
                            },
                            _ => "Object".to_string(),
                        };
                        format!("Received an instance of {name}")
                    }
                    _ => "Received invalid value".to_string(),
                };
                Err(crate::node_stubs::node_code_error(
                    rt, "TypeError", "ERR_INVALID_ARG_TYPE",
                    &format!("The \"{argument}\" argument must be one of type number or string. {suffix}"),
                ))
            }
        }
    }
    #[cfg(unix)]
    for (name, user, effective) in [
        ("setuid", true, false),
        ("seteuid", true, true),
        ("setgid", false, false),
        ("setegid", false, true),
    ] {
        register_method(rt, process, name, move |rt, args| {
            let id = credential_id(rt, args.first(), user, "id")?;
            let rc = unsafe {
                match (user, effective) {
                    (true, false) => libc::setuid(id),
                    (true, true) => libc::seteuid(id),
                    (false, false) => libc::setgid(id),
                    (false, true) => libc::setegid(id),
                }
            };
            if rc != 0 {
                let message = format!("EPERM, operation not permitted");
                return Err(credential_error(rt, "EPERM", message));
            }
            Ok(Value::Undefined)
        });
    }
    #[cfg(unix)]
    register_method(rt, process, "initgroups", |rt, args| {
        let user = credential_id(rt, args.first(), true, "user")?;
        let group = credential_id(rt, args.get(1), false, "extraGroup")?;
        let entry = unsafe { libc::getpwuid(user).as_ref().map(|entry| entry.pw_name) }
            .ok_or_else(|| {
                credential_error(
                    rt,
                    "ERR_UNKNOWN_CREDENTIAL",
                    format!("User identifier does not exist: {user}"),
                )
            })?;

        #[cfg(target_os = "macos")]
        let base_group = group as libc::c_int;
        #[cfg(not(target_os = "macos"))]
        let base_group = group as libc::gid_t;
        if unsafe { libc::initgroups(entry, base_group) } != 0 {
            return Err(credential_error(
                rt,
                "EPERM",
                "EPERM, operation not permitted".to_string(),
            ));
        }
        Ok(Value::Undefined)
    });
    #[cfg(unix)]
    register_method(rt, process, "setgroups", |rt, args| {
        let groups = match args.first() {
            Some(Value::Object(id)) if matches!(rt.obj(*id).internal_kind, InternalKind::Array) => {
                *id
            }
            Some(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"groups\" argument must be an instance of Array. Received an instance of Object",
                ));
            }
            None | Some(Value::Undefined) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"groups\" argument must be an instance of Array. Received undefined",
                ));
            }
        };
        let length = rt.array_length(groups);
        let mut resolved = Vec::with_capacity(length);
        for index in 0..length {
            let value = rt.object_get(groups, &index.to_string());
            if matches!(value, Value::Number(number) if !number.is_finite() || number < 0.0 || number.fract() != 0.0)
            {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"groups[{index}]\" is out of range. It must be >= 0. Received {}",
                        match value { Value::Number(number) => number.to_string(), _ => String::new() }
                    ),
                ));
            }
            resolved.push(
                credential_id(rt, Some(&value), false, &format!("groups[{index}]"))? as libc::gid_t,
            );
        }
        #[cfg(target_os = "macos")]
        let rc = unsafe { libc::setgroups(resolved.len() as libc::c_int, resolved.as_ptr()) };
        #[cfg(not(target_os = "macos"))]
        let rc = unsafe { libc::setgroups(resolved.len(), resolved.as_ptr()) };
        if rc != 0 {
            return Err(credential_error(
                rt,
                "EPERM",
                "EPERM, operation not permitted".to_string(),
            ));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, process, "setSourceMapsEnabled", |rt, args| {
        let enabled = match args.first() {
            Some(Value::Boolean(enabled)) => *enabled,
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"enabled\" argument must be of type boolean.",
                ));
            }
        };
        let process = rt.global_get("process");
        if let Value::Object(id) = process {
            rt.object_set(id, "sourceMapsEnabled".into(), Value::Boolean(enabled));

            rt.object_set(
                id,
                "__cruft_source_maps_node_modules".into(),
                Value::Boolean(enabled),
            );
            rt.object_set(
                id,
                "__cruft_source_maps_generated_code".into(),
                Value::Boolean(enabled),
            );
        }
        Ok(Value::Undefined)
    });

    register_method(rt, process, "getgid", |_rt, _a| {
        #[cfg(unix)]
        {
            Ok(Value::Number(unsafe { libc::getgid() } as f64))
        }
        #[cfg(not(unix))]
        {
            Ok(Value::Number(0.0))
        }
    });
    register_method(rt, process, "getegid", |_rt, _a| {
        #[cfg(unix)]
        {
            Ok(Value::Number(unsafe { libc::getegid() } as f64))
        }
        #[cfg(not(unix))]
        {
            Ok(Value::Number(0.0))
        }
    });
    register_method(rt, process, "getgroups", |rt, _a| {
        let groups = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.obj_mut(groups)
            .set_own_internal("__process_groups__".into(), Value::Boolean(true));
        #[cfg(unix)]
        {
            let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
            if count > 0 {
                let mut gids = vec![0 as libc::gid_t; count as usize];
                let actual = unsafe { libc::getgroups(count, gids.as_mut_ptr()) };
                if actual > 0 {
                    for (index, gid) in gids.into_iter().take(actual as usize).enumerate() {
                        rt.object_set(groups, index.to_string(), Value::Number(gid as f64));
                    }
                }
            }
        }
        Ok(Value::Object(groups))
    });
    register_method(rt, process, "getActiveResourcesInfo", |rt, _a| {
        let resources = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.obj_mut(resources)
            .set_own_internal("__process_active_resources__".into(), Value::Boolean(true));
        let mut active = crate::timer::active_resource_types(rt);
        active.extend(crate::net::active_resource_types(rt));
        for (index, kind) in active.iter().enumerate() {
            rt.object_set(
                resources,
                index.to_string(),
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                    *kind,
                ))),
            );
        }
        rt.object_set(
            resources,
            "length".into(),
            Value::Number(active.len() as f64),
        );
        Ok(Value::Object(resources))
    });
    register_method(rt, process, "resourceUsage", |rt, _a| {
        let obj = new_object(rt);
        rt.obj_mut(obj)
            .set_own_internal("__process_resource_usage__".into(), Value::Boolean(true));
        for field in [
            "userCPUTime",
            "systemCPUTime",
            "maxRSS",
            "sharedMemorySize",
            "unsharedDataSize",
            "unsharedStackSize",
            "minorPageFault",
            "majorPageFault",
            "swappedOut",
            "fsRead",
            "fsWrite",
            "ipcSent",
            "ipcReceived",
            "signalsCount",
            "voluntaryContextSwitches",
            "involuntaryContextSwitches",
        ] {
            rt.object_set(obj, field.into(), Value::Number(0.0));
        }
        #[cfg(unix)]
        {
            let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
            if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } == 0 {
                rt.object_set(
                    obj,
                    "userCPUTime".into(),
                    Value::Number(timeval_to_microseconds(usage.ru_utime)),
                );
                rt.object_set(
                    obj,
                    "systemCPUTime".into(),
                    Value::Number(timeval_to_microseconds(usage.ru_stime)),
                );
                rt.object_set(
                    obj,
                    "maxRSS".into(),
                    Value::Number(resource_usage_max_rss_kib(&usage)),
                );
                rt.object_set(
                    obj,
                    "sharedMemorySize".into(),
                    Value::Number(usage.ru_ixrss as f64),
                );
                rt.object_set(
                    obj,
                    "unsharedDataSize".into(),
                    Value::Number(usage.ru_idrss as f64),
                );
                rt.object_set(
                    obj,
                    "unsharedStackSize".into(),
                    Value::Number(usage.ru_isrss as f64),
                );
                rt.object_set(
                    obj,
                    "minorPageFault".into(),
                    Value::Number(usage.ru_minflt as f64),
                );
                rt.object_set(
                    obj,
                    "majorPageFault".into(),
                    Value::Number(usage.ru_majflt as f64),
                );
                rt.object_set(
                    obj,
                    "swappedOut".into(),
                    Value::Number(usage.ru_nswap as f64),
                );
                rt.object_set(obj, "fsRead".into(), Value::Number(usage.ru_inblock as f64));
                rt.object_set(
                    obj,
                    "fsWrite".into(),
                    Value::Number(usage.ru_oublock as f64),
                );
                rt.object_set(obj, "ipcSent".into(), Value::Number(usage.ru_msgsnd as f64));
                rt.object_set(
                    obj,
                    "ipcReceived".into(),
                    Value::Number(usage.ru_msgrcv as f64),
                );
                rt.object_set(
                    obj,
                    "signalsCount".into(),
                    Value::Number(usage.ru_nsignals as f64),
                );
                rt.object_set(
                    obj,
                    "voluntaryContextSwitches".into(),
                    Value::Number(usage.ru_nvcsw as f64),
                );
                rt.object_set(
                    obj,
                    "involuntaryContextSwitches".into(),
                    Value::Number(usage.ru_nivcsw as f64),
                );
            }
        }
        Ok(Value::Object(obj))
    });
    register_method(rt, process, "threadCpuUsage", |rt, args| {
        let obj = new_object(rt);
        rt.obj_mut(obj)
            .set_own_internal("__process_thread_cpu_usage__".into(), Value::Boolean(true));
        let (mut user, mut system) = thread_cpu_usage_microseconds();
        if let Some((prev_user, prev_system)) = previous_cpu_usage_arg(rt, args)? {
            user -= prev_user;
            system -= prev_system;
        }
        rt.object_set(obj, "user".into(), Value::Number(user));
        rt.object_set(obj, "system".into(), Value::Number(system));
        Ok(Value::Object(obj))
    });
    for (method, protocol) in [("ref", "nodejs.ref"), ("unref", "nodejs.unref")] {
        register_method(rt, process, method, move |rt, args| {
            let target = args.first().cloned().unwrap_or(Value::Undefined);
            let Value::Object(target) = target else {
                return Ok(Value::Undefined);
            };
            let symbol = rt.symbol_for_via(&[Value::String(Rc::new(JsString::from(protocol)))])?;
            let protocol_method = match symbol {
                Value::Symbol(symbol) => rt.object_get_pk(target, &PropertyKey::Symbol(symbol)),
                _ => Value::Undefined,
            };
            let fallback = rt.object_get(target, method);
            let callback = if rt.is_callable(&protocol_method) {
                protocol_method
            } else {
                fallback
            };
            if rt.is_callable(&callback) {
                rt.call_function(callback, Value::Object(target), vec![])?;
            }
            Ok(Value::Undefined)
        });
    }
    process_install_phase!("resource-posix-methods");

    rt.object_set(process, "_eventsCount".into(), Value::Number(0.0));
    rt.object_set(process, "debugPort".into(), Value::Number(9229.0));
    rt.object_set(process, "_exiting".into(), Value::Boolean(false));
    let source_maps_enabled = std::env::var_os("CRUFT_ENABLE_SOURCE_MAPS").is_some();
    rt.object_set(
        process,
        "sourceMapsEnabled".into(),
        Value::Boolean(source_maps_enabled),
    );
    rt.object_set(
        process,
        "__cruft_source_maps_node_modules".into(),
        Value::Boolean(source_maps_enabled),
    );
    rt.object_set(
        process,
        "__cruft_source_maps_generated_code".into(),
        Value::Boolean(source_maps_enabled),
    );
    rt.object_set(process, "_maxListeners".into(), Value::Undefined);
    let exit_code = Rc::new(RefCell::new(Value::Undefined));
    let exit_code_get = {
        let exit_code = Rc::clone(&exit_code);
        native_function(rt, "get exitCode", move |_rt, _args| {
            Ok(exit_code.borrow().clone())
        })
    };
    let exit_code_set = {
        let exit_code = Rc::clone(&exit_code);
        native_function(rt, "set exitCode", move |rt, args| {
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            *exit_code.borrow_mut() = normalize_exit_code(rt, value).map(|code| {
                code.map(|code| Value::Number(code as f64))
                    .unwrap_or(Value::Undefined)
            })?;
            Ok(Value::Undefined)
        })
    };
    rt.obj_mut(process).insert_str(
        "exitCode",
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: true,
            configurable: false,
            getter: Some(exit_code_get),
            setter: Some(exit_code_set),
        },
    );
    rt.object_set(process, "domain".into(), Value::Null);
    let events = new_object(rt);
    rt.obj_mut(events)
        .set_own_internal("__process_events__".into(), Value::Boolean(true));
    rt.object_set(process, "_events".into(), Value::Object(events));
    let finalization = new_object(rt);
    rt.obj_mut(finalization)
        .set_own_internal("__process_finalization__".into(), Value::Boolean(true));
    let finalization_records = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.set_engine_sentinel(
        finalization,
        "__cruft_process_finalization_records",
        Value::Object(finalization_records),
    );
    for (method, before_exit) in [("register", false), ("registerBeforeExit", true)] {
        register_method(rt, finalization, method, move |rt, args| {
            let target = args.first().cloned().unwrap_or(Value::Undefined);
            if !matches!(target, Value::Object(_)) {
                return Err(RuntimeError::TypeError(
                    "The \"ref\" argument must be of type object".into(),
                ));
            }
            let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !rt.is_callable(&callback) {
                return Err(RuntimeError::TypeError(
                    "The \"callback\" argument must be of type function".into(),
                ));
            }

            let weak_ref = new_object(rt);
            rt.obj_mut(weak_ref)
                .set_own_internal("__weakref_target".into(), target);
            rt.register_weak_ref_object(weak_ref);
            let record = new_object(rt);
            rt.object_set(record, "weakRef".into(), Value::Object(weak_ref));
            rt.object_set(record, "callback".into(), callback);
            rt.object_set(record, "beforeExit".into(), Value::Boolean(before_exit));
            rt.object_set(record, "active".into(), Value::Boolean(true));
            let records = match rt.current_this() {
                Value::Object(receiver) => {
                    match rt.object_get(receiver, "__cruft_process_finalization_records") {
                        Value::Object(records) => records,
                        _ => {
                            return Err(RuntimeError::TypeError(
                                "invalid process.finalization receiver".into(),
                            ))
                        }
                    }
                }
                _ => {
                    return Err(RuntimeError::TypeError(
                        "invalid process.finalization receiver".into(),
                    ))
                }
            };
            let len = rt.array_length(records);
            rt.object_set(records, len.to_string(), Value::Object(record));
            rt.object_set(records, "length".into(), Value::Number((len + 1) as f64));
            Ok(Value::Undefined)
        });
    }
    register_method(rt, finalization, "unregister", |rt, args| {
        let target = args.first().cloned().unwrap_or(Value::Undefined);
        if !matches!(target, Value::Object(_)) {
            return Err(RuntimeError::TypeError(
                "The \"ref\" argument must be of type object".into(),
            ));
        }
        let records = match rt.current_this() {
            Value::Object(receiver) => {
                match rt.object_get(receiver, "__cruft_process_finalization_records") {
                    Value::Object(records) => records,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "invalid process.finalization receiver".into(),
                        ))
                    }
                }
            }
            _ => {
                return Err(RuntimeError::TypeError(
                    "invalid process.finalization receiver".into(),
                ))
            }
        };
        for index in 0..rt.array_length(records) {
            let Value::Object(record) = rt.object_get(records, &index.to_string()) else {
                continue;
            };
            let Value::Object(weak_ref) = rt.object_get(record, "weakRef") else {
                continue;
            };
            if rusty_js_runtime::abstract_ops::same_value(
                &rt.object_get(weak_ref, "__weakref_target"),
                &target,
            ) {
                rt.object_set(record, "active".into(), Value::Boolean(false));
            }
        }
        Ok(Value::Undefined)
    });
    rt.object_set(process, "finalization".into(), Value::Object(finalization));
    process_install_phase!("data-finalization");

    let config = new_object(rt);
    rt.obj_mut(config)
        .set_own_internal("__process_config__".into(), Value::Boolean(true));

    let target_defaults = new_object(rt);
    for arr_field in ["cflags", "defines", "include_dirs", "libraries"] {
        let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
        rt.object_set(target_defaults, arr_field.into(), Value::Object(arr));
    }
    rt.object_set(
        target_defaults,
        "default_configuration".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "Release".to_string(),
        ))),
    );
    rt.object_set(
        config,
        "target_defaults".into(),
        Value::Object(target_defaults),
    );

    let variables = new_object(rt);
    let vstr = |rt: &mut Runtime, obj, key: &str, val: &str| {
        rt.object_set(
            obj,
            key.into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                val.to_string(),
            ))),
        );
    };
    let node_arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "unknown"
    };
    vstr(rt, variables, "host_arch", node_arch);
    vstr(rt, variables, "target_arch", node_arch);
    vstr(rt, variables, "node_byteorder", "little");
    vstr(rt, variables, "napi_build_version", DEFAULT_NAPI_VERSION);
    vstr(rt, variables, "arm_version", "");
    vstr(
        rt,
        variables,
        "arm_fpu",
        if cfg!(target_arch = "aarch64") {
            "neon"
        } else {
            ""
        },
    );
    rt.object_set(
        variables,
        "v8_enable_i18n_support".into(),

        Value::Number(1.0),
    );
    rt.object_set(
        variables,
        "node_module_version".into(),
        Value::Number(DEFAULT_NODE_MODULE_VERSION),
    );
    rt.object_set(variables, "node_use_openssl".into(), Value::Boolean(true));
    rt.object_set(variables, "node_shared".into(), Value::Boolean(false));

    let shareable_builtins = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.object_set(
        variables,
        "node_builtin_shareable_builtins".into(),
        Value::Object(shareable_builtins),
    );
    rt.object_set(variables, "node_use_amaro".into(), Value::Boolean(false));
    rt.object_set(variables, "node_use_lief".into(), Value::Boolean(false));

    rt.set_own_frozen_property(config, "variables".into(), Value::Object(variables));
    set_constant(rt, process, "config", Value::Object(config));
    let preload_modules = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.obj_mut(preload_modules)
        .set_own_internal("__process_preload_modules__".into(), Value::Boolean(true));
    rt.object_set(
        process,
        "_preload_modules".into(),
        Value::Object(preload_modules),
    );
    let module_load_list = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    rt.obj_mut(module_load_list)
        .set_own_internal("__process_module_load_list__".into(), Value::Boolean(true));
    install_bootstrap_module_load_list(rt, module_load_list);
    rt.object_set(
        process,
        "moduleLoadList".into(),
        Value::Object(module_load_list),
    );

    for m in [
        "addListener",
        "emit",
        "eventNames",
        "getMaxListeners",
        "listenerCount",
        "listeners",
        "off",
        "on",
        "once",
        "prependListener",
        "prependOnceListener",
        "rawListeners",
        "removeAllListeners",
        "removeListener",
        "setMaxListeners",
    ] {
        let v = rt.object_get(process, m);
        if rt.is_callable(&v) {
            rt.set_engine_sentinel(process, m, v);
        }
    }

    rt.define_global_property("__cruft_node_process", Value::Object(process));
    install_global_setter_projection(rt, "process", Value::Object(process));
    process_install_phase!("methods-config-projection");
}

pub fn canonical_process(rt: &Runtime) -> Value {
    rt.engine_helpers
        .get("__cruft_host_process")
        .cloned()
        .unwrap_or_else(|| rt.global_get("process"))
}

pub(crate) fn install_global_setter_projection(rt: &mut Runtime, name: &str, value: Value) {
    let global = rt.global_object.expect("global object");
    let slot = format!("__cruft_global_projection_{name}");
    rt.set_engine_sentinel(global, &slot, value.clone());

    let getter_slot = slot.clone();
    let getter = make_callable_rooted(
        rt,
        &format!("get {name}"),
        vec![global],
        move |rt, _args| Ok(rt.object_get(global, &getter_slot)),
    );
    let setter = make_callable_rooted(rt, &format!("set {name}"), vec![global], move |rt, args| {
        rt.set_engine_sentinel(
            global,
            &slot,
            args.first().cloned().unwrap_or(Value::Undefined),
        );
        Ok(Value::Undefined)
    });
    rt.retain_host_roots(
        format!("global-projection:{name}"),
        vec![value.clone(), Value::Object(getter), Value::Object(setter)],
    );
    rt.obj_mut(global).insert_str(
        name,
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

pub fn install_stdio_event_emitters(rt: &mut Runtime, process: ObjectRef) {
    for name in ["stdout", "stderr"] {
        if let Value::Object(stream) = rt.object_get(process, name) {
            crate::net::install_emitter_methods_own(rt, stream);
        }
    }
}

pub fn replace_closed_stdio_stream(rt: &mut Runtime, fd: i32) {
    let (name, ctor_name) = match fd {
        0 => ("stdin", "Readable"),
        1 => ("stdout", "Writable"),
        2 => ("stderr", "Writable"),
        _ => return,
    };
    rt.materialize_lazy_global("stream");
    let stream_ready = matches!(
        rt.global_get("stream"),
        Value::Object(stream) if rt.is_callable(&rt.object_get(stream, "Readable"))
    );
    if !stream_ready {

        crate::stream::install(rt);
        crate::stream::wire_event_emitter_alias(rt);
        crate::stream::install_iterator_helpers(rt);
    }
    let Value::Object(stream) = rt.global_get("stream") else {
        return;
    };
    let ctor = rt.object_get(stream, ctor_name);
    let Ok(Value::Object(dummy)) = rt.construct(ctor, Vec::new()) else {
        return;
    };
    rt.object_set(dummy, "fd".into(), Value::Number(fd as f64));
    let Value::Object(process) = rt.global_get_binding("process") else {
        return;
    };
    rt.object_set(process, name.into(), Value::Object(dummy));
}

pub fn wire_event_emitter_prototype(rt: &mut Runtime, process: ObjectRef) {
    let process_proto = match rt.object_get(process, "constructor") {
        Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
            Value::Object(proto) => proto,
            _ => return,
        },
        _ => return,
    };

    let events = crate::events::node_namespace(rt);
    let event_emitter_proto = match events {
        Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
            Value::Object(proto) => proto,
            _ => return,
        },
        _ => return,
    };
    rt.set_object_prototype_internal(process_proto, Some(event_emitter_proto));
}

pub fn install_canonical(rt: &mut Runtime) {

    let ns = match rt.global_get("__cruft_process") {
        Value::Object(existing) => existing,
        _ => new_object(rt),
    };
    let src = match canonical_process(rt) {
        Value::Object(id) => id,
        _ => {
            rt.define_global_property("__cruft_process", Value::Object(ns));
            return;
        }
    };

    for name in [
        "argv",
        "argv0",
        "env",
        "cwd",
        "exit",
        "pid",
        "platform",
        "arch",
        "version",
        "versions",
        "nextTick",
        "hrtime",
        "memoryUsage",
        "uptime",
        "title",
    ] {
        let v = rt.object_get(src, name);
        if !matches!(v, Value::Undefined) {
            rt.object_set(ns, name.into(), v);
        }
    }
    rt.object_set(ns, "default".into(), Value::Object(ns));
    rt.define_global_property("__cruft_process", Value::Object(ns));
}

pub(crate) const ALLOWED_NODE_ENVIRONMENT_FLAGS: &[&str] = &[
    "--node-memory-debug",
    "--perf-basic-prof",
    "--heap-prof-interval",
    "--perf-prof-unwinding-info",
    "--watch-path",
    "--experimental-eventsource",
    "--no-experimental-eventsource",
    "--max-heap-size",
    "--permission-audit",
    "--no-permission-audit",
    "--experimental-shadow-realm",
    "--no-experimental-shadow-realm",
    "--tls-cipher-list",
    "--report-uncaught-exception",
    "--no-report-uncaught-exception",
    "--warnings",
    "--no-warnings",
    "--allow-ffi",
    "--no-allow-ffi",
    "--frozen-intrinsics",
    "--no-frozen-intrinsics",
    "--disable-proto",
    "--trace-env",
    "--no-trace-env",
    "--track-heap-objects",
    "--no-track-heap-objects",
    "--experimental-detect-module",
    "--no-experimental-detect-module",
    "--max-semi-space-size",
    "--use-system-ca",
    "--no-use-system-ca",
    "--stack-trace-limit",
    "--experimental-ffi",
    "--no-experimental-ffi",
    "--test-random-seed",
    "--report-signal",
    "--experimental-modules",
    "--dns-result-order",
    "--experimental-sqlite",
    "--no-experimental-sqlite",
    "--jitless",
    "--perf-prof",
    "--test-shard",
    "--max-http-header-size",
    "--preserve-symlinks",
    "--no-preserve-symlinks",
    "--disable-wasm-trap-handler",
    "--no-disable-wasm-trap-handler",
    "--heapsnapshot-near-heap-limit",
    "--experimental-top-level-await",
    "--trace-warnings",
    "--no-trace-warnings",
    "--report-exclude-env",
    "--no-report-exclude-env",
    "--heap-prof-name",
    "--heap-prof",
    "--no-heap-prof",
    "--trace-tls",
    "--no-trace-tls",
    "--expose-gc",
    "--tls-min-v1.3",
    "--no-tls-min-v1.3",
    "--tls-min-v1.0",
    "--no-tls-min-v1.0",
    "--test-global-setup",
    "--redirect-warnings",
    "--tls-min-v1.2",
    "--no-tls-min-v1.2",
    "--disallow-code-generation-from-strings",
    "--tls-max-v1.2",
    "--no-tls-max-v1.2",
    "--preserve-symlinks-main",
    "--no-preserve-symlinks-main",
    "--enable-etw-stack-walking",
    "--watch-kill-signal",
    "--unhandled-rejections",
    "--tls-max-v1.3",
    "--no-tls-max-v1.3",
    "--report-exclude-network",
    "--no-report-exclude-network",
    "--trace-require-module",
    "--inspect-wait",
    "--no-inspect-wait",
    "--strip-types",
    "--no-strip-types",
    "--experimental-json-modules",
    "--trace-sync-io",
    "--no-trace-sync-io",
    "--trace-exit",
    "--no-trace-exit",
    "--throw-deprecation",
    "--no-throw-deprecation",
    "--report-on-signal",
    "--no-report-on-signal",
    "--experimental-stream-iter",
    "--no-experimental-stream-iter",
    "--experimental-vfs",
    "--no-experimental-vfs",
    "--experimental-dtls",
    "--no-experimental-dtls",
    "--js-source-phase-imports",
    "--test-rerun-failures",
    "--test-randomize",
    "--no-test-randomize",
    "--test-coverage-exclude",
    "--abort-on-uncaught-exception",
    "--inspect-publish-uid",
    "--test-only",
    "--no-test-only",
    "--test-skip-pattern",
    "--tls-keylog",
    "--test-reporter-destination",
    "--test-reporter",
    "--inspect-brk",
    "--no-inspect-brk",
    "--test-name-pattern",
    "--test-isolation",
    "--use-env-proxy",
    "--no-use-env-proxy",
    "--test-coverage-lines",
    "--disable-sigusr1",
    "--no-disable-sigusr1",
    "--deprecation",
    "--no-deprecation",
    "--trace-env-native-stack",
    "--no-trace-env-native-stack",
    "--experimental-wasm-modules",
    "--cpu-prof-interval",
    "--test-coverage-functions",
    "--experimental-vm-modules",
    "--no-experimental-vm-modules",
    "--experimental-fetch",
    "--report-compact",
    "--no-report-compact",
    "--cpu-prof-dir",
    "--trace-env-js-stack",
    "--no-trace-env-js-stack",
    "--experimental-wasi-unstable-preview1",
    "--cpu-prof-name",
    "--experimental-report",
    "--cpu-prof",
    "--no-cpu-prof",
    "--insecure-http-parser",
    "--no-insecure-http-parser",
    "--perf-basic-prof-only-functions",
    "--require",
    "--disable-warning",
    "--require-module",
    "--no-require-module",
    "--global-search-paths",
    "--no-global-search-paths",
    "--experimental-websocket",
    "--no-experimental-websocket",
    "--force-node-api-uncaught-exceptions-policy",
    "--no-force-node-api-uncaught-exceptions-policy",
    "--permission",
    "--no-permission",
    "--allow-net",
    "--no-allow-net",
    "--experimental-loader",
    "--http-parser",
    "--inspect-port",
    "--watch",
    "--no-watch",
    "--async-context-frame",
    "--no-async-context-frame",
    "--trace-event-categories",
    "--experimental-worker",
    "--heap-prof-dir",
    "--inspect",
    "--no-inspect",
    "--heapsnapshot-signal",
    "--allow-child-process",
    "--no-allow-child-process",
    "--trace-sigint",
    "--no-trace-sigint",
    "--test-coverage-include",
    "--test-coverage-branches",
    "--experimental-import-meta-resolve",
    "--no-experimental-import-meta-resolve",
    "--localstorage-file",
    "--trace-promises",
    "--no-trace-promises",
    "--allow-inspector",
    "--no-allow-inspector",
    "--trace-deprecation",
    "--no-trace-deprecation",
    "--addons",
    "--no-addons",
    "--experimental-repl-await",
    "--no-experimental-repl-await",
    "--experimental-print-required-tla",
    "--no-experimental-print-required-tla",
    "--watch-preserve-output",
    "--no-watch-preserve-output",
    "--use-largepages",
    "--entry-url",
    "--no-entry-url",
    "--experimental-global-customevent",
    "--network-family-autoselection",
    "--no-network-family-autoselection",
    "--max-old-space-size",
    "--experimental-quic",
    "--experimental-addon-modules",
    "--no-experimental-addon-modules",
    "--experimental-webstorage",
    "--no-experimental-webstorage",
    "--diagnostic-dir",
    "--interpreted-frames-native-stack",
    "--verify-base-objects",
    "--no-verify-base-objects",
    "--title",
    "--experimental-global-navigator",
    "--no-experimental-global-navigator",
    "--snapshot-blob",
    "--experimental-require-module",
    "--no-experimental-require-module",
    "--network-family-autoselection-attempt-timeout",
    "--extra-info-on-fatal-exception",
    "--no-extra-info-on-fatal-exception",
    "--allow-fs-write",
    "--secure-heap-min",
    "--trace-uncaught",
    "--no-trace-uncaught",
    "--allow-worker",
    "--no-allow-worker",
    "--napi-modules",
    "--import",
    "--force-context-aware",
    "--no-force-context-aware",
    "--openssl-legacy-provider",
    "--no-openssl-legacy-provider",
    "--enable-fips",
    "--no-enable-fips",
    "--enable-source-maps",
    "--no-enable-source-maps",
    "--use-openssl-ca",
    "--no-use-openssl-ca",
    "--openssl-config",
    "--icu-data-dir",
    "--v8-pool-size",
    "--report-on-fatalerror",
    "--no-report-on-fatalerror",
    "--secure-heap",
    "--experimental-specifier-resolution",
    "--allow-wasi",
    "--no-allow-wasi",
    "--force-async-hooks-checks",
    "--no-force-async-hooks-checks",
    "--openssl-shared-config",
    "--no-openssl-shared-config",
    "--allow-addons",
    "--no-allow-addons",
    "--zero-fill-buffers",
    "--no-zero-fill-buffers",
    "--use-bundled-ca",
    "--no-use-bundled-ca",
    "--report-dir",
    "--max-old-space-size-percentage",
    "--experimental-global-webcrypto",
    "--tls-min-v1.1",
    "--no-tls-min-v1.1",
    "--force-fips",
    "--no-force-fips",
    "--report-filename",
    "--node-snapshot",
    "--no-node-snapshot",
    "--debug-arraybuffer-allocations",
    "--no-debug-arraybuffer-allocations",
    "--trace-event-file-pattern",
    "--conditions",
    "--input-type",
    "--pending-deprecation",
    "--no-pending-deprecation",
    "--experimental-abortcontroller",
    "--allow-fs-read",
    "--debug-port",
    "--es-module-specifier-resolution",
    "--prof-process",
    "-C",
    "--loader",
    "--webstorage",
    "--experimental-strip-types",
    "--enable-network-family-autoselection",
    "--experimental-test-isolation",
    "--report-directory",
    "-r",
    "--trace-events-enabled",
];
