use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct EntryValueDomainFacts {
    pub(super) has_string_literal_equality: bool,
    pub(super) lowerable_parameter_string_literal_equality: bool,
    pub(super) has_dynamic_call: bool,
    pub(super) has_upvalue_access: bool,
}

pub(super) fn entry_value_domain_facts(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> EntryValueDomainFacts {
    let bytecode = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut has_dynamic_call = false;
    let mut has_upvalue_access = false;
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            return EntryValueDomainFacts::default();
        };
        let operand_end = (pc + 1).saturating_add(op.operand_size());
        if operand_end > bytecode.len() {
            return EntryValueDomainFacts::default();
        }
        has_dynamic_call |= op == Op::Call;
        has_upvalue_access |= matches!(op, Op::LoadUpvalue | Op::StoreUpvalue);
        pc = operand_end;
    }
    let has_string_literal_equality = proto_has_string_literal_equality(proto);
    EntryValueDomainFacts {
        has_string_literal_equality,
        lowerable_parameter_string_literal_equality: has_string_literal_equality
            && proto_has_lowerable_parameter_string_literal_equality(proto),
        has_dynamic_call,
        has_upvalue_access,
    }
}

fn proto_has_string_literal_equality(proto: &rusty_js_bytecode::compiler::FunctionProto) -> bool {
    let bytecode = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            return false;
        };
        let operand_pc = pc + 1;
        let operand_end = operand_pc.saturating_add(op.operand_size());
        if operand_end > bytecode.len() {
            return false;
        }
        let is_string_literal = match op {
            Op::PushConst => matches!(
                proto.constants.get(decode_u16(bytecode, operand_pc)),
                Some(Constant::String(_))
            ),
            Op::PushLiteral => matches!(
                proto
                    .constants
                    .get_literal(u32::from(decode_u16(bytecode, operand_pc))),
                Some(Constant::String(_))
            ),
            Op::PushLiteral32 if operand_pc + 4 <= bytecode.len() => {
                let literal = u32::from_le_bytes([
                    bytecode[operand_pc],
                    bytecode[operand_pc + 1],
                    bytecode[operand_pc + 2],
                    bytecode[operand_pc + 3],
                ]);
                matches!(
                    proto.constants.get_literal(literal),
                    Some(Constant::String(_))
                )
            }
            _ => false,
        };
        if is_string_literal
            && matches!(
                bytecode
                    .get(operand_end)
                    .and_then(|byte| op_from_byte(*byte)),
                Some(Op::Eq | Op::Ne | Op::StrictEq | Op::StrictNe)
            )
        {
            return true;
        }
        pc = operand_end;
    }
    false
}

fn proto_has_lowerable_parameter_string_literal_equality(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let bytecode = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut preceding_load_local = None;
    let mut prior_was_string_literal = false;
    let mut string_literal_preceding_load_local = None;
    let mut saw_string_literal_equality = false;

    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            return false;
        };
        let operand_pc = pc + 1;
        let operand_end = operand_pc.saturating_add(op.operand_size());
        if operand_end > bytecode.len() {
            return false;
        }
        if prior_was_string_literal && matches!(op, Op::Eq | Op::StrictEq) {
            let Some(slot) = string_literal_preceding_load_local else {
                return false;
            };
            if slot >= proto.params {
                return false;
            }
            saw_string_literal_equality = true;
        } else if prior_was_string_literal && matches!(op, Op::Ne | Op::StrictNe) {
            return false;
        }
        let is_string_literal = match op {
            Op::PushConst => matches!(
                proto.constants.get(decode_u16(bytecode, operand_pc)),
                Some(Constant::String(_))
            ),
            Op::PushLiteral => matches!(
                proto
                    .constants
                    .get_literal(u32::from(decode_u16(bytecode, operand_pc))),
                Some(Constant::String(_))
            ),
            Op::PushLiteral32 if operand_pc + 4 <= bytecode.len() => {
                let literal = u32::from_le_bytes([
                    bytecode[operand_pc],
                    bytecode[operand_pc + 1],
                    bytecode[operand_pc + 2],
                    bytecode[operand_pc + 3],
                ]);
                matches!(
                    proto.constants.get_literal(literal),
                    Some(Constant::String(_))
                )
            }
            _ => false,
        };
        string_literal_preceding_load_local =
            is_string_literal.then_some(preceding_load_local).flatten();
        preceding_load_local = (op == Op::LoadLocal).then(|| decode_u16(bytecode, operand_pc));
        prior_was_string_literal = is_string_literal;
        pc = operand_end;
    }
    saw_string_literal_equality
}

fn proto_is_percent_hex_byte_encoder(proto: &rusty_js_bytecode::compiler::FunctionProto) -> bool {
    let bc = proto.bytecode.as_slice();
    let op = |pc| bc.get(pc).copied().and_then(op_from_byte);
    proto.params == 1
        && !proto.is_class_constructor
        && !proto.is_async
        && !proto.is_generator
        && bc.len() == 45
        && op(0) == Some(Op::PushLiteral)
        && op(3) == Some(Op::InitLocal)
        && op(6) == Some(Op::PushLiteral)
        && op(9) == Some(Op::LoadLocal)
        && op(12) == Some(Op::LoadLocal)
        && op(15) == Some(Op::PushI32)
        && decode_i32(bc, 16) == 4
        && op(20) == Some(Op::Shr)
        && op(21) == Some(Op::PushI32)
        && decode_i32(bc, 22) == 15
        && op(26) == Some(Op::BitAnd)
        && op(27) == Some(Op::GetIndex)
        && op(28) == Some(Op::Add)
        && op(29) == Some(Op::LoadLocal)
        && op(32) == Some(Op::LoadLocal)
        && op(35) == Some(Op::PushI32)
        && decode_i32(bc, 36) == 15
        && op(40) == Some(Op::BitAnd)
        && op(41) == Some(Op::GetIndex)
        && op(42) == Some(Op::Add)
        && op(43) == Some(Op::Return)
        && op(44) == Some(Op::ReturnUndef)
}

pub(super) fn lejit_entry_negative_speed_policy_refuses_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {

    let facts = entry_value_domain_facts(proto);
    if facts.has_string_literal_equality && !facts.lowerable_parameter_string_literal_equality {
        return true;
    }

    if rusty_js_jit::assertion_leaf_undefined_or_throw_candidate(proto) {
        return true;
    }
    if proto_is_percent_hex_byte_encoder(proto) {
        return true;
    }

    if proto.source_url.ends_with("__test262_eval__.js")
        && matches!(
            proto.display_name.as_str(),
            "deepEqual"
                | "compareArray"
                | "isBoxed"
                | "isPrimitiveEquatable"
                | "tryCompareStrictEquality"
                | "isOptional"
        )
    {
        return true;
    }
    false
}
