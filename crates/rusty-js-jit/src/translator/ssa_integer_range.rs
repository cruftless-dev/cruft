
use cranelift_codegen::ir::{
    types::I32, types::I64, DataFlowGraph, InstructionData, Opcode, Value, ValueDef,
};

const MAX_SAFE_INTEGER: i64 = (1_i64 << 53) - 1;

fn operand_range(dfg: &DataFlowGraph, value: Value) -> Option<(i64, i64)> {
    let value = dfg.resolve_aliases(value);
    if dfg.value_type(value) != I64 {
        return None;
    }
    let ValueDef::Result(inst, 0) = dfg.value_def(value) else {

        return None;
    };
    match dfg.insts[inst] {
        InstructionData::UnaryImm {
            opcode: Opcode::Iconst,
            imm,
        } => {
            let n = imm.bits();
            (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER)
                .contains(&n)
                .then_some((n, n))
        }
        InstructionData::Unary {
            opcode: Opcode::Sextend,
            arg,
        } if dfg.value_type(arg) == I32 => Some((i64::from(i32::MIN), i64::from(i32::MAX))),
        InstructionData::Unary {
            opcode: Opcode::Uextend,
            arg,
        } if dfg.value_type(arg) == I32 => Some((0, i64::from(u32::MAX))),
        _ => None,
    }
}

pub(super) fn proven_safe_integer_add(dfg: &DataFlowGraph, value: Value) -> bool {
    let value = dfg.resolve_aliases(value);
    if dfg.value_type(value) != I64 {
        return false;
    }
    let ValueDef::Result(inst, 0) = dfg.value_def(value) else {
        return false;
    };
    let InstructionData::Binary {
        opcode: Opcode::Iadd,
        args,
    } = dfg.insts[inst]
    else {
        return false;
    };
    let (Some((left_min, left_max)), Some((right_min, right_max))) =
        (operand_range(dfg, args[0]), operand_range(dfg, args[1]))
    else {
        return false;
    };

    left_min
        .checked_add(right_min)
        .is_some_and(|n| n >= -MAX_SAFE_INTEGER)
        && left_max
            .checked_add(right_max)
            .is_some_and(|n| n <= MAX_SAFE_INTEGER)
}
