
use crate::register::{
    make_callable, make_callable_rooted, new_object, register_method, register_method_internal,
    register_method_rooted,
};
use rusty_js_runtime::value::{InternalKind, Object as RtObject, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{HostEnqueuePhase, Runtime, RuntimeError, Value};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

fn stream_event_name(rt: &Runtime, v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.as_str().to_string(),
        Some(other) => rusty_js_runtime::abstract_ops::to_string(other)
            .as_str()
            .to_string(),
        None => String::new(),
    }
}

fn stream_emit(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef, event: &str, args: Vec<Value>) {
    if event == "readable" {

        readable_state_set(rt, obj, "needReadable", Value::Boolean(false));
        if matches!(rt.object_get(obj, "__flowing"), Value::Boolean(true)) {
            if let Value::Object(state) = rt.object_get(obj, "_readableState") {
                rt.object_set(state, "emittedReadable".into(), Value::Boolean(false));
            }
        } else if let Value::Object(state) = rt.object_get(obj, "_readableState") {
            if matches!(
                rt.object_get(state, "emittedReadable"),
                Value::Boolean(true)
            ) {
                return;
            }
            rt.object_set(state, "emittedReadable".into(), Value::Boolean(true));
        }
    } else if event == "end" {
        readable_state_set(rt, obj, "needReadable", Value::Boolean(false));
    }
    let emit = rt.object_get(obj, "emit");
    if rt.is_callable(&emit) {
        let mut emit_args = Vec::with_capacity(args.len() + 1);
        emit_args.push(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(event),
        )));
        emit_args.extend(args);
        let _ = rt.call_function(emit, Value::Object(obj), emit_args);
        return;
    }
    let reg = match rt.object_get(obj, "__stream_listeners") {
        Value::Object(r) => r,
        _ => return,
    };
    let arr = match rt.object_get(reg, event) {
        Value::Object(a) => a,
        _ => return,
    };
    let n = rt.array_length(arr);
    for i in 0..n {
        let cb = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&cb) {
            let _ = rt.call_function(cb, Value::Object(obj), args.clone());
        }
    }
}

fn stream_emit_checked(
    rt: &mut Runtime,
    obj: rusty_js_runtime::ObjectRef,
    event: &str,
    args: Vec<Value>,
) -> Result<(), RuntimeError> {
    let emit = rt.object_get(obj, "emit");
    if rt.is_callable(&emit) {
        let mut emit_args = Vec::with_capacity(args.len() + 1);
        emit_args.push(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(event),
        )));
        emit_args.extend(args);
        crate::host_callback::deliver_user_callback(rt, emit, Value::Object(obj), emit_args, None)?;
        return Ok(());
    }
    let Value::Object(reg) = rt.object_get(obj, "__stream_listeners") else {
        return Ok(());
    };
    let Value::Object(arr) = rt.object_get(reg, event) else {
        return Ok(());
    };
    for i in 0..rt.array_length(arr) {
        let cb = rt.object_get(arr, &i.to_string());
        if rt.is_callable(&cb) {
            crate::host_callback::deliver_user_callback(
                rt,
                cb,
                Value::Object(obj),
                args.clone(),
                None,
            )?;
        }
    }
    Ok(())
}

fn stream_set_need_drain(rt: &mut Runtime, stream: rusty_js_runtime::ObjectRef, need: bool) {
    rt.object_set(stream, "__stream_need_drain".into(), Value::Boolean(need));
    if let Value::Object(state) = rt.object_get(stream, "_writableState") {
        rt.object_set(state, "needDrain".into(), Value::Boolean(need));
    }
    rt.object_set(stream, "writableNeedDrain".into(), Value::Boolean(need));
}

fn stream_listener_registry(
    rt: &mut Runtime,
    obj: rusty_js_runtime::ObjectRef,
    create: bool,
) -> Option<rusty_js_runtime::ObjectRef> {
    let key = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        "__stream_listeners",
    )));
    if matches!(
        rt.object_get_own_property_descriptor_via(&Value::Object(obj), &key),
        Ok(Value::Object(_))
    ) {
        if let Value::Object(reg) = rt.object_get(obj, "__stream_listeners") {
            return Some(reg);
        }
    }
    if !create {
        return None;
    }
    let reg = rt.alloc_object(RtObject::new_ordinary());
    rt.object_set(obj, "__stream_listeners".into(), Value::Object(reg));
    Some(reg)
}

fn b64_incremental(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef, chunk: &Value) -> String {
    let latin1 = buf_to_latin1(rt, chunk);
    let pend = match rt.object_get(obj, "__rs_b64pend") {
        Value::String(s) => s.as_str().to_string(),
        _ => String::new(),
    };
    let mut bytes: Vec<u8> = pend.chars().map(|c| (c as u32 & 0xff) as u8).collect();
    bytes.extend(latin1.chars().map(|c| (c as u32 & 0xff) as u8));
    let n = (bytes.len() / 3) * 3;
    let complete: String = bytes[..n].iter().map(|&b| b as char).collect();
    let rest: String = bytes[n..].iter().map(|&b| b as char).collect();
    rt.object_set(
        obj,
        "__rs_b64pend".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(rest))),
    );
    latin1_to_base64(rt, &complete)
}

fn b64_flush(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef) -> String {
    let pend = match rt.object_get(obj, "__rs_b64pend") {
        Value::String(s) => s.as_str().to_string(),
        _ => String::new(),
    };
    if pend.is_empty() {
        return String::new();
    }
    rt.object_set(
        obj,
        "__rs_b64pend".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(""))),
    );
    latin1_to_base64(rt, &pend)
}

fn buf_to_latin1(rt: &mut Runtime, chunk: &Value) -> String {
    if let Value::Object(c) = chunk {
        let ts = rt.object_get(*c, "toString");
        if rt.is_callable(&ts) {
            let enc = Value::String(Rc::new(rusty_js_runtime::value::JsString::from("latin1")));
            if let Ok(Value::String(s)) = rt.call_function(ts, chunk.clone(), vec![enc]) {
                return s.as_str().to_string();
            }
        }
    }
    String::new()
}

fn latin1_to_base64(rt: &mut Runtime, latin1: &str) -> String {
    if latin1.is_empty() {
        return String::new();
    }
    let buffer = rt.global_get("Buffer");
    if let Value::Object(b) = buffer {
        let from = rt.object_get(b, "from");
        if rt.is_callable(&from) {
            let s = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(latin1)));
            let l1 = Value::String(Rc::new(rusty_js_runtime::value::JsString::from("latin1")));
            if let Ok(buf @ Value::Object(_)) = rt.call_function(from, buffer.clone(), vec![s, l1])
            {
                if let Value::Object(bid) = buf {
                    let ts = rt.object_get(bid, "toString");
                    if rt.is_callable(&ts) {
                        let b64 = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            "base64",
                        )));
                        if let Ok(Value::String(out)) = rt.call_function(ts, buf.clone(), vec![b64])
                        {
                            return out.as_str().to_string();
                        }
                    }
                }
            }
        }
    }
    String::new()
}

fn buffer_from_string(
    rt: &mut Runtime,
    s: Rc<rusty_js_runtime::value::JsString>,
    enc: &str,
) -> Value {

    let bytes = crate::node_stubs::encode_buffer_write_value(s.as_str(), enc);
    crate::node_stubs::intrinsic_buffer_from_bytes(rt, &bytes)
}

fn stream_buffer_head(rt: &mut Runtime, buf: rusty_js_runtime::ObjectRef) -> usize {
    match rt.object_get(buf, "__rbuf_head") {
        Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
        _ => 0,
    }
}

fn stream_buffer_set_head(rt: &mut Runtime, buf: rusty_js_runtime::ObjectRef, head: usize) {
    rt.obj_mut(buf)
        .set_own_internal("__rbuf_head".into(), Value::Number(head as f64));
}

fn readable_object_mode(rt: &mut Runtime, stream_id: rusty_js_runtime::ObjectRef) -> bool {
    if matches!(rt.object_get(stream_id, "__objmode"), Value::Boolean(true)) {
        return true;
    }
    match rt.object_get(stream_id, "_readableState") {
        Value::Object(rs) => matches!(rt.object_get(rs, "objectMode"), Value::Boolean(true)),
        _ => false,
    }
}

fn readable_auto_destroy(rt: &Runtime, stream_id: rusty_js_runtime::ObjectRef) -> bool {
    match rt.object_get(stream_id, "_readableState") {

        Value::Object(rs) => !matches!(rt.object_get(rs, "autoDestroy"), Value::Boolean(false)),
        _ => true,
    }
}

fn readable_from_set_index(rt: &mut Runtime, stream_id: rusty_js_runtime::ObjectRef, index: usize) {
    rt.obj_mut(stream_id)
        .set_own("__riter_index".into(), Value::Number(index as f64));
}

fn readable_chunk_units(
    rt: &mut Runtime,
    stream_id: rusty_js_runtime::ObjectRef,
    chunk: &Value,
) -> f64 {
    if readable_object_mode(rt, stream_id) {
        return 1.0;
    }
    match chunk {
        Value::String(s) => s.as_str().len() as f64,
        Value::Object(id) => match rt.object_get(*id, "length") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n,
            _ => 1.0,
        },
        _ => 1.0,
    }
}

fn readable_state_number(rt: &Runtime, stream_id: rusty_js_runtime::ObjectRef, key: &str) -> f64 {
    match rt.object_get(stream_id, "_readableState") {
        Value::Object(rs) => match rt.object_get(rs, key) {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

fn readable_state_set(
    rt: &mut Runtime,
    stream_id: rusty_js_runtime::ObjectRef,
    key: &str,
    value: Value,
) {
    if let Value::Object(rs) = rt.object_get(stream_id, "_readableState") {
        rt.object_set(rs, key.into(), value.clone());
    }

    if key == "length" {
        rt.object_set(stream_id, "readableLength".into(), value);
    }
}

fn stream_mark_readable_drained(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef) -> bool {
    if !matches!(rt.object_get(obj, "__rended"), Value::Boolean(true))
        || matches!(rt.object_get(obj, "__endfired"), Value::Boolean(true))
    {
        return false;
    }
    let drained = match rt.object_get(obj, "__rbuf") {
        Value::Object(buf) => {

            let head = if matches!(rt.object_get(obj, "__rbuf_source"), Value::Boolean(true)) {
                match rt.object_get(obj, "__riter_index") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                    _ => 0,
                }
            } else {
                stream_buffer_head(rt, buf)
            };
            head >= rt.array_length(buf)
        }
        _ => true,
    };
    if !drained {
        return false;
    }
    rt.object_set(obj, "__endfired".into(), Value::Boolean(true));
    rt.object_set(obj, "readableEnded".into(), Value::Boolean(true));
    readable_state_set(rt, obj, "ended", Value::Boolean(true));
    true
}

fn stream_finish_readable_if_drained(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef) {
    if !stream_mark_readable_drained(rt, obj) {
        return;
    }
    stream_emit(rt, obj, "end", Vec::new());
    stream_end_duplex_writable_after_readable(rt, obj);
    stream_emit(rt, obj, "close", Vec::new());
}

fn stream_finish_readable_if_drained_after_pull(
    rt: &mut Runtime,
    obj: rusty_js_runtime::ObjectRef,
) {
    if !stream_mark_readable_drained(rt, obj) {
        return;
    }
    rt.enqueue_nexttick_rooted("stream readable end", vec![obj], move |rt| {
        stream_emit(rt, obj, "end", Vec::new());
        stream_end_duplex_writable_after_readable(rt, obj);
        stream_emit(rt, obj, "close", Vec::new());
        Ok(())
    });
}

fn stream_end_duplex_writable_after_readable(
    rt: &mut Runtime,
    stream: rusty_js_runtime::ObjectRef,
) {
    if !matches!(rt.object_get(stream, "__stream_kind"), Value::String(ref kind) if kind.as_str() == "Duplex")
        || !matches!(
            rt.object_get(stream, "allowHalfOpen"),
            Value::Boolean(false)
        )
        || matches!(rt.object_get(stream, "writableEnded"), Value::Boolean(true))
        || matches!(rt.object_get(stream, "_writableState"), Value::Object(state) if matches!(rt.object_get(state, "ended"), Value::Boolean(true)))
    {
        return;
    }
    let end = rt.object_get(stream, "end");
    if rt.is_callable(&end) {
        let _ = rt.call_function(end, Value::Object(stream), Vec::new());
    }
}

fn install_stream_async_dispose(rt: &mut Runtime, proto: rusty_js_runtime::ObjectRef) {
    register_method(rt, proto, "@@asyncDispose", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let promise = rusty_js_runtime::promise::new_promise(rt);
        let error = rusty_js_runtime::intrinsics::make_error_instance(
            rt,
            "Error",
            "The operation was aborted",
        )
        .map(|id| {
            rt.object_set(
                id,
                "name".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "AbortError",
                ))),
            );
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ABORT_ERR",
                ))),
            );
            Value::Object(id)
        })
        .unwrap_or(Value::Undefined);
        let destroy = rt.object_get(this, "destroy");
        if rt.is_callable(&destroy) {
            let _ = rt.call_function(destroy, Value::Object(this), vec![error]);
        }
        rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        Ok(Value::Object(promise))
    });
    let dispose = rt.object_get(proto, "@@asyncDispose");
    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
            rt.obj_mut(proto).dict_mut().insert(
                PropertyKey::Symbol(symbol),
                PropertyDescriptor {
                    value: dispose,
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
}

fn async_iter_flow_pump(rt: &mut Runtime, stream: rusty_js_runtime::ObjectRef) {
    if !matches!(rt.object_get(stream, "__async_iter"), Value::Object(_))
        || !matches!(rt.object_get(stream, "__flowing"), Value::Boolean(true))
        || matches!(rt.object_get(stream, "__endfired"), Value::Boolean(true))
        || matches!(rt.object_get(stream, "destroyed"), Value::Boolean(true))
    {
        return;
    }
    let next = rt.object_get(stream, "next");
    if !rt.is_callable(&next) {
        return;
    }
    let p = match rt.call_function(next, Value::Object(stream), Vec::new()) {
        Ok(v) => v,
        Err(_) => return,
    };
    let then = match &p {
        Value::Object(pid) => rt.object_get(*pid, "then"),
        _ => Value::Undefined,
    };
    if !rt.is_callable(&then) {
        return;
    }
    let on_ful = make_callable_rooted(rt, "readable.asyncPump", vec![stream], move |rt, a| {
        if matches!(rt.object_get(stream, "destroyed"), Value::Boolean(true)) {
            return Ok(Value::Undefined);
        }
        let result = a.first().cloned().unwrap_or(Value::Undefined);
        let (value, done) = match &result {
            Value::Object(rid) => (
                rt.object_get(*rid, "value"),
                matches!(rt.object_get(*rid, "done"), Value::Boolean(true)),
            ),
            _ => (Value::Undefined, true),
        };
        if done {
            if !matches!(rt.object_get(stream, "__endfired"), Value::Boolean(true)) {
                rt.object_set(stream, "__endfired".into(), Value::Boolean(true));
                rt.object_set(stream, "readableEnded".into(), Value::Boolean(true));
                readable_state_set(rt, stream, "ended", Value::Boolean(true));
                stream_emit_checked(rt, stream, "end", Vec::new())?;
                stream_emit_checked(rt, stream, "close", Vec::new())?;
            }
        } else {

            let value = if matches!(
                rt.object_get(stream, "__coerce_buffer"),
                Value::Boolean(true)
            ) {
                match &value {
                    Value::String(_) | Value::Object(_) => {
                        let buf_ctor = rt.global_get("Buffer");
                        if let Value::Object(bc) = buf_ctor {
                            let from = rt.object_get(bc, "from");
                            if rt.is_callable(&from) {
                                match rt.call_function(from, buf_ctor.clone(), vec![value.clone()])
                                {
                                    Ok(b) => b,
                                    Err(_) => value,
                                }
                            } else {
                                value
                            }
                        } else {
                            value
                        }
                    }
                    _ => value,
                }
            } else {
                value
            };
            stream_emit_checked(rt, stream, "data", vec![value])?;
            async_iter_flow_pump(rt, stream);
        }
        Ok(Value::Undefined)
    });
    let on_rej = make_callable_rooted(rt, "readable.asyncPumpErr", vec![stream], move |rt, a| {
        let err = a.first().cloned().unwrap_or(Value::Undefined);
        stream_emit_checked(rt, stream, "error", vec![err])?;
        Ok(Value::Undefined)
    });
    let _ = rt.call_function(then, p, vec![Value::Object(on_ful), Value::Object(on_rej)]);
}

fn make_stream_buffer_from_chunks(
    rt: &mut Runtime,
    chunks: impl IntoIterator<Item = Value>,
) -> rusty_js_runtime::ObjectRef {
    let mut rbuf = RtObject::new_array();
    rbuf.array_dense = true;
    rbuf.dense_elements.extend(chunks);
    let rbuf = rt.alloc_object(rbuf);
    stream_buffer_set_head(rt, rbuf, 0);
    rbuf
}

fn materialize_source_backed_rbuf(
    rt: &mut Runtime,
    stream_id: rusty_js_runtime::ObjectRef,
    source_id: rusty_js_runtime::ObjectRef,
) -> rusty_js_runtime::ObjectRef {
    let len = rt.array_length(source_id);
    let mut rbuf = RtObject::new_array();
    rbuf.array_dense = true;
    rbuf.dense_elements.reserve(len);
    for i in 0..len {
        rbuf.dense_elements
            .push(rt.object_get(source_id, &i.to_string()));
    }
    let rbuf = rt.alloc_object(rbuf);
    let head = match rt.object_get(stream_id, "__riter_index") {
        Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
        _ => 0,
    };
    stream_buffer_set_head(rt, rbuf, head.min(len));
    rt.object_set(stream_id, "__rbuf".into(), Value::Object(rbuf));
    rt.object_set(stream_id, "__rbuf_source".into(), Value::Boolean(false));
    rbuf
}

fn stream_buffer_push_tail(
    rt: &mut Runtime,
    buf: rusty_js_runtime::ObjectRef,
    head: usize,
) -> usize {
    match rt.object_get(buf, "__rbuf_push_tail") {
        Value::Number(n) if n.is_finite() && n >= head as f64 => n as usize,
        _ => head,
    }
}

fn stream_buffer_set_push_tail(rt: &mut Runtime, buf: rusty_js_runtime::ObjectRef, tail: usize) {
    rt.object_set(buf, "__rbuf_push_tail".into(), Value::Number(tail as f64));
}

fn stream_drain(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef) {
    if !matches!(rt.object_get(obj, "__flowing"), Value::Boolean(true)) {
        return;
    }
    let buf = match rt.object_get(obj, "__rbuf") {
        Value::Object(b) => b,
        _ => return,
    };
    loop {
        if !matches!(rt.object_get(obj, "__flowing"), Value::Boolean(true)) {
            break;
        }
        if matches!(
            rt.object_get(obj, "__stream_demand_gate"),
            Value::Boolean(true)
        ) && !matches!(rt.object_get(obj, "__stream_demand"), Value::Boolean(true))
        {
            break;
        }
        let len = rt.array_length(buf);
        let head = stream_buffer_head(rt, buf);
        if head >= len {
            break;
        }
        let encoded_byte_mode = matches!(rt.object_get(obj, "__rs_encoding"), Value::String(_))
            && !readable_object_mode(rt, obj);
        let chunk = if encoded_byte_mode {

            let mut bytes = Vec::new();
            for index in head..len {
                let chunk = rt.object_get(buf, &index.to_string());
                bytes.extend_from_slice(&consume_chunk_bytes(rt, &chunk));
            }
            stream_buffer_set_head(rt, buf, len);
            readable_state_set(rt, obj, "length", Value::Number(0.0));
            crate::net::net_buffer_from_bytes(rt, &bytes)
        } else {
            let chunk = rt.object_get(buf, &head.to_string());
            stream_buffer_set_head(rt, buf, head + 1);

            let next_length = (readable_state_number(rt, obj, "length")
                - readable_chunk_units(rt, obj, &chunk))
            .max(0.0);
            readable_state_set(rt, obj, "length", Value::Number(next_length));
            chunk
        };

        let chunk = match rt.object_get(obj, "__rs_encoding") {
            Value::String(enc) if matches!(chunk, Value::Object(_)) => {
                if enc.as_str() == "base64" {

                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        b64_incremental(rt, obj, &chunk),
                    )))
                } else {
                    let ts = rt.object_get(
                        if let Value::Object(c) = chunk {
                            c
                        } else {
                            unreachable!()
                        },
                        "toString",
                    );
                    if rt.is_callable(&ts) {
                        let encv = Value::String(enc);
                        rt.call_function(ts, chunk.clone(), vec![encv])
                            .unwrap_or(chunk)
                    } else {
                        chunk
                    }
                }
            }
            _ => chunk,
        };
        stream_emit(rt, obj, "data", vec![chunk]);
        rt.object_set(obj, "readableDidRead".into(), Value::Boolean(true));

        if matches!(
            rt.object_get(obj, "__stream_demand_gate"),
            Value::Boolean(true)
        ) {
            rt.set_engine_sentinel(obj, "__stream_demand", Value::Boolean(false));
        }
    }
    if matches!(rt.object_get(obj, "__rended"), Value::Boolean(true))
        && !matches!(rt.object_get(obj, "__endfired"), Value::Boolean(true))
    {
        rt.object_set(obj, "__endfired".into(), Value::Boolean(true));
        readable_state_set(rt, obj, "reading", Value::Boolean(false));
        readable_state_set(rt, obj, "readingMore", Value::Boolean(false));

        if matches!(rt.object_get(obj, "__rs_encoding"), Value::String(ref s) if s.as_str() == "base64")
        {
            let tail = b64_flush(rt, obj);
            if !tail.is_empty() {
                let tv = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(tail)));
                stream_emit(rt, obj, "data", vec![tv]);
            }
        }

        rt.object_set(obj, "readableEnded".into(), Value::Boolean(true));

        rt.object_set(obj, "readable".into(), Value::Boolean(false));
        if let Value::Object(rs) = rt.object_get(obj, "_readableState") {
            rt.object_set(rs, "ended".into(), Value::Boolean(true));
        }
        stream_emit(rt, obj, "end", Vec::new());
        stream_end_duplex_writable_after_readable(rt, obj);
        stream_emit(rt, obj, "close", Vec::new());
    }
}

fn stream_end_transform_readable(rt: &mut Runtime, this: rusty_js_runtime::ObjectRef) {
    let end_readable = make_callable(rt, "stream.flushCb", move |rt, _a| {
        if !matches!(rt.object_get(this, "__rended"), Value::Boolean(true)) {
            rt.object_set(this, "__rended".into(), Value::Boolean(true));
            rt.object_set(this, "readable".into(), Value::Boolean(false));
            readable_state_set(rt, this, "ended", Value::Boolean(true));
            readable_state_set(rt, this, "reading", Value::Boolean(false));
            stream_emit_checked(rt, this, "readable", Vec::new())?;
            stream_finish_readable_if_drained(rt, this);
            stream_drain(rt, this);
        }
        Ok(Value::Undefined)
    });
    let opts_flush = match rt.object_get(this, "_options") {
        Value::Object(o) => rt.object_get(o, "flush"),
        _ => Value::Undefined,
    };
    let flusher = if rt.is_callable(&opts_flush) {
        opts_flush
    } else {
        rt.object_get(this, "_flush")
    };
    if rt.is_callable(&flusher) && !stream_is_default_template(rt, &flusher) {
        let _ = rt.call_function(
            flusher,
            Value::Object(this),
            vec![Value::Object(end_readable)],
        );
    } else {
        let _ = rt.call_function(Value::Object(end_readable), Value::Object(this), Vec::new());
    }
}

fn stream_schedule_read(rt: &mut Runtime, obj: rusty_js_runtime::ObjectRef) {
    if matches!(rt.object_get(obj, "destroyed"), Value::Boolean(true)) {
        return;
    }
    if matches!(rt.object_get(obj, "__constructing"), Value::Boolean(true)) {
        rt.set_engine_sentinel(obj, "__construct_read_pending", Value::Boolean(true));
        return;
    }
    if matches!(
        rt.object_get(obj, "__stream_read_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    let read = rt.object_get(obj, "_read");
    if !rt.is_callable(&read) || stream_is_default_template(rt, &read) {
        return;
    }
    readable_state_set(rt, obj, "reading", Value::Boolean(true));
    rt.object_set(obj, "__stream_read_scheduled".into(), Value::Boolean(true));

    rt.enqueue_macrotask_rooted("stream readable _read", vec![obj], move |rt| {
        rt.object_set(obj, "__stream_read_scheduled".into(), Value::Boolean(false));
        if matches!(rt.object_get(obj, "__rended"), Value::Boolean(true))
            || matches!(rt.object_get(obj, "destroyed"), Value::Boolean(true))
        {
            readable_state_set(rt, obj, "reading", Value::Boolean(false));
            return Ok(());
        }

        let buffered = readable_state_number(rt, obj, "length");
        let high_water_mark = match rt.object_get(obj, "_readableState") {
            Value::Object(rs) => match rt.object_get(rs, "highWaterMark") {
                Value::Number(n) if n.is_finite() && n > 0.0 => n,
                _ => 16384.0,
            },
            _ => 16384.0,
        };
        if buffered >= high_water_mark {
            readable_state_set(rt, obj, "reading", Value::Boolean(false));
            return Ok(());
        }
        let read = rt.object_get(obj, "_read");
        if rt.is_callable(&read) && !stream_is_default_template(rt, &read) {
            let _ = rt.call_function(
                read,
                Value::Object(obj),
                vec![Value::Number(high_water_mark)],
            );
        }
        Ok(())
    });
}

fn stream_push_value(
    rt: &mut Runtime,
    this: rusty_js_runtime::ObjectRef,
    chunk: &Value,
) -> Result<bool, RuntimeError> {

    let source_pending = matches!(rt.object_get(this, "__rbuf_source"), Value::Boolean(true))
        && match (
            rt.object_get(this, "__rbuf"),
            rt.object_get(this, "__riter_index"),
        ) {
            (Value::Object(source), Value::Number(n)) if n.is_finite() && n >= 0.0 => {
                (n as usize) < rt.array_length(source)
            }
            (Value::Object(source), _) => rt.array_length(source) > 0,
            _ => false,
        };
    if (matches!(rt.object_get(this, "__rended"), Value::Boolean(true)) && !source_pending)
        || !matches!(rt.object_get(this, "readable"), Value::Boolean(true))
    {
        stream_emit_coded_error_nexttick(
            rt,
            this,
            "ERR_STREAM_PUSH_AFTER_EOF",
            "stream.push() after EOF",
        );
        return Ok(false);
    }
    if matches!(chunk, Value::String(ref s) if s.as_str().is_empty())
        && !crate::stream::readable_object_mode(rt, this)
    {
        stream_schedule_read(rt, this);
        return Ok(true);
    }
    let mut buf = match rt.object_get(this, "__rbuf") {
        Value::Object(b) => b,
        _ => return Ok(true),
    };
    if matches!(rt.object_get(this, "__rbuf_source"), Value::Boolean(true)) {
        buf = materialize_source_backed_rbuf(rt, this, buf);
    }
    let len = rt.array_length(buf);
    let head = stream_buffer_head(rt, buf);
    let ended = matches!(rt.object_get(this, "__rended"), Value::Boolean(true));
    if ended && head > 0 && head < len {
        let tail = stream_buffer_push_tail(rt, buf, head).min(len);
        for i in (tail..len).rev() {
            let v = rt.object_get(buf, &i.to_string());
            rt.object_set(buf, (i + 1).to_string(), v);
        }
        rt.object_set(buf, tail.to_string(), chunk.clone());
        stream_buffer_set_push_tail(rt, buf, tail + 1);
    } else {
        rt.object_set(buf, len.to_string(), chunk.clone());
    }
    rt.object_set(buf, "length".into(), Value::Number((len + 1) as f64));
    let next_length =
        readable_state_number(rt, this, "length") + readable_chunk_units(rt, this, chunk);
    readable_state_set(rt, this, "length", Value::Number(next_length));
    let high_water_mark = readable_state_number(rt, this, "highWaterMark");
    if next_length < high_water_mark {
        stream_schedule_read(rt, this);
    }
    stream_emit(rt, this, "readable", Vec::new());
    let defer_encoded_drain = matches!(rt.object_get(this, "__rs_encoding"), Value::String(_))
        && !readable_object_mode(rt, this)
        && matches!(rt.object_get(this, "__flowing"), Value::Boolean(true));
    if defer_encoded_drain {
        if !matches!(
            rt.object_get(this, "__stream_drain_scheduled"),
            Value::Boolean(true)
        ) {
            rt.object_set(
                this,
                "__stream_drain_scheduled".into(),
                Value::Boolean(true),
            );
            rt.enqueue_nexttick_rooted("stream encoded drain", vec![this], move |rt| {
                rt.object_set(
                    this,
                    "__stream_drain_scheduled".into(),
                    Value::Boolean(false),
                );
                stream_drain(rt, this);
                Ok(())
            });
        }
    } else {
        stream_drain(rt, this);
    }

    Ok(!ended && (high_water_mark == 0.0 || next_length < high_water_mark))
}

fn stream_has_callable_transform_impl(rt: &mut Runtime, this: rusty_js_runtime::ObjectRef) -> bool {
    let opts = rt.object_get(this, "_options");
    if let Value::Object(o) = opts {
        if rt.is_callable(&rt.object_get(o, "transform")) {
            return true;
        }
    }
    let transform = rt.object_get(this, "_transform");
    rt.is_callable(&transform) && !stream_is_default_template(rt, &transform)
}

fn stream_is_default_template(rt: &mut Runtime, value: &Value) -> bool {
    match value {
        Value::Object(f) => matches!(
            rt.object_get(*f, "__cruft_stream_default_template"),
            Value::Boolean(true)
        ),
        _ => false,
    }
}

fn install_stream_default_template(
    rt: &mut Runtime,
    proto: rusty_js_runtime::ObjectRef,
    name: &str,
) {
    let f = make_callable(rt, name, |_rt, _args| Ok(Value::Undefined));
    rt.obj_mut(f).set_own_internal(
        "__cruft_stream_default_template".into(),
        Value::Boolean(true),
    );
    rt.object_set(proto, name.into(), Value::Object(f));
}

fn stream_chunk_is_binary(rt: &Runtime, v: &Value) -> bool {
    match v {
        Value::String(_) => true,
        Value::Object(id) => rt.obj(*id).is_buffer || rt.typed_array_views.contains_key(id),
        _ => false,
    }
}

fn stream_encoding_supported(encoding: &str) -> bool {
    matches!(
        encoding,
        "utf8"
            | "utf-8"
            | "utf16le"
            | "ucs2"
            | "ucs-2"
            | "base64"
            | "base64url"
            | "latin1"
            | "binary"
            | "ascii"
            | "hex"
    )
}

fn stream_received_desc(rt: &Runtime, v: &Value) -> String {
    use rusty_js_runtime::abstract_ops::to_string;
    match v {
        Value::Number(_) => format!("type number ({})", to_string(v).as_str()),
        Value::Boolean(_) => format!("type boolean ({})", to_string(v).as_str()),
        Value::BigInt(_) => format!("type bigint ({}n)", to_string(v).as_str()),
        Value::Symbol(_) => format!("type symbol ({})", to_string(v).as_str()),
        Value::Undefined => "undefined".to_string(),
        Value::Object(id) => {
            let name = match rt.obj(*id).proto {
                Some(p) => match rt.object_get(p, "constructor") {
                    Value::Object(cid) => match rt.object_get(cid, "name") {
                        Value::String(s) if !s.as_str().is_empty() => s.as_str().to_string(),
                        _ => "Object".to_string(),
                    },
                    _ => "Object".to_string(),
                },
                None => "Object".to_string(),
            };
            format!("an instance of {name}")
        }
        _ => to_string(v).as_str().to_string(),
    }
}

fn stream_coded_error(rt: &mut Runtime, code: &str, msg: &str) -> RuntimeError {
    crate::node_stubs::node_code_error(rt, "TypeError", code, msg)
}

fn validate_stream_high_water_mark(
    rt: &mut Runtime,
    options: rusty_js_runtime::ObjectRef,
) -> Result<(), RuntimeError> {
    let value = rt.object_get(options, "highWaterMark");
    if matches!(value, Value::Undefined)
        || matches!(value, Value::Number(n) if n.is_finite() && n >= 0.0)
    {
        return Ok(());
    }
    let received = match value {
        Value::Boolean(value) => value.to_string(),
        Value::String(ref value) => format!("'{}'", value.as_str()),
        Value::Number(value) if value.is_nan() => "NaN".to_string(),
        Value::Object(_) => "{}".to_string(),
        _ => rusty_js_runtime::abstract_ops::to_string(&value)
            .as_str()
            .to_string(),
    };
    Err(stream_coded_error(
        rt,
        "ERR_INVALID_ARG_VALUE",
        &format!("The property 'options.highWaterMark' is invalid. Received {received}"),
    ))
}

fn stream_emit_coded_error_nexttick(
    rt: &mut Runtime,
    stream: rusty_js_runtime::ObjectRef,
    code: &str,
    message: &str,
) {
    let error = match stream_coded_error(rt, code, message) {
        RuntimeError::Thrown(value) => value,
        RuntimeError::TypeError(message) => {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
        }
        _ => Value::Undefined,
    };
    let mut roots = vec![stream];
    if let Value::Object(error_id) = &error {
        roots.push(*error_id);
    }
    rt.enqueue_nexttick_rooted("stream coded error", roots, move |rt| {
        stream_emit(rt, stream, "error", vec![error.clone()]);
        Ok(())
    });
}

fn web_stream_add_terminal_observer(
    rt: &mut Runtime,
    stream: rusty_js_runtime::value::ObjectRef,
    observer: rusty_js_runtime::value::ObjectRef,
) -> bool {
    let Value::Object(observers) = rt.object_get(stream, "__cruft_terminalObservers") else {
        return false;
    };
    let index = match rt.object_get(observers, "length") {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => return false,
    };
    rt.object_set(observers, index.to_string().into(), Value::Object(observer));
    rt.object_set(
        observers,
        "length".into(),
        Value::Number((index + 1) as f64),
    );
    true
}

fn web_stream_kind(rt: &Runtime, stream: rusty_js_runtime::value::ObjectRef) -> Option<bool> {
    if !matches!(
        rt.object_get(stream, "__cruft_terminalObservers"),
        Value::Object(_)
    ) {
        return None;
    }
    if rt.is_callable(&rt.object_get(stream, "getReader")) {
        return Some(true);
    }
    if rt.is_callable(&rt.object_get(stream, "getWriter")) {
        return Some(false);
    }
    None
}

pub fn make_internal_add_abort_signal_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let module = new_object(rt);
    register_method(rt, module, "addAbortSignalNoValidate", |rt, args| {
        let signal = args.first().cloned().unwrap_or(Value::Undefined);
        let stream = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !matches!(signal, Value::Object(_)) {
            return Ok(stream);
        }
        let public_stream = rt.global_get("stream");
        let add_abort_signal = match public_stream {
            Value::Object(id) => rt.object_get(id, "addAbortSignal"),
            _ => Value::Undefined,
        };
        if rt.is_callable(&add_abort_signal) {
            rt.call_function(add_abort_signal, public_stream, vec![signal, stream])
        } else {
            Ok(stream)
        }
    });
    module
}

pub fn make_internal_end_of_stream_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let module = new_object(rt);
    let key = "__cruft_stream_k_eos_node_synchronous_callback";
    let symbol = match rt.global_get(key) {
        Value::Symbol(symbol) => symbol,
        _ => {
            let symbol = Rc::new("nodejs.stream.eos.syncCallback".to_string());
            rt.define_global_property(key, Value::Symbol(symbol.clone()));
            symbol
        }
    };
    rt.object_set(
        module,
        "kEosNodeSynchronousCallback".into(),
        Value::Symbol(symbol),
    );
    module
}

pub fn make_internal_streams_state_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let module = new_object(rt);
    register_method(rt, module, "getDefaultHighWaterMark", |rt, args| {
        rt.materialize_lazy_host_module("stream");
        let stream = rt.global_get("stream");
        let getter = match &stream {
            Value::Object(id) => rt.object_get(*id, "getDefaultHighWaterMark"),
            _ => Value::Undefined,
        };
        rt.call_function(getter, stream, args.to_vec())
    });
    module
}

pub fn make_internal_webstreams_adapters_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let ns = new_object(rt);
    register_method(rt, ns, "newReadableStreamFromStreamReadable", |rt, args| {
        rt.materialize_lazy_host_module("stream");
        let stream = rt.global_get("stream");
        let readable = match stream {
            Value::Object(module) => rt.object_get(module, "Readable"),
            _ => Value::Undefined,
        };
        let to_web = match readable {
            Value::Object(ctor) => rt.object_get(ctor, "toWeb"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&to_web) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_STATE",
                "Readable.toWeb is unavailable",
            ));
        }
        rt.call_function(to_web, readable, args.to_vec())
    });
    register_method(rt, ns, "newStreamReadableFromReadableStream", |rt, args| {
        rt.materialize_lazy_host_module("stream");
        let stream = rt.global_get("stream");
        let readable = match stream {
            Value::Object(module) => rt.object_get(module, "Readable"),
            _ => Value::Undefined,
        };
        let from_web = match readable {
            Value::Object(ctor) => rt.object_get(ctor, "fromWeb"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&from_web) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_STATE",
                "Readable.fromWeb is unavailable",
            ));
        }
        rt.call_function(from_web, readable, args.to_vec())
    });
    register_method(rt, ns, "newWritableStreamFromStreamWritable", |rt, args| {
        rt.materialize_lazy_host_module("stream");
        let stream = rt.global_get("stream");
        let writable = match stream {
            Value::Object(module) => rt.object_get(module, "Writable"),
            _ => Value::Undefined,
        };
        let to_web = match writable {
            Value::Object(ctor) => rt.object_get(ctor, "toWeb"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&to_web) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_STATE",
                "Writable.toWeb is unavailable",
            ));
        }
        rt.call_function(to_web, writable, args.to_vec())
    });
    register_method(rt, ns, "newReadableWritablePairFromDuplex", |rt, args| {
        rt.materialize_lazy_host_module("stream");
        let stream = rt.global_get("stream");
        let duplex = match stream {
            Value::Object(module) => rt.object_get(module, "Duplex"),
            _ => Value::Undefined,
        };
        let to_web = match duplex {
            Value::Object(ctor) => rt.object_get(ctor, "toWeb"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&to_web) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_STATE",
                "Duplex.toWeb is unavailable",
            ));
        }
        rt.call_function(to_web, duplex, args.to_vec())
    });
    register_method(
        rt,
        ns,
        "newStreamDuplexFromReadableWritablePair",
        |rt, args| {
            rt.materialize_lazy_host_module("stream");
            let stream = rt.global_get("stream");
            let duplex = match stream {
                Value::Object(module) => rt.object_get(module, "Duplex"),
                _ => Value::Undefined,
            };
            let from_web = match duplex {
                Value::Object(ctor) => rt.object_get(ctor, "fromWeb"),
                _ => Value::Undefined,
            };
            if !rt.is_callable(&from_web) {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_STATE",
                    "Duplex.fromWeb is unavailable",
                ));
            }
            rt.call_function(from_web, duplex, args.to_vec())
        },
    );
    register_method(rt, ns, "newReadableStreamFromStreamBase", |rt, args| {
        let stream = match args.first() {
            Some(Value::Object(stream))
                if rt.is_callable(&rt.object_get(*stream, "readBuffer")) =>
            {
                *stream
            }
            _ => {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"streamBase\" argument must be a JSStream",
                ))
            }
        };
        if !matches!(rt.object_get(stream, "onread"), Value::Undefined) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_STATE",
                "JSStream already has an onread callback",
            ));
        }
        let source = new_object(rt);
        rt.object_set(source, "stream".into(), Value::Object(stream));
        register_method(rt, source, "start", move |rt, args| {
            let controller = args.first().cloned().unwrap_or(Value::Undefined);
            let Value::Object(controller) = controller else {
                return Ok(Value::Undefined);
            };
            let onread = make_callable_rooted(
                rt,
                "JSStream Web read",
                vec![controller],
                move |rt, values| {
                    let chunk = values.first().cloned().unwrap_or(Value::Null);
                    let method = if matches!(chunk, Value::Null | Value::Undefined) {
                        "close"
                    } else {
                        "enqueue"
                    };
                    let callback = rt.object_get(controller, method);
                    let call_args = if method == "close" {
                        Vec::new()
                    } else {
                        vec![chunk]
                    };
                    let _ = rt.call_function(callback, Value::Object(controller), call_args);
                    Ok(Value::Undefined)
                },
            );
            rt.object_set(stream, "onread".into(), Value::Object(onread));
            Ok(Value::Undefined)
        });
        register_method(rt, source, "cancel", move |rt, _args| {
            use rusty_js_runtime::promise::{new_promise, resolve_promise};
            let promise = new_promise(rt);
            let request = new_object(rt);
            let complete = make_callable_rooted(
                rt,
                "JSStream shutdown complete",
                vec![promise],
                move |rt, _| {
                    resolve_promise(rt, promise, Value::Undefined);
                    Ok(Value::Undefined)
                },
            );
            rt.object_set(request, "oncomplete".into(), Value::Object(complete));
            let shutdown = rt.object_get(stream, "shutdown");
            if rt.is_callable(&shutdown) {
                let _ = rt.call_function(
                    shutdown,
                    Value::Object(stream),
                    vec![Value::Object(request)],
                );
            } else {
                resolve_promise(rt, promise, Value::Undefined);
            }
            Ok(Value::Object(promise))
        });
        rt.materialize_lazy_global("ReadableStream");
        rt.construct(rt.global_get("ReadableStream"), vec![Value::Object(source)])
    });
    register_method(rt, ns, "newWritableStreamFromStreamBase", |rt, args| {
        let stream = match args.first() {
            Some(Value::Object(stream)) if rt.is_callable(&rt.object_get(*stream, "shutdown")) => {
                *stream
            }
            _ => {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"streamBase\" argument must be a JSStream",
                ))
            }
        };
        let source = new_object(rt);
        register_method(rt, source, "write", move |rt, args| {
            use rusty_js_runtime::promise::{new_promise, resolve_promise};
            let chunk = args.first().cloned().unwrap_or(Value::Undefined);
            let promise = new_promise(rt);
            let request = new_object(rt);
            let complete = make_callable_rooted(
                rt,
                "JSStream write complete",
                vec![promise],
                move |rt, _| {
                    resolve_promise(rt, promise, Value::Undefined);
                    Ok(Value::Undefined)
                },
            );
            rt.object_set(request, "oncomplete".into(), Value::Object(complete));
            let onwrite = rt.object_get(stream, "onwrite");
            if rt.is_callable(&onwrite) {
                let buffers = rt.alloc_object(RtObject::new_array());
                rt.object_set(buffers, "0".into(), chunk);
                rt.object_set(buffers, "length".into(), Value::Number(1.0));
                let _ = rt.call_function(
                    onwrite,
                    Value::Object(stream),
                    vec![Value::Object(request), Value::Object(buffers)],
                );
            } else {
                resolve_promise(rt, promise, Value::Undefined);
            }
            Ok(Value::Object(promise))
        });
        rt.materialize_lazy_global("WritableStream");
        rt.construct(rt.global_get("WritableStream"), vec![Value::Object(source)])
    });
    ns
}

pub fn make_internal_webstreams_readable_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let module = new_object(rt);
    register_method(rt, module, "isReadableStream", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(Value::Boolean(
            matches!(value, Value::Object(id) if matches!(rt.object_get(id, "_state"), Value::String(_)) && matches!(rt.object_get(id, "_controller"), Value::Object(_))),
        ))
    });
    register_method(rt, module, "isReadableByteStreamController", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(Value::Boolean(
            matches!(value, Value::Object(id) if matches!(rt.object_get(id, "_byobRequest"), Value::Object(_) | Value::Null | Value::Undefined) && matches!(rt.object_get(id, "_queueTotalSize"), Value::Number(_))),
        ))
    });
    module
}

pub fn make_internal_webstreams_writable_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let module = new_object(rt);
    register_method(rt, module, "isWritableStream", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(Value::Boolean(
            matches!(value, Value::Object(id) if matches!(rt.object_get(id, "_state"), Value::String(_)) && matches!(rt.object_get(id, "_writer"), Value::Object(_) | Value::Undefined)),
        ))
    });
    module
}

pub fn make_internal_webstreams_transform_module(rt: &mut Runtime) -> rusty_js_runtime::ObjectRef {
    let module = new_object(rt);
    register_method(rt, module, "isTransformStream", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(Value::Boolean(
            matches!(value, Value::Object(id) if matches!(rt.object_get(id, "_readable"), Value::Object(_)) && matches!(rt.object_get(id, "_writable"), Value::Object(_))),
        ))
    });
    module
}

pub(crate) fn make_stream_instance(
    rt: &mut Runtime,
    opts: Option<rusty_js_runtime::ObjectRef>,
    receiver: Option<rusty_js_runtime::ObjectRef>,
    kind: &str,
    prototype: Option<rusty_js_runtime::ObjectRef>,
    initial_rbuf: Option<rusty_js_runtime::ObjectRef>,
    initial_rended: bool,
    initial_riter_index: Option<f64>,
) -> rusty_js_runtime::ObjectRef {

    let fresh_instance = receiver.is_none();
    let id = if let Some(r) = receiver {
        r
    } else {
        rt.alloc_object(RtObject::new_ordinary())
    };

    let _instance_root = rt.push_temporary_value_roots(&[Value::Object(id)]);
    if let Some(proto) = prototype {
        rt.set_object_prototype_internal(id, Some(proto));
    }
    if !fresh_instance && kind == "Stream" {
        let has_userland_stream_state = |rt: &mut Runtime, key: &str| -> bool {
            let k = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key)));
            matches!(
                rt.object_get_own_property_descriptor_via(&Value::Object(id), &k),
                Ok(Value::Object(_))
            )
        };
        if has_userland_stream_state(rt, "_readableState")
            || has_userland_stream_state(rt, "_writableState")
        {
            return id;
        }
    }
    let rbuf = initial_rbuf.unwrap_or_else(|| {
        let mut rbuf_obj = RtObject::new_array();
        rbuf_obj.array_dense = true;
        let rbuf = rt.alloc_object(rbuf_obj);
        rt.object_set(rbuf, "length".into(), Value::Number(0.0));
        stream_buffer_set_head(rt, rbuf, 0);
        rbuf
    });

    let rs = rt.alloc_object(RtObject::new_ordinary());

    let rs_buf = rbuf;

    let rs_pipes = rt.alloc_object(RtObject::new_array());
    {
        let rs_obj = rt.obj_mut(rs);
        rs_obj.set_own("highWaterMark".into(), Value::Number(16384.0));
        rs_obj.set_own("buffer".into(), Value::Object(rs_buf));
        rs_obj.set_own("length".into(), Value::Number(0.0));
        rs_obj.set_own("ended".into(), Value::Boolean(false));
        rs_obj.set_own("reading".into(), Value::Boolean(false));
        rs_obj.set_own("readingMore".into(), Value::Boolean(false));
        rs_obj.set_own("flowing".into(), Value::Null);
        rs_obj.set_own("readableListening".into(), Value::Boolean(false));
        rs_obj.set_own("needReadable".into(), Value::Boolean(false));
        rs_obj.set_own("emittedReadable".into(), Value::Boolean(false));
        rs_obj.set_own("errored".into(), Value::Null);
        rs_obj.set_own("errorEmitted".into(), Value::Boolean(false));
        rs_obj.set_own("pipes".into(), Value::Object(rs_pipes));
        rs_obj.set_own("pipesCount".into(), Value::Number(0.0));
    }
    let ws = if kind == "Readable" {
        None
    } else {
        let ws = rt.alloc_object(RtObject::new_ordinary());
        let ws_buf = rt.alloc_object(RtObject::new_array());
        {
            let ws_obj = rt.obj_mut(ws);
            ws_obj.set_own("highWaterMark".into(), Value::Number(16384.0));
            ws_obj.set_own("buffer".into(), Value::Object(ws_buf));
            ws_obj.set_own("length".into(), Value::Number(0.0));
            ws_obj.set_own("ending".into(), Value::Boolean(false));
            ws_obj.set_own("ended".into(), Value::Boolean(false));
            ws_obj.set_own("finished".into(), Value::Boolean(false));
            ws_obj.set_own("needDrain".into(), Value::Boolean(false));
            ws_obj.set_own("errored".into(), Value::Null);
            ws_obj.set_own("errorEmitted".into(), Value::Boolean(false));
        }
        Some(ws)
    };

    let option_truthy = |rt: &Runtime, o: rusty_js_runtime::ObjectRef, key: &str| -> bool {
        matches!(rt.object_get(o, key), Value::Boolean(true))
            || matches!(rt.object_get(o, key), Value::Number(n) if n != 0.0)
    };
    let object_mode = opts
        .map(|o| option_truthy(rt, o, "objectMode"))
        .unwrap_or(false);
    let readable_object_mode = opts
        .map(|o| object_mode || option_truthy(rt, o, "readableObjectMode"))
        .unwrap_or(object_mode);
    let writable_object_mode = opts
        .map(|o| object_mode || option_truthy(rt, o, "writableObjectMode"))
        .unwrap_or(object_mode);
    let default_readable_enabled = !matches!(kind, "Writable");
    let default_writable_enabled = !matches!(kind, "Readable");
    let readable_enabled = opts
        .map(|o| !matches!(rt.object_get(o, "readable"), Value::Boolean(false)))
        .unwrap_or(default_readable_enabled)
        && default_readable_enabled;
    let writable_enabled = opts
        .map(|o| !matches!(rt.object_get(o, "writable"), Value::Boolean(false)))
        .unwrap_or(default_writable_enabled)
        && default_writable_enabled;
    let allow_half_open = opts
        .map(|o| !matches!(rt.object_get(o, "allowHalfOpen"), Value::Boolean(false)))
        .unwrap_or(true);
    let capture_rejections = opts
        .map(|o| option_truthy(rt, o, "captureRejections"))
        .unwrap_or(false);
    if capture_rejections {
        rt.set_engine_sentinel(id, "__cruft_capture_rejections__", Value::Boolean(true));
    }
    let decode_strings = opts
        .map(|o| !matches!(rt.object_get(o, "decodeStrings"), Value::Boolean(false)))
        .unwrap_or(true);

    let writable_default_encoding = opts
        .and_then(|o| match rt.object_get(o, "defaultEncoding") {
            Value::String(encoding) => Some(encoding.as_str().to_ascii_lowercase()),
            _ => None,
        })
        .unwrap_or_else(|| "utf8".to_string());
    let readable_auto_destroy = opts
        .map(|o| !matches!(rt.object_get(o, "autoDestroy"), Value::Boolean(false)))
        .unwrap_or(true);
    let common_high_water_mark = opts.and_then(|o| match rt.object_get(o, "highWaterMark") {
        Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n),
        _ => None,
    });

    let side_hwm = |rt: &Runtime, side_key: &str, object_mode: bool| {
        opts.and_then(|o| match rt.object_get(o, side_key) {
            Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n),
            _ => None,
        })
        .or(common_high_water_mark)
        .unwrap_or(if object_mode { 16.0 } else { 65536.0 })
    };
    let readable_high_water_mark = side_hwm(rt, "readableHighWaterMark", readable_object_mode);
    let writable_high_water_mark = side_hwm(rt, "writableHighWaterMark", writable_object_mode);
    rt.obj_mut(rs).set_own(
        "highWaterMark".into(),
        Value::Number(readable_high_water_mark),
    );
    rt.obj_mut(rs)
        .set_own("objectMode".into(), Value::Boolean(readable_object_mode));
    rt.obj_mut(rs)
        .set_own("autoDestroy".into(), Value::Boolean(readable_auto_destroy));
    if let Some(ws) = ws {
        rt.obj_mut(ws).set_own(
            "highWaterMark".into(),
            Value::Number(writable_high_water_mark),
        );
        rt.obj_mut(ws)
            .set_own("objectMode".into(), Value::Boolean(writable_object_mode));
        rt.obj_mut(ws)
            .set_own("decodeStrings".into(), Value::Boolean(decode_strings));
        rt.obj_mut(ws).set_own(
            "defaultEncoding".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                writable_default_encoding,
            ))),
        );
    }

    let has_own = |rt: &mut Runtime, key: &str| -> bool {
        let k = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key)));
        matches!(
            rt.object_get_own_property_descriptor_via(&Value::Object(id), &k),
            Ok(Value::Object(_))
        )
    };
    if fresh_instance || !has_own(rt, "_readableState") {
        if fresh_instance {
            rt.obj_mut(id)
                .set_own("_readableState".into(), Value::Object(rs));
        } else {
            rt.object_set(id, "_readableState".into(), Value::Object(rs));
        }
    }
    readable_state_set(rt, id, "readableListening", Value::Boolean(false));
    readable_state_set(rt, id, "resumeScheduled", Value::Boolean(false));
    if let Some(ws) = ws {
        if fresh_instance || !has_own(rt, "_writableState") {
            if fresh_instance {
                rt.obj_mut(id)
                    .set_own("_writableState".into(), Value::Object(ws));
            } else {
                rt.object_set(id, "_writableState".into(), Value::Object(ws));
            }
        }
    }

    let has_readable = kind != "Writable";
    let has_writable = ws.is_some();
    if has_readable {
        rt.object_set(
            id,
            "readableObjectMode".into(),
            Value::Boolean(readable_object_mode),
        );
        rt.object_set(
            id,
            "readableHighWaterMark".into(),
            Value::Number(readable_high_water_mark),
        );
        rt.object_set(id, "readableLength".into(), Value::Number(0.0));
        rt.object_set(id, "readableEncoding".into(), Value::Null);
        rt.object_set(id, "readableAborted".into(), Value::Boolean(false));

        if let Some(Value::String(encoding)) = opts.map(|o| rt.object_get(o, "encoding")) {
            rt.object_set(id, "__rs_encoding".into(), Value::String(encoding.clone()));
            rt.object_set(id, "readableEncoding".into(), Value::String(encoding));
            if let Value::Object(state) = rt.object_get(id, "_readableState") {
                rt.object_set(
                    state,
                    "encoding".into(),
                    rt.object_get(id, "readableEncoding"),
                );
            }
        }
        rt.object_set(id, "readableEnded".into(), Value::Boolean(false));
        if matches!(rt.object_get(id, "readableFlowing"), Value::Undefined) {
            rt.object_set(id, "readableFlowing".into(), Value::Null);
        }
        if !rt.is_callable(&rt.object_get(id, "isPaused")) {
            register_method(rt, id, "isPaused", |rt, _a| {

                let flowing = match rt.current_this() {
                    Value::Object(t) => rt.object_get(t, "readableFlowing"),
                    _ => Value::Null,
                };
                Ok(Value::Boolean(matches!(flowing, Value::Boolean(false))))
            });
        }
    }
    if has_writable {
        rt.object_set(
            id,
            "writableObjectMode".into(),
            Value::Boolean(writable_object_mode),
        );
        rt.object_set(
            id,
            "writableHighWaterMark".into(),
            Value::Number(writable_high_water_mark),
        );
        rt.object_set(id, "writableLength".into(), Value::Number(0.0));
        rt.object_set(id, "writableFinished".into(), Value::Boolean(false));
        rt.object_set(
            id,
            "writableEnded".into(),
            Value::Boolean(!writable_enabled),
        );

        rt.object_set(id, "writableCorked".into(), Value::Number(0.0));
        rt.object_set(id, "writableNeedDrain".into(), Value::Boolean(false));
        rt.object_set(id, "writableAborted".into(), Value::Boolean(false));

        if !rt.is_callable(&rt.object_get(id, "cork")) {
            register_method(rt, id, "cork", |rt, _a| {
                if let Value::Object(t) = rt.current_this() {
                    let n = match rt.object_get(t, "__corked") {
                        Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                        _ => 0.0,
                    };
                    rt.object_set(t, "__corked".into(), Value::Number(n + 1.0));
                    rt.object_set(t, "writableCorked".into(), Value::Number(n + 1.0));
                }
                Ok(rt.current_this())
            });
        }
        if !rt.is_callable(&rt.object_get(id, "uncork")) {
            register_method(rt, id, "uncork", |rt, _a| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(rt.current_this()),
                };
                let n = match rt.object_get(this, "__corked") {
                    Value::Number(n) if n > 0.0 => n,
                    _ => 0.0,
                };
                let n = (n - 1.0).max(0.0);
                rt.object_set(this, "__corked".into(), Value::Number(n));
                rt.object_set(this, "writableCorked".into(), Value::Number(n));
                if n > 0.0 {
                    return Ok(Value::Object(this));
                }
                let buf = match rt.object_get(this, "__cork_buffer") {
                    Value::Object(b) => b,
                    _ => return Ok(Value::Object(this)),
                };
                let len = rt.array_length(buf);
                if len == 0 {
                    return Ok(Value::Object(this));
                }

                let fresh = rt.alloc_object(RtObject::new_array());
                rt.object_set(fresh, "length".into(), Value::Number(0.0));
                rt.object_set(this, "__cork_buffer".into(), Value::Object(fresh));
                let cb = make_callable(rt, "stream.uncorkCb", |_rt, _a| Ok(Value::Undefined));
                let writev = rt.object_get(this, "_writev");
                if rt.is_callable(&writev) && !stream_is_default_template(rt, &writev) {
                    let _ = rt.call_function(
                        writev,
                        Value::Object(this),
                        vec![Value::Object(buf), Value::Object(cb)],
                    );
                } else {
                    let write = rt.object_get(this, "_write");
                    for i in 0..len {
                        if let Value::Object(entry) = rt.object_get(buf, &i.to_string()) {
                            let chunk = rt.object_get(entry, "chunk");
                            let enc = rt.object_get(entry, "encoding");
                            if rt.is_callable(&write) {
                                let cb2 = make_callable(rt, "stream.uncorkCb", |_rt, _a| {
                                    Ok(Value::Undefined)
                                });
                                let _ = rt.call_function(
                                    write.clone(),
                                    Value::Object(this),
                                    vec![chunk, enc, Value::Object(cb2)],
                                );
                            }
                        }
                    }
                }
                Ok(Value::Object(this))
            });
        }
    }

    if matches!(rt.object_get(id, "destroyed"), Value::Undefined) {
        rt.set_engine_sentinel(id, "__cruft_stream_destroyed", Value::Boolean(false));
        let destroyed_getter = make_callable(rt, "get destroyed", |rt, _args| {
            let Value::Object(this) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            Ok(rt.object_get(this, "__cruft_stream_destroyed"))
        });
        let destroyed_setter = make_callable(rt, "set destroyed", |rt, args| {
            if let Value::Object(this) = rt.current_this() {
                let value = args.first().cloned().unwrap_or(Value::Undefined);
                rt.set_engine_sentinel(this, "__cruft_stream_destroyed", value);
            }
            Ok(Value::Undefined)
        });
        rt.obj_mut(id).dict_mut().insert(
            PropertyKey::String("destroyed".into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: false,
                configurable: true,
                getter: Some(Value::Object(destroyed_getter)),
                setter: Some(Value::Object(destroyed_setter)),
            },
        );
    }
    if matches!(rt.object_get(id, "closed"), Value::Undefined) {
        rt.object_set(id, "closed".into(), Value::Boolean(false));
    }
    if matches!(rt.object_get(id, "errored"), Value::Undefined) {
        rt.object_set(id, "errored".into(), Value::Null);
    }
    if kind != "Readable" && matches!(rt.object_get(id, "_writev"), Value::Undefined) {
        rt.object_set(id, "_writev".into(), Value::Null);
    }
    if let Some(o_id) = opts {
        if fresh_instance {
            rt.obj_mut(id)
                .set_own("_options".into(), Value::Object(o_id));
        } else {
            rt.object_set(id, "_options".into(), Value::Object(o_id));
        }

        for (opt, internal) in [
            ("read", "_read"),
            ("write", "_write"),
            ("writev", "_writev"),
            ("transform", "_transform"),
            ("flush", "_flush"),
            ("final", "_final"),
            ("destroy", "_destroy"),
            ("construct", "_construct"),
        ] {
            let f = rt.object_get(o_id, opt);
            if rt.is_callable(&f) {
                rt.object_set(id, internal.into(), f);
            }
        }
    }
    let readable_default_encoding = opts
        .and_then(|o| match rt.object_get(o, "defaultEncoding") {
            Value::String(encoding) => Some(encoding.as_str().to_ascii_lowercase()),
            _ => None,
        })
        .unwrap_or_else(|| "utf8".to_string());
    rt.object_set(
        id,
        "__rs_default_encoding".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            readable_default_encoding,
        ))),
    );

    let stream_kind = if kind == "Readable" {
        None
    } else {
        Some(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(kind),
        )))
    };
    if fresh_instance {
        let obj = rt.obj_mut(id);
        if let Some(stream_kind) = stream_kind {
            obj.set_own("__stream_kind".into(), stream_kind);
        }
        obj.set_own("__rbuf".into(), Value::Object(rbuf));
        obj.set_own("__flowing".into(), Value::Boolean(false));
        obj.set_own("readableFlowing".into(), Value::Null);
        if kind == "Duplex" {
            obj.set_own("allowHalfOpen".into(), Value::Boolean(allow_half_open));
        }
        obj.set_own(
            "__rended".into(),
            Value::Boolean(initial_rended || !readable_enabled),
        );
        obj.set_own(
            "readable".into(),
            if readable_enabled && !initial_rended {
                Value::Boolean(true)
            } else {
                Value::Boolean(false)
            },
        );
        if kind != "Readable" {
            obj.set_own("writable".into(), Value::Boolean(writable_enabled));
            obj.set_own("writableEnded".into(), Value::Boolean(!writable_enabled));
        } else {

            obj.set_own("writable".into(), Value::Boolean(false));
        }

        obj.set_own("readableEnded".into(), Value::Boolean(false));
        obj.set_own("readableDidRead".into(), Value::Boolean(false));
        if let Some(index) = initial_riter_index {
            obj.set_own("__riter_index".into(), Value::Number(index));
        }
        obj.set_own("__endfired".into(), Value::Boolean(false));
    } else {
        if let Some(stream_kind) = stream_kind {
            rt.object_set(id, "__stream_kind".into(), stream_kind);
        }
        rt.object_set(id, "__rbuf".into(), Value::Object(rbuf));
        rt.object_set(id, "__flowing".into(), Value::Boolean(false));
        rt.object_set(id, "readableFlowing".into(), Value::Null);
        if kind == "Duplex" {
            rt.object_set(id, "allowHalfOpen".into(), Value::Boolean(allow_half_open));
        }
        rt.object_set(
            id,
            "__rended".into(),
            Value::Boolean(initial_rended || !readable_enabled),
        );
        rt.object_set(
            id,
            "readable".into(),
            if readable_enabled && !initial_rended {
                Value::Boolean(true)
            } else {
                Value::Boolean(false)
            },
        );
        if kind != "Readable" {
            rt.object_set(id, "writable".into(), Value::Boolean(writable_enabled));
            rt.object_set(
                id,
                "writableEnded".into(),
                Value::Boolean(!writable_enabled),
            );
        } else {
            rt.object_set(id, "writable".into(), Value::Boolean(false));
        }
        if let Some(index) = initial_riter_index {
            rt.object_set(id, "__riter_index".into(), Value::Number(index));
        }
        rt.object_set(id, "__endfired".into(), Value::Boolean(false));
        rt.object_set(id, "readableEnded".into(), Value::Boolean(false));
        rt.object_set(id, "readableDidRead".into(), Value::Boolean(false));
    }
    if !readable_enabled {
        rt.object_set(id, "readableEnded".into(), Value::Boolean(true));
        readable_state_set(rt, id, "ended", Value::Boolean(true));
    }
    if !writable_enabled {
        if let Value::Object(ws) = rt.object_get(id, "_writableState") {
            rt.object_set(ws, "ended".into(), Value::Boolean(true));
        }
    }

    if !rt.is_callable(&rt.object_get(id, "on")) {
        let on_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let event = stream_event_name(rt, args.first());
            let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !rt.is_callable(&listener) {
                return Ok(Value::Object(this));
            }
            let reg = match stream_listener_registry(rt, this, true) {
                Some(r) => r,
                _ => return Ok(Value::Object(this)),
            };
            let arr = match rt.object_get(reg, &event) {
                Value::Object(a) => a,
                _ => {
                    let a = rt.alloc_object(RtObject::new_array());
                    rt.object_set(a, "length".into(), Value::Number(0.0));
                    rt.object_set(reg, event.clone(), Value::Object(a));
                    a
                }
            };
            let len = rt.array_length(arr);
            rt.object_set(arr, len.to_string(), listener.clone());
            rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));

            if event == "data" {
                let has_readable_listener = stream_listener_registry(rt, this, false)
                    .and_then(|registry| match rt.object_get(registry, "readable") {
                        Value::Object(listeners) => Some(rt.array_length(listeners) > 0),
                        _ => None,
                    })
                    .unwrap_or(false);
                let flowing = !has_readable_listener;
                rt.object_set(this, "__flowing".into(), Value::Boolean(flowing));
                rt.object_set(this, "readableFlowing".into(), Value::Boolean(flowing));
                readable_state_set(rt, this, "flowing", Value::Boolean(flowing));
                readable_state_set(rt, this, "readingMore", Value::Boolean(flowing));
                if flowing {
                    readable_state_set(rt, this, "resumeScheduled", Value::Boolean(true));
                }

                if matches!(rt.object_get(this, "__async_iter"), Value::Object(_)) {
                    if !matches!(
                        rt.object_get(this, "__async_pump_started"),
                        Value::Boolean(true)
                    ) {
                        rt.object_set(this, "__async_pump_started".into(), Value::Boolean(true));
                        async_iter_flow_pump(rt, this);
                    }
                    return Ok(Value::Object(this));
                }
                stream_schedule_read(rt, this);
                if !matches!(
                    rt.object_get(this, "__stream_drain_scheduled"),
                    Value::Boolean(true)
                ) {
                    rt.object_set(
                        this,
                        "__stream_drain_scheduled".into(),
                        Value::Boolean(true),
                    );
                    rt.enqueue_nexttick_rooted(
                        "stream data-listener drain",
                        vec![this],
                        move |rt| {
                            readable_state_set(rt, this, "resumeScheduled", Value::Boolean(false));
                            rt.object_set(
                                this,
                                "__stream_drain_scheduled".into(),
                                Value::Boolean(false),
                            );
                            stream_drain(rt, this);
                            Ok(())
                        },
                    );
                }
            } else if event == "end"
                && matches!(rt.object_get(this, "__endfired"), Value::Boolean(true))
            {
                let _ = rt.call_function(listener, Value::Object(this), Vec::new());
            } else if event == "readable" {
                rt.object_set(this, "__flowing".into(), Value::Boolean(false));
                rt.object_set(this, "readableFlowing".into(), Value::Boolean(false));
                readable_state_set(rt, this, "flowing", Value::Boolean(false));
                readable_state_set(rt, this, "readableListening", Value::Boolean(true));
                readable_state_set(rt, this, "needReadable", Value::Boolean(true));
                let readable_len = readable_state_number(rt, this, "length");
                let readable_ended = match rt.object_get(this, "_readableState") {
                    Value::Object(rs) => {
                        matches!(rt.object_get(rs, "ended"), Value::Boolean(true))
                    }
                    _ => false,
                }

                || matches!(rt.object_get(this, "__rended"), Value::Boolean(true));
                if readable_len > 0.0 || readable_ended {
                    let _ = rt.call_function(listener, Value::Object(this), Vec::new());
                } else {
                    stream_schedule_read(rt, this);
                }
            }
            Ok(Value::Object(this))
        };
        register_method(rt, id, "on", on_impl);
        let on = rt.object_get(id, "on");
        rt.object_set(id, "addListener".into(), on);
        register_method(rt, id, "once", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let event = args.first().cloned().unwrap_or(Value::Undefined);
            let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !rt.is_callable(&listener) {
                return Ok(Value::Object(this));
            }
            let roots = match &listener {
                Value::Object(id) => vec![*id],
                _ => Vec::new(),
            };
            let wrapper = make_callable_rooted(rt, "stream.once", roots, move |rt, fired_args| {
                rt.call_function(listener.clone(), rt.current_this(), fired_args.to_vec())
            });
            rt.obj_mut(wrapper)
                .set_own_internal("__stream_once".into(), Value::Boolean(true));

            rt.obj_mut(wrapper).set_own_internal(
                "listener".into(),
                args.get(1).cloned().unwrap_or(Value::Undefined),
            );
            let on = rt.object_get(this, "on");
            if rt.is_callable(&on) {
                let _ =
                    rt.call_function(on, Value::Object(this), vec![event, Value::Object(wrapper)]);
            }
            Ok(Value::Object(this))
        });

        let remove_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let event = stream_event_name(rt, args.first());
            let target = args.get(1).cloned().unwrap_or(Value::Undefined);
            let mut removed: Option<Value> = None;
            if let Some(reg) = stream_listener_registry(rt, this, false) {
                if let Value::Object(arr) = rt.object_get(reg, &event) {
                    let n = rt.array_length(arr);
                    let mut last_match: Option<usize> = None;
                    for i in 0..n {
                        let item = rt.object_get(arr, &i.to_string());
                        let original = match &item {
                            Value::Object(f) => rt.object_get(*f, "listener"),
                            _ => Value::Undefined,
                        };
                        if item == target
                            || (!matches!(original, Value::Undefined) && original == target)
                        {
                            last_match = Some(i);
                        }
                    }
                    if let Some(idx) = last_match {
                        let item = rt.object_get(arr, &idx.to_string());
                        removed = Some(match &item {
                            Value::Object(f) => match rt.object_get(*f, "listener") {
                                Value::Undefined => item.clone(),
                                original => original,
                            },
                            _ => item.clone(),
                        });
                        let na = rt.alloc_object(RtObject::new_array());
                        let mut k = 0usize;
                        for i in 0..n {
                            if i == idx {
                                continue;
                            }
                            let cb = rt.object_get(arr, &i.to_string());
                            rt.object_set(na, k.to_string(), cb);
                            k += 1;
                        }
                        rt.object_set(na, "length".into(), Value::Number(k as f64));
                        rt.object_set(reg, event.clone(), Value::Object(na));
                        if event == "readable" && k == 0 {
                            readable_state_set(
                                rt,
                                this,
                                "readableListening",
                                Value::Boolean(false),
                            );
                        }
                    }
                }
            }

            if let Some(listener) = removed {
                let event_value = args.first().cloned().unwrap_or(Value::Undefined);
                let emit = rt.object_get(this, "emit");
                if rt.is_callable(&emit) {
                    let _ = rt.call_function(
                        emit,
                        Value::Object(this),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "removeListener",
                            ))),
                            event_value,
                            listener,
                        ],
                    );
                }
            }
            Ok(Value::Object(this))
        };
        register_method(rt, id, "removeListener", remove_impl);
        let remove_listener = rt.object_get(id, "removeListener");
        rt.object_set(id, "off".into(), remove_listener);

        register_method(rt, id, "setMaxListeners", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(rt.current_this()),
            };
            let n = args.first().cloned().unwrap_or(Value::Undefined);
            rt.object_set(this, "__max_listeners".into(), n);
            Ok(Value::Object(this))
        });
        register_method(rt, id, "getMaxListeners", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Number(10.0)),
            };
            match rt.object_get(this, "__max_listeners") {
                Value::Number(n) => Ok(Value::Number(n)),
                _ => Ok(Value::Number(10.0)),
            }
        });
        register_method(rt, id, "listenerCount", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Number(0.0)),
            };
            let event = stream_event_name(rt, args.first());
            if let Some(reg) = stream_listener_registry(rt, this, false) {
                if let Value::Object(arr) = rt.object_get(reg, &event) {
                    return Ok(Value::Number(rt.array_length(arr) as f64));
                }
            }
            Ok(Value::Number(0.0))
        });
        let listeners_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
            let out = rt.alloc_object(RtObject::new_array());
            let mut n = 0usize;
            if let Value::Object(this) = rt.current_this() {
                let event = stream_event_name(rt, args.first());
                if let Some(reg) = stream_listener_registry(rt, this, false) {
                    if let Value::Object(arr) = rt.object_get(reg, &event) {
                        let len = rt.array_length(arr);
                        for i in 0..len {
                            let cb = rt.object_get(arr, &i.to_string());
                            rt.object_set(out, i.to_string(), cb);
                        }
                        n = len;
                    }
                }
            }
            rt.object_set(out, "length".into(), Value::Number(n as f64));
            Ok(Value::Object(out))
        };
        register_method(rt, id, "listeners", listeners_impl);
        register_method(rt, id, "rawListeners", listeners_impl);
        register_method(rt, id, "eventNames", |rt, _args| {
            let out = rt.alloc_object(RtObject::new_array());
            let mut n = 0usize;
            if let Value::Object(this) = rt.current_this() {
                if let Some(reg) = stream_listener_registry(rt, this, false) {

                    for key in rt
                        .ordinary_own_enumerable_string_keys(reg)
                        .into_iter()
                        .rev()
                    {
                        if let Value::Object(arr) = rt.object_get(reg, &key) {
                            if rt.array_length(arr) > 0 {
                                rt.object_set(
                                    out,
                                    n.to_string(),
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from(key.as_str()),
                                    )),
                                );
                                n += 1;
                            }
                        }
                    }
                }
            }
            rt.object_set(out, "length".into(), Value::Number(n as f64));
            Ok(Value::Object(out))
        });
        register_method(rt, id, "removeAllListeners", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(rt.current_this()),
            };
            match args.first() {
                Some(v) if !matches!(v, Value::Undefined) => {
                    let event = stream_event_name(rt, args.first());
                    if let Some(reg) = stream_listener_registry(rt, this, false) {
                        let empty = rt.alloc_object(RtObject::new_array());
                        rt.object_set(empty, "length".into(), Value::Number(0.0));
                        rt.object_set(reg, event, Value::Object(empty));
                    }
                }
                _ => {
                    let fresh = rt.alloc_object(RtObject::new_ordinary());
                    rt.object_set(this, "__stream_listeners".into(), Value::Object(fresh));
                }
            }
            Ok(Value::Object(this))
        });
        let prepend_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let event = stream_event_name(rt, args.first());
            let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !rt.is_callable(&listener) {
                return Ok(Value::Object(this));
            }
            let reg = match stream_listener_registry(rt, this, true) {
                Some(r) => r,
                _ => return Ok(Value::Object(this)),
            };
            let old = match rt.object_get(reg, &event) {
                Value::Object(a) => Some(a),
                _ => None,
            };
            let na = rt.alloc_object(RtObject::new_array());
            rt.object_set(na, "0".into(), listener.clone());
            let mut n = 1usize;
            if let Some(a) = old {
                let len = rt.array_length(a);
                for i in 0..len {
                    let cb = rt.object_get(a, &i.to_string());
                    rt.object_set(na, (i + 1).to_string(), cb);
                    n += 1;
                }
            }
            rt.object_set(na, "length".into(), Value::Number(n as f64));
            rt.object_set(reg, event.clone(), Value::Object(na));
            if event == "data" {
                rt.object_set(this, "__flowing".into(), Value::Boolean(true));
                rt.object_set(this, "readableFlowing".into(), Value::Boolean(true));
                if matches!(rt.object_get(this, "__async_iter"), Value::Object(_)) {
                    if !matches!(
                        rt.object_get(this, "__async_pump_started"),
                        Value::Boolean(true)
                    ) {
                        rt.object_set(this, "__async_pump_started".into(), Value::Boolean(true));
                        async_iter_flow_pump(rt, this);
                    }
                    return Ok(Value::Object(this));
                }
                stream_schedule_read(rt, this);
                stream_drain(rt, this);
            } else if event == "end"
                && matches!(rt.object_get(this, "__endfired"), Value::Boolean(true))
            {
                let _ = rt.call_function(listener, Value::Object(this), Vec::new());
            }
            Ok(Value::Object(this))
        };
        register_method(rt, id, "prependListener", prepend_impl);
        register_method(rt, id, "prependOnceListener", prepend_impl);
        register_method(rt, id, "emit", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(false)),
            };
            let event = stream_event_name(rt, args.first());
            let reg = match stream_listener_registry(rt, this, false) {
                Some(r) => r,
                _ => return Ok(Value::Boolean(false)),
            };
            let arr = match rt.object_get(reg, &event) {
                Value::Object(a) => a,
                _ => return Ok(Value::Boolean(false)),
            };
            let n = rt.array_length(arr);
            let rest: Vec<Value> = args.iter().skip(1).cloned().collect();
            let mut fired = false;
            for i in 0..n {
                let cb = rt.object_get(arr, &i.to_string());
                if rt.is_callable(&cb) {
                    if matches!(cb, Value::Object(f) if matches!(rt.object_get(f, "__stream_once"), Value::Boolean(true)))
                    {
                        let remove = rt.object_get(this, "removeListener");
                        if rt.is_callable(&remove) {
                            let _ = rt.call_function(
                                remove,
                                Value::Object(this),
                                vec![
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from(event.as_str()),
                                    )),
                                    cb.clone(),
                                ],
                            );
                        }
                    }
                    let ret = rt.call_function(cb, Value::Object(this), rest.clone())?;
                    crate::events::capture_listener_rejection(
                        rt,
                        this,
                        &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            event.as_str(),
                        ))),
                        &rest,
                        ret,
                    );
                    fired = true;
                }
            }
            Ok(Value::Boolean(fired))
        });

        if !rt.is_callable(&rt.object_get(id, "pipe")) {
            register_method(rt, id, "pipe", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Undefined),
                };
                let dest = match args.first() {
                    Some(Value::Object(d)) => *d,
                    _ => return Ok(rt.current_this()),
                };
                let on = rt.object_get(this, "on");
                if !rt.is_callable(&on) {
                    return Ok(Value::Object(dest));
                }
                let sv =
                    |s: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)));

                let edge = new_object(rt);
                let edges = match rt.object_get(this, "__pipe_edges") {
                    Value::Object(edges) => edges,
                    _ => {
                        let edges = rt.alloc_object(RtObject::new_array());
                        rt.object_set(edges, "length".into(), Value::Number(0.0));
                        rt.set_engine_sentinel(this, "__pipe_edges", Value::Object(edges));
                        edges
                    }
                };
                let edge_index = rt.array_length(edges);
                rt.object_set(edges, edge_index.to_string(), Value::Object(edge));
                rt.object_set(
                    edges,
                    "length".into(),
                    Value::Number((edge_index + 1) as f64),
                );
                let cleanup = make_callable_rooted(
                    rt,
                    "pipe.cleanup",
                    vec![this, dest, edge],
                    move |rt, _a| {
                        if matches!(rt.object_get(edge, "cleaned"), Value::Boolean(true)) {
                            return Ok(Value::Undefined);
                        }
                        rt.object_set(edge, "cleaned".into(), Value::Boolean(true));
                        let remove_source = rt.object_get(this, "removeListener");
                        if rt.is_callable(&remove_source) {
                            for (event, key) in [
                                ("end", "on_end"),
                                ("end", "cleanup"),
                                ("close", "on_close"),
                                ("close", "cleanup"),
                                ("data", "on_data"),
                            ] {
                                let listener = rt.object_get(edge, key);
                                if rt.is_callable(&listener) {
                                    let _ = rt.call_function(
                                        remove_source.clone(),
                                        Value::Object(this),
                                        vec![
                                            Value::String(Rc::new(
                                                rusty_js_runtime::value::JsString::from(event),
                                            )),
                                            listener,
                                        ],
                                    );
                                }
                            }
                        }
                        let remove_dest = rt.object_get(dest, "removeListener");
                        if rt.is_callable(&remove_dest) {
                            for (event, key) in [("close", "cleanup"), ("error", "on_error")] {
                                let listener = rt.object_get(edge, key);
                                if !rt.is_callable(&listener) {
                                    continue;
                                }
                                let _ = rt.call_function(
                                    remove_dest.clone(),
                                    Value::Object(dest),
                                    vec![
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(event),
                                        )),
                                        listener,
                                    ],
                                );
                            }
                        }
                        let unpipe = rt.object_get(this, "unpipe");
                        if rt.is_callable(&unpipe) {
                            let _ = rt.call_function(
                                unpipe,
                                Value::Object(this),
                                vec![Value::Object(dest)],
                            );
                        }

                        let data_listeners = stream_listener_registry(rt, this, false)
                            .and_then(|reg| match rt.object_get(reg, "data") {
                                Value::Object(listeners) => Some(rt.array_length(listeners)),
                                _ => None,
                            })
                            .unwrap_or(0);
                        if data_listeners == 0 {
                            rt.object_set(this, "__flowing".into(), Value::Boolean(false));
                            rt.object_set(this, "readableFlowing".into(), Value::Boolean(false));
                        }
                        Ok(Value::Undefined)
                    },
                );
                rt.object_set(edge, "cleanup".into(), Value::Object(cleanup));

                let on_end = make_callable_rooted(
                    rt,
                    "pipe.onEnd",
                    vec![this, dest, cleanup],
                    move |rt, _a| {
                        let e = rt.object_get(dest, "end");
                        if rt.is_callable(&e) {
                            let _ = rt.call_function(e, Value::Object(dest), Vec::new());
                        }
                        let _ = rt.call_function(
                            Value::Object(cleanup),
                            Value::Object(this),
                            Vec::new(),
                        );
                        Ok(Value::Undefined)
                    },
                );
                rt.object_set(edge, "on_end".into(), Value::Object(on_end));
                let ev = sv("end");
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(this),
                    vec![ev, Value::Object(on_end)],
                );
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(this),
                    vec![sv("end"), Value::Object(cleanup)],
                );
                let on_close = make_callable_rooted(
                    rt,
                    "pipe.onClose",
                    vec![this, dest, cleanup],
                    move |rt, _a| {
                        let destroy = rt.object_get(dest, "destroy");
                        if rt.is_callable(&destroy) {
                            let _ = rt.call_function(destroy, Value::Object(dest), Vec::new());
                        }
                        let _ = rt.call_function(
                            Value::Object(cleanup),
                            Value::Object(this),
                            Vec::new(),
                        );
                        Ok(Value::Undefined)
                    },
                );
                rt.object_set(edge, "on_close".into(), Value::Object(on_close));
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(this),
                    vec![sv("close"), Value::Object(on_close)],
                );
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(this),
                    vec![sv("close"), Value::Object(cleanup)],
                );
                let on_data = make_callable(rt, "pipe.onData", move |rt, a| {
                    let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                    let w = rt.object_get(dest, "write");
                    if rt.is_callable(&w) {
                        let _ = rt.call_function(w, Value::Object(dest), vec![chunk]);
                    }
                    Ok(Value::Undefined)
                });
                rt.object_set(edge, "on_data".into(), Value::Object(on_data));
                let on_error = make_callable_rooted(
                    rt,
                    "pipe.onError",
                    vec![dest, cleanup],
                    move |rt, args| {
                        let error = args.first().cloned().unwrap_or(Value::Undefined);
                        let _ = rt.call_function(
                            Value::Object(cleanup),
                            Value::Object(dest),
                            Vec::new(),
                        );

                        let error_listeners = stream_listener_registry(rt, dest, false)
                            .and_then(|reg| match rt.object_get(reg, "error") {
                                Value::Object(listeners) => Some(rt.array_length(listeners)),
                                _ => None,
                            })
                            .unwrap_or(0);
                        if error_listeners <= 1
                            && crate::process::has_process_listener(rt, "uncaughtException")
                        {
                            crate::process::emit_process_event(
                                rt,
                                "uncaughtException",
                                vec![error, Value::Undefined],
                            );
                        }
                        Ok(Value::Undefined)
                    },
                );
                rt.object_set(edge, "on_error".into(), Value::Object(on_error));
                let dv = sv("data");
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(this),
                    vec![dv, Value::Object(on_data)],
                );
                let dest_on = rt.object_get(dest, "on");
                if rt.is_callable(&dest_on) {
                    let _ = rt.call_function(
                        dest_on.clone(),
                        Value::Object(dest),
                        vec![sv("close"), Value::Object(cleanup)],
                    );
                    let _ = rt.call_function(
                        dest_on,
                        Value::Object(dest),
                        vec![sv("error"), Value::Object(on_error)],
                    );
                }

                if let Value::Object(rs) = rt.object_get(this, "_readableState") {
                    if let Value::Object(pipes) = rt.object_get(rs, "pipes") {
                        let push = rt.object_get(pipes, "push");
                        if rt.is_callable(&push) {
                            let _ = rt.call_function(
                                push,
                                Value::Object(pipes),
                                vec![Value::Object(dest)],
                            );
                            let len = rt.object_get(pipes, "length");
                            rt.object_set(rs, "pipesCount".into(), len);
                        }
                    }
                }

                let d_emit = rt.object_get(dest, "emit");
                if rt.is_callable(&d_emit) {
                    let _ = rt.call_function(
                        d_emit,
                        Value::Object(dest),
                        vec![sv("pipe"), Value::Object(this)],
                    );
                }
                Ok(Value::Object(dest))
            });
        }
        register_method(rt, id, "unpipe", |rt, args| {

            if let Value::Object(this) = rt.current_this() {
                if let Value::Object(rs) = rt.object_get(this, "_readableState") {
                    let target = match args.first() {
                        Some(Value::Object(d)) => Some(*d),
                        _ => None,
                    };
                    let new_pipes = rt.alloc_object(RtObject::new_array());
                    let mut removed: Vec<rusty_js_runtime::ObjectRef> = Vec::new();
                    if let Value::Object(pipes) = rt.object_get(rs, "pipes") {
                        let len = match rt.object_get(pipes, "length") {
                            Value::Number(n) => n as usize,
                            _ => 0,
                        };
                        let push = rt.object_get(new_pipes, "push");
                        for i in 0..len {
                            let el = rt.object_get(pipes, &i.to_string());

                            let keep = match (target, &el) {
                                (Some(t), Value::Object(o)) => *o != t,
                                (None, _) => false,
                                _ => true,
                            };
                            if keep {
                                if rt.is_callable(&push) {
                                    let _ = rt.call_function(
                                        push.clone(),
                                        Value::Object(new_pipes),
                                        vec![el],
                                    );
                                }
                            } else if let Value::Object(o) = el {
                                removed.push(o);
                            }
                        }
                    }
                    rt.object_set(rs, "pipes".into(), Value::Object(new_pipes));
                    let len = rt.object_get(new_pipes, "length");
                    rt.object_set(rs, "pipesCount".into(), len);

                    let unpipe_ev =
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("unpipe")));
                    for dest in removed {
                        let d_emit = rt.object_get(dest, "emit");
                        if rt.is_callable(&d_emit) {
                            let _ = rt.call_function(
                                d_emit,
                                Value::Object(dest),
                                vec![unpipe_ev.clone(), Value::Object(this)],
                            );
                        }
                    }
                }
            }
            Ok(rt.current_this())
        });

        register_method(rt, id, "write", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(true)),
            };
            if matches!(rt.object_get(this, "__constructing"), Value::Boolean(true)) {
                let deferred_args = args.to_vec();
                let mut roots = vec![this];
                for value in &deferred_args {
                    if let Value::Object(value) = value {
                        roots.push(*value);
                    }
                }
                let deferred =
                    make_callable_rooted(rt, "stream.constructWrite", roots, move |rt, _| {
                        let write = rt.object_get(this, "write");
                        if rt.is_callable(&write) {
                            let _ =
                                rt.call_function(write, Value::Object(this), deferred_args.clone());
                        }
                        Ok(Value::Undefined)
                    });
                let queue = match rt.object_get(this, "__construct_write_queue") {
                    Value::Object(queue) => queue,
                    _ => {
                        let queue = rt.alloc_object(RtObject::new_array());
                        rt.object_set(queue, "length".into(), Value::Number(0.0));
                        rt.set_engine_sentinel(
                            this,
                            "__construct_write_queue",
                            Value::Object(queue),
                        );
                        queue
                    }
                };
                let length = rt.array_length(queue);
                rt.object_set(queue, length.to_string(), Value::Object(deferred));
                rt.object_set(queue, "length".into(), Value::Number((length + 1) as f64));
                return Ok(Value::Boolean(true));
            }
            let chunk = args.first().cloned().unwrap_or(Value::Undefined);
            let write_callback = if rt.is_callable(args.get(1).unwrap_or(&Value::Undefined)) {
                args.get(1).cloned().unwrap_or(Value::Undefined)
            } else if rt.is_callable(args.get(2).unwrap_or(&Value::Undefined)) {
                args.get(2).cloned().unwrap_or(Value::Undefined)
            } else {
                Value::Undefined
            };
            if matches!(
                rt.object_get(this, "__cruft_stream_destroyed"),
                Value::Boolean(true)
            ) {
                let error = match stream_coded_error(
                    rt,
                    "ERR_STREAM_DESTROYED",
                    "Cannot call write after a stream was destroyed",
                ) {
                    RuntimeError::Thrown(error) => error,
                    _ => Value::Undefined,
                };
                let mut roots = vec![this];
                if let Value::Object(error) = &error {
                    roots.push(*error);
                }
                if let Value::Object(callback) = &write_callback {
                    roots.push(*callback);
                }
                rt.enqueue_nexttick_rooted("stream write after destroy", roots, move |rt| {
                    if rt.is_callable(&write_callback) {
                        let _ = rt.call_function(write_callback, Value::Object(this), vec![error]);
                    } else {
                        stream_emit(rt, this, "error", vec![error]);
                    }
                    Ok(())
                });
                return Ok(Value::Boolean(false));
            }
            if !matches!(rt.object_get(this, "writable"), Value::Boolean(true))
                && !matches!(
                    rt.object_get(this, "__construct_flushing_writes"),
                    Value::Boolean(true)
                )
            {
                stream_emit_coded_error_nexttick(
                    rt,
                    this,
                    "ERR_STREAM_WRITE_AFTER_END",
                    "write after end",
                );
                return Ok(Value::Boolean(false));
            }
            let opts = rt.object_get(this, "_options");
            let kind = match rt.object_get(this, "__stream_kind") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            };
            let is_transform = kind == "Transform" || kind == "PassThrough";
            let write_encoding = match args.get(1) {
                Some(Value::String(s)) => s.as_str().to_ascii_lowercase(),
                _ => match rt.object_get(this, "_writableState") {
                    Value::Object(ws) => match rt.object_get(ws, "defaultEncoding") {
                        Value::String(s) => s.as_str().to_string(),
                        _ => "utf8".to_string(),
                    },
                    _ => "utf8".to_string(),
                },
            };
            let enc = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                write_encoding.clone(),
            )));
            let user_cb = write_callback;
            let writable_object_mode = match rt.object_get(this, "_writableState") {
                Value::Object(ws) => {
                    matches!(rt.object_get(ws, "objectMode"), Value::Boolean(true))
                }
                _ => false,
            };

            if matches!(chunk, Value::Null) {
                return Err(stream_coded_error(
                    rt,
                    "ERR_STREAM_NULL_VALUES",
                    "May not write null values to stream",
                ));
            }
            if !writable_object_mode && !stream_chunk_is_binary(rt, &chunk) {
                let recv = stream_received_desc(rt, &chunk);
                let msg = format!(
                    "The \"chunk\" argument must be of type string or an instance of Buffer, TypedArray, or DataView. Received {recv}"
                );
                return Err(stream_coded_error(rt, "ERR_INVALID_ARG_TYPE", &msg));
            }
            let decode_strings = match rt.object_get(this, "_writableState") {
                Value::Object(ws) => {
                    !matches!(rt.object_get(ws, "decodeStrings"), Value::Boolean(false))
                }
                _ => true,
            };
            let (chunk, enc) = match chunk {
                Value::String(s) if !writable_object_mode && decode_strings => (
                    buffer_from_string(rt, s, &write_encoding),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("buffer"))),
                ),
                other => (other, enc),
            };

            if matches!(rt.object_get(this, "__corked"), Value::Number(n) if n > 0.0) {
                let buf = match rt.object_get(this, "__cork_buffer") {
                    Value::Object(b) => b,
                    _ => {
                        let a = rt.alloc_object(RtObject::new_array());
                        rt.object_set(a, "length".into(), Value::Number(0.0));
                        rt.object_set(this, "__cork_buffer".into(), Value::Object(a));
                        a
                    }
                };
                let entry = new_object(rt);
                rt.object_set(entry, "chunk".into(), chunk);
                rt.object_set(entry, "encoding".into(), enc);
                let blen = rt.array_length(buf);
                rt.object_set(buf, blen.to_string(), Value::Object(entry));
                rt.object_set(buf, "length".into(), Value::Number((blen + 1) as f64));
                if rt.is_callable(&user_cb) {
                    let _ = rt.call_function(user_cb, Value::Object(this), Vec::new());
                }
                return Ok(Value::Boolean(true));
            }

            let chunk_len = if writable_object_mode {
                1.0
            } else {
                match &chunk {
                    Value::Object(cid) => match rt.object_get(*cid, "length") {
                        Value::Number(n) => n,
                        _ => 0.0,
                    },
                    _ => 1.0,
                }
            };
            let write_hwm = match rt.object_get(this, "_writableState") {
                Value::Object(ws) => match rt.object_get(ws, "highWaterMark") {
                    Value::Number(n) => n,
                    _ => 16384.0,
                },
                _ => 16384.0,
            };
            let zero_hwm_passthrough = kind == "PassThrough"
                && matches!(
                    rt.object_get(this, "_writableState"),
                    Value::Object(ws) if matches!(rt.object_get(ws, "highWaterMark"), Value::Number(n) if n == 0.0)
                );

            let f = {
                let from_opts = if let Value::Object(o) = opts {
                    let fname = if is_transform { "transform" } else { "write" };
                    rt.object_get(o, fname)
                } else {
                    Value::Undefined
                };
                if rt.is_callable(&from_opts) {
                    from_opts
                } else {

                    let user_write = rt.object_get(this, "_write");
                    if is_transform
                        && rt.is_callable(&user_write)
                        && !stream_is_default_template(rt, &user_write)
                    {
                        user_write
                    } else {
                        let mname = if is_transform { "_transform" } else { "_write" };
                        rt.object_get(this, mname)
                    }
                }
            };
            if !is_transform && stream_is_default_template(rt, &f) {
                return Err(stream_coded_error(
                    rt,
                    "ERR_METHOD_NOT_IMPLEMENTED",
                    "The _write() method is not implemented",
                ));
            }
            if rt.is_callable(&f) && !stream_is_default_template(rt, &f) {
                if is_transform {
                    let pending = match rt.object_get(this, "__pending_transform_cbs") {
                        Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                        _ => 0.0,
                    };
                    rt.object_set(
                        this,
                        "__pending_transform_cbs".into(),
                        Value::Number(pending + 1.0),
                    );
                }

                let pending = match rt.object_get(this, "__writable_length") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                    _ => 0.0,
                };
                rt.object_set(
                    this,
                    "__writable_length".into(),
                    Value::Number(pending + chunk_len),
                );

                let mut write_cb_roots = vec![this];
                if let Value::Object(callback) = &user_cb {
                    write_cb_roots.push(*callback);
                }
                let cb =
                    make_callable_rooted(rt, "stream.writeCb", write_cb_roots, move |rt, a| {
                        rt.set_engine_sentinel(
                            this,
                            "__stream_active_write_callback",
                            Value::Undefined,
                        );

                        let err = a.first().cloned().unwrap_or(Value::Undefined);
                        if !matches!(err, Value::Undefined | Value::Null) {
                            let pending = match rt.object_get(this, "__writable_length") {
                                Value::Number(n) if n.is_finite() && n > 0.0 => n,
                                _ => 0.0,
                            };
                            rt.object_set(
                                this,
                                "__writable_length".into(),
                                Value::Number((pending - chunk_len).max(0.0)),
                            );
                            if is_transform {
                                let pending = match rt.object_get(this, "__pending_transform_cbs") {
                                    Value::Number(n) if n.is_finite() && n > 0.0 => n - 1.0,
                                    _ => 0.0,
                                };
                                rt.object_set(
                                    this,
                                    "__pending_transform_cbs".into(),
                                    Value::Number(pending),
                                );
                            }

                            rt.object_set(this, "writable".into(), Value::Boolean(false));
                            if let Value::Object(ws) = rt.object_get(this, "_writableState") {
                                rt.object_set(ws, "errored".into(), err.clone());
                            }
                            if rt.is_callable(&user_cb) {
                                let _ = rt.call_function(
                                    user_cb.clone(),
                                    Value::Object(this),
                                    vec![err.clone()],
                                );
                            }
                            stream_emit(rt, this, "error", vec![err]);
                            return Ok(Value::Undefined);
                        }
                        let out = a.get(1).cloned().unwrap_or(Value::Undefined);
                        let has_output = !matches!(out, Value::Undefined | Value::Null);

                        let completion_user_cb = user_cb.clone();
                        let finish =
                            make_callable(rt, "stream.transformReadCompletion", move |rt, _| {
                                let pending = match rt.object_get(this, "__writable_length") {
                                    Value::Number(n) if n.is_finite() && n > 0.0 => n,
                                    _ => 0.0,
                                };
                                let pending = (pending - chunk_len).max(0.0);
                                rt.object_set(
                                    this,
                                    "__writable_length".into(),
                                    Value::Number(pending),
                                );
                                if pending <= 0.0
                                    && matches!(
                                        rt.object_get(this, "writableEnded"),
                                        Value::Boolean(true)
                                    )
                                {
                                    let finish = rt.object_get(this, "__end_finish_cb");
                                    if rt.is_callable(&finish) {
                                        rt.set_engine_sentinel(
                                            this,
                                            "__end_finish_cb",
                                            Value::Undefined,
                                        );
                                        let _ = rt.call_function(
                                            finish,
                                            Value::Object(this),
                                            Vec::new(),
                                        );
                                    }
                                }
                                if matches!(
                                    rt.object_get(this, "__stream_need_drain"),
                                    Value::Boolean(true)
                                ) && (pending < write_hwm
                                    || (write_hwm == 0.0 && pending == 0.0))
                                {
                                    stream_set_need_drain(rt, this, false);
                                    stream_emit(rt, this, "drain", Vec::new());
                                }
                                if is_transform {
                                    let pending =
                                        match rt.object_get(this, "__pending_transform_cbs") {
                                            Value::Number(n) if n.is_finite() && n > 0.0 => n - 1.0,
                                            _ => 0.0,
                                        };
                                    rt.object_set(
                                        this,
                                        "__pending_transform_cbs".into(),
                                        Value::Number(pending),
                                    );
                                    if matches!(
                                        rt.object_get(this, "__end_after_pending_transform"),
                                        Value::Boolean(true)
                                    ) && pending <= 0.0
                                    {
                                        rt.object_set(
                                            this,
                                            "__end_after_pending_transform".into(),
                                            Value::Boolean(false),
                                        );
                                        stream_end_transform_readable(rt, this);
                                    }
                                }
                                if rt.is_callable(&completion_user_cb) {
                                    let _ = rt.call_function(
                                        completion_user_cb.clone(),
                                        Value::Object(this),
                                        Vec::new(),
                                    );
                                }
                                Ok(Value::Undefined)
                            });
                        let zero_readable_hwm =
                            readable_state_number(rt, this, "highWaterMark") == 0.0;
                        if is_transform && has_output && zero_readable_hwm {
                            rt.object_set(
                                this,
                                "__transform_read_completion".into(),
                                Value::Object(finish),
                            );
                        }
                        if has_output {
                            let push = rt.object_get(this, "push");
                            if rt.is_callable(&push) {
                                let _ = rt.call_function(push, Value::Object(this), vec![out]);
                            }
                        }
                        if !(is_transform && has_output && zero_readable_hwm) {
                            let _ = rt.call_function(
                                Value::Object(finish),
                                Value::Object(this),
                                Vec::new(),
                            );
                        }
                        Ok(Value::Undefined)
                    });
                rt.set_engine_sentinel(this, "__stream_active_write_callback", Value::Object(cb));
                rt.call_function(f, Value::Object(this), vec![chunk, enc, Value::Object(cb)])?;
            } else if is_transform {

                let _ = stream_push_value(rt, this, &chunk)?;
                if rt.is_callable(&user_cb) {
                    let _ = rt.call_function(user_cb, Value::Object(this), Vec::new());
                }
            } else if rt.is_callable(&user_cb) {
                let _ = rt.call_function(user_cb, Value::Object(this), Vec::new());
            }
            if zero_hwm_passthrough {
                stream_set_need_drain(rt, this, true);
                Ok(Value::Boolean(false))
            } else if !matches!(rt.object_get(this, "writable"), Value::Boolean(true)) {
                Ok(Value::Boolean(false))
            } else {

                let pending = match rt.object_get(this, "__writable_length") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                    _ => 0.0,
                };
                let readable_backpressured = is_transform
                    && readable_state_number(rt, this, "length")
                        >= readable_state_number(rt, this, "highWaterMark");
                let can_continue = pending < write_hwm && !readable_backpressured;
                if !can_continue {
                    stream_set_need_drain(rt, this, true);
                }
                Ok(Value::Boolean(can_continue))
            }
        });
        if !rt.is_callable(&rt.object_get(id, "end")) {
            register_method(rt, id, "end", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(rt.current_this()),
                };
                let kind = match rt.object_get(this, "__stream_kind") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => String::new(),
                };
                let end_cb = if rt.is_callable(args.first().unwrap_or(&Value::Undefined)) {
                    args.first().cloned().unwrap_or(Value::Undefined)
                } else if rt.is_callable(args.get(1).unwrap_or(&Value::Undefined)) {
                    args.get(1).cloned().unwrap_or(Value::Undefined)
                } else if rt.is_callable(args.get(2).unwrap_or(&Value::Undefined)) {
                    args.get(2).cloned().unwrap_or(Value::Undefined)
                } else {
                    Value::Undefined
                };
                let has_trailing_chunk = matches!(
                    args.first(),
                    Some(value) if !matches!(value, Value::Undefined | Value::Null) && !rt.is_callable(value)
                );
                if matches!(rt.object_get(this, "writableEnded"), Value::Boolean(true))
                    && has_trailing_chunk
                {
                    let message = "write after end";
                    let error = match rusty_js_runtime::intrinsics::make_error_instance(
                        rt, "Error", message,
                    ) {
                        Some(id) => {
                            rt.object_set(
                                id,
                                "code".into(),
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "ERR_STREAM_WRITE_AFTER_END",
                                ))),
                            );
                            Value::Object(id)
                        }
                        None => {
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
                        }
                    };
                    let destroy = rt.object_get(this, "destroy");
                    if rt.is_callable(&destroy) {
                        rt.call_function(destroy, Value::Object(this), vec![error.clone()])?;
                    }
                    if rt.is_callable(&end_cb) {
                        let end_cb = end_cb.clone();
                        let mut roots = vec![this];
                        if let Value::Object(id) = &end_cb {
                            roots.push(*id);
                        }
                        if let Value::Object(id) = &error {
                            roots.push(*id);
                        }
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "stream.end_after_end",
                            roots,
                            move |rt| {
                                let _ = rt.call_function(
                                    end_cb.clone(),
                                    Value::Object(this),
                                    vec![error.clone()],
                                );
                                Ok(())
                            },
                        );
                    }
                    return Ok(Value::Object(this));
                }

                if let Some(chunk) = args.first() {
                    if !matches!(chunk, Value::Undefined | Value::Null) && !rt.is_callable(chunk) {
                        if kind == "PassThrough" && !stream_has_callable_transform_impl(rt, this) {
                            let _ = stream_push_value(rt, this, chunk)?;
                        } else {
                            let w = rt.object_get(this, "write");
                            if rt.is_callable(&w) {
                                rt.call_function(w, Value::Object(this), vec![chunk.clone()])?;
                            }
                        }
                    }
                }
                rt.object_set(this, "writable".into(), Value::Boolean(false));
                rt.object_set(this, "writableEnded".into(), Value::Boolean(true));
                if let Value::Object(ws) = rt.object_get(this, "_writableState") {

                    rt.object_set(ws, "ending".into(), Value::Boolean(true));
                    rt.object_set(ws, "ended".into(), Value::Boolean(true));
                }

                if kind == "Transform" || kind == "PassThrough" {
                    let pending = match rt.object_get(this, "__pending_transform_cbs") {
                        Value::Number(n) if n.is_finite() && n > 0.0 => n,
                        _ => 0.0,
                    };
                    if pending > 0.0 {
                        rt.object_set(
                            this,
                            "__end_after_pending_transform".into(),
                            Value::Boolean(true),
                        );
                    } else {
                        stream_end_transform_readable(rt, this);
                    }
                }
                let mut final_cb_roots = vec![this];
                if let Value::Object(callback) = &end_cb {
                    final_cb_roots.push(*callback);
                }
                let finish_cb =
                    make_callable_rooted(rt, "stream.finalCb", final_cb_roots, move |rt, a| {
                        rt.set_engine_sentinel(this, "__end_finish_cb", Value::Undefined);
                        let err = a.first().cloned().unwrap_or(Value::Undefined);
                        if !matches!(err, Value::Undefined | Value::Null) {
                            stream_emit(rt, this, "error", vec![err]);
                            return Ok(Value::Undefined);
                        }
                        if !matches!(rt.object_get(this, "__wfinishfired"), Value::Boolean(true)) {
                            rt.object_set(this, "__wfinishfired".into(), Value::Boolean(true));

                            let end_cb = end_cb.clone();
                            let mut fin_roots = vec![this];
                            if let Value::Object(cbid) = &end_cb {
                                fin_roots.push(*cbid);
                            }
                            rt.enqueue_host_phase_rooted(
                                HostEnqueuePhase::HostCompletionMacrotask,
                                "stream.finish",
                                fin_roots,
                                move |rt| {
                                    if let Value::Object(ws) = rt.object_get(this, "_writableState")
                                    {
                                        rt.object_set(ws, "finished".into(), Value::Boolean(true));
                                    }
                                    if rt.is_callable(&end_cb) {
                                        let _ = rt.call_function(
                                            end_cb.clone(),
                                            Value::Object(this),
                                            Vec::new(),
                                        );
                                    }
                                    stream_emit(rt, this, "finish", Vec::new());
                                    stream_emit(rt, this, "close", Vec::new());
                                    Ok(())
                                },
                            );
                        }
                        Ok(Value::Undefined)
                    });
                let opts_final = match rt.object_get(this, "_options") {
                    Value::Object(o) => rt.object_get(o, "final"),
                    _ => Value::Undefined,
                };
                let finalizer = if rt.is_callable(&opts_final) {
                    opts_final
                } else {
                    rt.object_get(this, "_final")
                };
                if matches!(rt.object_get(this, "__constructing"), Value::Boolean(true)) {
                    rt.set_engine_sentinel(this, "__construct_finalizer", finalizer);
                    rt.set_engine_sentinel(this, "__construct_finish_cb", Value::Object(finish_cb));
                    return Ok(Value::Object(this));
                }
                if matches!(rt.object_get(this, "__writable_length"), Value::Number(n) if n > 0.0) {
                    rt.set_engine_sentinel(this, "__end_finish_cb", Value::Object(finish_cb));
                    return Ok(Value::Object(this));
                }

                rt.set_engine_sentinel(this, "__end_finish_cb", Value::Object(finish_cb));
                if rt.is_callable(&finalizer) && !stream_is_default_template(rt, &finalizer) {
                    let _ = rt.call_function(
                        finalizer,
                        Value::Object(this),
                        vec![Value::Object(finish_cb)],
                    );
                } else {
                    let _ =
                        rt.call_function(Value::Object(finish_cb), Value::Object(this), Vec::new());
                }
                Ok(Value::Object(this))
            });
        }
        register_method(rt, id, "destroy", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(rt.current_this()),
            };

            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true))
                || matches!(
                    rt.object_get(this, "__cruft_stream_destroyed"),
                    Value::Boolean(true)
                )
            {
                return Ok(Value::Object(this));
            }

            rt.set_engine_sentinel(this, "__cruft_stream_destroyed", Value::Boolean(true));
            if matches!(rt.object_get(this, "_readableState"), Value::Object(_))
                && !matches!(rt.object_get(this, "readableEnded"), Value::Boolean(true))
            {
                rt.object_set(this, "readableAborted".into(), Value::Boolean(true));
            }
            if matches!(rt.object_get(this, "_writableState"), Value::Object(_)) {
                rt.object_set(this, "writableAborted".into(), Value::Boolean(true));
            }

            if matches!(rt.object_get(this, "_readableState"), Value::Object(_)) {
                rt.object_set(this, "readable".into(), Value::Boolean(false));
            }

            if matches!(rt.object_get(this, "_writableState"), Value::Object(_)) {
                rt.object_set(this, "writable".into(), Value::Boolean(false));
            }
            let err = args
                .first()
                .cloned()
                .filter(|e| !matches!(e, Value::Undefined | Value::Null));
            if let Some(e) = &err {
                rt.object_set(this, "errored".into(), e.clone());
                readable_state_set(rt, this, "errored", e.clone());

                if let Value::Object(state) = rt.object_get(this, "_writableState") {
                    rt.object_set(state, "errored".into(), e.clone());
                }
            }

            rt.set_engine_sentinel(this, "__destroy_pending", Value::Boolean(true));
            let requested_err = err.clone();
            let complete_once = Rc::new(std::cell::Cell::new(false));
            let complete_once_ref = complete_once.clone();
            let mut completion_roots = vec![this];
            if let Some(Value::Object(error)) = &requested_err {
                completion_roots.push(*error);
            }
            let complete = make_callable_rooted(
                rt,
                "stream.destroy.complete",
                completion_roots,
                move |rt, callback_args| {
                    if complete_once_ref.replace(true) {
                        return Ok(Value::Undefined);
                    }
                    let callback_err = callback_args
                        .first()
                        .cloned()
                        .filter(|value| !matches!(value, Value::Undefined | Value::Null));
                    stream_complete_destroy(
                        rt,
                        this,
                        callback_err.or_else(|| requested_err.clone()),
                    );
                    Ok(Value::Undefined)
                },
            );
            let destroy_impl = rt.object_get(this, "_destroy");
            if rt.is_callable(&destroy_impl) && !stream_is_default_template(rt, &destroy_impl) {
                let _ = rt.call_function(
                    destroy_impl,
                    Value::Object(this),

                    vec![err.unwrap_or(Value::Null), Value::Object(complete)],
                );
            } else {
                let _ = rt.call_function(Value::Object(complete), Value::Object(this), Vec::new());
            }
            Ok(Value::Object(this))
        });
        if !rt.is_callable(&rt.object_get(id, "pause")) {
            register_method(rt, id, "pause", |rt, _args| {
                if let Value::Object(t) = rt.current_this() {
                    rt.object_set(t, "__flowing".into(), Value::Boolean(false));
                    rt.object_set(t, "readableFlowing".into(), Value::Boolean(false));
                    readable_state_set(rt, t, "flowing", Value::Boolean(false));
                    readable_state_set(rt, t, "reading", Value::Boolean(false));
                    readable_state_set(rt, t, "readingMore", Value::Boolean(false));
                }
                Ok(rt.current_this())
            });
        }
        if !rt.is_callable(&rt.object_get(id, "resume")) {
            register_method(rt, id, "resume", |rt, _args| {
                if let Value::Object(t) = rt.current_this() {
                    rt.object_set(t, "__flowing".into(), Value::Boolean(true));
                    rt.object_set(t, "readableFlowing".into(), Value::Boolean(true));
                    readable_state_set(rt, t, "flowing", Value::Boolean(true));
                    readable_state_set(rt, t, "readingMore", Value::Boolean(true));
                    readable_state_set(rt, t, "resumeScheduled", Value::Boolean(true));
                    stream_schedule_read(rt, t);
                    rt.enqueue_nexttick_rooted("stream resume", vec![t], move |rt| {
                        readable_state_set(rt, t, "resumeScheduled", Value::Boolean(false));
                        stream_emit(rt, t, "resume", Vec::new());
                        stream_drain(rt, t);
                        Ok(())
                    });
                }
                Ok(rt.current_this())
            });
        }
        register_method(rt, id, "setDefaultEncoding", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(rt.current_this()),
            };
            let supplied = args.first().cloned().unwrap_or(Value::Undefined);
            let encoding = match &supplied {
                Value::String(s) => s.as_str().to_ascii_lowercase(),
                _ => {
                    let received = rusty_js_runtime::abstract_ops::to_string(&supplied)
                        .as_str()
                        .to_string();
                    return Err(stream_coded_error(
                        rt,
                        "ERR_UNKNOWN_ENCODING",
                        &format!("Unknown encoding: {received}"),
                    ));
                }
            };
            if !matches!(
                encoding.as_str(),
                "utf8"
                    | "utf-8"
                    | "utf16le"
                    | "ucs2"
                    | "ucs-2"
                    | "base64"
                    | "base64url"
                    | "latin1"
                    | "binary"
                    | "ascii"
                    | "hex"
            ) {
                return Err(stream_coded_error(
                    rt,
                    "ERR_UNKNOWN_ENCODING",
                    &format!("Unknown encoding: {encoding}"),
                ));
            }
            if let Value::Object(ws) = rt.object_get(this, "_writableState") {
                rt.object_set(
                    ws,
                    "defaultEncoding".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(encoding))),
                );
            }
            Ok(Value::Object(this))
        });
        register_method(rt, id, "read", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Null),
            };

            if let Some(size) = args.first() {
                let requested = rusty_js_runtime::abstract_ops::to_number(size);
                if requested.is_finite() && requested > 1_073_741_824.0 {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!(
                            "The value of \"size\" is out of range. It must be <= 1GiB. Received {}",
                            rusty_js_runtime::abstract_ops::to_string(size).as_str(),
                        ),
                    ));
                }
                if requested.is_finite() && requested > 0.0 {
                    let requested = requested.floor();
                    let current = readable_state_number(rt, this, "highWaterMark");
                    if requested > current {
                        readable_state_set(rt, this, "highWaterMark", Value::Number(requested));
                        rt.object_set(
                            this,
                            "readableHighWaterMark".into(),
                            Value::Number(requested),
                        );
                    }
                }
            }
            let buf = match rt.object_get(this, "__rbuf") {
                Value::Object(b) => b,
                _ => return Ok(Value::Null),
            };
            let mut len = rt.array_length(buf);
            let source_backed =
                matches!(rt.object_get(this, "__rbuf_source"), Value::Boolean(true));
            let head = if source_backed {
                match rt.object_get(this, "__riter_index") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                    _ => 0,
                }
            } else {
                stream_buffer_head(rt, buf)
            };
            if len == 0 {

                let read = rt.object_get(this, "_read");
                if rt.is_callable(&read) && !stream_is_default_template(rt, &read) {
                    let hwm = readable_state_number(rt, this, "highWaterMark");
                    let _ = rt.call_function(read, Value::Object(this), vec![Value::Number(hwm)]);
                    len = rt.array_length(buf);
                }
            }
            if len == 0 {
                if let Value::Object(completion) =
                    rt.object_get(this, "__transform_read_completion")
                {
                    rt.object_set(this, "__transform_read_completion".into(), Value::Undefined);
                    let _ = rt.call_function(
                        Value::Object(completion),
                        Value::Object(this),
                        Vec::new(),
                    );
                }

                stream_finish_readable_if_drained_after_pull(rt, this);
                return Ok(Value::Null);
            }
            if head >= len {
                if let Value::Object(completion) =
                    rt.object_get(this, "__transform_read_completion")
                {
                    rt.object_set(this, "__transform_read_completion".into(), Value::Undefined);
                    let _ = rt.call_function(
                        Value::Object(completion),
                        Value::Object(this),
                        Vec::new(),
                    );
                }
                if !matches!(rt.object_get(this, "__rended"), Value::Boolean(true)) {
                    stream_schedule_read(rt, this);
                }
                stream_finish_readable_if_drained_after_pull(rt, this);
                return Ok(Value::Null);
            }

            if !source_backed
                && !crate::stream::readable_object_mode(rt, this)
                && matches!(rt.object_get(this, "__rs_encoding"), Value::String(_))
            {
                let mut bytes = Vec::new();
                for index in head..len {
                    let chunk = rt.object_get(buf, &index.to_string());
                    bytes.extend_from_slice(&consume_chunk_bytes(rt, &chunk));
                }
                stream_buffer_set_head(rt, buf, len);
                readable_state_set(rt, this, "length", Value::Number(0.0));

                let read = rt.object_get(this, "_read");
                if rt.is_callable(&read) && !stream_is_default_template(rt, &read) {
                    let hwm = readable_state_number(rt, this, "highWaterMark");
                    let _ = rt.call_function(read, Value::Object(this), vec![Value::Number(hwm)]);
                    let refill_len = rt.array_length(buf);
                    for index in len..refill_len {
                        let chunk = rt.object_get(buf, &index.to_string());
                        bytes.extend_from_slice(&consume_chunk_bytes(rt, &chunk));
                    }
                    stream_buffer_set_head(rt, buf, refill_len);
                    readable_state_set(rt, this, "length", Value::Number(0.0));
                }
                stream_finish_readable_if_drained_after_pull(rt, this);
                let buffer = crate::net::net_buffer_from_bytes(rt, &bytes);
                let encoding = rt.object_get(this, "__rs_encoding");
                if let Value::Object(buffer) = buffer {
                    let to_string = rt.object_get(buffer, "toString");
                    if rt.is_callable(&to_string) {
                        return rt.call_function(to_string, Value::Object(buffer), vec![encoding]);
                    }
                }
                return Ok(crate::net::net_buffer_from_bytes(rt, &bytes));
            }

            if let Some(Value::Number(nf)) = args.first() {
                if nf.is_finite()
                    && *nf >= 0.0
                    && !source_backed
                    && !crate::stream::readable_object_mode(rt, this)
                {
                    let want = *nf as usize;
                    let buffered = readable_state_number(rt, this, "length").max(0.0) as usize;
                    let ended = matches!(rt.object_get(this, "__rended"), Value::Boolean(true));

                    if want == 0 || (want > buffered && !ended) {
                        if want > buffered {
                            stream_schedule_read(rt, this);
                        }
                        return Ok(Value::Null);
                    }

                    let take = want.min(buffered);
                    if take == 0 {
                        return Ok(Value::Null);
                    }
                    let is_string =
                        matches!(rt.object_get(buf, &head.to_string()), Value::String(_));
                    let mut out: Vec<u8> = Vec::with_capacity(take);
                    let mut idx = head;
                    while out.len() < take && idx < len {
                        let ch = rt.object_get(buf, &idx.to_string());
                        let cb = consume_chunk_bytes(rt, &ch);
                        let need = take - out.len();
                        if cb.len() <= need {
                            out.extend_from_slice(&cb);
                            idx += 1;
                        } else {
                            out.extend_from_slice(&cb[..need]);

                            let rem = &cb[need..];
                            let rem_val = if is_string {
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    String::from_utf8_lossy(rem).into_owned(),
                                )))
                            } else {
                                crate::net::net_buffer_from_bytes(rt, rem)
                            };
                            rt.object_set(buf, idx.to_string(), rem_val);
                            break;
                        }
                    }
                    stream_buffer_set_head(rt, buf, idx);
                    let next_length = (buffered as f64 - out.len() as f64).max(0.0);
                    readable_state_set(rt, this, "length", Value::Number(next_length));
                    let high_water_mark = readable_state_number(rt, this, "highWaterMark");
                    if next_length < high_water_mark {
                        stream_schedule_read(rt, this);
                    }
                    stream_finish_readable_if_drained_after_pull(rt, this);
                    let result = if is_string {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            String::from_utf8_lossy(&out).into_owned(),
                        )))
                    } else {
                        crate::net::net_buffer_from_bytes(rt, &out)
                    };
                    return Ok(result);
                }
            }
            let chunk = rt.object_get(buf, &head.to_string());
            if source_backed {
                readable_from_set_index(rt, this, head + 1);
            } else {
                stream_buffer_set_head(rt, buf, head + 1);
            }
            let next_length = (readable_state_number(rt, this, "length")
                - readable_chunk_units(rt, this, &chunk))
            .max(0.0);
            readable_state_set(rt, this, "length", Value::Number(next_length));
            if next_length == 0.0
                && !matches!(rt.object_get(this, "__rended"), Value::Boolean(true))
            {
                readable_state_set(rt, this, "needReadable", Value::Boolean(true));
            }
            let high_water_mark = readable_state_number(rt, this, "highWaterMark");
            if next_length < high_water_mark {
                stream_schedule_read(rt, this);
            }
            if next_length == 0.0
                && matches!(
                    rt.object_get(this, "__stream_need_drain"),
                    Value::Boolean(true)
                )
                && !matches!(
                    rt.object_get(this, "__transform_read_completion"),
                    Value::Object(_)
                )
            {
                stream_set_need_drain(rt, this, false);
                stream_emit(rt, this, "drain", Vec::new());
            }
            stream_finish_readable_if_drained_after_pull(rt, this);

            let chunk = match rt.object_get(this, "__rs_encoding") {
                Value::String(encoding) if matches!(chunk, Value::Object(_)) => {
                    let Value::Object(buffer) = chunk else {
                        unreachable!()
                    };
                    let to_string = rt.object_get(buffer, "toString");
                    if rt.is_callable(&to_string) {
                        rt.call_function(
                            to_string,
                            Value::Object(buffer),
                            vec![Value::String(encoding)],
                        )
                        .unwrap_or(Value::Object(buffer))
                    } else {
                        Value::Object(buffer)
                    }
                }
                _ => chunk,
            };
            rt.object_set(this, "readableDidRead".into(), Value::Boolean(true));
            if let Value::Object(state) = rt.object_get(this, "_readableState") {
                rt.object_set(state, "emittedReadable".into(), Value::Boolean(false));
            }
            let has_data_listener = stream_listener_registry(rt, this, false)
                .and_then(|registry| match rt.object_get(registry, "data") {
                    Value::Object(listeners) => Some(rt.array_length(listeners) > 0),
                    _ => None,
                })
                .unwrap_or(false);
            if has_data_listener
                && !matches!(rt.object_get(this, "__flowing"), Value::Boolean(true))
            {
                stream_emit(rt, this, "data", vec![chunk.clone()]);
            }
            Ok(chunk)
        });
        register_method(rt, id, "unshift", move |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(false)),
            };
            let Some(chunk) = args.first() else {
                return Ok(Value::Boolean(false));
            };
            if matches!(chunk, Value::Null) {
                return Ok(Value::Boolean(false));
            }

            if !readable_object_mode && readable_chunk_units(rt, this, chunk) == 0.0 {
                return Ok(Value::Boolean(true));
            }
            let mut buf = match rt.object_get(this, "__rbuf") {
                Value::Object(b) => b,
                _ => return Ok(Value::Boolean(false)),
            };
            if matches!(rt.object_get(this, "__rbuf_source"), Value::Boolean(true)) {
                buf = materialize_source_backed_rbuf(rt, this, buf);
            }
            let len = rt.array_length(buf);
            let head = stream_buffer_head(rt, buf);
            if head > 0 {
                rt.object_set(buf, (head - 1).to_string(), chunk.clone());
                stream_buffer_set_head(rt, buf, head - 1);
            } else {
                for i in (0..len).rev() {
                    let v = rt.object_get(buf, &i.to_string());
                    rt.object_set(buf, (i + 1).to_string(), v);
                }
                rt.object_set(buf, "0".into(), chunk.clone());
                rt.object_set(buf, "length".into(), Value::Number((len + 1) as f64));
            }
            let next_length =
                readable_state_number(rt, this, "length") + readable_chunk_units(rt, this, chunk);
            readable_state_set(rt, this, "length", Value::Number(next_length));
            stream_emit(rt, this, "readable", Vec::new());
            Ok(Value::Boolean(true))
        });

        register_method(rt, id, "push", |rt, args| {
            let this = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Boolean(false)),
            };

            if matches!(rt.object_get(this, "destroyed"), Value::Boolean(true)) {
                return Ok(Value::Boolean(false));
            }
            match args.first() {

                None => Ok(Value::Boolean(true)),
                Some(Value::Null) => {
                    rt.object_set(this, "__rended".into(), Value::Boolean(true));
                    readable_state_set(rt, this, "ended", Value::Boolean(true));
                    readable_state_set(rt, this, "reading", Value::Boolean(false));
                    stream_emit(rt, this, "readable", Vec::new());

                    if !matches!(
                        rt.object_get(this, "__stream_end_drain_scheduled"),
                        Value::Boolean(true)
                    ) {
                        rt.object_set(
                            this,
                            "__stream_end_drain_scheduled".into(),
                            Value::Boolean(true),
                        );
                        rt.enqueue_nexttick_rooted("stream readable eof", vec![this], move |rt| {
                            rt.object_set(
                                this,
                                "__stream_end_drain_scheduled".into(),
                                Value::Boolean(false),
                            );
                            stream_drain(rt, this);
                            Ok(())
                        });
                    }
                    Ok(Value::Boolean(false))
                }
                Some(chunk) => {
                    let chunk = match chunk {
                        Value::String(text) if !crate::stream::readable_object_mode(rt, this) => {
                            let encoding = match args.get(1) {
                                Some(Value::String(encoding)) => {
                                    encoding.as_str().to_ascii_lowercase()
                                }
                                _ => match rt.object_get(this, "__rs_default_encoding") {
                                    Value::String(encoding) => encoding.as_str().to_string(),
                                    _ => "utf8".to_string(),
                                },
                            };
                            buffer_from_string(rt, text.clone(), &encoding)
                        }
                        _ => chunk.clone(),
                    };
                    stream_push_value(rt, this, &chunk).map(Value::Boolean)
                }
            }
        });
        register_method(rt, id, "setEncoding", |rt, args| {
            if let Value::Object(t) = rt.current_this() {
                let encoding = match args.first() {
                    Some(e @ Value::String(_)) => e.clone(),
                    Some(Value::Null) => {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("utf8")))
                    }
                    _ => Value::Undefined,
                };
                if !matches!(encoding, Value::Undefined) {
                    rt.object_set(t, "__rs_encoding".into(), encoding.clone());
                    rt.object_set(t, "readableEncoding".into(), encoding.clone());
                    if let Value::Object(state) = rt.object_get(t, "_readableState") {
                        rt.object_set(state, "encoding".into(), encoding);
                    }
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, id, "toArray", |rt, _args| {
            use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
            let stream = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };
            let promise = new_promise(rt);
            let chunks = rt.alloc_object(RtObject::new_array());
            rt.object_set(chunks, "length".into(), Value::Number(0.0));
            let on_data =
                make_callable_rooted(rt, "stream.toArray.data", vec![chunks], move |rt, a| {
                    let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                    let len = rt.array_length(chunks);
                    rt.object_set(chunks, len.to_string(), chunk);
                    rt.object_set(chunks, "length".into(), Value::Number((len + 1) as f64));
                    Ok(Value::Undefined)
                });
            let on_end = make_callable_rooted(
                rt,
                "stream.toArray.end",
                vec![promise, chunks],
                move |rt, _a| {
                    resolve_promise(rt, promise, Value::Object(chunks));
                    Ok(Value::Undefined)
                },
            );
            let on_error =
                make_callable_rooted(rt, "stream.toArray.error", vec![promise], move |rt, a| {
                    let error = a.first().cloned().unwrap_or(Value::Undefined);
                    reject_promise(rt, promise, error);
                    Ok(Value::Undefined)
                });
            let sv = |s: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)));
            let on = rt.object_get(stream, "on");
            if rt.is_callable(&on) {
                rt.call_function(
                    on.clone(),
                    Value::Object(stream),
                    vec![sv("error"), Value::Object(on_error)],
                )?;
                rt.call_function(
                    on.clone(),
                    Value::Object(stream),
                    vec![sv("end"), Value::Object(on_end)],
                )?;
                rt.call_function(
                    on,
                    Value::Object(stream),
                    vec![sv("data"), Value::Object(on_data)],
                )?;
            }
            rt.object_set(stream, "__flowing".into(), Value::Boolean(true));
            rt.object_set(stream, "readableFlowing".into(), Value::Boolean(true));
            stream_schedule_read(rt, stream);
            stream_drain(rt, stream);
            Ok(Value::Object(promise))
        });

        install_async_iterator(rt, id);
    }

    if let Some(options) = opts {
        if let Value::Object(signal) = rt.object_get(options, "signal") {
            if let Value::Object(stream_module) = rt.global_get("stream") {
                let add_abort_signal = rt.object_get(stream_module, "addAbortSignal");
                if rt.is_callable(&add_abort_signal) {
                    let _ = rt.call_function(
                        add_abort_signal,
                        Value::Object(stream_module),
                        vec![Value::Object(signal), Value::Object(id)],
                    );
                }
            }
        }
    }
    let construct = rt.object_get(id, "_construct");
    if rt.is_callable(&construct) && !stream_is_default_template(rt, &construct) {

        rt.set_engine_sentinel(id, "__constructing", Value::Boolean(true));
        let construct_cb =
            make_callable_rooted(rt, "stream.constructCb", vec![id], move |rt, a| {
                if matches!(rt.object_get(id, "__construct_done"), Value::Boolean(true)) {
                    stream_emit_coded_error_nexttick(
                        rt,
                        id,
                        "ERR_MULTIPLE_CALLBACK",
                        "Callback called multiple times",
                    );
                    return Ok(Value::Undefined);
                }
                rt.set_engine_sentinel(id, "__construct_done", Value::Boolean(true));
                rt.set_engine_sentinel(id, "__constructing", Value::Boolean(false));
                let err = a.first().cloned().unwrap_or(Value::Undefined);
                if !matches!(err, Value::Undefined | Value::Null) {
                    stream_emit(rt, id, "error", vec![err]);
                    return Ok(Value::Undefined);
                }
                if matches!(
                    rt.object_get(id, "__construct_read_pending"),
                    Value::Boolean(true)
                ) {
                    rt.set_engine_sentinel(id, "__construct_read_pending", Value::Boolean(false));
                    stream_schedule_read(rt, id);
                }
                if let Value::Object(queue) = rt.object_get(id, "__construct_write_queue") {
                    rt.set_engine_sentinel(id, "__construct_flushing_writes", Value::Boolean(true));
                    for index in 0..rt.array_length(queue) {
                        let deferred = rt.object_get(queue, &index.to_string());
                        if rt.is_callable(&deferred) {
                            let _ = rt.call_function(deferred, Value::Object(id), Vec::new());
                        }
                    }
                    rt.set_engine_sentinel(
                        id,
                        "__construct_flushing_writes",
                        Value::Boolean(false),
                    );
                    rt.set_engine_sentinel(id, "__construct_write_queue", Value::Undefined);
                }
                let finalizer = rt.object_get(id, "__construct_finalizer");
                let finish_cb = rt.object_get(id, "__construct_finish_cb");
                if rt.is_callable(&finish_cb) {
                    rt.set_engine_sentinel(id, "__construct_finalizer", Value::Undefined);
                    rt.set_engine_sentinel(id, "__construct_finish_cb", Value::Undefined);
                    if matches!(rt.object_get(id, "__writable_length"), Value::Number(n) if n > 0.0)
                    {
                        let mut roots = vec![id];
                        if let Value::Object(finalizer) = &finalizer {
                            roots.push(*finalizer);
                        }
                        if let Value::Object(finish_cb) = &finish_cb {
                            roots.push(*finish_cb);
                        }
                        let after_writes = make_callable_rooted(
                            rt,
                            "stream.constructAfterWrites",
                            roots,
                            move |rt, _| {
                                if rt.is_callable(&finalizer)
                                    && !stream_is_default_template(rt, &finalizer)
                                {
                                    let _ = rt.call_function(
                                        finalizer.clone(),
                                        Value::Object(id),
                                        vec![finish_cb.clone()],
                                    );
                                } else {
                                    let _ = rt.call_function(
                                        finish_cb.clone(),
                                        Value::Object(id),
                                        Vec::new(),
                                    );
                                }
                                Ok(Value::Undefined)
                            },
                        );
                        rt.set_engine_sentinel(id, "__end_finish_cb", Value::Object(after_writes));
                        return Ok(Value::Undefined);
                    }
                    if rt.is_callable(&finalizer) && !stream_is_default_template(rt, &finalizer) {
                        let _ = rt.call_function(finalizer, Value::Object(id), vec![finish_cb]);
                    } else {
                        let _ = rt.call_function(finish_cb, Value::Object(id), Vec::new());
                    }
                }
                Ok(Value::Undefined)
            });
        rt.set_engine_sentinel(id, "__construct_callback", Value::Object(construct_cb));
        rt.enqueue_nexttick_rooted("stream.construct", vec![id, construct_cb], move |rt| {
            let hook = rt.object_get(id, "_construct");
            let callback = rt.object_get(id, "__construct_callback");
            if rt.is_callable(&hook) && rt.is_callable(&callback) {
                let _ = rt.call_function(hook, Value::Object(id), vec![callback]);
            }
            Ok(())
        });
    }
    id
}

pub(crate) fn install_async_iterator(rt: &mut Runtime, id: rusty_js_runtime::ObjectRef) {
    {
        register_method(rt, id, "@@asyncIterator", |rt, _a| {
            use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
            let stream = match rt.current_this() {
                Value::Object(t) => t,
                _ => return Ok(Value::Undefined),
            };

            if let Value::Object(_) = rt.object_get(stream, "__async_iter") {
                return Ok(Value::Object(stream));
            }
            let iter = new_object(rt);
            let active_iters = match rt.object_get(stream, "__ai_active_iters") {
                Value::Object(active) => active,
                _ => {
                    let active = rt.alloc_object(rusty_js_runtime::Object::new_array());
                    rt.set_engine_sentinel(stream, "__ai_active_iters", Value::Object(active));
                    active
                }
            };
            ai_push(rt, active_iters, Value::Object(iter));
            static AI_SEQ: AtomicU64 = AtomicU64::new(0);
            let root_key = format!(
                "stream.async_iterator.active.{}",
                AI_SEQ.fetch_add(1, Ordering::Relaxed)
            );
            rt.retain_host_roots(root_key.clone(), vec![Value::Object(iter)]);
            rt.set_engine_sentinel(
                iter,
                "__ai_root_key",
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(root_key))),
            );
            let queue = rt.alloc_object(rusty_js_runtime::Object::new_array());
            let waiters = rt.alloc_object(rusty_js_runtime::Object::new_array());

            rt.object_set(iter, "stream".into(), Value::Object(stream));
            rt.set_engine_sentinel(iter, "__ai_queue", Value::Object(queue));
            rt.set_engine_sentinel(iter, "__ai_waiters", Value::Object(waiters));
            rt.set_engine_sentinel(iter, "__ai_done", Value::Boolean(false));
            rt.set_engine_sentinel(iter, "__ai_haserr", Value::Boolean(false));
            rt.set_engine_sentinel(iter, "__ai_err", Value::Undefined);
            rt.set_engine_sentinel(iter, "__ai_drain_scheduled", Value::Boolean(false));
            let sv = |s: &str| {
                Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(s)))
            };
            let on_data = make_callable(rt, "stream.ai.data", move |rt, a| {
                let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                if let Value::Object(promise) = &chunk {
                    let then = rt.object_get(*promise, "then");
                    if rt.is_callable(&then) {
                        let on_ful = make_callable_rooted(
                            rt,
                            "stream.ai.data.fulfill",
                            vec![iter, stream],
                            move |rt, values| {
                                let value = values.first().cloned().unwrap_or(Value::Undefined);
                                if let Some(q) = ai_sentinel(rt, iter, "__ai_queue") {
                                    ai_push(rt, q, value);
                                }
                                ai_schedule_drain(rt, iter);
                                Ok(Value::Undefined)
                            },
                        );
                        let on_rej = make_callable_rooted(
                            rt,
                            "stream.ai.data.reject",
                            vec![iter, stream],
                            move |rt, values| {
                                let reason = values.first().cloned().unwrap_or(Value::Undefined);
                                rt.set_engine_sentinel(iter, "__ai_done", Value::Boolean(true));
                                rt.set_engine_sentinel(iter, "__ai_haserr", Value::Boolean(true));
                                rt.set_engine_sentinel(iter, "__ai_err", reason);
                                ai_schedule_drain(rt, iter);
                                Ok(Value::Undefined)
                            },
                        );
                        let _roots = rt.push_temporary_value_roots(&[
                            Value::Object(*promise),
                            Value::Object(on_ful),
                            Value::Object(on_rej),
                        ]);
                        let _ = rt.call_function(
                            then,
                            Value::Object(*promise),
                            vec![Value::Object(on_ful), Value::Object(on_rej)],
                        );
                        return Ok(Value::Undefined);
                    }
                }
                if let Some(q) = ai_sentinel(rt, iter, "__ai_queue") {
                    ai_push(rt, q, chunk);
                }
                ai_schedule_drain(rt, iter);
                Ok(Value::Undefined)
            });
            let on_end = make_callable(rt, "stream.ai.end", move |rt, _a| {
                rt.set_engine_sentinel(iter, "__ai_done", Value::Boolean(true));
                ai_schedule_drain(rt, iter);

                if readable_auto_destroy(rt, stream) {
                    let destroy = rt.object_get(stream, "destroy");
                    if rt.is_callable(&destroy) {
                        let _ = rt.call_function(destroy, Value::Object(stream), Vec::new());
                    }
                }
                Ok(Value::Undefined)
            });
            let on_err = make_callable(rt, "stream.ai.err", move |rt, a| {
                let reason = a.first().cloned().unwrap_or(Value::Undefined);
                rt.set_engine_sentinel(iter, "__ai_done", Value::Boolean(true));
                rt.set_engine_sentinel(iter, "__ai_haserr", Value::Boolean(true));
                rt.set_engine_sentinel(iter, "__ai_err", reason);

                let close = rt.object_get(stream, "close");
                if rt.is_callable(&close) {
                    let _ = rt.call_function(close, Value::Object(stream), Vec::new());
                }
                ai_schedule_drain(rt, iter);
                Ok(Value::Undefined)
            });
            let on = rt.object_get(stream, "on");
            if rt.is_callable(&on) {

                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(stream),
                    vec![sv("end"), Value::Object(on_end)],
                );
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(stream),
                    vec![sv("error"), Value::Object(on_err)],
                );
                let _ = rt.call_function(
                    on,
                    Value::Object(stream),
                    vec![sv("data"), Value::Object(on_data)],
                );
            }
            register_method(rt, iter, "next", move |rt, _a| {
                use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
                let it = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Undefined),
                };
                if matches!(rt.object_get(stream, "destroyed"), Value::Boolean(true))
                    && !matches!(
                        rt.object_get(stream, "__destroy_pending"),
                        Value::Boolean(true)
                    )
                    && !matches!(rt.object_get(it, "__ai_done"), Value::Boolean(true))
                {
                    rt.set_engine_sentinel(it, "__ai_done", Value::Boolean(true));
                    let error = match rt.object_get(stream, "errored") {
                        error @ Value::Object(_) => error,
                        _ => {
                            let error = new_object(rt);
                            rt.object_set(
                                error,
                                "code".into(),
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "ERR_STREAM_PREMATURE_CLOSE",
                                ))),
                            );
                            Value::Object(error)
                        }
                    };
                    let promise = new_promise(rt);
                    reject_promise(rt, promise, error);
                    return Ok(Value::Object(promise));
                }

                if matches!(
                    rt.object_get(it, "__ai_drain_scheduled"),
                    Value::Boolean(true)
                ) && !matches!(rt.object_get(it, "__ai_haserr"), Value::Boolean(true))
                {
                    if let (Some(waiters), Some(queue)) = (
                        ai_sentinel(rt, it, "__ai_waiters"),
                        ai_sentinel(rt, it, "__ai_queue"),
                    ) {
                        while ai_len(rt, waiters) > 0 && ai_len(rt, queue) > 0 {
                            if let Value::Object(promise) = ai_shift(rt, waiters) {
                                let chunk = ai_shift(rt, queue);
                                let value = ai_delivery_value(rt, it, queue, chunk);
                                let result = ai_result(rt, value, false);
                                resolve_promise(rt, promise, result);
                            }
                        }
                        if matches!(rt.object_get(it, "__ai_done"), Value::Boolean(true)) {
                            while ai_len(rt, waiters) > 0 {
                                if let Value::Object(promise) = ai_shift(rt, waiters) {
                                    let result = ai_result(rt, Value::Undefined, true);
                                    resolve_promise(rt, promise, result);
                                }
                            }
                        }
                    }
                }
                if matches!(rt.object_get(it, "__ai_haserr"), Value::Boolean(true)) {
                    let reason = rt.object_get(it, "__ai_err");
                    rt.set_engine_sentinel(it, "__ai_haserr", Value::Boolean(false));
                    let p = new_promise(rt);
                    reject_promise(rt, p, reason);
                    return Ok(Value::Object(p));
                }
                if let Some(q) = ai_sentinel(rt, it, "__ai_queue") {
                    if ai_len(rt, q) > 0 {
                        let chunk = ai_shift(rt, q);
                        let p = new_promise(rt);
                        let value = ai_delivery_value(rt, it, q, chunk);
                        let res = ai_result(rt, value, false);
                        resolve_promise(rt, p, res);
                        return Ok(Value::Object(p));
                    }
                }
                if matches!(rt.object_get(it, "__ai_done"), Value::Boolean(true)) {
                    let p = new_promise(rt);
                    let res = ai_result(rt, Value::Undefined, true);
                    resolve_promise(rt, p, res);
                    return Ok(Value::Object(p));
                }
                let p = new_promise(rt);
                if let Some(w) = ai_sentinel(rt, it, "__ai_waiters") {
                    ai_push(rt, w, Value::Object(p));
                }
                Ok(Value::Object(p))
            });
            register_method(rt, iter, "return", move |rt, a| {
                if let Value::Object(this) = rt.current_this() {
                    rt.set_engine_sentinel(this, "__ai_done", Value::Boolean(true));
                    if let Value::String(k) = rt.object_get(this, "__ai_root_key") {
                        rt.release_host_roots(&k.as_str().to_string());
                    }
                }

                let destroy = rt.object_get(stream, "destroy");
                if rt.is_callable(&destroy) {
                    let _ = rt.call_function(destroy, Value::Object(stream), Vec::new());
                }
                let p = new_promise(rt);

                let ret_val = a.first().cloned().unwrap_or(Value::Undefined);
                let res = ai_result(rt, ret_val, true);
                resolve_promise(rt, p, res);
                Ok(Value::Object(p))
            });
            register_method(rt, iter, "@@asyncIterator", |rt, _a| Ok(rt.current_this()));
            let _ = new_promise;
            let _ = reject_promise;
            let _ = resolve_promise;
            Ok(Value::Object(iter))
        });
        if let Value::Object(method) = rt.object_get(id, "@@asyncIterator") {
            rt.obj_mut(id).dict_mut().insert(
                PropertyKey::String("@@asyncIterator".into()),
                PropertyDescriptor {
                    value: Value::Object(method),
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
}

fn make_readable_from_sync_instance(
    rt: &mut Runtime,
    prototype: Option<rusty_js_runtime::ObjectRef>,
    rbuf: rusty_js_runtime::ObjectRef,
    source_backed: bool,
) -> rusty_js_runtime::ObjectRef {
    let id = rt.alloc_object(RtObject::new_ordinary());
    if let Some(proto) = prototype {
        rt.set_object_prototype_internal(id, Some(proto));
    }

    let initial_len = rt.array_length(rbuf) as f64;
    let rs_pipes = rt.alloc_object(RtObject::new_array());
    let rs = rt.alloc_object(RtObject::new_ordinary());
    {
        let rs_obj = rt.obj_mut(rs);
        rs_obj.set_own("highWaterMark".into(), Value::Number(16384.0));
        rs_obj.set_own("buffer".into(), Value::Object(rbuf));
        rs_obj.set_own("length".into(), Value::Number(initial_len));
        rs_obj.set_own("ended".into(), Value::Boolean(false));
        rs_obj.set_own("objectMode".into(), Value::Boolean(true));
        rs_obj.set_own("autoDestroy".into(), Value::Boolean(true));
        rs_obj.set_own("pipes".into(), Value::Object(rs_pipes));
        rs_obj.set_own("pipesCount".into(), Value::Number(0.0));
    }

    let obj = rt.obj_mut(id);
    obj.set_own("_readableState".into(), Value::Object(rs));
    obj.set_own("__rbuf".into(), Value::Object(rbuf));
    if source_backed {
        obj.set_own("__rbuf_source".into(), Value::Boolean(true));
    }
    obj.set_own("__flowing".into(), Value::Boolean(false));
    obj.set_own("readableFlowing".into(), Value::Null);
    obj.set_own("__rended".into(), Value::Boolean(true));
    obj.set_own("__riter_index".into(), Value::Number(0.0));
    obj.set_own("__endfired".into(), Value::Boolean(false));
    id
}

fn mark_readable_from_object_mode(rt: &mut Runtime, stream_id: rusty_js_runtime::ObjectRef) {
    if let Value::Object(rs) = rt.object_get(stream_id, "_readableState") {
        rt.object_set(rs, "objectMode".into(), Value::Boolean(true));
    }
}

fn stream_iter_result(rt: &mut Runtime, value: Value, done: bool) -> Value {
    let result = new_object(rt);
    rt.object_set(result, "value".into(), value);
    rt.object_set(result, "done".into(), Value::Boolean(done));

    let _result_root = rt.push_temporary_value_roots(&[Value::Object(result)]);
    let p = rusty_js_runtime::promise::new_promise(rt);
    let _promise_root = rt.push_temporary_value_roots(&[Value::Object(p)]);
    rusty_js_runtime::promise::resolve_promise(rt, p, Value::Object(result));
    Value::Object(p)
}

fn ai_len(rt: &mut Runtime, arr: rusty_js_runtime::value::ObjectRef) -> usize {
    match rt.object_get(arr, "length") {
        Value::Number(n) if n > 0.0 => n as usize,
        _ => 0,
    }
}
fn ai_push(rt: &mut Runtime, arr: rusty_js_runtime::value::ObjectRef, v: Value) {
    let push = rt.object_get(arr, "push");
    if rt.is_callable(&push) {
        let _ = rt.call_function(push, Value::Object(arr), vec![v]);
    }
}
fn ai_shift(rt: &mut Runtime, arr: rusty_js_runtime::value::ObjectRef) -> Value {
    let sh = rt.object_get(arr, "shift");
    if rt.is_callable(&sh) {
        rt.call_function(sh, Value::Object(arr), vec![])
            .unwrap_or(Value::Undefined)
    } else {
        Value::Undefined
    }
}
fn ai_result(rt: &mut Runtime, value: Value, done: bool) -> Value {
    let r = new_object(rt);
    rt.object_set(r, "value".into(), value);
    rt.object_set(r, "done".into(), Value::Boolean(done));
    Value::Object(r)
}
fn ai_delivery_value(
    rt: &mut Runtime,
    iter: rusty_js_runtime::ObjectRef,
    queue: rusty_js_runtime::ObjectRef,
    first: Value,
) -> Value {
    if !matches!(
        rt.object_get(iter, "__cruft_stream_iter_batch_mode"),
        Value::Boolean(true)
    ) {
        return first;
    }
    let batch = rt.alloc_object(rusty_js_runtime::Object::new_array());
    ai_push(rt, batch, first);
    while ai_len(rt, queue) > 0 {
        let chunk = ai_shift(rt, queue);
        ai_push(rt, batch, chunk);
    }
    Value::Object(batch)
}
fn ai_sentinel(
    rt: &mut Runtime,
    iter: rusty_js_runtime::value::ObjectRef,
    key: &str,
) -> Option<rusty_js_runtime::value::ObjectRef> {
    match rt.object_get(iter, key) {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

fn ai_schedule_drain(rt: &mut Runtime, iter: rusty_js_runtime::value::ObjectRef) {
    if matches!(
        rt.object_get(iter, "__ai_drain_scheduled"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(iter, "__ai_drain_scheduled", Value::Boolean(true));
    rt.enqueue_microtask_rooted("stream async iterator drain", vec![iter], move |rt| {
        rt.set_engine_sentinel(iter, "__ai_drain_scheduled", Value::Boolean(false));
        let waiters = ai_sentinel(rt, iter, "__ai_waiters");
        if matches!(rt.object_get(iter, "__ai_haserr"), Value::Boolean(true)) {
            let reason = rt.object_get(iter, "__ai_err");
            if let Some(waiters) = waiters {
                if let Value::Object(promise) = ai_shift(rt, waiters) {
                    rt.set_engine_sentinel(iter, "__ai_haserr", Value::Boolean(false));
                    rusty_js_runtime::promise::reject_promise(rt, promise, reason);
                }
                while ai_len(rt, waiters) > 0 {
                    if let Value::Object(promise) = ai_shift(rt, waiters) {
                        let result = ai_result(rt, Value::Undefined, true);
                        rusty_js_runtime::promise::resolve_promise(rt, promise, result);
                    }
                }
            }
        } else if let (Some(waiters), Some(queue)) = (waiters, ai_sentinel(rt, iter, "__ai_queue"))
        {
            while ai_len(rt, waiters) > 0 && ai_len(rt, queue) > 0 {
                if let Value::Object(promise) = ai_shift(rt, waiters) {
                    let chunk = ai_shift(rt, queue);
                    let value = ai_delivery_value(rt, iter, queue, chunk);
                    let result = ai_result(rt, value, false);
                    rusty_js_runtime::promise::resolve_promise(rt, promise, result);
                }
            }
            if matches!(rt.object_get(iter, "__ai_done"), Value::Boolean(true)) {
                while ai_len(rt, waiters) > 0 {
                    if let Value::Object(promise) = ai_shift(rt, waiters) {
                        let result = ai_result(rt, Value::Undefined, true);
                        rusty_js_runtime::promise::resolve_promise(rt, promise, result);
                    }
                }
            }
        }
        if matches!(rt.object_get(iter, "__ai_done"), Value::Boolean(true))
            && ai_sentinel(rt, iter, "__ai_waiters").is_some_and(|w| ai_len(rt, w) == 0)
        {
            if let Value::String(key) = rt.object_get(iter, "__ai_root_key") {
                rt.release_host_roots(&key.as_str().to_string());
            }
        }
        Ok(())
    });
}

fn stream_complete_destroy(
    rt: &mut Runtime,
    stream: rusty_js_runtime::value::ObjectRef,
    err: Option<Value>,
) {
    rt.set_engine_sentinel(stream, "__destroy_pending", Value::Boolean(false));
    if let Some(error) = &err {
        rt.object_set(stream, "errored".into(), error.clone());
        readable_state_set(rt, stream, "errored", error.clone());
        if let Value::Object(state) = rt.object_get(stream, "_writableState") {
            rt.object_set(state, "errored".into(), error.clone());
        }
    }

    if let Value::Object(iter) = rt.object_get(stream, "__from_web_iter") {
        let return_ = rt.object_get(iter, "return");
        if rt.is_callable(&return_) {
            let reason = err.clone().unwrap_or(Value::Undefined);
            let _ = rt.call_function(return_, Value::Object(iter), vec![reason]);
        }
    }
    stream_settle_async_iters_on_destroy(rt, stream, err.clone());
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "stream.destroy",
        vec![stream],
        move |rt| {
            if let Some(error) = &err {
                readable_state_set(rt, stream, "errorEmitted", Value::Boolean(true));
                stream_emit(rt, stream, "error", vec![error.clone()]);
            }
            rt.object_set(stream, "closed".into(), Value::Boolean(true));
            stream_emit(rt, stream, "close", Vec::new());
            Ok(())
        },
    );
}

fn stream_settle_async_iters_on_destroy(
    rt: &mut Runtime,
    stream: rusty_js_runtime::value::ObjectRef,
    reason: Option<Value>,
) {
    let Some(active) = ai_sentinel(rt, stream, "__ai_active_iters") else {
        return;
    };
    for index in 0..ai_len(rt, active) {
        let Value::Object(iter) = rt.object_get(active, &index.to_string()) else {
            continue;
        };
        if matches!(rt.object_get(iter, "__ai_done"), Value::Boolean(true)) {
            continue;
        }

        if let (Some(waiters), Some(queue)) = (
            ai_sentinel(rt, iter, "__ai_waiters"),
            ai_sentinel(rt, iter, "__ai_queue"),
        ) {
            if ai_len(rt, waiters) > 0 && ai_len(rt, queue) > 0 {
                if let Value::Object(promise) = ai_shift(rt, waiters) {
                    let chunk = ai_shift(rt, queue);
                    let result = ai_result(rt, chunk, false);
                    rusty_js_runtime::promise::resolve_promise(rt, promise, result);
                }
            }
        }
        let error = reason.clone().unwrap_or_else(|| {
            let error = new_object(rt);
            rt.object_set(
                error,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_STREAM_PREMATURE_CLOSE",
                ))),
            );
            Value::Object(error)
        });
        rt.set_engine_sentinel(iter, "__ai_done", Value::Boolean(true));
        rt.set_engine_sentinel(iter, "__ai_haserr", Value::Boolean(true));
        rt.set_engine_sentinel(iter, "__ai_err", error);
        ai_schedule_drain(rt, iter);
    }
}

fn collect_sync_values(rt: &mut Runtime, source: Value) -> Result<Vec<Value>, RuntimeError> {
    if let Value::Object(id) = source.clone() {
        let iter_method = rt.get_method(&Value::Object(id), "@@iterator")?;
        if !rt.is_callable(&iter_method) {
            return Err(RuntimeError::TypeError(
                "Readable.from source is not iterable".into(),
            ));
        }

        let iter = rt.call_function(iter_method, Value::Object(id), Vec::new())?;
        let iter_id = match iter {
            Value::Object(iter_id) => iter_id,
            _ => return Ok(Vec::new()),
        };
        let next = rt.object_get(iter_id, "next");
        if !rt.is_callable(&next) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for _ in 0..10_000 {
            let step = rt.call_function(next.clone(), Value::Object(iter_id), Vec::new())?;
            let step_id = match step {
                Value::Object(step_id) => step_id,
                _ => break,
            };
            if matches!(rt.object_get(step_id, "done"), Value::Boolean(true)) {
                break;
            }
            out.push(rt.object_get(step_id, "value"));
        }
        return Ok(out);
    }

    Err(RuntimeError::TypeError(
        "Readable.from source is not iterable".into(),
    ))
}

fn pristine_array_sync_source(
    rt: &mut Runtime,
    id: rusty_js_runtime::ObjectRef,
) -> Option<(rusty_js_runtime::ObjectRef, usize)> {
    if !matches!(rt.obj(id).internal_kind, InternalKind::Array) {
        return None;
    }
    if rt.obj(id).has_own_str("@@iterator") {
        return None;
    }
    let iterator_symbol = match rt.global_get("Symbol") {
        Value::Object(symbol_ctor) => match rt.object_get(symbol_ctor, "iterator") {
            Value::Symbol(sym) => Some(sym),
            _ => None,
        },
        _ => None,
    };
    if let Some(sym) = iterator_symbol {
        if rt
            .obj(id)
            .properties
            .contains_key(&PropertyKey::Symbol(sym.clone()))
        {
            return None;
        }
    }
    let array_proto = rt.array_prototype?;
    let proto_iter = rt.object_get(array_proto, "@@iterator");
    if !matches!(
        (proto_iter, rt.intrinsic_array_iterator_method_id),
        (Value::Object(actual), Some(expected)) if actual == expected
    ) {
        return None;
    }
    if let Value::Number(len) = rt.object_get(id, "length") {
        if len.is_finite() && len >= 0.0 {
            return Some((id, len as usize));
        }
    }
    None
}

fn indexed_sync_source(
    rt: &mut Runtime,
    source: &Value,
) -> Result<Option<(rusty_js_runtime::ObjectRef, usize)>, RuntimeError> {
    if let Value::Object(id) = source {
        if let Some(source) = pristine_array_sync_source(rt, *id) {
            return Ok(Some(source));
        }
        let iter_method = rt.get_method(&Value::Object(*id), "@@iterator")?;
        if !rt.is_callable(&iter_method) {
            return Err(RuntimeError::TypeError(
                "Readable.from source is not iterable".into(),
            ));
        }
        if !matches!(
            (iter_method, rt.intrinsic_array_iterator_method_id),
            (Value::Object(actual), Some(expected)) if actual == expected
        ) {
            return Ok(None);
        }
        if let Value::Number(len) = rt.object_get(*id, "length") {
            if len.is_finite() && len >= 0.0 {
                return Ok(Some((*id, len as usize)));
            }
        }
    }
    Ok(None)
}

fn make_readable_from(
    rt: &mut Runtime,
    source: Value,
    readable_proto: Option<rusty_js_runtime::ObjectRef>,
) -> Result<Value, RuntimeError> {
    if matches!(source, Value::Null | Value::Undefined) {
        return Err(RuntimeError::TypeError(
            "ERR_INVALID_ARG_TYPE: The \"iterable\" argument must be an instance of Iterable. Received null".into(),
        ));
    }
    if matches!(source, Value::Object(id) if rt.obj(id).is_buffer) {
        let rbuf = make_stream_buffer_from_chunks(rt, vec![source]);
        let stream_id = make_readable_from_sync_instance(rt, readable_proto, rbuf, false);
        return Ok(Value::Object(stream_id));
    }

    if let Value::Object(id) = source.clone() {
        let async_iter_method = rt.object_get(id, "@@asyncIterator");
        if rt.is_callable(&async_iter_method) {
            let iter = rt.call_function(async_iter_method, source.clone(), Vec::new())?;
            if let Value::Object(iter_id) = iter {
                let stream_id = make_stream_instance(
                    rt,
                    None,
                    None,
                    "Readable",
                    readable_proto,
                    None,
                    false,
                    None,
                );
                mark_readable_from_object_mode(rt, stream_id);
                rt.object_set(stream_id, "__async_iter".into(), Value::Object(iter_id));
                return Ok(Value::Object(stream_id));
            }
        }
    }
    if let Some((source_id, _len)) = indexed_sync_source(rt, &source)? {
        let stream_id = make_readable_from_sync_instance(rt, readable_proto, source_id, true);
        return Ok(Value::Object(stream_id));
    }
    if matches!(source, Value::String(_)) {
        let rbuf = make_stream_buffer_from_chunks(rt, vec![source]);
        let stream_id = make_readable_from_sync_instance(rt, readable_proto, rbuf, false);
        return Ok(Value::Object(stream_id));
    }
    let chunks = collect_sync_values(rt, source)?;

    let rbuf = make_stream_buffer_from_chunks(rt, chunks);
    let stream_id = make_readable_from_sync_instance(rt, readable_proto, rbuf, false);
    Ok(Value::Object(stream_id))
}

const STREAM_ITERATOR_HELPERS_JS: &str = r#"
(() => {
  const Readable = globalThis.__cruft_Readable;
  if (!Readable || !Readable.prototype) return;
  const P = Readable.prototype;
  if (typeof P.map === 'function') return;
  const src = (s) => s;
  const operatorOptions = (options) => {
    if (options === undefined) return undefined;
    if (options === null || typeof options !== 'object') {
      const received = typeof options === 'number' ? `type number (${options})` : `type ${typeof options}`;
      const error = new TypeError(`ERR_INVALID_ARG_TYPE: The "options" argument must be of type object. Received ${received}`);
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    if (options.signal !== undefined &&
        (options.signal === null || typeof options.signal !== 'object' ||
         typeof options.signal.addEventListener !== 'function')) {
      const error = new TypeError('ERR_INVALID_ARG_TYPE: The "options.signal" property must be an AbortSignal.');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    return options;
  };
  const operatorAbortError = () => {
    const error = new Error('The operation was aborted');
    error.name = 'AbortError';
    error.code = 'ABORT_ERR';
    return error;
  };
  // node always passes the callback a 2nd options arg carrying a `signal`
  // AbortSignal (created per helper CALL, reused across elements).
  const mkOpts = (opts) => {
    if (opts && opts.signal) return opts;
    const o = Object.assign({}, opts);
    o.signal = new AbortController().signal;
    return o;
  };
  const operatorMapOptions = (fn, opts) => {
    if (typeof fn !== 'function') {
      const error = new TypeError('ERR_INVALID_ARG_TYPE: The "fn" argument must be of type function.');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    const options = operatorOptions(opts);
    if (options && options.concurrency !== undefined &&
        (!Number.isInteger(options.concurrency) || options.concurrency < 1)) {
      const error = new RangeError('ERR_OUT_OF_RANGE: The value of "options.concurrency" is out of range.');
      error.code = 'ERR_OUT_OF_RANGE';
      throw error;
    }
    return mkOpts(options);
  };
  // Keep operator output ordered while allowing callbacks to make bounded
  // progress concurrently.  The jobs are observed immediately so a later
  // rejected callback cannot become an unhandled rejection while an earlier
  // input still determines output order.
  const orderedConcurrent = async function* (input, fn, options, select) {
    const iterator = src(input)[Symbol.asyncIterator]();
    const pending = [];
    const concurrency = options.concurrency === undefined ? 1 : options.concurrency;
    let done = false;
    let sourceError;
    const onSourceError = (error) => { sourceError = error; };
    if (input && typeof input.on === 'function') input.on('error', onSourceError);
    const start = async () => {
      if (sourceError !== undefined) throw sourceError;
      let next = iterator.next();
      if (next && typeof next.then === 'function') next = await next;
      if (next.done) {
        done = true;
        return;
      }
      const job = Promise.resolve().then(() => fn(next.value, options));
      // This observer is deliberately separate from the ordered await below.
      job.catch(() => {});
      pending.push({ value: next.value, job });
    };
    try {
      while (!done && pending.length < concurrency) await start();
      while (pending.length) {
        const entry = pending.shift();
        const result = await entry.job;
        if (sourceError !== undefined) throw sourceError;
        while (!done && pending.length < concurrency) await start();
        if (select(result)) yield select.value(entry.value, result);
      }
    } finally {
      for (const entry of pending) entry.job.catch(() => {});
      if (input && typeof input.removeListener === 'function') {
        input.removeListener('error', onSourceError);
      }
      if (typeof iterator.return === 'function') await iterator.return();
    }
  };
  const mapResult = (result) => result;
  mapResult.value = (_, result) => result;
  const filterResult = (result) => !!result;
  filterResult.value = (value) => value;
  P.map = function (fn, opts) {
    const self = this; const o = operatorMapOptions(fn, opts);
    return Readable.from(orderedConcurrent(self, fn, o, mapResult));
  };
  P.filter = function (fn, opts) {
    const self = this; const o = operatorMapOptions(fn, opts);
    return Readable.from(orderedConcurrent(self, fn, o, filterResult));
  };
  P.take = function (n, options) {
    const opts = operatorOptions(options);
    const self = this;
    n = Number(n);
    if (n < 0 || n === -Infinity) {
      const err = new RangeError(`ERR_OUT_OF_RANGE: The value of "number" is out of range. It must be >= 0. Received ${n}`);
      err.code = 'ERR_OUT_OF_RANGE';
      throw err;
    }
    n = Number.isNaN(n) ? 0 : Math.trunc(n);
    return Readable.from((async function* () {
      if (opts && opts.signal && opts.signal.aborted) throw operatorAbortError();
      if (n <= 0) return; let c = 0;
      for await (const x of src(self)) {
        if (opts && opts.signal && opts.signal.aborted) throw operatorAbortError();
        yield x; if (++c >= n) return;
      }
    })());
  };
  P.drop = function (n, options) {
    const opts = operatorOptions(options);
    const self = this;
    return Readable.from((async function* () {
      if (opts && opts.signal && opts.signal.aborted) throw operatorAbortError();
      let c = 0;
      for await (const x of src(self)) {
        if (opts && opts.signal && opts.signal.aborted) throw operatorAbortError();
        if (c++ < n) continue; yield x;
      }
    })());
  };
  P.flatMap = function (fn, opts) {
    const self = this; const o = mkOpts(opts);
    return Readable.from((async function* () {
      for await (const x of src(self)) {
        const r = await fn(x, o);
        if (r != null && (typeof r[Symbol.asyncIterator] === 'function' ||
                          typeof r[Symbol.iterator] === 'function')) {
          yield* r;
        } else {
          yield r;
        }
      }
    })());
  };
  P.reduce = async function (fn, initial) {
    let acc = initial; let hasAcc = arguments.length >= 2; const o = {};
    for await (const x of src(this)) {
      if (!hasAcc) { acc = x; hasAcc = true; continue; }
      acc = await fn(acc, x, o);
    }
    if (!hasAcc) {
      const e = new TypeError('Reduce of an empty stream requires an initial value');
      e.code = 'ERR_MISSING_ARGS';
      throw e;
    }
    return acc;
  };
  P.forEach = async function (fn, opts) {
    const o = mkOpts(opts);
    for await (const x of src(this)) await fn(x, o);
  };
  P.some = async function (fn, opts) {
    const o = mkOpts(opts);
    for await (const x of src(this)) if (await fn(x, o)) return true;
    return false;
  };
  P.every = async function (fn, opts) {
    const o = mkOpts(opts);
    for await (const x of src(this)) if (!(await fn(x, o))) return false;
    return true;
  };
  P.find = async function (fn, opts) {
    const o = mkOpts(opts);
    for await (const x of src(this)) if (await fn(x, o)) return x;
    return undefined;
  };
  P.iterator = function (options) {
    if (options !== undefined && (options === null || typeof options !== 'object')) {
      const received = typeof options === 'number' ? `type number (${options})` : `type ${typeof options}`;
      const error = new TypeError(`The "options" argument must be of type object. Received ${received}`);
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    const self = this;
    const iterator = this[Symbol.asyncIterator]();
    const preserveSource = options && options.destroyOnReturn === false;
    return {
      async next(...args) {
        const step = await iterator.next(...args);
        // Readable.from(asyncIterable) delegates directly to its source iterator.
        // Its terminal step is therefore the point at which autoDestroy applies.
        if (step.done && !self.destroyed &&
            (!self._readableState || self._readableState.autoDestroy !== false) &&
            typeof self.destroy === 'function') {
          self.destroy();
        }
        return step;
      },
      return(value) {
        if (preserveSource) return Promise.resolve({ value, done: true });
        if (typeof iterator.return === 'function') return iterator.return(value);
        if (typeof self.destroy === 'function') self.destroy();
        return Promise.resolve({ value, done: true });
      },
      [Symbol.asyncIterator]() { return this; },
    };
  };
  // compose: node accepts STREAM operands AND FUNCTION operators (`fn(source)` ->
  // (async-)iterable). cruft's Rust-native module `compose` only pipes streams and
  // HANGS on a function, so wrap it: a `source + operator-functions` chain is built
  // with `Readable.from(fn(...))`; pure-stream (and function-first) cases delegate to
  // the Rust impl unchanged. Used for BOTH the module `stream.compose` and
  // `Readable.prototype.compose`.
  const rustCompose = globalThis.__cruft_stream_compose;
  const rustComposeTerminal = globalThis.__cruft_stream_compose_terminal;
  const streamMod = globalThis.__cruft_stream_module;
  const isOperand = (a) =>
    a != null &&
    (typeof a === 'function' ||
      typeof a.pipe === 'function' ||
      typeof a[Symbol.asyncIterator] === 'function' ||
      typeof a[Symbol.iterator] === 'function');
  const composeImpl = function (...args) {
    const operands = args.filter(isOperand);
    const hasFn = operands.some((a) => typeof a === 'function');
    // A native stream chain has directional contracts: its source must be
    // readable, every following stage writable, and intermediate stages both.
    // Validate that shape only before handing a *pure* native-stream chain to
    // the Rust pipe substrate.  A mixed WHATWG/function chain has its own
    // operand positions; filtering it down to `.pipe` stages turns a terminal
    // Writable into a fictitious source and rejects a valid pipeline.
    const streamStages = args.filter((a) => a != null && typeof a.pipe === 'function');
    const invalidStreamChain = streamStages.some((a, i) =>
      (i === 0 && a.readable !== true) ||
      (i > 0 && a.writable !== true) ||
      (i < streamStages.length - 1 && a.readable !== true));
    if (!hasFn && invalidStreamChain) {
      const err = new TypeError('Invalid stream chain');
      err.code = 'ERR_INVALID_ARG_VALUE';
      throw err;
    }
    // No function operator, or a function FIRST (needs a writable source): the Rust
    // impl handles / attempts these — preserve its tested stream behavior.
    if (!hasFn || typeof operands[0] === 'function' || typeof rustCompose !== 'function') {
      if (typeof rustCompose === 'function') return rustCompose.apply(null, args);
      throw new TypeError('compose is not supported');
    }
    let src = operands[0];
    for (let i = 1; i < operands.length; i++) {
      const op = operands[i];
      if (typeof op === 'function') {
        src = op(src);
      } else {
        // a stream operand mixed after the source — defer to the Rust pipe chain.
        return rustCompose.apply(null, args);
      }
    }
    // A terminal async function returns a Promise rather than an iterable. It
    // nevertheless owns consumption of the upstream stage. Hand that graph to
    // the native carrier so GC can see the upstream/promise/composed ownership
    // until the terminal promise settles.
    if (src && typeof src.then === 'function' &&
        typeof rustComposeTerminal === 'function') {
      // Primitive iterable sources are already consumed by the operator chain;
      // the native terminal carrier only needs a writable endpoint when the
      // original source is itself a stream object.
      return rustComposeTerminal(
        operands[0] !== null && typeof operands[0] === 'object' ? operands[0] : null,
        src,
      );
    }
    const output = Readable.from(src);
    // A function operator consumes its source directly, so Readable.from()
    // supplies only the output side. When that source is writable (Duplex or
    // Transform), preserve the composed pipeline's input contract by routing
    // writes into the original head.
    if (operands[0] && operands[0].writable === true) {
      output.writable = true;
      output.writableEnded = false;
      output.write = function (...writeArgs) {
        return operands[0].write(...writeArgs);
      };
      output.end = function (...endArgs) {
        const result = operands[0].end(...endArgs);
        this.writable = false;
        this.writableEnded = true;
        return result;
      };
    }
    const composeOptions = args[args.length - 1];
    if (composeOptions && composeOptions.signal &&
        typeof streamMod.addAbortSignal === 'function') {
      streamMod.addAbortSignal(composeOptions.signal, output);
    }
    return output;
  };
  if (streamMod && typeof rustCompose === 'function') {
    streamMod.compose = composeImpl;
  }
  P.compose = function (stream, options) {
    if (stream === undefined) {
      const err = new TypeError('The "stream" argument must be specified');
      err.code = 'ERR_INVALID_ARG_TYPE';
      throw err;
    }
    return composeImpl(this, stream, options);
  };
  // `Writable.fromWeb(webWritableStream[, options])` — bridge a WHATWG
  // WritableStream into a node Writable (edge-runtime / undici adapters).
  // Readable.fromWeb is native (Rust); this mirrors it over the public
  // Writable ctor + the web writer API. Forwards each chunk to the writer,
  // maps `end` -> writer.close() and destroy -> writer.abort().
  if (streamMod && streamMod.Writable && typeof streamMod.Writable.fromWeb !== 'function') {
    const Writable = streamMod.Writable;
    Writable.fromWeb = function (webWritable, options) {
      const writer = webWritable.getWriter();
      const opts = Object.assign({}, options);
      opts.write = function (chunk, enc, cb) {
        writer.write(chunk).then(function () { cb(); }, function (e) { cb(e); });
      };
      opts.final = function (cb) {
        writer.close().then(function () { cb(); }, function (e) { cb(e); });
      };
      opts.destroy = function (err, cb) {
        writer.abort(err).then(function () { cb(err); }, function () { cb(err); });
      };
      return new Writable(opts);
    };
  }
  // `Writable.toWeb(nodeWritable)` — the inverse shared bridge. Keep it at
  // the public owner so internal helpers and package consumers share lifecycle.
  if (streamMod && streamMod.Writable && typeof streamMod.Writable.toWeb !== 'function') {
    const Writable = streamMod.Writable;
    Writable.toWeb = function (nodeWritable) {
      if (!(nodeWritable instanceof Writable)) {
        const error = new TypeError('The "streamWritable" argument must be a Writable');
        error.code = 'ERR_INVALID_ARG_TYPE';
        throw error;
      }
      let controller;
      let terminal = false;
      let closingFromWeb = false;
      let pendingClose;
      const closeWeb = () => {
        if (terminal) return;
        terminal = true;
        const stream = controller._stream;
        stream._state = 'closed';
        stream._closedResolve();
        globalThis.__cruft_stream_notify_terminal(stream, undefined);
      };
      const fail = (error) => {
        if (terminal) return;
        terminal = true;
        controller.error(error);
        if (pendingClose) {
          pendingClose.reject(error);
          pendingClose = undefined;
        }
      };
      return new WritableStream({
        start(c) {
          controller = c;
          nodeWritable.on('error', fail);
          nodeWritable.on('finish', () => {
            if (closingFromWeb) {
              // Node's Writable.toWeb closes the Node side after a successful
              // Web close. Cruft's core Writable finishes synchronously but
              // does not auto-destroy, so complete that shared terminal here.
              closeWeb();
              nodeWritable.destroy();
              if (pendingClose) {
                pendingClose.resolve();
                pendingClose = undefined;
              }
            }
            else {
              const error = new Error('Writable ended before Web close');
              error.code = 'ABORT_ERR';
              fail(error);
            }
          });
          nodeWritable.on('close', () => {
            if (!terminal) {
              if (closingFromWeb) return;
              if (nodeWritable.destroyed && !nodeWritable.errored
                  && !(nodeWritable.__cruft_duplex_web_pair && !nodeWritable.writableEnded)) closeWeb();
              else {
                const error = new Error('Writable closed before finishing');
                error.code = 'ABORT_ERR';
                fail(error);
              }
            }
          });
          if ((nodeWritable.destroyed && !nodeWritable.errored)
              || nodeWritable.writable === false) closeWeb();
        },
        write(chunk) {
          return new Promise((resolve, reject) => {
            try {
              const objectMode = nodeWritable._writableState && nodeWritable._writableState.objectMode === true;
              const nodeChunk = objectMode || typeof Buffer === 'undefined'
                ? chunk
                : (chunk instanceof ArrayBuffer || chunk instanceof SharedArrayBuffer
                  ? Buffer.from(chunk)
                  : (ArrayBuffer.isView(chunk) ? Buffer.from(chunk) : chunk));
              nodeWritable.write(nodeChunk, 'buffer', (error) => error ? reject(error) : resolve());
            } catch (error) {
              reject(error);
            }
          });
        },
        close() {
          return new Promise((resolve, reject) => {
            pendingClose = { resolve, reject };
            // The Web close algorithm is asynchronous. Deferring the Node end
            // preserves a synchronous direct `end()`/`destroy()` terminal that
            // occurs in the same turn instead of racing Cruft's eager finish.
            Promise.resolve().then(() => {
              if (terminal) return;
              if (nodeWritable.destroyed || nodeWritable.writableEnded) {
                const error = nodeWritable.errored || new Error('Writable ended before Web close');
                if (!error.code) error.code = 'ABORT_ERR';
                fail(error);
                return;
              }
              try {
                closingFromWeb = true;
                nodeWritable.end((error) => {
                  if (error) fail(error);
                });
              } catch (error) {
                fail(error);
              }
            });
          });
        },
        abort(reason) {
          return new Promise((resolve) => {
            nodeWritable.destroy(reason);
            resolve();
          });
        },
      });
    };
  }
  // `Duplex.from(body)` — combine a source into a Duplex. Supports the two
  // shapes cruft needs: a `{readable, writable}` PAIR (the Duplex.fromWeb
  // dependency) and an iterable / async-iterable / generator (readable-side
  // Duplex, like Readable.from). Reads relay the readable half; writes forward
  // to the writable half (discarded when absent).
  if (streamMod && streamMod.Duplex && typeof streamMod.Duplex.from !== 'function') {
    const Duplex = streamMod.Duplex;
    Duplex.from = function (body) {
      let rside = null, wside = null;
      const isPair = body && typeof body === 'object'
        && (typeof body.readable === 'object' || typeof body.writable === 'object')
        && typeof body[Symbol.asyncIterator] !== 'function'
        && typeof body[Symbol.iterator] !== 'function';
      if (isPair) {
        rside = body.readable || null;
        wside = body.writable || null;
      } else {
        rside = Readable.from(typeof body === 'function' ? body() : body);
      }
      const d = new Duplex({
        objectMode: true,
        readable: !!rside,
        writable: !!wside,
        read() {
          if (!rside) { this.push(null); return; }
          if (this._cruftReadStarted) return;
          this._cruftReadStarted = true;
          // Relay the readable half in flowing mode; the Duplex's own buffer +
          // the consumer's pull provide backpressure. (A manual pause/resume in
          // read() deadlocks once the internal hwm fills.)
          rside.on('data', (c) => { d.push(c); });
          rside.on('end', () => d.push(null));
          rside.on('error', (e) => d.destroy(e));
          rside.resume();
        },
        write(chunk, enc, cb) { if (wside) wside.write(chunk, enc, cb); else cb(); },
        final(cb) { if (wside) wside.end(cb); else cb(); },
      });
      return d;
    };
  }
  // `Duplex.fromWeb({readable, writable}[, options])` — bridge a WHATWG
  // readable/writable PAIR into a node Duplex, via the fromWeb halves.
  if (streamMod && streamMod.Duplex && typeof streamMod.Duplex.fromWeb !== 'function'
      && typeof streamMod.Duplex.from === 'function'
      && typeof streamMod.Writable.fromWeb === 'function') {
    const Duplex = streamMod.Duplex;
    Duplex.fromWeb = function (pair, options) {
      const readable = Readable.fromWeb(pair.readable, options);
      const writable = streamMod.Writable.fromWeb(pair.writable, options);
      return Duplex.from({ readable, writable });
    };
  }
  // `Duplex.toWeb(nodeDuplex)` composes the public half-adapters. The two
  // bridges retain their own source/listener and byte-mode invariants while the
  // shared Node Duplex remains their one lifetime carrier.
  if (streamMod && streamMod.Duplex && typeof streamMod.Duplex.toWeb !== 'function'
      && typeof Readable.toWeb === 'function'
      && typeof streamMod.Writable.toWeb === 'function') {
    const Duplex = streamMod.Duplex;
    Duplex.toWeb = function (nodeDuplex) {
      if (!(nodeDuplex instanceof Duplex)) {
        const error = new TypeError('The "duplex" argument must be a Duplex');
        error.code = 'ERR_INVALID_ARG_TYPE';
        throw error;
      }
      nodeDuplex.__cruft_duplex_web_pair = true;
      return {
        readable: Readable.toWeb(nodeDuplex),
        writable: streamMod.Writable.toWeb(nodeDuplex),
      };
    };
  }
  // node's crypto.createHash()/createHmac() return a Transform stream (writable
  // in, digest out) so `fs.createReadStream(f).pipe(createHash('sha256'))` and
  // `pipeline(src, hash)` work. cruft's native Hash/Hmac carry update/digest but
  // NO stream interface (`.on`/`.write`/`.end`/`.pipe` were absent). Wrap the
  // native object in a Transform whose `transform` feeds `update` and whose
  // `flush` pushes the final `digest`, while keeping the direct update/digest API.
  // The WebCrypto global and Node crypto module deliberately have distinct
  // identities. The host passes the latter through a transient binding because
  // this bootstrap has no lexical `require`.
  const nodeCrypto = globalThis.__cruft_stream_node_crypto;
  if (streamMod && streamMod.Transform && nodeCrypto
      && typeof nodeCrypto.createHash === 'function'
      && !nodeCrypto.__cruftHashStreamWrapped) {
    Object.defineProperty(nodeCrypto, '__cruftHashStreamWrapped', {
      value: true, enumerable: false, configurable: true, writable: true,
    });
    const Transform = streamMod.Transform;
    const wrapDigest = (native) => {
      // The underlying digest may only be finalized ONCE. node lets `.digest()`
      // be called after `end()`/`pipeline()` AND emits the digest on the stream
      // side — the SAME finalization. Compute the raw Buffer once and cache it so
      // the stream flush and an explicit `.digest(enc)` both serve it (calling
      // native.digest() twice throws "Digest already called").
      let cached = null;
      let explicitDigest = false;
      const finalize = () => {
        if (cached === null) cached = native.digest();
        return cached;
      };
      const t = new Transform({
        transform(chunk, enc, cb) {
          try { native.update(chunk, enc); cb(); } catch (e) { cb(e); }
        },
        flush(cb) {
          try { this.push(finalize()); cb(); } catch (e) { cb(e); }
        },
      });
      t.update = function (data, enc) { native.update(data, enc); return t; };
      t.digest = function (enc) {
        // A SECOND explicit .digest() throws "Digest already called" like node;
        // but .digest() AFTER a stream flush (which finalized internally) must
        // still return the cached digest, so only an explicit prior call bars it.
        if (explicitDigest) { return native.digest(enc); }
        explicitDigest = true;
        const buf = finalize();
        return enc ? buf.toString(enc) : buf;
      };
      if (typeof native.copy === 'function') {
        t.copy = function (...args) { return wrapDigest(native.copy(...args)); };
      }
      t.__cruft_crypto_kind = typeof native.copy === 'function' ? 'hash' : 'hmac';
      return t;
    };
    const origHash = nodeCrypto.createHash;
    nodeCrypto.createHash = function (alg, opts) {
      return wrapDigest(origHash.call(nodeCrypto, alg, opts));
    };
    const origHmac = nodeCrypto.createHmac;
    if (typeof origHmac === 'function') {
      nodeCrypto.createHmac = function (alg, key, opts) {
        return wrapDigest(origHmac.call(nodeCrypto, alg, key, opts));
      };
    }
  }
  // node's crypto.createCipheriv()/createDecipheriv() likewise return a Transform
  // stream (writable plaintext in, ciphertext out, and vice-versa), so
  // `readStream.pipe(cipher).pipe(writeStream)` and `cipher.on('data', …)` work.
  // cruft's native Cipher/Decipher carried update/final but NO stream interface.
  // Wrap them in a Transform whose `transform` pushes `update(chunk)` and whose
  // `flush` pushes `final()`, keeping the direct update/final/authTag/AAD API.
  if (streamMod && streamMod.Transform && nodeCrypto
      && typeof nodeCrypto.createCipheriv === 'function'
      && !nodeCrypto.__cruftCipherStreamWrapped) {
    Object.defineProperty(nodeCrypto, '__cruftCipherStreamWrapped', {
      value: true, enumerable: false, configurable: true, writable: true,
    });
    const Transform = streamMod.Transform;
    const wrapCipher = (native) => {
      const t = new Transform({
        transform(chunk, enc, cb) {
          try {
            const out = native.update(chunk, enc);
            if (out && out.length) this.push(out);
            cb();
          } catch (e) { cb(e); }
        },
        flush(cb) {
          try {
            const out = native.final();
            if (out && out.length) this.push(out);
            cb();
          } catch (e) { cb(e); }
        },
      });
      // Preserve the direct one-shot API (some callers mix update()/final() with
      // the stream). `this`-returning config methods return the wrapper for chaining.
      t.update = function (...a) { return native.update(...a); };
      t.final = function (...a) { return native.final(...a); };
      for (const m of ['setAutoPadding', 'setAAD', 'setAuthTag', 'getAuthTag']) {
        if (typeof native[m] === 'function') {
          t[m] = function (...a) {
            const r = native[m](...a);
            return r === native ? t : r;
          };
        }
      }
      t.__cruft_crypto_kind = native.__cruft_crypto_kind;
      return t;
    };
    for (const name of ['createCipheriv', 'createDecipheriv', 'createCipher', 'createDecipher']) {
      const orig = nodeCrypto[name];
      if (typeof orig === 'function') {
        nodeCrypto[name] = function (...a) { return wrapCipher(orig.apply(nodeCrypto, a)); };
      }
    }
  }
})();
"#;

pub fn install_iterator_helpers(rt: &mut Runtime) {

    let readable = match rt.global_get("stream") {
        Value::Object(s) => rt.object_get(s, "Readable"),
        _ => return,
    };
    if !rt.is_callable(&readable) {
        return;
    }

    let stream_mod = rt.global_get("stream");
    let compose = match &stream_mod {
        Value::Object(s) => rt.object_get(*s, "compose"),
        _ => Value::Undefined,
    };
    let compose_terminal = match &stream_mod {
        Value::Object(s) => rt.object_get(*s, "__cruftComposeTerminal"),
        _ => Value::Undefined,
    };

    rt.materialize_lazy_host_module("__cruft_node_crypto");
    let node_crypto = rt.global_get("__cruft_node_crypto");
    rt.define_global_property("__cruft_Readable", readable);
    rt.define_global_property("__cruft_stream_compose", compose);
    rt.define_global_property("__cruft_stream_compose_terminal", compose_terminal);
    rt.define_global_property("__cruft_stream_module", stream_mod);
    rt.define_global_property("__cruft_stream_node_crypto", node_crypto);
    let _ = rt.run_script(
        STREAM_ITERATOR_HELPERS_JS,
        "cruft:internal/stream-operators.js",
    );
    rt.define_global_property("__cruft_Readable", Value::Undefined);
    rt.define_global_property("__cruft_stream_compose", Value::Undefined);
    rt.define_global_property("__cruft_stream_compose_terminal", Value::Undefined);
    rt.define_global_property("__cruft_stream_module", Value::Undefined);
    rt.define_global_property("__cruft_stream_node_crypto", Value::Undefined);
}

pub fn ensure_installed(rt: &mut Runtime) {
    rt.materialize_lazy_host_module("stream");
}

fn make_duplex_pair(
    rt: &mut Runtime,
) -> (rusty_js_runtime::ObjectRef, rusty_js_runtime::ObjectRef) {
    let duplex_proto = match rt.global_get("stream") {
        Value::Object(stream) => match rt.object_get(stream, "Duplex") {
            Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let left = make_stream_instance(rt, None, None, "Duplex", duplex_proto, None, false, None);
    let right = make_stream_instance(rt, None, None, "Duplex", duplex_proto, None, false, None);

    for (source, peer) in [(left, right), (right, left)] {
        let write = make_callable_rooted(
            rt,
            "stream.duplexPair.write",
            vec![peer],
            move |rt, args| {
                let chunk = args.first().cloned().unwrap_or(Value::Undefined);
                let callback = args.get(2).cloned().unwrap_or(Value::Undefined);
                let push = rt.object_get(peer, "push");
                if rt.is_callable(&push) {
                    let _ = rt.call_function(push, Value::Object(peer), vec![chunk]);
                }
                if rt.is_callable(&callback) {
                    let mut roots = vec![peer];
                    if let Value::Object(id) = callback {
                        roots.push(id);
                    }
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "stream.duplexPair.write",
                        roots,
                        move |rt| {
                            let _ = rt.call_function(callback, Value::Object(source), Vec::new());
                            Ok(())
                        },
                    );
                }
                Ok(Value::Undefined)
            },
        );
        rt.object_set(source, "_write".into(), Value::Object(write));

        let finalizer = make_callable_rooted(
            rt,
            "stream.duplexPair.final",
            vec![peer],
            move |rt, args| {
                let callback = args.first().cloned().unwrap_or(Value::Undefined);
                let push = rt.object_get(peer, "push");
                if rt.is_callable(&push) {
                    let _ = rt.call_function(push, Value::Object(peer), vec![Value::Null]);
                }
                if rt.is_callable(&callback) {
                    let _ = rt.call_function(callback, Value::Object(source), Vec::new());
                }
                Ok(Value::Undefined)
            },
        );
        rt.object_set(source, "_final".into(), Value::Object(finalizer));

        let destroy = make_callable_rooted(
            rt,
            "stream.duplexPair.destroy",
            vec![peer],
            move |rt, args| {
                let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
                let peer_destroy = rt.object_get(peer, "destroy");
                if rt.is_callable(&peer_destroy) {
                    let _ = rt.call_function(peer_destroy, Value::Object(peer), Vec::new());
                }
                if rt.is_callable(&callback) {
                    let _ = rt.call_function(callback, Value::Object(source), Vec::new());
                }
                Ok(Value::Undefined)
            },
        );
        rt.object_set(source, "_destroy".into(), Value::Object(destroy));
    }

    (left, right)
}

pub fn install(rt: &mut Runtime) {
    let stream = new_object(rt);

    let _stream_install_root = rt.push_temporary_value_roots(&[Value::Object(stream)]);

    for name in &[
        "Readable",
        "Writable",
        "Transform",
        "Duplex",
        "PassThrough",
        "Stream",
    ] {
        let ctor = new_object(rt);

        let proto = new_object(rt);
        rt.set_own_frozen_property(ctor, "prototype".into(), Value::Object(proto));
        rt.obj_mut(proto)
            .set_own_internal("constructor".into(), Value::Object(ctor));

        let nm = *name;
        register_method(rt, ctor, "__call__", move |_rt, _args| {
            Err(RuntimeError::TypeError(format!(
                "internal: {} called via __call__",
                nm
            )))
        });

        let _ = nm;
        rt.object_set(stream, name.to_string(), Value::Object(ctor));
    }

    for name in &[
        "Readable",
        "Writable",
        "Transform",
        "Duplex",
        "PassThrough",
        "Stream",
    ] {
        let nm = name.to_string();
        register_method(rt, stream, name, move |rt, args| {
            let opts = match args.first() {
                Some(Value::Object(id)) => Some(*id),
                _ => None,
            };
            if let Some(options) = opts {
                validate_stream_high_water_mark(rt, options)?;
                if let Value::String(encoding) = rt.object_get(options, "defaultEncoding") {
                    let encoding = encoding.as_str().to_ascii_lowercase();
                    if !stream_encoding_supported(&encoding) {
                        return Err(stream_coded_error(
                            rt,
                            "ERR_UNKNOWN_ENCODING",
                            &format!("Unknown encoding: {encoding}"),
                        ));
                    }
                }
            }
            let _ = &nm;

            let receiver = match rt.current_this() {
                Value::Object(id) => Some(id),
                _ => None,
            };
            Ok(Value::Object(make_stream_instance(
                rt, opts, receiver, &nm, None, None, false, None,
            )))
        });

        let proto = new_object(rt);
        if let Value::Object(ctor) = rt.object_get(stream, name) {
            rt.set_own_frozen_property(ctor, "prototype".into(), Value::Object(proto));
            rt.obj_mut(proto)
                .set_own_internal("constructor".into(), Value::Object(ctor));

            make_stream_instance(rt, None, Some(proto), name, None, None, false, None);
            if *name == "Stream" {
                for key in ["write", "end"] {
                    let key = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key)));
                    let _ = rt.delete_own_via(&Value::Object(proto), &key);
                }
            }
            match *name {
                "Writable" => install_stream_default_template(rt, proto, "_write"),
                "Transform" | "PassThrough" => {
                    install_stream_default_template(rt, proto, "_transform")
                }
                "Duplex" => {
                    install_stream_default_template(rt, proto, "_write");
                    install_stream_default_template(rt, proto, "_transform");
                }
                _ => {}
            }
        }
    }

    {
        let class_proto =
            |rt: &mut Runtime, name: &str| -> Option<rusty_js_runtime::value::ObjectRef> {
                match rt.object_get(stream, name) {
                    Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                }
            };
        for (child, parent) in &[
            ("Readable", "Stream"),
            ("Writable", "Stream"),
            ("Duplex", "Readable"),
            ("Transform", "Duplex"),
            ("PassThrough", "Transform"),
        ] {
            if let (Some(c), Some(p)) = (class_proto(rt, child), class_proto(rt, parent)) {
                rt.set_object_prototype_internal(c, Some(p));
            }
        }

        let ee_proto = match crate::events::canonical_namespace(rt) {
            Value::Object(ee) => match rt.object_get(ee, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        if let (Some(sp), Some(ee)) = (class_proto(rt, "Stream"), ee_proto) {
            rt.set_object_prototype_internal(sp, Some(ee));
        }
        if let Value::Object(writable_ctor) = rt.object_get(stream, "Writable") {
            let has_instance = make_callable_rooted(
                rt,
                "[Symbol.hasInstance]",
                vec![writable_ctor],
                move |rt, args| {
                    let value = args.first().cloned().unwrap_or(Value::Undefined);
                    let target = rt.current_this();
                    let ordinary = rt.ordinary_has_instance(&value, &target)?;
                    if ordinary || !matches!(target, Value::Object(id) if id == writable_ctor) {
                        return Ok(Value::Boolean(ordinary));
                    }
                    let Value::Object(value_id) = value else {
                        return Ok(Value::Boolean(false));
                    };
                    let kind = match rt.object_get(value_id, "__stream_kind") {
                        Value::String(s) => s.as_str().to_string(),
                        _ => String::new(),
                    };
                    Ok(Value::Boolean(matches!(
                        kind.as_str(),
                        "Duplex" | "Transform" | "PassThrough"
                    )))
                },
            );
            rt.obj_mut(writable_ctor)
                .set_own_internal("@@hasInstance".into(), Value::Object(has_instance));
        }
    }

    register_method(rt, stream, "pipeline", |rt, args| {
        let mut stages: Vec<Value> = args.to_vec();
        let callback = match stages.last() {
            Some(v) if rt.is_callable(v) => stages.pop(),
            _ => None,
        };
        let fired = std::rc::Rc::new(std::cell::Cell::new(false));

        if let Some(cb) = &callback {
            for stage in &stages {
                let Value::Object(s) = stage else { continue };
                let on = rt.object_get(*s, "on");
                if !rt.is_callable(&on) {
                    continue;
                }
                let cb_e = cb.clone();
                let fired_e = fired.clone();
                let teardown_stages = stages.clone();
                let mut roots = Vec::new();
                for stage in &teardown_stages {
                    if let Value::Object(stage) = stage {
                        roots.push(*stage);
                    }
                }
                if let Value::Object(callback) = &cb_e {
                    roots.push(*callback);
                }
                let on_err = make_callable_rooted(rt, "pipeline.onError", roots, move |rt, a| {

                    if fired_e.replace(true) {
                        return Ok(Value::Undefined);
                    }
                    let err = a.first().cloned().unwrap_or(Value::Undefined);

                    for stage in &teardown_stages {
                        let Value::Object(stage) = stage else {
                            continue;
                        };
                        let destroy = rt.object_get(*stage, "destroy");
                        if rt.is_callable(&destroy) {
                            let _ = rt.call_function(destroy, Value::Object(*stage), Vec::new());
                        }
                    }
                    let _ = rt.call_function(cb_e.clone(), Value::Undefined, vec![err]);
                    Ok(Value::Undefined)
                });
                let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from("error")));
                let _ = rt.call_function(on, Value::Object(*s), vec![ev, Value::Object(on_err)]);
            }
        }

        for i in 0..stages.len().saturating_sub(1) {
            if let Value::Object(a) = stages[i] {
                let pipe = rt.object_get(a, "pipe");
                if rt.is_callable(&pipe) {
                    let _ = rt.call_function(pipe, Value::Object(a), vec![stages[i + 1].clone()]);
                }
            }
        }
        let last = stages.last().cloned().unwrap_or(Value::Undefined);

        if let Some(cb) = callback {
            if let Value::Object(l) = last {
                let on = rt.object_get(l, "on");
                if rt.is_callable(&on) {
                    let cb_d = cb.clone();
                    let fired_d = fired.clone();
                    let on_done = make_callable(rt, "pipeline.onDone", move |rt, _a| {
                        if fired_d.replace(true) {
                            return Ok(Value::Undefined);
                        }

                        let _ = rt.call_function(cb_d.clone(), Value::Undefined, Vec::new());
                        Ok(Value::Undefined)
                    });
                    for event in ["finish", "end", "close"] {
                        let ev =
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event)));
                        let _ = rt.call_function(
                            on.clone(),
                            Value::Object(l),
                            vec![ev, Value::Object(on_done)],
                        );
                    }
                }
            }
        }
        Ok(last)
    });
    register_method(rt, stream, "finished", |rt, args| {
        let second = args.get(1).cloned().unwrap_or(Value::Undefined);
        let third = args.get(2).cloned().unwrap_or(Value::Undefined);
        let options = if rt.is_callable(&second) {
            Value::Undefined
        } else {
            second.clone()
        };
        let callback = if rt.is_callable(&second) {
            second
        } else if matches!(second, Value::Object(_) | Value::Null | Value::Undefined) {
            third
        } else if !matches!(third, Value::Undefined) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"options\" argument must be of type object",
            ));
        } else {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function",
            ));
        };
        if !rt.is_callable(&callback) {
            return Err(stream_coded_error(
                rt,
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function",
            ));
        }

        if let (Some(Value::Object(s)), true) = (args.first(), rt.is_callable(&callback)) {
            let s = *s;
            let web_stream = web_stream_kind(rt, s);
            let has_stream_state = matches!(rt.object_get(s, "_readableState"), Value::Object(_))
                || matches!(rt.object_get(s, "_writableState"), Value::Object(_));
            if web_stream.is_none()
                && !rt.is_callable(&rt.object_get(s, "destroy"))
                && !has_stream_state
            {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"stream\" argument must be an instance of Stream",
                ));
            }
            let called = std::rc::Rc::new(std::cell::Cell::new(false));
            let scheduled = std::rc::Rc::new(std::cell::Cell::new(false));
            let schedule_terminal = {
                let callback = callback.clone();
                let called = called.clone();
                let scheduled = scheduled.clone();
                let mut terminal_roots = vec![s];
                if let Value::Object(callback) = &callback {
                    terminal_roots.push(*callback);
                }
                make_callable_rooted(
                    rt,
                    "finished.cb.terminal",
                    terminal_roots,
                    move |rt, args| {

                        if let Some(error) = args
                            .first()
                            .filter(|error| !matches!(error, Value::Undefined | Value::Null))
                        {
                            rt.set_engine_sentinel(s, "__cruft_finished_error", error.clone());
                        }
                        if scheduled.replace(true) {
                            return Ok(Value::Undefined);
                        }
                        let callback = callback.clone();
                        let called = called.clone();
                        let mut completion_roots = vec![s];
                        if let Value::Object(callback_id) = &callback {
                            completion_roots.push(*callback_id);
                        }
                        rt.enqueue_host_phase_rooted(
                            HostEnqueuePhase::HostCompletionMacrotask,
                            "stream.finished.terminal",
                            completion_roots,
                            move |rt| {
                                if called.replace(true) {
                                    return Ok(());
                                }
                                let error = match rt.object_get(s, "__cruft_finished_error") {
                                    value @ Value::Object(_) => value,
                                    _ => match rt.object_get(s, "errored") {
                                        value @ Value::Object(_) => value,
                                        _ => {
                                            let readable_done = matches!(rt.object_get(s, "readableEnded"), Value::Boolean(true))
                                                || matches!(rt.object_get(s, "_readableState"), Value::Object(state) if matches!(rt.object_get(state, "ended"), Value::Boolean(true)));
                                            let writable_done = matches!(rt.object_get(s, "writableFinished"), Value::Boolean(true))
                                                || matches!(rt.object_get(s, "_writableState"), Value::Object(state) if matches!(rt.object_get(state, "finished"), Value::Boolean(true)));
                                            if matches!(rt.object_get(s, "destroyed"), Value::Boolean(true))
                                                && !readable_done && !writable_done
                                            {
                                                match stream_coded_error(
                                                    rt,
                                                    "ERR_STREAM_PREMATURE_CLOSE",
                                                    "Premature close",
                                                ) {
                                                    RuntimeError::Thrown(value) => value,
                                                    _ => Value::Undefined,
                                                }
                                            } else {
                                                Value::Undefined
                                            }
                                        }
                                    },
                                };
                                let args = if matches!(error, Value::Undefined) { Vec::new() } else { vec![error] };
                                let _ = rt.call_function(callback, Value::Undefined, args);
                                Ok(())
                            },
                        );
                        Ok(Value::Undefined)
                    },
                )
            };
            if web_stream.is_some() {
                if web_stream_add_terminal_observer(rt, s, schedule_terminal) {
                    match rt.object_get(s, "_state") {
                        Value::String(state) if state.as_str() == "closed" => {
                            let _ = rt.call_function(
                                Value::Object(schedule_terminal),
                                Value::Object(s),
                                Vec::new(),
                            );
                        }
                        Value::String(state) if state.as_str() == "errored" => {
                            let _ = rt.call_function(
                                Value::Object(schedule_terminal),
                                Value::Object(s),
                                vec![rt.object_get(s, "_storedError")],
                            );
                        }
                        _ => {}
                    }
                }
            } else {
                let on = rt.object_get(s, "on");
                if rt.is_callable(&on) {

                    let side_opted_out = |rt: &mut Runtime, key: &str| matches!(&options, Value::Object(o) if matches!(rt.object_get(*o, key), Value::Boolean(false)));
                    let wants_readable = !side_opted_out(rt, "readable")
                        && (matches!(rt.object_get(s, "_readableState"), Value::Object(_))
                            || matches!(rt.object_get(s, "readable"), Value::Boolean(_)));
                    let wants_writable = !side_opted_out(rt, "writable")
                        && (matches!(rt.object_get(s, "_writableState"), Value::Object(_))
                            || matches!(rt.object_get(s, "writable"), Value::Boolean(_)));
                    let side_done = move |rt: &mut Runtime, readable: bool| {
                        if readable {
                            matches!(rt.object_get(s, "readableEnded"), Value::Boolean(true))
                                || matches!(rt.object_get(s, "_readableState"), Value::Object(state) if matches!(rt.object_get(state, "endEmitted"), Value::Boolean(true)))
                        } else {
                            matches!(rt.object_get(s, "writableFinished"), Value::Boolean(true))
                                || matches!(rt.object_get(s, "_writableState"), Value::Object(state) if matches!(rt.object_get(state, "finished"), Value::Boolean(true)))
                        }
                    };
                    let readable_done = std::rc::Rc::new(std::cell::Cell::new(!wants_readable));
                    let writable_done = std::rc::Rc::new(std::cell::Cell::new(!wants_writable));
                    for (ev_name, readable_side) in [("end", true), ("finish", false)] {
                        let readable_done = readable_done.clone();
                        let writable_done = writable_done.clone();
                        let side_listener = make_callable_rooted(
                            rt,
                            "finished.cb.side",
                            vec![s, schedule_terminal],
                            move |rt, _args| {
                                if readable_side {
                                    readable_done.set(true);
                                } else {
                                    writable_done.set(true);
                                }
                                let done = (readable_done.get() || side_done(rt, true))
                                    && (writable_done.get() || side_done(rt, false));
                                if done {
                                    rt.call_function(
                                        Value::Object(schedule_terminal),
                                        Value::Object(s),
                                        Vec::new(),
                                    )?;
                                }
                                Ok(Value::Undefined)
                            },
                        );
                        let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            ev_name,
                        )));
                        let _ = rt.call_function(
                            on.clone(),
                            Value::Object(s),
                            vec![ev, Value::Object(side_listener)],
                        );
                    }
                    for ev_name in ["error", "close"] {
                        let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            ev_name.to_string(),
                        )));
                        let listener = Value::Object(schedule_terminal);
                        let _ = rt.call_function(on.clone(), Value::Object(s), vec![ev, listener]);
                    }
                }
            }

            if matches!(rt.object_get(s, "closed"), Value::Boolean(true)) {
                let _ = rt.call_function(
                    Value::Object(schedule_terminal),
                    Value::Object(s),
                    Vec::new(),
                );
            }
            if let Value::Object(options) = options {
                if let Value::Object(signal) = rt.object_get(options, "signal") {
                    let cb_abort = callback.clone();
                    let called_abort = called.clone();
                    let mut callback_roots = Vec::new();
                    if let Value::Object(id) = &callback {
                        callback_roots.push(*id);
                    }
                    let on_abort = make_callable_rooted(
                        rt,
                        "finished.cb.abort",
                        callback_roots,
                        move |rt, _a| {
                            if !called_abort.replace(true) {
                                let error = rusty_js_runtime::intrinsics::make_error_instance(
                                    rt,
                                    "Error",
                                    "The operation was aborted",
                                )
                                .map(|id| {
                                    rt.object_set(
                                        id,
                                        "name".into(),
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from("AbortError"),
                                        )),
                                    );
                                    rt.object_set(
                                        id,
                                        "code".into(),
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from("ABORT_ERR"),
                                        )),
                                    );
                                    Value::Object(id)
                                })
                                .unwrap_or(Value::Undefined);
                                let _ = rt.call_function(
                                    cb_abort.clone(),
                                    Value::Undefined,
                                    vec![error],
                                );
                            }
                            Ok(Value::Undefined)
                        },
                    );
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                        let synchronous =
                            match rt.global_get("__cruft_stream_k_eos_node_synchronous_callback") {
                                Value::Symbol(symbol) => matches!(
                                    rt.object_get_pk(options, &PropertyKey::Symbol(symbol)),
                                    Value::Boolean(true)
                                ),
                                _ => false,
                            };
                        if synchronous {
                            let _ = rt.call_function(
                                Value::Object(on_abort),
                                Value::Undefined,
                                Vec::new(),
                            );
                        } else {
                            rt.enqueue_host_phase_rooted(
                                HostEnqueuePhase::HostCompletionMacrotask,
                                "finished.pre_aborted",
                                vec![on_abort],
                                move |rt| {
                                    let _ = rt.call_function(
                                        Value::Object(on_abort),
                                        Value::Undefined,
                                        Vec::new(),
                                    );
                                    Ok(())
                                },
                            );
                        }
                    } else {
                        let add = rt.object_get(signal, "addEventListener");
                        if rt.is_callable(&add) {
                            let _ = rt.call_function(
                                add,
                                Value::Object(signal),
                                vec![
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from("abort"),
                                    )),
                                    Value::Object(on_abort),
                                ],
                            );
                        }
                    }
                }
            }
        } else if rt.is_callable(&callback) {

            let _ = rt.call_function(callback, Value::Undefined, Vec::new())?;
        }
        let cleanup = make_callable(rt, "finishedCleanup", |_rt, _args| Ok(Value::Undefined));
        Ok(Value::Object(cleanup))
    });

    let static_helpers: &[(&str, Value)] = &[
        ("getDefaultHighWaterMark", Value::Undefined),
        ("setDefaultHighWaterMark", Value::Undefined),
        ("isReadable", Value::Undefined),
        ("isWritable", Value::Undefined),
        ("isDisturbed", Value::Undefined),
        ("isErrored", Value::Undefined),
    ];

    for &(name, _) in static_helpers {
        for ctor_key in &["Readable", "Writable"] {
            if let Value::Object(ctor) = rt.object_get(stream, ctor_key) {
                let nm = name.to_string();
                register_method(rt, ctor, name, move |rt, args| match nm.as_str() {
                    "getDefaultHighWaterMark" => {
                        let object_mode = matches!(args.first(), Some(Value::Boolean(true)));
                        Ok(Value::Number(if object_mode {
                            16.0
                        } else {
                            64.0 * 1024.0
                        }))
                    }
                    "setDefaultHighWaterMark" => Ok(Value::Undefined),
                    "isReadable" | "isWritable" => Ok(Value::Boolean(false)),
                    "isDisturbed" => Ok(Value::Boolean(matches!(
                        args.first(),
                        Some(Value::Object(stream))
                            if matches!(rt.object_get(*stream, "readableDidRead"), Value::Boolean(true))
                    ))),
                    "isErrored" => Ok(Value::Boolean(matches!(
                        args.first(),
                        Some(Value::Object(stream))
                            if !matches!(rt.object_get(*stream, "errored"), Value::Null | Value::Undefined)
                    ))),
                    _ => Ok(Value::Undefined),
                });
            }
        }

        let nm = name.to_string();
        register_method(rt, stream, name, move |rt, args| match nm.as_str() {
            "getDefaultHighWaterMark" => {
                let object_mode = matches!(args.first(), Some(Value::Boolean(true)));
                Ok(Value::Number(if object_mode {
                    16.0
                } else {
                    64.0 * 1024.0
                }))
            }
            "setDefaultHighWaterMark" => Ok(Value::Undefined),
            "isReadable" | "isWritable" => Ok(Value::Boolean(false)),
            "isDisturbed" => Ok(Value::Boolean(matches!(
                args.first(),
                Some(Value::Object(stream))
                    if matches!(rt.object_get(*stream, "readableDidRead"), Value::Boolean(true))
            ))),
            "isErrored" => Ok(Value::Boolean(matches!(
                args.first(),
                Some(Value::Object(stream))
                    if !matches!(rt.object_get(*stream, "errored"), Value::Null | Value::Undefined)
            ))),
            _ => Ok(Value::Undefined),
        });
    }

    if let Value::Object(readable) = rt.object_get(stream, "Readable") {
        if let Value::Object(readable_proto) = rt.object_get(readable, "prototype") {
            register_method(rt, readable_proto, "next", |rt, _args| {
                use rusty_js_runtime::promise::{new_promise, reject_promise};
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(stream_iter_result(rt, Value::Undefined, true)),
                };

                if matches!(
                    rt.object_get(this, "__cruft_stream_destroyed"),
                    Value::Boolean(true)
                ) && !matches!(
                    rt.object_get(this, "__destroy_pending"),
                    Value::Boolean(true)
                ) {
                    let promise = new_promise(rt);
                    let reason = match rt.object_get(this, "errored") {
                        error @ Value::Object(_) => error,
                        _ => Value::Undefined,
                    };
                    reject_promise(rt, promise, reason);
                    return Ok(Value::Object(promise));
                }
                if let Value::Object(iter_id) = rt.object_get(this, "__async_iter") {
                    let next = rt.object_get(iter_id, "next");
                    if !rt.is_callable(&next) {
                        return Ok(stream_iter_result(rt, Value::Undefined, true));
                    }

                    return rt.call_function(next, Value::Object(iter_id), Vec::new());
                }
                let buf = match rt.object_get(this, "__rbuf") {
                    Value::Object(b) => b,
                    _ => return Ok(stream_iter_result(rt, Value::Undefined, true)),
                };
                let len = rt.array_length(buf);
                let idx = match rt.object_get(this, "__riter_index") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                    _ => 0,
                };
                if idx >= len {
                    return Ok(stream_iter_result(rt, Value::Undefined, true));
                }
                let value = rt.object_get(buf, &idx.to_string());
                readable_from_set_index(rt, this, idx + 1);
                Ok(stream_iter_result(rt, value, false))
            });

            install_async_iterator(rt, readable_proto);

            register_method(rt, readable_proto, "wrap", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Undefined),
                };
                let legacy = match args.first() {
                    Some(Value::Object(id)) => *id,
                    _ => return Ok(rt.current_this()),
                };
                rt.object_set(legacy, "__wrap_dest__".into(), Value::Object(this));
                let on = rt.object_get(legacy, "on");
                if rt.is_callable(&on) {
                    let on_data = make_callable(rt, "", |rt, args| {
                        if let Value::Object(t) = rt.current_this() {
                            if let Value::Object(dest) = rt.object_get(t, "__wrap_dest__") {
                                let push = rt.object_get(dest, "push");
                                let chunk = args.first().cloned().unwrap_or(Value::Undefined);
                                let _ = rt.call_function(push, Value::Object(dest), vec![chunk]);
                            }
                        }
                        Ok(Value::Undefined)
                    });
                    let on_end = make_callable(rt, "", |rt, _args| {
                        if let Value::Object(t) = rt.current_this() {
                            if let Value::Object(dest) = rt.object_get(t, "__wrap_dest__") {
                                let push = rt.object_get(dest, "push");
                                let _ =
                                    rt.call_function(push, Value::Object(dest), vec![Value::Null]);
                            }
                        }
                        Ok(Value::Undefined)
                    });
                    let on_error = make_callable(rt, "", |rt, args| {
                        if let Value::Object(t) = rt.current_this() {
                            if let Value::Object(dest) = rt.object_get(t, "__wrap_dest__") {
                                let emit = rt.object_get(dest, "emit");
                                let e = args.first().cloned().unwrap_or(Value::Undefined);
                                let s = Value::String(Rc::new(
                                    rusty_js_runtime::value::JsString::from("error".to_string()),
                                ));
                                let _ = rt.call_function(emit, Value::Object(dest), vec![s, e]);
                            }
                        }
                        Ok(Value::Undefined)
                    });
                    let s = |v: &str| {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            v.to_string(),
                        )))
                    };
                    let _ = rt.call_function(
                        on.clone(),
                        Value::Object(legacy),
                        vec![s("data"), Value::Object(on_data)],
                    );
                    let _ = rt.call_function(
                        on.clone(),
                        Value::Object(legacy),
                        vec![s("end"), Value::Object(on_end)],
                    );
                    let _ = rt.call_function(
                        on,
                        Value::Object(legacy),
                        vec![s("error"), Value::Object(on_error)],
                    );
                }
                Ok(Value::Object(this))
            });
        }
        register_method(rt, readable, "from", move |rt, args| {
            let source = args.first().cloned().unwrap_or(Value::Undefined);
            let readable_proto = match rt.object_get(readable, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            };
            let is_string_source = matches!(source, Value::String(_));
            let result = make_readable_from(rt, source, readable_proto)?;

            if let Value::Object(sid) = &result {
                let opts = args.get(1).and_then(|o| match o {
                    Value::Object(oid) => Some(*oid),
                    _ => None,
                });
                let object_mode = opts
                    .map(|oid| match rt.object_get(oid, "objectMode") {
                        Value::Boolean(b) => b,
                        _ => true,
                    })
                    .unwrap_or(true);
                let default_hwm = if is_string_source { 16.0 } else { 1.0 };
                let hwm = opts
                    .and_then(|oid| match rt.object_get(oid, "highWaterMark") {
                        Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n),
                        _ => None,
                    })
                    .unwrap_or(default_hwm);
                rt.object_set(
                    *sid,
                    "readableObjectMode".into(),
                    Value::Boolean(object_mode),
                );
                rt.object_set(*sid, "readableHighWaterMark".into(), Value::Number(hwm));
            }
            Ok(result)
        });

        register_method(rt, readable, "toWeb", |rt, args| {
            let src = match args.first() {
                Some(Value::Object(id)) => *id,
                _ => return Ok(Value::Undefined),
            };
            let byte_mode = match args.get(1) {
                Some(Value::Object(options)) => match rt.object_get(*options, "type") {
                    Value::Undefined => false,
                    Value::String(kind) if kind.as_str() == "bytes" => true,
                    _ => {
                        return Err(stream_coded_error(
                            rt,
                            "ERR_INVALID_ARG_VALUE",
                            "The \"options.type\" property must be \"bytes\"",
                        ));
                    }
                },
                Some(Value::Undefined) | None => false,
                _ => {
                    return Err(stream_coded_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options\" argument must be of type object",
                    ));
                }
            };
            let source = new_object(rt);
            rt.object_set(source, "__toweb_src__".into(), Value::Object(src));

            if byte_mode {
                rt.object_set(
                    source,
                    "type".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("bytes"))),
                );
            }
            register_method(rt, source, "start", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(t) => t,
                    _ => return Ok(Value::Undefined),
                };
                let src = match rt.object_get(this, "__toweb_src__") {
                    Value::Object(s) => s,
                    _ => return Ok(Value::Undefined),
                };
                let ctrl = args.first().cloned().unwrap_or(Value::Undefined);
                let controllers = match rt.object_get(src, "__toweb_ctrls__") {
                    Value::Object(controllers) => controllers,
                    _ => {
                        let controllers = rt.alloc_object(RtObject::new_array());
                        rt.object_set(controllers, "length".into(), Value::Number(0.0));
                        rt.object_set(src, "__toweb_ctrls__".into(), Value::Object(controllers));
                        controllers
                    }
                };
                let controller_index = rt.array_length(controllers);
                rt.object_set(controllers, controller_index.to_string(), ctrl);
                rt.object_set(
                    controllers,
                    "length".into(),
                    Value::Number((controller_index + 1) as f64),
                );
                if matches!(
                    rt.object_get(src, "__toweb_listeners_installed"),
                    Value::Boolean(true)
                ) {
                    return Ok(Value::Undefined);
                }
                rt.object_set(
                    src,
                    "__toweb_listeners_installed".into(),
                    Value::Boolean(true),
                );
                let on = rt.object_get(src, "on");
                if !rt.is_callable(&on) {
                    return Ok(Value::Undefined);
                }
                let on_data = make_callable(rt, "", |rt, args| {
                    if let Value::Object(t) = rt.current_this() {
                        if let Value::Object(controllers) = rt.object_get(t, "__toweb_ctrls__") {
                            let mut chunk = args.first().cloned().unwrap_or(Value::Undefined);

                            if !readable_object_mode(rt, t) {
                                if let Value::Object(_) = chunk {
                                    let u8 = rt.global_get("Uint8Array");
                                    if let Ok(v) = rt.construct(u8, vec![chunk.clone()]) {
                                        chunk = v;
                                    }
                                }
                            }
                            for index in 0..rt.array_length(controllers) {
                                let Value::Object(controller) =
                                    rt.object_get(controllers, &index.to_string())
                                else {
                                    continue;
                                };
                                let enqueue = rt.object_get(controller, "enqueue");
                                let _ = rt.call_function(
                                    enqueue,
                                    Value::Object(controller),
                                    vec![chunk.clone()],
                                );
                            }
                        }
                    }
                    Ok(Value::Undefined)
                });
                let on_end = make_callable(rt, "", |rt, _args| {
                    if let Value::Object(t) = rt.current_this() {
                        if let Value::Object(controllers) = rt.object_get(t, "__toweb_ctrls__") {
                            for index in 0..rt.array_length(controllers) {
                                let Value::Object(controller) =
                                    rt.object_get(controllers, &index.to_string())
                                else {
                                    continue;
                                };
                                let close = rt.object_get(controller, "close");
                                let _ =
                                    rt.call_function(close, Value::Object(controller), Vec::new());
                            }
                        }
                    }
                    Ok(Value::Undefined)
                });
                let on_error = make_callable(rt, "", |rt, args| {
                    if let Value::Object(t) = rt.current_this() {
                        if let Value::Object(controllers) = rt.object_get(t, "__toweb_ctrls__") {
                            let e = args.first().cloned().unwrap_or(Value::Undefined);
                            for index in 0..rt.array_length(controllers) {
                                let Value::Object(controller) =
                                    rt.object_get(controllers, &index.to_string())
                                else {
                                    continue;
                                };
                                let errf = rt.object_get(controller, "error");
                                let _ = rt.call_function(
                                    errf,
                                    Value::Object(controller),
                                    vec![e.clone()],
                                );
                            }
                        }
                    }
                    Ok(Value::Undefined)
                });
                let on_close = make_callable(rt, "", |rt, _args| {
                    if let Value::Object(t) = rt.current_this() {
                        if let Value::Object(controllers) = rt.object_get(t, "__toweb_ctrls__") {
                            let error = match rt.object_get(t, "errored") {
                                error @ Value::Object(_) => error,
                                _ => match crate::node_stubs::node_code_error(
                                    rt,
                                    "Error",
                                    "ABORT_ERR",
                                    "The operation was aborted",
                                ) {
                                    RuntimeError::Thrown(error) => error,
                                    _ => Value::Undefined,
                                },
                            };
                            for index in 0..rt.array_length(controllers) {
                                let Value::Object(controller) =
                                    rt.object_get(controllers, &index.to_string())
                                else {
                                    continue;
                                };
                                let errf = rt.object_get(controller, "error");
                                let _ = rt.call_function(
                                    errf,
                                    Value::Object(controller),
                                    vec![error.clone()],
                                );
                            }
                        }
                    }
                    Ok(Value::Undefined)
                });
                let s = |v: &str| {
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        v.to_string(),
                    )))
                };
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(src),
                    vec![s("data"), Value::Object(on_data)],
                );
                let _ = rt.call_function(
                    on.clone(),
                    Value::Object(src),
                    vec![s("end"), Value::Object(on_end)],
                );
                let _ = rt.call_function(
                    on,
                    Value::Object(src),
                    vec![s("error"), Value::Object(on_error)],
                );
                let on = rt.object_get(src, "on");
                let _ = rt.call_function(
                    on,
                    Value::Object(src),
                    vec![s("close"), Value::Object(on_close)],
                );

                if matches!(rt.object_get(src, "destroyed"), Value::Boolean(true)) {
                    let readable_done =
                        matches!(rt.object_get(src, "readableEnded"), Value::Boolean(true))
                            || matches!(rt.object_get(src, "_readableState"), Value::Object(state)
                            if matches!(rt.object_get(state, "ended"), Value::Boolean(true)));
                    let error = match rt.object_get(src, "errored") {
                        error @ Value::Object(_) => error,

                        _ if !readable_done
                            && !matches!(
                                rt.object_get(src, "__cruft_duplex_web_pair"),
                                Value::Boolean(true)
                            ) =>
                        {
                            match crate::node_stubs::node_code_error(
                                rt,
                                "Error",
                                "ABORT_ERR",
                                "The operation was aborted",
                            ) {
                                RuntimeError::Thrown(error) => error,
                                _ => Value::Undefined,
                            }
                        }
                        _ => Value::Undefined,
                    };
                    for index in 0..rt.array_length(controllers) {
                        let Value::Object(controller) =
                            rt.object_get(controllers, &index.to_string())
                        else {
                            continue;
                        };
                        let method = if matches!(error, Value::Object(_)) {
                            "error"
                        } else {
                            "close"
                        };
                        let callback = rt.object_get(controller, method);
                        let args = if matches!(error, Value::Object(_)) {
                            vec![error.clone()]
                        } else {
                            Vec::new()
                        };
                        let _ = rt.call_function(callback, Value::Object(controller), args);
                    }
                } else if matches!(rt.object_get(src, "readable"), Value::Boolean(false))
                    || matches!(rt.object_get(src, "readableEnded"), Value::Boolean(true))
                {
                    for index in 0..rt.array_length(controllers) {
                        let Value::Object(controller) =
                            rt.object_get(controllers, &index.to_string())
                        else {
                            continue;
                        };
                        let close = rt.object_get(controller, "close");
                        let _ = rt.call_function(close, Value::Object(controller), Vec::new());
                    }
                }
                Ok(Value::Undefined)
            });
            register_method(rt, source, "cancel", |rt, args| {
                let this = match rt.current_this() {
                    Value::Object(this) => this,
                    _ => return Ok(Value::Undefined),
                };
                let src = match rt.object_get(this, "__toweb_src__") {
                    Value::Object(src) => src,
                    _ => return Ok(Value::Undefined),
                };
                let reason = args
                    .first()
                    .cloned()
                    .filter(|reason| !matches!(reason, Value::Undefined))
                    .unwrap_or_else(|| {
                        match crate::node_stubs::node_code_error(
                            rt,
                            "Error",
                            "ABORT_ERR",
                            "The operation was aborted",
                        ) {
                            RuntimeError::Thrown(error) => error,
                            _ => Value::Undefined,
                        }
                    });
                let destroy = rt.object_get(src, "destroy");
                if rt.is_callable(&destroy) {
                    let _ = rt.call_function(destroy, Value::Object(src), vec![reason]);
                }
                Ok(Value::Undefined)
            });
            rt.materialize_lazy_global("ReadableStream");
            let rs_ctor = rt.global_get("ReadableStream");
            rt.construct(rs_ctor, vec![Value::Object(source)])
        });

        register_method(rt, readable, "fromWeb", move |rt, args| {
            let source = args.first().cloned().unwrap_or(Value::Undefined);
            let readable_proto = match rt.object_get(readable, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            };
            let result = make_readable_from(rt, source, readable_proto)?;
            if let Value::Object(stream_id) = result {
                if let Value::Object(iter) = rt.object_get(stream_id, "__async_iter") {
                    rt.object_set(stream_id, "__from_web_iter".into(), Value::Object(iter));
                }
                rt.object_set(stream_id, "__coerce_buffer".into(), Value::Boolean(true));

                if let Value::Object(rs) = rt.object_get(stream_id, "_readableState") {
                    rt.object_set(rs, "objectMode".into(), Value::Boolean(false));
                }

                rt.object_set(stream_id, "__flowing".into(), Value::Boolean(true));
                rt.object_set(stream_id, "readableFlowing".into(), Value::Boolean(true));
                rt.object_set(
                    stream_id,
                    "__async_pump_started".into(),
                    Value::Boolean(true),
                );
                async_iter_flow_pump(rt, stream_id);
            }
            Ok(result)
        });
    }

    for name in [
        "Readable",
        "Writable",
        "Transform",
        "Duplex",
        "PassThrough",
        "Stream",
    ] {
        if let Value::Object(ctor) = rt.object_get(stream, name) {
            if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                install_stream_async_dispose(rt, proto);
            }
        }
    }

    let readable_compat = new_object(rt);
    for key in &[
        "Duplex",
        "PassThrough",
        "Readable",
        "Stream",
        "Transform",
        "Writable",
        "default",
        "finished",
        "isDisturbed",
        "isErrored",
        "isReadable",
        "pipeline",
    ] {
        let v = rt.object_get(stream, key);
        if !matches!(v, Value::Undefined) {
            rt.object_set(readable_compat, (*key).to_string(), v);
        }
    }
    for key in &[
        "ReadableState",
        "_fromList",
        "_isUint8Array",
        "_uint8ArrayToBuffer",
        "addAbortSignal",
        "compose",
        "destroy",
        "from",
        "fromWeb",
        "toWeb",
        "wrap",
    ] {
        register_method(rt, readable_compat, key, |_rt, _args| Ok(Value::Undefined));
    }
    rt.object_set(readable_compat, "length".into(), Value::Number(0.0));
    rt.object_set(
        readable_compat,
        "name".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            "Stream".to_string(),
        ))),
    );
    let readable_proto = new_object(rt);
    rt.object_set(
        readable_compat,
        "prototype".into(),
        Value::Object(readable_proto),
    );
    rt.define_global_property("__readable_stream_compat", Value::Object(readable_compat));

    match rt.object_get(stream, "Stream") {
        Value::Object(stream_ctor) => {
            for k in rt.ordinary_own_enumerable_string_keys(stream) {
                if matches!(
                    k.as_str(),
                    "Stream" | "prototype" | "name" | "length" | "constructor"
                ) {
                    continue;
                }
                let v = rt.object_get(stream, &k);
                rt.object_set(stream_ctor, k, v);
            }

            rt.object_set(stream_ctor, "Stream".into(), Value::Object(stream_ctor));
            rt.define_global_property("stream", Value::Object(stream_ctor));
        }
        _ => rt.define_global_property("stream", Value::Object(stream)),
    }

    install_stream_consumers(rt);
    install_stream_promises(rt);
    install_stream_web(rt);
    install_stream_iter(rt);

    if let Value::Object(se) = rt.global_get("stream") {
        for f in [
            "_isArrayBufferView",
            "_isUint8Array",
            "_uint8ArrayToBuffer",
            "isDestroyed",
        ] {
            register_method(rt, se, f, |_rt, _a| Ok(Value::Undefined));
        }
        register_method(rt, se, "destroy", |rt, args| {
            let Some(Value::Object(stream)) = args.first() else {
                return Ok(Value::Undefined);
            };
            let error = match args.get(1).cloned() {
                Some(value) if !matches!(value, Value::Undefined | Value::Null) => value,
                _ => rusty_js_runtime::intrinsics::make_error_instance(
                    rt,
                    "Error",
                    "The operation was aborted",
                )
                .map(|id| {
                    rt.object_set(
                        id,
                        "name".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            "AbortError",
                        ))),
                    );
                    rt.object_set(
                        id,
                        "code".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            "ABORT_ERR",
                        ))),
                    );
                    Value::Object(id)
                })
                .unwrap_or(Value::Undefined),
            };
            let destroy = rt.object_get(*stream, "destroy");
            if rt.is_callable(&destroy) {
                return rt.call_function(destroy, Value::Object(*stream), vec![error]);
            }
            Ok(Value::Undefined)
        });
        register_method(rt, se, "duplexPair", |rt, _args| {
            let (left, right) = make_duplex_pair(rt);
            let pair = rt.alloc_object(RtObject::new_array());
            rt.object_set(pair, "0".into(), Value::Object(left));
            rt.object_set(pair, "1".into(), Value::Object(right));
            rt.object_set(pair, "length".into(), Value::Number(2.0));
            Ok(Value::Object(pair))
        });

        register_method(rt, se, "addAbortSignal", |rt, args| {
            let signal = args.first().cloned().unwrap_or(Value::Undefined);
            let stream = args.get(1).cloned().unwrap_or(Value::Undefined);
            let Value::Object(sig_id) = signal else {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"signal\" argument must be an instance of AbortSignal",
                ));
            };
            let Value::Object(stream_id) = stream else {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"stream\" argument must be an instance of Stream",
                ));
            };
            if !rt.is_callable(&rt.object_get(sig_id, "addEventListener")) {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"signal\" argument must be an instance of AbortSignal",
                ));
            }
            let web_stream = web_stream_kind(rt, stream_id);
            if web_stream.is_none() && !rt.is_callable(&rt.object_get(stream_id, "destroy")) {
                return Err(stream_coded_error(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"stream\" argument must be an instance of Stream",
                ));
            }
            let on_abort = make_callable_rooted(
                rt,
                "addAbortSignal.onAbort",
                vec![stream_id],
                move |rt, _a| {
                    let s = |x: &str| {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            x.to_string(),
                        )))
                    };
                    let err = match rt
                        .construct(rt.global_get("Error"), vec![s("The operation was aborted")])
                    {
                        Ok(Value::Object(id)) => {
                            rt.object_set(id, "name".into(), s("AbortError"));
                            rt.object_set(id, "code".into(), s("ABORT_ERR"));
                            Value::Object(id)
                        }
                        _ => Value::Undefined,
                    };
                    if let Some(readable) = web_stream {
                        let controller = rt.object_get(stream_id, "_controller");
                        let method = match controller {
                            Value::Object(id) if readable => rt.object_get(id, "error"),
                            Value::Object(id) => rt.object_get(id, "__cruft_abort"),
                            _ => Value::Undefined,
                        };
                        if let Value::Object(controller) = controller {
                            if rt.is_callable(&method) {
                                let _ =
                                    rt.call_function(method, Value::Object(controller), vec![err]);
                            }
                        }
                    } else {
                        let destroy = rt.object_get(stream_id, "destroy");
                        if rt.is_callable(&destroy) {
                            let _ = rt.call_function(destroy, Value::Object(stream_id), vec![err]);
                        }
                    }
                    Ok(Value::Undefined)
                },
            );
            if matches!(rt.object_get(sig_id, "aborted"), Value::Boolean(true)) {

                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "addAbortSignal.preAborted",
                    vec![on_abort, stream_id],
                    move |rt| {
                        let _ =
                            rt.call_function(Value::Object(on_abort), Value::Undefined, Vec::new());
                        Ok(())
                    },
                );
            } else {
                let add = rt.object_get(sig_id, "addEventListener");
                if rt.is_callable(&add) {
                    let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        "abort".to_string(),
                    )));
                    let _ = rt.call_function(
                        add,
                        Value::Object(sig_id),
                        vec![ev, Value::Object(on_abort)],
                    );
                }
            }
            Ok(Value::Object(stream_id))
        });

        register_method(rt, se, "compose", |rt, args| {
            let streams: Vec<Value> = args
                .iter()
                .filter(|v| matches!(v, Value::Object(_)))
                .cloned()
                .collect();
            if streams.is_empty() {
                return Err(RuntimeError::TypeError(
                    "The \"streams\" argument must be specified".into(),
                ));
            }
            for i in 0..streams.len().saturating_sub(1) {
                if let Value::Object(a) = &streams[i] {
                    let pipe = rt.object_get(*a, "pipe");
                    if rt.is_callable(&pipe) {
                        let _ = rt.call_function(
                            pipe,
                            streams[i].clone(),
                            vec![streams[i + 1].clone()],
                        );
                    }
                }
            }
            let first = streams[0].clone();
            let last = streams[streams.len() - 1].clone();
            let duplex_proto = match rt.global_get("stream") {
                Value::Object(s) => match rt.object_get(s, "Duplex") {
                    Value::Object(d) => match rt.object_get(d, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            let composed =
                make_stream_instance(rt, None, None, "Duplex", duplex_proto, None, false, None);

            let writable_object_mode = match &first {
                Value::Object(id) => match rt.object_get(*id, "_writableState") {
                    Value::Object(state) => {
                        matches!(rt.object_get(state, "objectMode"), Value::Boolean(true))
                    }
                    _ => false,
                },
                _ => false,
            };
            let writable_enabled = match &first {
                Value::Object(id) => matches!(rt.object_get(*id, "writable"), Value::Boolean(true)),
                _ => false,
            };
            let readable_object_mode = match &last {
                Value::Object(id) => match rt.object_get(*id, "_readableState") {
                    Value::Object(state) => {
                        matches!(rt.object_get(state, "objectMode"), Value::Boolean(true))
                    }
                    _ => false,
                },
                _ => false,
            };
            rt.object_set(
                composed,
                "writableObjectMode".into(),
                Value::Boolean(writable_object_mode),
            );
            rt.object_set(
                composed,
                "readableObjectMode".into(),
                Value::Boolean(readable_object_mode),
            );
            if let Value::Object(state) = rt.object_get(composed, "_writableState") {
                rt.object_set(
                    state,
                    "objectMode".into(),
                    Value::Boolean(writable_object_mode),
                );
                if !writable_enabled {
                    rt.object_set(state, "ended".into(), Value::Boolean(true));
                }
            }
            rt.object_set(
                composed,
                "writable".into(),
                Value::Boolean(writable_enabled),
            );
            if !writable_enabled {
                rt.object_set(composed, "writableEnded".into(), Value::Boolean(true));
            }
            if let Value::Object(state) = rt.object_get(composed, "_readableState") {
                rt.object_set(
                    state,
                    "objectMode".into(),
                    Value::Boolean(readable_object_mode),
                );
            }

            let inherited_destroy = rt.object_get(composed, "destroy");
            let mut destroy_roots: Vec<_> = streams
                .iter()
                .filter_map(|value| match value {
                    Value::Object(id) => Some(*id),
                    _ => None,
                })
                .collect();
            destroy_roots.push(composed);
            if let Value::Object(id) = &inherited_destroy {
                destroy_roots.push(*id);
            }
            let owned_streams = streams.clone();
            let composed_destroy =
                make_callable_rooted(rt, "compose.destroy", destroy_roots, move |rt, values| {
                    for stage in &owned_streams {
                        if let Value::Object(id) = stage {
                            let destroy = rt.object_get(*id, "destroy");
                            if rt.is_callable(&destroy) {
                                let _ =
                                    rt.call_function(destroy, Value::Object(*id), values.to_vec());
                            }
                        }
                    }
                    if rt.is_callable(&inherited_destroy) {
                        return rt.call_function(
                            inherited_destroy.clone(),
                            Value::Object(composed),
                            values.to_vec(),
                        );
                    }
                    Ok(Value::Object(composed))
                });
            rt.object_set(composed, "destroy".into(), Value::Object(composed_destroy));

            let first_w = first.clone();
            let write_roots = [first_w.clone(), Value::Object(composed)]
                .into_iter()
                .filter_map(|value| match value {
                    Value::Object(id) => Some(id),
                    _ => None,
                })
                .collect();
            let composed_write =
                make_callable_rooted(rt, "compose.write", write_roots, move |rt, a| {
                    let w = match &first_w {
                        Value::Object(id) => rt.object_get(*id, "write"),
                        _ => Value::Undefined,
                    };
                    rt.call_function(w, first_w.clone(), a.to_vec())
                });
            rt.object_set(composed, "write".into(), Value::Object(composed_write));
            let first_e = first.clone();
            let end_roots = [first_e.clone(), Value::Object(composed)]
                .into_iter()
                .filter_map(|value| match value {
                    Value::Object(id) => Some(id),
                    _ => None,
                })
                .collect();
            let composed_end = make_callable_rooted(rt, "compose.end", end_roots, move |rt, a| {
                let e = match &first_e {
                    Value::Object(id) => rt.object_get(*id, "end"),
                    _ => Value::Undefined,
                };
                let _ = rt.call_function(e, first_e.clone(), a.to_vec());
                Ok(rt.current_this())
            });
            rt.object_set(composed, "end".into(), Value::Object(composed_end));

            if let Value::Object(last_id) = &last {
                let on = rt.object_get(*last_id, "on");
                if rt.is_callable(&on) {
                    let on_data = make_callable_rooted(
                        rt,
                        "compose.data",
                        vec![composed, *last_id],
                        move |rt, a| {
                            let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                            let push = rt.object_get(composed, "push");
                            if rt.is_callable(&push) {
                                let _ =
                                    rt.call_function(push, Value::Object(composed), vec![chunk]);
                            }
                            Ok(Value::Undefined)
                        },
                    );
                    let on_end = make_callable_rooted(
                        rt,
                        "compose.end",
                        vec![composed, *last_id],
                        move |rt, _a| {
                            let push = rt.object_get(composed, "push");
                            if rt.is_callable(&push) {
                                let _ = rt.call_function(
                                    push,
                                    Value::Object(composed),
                                    vec![Value::Null],
                                );
                            }
                            Ok(Value::Undefined)
                        },
                    );
                    let on_err = make_callable_rooted(
                        rt,
                        "compose.err",
                        vec![composed, *last_id],
                        move |rt, a| {
                            let err = a.first().cloned().unwrap_or(Value::Undefined);
                            stream_emit(rt, composed, "error", vec![err]);
                            Ok(Value::Undefined)
                        },
                    );
                    for (ev, cb) in [("data", on_data), ("end", on_end), ("error", on_err)] {
                        let evv = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            ev.to_string(),
                        )));
                        let _ = rt.call_function(
                            on.clone(),
                            last.clone(),
                            vec![evv, Value::Object(cb)],
                        );
                    }
                }
            }
            Ok(Value::Object(composed))
        });

        register_method_internal(rt, se, "__cruftComposeTerminal", |rt, args| {
            let source = match args.first().cloned() {
                Some(Value::Object(id)) => Some(id),
                _ => None,
            };
            let terminal = match args.get(1).cloned() {
                Some(Value::Object(id)) => id,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "The compose terminal must be a promise".into(),
                    ));
                }
            };
            let duplex_proto = match rt.global_get("stream") {
                Value::Object(s) => match rt.object_get(s, "Duplex") {
                    Value::Object(d) => match rt.object_get(d, "prototype") {
                        Value::Object(p) => Some(p),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            let composed =
                make_stream_instance(rt, None, None, "Duplex", duplex_proto, None, false, None);

            rt.object_set(composed, "readable".into(), Value::Boolean(false));
            let source_is_writable = source
                .is_some_and(|id| matches!(rt.object_get(id, "writable"), Value::Boolean(true)));
            if !source_is_writable {
                rt.object_set(composed, "writable".into(), Value::Boolean(false));
                rt.object_set(composed, "writableEnded".into(), Value::Boolean(true));
                if let Value::Object(state) = rt.object_get(composed, "_writableState") {
                    rt.object_set(state, "ended".into(), Value::Boolean(true));
                }
            }

            let forward_write = make_callable_rooted(
                rt,
                "compose.terminal.write",
                source
                    .into_iter()
                    .chain(std::iter::once(composed))
                    .collect(),
                move |rt, values| {
                    if let Some(source) = source {
                        let write = rt.object_get(source, "write");
                        if rt.is_callable(&write) {
                            return rt.call_function(write, Value::Object(source), values.to_vec());
                        }
                    }
                    Ok(Value::Boolean(false))
                },
            );
            rt.object_set(composed, "write".into(), Value::Object(forward_write));
            let forward_end = make_callable_rooted(
                rt,
                "compose.terminal.end",
                source
                    .into_iter()
                    .chain(std::iter::once(composed))
                    .collect(),
                move |rt, values| {
                    if let Some(source) = source {
                        let end = rt.object_get(source, "end");
                        if rt.is_callable(&end) {
                            let _ = rt.call_function(end, Value::Object(source), values.to_vec());
                        }
                    }
                    Ok(Value::Object(composed))
                },
            );
            rt.object_set(composed, "end".into(), Value::Object(forward_end));

            static COMPOSE_TERMINAL_SEQ: AtomicU64 = AtomicU64::new(0);
            let root_key = format!(
                "stream.compose.terminal.{}",
                COMPOSE_TERMINAL_SEQ.fetch_add(1, Ordering::Relaxed)
            );
            rt.retain_host_roots(
                root_key.clone(),
                source
                    .into_iter()
                    .map(Value::Object)
                    .chain(std::iter::once(Value::Object(terminal)))
                    .chain(std::iter::once(Value::Object(composed)))
                    .collect(),
            );
            let fulfilled_key = root_key.clone();
            let on_fulfilled = make_callable_rooted(
                rt,
                "compose.terminal.fulfilled",
                source
                    .into_iter()
                    .chain(std::iter::once(composed))
                    .collect(),
                move |rt, _values| {
                    rt.object_set(composed, "writable".into(), Value::Boolean(false));
                    rt.object_set(composed, "writableEnded".into(), Value::Boolean(true));
                    if let Value::Object(state) = rt.object_get(composed, "_writableState") {
                        rt.object_set(state, "ended".into(), Value::Boolean(true));
                        rt.object_set(state, "finished".into(), Value::Boolean(true));
                    }
                    stream_emit(rt, composed, "finish", Vec::new());
                    stream_emit(rt, composed, "close", Vec::new());
                    rt.release_host_roots(&fulfilled_key);
                    Ok(Value::Undefined)
                },
            );
            let rejected_key = root_key.clone();
            let on_rejected = make_callable_rooted(
                rt,
                "compose.terminal.rejected",
                source
                    .into_iter()
                    .chain(std::iter::once(composed))
                    .collect(),
                move |rt, values| {
                    let error = values.first().cloned().unwrap_or(Value::Undefined);
                    rt.object_set(composed, "writable".into(), Value::Boolean(false));
                    rt.object_set(composed, "writableEnded".into(), Value::Boolean(true));
                    stream_emit(rt, composed, "error", vec![error]);
                    stream_emit(rt, composed, "close", Vec::new());
                    rt.release_host_roots(&rejected_key);
                    Ok(Value::Undefined)
                },
            );
            let then = rt.object_get(terminal, "then");
            if !rt.is_callable(&then) {
                rt.release_host_roots(&root_key);
                return Err(RuntimeError::TypeError(
                    "The compose terminal must be a promise".into(),
                ));
            }
            let _roots = rt.push_temporary_value_roots(&[
                Value::Object(terminal),
                Value::Object(on_fulfilled),
                Value::Object(on_rejected),
            ]);
            let _ = rt.call_function(
                then,
                Value::Object(terminal),
                vec![Value::Object(on_fulfilled), Value::Object(on_rejected)],
            );
            Ok(Value::Object(composed))
        });
        if let Value::Object(sp) = rt.global_get("stream_promises") {
            rt.object_set(se, "promises".into(), Value::Object(sp));
        }
    }
}

pub fn wire_event_emitter_alias(rt: &mut Runtime) {
    if let (Value::Object(se), Value::Object(ee)) = (
        rt.global_get("stream"),
        crate::events::canonical_namespace(rt),
    ) {
        rt.obj_mut(se)
            .set_own_internal("EventEmitter".into(), Value::Object(ee));
        let _ = ee;

        let user_ee_proto = match crate::events::node_namespace(rt) {
            Value::Object(e) => match rt.object_get(e, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        if let (Value::Object(stream_ctor), Some(ee_proto)) =
            (rt.object_get(se, "Stream"), user_ee_proto)
        {
            if let Value::Object(stream_proto) = rt.object_get(stream_ctor, "prototype") {
                if !matches!(rt.obj(stream_proto).proto, Some(p) if p == ee_proto) {
                    rt.set_object_prototype_internal(stream_proto, Some(ee_proto));
                }
            }
        }
    }
}

fn install_stream_web(rt: &mut Runtime) {
    rt.materialize_lazy_global("ReadableStream");
    rt.materialize_lazy_global("CompressionStream");
    let web = new_object(rt);
    const CLASSES: &[&str] = &[
        "ReadableStream",
        "WritableStream",
        "TransformStream",
        "ByteLengthQueuingStrategy",
        "CountQueuingStrategy",
        "ReadableStreamDefaultController",
        "ReadableStreamDefaultReader",
        "ReadableStreamBYOBReader",
        "ReadableStreamBYOBRequest",
        "ReadableByteStreamController",
        "WritableStreamDefaultController",
        "WritableStreamDefaultWriter",
        "TransformStreamDefaultController",
        "TextEncoderStream",
        "TextDecoderStream",
        "CompressionStream",
        "DecompressionStream",
    ];
    for name in CLASSES {
        let g = rt.global_get(name);
        if !matches!(g, Value::Undefined) {
            rt.object_set(web, (*name).to_string(), g);
        }
    }
    rt.define_global_property("stream_web", Value::Object(web));
}

fn pipeline_is_stream(rt: &mut Runtime, v: &Value) -> bool {
    if let Value::Object(o) = v {
        rt.is_callable(&rt.object_get(*o, "on")) || rt.is_callable(&rt.object_get(*o, "pipe"))
    } else {
        false
    }
}

fn pipeline_drain_async_iter(
    rt: &mut Runtime,
    promise: rusty_js_runtime::ObjectRef,
    iter: rusty_js_runtime::ObjectRef,
) {
    let next = rt.object_get(iter, "next");
    if !rt.is_callable(&next) {
        rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        return;
    }
    let step = match rt.call_function(next, Value::Object(iter), Vec::new()) {
        Ok(v) => v,
        Err(e) => {
            let ev = match e {
                RuntimeError::Thrown(v) => v,
                _ => Value::Undefined,
            };
            rusty_js_runtime::promise::reject_promise(rt, promise, ev);
            return;
        }
    };
    let then = match &step {
        Value::Object(pid) => rt.object_get(*pid, "then"),
        _ => Value::Undefined,
    };
    if !rt.is_callable(&then) {

        rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        return;
    }
    let on_ful = make_callable_rooted(rt, "pipeline.drain", vec![promise, iter], move |rt, a| {
        let result = a.first().cloned().unwrap_or(Value::Undefined);
        let done = match &result {
            Value::Object(rid) => matches!(rt.object_get(*rid, "done"), Value::Boolean(true)),
            _ => true,
        };
        if done {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        } else {
            pipeline_drain_async_iter(rt, promise, iter);
        }
        Ok(Value::Undefined)
    });
    let on_rej = make_callable_rooted(rt, "pipeline.drain.err", vec![promise], move |rt, a| {
        rusty_js_runtime::promise::reject_promise(
            rt,
            promise,
            a.first().cloned().unwrap_or(Value::Undefined),
        );
        Ok(Value::Undefined)
    });
    let _ = rt.call_function(
        then,
        step,
        vec![Value::Object(on_ful), Value::Object(on_rej)],
    );
}

fn pipeline_pump_iter_to_stream(
    rt: &mut Runtime,
    promise: rusty_js_runtime::ObjectRef,
    iter: rusty_js_runtime::ObjectRef,
    target: rusty_js_runtime::ObjectRef,
) {
    let next = rt.object_get(iter, "next");
    if !rt.is_callable(&next) {
        return;
    }
    let step = match rt.call_function(next, Value::Object(iter), Vec::new()) {
        Ok(v) => v,
        Err(e) => {
            let ev = match e {
                RuntimeError::Thrown(v) => v,
                _ => Value::Undefined,
            };
            rusty_js_runtime::promise::reject_promise(rt, promise, ev);
            return;
        }
    };
    let then = match &step {
        Value::Object(pid) => rt.object_get(*pid, "then"),
        _ => Value::Undefined,
    };
    if !rt.is_callable(&then) {
        return;
    }
    let on_ful = make_callable_rooted(
        rt,
        "pipeline.pump",
        vec![promise, iter, target],
        move |rt, a| {
            let result = a.first().cloned().unwrap_or(Value::Undefined);
            let (value, done) = match &result {
                Value::Object(rid) => (
                    rt.object_get(*rid, "value"),
                    matches!(rt.object_get(*rid, "done"), Value::Boolean(true)),
                ),
                _ => (Value::Undefined, true),
            };
            if done {
                let end = rt.object_get(target, "end");
                if rt.is_callable(&end) {
                    let _ = rt.call_function(end, Value::Object(target), Vec::new());
                }
            } else {
                let write = rt.object_get(target, "write");
                if rt.is_callable(&write) {
                    let _ = rt.call_function(write, Value::Object(target), vec![value]);
                }
                pipeline_pump_iter_to_stream(rt, promise, iter, target);
            }
            Ok(Value::Undefined)
        },
    );
    let on_rej = make_callable_rooted(rt, "pipeline.pump.err", vec![promise], move |rt, a| {
        rusty_js_runtime::promise::reject_promise(
            rt,
            promise,
            a.first().cloned().unwrap_or(Value::Undefined),
        );
        Ok(Value::Undefined)
    });
    let _ = rt.call_function(
        then,
        step,
        vec![Value::Object(on_ful), Value::Object(on_rej)],
    );
}

fn pipeline_settle(rt: &mut Runtime, promise: rusty_js_runtime::ObjectRef, current: Value) {

    if let Value::Object(cid) = &current {
        let then = rt.object_get(*cid, "then");
        if rt.is_callable(&then) {
            let prom = promise;
            let on_ful = make_callable_rooted(rt, "pipeline.value", vec![prom], move |rt, a| {
                rusty_js_runtime::promise::resolve_promise(
                    rt,
                    prom,
                    a.first().cloned().unwrap_or(Value::Undefined),
                );
                Ok(Value::Undefined)
            });
            let on_rej =
                make_callable_rooted(rt, "pipeline.value.err", vec![prom], move |rt, a| {
                    rusty_js_runtime::promise::reject_promise(
                        rt,
                        prom,
                        a.first().cloned().unwrap_or(Value::Undefined),
                    );
                    Ok(Value::Undefined)
                });
            let _ = rt.call_function(
                then,
                current.clone(),
                vec![Value::Object(on_ful), Value::Object(on_rej)],
            );
            return;
        }

        if rt.is_callable(&rt.object_get(*cid, "next")) {
            pipeline_drain_async_iter(rt, promise, *cid);
            return;
        }

        let on = rt.object_get(*cid, "on");
        if rt.is_callable(&on) {
            let prom = promise;
            let on_done =
                make_callable_rooted(rt, "pipeline.resolve", vec![prom], move |rt, _a| {
                    rusty_js_runtime::promise::resolve_promise(rt, prom, Value::Undefined);
                    Ok(Value::Undefined)
                });
            for ev_name in ["finish", "end"] {
                let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    ev_name.to_string(),
                )));
                let _ = rt.call_function(
                    on.clone(),
                    current.clone(),
                    vec![ev, Value::Object(on_done)],
                );
            }
            let prom = promise;
            let on_error =
                make_callable_rooted(rt, "pipeline.reject", vec![prom], move |rt, args| {
                    rusty_js_runtime::promise::reject_promise(
                        rt,
                        prom,
                        args.first().cloned().unwrap_or(Value::Undefined),
                    );
                    Ok(Value::Undefined)
                });
            let _ = rt.call_function(
                on.clone(),
                current.clone(),
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("error"))),
                    Value::Object(on_error),
                ],
            );
            let prom = promise;
            let on_close = make_callable_rooted(
                rt,
                "pipeline.prematureClose",
                vec![prom],
                move |rt, _args| {
                    let message = "Premature close";
                    let error =
                        rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message)
                            .map(Value::Object)
                            .unwrap_or_else(|| {
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    message,
                                )))
                            });
                    if let Value::Object(id) = &error {
                        rt.object_set(
                            *id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_STREAM_PREMATURE_CLOSE",
                            ))),
                        );
                    }
                    rusty_js_runtime::promise::reject_promise(rt, prom, error);
                    Ok(Value::Undefined)
                },
            );
            let _ = rt.call_function(
                on,
                current,
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("close"))),
                    Value::Object(on_close),
                ],
            );
            return;
        }
    }
    rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
}

fn install_stream_promises(rt: &mut Runtime) {
    let sp = new_object(rt);

    register_method(rt, sp, "pipeline", |rt, args| {
        let promise = rusty_js_runtime::promise::new_promise(rt);

        let stages: Vec<Value> = args
            .iter()
            .filter(|v| rt.is_callable(v) || pipeline_is_stream(rt, v))
            .cloned()
            .collect();
        if stages.is_empty() {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
            return Ok(Value::Object(promise));
        }

        for st in &stages {
            if pipeline_is_stream(rt, st) {
                if let Value::Object(s) = st {
                    let prom = promise;
                    let on_err =
                        make_callable_rooted(rt, "pipeline.reject", vec![prom], move |rt, a| {
                            let e = a.first().cloned().unwrap_or(Value::Undefined);
                            rusty_js_runtime::promise::reject_promise(rt, prom, e);
                            Ok(Value::Undefined)
                        });
                    let on = rt.object_get(*s, "on");
                    let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        "error".to_string(),
                    )));
                    let _ =
                        rt.call_function(on, Value::Object(*s), vec![ev, Value::Object(on_err)]);

                    let completed = Rc::new(std::cell::Cell::new(false));
                    for event in ["end", "finish"] {
                        let completed = completed.clone();
                        let on_complete =
                            make_callable(rt, "pipeline.stageComplete", move |_rt, _args| {
                                completed.set(true);
                                Ok(Value::Undefined)
                            });
                        let _ = rt.call_function(
                            rt.object_get(*s, "on"),
                            Value::Object(*s),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    event,
                                ))),
                                Value::Object(on_complete),
                            ],
                        );
                    }
                    let prom = promise;
                    let completed_on_close = completed.clone();
                    let on_close = make_callable_rooted(
                        rt,
                        "pipeline.prematureClose",
                        vec![prom],
                        move |rt, _a| {
                            if completed_on_close.get() {
                                return Ok(Value::Undefined);
                            }
                            let message = "Premature close";
                            let error = rusty_js_runtime::intrinsics::make_error_instance(
                                rt, "Error", message,
                            )
                            .map(Value::Object)
                            .unwrap_or_else(|| {
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    message,
                                )))
                            });
                            if let Value::Object(id) = &error {
                                rt.object_set(
                                    *id,
                                    "code".into(),
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from(
                                            "ERR_STREAM_PREMATURE_CLOSE",
                                        ),
                                    )),
                                );
                            }
                            rusty_js_runtime::promise::reject_promise(rt, prom, error);
                            Ok(Value::Undefined)
                        },
                    );
                    let close =
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("close")));
                    let _ = rt.call_function(
                        rt.object_get(*s, "on"),
                        Value::Object(*s),
                        vec![close, Value::Object(on_close)],
                    );
                }
            }
        }

        let mut current = stages[0].clone();
        for stage in stages.iter().skip(1) {
            if rt.is_callable(stage) {
                match rt.call_function(stage.clone(), Value::Undefined, vec![current.clone()]) {
                    Ok(v) => current = v,
                    Err(e) => {
                        let ev = match e {
                            RuntimeError::Thrown(v) => v,
                            _ => Value::Undefined,
                        };
                        rusty_js_runtime::promise::reject_promise(rt, promise, ev);
                        return Ok(Value::Object(promise));
                    }
                }
            } else {

                if let (Value::Object(cur), Value::Object(tgt)) = (&current, stage) {
                    let pipe = rt.object_get(*cur, "pipe");
                    if rt.is_callable(&pipe) {
                        let _ = rt.call_function(pipe, current.clone(), vec![stage.clone()]);
                    } else if rt.is_callable(&rt.object_get(*cur, "next")) {
                        pipeline_pump_iter_to_stream(rt, promise, *cur, *tgt);
                    }
                }
                current = stage.clone();
            }
        }

        pipeline_settle(rt, promise, current);
        Ok(Value::Object(promise))
    });

    register_method(rt, sp, "finished", |rt, args| {
        let cleanup = match args.get(1) {
            None | Some(Value::Undefined) => false,
            Some(Value::Object(options)) => match rt.object_get(*options, "cleanup") {
                Value::Undefined => false,
                Value::Boolean(value) => value,
                _ => {
                    let message = "The \"options.cleanup\" property must be of type boolean.";
                    let error =
                        rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message)
                            .map(Value::Object)
                            .unwrap_or_else(|| {
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    message,
                                )))
                            });
                    if let Value::Object(id) = &error {
                        rt.object_set(
                            *id,
                            "code".into(),
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "ERR_INVALID_ARG_TYPE",
                            ))),
                        );
                    }
                    return Err(RuntimeError::Thrown(error));
                }
            },
            Some(_) => false,
        };
        let promise = rusty_js_runtime::promise::new_promise(rt);
        if let Some(Value::Object(s)) = args.first() {
            let stream = *s;

            let prom = promise;
            let on_err = make_callable_rooted(rt, "finished.reject", vec![prom], move |rt, a| {
                rusty_js_runtime::promise::reject_promise(
                    rt,
                    prom,
                    a.first().cloned().unwrap_or(Value::Undefined),
                );
                Ok(Value::Undefined)
            });
            let done_ref = Rc::new(std::cell::Cell::new(None));
            let done_ref_for_callback = done_ref.clone();
            let prom = promise;
            let on_done =
                make_callable_rooted(rt, "finished.resolve", vec![stream, prom], move |rt, _a| {
                    rusty_js_runtime::promise::resolve_promise(rt, prom, Value::Undefined);
                    if cleanup {
                        if let Some(done) = done_ref_for_callback.get() {
                            let remove = rt.object_get(stream, "removeListener");
                            if rt.is_callable(&remove) {
                                for event in ["end", "close", "finish"] {
                                    let _ = rt.call_function(
                                        remove.clone(),
                                        Value::Object(stream),
                                        vec![
                                            Value::String(Rc::new(
                                                rusty_js_runtime::value::JsString::from(event),
                                            )),
                                            Value::Object(done),
                                        ],
                                    );
                                }
                            }
                        }
                    }
                    Ok(Value::Undefined)
                });
            done_ref.set(Some(on_done));
            if web_stream_kind(rt, stream).is_some() {
                let observer = make_callable_rooted(
                    rt,
                    "finished.webStream",
                    vec![stream, promise],
                    move |rt, args| {

                        if let Some(error) = args
                            .first()
                            .filter(|error| !matches!(error, Value::Undefined | Value::Null))
                        {
                            rusty_js_runtime::promise::reject_promise(rt, promise, error.clone());
                        } else {
                            rusty_js_runtime::promise::resolve_promise(
                                rt,
                                promise,
                                Value::Undefined,
                            );
                        }
                        Ok(Value::Undefined)
                    },
                );
                if web_stream_add_terminal_observer(rt, stream, observer) {
                    match rt.object_get(stream, "_state") {
                        Value::String(state) if state.as_str() == "closed" => {
                            let _ = rt.call_function(
                                Value::Object(observer),
                                Value::Object(stream),
                                Vec::new(),
                            );
                        }
                        Value::String(state) if state.as_str() == "errored" => {
                            let _ = rt.call_function(
                                Value::Object(observer),
                                Value::Object(stream),
                                vec![rt.object_get(stream, "_storedError")],
                            );
                        }
                        _ => {}
                    }
                }
            } else {
                let on = rt.object_get(*s, "on");
                if rt.is_callable(&on) {
                    for ev_name in ["error", "end", "close", "finish"] {
                        let ev = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            ev_name.to_string(),
                        )));
                        let listener = if ev_name == "error" {
                            Value::Object(on_err)
                        } else {
                            Value::Object(on_done)
                        };
                        let _ = rt.call_function(on.clone(), Value::Object(*s), vec![ev, listener]);
                    }
                }
            }
            if let Value::Object(options) = args.get(1).cloned().unwrap_or(Value::Undefined) {
                if let Value::Object(signal) = rt.object_get(options, "signal") {
                    let on_abort = make_callable_rooted(
                        rt,
                        "finished.promise.abort",
                        vec![promise],
                        move |rt, _args| {
                            let error = rusty_js_runtime::intrinsics::make_error_instance(
                                rt,
                                "Error",
                                "The operation was aborted",
                            )
                            .map(|id| {
                                rt.object_set(
                                    id,
                                    "name".into(),
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from("AbortError"),
                                    )),
                                );
                                rt.object_set(
                                    id,
                                    "code".into(),
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from("ABORT_ERR"),
                                    )),
                                );
                                Value::Object(id)
                            })
                            .unwrap_or(Value::Undefined);
                            rusty_js_runtime::promise::reject_promise(rt, promise, error);
                            Ok(Value::Undefined)
                        },
                    );
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                        let _ =
                            rt.call_function(Value::Object(on_abort), Value::Undefined, Vec::new());
                    } else {
                        let add = rt.object_get(signal, "addEventListener");
                        if rt.is_callable(&add) {
                            let _ = rt.call_function(
                                add,
                                Value::Object(signal),
                                vec![
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from("abort"),
                                    )),
                                    Value::Object(on_abort),
                                ],
                            );
                        }
                    }
                }
            }
        } else {
            rusty_js_runtime::promise::resolve_promise(rt, promise, Value::Undefined);
        }
        Ok(Value::Object(promise))
    });

    if let Value::Object(stream) = rt.global_get("stream") {
        for name in ["pipeline", "finished"] {
            if let (Value::Object(callback_api), Value::Object(promise_api)) =
                (rt.object_get(stream, name), rt.object_get(sp, name))
            {
                rt.object_set(
                    callback_api,
                    "@@sym:nodejs.util.promisify.custom".into(),
                    Value::Object(promise_api),
                );
            }
        }
    }

    rt.define_global_property("stream_promises", Value::Object(sp));
}

fn consume_chunk_bytes(rt: &Runtime, v: &Value) -> Vec<u8> {
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) if rt.obj(*id).is_buffer || rt.typed_array_views.contains_key(id) => {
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

        other => rusty_js_runtime::abstract_ops::to_string(other)
            .as_bytes()
            .to_vec(),
    }
}

fn consume_finalize(rt: &mut Runtime, acc: rusty_js_runtime::ObjectRef, mode: &str) -> Value {
    let n = rt.array_length(acc);
    let mut bytes = Vec::new();
    for i in 0..n {
        bytes.extend(consume_chunk_bytes(rt, &rt.object_get(acc, &i.to_string())));
    }
    let text = || {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            String::from_utf8_lossy(&bytes).into_owned(),
        )))
    };
    match mode {
        "text" => text(),
        "json" => {
            let s = String::from_utf8_lossy(&bytes).into_owned();
            let json = rt.global_get("JSON");
            if let Value::Object(j) = json {
                let parse = rt.object_get(j, "parse");
                if rt.is_callable(&parse) {
                    let arg = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)));
                    return rt
                        .call_function(parse, json, vec![arg])
                        .unwrap_or(Value::Undefined);
                }
            }
            Value::Undefined
        }
        "bytes" => Value::Object(rt.alloc_uint8_array_from_bytes(&bytes)),
        "arrayBuffer" => {
            let u8a = rt.alloc_uint8_array_from_bytes(&bytes);
            rt.object_get(u8a, "buffer")
        }
        "blob" => {
            let u8a = rt.alloc_uint8_array_from_bytes(&bytes);
            let blob_ctor = rt.global_get("Blob");
            if rt.is_callable(&blob_ctor) {
                let parts = rt.alloc_object(RtObject::new_array());
                rt.object_set(parts, "0".into(), Value::Object(u8a));
                rt.object_set(parts, "length".into(), Value::Number(1.0));
                return rt
                    .construct(blob_ctor, vec![Value::Object(parts)])
                    .unwrap_or(Value::Undefined);
            }
            Value::Undefined
        }

        _ => crate::net::net_buffer_from_bytes(rt, &bytes),
    }
}

fn install_stream_consumers(rt: &mut Runtime) {
    let consumers = new_object(rt);
    for mode in ["text", "json", "buffer", "bytes", "arrayBuffer", "blob"] {
        register_method(rt, consumers, mode, move |rt, args| {
            let stream = match args.first() {
                Some(Value::Object(s)) => *s,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "stream/consumers: argument must be a stream".into(),
                    ))
                }
            };
            let promise = rusty_js_runtime::promise::new_promise(rt);
            let acc = rt.alloc_object(RtObject::new_array());
            rt.object_set(acc, "length".into(), Value::Number(0.0));

            let data_mode = mode.to_string();
            let on_data = make_callable_rooted(
                rt,
                "__consume_data",
                vec![acc, promise],
                move |rt, a| {
                    let chunk = a.first().cloned().unwrap_or(Value::Undefined);
                    if matches!(data_mode.as_str(), "text" | "json")
                        && !stream_chunk_is_binary(rt, &chunk)
                    {
                        let error = match stream_coded_error(
                        rt,
                        "ERR_INVALID_ARG_TYPE",
                        "The \"chunk\" argument must be of type string or an instance of Buffer, TypedArray, or DataView.",
                    ) {
                        RuntimeError::Thrown(value) => value,
                        RuntimeError::TypeError(message) => Value::String(Rc::new(
                            rusty_js_runtime::value::JsString::from(message),
                        )),
                        _ => Value::Undefined,
                    };
                        rusty_js_runtime::promise::reject_promise(rt, promise, error);
                        return Ok(Value::Undefined);
                    }
                    let len = rt.array_length(acc);
                    rt.object_set(acc, len.to_string(), chunk);
                    rt.object_set(acc, "length".into(), Value::Number((len + 1) as f64));
                    Ok(Value::Undefined)
                },
            );

            let m = mode.to_string();
            let on_end =
                make_callable_rooted(rt, "__consume_end", vec![acc, promise], move |rt, _a| {
                    let result = consume_finalize(rt, acc, &m);
                    rusty_js_runtime::promise::resolve_promise(rt, promise, result);
                    Ok(Value::Undefined)
                });

            let on_err = make_callable_rooted(rt, "__consume_err", vec![promise], move |rt, a| {
                let e = a.first().cloned().unwrap_or(Value::Undefined);
                rusty_js_runtime::promise::reject_promise(rt, promise, e);
                Ok(Value::Undefined)
            });
            let on = rt.object_get(stream, "on");
            if rt.is_callable(&on) {

                let s = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "error".to_string(),
                )));
                rt.call_function(
                    on.clone(),
                    Value::Object(stream),
                    vec![s, Value::Object(on_err)],
                )?;
                let s = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "end".to_string(),
                )));
                rt.call_function(
                    on.clone(),
                    Value::Object(stream),
                    vec![s, Value::Object(on_end)],
                )?;
                let s = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "data".to_string(),
                )));
                rt.call_function(on, Value::Object(stream), vec![s, Value::Object(on_data)])?;
            }
            Ok(Value::Object(promise))
        });
    }
    rt.define_global_property("stream_consumers", Value::Object(consumers));
}

fn install_stream_iter(rt: &mut Runtime) {
    let namespace = new_object(rt);

    let _stream_iter_namespace_root = rt.push_temporary_value_roots(&[Value::Object(namespace)]);
    const STREAM_ITER_READABLE_PROTOCOL_JS: &str = r#"
(() => {
  const Readable = globalThis.__cruft_Readable;
  if (!Readable || !Readable.prototype) return;
  const protocol = Symbol.for('Stream.toAsyncStreamable');
  Readable.prototype[protocol] = function toAsyncStreamable() {
    if (!process.execArgv.includes('--experimental-stream-iter')) {
      const error = new Error('stream/iter requires --experimental-stream-iter');
      error.code = 'ERR_STREAM_ITER_MISSING_FLAG';
      throw error;
    }
    const stream = this;
    return {
      stream,
      __cruft_stream_iter_validated_source: true,
      [Symbol.asyncIterator]() {
        const iterator = stream[Symbol.asyncIterator]();
        iterator.__cruft_stream_iter_batch_mode = true;
        return iterator;
      },
    };
  };
})();
"#;
    let readable = match rt.global_get("stream") {
        Value::Object(stream) => rt.object_get(stream, "Readable"),
        _ => Value::Undefined,
    };
    rt.define_global_property("__cruft_Readable", readable);
    let _ = rt.run_script(
        STREAM_ITER_READABLE_PROTOCOL_JS,
        "cruft:internal/stream-iter-readable-protocol.js",
    );
    const STREAM_ITER_TO_READABLE_JS: &str = r#"
(() => {
  const Readable = globalThis.__cruft_Readable;
  if (!Readable || typeof Readable.from !== 'function') return;
  const Buffer = globalThis.Buffer;
  const invalid = () => {
    const error = new TypeError('The "iterable" argument must be streamable');
    error.code = 'ERR_INVALID_ARG_TYPE';
    throw error;
  };
  const validate = (source, options, sync) => {
    if (typeof source === 'string' || source == null ||
        (!source[Symbol.iterator] && (!source[Symbol.asyncIterator] || sync))) invalid();
    if (options !== undefined && (options === null || typeof options !== 'object')) {
      const error = new TypeError('The "options" argument must be an object');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    if (options && options.highWaterMark !== undefined && typeof options.highWaterMark !== 'number') {
      const error = new TypeError('The "highWaterMark" option must be a number');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    if (options && options.highWaterMark !== undefined &&
        (!Number.isFinite(options.highWaterMark) || options.highWaterMark < 0 || !Number.isInteger(options.highWaterMark))) {
      const error = new RangeError('The "highWaterMark" option is out of range');
      error.code = 'ERR_OUT_OF_RANGE';
      throw error;
    }
    if (options && options.signal !== undefined &&
        (options.signal === null || typeof options.signal !== 'object' ||
         typeof options.signal.addEventListener !== 'function' ||
         typeof options.signal.aborted !== 'boolean')) {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
  };
  const byteChunk = (chunk) => {
    if (Buffer && typeof Buffer.from === 'function') return Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    return chunk;
  };
  const parts = (batch) => {
    if (typeof batch === 'string' || batch instanceof ArrayBuffer || ArrayBuffer.isView(batch)) return [byteChunk(batch)];
    if (batch != null && typeof batch[Symbol.iterator] === 'function') return Array.from(batch, byteChunk);
    invalid();
  };
  const bindSignal = (readable, signal) => {
    if (!signal) return;
    const abort = () => {
      const error = new Error('The operation was aborted');
      error.name = 'AbortError';
      error.code = 'ABORT_ERR';
      readable.destroy(error);
    };
    if (signal.aborted) abort();
    else signal.addEventListener('abort', abort, { once: true });
  };
  const abortError = () => {
    const error = new Error('The operation was aborted');
    error.name = 'AbortError';
    error.code = 'ABORT_ERR';
    return error;
  };
  // A Readable cannot be destroyed with a falsy or non-Error value: falsy
  // failures become ERR_FALSY_VALUE_REJECTION and non-Error objects become
  // ERR_OPERATION_FAILED, each carrying the original value as `.reason`.
  const toStreamError = (reason) => {
    if (!reason) {
      const error = new Error('Promise was rejected with falsy value');
      error.code = 'ERR_FALSY_VALUE_REJECTION';
      error.reason = reason;
      return error;
    }
    if ((typeof reason === 'object' || typeof reason === 'function') && !(reason instanceof Error)) {
      const error = new Error('Operation failed');
      error.code = 'ERR_OPERATION_FAILED';
      error.reason = reason;
      return error;
    }
    return reason;
  };
  // Destroying the Readable first runs the source iterator's cleanup. A
  // throwing return getter, a throwing return(), or a rejected cleanup becomes
  // the destroy error (unless one was already given).
  const destroyWithCleanup = (readable, getIterator, awaitCleanup) => {
    const destroy = readable.destroy;
    let destroying = false;
    readable.destroy = function destroyWithSourceReturn(error, callback) {
      if (destroying) return this;
      destroying = true;
      const finish = (cleanupError) => destroy.call(this, error || (cleanupError === kNoError ? undefined : toStreamError(cleanupError)), callback);
      const iterator = getIterator();
      let cleanup;
      try { cleanup = iterator && iterator.return; } catch (getterError) { return finish(getterError); }
      if (typeof cleanup !== 'function') return finish(kNoError);
      if (error && error.name === 'AbortError') {
        try { cleanup.call(iterator); } catch (_) {}
        return finish(kNoError);
      }
      let returned;
      try { returned = cleanup.call(iterator); } catch (cleanupError) { return finish(cleanupError); }
      if (awaitCleanup && returned && typeof returned.then === 'function') {
        returned.then(() => finish(kNoError), (cleanupError) => finish(cleanupError));
        return this;
      }
      return finish(kNoError);
    };
  };
  const kNoError = Symbol('kNoError');
  globalThis.__cruft_stream_iter_to_readable = function toReadable(source, options) {
    validate(source, options, false);
    const signal = options && options.signal;
    const sourceIterator = source[Symbol.asyncIterator]();
    let readable;
    const flattened = (async function*() {
      if (signal && signal.aborted) {
        const error = abortError();
        if (readable) readable.destroy(error);
        throw error;
      }
      try {
        for await (const batch of { [Symbol.asyncIterator]: () => sourceIterator }) {
          if (signal && signal.aborted) {
            const error = abortError();
            if (readable) readable.destroy(error);
            throw error;
          }
          for (const chunk of parts(batch)) {
            if (signal && signal.aborted) {
              const error = abortError();
              if (readable) readable.destroy(error);
              throw error;
            }
            yield chunk;
          }
        }
      } catch (error) {
        throw toStreamError(error);
      }
    })();
    const highWaterMark = options && options.highWaterMark !== undefined ? options.highWaterMark : 64 * 1024;
    readable = Readable.from(flattened, { objectMode: false, highWaterMark, signal: options && options.signal });
    readable.readableHighWaterMark = highWaterMark;
    if (readable._readableState) readable._readableState.highWaterMark = highWaterMark;
    destroyWithCleanup(readable, () => sourceIterator, true);
    return readable;
  };
  globalThis.__cruft_stream_iter_to_readable_sync = function toReadableSync(source, options) {
    validate(source, options, true);
    const highWaterMark = options && options.highWaterMark !== undefined ? options.highWaterMark : 64 * 1024;
    const batches = source[Symbol.iterator]();
    let chunks = null;
    let offset = 0;
    const readable = new Readable({
      objectMode: false,
      highWaterMark,
      read() {
        try {
          for (;;) {
            if (chunks && offset < chunks.length) {
              // Keep pushing while the buffer is actually empty: a push() that
              // reports false with an empty buffer still has room to fill.
              if (!this.push(chunks[offset++]) && this.readableLength !== 0) return;
              continue;
            }
            const step = batches.next();
            if (step.done) { this.push(null); return; }
            chunks = Array.from(parts(step.value));
            offset = 0;
          }
        } catch (error) {
          finished = true;
          this.destroy(toStreamError(error));
        }
      },
    });
    let finished = false;
    readable.once('end', () => { finished = true; });
    destroyWithCleanup(readable, () => (finished ? null : batches), false);
    readable.readableHighWaterMark = highWaterMark;
    bindSignal(readable, options && options.signal);
    return readable;
  };
})();
"#;
    let _ = rt.run_script(
        STREAM_ITER_TO_READABLE_JS,
        "cruft:internal/stream-iter-to-readable.js",
    );
    let to_readable = rt.global_get("__cruft_stream_iter_to_readable");
    let to_readable_sync = rt.global_get("__cruft_stream_iter_to_readable_sync");
    rt.define_global_property("__cruft_Readable", Value::Undefined);

    const STREAM_ITER_FROM_SYNC_JS: &str = r#"
(() => {
  const protocol = Symbol.for('Stream.toStreamable');
  const isArrayBuffer = (value) => Object.prototype.toString.call(value) === '[object ArrayBuffer]';
  const invalid = () => {
    const e = new TypeError('The "iterable" argument must be streamable');
    e.code = 'ERR_INVALID_ARG_TYPE';
    throw e;
  };
  // A view is accepted with the byte length it has at that moment. If its
  // buffer is later resized, grown or detached, delivering or committing the
  // view fails with ERR_INVALID_STATE, and buffer accounting keeps using the
  // accepted length.
  const acceptedLengths = new WeakMap();
  const acceptChunk = (chunk) => {
    if (ArrayBuffer.isView(chunk) && !acceptedLengths.has(chunk)) acceptedLengths.set(chunk, chunk.byteLength);
    return chunk;
  };
  const acceptBatch = (batch) => { if (Array.isArray(batch)) for (const chunk of batch) acceptChunk(chunk); else acceptChunk(batch); return batch; };
  const acceptedBytes = (chunk) => (chunk && acceptedLengths.has(chunk) ? acceptedLengths.get(chunk) : (chunk && chunk.byteLength || 0));
  const viewChanged = (chunk) => ArrayBuffer.isView(chunk) && acceptedLengths.has(chunk) &&
    (chunk.byteLength !== acceptedLengths.get(chunk) || chunk.buffer.detached === true);
  const resizeError = () => {
    const error = new TypeError('The buffer view was resized or detached after it was accepted');
    error.code = 'ERR_INVALID_STATE';
    return error;
  };
  const batchChanged = (batch) => (Array.isArray(batch) ? batch.some(viewChanged) : viewChanged(batch));
  // Protocol methods are observed once per call: a snapshot reader caches each
  // (object, key) read for the duration of one top-level stream/iter call, so
  // an admission check and the later invocation see a single property read.
  const snapshotReader = () => {
    const cache = new WeakMap();
    return (object, key) => {
      if (object === null || object === undefined) return undefined;
      if (typeof object !== 'object' && typeof object !== 'function') return object[key];
      let entries = cache.get(object);
      if (!entries) { entries = new Map(); cache.set(object, entries); }
      if (entries.has(key)) return entries.get(key);
      const method = object[key];
      entries.set(key, method);
      return method;
    };
  };
  // WebIDL dictionary conversion for consumer options: undefined/null is {},
  // other non-objects are rejected, and only known members are read, once.
  const MAX_SAFE = Number.MAX_SAFE_INTEGER;
  const enforceRange = (value, name) => {
    const number = Number(value);
    const integer = Number.isFinite(number) ? Math.trunc(number) : number;
    if (!Number.isFinite(integer) || integer < 0 || integer > MAX_SAFE) {
      const e = new TypeError(`${name} in options is outside the expected range of 0 to ${MAX_SAFE}.`);
      e.code = 'ERR_OUT_OF_RANGE';
      throw e;
    }
    return integer;
  };
  const consumerOptions = (options, withEncoding) => {
    if (options === undefined || options === null) return {};
    if (typeof options !== 'object' && typeof options !== 'function') {
      const e = new TypeError('The "options" argument must be an object');
      e.code = 'ERR_INVALID_ARG_TYPE';
      throw e;
    }
    const out = {};
    const limit = options.limit;
    if (limit !== undefined) out.limit = enforceRange(limit, 'limit');
    const signal = options.signal;
    if (signal !== undefined) {
      if (!signal || typeof signal !== 'object' || typeof signal.addEventListener !== 'function' ||
          typeof signal.aborted !== 'boolean') {
        const e = new TypeError('The "signal" option must be an AbortSignal');
        e.code = 'ERR_INVALID_ARG_TYPE';
        throw e;
      }
      out.signal = signal;
    }
    if (withEncoding) {
      const encoding = options.encoding;
      if (encoding !== undefined) out.encoding = String(encoding);
    }
    return out;
  };
  const directRead = (object, key) => (object === null || object === undefined ? undefined : object[key]);
  const normalize = (value, read = directRead) => {
    const toStreamableMethod = read(value, protocol);
    if (typeof toStreamableMethod === 'function') return normalize(toStreamableMethod.call(value), read);
    if (typeof value === 'string') return [new TextEncoder().encode(value)];
    if (isArrayBuffer(value) || typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer) return [new Uint8Array(value)];
    if (ArrayBuffer.isView(value)) return [value instanceof Uint8Array ? value : new Uint8Array(value.buffer, value.byteOffset, value.byteLength)];
    if (value == null || typeof value[Symbol.iterator] !== 'function') invalid();
    const out = [];
    for (const part of value) for (const chunk of normalize(part, read)) out.push(acceptChunk(chunk));
    return out;
  };
  globalThis.__cruft_stream_iter_from_sync = function fromSync(value) {
    const read = snapshotReader();
    const admissible = value && typeof read(value, protocol) === 'function'
      || typeof value === 'string' || isArrayBuffer(value)
      || typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer
      || ArrayBuffer.isView(value)
      || value != null && typeof value[Symbol.iterator] === 'function';
    if (!admissible) invalid();
    const maxBatchSize = 128;
    // A scalar (string, buffer, view, protocol object) is one bounded batch.
    const scalar = typeof value === 'string' || isArrayBuffer(value) || ArrayBuffer.isView(value) ||
      typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer ||
      value && typeof read(value, protocol) === 'function';
    if (scalar) {
      let batches;
      let offset = 0;
      return {
        [Symbol.iterator]() { return this; },
        next() {
          if (batches === undefined) batches = normalize(value, read);
          if (offset >= batches.length) return { value: undefined, done: true };
          const batch = batches.slice(offset, offset + maxBatchSize);
          offset += maxBatchSize;
          return { value: batch, done: false };
        },
      };
    }
    // An iterable is read lazily. Each yielded array is its own batch;
    // consecutive non-array values are combined into one batch (bounded at
    // 128 chunks) until the source yields an array or ends.
    let iterator;
    let lookahead;
    let pending = [];
    let finished = false;
    const take = () => {
      if (lookahead !== undefined) { const item = lookahead; lookahead = undefined; return item; }
      if (iterator === undefined) iterator = value[Symbol.iterator]();
      return iterator.next();
    };
    return {
      [Symbol.iterator]() { return this; },
      next() {
        if (pending.length) return { value: pending.shift(), done: false };
        let combined = [];
        while (!finished) {
          const item = take();
          if (item.done) { finished = true; break; }
          if (Array.isArray(item.value)) {
            if (combined.length) { lookahead = item; break; }
            const batch = normalize(item.value, read);
            for (let offset = maxBatchSize; offset < batch.length; offset += maxBatchSize) {
              pending.push(batch.slice(offset, offset + maxBatchSize));
            }
            return { value: batch.slice(0, maxBatchSize), done: false };
          }
          combined.push(...normalize(item.value, read));
          if (combined.length >= maxBatchSize) {
            for (let offset = maxBatchSize; offset < combined.length; offset += maxBatchSize) {
              pending.push(combined.slice(offset, offset + maxBatchSize));
            }
            combined = combined.slice(0, maxBatchSize);
            break;
          }
        }
        if (combined.length) return { value: combined, done: false };
        return { value: undefined, done: true };
      },
      return(v) {
        finished = true; pending = [];
        if (iterator && typeof iterator.return === 'function') iterator.return(v);
        return { value: v, done: true };
      },
    };
  };
  globalThis.__cruft_stream_iter_from = function from(value) {
    const asyncProtocol = Symbol.for('Stream.toAsyncStreamable');
    const syncProtocol = Symbol.for('Stream.toStreamable');
    const read = snapshotReader();
    // An already-validated source passes through unchanged, unless it carries
    // its own streamable protocol, which is honored (read once, via `read`).
    if (value && value.__cruft_stream_iter_validated_source === true &&
        typeof read(value, asyncProtocol) !== 'function' && typeof read(value, syncProtocol) !== 'function') {
      return value;
    }
    const admissible = value && typeof read(value, asyncProtocol) === 'function'
      || value && typeof read(value, syncProtocol) === 'function'
      || typeof value === 'string' || isArrayBuffer(value)
      || typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer
      || ArrayBuffer.isView(value)
      || value != null && typeof value[Symbol.asyncIterator] === 'function'
      || value != null && typeof value[Symbol.iterator] === 'function';
    if (!admissible) invalid();
    const normalizeAsync = async (part, nestedSyncIterable = false) => {
      // A synchronous iterable can carry promise-valued chunks. Await them at
      // the async source boundary before classifying streamable protocols.
      part = await part;
      if (Array.isArray(part)) {
        const chunks = [];
        for (const nested of part) chunks.push(...await normalizeAsync(nested, true));
        return chunks;
      }
      if (part && typeof read(part, asyncProtocol) === 'function') {
        if (nestedSyncIterable) invalid();
        return normalizeAsync(await read(part, asyncProtocol).call(part));
      }
      if (part && typeof read(part, syncProtocol) === 'function') {
        if (nestedSyncIterable) invalid();
        return normalizeAsync(read(part, syncProtocol).call(part));
      }
      // A non-array synchronous iterable (e.g. a generator) may yield promises:
      // each element is awaited and normalized in turn.
      if (part != null && typeof part === 'object' && typeof part[Symbol.iterator] === 'function' &&
          !ArrayBuffer.isView(part) && !isArrayBuffer(part)) {
        const chunks = [];
        for (const nested of part) chunks.push(...await normalizeAsync(nested, true));
        return chunks;
      }
      return normalize(part, read);
    };
    // Every async iterator from() is currently driving (the source and any
    // nested iterable) is tracked, so cancelling from()'s iterator can close
    // the one a pending read is blocked on.
    const active = new Set();
    const tracked = (iterable) => ({
      [Symbol.asyncIterator]() {
        const iterator = iterable[Symbol.asyncIterator]();
        let closedOnce = false;
        const handle = { return: (v) => wrapper.return(v) };
        active.add(handle);
        const wrapper = {
          next(v) {
            return Promise.resolve(iterator.next(v)).then((step) => {
              if (step.done) active.delete(handle);
              return step;
            }, (error) => { active.delete(handle); throw error; });
          },
          // Closing is idempotent: a cancel and the for-await unwinding after
          // it must not close the underlying iterator twice.
          return(v) {
            if (closedOnce) return Promise.resolve({ value: v, done: true });
            closedOnce = true;
            active.delete(handle);
            return typeof iterator.return === 'function' ? iterator.return(v) : Promise.resolve({ value: v, done: true });
          },
        };
        return wrapper;
      },
    });
    const batchesFromAsyncPart = async function* (part) {
      part = await part;
      if (part && typeof read(part, asyncProtocol) === 'function') {
        for await (const batch of batchesFromAsyncPart(await read(part, asyncProtocol).call(part))) yield batch;
        return;
      }
      if (part && typeof read(part, syncProtocol) === 'function') {
        for await (const batch of batchesFromAsyncPart(read(part, syncProtocol).call(part))) yield batch;
        return;
      }
      if (part != null && typeof part[Symbol.asyncIterator] === 'function') {
        for await (const nested of tracked(part)) {
          for await (const batch of batchesFromAsyncPart(nested)) yield batch;
        }
        return;
      }
      // A pre-batched async value that is already a bounded byte-chunk array
      // is a batch, not merely input to manufacture an equivalent batch from.
      // Preserve its public identity; other arrays still take normalization.
      if (Array.isArray(part) && part.length <= 128 &&
          part.every((chunk) => chunk instanceof Uint8Array)) {
        yield part;
        return;
      }
      const chunks = await normalizeAsync(part);
      // Async sources obey the same bounded batch contract as synchronous
      // sources: preserve an already-small batch, but split oversized input
      // before exposing it to a consumer.
      if (chunks.length <= 128) {
        yield chunks;
      } else {
        for (let offset = 0; offset < chunks.length; offset += 128) {
          yield chunks.slice(offset, offset + 128);
        }
      }
    };
    // The streamable protocol runs when from() is called; the resulting
    // iterable's iterator is still created lazily, on the first read.
    let resolvedSource = value;
    if (value && typeof read(value, asyncProtocol) === 'function') {
      resolvedSource = read(value, asyncProtocol).call(value);
    } else if (value && typeof read(value, syncProtocol) === 'function') {
      resolvedSource = read(value, syncProtocol).call(value);
    }
    if (resolvedSource && typeof resolvedSource.then === 'function') resolvedSource.then(undefined, () => {});
    const generator = (async function*() {
      const source = await resolvedSource;
      if (source != null && typeof source[Symbol.asyncIterator] === 'function') {
        for await (const part of tracked(source)) {
          for await (const batch of batchesFromAsyncPart(part)) yield batch;
        }
        return;
      }
      const chunks = await normalizeAsync(source);
      for (let offset = 0; offset < chunks.length; offset += 128) {
        yield chunks.slice(offset, offset + 128);
      }
    })();
    // from()'s iterator can be cancelled while a read is pending: return()
    // rejects pending reads with an AbortError and closes every iterator from()
    // is driving (a failing cleanup is ignored); later reads are done.
    let closed = false;
    const pendingReads = new Set();
    const streamable = {
      next() {
        if (closed) return Promise.resolve({ value: undefined, done: true });
        return new Promise((resolve, reject) => {
          pendingReads.add(reject);
          generator.next().then((step) => { if (pendingReads.delete(reject)) resolve(step); },
            (error) => { if (pendingReads.delete(reject)) reject(error); });
        });
      },
      return(v) {
        if (closed) return Promise.resolve({ value: v, done: true });
        closed = true;
        const error = new Error('The operation was aborted');
        error.name = 'AbortError';
        for (const reject of pendingReads) reject(error);
        pendingReads.clear();
        // Wait for the driven iterators to close (their cleanup failures are
        // ignored). The generator's own return() is not awaited: it is queued
        // behind any await the generator is suspended in.
        const closing = [];
        // Each close removes its own entry from `active`; Set iteration stays
        // live across deletion of the current entry.
        for (const iterator of active) {
          if (typeof iterator.return !== 'function') continue;
          try { closing.push(Promise.resolve(iterator.return()).catch(() => {})); } catch (_) {}
        }
        active.clear();
        try { Promise.resolve(generator.return(v)).catch(() => {}); } catch (_) {}
        return Promise.all(closing).then(() => ({ value: v, done: true }));
      },
      throw(error) { return this.return().then(() => Promise.reject(error)); },
      [Symbol.asyncIterator]() { return this; },
    };
    // Internal iterator producers have already passed the streamable admission
    // boundary. Downstream fan-out adapters must preserve that fact instead of
    // trying to rediscover it through host-specific iterator reflection.
    streamable.__cruft_stream_iter_validated_source = true;
    return streamable;
  };
  const bytesSync = function bytesSync(readable, rawOptions) {
    const options = consumerOptions(rawOptions, false);
    const limit = options.limit;
    const chunks = normalize(readable);
    if (chunks.some(viewChanged)) throw resizeError();
    let length = 0;
    for (const chunk of chunks) {
      length += chunk.byteLength;
      if (limit !== undefined && length > limit) {
        throw new RangeError('stream/iter byte limit exceeded');
      }
    }
    if (chunks.length === 1 && typeof Buffer !== 'undefined' && Buffer.isBuffer(chunks[0])) return chunks[0];
    const output = new Uint8Array(length);
    let offset = 0;
    for (const chunk of chunks) {
      output.set(chunk, offset);
      offset += chunk.byteLength;
    }
    return output;
  };
  globalThis.__cruft_stream_iter_bytes_sync = bytesSync;
  globalThis.__cruft_stream_iter_array_sync = function arraySync(readable, rawOptions) {
    const options = consumerOptions(rawOptions, false);
    const limit = options.limit;
    const chunks = normalize(readable);
    if (chunks.some(viewChanged)) throw resizeError();
    let length = 0;
    for (const chunk of chunks) {
      length += chunk.byteLength;
      if (limit !== undefined && length > limit) {
        const e = new RangeError('stream/iter byte limit exceeded');
        e.code = 'ERR_OUT_OF_RANGE';
        throw e;
      }
    }
    return chunks;
  };
  globalThis.__cruft_stream_iter_array_buffer_sync = function arrayBufferSync(readable, options) {
    const bytes = bytesSync(readable, options);
    return bytes.buffer;
  };
  globalThis.__cruft_stream_iter_text_sync = function textSync(readable, rawOptions) {
    const options = consumerOptions(rawOptions, true);
    const encoding = options.encoding;
    try {
      return new TextDecoder(encoding || 'utf-8', { fatal: true }).decode(bytesSync(readable, options));
    } catch (error) {
      if (encoding !== undefined && error && error.name === 'TypeError') {
        const e = new RangeError('The "encoding" option is invalid');
        e.code = 'ERR_INVALID_ARG_VALUE';
        throw e;
      }
      throw error;
    }
  };
  globalThis.__cruft_stream_iter_tap_sync = function tapSync(observer) {
    if (typeof observer !== 'function') invalid();
    return function(chunks) { observer(chunks); return chunks; };
  };
  const fromSyncSource = globalThis.__cruft_stream_iter_from_sync;
  globalThis.__cruft_stream_iter_pull_sync = function pullSync(readable, transform) {
    // The source is normalized at call time: a `Stream.toStreamable` protocol
    // object is resolved once here, while its iterator stays lazy.
    const syncProtocol = Symbol.for('Stream.toStreamable');
    const toStreamableMethod = readable && typeof readable[Symbol.iterator] !== 'function' ? readable[syncProtocol] : undefined;
    if (typeof toStreamableMethod === 'function') {
      readable = fromSyncSource(toStreamableMethod.call(readable));
    }
    if (!readable || typeof readable[Symbol.iterator] !== 'function') invalid();
    const transforms = Array.from(arguments).slice(1);
    if (transforms.length === 0) return readable;
    const withFlush = function*(source) {
      for (const chunks of source) yield chunks;
      yield null;
    };
    const stateless = function*(source, fn) {
      for (const chunks of source) {
        const value = fn(chunks);
        if (value !== null) yield normalize(value);
      }
      const flushed = fn(null);
      if (flushed !== null) yield normalize(flushed);
    };
    // A stateful transform's output obeys the same contract as a stateless
    // one: `null` (including a forwarded flush signal) means no output, and
    // every other value is normalized to a batch.
    const stateful = function*(output) {
      for (const value of output) {
        if (value !== null) yield normalize(value);
      }
    };
    let current = readable;
    let statefulMethod;
    for (const item of transforms) {
      if (typeof item === 'function') {
        current = stateless(current, item);
      } else if (item && typeof (statefulMethod = item.transform) === 'function') {
        current = stateful(statefulMethod.call(item, withFlush(current)));
      } else {
        invalid();
      }
    }
    return current;
  };
})();
"#;
    let _ = rt.run_script(
        STREAM_ITER_FROM_SYNC_JS,
        "cruft:internal/stream-iter-from-sync.js",
    );
    let from_sync = rt.global_get("__cruft_stream_iter_from_sync");
    let from_async = rt.global_get("__cruft_stream_iter_from");
    let from_async_for_share = from_async.clone();
    let from_sync_for_share = from_sync.clone();
    let bytes_sync = rt.global_get("__cruft_stream_iter_bytes_sync");
    let array_sync = rt.global_get("__cruft_stream_iter_array_sync");
    let array_buffer_sync = rt.global_get("__cruft_stream_iter_array_buffer_sync");
    let text_sync = rt.global_get("__cruft_stream_iter_text_sync");
    let tap_sync = rt.global_get("__cruft_stream_iter_tap_sync");
    let pull_sync = rt.global_get("__cruft_stream_iter_pull_sync");
    let pull_sync_for_share = pull_sync.clone();
    let from_async_roots = match &from_async {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(rt, namespace, "from", from_async_roots, move |rt, args| {
        rt.call_function(from_async.clone(), Value::Undefined, args.to_vec())
    });
    let from_sync_roots = match &from_sync {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(
        rt,
        namespace,
        "fromSync",
        from_sync_roots,
        move |rt, args| {
            if !rt.is_callable(&from_sync) {
                return Err(RuntimeError::TypeError(
                    "stream/iter synchronous source adapter is unavailable".into(),
                ));
            }
            rt.call_function(from_sync.clone(), Value::Undefined, args.to_vec())
        },
    );
    let bytes_sync_roots = match &bytes_sync {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(
        rt,
        namespace,
        "bytesSync",
        bytes_sync_roots,
        move |rt, args| rt.call_function(bytes_sync.clone(), Value::Undefined, args.to_vec()),
    );
    for (name, helper) in [
        ("arraySync", array_sync),
        ("arrayBufferSync", array_buffer_sync),
        ("textSync", text_sync),
        ("tapSync", tap_sync),
        ("pullSync", pull_sync),
    ] {
        let roots = match &helper {
            Value::Object(id) => vec![*id],
            _ => Vec::new(),
        };
        register_method_rooted(rt, namespace, name, roots, move |rt, args| {
            rt.call_function(helper.clone(), Value::Undefined, args.to_vec())
        });
    }
    rt.define_global_property("__cruft_stream_iter_from_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_from", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_bytes_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_array_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_array_buffer_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_text_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_tap_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_pull_sync", Value::Undefined);

    const STREAM_ITER_PUSH_JS: &str = r#"
(() => {
  const encode = (value) => {
    if (typeof value === 'string') return new TextEncoder().encode(value);
    if (value instanceof Uint8Array) return value;
    if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    if (value instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer) return new Uint8Array(value);
    return new TextEncoder().encode(String(value));
  };
  const deferred = () => {
    let resolve, reject;
    const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
    return { promise, resolve, reject };
  };
  const invalidState = () => {
    const error = new RangeError('stream/iter pending write queue is full');
    error.code = 'ERR_INVALID_STATE';
    return error;
  };
  // Node's stream/iter budget uses a WebIDL integer conversion before its
  // range gate: strings/non-finite values become zero and finite fractions
  // truncate toward zero. Keep that relation shared by every bounded queue.
  // One BackpressurePolicy admission for every stream/iter factory. Only
  // `undefined` selects the factory's internal default; any other value is
  // WebIDL-enum converted against that factory's Node-admitted set, exactly as
  // Node reports it. Node's 'unbounded' is the waiting policy these factories
  // implement internally as 'block' (a name Node no longer admits).
  const backpressurePolicy = (options, allowed, internalDefault) => {
    const requested = options.backpressure;
    if (requested === undefined) return internalDefault;
    const policy = String(requested);
    if (!allowed.includes(policy)) {
      const error = new TypeError(`backpressure in options '${policy}' is not a valid enum value of type BackpressurePolicy.`);
      error.code = 'ERR_INVALID_ARG_VALUE'; throw error;
    }
    return policy;
  };
  // A view is accepted with the byte length it has at that moment. If its
  // buffer is later resized, grown or detached, delivering or committing the
  // view fails with ERR_INVALID_STATE, and buffer accounting keeps using the
  // accepted length.
  const acceptedLengths = new WeakMap();
  const acceptChunk = (chunk) => {
    if (ArrayBuffer.isView(chunk) && !acceptedLengths.has(chunk)) acceptedLengths.set(chunk, chunk.byteLength);
    return chunk;
  };
  const acceptBatch = (batch) => { if (Array.isArray(batch)) for (const chunk of batch) acceptChunk(chunk); else acceptChunk(batch); return batch; };
  const acceptedBytes = (chunk) => (chunk && acceptedLengths.has(chunk) ? acceptedLengths.get(chunk) : (chunk && chunk.byteLength || 0));
  const viewChanged = (chunk) => ArrayBuffer.isView(chunk) && acceptedLengths.has(chunk) &&
    (chunk.byteLength !== acceptedLengths.get(chunk) || chunk.buffer.detached === true);
  const resizeError = () => {
    const error = new TypeError('The buffer view was resized or detached after it was accepted');
    error.code = 'ERR_INVALID_STATE';
    return error;
  };
  const batchChanged = (batch) => (Array.isArray(batch) ? batch.some(viewChanged) : viewChanged(batch));
  // stream/iter iteration results are null-prototype records, as in Node.
  const iterResult = (value, done) => { const record = Object.create(null); record.value = value; record.done = done; return record; };
  // WebIDL conversions shared by every writer. A chunk that is not byte-like
  // is String()-converted (a Symbol is rejected); writev takes any non-string
  // sequence; per-write options are a dictionary. Errors are synchronous.
  const chunkTypeError = () => {
    const error = new TypeError('The "chunk" argument must be of type string or an instance of ArrayBuffer, ArrayBufferView, or SharedArrayBuffer');
    error.code = 'ERR_INVALID_ARG_TYPE'; return error;
  };
  const convertChunk = (value) => {
    if (typeof value === 'string' || value instanceof Uint8Array || ArrayBuffer.isView(value) ||
        value instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer) return value;
    if (typeof value === 'symbol') throw chunkTypeError();
    return String(value);
  };
  const convertChunks = (values) => {
    if (values === null || (typeof values !== 'object' && typeof values !== 'function') ||
        typeof values[Symbol.iterator] !== 'function') throw chunkTypeError();
    return Array.from(values, convertChunk);
  };
  const writeOptionsOf = (options) => {
    if (options === undefined || options === null) return undefined;
    if (typeof options !== 'object' && typeof options !== 'function') {
      const error = new TypeError('The "options" argument must be of type object');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    return options;
  };
  const describeReceived = (value) => {
    if (value === null) return 'null';
    if (value === undefined) return 'undefined';
    if (typeof value === 'object' || typeof value === 'function') {
      const name = value.constructor && value.constructor.name;
      return name ? `an instance of ${name}` : 'an instance of Object';
    }
    return `type ${typeof value} (${typeof value === 'string' ? `'${value}'` : String(value)})`;
  };
  // A classic stream argument is admitted as an instance of its class or as a
  // duck that provides every required method; otherwise ERR_INVALID_ARG_TYPE.
  const admitStreamLike = (value, ctor, required, argument, className) => {
    if (typeof ctor === 'function' && value instanceof ctor) return;
    if (value && (typeof value === 'object' || typeof value === 'function') &&
        required.every((name) => typeof value[name] === 'function')) return;
    const error = new TypeError(`The "${argument}" argument must be an instance of ${className}. Received ${describeReceived(value)}`);
    error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
  };
  const fromSource = globalThis.__cruft_stream_iter_from_source;
  const fromSyncSource = globalThis.__cruft_stream_iter_from_sync_source;
  const pullSyncTransforms = globalThis.__cruft_stream_iter_pull_sync_source;
  // Resolved at call time: the async pull pipeline is installed later in this script.
  const pullTransforms = (...args) => globalThis.__cruft_stream_iter_pull(...args);
  const coerceBudget = (options) => {
    if (options.budget === undefined) return undefined;
    let value;
    try { value = Number(options.budget); } catch (_) { value = 0; }
    value = Number.isFinite(value) ? Math.trunc(value) : 0;
    if (value < 1 || value > Number.MAX_SAFE_INTEGER) {
      const error = new RangeError('The "budget" option is out of range');
      error.code = 'ERR_OUT_OF_RANGE'; throw error;
    }
    return value;
  };
  const optionSignal = (options) => {
    if (!options || options.signal === undefined) return undefined;
    const signal = options.signal;
    if (!signal || typeof signal !== 'object' ||
        typeof signal.addEventListener !== 'function' ||
        typeof signal.removeEventListener !== 'function' ||
        typeof signal.aborted !== 'boolean') {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    return signal;
  };
  const push = function push(...args) {
    const transform = typeof args[0] === 'function' ? args[0] : null;
    if (args.length > 1 && !transform) {
      const error = new TypeError('The "transform" argument must be a function');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const options = transform ? args[1] || {} : args[0] || {};
    const requestedBudget = coerceBudget(options);
    const budget = requestedBudget === undefined ? 65536 : requestedBudget;
    const policy = backpressurePolicy(options, ['strict', 'unbounded', 'drop-oldest', 'drop-newest'], 'block');
    const state = { queue: [], pending: [], readers: [], drainers: [], enders: [], ended: false, eofObserved: false, closed: false, errored: false, error: undefined, retainedBytes: 0, totalBytes: 0 };
    const byteLike = (value) => typeof value === 'string' || value instanceof Uint8Array ||
      ArrayBuffer.isView(value) || value instanceof ArrayBuffer ||
      typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer;
    const invalidChunk = () => {
      const error = new TypeError('Chunk must be a string or byte view');
      error.code = 'ERR_INVALID_ARG_TYPE'; return error;
    };
    const abortError = () => {
      const error = new Error('The operation was aborted');
      error.name = 'AbortError';
      return error;
    };
    const batchBytes = (batch) => batch.reduce((n, chunk) => n + acceptedBytes(chunk), 0);
    const enqueue = (batch) => { state.queue.push(batch); state.retainedBytes += batchBytes(batch); state.totalBytes += batchBytes(batch); };
    // A queued batch whose view changed since it was accepted fails the stream.
    const deliver = () => {
      const batch = dequeue();
      if (!batchChanged(batch)) return batch;
      state.error = resizeError(); state.errored = true; state.ended = true;
      state.queue.length = 0; state.retainedBytes = 0;
      return undefined;
    };
    const dequeue = () => { const batch = state.queue.shift(); state.retainedBytes -= batchBytes(batch); return batch; };
    const settle = () => {
      if (state.errored) {
        while (state.readers.length) state.readers.shift().reject(state.error);
        while (state.pending.length) state.pending.shift().reject(state.error);
        while (state.drainers.length) state.drainers.shift().reject(state.error);
        while (state.enders.length) state.enders.shift().reject(state.error);
        return;
      }
      if (state.closed) {
        while (state.pending.length) state.pending.shift().reject(invalidState());
      }
      while (state.readers.length && state.queue.length) {
        const value = deliver();
        if (state.errored) { settle(); return; }
        state.readers.shift().resolve({ value, done: false });
      }
      while (state.pending.length && state.retainedBytes < budget && !state.closed) {
        const entry = state.pending.shift();
        // A pending write whose view changed before it was committed is
        // rejected on its own; the stream continues.
        if (batchChanged(entry.batch)) { entry.reject(resizeError()); continue; }
        enqueue(entry.batch);
        entry.resolve();
      }
      if (state.ended && state.queue.length === 0) {
        if (state.readers.length) state.eofObserved = true;
        while (state.readers.length) state.readers.shift().resolve({ value: undefined, done: true });
        if (state.eofObserved) while (state.enders.length) state.enders.shift().resolve(state.totalBytes);
      }
      if (state.closed) {
        while (state.drainers.length) state.drainers.shift().resolve(false);
      } else if (state.retainedBytes < budget) {
        while (state.drainers.length) state.drainers.shift().resolve(true);
      }
    };
    const accept = (batch, synchronous) => {
      if (state.ended || state.closed || state.errored) return false;
      if (transform) {
        batch = transform(batch);
        if (batch === null) { state.ended = true; settle(); return false; }
      }
      acceptBatch(batch);
      const bytes = batchBytes(batch);
      if (bytes === 0) return true;
      if (state.readers.length) {
        state.readers.shift().resolve({ value: batch, done: false });
        state.totalBytes += bytes;
        return true;
      }
      if (state.retainedBytes < budget) { enqueue(batch); return true; }
      if (policy === 'strict') return false;
      if (policy === 'drop-oldest') { dequeue(); enqueue(batch); return true; }
      if (policy === 'drop-newest') return true;
      return false;
    };
    const readable = {
      next() {
        if (state.errored) return Promise.reject(state.error);
        if (state.queue.length) {
          const value = deliver();
          settle();
          if (state.errored) return Promise.reject(state.error);
          return Promise.resolve({ value, done: false });
        }
        if (state.ended) { state.eofObserved = true; settle(); return Promise.resolve({ value: undefined, done: true }); }
        const wait = deferred(); state.readers.push(wait); return wait.promise;
      },
      return() { state.closed = true; state.ended = true; state.queue.length = 0; state.retainedBytes = 0; settle(); return Promise.resolve({ value: undefined, done: true }); },
      throw(error) {
        // A consumer's throw() rejects with its own reason but never replaces
        // a failure the writer already recorded.
        if (state.errored) return Promise.reject(error);
        state.error = error;
        state.errored = true;
        state.closed = true;
        state.ended = true;
        state.queue.length = 0; state.retainedBytes = 0;
        settle();
        return Promise.reject(state.error);
      },
    };
    readable[Symbol.asyncIterator] = function() { return this; };
    const writer = {
      __cruft_stream_iter_push_writer: true,
      get desiredSize() { return state.ended || state.closed || state.errored ? null : Math.max(0, budget - state.retainedBytes); },
      get canWrite() { return state.ended || state.closed || state.errored ? null : state.retainedBytes < budget; },
      writeSync(value) {
        value = convertChunk(value);
        const ok = accept([encode(value)], true); settle(); return ok;
      },
      write(value, writeOptions) {
        value = convertChunk(value);
        writeOptions = writeOptionsOf(writeOptions);
        const signal = optionSignal(writeOptions);
        // A failed writer reports its failure before any operation signal.
        if (state.errored) return Promise.reject(state.error);
        if (signal && signal.aborted) return Promise.reject(signal.reason);
        if (state.ended || state.closed) return Promise.reject(invalidState());
        const batch = acceptBatch([encode(value)]);
        if (state.retainedBytes < budget || state.readers.length || policy === 'drop-oldest' || policy === 'drop-newest') {
          accept(batch, false); settle(); return Promise.resolve();
        }
        if (policy === 'strict' && state.pending.length >= 1) return Promise.reject(invalidState());
        const wait = deferred();
        const entry = { batch, resolve: wait.resolve, reject: wait.reject };
        state.pending.push(entry);
        if (signal) signal.addEventListener('abort', () => {
          const index = state.pending.indexOf(entry);
          if (index >= 0) { state.pending.splice(index, 1); wait.reject(signal.reason); }
        }, { once: true });
        return wait.promise;
      },
      writevSync(values) {
        values = convertChunks(values);
        const ok = accept(Array.from(values, encode), true); settle(); return ok;
      },
      writev(values, writeOptions) {
        values = convertChunks(values);
        const signal = optionSignal(writeOptions);
        // A failed writer reports its failure before any operation signal.
        if (state.errored) return Promise.reject(state.error);
        if (signal && signal.aborted) return Promise.reject(signal.reason);
        if (state.ended || state.closed) return Promise.reject(invalidState());
        const batch = acceptBatch(Array.from(values, encode));
        if (state.retainedBytes < budget || state.readers.length || policy === 'drop-oldest' || policy === 'drop-newest') {
          accept(batch, false); settle(); return Promise.resolve();
        }
        const wait = deferred(); state.pending.push({ batch, resolve: wait.resolve, reject: wait.reject }); return wait.promise;
      },
      __cruft_stream_iter_ondrain() {
        if (state.ended || state.closed || state.errored) return null;
        if (state.retainedBytes < budget) return Promise.resolve(true);
        const wait = deferred(); state.drainers.push(wait); return wait.promise;
      },
      endSync() { if (state.ended) return state.totalBytes; state.ended = true; const result = state.queue.length ? -1 : state.totalBytes; settle(); return result; },
      end(endOptions) {
        const signal = optionSignal(endOptions);
        // A failed writer reports its failure before any operation signal.
        if (state.errored || state.closed) return Promise.reject(state.errored ? state.error : invalidState());
        if (signal && signal.aborted) return Promise.reject(signal.reason);
        if (!state.ended) this.endSync();
        if (state.queue.length === 0) return Promise.resolve(state.totalBytes);
        const wait = deferred();
        const abort = () => {
          const index = state.enders.indexOf(wait);
          if (index >= 0) state.enders.splice(index, 1);
          wait.reject(signal.reason || abortError());
        };
        if (signal) signal.addEventListener('abort', abort, { once: true });
        state.enders.push(wait); return wait.promise;
      },
      // An ended writer whose data the consumer has not yet drained can still
      // be failed; only a writer whose end the consumer observed is final.
      fail(error) { if (state.errored || state.eofObserved || (state.ended && state.queue.length === 0)) return; state.error = error; state.errored = true; state.ended = true; state.queue.length = 0; state.retainedBytes = 0; settle(); },
    };
    writer[Symbol.asyncDispose] = function() { return state.ended ? writer.end().then(() => undefined) : (writer.fail(), Promise.resolve()); };
    writer[Symbol.dispose] = function() { writer.fail(); };
    if (options.signal) {
      const abort = () => writer.fail(options.signal.reason);
      if (options.signal.aborted) abort(); else options.signal.addEventListener('abort', abort, { once: true });
    }
    return { writer, readable };
  };
  globalThis.__cruft_stream_iter_push = push;
  globalThis.__cruft_stream_iter_duplex = function duplex(options) {
    options = options || {};
    if (typeof options !== 'object') {
      const error = new TypeError('The "options" argument must be an object');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    for (const name of ['a', 'b']) {
      if (options[name] !== undefined && (options[name] === null || typeof options[name] !== 'object')) {
        const error = new TypeError(`The "${name}" option must be an object`);
        error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
      }
    }
    const aOptions = options.a ? Object.assign({}, options, options.a) : options;
    const bOptions = options.b ? Object.assign({}, options, options.b) : options;
    const aToB = push(aOptions);
    const bToA = push(bOptions);
    let aClosing = null;
    let bClosing = null;
    const closeA = () => {
      if (aClosing) return aClosing;
      // Peer terminalization is deliberately not part of A's settlement:
      // B may close successfully after A's writer has failed.
      bToA.writer.endSync();
      aClosing = aToB.writer.end().then(() => undefined);
      return aClosing;
    };
    const closeB = () => {
      if (bClosing) return bClosing;
      aToB.writer.endSync();
      bClosing = bToA.writer.end().then(() => undefined);
      return bClosing;
    };
    const a = {
      writer: aToB.writer,
      readable: bToA.readable,
      close: closeA,
    };
    const b = {
      writer: bToA.writer,
      readable: aToB.readable,
      close: closeB,
    };
    return [a, b];
  };
  globalThis.__cruft_stream_iter_ondrain = function ondrain(value) {
    if (value && typeof value.__cruft_stream_iter_ondrain === 'function') return value.__cruft_stream_iter_ondrain();
    const protocol = value && value[Symbol.for('Stream.drainableProtocol')];
    return typeof protocol === 'function' ? protocol.call(value) : null;
  };
  globalThis.__cruft_stream_iter_tap = function tap(observer) {
    if (typeof observer !== 'function') throw new TypeError('stream/iter tap observer must be a function');
    return async function(chunks) { await observer(chunks); return chunks; };
  };
  globalThis.__cruft_stream_iter_pull = function pull() {
    const values = Array.from(arguments);
    const readable = values.shift();
    let options = {};
    const candidate = values[values.length - 1];
    // A trailing dictionary that is not a stateful transform is the options.
    if (values.length && candidate && typeof candidate === 'object' &&
        typeof candidate.transform !== 'function') options = values.pop();
    if (options.signal && (typeof options.signal !== 'object' ||
        typeof options.signal.addEventListener !== 'function' ||
        typeof options.signal.aborted !== 'boolean')) {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const transforms = values.length ? values : [(chunks) => chunks];
    // Each stateful transform's method is read exactly once, here, and the
    // snapshot is what runs (with the descriptor as its receiver).
    const statefulMethods = new Map();
    for (const transform of transforms) {
      if (typeof transform === 'function') continue;
      const method = transform ? transform.transform : undefined;
      if (typeof method !== 'function') throw new TypeError('stream/iter pull transform must be a function');
      statefulMethods.set(transform, method);
    }
    const normalizeBatch = (value) => {
      if (value === null) return null;
      if (Array.isArray(value)) return value;
      if (typeof value === 'string' || value instanceof Uint8Array || ArrayBuffer.isView(value) ||
          value instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer) return [encode(value)];
      if (value && typeof value[Symbol.iterator] === 'function') return Array.from(value, encode);
      const error = new TypeError('stream/iter transform output must be byte-like');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    };
    // The source is normalized when pull() is called (a protocol method runs
    // now; its iterator is created lazily on the first read). A source that is
    // not streamable throws here, synchronously.
    const normalized = fromSource(readable);
    const userSignal = options.signal;
    // A user signal's reason is never undefined in Node (abort() supplies an
    // AbortError); map an undefined reason to one.
    const userReason = () => (userSignal.reason !== undefined ? userSignal.reason : abortError());
    const controller = new AbortController();
    // The transforms' signal is aborted with the pipeline's failure value,
    // exactly (even undefined/null), as Node's internal abort exposes it.
    const abortWith = (reason) => {
      if (controller.signal.aborted) return;
      controller.abort(reason);
    };
    // The source iterator is held explicitly so return() and abort reach it
    // even while a pull from it is still pending.
    let sourceIterator = null;
    const getSource = () => sourceIterator || (sourceIterator = normalized[Symbol.asyncIterator]());
    const closeSource = () => {
      // Before any read, the normalized wrapper has not started iterating the
      // original source, so close the original source's own iterator (this is
      // how a transformed push/broadcast/share consumer detaches).
      let iterator = sourceIterator;
      if (!iterator) {
        iterator = normalized !== readable && readable && typeof readable[Symbol.asyncIterator] === 'function'
          ? readable[Symbol.asyncIterator]() : getSource();
      }
      if (typeof iterator.return === 'function') {
        try { Promise.resolve(iterator.return()).catch(() => {}); } catch (_) {}
      }
    };
    const sourceOf = async function*() {
      const iterator = getSource();
      for (;;) {
        const step = await iterator.next();
        if (step.done) return;
        yield normalizeBatch(step.value);
      }
    };
    const withFlush = async function*(source) {
      for await (const batch of source) {
        if (controller.signal.aborted) throw controller.signal.reason;
        yield batch;
      }
      if (controller.signal.aborted) throw controller.signal.reason;
      yield null;
    };
    const stateless = async function*(source, transform) {
      for await (const batch of source) {
        if (controller.signal.aborted) throw controller.signal.reason;
        const value = await transform(batch, { signal: controller.signal });
        if (value && typeof value[Symbol.asyncIterator] === 'function') {
          for await (const part of value) yield normalizeBatch(part);
        } else if (value !== null) yield normalizeBatch(value);
      }
      if (controller.signal.aborted) throw controller.signal.reason;
      const value = await transform(null, { signal: controller.signal });
      if (value && typeof value[Symbol.asyncIterator] === 'function') {
        for await (const part of value) yield normalizeBatch(part);
      } else if (value !== null) yield normalizeBatch(value);
    };
    // Stateful transform output: `null` means no output (a forwarded flush
    // signal included); every other value is normalized to a batch.
    const stateful = async function*(output) {
      for await (const value of output) {
        if (value !== null) yield normalizeBatch(value);
      }
    };
    const pipeline = (async function*() {
      let current = sourceOf();
      try {
        for (const transform of transforms) {
          if (typeof transform === 'function') current = stateless(current, transform);
          else current = stateful(statefulMethods.get(transform).call(transform, withFlush(current), { signal: controller.signal }));
        }
        for await (const batch of current) {
          if (controller.signal.aborted) throw controller.signal.reason;
          if (batch !== null) yield normalizeBatch(batch);
        }
      } catch (error) {
        abortWith(error);
        throw error;
      } finally {
        controller.abort();
      }
    })();
    // An already-aborted signal: the source was still normalized above; every
    // read rejects with the signal's reason and the source is never read.
    if (userSignal && userSignal.aborted) {
      const reason = userReason();
      return {
        next() { return Promise.reject(reason); },
        return() { return Promise.resolve(iterResult(undefined, true)); },
        throw(error) { return Promise.reject(error); },
        [Symbol.asyncIterator]() { return this; },
      };
    }
    // The public iterator settles independently of the pipeline: an abort or
    // return() rejects pending reads at once (a pending source next() cannot
    // hold them), and a failure is sticky for every later read.
    let terminal = null;
    const pending = new Set();
    const fail = (reason) => {
      if (terminal) return;
      terminal = { failed: true, reason };
      abortWith(reason);
      for (const reject of pending) reject(reason);
      pending.clear();
      closeSource();
    };
    if (userSignal) userSignal.addEventListener('abort', () => fail(userReason()), { once: true });
    return {
      next() {
        if (terminal) return terminal.failed ? Promise.reject(terminal.reason) : Promise.resolve({ value: undefined, done: true });
        return new Promise((resolve, reject) => {
          pending.add(reject);
          pipeline.next().then((step) => {
            if (!pending.delete(reject)) return;
            if (step.done && !terminal) terminal = { failed: false };
            resolve(step);
          }, (error) => {
            if (!pending.delete(reject)) return;
            // A pipeline error rejects this read; afterwards the iterator is
            // done, as an async generator is (only an abort is sticky).
            if (!terminal) { terminal = { failed: false }; closeSource(); }
            reject(error);
          });
        });
      },
      return() {
        if (!terminal) {
          terminal = { failed: false };
          const reason = abortError();
          for (const reject of pending) reject(reason);
          pending.clear();
          abortWith(reason);
          closeSource();
        }
        return Promise.resolve({ value: undefined, done: true });
      },
      throw(error) {
        fail(error);
        return Promise.reject(error);
      },
      [Symbol.asyncIterator]() { return this; },
    };
  };
  globalThis.__cruft_stream_iter_from_writable = function fromWritable(writable, options) {
    options = options || {};
    admitStreamLike(writable, globalThis.stream && globalThis.stream.Writable,
      ['write', 'end', 'destroy', 'on', 'removeListener'], 'writable', 'Writable');
    if (writable._writableState && writable._writableState.objectMode) {
      const error = new TypeError('The "writable" argument must be a byte-mode Writable'); error.code = 'ERR_INVALID_STATE'; throw error;
    }
    const policyOf = (candidate) => backpressurePolicy(candidate, ['strict', 'unbounded', 'drop-newest'], 'strict');
    const requestedPolicy = policyOf(options);
    if (writable.__cruft_stream_iter_writer) {
      writable.__cruft_stream_iter_writer.__cruft_stream_iter_set_backpressure(requestedPolicy);
      return writable.__cruft_stream_iter_writer;
    }
    let policy = requestedPolicy;
    const bytes = (value) => typeof value === 'string' ? new TextEncoder().encode(value).byteLength : value && value.byteLength;
    const invalid = () => { const error = new TypeError('Chunk must be a string or Uint8Array'); error.code = 'ERR_INVALID_ARG_TYPE'; return error; };
    const abort = () => { const error = new Error('The operation was aborted'); error.name = 'AbortError'; return error; };
    const writeAfterEnd = () => { const error = new TypeError('write after end'); error.code = 'ERR_STREAM_WRITE_AFTER_END'; return error; };
    // The adapter tracks the Writable's terminal state as one state machine:
    // error (sync or async) rejects the triggering write, everything queued,
    // and end(); 'finish' (or writableFinished at 'close') completes end();
    // a 'close' without finishing is premature (AbortError). Terminal
    // listeners live only while there is something to observe.
    const st = { total: 0, pressured: false, bufferedBytes: 0, error: null, failReason: undefined,
      done: false, ended: false, finished: false };
    const queue = [];
    let drainers = [];
    let endWaiters = [];
    const hwm = () => typeof writable.writableHighWaterMark === 'number' ? writable.writableHighWaterMark : 16384;
    let attached = false;
    let drainArmed = false;
    const onDrain = () => {
      drainArmed = false;
      // A 'drain' after the Writable was ended externally can commit nothing:
      // queued writes reject and drain waiters settle false.
      if (writable.writableEnded && !st.ended && !st.endAfterFlush) {
        while (queue.length) queue.shift().reject(abort());
        const waiting = drainers; drainers = [];
        for (const d of waiting) d.resolve(false);
        return;
      }
      st.pressured = false; st.bufferedBytes = 0;
      flushQueue();
      if (!st.pressured) { const waiting = drainers; drainers = []; for (const d of waiting) d.resolve(true); }
      else armDrain();
    };
    const armDrain = () => { if (!drainArmed) { drainArmed = true; writable.once('drain', onDrain); } };
    const detach = () => {
      if (attached) {
        attached = false;
        writable.removeListener('error', onError);
        writable.removeListener('finish', onFinish);
        writable.removeListener('close', onClose);
      }
      if (drainArmed) { drainArmed = false; writable.removeListener('drain', onDrain); }
    };
    const settleTerminal = () => {
      const waiting = drainers; drainers = [];
      const enders = endWaiters; endWaiters = [];
      if (st.errored) {
        while (queue.length) queue.shift().reject(st.error);
        for (const d of waiting) d.reject(st.error);
        for (const e of enders) e.reject(st.error);
      } else if (st.finished) {
        while (queue.length) queue.shift().reject(abort());
        for (const d of waiting) d.resolve(false);
        for (const e of enders) e.resolve(st.total);
      }
      detach();
    };
    function onError(error) { if (!st.errored) { st.errored = true; st.error = error; } settleTerminal(); }
    function onFinish() { st.finished = true; settleTerminal(); }
    function onClose() {
      if (!st.finished && writable.writableFinished) st.finished = true;
      if (!st.finished && !st.errored) { st.errored = true; st.error = writable.errored || abort(); }
      settleTerminal();
    }
    const initiallyErrored = writable.errored || writable._writableState && writable._writableState.errored || null;
    if (initiallyErrored) {
      // Detected synchronously; keep a 'close' listener until the Writable closes.
      st.errored = true; st.error = initiallyErrored;
      writable.once('close', () => detach());
    } else if (writable.destroyed || writable.writableFinished || writable.writableEnded) {
      st.done = true; st.finished = true;
    } else {
      attached = true;
      writable.on('error', onError);
      writable.on('finish', onFinish);
      writable.on('close', onClose);
    }
    const precheck = () => {
      if (st.failed) throw st.failReason;
      if (st.errored) throw st.error;
      // destroy(err) records the error synchronously, before its 'error' event.
      if (writable.errored) throw writable.errored;
      if (st.done || st.ended || st.finished || writable.destroyed) throw writeAfterEnd();
    };
    // Commit one chunk to the Writable; an error it emits synchronously, or
    // throws, rejects this write.
    const commit = (value, length) => {
      const accepted = writable.write(value);
      if (st.errored) throw st.error;
      st.total += length; st.bufferedBytes += length;
      if (accepted === false || st.bufferedBytes >= hwm()) st.pressured = true;
      return accepted;
    };
    // A multi-chunk operation is corked so the Writable receives it as one
    // batch (one writev call, one callback), as a single operation should.
    const commitAll = (values, lengths) => {
      const cork = values.length > 1 && typeof writable.cork === 'function' && typeof writable.uncork === 'function';
      if (cork) writable.cork();
      let accepted;
      try {
        for (let i = 0; i < values.length; i++) accepted = commit(values[i], lengths[i]);
      } finally {
        if (cork) writable.uncork();
      }
      return accepted;
    };
    function flushQueue() {
      while (queue.length) {
        if (st.errored || (writable.writableEnded && !st.endAfterFlush)) return;
        const item = queue.shift();
        let accepted;
        try {
          accepted = commitAll(item.values, item.lengths);
        } catch (error) { item.reject(error); if (st.errored) return; continue; }
        item.resolve(true);
        if (accepted === false) { st.pressured = true; armDrain(); return; }
      }
      if (st.endAfterFlush && !st.errored) endWritable();
    }
    // One write or writev is one operation: its chunks commit (or queue)
    // together, and a queued writev occupies a single strict slot.
    const writeOperation = (values, signal) => {
      const lengths = values.map(bytes);
      precheck();
      // A pre-aborted operation signal rejects without committing anything.
      if (signal && signal.aborted) throw signal.reason;
      // While the Writable is backpressured: 'unbounded' queues any number of
      // writes; 'strict' admits exactly one pending operation and rejects the
      // next; 'drop-newest' discards. Queued writes flush, in order, on drain.
      if (st.pressured || queue.length) {
        if (policy === 'drop-newest') return true;
        if (policy === 'strict' && queue.length >= 1) {
          const error = new RangeError('Writable is backpressured'); error.code = 'ERR_INVALID_STATE'; throw error;
        }
        return new Promise((resolve, reject) => {
          const item = { values, lengths, resolve, reject };
          queue.push(item);
          armDrain();
          // Aborting a queued write removes it (freeing strict's single slot).
          if (signal) signal.addEventListener('abort', () => {
            const index = queue.indexOf(item);
            if (index >= 0) { queue.splice(index, 1); reject(signal.reason); }
          }, { once: true });
        });
      }
      commitAll(values, lengths);
      return true;
    };
    const writeOne = (value, signal) => writeOperation([convertChunk(value)], signal);
    const waitForDrain = () => new Promise((resolve, reject) => { drainers.push({ resolve, reject }); armDrain(); });
    // End the Writable once nothing is queued in the adapter. A throwing end()
    // records the failure, attempts destroy, and settles every waiter.
    function endWritable() {
      st.endAfterFlush = false;
      try {
        writable.end();
      } catch (error) {
        if (!st.errored) { st.errored = true; st.error = error; }
        try { writable.destroy(error); } catch (_) {}
        settleTerminal();
      }
    }
    const writer = {
      get desiredSize() {
        if (st.errored || st.failed || st.done || st.ended || st.finished || writable.destroyed) return null;
        return Math.max(0, hwm() - st.bufferedBytes);
      },
      get canWrite() { const size = this.desiredSize; return size === null ? null : size > 0; },
      write(value, writeOptions) {
        // Conversion errors are synchronous; writer-state errors reject.
        value = convertChunk(value);
        const signal = optionSignal(writeOptionsOf(writeOptions));
        try { return Promise.resolve(writeOne(value, signal)); } catch (error) { return Promise.reject(error); }
      },
      writeSync(value) {
        value = convertChunk(value);
        const length = bytes(value);
        precheck();
        commit(value, length);
        return false;
      },
      writev(values, writeOptions) {
        values = convertChunks(values);
        const signal = optionSignal(writeOptionsOf(writeOptions));
        if (values.length === 0) return Promise.resolve(true);
        try { return Promise.resolve(writeOperation(values, signal)).then(() => true); } catch (error) { return Promise.reject(error); }
      },
      writevSync(values) { values = convertChunks(values); for (const value of values) this.writeSync(value); return false; },
      endSync() { return -1; },
      end(endOptions) {
        // Option conversion errors are synchronous, as for write()/writev().
        const signal = optionSignal(writeOptionsOf(endOptions));
        return endAfterValidation(signal);
      },
      async __cruft_stream_iter_end_validated(signal) {
        if (st.failed) throw st.failReason;
        if (st.errored) throw st.error;
        if (writable.errored) throw writable.errored;
        if (signal && signal.aborted) throw signal.reason;
        if (st.finished || st.done) return st.total;
        const settled = new Promise((resolve, reject) => { endWaiters.push({ resolve, reject }); });
        // When end() throws below, its rejection is reported through that throw;
        // the internal settled promise must not surface as an unhandled rejection.
        settled.catch(() => {});
        if (!st.ended) {
          st.ended = true;
          if (queue.length) st.endAfterFlush = true;
          else endWritable();
        }
        if (st.errored) throw st.error;
        if (!signal) return settled;
        // The Writable's own end() may abort the signal synchronously.
        if (signal.aborted) throw signal.reason;
        return new Promise((resolve, reject) => {
          const onAbort = () => reject(signal.reason);
          signal.addEventListener('abort', onAbort, { once: true });
          settled.then((v) => { signal.removeEventListener('abort', onAbort); resolve(v); },
            (e) => { signal.removeEventListener('abort', onAbort); reject(e); });
        });
      },
      fail(reason) {
        if (st.failed) return;
        st.failed = true;
        st.failReason = reason;
        while (queue.length) queue.shift().reject(st.failReason);
        const waiting = drainers; drainers = [];
        for (const d of waiting) d.reject(st.failReason);
        // A pending end() (e.g. waiting on final()) settles with the fail reason.
        const enders = endWaiters; endWaiters = [];
        for (const e of enders) e.reject(st.failReason);
        detach();
        // destroy(falsy) would mean "no error": a falsy reason is wrapped in
        // ERR_FALSY_VALUE_REJECTION carrying the original value, as Node does.
        let destroyError = reason;
        if (!reason) {
          destroyError = new Error('Promise was rejected with falsy value');
          destroyError.code = 'ERR_FALSY_VALUE_REJECTION';
          destroyError.reason = reason;
        }
        writable.destroy(destroyError);
      },
      __cruft_stream_iter_set_backpressure(nextPolicy) { policy = nextPolicy; },
      __cruft_stream_iter_ondrain() { return this.desiredSize === null ? null : (this.desiredSize > 0 && !st.pressured) ? true : waitForDrain(); },
    };
    // Disposing the writer fails it with an undefined reason (as push and
    // broadcast do): pending operations reject with exactly undefined.
    writer[Symbol.dispose] = () => writer.fail(undefined);
    writer[Symbol.asyncDispose] = async () => writer[Symbol.dispose]();
    const endAfterValidation = (signal) => writer.__cruft_stream_iter_end_validated(signal);
    writable.__cruft_stream_iter_writer = writer;
    return writer;
  };
  // fromReadable(readable): a classic Readable (or complete duck) as a
  // stream/iter async source, normalized through from().
  globalThis.__cruft_stream_iter_from_readable = function fromReadable(readable) {
    admitStreamLike(readable, globalThis.stream && globalThis.stream.Readable,
      ['read', 'pipe', 'destroy', 'on', 'removeListener'], 'readable', 'Readable');
    return fromSource(readable);
  };
  globalThis.__cruft_stream_iter_to_writable = function toWritable(writer) {
    if (!writer || typeof writer.write !== 'function') {
      const error = new TypeError('The "writer" argument must provide write()');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const Writable = globalThis.stream && globalThis.stream.Writable;
    if (typeof Writable !== 'function') {
      const error = new TypeError('classic Writable is unavailable'); error.code = 'ERR_INVALID_STATE'; throw error;
    }
    const options = {
      // A bounded high-water mark (Node's 64 KiB), so the classic wrapper
      // applies real backpressure instead of buffering without limit.
      highWaterMark: 65536,
      write(chunk, _encoding, callback) {
        const writer = this.__cruft_stream_iter_writer;
        writer.__cruft_stream_iter_pending_callback = callback;
        if (typeof writer.writeSync === 'function') {
          // A throwing writeSync is the write's error; it does not fall back.
          let accepted;
          try { accepted = writer.writeSync(chunk); } catch (error) { queueMicrotask(() => callback(error)); return; }
          if (accepted) { queueMicrotask(() => callback()); return; }
        }
        let result;
        try { result = writer.write(chunk); } catch (error) { queueMicrotask(() => callback(error)); return; }
        Promise.resolve(result).then(() => callback(), callback);
      },
      final(callback) {
        const writer = this.__cruft_stream_iter_writer;
        writer.__cruft_stream_iter_pending_callback = callback;
        if (typeof writer.endSync === 'function') {
          // A throwing endSync is the final error; a negative result falls back to end().
          let ended;
          try { ended = writer.endSync(); } catch (error) { queueMicrotask(() => callback(error)); return; }
          if (ended >= 0) { queueMicrotask(() => callback()); return; }
        }
        if (typeof writer.end !== 'function') { queueMicrotask(() => callback()); return; }
        let result;
        try { result = writer.end(); } catch (error) { queueMicrotask(() => callback(error)); return; }
        Promise.resolve(result).then(() => callback(), callback);
      },
      // Destroy forwards to fail() (called with no arguments on a clean
      // destroy), else Symbol.dispose, else Symbol.asyncDispose; destruction
      // completes only once an async dispose settles, and a dispose failure
      // becomes the destroy error.
      destroy(error, callback) {
        const writer = this.__cruft_stream_iter_writer;
        if (typeof writer.fail === 'function') {
          try { if (error) writer.fail(error); else writer.fail(); } catch (_) {}
          callback(error);
          return;
        }
        const dispose = writer[Symbol.dispose];
        if (typeof dispose === 'function') {
          try { dispose.call(writer); } catch (disposeError) { callback(disposeError); return; }
          callback(error);
          return;
        }
        const asyncDispose = writer[Symbol.asyncDispose];
        if (typeof asyncDispose === 'function') {
          let settled;
          try { settled = asyncDispose.call(writer); } catch (disposeError) { callback(disposeError); return; }
          Promise.resolve(settled).then(() => callback(error), (disposeError) => callback(disposeError));
          return;
        }
        callback(error);
      },
    };
    if (typeof writer.writev === 'function') {
      options.writev = function(entries, callback) {
        const writer = this.__cruft_stream_iter_writer;
        writer.__cruft_stream_iter_pending_callback = callback;
        const chunks = entries.map((entry) => entry.chunk);
        let syncAccepted = false;
        if (typeof writer.writevSync === 'function') {
          try {
            const result = writer.writevSync(chunks);
            syncAccepted = result || writer.__cruft_stream_iter_push_writer === true;
          } catch (_) {}
        }
        if (syncAccepted) {
          queueMicrotask(() => callback());
        }
        if (!syncAccepted) {
          let result;
          try { result = writer.writev(chunks); } catch (error) { queueMicrotask(() => callback(error)); return; }
          Promise.resolve(result).then(() => callback(), callback);
        }
      };
    }
    const writable = new Writable(options);
    // Native Writable callbacks can outlive this adapter call. Keep the
    // iterator writer reachable from the classic carrier across that boundary.
    writable.__cruft_stream_iter_writer = writer;
    if (typeof writer.writev !== 'function') writable._writev = null;
    return writable;
  };
  globalThis.__cruft_stream_iter_merge = function merge(...values) {
    let options = {};
    const candidate = values[values.length - 1];
    if (candidate && typeof candidate === 'object' && 'signal' in candidate &&
        typeof candidate[Symbol.asyncIterator] !== 'function' && typeof candidate[Symbol.iterator] !== 'function') options = values.pop();
    const abortError = () => { const error = new Error('The operation was aborted'); error.name = 'AbortError'; return error; };
    const normalizeBatch = (value) => Array.isArray(value) ? value.map(encode) : [encode(value)];
    const normalize = async function* (source) {
      if (source && typeof source[Symbol.for('Stream.toAsyncStreamable')] === 'function') source = await source[Symbol.for('Stream.toAsyncStreamable')]();
      else if (source && typeof source[Symbol.for('Stream.toStreamable')] === 'function') source = source[Symbol.for('Stream.toStreamable')]();
      if (source && typeof source[Symbol.asyncIterator] === 'function') { for await (const batch of source) yield normalizeBatch(batch); return; }
      if (source && typeof source[Symbol.iterator] === 'function' && typeof source !== 'string') { for (const batch of source) yield normalizeBatch(batch); return; }
      yield normalizeBatch(source);
    };
    return (async function* () {
      const iterators = values.map((source) => normalize(source)[Symbol.asyncIterator]());
      const pull = (iterator) => iterator.next().then((item) => ({ item }), (error) => ({ error }));
      const pending = iterators.map(pull);
      try {
        for (let index = 0; index < iterators.length; index++) {
          const iterator = iterators[index];
          while (true) {
            if (options.signal && options.signal.aborted) throw abortError();
            const result = await pending[index];
            if (result.error) throw result.error;
            const item = result.item;
            if (item.done) break;
            pending[index] = pull(iterator);
            yield item.value;
          }
        }
      } finally {
        await Promise.all(iterators.map((iterator) => typeof iterator.return === 'function' ? Promise.resolve(iterator.return()).catch(() => {}) : undefined));
      }
    })();
  };
  globalThis.__cruft_stream_iter_broadcast = function broadcast(options) {
    options = options || {};
    const requestedBudget = coerceBudget(options);
    // WebIDL dictionary members are read once; `signal` is snapshotted here.
    const signal = options.signal;
    if (signal && (typeof signal !== 'object' ||
        typeof signal.addEventListener !== 'function' ||
        typeof signal.aborted !== 'boolean')) {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const budget = requestedBudget === undefined ? 65536 : requestedBudget;
    const backpressure = backpressurePolicy(options, ['strict', 'unbounded', 'drop-oldest', 'drop-newest'], 'strict');
    const blockingPolicy = backpressure === 'block' || backpressure === 'unbounded';
    const state = { batches: [], base: 0, consumers: new Map(), nextId: 0, done: false, error: null, cancelled: false, cancelReasonSet: false, pendingWrites: [], drainWaiters: [], enders: [], totalBytes: 0, writtenBytes: 0 };
    const resultRecord = (value, done) => Object.assign(Object.create(null), { value, done });
    const abortError = () => { const error = new Error('The operation was aborted'); error.name = 'AbortError'; return error; };
    const byteLike = (value) => typeof value === 'string' || value instanceof Uint8Array ||
      ArrayBuffer.isView(value) || value instanceof ArrayBuffer ||
      typeof SharedArrayBuffer !== 'undefined' && value instanceof SharedArrayBuffer;
    const invalidChunk = () => {
      const error = new TypeError('Chunk must be a string or byte view');
      error.code = 'ERR_INVALID_ARG_TYPE'; return error;
    };
    const normalizeBatch = (value) => Array.isArray(value) ? value.map(encode) : [encode(value)];
    const batchBytes = (batch) => batch.reduce((total, chunk) => total + acceptedBytes(chunk), 0);
    // A buffered batch whose view changed since it was accepted fails the
    // broadcast: every consumer and end() then reject with the resize error.
    const failResized = () => {
      if (state.failed) return;
      state.failed = true; state.error = resizeError(); state.done = true;
      for (const pending of state.pendingWrites.splice(0)) { pending.cleanup(); pending.reject(state.error); }
    };
    const trim = () => {
      let cursor = Infinity;
      for (const consumer of state.consumers.values()) cursor = Math.min(cursor, consumer.cursor);
      if (cursor === Infinity) return;
      const count = Math.max(0, cursor - state.base);
      if (!count) return;
      for (const batch of state.batches.splice(0, count)) state.totalBytes -= batchBytes(batch);
      state.base += count;
    };
    const settle = () => {
      for (const consumer of state.consumers.values()) {
        while (consumer.waiters.length) {
          const waiter = consumer.waiters[0];
          if (state.failed) { consumer.waiters.shift(); waiter.reject(state.error); continue; }
          if (consumer.cursor < state.base + state.batches.length) {
            const value = state.batches[consumer.cursor - state.base];
            if (batchChanged(value)) { failResized(); continue; }
            consumer.cursor++; consumer.waiters.shift(); waiter.resolve(resultRecord(value, false)); continue;
          }
          if (state.done || state.cancelled) {
            consumer.waiters.shift(); waiter.resolve(resultRecord(undefined, true));
            state.consumers.delete(consumer.id); break;
          }
          break;
        }
      }
      trim();
      while (state.pendingWrites.length && state.totalBytes < budget &&
          !state.done && state.error === null) {
        const pending = state.pendingWrites.shift(); pending.cleanup();
        // A pending write whose view changed before it was committed is
        // rejected on its own; the broadcast continues.
        if (batchChanged(pending.batch)) { pending.reject(resizeError()); continue; }
        append(pending.batch); pending.resolve(true);
      }
      if (state.totalBytes < budget || state.done || state.cancelled || state.failed) {
        const result = state.done || state.cancelled || state.failed ? null : true;
        for (const drainer of state.drainWaiters.splice(0)) drainer.resolve(result);
      }
      if ((state.failed) && state.enders.length) {
        for (const ender of state.enders.splice(0)) ender.reject(state.error);
      }
      if (state.done && state.batches.length === 0 && state.consumers.size === 0) {
        for (const ender of state.enders || []) { ender.cleanup && ender.cleanup(); ender.resolve(state.writtenBytes); }
        state.enders = [];
      }
    };
    const append = (batch) => {
      const bytes = batchBytes(batch);
      state.batches.push(batch); state.totalBytes += bytes; state.writtenBytes += bytes; settle();
    };
    const detachAll = () => { state.consumers.clear(); };
    const cancel = function(reason) {
      if (state.done || state.cancelled || state.failed) return;
      state.cancelled = true; state.cancelReasonSet = arguments.length > 0;
      state.failed = state.cancelReasonSet; state.error = state.cancelReasonSet ? reason : undefined; state.done = !state.cancelReasonSet;
      for (const pending of state.pendingWrites.splice(0)) { pending.cleanup(); pending.reject(state.failed ? state.error : abortError()); }
      settle(); detachAll();
    };
    const writeSync = (value) => {
      value = convertChunk(value);
      if (state.done || state.cancelled || state.failed) return false;
      const batch = acceptBatch(normalizeBatch(value));
      const bytes = batchBytes(batch);
      if (bytes === 0) return true;
      if (state.totalBytes >= budget) {
        if (backpressure === 'drop-newest') return true;
        if (backpressure === 'drop-oldest') {
          while (state.batches.length && state.totalBytes >= budget) {
            const dropped = state.batches.shift(); state.base++; state.totalBytes -= batchBytes(dropped);
          }
          for (const consumer of state.consumers.values()) consumer.cursor = Math.max(consumer.cursor, state.base);
        } else return false;
      }
      append(batch); return true;
    };
    const writer = {
      get desiredSize() { return state.done || state.failed ? null : Math.max(0, budget - state.totalBytes); },
      get canWrite() { return state.done || state.failed ? null : state.totalBytes < budget; },
      writeSync,
      write(value, writeOptions) {
        value = convertChunk(value);
        writeOptions = writeOptionsOf(writeOptions);
        const signal = optionSignal(writeOptions);
        // A failed writer reports its failure before any operation signal.
        if (state.failed) return Promise.reject(state.error);
        if (signal && signal.aborted) return Promise.reject(signal.reason);
        if (writeSync(value)) return Promise.resolve(true);
        if (state.done || state.cancelled || state.failed) {
          const error = new RangeError('stream/iter writer is closed');
          error.code = 'ERR_INVALID_STATE'; return Promise.reject(error);
        }
        if (!blockingPolicy && backpressure !== 'strict') return Promise.resolve(false);
        if (backpressure === 'strict' && state.pendingWrites.length) {
          const error = new RangeError('stream/iter shared buffer exceeded highWaterMark');
          error.code = 'ERR_INVALID_STATE'; return Promise.reject(error);
        }
        const batch = acceptBatch(normalizeBatch(value));
        return new Promise((resolve, reject) => {
          const abort = () => { const index = state.pendingWrites.indexOf(pending); if (index >= 0) state.pendingWrites.splice(index, 1); cleanup(); reject(signal.reason); };
          const cleanup = () => { if (signal) signal.removeEventListener('abort', abort); };
          const pending = { batch, resolve, reject, cleanup };
          if (signal && signal.aborted) { abort(); return; }
          if (signal) signal.addEventListener('abort', abort, { once: true });
          state.pendingWrites.push(pending);
        });
      },
      writevSync(values) {
        values = convertChunks(values);
        for (const value of values) if (!writeSync(value)) return false; return true;
      },
      writev(values, writeOptions) {
        values = convertChunks(values);
        optionSignal(writeOptions);
        return (async () => { for (const value of values) await this.write(value, writeOptions); return true; })();
      },
      endSync() {
        if (!state.done && state.error === null) { state.done = true; settle(); }
        return state.batches.length === 0 && state.pendingWrites.length === 0 &&
          state.consumers.size === 0 ? state.writtenBytes : -1;
      },
      end(endOptions) {
        const signal = optionSignal(endOptions);
        if (state.failed) return Promise.reject(state.error);
        if (signal && signal.aborted) return Promise.reject(signal.reason);
        const result = this.endSync();
        if (result >= 0) return Promise.resolve(result);
        return new Promise((resolve, reject) => {
          if (state.failed) { reject(state.error); return; }
          const ender = { resolve, reject, cleanup: null };
          const abort = () => {
            const index = state.enders.indexOf(ender);
            if (index >= 0) state.enders.splice(index, 1);
            ender.cleanup();
            reject(signal.reason);
          };
          ender.cleanup = () => { if (signal) signal.removeEventListener('abort', abort); };
          if (signal) signal.addEventListener('abort', abort, { once: true });
          state.enders.push(ender);
          settle();
        });
      },
      fail(error) { if (state.done || state.failed) return; state.failed = true; state.error = error; state.done = true; for (const pending of state.pendingWrites.splice(0)) { pending.cleanup(); pending.reject(error); } settle(); detachAll(); },
    };
    const drainable = () => writer.desiredSize === null ? null : { desiredSize: writer.desiredSize };
    writer[Symbol.for('Stream.drainableProtocol')] = drainable;
    // Disposing the writer fails it with an undefined reason (as push does).
    writer[Symbol.dispose] = function() { writer.fail(undefined); };
    writer[Symbol.asyncDispose] = function() { writer.fail(undefined); return Promise.resolve(); };
    writer.__cruft_stream_iter_ondrain = () => writer.desiredSize === null ? null : writer.canWrite ? true : new Promise((resolve) => state.drainWaiters.push({ resolve }));
    const endpoint = {
      get consumerCount() { return state.consumers.size; },
      get bufferSize() { return state.batches.length; },
      cancel,
      push(pushOptions) {
        const signal = optionSignal(pushOptions);
        if (signal && signal.aborted) {
          const reason = signal.reason;
          return {
            next() { return Promise.reject(reason); },
            return() { return Promise.resolve(resultRecord(undefined, true)); },
            [Symbol.asyncIterator]() { return this; },
          };
        }
        const id = state.nextId++; const consumer = { id, cursor: state.base, waiters: [] }; state.consumers.set(id, consumer);
        const iterator = {
          next() {
            // A consumer that returned stays completed, whatever happens later.
            if (consumer.returned) return Promise.resolve(resultRecord(undefined, true));
            if (state.failed) return Promise.reject(state.error);
            if (consumer.cursor < state.base + state.batches.length) {
              const value = state.batches[consumer.cursor - state.base];
              if (batchChanged(value)) { failResized(); settle(); return Promise.reject(state.error); }
              consumer.cursor++; trim(); settle(); return Promise.resolve(resultRecord(value, false));
            }
            if (state.done || state.cancelled) { state.consumers.delete(id); settle(); return Promise.resolve(resultRecord(undefined, true)); }
            return new Promise((resolve, reject) => { consumer.waiters.push({ resolve, reject }); settle(); });
          },
          return() {
            consumer.returned = true;
            if (state.consumers.delete(id)) {
              for (const waiter of consumer.waiters.splice(0)) waiter.resolve(resultRecord(undefined, true));
            }
            trim(); settle(); return Promise.resolve(resultRecord(undefined, true));
          },
          [Symbol.asyncIterator]() { return this; },
        };
        if (signal) signal.addEventListener('abort', () => {
          if (!state.consumers.delete(id)) return;
          for (const waiter of consumer.waiters.splice(0)) waiter.reject(signal.reason);
          trim(); settle();
        }, { once: true });
        return iterator;
      },
    };
    if (signal) { const abort = () => cancel(signal.reason); if (signal.aborted) abort(); else signal.addEventListener('abort', abort, { once: true }); }
    return { writer, broadcast: endpoint };
  };
  const broadcastFactory = globalThis.__cruft_stream_iter_broadcast;
  broadcastFactory.from = function broadcastFrom(source, options) {
    const pair = broadcastFactory(options);
    const protocol = source ? source[Symbol.for('Stream.broadcastProtocol')] : undefined;
    if (typeof protocol === 'function') {
      const result = protocol.call(source, options);
      if (!result || typeof result !== 'object' ||
          typeof result.push !== 'function' || typeof result.cancel !== 'function') {
        const error = new TypeError('broadcast protocol returned an invalid value');
        error.code = 'ERR_INVALID_RETURN_VALUE'; throw error;
      }
      return result;
    }
    const scalarSource = typeof source === 'string' || source instanceof Uint8Array ||
      ArrayBuffer.isView(source) || source instanceof ArrayBuffer ||
      typeof SharedArrayBuffer !== 'undefined' && source instanceof SharedArrayBuffer;
    if (!source || (!scalarSource &&
        source.__cruft_stream_iter_validated_source !== true &&
        typeof source[Symbol.asyncIterator] !== 'function' && typeof source[Symbol.iterator] !== 'function')) {
      const error = new TypeError('The "iterable" argument must be streamable');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    (async () => {
      try {
        for await (const value of scalarSource ? [source] : source) {
          if (Array.isArray(value)) await pair.writer.writev(value);
          else await pair.writer.write(value);
        }
        await pair.writer.end();
      } catch (error) {
        pair.writer.fail(error);
      }
    })();
    return pair;
  };
  globalThis.__cruft_stream_iter_share = function share(source, options) {
    options = options || {};
    if (typeof source === 'string') {
      const scalar = source;
      source = (async function*() { yield [encode(scalar)]; })();
    }
    // The share protocol method is read exactly once and that snapshot is used.
    const shareMethod = source ? source[Symbol.for('Stream.shareProtocol')] : undefined;
    if (!source ||
        (typeof source[Symbol.asyncIterator] !== 'function' && typeof source[Symbol.iterator] !== 'function' &&
         typeof shareMethod !== 'function')) {
      const error = new TypeError('The "iterable" argument must be streamable');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const requestedBudget = coerceBudget(options);
    const requestedHighWaterMark = options.highWaterMark;
    if (requestedHighWaterMark !== undefined) {
      if (typeof requestedHighWaterMark !== 'number' || !Number.isFinite(requestedHighWaterMark)) {
        const error = new TypeError('The "highWaterMark" option must be a number');
        error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
      }
      if (!Number.isInteger(requestedHighWaterMark) || requestedHighWaterMark > Number.MAX_SAFE_INTEGER) {
        const error = new RangeError('The "highWaterMark" option is out of range');
        error.code = 'ERR_OUT_OF_RANGE'; throw error;
      }
    }
    if (options.signal && (typeof options.signal !== 'object' ||
        typeof options.signal.addEventListener !== 'function' ||
        typeof options.signal.aborted !== 'boolean')) {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const highWaterMark = requestedBudget === undefined ?
      Math.max(1, requestedHighWaterMark === undefined ? 1 : requestedHighWaterMark) : requestedBudget;
    const requestedPolicy = backpressurePolicy(options, ['strict', 'unbounded', 'drop-oldest', 'drop-newest'], 'block');
    const backpressure = requestedPolicy === 'unbounded' ? 'block' : requestedPolicy;
    // Node's `budget` is a byte budget over the retained (unconsumed) buffer.
    const byteBudget = requestedBudget;
    const batchBytes = (batch) => Array.isArray(batch) ?
      batch.reduce((n, chunk) => n + (chunk && chunk.byteLength || 0), 0) : (batch && batch.byteLength || 0);
    const retainedBytes = () => state.batches.reduce((n, batch) => n + batchBytes(batch), 0);
    const budgetFull = () => byteBudget !== undefined && retainedBytes() >= byteBudget;
    const overflowError = () => {
      const error = new RangeError('The shared buffer exceeded its budget');
      error.code = 'ERR_OUT_OF_RANGE'; return error;
    };
    if (typeof shareMethod === 'function') {
      const shared = shareMethod.call(source, options);
      if (!shared || typeof shared !== 'object' || typeof shared.pull !== 'function') {
        const error = new TypeError('share protocol returned an invalid value');
        error.code = 'ERR_INVALID_RETURN_VALUE';
        throw error;
      }
      return shared;
    }
    const state = { batches: [], base: 0, consumers: new Map(), nextId: 0, pumping: null, done: false, error: null, cancelled: false, split: [] };
    // share() consumes batches: an arbitrary source is normalized through
    // from() (which combines raw chunks into bounded batches) unless it is
    // already a validated stream/iter source.
    if (typeof fromSource === 'function' && source && source.__cruft_stream_iter_validated_source !== true) {
      source = fromSource(source);
    }
    const iterator = source && typeof source[Symbol.asyncIterator] === 'function' ? source[Symbol.asyncIterator]() :
      source && typeof source[Symbol.iterator] === 'function' ? source[Symbol.iterator]() : null;
    if (!iterator) throw new TypeError('stream/iter share requires an iterable');
    const abortError = () => {
      const error = new Error('The operation was aborted'); error.name = 'AbortError'; return error;
    };
    const trim = () => {
      let cursor = Infinity;
      for (const consumer of state.consumers.values()) cursor = Math.min(cursor, consumer.cursor);
      if (cursor === Infinity) return;
      const count = Math.max(0, cursor - state.base);
      if (count) { state.batches.splice(0, count); state.base += count; }
      // drop-newest: pulling resumes only once a trim frees budget.
      if (state.awaitingSpace && !budgetFull()) {
        state.awaitingSpace = false;
        for (const consumer of state.consumers.values()) {
          if (consumer.waiters.length) { pump(); break; }
        }
      }
    };
    // Each consumer queues its pending next() calls in order. Buffered data
    // is always delivered before a terminal error; `failed` (not the error's
    // truthiness) marks the error state, so falsy reasons are preserved.
    const settle = () => {
      for (const consumer of state.consumers.values()) {
        while (consumer.waiters.length) {
          if (consumer.cursor < state.base + state.batches.length) {
            const value = state.batches[consumer.cursor++ - state.base];
            if (batchChanged(value)) { consumer.waiters.shift().reject(resizeError()); continue; }
            consumer.waiters.shift().resolve(iterResult(value, false));
          } else if (state.failed) {
            consumer.waiters.shift().reject(state.error);
          } else if (state.done) {
            consumer.waiters.shift().resolve(iterResult(undefined, true));
          } else break;
        }
      }
      trim();
    };
    const splitBatch = (batch) => {
      if (!Array.isArray(batch) || batchBytes(batch) < byteBudget) return [batch];
      const parts = [];
      let current = [], size = 0;
      for (const chunk of batch) {
        const length = chunk && chunk.byteLength || 0;
        if (current.length && size + length >= byteBudget) { parts.push(current); current = []; size = 0; }
        current.push(chunk); size += length;
      }
      if (current.length) parts.push(current);
      return parts;
    };
    // drop-oldest: evict whole oldest batches (never the newest) while the
    // retained bytes exceed the budget; lagging cursors move past them.
    const evictOldest = () => {
      let dropped = 0;
      while (state.batches.length > 1 && retainedBytes() > byteBudget) { state.batches.shift(); dropped++; }
      if (dropped) {
        state.base += dropped;
        for (const consumer of state.consumers.values()) consumer.cursor = Math.max(consumer.cursor, state.base);
      }
    };
    const pump = () => {
      if (state.pumping || state.done || state.failed || state.cancelled) return state.pumping;
      if (state.awaitingSpace && budgetFull()) return null;
      if (state.split.length) {
        // The rest of a split batch is published one sub-batch per pull.
        state.batches.push(state.split.shift());
        evictOldest();
        settle();
        return null;
      }
      state.pumping = Promise.resolve(iterator.next()).then((item) => {
        state.pumping = null;
        if (item.done) state.done = true;
        else if (byteBudget !== undefined) {
          const wasFull = budgetFull();
          state.batches.push(acceptBatch(item.value));
          if (backpressure === 'drop-newest' && wasFull) {
            // Buffer already at budget: discard the newest batch, then wait
            // for the slowest consumer to free space before pulling again.
            state.batches.pop();
            state.awaitingSpace = true;
          } else if (backpressure === 'drop-oldest') {
            // An over-budget batch is split into sub-batches strictly below
            // the budget; they enter the buffer one per pull (see `split`), so
            // eviction never takes data a waiting consumer has not read.
            const incoming = state.batches.pop();
            const parts = splitBatch(incoming);
            state.batches.push(parts.shift());
            state.split.push(...parts);
            evictOldest();
          }
        } else {
          state.batches.push(acceptBatch(item.value));
          if (state.batches.length > highWaterMark && backpressure === 'strict') {
            const error = new RangeError('stream/iter shared buffer exceeded highWaterMark');
            error.code = 'ERR_OUT_OF_RANGE'; state.failed = true; state.error = error;
          } else if (state.batches.length > highWaterMark && backpressure === 'drop-oldest') {
            const count = state.batches.length - highWaterMark;
            state.batches.splice(0, count); state.base += count;
            for (const consumer of state.consumers.values()) consumer.cursor = Math.max(consumer.cursor, state.base);
          }
        }
        settle();
        // Keep pulling while any consumer still has queued next() calls.
        if (!state.done && !state.failed && !state.awaitingSpace) {
          for (const consumer of state.consumers.values()) {
            if (consumer.waiters.length) { pump(); break; }
          }
        }
      }, (error) => {
        state.pumping = null;
        // The source's thrown value is propagated as-is, Error or not.
        state.failed = true;
        state.error = error;
        settle();
      });
      return state.pumping;
    };
    // cancel() ends consumers; cancel(reason), any value but undefined
    // (falsy reasons included), errors them with exactly that reason.
    const cancel = function(reason) {
      if (state.done || state.failed || state.cancelled) return;
      state.cancelled = true;
      if (arguments.length > 0) { state.failed = true; state.error = reason; state.batches.length = 0; state.split.length = 0; } else state.done = true;
      if (typeof iterator.return === 'function') Promise.resolve(iterator.return()).catch(() => {});
      settle();
      state.consumers.clear();
    };
    if (options.signal) {
      const abort = () => cancel(options.signal.reason);
      if (options.signal.aborted) abort(); else options.signal.addEventListener('abort', abort, { once: true });
    }
    const shared = {
      get consumerCount() { return state.consumers.size; },
      cancel,
      pull(...args) {
        // pull(...transforms, { signal }): a pre-aborted signal yields an
        // iterator that rejects without joining; a later abort detaches the
        // consumer and rejects its pending next() with the reason.
        const last = args[args.length - 1];
        const pullOptions = last && typeof last === 'object' && typeof last.transform !== 'function' ? args.pop() : undefined;
        const signal = optionSignal(pullOptions);
        const wrap = (iterator) => args.length ?
          pullTransforms(iterator, ...args, ...(signal ? [{ signal }] : [])) : iterator;
        if (signal && signal.aborted) {
          const reason = signal.reason;
          return wrap({
            next() { return Promise.reject(reason); },
            return() { return Promise.resolve(iterResult(undefined, true)); },
            [Symbol.asyncIterator]() { return this; },
          });
        }
        const id = state.nextId++;
        const consumer = { cursor: state.base, waiters: [] };
        state.consumers.set(id, consumer);
        if (signal) signal.addEventListener('abort', () => {
          if (!state.consumers.delete(id)) return;
          consumer.aborted = signal.reason;
          for (const waiter of consumer.waiters.splice(0)) waiter.reject(signal.reason);
          trim();
        }, { once: true });
        return wrap({
          next() {
            if (consumer.aborted !== undefined) return Promise.reject(consumer.aborted);
            if (consumer.detached) return Promise.resolve(iterResult(undefined, true));
            if (!consumer.waiters.length && consumer.cursor < state.base + state.batches.length) {
              const value = state.batches[consumer.cursor++ - state.base]; trim();
              if (batchChanged(value)) return Promise.reject(resizeError());
              return Promise.resolve(iterResult(value, false));
            }
            if (state.failed) return Promise.reject(state.error);
            if (state.done) return Promise.resolve(iterResult(undefined, true));
            if (backpressure === 'strict' && budgetFull()) {
              // strict: a consumer that needs more than the budget allows is
              // rejected and detached; the others keep their position.
              consumer.detached = true;
              state.consumers.delete(id);
              trim();
              return Promise.reject(overflowError());
            }
            return new Promise((resolve, reject) => { consumer.waiters.push({ resolve, reject }); pump(); });
          },
          // A consumer that returned is permanently done, whatever happens to the source.
          return() { consumer.detached = true; state.consumers.delete(id); trim(); return Promise.resolve(iterResult(undefined, true)); },
          throw() { consumer.detached = true; state.consumers.delete(id); trim(); return Promise.resolve(iterResult(undefined, true)); },
          [Symbol.asyncIterator]() { return this; },
        });
      },
    };
    shared[Symbol.dispose] = () => cancel();
    return shared;
  };
  globalThis.__cruft_stream_iter_share_sync = function shareSync(source, options) {
    options = options || {};
    const requestedBudget = coerceBudget(options);
    // A synchronous consumer can neither wait for the slowest consumer nor
    // keep discarding until it advances: only 'strict' and 'drop-oldest'.
    backpressurePolicy(options, ['strict', 'drop-oldest'], 'strict');
    const requestedHighWaterMark = options.highWaterMark;
    if (requestedHighWaterMark !== undefined) {
      if (typeof requestedHighWaterMark !== 'number' || !Number.isFinite(requestedHighWaterMark)) {
        const error = new TypeError('The "highWaterMark" option must be a number');
        error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
      }
      if (!Number.isInteger(requestedHighWaterMark) || requestedHighWaterMark > Number.MAX_SAFE_INTEGER) {
        const error = new RangeError('The "highWaterMark" option is out of range');
        error.code = 'ERR_OUT_OF_RANGE'; throw error;
      }
    }
    // The shareSync protocol method is read exactly once and that snapshot is used.
    const shareSyncMethod = source ? source[Symbol.for('Stream.shareSyncProtocol')] : undefined;
    if (typeof shareSyncMethod === 'function') {
      const shared = shareSyncMethod.call(source, options);
      if (!shared || typeof shared !== 'object' || typeof shared.pull !== 'function') {
        const error = new TypeError('share sync protocol returned an invalid value');
        error.code = 'ERR_INVALID_RETURN_VALUE';
        throw error;
      }
      return shared;
    }
    if (typeof source === 'string') source = [[encode(source)]];
    if (!source || typeof source[Symbol.iterator] !== 'function') {
      const error = new TypeError('The "iterable" argument must be streamable'); error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    // shareSync() consumes batches: an arbitrary source is normalized through
    // fromSync() unless it is already a validated stream/iter source.
    if (typeof fromSyncSource === 'function' && source.__cruft_stream_iter_validated_source !== true &&
        !Array.isArray(source)) {
      source = fromSyncSource(source);
    }
    const iterator = source[Symbol.iterator]();
    const policy = backpressurePolicy(options, ['strict', 'drop-oldest'], 'strict');
    const byteBudget = requestedBudget;
    const state = { batches: [], base: 0, consumers: new Map(), nextId: 0, done: false,
      failed: false, error: undefined, cancelled: false, split: [] };
    const batchBytes = (batch) => Array.isArray(batch) ?
      batch.reduce((n, chunk) => n + (chunk && chunk.byteLength || 0), 0) : (batch && batch.byteLength || 0);
    const retainedBytes = () => state.batches.reduce((n, batch) => n + batchBytes(batch), 0);
    const trim = () => {
      let cursor = Infinity; for (const c of state.consumers.values()) cursor = Math.min(cursor, c.cursor);
      const count = cursor === Infinity ? 0 : Math.max(0, cursor - state.base);
      if (count) { state.batches.splice(0, count); state.base += count; }
    };
    const splitBatch = (batch) => {
      if (byteBudget === undefined || !Array.isArray(batch) || batchBytes(batch) < byteBudget) return [batch];
      const parts = [];
      let current = [], size = 0;
      for (const chunk of batch) {
        const length = chunk && chunk.byteLength || 0;
        if (current.length && size + length >= byteBudget) { parts.push(current); current = []; size = 0; }
        current.push(chunk); size += length;
      }
      if (current.length) parts.push(current);
      return parts;
    };
    const evictOldest = () => {
      let dropped = 0;
      while (state.batches.length > 1 && retainedBytes() > byteBudget) { state.batches.shift(); dropped++; }
      if (dropped) {
        state.base += dropped;
        for (const c of state.consumers.values()) c.cursor = Math.max(c.cursor, state.base);
      }
    };
    // Pull one more batch into the buffer (a pending split sub-batch first).
    const pullOne = () => {
      if (state.split.length) { state.batches.push(state.split.shift()); if (policy === 'drop-oldest') evictOldest(); return true; }
      // A read issued from inside the source's own next() (re-entrancy) is
      // rejected before touching the source, leaving the share intact.
      if (state.pulling) {
        const error = new Error('The shared source is already being read');
        error.code = 'ERR_INVALID_STATE';
        throw error;
      }
      let item;
      state.pulling = true;
      try {
        item = iterator.next();
      } catch (error) {
        // The source's thrown value is propagated as-is, even undefined.
        state.failed = true; state.error = error;
        throw error;
      } finally {
        state.pulling = false;
      }
      if (item.done) { state.done = true; return false; }
      if (byteBudget !== undefined && policy === 'drop-oldest') {
        const parts = splitBatch(item.value);
        state.batches.push(parts.shift());
        state.split.push(...parts);
        evictOldest();
      } else {
        state.batches.push(acceptBatch(item.value));
      }
      return true;
    };
    const overflowError = () => {
      const error = new RangeError('The shared buffer exceeded its budget');
      error.code = 'ERR_OUT_OF_RANGE'; return error;
    };
    // cancel() ends consumers; cancel(reason), any value but undefined
    // (falsy reasons included), errors them with exactly that reason. A
    // failing cleanup on the source (including a throwing getter) is ignored.
    const cancel = function(reason) {
      if (state.done || state.failed || state.cancelled) return;
      state.cancelled = true;
      if (arguments.length > 0) { state.failed = true; state.error = reason; state.batches.length = 0; state.split.length = 0; } else state.done = true;
      try { const cleanup = iterator.return; if (typeof cleanup === 'function') cleanup.call(iterator); } catch (_) {}
      state.consumers.clear();
    };
    const shared = {
      get consumerCount() { return state.consumers.size; }, cancel,
      pull(...transforms) {
        const id = state.nextId++; const consumer = { cursor: state.base, detached: false }; state.consumers.set(id, consumer);
        const detach = () => { consumer.detached = true; state.consumers.delete(id); trim(); };
        const iteratorObject = {
          next() {
            if (consumer.detached) return iterResult(undefined, true);
            if (consumer.cursor < state.base + state.batches.length) {
              const value = state.batches[consumer.cursor++ - state.base]; trim();
              if (batchChanged(value)) throw resizeError();
              return iterResult(value, false);
            }
            if (state.failed) throw state.error;
            if (state.done) return iterResult(undefined, true);
            if (policy === 'strict' && byteBudget !== undefined && retainedBytes() >= byteBudget) {
              // strict: the consumer that needs more than the budget allows is
              // rejected and detached, so it no longer pins the buffer.
              detach();
              throw overflowError();
            }
            if (!pullOne()) return iterResult(undefined, true);
            const value = state.batches[consumer.cursor++ - state.base]; trim(); return iterResult(value, false);
          },
          return() { detach(); return iterResult(undefined, true); },
          throw() { detach(); return iterResult(undefined, true); },
          [Symbol.iterator]() { return this; },
        };
        return transforms.length && typeof pullSyncTransforms === 'function' ?
          pullSyncTransforms(iteratorObject, ...transforms) : iteratorObject;
      },
    };
    shared[Symbol.dispose] = () => cancel();
    return shared;
  };
  const abortError = () => {
    const error = new Error('The operation was aborted');
    error.name = 'AbortError';
    return error;
  };
  const pipeArguments = (args) => {
    const values = Array.from(args);
    let options = {};
    const candidate = values[values.length - 1];
    // The trailing options dictionary is any object after the writer that is
    // neither a writer (callable write/writeSync) nor a stateful transform.
    if (values.length > 2 && candidate && typeof candidate === 'object' &&
        typeof candidate.write !== 'function' && typeof candidate.writeSync !== 'function' &&
        typeof candidate.transform !== 'function') {
      options = values.pop();
    }
    const writer = values.pop();
    return { source: values.shift(), transforms: values, writer, options };
  };
  const pipeBatch = (value) => {
    if (value == null) return [];
    if (Array.isArray(value)) return value.map(encode);
    return [encode(value)];
  };
  const pipeBytes = (batch) => batch.reduce((total, chunk) => total + chunk.byteLength, 0);
  // A view the writer resized or detached while writing it fails the pipe.
  const pipeSyncWrite = (writer, batch) => {
    acceptBatch(batch);
    const written = pipeSyncWriteRaw(writer, batch);
    if (batch.some(viewChanged)) throw resizeError();
    return written;
  };
  const pipeSyncWriteRaw = (writer, batch) => {
    if (batch.length > 1 && typeof writer.writevSync === 'function') {
      const result = writer.writevSync(batch);
      if (result !== false) return true;
    }
    for (const chunk of batch) {
      if (typeof writer.writeSync !== 'function' || writer.writeSync(chunk) === false) return false;
    }
    return true;
  };
  // A synchronous pipe can only close synchronously. endSync() returning a
  // negative result means the writer cannot close now: the data was already
  // accepted, so this is not a write failure (no fail()) and there is no
  // async end() fallback; the caller may still close the writer later.
  const pipeSyncEnd = (writer) => {
    if (writer.endSync() < 0) {
      const error = new Error('The writer cannot be closed synchronously');
      error.code = 'ERR_INVALID_STATE';
      throw error;
    }
  };
  // writer.fail() is notification only: an exception it throws must never
  // replace the error that made the pipe fail.
  const notifyFail = (writer, error) => {
    try { writer.fail(error); } catch (_) {}
  };
  globalThis.__cruft_stream_iter_pipe_to_sync = function pipeToSync() {
    const { source, transforms, writer, options } = pipeArguments(arguments);
    if (!source || typeof source[Symbol.iterator] !== 'function' || !writer) {
      throw new TypeError('stream/iter pipeToSync requires an iterable and writer');
    }
    if (!options.preventClose && typeof writer.endSync !== 'function') {
      const error = new TypeError('The "writer.endSync" property must be of type function');
      error.code = 'ERR_INVALID_ARG_TYPE';
      throw error;
    }
    let total = 0;
    let scalarBatch = [];
    const flushScalars = () => {
      if (scalarBatch.length === 0) return;
      if (!pipeSyncWrite(writer, scalarBatch)) throw new RangeError('stream/iter synchronous writer backpressure');
      total += pipeBytes(scalarBatch);
      scalarBatch = [];
    };
    try {
      for (const input of source) {
        let value = input;
        for (const transform of transforms) value = transform(value);
        const batch = pipeBatch(value);
        if (transforms.length === 0 && !Array.isArray(input)) scalarBatch.push(...batch);
        else {
          flushScalars();
          if (!pipeSyncWrite(writer, batch)) throw new RangeError('stream/iter synchronous writer backpressure');
          total += pipeBytes(batch);
        }
      }
      flushScalars();
      for (const transform of transforms) {
        const value = transform(null);
        const batch = pipeBatch(value);
        if (!pipeSyncWrite(writer, batch)) throw new RangeError('stream/iter synchronous writer backpressure');
        total += pipeBytes(batch);
      }
    } catch (error) {
      if (!options.preventFail && typeof writer.fail === 'function') notifyFail(writer, error);
      throw error;
    }
    if (!options.preventClose) {
      try {
        pipeSyncEnd(writer);
      } catch (error) {
        // failOnIncompleteClose: a writer that cannot close synchronously is
        // failed with the same error, unless preventFail takes precedence.
        if (options.failOnIncompleteClose && !options.preventFail && typeof writer.fail === 'function') {
          notifyFail(writer, error);
        }
        throw error;
      }
    }
    return total;
  };
  globalThis.__cruft_stream_iter_pipe_to = async function pipeTo() {
    const { source, transforms, writer, options } = pipeArguments(arguments);
    if (options.signal && (typeof options.signal !== 'object' ||
        typeof options.signal.addEventListener !== 'function' ||
        typeof options.signal.aborted !== 'boolean')) {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    if (!source || !writer || (typeof source[Symbol.asyncIterator] !== 'function' && typeof source[Symbol.iterator] !== 'function')) {
      throw new TypeError('stream/iter pipeTo requires an iterable and writer');
    }
    // The source is normalized exactly as from() does (bounded batches; a sync
    // iterable that yields a nested async iterable is rejected), independent of
    // which write methods the writer offers.
    let pipelineSource = fromSource(source);
    if (transforms.some((transform) => typeof transform !== 'function')) {
      for (const transform of transforms) {
        if (typeof transform === 'function') {
          const prior = pipelineSource;
          pipelineSource = (async function* () { for await (const batch of prior) yield await transform(batch); })();
        } else {
          pipelineSource = transform.transform(pipelineSource, { signal: options.signal });
        }
      }
      transforms.length = 0;
    }
    const write = async (batch) => {
      if (batch.length > 1 && typeof writer.writevSync === 'function') {
        const result = writer.writevSync(batch);
        if (result !== false) return;
        if (typeof writer.__cruft_stream_iter_ondrain === 'function') {
          await writer.__cruft_stream_iter_ondrain();
          return;
        }
      }
      if (batch.length > 1 && typeof writer.writev === 'function') { await writer.writev(batch); return; }
      for (const chunk of batch) {
        if (typeof writer.writeSync === 'function') {
          const result = writer.writeSync(chunk);
          if (result !== false) continue;
          if (typeof writer.__cruft_stream_iter_ondrain === 'function') {
            await writer.__cruft_stream_iter_ondrain();
            continue;
          }
        }
        if (typeof writer.write !== 'function') throw new RangeError('stream/iter writer backpressure');
        await writer.write(chunk);
      }
    };
    let total = 0;
    const aborted = () => options.signal.reason !== undefined ? options.signal.reason : abortError();
    try {
      // An already-aborted signal settles the pipe with its reason before any
      // source pull or write.
      if (options.signal && options.signal.aborted) throw aborted();
      // Each pull races the signal, so an abort settles the pipe even while
      // the source's next() is still pending.
      const iterator = pipelineSource[Symbol.asyncIterator]();
      let abortWaiter = null;
      const abortPromise = options.signal ? new Promise((_, reject) => {
        abortWaiter = () => reject(aborted());
        options.signal.addEventListener('abort', abortWaiter, { once: true });
      }) : null;
      if (abortPromise) abortPromise.catch(() => {});
      const pull = () => abortPromise ? Promise.race([iterator.next(), abortPromise]) : iterator.next();
      try {
        for (;;) {
          let step;
          try {
            step = await pull();
          } catch (error) {
            if (options.signal && options.signal.aborted && typeof iterator.return === 'function') {
              try { Promise.resolve(iterator.return()).catch(() => {}); } catch (_) {}
            }
            throw error;
          }
          if (step.done) break;
          const input = step.value;
          if (options.signal && options.signal.aborted) throw aborted();
          let value = await input;
        for (const transform of transforms) value = await (typeof transform === 'function' ? transform(value) : transform.transform(value));
          const batch = acceptBatch(pipeBatch(value));
          await write(batch);
          if (batch.some(viewChanged)) throw resizeError();
          total += pipeBytes(batch);
        }
      } finally {
        if (abortWaiter) options.signal.removeEventListener('abort', abortWaiter);
      }
      for (const transform of transforms) {
        const batch = pipeBatch(await (typeof transform === 'function' ? transform(null) : transform.transform(null)));
        await write(batch);
        total += pipeBytes(batch);
      }
      if (!options.preventClose) {
        if (typeof writer.endSync === 'function' && writer.endSync() >= 0) return total;
        if (typeof writer.end === 'function') await writer.end();
      }
      return total;
    } catch (error) {
      if (!options.preventFail && typeof writer.fail === 'function') {
        try { await writer.fail(error); } catch (_) {}
      }
      throw error;
    }
  };
  const optionsForConsumer = (options) => {
    if (options !== undefined && (options === null || typeof options !== 'object')) {
      const e = new TypeError('The "options" argument must be an object');
      e.code = 'ERR_INVALID_ARG_TYPE';
      throw e;
    }
    const limit = options && options.limit;
    if (limit !== undefined && typeof limit !== 'number') {
      const e = new TypeError('The "limit" option must be a number');
      e.code = 'ERR_INVALID_ARG_TYPE';
      throw e;
    }
    if (limit !== undefined && limit < 0) {
      const e = new RangeError('The "limit" option is out of range');
      e.code = 'ERR_OUT_OF_RANGE';
      throw e;
    }
    if (options && options.signal !== undefined &&
        (options.signal === null || typeof options.signal !== 'object' ||
         typeof options.signal.addEventListener !== 'function' ||
         typeof options.signal.aborted !== 'boolean')) {
      const e = new TypeError('The "signal" option must be an AbortSignal');
      e.code = 'ERR_INVALID_ARG_TYPE';
      throw e;
    }
    if (options && options.signal && options.signal.aborted) {
      const e = new Error('The operation was aborted');
      e.name = 'AbortError';
      throw e;
    }
    // `encoding` is a WebIDL DOMString: ToString-converted, then validated.
    const encoding = options && options.encoding !== undefined ? String(options.encoding) : undefined;
    if (encoding !== undefined) {
      try {
        new TextDecoder(encoding);
      } catch (_) {
        const e = new RangeError('The "encoding" option is invalid');
        e.code = 'ERR_INVALID_ARG_VALUE';
        throw e;
      }
    }
    return { limit, encoding };
  };
  const partsOf = (batch) => {
    if (typeof batch === 'string' || batch instanceof Uint8Array ||
        ArrayBuffer.isView(batch) || batch instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && batch instanceof SharedArrayBuffer) return [encode(batch)];
    if (batch != null && typeof batch[Symbol.iterator] === 'function') {
      const parts = [];
      for (const part of batch) parts.push(encode(part));
      return parts;
    }
    return [encode(batch)];
  };
  const collect = async (readable, options) => {
    const config = optionsForConsumer(options);
    const chunks = [];
    let length = 0;
    const scalar = typeof readable === 'string' || readable instanceof Uint8Array ||
      ArrayBuffer.isView(readable) || readable instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && readable instanceof SharedArrayBuffer;
    const signal = options && options.signal;
    // A user signal's reason is never undefined in Node (abort() supplies an AbortError).
    const reasonOf = () => (signal.reason !== undefined ? signal.reason : abortError());
    if (signal && signal.aborted) throw reasonOf();
    // Normalized exactly as from() does (a streamable protocol takes precedence
    // over the object's own iterator); every read, including a pending protocol
    // normalization, races the signal.
    const iterable = scalar ? [readable] : fromSource(readable);
    const iterator = typeof iterable[Symbol.asyncIterator] === 'function' ?
      iterable[Symbol.asyncIterator]() : iterable[Symbol.iterator]();
    let onAbort = null;
    const aborted = signal ? new Promise((_, reject) => {
      onAbort = () => reject(reasonOf());
      signal.addEventListener('abort', onAbort, { once: true });
    }) : null;
    if (aborted) aborted.catch(() => {});
    try {
      for (;;) {
        let step;
        try {
          step = await (aborted ? Promise.race([Promise.resolve(iterator.next()), aborted]) : iterator.next());
        } catch (error) {
          if (signal && signal.aborted && typeof iterator.return === 'function') {
            try { Promise.resolve(iterator.return()).catch(() => {}); } catch (_) {}
          }
          throw error;
        }
        if (step.done) break;
        for (const chunk of partsOf(step.value)) {
          length += chunk.byteLength;
          if (config.limit !== undefined && length > config.limit) {
            const e = new RangeError('stream/iter byte limit exceeded');
            e.code = 'ERR_OUT_OF_RANGE';
            throw e;
          }
          chunks.push(acceptChunk(chunk));
        }
      }
    } finally {
      if (onAbort) signal.removeEventListener('abort', onAbort);
    }
    if (chunks.some(viewChanged)) throw resizeError();
    return { chunks, length, encoding: config.encoding };
  };
  const bytes = async function bytes(readable, options) {
    const { chunks, length } = await collect(readable, options);
    const output = new Uint8Array(length);
    let offset = 0;
    for (const chunk of chunks) { output.set(chunk, offset); offset += chunk.byteLength; }
    return output;
  };
  globalThis.__cruft_stream_iter_bytes = bytes;
  globalThis.__cruft_stream_iter_text = async function text(readable, options) {
    const output = await bytes(readable, options);
    return new TextDecoder((options && options.encoding) || 'utf-8', { fatal: true }).decode(output);
  };
  globalThis.__cruft_stream_iter_array = async function array(readable, options) {
    const { chunks } = await collect(readable, options);
    return chunks;
  };
  globalThis.__cruft_stream_iter_array_buffer = async function arrayBuffer(readable, options) {
    const output = await bytes(readable, options);
    return output.buffer;
  };
  globalThis.__cruft_stream_iter_dump = async function dump(readable, options) {
    const config = optionsForConsumer(options);
    const source = typeof readable === 'string' || readable instanceof Uint8Array ||
      ArrayBuffer.isView(readable) || readable instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && readable instanceof SharedArrayBuffer ? [readable] : readable;
    let length = 0;
    for await (const batch of source) {
      if (options && options.signal && options.signal.aborted) {
        throw options.signal.reason || abortError();
      }
      for (const chunk of partsOf(batch)) {
        length += chunk.byteLength;
        if (config.limit !== undefined && length > config.limit) {
          const e = new RangeError('stream/iter byte limit exceeded');
          e.code = 'ERR_OUT_OF_RANGE';
          throw e;
        }
      }
    }
  };
  globalThis.__cruft_stream_iter_dump_sync = function dumpSync(readable, options) {
    const config = optionsForConsumer(options);
    const source = typeof readable === 'string' || readable instanceof Uint8Array ||
      ArrayBuffer.isView(readable) || readable instanceof ArrayBuffer || typeof SharedArrayBuffer !== 'undefined' && readable instanceof SharedArrayBuffer ? [readable] : readable;
    if (!source || typeof source[Symbol.iterator] !== 'function') {
      const e = new TypeError('The "iterable" argument must be streamable');
      e.code = 'ERR_INVALID_ARG_TYPE';
      throw e;
    }
    let length = 0;
    for (const batch of source) {
      if (options && options.signal && options.signal.aborted) {
        throw options.signal.reason || abortError();
      }
      for (const chunk of partsOf(batch)) {
        length += chunk.byteLength;
        if (config.limit !== undefined && length > config.limit) {
          const e = new RangeError('stream/iter byte limit exceeded');
          e.code = 'ERR_OUT_OF_RANGE';
          throw e;
        }
      }
    }
  };
})();
"#;

    rt.define_global_property("__cruft_stream_iter_from_source", from_async_for_share);
    rt.define_global_property("__cruft_stream_iter_from_sync_source", from_sync_for_share);
    rt.define_global_property("__cruft_stream_iter_pull_sync_source", pull_sync_for_share);
    let _ = rt.run_script(STREAM_ITER_PUSH_JS, "cruft:internal/stream-iter-push.js");
    rt.define_global_property("__cruft_stream_iter_from_source", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_from_sync_source", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_pull_sync_source", Value::Undefined);
    let push = rt.global_get("__cruft_stream_iter_push");
    let duplex = rt.global_get("__cruft_stream_iter_duplex");
    let ondrain = rt.global_get("__cruft_stream_iter_ondrain");
    let tap = rt.global_get("__cruft_stream_iter_tap");
    let pull = rt.global_get("__cruft_stream_iter_pull");
    rt.set_global_property_enumerable("__cruft_stream_iter_tap", false);
    rt.set_global_property_enumerable("__cruft_stream_iter_pull", false);
    let from_writable = rt.global_get("__cruft_stream_iter_from_writable");
    let from_readable = rt.global_get("__cruft_stream_iter_from_readable");
    let to_writable = rt.global_get("__cruft_stream_iter_to_writable");
    let merge = rt.global_get("__cruft_stream_iter_merge");
    let broadcast = rt.global_get("__cruft_stream_iter_broadcast");
    let broadcast_from = match &broadcast {
        Value::Object(id) => rt.object_get(*id, "from"),
        _ => Value::Undefined,
    };
    let broadcast_roots = match &broadcast {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(
        rt,
        namespace,
        "broadcast",
        broadcast_roots,
        move |rt, args| rt.call_function(broadcast.clone(), Value::Undefined, args.to_vec()),
    );
    let share = rt.global_get("__cruft_stream_iter_share");
    let share_sync = rt.global_get("__cruft_stream_iter_share_sync");
    let pipe_to = rt.global_get("__cruft_stream_iter_pipe_to");
    let pipe_to_sync = rt.global_get("__cruft_stream_iter_pipe_to_sync");
    let text = rt.global_get("__cruft_stream_iter_text");
    let bytes = rt.global_get("__cruft_stream_iter_bytes");
    let array = rt.global_get("__cruft_stream_iter_array");
    let array_buffer = rt.global_get("__cruft_stream_iter_array_buffer");
    let dump = rt.global_get("__cruft_stream_iter_dump");
    let dump_sync = rt.global_get("__cruft_stream_iter_dump_sync");
    let push_roots = match &push {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(rt, namespace, "push", push_roots, move |rt, args| {
        rt.call_function(push.clone(), Value::Undefined, args.to_vec())
    });
    let duplex_roots = match &duplex {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(rt, namespace, "duplex", duplex_roots, move |rt, args| {
        rt.call_function(duplex.clone(), Value::Undefined, args.to_vec())
    });
    let ondrain_roots = match &ondrain {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(rt, namespace, "ondrain", ondrain_roots, move |rt, args| {
        rt.call_function(ondrain.clone(), Value::Undefined, args.to_vec())
    });
    for (name, helper) in [
        ("tap", tap),
        ("pull", pull),
        ("merge", merge),
        ("fromWritable", from_writable),
        ("fromReadable", from_readable),
        ("toWritable", to_writable),
        ("toReadable", to_readable),
        ("toReadableSync", to_readable_sync),
        ("share", share),
        ("shareSync", share_sync),
        ("pipeTo", pipe_to),
        ("pipeToSync", pipe_to_sync),
    ] {
        let roots = match &helper {
            Value::Object(id) => vec![*id],
            _ => Vec::new(),
        };
        register_method_rooted(rt, namespace, name, roots, move |rt, args| {
            rt.call_function(helper.clone(), Value::Undefined, args.to_vec())
        });
    }
    let text_roots = match &text {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(rt, namespace, "text", text_roots, move |rt, args| {
        rt.call_function(text.clone(), Value::Undefined, args.to_vec())
    });
    let bytes_roots = match &bytes {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    register_method_rooted(rt, namespace, "bytes", bytes_roots, move |rt, args| {
        rt.call_function(bytes.clone(), Value::Undefined, args.to_vec())
    });
    for (name, helper) in [
        ("array", array),
        ("arrayBuffer", array_buffer),
        ("dump", dump),
        ("dumpSync", dump_sync),
    ] {
        let roots = match &helper {
            Value::Object(id) => vec![*id],
            _ => Vec::new(),
        };
        register_method_rooted(rt, namespace, name, roots, move |rt, args| {
            rt.call_function(helper.clone(), Value::Undefined, args.to_vec())
        });
    }
    rt.define_global_property("__cruft_stream_iter_push", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_merge", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_from_writable", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_from_readable", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_to_writable", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_duplex", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_ondrain", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_pipe_to", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_pipe_to_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_share", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_share_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_broadcast", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_text", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_bytes", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_array", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_array_buffer", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_dump", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_dump_sync", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_to_readable", Value::Undefined);
    rt.define_global_property("__cruft_stream_iter_to_readable_sync", Value::Undefined);

    for name in [
        "toStreamable",
        "toAsyncStreamable",
        "broadcastProtocol",
        "shareProtocol",
        "shareSyncProtocol",
        "drainableProtocol",
    ] {
        let symbol = rt
            .symbol_for_via(&[Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(format!("Stream.{name}")),
            ))])
            .unwrap_or_else(|_| Value::Symbol(Rc::new(format!("@@sym:Stream.{name}"))));
        rt.object_set(namespace, name.into(), symbol);
    }

    for (name, public_method, helper) in [
        ("Share", "from", "share"),
        ("SyncShare", "fromSync", "shareSync"),
    ] {
        let ctor = new_object(rt);
        rt.object_set(ctor, public_method.into(), rt.object_get(namespace, helper));
        rt.object_set(namespace, name.into(), Value::Object(ctor));
    }
    let broadcast_ctor = new_object(rt);
    rt.object_set(broadcast_ctor, "from".into(), broadcast_from);
    rt.object_set(namespace, "Broadcast".into(), Value::Object(broadcast_ctor));

    let stream_namespace = new_object(rt);
    for name in [
        "push",
        "duplex",
        "from",
        "fromSync",
        "pull",
        "pullSync",
        "pipeTo",
        "pipeToSync",
        "bytes",
        "text",
        "arrayBuffer",
        "array",
        "dump",
        "bytesSync",
        "textSync",
        "arrayBufferSync",
        "arraySync",
        "dumpSync",
        "merge",
        "broadcast",
        "fromWritable",
        "toWritable",
        "toReadable",
        "toReadableSync",
        "share",
        "shareSync",
        "tap",
        "tapSync",
        "ondrain",
        "toStreamable",
        "toAsyncStreamable",
        "broadcastProtocol",
        "shareProtocol",
        "shareSyncProtocol",
        "drainableProtocol",
        "Broadcast",
        "Share",
        "SyncShare",
    ] {
        rt.object_set(
            stream_namespace,
            name.into(),
            rt.object_get(namespace, name),
        );
    }
    let _ = rt.object_freeze_via(&Value::Object(stream_namespace));
    rt.object_set(namespace, "Stream".into(), Value::Object(stream_namespace));

    rt.define_global_property("stream_iter", Value::Object(namespace));
}

const WEB_STREAM_TRANSFER_JS: &str = r#"
globalThis.__cruft_transfer_web_stream_src = (function transferWebStream(obj) {
  const locked = (what) => new DOMException('Cannot transfer a locked ' + what, 'DataCloneError');
  function readable(source) {
    if (source.locked) throw locked('ReadableStream');
    const reader = source.getReader();
    return new ReadableStream({
      pull(controller) {
        return reader.read().then(({ value, done }) => {
          if (done) controller.close(); else controller.enqueue(value);
        });
      },
      cancel(reason) { return reader.cancel(reason); },
    });
  }
  function writable(sink) {
    if (sink.locked) throw locked('WritableStream');
    const writer = sink.getWriter();
    return new WritableStream({
      write(chunk) { return writer.write(chunk); },
      close() { return writer.close(); },
      abort(reason) { return writer.abort(reason); },
    });
  }
  if (typeof ReadableStream === 'function' && obj instanceof ReadableStream) return readable(obj);
  if (typeof WritableStream === 'function' && obj instanceof WritableStream) return writable(obj);
  if (typeof TransformStream === 'function' && obj instanceof TransformStream) {
    if (obj.readable.locked) throw locked('ReadableStream');
    if (obj.writable.locked) throw locked('WritableStream');
    const reader = obj.readable.getReader();
    const writer = obj.writable.getWriter();
    return new TransformStream({
      start(controller) {
        const pump = () => reader.read().then(({ value, done }) => {
          if (done) { try { controller.terminate(); } catch {} return; }
          controller.enqueue(value);
          return pump();
        }, (error) => controller.error(error));
        pump();
      },
      transform(chunk) { return writer.write(chunk); },
      flush() { return writer.close(); },
    });
  }
  return undefined;
});
"#;

pub fn install_web_stream_transfer_helper(rt: &mut Runtime) {
    let helper = crate::register::make_callable(rt, "transferWebStream", |rt, args| {
        let implementation = match rt
            .engine_helpers
            .get("__cruft_transfer_web_stream_impl")
            .cloned()
        {
            Some(f) => f,
            None => {

                rt.run_script(
                    WEB_STREAM_TRANSFER_JS,
                    "cruft:internal/webstreams/transfer.js",
                )?;
                let f = rt.global_get("__cruft_transfer_web_stream_src");
                rt.run_script(
                    "delete globalThis.__cruft_transfer_web_stream_src;",
                    "cruft:internal/webstreams/transfer.js",
                )?;
                rt.set_engine_helper_with_satb(
                    "__cruft_transfer_web_stream_impl".to_string(),
                    f.clone(),
                );
                f
            }
        };
        rt.call_function(implementation, Value::Undefined, args.to_vec())
    });
    rt.set_engine_helper_with_satb(
        "__cruft_transfer_web_stream".to_string(),
        Value::Object(helper),
    );
}
