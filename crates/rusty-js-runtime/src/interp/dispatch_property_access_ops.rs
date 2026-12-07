use super::runtime_profiles::{
    interp_member_op_profile_key, record_array_length_getprop_profile, record_index_get_profile,
    record_index_set_profile, record_setindex_timing_profile, setindex_timing_profile_enabled,
    ArrayLengthGetPropClass, IndexOpGetClass, IndexOpSetClass, InterpOpProfileGuard,
    SetIndexTimingClass,
};
use super::{Frame, Runtime, RuntimeError};
use crate::value::{InternalKind, ObjectRef, PropertyKey, Value};
use rusty_js_bytecode::op::{decode_u16, Op};
use std::rc::Rc;

fn property_transport_profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_PROFILE_PROPERTY_TRANSPORT").is_some())
}

fn record_property_transport(
    receiver: &Value,
    key: &str,
    phase: &str,
    rows: &std::sync::atomic::AtomicU64,
) {
    if !property_transport_profile_enabled() {
        return;
    }
    let row = rows.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row == 1 || row.is_power_of_two() {
        let receiver_class = match receiver {
            Value::Object(_) => "object",
            Value::String(_) => "string",
            Value::Null | Value::Undefined => "nullish",
            _ => "primitive",
        };
        eprintln!("[property-transport-{phase}] rows={row} receiver={receiver_class} key={key}");
    }
}

pub(super) fn record_property_transport_prelude(receiver: &Value, key: &str) {
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    record_property_transport(receiver, key, "get", &ROWS);
}

pub(super) fn record_property_transport_store(receiver: &Value, key: &str) {
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    record_property_transport(receiver, key, "set", &ROWS);
}

pub(super) struct DispatchSetIndexPrelude {
    pub(super) effective_strict: bool,
    pub(super) value: Value,
    pub(super) key_v: Value,
    pub(super) obj_v: Value,
}

pub(super) fn execute_dispatch_setindex_prelude(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    op: Op,
) -> Result<DispatchSetIndexPrelude, RuntimeError> {
    let effective_strict = frame.strict || matches!(op, Op::SetIndexStrict);
    let value = frame.pop()?;
    let key_v = frame.pop()?;
    let obj_v = frame.pop()?;
    let index_set_class = match &obj_v {
        Value::Undefined | Value::Null => IndexOpSetClass::Nullish,
        Value::Object(id) if rt.is_integer_indexed_typed_array_view(*id) => {
            IndexOpSetClass::TypedArray
        }
        Value::Object(id)
            if matches!(rt.obj(*id).internal_kind, InternalKind::Array)
                && (rt.obj(*id).array_dense || rt.obj(*id).array_packed) =>
        {
            IndexOpSetClass::ArrayDense
        }
        Value::Object(id) if matches!(rt.obj(*id).internal_kind, InternalKind::Array) => {
            IndexOpSetClass::ArrayOther
        }
        Value::Object(_) => IndexOpSetClass::ObjectOther,
        _ => IndexOpSetClass::Primitive,
    };
    record_index_set_profile(index_set_class);
    Ok(DispatchSetIndexPrelude {
        effective_strict,
        value,
        key_v,
        obj_v,
    })
}

pub(super) struct DispatchSetIndexPropertyKeyPrelude {
    pub(super) key_pk: PropertyKey,
    pub(super) key_value: Value,
    pub(super) key: String,
}

pub(super) fn execute_dispatch_setindex_property_key_prelude(
    rt: &mut Runtime,
    key_v: &Value,
    profile: &mut Option<InterpOpProfileGuard>,
) -> Result<DispatchSetIndexPropertyKeyPrelude, RuntimeError> {
    let timing_start = setindex_timing_profile_enabled().then(std::time::Instant::now);
    let key_pk = rt.to_property_key(key_v)?;
    if let Some(start) = timing_start {
        record_setindex_timing_profile(
            SetIndexTimingClass::ToPropertyKey,
            start.elapsed().as_nanos() as u64,
        );
    }
    let key_value = match &key_pk {
        PropertyKey::Symbol(rc) => Value::Symbol(rc.clone()),
        PropertyKey::String(s) => Value::String(Rc::new(crate::value::JsString::from(s.clone()))),
    };
    let key = key_pk.as_str().to_string();
    if let Some(profile) = profile.as_mut() {
        profile.set_member_key(match &key_pk {
            PropertyKey::String(_) => interp_member_op_profile_key(&key),
            PropertyKey::Symbol(_) => "@@symbol".to_string(),
        });
    }
    Ok(DispatchSetIndexPropertyKeyPrelude {
        key_pk,
        key_value,
        key,
    })
}

pub(super) fn execute_dispatch_getprop_array_length_direct_specialization(
    rt: &Runtime,
    frame: &Frame<'_>,
    pc: usize,
    op: Op,
    id: ObjectRef,
) -> Value {
    record_array_length_getprop_profile(ArrayLengthGetPropClass::ArrayDirect);
    if op == Op::GetProp {
        unsafe {
            let ptr = frame.bytecode.as_ptr() as *mut u8;
            ptr.add(pc).write(Op::GetArrayLengthDirect as u8);
        }
        super::bytecode_utils::note_bytecode_rewrite();
    }
    rt.array_length_direct_value(id)
}

pub(super) enum DispatchGetArrayLengthDirectAction {
    FallThrough,
    Continue,
}

pub(super) fn execute_dispatch_get_array_length_direct_op(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
) -> Result<DispatchGetArrayLengthDirectAction, RuntimeError> {
    let _idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let receiver = frame.pop()?;
    if let Value::Object(id) = receiver {
        if matches!(rt.obj(id).internal_kind, InternalKind::Array) {
            record_array_length_getprop_profile(ArrayLengthGetPropClass::ArrayDirect);
            frame.push(rt.array_length_direct_value(id));
            Ok(DispatchGetArrayLengthDirectAction::FallThrough)
        } else {
            unsafe {
                let ptr = frame.bytecode.as_ptr() as *mut u8;
                ptr.add(pc).write(Op::GetProp as u8);
            }
            super::bytecode_utils::note_bytecode_rewrite();
            frame.push(Value::Object(id));
            frame.pc = pc;
            Ok(DispatchGetArrayLengthDirectAction::Continue)
        }
    } else {
        unsafe {
            let ptr = frame.bytecode.as_ptr() as *mut u8;
            ptr.add(pc).write(Op::GetProp as u8);
        }
        super::bytecode_utils::note_bytecode_rewrite();
        frame.push(receiver);
        frame.pc = pc;
        Ok(DispatchGetArrayLengthDirectAction::Continue)
    }
}

pub(super) fn receiver_is_array(rt: &Runtime, id: ObjectRef) -> bool {
    matches!(rt.obj(id).internal_kind, InternalKind::Array)
}

pub(super) fn execute_dispatch_getprop_ordinary_lookup_prelude(
    rt: &mut Runtime,
    receiver: &Value,
    key: &str,
) -> Result<(), super::RuntimeError> {
    record_property_transport_prelude(receiver, key);
    if key == "length" {
        record_array_length_getprop_profile(ArrayLengthGetPropClass::ObjectOther);
    }
    super::module_namespace_property_hooks::force_deferred_namespace_property_get(rt, receiver, key)
}

pub(super) fn execute_dispatch_getindex_profile_property_key_prelude(
    rt: &mut Runtime,
    receiver: &Value,
    key_value: &Value,
    profile: &mut Option<InterpOpProfileGuard>,
) -> Result<(bool, PropertyKey, String), RuntimeError> {
    let receiver_was_object = matches!(receiver, Value::Object(_));
    let key_pk = rt.to_property_key(key_value)?;
    let key = key_pk.as_str().to_string();
    let index_get_class = match receiver {
        Value::Object(id) if rt.is_integer_indexed_typed_array_view(*id) => {
            IndexOpGetClass::TypedArray
        }
        Value::Object(id)
            if matches!(rt.obj(*id).internal_kind, InternalKind::Array)
                && (rt.obj(*id).array_dense || rt.obj(*id).array_packed) =>
        {
            IndexOpGetClass::ArrayDense
        }
        Value::Object(id) if matches!(rt.obj(*id).internal_kind, InternalKind::Array) => {
            IndexOpGetClass::ArrayOther
        }
        Value::Object(_) => IndexOpGetClass::ObjectOther,
        Value::String(_) => IndexOpGetClass::StringPrimitive,
        _ => IndexOpGetClass::PrimitiveOther,
    };
    record_index_get_profile(index_get_class);
    if let Some(profile) = profile.as_mut() {
        profile.set_member_key(match &key_pk {
            PropertyKey::String(_) => interp_member_op_profile_key(&key),
            PropertyKey::Symbol(_) => "@@symbol".to_string(),
        });
    }
    if let Value::Object(id) = receiver {
        if matches!(key_pk, PropertyKey::String(_))
            && !rt.deferred_namespaces.is_empty()
            && rt.deferred_module_namespace_should_trigger(*id, &key)
        {
            rt.trigger_deferred_module_namespace(*id)?;
        }
    }
    Ok((receiver_was_object, key_pk, key))
}

pub(super) fn try_consume_dispatch_getprop_dynamic_method_cache_hit(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    key: &str,
    receiver: &Value,
    getprop_site_pc: usize,
    timer_getprop_t0: Option<std::time::Instant>,
) -> bool {
    if key.starts_with('#') {
        return false;
    }
    let Some(value) = rt.dynamic_method_getprop_cache_hit(frame, getprop_site_pc, receiver) else {
        return false;
    };
    let pending_receiver_expr = frame
        .last_lookup_name()
        .and_then(|s| Frame::public_lookup_expr(&s))
        .or_else(|| Frame::receiver_expr_from_getprop_span(frame, key));
    frame.last_property_lookup = pending_receiver_expr
        .as_ref()
        .map(|receiver| format!("{}.{}", receiver, key))
        .or_else(|| Some(key.to_string()));
    frame.last_local_hint = None;
    if let Some(t0) = timer_getprop_t0 {
        super::record_timer_getprop_timing(key, t0.elapsed().as_nanos());
    }
    frame.pending_method_name = Some(key.to_string());
    frame.pending_method_receiver_expr = pending_receiver_expr;
    frame.pending_method_getprop_pc = Some(getprop_site_pc);
    frame.push(value);
    true
}

pub(super) fn publish_dispatch_getprop_pending_method_result(
    frame: &mut Frame<'_>,
    key: String,
    value: Value,
    timer_getprop_t0: Option<std::time::Instant>,
) {
    let pending_receiver_expr = frame
        .last_lookup_name()
        .and_then(|s| Frame::public_lookup_expr(&s))
        .or_else(|| Frame::receiver_expr_from_getprop_span(frame, &key));
    frame.last_property_lookup = pending_receiver_expr
        .as_ref()
        .map(|receiver| format!("{}.{}", receiver, key))
        .or_else(|| Some(key.clone()));
    frame.last_local_hint = None;
    if let Some(t0) = timer_getprop_t0 {
        super::record_timer_getprop_timing(&key, t0.elapsed().as_nanos());
    }
    frame.pending_method_name = Some(key);
    frame.pending_method_receiver_expr = pending_receiver_expr;
    frame.pending_method_getprop_pc = Some(frame.pc - 3);
    frame.push(value);
}
