
use crate::register::{make_callable_rooted, new_object, register_method};
use rusty_js_runtime::value::InternalKind;
use rusty_js_runtime::{Runtime, Value};

const METHODS: &[&str] = &[
    "dir",
    "dirxml",
    "table",
    "assert",
    "trace",
    "time",
    "timeEnd",
    "timeLog",
    "count",
    "countReset",
    "group",
    "groupCollapsed",
    "groupEnd",
    "clear",
];

const NON_CONSTRUCTIBLE_METHODS: &[&str] = &[
    "log",
    "warn",
    "dir",
    "time",
    "timeEnd",
    "timeLog",
    "trace",
    "assert",
    "clear",
    "count",
    "countReset",
    "group",
    "groupEnd",
    "table",
    "debug",
    "info",
    "dirxml",
    "error",
    "groupCollapsed",
];

fn make_console_methods_non_constructible(rt: &mut Runtime, console: rusty_js_runtime::ObjectRef) {
    for name in NON_CONSTRUCTIBLE_METHODS {
        let Value::Object(method) = rt.object_get(console, name) else {
            continue;
        };
        if let InternalKind::Function(function) = &mut rt.obj_mut(method).internal_kind {
            function.is_constructor = false;
        }
    }
}

fn console_format(rt: &mut Runtime, args: &[Value]) -> String {

    let observable_args: Vec<Value> = args
        .iter()
        .map(|value| match value {
            Value::Object(id) if matches!(rt.obj(*id).internal_kind, InternalKind::Error) => {
                match rt.spec_get(&Value::Object(*id), "stack") {
                    Ok(stack @ Value::String(_)) => stack,
                    _ => value.clone(),
                }
            }
            _ => value.clone(),
        })
        .collect();
    let util = rt.global_get("__cruft_util");
    if let Value::Object(u) = util {
        let fmt = rt.object_get(u, "format");
        if rt.is_callable(&fmt) {
            if let Ok(Value::String(s)) = rt.call_function(fmt, util, observable_args) {
                return s.as_str().to_string();
            }
        }
    }
    String::new()
}

fn console_emit_warning(rt: &mut Runtime, message: String) {
    let process = crate::process::canonical_process(rt);
    let Value::Object(process_id) = process.clone() else {
        return;
    };
    let emit_warning = rt.object_get(process_id, "emitWarning");
    if rt.is_callable(&emit_warning) {
        let _ = rt.call_function(
            emit_warning,
            process,
            vec![Value::String(std::rc::Rc::new(
                rusty_js_runtime::value::JsString::from(message),
            ))],
        );
    }
}

fn console_format_with_options(
    rt: &mut Runtime,
    options: rusty_js_runtime::ObjectRef,
    args: &[Value],
) -> String {
    let Value::Object(util) = rt.global_get("__cruft_util") else {
        return console_format(rt, args);
    };
    let format = rt.object_get(util, "formatWithOptions");
    if !rt.is_callable(&format) {
        return console_format(rt, args);
    }
    let mut call_args = Vec::with_capacity(args.len() + 1);
    call_args.push(Value::Object(options));
    call_args.extend_from_slice(args);
    match rt.call_function(format, Value::Object(util), call_args) {
        Ok(Value::String(text)) => text.as_str().to_string(),
        _ => console_format(rt, args),
    }
}

fn console_dir_format(rt: &mut Runtime, args: &[Value]) -> String {
    let value = args.first().cloned().unwrap_or(Value::Undefined);
    let options = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
    rt.object_set(options, "customInspect".into(), Value::Boolean(false));
    if let Some(Value::Object(source)) = args.get(1) {
        for name in ["depth", "breakLength", "showHidden", "colors", "compact"] {
            let option = rt.object_get(*source, name);
            if !matches!(option, Value::Undefined) {
                rt.object_set(options, name.into(), option);
            }
        }
    }
    let util = rt.global_get("__cruft_util");
    if let Value::Object(util) = util {
        let inspect = rt.object_get(util, "inspect");
        if rt.is_callable(&inspect) {
            if let Ok(Value::String(text)) = rt.call_function(
                inspect,
                Value::Object(util),
                vec![value.clone(), Value::Object(options)],
            ) {
                return text.as_str().to_string();
            }
        }
    }
    console_format(rt, &[value])
}

fn console_timer_label(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<String, rusty_js_runtime::RuntimeError> {
    if matches!(args.first(), Some(Value::Object(array)) if matches!(rt.obj(*array).internal_kind, InternalKind::Array) && rt.array_length(*array) == 0)
    {
        return Ok(String::new());
    }
    console_label(args)
}

fn console_timer_value(
    rt: &mut Runtime,
    console: rusty_js_runtime::ObjectRef,
    label: &str,
) -> Result<Value, rusty_js_runtime::RuntimeError> {
    let Value::Object(times) = rt.object_get(console, "_times") else {
        return Ok(Value::Undefined);
    };
    let get = rt.object_get(times, "get");
    rt.call_function(
        get,
        Value::Object(times),
        vec![Value::String(std::rc::Rc::new(
            rusty_js_runtime::value::JsString::from(label),
        ))],
    )
}

fn console_timer_delete(
    rt: &mut Runtime,
    console: rusty_js_runtime::ObjectRef,
    label: &str,
) -> Result<(), rusty_js_runtime::RuntimeError> {
    let Value::Object(times) = rt.object_get(console, "_times") else {
        return Ok(());
    };
    let delete = rt.object_get(times, "delete");
    rt.call_function(
        delete,
        Value::Object(times),
        vec![Value::String(std::rc::Rc::new(
            rusty_js_runtime::value::JsString::from(label),
        ))],
    )?;
    Ok(())
}

fn console_timer_set(
    rt: &mut Runtime,
    console: rusty_js_runtime::ObjectRef,
    label: &str,
    value: Value,
) -> Result<(), rusty_js_runtime::RuntimeError> {
    let times = match rt.object_get(console, "_times") {
        Value::Object(times) => times,
        _ => match rt.construct(rt.global_get("Map"), Vec::new())? {
            Value::Object(times) => {
                rt.object_set(console, "_times".into(), Value::Object(times));
                times
            }
            _ => return Ok(()),
        },
    };
    let set = rt.object_get(times, "set");
    rt.call_function(
        set,
        Value::Object(times),
        vec![
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                label,
            ))),
            value,
        ],
    )?;
    Ok(())
}

fn console_now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn console_assert(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<Value, rusty_js_runtime::RuntimeError> {
    let cond = args.first().cloned().unwrap_or(Value::Undefined);
    if !rusty_js_runtime::abstract_ops::to_boolean(&cond) {
        let rest: &[Value] = if args.len() > 1 { &args[1..] } else { &[] };
        let s = if rest.is_empty() {
            "Assertion failed".to_string()
        } else if let Value::String(first) = &rest[0] {
            let mut merged: Vec<Value> = rest.to_vec();
            merged[0] = Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                format!("Assertion failed: {}", first.as_str()),
            )));
            console_format(rt, &merged)
        } else {
            let mut all: Vec<Value> = Vec::with_capacity(rest.len() + 1);
            all.push(Value::String(std::rc::Rc::new(
                rusty_js_runtime::value::JsString::from("Assertion failed"),
            )));
            all.extend_from_slice(rest);
            console_format(rt, &all)
        };
        console_write(rt, "stderr", &s)?;
    }
    Ok(Value::Undefined)
}

fn console_write(
    rt: &mut Runtime,
    stream: &str,
    text: &str,
) -> Result<(), rusty_js_runtime::RuntimeError> {
    let text = console_apply_group_indent(rt, text);
    console_write_to_stream(rt, stream, format!("{}\n", text).as_str())
}

fn console_publish_diagnostics(rt: &mut Runtime, method: &str, args: &[Value]) {
    let Some(Value::Object(registry)) = rt.engine_helpers.get("__cruft_dc_registry").cloned()
    else {
        return;
    };
    let Value::Object(holder) = rt.object_get(registry, &format!("string:console.{method}")) else {
        return;
    };

    let channel = match rt.object_get(holder, "__dc_strong_target") {
        Value::Object(channel) => channel,
        _ => match rt.object_get(holder, "__weakref_target") {
            Value::Object(channel) => channel,
            _ => return,
        },
    };
    if !matches!(
        rt.object_get(channel, "__diagnostics_channel__"),
        Value::Boolean(true)
    ) {
        return;
    }
    let publish = rt.object_get(channel, "publish");
    if !rt.is_callable(&publish) {
        return;
    }

    let message = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
    for (index, value) in args.iter().enumerate() {
        rt.object_set(message, index.to_string(), value.clone());
    }
    rt.object_set(message, "length".into(), Value::Number(args.len() as f64));
    let _ = rt.call_function(
        publish,
        Value::Object(channel),
        vec![Value::Object(message)],
    );
}

fn console_apply_group_indent(rt: &mut Runtime, text: &str) -> String {
    let (depth, width) = match rt.current_this() {
        Value::Object(console) => {
            let depth = match rt.object_get(console, "__console_group_indent") {
                Value::Number(n) if n.is_finite() && n > 0.0 => n as usize,
                _ => 0,
            };
            let width = match rt.object_get(console, "__console_group_indentation") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                _ => 2,
            };
            (depth, width)
        }
        _ => (0, 2),
    };
    if depth == 0 || width == 0 {
        return text.to_string();
    }
    let pad = " ".repeat(depth.saturating_mul(width));
    text.split('\n')
        .map(|line| format!("{pad}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn install_group_methods(rt: &mut Runtime, console: rusty_js_runtime::ObjectRef) {
    for method in ["group", "groupCollapsed"] {
        register_method(rt, console, method, |rt, args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            if !args.is_empty() {
                let text = console_format(rt, args);
                console_write(rt, "stdout", &text)?;
            }
            let depth = match rt.object_get(this, "__console_group_indent") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n + 1.0,
                _ => 1.0,
            };
            rt.set_engine_sentinel(this, "__console_group_indent", Value::Number(depth));
            Ok(Value::Undefined)
        });
    }
    register_method(rt, console, "groupEnd", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            let depth = match rt.object_get(this, "__console_group_indent") {
                Value::Number(n) if n > 0.0 => n - 1.0,
                _ => 0.0,
            };
            rt.set_engine_sentinel(this, "__console_group_indent", Value::Number(depth));
        }
        Ok(Value::Undefined)
    });
}

fn console_write_to_stream(
    rt: &mut Runtime,
    stream: &str,
    text: &str,
) -> Result<(), rusty_js_runtime::RuntimeError> {
    let line = Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
        text,
    )));

    let slot = if stream == "stderr" {
        "__console_stderr"
    } else {
        "__console_stdout"
    };
    let target = match rt.current_this() {
        Value::Object(t) => rt.object_get(t, slot),
        _ => Value::Undefined,
    };
    let target = match target {
        s @ Value::Object(_) => s,
        _ => match rt.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(p)) => rt.object_get(*p, stream),
            _ => match rt.global_get("process") {
                Value::Object(p) => rt.object_get(p, stream),
                _ => Value::Undefined,
            },
        },
    };
    if let Value::Object(st) = target {
        let w = rt.object_get(st, "write");
        if rt.is_callable(&w) {

            rt.call_function(w, Value::Object(st), vec![line])?;
        }
    }
    Ok(())
}

fn console_write_bound(
    rt: &mut Runtime,
    console: rusty_js_runtime::ObjectRef,
    stream: &str,
    text: &str,
) -> Result<(), rusty_js_runtime::RuntimeError> {
    let depth = match rt.object_get(console, "__console_group_indent") {
        Value::Number(n) if n.is_finite() && n > 0.0 => n as usize,
        _ => 0,
    };
    let width = match rt.object_get(console, "__console_group_indentation") {
        Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
        _ => 2,
    };
    let text = if depth == 0 || width == 0 {
        text.to_string()
    } else {
        let pad = " ".repeat(depth.saturating_mul(width));
        text.split('\n')
            .map(|line| format!("{pad}{line}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let line = Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
        format!("{text}\n"),
    )));
    let slot = if stream == "stderr" {
        "__console_stderr"
    } else {
        "__console_stdout"
    };
    if let Value::Object(target) = rt.object_get(console, slot) {
        let write = rt.object_get(target, "write");
        if rt.is_callable(&write) {
            let ignore_errors = !matches!(
                rt.object_get(console, "__console_ignore_errors"),
                Value::Boolean(false)
            );
            if let Err(error) = rt.call_function(write, Value::Object(target), vec![line]) {

                if !ignore_errors || console_stack_overflow_error(rt, &error) {
                    return Err(error);
                }
            }
        }
    }
    Ok(())
}

fn console_stack_overflow_error(rt: &Runtime, error: &rusty_js_runtime::RuntimeError) -> bool {
    match error {
        rusty_js_runtime::RuntimeError::RangeError(message) => {
            message == "Maximum call stack size exceeded"
        }
        rusty_js_runtime::RuntimeError::Thrown(Value::Object(error)) => {
            let name = rt.object_get(*error, "name");
            let message = rt.object_get(*error, "message");
            matches!(name, Value::String(ref name) if name.as_str() == "RangeError")
                && matches!(message, Value::String(ref message) if message.as_str() == "Maximum call stack size exceeded")
        }
        _ => false,
    }
}

fn console_format_options_for_stream(
    rt: &mut Runtime,
    inspect_option: Option<&Value>,
    stream: &Value,
    color_mode: Option<bool>,
) -> rusty_js_runtime::ObjectRef {
    let options = new_object(rt);
    let source = match inspect_option {
        Some(Value::Object(candidate)) if rt.obj(*candidate).has_own_str("__map_data") => {
            let get = rt.object_get(*candidate, "get");
            match rt.call_function(get, Value::Object(*candidate), vec![stream.clone()]) {
                Ok(Value::Object(source)) => Some(source),
                _ => None,
            }
        }
        Some(Value::Object(source)) => Some(*source),
        _ => None,
    };
    if let Some(source) = source {
        for name in ["depth", "breakLength", "showHidden", "colors", "compact"] {
            let value = rt.object_get(source, name);
            if !matches!(value, Value::Undefined) {
                rt.object_set(options, name.into(), value);
            }
        }
    }
    if let Some(colors) = color_mode {
        rt.object_set(options, "colors".into(), Value::Boolean(colors));
    }
    options
}

fn console_label(args: &[Value]) -> Result<String, rusty_js_runtime::RuntimeError> {
    let value = args.first().cloned().unwrap_or(Value::Undefined);
    if matches!(value, Value::Undefined) {
        return Ok("default".to_string());
    }
    if matches!(value, Value::Symbol(_)) {
        return Err(rusty_js_runtime::RuntimeError::TypeError(
            "Cannot convert a Symbol value to a string".to_string(),
        ));
    }
    Ok(rusty_js_runtime::abstract_ops::to_string(&value).to_string())
}

pub fn install(rt: &mut Runtime) {
    let global_console = match rt.global_get("console") {
        Value::Object(c) => c,
        _ => return,
    };
    let module = new_object(rt);

    let mut pairs: Vec<(String, Value)> = Vec::new();
    for m in METHODS {
        let v = rt.object_get(global_console, m);
        if rt.is_callable(&v) {
            rt.object_set(module, (*m).to_string(), v.clone());
            pairs.push(((*m).to_string(), v));
        }
    }

    for m in ["log", "info", "debug"] {
        register_method(rt, module, m, move |rt, args| {
            console_publish_diagnostics(rt, m, args);
            let s = console_format(rt, args);
            console_write(rt, "stdout", &s)?;
            Ok(Value::Undefined)
        });
    }
    for m in ["warn", "error"] {
        register_method(rt, module, m, move |rt, args| {
            console_publish_diagnostics(rt, m, args);
            let s = console_format(rt, args);
            console_write(rt, "stderr", &s)?;
            Ok(Value::Undefined)
        });
    }

    for m in ["log", "info", "debug"] {
        register_method(rt, global_console, m, move |rt, args| {
            console_publish_diagnostics(rt, m, args);
            let s = console_format(rt, args);
            console_write(rt, "stdout", &s)?;
            Ok(Value::Undefined)
        });
    }
    for m in ["warn", "error"] {
        register_method(rt, global_console, m, move |rt, args| {
            console_publish_diagnostics(rt, m, args);
            let s = console_format(rt, args);
            console_write(rt, "stderr", &s)?;
            Ok(Value::Undefined)
        });
    }

    register_method(rt, global_console, "assert", console_assert);
    register_method(rt, module, "assert", console_assert);
    register_method(rt, global_console, "dir", |rt, args| {
        let text = console_dir_format(rt, args);
        console_write(rt, "stdout", &text)?;
        Ok(Value::Undefined)
    });
    for console in [global_console, module] {
        register_method(rt, console, "dirxml", |rt, args| {
            let text = console_format(rt, args);
            console_write(rt, "stdout", &text)?;
            Ok(Value::Undefined)
        });
    }
    register_method(rt, global_console, "time", |rt, args| {
        let Value::Object(console) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let label = console_timer_label(rt, args)?;
        if matches!(console_timer_value(rt, console, &label)?, Value::Number(_)) {
            console_emit_warning(
                rt,
                format!("Label '{label}' already exists for console.time()"),
            );
            return Ok(Value::Undefined);
        }
        console_timer_set(rt, console, &label, Value::Number(console_now_ms()))?;
        crate::node_stubs::emit_trace_console_event(&format!("time::{label}"), "b", None);
        Ok(Value::Undefined)
    });
    register_method(rt, global_console, "trace", |rt, args| {
        let text = console_format(rt, args);
        console_write(rt, "stderr", &format!("Trace: {text}"))?;
        Ok(Value::Undefined)
    });
    register_method(rt, global_console, "timeEnd", |rt, args| {
        let Value::Object(console) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let label = console_timer_label(rt, args)?;
        if let Value::Number(start) = console_timer_value(rt, console, &label)? {
            console_write(
                rt,
                "stdout",
                &format!("{label}: {:.3}ms", console_now_ms() - start),
            )?;
            console_timer_delete(rt, console, &label)?;
            crate::node_stubs::emit_trace_console_event(&format!("time::{label}"), "e", None);
        } else {
            console_emit_warning(rt, format!("No such label '{label}' for console.timeEnd()"));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, global_console, "timeLog", |rt, args| {
        let Value::Object(console) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let label = console_timer_label(rt, args)?;
        if let Value::Number(start) = console_timer_value(rt, console, &label)? {
            let suffix = if args.len() > 1 {
                format!(" {}", console_format(rt, &args[1..]))
            } else {
                String::new()
            };
            console_write(
                rt,
                "stdout",
                &format!("{label}: {:.3}ms{suffix}", console_now_ms() - start),
            )?;
            crate::node_stubs::emit_trace_console_event(&format!("time::{label}"), "n", None);
        } else {
            console_emit_warning(rt, format!("No such label '{label}' for console.timeLog()"));
        }
        Ok(Value::Undefined)
    });
    install_group_methods(rt, global_console);
    install_group_methods(rt, module);

    register_method(rt, global_console, "count", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let label = console_label(args)?;
        let counts = match rt.object_get(this, "__console_counts") {
            Value::Object(id) => id,
            _ => {
                let counts = new_object(rt);
                rt.set_engine_sentinel(this, "__console_counts", Value::Object(counts));
                counts
            }
        };
        let count = match rt.object_get(counts, &label) {
            Value::Number(count) => count + 1.0,
            _ => 1.0,
        };
        rt.object_set(counts, label.clone(), Value::Number(count));
        console_write(rt, "stdout", &format!("{label}: {}", count as i64))?;
        crate::node_stubs::emit_trace_console_event(
            &format!("count::{label}"),
            "n",
            Some(count as i64),
        );
        Ok(Value::Undefined)
    });
    register_method(rt, global_console, "countReset", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let label = console_label(args)?;
        if let Value::Object(counts) = rt.object_get(this, "__console_counts") {
            if matches!(rt.object_get(counts, &label), Value::Number(_)) {
                rt.object_set(counts, label.clone(), Value::Number(0.0));
                crate::node_stubs::emit_trace_console_event(
                    &format!("count::{label}"),
                    "n",
                    Some(0),
                );
            } else {
                console_emit_warning(rt, format!("Count for '{label}' does not exist"));
            }
        } else {
            console_emit_warning(rt, format!("Count for '{label}' does not exist"));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, global_console, "clear", |rt, _args| {
        let stdout = match rt.engine_helpers.get("__cruft_host_process") {
            Some(Value::Object(process)) => rt.object_get(*process, "stdout"),
            _ => match rt.global_get("process") {
                Value::Object(process) => rt.object_get(process, "stdout"),
                _ => Value::Undefined,
            },
        };
        if matches!(&stdout, Value::Object(stream) if matches!(rt.object_get(*stream, "isTTY"), Value::Boolean(true)))
        {
            console_write_to_stream(rt, "stdout", "\x1b[1;1H\x1b[0J")?;
        }
        Ok(Value::Undefined)
    });

    for m in ["timeStamp", "profile", "profileEnd"] {
        register_method(rt, module, m, |_rt, _a| Ok(Value::Undefined));
    }

    register_method(rt, module, "createTask", |rt, _a| {
        let task = new_object(rt);
        register_method(rt, task, "run", |rt, a| {
            if let Some(f) = a.first() {
                if rt.is_callable(f) {
                    return rt.call_function(f.clone(), Value::Undefined, a[1..].to_vec());
                }
            }
            Ok(Value::Undefined)
        });
        Ok(Value::Object(task))
    });

    register_method(rt, module, "context", move |_rt, _a| {
        Ok(Value::Object(module))
    });

    let ctor_pairs = pairs.clone();
    let ctor_roots = pairs
        .iter()
        .filter_map(|(_, value)| match value {
            Value::Object(id) => Some(*id),
            _ => None,
        })
        .collect();
    let proto = new_object(rt);
    let console_ctor = make_callable_rooted(rt, "Console", ctor_roots, move |rt, a| {

        let (
            stdout_v,
            stderr_v,
            group_option,
            inspect_option,
            ignore_errors_option,
            color_mode_option,
        ) = match a.first() {
            Some(Value::Object(o)) if matches!(rt.object_get(*o, "stdout"), Value::Object(_)) => (
                rt.object_get(*o, "stdout"),
                rt.object_get(*o, "stderr"),
                Some(rt.object_get(*o, "groupIndentation")),
                Some(rt.object_get(*o, "inspectOptions")),
                Some(rt.object_get(*o, "ignoreErrors")),
                Some(rt.object_get(*o, "colorMode")),
            ),
            Some(v @ Value::Object(_)) => (
                v.clone(),
                a.get(1).cloned().unwrap_or(Value::Undefined),
                None,
                None,
                a.get(2).cloned(),
                None,
            ),
            _ => (Value::Undefined, Value::Undefined, None, None, None, None),
        };
        let writable = |rt: &mut Runtime, value: &Value| matches!(value, Value::Object(stream) if rt.is_callable(&rt.object_get(*stream, "write")));
        if !writable(rt, &stdout_v) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_CONSOLE_WRITABLE_STREAM",
                "Console expects a writable stream instance for stdout",
            ));
        }
        let stderr_v = match stderr_v {
            Value::Undefined => stdout_v.clone(),
            other => other,
        };
        if !writable(rt, &stderr_v) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_CONSOLE_WRITABLE_STREAM",
                "Console expects a writable stream instance for stderr",
            ));
        }
        let group_indentation = match group_option {
            None | Some(Value::Undefined) => 2.0,
            Some(Value::Number(n)) if !n.is_finite() || n.fract() != 0.0 => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    "The value of \"options.groupIndentation\" must be an integer",
                ));
            }
            Some(Value::Number(n)) if !(0.0..=1000.0).contains(&n) => {
                return Err(crate::node_stubs::node_code_error(
                    rt, "RangeError", "ERR_OUT_OF_RANGE",
                    "The value of \"options.groupIndentation\" is out of range. It must be >= 0 && <= 1000.",
                ));
            }
            Some(Value::Number(n)) => n,
            Some(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options.groupIndentation\" property must be of type number.",
                ))
            }
        };
        if matches!(&inspect_option, Some(value) if !matches!(value, Value::Undefined | Value::Object(_)))
        {
            let received = rusty_js_runtime::node_received::received_suffix(
                rt,
                Some(&(inspect_option.as_ref().expect("invalid inspect option")).clone()),
            )
            .trim_start()
            .to_string();
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"options.inspectOptions\" property must be of type object. {received}"
                ),
            ));
        }
        let color_mode = match color_mode_option {
            None | Some(Value::Undefined) => None,
            Some(Value::Boolean(value)) => Some(value),
            Some(Value::String(value)) if value.as_str() == "auto" => Some(
                matches!(&stdout_v, Value::Object(stream) if matches!(rt.object_get(*stream, "isTTY"), Value::Boolean(true))),
            ),
            Some(value) => {
                let received = crate::util::inspect_default(rt, &value);
                return Err(crate::node_stubs::node_code_error(
                    rt, "TypeError", "ERR_INVALID_ARG_VALUE",
                    &format!("The argument 'colorMode' must be one of: 'auto', true, false. Received {received}"),
                ));
            }
        };
        if color_mode.is_some()
            && matches!(inspect_option, Some(Value::Object(options)) if !matches!(rt.object_get(options, "colors"), Value::Undefined))
        {
            return Err(crate::node_stubs::node_code_error(
                rt, "TypeError", "ERR_INCOMPATIBLE_OPTION_PAIR",
                "Option \"options.inspectOptions.color\" cannot be used in combination with option \"colorMode\"",
            ));
        }
        let inst = match rt.current_this() {
            Value::Object(t) => t,
            _ => rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary()),
        };
        let instance_proto = rt.prototype_from_new_target_or(proto)?;
        let _ = rt.ordinary_set_prototype_of(inst, Some(instance_proto));
        for (n, v) in &ctor_pairs {
            rt.object_set(inst, n.clone(), v.clone());
        }

        rt.set_engine_sentinel(inst, "__console_stdout", stdout_v);
        rt.set_engine_sentinel(inst, "__console_stderr", stderr_v);
        rt.set_engine_sentinel(
            inst,
            "__console_group_indentation",
            Value::Number(group_indentation),
        );
        let ignore_errors = !matches!(ignore_errors_option, Some(Value::Boolean(false)));
        rt.set_engine_sentinel(
            inst,
            "__console_ignore_errors",
            Value::Boolean(ignore_errors),
        );
        let stdout_options = console_format_options_for_stream(
            rt,
            inspect_option.as_ref(),
            &rt.object_get(inst, "__console_stdout"),
            color_mode,
        );
        let stderr_options = console_format_options_for_stream(
            rt,
            inspect_option.as_ref(),
            &rt.object_get(inst, "__console_stderr"),
            color_mode,
        );

        rt.set_engine_sentinel(
            inst,
            "__console_stdout_format_options",
            Value::Object(stdout_options),
        );
        rt.set_engine_sentinel(
            inst,
            "__console_stderr_format_options",
            Value::Object(stderr_options),
        );

        for m in ["log", "info", "debug"] {
            if !matches!(rt.object_get(inst, m), Value::Undefined) {
                continue;
            }
            register_method(rt, inst, m, move |rt, args| {
                let options = match rt.object_get(inst, "__console_stdout_format_options") {
                    Value::Object(options) => options,
                    _ => return Ok(Value::Undefined),
                };
                let s = console_format_with_options(rt, options, args);
                console_write_bound(rt, inst, "stdout", &s)?;
                Ok(Value::Undefined)
            });
        }
        for m in ["warn", "error"] {
            if !matches!(rt.object_get(inst, m), Value::Undefined) {
                continue;
            }
            register_method(rt, inst, m, move |rt, args| {
                let options = match rt.object_get(inst, "__console_stderr_format_options") {
                    Value::Object(options) => options,
                    _ => return Ok(Value::Undefined),
                };
                let s = console_format_with_options(rt, options, args);
                console_write_bound(rt, inst, "stderr", &s)?;
                Ok(Value::Undefined)
            });
        }

        register_method(rt, inst, "dir", move |rt, args| {
            let text = console_dir_format(rt, args);
            console_write_bound(rt, inst, "stdout", &text)?;
            Ok(Value::Undefined)
        });
        register_method(rt, inst, "dirxml", move |rt, args| {
            let text = console_format(rt, args);
            console_write_bound(rt, inst, "stdout", &text)?;
            Ok(Value::Undefined)
        });

        register_method(rt, inst, "table", move |rt, args| {
            let options = match rt.object_get(inst, "__console_stdout_format_options") {
                Value::Object(options) => options,
                _ => return Ok(Value::Undefined),
            };
            let columns = match args.get(1) {
                None | Some(Value::Undefined) => None,
                Some(Value::Object(array))
                    if matches!(rt.obj(*array).internal_kind, InternalKind::Array) =>
                {
                    let len = rt.array_length(*array);
                    Some(
                        (0..len)
                            .map(|index| {
                                rusty_js_runtime::abstract_ops::to_string(
                                    &rt.object_get(*array, &index.to_string()),
                                )
                                .to_string()
                            })
                            .collect::<Vec<_>>(),
                    )
                }
                Some(_) => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"properties\" argument must be an Array",
                    ));
                }
            };
            let text = match args.first() {
                Some(Value::Object(data)) => {
                    rusty_js_runtime::intrinsics::console_table(rt, *data, columns.as_deref())?
                        .unwrap_or_else(|| console_format_with_options(rt, options, &args[..1]))
                }
                _ => console_format_with_options(rt, options, &args[..1]),
            };
            console_write_bound(rt, inst, "stdout", &text)?;
            Ok(Value::Undefined)
        });

        register_method(rt, inst, "assert", |rt, args| console_assert(rt, args));
        install_group_methods(rt, inst);
        make_console_methods_non_constructible(rt, inst);
        Ok(Value::Object(inst))
    });
    rt.object_set(proto, "constructor".into(), Value::Object(console_ctor));
    rt.object_set(console_ctor, "prototype".into(), Value::Object(proto));
    rt.object_set(module, "Console".into(), Value::Object(console_ctor));
    rt.object_set(
        global_console,
        "Console".into(),
        Value::Object(console_ctor),
    );
    let _ = rt.ordinary_set_prototype_of(global_console, Some(proto));

    make_console_methods_non_constructible(rt, global_console);
    make_console_methods_non_constructible(rt, module);

    rt.define_global_property("node_console", Value::Object(global_console));
}
