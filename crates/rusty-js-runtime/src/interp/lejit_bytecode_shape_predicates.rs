
use rusty_js_bytecode::op::{decode_u16, op_from_byte, Op};

pub(super) fn lcg0_normalized_return_bytecode_shape(bytecode: &[u8]) -> bool {
    let read_upvalue = |pc: &mut usize, slot: u16| -> bool {
        if !matches!(
            op_from_byte(*bytecode.get(*pc).unwrap_or(&0)),
            Some(Op::LoadUpvalue)
        ) {
            return false;
        }
        *pc += 1;
        if decode_u16(bytecode, *pc) != slot {
            return false;
        }
        *pc += 2;
        true
    };

    let read_op = |pc: &mut usize, op: Op| -> bool {
        if !matches!(op_from_byte(*bytecode.get(*pc).unwrap_or(&0)), Some(found) if found == op) {
            return false;
        }
        *pc += 1;
        true
    };

    let mut pc = 0usize;
    if !read_upvalue(&mut pc, 0)
        || !read_upvalue(&mut pc, 1)
        || !read_op(&mut pc, Op::Mul)
        || !read_upvalue(&mut pc, 2)
        || !read_op(&mut pc, Op::Add)
        || !read_upvalue(&mut pc, 3)
        || !read_op(&mut pc, Op::Mod)
    {
        return false;
    }
    let duplicated_assignment_value =
        matches!(op_from_byte(*bytecode.get(pc).unwrap_or(&0)), Some(Op::Dup));
    if duplicated_assignment_value {
        pc += 1;
    }
    if !read_op(&mut pc, Op::StoreUpvalue) && !read_op(&mut pc, Op::StoreUpvalueRaw) {
        return false;
    }
    if decode_u16(bytecode, pc) != 0 {
        return false;
    }
    pc += 2;
    if duplicated_assignment_value && !read_op(&mut pc, Op::Pop) {
        return false;
    }
    if !read_upvalue(&mut pc, 0)
        || !read_upvalue(&mut pc, 3)
        || !read_op(&mut pc, Op::Div)
        || !read_op(&mut pc, Op::Return)
    {
        return false;
    }
    if pc < bytecode.len() && matches!(op_from_byte(bytecode[pc]), Some(Op::ReturnUndef)) {
        pc += 1;
    }
    pc == bytecode.len()
}

pub(super) fn proto_writes_captured_upvalues(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            return false;
        };
        pc += 1;
        let operand_end = pc.saturating_add(op.operand_size());
        if operand_end > proto.bytecode.len() {
            return false;
        }
        if matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw) {
            return true;
        }
        pc = operand_end;
    }
    false
}
