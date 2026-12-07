use super::bytecode_utils::read_u16_checked;
use super::consume_op;
use super::lejit_osr_types::{
    CapturedMethod0AssignUpvalueFact, CapturedNumericFalseGuardForward0Fact,
};
use crate::value::CapturedBinding;
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::op::{op_from_byte, Op};

pub(super) fn captured_method0_assign_upvalue_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedMethod0AssignUpvalueFact> {
    let fact = captured_method0_assign_upvalue_static_facts_for_proto(closure.proto.as_ref())?;
    if !matches!(
        closure.logical_capture_binding(fact.receiver_slot),
        None | Some(CapturedBinding::Cell(_))
    ) || !matches!(
        closure.logical_capture_binding(fact.store_slot),
        None | Some(CapturedBinding::Cell(_))
    ) {
        return None;
    }
    Some(fact)
}

pub(super) fn captured_method0_assign_upvalue_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedMethod0AssignUpvalueFact> {
    use rusty_js_bytecode::constants::Constant;

    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params != 0 || bc.len() > 96 {
        return None;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let receiver_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Dup) {
        return None;
    }
    pc += 1;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::GetProp) {
        return None;
    }
    pc += 1;
    let prop_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    let method_key = match proto.constants.get(prop_idx)? {
        Constant::String(s) => s.clone(),
        _ => return None,
    };
    if !matches!(
        op_from_byte(*bc.get(pc)?)?,
        Op::CallMethod | Op::CallMethodIcCached | Op::TailCallMethod
    ) {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 0 {
        return None;
    }
    pc += 1;
    let mut duplicates_result = false;
    if matches!(op_from_byte(*bc.get(pc)?)?, Op::Dup) {
        duplicates_result = true;
        pc += 1;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::StoreUpvalue) {
        return None;
    }
    pc += 1;
    let store_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !duplicates_result {
        if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
            return None;
        }
        pc += 1;
        if read_u16_checked(bc, pc)? as usize != store_slot {
            return None;
        }
        pc += 2;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Return) {
        return None;
    }
    pc += 1;
    if pc < bc.len() && matches!(op_from_byte(*bc.get(pc)?)?, Op::ReturnUndef) {
        pc += 1;
    }
    if pc != bc.len() {
        return None;
    }
    Some(CapturedMethod0AssignUpvalueFact {
        receiver_slot,
        store_slot,
        method_key,
    })
}

pub(super) fn captured_numeric_false_guard_forward0_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedNumericFalseGuardForward0Fact> {
    captured_numeric_false_guard_forward0_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_numeric_false_guard_forward0_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedNumericFalseGuardForward0Fact> {
    use rusty_js_bytecode::constants::Constant;

    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params != 0 || bc.len() > 128 {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let predicate_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let value_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call)) {
        return None;
    }
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return None;
    }
    pc += 4;

    let mut scanner_slot = None;
    let mut first_escape_key = None;
    let mut second_escape_key = None;
    let mut guard_pc = pc;
    if matches!(consume_op(bc, &mut guard_pc), Some(Op::Pop))
        && matches!(consume_op(bc, &mut guard_pc), Some(Op::LoadUpvalue))
    {
        let first_scanner_slot = read_u16_checked(bc, guard_pc)? as usize;
        guard_pc += 2;
        if matches!(consume_op(bc, &mut guard_pc), Some(Op::Dup))
            && matches!(consume_op(bc, &mut guard_pc), Some(Op::GetProp))
        {
            let first_key_idx = read_u16_checked(bc, guard_pc)? as usize;
            guard_pc += 2;
            if matches!(consume_op(bc, &mut guard_pc), Some(Op::CallMethod))
                && *bc.get(guard_pc)? == 0
            {
                guard_pc += 1;
                if matches!(consume_op(bc, &mut guard_pc), Some(Op::JumpIfTrueKeep)) {
                    guard_pc += 4;
                    if matches!(consume_op(bc, &mut guard_pc), Some(Op::Pop))
                        && matches!(consume_op(bc, &mut guard_pc), Some(Op::LoadUpvalue))
                    {
                        let second_scanner_slot = read_u16_checked(bc, guard_pc)? as usize;
                        guard_pc += 2;
                        if first_scanner_slot == second_scanner_slot
                            && matches!(consume_op(bc, &mut guard_pc), Some(Op::Dup))
                            && matches!(consume_op(bc, &mut guard_pc), Some(Op::GetProp))
                        {
                            let second_key_idx = read_u16_checked(bc, guard_pc)? as usize;
                            guard_pc += 2;
                            if matches!(consume_op(bc, &mut guard_pc), Some(Op::CallMethod))
                                && *bc.get(guard_pc)? == 0
                            {
                                guard_pc += 1;
                                if matches!(consume_op(bc, &mut guard_pc), Some(Op::JumpIfFalse)) {
                                    let first =
                                        match proto.constants.entries().get(first_key_idx)? {
                                            Constant::String(s) => s.as_str().to_string(),
                                            _ => return None,
                                        };
                                    let second =
                                        match proto.constants.entries().get(second_key_idx)? {
                                            Constant::String(s) => s.as_str().to_string(),
                                            _ => return None,
                                        };
                                    scanner_slot = Some(first_scanner_slot);
                                    first_escape_key = Some(first);
                                    second_escape_key = Some(second);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut scan = pc;
    let (tail_pc, tail_is_tail_call) = loop {
        if scan + 4 >= bc.len() {
            return None;
        }
        if matches!(
            bc.get(scan).and_then(|byte| op_from_byte(*byte)),
            Some(Op::LoadUpvalue)
        ) && *bc.get(scan + 4)? == 0
        {
            match bc.get(scan + 3).and_then(|byte| op_from_byte(*byte)) {
                Some(Op::Call)
                    if matches!(
                        bc.get(scan + 5).and_then(|byte| op_from_byte(*byte)),
                        Some(Op::Return)
                    ) =>
                {
                    break (scan, false);
                }
                Some(Op::TailCall) => {
                    break (scan, true);
                }
                _ => {}
            }
        }
        scan += 1;
    };
    let forward_slot = read_u16_checked(bc, tail_pc + 1)? as usize;
    let mut end = if tail_is_tail_call {
        tail_pc + 5
    } else {
        tail_pc + 6
    };
    if tail_is_tail_call && end < bc.len() && matches!(op_from_byte(*bc.get(end)?)?, Op::Return) {
        end += 1;
    }
    if end < bc.len() && matches!(op_from_byte(*bc.get(end)?)?, Op::ReturnUndef) {
        end += 1;
    }
    if end != bc.len()
        || predicate_slot == value_slot
        || predicate_slot == forward_slot
        || value_slot == forward_slot
    {
        return None;
    }
    Some(CapturedNumericFalseGuardForward0Fact {
        predicate_slot,
        value_slot,
        forward_slot,
        scanner_slot: scanner_slot.unwrap_or(value_slot),
        first_escape_key: first_escape_key.unwrap_or_default(),
        second_escape_key: second_escape_key.unwrap_or_default(),
    })
}
