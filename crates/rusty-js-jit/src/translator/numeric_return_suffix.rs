use rusty_js_bytecode::op::{decode_i32, instruction_len_at, op_from_byte, Op};

pub(super) fn explicit_integer_returns(bytes: &[u8]) -> bool {
    let mut ops = Vec::new();
    let mut targets = Vec::new();
    let mut pc = 0;
    while pc < bytes.len() {
        let Some(op) = op_from_byte(bytes[pc]) else {
            return false;
        };
        let Some(len) = instruction_len_at(bytes, pc) else {
            return false;
        };
        let Some(next) = pc.checked_add(len).filter(|end| *end <= bytes.len()) else {
            return false;
        };
        match op {
            Op::TryEnter
            | Op::TryExit
            | Op::ForOfFastNext
            | Op::TailCall
            | Op::TailCallMethod
            | Op::Await
            | Op::ModuleAwait
            | Op::Yield
            | Op::YieldDelegate
            | Op::AsyncYieldDelegate => return false,
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                let Some(target) = next.checked_add_signed(decode_i32(bytes, pc + 1) as isize)
                else {
                    return false;
                };
                targets.push(target);
            }
            _ => {}
        }
        ops.push((pc, op));
        pc = next;
    }
    if targets
        .iter()
        .any(|target| !ops.iter().any(|(pc, _)| pc == target))
    {
        return false;
    }
    let mut saw_return = false;
    for (i, &(pc, op)) in ops.iter().enumerate() {
        match op {
            Op::Return => {
                if i < 2
                    || ops[i - 2].1 != Op::PushI32
                    || !matches!(
                        ops[i - 1].1,
                        Op::BitOr | Op::BitAnd | Op::BitXor | Op::Shl | Op::Shr | Op::UShr
                    )
                    || targets
                        .iter()
                        .any(|target| *target > ops[i - 2].0 && *target <= pc)
                {
                    return false;
                }
                saw_return = true;
            }

            Op::ReturnUndef if i > 0 && ops[i - 1].1 == Op::Return && !targets.contains(&pc) => {}
            Op::ReturnUndef => return false,
            _ => {}
        }
    }
    saw_return && matches!(ops.last(), Some((_, Op::Return | Op::ReturnUndef)))
}
