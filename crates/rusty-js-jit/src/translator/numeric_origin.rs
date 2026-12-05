
use super::{OsrScalarStorebackContract, TypedArrayKindSpec};
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Unknown,
    Number,

    IndexInteger,
    NumberOrUndefined,
    Boolean,
    NumericTypedArray,
}

impl Origin {
    fn join(self, other: Self) -> Self {
        if self == other {
            self
        } else if self.number() && other.number() {
            Self::Number
        } else if self.numeric_coercible() && other.numeric_coercible() {
            Self::NumberOrUndefined
        } else {
            Self::Unknown
        }
    }

    fn numeric_coercible(self) -> bool {
        self.number() || self == Self::NumberOrUndefined
    }

    fn number(self) -> bool {
        matches!(self, Self::Number | Self::IndexInteger)
    }
}

#[derive(Clone, PartialEq, Eq)]
struct State {
    locals: Vec<Origin>,
    stack: Vec<Origin>,
}

struct Instruction {
    pc: usize,
    op: Op,
    successors: Vec<usize>,
}

pub(super) struct NumericOriginFacts {
    pub(super) local_slots: Vec<usize>,
    pub(super) indexed_write_number_operands: Vec<usize>,
    pub(super) indexed_write_integer_keys: Vec<usize>,
}

pub(super) fn typed_array_numeric_origin_facts(
    proto: &FunctionProto,
    contract: &OsrScalarStorebackContract,
    specs: &[TypedArrayKindSpec],
) -> Option<NumericOriginFacts> {
    let numbers: Vec<_> = contract
        .payload_slots
        .iter()
        .copied()
        .filter(|slot| {
            !contract.object_payload_slots.contains(slot)
                && !contract.string_payload_slots.contains(slot)
        })
        .collect();

    let arrays: Vec<_> = specs
        .iter()
        .filter(|spec| {
            (1..=9).contains(&spec.kind)
                && contract
                    .object_payload_slots
                    .contains(&usize::from(spec.receiver_slot))
                && contract
                    .payload_slots
                    .contains(&usize::from(spec.receiver_slot))
        })
        .map(|spec| usize::from(spec.receiver_slot))
        .collect();
    numeric_origin_facts(
        &proto.bytecode,
        &proto.constants,
        proto.locals.len(),
        &numbers,
        &arrays,
        contract.storeback_slots.as_deref()?,
    )
}

pub(super) fn numeric_origin_slots(
    bytecode: &[u8],
    constants: &ConstantsPool,
    local_count: usize,
    numeric_entry_slots: &[usize],
    numeric_array_slots: &[usize],
    exit_read_slots: &[usize],
) -> Option<Vec<usize>> {
    numeric_origin_facts(
        bytecode,
        constants,
        local_count,
        numeric_entry_slots,
        numeric_array_slots,
        exit_read_slots,
    )
    .map(|facts| facts.local_slots)
}

pub(super) fn numeric_origin_facts(
    bytecode: &[u8],
    constants: &ConstantsPool,
    local_count: usize,
    numeric_entry_slots: &[usize],
    numeric_array_slots: &[usize],
    exit_read_slots: &[usize],
) -> Option<NumericOriginFacts> {
    if bytecode.is_empty() || exit_read_slots.iter().any(|slot| *slot >= local_count) {
        return None;
    }
    let mut initial = State {
        locals: vec![Origin::Unknown; local_count],
        stack: Vec::new(),
    };
    for (slots, origin) in [
        (numeric_entry_slots, Origin::Number),
        (numeric_array_slots, Origin::NumericTypedArray),
    ] {
        for &slot in slots {
            let value = initial.locals.get_mut(slot)?;
            if *value != Origin::Unknown {
                return None;
            }
            *value = origin;
        }
    }
    let mut nodes = Vec::new();
    let mut positions = BTreeMap::new();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op = op_from_byte(*bytecode.get(pc)?)?;
        let next = pc.checked_add(instruction_len_at(bytecode, pc)?)?;
        if next > bytecode.len() {
            return None;
        }
        let mut successors = vec![next];
        match op {
            Op::LocalI32PredicateJump => {
                let cmp = op_from_byte(*bytecode.get(pc + 7)?)?;
                let jump = op_from_byte(*bytecode.get(pc + 9)?)?;
                if !matches!(
                    cmp,
                    Op::StrictEq | Op::StrictNe | Op::Lt | Op::Gt | Op::Le | Op::Ge
                ) || !matches!(jump, Op::JumpIfTrue | Op::JumpIfFalse)
                {
                    return None;
                }
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 10) as isize)?;
                successors.push(target);
            }
            Op::LocalI32AddStorePopJump => {
                if op_from_byte(*bytecode.get(pc + 14)?)? != Op::Jump {
                    return None;
                }
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 15) as isize)?;
                successors.clear();
                successors.push(target);
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 1) as isize)?;
                if op == Op::Jump {
                    successors.clear();
                }
                successors.push(target);
            }
            Op::ReturnUndef => successors.clear(),
            _ => {}
        }
        positions.insert(pc, nodes.len());
        nodes.push(Instruction { pc, op, successors });
        pc = next;
    }
    let exit = nodes.len();
    positions.insert(bytecode.len(), exit);
    for node in &mut nodes {
        for successor in &mut node.successors {
            *successor = *positions.get(successor)?;
        }
    }
    let mut states = vec![None; exit + 1];
    states[0] = Some(initial);
    let mut pending = VecDeque::from([0]);
    while let Some(index) = pending.pop_front() {
        let state = states[index].as_ref()?;
        if index == exit {
            if !state.stack.is_empty() {
                return None;
            }
            continue;
        }
        let outgoing = transfer(&nodes[index], state.clone(), bytecode, constants)?;
        for &successor in &nodes[index].successors {
            let changed = if let Some(previous) = &mut states[successor] {
                if previous.stack.len() != outgoing.stack.len() {
                    return None;
                }
                let mut changed = false;
                for (old, new) in previous
                    .locals
                    .iter_mut()
                    .zip(&outgoing.locals)
                    .chain(previous.stack.iter_mut().zip(&outgoing.stack))
                {
                    let joined = old.join(*new);
                    changed |= joined != *old;
                    *old = joined;
                }
                changed
            } else {
                states[successor] = Some(outgoing.clone());
                true
            };
            if changed {
                pending.push_back(successor);
            }
        }
    }

    let mut seen = vec![false; local_count];
    let mut numeric = vec![true; local_count];
    for &slot in numeric_entry_slots {
        seen[slot] = true;
    }
    let exit_states = nodes
        .iter()
        .zip(&states)
        .filter(|(node, _)| node.op == Op::ReturnUndef)
        .filter_map(|(_, state)| state.as_ref())
        .chain(states[exit].iter());
    for state in exit_states {
        for &slot in exit_read_slots {
            seen[slot] = true;
            numeric[slot] &= state.locals[slot].number();
        }
    }
    for (node, state) in nodes.iter().zip(&states) {
        let Some(state) = state else { continue };
        if matches!(node.op, Op::LoadLocal | Op::StoreLocal | Op::InitLocal) {
            let slot = usize::from(decode_u16(bytecode, node.pc + 1));
            seen[slot] = true;
            numeric[slot] &= if node.op == Op::LoadLocal {
                state.locals[slot].number()
            } else {
                state.stack.last().is_some_and(|value| value.number())
            };
        }
    }
    let mut indexed_write_number_operands = Vec::new();
    let mut indexed_write_integer_keys = Vec::new();
    for (node, state) in nodes.iter().zip(&states) {
        let Some(state) = state else { continue };
        if !matches!(node.op, Op::SetIndex | Op::SetIndexStrict) {
            continue;
        }
        if let [Origin::NumericTypedArray, key, value] = state.stack.as_slice() {
            if key.number() && value.number() {
                indexed_write_number_operands.push(node.pc);
                if *key == Origin::IndexInteger {
                    indexed_write_integer_keys.push(node.pc);
                }
            }
        }
    }
    Some(NumericOriginFacts {
        local_slots: (0..local_count)
            .filter(|slot| seen[*slot] && numeric[*slot])
            .collect(),
        indexed_write_number_operands,
        indexed_write_integer_keys,
    })
}

fn transfer(
    node: &Instruction,
    mut state: State,
    bytecode: &[u8],
    constants: &ConstantsPool,
) -> Option<State> {
    use Origin as D;
    match node.op {

        Op::LocalI32PredicateJump => {
            let slot = usize::from(decode_u16(bytecode, node.pc + 1));
            let cmp = op_from_byte(*bytecode.get(node.pc + 7)?)?;
            let jump = op_from_byte(*bytecode.get(node.pc + 9)?)?;
            if !matches!(
                cmp,
                Op::StrictEq | Op::StrictNe | Op::Lt | Op::Gt | Op::Le | Op::Ge
            ) || !matches!(jump, Op::JumpIfTrue | Op::JumpIfFalse)
                || !state.locals.get(slot)?.numeric_coercible()
            {
                return None;
            }
        }
        Op::LocalI32AddStorePop | Op::LocalI32AddStorePopJump => {
            let read = usize::from(decode_u16(bytecode, node.pc + 1));
            let write = usize::from(decode_u16(bytecode, node.pc + 7));
            if !state.locals.get(read)?.numeric_coercible() {
                return None;
            }
            *state.locals.get_mut(write)? = D::Number;
        }
        Op::LoadLocal => {
            let slot = usize::from(decode_u16(bytecode, node.pc + 1));
            state.stack.push(*state.locals.get(slot)?);
        }
        Op::StoreLocal | Op::InitLocal => {
            let slot = usize::from(decode_u16(bytecode, node.pc + 1));
            *state.locals.get_mut(slot)? = state.stack.pop()?;
        }
        Op::PushI32 => state.stack.push(D::IndexInteger),
        Op::PushConst => {
            state
                .stack
                .push(match constants.get(decode_u16(bytecode, node.pc + 1))? {
                    Constant::Number(value)
                        if value.is_finite()
                            && value.fract() == 0.0
                            && *value >= f64::from(i32::MIN)
                            && *value <= f64::from(u32::MAX) =>
                    {
                        D::IndexInteger
                    }
                    Constant::Number(_) => D::Number,
                    _ => D::Unknown,
                });
        }
        Op::PushUndef => state.stack.push(D::NumberOrUndefined),
        Op::PushNull => state.stack.push(D::Unknown),
        Op::PushTrue | Op::PushFalse => state.stack.push(D::Boolean),
        Op::Pop | Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfNullish => {
            state.stack.pop()?;
        }
        Op::JumpIfTrueKeep | Op::JumpIfFalseKeep => {
            state.stack.last()?;
        }
        Op::Dup => state.stack.push(*state.stack.last()?),
        Op::Swap => {
            let len = state.stack.len();
            state.stack.swap(len.checked_sub(1)?, len.checked_sub(2)?);
        }
        Op::Add
        | Op::Sub
        | Op::Mul
        | Op::Div
        | Op::Mod
        | Op::Pow
        | Op::BitAnd
        | Op::BitOr
        | Op::BitXor
        | Op::Shl
        | Op::Shr
        | Op::UShr
        | Op::Lt
        | Op::Gt
        | Op::Le
        | Op::Ge
        | Op::Eq
        | Op::Ne
        | Op::StrictEq
        | Op::StrictNe => {
            let rhs = state.stack.pop()?;
            let lhs = state.stack.pop()?;
            if !lhs.numeric_coercible() || !rhs.numeric_coercible() {
                return None;
            }
            state.stack.push(
                if matches!(
                    node.op,
                    Op::Lt
                        | Op::Gt
                        | Op::Le
                        | Op::Ge
                        | Op::Eq
                        | Op::Ne
                        | Op::StrictEq
                        | Op::StrictNe
                ) {
                    D::Boolean
                } else if matches!(
                    node.op,
                    Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr | Op::UShr
                ) {
                    D::IndexInteger
                } else {
                    D::Number
                },
            );
        }
        Op::Neg | Op::Pos | Op::Inc | Op::Dec | Op::BitNot => {
            let value = state.stack.pop()?;
            if !value.numeric_coercible() {
                return None;
            }
            state.stack.push(
                if node.op == Op::BitNot || (node.op == Op::Pos && value == D::IndexInteger) {
                    D::IndexInteger
                } else {
                    D::Number
                },
            );
        }
        Op::Not => {
            state.stack.pop()?;
            state.stack.push(D::Boolean);
        }
        Op::GetIndex => {
            let index = state.stack.pop()?;
            let receiver = state.stack.pop()?;
            if receiver != D::NumericTypedArray || !index.number() {
                return None;
            }
            state.stack.push(D::NumberOrUndefined);
        }
        Op::SetIndex | Op::SetIndexStrict => {
            let value = state.stack.pop()?;
            let index = state.stack.pop()?;
            let receiver = state.stack.pop()?;
            if receiver != D::NumericTypedArray || !index.number() || !value.numeric_coercible() {
                return None;
            }
            state.stack.push(value);
        }
        Op::Jump => {}
        Op::ReturnUndef => {
            if !state.stack.is_empty() {
                return None;
            }
        }

        _ => return None,
    }
    Some(state)
}
