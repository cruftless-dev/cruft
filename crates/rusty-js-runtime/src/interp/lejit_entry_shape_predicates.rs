
use rusty_js_bytecode::op::{op_from_byte, Op};

pub(super) fn lejit_entry_ushr_imul_context_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    proto
        .bytecode
        .iter()
        .any(|byte| op_from_byte(*byte) == Some(Op::UShr))
        && proto.constants.entries().iter().any(|constant| {
            matches!(
                constant,
                rusty_js_bytecode::constants::Constant::String(name) if name == "imul"
            )
        })
}
