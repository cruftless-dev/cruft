
use crate::value::{ObjectRef, PropertyKey, Value};

use super::lejit_env::lejit_reflect_set_false_trace_enabled;
use super::Runtime;

pub(super) fn trace_lejit_reflect_set_false(
    rt: &Runtime,
    reason: &str,
    target_id: ObjectRef,
    key: &PropertyKey,
    receiver: &Value,
) {
    if !lejit_reflect_set_false_trace_enabled() {
        return;
    }
    let target_obj = rt.obj(target_id);
    let target_has_own = target_obj.get_own(key.as_str()).is_some();
    let target_shape_has = target_obj.shape_get(key.as_str()).is_some();
    let target_dict_keys = target_obj
        .properties
        .keys()
        .take(8)
        .map(|key| format!("{key:?}"))
        .collect::<Vec<_>>()
        .join("|");
    match receiver {
        Value::Object(receiver_id) => {
            let receiver_obj = rt.obj(*receiver_id);
            let receiver_has_own = receiver_obj.get_own(key.as_str()).is_some();
            let receiver_shape_has = receiver_obj.shape_get(key.as_str()).is_some();
            let receiver_dict_keys = receiver_obj
                .properties
                .keys()
                .take(8)
                .map(|key| format!("{key:?}"))
                .collect::<Vec<_>>()
                .join("|");
            eprintln!(
                "[reflect-set-false-trace] reason={} target={} key={} target_has_own={} target_shape_has={} target_extensible={} target_kind={:?} target_keys={} receiver={} receiver_has_own={} receiver_shape_has={} receiver_extensible={} receiver_kind={:?} receiver_keys={}",
                reason,
                target_id.0,
                key.as_str(),
                target_has_own,
                target_shape_has,
                target_obj.extensible,
                target_obj.internal_kind,
                target_dict_keys,
                receiver_id.0,
                receiver_has_own,
                receiver_shape_has,
                receiver_obj.extensible,
                receiver_obj.internal_kind,
                receiver_dict_keys
            );
        }
        other => {
            eprintln!(
                "[reflect-set-false-trace] reason={} target={} key={} target_has_own={} target_shape_has={} target_extensible={} target_kind={:?} target_keys={} receiver_non_object={:?}",
                reason,
                target_id.0,
                key.as_str(),
                target_has_own,
                target_shape_has,
                target_obj.extensible,
                target_obj.internal_kind,
                target_dict_keys,
                other
            );
        }
    }
}
