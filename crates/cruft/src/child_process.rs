
use crate::register::{make_callable_rooted, new_object, register_method};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::value::{JsString, ObjectRef};
use rusty_js_runtime::{HostEnqueuePhase, Object, Runtime, RuntimeError, Value};
use std::rc::Rc;

fn fork_module_path(rt: &mut Runtime, value: &Value) -> Option<String> {
    match value {
        Value::String(path) => Some(path.to_string()),
        Value::Object(id) => {
            for slot in ["__url_href__", "href"] {
                if let Value::String(href) = rt.object_get(*id, slot) {
                    let href = href.as_str();
                    if let Some(rest) = href.strip_prefix("file://") {
                        let path = rest
                            .split_once(['?', '#'])
                            .map(|(path, _)| path)
                            .unwrap_or(rest);
                        return Some(fork_percent_decode_path(path));
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn fork_percent_decode_path(path: &str) -> String {
    if !path.contains('%') {
        return path.to_string();
    }
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (
                (bytes[index + 1] as char).to_digit(16),
                (bytes[index + 2] as char).to_digit(16),
            ) {
                out.push(((high << 4) | low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn attach_exec_promisify(rt: &mut Runtime, ns: ObjectRef, name: &str) {
    let fn_obj = match rt.object_get(ns, name) {
        Value::Object(id) => id,
        _ => return,
    };
    let custom = make_callable_rooted(rt, "execPromisified", vec![fn_obj], move |rt, args| {
        let promise = new_promise(rt);
        let _promise_root = rt.push_temporary_value_roots(&[Value::Object(promise)]);
        let cb = make_callable_rooted(rt, "execPromiseCb", vec![promise], move |rt, cb_args| {
            let err = cb_args.first().cloned().unwrap_or(Value::Null);
            let stdout = cb_args.get(1).cloned().unwrap_or(Value::Undefined);
            let stderr = cb_args.get(2).cloned().unwrap_or(Value::Undefined);
            if !matches!(err, Value::Null | Value::Undefined | Value::Boolean(false)) {
                if let Value::Object(eid) = &err {
                    rt.object_set(*eid, "stdout".into(), stdout);
                    rt.object_set(*eid, "stderr".into(), stderr);
                }
                reject_promise(rt, promise, err);
            } else {
                let obj = new_object(rt);
                rt.object_set(obj, "stdout".into(), stdout);
                rt.object_set(obj, "stderr".into(), stderr);
                resolve_promise(rt, promise, Value::Object(obj));
            }
            Ok(Value::Undefined)
        });
        let _callback_root = rt.push_temporary_value_roots(&[Value::Object(cb)]);
        let mut call_args = args.to_vec();
        call_args.push(Value::Object(cb));

        let child = rt.call_function(Value::Object(fn_obj), Value::Undefined, call_args)?;
        rt.object_set(promise, "child".into(), child);
        Ok(Value::Object(promise))
    });
    rt.set_engine_sentinel(
        fn_obj,
        "@@sym:nodejs.util.promisify.custom",
        Value::Object(custom),
    );
}

fn prepare_exec_completion(rt: &mut Runtime, cb: Option<Value>) -> (ObjectRef, Option<Value>) {
    let signal_state = new_object(rt);
    rt.object_set(signal_state, "completed".into(), Value::Boolean(false));
    rt.object_set(signal_state, "aborted".into(), Value::Boolean(false));
    let _state_root = rt.push_temporary_value_roots(&[Value::Object(signal_state)]);
    let cb = if let Some(cb_v) = cb.filter(|v| rt.is_callable(v)) {
        let state = signal_state;

        let mut roots = vec![state];
        if let Value::Object(callback) = cb_v {
            roots.push(callback);
        }
        Some(Value::Object(make_callable_rooted(
            rt,
            "execFileCbSignalGate",
            roots,
            move |rt, cb_args| {
                if matches!(rt.object_get(state, "completed"), Value::Boolean(true)) {
                    return Ok(Value::Undefined);
                }
                rt.object_set(state, "completed".into(), Value::Boolean(true));
                let signal = rt.object_get(state, "signal");
                let listener = rt.object_get(state, "listener");
                if let (Value::Object(signal), Value::Object(listener)) = (signal, listener) {
                    let remove = rt.object_get(signal, "removeEventListener");
                    if rt.is_callable(&remove) {
                        let _ = rt.call_function(
                            remove,
                            Value::Object(signal),
                            vec![js_string("abort"), Value::Object(listener)],
                        );
                    }
                }
                let err = cb_args.first().cloned().unwrap_or(Value::Null);
                let stdout = cb_args.get(1).cloned().unwrap_or(Value::Undefined);
                let stderr = cb_args.get(2).cloned().unwrap_or(Value::Undefined);
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb_v.clone(),
                    Value::Undefined,
                    vec![err, stdout, stderr],
                    None,
                )?;
                Ok(Value::Undefined)
            },
        )))
    } else {
        None
    };
    (signal_state, cb)
}

fn attach_exec_completion_abort(
    rt: &mut Runtime,
    child: ObjectRef,
    signal: Option<ObjectRef>,
    signal_state: ObjectRef,
    cb: Option<Value>,
) -> Result<(), RuntimeError> {
    if let Some(sig) = signal {
        {
            let state = signal_state;
            let callback = cb.clone();
            let mut roots = vec![child, sig, state];
            if let Some(Value::Object(id)) = &callback {
                roots.push(*id);
            }
            let listener = make_callable_rooted(rt, "execFileAbort", roots, move |rt, _| {
                if matches!(rt.object_get(state, "aborted"), Value::Boolean(true))
                    || matches!(rt.object_get(state, "completed"), Value::Boolean(true))
                {
                    return Ok(Value::Undefined);
                }
                let kill = rt.object_get(child, "kill");
                if !rt.is_callable(&kill) {
                    return Ok(Value::Undefined);
                }
                let killed = rt.call_function(kill, Value::Object(child), Vec::new())?;
                if matches!(killed, Value::Boolean(false)) {
                    return Ok(Value::Undefined);
                }
                rt.object_set(state, "aborted".into(), Value::Boolean(true));
                let cause = rt.object_get(sig, "reason");
                let err = abort_error_value(rt, cause);
                let _error_root = rt.push_temporary_value_roots(&[err.clone()]);
                let empty = js_string("");
                let result = match &callback {
                    Some(callback) => rt.call_function(
                        callback.clone(),
                        Value::Undefined,
                        vec![err.clone(), empty.clone(), empty],
                    ),
                    None => Ok(Value::Undefined),
                };
                rt.object_set(state, "completed".into(), Value::Boolean(true));
                let event_error = match result {
                    Ok(_) => err,
                    Err(RuntimeError::Thrown(value)) => value,
                    Err(error) => return Err(error),
                };
                crate::net::net_emit_result(rt, child, "error", vec![event_error])?;
                Ok(Value::Undefined)
            });
            let add = rt.object_get(sig, "addEventListener");
            let _ = rt.call_function(
                add,
                Value::Object(sig),
                vec![js_string("abort"), Value::Object(listener)],
            );
            rt.object_set(state, "signal".into(), Value::Object(sig));
            rt.object_set(state, "listener".into(), Value::Object(listener));
            let cleanup = make_callable_rooted(
                rt,
                "execFileAbortCleanup",
                vec![state, sig, listener],
                move |rt, _| {
                    rt.object_set(state, "completed".into(), Value::Boolean(true));
                    let remove = rt.object_get(sig, "removeEventListener");
                    if rt.is_callable(&remove) {
                        rt.call_function(
                            remove,
                            Value::Object(sig),
                            vec![js_string("abort"), Value::Object(listener)],
                        )?;
                    }
                    Ok(Value::Undefined)
                },
            );
            let once = rt.object_get(child, "once");
            rt.call_function(
                once,
                Value::Object(child),
                vec![js_string("close"), Value::Object(cleanup)],
            )?;
            if matches!(rt.object_get(sig, "aborted"), Value::Boolean(true)) {
                rt.enqueue_nexttick_rooted("execFile pre-abort", vec![listener], move |rt| {
                    rt.call_function(Value::Object(listener), Value::Undefined, Vec::new())?;
                    Ok(())
                });
            }
        }
    }
    Ok(())
}

fn read_cwd(rt: &mut Runtime, opts: Option<&Value>) -> Result<Option<String>, RuntimeError> {
    match opts {
        Some(Value::Object(options)) => child_cwd_option(rt, rt.object_get(*options, "cwd")),
        _ => Ok(None),
    }
}

fn is_child_cwd_url(rt: &Runtime, value: &Value) -> bool {
    matches!(value, Value::Object(id)
        if matches!(rt.object_get(*id, "__url_href__"), Value::String(_))
            || matches!(rt.object_get(*id, "href"), Value::String(_)))
}

fn read_env(rt: &mut Runtime, opts: Option<&Value>) -> Vec<(String, String)> {
    let parent_env = |rt: &Runtime| match rt.global_get("process") {
        Value::Object(process) => match rt.object_get(process, "env") {
            Value::Object(env) => Some(env),
            _ => None,
        },

        _ => match rt.global_get("__cruft_node_process") {
            Value::Object(process) => match rt.object_get(process, "env") {
                Value::Object(env) => Some(env),
                _ => None,
            },
            _ => None,
        },
    };
    let env_obj = match opts {
        Some(Value::Object(opts_obj)) => match rt.object_get(*opts_obj, "env") {
            Value::Object(env) => env,
            _ => match parent_env(rt) {
                Some(env) => env,
                None => return Vec::new(),
            },
        },
        _ => match parent_env(rt) {
            Some(env) => env,
            None => return Vec::new(),
        },
    };
    let mut out = Vec::new();

    for name in rt.ordinary_own_enumerable_string_keys(env_obj) {
        let value = rt.object_get(env_obj, &name);
        if matches!(value, Value::Undefined | Value::Null) {
            continue;
        }
        let value = match &value {
            Value::String(s) => s.as_str().to_string(),
            other => rusty_js_runtime::abstract_ops::to_string(other)
                .as_ref()
                .clone(),
        };
        out.push((name, value));
    }
    out
}

fn read_input_bytes(rt: &mut Runtime, opts: Option<&Value>) -> Option<Vec<u8>> {
    let Some(Value::Object(opts_obj)) = opts else {
        return None;
    };
    match rt.object_get(*opts_obj, "input") {
        Value::Undefined | Value::Null => None,
        Value::String(s) => Some(s.as_bytes().to_vec()),
        Value::Object(id) => {
            if let Some(bytes) = rt.typed_array_view_bytes(id) {
                return Some(bytes);
            }
            let len = rt.array_length(id);
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                if let Value::Number(n) = rt.object_get(id, &i.to_string()) {
                    out.push(n as u8);
                }
            }
            Some(out)
        }
        other => Some(
            rusty_js_runtime::abstract_ops::to_string(&other)
                .as_ref()
                .as_bytes()
                .to_vec(),
        ),
    }
}

const DEFAULT_MAX_BUFFER: usize = 1024 * 1024;
const NODE_ENOBUFS_ERRNO: i32 = -105;
const NODE_SHAPE_BUFFER_MAX: usize = 64 * 1024;

fn read_max_buffer(rt: &Runtime, opts: Option<&Value>) -> Option<usize> {
    let Some(Value::Object(opts_obj)) = opts else {
        return Some(DEFAULT_MAX_BUFFER);
    };
    match rt.object_get(*opts_obj, "maxBuffer") {
        Value::Undefined => Some(DEFAULT_MAX_BUFFER),
        Value::Number(n) if n.is_infinite() && n.is_sign_positive() => None,
        Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n as usize),
        _ => Some(DEFAULT_MAX_BUFFER),
    }
}

fn sync_output_exceeds_max_buffer(o: &crate::spawn::Outcome, max_buffer: Option<usize>) -> bool {
    let Some(max) = max_buffer else {
        return false;
    };
    o.stdout.len() > max || o.stderr.len() > max
}

fn node_buffer_from_bytes(rt: &mut Runtime, bytes: &[u8]) -> Value {
    if bytes.len() > NODE_SHAPE_BUFFER_MAX {
        return crate::net::net_buffer_from_bytes(rt, bytes);
    }
    let buffer_ctor = rt.global_get("Buffer");
    if let Value::Object(buffer_ctor_id) = buffer_ctor.clone() {
        let from = rt.object_get(buffer_ctor_id, "from");
        if rt.is_callable(&from) {
            let arr = rt.alloc_object(Object::new_array());
            let _roots = rt.push_temporary_value_roots(&[Value::Object(arr), buffer_ctor.clone()]);
            for (i, b) in bytes.iter().enumerate() {
                rt.object_set(arr, i.to_string(), Value::Number(*b as f64));
            }
            rt.object_set(arr, "length".into(), Value::Number(bytes.len() as f64));
            if let Ok(value) = rt.call_function(from, buffer_ctor, vec![Value::Object(arr)]) {
                return value;
            }
        }
    }
    crate::net::net_buffer_from_bytes(rt, bytes)
}

fn enobufs_error_value(rt: &mut Runtime, cmd: &str) -> Value {
    let msg = format!("spawnSync {cmd} ENOBUFS");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &msg) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string("ENOBUFS"));
            rt.object_set(id, "errno".into(), Value::Number(NODE_ENOBUFS_ERRNO as f64));
            rt.object_set(id, "syscall".into(), js_string(&format!("spawnSync {cmd}")));
            rt.object_set(id, "path".into(), js_string(cmd));
            Value::Object(id)
        }
        None => js_string(&msg),
    }
}

fn child_process_enobufs_error(
    rt: &mut Runtime,
    cmd: &str,
    stdout: &[u8],
    stderr: &[u8],
) -> RuntimeError {

    match enobufs_error_value(rt, cmd) {
        Value::Object(id) => {
            let _root = rt.push_temporary_value_roots(&[Value::Object(id)]);
            let stdout = node_buffer_from_bytes(rt, stdout);
            let stderr = node_buffer_from_bytes(rt, stderr);
            rt.object_set(id, "stdout".into(), stdout);
            rt.object_set(id, "stderr".into(), stderr);
            RuntimeError::Thrown(Value::Object(id))
        }
        _ => RuntimeError::TypeError(format!("spawnSync {cmd} ENOBUFS")),
    }
}

fn exec_sync_failure_error(
    rt: &mut Runtime,
    spawn_target: &str,
    command: &str,
    code: i32,
    signal: Option<&str>,
    timed_out: bool,
    pid: Option<u32>,
    stdout: &[u8],
    stderr: &[u8],
) -> RuntimeError {

    let msg = if stderr.is_empty() {
        format!("Command failed: {command}")
    } else {
        format!(
            "Command failed: {command}\n{}",
            String::from_utf8_lossy(stderr)
        )
    };
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &msg) {
        Some(id) => {
            let _root = rt.push_temporary_value_roots(&[Value::Object(id)]);
            match signal {
                Some(sig) => {
                    rt.object_set(id, "status".into(), Value::Null);
                    rt.object_set(id, "signal".into(), js_string(sig.to_string()));
                }
                None => {
                    rt.object_set(id, "status".into(), Value::Number(code as f64));
                    rt.object_set(id, "signal".into(), Value::Null);
                }
            }
            if timed_out {

                rt.object_set(id, "errno".into(), Value::Number(-(libc::ETIMEDOUT as f64)));
                rt.object_set(id, "code".into(), js_string("ETIMEDOUT".to_string()));
                rt.object_set(
                    id,
                    "syscall".into(),
                    js_string(format!("spawnSync {spawn_target}")),
                );
                rt.object_set(
                    id,
                    "message".into(),
                    js_string(format!("spawnSync {spawn_target} ETIMEDOUT")),
                );
            }
            let out = node_buffer_from_bytes(rt, stdout);
            let err = node_buffer_from_bytes(rt, stderr);
            rt.object_set(id, "stdout".into(), out.clone());
            rt.object_set(id, "stderr".into(), err.clone());
            rt.object_set(
                id,
                "pid".into(),
                pid.map(|pid| Value::Number(pid as f64))
                    .unwrap_or(Value::Number(0.0)),
            );
            let output = rt.alloc_object(Object::new_array());
            rt.object_set(output, "0".into(), Value::Null);
            rt.object_set(output, "1".into(), out);
            rt.object_set(output, "2".into(), err);
            rt.object_set(output, "length".into(), Value::Number(3.0));
            rt.object_set(id, "output".into(), Value::Object(output));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg),
    }
}

fn exec_sync_spawn_error(rt: &mut Runtime, command: &str, error: String) -> RuntimeError {
    let is_enoent =
        error.contains("No such file") || error.contains("os error 2") || error.contains("ENOENT");
    if !is_enoent {
        return RuntimeError::TypeError(error);
    }
    let msg = format!("spawnSync {command} ENOENT");
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &msg) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string("ENOENT"));
            rt.object_set(id, "errno".into(), Value::Number(-2.0));
            rt.object_set(
                id,
                "syscall".into(),
                js_string(&format!("spawnSync {command}")),
            );
            rt.object_set(id, "path".into(), js_string(command));
            let spawnargs = rt.alloc_object(Object::new_array());
            rt.object_set(id, "spawnargs".into(), Value::Object(spawnargs));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg),
    }
}

fn sync_stdout_value(rt: &mut Runtime, stdout: &[u8], opts: Option<&Value>) -> Value {
    let encoding = match opts {
        Some(Value::Object(opts_obj)) => rt.object_get(*opts_obj, "encoding"),
        _ => Value::Undefined,
    };
    match encoding {
        Value::String(s)
            if s.as_str().eq_ignore_ascii_case("utf8")
                || s.as_str().eq_ignore_ascii_case("utf-8") =>
        {
            js_string(String::from_utf8_lossy(stdout).into_owned())
        }
        _ => node_buffer_from_bytes(rt, stdout),
    }
}

fn emit_shell_args_warning(rt: &mut Runtime) -> Result<(), RuntimeError> {
    let process = crate::process::canonical_process(rt);
    let Value::Object(process_id) = process else {
        return Ok(());
    };
    if matches!(
        rt.engine_helpers.get("__execfile_shell_args_dep0190"),
        Some(Value::Boolean(true))
    ) {
        return Ok(());
    }
    rt.engine_helpers
        .insert("__execfile_shell_args_dep0190".into(), Value::Boolean(true));
    let emit_warning = rt.object_get(process_id, "emitWarning");
    if !rt.is_callable(&emit_warning) {
        return Ok(());
    }
    let opts = new_object(rt);
    rt.object_set(opts, "type".into(), js_string("DeprecationWarning"));
    rt.object_set(opts, "code".into(), js_string("DEP0190"));
    let msg = "Passing args to a child process with shell option true can lead to security \
vulnerabilities, as the arguments are not escaped, only concatenated.";
    rt.call_function(
        emit_warning,
        Value::Object(process_id),
        vec![js_string(msg), Value::Object(opts)],
    )?;
    Ok(())
}

fn js_string(s: impl Into<String>) -> Value {
    Value::String(Rc::new(JsString::from(s.into())))
}

fn invalid_arg_suffix(rt: &Runtime, value: &Value) -> String {
    rusty_js_runtime::node_received::received_suffix(rt, Some(value))
}

fn node_code_type_error(rt: &mut Runtime, code: &str, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
        Some(id) => {
            mark_node_code_error(rt, id, code);
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn mark_node_code_error(rt: &mut Runtime, id: ObjectRef, code: &str) {
    rt.object_set(id, "code".into(), js_string(code));
    rt.set_engine_sentinel(id, "__cruft_node_error_code", js_string(code));
}

fn node_error_value(rt: &mut Runtime, name: &str, code: &str, msg: &str, cmd: &str) -> Value {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, name, msg) {
        Some(id) => {
            mark_node_code_error(rt, id, code);
            rt.object_set(id, "cmd".into(), js_string(cmd));
            Value::Object(id)
        }
        None => js_string(msg),
    }
}

fn abort_error_value(rt: &mut Runtime, cause: Value) -> Value {
    match rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "Error",
        "The operation was aborted",
    ) {
        Some(id) => {
            rt.object_set(id, "name".into(), js_string("AbortError"));
            rt.object_set(id, "code".into(), js_string("ABORT_ERR"));
            rt.object_set(id, "cause".into(), cause);
            Value::Object(id)
        }
        None => js_string("The operation was aborted"),
    }
}

fn signal_option(
    rt: &mut Runtime,
    opts: Option<&Value>,
) -> Result<Option<ObjectRef>, RuntimeError> {
    let Some(Value::Object(opts_obj)) = opts else {
        return Ok(None);
    };
    let signal = rt.object_get(*opts_obj, "signal");
    if matches!(signal, Value::Undefined) {
        return Ok(None);
    }
    let Value::Object(sig) = signal else {
        return Err(node_code_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an AbortSignal",
        ));
    };
    if !matches!(rt.object_get(sig, "aborted"), Value::Boolean(_)) {
        return Err(node_code_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an AbortSignal",
        ));
    }
    if !rt.is_callable(&rt.object_get(sig, "addEventListener")) {
        return Err(node_code_type_error(
            rt,
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an AbortSignal",
        ));
    }
    Ok(Some(sig))
}

fn is_spawn_enoent(err: &RuntimeError) -> bool {
    match err {

        RuntimeError::TypeError(msg) => {
            msg.contains("No such file") || msg.contains("(os error 2)") || msg.contains("ENOENT")
        }
        _ => false,
    }
}

fn spawn_fd_exhaustion(err: &RuntimeError) -> Option<(&'static str, i32)> {
    match err {
        RuntimeError::TypeError(msg)
            if msg.contains("(os error 24)") || msg.contains("Too many open files") =>
        {
            Some(("EMFILE", -24))
        }
        RuntimeError::TypeError(msg) if msg.contains("(os error 23)") => Some(("ENFILE", -23)),
        _ => None,
    }
}

fn install_child_process_identity(rt: &mut Runtime, child: ObjectRef) {
    crate::net::install_emitter(rt, child);
    if let Some(Value::Object(proto)) = rt
        .engine_helpers
        .get("__cruft_child_process_prototype")
        .cloned()
    {
        if let Some(emitter_proto) = rt.obj(child).proto {
            rt.set_object_prototype_internal(proto, Some(emitter_proto));
        }
        let _ = rt.ordinary_set_prototype_of(child, Some(proto));
    }
}

fn failed_execfile_child(rt: &mut Runtime, file: &str, cb: Option<Value>) -> ObjectRef {
    let child = new_object(rt);
    install_child_process_identity(rt, child);

    let stdin = new_object(rt);
    let stdout = new_object(rt);
    let stderr = new_object(rt);
    crate::net::install_emitter(rt, stdin);
    crate::net::install_emitter(rt, stdout);
    crate::net::install_emitter(rt, stderr);

    crate::spawn::install_child_stdio_readable(rt, stdout);
    crate::spawn::install_child_stdio_readable(rt, stderr);

    let stdio = rt.alloc_object(Object::new_array());
    rt.object_set(stdio, "0".into(), Value::Object(stdin));
    rt.object_set(stdio, "1".into(), Value::Object(stdout));
    rt.object_set(stdio, "2".into(), Value::Object(stderr));
    rt.object_set(stdio, "length".into(), Value::Number(3.0));

    rt.object_set(child, "stdin".into(), Value::Object(stdin));
    rt.object_set(child, "stdout".into(), Value::Object(stdout));
    rt.object_set(child, "stderr".into(), Value::Object(stderr));
    rt.object_set(child, "stdio".into(), Value::Object(stdio));

    let cb = cb.filter(|v| rt.is_callable(v));
    {
        let mut roots = vec![child, stdin, stdout, stderr, stdio];
        if let Some(Value::Object(cb_obj)) = &cb {
            roots.push(*cb_obj);
        }
        let file = file.to_string();
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "node:child_process.execFile.enoent",
            roots,
            move |rt| {
                let msg = format!("spawn {file} ENOENT");
                let err = node_error_value(rt, "Error", "ENOENT", &msg, &file);
                let _error_root = rt.push_temporary_value_roots(&[err.clone()]);
                if let Value::Object(id) = &err {
                    rt.object_set(*id, "errno".into(), Value::Number(-2.0));
                    rt.object_set(*id, "syscall".into(), js_string(&format!("spawn {file}")));
                }
                let empty = js_string("");
                if let Some(callback) = &cb {
                    rt.call_function(
                        callback.clone(),
                        Value::Undefined,
                        vec![err.clone(), empty.clone(), empty],
                    )?;
                }

                if cb.is_none() || crate::net::net_listener_count(rt, child, "error") > 0 {
                    crate::net::net_emit_result(rt, child, "error", vec![err])?;
                }
                crate::net::net_emit_result(
                    rt,
                    child,
                    "close",
                    vec![Value::Number(-2.0), Value::Null],
                )?;
                Ok(())
            },
        );
    }

    child
}

fn failed_spawn_child(rt: &mut Runtime, command: &str, code: &str, errno: i32) -> ObjectRef {
    failed_spawn_child_with_stdio(rt, command, code, errno, true)
}

fn failed_spawn_child_with_stdio(
    rt: &mut Runtime,
    command: &str,
    code: &str,
    errno: i32,
    with_stdio: bool,
) -> ObjectRef {
    let child = new_object(rt);
    install_child_process_identity(rt, child);
    if !with_stdio {
        let command = command.to_string();
        let code = code.to_string();
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "node:child_process.spawn.error",
            vec![child],
            move |rt| {
                let syscall = format!("spawn {command}");
                let msg = format!("{syscall} {code}");
                let err = node_error_value(rt, "Error", &code, &msg, &command);
                if let Value::Object(eid) = &err {
                    rt.object_set(*eid, "errno".into(), Value::Number(errno as f64));
                    rt.object_set(*eid, "syscall".into(), js_string(&syscall));
                    rt.object_set(*eid, "path".into(), js_string(&command));
                }
                crate::net::net_emit(rt, child, "error", vec![err]);
                Ok(())
            },
        );
        return child;
    }
    let stdin = new_object(rt);
    let stdout = new_object(rt);
    let stderr = new_object(rt);
    crate::net::install_emitter(rt, stdin);
    crate::net::install_emitter(rt, stdout);
    crate::net::install_emitter(rt, stderr);

    crate::spawn::install_child_stdio_readable(rt, stdout);
    crate::spawn::install_child_stdio_readable(rt, stderr);
    let stdio = rt.alloc_object(Object::new_array());
    rt.object_set(stdio, "0".into(), Value::Object(stdin));
    rt.object_set(stdio, "1".into(), Value::Object(stdout));
    rt.object_set(stdio, "2".into(), Value::Object(stderr));
    rt.object_set(stdio, "length".into(), Value::Number(3.0));
    rt.object_set(child, "stdin".into(), Value::Object(stdin));
    rt.object_set(child, "stdout".into(), Value::Object(stdout));
    rt.object_set(child, "stderr".into(), Value::Object(stderr));
    rt.object_set(child, "stdio".into(), Value::Object(stdio));
    let command = command.to_string();
    let code = code.to_string();
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "node:child_process.spawn.error",
        vec![child, stdin, stdout, stderr, stdio],
        move |rt| {
            let syscall = format!("spawn {command}");
            let msg = format!("{syscall} {code}");
            let err = node_error_value(rt, "Error", &code, &msg, &command);
            if let Value::Object(eid) = &err {
                rt.object_set(*eid, "errno".into(), Value::Number(errno as f64));
                rt.object_set(*eid, "syscall".into(), js_string(&syscall));
                rt.object_set(*eid, "path".into(), js_string(&command));
            }
            crate::net::net_emit(rt, child, "error", vec![err]);
            Ok(())
        },
    );
    child
}

fn invalid_arg_type_error(rt: &mut Runtime, prefix: &str, value: &Value) -> RuntimeError {
    let msg = format!("{prefix}{}", invalid_arg_suffix(rt, value));
    node_code_type_error(rt, "ERR_INVALID_ARG_TYPE", &msg)
}

fn serialization_option_error(rt: &mut Runtime, value: &Value) -> RuntimeError {
    let received = match value {
        Value::Null => "null".to_string(),
        Value::Number(n) if n.is_infinite() && n.is_sign_positive() => "Infinity".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("'{}'", s.as_str()),
        _ => rusty_js_runtime::abstract_ops::to_string(value).to_string(),
    };
    node_code_type_error(
        rt,
        "ERR_INVALID_ARG_VALUE",
        &format!(
            "The property 'options.serialization' must be one of: undefined, 'json', 'advanced'. Received {received}"
        ),
    )
}

fn validate_serialization_option(
    rt: &mut Runtime,
    opts: Option<&Value>,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };
    match rt.object_get(*opts, "serialization") {
        Value::Undefined => Ok(()),
        Value::String(value) if matches!(value.as_str(), "json" | "advanced") => Ok(()),
        value => Err(serialization_option_error(rt, &value)),
    }
}

fn is_array_like(rt: &Runtime, value: &Value) -> bool {
    matches!(value, Value::Object(id) if matches!(rt.object_get(*id, "length"), Value::Number(_)))
}

fn is_argument_array(rt: &mut Runtime, value: &Value) -> Result<bool, RuntimeError> {
    Ok(matches!(
        rt.array_is_array_via(&[value.clone()])?,
        Value::Boolean(true)
    ))
}

fn child_process_arg_to_string(
    rt: &mut Runtime,
    value: &Value,
    sync: bool,
) -> Result<String, RuntimeError> {
    if matches!(value, Value::Symbol(_)) {
        if sync {
            return Err(RuntimeError::TypeError(
                "Cannot convert a Symbol value to a string".into(),
            ));
        }
        return Ok(String::new());
    }
    let primitive = rt.to_primitive(value, "string")?;
    Ok(rusty_js_runtime::abstract_ops::to_string(&primitive)
        .as_ref()
        .clone())
}

fn read_argv_array(rt: &mut Runtime, arr: ObjectRef) -> Result<Vec<String>, RuntimeError> {
    read_argv_array_for(rt, arr, false)
}

fn read_argv_array_for(
    rt: &mut Runtime,
    arr: ObjectRef,
    sync: bool,
) -> Result<Vec<String>, RuntimeError> {
    let array = Value::Object(arr);
    let len = rt.length_of_array_like(&array)?;

    let mut values = Vec::new();
    let mut roots = Vec::new();
    for i in 0..len {
        let value = rt.spec_get(&array, &i.to_string())?;
        roots.push(rt.push_temporary_value_roots(std::slice::from_ref(&value)));
        values.push(value);
    }
    values
        .iter()
        .map(|value| child_process_arg_to_string(rt, value, sync))
        .collect()
}

fn own_child_options(rt: &mut Runtime, value: Option<&Value>) -> Result<Value, RuntimeError> {
    let Some(Value::Object(options)) = value else {
        return Ok(value.cloned().unwrap_or(Value::Undefined));
    };
    let snapshot = new_object(rt);

    rt.obj_mut(snapshot).proto = None;
    let snapshot = Value::Object(snapshot);
    let source = Value::Object(*options);
    let _roots = rt.push_temporary_value_roots(&[snapshot.clone(), source.clone()]);
    rt.object_assign_via(&snapshot, &[source])
}

fn parse_spawn_args_options(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(Vec<String>, usize), RuntimeError> {
    parse_spawn_args_options_for(rt, args, false)
}

fn parse_spawn_args_options_for(
    rt: &mut Runtime,
    args: &[Value],
    sync: bool,
) -> Result<(Vec<String>, usize), RuntimeError> {
    let (arglist, opts_idx) = match args.get(1) {
        None => (Vec::new(), 1),
        Some(Value::Object(arr)) if is_argument_array(rt, &Value::Object(*arr))? => {
            (read_argv_array_for(rt, *arr, sync)?, 2)
        }
        Some(Value::Object(object)) if !rt.is_callable(&Value::Object(*object)) => (Vec::new(), 1),
        Some(Value::Undefined | Value::Null) => (Vec::new(), 2),
        Some(value) => {
            return Err(invalid_arg_type_error(
                rt,
                "The \"args\" argument must be of type object.",
                value,
            ));
        }
    };
    if let Some(value) = args.get(opts_idx) {
        let valid_options = matches!(value, Value::Undefined)
            || matches!(value, Value::Object(object)
                if !rt.is_callable(&Value::Object(*object)) && !is_argument_array(rt, value)?);
        if !valid_options {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options\" argument must be of type object.",
                value,
            ));
        }
    }
    Ok((arglist, opts_idx))
}

fn child_spawn_target(
    rt: &mut Runtime,
    command: &str,
    args: &[Value],
) -> Result<String, RuntimeError> {
    let mut options = None;
    for value in args.iter().skip(1).take(2) {
        if matches!(value, Value::Object(_))
            && !rt.is_callable(value)
            && !is_argument_array(rt, value)?
        {
            options = Some(value);
            break;
        }
    }
    if let Some(Value::Object(o)) = options {
        match rt.object_get(*o, "shell") {
            Value::String(shell) if !shell.as_str().is_empty() => {
                return Ok(shell.as_str().to_string())
            }
            Value::Boolean(true) => return Ok("/bin/sh".to_string()),
            _ => {}
        }
    }
    Ok(command.to_string())
}

fn child_current_exec_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::canonicalize(&path).ok().or(Some(path)))
        .and_then(|p| p.to_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "cruft".to_string())
}

fn child_shell_target(rt: &mut Runtime, options: Option<&Value>) -> String {
    match options {
        Some(Value::Object(o)) => match rt.object_get(*o, "shell") {
            Value::String(shell) if !shell.as_str().is_empty() => shell.as_str().to_string(),
            _ => "/bin/sh".to_string(),
        },
        _ => "/bin/sh".to_string(),
    }
}

fn child_entry_string(
    rt: &mut Runtime,
    value: Option<&Value>,
    name: &str,
) -> Result<String, RuntimeError> {
    match value {
        Some(Value::String(s)) => Ok(s.to_string()),
        other => {
            let value = other.cloned().unwrap_or(Value::Undefined);
            Err(invalid_arg_type_error(
                rt,
                &format!("The \"{name}\" argument must be of type string."),
                &value,
            ))
        }
    }
}

fn child_invalid_arg_value(
    rt: &mut Runtime,
    name: &str,
    reason: &str,
    value: &str,
) -> RuntimeError {
    let _ = &rt;
    let received = rusty_js_runtime::node_received::inspect_string(value);
    node_code_type_error(
        rt,
        "ERR_INVALID_ARG_VALUE",
        &format!("The argument '{name}' {reason}. Received {received}"),
    )
}

fn validate_child_command(rt: &mut Runtime, command: &str) -> Result<(), RuntimeError> {
    if command.is_empty() {
        return Err(child_invalid_arg_value(
            rt,
            "file",
            "cannot be empty",
            command,
        ));
    }
    if command.contains('\0') {
        return Err(child_invalid_arg_value(
            rt,
            "file",
            "must be a string without null bytes",
            command,
        ));
    }
    Ok(())
}

fn validate_child_args_nul(
    rt: &mut Runtime,
    argv: &[String],
    offset: usize,
) -> Result<(), RuntimeError> {
    if let Some((index, value)) = argv.iter().enumerate().find(|(_, v)| v.contains('\0')) {
        return Err(child_invalid_arg_value(
            rt,
            &format!("args[{}]", index + offset),
            "must be a string without null bytes",
            value,
        ));
    }
    Ok(())
}

fn validate_child_launch_strings(
    rt: &mut Runtime,
    argv: &[String],
    opts: Option<&Value>,
) -> Result<(), RuntimeError> {
    validate_child_args_nul(rt, argv, 0)?;
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };
    for name in ["cwd", "argv0", "shell", "execPath"] {
        if let Value::String(value) = rt.object_get(*opts, name) {
            if value.as_str().contains('\0') {
                return Err(node_code_type_error(
                    rt,
                    "ERR_INVALID_ARG_VALUE",
                    &format!("The \"options.{name}\" property must not contain null bytes"),
                ));
            }
        }
    }
    if let Value::Object(env) = rt.object_get(*opts, "env") {
        if let Value::Object(names) = rt.own_property_names_via(&Value::Object(env))? {
            for index in 0..rt.array_length(names) {
                let Value::String(name) = rt.object_get(names, &index.to_string()) else {
                    continue;
                };
                let value = rt.object_get(env, name.as_str());
                if name.as_str().contains('\0')
                    || matches!(value, Value::String(ref value) if value.as_str().contains('\0'))
                {
                    return Err(node_code_type_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        "The \"options.env\" property must not contain null bytes",
                    ));
                }
            }
        }
    }
    if let Value::Object(exec_argv) = rt.object_get(*opts, "execArgv") {
        for index in 0..rt.array_length(exec_argv) {
            if let Value::String(value) = rt.object_get(exec_argv, &index.to_string()) {
                if value.as_str().contains('\0') {
                    return Err(node_code_type_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        "The \"options.execArgv\" property must not contain null bytes",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn node_code_range_error(rt: &mut Runtime, code: &str, msg: &str) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", msg) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string(code));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(msg.to_string()),
    }
}

fn validate_child_identity_options(
    rt: &mut Runtime,
    opts: Option<&Value>,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };
    for name in ["uid", "gid"] {
        if let Value::Number(value) = rt.object_get(*opts, name) {
            if !value.is_finite()
                || value.fract() != 0.0
                || !(0.0..=(u32::MAX as f64)).contains(&value)
            {
                return Err(node_code_range_error(
                    rt,
                    "ERR_OUT_OF_RANGE",
                    &format!("The value of \"options.{name}\" is out of range"),
                ));
            }
        }
    }
    Ok(())
}

fn read_child_credentials(
    rt: &Runtime,
    opts: Option<&Value>,
) -> Option<(Option<u32>, Option<u32>)> {
    let Value::Object(opts) = opts? else {
        return None;
    };
    let uid = match rt.object_get(*opts, "uid") {
        Value::Number(value) => Some(value as u32),
        _ => None,
    };
    let gid = match rt.object_get(*opts, "gid") {
        Value::Number(value) => Some(value as u32),
        _ => None,
    };
    (uid.is_some() || gid.is_some()).then_some((uid, gid))
}

pub fn make_internal_child_process_module(rt: &mut Runtime) -> ObjectRef {
    if let Some(Value::Object(module)) = rt
        .engine_helpers
        .get("__cruft_internal_child_process")
        .cloned()
    {
        return module;
    }
    let module = new_object(rt);
    register_method(rt, module, "spawnSync", |rt, args| {
        let Value::Object(plan) = args.first().cloned().unwrap_or(Value::Undefined) else {
            return Err(RuntimeError::TypeError(
                "internal spawnSync requires a launch plan".into(),
            ));
        };
        let raw = rt
            .engine_helpers
            .get("__cruft_child_process_spawn_sync_raw")
            .cloned()
            .unwrap_or(Value::Undefined);
        if !rt.is_callable(&raw) {
            return Err(RuntimeError::TypeError(
                "internal spawnSync runner is unavailable".into(),
            ));
        }
        let command = rt.object_get(plan, "__cruft_command");
        let argv = rt.object_get(plan, "__cruft_argv");
        let options = rt.object_get(plan, "__cruft_options");
        rt.call_function(raw, Value::Undefined, vec![command, argv, options])
    });

    if let Value::Object(public) = rt.global_get("child_process") {
        let constructor = rt.object_get(public, "ChildProcess");
        if !matches!(constructor, Value::Undefined) {
            rt.object_set(module, "ChildProcess".into(), constructor);
        }
    }
    rt.engine_helpers.insert(
        "__cruft_internal_child_process".into(),
        Value::Object(module),
    );
    module
}

fn validate_child_options(
    rt: &mut Runtime,
    opts: Option<&Value>,
    allow_ipc_stdio: bool,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(());
    };
    let cwd = rt.object_get(*opts, "cwd");
    if !matches!(cwd, Value::Undefined | Value::Null | Value::String(_))
        && !is_child_cwd_url(rt, &cwd)
    {
        return Err(invalid_arg_type_error(
            rt,
            "The \"options.cwd\" property must be of type string.",
            &cwd,
        ));
    }
    for name in ["detached", "windowsHide", "windowsVerbatimArguments"] {
        let value = rt.object_get(*opts, name);
        if !matches!(value, Value::Undefined | Value::Null | Value::Boolean(_)) {
            return Err(invalid_arg_type_error(
                rt,
                &format!("The \"options.{name}\" property must be of type boolean."),
                &value,
            ));
        }
    }
    let argv0 = rt.object_get(*opts, "argv0");
    if !matches!(argv0, Value::Undefined | Value::Null | Value::String(_)) {
        return Err(invalid_arg_type_error(
            rt,
            "The \"options.argv0\" property must be of type string.",
            &argv0,
        ));
    }
    let input = rt.object_get(*opts, "input");
    if !matches!(
        input,
        Value::Undefined | Value::Null | Value::String(_) | Value::Object(_)
    ) {
        return Err(invalid_arg_type_error(
            rt,
            "The \"options.input\" property must be of type string, Buffer, TypedArray, or DataView.",
            &input,
        ));
    }
    let shell = rt.object_get(*opts, "shell");
    if !matches!(
        shell,
        Value::Undefined | Value::Null | Value::Boolean(_) | Value::String(_)
    ) {
        return Err(invalid_arg_type_error(
            rt,
            "The \"options.shell\" property must be of type boolean or string.",
            &shell,
        ));
    }
    let stdio = rt.object_get(*opts, "stdio");
    let validate_stdio_value = |value: Value| {
        matches!(value, Value::Undefined | Value::Null)
            || matches!(value, Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 && fd >= 0.0)
            || matches!(value, Value::String(ref name)
                if matches!(name.as_str(), "pipe" | "inherit" | "ignore")
                    || (allow_ipc_stdio && name.as_str() == "ipc"))
    };
    match stdio {
        Value::Undefined | Value::Null | Value::String(_)
            if validate_stdio_value(stdio.clone()) => {}
        Value::Object(entries) => {
            for index in 0..rt.array_length(entries) {
                let value = rt.object_get(entries, &index.to_string());
                let socket_stdout = index == 1
                    && matches!(value, Value::Object(socket)
                        if matches!(rt.object_get(socket, "__net_stream_id"), Value::Number(_)));
                let child_stdin_stdout = index == 1 && is_child_stdio_sink(rt, &value);
                let child_pipe_stdin = index == 0 && is_child_stdio_source(rt, &value);
                let server_handle = index >= 3
                    && matches!(value, Value::Object(handle)
                        if matches!(rt.object_get(handle, "__net_server_owner"), Value::Object(_)));
                if !validate_stdio_value(value)
                    && !socket_stdout
                    && !child_stdin_stdout
                    && !child_pipe_stdin
                    && !server_handle
                {
                    return Err(node_code_type_error(
                        rt,
                        "ERR_INVALID_ARG_VALUE",
                        "The \"stdio\" option is invalid",
                    ));
                }
            }
        }
        _ => {
            return Err(node_code_type_error(
                rt,
                "ERR_INVALID_ARG_VALUE",
                "The \"stdio\" option is invalid",
            ))
        }
    }
    for name in ["uid", "gid", "timeout"] {
        let value = rt.object_get(*opts, name);
        if matches!(value, Value::Undefined | Value::Null) {
            continue;
        }
        let Value::Number(number) = value else {
            return Err(invalid_arg_type_error(
                rt,
                &format!("The \"options.{name}\" property must be of type number."),
                &value,
            ));
        };
        if !number.is_finite() || number.fract() != 0.0 || number < 0.0 {
            return Err(node_code_range_error(
                rt,
                "ERR_OUT_OF_RANGE",
                &format!("The value of \"options.{name}\" is out of range"),
            ));
        }
    }
    let max_buffer = rt.object_get(*opts, "maxBuffer");
    if !matches!(max_buffer, Value::Undefined | Value::Null) {
        let Value::Number(number) = max_buffer else {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options.maxBuffer\" property must be of type number.",
                &max_buffer,
            ));
        };
        if number.is_nan() || number < 0.0 {
            return Err(node_code_range_error(
                rt,
                "ERR_OUT_OF_RANGE",
                "The value of \"options.maxBuffer\" is out of range",
            ));
        }
    }
    let kill_signal = rt.object_get(*opts, "killSignal");
    if !matches!(kill_signal, Value::Undefined | Value::Null) {
        let valid = match &kill_signal {
            Value::String(signal) => {
                crate::process::signal_number(&signal.to_ascii_uppercase()).is_some()
            }
            Value::Number(number) => {
                number.is_finite() && number.fract() == 0.0 && (1.0..=64.0).contains(number)
            }
            _ => {
                return Err(invalid_arg_type_error(
                    rt,
                    "The \"options.killSignal\" property must be of type string or number.",
                    &kill_signal,
                ));
            }
        };
        if !valid {
            return Err(node_code_type_error(
                rt,
                "ERR_UNKNOWN_SIGNAL",
                "Unknown signal",
            ));
        }
    }
    Ok(())
}

fn is_child_stdio_source(rt: &Runtime, value: &Value) -> bool {
    matches!(value, Value::Object(source)
        if matches!(rt.object_get(*source, "__child_readbuf"), Value::Object(_)))
}

fn is_child_stdio_sink(rt: &Runtime, value: &Value) -> bool {
    matches!(value, Value::Object(sink)
        if matches!(rt.object_get(*sink, "__child_id"), Value::Number(_))
            && matches!(rt.object_get(*sink, "writable"), Value::Boolean(true))
            && matches!(rt.object_get(*sink, "readable"), Value::Boolean(false)))
}

fn read_sync_stdio_config(rt: &Runtime, opts: Option<&Value>) -> crate::spawn::SyncStdioConfig {
    let Some(Value::Object(opts)) = opts else {
        return crate::spawn::SyncStdioConfig::PIPED;
    };
    let mode = |value: Value| match value {
        Value::String(name) if name.as_str() == "inherit" => crate::spawn::SyncStdio::Inherit,
        Value::String(name) if name.as_str() == "ignore" => crate::spawn::SyncStdio::Ignore,
        _ => crate::spawn::SyncStdio::Pipe,
    };
    let stdio = rt.object_get(*opts, "stdio");
    match stdio {
        Value::String(_) => {
            let entry = mode(stdio);
            crate::spawn::SyncStdioConfig {
                stdin: entry,
                stdout: entry,
                stderr: entry,
            }
        }
        Value::Object(entries) => crate::spawn::SyncStdioConfig {
            stdin: mode(rt.object_get(entries, "0")),
            stdout: mode(rt.object_get(entries, "1")),
            stderr: mode(rt.object_get(entries, "2")),
        },
        _ => crate::spawn::SyncStdioConfig::PIPED,
    }
}

fn normalize_execfile_overloads(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(Option<ObjectRef>, Value, Option<Value>), RuntimeError> {
    let Some(second) = args.get(1) else {
        return Ok((None, Value::Undefined, None));
    };

    if rt.is_callable(second) {
        return Ok((None, Value::Undefined, Some(second.clone())));
    }
    let second_is_array = is_argument_array(rt, second)?;
    let opts_idx = match second {
        Value::Object(_) if second_is_array => 2,
        Value::Object(object) if !rt.is_callable(&Value::Object(*object)) => 1,
        Value::Undefined | Value::Null => 2,
        value => {
            return Err(invalid_arg_type_error(
                rt,
                "The \"args\" argument must be of type object.",
                value,
            ));
        }
    };
    let callback_idx = if let Some(options) = args.get(opts_idx) {
        if rt.is_callable(options) {
            opts_idx
        } else {
            let valid_options = matches!(options, Value::Undefined | Value::Null)
                || matches!(options, Value::Object(object)
                if !rt.is_callable(&Value::Object(*object))
                    && !is_argument_array(rt, options)?);
            if !valid_options {
                return Err(invalid_arg_type_error(
                    rt,
                    "The \"options\" argument must be of type object.",
                    options,
                ));
            }
            opts_idx + 1
        }
    } else {
        opts_idx + 1
    };
    if let Some(callback) = args.get(callback_idx) {
        if !matches!(callback, Value::Undefined | Value::Null) && !rt.is_callable(callback) {
            return Err(invalid_arg_type_error(
                rt,
                "The \"callback\" argument must be of type function.",
                callback,
            ));
        }
    }
    let argv = match second {
        Value::Object(object) if second_is_array => Some(*object),
        _ => None,
    };
    let options = args
        .get(opts_idx)
        .filter(|value| !rt.is_callable(value))
        .cloned()
        .unwrap_or(Value::Undefined);
    let callback = args
        .get(callback_idx)
        .filter(|value| rt.is_callable(value))
        .cloned();
    Ok((argv, options, callback))
}

fn read_spawn_argv0(
    rt: &mut Runtime,
    opts: Option<&Value>,
) -> Result<Option<String>, RuntimeError> {
    let Some(Value::Object(opts)) = opts else {
        return Ok(None);
    };
    match rt.object_get(*opts, "argv0") {
        Value::Undefined | Value::Null => Ok(None),
        Value::String(value) => Ok(Some(value.to_string())),
        value => Err(invalid_arg_type_error(
            rt,
            "The \"options.argv0\" property must be of type string.",
            &value,
        )),
    }
}

fn copy_child_process_shape(rt: &mut Runtime, target: ObjectRef, spawned: ObjectRef) {
    for name in [
        "pid",
        "stdin",
        "stdout",
        "stderr",
        "stdio",
        "kill",
        "ref",
        "unref",
        "__child_id",
    ] {
        let value = rt.object_get(spawned, name);
        if !matches!(value, Value::Undefined) {
            if name.starts_with("__") {
                rt.set_engine_sentinel(target, name, value);
            } else {
                rt.object_set(target, name.into(), value);
            }
        }
    }
}

fn read_timeout_ms(rt: &Runtime, opts: Option<&Value>) -> Option<u64> {
    let Some(Value::Object(opts_obj)) = opts else {
        return None;
    };
    match rt.object_get(*opts_obj, "timeout") {
        Value::Number(n) if n.is_finite() && n > 0.0 => Some(n as u64),
        _ => None,
    }
}

fn read_kill_signal(rt: &Runtime, opts: Option<&Value>) -> Option<String> {
    let Some(Value::Object(opts_obj)) = opts else {
        return None;
    };
    match rt.object_get(*opts_obj, "killSignal") {
        Value::String(s) => Some(s.to_string()),
        Value::Number(number) if number.is_finite() && number.fract() == 0.0 => {
            const SIGNAL_NAMES: &[&str] = &[
                "SIGHUP",
                "SIGINT",
                "SIGQUIT",
                "SIGILL",
                "SIGTRAP",
                "SIGABRT",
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
                "SIGTTIN",
                "SIGTTOU",
                "SIGIO",
                "SIGXCPU",
                "SIGXFSZ",
                "SIGVTALRM",
                "SIGPROF",
                "SIGWINCH",
                "SIGUSR1",
                "SIGUSR2",
            ];
            SIGNAL_NAMES
                .iter()
                .find(|name| crate::process::signal_number(name) == Some(number as i32))
                .map(|name| (*name).to_string())
        }
        _ => None,
    }
}

fn read_abort_signal(rt: &Runtime, opts: Option<&Value>) -> Option<ObjectRef> {
    let Some(Value::Object(opts_obj)) = opts else {
        return None;
    };
    match rt.object_get(*opts_obj, "signal") {
        Value::Object(sig) if rt.obj(sig).has_own_str("aborted") => Some(sig),
        _ => None,
    }
}

fn make_abort_error(rt: &mut Runtime, cause: Value) -> Value {
    let err =
        rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "The operation was aborted")
            .unwrap_or_else(|| rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary()));
    rt.object_set(err, "name".into(), js_string("AbortError"));
    rt.object_set(err, "code".into(), js_string("ABORT_ERR"));
    if !matches!(cause, Value::Undefined) {
        rt.object_set(err, "cause".into(), cause);
    }
    Value::Object(err)
}

fn emit_fork_abort(rt: &mut Runtime, child: ObjectRef, signal: &str, cause: Value) {
    crate::ipc::kill_fork_child(rt, child, signal);
    let err = make_abort_error(rt, cause);
    crate::net::net_emit(rt, child, "error", vec![err]);
}

fn attach_fork_abort_signal(
    rt: &mut Runtime,
    child: ObjectRef,
    signal: Option<ObjectRef>,
    kill_signal: String,
) {
    let Some(signal_obj) = signal else {
        return;
    };
    let already_aborted = matches!(rt.object_get(signal_obj, "aborted"), Value::Boolean(true));
    if already_aborted {
        let cause = rt.object_get(signal_obj, "reason");
        rt.enqueue_macrotask_rooted(
            "child_process.fork abort",
            vec![child, signal_obj],
            move |rt| {
                emit_fork_abort(rt, child, &kill_signal, cause.clone());
                Ok(())
            },
        );
        return;
    }
    let abort_signal_name = kill_signal.clone();
    let on_abort = make_callable_rooted(
        rt,
        "forkAbortSignal",
        vec![child, signal_obj],
        move |rt, _args| {
            let cause = rt.object_get(signal_obj, "reason");
            emit_fork_abort(rt, child, &abort_signal_name, cause);
            Ok(Value::Undefined)
        },
    );
    let add = rt.object_get(signal_obj, "addEventListener");
    if rt.is_callable(&add) {
        let _ = rt.call_function(
            add,
            Value::Object(signal_obj),
            vec![js_string("abort"), Value::Object(on_abort)],
        );
    }
    let cleanup = make_callable_rooted(
        rt,
        "forkAbortSignalCleanup",
        vec![signal_obj, on_abort],
        move |rt, _args| {
            let remove = rt.object_get(signal_obj, "removeEventListener");
            if rt.is_callable(&remove) {
                let _ = rt.call_function(
                    remove,
                    Value::Object(signal_obj),
                    vec![js_string("abort"), Value::Object(on_abort)],
                );
            }
            Ok(Value::Undefined)
        },
    );
    let once = rt.object_get(child, "once");
    if rt.is_callable(&once) {
        let _ = rt.call_function(
            once,
            Value::Object(child),
            vec![js_string("exit"), Value::Object(cleanup)],
        );
    }
}

fn emit_spawn_abort(rt: &mut Runtime, child: ObjectRef, kill_signal: &str, cause: Value) {
    let kill = rt.object_get(child, "kill");
    if rt.is_callable(&kill) {
        let _ = rt.call_function(kill, Value::Object(child), vec![js_string(kill_signal)]);
    }
    let error = make_abort_error(rt, cause);
    crate::net::net_emit(rt, child, "error", vec![error]);
}

fn attach_spawn_abort_signal(
    rt: &mut Runtime,
    child: ObjectRef,
    signal: Option<ObjectRef>,
    kill_signal: String,
) {
    let Some(signal_obj) = signal else {
        return;
    };
    if matches!(rt.object_get(signal_obj, "aborted"), Value::Boolean(true)) {
        let cause = rt.object_get(signal_obj, "reason");
        rt.enqueue_macrotask_rooted(
            "child_process.spawn abort",
            vec![child, signal_obj],
            move |rt| {
                emit_spawn_abort(rt, child, &kill_signal, cause.clone());
                Ok(())
            },
        );
        return;
    }
    let abort_kill_signal = kill_signal.clone();
    let on_abort = make_callable_rooted(
        rt,
        "spawnAbortSignal",
        vec![child, signal_obj],
        move |rt, _args| {
            let cause = rt.object_get(signal_obj, "reason");
            emit_spawn_abort(rt, child, &abort_kill_signal, cause);
            Ok(Value::Undefined)
        },
    );
    let add = rt.object_get(signal_obj, "addEventListener");
    if rt.is_callable(&add) {
        let _ = rt.call_function(
            add,
            Value::Object(signal_obj),
            vec![js_string("abort"), Value::Object(on_abort)],
        );
    }
    let cleanup = make_callable_rooted(
        rt,
        "spawnAbortSignalCleanup",
        vec![signal_obj, on_abort],
        move |rt, _args| {
            let remove = rt.object_get(signal_obj, "removeEventListener");
            if rt.is_callable(&remove) {
                let _ = rt.call_function(
                    remove,
                    Value::Object(signal_obj),
                    vec![js_string("abort"), Value::Object(on_abort)],
                );
            }
            Ok(Value::Undefined)
        },
    );
    let once = rt.object_get(child, "once");
    if rt.is_callable(&once) {
        let _ = rt.call_function(
            once,
            Value::Object(child),
            vec![js_string("exit"), Value::Object(cleanup)],
        );
    }
}

pub fn install(rt: &mut Runtime) {
    let ns = new_object(rt);

    register_method(rt, ns, "execSync", |rt, args| {
        let command = child_entry_string(rt, args.first(), "command")?;
        validate_child_command(rt, &command)?;
        let shell_target = child_shell_target(rt, args.get(1));
        crate::spawn::require_spawn(rt, &shell_target)?;
        let options = own_child_options(rt, args.get(1))?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_launch_strings(rt, &[], opts)?;
        let cwd = read_cwd(rt, opts)?;
        let env = read_env(rt, opts);
        let input = read_input_bytes(rt, opts);
        let timeout_ms = read_timeout_ms(rt, opts);
        let kill_signal = read_kill_signal(rt, opts);
        let stdio = read_sync_stdio_config(rt, opts);
        let max_buffer = read_max_buffer(rt, opts);
        let shell_option = match &options {
            Value::Object(options) => rt.object_get(*options, "shell"),
            _ => Value::Undefined,
        };
        let shell_path = match shell_option {
            Value::String(shell) => Some(shell.to_string()),
            _ => None,
        };
        let o = crate::spawn::run_sync_with_options_argv0_shell_path(
            &command,
            &[],
            cwd.as_deref(),
            true,
            shell_path.as_deref(),
            timeout_ms,
            kill_signal.as_deref(),
            if env.is_empty() { None } else { Some(&env) },
            input.as_deref(),
            None,
            stdio,
        )
        .map_err(|error| {
            exec_sync_spawn_error(rt, shell_path.as_deref().unwrap_or("/bin/sh"), error)
        })?;
        if sync_output_exceeds_max_buffer(&o, max_buffer) {
            return Err(child_process_enobufs_error(
                rt, "/bin/sh", &o.stdout, &o.stderr,
            ));
        }
        if o.code != Some(0) {
            let code = o.code.unwrap_or(-1);
            return Err(exec_sync_failure_error(
                rt,
                shell_path.as_deref().unwrap_or("/bin/sh"),
                &command,
                code,
                o.signal.as_deref(),
                o.timed_out,
                o.pid,
                &o.stdout,
                &o.stderr,
            ));
        }
        Ok(sync_stdout_value(rt, &o.stdout, opts))
    });

    register_method(rt, ns, "spawnSync", |rt, args| {
        let command = child_entry_string(rt, args.first(), "file")?;
        validate_child_command(rt, &command)?;
        let spawn_target = child_spawn_target(rt, &command, args)?;
        crate::spawn::require_spawn(rt, &spawn_target)?;
        let (arglist, opts_idx) = parse_spawn_args_options_for(rt, args, true)?;
        let options = own_child_options(rt, args.get(opts_idx))?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_options(rt, opts, false)?;
        validate_child_launch_strings(rt, &arglist, opts)?;
        let cwd = read_cwd(rt, opts)?;
        let env = read_env(rt, opts);
        let input = read_input_bytes(rt, opts);
        let timeout_ms = read_timeout_ms(rt, opts);
        let kill_signal = read_kill_signal(rt, opts);
        let argv0 = read_spawn_argv0(rt, opts)?;
        let stdio = read_sync_stdio_config(rt, opts);

        let shell = match opts {
            Some(Value::Object(id)) => matches!(
                rt.object_get(*id, "shell"),
                Value::Boolean(true) | Value::String(_)
            ),
            _ => false,
        };
        let (run_command, run_args): (String, Vec<String>) = if shell {
            let full = if arglist.is_empty() {
                command.clone()
            } else {
                format!("{} {}", command, arglist.join(" "))
            };
            (full, Vec::new())
        } else {
            (command.clone(), arglist.clone())
        };
        let opts_val = Some(options.clone());
        let result = new_object(rt);
        let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
        match crate::spawn::run_sync_with_options_argv0(
            &run_command,
            &run_args,
            cwd.as_deref(),
            shell,
            timeout_ms,
            kill_signal.as_deref(),
            if env.is_empty() { None } else { Some(&env) },
            input.as_deref(),
            argv0.as_deref(),
            stdio,
        ) {
            Ok(o) => {
                rt.object_set(
                    result,
                    "status".into(),
                    match o.code {
                        Some(c) => Value::Number(c as f64),
                        None => Value::Null,
                    },
                );

                let stdout_val = sync_stdout_value(rt, &o.stdout, opts_val.as_ref());
                let stderr_val = sync_stdout_value(rt, &o.stderr, opts_val.as_ref());
                rt.object_set(result, "stdout".into(), stdout_val.clone());
                rt.object_set(result, "stderr".into(), stderr_val.clone());
                let output = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
                rt.object_set(output, "0".into(), Value::Null);
                rt.object_set(output, "1".into(), stdout_val);
                rt.object_set(output, "2".into(), stderr_val);
                rt.object_set(output, "length".into(), Value::Number(3.0));
                rt.object_set(result, "output".into(), Value::Object(output));
                rt.object_set(
                    result,
                    "pid".into(),
                    o.pid
                        .map(|pid| Value::Number(pid as f64))
                        .unwrap_or(Value::Number(0.0)),
                );
                rt.object_set(
                    result,
                    "signal".into(),
                    o.signal
                        .as_ref()
                        .map(|s| {
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                s.clone(),
                            )))
                        })
                        .unwrap_or(Value::Null),
                );
                if o.timed_out {
                    let err = rusty_js_runtime::intrinsics::make_error_instance(
                        rt,
                        "Error",
                        "spawnSync ETIMEDOUT",
                    )
                    .map(Value::Object)
                    .unwrap_or_else(|| js_string("spawnSync ETIMEDOUT"));
                    if let Value::Object(error) = err {
                        mark_node_code_error(rt, error, "ETIMEDOUT");
                        #[cfg(unix)]
                        rt.object_set(
                            error,
                            "errno".into(),
                            Value::Number(-(libc::ETIMEDOUT as f64)),
                        );
                    }
                    rt.object_set(result, "error".into(), err);
                }

                if sync_output_exceeds_max_buffer(&o, read_max_buffer(rt, opts_val.as_ref())) {
                    let cmd = if shell { "/bin/sh" } else { command.as_str() };
                    let err = enobufs_error_value(rt, cmd);
                    rt.object_set(result, "error".into(), err);
                    rt.object_set(result, "status".into(), Value::Null);
                    rt.object_set(result, "signal".into(), js_string("SIGTERM"));
                }
            }
            Err(e) => {

                rt.object_set(result, "status".into(), Value::Null);
                rt.object_set(result, "signal".into(), Value::Null);
                rt.object_set(result, "pid".into(), Value::Number(0.0));
                rt.object_set(result, "output".into(), Value::Null);
                let is_enoent =
                    e.contains("No such file") || e.contains("os error 2") || e.contains("ENOENT");
                let err_val = if is_enoent {
                    let msg = format!("spawnSync {run_command} ENOENT");
                    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &msg) {
                        Some(id) => {
                            rt.object_set(id, "code".into(), js_string("ENOENT"));
                            rt.object_set(id, "errno".into(), Value::Number(-2.0));
                            rt.object_set(
                                id,
                                "syscall".into(),
                                js_string(&format!("spawnSync {run_command}")),
                            );
                            rt.object_set(id, "path".into(), js_string(&run_command));
                            let spawnargs = rt.alloc_object(Object::new_array());
                            for (index, arg) in run_args.iter().enumerate() {
                                rt.object_set(spawnargs, index.to_string(), js_string(arg));
                            }
                            rt.object_set(
                                spawnargs,
                                "length".into(),
                                Value::Number(run_args.len() as f64),
                            );
                            rt.object_set(id, "spawnargs".into(), Value::Object(spawnargs));
                            Value::Object(id)
                        }
                        None => js_string(&msg),
                    }
                } else {
                    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &e) {
                        Some(id) => Value::Object(id),
                        None => js_string(&e),
                    }
                };
                rt.object_set(result, "error".into(), err_val);
            }
        }
        Ok(Value::Object(result))
    });

    let raw_spawn_sync = rt.object_get(ns, "spawnSync");
    rt.engine_helpers.insert(
        "__cruft_child_process_spawn_sync_raw".into(),
        raw_spawn_sync,
    );
    let internal_child_process = make_internal_child_process_module(rt);
    crate::register::register_method_rooted(
        rt,
        ns,
        "spawnSync",
        vec![internal_child_process],
        move |rt, args| {
            let command = args.first().cloned().unwrap_or(Value::Undefined);
            let command_text = match &command {
                Value::String(text) => text.to_string(),
                _ => {
                    return rt.call_function(
                        rt.engine_helpers
                            .get("__cruft_child_process_spawn_sync_raw")
                            .cloned()
                            .unwrap_or(Value::Undefined),
                        Value::Undefined,
                        args.to_vec(),
                    )
                }
            };
            let (arglist, opts_idx) = parse_spawn_args_options_for(rt, args, true)?;
            let options = args.get(opts_idx).cloned().unwrap_or(Value::Undefined);
            let shell_value = match &options {
                Value::Object(options) => rt
                    .obj(*options)
                    .get_own("shell")
                    .and_then(|descriptor| descriptor.getter.clone())
                    .map(|getter| rt.call_function(getter, Value::Object(*options), Vec::new()))
                    .transpose()?
                    .unwrap_or_else(|| rt.object_get(*options, "shell")),
                _ => Value::Undefined,
            };
            let shell = matches!(shell_value, Value::Boolean(true) | Value::String(_));
            if shell && !arglist.is_empty() {
                emit_shell_args_warning(rt)?;
            }
            let platform = match crate::process::canonical_process(rt) {
                Value::Object(process) => {
                    let value = rt
                        .obj(process)
                        .get_own("platform")
                        .and_then(|descriptor| descriptor.getter.clone())
                        .map(|getter| rt.call_function(getter, Value::Object(process), Vec::new()))
                        .transpose()?
                        .unwrap_or_else(|| rt.object_get(process, "platform"));
                    match value {
                        Value::String(platform) => platform.to_string(),
                        _ => String::new(),
                    }
                }
                _ => String::new(),
            };
            let comspec = match crate::process::canonical_process(rt) {
                Value::Object(process) => match rt.object_get(process, "env") {
                    Value::Object(env) => match rt.object_get(env, "comspec") {
                        Value::String(shell) if !shell.is_empty() => Some(shell.to_string()),
                        _ => match rt.object_get(env, "ComSpec") {
                            Value::String(shell) if !shell.is_empty() => Some(shell.to_string()),
                            _ => None,
                        },
                    },
                    _ => None,
                },
                _ => None,
            };
            let default_shell = match platform.as_str() {
                "android" => "/system/bin/sh",
                "win32" => comspec.as_deref().unwrap_or("cmd.exe"),
                _ => "/bin/sh",
            };
            let file = match &shell_value {
                Value::String(shell) => shell.as_str(),
                Value::Boolean(true) => default_shell,
                _ => command_text.as_str(),
            };
            let cmd_shell = file.rsplit(['/', '\\']).next().is_some_and(|name| {
                name.eq_ignore_ascii_case("cmd") || name.eq_ignore_ascii_case("cmd.exe")
            });
            let plan_args = if shell {
                let command_line = if arglist.is_empty() {
                    command_text.clone()
                } else {
                    format!("{} {}", command_text, arglist.join(" "))
                };
                if platform == "win32" && cmd_shell {
                    vec![
                        file.to_string(),
                        "/d".to_string(),
                        "/s".to_string(),
                        "/c".to_string(),
                        format!("\"{command_line}\""),
                    ]
                } else {
                    vec![file.to_string(), "-c".to_string(), command_line]
                }
            } else {
                let mut values = vec![file.to_string()];
                values.extend(arglist.iter().cloned());
                values
            };
            let to_array = |rt: &mut Runtime, values: &[String]| {
                let array = rt.alloc_object(Object::new_array());
                for (index, value) in values.iter().enumerate() {
                    rt.object_set(array, index.to_string(), js_string(value));
                }
                rt.object_set(array, "length".into(), Value::Number(values.len() as f64));
                Value::Object(array)
            };
            let plan = new_object(rt);
            let plan_args = to_array(rt, &plan_args);
            let raw_args = to_array(rt, &arglist);
            let normalized_kill_signal = match &options {
                Value::Object(options) => match rt.object_get(*options, "killSignal") {
                    Value::String(signal) => {
                        crate::process::signal_number(&signal.to_ascii_uppercase())
                            .map(|number| Value::Number(number as f64))
                            .unwrap_or_else(|| Value::String(signal))
                    }
                    value => value,
                },
                _ => Value::Undefined,
            };
            rt.object_set(plan, "file".into(), js_string(file));
            rt.object_set(plan, "args".into(), plan_args);
            rt.object_set(plan, "shell".into(), shell_value.clone());
            rt.object_set(plan, "killSignal".into(), normalized_kill_signal);
            rt.object_set(plan, "windowsHide".into(), Value::Boolean(false));
            rt.object_set(
                plan,
                "windowsVerbatimArguments".into(),
                Value::Boolean(platform == "win32" && cmd_shell),
            );
            rt.object_set(plan, "__cruft_command".into(), command);
            rt.object_set(plan, "__cruft_argv".into(), raw_args);
            rt.object_set(plan, "__cruft_options".into(), options);
            let adapter = rt.object_get(internal_child_process, "spawnSync");
            rt.call_function(
                adapter,
                Value::Object(internal_child_process),
                vec![Value::Object(plan)],
            )
        },
    );

    register_method(rt, ns, "spawn", |rt, args| {
        let command = child_entry_string(rt, args.first(), "file")?;
        validate_child_command(rt, &command)?;
        let spawn_target = child_spawn_target(rt, &command, args)?;
        crate::spawn::require_spawn(rt, &spawn_target)?;
        let (arglist, opts_idx) = parse_spawn_args_options(rt, args)?;
        let options = own_child_options(rt, args.get(opts_idx))?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_identity_options(rt, opts)?;
        validate_child_options(rt, opts, true)?;
        validate_child_launch_strings(rt, &arglist, opts)?;
        validate_serialization_option(rt, opts)?;
        validate_spawn_stdio_ipc(rt, opts)?;
        let abort_signal = signal_option(rt, opts)?;
        let timeout_ms = read_timeout_ms(rt, opts);
        let kill_signal = read_kill_signal(rt, opts);
        let credentials = read_child_credentials(rt, opts);
        let (cwd, env, shell, stdio) = read_opts(rt, opts)?;
        if shell && !arglist.is_empty() {
            emit_shell_args_warning(rt)?;
        }
        if !shell && read_stdio_has_ipc(rt, opts) {
            let current_exe = std::env::current_exe()
                .ok()
                .and_then(|p| p.to_str().map(|s| s.to_string()));

            let fork_plan = spawn_ipc_fork_plan(&arglist);
            if current_exe.as_deref() == Some(command.as_str()) && fork_plan.is_some() {
                let (exec_argv, module, child_args) = fork_plan.unwrap();
                let advanced_serialization = matches!(
                    opts,
                    Some(Value::Object(options))
                        if matches!(rt.object_get(*options, "serialization"), Value::String(ref value) if value.as_str() == "advanced")
                );
                let spawn_stdio = read_fork_stdio_plan(rt, opts);
                let child = crate::ipc::fork_child(
                    rt,
                    &module,
                    &child_args,
                    cwd.as_deref(),
                    &env,
                    &exec_argv,
                    false,
                    spawn_stdio,
                    advanced_serialization,
                    None,
                    None,
                )?;
                install_fork_signal_kill(rt, child);
                return Ok(Value::Object(child));
            }
        }
        let child = match crate::spawn::spawn_child(
            rt,
            &command,
            &arglist,
            cwd.as_deref(),
            if env.is_empty() { None } else { Some(&env) },
            shell,
            false,
            None,
            timeout_ms,
            kill_signal.as_deref(),
            credentials,
            stdio,
        ) {
            Ok(c) => c,

            Err(e) if is_spawn_enoent(&e) => failed_spawn_child(rt, &command, "ENOENT", -2),
            Err(e) => match spawn_fd_exhaustion(&e) {
                Some((code, errno)) => {
                    failed_spawn_child_with_stdio(rt, &command, code, errno, false)
                }
                None => return Err(e),
            },
        };
        attach_spawn_abort_signal(
            rt,
            child,
            abort_signal,
            kill_signal.unwrap_or_else(|| "SIGTERM".into()),
        );
        Ok(Value::Object(child))
    });

    register_method(rt, ns, "exec", |rt, args| {
        let command = child_entry_string(rt, args.first(), "command")?;
        let callback_only = args.get(1).filter(|value| rt.is_callable(value));
        let cb = callback_only
            .cloned()
            .or_else(|| args.iter().rev().cloned().find(|v| rt.is_callable(v)));
        let options = own_child_options(
            rt,
            if callback_only.is_some() {
                None
            } else {
                args.get(1)
            },
        )?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_command(rt, &command)?;
        let shell_target = child_shell_target(rt, Some(&options));
        crate::spawn::require_spawn(rt, &shell_target)?;
        validate_child_launch_strings(rt, &[], opts)?;
        let (cwd, env, _shell, _) = read_opts(rt, opts)?;
        let timeout_ms = read_timeout_ms(rt, opts);
        let kill_signal = read_kill_signal(rt, opts);
        let signal = signal_option(rt, opts)?;
        let (signal_state, completion) = prepare_exec_completion(rt, cb);
        let _state_root = rt.push_temporary_value_roots(&[Value::Object(signal_state)]);
        let _callback_root = rt.push_temporary_value_roots(completion.as_slice());
        let child = crate::spawn::spawn_child(
            rt,
            &command,
            &[],
            cwd.as_deref(),
            if env.is_empty() { None } else { Some(&env) },
            true,
            true,
            completion.clone(),
            timeout_ms,
            kill_signal.as_deref(),
            None,
            crate::spawn::StdioConfig::PIPED,
        )?;
        attach_exec_completion_abort(rt, child, signal, signal_state, completion.clone())?;
        if let Some(Value::Object(completion)) = completion {
            let listener = Value::Object(make_callable_rooted(
                rt,
                "execErrorCompletion",
                vec![completion],
                move |rt, error_args| {
                    let error = error_args.first().cloned().unwrap_or(Value::Undefined);
                    rt.call_function(
                        Value::Object(completion),
                        Value::Undefined,
                        vec![error, js_string(""), js_string("")],
                    )
                },
            ));
            let on = rt.object_get(child, "on");
            rt.call_function(on, Value::Object(child), vec![js_string("error"), listener])?;
        }
        Ok(Value::Object(child))
    });

    register_method(rt, ns, "execFile", |rt, args| {
        let (argv, options, cb) = normalize_execfile_overloads(rt, args)?;
        let file = child_entry_string(rt, args.first(), "file")?;
        let arglist = match argv {
            Some(array) => read_argv_array(rt, array)?,
            None => Vec::new(),
        };
        let options = own_child_options(rt, Some(&options))?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_command(rt, &file)?;
        crate::spawn::require_spawn(rt, &file)?;
        validate_child_launch_strings(rt, &arglist, opts)?;
        let signal = signal_option(rt, opts)?;
        let (cwd, env, shell, _) = read_opts(rt, opts)?;
        if shell && !arglist.is_empty() {
            emit_shell_args_warning(rt)?;
        }
        let (signal_state, cb) = prepare_exec_completion(rt, cb);
        let _state_root = rt.push_temporary_value_roots(&[Value::Object(signal_state)]);
        let _callback_root = rt.push_temporary_value_roots(cb.as_slice());
        let child = match crate::spawn::spawn_child(
            rt,
            &file,
            &arglist,
            cwd.as_deref(),
            if env.is_empty() { None } else { Some(&env) },
            shell,
            true,
            cb.clone(),
            read_timeout_ms(rt, opts),
            read_kill_signal(rt, opts).as_deref(),
            None,
            crate::spawn::StdioConfig::PIPED,
        ) {
            Ok(child) => child,
            Err(err) if is_spawn_enoent(&err) => failed_execfile_child(rt, &file, cb.clone()),
            Err(err) => return Err(err),
        };
        attach_exec_completion_abort(rt, child, signal, signal_state, cb)?;
        Ok(Value::Object(child))
    });

    attach_exec_promisify(rt, ns, "exec");
    attach_exec_promisify(rt, ns, "execFile");

    register_method(rt, ns, "execFileSync", |rt, args| {
        let file = child_entry_string(rt, args.first(), "file")?;
        validate_child_command(rt, &file)?;
        if let Some(value) = args.get(1) {
            if !matches!(value, Value::Undefined | Value::Null | Value::Object(_)) {
                return Err(invalid_arg_type_error(
                    rt,
                    "The \"args\" argument must be of type object.",
                    value,
                ));
            }
        }
        crate::spawn::require_spawn(rt, &file)?;
        let (arglist, opts_idx) = parse_spawn_args_options_for(rt, args, true)?;
        let options = own_child_options(rt, args.get(opts_idx))?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_command(rt, &file)?;
        validate_child_launch_strings(rt, &arglist, opts)?;
        let cwd = read_cwd(rt, opts)?;
        let env = read_env(rt, opts);
        let input = read_input_bytes(rt, opts);
        let timeout_ms = read_timeout_ms(rt, opts);
        let kill_signal = read_kill_signal(rt, opts);
        let stdio = read_sync_stdio_config(rt, opts);
        let max_buffer = read_max_buffer(rt, opts);
        let shell_option = match &options {
            Value::Object(options) => rt.object_get(*options, "shell"),
            _ => Value::Undefined,
        };
        let shell_path = match &shell_option {
            Value::String(shell) => Some(shell.to_string()),
            _ => None,
        };
        let shell = matches!(shell_option, Value::Boolean(true) | Value::String(_));
        if shell && !arglist.is_empty() {
            emit_shell_args_warning(rt)?;
        }
        let shell_command = if shell {
            std::iter::once(file.as_str())
                .chain(arglist.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            file.clone()
        };
        let shell_args = if shell { Vec::new() } else { arglist.clone() };
        let o = crate::spawn::run_sync_with_options_argv0_shell_path(
            &shell_command,
            &shell_args,
            cwd.as_deref(),
            shell,
            shell_path.as_deref(),
            timeout_ms,
            kill_signal.as_deref(),
            if env.is_empty() { None } else { Some(&env) },
            input.as_deref(),
            None,
            stdio,
        )
        .map_err(|error| {
            exec_sync_spawn_error(rt, shell_path.as_deref().unwrap_or(&file), error)
        })?;
        if sync_output_exceeds_max_buffer(&o, max_buffer) {
            return Err(child_process_enobufs_error(rt, &file, &o.stdout, &o.stderr));
        }
        if o.code != Some(0) {
            let display_command = std::iter::once(file.as_str())
                .chain(arglist.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" ");
            return Err(exec_sync_failure_error(
                rt,
                shell_path.as_deref().unwrap_or(&file),
                &display_command,
                o.code.unwrap_or(-1),
                o.signal.as_deref(),
                o.timed_out,
                o.pid,
                &o.stdout,
                &o.stderr,
            ));
        }
        Ok(sync_stdout_value(rt, &o.stdout, opts))
    });

    register_method(rt, ns, "fork", |rt, args| {
        let module_value = args.first().cloned().unwrap_or(Value::Undefined);
        let module = fork_module_path(rt, &module_value).ok_or_else(|| {
            invalid_arg_type_error(
                rt,
                "The \"modulePath\" argument must be of type string or an instance of Buffer or URL.",
                &module_value,
            )
        })?;
        let mut arglist = Vec::new();
        let opts_idx = match args.get(1) {
            None | Some(Value::Undefined | Value::Null) => 2,
            Some(Value::Object(arr))
                if !rt.is_callable(&Value::Object(*arr))
                    && is_argument_array(rt, &Value::Object(*arr))? =>
            {

                arglist = read_argv_array_for(rt, *arr, false)?;
                2
            }
            Some(Value::Object(object)) if !rt.is_callable(&Value::Object(*object)) => 1,
            Some(value) => {
                return Err(invalid_arg_type_error(
                    rt,
                    "The \"args\" argument must be an instance of Array.",
                    value,
                ))
            }
        };
        if let Some(value) = args.get(opts_idx) {
            let valid_options = matches!(value, Value::Undefined | Value::Null)
                || matches!(value, Value::Object(object)
                    if !rt.is_callable(&Value::Object(*object)) && !is_argument_array(rt, value)?);
            if !valid_options {
                return Err(invalid_arg_type_error(
                    rt,
                    "The \"options\" argument must be of type object.",
                    value,
                ));
            }
        }
        let options = own_child_options(rt, args.get(opts_idx))?;
        let _options_root = rt.push_temporary_value_roots(std::slice::from_ref(&options));
        let opts = Some(&options);
        validate_child_options(rt, opts, true)?;

        if module.contains('\0') {
            return Err(child_invalid_arg_value(
                rt,
                "modulePath",
                "must be a string, Uint8Array, or URL without null bytes",
                &module,
            ));
        }

        let nul_offset = read_fork_exec_argv(rt, opts).len() + 1;
        validate_child_args_nul(rt, &arglist, nul_offset)?;
        validate_child_launch_strings(rt, &arglist, opts)?;
        let cwd = read_cwd(rt, opts)?;
        let env = read_env(rt, opts);
        let kill_signal = read_kill_signal(rt, opts).unwrap_or_else(|| "SIGTERM".to_string());
        let timeout_ms = read_timeout_ms(rt, opts);
        let signal = signal_option(rt, opts)?;
        validate_fork_stdio_option(rt, opts)?;
        let silent = read_fork_silent(rt, opts);
        let fork_stdio = read_fork_stdio_plan(rt, opts);
        let fork_exec_argv = read_fork_exec_argv(rt, opts);

        let fork_target = match opts {
            Some(Value::Object(o)) => match rt.object_get(*o, "execPath") {
                Value::String(path) => path.as_str().to_string(),
                _ => child_current_exec_path(),
            },
            _ => child_current_exec_path(),
        };
        crate::spawn::require_spawn(rt, &fork_target)?;
        let child = crate::ipc::fork_child(
            rt,
            &module,
            &arglist,
            cwd.as_deref(),
            &env,
            &fork_exec_argv,
            silent,
            fork_stdio,
            false,
            timeout_ms,
            Some(&kill_signal),
        )?;
        install_fork_signal_kill(rt, child);
        attach_fork_abort_signal(rt, child, signal, kill_signal);
        Ok(Value::Object(child))
    });

    let child_process_ctor =
        crate::register::make_callable(rt, "ChildProcess", |rt, _a| Ok(rt.current_this()));
    let cp_proto = new_object(rt);
    rt.object_set(
        cp_proto,
        "constructor".into(),
        Value::Object(child_process_ctor),
    );
    register_method(rt, cp_proto, "spawn", |rt, args| {
        let Some(options) = args.first() else {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options\" argument must be of type object.",
                &Value::Undefined,
            ));
        };
        let Value::Object(options_obj) = options else {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options\" argument must be of type object.",
                options,
            ));
        };

        let has_ipc = match rt.object_get(*options_obj, "stdio") {
            Value::Object(stdio) if is_array_like(rt, &Value::Object(stdio)) => {
                (0..rt.array_length(stdio)).any(|index| {
                    matches!(rt.object_get(stdio, &index.to_string()), Value::String(ref s) if s.as_str() == "ipc")
                })
            }
            _ => false,
        };
        if has_ipc {
            let env_pairs = rt.object_get(*options_obj, "envPairs");
            if !matches!(env_pairs, Value::Undefined) && !is_array_like(rt, &env_pairs) {
                return Err(invalid_arg_type_error(
                    rt,
                    "The \"options.envPairs\" property must be an instance of Array.",
                    &env_pairs,
                ));
            }
        }

        let file = rt.object_get(*options_obj, "file");
        let Value::String(file_name) = file else {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options.file\" property must be of type string.",
                &file,
            ));
        };

        let env_pairs = rt.object_get(*options_obj, "envPairs");
        if !matches!(env_pairs, Value::Undefined) && !is_array_like(rt, &env_pairs) {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options.envPairs\" property must be an instance of Array.",
                &env_pairs,
            ));
        }

        let args_value = rt.object_get(*options_obj, "args");
        if !matches!(args_value, Value::Undefined) && !is_array_like(rt, &args_value) {
            return Err(invalid_arg_type_error(
                rt,
                "The \"options.args\" property must be an instance of Array.",
                &args_value,
            ));
        }

        let mut arglist = Vec::new();
        if let Value::Object(arr) = args_value {
            let len = rt.array_length(arr);
            for i in 0..len {
                if let Value::String(s) = rt.object_get(arr, &i.to_string()) {
                    arglist.push(s.as_str().to_string());
                }
            }
        }

        let cwd = match rt.object_get(*options_obj, "cwd") {
            Value::String(s) => Some(s.as_str().to_string()),
            _ => None,
        };
        crate::spawn::require_spawn(rt, file_name.as_str())?;
        let spawned = crate::spawn::spawn_child(
            rt,
            file_name.as_str(),
            &arglist,
            cwd.as_deref(),
            None,
            false,
            false,
            None,
            None,
            None,
            None,
            crate::spawn::StdioConfig::PIPED,
        )?;
        if let Value::Object(this) = rt.current_this() {
            copy_child_process_shape(rt, this, spawned);
        }
        Ok(Value::Undefined)
    });
    rt.object_set(
        child_process_ctor,
        "prototype".into(),
        Value::Object(cp_proto),
    );
    rt.engine_helpers.insert(
        "__cruft_child_process_prototype".into(),
        Value::Object(cp_proto),
    );
    rt.object_set(ns, "ChildProcess".into(), Value::Object(child_process_ctor));

    if let Some(Value::Object(internal)) = rt
        .engine_helpers
        .get("__cruft_internal_child_process")
        .cloned()
    {
        rt.object_set(
            internal,
            "ChildProcess".into(),
            Value::Object(child_process_ctor),
        );
    }
    register_method(rt, ns, "getValidStdio", |rt, args| {
        let stdio = args.first().cloned().unwrap_or(Value::Undefined);
        let sync = matches!(args.get(1), Some(Value::Boolean(true)));
        let result = new_object(rt);
        let output = rt.alloc_object(Object::new_array());
        let Value::Object(input) = stdio else {
            return match stdio {
                Value::String(ref value)
                    if matches!(value.as_str(), "pipe" | "inherit" | "ignore") =>
                {
                    rt.object_set(result, "stdio".into(), stdio.clone());
                    rt.object_set(result, "ipc".into(), Value::Undefined);
                    rt.object_set(result, "ipcFd".into(), Value::Undefined);
                    Ok(Value::Object(result))
                }
                _ => Err(node_code_type_error(
                    rt,
                    "ERR_INVALID_ARG_VALUE",
                    "The \"stdio\" option is invalid",
                )),
            };
        };
        let mut ipc = false;

        let process = rt
            .engine_helpers
            .get("__cruft_host_process")
            .cloned()
            .unwrap_or_else(|| rt.global_get("process"));
        let stdin = match process {
            Value::Object(id) => rt.object_get(id, "stdin"),
            _ => Value::Undefined,
        };
        let stdout = match process {
            Value::Object(id) => rt.object_get(id, "stdout"),
            _ => Value::Undefined,
        };
        let stderr = match process {
            Value::Object(id) => rt.object_get(id, "stderr"),
            _ => Value::Undefined,
        };
        for index in 0..std::cmp::max(3, rt.array_length(input)) {
            let value = rt.object_get(input, &index.to_string());
            if matches!(value, Value::String(ref s) if s.as_str() == "ipc") {
                if sync {

                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "Error",
                        "ERR_IPC_SYNC_FORK",
                        "IPC cannot be used with synchronous forks",
                    ));
                }
                if ipc {
                    return Err(node_code_type_error(
                        rt,
                        "ERR_IPC_ONE_PIPE",
                        "Child process can have only one IPC pipe",
                    ));
                }
                ipc = true;
            } else if matches!(value, Value::String(ref s) if !matches!(s.as_str(), "pipe" | "inherit" | "ignore"))
            {
                return Err(node_code_type_error(
                    rt,
                    "ERR_INVALID_SYNC_FORK_INPUT",
                    "Invalid stdio input",
                ));
            } else if !matches!(value, Value::Undefined | Value::String(_))
                && value != stdin
                && value != stdout
                && value != stderr
            {
                return Err(node_code_type_error(
                    rt,
                    "ERR_INVALID_ARG_VALUE",
                    "The \"stdio\" option is invalid",
                ));
            }
            let projected = if value == stdin {
                let o = new_object(rt);
                rt.object_set(o, "type".into(), js_string("fd"));
                rt.object_set(o, "fd".into(), Value::Number(0.0));
                Value::Object(o)
            } else if value == stdout {
                let o = new_object(rt);
                rt.object_set(o, "type".into(), js_string("fd"));
                rt.object_set(o, "fd".into(), Value::Number(1.0));
                Value::Object(o)
            } else if value == stderr {
                let o = new_object(rt);
                rt.object_set(o, "type".into(), js_string("fd"));
                rt.object_set(o, "fd".into(), Value::Number(2.0));
                Value::Object(o)
            } else {
                value.clone()
            };
            rt.object_set(output, index.to_string(), projected);
            rt.object_set(input, index.to_string(), value);
        }
        let output_len = std::cmp::max(3, rt.array_length(input));
        rt.object_set(output, "length".into(), Value::Number(output_len as f64));
        rt.object_set(result, "stdio".into(), Value::Object(output));
        rt.object_set(result, "ipc".into(), Value::Undefined);
        rt.object_set(result, "ipcFd".into(), Value::Undefined);
        Ok(Value::Object(result))
    });

    if let Some(Value::Object(internal)) = rt
        .engine_helpers
        .get("__cruft_internal_child_process")
        .cloned()
    {
        let get_valid_stdio = rt.object_get(ns, "getValidStdio");
        rt.object_set(internal, "getValidStdio".into(), get_valid_stdio);
    }

    register_method(rt, ns, "_forkChild", |_rt, _a| Ok(Value::Undefined));

    rt.define_global_property("child_process", Value::Object(ns));
}

fn read_fork_exec_argv(rt: &mut Runtime, opts: Option<&Value>) -> Vec<String> {
    let values = match opts {
        Some(Value::Object(opts)) => match rt.object_get(*opts, "execArgv") {
            Value::Object(values) => values,

            _ => match crate::process::canonical_process(rt) {
                Value::Object(process) => match rt.object_get(process, "execArgv") {
                    Value::Object(values) => values,
                    _ => return Vec::new(),
                },
                _ => return Vec::new(),
            },
        },
        _ => match crate::process::canonical_process(rt) {
            Value::Object(process) => match rt.object_get(process, "execArgv") {
                Value::Object(values) => values,
                _ => return Vec::new(),
            },
            _ => return Vec::new(),
        },
    };
    (0..rt.array_length(values))
        .filter_map(|index| match rt.object_get(values, &index.to_string()) {
            Value::String(value) => Some(value.as_str().to_string()),
            _ => None,
        })
        .collect()
}

fn child_cwd_option(rt: &mut Runtime, value: Value) -> Result<Option<String>, RuntimeError> {
    match value {

        Value::String(cwd) if cwd.is_empty() => Ok(None),
        Value::String(cwd) => Ok(Some(cwd.to_string())),
        Value::Object(url) => {
            let href = ["__url_href__", "href"].into_iter().find_map(|slot| {
                match rt.object_get(url, slot) {
                    Value::String(value) => Some(value.as_str().to_string()),
                    _ => None,
                }
            });
            let Some(href) = href else {
                return Ok(None);
            };
            if !href.starts_with("file:") {
                return Err(node_code_type_error(
                    rt,
                    "ERR_INVALID_URL_SCHEME",
                    "The URL must be of scheme file",
                ));
            }
            let Value::Object(url_module) = rt.global_get("url") else {
                return Err(RuntimeError::TypeError(
                    "node:url is unavailable while lowering child cwd".into(),
                ));
            };
            let file_url_to_path = rt.object_get(url_module, "fileURLToPath");
            let path = rt.call_function(
                file_url_to_path,
                Value::Object(url_module),
                vec![Value::Object(url)],
            )?;
            match path {
                Value::String(path) => Ok(Some(path.to_string())),
                _ => Err(RuntimeError::TypeError(
                    "node:url.fileURLToPath returned a non-string child cwd".into(),
                )),
            }
        }
        _ => Ok(None),
    }
}

fn read_opts(
    rt: &mut Runtime,
    opts: Option<&Value>,
) -> Result<
    (
        Option<String>,
        Vec<(String, String)>,
        bool,
        crate::spawn::StdioConfig,
    ),
    RuntimeError,
> {
    if let Some(Value::Object(o)) = opts {
        let cwd = child_cwd_option(rt, rt.object_get(*o, "cwd"))?;
        let env = read_env(rt, opts);
        let shell = matches!(rt.object_get(*o, "shell"), Value::Boolean(true));
        let stdio_all_ignore =
            matches!(rt.object_get(*o, "stdio"), Value::String(s) if s.as_str() == "ignore");
        let stdio_all_inherit =
            matches!(rt.object_get(*o, "stdio"), Value::String(s) if s.as_str() == "inherit");
        let is_ignore = |name: &str| {
            stdio_all_ignore
                || matches!(rt.object_get(*o, name), Value::String(s) if s.as_str() == "ignore")
        };

        let stdio_entry_mode = |index: &str, mode: &str| {
            matches!(
                rt.object_get(*o, "stdio"),
                Value::Object(entries)
                    if matches!(rt.object_get(entries, index), Value::String(value) if value.as_str() == mode)
            )
        };
        let stdio = crate::spawn::StdioConfig {
            stdin_ignore: is_ignore("stdin") || stdio_entry_mode("0", "ignore"),
            stdout_ignore: is_ignore("stdout") || stdio_entry_mode("1", "ignore"),
            stderr_ignore: is_ignore("stderr") || stdio_entry_mode("2", "ignore"),
            stdin_inherit: stdio_all_inherit || stdio_entry_mode("0", "inherit"),
            stdout_inherit: stdio_all_inherit || stdio_entry_mode("1", "inherit"),
            stderr_inherit: stdio_all_inherit || stdio_entry_mode("2", "inherit"),
            stdin_source: match rt.object_get(*o, "stdio") {
                Value::Object(arr) => match rt.object_get(arr, "0") {
                    Value::Object(source) if is_child_stdio_source(rt, &Value::Object(source)) => {
                        Some(source)
                    }
                    _ => None,
                },
                _ => None,
            },
            stdout_socket: match rt.object_get(*o, "stdio") {
                Value::Object(arr) => match rt.object_get(arr, "1") {
                    Value::Object(socket)
                        if matches!(rt.object_get(socket, "__net_stream_id"), Value::Number(_)) =>
                    {
                        Some(socket)
                    }
                    _ => None,
                },
                _ => None,
            },
            stdout_child_stdin: match rt.object_get(*o, "stdio") {
                Value::Object(arr) => match rt.object_get(arr, "1") {
                    Value::Object(sink) if is_child_stdio_sink(rt, &Value::Object(sink)) => {
                        Some(sink)
                    }
                    _ => None,
                },
                _ => None,
            },
        };
        Ok((cwd, env, shell, stdio))
    } else {

        Ok((
            None,
            read_env(rt, None),
            false,
            crate::spawn::StdioConfig::PIPED,
        ))
    }
}

fn read_fork_silent(rt: &Runtime, opts: Option<&Value>) -> bool {
    let Some(Value::Object(opts_obj)) = opts else {
        return false;
    };
    matches!(rt.object_get(*opts_obj, "silent"), Value::Boolean(true))
}

pub(crate) fn read_fork_stdio_plan(
    rt: &mut Runtime,
    opts: Option<&Value>,
) -> Option<crate::ipc::ForkStdioPlan> {
    let Some(Value::Object(options)) = opts else {
        return None;
    };
    if matches!(rt.object_get(*options, "stdio"), Value::String(ref value) if value.as_str() == "pipe")
    {
        return Some(crate::ipc::ForkStdioPlan {
            stdin_inherit: false,
            stdout_ignore: false,
            stdout_inherit: false,
            stderr_pipe: true,
            stderr_inherit: false,
            extra_input_pipes: Vec::new(),
            extra_listener_handles: Vec::new(),
        });
    }
    let Value::Object(entries) = rt.object_get(*options, "stdio") else {
        return None;
    };
    let mut plan = crate::ipc::ForkStdioPlan::default();
    let mut custom = false;
    for index in 0..rt.array_length(entries) {
        match rt.object_get(entries, &index.to_string()) {
            Value::Number(_) if index == 0 => {
                plan.stdin_inherit = true;
                custom = true;
            }
            Value::Number(_) if index == 1 => {
                plan.stdout_inherit = true;
                custom = true;
            }
            Value::Number(_) if index == 2 => {
                plan.stderr_inherit = true;
                custom = true;
            }

            Value::String(value) if value.as_str() == "inherit" && index <= 2 => {
                match index {
                    0 => plan.stdin_inherit = true,
                    1 => plan.stdout_inherit = true,
                    _ => plan.stderr_inherit = true,
                }
                custom = true;
            }
            Value::String(value) if value.as_str() == "pipe" && index <= 1 => {
                custom = true;
            }
            Value::String(value) if value.as_str() == "ignore" && index == 1 => {
                plan.stdout_ignore = true;
                custom = true;
            }
            Value::String(value) if value.as_str() == "pipe" && index == 2 => {
                plan.stderr_pipe = true;
                custom = true;
            }
            Value::String(value) if value.as_str() == "pipe" && index > 3 => {
                plan.extra_input_pipes.push(index as u32);
                custom = true;
            }
            Value::Object(handle)
                if index >= 3
                    && matches!(
                        rt.object_get(handle, "__net_server_owner"),
                        Value::Object(_)
                    ) =>
            {
                plan.extra_listener_handles.push((index as u32, handle));
                custom = true;
            }
            _ => {}
        }
    }
    custom.then_some(plan)
}

fn validate_fork_stdio_option(rt: &mut Runtime, opts: Option<&Value>) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts_obj)) = opts else {
        return Ok(());
    };
    match rt.object_get(*opts_obj, "stdio") {
        Value::String(value) if !matches!(value.as_str(), "pipe" | "inherit" | "ignore") => {
            Err(node_code_type_error(
                rt,
                "ERR_INVALID_ARG_VALUE",
                "The \"stdio\" option is invalid",
            ))
        }
        Value::Object(arr) if !read_stdio_has_ipc(rt, Some(&Value::Object(*opts_obj))) => {
            match rusty_js_runtime::intrinsics::make_error_instance(
                rt,
                "Error",
                "Forked processes must have an IPC channel",
            ) {
                Some(error) => {
                    rt.object_set(
                        error,
                        "code".into(),
                        js_string("ERR_CHILD_PROCESS_IPC_REQUIRED"),
                    );
                    Err(RuntimeError::Thrown(Value::Object(error)))
                }
                None => Err(RuntimeError::TypeError(
                    "Forked processes must have an IPC channel".to_string(),
                )),
            }
        }
        _ => Ok(()),
    }
}

fn spawn_ipc_fork_plan(arglist: &[String]) -> Option<(Vec<String>, String, Vec<String>)> {
    let first = arglist.first()?;
    if !first.starts_with('-') {
        return Some((Vec::new(), first.clone(), arglist[1..].to_vec()));
    }
    const TAKES_VALUE: &[&str] = &[
        "-r",
        "--require",
        "--import",
        "--loader",
        "--experimental-loader",
        "-C",
        "--conditions",
        "--input-type",
        "--title",
        "--env-file",
        "--watch-path",
        "--watch-kill-signal",
    ];
    let mut exec_argv = Vec::new();
    let mut index = 0;
    while index < arglist.len() {
        let arg = &arglist[index];
        if matches!(arg.as_str(), "-e" | "--eval" | "-p" | "--print") {
            return Some((exec_argv, arg.clone(), arglist[index + 1..].to_vec()));
        }
        if !arg.starts_with('-') {
            return Some((exec_argv, arg.clone(), arglist[index + 1..].to_vec()));
        }
        exec_argv.push(arg.clone());
        if TAKES_VALUE.contains(&arg.as_str()) {
            if let Some(value) = arglist.get(index + 1) {
                exec_argv.push(value.clone());
                index += 1;
            }
        }
        index += 1;
    }
    if exec_argv
        .iter()
        .any(|arg| arg == "-i" || arg == "--interactive")
    {

        return Some((exec_argv, "-e".to_string(), vec![String::new()]));
    }
    None
}

fn install_fork_signal_kill(rt: &mut Runtime, child: ObjectRef) {
    let previous = rt.object_get(child, "kill");
    let previous_root = match &previous {
        Value::Object(id) => vec![*id, child],
        _ => vec![child],
    };
    let kill = crate::register::make_callable_rooted(rt, "kill", previous_root, move |rt, args| {
        let name = match args.first() {
            None | Some(Value::Undefined) => "SIGTERM".to_string(),
            Some(Value::String(name)) => name.as_str().to_string(),
            Some(Value::Number(n)) => {
                #[cfg(unix)]
                {
                    let pid = match rt.object_get(child, "pid") {
                        Value::Number(pid) if pid > 0.0 => pid as i32,
                        _ => return Ok(Value::Boolean(false)),
                    };
                    let ok = unsafe { libc::kill(pid, *n as i32) } == 0;
                    if ok {
                        rt.object_set(child, "killed".into(), Value::Boolean(true));
                    }
                    return Ok(Value::Boolean(ok));
                }
                #[cfg(not(unix))]
                {
                    let _ = n;
                    return rt.call_function(previous.clone(), Value::Object(child), args.to_vec());
                }
            }
            Some(_) => "SIGTERM".to_string(),
        };
        #[cfg(unix)]
        {
            let (Some(signal), Value::Number(pid)) = (
                crate::process::signal_number(&name),
                rt.object_get(child, "pid"),
            ) else {
                return rt.call_function(previous.clone(), Value::Object(child), args.to_vec());
            };
            if pid <= 0.0 {
                return Ok(Value::Boolean(false));
            }
            let ok = unsafe { libc::kill(pid as i32, signal) } == 0;
            if ok {
                rt.object_set(child, "killed".into(), Value::Boolean(true));
            }
            Ok(Value::Boolean(ok))
        }
        #[cfg(not(unix))]
        {
            let _ = name;
            rt.call_function(previous.clone(), Value::Object(child), args.to_vec())
        }
    });
    rt.object_set(child, "kill".into(), Value::Object(kill));
}

fn read_stdio_has_ipc(rt: &mut Runtime, opts: Option<&Value>) -> bool {
    let Some(Value::Object(opts_obj)) = opts else {
        return false;
    };
    match rt.object_get(*opts_obj, "stdio") {
        Value::String(s) => s.as_str() == "ipc",
        Value::Object(arr) => {
            let len = rt.array_length(arr);
            (0..len).any(|i| {
                matches!(
                    rt.object_get(arr, &i.to_string()),
                    Value::String(s) if s.as_str() == "ipc"
                )
            })
        }
        _ => false,
    }
}

fn validate_spawn_stdio_ipc(rt: &mut Runtime, opts: Option<&Value>) -> Result<(), RuntimeError> {
    let Some(Value::Object(opts_obj)) = opts else {
        return Ok(());
    };
    let Value::Object(arr) = rt.object_get(*opts_obj, "stdio") else {
        return Ok(());
    };
    let ipc_count = (0..rt.array_length(arr))
        .filter(|index| matches!(rt.object_get(arr, &index.to_string()), Value::String(value) if value.as_str() == "ipc"))
        .count();
    if ipc_count > 1 {
        return Err(
            match rusty_js_runtime::intrinsics::make_error_instance(
                rt,
                "Error",
                "Child process can have only one IPC pipe",
            ) {
                Some(id) => {
                    rt.object_set(id, "code".into(), js_string("ERR_IPC_ONE_PIPE"));
                    RuntimeError::Thrown(Value::Object(id))
                }
                None => RuntimeError::TypeError("Child process can have only one IPC pipe".into()),
            },
        );
    }
    Ok(())
}
