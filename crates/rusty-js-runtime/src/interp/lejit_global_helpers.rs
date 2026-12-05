use super::{current_runtime_for_jit_helper, record_synthetic_deopt};
use crate::value::Value;

pub(super) extern "C" fn runtime_setglobal_var(name_idx: i64, value: f64) {
    let proto_ptr = rusty_js_jit::get_current_proto();
    let Some(rt) = current_runtime_for_jit_helper("runtime_setglobal_var") else {
        record_synthetic_deopt(name_idx as u32);
        return;
    };
    if proto_ptr == 0 {
        record_synthetic_deopt(name_idx as u32);
        return;
    }
    let proto: &rusty_js_bytecode::compiler::FunctionProto =
        unsafe { &*(proto_ptr as *const rusty_js_bytecode::compiler::FunctionProto) };
    let name: String = match proto.constants.get(name_idx as u16) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.clone(),
        _ => {
            record_synthetic_deopt(name_idx as u32);
            return;
        }
    };
    rt.mirror_eval_global_var(&name, Value::Number(value));
}
