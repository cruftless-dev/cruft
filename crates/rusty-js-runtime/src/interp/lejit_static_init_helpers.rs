use super::frame::JIT_STATIC_INIT_ROOTS;
use super::lejit_value_domain::call_direct4_lane_to_value;
use super::runtime_env::cruft_env_var_os;
use super::{
    current_runtime_for_jit_helper, record_synthetic_deopt, record_synthetic_helper_deopt,
};
use crate::value::Value;
use std::cell::Cell;

thread_local! {
    static ROOT_NEW_ARRAY_UNTIL_PUSH: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn replace_root_new_array_until_push(enabled: bool) -> bool {
    ROOT_NEW_ARRAY_UNTIL_PUSH.with(|slot| slot.replace(enabled))
}

pub(super) fn restore_root_new_array_until_push(previous: bool) {
    ROOT_NEW_ARRAY_UNTIL_PUSH.with(|slot| slot.set(previous));
}

fn root_new_array_until_push_enabled() -> bool {
    ROOT_NEW_ARRAY_UNTIL_PUSH.with(Cell::get)
}

fn push_jit_static_init_root(id: rusty_js_gc::ObjectId, capacity: i64) {
    if capacity <= 0 {
        return;
    }
    let remaining = u16::try_from(capacity).unwrap_or(u16::MAX);
    JIT_STATIC_INIT_ROOTS.with(|roots| roots.borrow_mut().push((id, remaining)));
}

fn retire_jit_static_init_root(id: rusty_js_gc::ObjectId) {
    JIT_STATIC_INIT_ROOTS.with(|roots| {
        let mut roots = roots.borrow_mut();
        if let Some(pos) = roots.iter().rposition(|(root_id, _)| *root_id == id) {
            if roots[pos].1 <= 1 {
                roots.remove(pos);
            } else {
                roots[pos].1 -= 1;
            }
        }
    });
}

pub(super) extern "C" fn runtime_new_object(static_init_capacity: i64) -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_new_object") else {
        return 0;
    };
    let id = rt.alloc_object(crate::value::Object::new_ordinary());
    push_jit_static_init_root(id, static_init_capacity);
    id.0 as i64
}

pub(super) extern "C" fn runtime_new_array() -> i64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_new_array") else {
        return 0;
    };
    let id = rt.alloc_object(crate::value::Object::new_array());
    let o = rt.obj_mut(id);
    o.array_dense = true;
    o.array_packed = true;
    o.array_packed_all_safe_i64 = true;
    if cruft_env_var_os("CRUFT_LEJIT_ENTRY_OBJECT_MATERIALIZATION_AFTER_CALL_EXECUTE").is_some()
        || root_new_array_until_push_enabled()
    {
        push_jit_static_init_root(id, 1);
    }
    id.0 as i64
}

pub(super) fn retire_jit_new_array_root_after_push(id: rusty_js_gc::ObjectId) {
    retire_jit_static_init_root(id);
}

pub(super) extern "C" fn runtime_initprop_object_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_obj_idx: i64,
) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_initprop_object_on_object") else {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => {
            record_synthetic_helper_deopt(prop_name_idx as u32);
            return;
        }
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let value_id = rusty_js_gc::ObjectId(value_obj_idx as u32);
    let receiver_ok = rt.heap.get(receiver_id).is_some();
    let value_ok = rt.heap.get(value_id).is_some();
    if !receiver_ok || !value_ok {
        if cruft_env_var_os("CRUFT_LEJIT_INITPROP_HELPER_TRACE").is_some() {
            eprintln!(
                "[initprop-helper-trace] kind=object prop_idx={} name={} receiver_idx={} value_idx={} receiver_ok={} value_ok={} next=classify-static-init-value-domain",
                prop_name_idx, name, receiver_idx, value_obj_idx, receiver_ok, value_ok
            );
        }
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    }
    let constants_ptr = std::ptr::addr_of!(proto.constants) as usize;
    rt.init_literal_prop(
        receiver_id,
        constants_ptr,
        prop_name_idx as u16,
        name,
        Value::Object(value_id),
    );
    if cruft_env_var_os("CRUFT_LEJIT_INITPROP_HELPER_TRACE").is_some() {
        eprintln!(
            "[initprop-helper-trace] kind=object-success prop_idx={} name={} receiver_idx={} value_idx={} receiver_ok=true value_ok=true",
            prop_name_idx, name, receiver_idx, value_obj_idx
        );
    }
    retire_jit_static_init_root(receiver_id);
}

pub(super) extern "C" fn runtime_initprop_value_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_tag: i64,
    value_lane: f64,
) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_initprop_value_on_object") else {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => {
            record_synthetic_helper_deopt(prop_name_idx as u32);
            return;
        }
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    let receiver_ok = rt.heap.get(receiver_id).is_some();
    let Some(value) = call_direct4_lane_to_value(value_tag, value_lane) else {
        if cruft_env_var_os("CRUFT_LEJIT_INITPROP_HELPER_TRACE").is_some() {
            eprintln!(
                "[initprop-helper-trace] kind=value prop_idx={} name={} receiver_idx={} value_tag={} receiver_ok={} value_ok=false next=classify-static-init-value-domain",
                prop_name_idx, name, receiver_idx, value_tag, receiver_ok
            );
        }
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    };
    let value_ok = match value {
        Value::Object(id) => rt.heap.get(id).is_some(),
        _ => true,
    };
    if !receiver_ok || !value_ok {
        if cruft_env_var_os("CRUFT_LEJIT_INITPROP_HELPER_TRACE").is_some() {
            eprintln!(
                "[initprop-helper-trace] kind=value prop_idx={} name={} receiver_idx={} value_tag={} receiver_ok={} value_ok={} next=classify-static-init-value-domain",
                prop_name_idx, name, receiver_idx, value_tag, receiver_ok, value_ok
            );
        }
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    }
    let constants_ptr = std::ptr::addr_of!(proto.constants) as usize;
    rt.init_literal_prop(
        receiver_id,
        constants_ptr,
        prop_name_idx as u16,
        name,
        value.clone(),
    );
    if cruft_env_var_os("CRUFT_LEJIT_INITPROP_HELPER_TRACE").is_some() {
        eprintln!(
            "[initprop-helper-trace] kind=value-success prop_idx={} name={} receiver_idx={} value_tag={} value_lane={} receiver_ok=true value_ok=true value={:?}",
            prop_name_idx, name, receiver_idx, value_tag, value_lane, value
        );
    }
    retire_jit_static_init_root(receiver_id);
}

pub(super) extern "C" fn runtime_initprop_null_on_object(receiver_idx: i64, prop_name_idx: i64) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_initprop_null_on_object") else {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name = match proto.constants.get(prop_name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => {
            record_synthetic_helper_deopt(prop_name_idx as u32);
            return;
        }
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(receiver_id).is_none() {
        record_synthetic_helper_deopt(prop_name_idx as u32);
        return;
    }
    let constants_ptr = std::ptr::addr_of!(proto.constants) as usize;
    rt.init_literal_prop(
        receiver_id,
        constants_ptr,
        prop_name_idx as u16,
        name,
        Value::Null,
    );
    retire_jit_static_init_root(receiver_id);
}

pub(super) extern "C" fn runtime_initindex_on_array(
    receiver_idx: i64,
    index_i64: i64,
    value_tag: i64,
    value_lane: f64,
) {
    let Some(rt) = current_runtime_for_jit_helper("runtime_initindex_on_array") else {
        record_synthetic_deopt(0);
        return;
    };
    if index_i64 < 0 {
        record_synthetic_deopt(0);
        return;
    }
    let id = rusty_js_gc::ObjectId(receiver_idx as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return;
    }
    let Some(value) = call_direct4_lane_to_value(value_tag, value_lane) else {
        record_synthetic_deopt(0);
        return;
    };
    rt.object_set(id, index_i64.to_string(), value);
}
