
use crate::register::{make_callable, make_subclassable, new_object, register_method};
use rusty_js_runtime::{Runtime, RuntimeError, Value};
use std::rc::Rc;

fn tty_error(rt: &mut Runtime, name: &str, message: String, code: &str) -> RuntimeError {
    if let Some(error) = rusty_js_runtime::intrinsics::make_error_instance(rt, name, &message) {
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
        );
        return RuntimeError::Thrown(Value::Object(error));
    }
    RuntimeError::TypeError(message)
}

fn tty_fd(rt: &mut Runtime, args: &[Value]) -> Result<i32, RuntimeError> {
    let fd = match args.first() {
        Some(Value::Number(fd)) if fd.is_finite() && fd.fract() == 0.0 => *fd as i32,
        _ => -1,
    };
    if fd <= 0 {
        return Err(tty_error(
            rt,
            "RangeError",
            format!("\"fd\" must be a positive integer: {fd}"),
            "ERR_INVALID_FD",
        ));
    }
    #[cfg(unix)]
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1 {
        let message =
            "TTY initialization failed: uv_tty_init returned EINVAL (invalid argument)".to_string();
        if let Some(error) =
            rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
        {
            rt.object_set(
                error,
                "name".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "SystemError",
                ))),
            );
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_TTY_INIT_FAILED",
                ))),
            );
            rt.object_set(error, "errno".into(), Value::Number(-22.0));
            rt.object_set(
                error,
                "syscall".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "uv_tty_init",
                ))),
            );
            let info = new_object(rt);
            rt.object_set(
                info,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("EINVAL"))),
            );
            rt.object_set(
                info,
                "message".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "invalid argument",
                ))),
            );
            rt.object_set(info, "errno".into(), Value::Number(-22.0));
            rt.object_set(
                info,
                "syscall".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "uv_tty_init",
                ))),
            );
            rt.object_set(error, "info".into(), Value::Object(info));
            return Err(RuntimeError::Thrown(Value::Object(error)));
        }
        return Err(RuntimeError::TypeError(message));
    }
    Ok(fd)
}

fn install_write_stream_readline_adapters(
    rt: &mut Runtime,
    stream: rusty_js_runtime::value::ObjectRef,
) {
    for name in ["cursorTo", "moveCursor", "clearLine", "clearScreenDown"] {
        let method_name = name.to_string();
        register_method(rt, stream, name, move |rt, args| {
            let Value::Object(readline) = rt.global_get("readline") else {
                return Ok(Value::Boolean(false));
            };
            let method = rt.object_get(readline, &method_name);
            if !rt.is_callable(&method) {
                return Ok(Value::Boolean(false));
            }
            rt.call_function(method, Value::Object(readline), args.to_vec())
        });
    }
}

pub fn install(rt: &mut Runtime) {
    let t = new_object(rt);
    register_method(rt, t, "isatty", |_rt, _args| Ok(Value::Boolean(false)));

    let read_ctor = make_callable(rt, "ReadStream", |rt, args| {
        tty_fd(rt, &args)?;
        let o = new_object(rt);
        rt.object_set(o, "isRaw".into(), Value::Boolean(false));
        rt.object_set(o, "isTTY".into(), Value::Boolean(false));
        register_method(rt, o, "setRawMode", |rt, _a| Ok(rt.current_this()));
        Ok(Value::Object(o))
    });
    make_subclassable(rt, read_ctor, None);
    if let Value::Object(net) = rt.global_get("net") {
        if let Value::Object(socket_ctor) = rt.object_get(net, "Socket") {
            let _ = rt.ordinary_set_prototype_of(read_ctor, Some(socket_ctor));
        }
    }
    if let Value::Object(proto) = rt.object_get(read_ctor, "prototype") {
        register_method(rt, proto, "setRawMode", |rt, _a| Ok(rt.current_this()));
    }
    rt.object_set(t, "ReadStream".into(), Value::Object(read_ctor));

    let write_ctor = make_callable(rt, "WriteStream", |rt, args| {
        tty_fd(rt, &args)?;
        let o = new_object(rt);
        rt.object_set(o, "isTTY".into(), Value::Boolean(false));
        rt.object_set(o, "columns".into(), Value::Number(80.0));
        rt.object_set(o, "rows".into(), Value::Number(24.0));
        install_write_stream_readline_adapters(rt, o);
        Ok(Value::Object(o))
    });
    make_subclassable(rt, write_ctor, None);
    if let Value::Object(net) = rt.global_get("net") {
        if let Value::Object(socket_ctor) = rt.object_get(net, "Socket") {
            let _ = rt.ordinary_set_prototype_of(write_ctor, Some(socket_ctor));
        }
    }
    if let Value::Object(proto) = rt.object_get(write_ctor, "prototype") {
        register_method(rt, proto, "getColorDepth", |_rt, _a| Ok(Value::Number(1.0)));
        register_method(rt, proto, "hasColors", |_rt, _a| Ok(Value::Boolean(false)));
        register_method(rt, proto, "getWindowSize", |rt, _a| {
            let arr = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
            rt.object_set(arr, "0".into(), Value::Number(80.0));
            rt.object_set(arr, "1".into(), Value::Number(24.0));
            rt.object_set(arr, "length".into(), Value::Number(2.0));
            Ok(Value::Object(arr))
        });
        register_method(rt, proto, "clearLine", |_rt, _a| Ok(Value::Boolean(true)));
        register_method(rt, proto, "clearScreenDown", |_rt, _a| {
            Ok(Value::Boolean(true))
        });
        register_method(rt, proto, "cursorTo", |_rt, _a| Ok(Value::Boolean(true)));
        register_method(rt, proto, "moveCursor", |_rt, _a| Ok(Value::Boolean(true)));
    }
    rt.object_set(t, "WriteStream".into(), Value::Object(write_ctor));

    rt.define_global_property("tty", Value::Object(t));
}
