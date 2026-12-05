use super::bytecode_utils::read_u16_checked;
use super::consume_op;
use super::lejit_osr_types::{
    CapturedChildFlagReducerFact, CapturedConstArg0Forward2Fact, CapturedConstForward1Fact,
    CapturedHasPropertyPairPredicateFact, CapturedMethod0ReturnFact, CapturedMethod2ReturnFact,
    CapturedMethodConstObjectFieldsFact, CapturedStringKeywordMapClassifierFact,
    ComposedStaticPropStoreReturnFact, CountedConstructorArgZeroZeroFact, FinishNodeFlagsFact,
    FixedFieldConstructorField, FixedFieldValueSource, OptionalTokenAdvanceFact,
};
use super::Runtime;
use crate::value::{CapturedBinding, Value};
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

pub(super) fn finish_node_flags_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<FinishNodeFlagsFact> {
    finish_node_flags_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn finish_node_flags_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<FinishNodeFlagsFact> {
    if proto.params != 3
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 160
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let set_range_slot = decode_u16(bc, pc);
    pc += 2;
    for expected in 0..=2 {
        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
            return None;
        }
        let slot = decode_u16(bc, pc);
        pc += 2;
        if slot != expected {
            return None;
        }
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfNullish)) {
        return None;
    }
    let nullish_offset = decode_i32(bc, pc);
    pc += 4;
    let nullish_target = (pc as isize + nullish_offset as isize) as usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Jump)) {
        return None;
    }
    let done_offset = decode_i32(bc, pc);
    pc += 4;
    let done_target = (pc as isize + done_offset as isize) as usize;
    if pc != nullish_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let scanner_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let get_token_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(get_token_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "getTokenFullStart" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::CallMethod)) || *bc.get(pc)? != 0 {
        return None;
    }
    pc += 1;
    if pc != done_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call)) || *bc.get(pc)? != 3 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let context_flags_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    let context_offset = decode_i32(bc, pc);
    pc += 4;
    let context_done = (pc as isize + context_offset as isize) as usize;
    pc = consume_finish_node_flags_or_block(bc, pc, proto, 0, false)?;
    if pc != context_done {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let parse_error_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    let error_offset = decode_i32(bc, pc);
    pc += 4;
    let error_done = (pc as isize + error_offset as isize) as usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushFalse)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreUpvalue)) {
        return None;
    }
    if decode_u16(bc, pc) != parse_error_slot {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    pc = consume_finish_node_flags_or_block(bc, pc, proto, 262_144, true)?;
    if pc != error_done {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    if decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(FinishNodeFlagsFact {
            set_range_slot,
            scanner_slot,
            context_flags_slot,
            parse_error_slot,
        })
    } else {
        None
    }
}

fn consume_finish_node_flags_or_block(
    bc: &[u8],
    mut pc: usize,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    rhs_i32: i32,
    literal_rhs: bool,
) -> Option<usize> {
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    if decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreLocal)) {
        return None;
    }
    let temp_obj = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal)) || decode_u16(bc, pc) != temp_obj {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let flags_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(flags_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "flags" => {}
        _ => return None,
    }
    if literal_rhs {
        if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != rhs_i32 {
            return None;
        }
        pc += 4;
    } else {
        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
            return None;
        }
        pc += 2;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitOr)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreLocal)) {
        return None;
    }
    let temp_value = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal)) || decode_u16(bc, pc) != temp_obj {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal)) || decode_u16(bc, pc) != temp_value {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::SetProp)) {
        return None;
    }
    let set_flags_idx = decode_u16(bc, pc);
    pc += 2;
    if set_flags_idx != flags_idx {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    Some(pc)
}

pub(super) fn captured_has_own_property_call_wrapper_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<u16> {
    captured_has_own_property_call_wrapper_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_has_own_property_call_wrapper_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<u16> {
    if proto.params != 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 32
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let has_own_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let call_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(call_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "call" => {}
        _ => return None,
    }
    for expected in 0..=1 {
        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
            return None;
        }
        let slot = decode_u16(bc, pc);
        pc += 2;
        if slot != expected {
            return None;
        }
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::CallMethod | Op::TailCallMethod)
    ) || *bc.get(pc)? != 2
    {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(has_own_slot)
    } else {
        None
    }
}

pub(super) fn captured_has_property_pair_predicate_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedHasPropertyPairPredicateFact> {
    captured_has_property_pair_predicate_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_has_property_pair_predicate_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedHasPropertyPairPredicateFact> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 48
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let helper_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushConst)) {
        return None;
    }
    let first_idx = decode_u16(bc, pc);
    pc += 2;
    let first_key = match proto.constants.get(first_idx) {
        Some(rusty_js_bytecode::Constant::String(s)) => s.clone(),
        _ => return None,
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 2 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return None;
    }
    let end_offset = decode_i32(bc, pc);
    pc += 4;
    let end_pc = (pc as isize + end_offset as isize) as usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue))
        || decode_u16(bc, pc) != helper_slot
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushConst)) {
        return None;
    }
    let second_idx = decode_u16(bc, pc);
    pc += 2;
    let second_key = match proto.constants.get(second_idx) {
        Some(rusty_js_bytecode::Constant::String(s)) => s.clone(),
        _ => return None,
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 2 {
        return None;
    }
    pc += 1;
    let return_pc = pc;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) {
        pc += 1;
    }
    if pc != bc.len() || end_pc != return_pc {
        return None;
    }
    Some(CapturedHasPropertyPairPredicateFact {
        helper_slot,
        first_key,
        second_key,
    })
}

pub(super) fn captured_child_flag_reducer_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedChildFlagReducerFact> {
    captured_child_flag_reducer_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_child_flag_reducer_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedChildFlagReducerFact> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 128
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreLocal)) {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Not)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    let non_falsy_offset = decode_i32(bc, pc);
    pc += 4;
    let non_falsy_target = (pc as isize + non_falsy_offset as isize) as usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 0 {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if pc != non_falsy_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let transform_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(transform_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "transformFlags" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let exclusions_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let kind_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(kind_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "kind" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call)) || *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitNot)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitAnd)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::InitLocal)) {
        return None;
    }
    let child_flags_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let is_named_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call)) || *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return None;
    }
    let false_keep_offset = decode_i32(bc, pc);
    pc += 4;
    let false_keep_target = (pc as isize + false_keep_offset as isize) as usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let is_property_name_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let name_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(name_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "name" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call)) || *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if pc != false_keep_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    let false_offset = decode_i32(bc, pc);
    pc += 4;
    let false_target = (pc as isize + false_offset as isize) as usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let propagate_property_name_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    if decode_u16(bc, pc) != name_idx {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || decode_u16(bc, pc) != child_flags_slot
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 2 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Jump)) {
        return None;
    }
    let done_offset = decode_i32(bc, pc);
    pc += 4;
    let done_target = (pc as isize + done_offset as isize) as usize;
    if pc != false_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || decode_u16(bc, pc) != child_flags_slot
    {
        return None;
    }
    pc += 2;
    if pc != done_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(CapturedChildFlagReducerFact {
            exclusions_slot,
            is_named_slot,
            is_property_name_slot,
            propagate_property_name_slot,
        })
    } else {
        None
    }
}

pub(super) fn fixed_field_constructor_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<Vec<FixedFieldConstructorField>> {
    let proto = closure.proto.as_ref();
    if proto.params > 8
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 256
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut fields = Vec::new();
    while pc < bc.len() {
        if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) {
            pc += 1;
            return (pc == bc.len() && !fields.is_empty() && fields.len() <= 16).then_some(fields);
        }
        if !matches!(consume_op(bc, &mut pc), Some(Op::PushThis)) {
            return None;
        }
        let source = match consume_op(bc, &mut pc)? {
            Op::LoadLocal | Op::LoadArg => {
                let slot = decode_u16(bc, pc);
                pc += 2;
                if slot >= proto.params {
                    return None;
                }
                FixedFieldValueSource::Arg(slot)
            }
            Op::PushI32 => {
                let value = decode_i32(bc, pc);
                pc += 4;
                if value == 0 {
                    FixedFieldValueSource::Zero
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let source = if matches!(source, FixedFieldValueSource::Zero)
            && matches!(op_from_byte(*bc.get(pc)?), Some(Op::Void))
        {
            pc += 1;
            FixedFieldValueSource::Undefined
        } else {
            source
        };
        if !matches!(consume_op(bc, &mut pc), Some(Op::SetPropStrict)) {
            return None;
        }
        let key_idx = decode_u16(bc, pc);
        pc += 2;
        let key = match proto.constants.get(key_idx) {
            Some(rusty_js_bytecode::Constant::String(key))
                if !key.starts_with('#')
                    && !key.starts_with("__")
                    && !key.starts_with("@@")
                    && Runtime::canonical_array_index_key(key).is_none() =>
            {
                key.clone()
            }
            _ => return None,
        };
        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
            return None;
        }
        fields.push(FixedFieldConstructorField { key, source });
        if fields.len() > 16 {
            return None;
        }
    }
    None
}

pub(super) fn cached_constructor_arg_neg1_neg1_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<u16> {
    cached_constructor_arg_neg1_neg1_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn cached_constructor_arg_neg1_neg1_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<u16> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 96
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let cache_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfTrueKeep)) {
        return None;
    }
    let offset = decode_i32(bc, pc);
    pc += 4;
    let target = (pc as isize + offset as isize) as usize;
    if target <= pc || target >= bc.len() {
        return None;
    }
    pc = target;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    let arg_slot = decode_u16(bc, pc);
    pc += 2;
    if arg_slot != 0 {
        return None;
    }
    for _ in 0..2 {
        if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 1 {
            return None;
        }
        pc += 4;
        if !matches!(consume_op(bc, &mut pc), Some(Op::Neg)) {
            return None;
        }
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::New)) {
        return None;
    }
    if *bc.get(pc)? != 3 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(cache_slot)
    } else {
        None
    }
}

pub(super) fn counted_constructor_arg_zero_zero_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CountedConstructorArgZeroZeroFact> {
    counted_constructor_arg_zero_zero_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn counted_constructor_arg_zero_zero_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CountedConstructorArgZeroZeroFact> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 48
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let counter_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let ctor_slot = decode_u16(bc, pc);
    pc += 2;
    if counter_slot == ctor_slot {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
        || decode_u16(bc, pc) != 0
    {
        return None;
    }
    pc += 2;
    for _ in 0..2 {
        if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 0 {
            return None;
        }
        pc += 4;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::New)) || *bc.get(pc)? != 3 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(CountedConstructorArgZeroZeroFact {
            counter_slot,
            ctor_slot,
        })
    } else {
        None
    }
}

pub(super) fn forward_create_base_node_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<u16> {
    forward_create_base_node_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn forward_create_base_node_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<u16> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 32
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let receiver_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let prop_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(prop_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "createBaseNode" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    let arg_slot = decode_u16(bc, pc);
    pc += 2;
    if arg_slot != 0 {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::CallMethod | Op::TailCallMethod)
    ) {
        return None;
    }
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(receiver_slot)
    } else {
        None
    }
}

pub(super) fn captured_const_arg0_forward2_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedConstArg0Forward2Fact> {
    captured_const_arg0_forward2_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_const_arg0_forward2_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedConstArg0Forward2Fact> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 24
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let target_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let first_arg = decode_i32(bc, pc);
    pc += 4;
    if first_arg <= 0 {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    if decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 2 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(CapturedConstArg0Forward2Fact {
            target_slot,
            first_arg,
        })
    } else {
        None
    }
}

pub(super) fn captured_const_forward1_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedConstForward1Fact> {
    captured_const_forward1_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_const_forward1_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedConstForward1Fact> {
    if proto.params != 0
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 24
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let target_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let arg = decode_i32(bc, pc);
    pc += 4;
    if arg <= 0 {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(CapturedConstForward1Fact { target_slot, arg })
    } else {
        None
    }
}

pub(super) fn captured_method_const_object_fields_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedMethodConstObjectFieldsFact> {
    captured_method_const_object_fields_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_method_const_object_fields_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedMethodConstObjectFieldsFact> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 128
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::StoreLocal | Op::InitLocal) => {}
        _ => return None,
    }
    let local_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let receiver_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::GetProp | Op::GetPropSkipForMethod) => {}
        _ => return None,
    }
    let method_idx = decode_u16(bc, pc);
    pc += 2;
    let method_key = match proto.constants.get(method_idx) {
        Some(rusty_js_bytecode::Constant::String(name))
            if !name.starts_with('#')
                && !name.starts_with("__")
                && !name.starts_with("@@")
                && Runtime::canonical_array_index_key(name).is_none() =>
        {
            name.clone()
        }
        _ => return None,
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let method_arg = decode_i32(bc, pc);
    pc += 4;
    if method_arg <= 0 {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::CallMethod | Op::TailCallMethod | Op::CallMethodIcCached) => {}
        _ => return None,
    }
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    match consume_op(bc, &mut pc) {
        Some(Op::StoreLocal | Op::InitLocal) => {}
        _ => return None,
    }
    if decode_u16(bc, pc) != local_slot {
        return None;
    }
    pc += 2;

    let mut fields = Vec::new();
    while pc < bc.len() {
        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal)) {
            return None;
        }
        if decode_u16(bc, pc) != local_slot {
            return None;
        }
        pc += 2;
        let source = match consume_op(bc, &mut pc)? {
            Op::LoadLocal | Op::LoadArg => {
                let slot = decode_u16(bc, pc);
                pc += 2;
                if slot >= proto.params {
                    return None;
                }
                FixedFieldValueSource::Arg(slot)
            }
            Op::PushI32 => {
                let value = decode_i32(bc, pc);
                pc += 4;
                if value == 0 {
                    FixedFieldValueSource::Zero
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let source = if matches!(source, FixedFieldValueSource::Zero)
            && matches!(op_from_byte(*bc.get(pc)?), Some(Op::Void))
        {
            pc += 1;
            FixedFieldValueSource::Undefined
        } else {
            source
        };
        if !matches!(
            consume_op(bc, &mut pc),
            Some(Op::SetProp | Op::SetPropStrict)
        ) {
            return None;
        }
        let key_idx = decode_u16(bc, pc);
        pc += 2;
        let key = match proto.constants.get(key_idx) {
            Some(rusty_js_bytecode::Constant::String(key))
                if !key.starts_with('#')
                    && !key.starts_with("__")
                    && !key.starts_with("@@")
                    && Runtime::canonical_array_index_key(key).is_none() =>
            {
                key.clone()
            }
            _ => return None,
        };
        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
            return None;
        }
        fields.push(FixedFieldConstructorField { key, source });
        if fields.len() > 8 {
            return None;
        }
        if matches!(op_from_byte(*bc.get(pc)?), Some(Op::LoadLocal))
            && bc.get(pc + 1).is_some()
            && bc.get(pc + 2).is_some()
            && u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]) == local_slot
            && matches!(op_from_byte(*bc.get(pc + 3)?), Some(Op::Return))
        {
            pc += 4;
            break;
        }
    }
    if fields.is_empty() {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(CapturedMethodConstObjectFieldsFact {
            receiver_slot,
            method_key,
            method_arg,
            fields,
        })
    } else {
        None
    }
}

pub(super) fn string_guard_forward_or_return_slot_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<u16> {
    string_guard_forward_or_return_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn string_guard_forward_or_return_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<u16> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 48
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    if decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Typeof)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushConst)) {
        return None;
    }
    let type_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(type_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "string" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StrictEq)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    let false_disp = decode_i32(bc, pc);
    pc += 4;
    let false_target = (pc as i32).checked_add(false_disp)? as usize;
    if false_target >= bc.len() {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let forward_slot = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    if decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Call | Op::TailCall)) || *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Jump)) {
        return None;
    }
    let end_disp = decode_i32(bc, pc);
    pc += 4;
    let end_target = (pc as i32).checked_add(end_disp)? as usize;
    if pc != false_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    if decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if pc != end_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(forward_slot)
    } else {
        None
    }
}

pub(super) fn leading_pair_string_escape_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> bool {
    leading_pair_string_escape_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn leading_pair_string_escape_static_facts_for_proto(proto: &FunctionProto) -> bool {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || !proto.upvalues.is_empty()
        || proto.bytecode.len() > 112
    {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !consume_arg0_prop_push_i32_compare(bc, &mut pc, proto, "length", 2, Op::Ge) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return false;
    }
    let first_short_disp = decode_i32(bc, pc);
    pc += 4;
    let Some(first_short_target) = (pc as i32).checked_add(first_short_disp) else {
        return false;
    };
    if first_short_target < pc as i32 || first_short_target as usize >= bc.len() {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return false;
    }
    if !consume_arg0_char_code_at_compare(bc, &mut pc, proto, 0, 95, Op::StrictEq) {
        return false;
    }
    if pc != first_short_target as usize {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return false;
    }
    let second_short_disp = decode_i32(bc, pc);
    pc += 4;
    let Some(second_short_target) = (pc as i32).checked_add(second_short_disp) else {
        return false;
    };
    if second_short_target < pc as i32 || second_short_target as usize >= bc.len() {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return false;
    }
    if !consume_arg0_char_code_at_compare(bc, &mut pc, proto, 1, 95, Op::StrictEq) {
        return false;
    }
    if pc != second_short_target as usize {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return false;
    }
    let false_disp = decode_i32(bc, pc);
    pc += 4;
    let Some(false_target) = (pc as i32).checked_add(false_disp) else {
        return false;
    };
    if false_target < pc as i32 || false_target as usize >= bc.len() {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushConst)) {
        return false;
    }
    let prefix_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(prefix_idx) {
        Some(rusty_js_bytecode::Constant::String(prefix)) if prefix == "_" => {}
        _ => return false,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return false;
    }
    if decode_u16(bc, pc) != 0 {
        return false;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Jump)) {
        return false;
    }
    let end_disp = decode_i32(bc, pc);
    pc += 4;
    let Some(end_target) = (pc as i32).checked_add(end_disp) else {
        return false;
    };
    if pc != false_target as usize {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return false;
    }
    if decode_u16(bc, pc) != 0 {
        return false;
    }
    pc += 2;
    if pc != end_target as usize {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return false;
    }
    matches!(
        op_from_byte(*bc.get(pc).unwrap_or(&0)),
        Some(Op::ReturnUndef)
    ) && pc + 1 == bc.len()
}

fn consume_arg0_prop_push_i32_compare(
    bc: &[u8],
    pc: &mut usize,
    proto: &rusty_js_bytecode::FunctionProto,
    prop: &str,
    rhs: i32,
    cmp: Op,
) -> bool {
    if !matches!(consume_op(bc, pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return false;
    }
    if decode_u16(bc, *pc) != 0 {
        return false;
    }
    *pc += 2;
    if !matches!(consume_op(bc, pc), Some(Op::GetProp)) {
        return false;
    }
    let prop_idx = decode_u16(bc, *pc);
    *pc += 2;
    match proto.constants.get(prop_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == prop => {}
        _ => return false,
    }
    if !matches!(consume_op(bc, pc), Some(Op::PushI32)) || decode_i32(bc, *pc) != rhs {
        return false;
    }
    *pc += 4;
    matches!(consume_op(bc, pc), Some(op) if op == cmp)
}

pub(super) fn captured_map_intern_receiver_slot_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<u16> {
    captured_map_intern_receiver_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_map_intern_receiver_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<u16> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 96
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::StoreLocal | Op::InitLocal) => {}
        _ => return None,
    }
    let local_slot = decode_u16(bc, pc);
    pc += 2;
    let receiver_slot = consume_captured_method_call(bc, &mut pc, proto, "get", 1)?;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) {
        return None;
    }
    if decode_u16(bc, pc) != local_slot {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal)) {
        return None;
    }
    if decode_u16(bc, pc) != local_slot {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 0 {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Void)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StrictEq)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    let done_disp = decode_i32(bc, pc);
    pc += 4;
    let done_target = (pc as i32).checked_add(done_disp)? as usize;
    if done_target >= bc.len() {
        return None;
    }

    let set_receiver_slot = consume_captured_method_call_prefix(bc, &mut pc, proto, "set")?;
    if set_receiver_slot != receiver_slot {
        return None;
    }
    for _ in 0..2 {
        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
            return None;
        }
        if decode_u16(bc, pc) != 0 {
            return None;
        }
        pc += 2;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) {
        return None;
    }
    if decode_u16(bc, pc) != local_slot {
        return None;
    }
    pc += 2;
    match consume_op(bc, &mut pc) {
        Some(Op::CallMethod | Op::TailCallMethod | Op::CallMethodIcCached) => {}
        _ => return None,
    }
    if *bc.get(pc)? != 2 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if pc != done_target {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal)) {
        return None;
    }
    if decode_u16(bc, pc) != local_slot {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) && pc + 1 == bc.len() {
        Some(receiver_slot)
    } else {
        None
    }
}

fn consume_captured_method_call(
    bc: &[u8],
    pc: &mut usize,
    proto: &rusty_js_bytecode::FunctionProto,
    method: &str,
    argc: u8,
) -> Option<u16> {
    let receiver_slot = consume_captured_method_call_prefix(bc, pc, proto, method)?;
    for _ in 0..argc {
        if !matches!(consume_op(bc, pc), Some(Op::LoadLocal | Op::LoadArg)) {
            return None;
        }
        if decode_u16(bc, *pc) != 0 {
            return None;
        }
        *pc += 2;
    }
    match consume_op(bc, pc) {
        Some(Op::CallMethod | Op::TailCallMethod | Op::CallMethodIcCached) => {}
        _ => return None,
    }
    if *bc.get(*pc)? != argc {
        return None;
    }
    *pc += 1;
    Some(receiver_slot)
}

fn consume_captured_method_call_prefix(
    bc: &[u8],
    pc: &mut usize,
    proto: &rusty_js_bytecode::FunctionProto,
    method: &str,
) -> Option<u16> {
    if !matches!(consume_op(bc, pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let receiver_slot = decode_u16(bc, *pc);
    *pc += 2;
    if !matches!(consume_op(bc, pc), Some(Op::Dup)) {
        return None;
    }
    match consume_op(bc, pc) {
        Some(Op::GetProp | Op::GetPropSkipForMethod) => {}
        _ => return None,
    }
    let method_idx = decode_u16(bc, *pc);
    *pc += 2;
    match proto.constants.get(method_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == method => Some(receiver_slot),
        _ => None,
    }
}

fn consume_arg0_char_code_at_compare(
    bc: &[u8],
    pc: &mut usize,
    proto: &rusty_js_bytecode::FunctionProto,
    index: i32,
    rhs: i32,
    cmp: Op,
) -> bool {
    if !matches!(consume_op(bc, pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return false;
    }
    if decode_u16(bc, *pc) != 0 {
        return false;
    }
    *pc += 2;
    if !matches!(consume_op(bc, pc), Some(Op::Dup)) {
        return false;
    }
    match consume_op(bc, pc) {
        Some(Op::GetProp | Op::GetPropSkipForMethod) => {}
        _ => return false,
    }
    let prop_idx = decode_u16(bc, *pc);
    *pc += 2;
    match proto.constants.get(prop_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "charCodeAt" => {}
        _ => return false,
    }
    if !matches!(consume_op(bc, pc), Some(Op::PushI32)) || decode_i32(bc, *pc) != index {
        return false;
    }
    *pc += 4;
    match consume_op(bc, pc) {
        Some(Op::CallMethod | Op::TailCallMethod | Op::CallMethodIcCached) => {}
        _ => return false,
    }
    if *bc.get(*pc).unwrap_or(&u8::MAX) != 1 {
        return false;
    }
    *pc += 1;
    if !matches!(consume_op(bc, pc), Some(Op::PushI32)) || decode_i32(bc, *pc) != rhs {
        return false;
    }
    *pc += 4;
    matches!(consume_op(bc, pc), Some(op) if op == cmp)
}

pub(super) fn static_prop_store_return_key_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<String> {
    static_prop_store_return_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn static_prop_store_return_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<String> {
    if proto.params != 2 || proto.bytecode.len() > 64 {
        return None;
    }
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
        return None;
    }
    pc += 1;
    if read_u16_checked(bc, pc)? != 0 {
        return None;
    }
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
        return None;
    }
    pc += 1;
    if read_u16_checked(bc, pc)? != 1 {
        return None;
    }
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::SetProp | Op::SetPropStrict) {
        return None;
    }
    pc += 1;
    let key_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    if pc < bc.len() && matches!(op_from_byte(*bc.get(pc)?)?, Op::Pop) {
        pc += 1;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
        return None;
    }
    pc += 1;
    if read_u16_checked(bc, pc)? != 0 {
        return None;
    }
    pc += 2;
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
    match proto.constants.get(key_idx)? {
        rusty_js_bytecode::constants::Constant::String(key) => Some(key.clone()),
        _ => None,
    }
}

pub(super) fn static_prop_truthy_predicate_key_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<String> {
    static_prop_truthy_predicate_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn static_prop_truthy_predicate_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<String> {
    if proto.params != 1 || proto.bytecode.len() > 16 {
        return None;
    }
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
        return None;
    }
    pc += 1;
    if read_u16_checked(bc, pc)? != 0 {
        return None;
    }
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::GetProp) {
        return None;
    }
    pc += 1;
    let key_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Not) {
        return None;
    }
    pc += 1;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Not) {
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
    match proto.constants.get(key_idx)? {
        rusty_js_bytecode::constants::Constant::String(key) => Some(key.clone()),
        _ => None,
    }
}

pub(super) fn composed_static_prop_store_return_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<ComposedStaticPropStoreReturnFact> {
    composed_static_prop_store_return_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn composed_static_prop_store_return_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<ComposedStaticPropStoreReturnFact> {
    if proto.params != 3 || proto.bytecode.len() > 48 {
        return None;
    }
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let second_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let first_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    for expected_slot in [0u16, 1u16] {
        if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
            return None;
        }
        pc += 1;
        if read_u16_checked(bc, pc)? != expected_slot {
            return None;
        }
        pc += 2;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Call) {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 2 {
        return None;
    }
    pc += 1;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
        return None;
    }
    pc += 1;
    if read_u16_checked(bc, pc)? != 2 {
        return None;
    }
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::TailCall | Op::Call) {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 2 {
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
    if pc != bc.len() || first_slot == second_slot {
        return None;
    }
    Some(ComposedStaticPropStoreReturnFact {
        first_slot,
        second_slot,
    })
}

pub(super) fn truthy_guard_undefined_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> bool {
    truthy_guard_undefined_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn truthy_guard_undefined_static_facts_for_proto(proto: &FunctionProto) -> bool {
    if proto.params == 0 || proto.params > 8 || proto.bytecode.len() > 256 {
        return false;
    }
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !matches!(
        op_from_byte(*bc.get(pc).unwrap_or(&0)),
        Some(Op::LoadArg | Op::LoadLocal)
    ) {
        return false;
    }
    pc += 1;
    if read_u16_checked(bc, pc) != Some(0) {
        return false;
    }
    pc += 2;
    let mut invert = false;
    if matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(Op::Not)) {
        invert = true;
        pc += 1;
    }
    let Some(jump_op) = op_from_byte(*bc.get(pc).unwrap_or(&0)) else {
        return false;
    };
    let jumps_on_truthy = matches!(jump_op, Op::JumpIfTrue | Op::JumpIfTrueKeep);
    let jumps_on_falsy = matches!(jump_op, Op::JumpIfFalse | Op::JumpIfFalseKeep);
    if (!invert && !jumps_on_truthy) || (invert && !jumps_on_falsy) {
        return false;
    }
    pc += 1;
    let disp = decode_i32(bc, pc);
    pc += 4;
    let Some(target) = (pc as i32).checked_add(disp) else {
        return false;
    };
    if target < pc as i32 || target < 0 || target as usize > bc.len() {
        return false;
    }
    let mut target_pc = target as usize;
    if matches!(
        op_from_byte(*bc.get(target_pc).unwrap_or(&0)),
        Some(Op::Pop)
    ) {
        target_pc += 1;
    }
    matches!(
        op_from_byte(*bc.get(target_pc).unwrap_or(&0)),
        Some(Op::ReturnUndef)
    )
}

pub(super) fn captured_falsy_guard_undefined_slot_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<u16> {
    captured_falsy_guard_undefined_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_falsy_guard_undefined_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<u16> {
    if proto.params > 8
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 256
    {
        return None;
    }
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !matches!(op_from_byte(*bc.get(pc)?), Some(Op::LoadUpvalue)) {
        return None;
    }
    pc += 1;
    let slot = read_u16_checked(bc, pc)?;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?), Some(Op::JumpIfFalse)) {
        return None;
    }
    pc += 1;
    let disp = decode_i32(bc, pc);
    pc += 4;
    let target = (pc as i32).checked_add(disp)?;
    if target < pc as i32 || target < 0 || target as usize >= bc.len() {
        return None;
    }
    let mut target_pc = target as usize;
    if matches!(op_from_byte(*bc.get(target_pc)?), Some(Op::Pop)) {
        target_pc += 1;
    }
    match op_from_byte(*bc.get(target_pc)?) {
        Some(Op::ReturnUndef) => {
            target_pc += 1;
        }
        Some(Op::Return) => {
            target_pc += 1;
            if matches!(
                op_from_byte(*bc.get(target_pc).unwrap_or(&0)),
                Some(Op::ReturnUndef)
            ) {
                target_pc += 1;
            }
        }
        _ => return None,
    }
    if target_pc != bc.len() {
        return None;
    }
    Some(slot)
}

pub(super) fn captured_string_keyword_map_classifier_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedStringKeywordMapClassifierFact> {
    captured_string_keyword_map_classifier_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_string_keyword_map_classifier_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedStringKeywordMapClassifierFact> {
    use rusty_js_bytecode::constants::Constant;

    if proto.params != 0
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 192
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;

    if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) {
        return None;
    }
    let len_local = read_u16_checked(bc, pc)?;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let text_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let length_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    match proto.constants.get(length_idx)? {
        Constant::String(name) if name == "length" => {}
        _ => return None,
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) || read_u16_checked(bc, pc)? != len_local
    {
        return None;
    }
    pc += 2;

    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || read_u16_checked(bc, pc)? != len_local
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let min_len = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Ge)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || read_u16_checked(bc, pc)? != len_local
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let max_len = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Le)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    pc += 4;

    if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) {
        return None;
    }
    let ch_local = read_u16_checked(bc, pc)?;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue))
        || read_u16_checked(bc, pc)? as usize != text_slot
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::GetProp | Op::GetPropSkipForMethod) => {}
        _ => return None,
    }
    let char_code_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    match proto.constants.get(char_code_idx)? {
        Constant::String(name) if name == "charCodeAt" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 0 {
        return None;
    }
    pc += 4;
    match consume_op(bc, &mut pc) {
        Some(Op::CallMethod | Op::CallMethodIcCached) => {}
        _ => return None,
    }
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) || read_u16_checked(bc, pc)? != ch_local
    {
        return None;
    }
    pc += 2;

    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || read_u16_checked(bc, pc)? != ch_local
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let min_ch = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Ge)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalseKeep)) {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || read_u16_checked(bc, pc)? != ch_local
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let max_ch = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Le)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    pc += 4;

    if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) {
        return None;
    }
    let keyword_local = read_u16_checked(bc, pc)?;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let map_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::GetProp | Op::GetPropSkipForMethod) => {}
        _ => return None,
    }
    let get_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    match proto.constants.get(get_idx)? {
        Constant::String(name) if name == "get" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue))
        || read_u16_checked(bc, pc)? as usize != text_slot
    {
        return None;
    }
    pc += 2;
    match consume_op(bc, &mut pc) {
        Some(Op::CallMethod | Op::CallMethodIcCached) => {}
        _ => return None,
    }
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::StoreLocal | Op::InitLocal)
    ) || read_u16_checked(bc, pc)? != keyword_local
    {
        return None;
    }
    pc += 2;

    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || read_u16_checked(bc, pc)? != keyword_local
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 0 {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Void)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StrictNe)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return None;
    }
    pc += 4;

    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal))
        || read_u16_checked(bc, pc)? != keyword_local
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreUpvalue)) {
        return None;
    }
    let token_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let fallback = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreUpvalue))
        || read_u16_checked(bc, pc)? as usize != token_slot
    {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if pc < bc.len() && matches!(op_from_byte(*bc.get(pc)?)?, Op::ReturnUndef) {
        pc += 1;
    }
    if pc != bc.len()
        || text_slot == map_slot
        || text_slot == token_slot
        || map_slot == token_slot
        || min_len < 0
        || min_len > max_len
        || min_ch > max_ch
    {
        return None;
    }
    Some(CapturedStringKeywordMapClassifierFact {
        text_slot,
        map_slot,
        token_slot,
        min_len,
        max_len,
        min_ch,
        max_ch,
        fallback,
    })
}

pub(super) fn captured_base_token_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<Value> {
    let receiver_slot = captured_base_token_static_facts_for_proto(closure.proto.as_ref())?;
    Some(closure.upvalues.get(receiver_slot)?.borrow().clone())
}

pub(super) fn captured_base_token_static_facts_for_proto(proto: &FunctionProto) -> Option<usize> {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 32
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return None;
    }
    let receiver_slot = decode_u16(bc, pc) as usize;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetProp)) {
        return None;
    }
    let prop_idx = decode_u16(bc, pc);
    pc += 2;
    match proto.constants.get(prop_idx) {
        Some(rusty_js_bytecode::Constant::String(name)) if name == "createBaseTokenNode" => {}
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return None;
    }
    let arg_slot = decode_u16(bc, pc);
    pc += 2;
    if arg_slot != 0 {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::CallMethod | Op::TailCallMethod)
    ) {
        return None;
    }
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return None;
    }
    if !matches!(op_from_byte(*bc.get(pc)?), Some(Op::ReturnUndef)) || pc + 1 != bc.len() {
        return None;
    }
    let desc = proto.upvalues.get(receiver_slot)?;
    if desc.name != "baseFactory2" {
        return None;
    }
    Some(receiver_slot)
}

pub(super) fn captured_method0_return_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedMethod0ReturnFact> {
    let fact = captured_method0_return_static_facts_for_proto(closure.proto.as_ref())?;
    if !matches!(
        closure.captured_bindings.get(fact.receiver_slot),
        None | Some(CapturedBinding::Cell(_))
    ) {
        return None;
    }
    Some(fact)
}

pub(super) fn captured_method0_return_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedMethod0ReturnFact> {
    use rusty_js_bytecode::constants::Constant;

    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params != 0 || bc.len() > 64 {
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
    Some(CapturedMethod0ReturnFact {
        receiver_slot,
        method_key,
    })
}

pub(super) fn captured_method2_return_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedMethod2ReturnFact> {
    captured_method2_return_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn captured_method2_return_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedMethod2ReturnFact> {
    use rusty_js_bytecode::constants::Constant;

    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params != 0 || bc.len() > 32 {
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
    match op_from_byte(*bc.get(pc)?)? {
        Op::GetProp | Op::GetPropSkipForMethod => {}
        _ => return None,
    }
    pc += 1;
    let prop_idx = read_u16_checked(bc, pc)?;
    pc += 2;
    let method_key = match proto.constants.get(prop_idx)? {
        Constant::String(s)
            if !s.starts_with('#')
                && !s.starts_with("__")
                && !s.starts_with("@@")
                && Runtime::canonical_array_index_key(s).is_none() =>
        {
            s.clone()
        }
        _ => return None,
    };
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let first_arg_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let second_arg_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    match op_from_byte(*bc.get(pc)?)? {
        Op::CallMethod | Op::CallMethodIcCached | Op::TailCallMethod => {}
        _ => return None,
    }
    pc += 1;
    if *bc.get(pc)? != 2 {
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
    Some(CapturedMethod2ReturnFact {
        receiver_slot,
        method_key,
        first_arg_slot,
        second_arg_slot,
    })
}

pub(super) fn optional_token_advance_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<OptionalTokenAdvanceFact> {
    optional_token_advance_static_facts_for_proto(closure.proto.as_ref())
}

pub(super) fn optional_token_advance_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<OptionalTokenAdvanceFact> {
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if proto.params != 1 || bc.len() > 96 {
        return None;
    }

    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let token_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Call | Op::TailCall) {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 0 {
        return None;
    }
    pc += 1;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadArg | Op::LoadLocal) {
        return None;
    }
    pc += 1;
    if read_u16_checked(bc, pc)? != 0 {
        return None;
    }
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::StrictEq | Op::Eq) {
        return None;
    }
    pc += 1;
    if !matches!(
        op_from_byte(*bc.get(pc)?)?,
        Op::JumpIfFalse | Op::JumpIfFalseKeep
    ) {
        return None;
    }
    pc += 1;
    let false_pc = {
        let disp = decode_i32(bc, pc);
        pc += 4;
        let next = (pc as i32).checked_add(disp)?;
        if next < pc as i32 || next < 0 || next as usize > bc.len() {
            return None;
        }
        next as usize
    };
    if matches!(op_from_byte(*bc.get(pc)?)?, Op::Pop) {
        pc += 1;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::LoadUpvalue) {
        return None;
    }
    pc += 1;
    let next_slot = read_u16_checked(bc, pc)? as usize;
    pc += 2;
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::Call | Op::TailCall) {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 0 {
        return None;
    }
    pc += 1;
    if matches!(op_from_byte(*bc.get(pc)?)?, Op::Pop) {
        pc += 1;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::PushTrue) {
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
    if pc != false_pc {
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc)?)?, Op::Pop) {
        pc += 1;
    }
    if !matches!(op_from_byte(*bc.get(pc)?)?, Op::PushFalse) {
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
    Some(OptionalTokenAdvanceFact {
        token_slot,
        next_slot,
    })
}
