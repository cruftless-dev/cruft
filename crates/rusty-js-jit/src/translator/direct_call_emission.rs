use super::direct_call_facts::DirectCallLeaf;
use cranelift_codegen::ir::{InstBuilder, Value as ClValue};
use cranelift_frontend::FunctionBuilder;

pub(super) fn emit_indexed_leaf_result(
    builder: &mut FunctionBuilder,
    arg0_f64: ClValue,
    leaf: DirectCallLeaf,
) -> Result<ClValue, DirectCallLeaf> {
    match leaf {
        DirectCallLeaf::Arg0AddConst(n) => {
            let c = builder.ins().f64const(n);
            Ok(builder.ins().fadd(arg0_f64, c))
        }
        DirectCallLeaf::Arg0SubConst(n) => {
            let c = builder.ins().f64const(n);
            Ok(builder.ins().fsub(arg0_f64, c))
        }
        DirectCallLeaf::Arg0MulConst(n) => {
            let c = builder.ins().f64const(n);
            Ok(builder.ins().fmul(arg0_f64, c))
        }
        other => Err(other),
    }
}
