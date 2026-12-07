use super::bytecode_utils::read_u16_checked;
use super::lejit_osr_types::{CapturedUpvalueBitmaskMask, CapturedUpvalueBitmaskPredicateFact};
use super::lejit_value_domain::NumericPredicateValue;
use super::Runtime;
use crate::value::{CapturedBinding, Value};
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::op::{decode_i32, op_from_byte, Op};

pub(super) fn captured_upvalue_return_slot_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<usize> {
    let slot = captured_upvalue_return_static_facts_for_proto(closure.proto.as_ref())?;
    matches!(
        closure.logical_capture_binding(slot),
        None | Some(CapturedBinding::Cell(_))
    )
    .then_some(slot)
}

pub(super) fn captured_upvalue_return_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<usize> {
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params != 0 || bc.len() > 8 {
        return None;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Return) {
        return None;
    }
    pc += 1;
    if pc < bc.len() && matches!(op_from_byte(*bc.get(pc)?)?, Op::ReturnUndef) {
        pc += 1;
    }
    if pc == bc.len() {
        Some(slot)
    } else {
        None
    }
}

pub(super) fn captured_upvalue_bitmask_predicate_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedUpvalueBitmaskPredicateFact> {
    let fact = captured_upvalue_bitmask_predicate_static_facts_for_proto(closure.proto.as_ref())?;
    matches!(
        closure.logical_capture_binding(fact.slot),
        None | Some(CapturedBinding::Cell(_))
    )
    .then_some(fact)
}

pub(super) fn captured_upvalue_bitmask_predicate_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedUpvalueBitmaskPredicateFact> {
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params > 1 || bc.len() > 24 {
        return None;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    let mask = match op_from_byte(*bc.get(pc)?)? {
        Op::PushI32 => {
            pc += 1;
            let mask = i32::from_le_bytes([
                *bc.get(pc)?,
                *bc.get(pc + 1)?,
                *bc.get(pc + 2)?,
                *bc.get(pc + 3)?,
            ]);
            pc += 4;
            if proto.params != 0 || mask <= 0 {
                return None;
            }
            CapturedUpvalueBitmaskMask::Literal(mask)
        }
        Op::LoadLocal | Op::LoadArg => {
            pc += 1;
            if proto.params != 1 || read_u16_checked(bc, pc)? != 0 {
                return None;
            }
            pc += 2;
            CapturedUpvalueBitmaskMask::Arg0
        }
        _ => return None,
    };
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::BitAnd) {
        return None;
    }
    pc += 1;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::PushI32) {
        return None;
    }
    pc += 1;
    if i32::from_le_bytes([
        *bc.get(pc)?,
        *bc.get(pc + 1)?,
        *bc.get(pc + 2)?,
        *bc.get(pc + 3)?,
    ]) != 0
    {
        return None;
    }
    pc += 4;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::StrictNe | Op::Ne) {
        return None;
    }
    pc += 1;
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
    Some(CapturedUpvalueBitmaskPredicateFact { slot, mask })
}

pub(super) fn eval_captured_upvalue_bitmask_predicate_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<bool> {
    let fact = captured_upvalue_bitmask_predicate_fact_for_closure(closure)?;
    if fact.argc() != 0 {
        return None;
    }
    let value = match closure.logical_capture_binding(fact.slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => return None,
    };
    let Value::Number(n) = value else {
        return None;
    };
    let mask = match fact.mask {
        CapturedUpvalueBitmaskMask::Literal(mask) => mask,
        CapturedUpvalueBitmaskMask::Arg0 => return None,
    };
    Some(((n as i32) & mask) != 0)
}

pub(super) fn eval_captured_upvalue_numeric_predicate_proto(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
) -> Option<bool> {
    use rusty_js_bytecode::constants::Constant;

    let proto = closure.proto.as_ref();
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    let mut stack: Vec<NumericPredicateValue> = Vec::with_capacity(8);
    let mut steps = 0usize;
    if bc.len() > 128 {
        return None;
    }
    while pc < bc.len() && steps < 96 {
        steps += 1;
        let op = op_from_byte(*bc.get(pc)?)?;
        pc += 1;
        match op {
            Op::LoadUpvalue => {
                let slot = read_u16_checked(bc, pc)? as usize;
                pc += 2;
                if !matches!(
                    closure.logical_capture_binding(slot),
                    None | Some(CapturedBinding::Cell(_))
                ) {
                    return None;
                }
                let value = match closure.logical_capture_binding(slot) {
                    Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
                    _ => closure
                        .logical_capture_cell(slot)
                        .map(|cell| cell.borrow().clone())
                        .unwrap_or(Value::Undefined),
                };
                if let Value::Symbol(ref s) = value {
                    if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel)
                        || std::rc::Rc::ptr_eq(s, &rt.eval_deleted_sentinel)
                    {
                        return None;
                    }
                }
                let Value::Number(n) = value else {
                    return None;
                };
                stack.push(NumericPredicateValue::Number(n));
            }
            Op::PushI32 => {
                let n = i32::from_le_bytes([
                    *bc.get(pc)?,
                    *bc.get(pc + 1)?,
                    *bc.get(pc + 2)?,
                    *bc.get(pc + 3)?,
                ]) as f64;
                pc += 4;
                stack.push(NumericPredicateValue::Number(n));
            }
            Op::PushConst => {
                let idx = read_u16_checked(bc, pc)?;
                pc += 2;
                match proto.constants.get(idx)? {
                    Constant::Number(n) => stack.push(NumericPredicateValue::Number(*n)),
                    _ => return None,
                }
            }
            Op::PushTrue => stack.push(NumericPredicateValue::Boolean(true)),
            Op::PushFalse => stack.push(NumericPredicateValue::Boolean(false)),
            Op::Dup => {
                let top = stack.last()?.clone();
                stack.push(top);
            }
            Op::Pop => {
                stack.pop()?;
            }
            Op::Not => {
                let value = stack.pop()?;
                stack.push(NumericPredicateValue::Boolean(!value.truthy()));
            }
            Op::BitAnd => {
                let right = stack.pop()?;
                let left = stack.pop()?;
                let (NumericPredicateValue::Number(l), NumericPredicateValue::Number(r)) =
                    (left, right)
                else {
                    return None;
                };
                stack.push(NumericPredicateValue::Number(
                    ((l as i32) & (r as i32)) as f64,
                ));
            }
            Op::StrictEq | Op::Eq | Op::StrictNe | Op::Ne | Op::Lt | Op::Gt | Op::Le | Op::Ge => {
                let right = stack.pop()?;
                let left = stack.pop()?;
                let (NumericPredicateValue::Number(l), NumericPredicateValue::Number(r)) =
                    (left, right)
                else {
                    return None;
                };
                let result = match op {
                    Op::StrictEq | Op::Eq => l == r,
                    Op::StrictNe | Op::Ne => l != r,
                    Op::Lt => l < r,
                    Op::Gt => l > r,
                    Op::Le => l <= r,
                    Op::Ge => l >= r,
                    _ => unreachable!(),
                };
                stack.push(NumericPredicateValue::Boolean(result));
            }
            Op::Jump => {
                let disp = decode_i32(bc, pc);
                pc += 4;
                let next = (pc as i32).checked_add(disp)?;
                if next < pc as i32 || next < 0 || next as usize > bc.len() {
                    return None;
                }
                pc = next as usize;
            }
            Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep => {
                let disp = decode_i32(bc, pc);
                pc += 4;
                let value = match op {
                    Op::JumpIfTrueKeep | Op::JumpIfFalseKeep => stack.last()?.clone(),
                    _ => stack.pop()?,
                };
                let take = match op {
                    Op::JumpIfTrue | Op::JumpIfTrueKeep => value.truthy(),
                    Op::JumpIfFalse | Op::JumpIfFalseKeep => !value.truthy(),
                    _ => unreachable!(),
                };
                if take {
                    let next = (pc as i32).checked_add(disp)?;
                    if next < pc as i32 || next < 0 || next as usize > bc.len() {
                        return None;
                    }
                    pc = next as usize;
                }
            }
            Op::Return => {
                let value = stack.pop()?;
                if pc < bc.len() && matches!(op_from_byte(*bc.get(pc)?)?, Op::ReturnUndef) {
                    pc += 1;
                }
                if pc == bc.len() {
                    return match value {
                        NumericPredicateValue::Boolean(b) => Some(b),
                        NumericPredicateValue::Number(_)
                        | NumericPredicateValue::Object(_)
                        | NumericPredicateValue::Undefined => None,
                    };
                }
                return None;
            }
            Op::ReturnUndef => return None,
            _ => return None,
        }
    }
    None
}

pub(super) fn captured_upvalue_numeric_predicate_static_facts_for_proto(
    proto: &FunctionProto,
) -> bool {
    proto.params == 0 && !proto.bytecode.is_empty() && proto.bytecode.len() <= 128
}
