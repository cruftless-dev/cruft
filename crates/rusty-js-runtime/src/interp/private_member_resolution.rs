use super::{Frame, Runtime, RuntimeError};
use crate::interp::lejit_osr_invoke_telemetry::{
    trace_class_private_method_admission_private_get_hit,
    trace_class_private_method_admission_private_get_miss,
};
use crate::value::{InternalKind, ObjectRef, Value};

pub(super) fn private_key_for_home(key: &str, home: ObjectRef) -> String {
    format!("{}@@{}", key, home.0)
}

pub(super) fn require_private_get_object_receiver(
    rt: &mut Runtime,
    key: &str,
    receiver: &Value,
) -> Result<(), RuntimeError> {
    if key.starts_with('#') && !matches!(receiver, Value::Object(_)) {
        return Err(rt.make_type_error_throw(&format!(
            "Cannot read private member {} from a non-object",
            key
        )));
    }
    Ok(())
}

pub(super) fn private_frame_keys(
    rt: &Runtime,
    frame: &Frame<'_>,
    key: &str,
) -> Vec<(String, Option<ObjectRef>)> {
    let mut keys = Vec::new();
    if let Some(home) = frame.private_home {
        keys.push((private_key_for_home(key, home), Some(home)));
        if rt.obj(home).has_declared_private_name(key) {
            return keys;
        }
        if let Value::Object(proto_home) = rt.object_get(home, "prototype") {
            keys.push((private_key_for_home(key, proto_home), Some(proto_home)));
            if rt.obj(proto_home).has_declared_private_name(key) {
                return keys;
            }
        }

        if let Value::Object(ctor_home) = rt.object_get(home, "constructor") {
            if ctor_home != home {
                keys.push((private_key_for_home(key, ctor_home), Some(ctor_home)));
                if rt.obj(ctor_home).has_declared_private_name(key) {
                    return keys;
                }
            }
        }
    }
    for home in &frame.private_outer_homes {
        keys.push((private_key_for_home(key, *home), Some(*home)));
        if rt.obj(*home).has_declared_private_name(key) {
            return keys;
        }
        if let Value::Object(proto_home) = rt.object_get(*home, "prototype") {
            keys.push((private_key_for_home(key, proto_home), Some(proto_home)));
            if rt.obj(proto_home).has_declared_private_name(key) {
                return keys;
            }
        }
        if let Value::Object(ctor_home) = rt.object_get(*home, "constructor") {
            if ctor_home != *home {
                keys.push((private_key_for_home(key, ctor_home), Some(ctor_home)));
                if rt.obj(ctor_home).has_declared_private_name(key) {
                    return keys;
                }
            }
        }
    }
    keys.push((key.to_string(), None));
    keys
}

pub(super) fn private_home_is_static(rt: &Runtime, home: ObjectRef) -> bool {
    matches!(
        rt.obj(home).internal_kind,
        InternalKind::Function(_) | InternalKind::Closure(_) | InternalKind::BoundFunction(_)
    )
}

pub(super) fn object_get_private(rt: &Runtime, id: ObjectRef, key: &str) -> Option<Value> {
    let mut cur = Some(id);
    while let Some(c) = cur {
        let o = rt.obj(c);
        if let Some(v) = o.get_private(key) {
            return Some(v.clone());
        }
        cur = o.proto;
    }
    None
}

pub(super) fn object_get_private_candidate(
    rt: &Runtime,
    id: ObjectRef,
    key: &str,
    home: Option<ObjectRef>,
) -> Option<Value> {
    if home.is_some_and(|home| private_home_is_static(rt, home)) {
        return rt.obj(id).get_private(key).cloned();
    }
    if home.is_some_and(|home| rt.obj(id).is_private_home_pending(home)) {
        return None;
    }
    object_get_private(rt, id, key)
}

pub(super) fn find_getter_candidate(
    rt: &Runtime,
    id: ObjectRef,
    key: &str,
    home: Option<ObjectRef>,
) -> Option<Value> {
    if home.is_some_and(|home| private_home_is_static(rt, home)) {
        return rt.obj(id).get_own(key).and_then(|d| d.getter.clone());
    }
    if home.is_some_and(|home| rt.obj(id).is_private_home_pending(home)) {
        return None;
    }
    rt.find_getter(id, key)
}

pub(super) fn find_setter_candidate(
    rt: &Runtime,
    id: ObjectRef,
    key: &str,
    home: Option<ObjectRef>,
) -> Option<Value> {
    if home.is_some_and(|home| private_home_is_static(rt, home)) {
        return rt.obj(id).get_own(key).and_then(|d| d.setter.clone());
    }
    if home.is_some_and(|home| rt.obj(id).is_private_home_pending(home)) {
        return None;
    }
    rt.find_setter(id, key)
}

pub(super) fn object_get_private_for_frame(
    rt: &Runtime,
    frame: &Frame<'_>,
    id: ObjectRef,
    key: &str,
) -> Option<Value> {
    let trace = std::env::var_os("CRUFT_LEJIT_CLASS_PRIVATE_METHOD_ADMISSION_WITNESS").is_some();
    let candidates = private_frame_keys(rt, frame, key);
    for (candidate, home) in candidates {
        if let Some(value) = object_get_private_candidate(rt, id, &candidate, home) {
            if trace {
                let value_kind = match &value {
                    Value::Undefined => "undefined",
                    Value::Null => "null",
                    Value::Boolean(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    Value::BigInt(_) => "bigint",
                    Value::Symbol(_) => "symbol",
                    Value::Object(_) => "object",
                };
                trace_class_private_method_admission_private_get_hit(
                    key, id, &candidate, home, value_kind,
                );
            }
            return Some(value);
        }
        if trace {
            let receiver_obj = rt.obj(id);
            trace_class_private_method_admission_private_get_miss(
                key,
                id,
                &candidate,
                home,
                receiver_obj.private_home,
                receiver_obj.private_outer_homes.len(),
                receiver_obj.is_private_method(&candidate),
                receiver_obj.get_private(&candidate).is_some(),
            );
        }
    }
    None
}

pub(super) fn find_getter_for_frame(
    rt: &Runtime,
    frame: &Frame<'_>,
    id: ObjectRef,
    key: &str,
) -> Option<Value> {
    for (candidate, home) in private_frame_keys(rt, frame, key) {
        if let Some(value) = find_getter_candidate(rt, id, &candidate, home) {
            return Some(value);
        }
    }
    None
}

pub(super) fn get_private_property_or_getter_for_frame(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    id: ObjectRef,
    receiver: &Value,
    key: &str,
) -> Result<Value, RuntimeError> {
    match object_get_private_for_frame(rt, frame, id, key) {
        Some(value) => Ok(value),
        None => {
            if let Some(getter) = find_getter_for_frame(rt, frame, id, key) {
                rt.call_getter_function(getter, receiver.clone(), key)
            } else {
                Err(rt.make_type_error_throw(&format!(
                    "Cannot read private member {} from an object whose class did not declare it",
                    key
                )))
            }
        }
    }
}

pub(super) fn find_setter_for_frame(
    rt: &Runtime,
    frame: &Frame<'_>,
    id: ObjectRef,
    key: &str,
) -> Option<Value> {
    for (candidate, home) in private_frame_keys(rt, frame, key) {
        if let Some(value) = find_setter_candidate(rt, id, &candidate, home) {
            return Some(value);
        }
    }
    None
}

pub(super) fn try_dispatch_setprop_private_member_write(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    id: ObjectRef,
    key: &str,
    value: &Value,
) -> Result<bool, RuntimeError> {
    if !key.starts_with('#') {
        return Ok(false);
    }
    if let Some(setter) = find_setter_for_frame(rt, frame, id, key) {
        rt.call_function(setter, Value::Object(id), vec![value.clone()])?;
    } else if find_getter_for_frame(rt, frame, id, key).is_some()
        || private_method_in_chain_for_frame(rt, frame, id, key)
    {
        return Err(rt.make_type_error_throw(&format!("Cannot write private member '{}'", key)));
    } else if object_get_private_for_frame(rt, frame, id, key).is_none() {
        return Err(
            rt.make_type_error_throw(&format!("Cannot write missing private field '{}'", key))
        );
    } else {

        set_private_for_frame(rt, frame, id, key, value.clone());
    }
    frame.push(value.clone());
    Ok(true)
}

pub(super) fn set_private_for_frame(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    id: ObjectRef,
    key: &str,
    value: Value,
) -> bool {
    let candidates = private_frame_keys(rt, frame, key);
    let target: Option<String> = candidates
        .iter()
        .find(|(candidate, home)| object_get_private_candidate(rt, id, candidate, *home).is_some())
        .map(|(candidate, _)| candidate.clone())
        .or_else(|| candidates.first().map(|(candidate, _)| candidate.clone()));
    rt.remember_new_value_edge(id, &value);
    match target {
        Some(candidate) => rt.obj_mut(id).set_private(&candidate, value),
        None => rt.obj_mut(id).set_private(key, value),
    }
}

pub(super) fn private_method_in_chain_for_frame(
    rt: &Runtime,
    frame: &Frame<'_>,
    id: ObjectRef,
    key: &str,
) -> bool {
    for (candidate, home) in private_frame_keys(rt, frame, key) {
        let found = if home.is_some_and(|home| private_home_is_static(rt, home)) {
            rt.obj(id).is_private_method(&candidate)
        } else if home.is_some_and(|home| rt.obj(id).is_private_home_pending(home)) {
            false
        } else {
            object_private_method_in_chain(rt, id, &candidate)
        };
        if found {
            return true;
        }
    }
    false
}

pub(super) fn object_private_method_in_chain(rt: &Runtime, id: ObjectRef, key: &str) -> bool {
    let mut cur = Some(id);
    while let Some(c) = cur {
        let o = rt.obj(c);
        if o.is_private_method(key) {
            return true;
        }
        cur = o.proto;
    }
    false
}
