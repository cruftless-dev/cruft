use super::bytecode_utils::{next_pc_after, op_at_pc};
use super::lejit_dynamic_call_payload::dynamic_call_mixed_payload_tierf_policy_enabled;
use super::runtime_env::cruft_env_var;
use super::Frame;
use crate::value::Value;
use rusty_js_bytecode::op::{decode_u16, Op};

pub(super) fn osr_rewrite_track_jump_site(
    op: Op,
    old_pc: usize,
    new_pc: usize,
    jump_sites: &mut Vec<(usize, usize)>,
) {
    if matches!(
        op,
        Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::LocalI32PredicateJump
            | Op::LocalI32PredicateJumpKeep
            | Op::LocalRelationalJump
            | Op::LocalI32AddStorePopJump
            | Op::IncLocalNoResultJump
            | Op::DecLocalNoResultJump
    ) {
        jump_sites.push((old_pc, new_pc));
    }
}

pub(super) fn osr_rewrite_entry_string_length_facts(
    frame: &Frame,
    mut sub_bytecode: Vec<u8>,
    dynamic_call_slice: bool,
) -> Vec<u8> {
    if dynamic_call_slice
        && (dynamic_call_mixed_payload_tierf_policy_enabled()
            || cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_STRING_PAYLOAD_EXECUTE_PROBE")
                .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
                .unwrap_or(false))
    {
        return sub_bytecode;
    }
    if !cruft_env_var("CRUFT_LEJIT_SUBSTR_LENGTH_CONST_FRAME_ARRAY")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(true)
    {
        return sub_bytecode;
    }

    let mut assigned_slots = std::collections::HashSet::new();
    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let Some(op) = op_at_pc(&sub_bytecode, pc) else {
            return sub_bytecode;
        };
        if matches!(op, Op::StoreLocal | Op::InitLocal) && pc + 3 <= sub_bytecode.len() {
            assigned_slots.insert(decode_u16(&sub_bytecode, pc + 1));
        }
        let Some(next) = next_pc_after(&sub_bytecode, pc) else {
            return sub_bytecode;
        };
        pc = next;
    }

    let mut pc = 0usize;
    while pc < sub_bytecode.len() {
        let Some(op) = op_at_pc(&sub_bytecode, pc) else {
            return sub_bytecode;
        };
        if op != Op::LoadLocal || pc + 3 > sub_bytecode.len() {
            pc = match next_pc_after(&sub_bytecode, pc) {
                Some(next) => next,
                None => return sub_bytecode,
            };
            continue;
        }
        let slot = decode_u16(&sub_bytecode, pc + 1);
        if assigned_slots.contains(&slot) {
            pc = match next_pc_after(&sub_bytecode, pc) {
                Some(next) => next,
                None => return sub_bytecode,
            };
            continue;
        }
        let get_pc = pc + 3;
        if !matches!(
            op_at_pc(&sub_bytecode, get_pc),
            Some(Op::GetProp | Op::GetPropOnObject)
        ) || get_pc + 3 > sub_bytecode.len()
        {
            pc = get_pc;
            continue;
        }
        let prop_idx = decode_u16(&sub_bytecode, get_pc + 1);
        if !matches!(
            frame.constants.get(prop_idx),
            Some(rusty_js_bytecode::constants::Constant::String(name)) if name == "length"
        ) {
            pc = match next_pc_after(&sub_bytecode, pc) {
                Some(next) => next,
                None => return sub_bytecode,
            };
            continue;
        }
        let Some(Value::String(text)) = frame.locals.get(usize::from(slot)) else {
            pc = match next_pc_after(&sub_bytecode, pc) {
                Some(next) => next,
                None => return sub_bytecode,
            };
            continue;
        };
        let Ok(len) = i32::try_from(text.len_utf16()) else {
            return sub_bytecode;
        };
        sub_bytecode[pc] = Op::PushI32 as u8;
        sub_bytecode[pc + 1..pc + 5].copy_from_slice(&len.to_le_bytes());
        sub_bytecode[pc + 5] = Op::Nop as u8;
        pc += 6;
    }
    sub_bytecode
}
