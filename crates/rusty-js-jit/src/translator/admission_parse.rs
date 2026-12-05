use rusty_js_bytecode::compiler::LocalDescriptor;
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use rusty_js_bytecode::op::{
    instruction_len_at, op_from_byte, Op, SCRIPT_GLOBAL_BIND_ASSIGN, SCRIPT_GLOBAL_BIND_DELETABLE,
};
use std::collections::{HashMap, HashSet};

use crate::ic_table::{
    host_global_object_candidate_name, lookup_host_native_constructor_candidate,
    HostGlobalObjectKind, HostNativeResultKind,
};

use super::admission_rewrite::{
    boolean_literal_local_store_slot, branch_joined_setindex_expression_payload_route,
    fresh_object_literal_home_slot, host_native_object_local_origin,
    loadupvalue_call3_property_arg_materialization_shape, local_callee_slot_bytecode_witness,
    primitive_string_index_cross_block_candidate,
    rewrite_this_string_property_length_minus_const_index_receiver, stable_callee_tail_call_origin,
    stable_direct_call_return_upvalue_publication_source,
    stable_object_upvalue_call2_materialized_callee_slot,
};
use super::admission_sim::{simulate_block_stack, simulate_current_block_stack_suffix};
use super::compile_context::{
    branch_joined_setindex_entry_payload_hint, string_slot_hint_contains,
};
use super::diagnostics::{
    describe_constant_name, describe_constant_value, describe_script_global_var_aliases,
    primitive_string_index_bail_detail, trace_primitive_string_index_mouth,
};
use super::method_bridges::jit_ic_for_interpreter_cached_method;
use super::policy::{
    array_join_probe_enabled, array_literal_probe_enabled,
    entry_stable_object_upvalue_preload_spec, entry_stable_symbol_upvalue_index_spec,
    entry_this_object_payload_policy_enabled, env_flag_enabled_by_default, env_flag_truthy,
    primitive_string_index_admission_probe_enabled, string_ctor_probe_enabled,
    string_literal_probe_enabled,
};
use super::post_parse_rewrite_dispatch::apply_post_parse_rewrites;
use super::{Origin, ParsedOp};

fn trace_loadupvalue_successor(
    next_op: Op,
    upvalue_slot: u16,
    stable_object_preload: bool,
    stable_string_preload: bool,
) {
    if !env_flag_truthy("CRUFT_LEJIT_LOADUPVALUE_SUCCESSOR_CENSUS") {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row <= 8 || row.is_power_of_two() {
        eprintln!(
            "[lejit-loadupvalue-successor-census] row={row} upvalue_slot={upvalue_slot} next_op={next_op:?} stable_object_preload={stable_object_preload} stable_string_preload={stable_string_preload}"
        );
    }
}

pub(super) fn bytecode_u16(bytecode: &[u8], pc: usize) -> Option<u16> {
    (pc + 2 < bytecode.len()).then(|| rusty_js_bytecode::op::decode_u16(bytecode, pc + 1))
}

fn local_name_is(locals: &[LocalDescriptor], slot: u16, expected: &str) -> bool {
    locals
        .get(usize::from(slot))
        .map(|local| local.name.as_str() == expected)
        .unwrap_or(false)
}

fn destructuring_iter_open_helper_topology(
    bc: &[u8],
    mut pc: usize,
    locals: &[LocalDescriptor],
) -> Option<(u16, u16)> {
    if op_from_byte(*bc.get(pc)?)? != Op::LoadLocal {
        return None;
    }
    let src_slot = bytecode_u16(bc, pc)?;
    pc += 3;
    if !local_name_is(locals, src_slot, "<forof.src>") {
        return None;
    }

    if op_from_byte(*bc.get(pc)?)? != Op::Call {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;

    if op_from_byte(*bc.get(pc)?)? != Op::StoreLocal {
        return None;
    }
    let iter_slot = bytecode_u16(bc, pc)?;
    if !local_name_is(locals, iter_slot, "<destr.iter>") {
        return None;
    }

    Some((src_slot, iter_slot))
}

fn destructuring_iter_close_helper_topology(
    bc: &[u8],
    mut pc: usize,
    locals: &[LocalDescriptor],
) -> Option<u16> {
    if op_from_byte(*bc.get(pc)?)? != Op::LoadLocal {
        return None;
    }
    let iter_slot = bytecode_u16(bc, pc)?;
    pc += 3;
    if !local_name_is(locals, iter_slot, "<destr.iter>")
        && !local_name_is(locals, iter_slot, "<iter>")
    {
        return None;
    }

    if op_from_byte(*bc.get(pc)?)? != Op::Call {
        return None;
    }
    pc += 1;
    if *bc.get(pc)? != 1 {
        return None;
    }
    pc += 1;

    if op_from_byte(*bc.get(pc)?)? != Op::Pop {
        return None;
    }

    Some(iter_slot)
}

fn regexp_literal_create_helper_topology(
    bc: &[u8],
    mut pc: usize,
    constants: &ConstantsPool,
) -> Option<(u16, u16)> {
    if op_from_byte(*bc.get(pc)?)? != Op::PushConst {
        return None;
    }
    let pattern_idx = bytecode_u16(bc, pc)?;
    if !matches!(constants.get(pattern_idx), Some(Constant::String(_))) {
        return None;
    }
    pc += 3;
    if op_from_byte(*bc.get(pc)?)? != Op::PushConst {
        return None;
    }
    let flags_idx = bytecode_u16(bc, pc)?;
    if !matches!(constants.get(flags_idx), Some(Constant::String(_))) {
        return None;
    }
    pc += 3;
    if op_from_byte(*bc.get(pc)?)? != Op::Call || *bc.get(pc + 1)? != 2 {
        return None;
    }
    Some((pattern_idx, flags_idx))
}

fn cold_forof_local_throw_suffix(
    bc: &[u8],
    locals: &[LocalDescriptor],
    slot: u16,
    pc: usize,
) -> bool {
    local_name_is(locals, slot, "<for-of.body.throw>")
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Throw))
}

pub(super) fn parse_entry_this_push(
    opcode: Op,
    op_pc: usize,
    bc: &[u8],
    pc: &mut usize,
) -> Result<ParsedOp, String> {
    if !entry_this_object_payload_policy_enabled() {
        return Err(format!(
            "{opcode:?} at pc={op_pc}: dynamic this requires entry-this object payload policy"
        ));
    }

    let bool_value = match bc.get(*pc).and_then(|b| op_from_byte(*b)) {
        Some(Op::PushTrue) => Some(true),
        Some(Op::PushFalse) => Some(false),
        _ => None,
    };
    if let Some(value) = bool_value {
        if matches!(
            bc.get(*pc + 1).and_then(|b| op_from_byte(*b)),
            Some(Op::SetProp | Op::SetPropStrict)
        ) && matches!(
            bc.get(*pc + 4).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        ) {
            let prop_idx = u16::from_le_bytes([bc[*pc + 2], bc[*pc + 3]]);
            *pc += 5;
            return Ok(ParsedOp::SetThisPropBoolAndPop { prop_idx, value });
        }
    }

    Ok(ParsedOp::PushThis)
}

pub(super) fn parse_arg_or_local_load(opcode: Op, bc: &[u8], pc: &mut usize) -> ParsedOp {
    let slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    match opcode {
        Op::LoadArg => ParsedOp::LoadArg(slot),
        Op::LoadLocal => ParsedOp::LoadLocal(slot),
        _ => unreachable!("parse_arg_or_local_load only accepts LoadArg/LoadLocal"),
    }
}

pub(super) fn parse_captured_upvalue_prefix(
    next_op: Op,
    upvalue_slot: u16,
    out: &[(usize, ParsedOp)],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::Not) {
        *pc += 1;
        return Some(ParsedOp::CapturedUpvalueNot {
            upvalue_slot,
            resume_pc: *pc as u32,
        });
    }

    if matches!(next_op, Op::Add)
        && matches!(out.last(), Some((_, ParsedOp::PushStringConst { .. })))
    {
        *pc += 1;
        return Some(ParsedOp::CapturedUpvalueStringAdd { upvalue_slot });
    }

    None
}

pub(super) fn parse_stable_symbol_upvalue_index(
    next_op: Op,
    op_pc: usize,
    upvalue_slot: u16,
    pc: &mut usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::GetIndex) {
        return Ok(None);
    }

    if entry_this_object_payload_policy_enabled() {
        if let Some(spec) = entry_stable_symbol_upvalue_index_spec(upvalue_slot) {
            *pc += 1;
            Ok(Some(ParsedOp::GetIndexStableSymbolObject {
                symbol_ptr: spec.symbol_ptr,
            }))
        } else {
            Err(format!(
                "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by GetIndex has no stable Symbol index fact"
            ))
        }
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by GetIndex requires entry-this object payload policy"
        ))
    }
}

pub(super) fn parse_captured_upvalue_relational_pair(
    next_op: Op,
    lhs_upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::LoadUpvalue) {
        return None;
    }

    let rhs_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    if matches!(bc.get(*pc + 3).and_then(|b| op_from_byte(*b)), Some(Op::Ge)) {
        *pc += 4;
        Some(ParsedOp::CapturedUpvalueGe {
            lhs_upvalue_slot,
            rhs_upvalue_slot,
            resume_pc: *pc as u32,
        })
    } else if matches!(bc.get(*pc + 3).and_then(|b| op_from_byte(*b)), Some(Op::Lt)) {
        *pc += 4;
        Some(ParsedOp::CapturedUpvalueLt {
            lhs_upvalue_slot,
            rhs_upvalue_slot,
            resume_pc: *pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_captured_upvalue_call1(
    next_op: Op,
    callee_upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::LoadUpvalue)
        && matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        && bc.get(*pc + 4).copied() == Some(1)
    {
        let arg_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
        *pc += 5;
        return Some(ParsedOp::CapturedUpvalueCall1 {
            callee_upvalue_slot,
            arg_upvalue_slot,
        });
    }

    if *pc + 6 < bc.len()
        && matches!(next_op, Op::PushI32)
        && matches!(
            bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        && bc.get(*pc + 6).copied() == Some(1)
    {
        let arg0 = i32::from_le_bytes([bc[*pc + 1], bc[*pc + 2], bc[*pc + 3], bc[*pc + 4]]);
        *pc += 7;
        return Some(ParsedOp::CapturedUpvalueCall1Const {
            callee_upvalue_slot,
            arg0,
        });
    }

    None
}

pub(super) fn parse_captured_upvalue_call1_bool_value_store_keep(
    next_op: Op,
    callee_upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::PushFalse | Op::PushTrue)
        && matches!(
            bc.get(*pc + 1).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        && bc.get(*pc + 2).copied() == Some(1)
        && matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::Dup)
        )
        && matches!(
            bc.get(*pc + 4).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreUpvalue)
        )
        && matches!(
            bc.get(*pc + 7).and_then(|b| op_from_byte(*b)),
            Some(Op::Return)
        )
    {
        let target_upvalue_slot = u16::from_le_bytes([bc[*pc + 5], bc[*pc + 6]]);
        let arg_bool = matches!(next_op, Op::PushTrue);
        *pc += 7;
        Some(ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep {
            callee_upvalue_slot,
            upvalue_slot: target_upvalue_slot,
            arg_bool,
            resume_pc: *pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_captured_upvalue_call0(
    next_op: Op,
    callee_upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::Call) || bc.get(*pc + 1).copied() != Some(0) {
        return None;
    }

    if matches!(
        bc.get(*pc + 2).and_then(|b| op_from_byte(*b)),
        Some(Op::Pop)
    ) && matches!(
        bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
        Some(Op::PushI32)
    ) && matches!(
        bc.get(*pc + 8).and_then(|b| op_from_byte(*b)),
        Some(Op::Dup)
    ) && matches!(
        bc.get(*pc + 9).and_then(|b| op_from_byte(*b)),
        Some(Op::StoreUpvalue)
    ) && matches!(
        bc.get(*pc + 12).and_then(|b| op_from_byte(*b)),
        Some(Op::Return)
    ) {
        let token_const = i32::from_le_bytes([bc[*pc + 4], bc[*pc + 5], bc[*pc + 6], bc[*pc + 7]]);
        let token_upvalue_slot = u16::from_le_bytes([bc[*pc + 10], bc[*pc + 11]]);
        *pc += 12;
        return Some(ParsedOp::CapturedUpvalueCall0PopTokenReturn {
            callee_upvalue_slot,
            token_upvalue_slot,
            token_const,
            resume_pc: *pc as u32,
        });
    }

    if matches!(
        bc.get(*pc + 2).and_then(|b| op_from_byte(*b)),
        Some(Op::Dup)
    ) && matches!(
        bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
        Some(Op::StoreUpvalue)
    ) && matches!(
        bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
        Some(Op::Pop)
    ) {
        let target_upvalue_slot = u16::from_le_bytes([bc[*pc + 4], bc[*pc + 5]]);
        *pc += 7;
        return Some(ParsedOp::CapturedUpvalueCall0ValueStoreDead {
            callee_upvalue_slot,
            upvalue_slot: target_upvalue_slot,
            resume_pc: *pc as u32,
        });
    }

    let immediate_return = matches!(
        bc.get(*pc + 2).and_then(|b| op_from_byte(*b)),
        Some(Op::Return)
    );
    *pc += 2;
    if immediate_return {
        Some(ParsedOp::CapturedUpvalueCall0ObjRet {
            callee_upvalue_slot,
        })
    } else {
        Some(ParsedOp::CapturedUpvalueCall0 {
            callee_upvalue_slot,
        })
    }
}

pub(super) fn parse_captured_upvalue_predicate_call2(
    next_op: Op,
    callee_upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::LoadUpvalue)
        && matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        && matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        && bc.get(*pc + 7).copied() == Some(2)
    {
        let arg0_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
        let arg1_upvalue_slot = u16::from_le_bytes([bc[*pc + 4], bc[*pc + 5]]);
        *pc += 8;
        Some(ParsedOp::CapturedUpvaluePredicateCall2 {
            callee_upvalue_slot,
            arg0_upvalue_slot,
            arg1_upvalue_slot,
            resume_pc: *pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_captured_upvalue_i32_predicate(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::PushI32) {
        return None;
    }

    if matches!(
        bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
        Some(Op::BitAnd)
    ) {
        let mask = i32::from_le_bytes([bc[*pc + 1], bc[*pc + 2], bc[*pc + 3], bc[*pc + 4]]);
        *pc += 6;
        return Some(ParsedOp::CapturedUpvalueBitmaskTruthy {
            upvalue_slot,
            mask,
            resume_pc: *pc as u32,
        });
    }

    if matches!(
        bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
        Some(Op::StrictEq)
    ) {
        let const_i32 = i32::from_le_bytes([bc[*pc + 1], bc[*pc + 2], bc[*pc + 3], bc[*pc + 4]]);
        *pc += 6;
        return Some(ParsedOp::CapturedUpvalueConstStrictEq {
            upvalue_slot,
            const_i32,
            resume_pc: *pc as u32,
        });
    }

    None
}

pub(super) fn parse_captured_upvalue_string_const_strict_eq(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    constants: &ConstantsPool,
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::PushConst | Op::PushLiteral) || *pc + 2 >= bc.len() {
        return None;
    }

    let literal_idx = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    let string = match next_op {
        Op::PushConst => constants.get(literal_idx),
        Op::PushLiteral => constants.get_literal(u32::from(literal_idx)),
        _ => None,
    }?;
    let Constant::String(s) = string else {
        return None;
    };
    if !matches!(
        bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
        Some(Op::StrictEq)
    ) {
        return None;
    }

    *pc += 4;
    Some(ParsedOp::CapturedUpvalueStringConstStrictEq {
        upvalue_slot,
        ptr: s.as_ptr() as i64,
        len: s.len() as i64,
        resume_pc: *pc as u32,
    })
}

pub(super) fn parse_captured_upvalue_i32_store_dead(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::PushI32)
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::Dup)
        )
        || !matches!(
            bc.get(*pc + 7).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreUpvalue | Op::StoreUpvalueRaw)
        )
        || *pc + 10 >= bc.len()
        || u16::from_le_bytes([bc[*pc + 8], bc[*pc + 9]]) != upvalue_slot
        || !matches!(
            bc.get(*pc + 10).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
    {
        return None;
    }

    let value = i32::from_le_bytes([bc[*pc + 1], bc[*pc + 2], bc[*pc + 3], bc[*pc + 4]]);
    if matches!(
        bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
        Some(Op::Add)
    ) {
        *pc += 11;
        Some(ParsedOp::CapturedUpvalueAddStoreDead {
            upvalue_slot,
            delta: value,
            resume_pc: *pc as u32,
        })
    } else if matches!(
        bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
        Some(Op::BitOr)
    ) {
        *pc += 11;
        Some(ParsedOp::CapturedUpvalueBitOrStoreDead {
            upvalue_slot,
            mask: value,
            resume_pc: *pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_captured_upvalue_bool(
    next_op: Op,
    upvalue_slot: u16,
    pc: usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::JumpIfFalse | Op::JumpIfTrue) {
        Some(ParsedOp::CapturedUpvalueBool {
            upvalue_slot,
            resume_pc: pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_function_call_ignored_this_arg_upvalue(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::LoadLocal)
        && matches!(
            bc.get(pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        && matches!(
            bc.get(pc + 8).and_then(|b| op_from_byte(*b)),
            Some(Op::BitAnd)
        )
        && matches!(
            bc.get(pc + 9).and_then(|b| op_from_byte(*b)),
            Some(Op::CallMethod | Op::TailCallMethod)
        )
        && bc.get(pc + 10).copied() == Some(2)
    {
        Some(ParsedOp::FunctionCallIgnoredThisArgUpvalue { upvalue_slot })
    } else {
        None
    }
}

pub(super) fn parse_captured_upvalue_numeric_truthy_bitmask_keep_chain(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::JumpIfFalseKeep)
        || *pc + 35 >= bc.len()
        || !matches!(
            bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 9).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 14).and_then(|b| op_from_byte(*b)),
            Some(Op::BitAnd)
        )
        || !matches!(
            bc.get(*pc + 15).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 20).and_then(|b| op_from_byte(*b)),
            Some(Op::StrictEq)
        )
        || !matches!(
            bc.get(*pc + 21).and_then(|b| op_from_byte(*b)),
            Some(Op::JumpIfFalseKeep)
        )
        || !matches!(
            bc.get(*pc + 26).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
        || !matches!(
            bc.get(*pc + 27).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 30).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 35).and_then(|b| op_from_byte(*b)),
            Some(Op::BitAnd)
        )
    {
        return Ok(None);
    }

    let flags_upvalue_slot = u16::from_le_bytes([bc[*pc + 7], bc[*pc + 8]]);
    let zero_mask = i32::from_le_bytes([bc[*pc + 10], bc[*pc + 11], bc[*pc + 12], bc[*pc + 13]]);
    let zero_const = i32::from_le_bytes([bc[*pc + 16], bc[*pc + 17], bc[*pc + 18], bc[*pc + 19]]);
    let second_flags_upvalue_slot = u16::from_le_bytes([bc[*pc + 28], bc[*pc + 29]]);
    let truthy_mask = i32::from_le_bytes([bc[*pc + 31], bc[*pc + 32], bc[*pc + 33], bc[*pc + 34]]);
    if flags_upvalue_slot == second_flags_upvalue_slot && zero_const == 0 {
        *pc += 36;
        Ok(Some(
            ParsedOp::CapturedUpvalueNumericTruthyBitmaskKeepChain {
                truthy_upvalue_slot: upvalue_slot,
                flags_upvalue_slot,
                zero_mask,
                truthy_mask,
                resume_pc: *pc as u32,
            },
        ))
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: numeric truthy bitmask keep-chain shape has mismatched flags/zero const flags0={flags_upvalue_slot} flags1={second_flags_upvalue_slot} zero_const={zero_const}"
        ))
    }
}

pub(super) fn parse_captured_upvalue_affine_charcode_strict_eq(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::PushI32)
        || !matches!(
            bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
            Some(Op::Add)
        )
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(bc.get(*pc + 9).and_then(|b| op_from_byte(*b)), Some(Op::Lt))
        || !matches!(
            bc.get(*pc + 10).and_then(|b| op_from_byte(*b)),
            Some(Op::JumpIfFalseKeep)
        )
        || !matches!(
            bc.get(*pc + 15).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
        || !matches!(
            bc.get(*pc + 16).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 19).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 22).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 27).and_then(|b| op_from_byte(*b)),
            Some(Op::Add)
        )
        || !matches!(
            bc.get(*pc + 28).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 29).copied() != Some(1)
        || !matches!(
            bc.get(*pc + 30).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 35).and_then(|b| op_from_byte(*b)),
            Some(Op::StrictEq)
        )
    {
        return Ok(None);
    }

    let first_offset = i32::from_le_bytes([bc[*pc + 1], bc[*pc + 2], bc[*pc + 3], bc[*pc + 4]]);
    let end_upvalue_slot = u16::from_le_bytes([bc[*pc + 7], bc[*pc + 8]]);
    let callee_upvalue_slot = u16::from_le_bytes([bc[*pc + 17], bc[*pc + 18]]);
    let second_pos_upvalue_slot = u16::from_le_bytes([bc[*pc + 20], bc[*pc + 21]]);
    let second_offset =
        i32::from_le_bytes([bc[*pc + 23], bc[*pc + 24], bc[*pc + 25], bc[*pc + 26]]);
    let eq_const = i32::from_le_bytes([bc[*pc + 31], bc[*pc + 32], bc[*pc + 33], bc[*pc + 34]]);
    if second_pos_upvalue_slot == upvalue_slot && second_offset == first_offset {
        *pc += 36;
        Ok(Some(ParsedOp::CapturedUpvalueAffineCharCodeStrictEq {
            pos_upvalue_slot: upvalue_slot,
            end_upvalue_slot,
            callee_upvalue_slot,
            offset: first_offset,
            eq_const,
            resume_pc: *pc as u32,
        }))
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: affine charCode predicate shape has mismatched pos/offset first={upvalue_slot}+{first_offset} second={second_pos_upvalue_slot}+{second_offset}"
        ))
    }
}

pub(super) fn parse_captured_comment_directive_helper(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::LoadUpvalue)
        || *pc + 30 >= bc.len()
        || !matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::Dup)
        )
        || !matches!(
            bc.get(*pc + 7).and_then(|b| op_from_byte(*b)),
            Some(Op::GetProp)
        )
        || !matches!(
            bc.get(*pc + 10).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 13).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 16).and_then(|b| op_from_byte(*b)),
            Some(Op::CallMethod)
        )
        || bc.get(*pc + 17).copied() != Some(2)
        || !matches!(
            bc.get(*pc + 18).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 21).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 24).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 25).copied() != Some(4)
        || !matches!(
            bc.get(*pc + 26).and_then(|b| op_from_byte(*b)),
            Some(Op::Dup)
        )
        || !matches!(
            bc.get(*pc + 27).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreUpvalue)
        )
        || !matches!(
            bc.get(*pc + 30).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
    {
        return Ok(None);
    }

    let directives_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    let text_upvalue_slot = u16::from_le_bytes([bc[*pc + 4], bc[*pc + 5]]);
    let slice_prop_idx = u16::from_le_bytes([bc[*pc + 8], bc[*pc + 9]]);
    let token_start_upvalue_slot = u16::from_le_bytes([bc[*pc + 11], bc[*pc + 12]]);
    let pos_upvalue_slot = u16::from_le_bytes([bc[*pc + 14], bc[*pc + 15]]);
    let regex_upvalue_slot = u16::from_le_bytes([bc[*pc + 19], bc[*pc + 20]]);
    let second_token_start_upvalue_slot = u16::from_le_bytes([bc[*pc + 22], bc[*pc + 23]]);
    let target_upvalue_slot = u16::from_le_bytes([bc[*pc + 28], bc[*pc + 29]]);
    if token_start_upvalue_slot == second_token_start_upvalue_slot
        && target_upvalue_slot == directives_upvalue_slot
    {
        *pc += 31;
        Ok(Some(ParsedOp::CapturedCommentDirectiveHelper {
            callee_upvalue_slot: upvalue_slot,
            target_upvalue_slot,
            directives_upvalue_slot,
            text_upvalue_slot,
            token_start_upvalue_slot,
            pos_upvalue_slot,
            regex_upvalue_slot,
            slice_prop_idx,
            resume_pc: *pc as u32,
        }))
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: comment-directive helper shape has mismatched tokenStart/target first_token_start={token_start_upvalue_slot} second_token_start={second_token_start_upvalue_slot} directives={directives_upvalue_slot} target={target_upvalue_slot}"
        ))
    }
}

pub(super) fn parse_captured_upvalue_affine_helper_predicate(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::LoadUpvalue)
        || *pc + 15 >= bc.len()
        || !matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 11).and_then(|b| op_from_byte(*b)),
            Some(Op::Add)
        )
        || !matches!(
            bc.get(*pc + 12).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 13).copied() != Some(1)
        || !matches!(
            bc.get(*pc + 14).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 15).copied() != Some(1)
    {
        return None;
    }

    let inner_callee_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    let pos_upvalue_slot = u16::from_le_bytes([bc[*pc + 4], bc[*pc + 5]]);
    let offset = i32::from_le_bytes([bc[*pc + 7], bc[*pc + 8], bc[*pc + 9], bc[*pc + 10]]);
    *pc += 16;
    Some(ParsedOp::CapturedUpvalueAffineHelperPredicate {
        outer_callee_upvalue_slot: upvalue_slot,
        inner_callee_upvalue_slot,
        pos_upvalue_slot,
        offset,
        resume_pc: *pc as u32,
    })
}

pub(super) fn parse_captured_upvalue_affine_helper_const_compare(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::LoadUpvalue)
        || !matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
        || !matches!(
            bc.get(*pc + 8).and_then(|b| op_from_byte(*b)),
            Some(Op::Add)
        )
        || !matches!(
            bc.get(*pc + 9).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 10).copied() != Some(1)
        || !matches!(
            bc.get(*pc + 11).and_then(|b| op_from_byte(*b)),
            Some(Op::PushI32)
        )
    {
        return None;
    }

    let pos_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    let offset = i32::from_le_bytes([bc[*pc + 4], bc[*pc + 5], bc[*pc + 6], bc[*pc + 7]]);
    let const_i32 = i32::from_le_bytes([bc[*pc + 12], bc[*pc + 13], bc[*pc + 14], bc[*pc + 15]]);
    if matches!(
        bc.get(*pc + 16).and_then(|b| op_from_byte(*b)),
        Some(Op::StrictEq)
    ) {
        *pc += 17;
        Some(ParsedOp::CapturedUpvalueAffineHelperConstStrictEq {
            callee_upvalue_slot: upvalue_slot,
            pos_upvalue_slot,
            offset,
            eq_const: const_i32,
            resume_pc: *pc as u32,
        })
    } else if matches!(
        bc.get(*pc + 16).and_then(|b| op_from_byte(*b)),
        Some(Op::StrictNe)
    ) {
        *pc += 17;
        Some(ParsedOp::CapturedUpvalueAffineHelperConstStrictNe {
            callee_upvalue_slot: upvalue_slot,
            pos_upvalue_slot,
            offset,
            ne_const: const_i32,
            resume_pc: *pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_captured_upvalue_affine_helper_zero_offset_predicate(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if !matches!(next_op, Op::LoadUpvalue)
        || *pc + 9 >= bc.len()
        || !matches!(
            bc.get(*pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 7).copied() != Some(1)
        || !matches!(
            bc.get(*pc + 8).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 9).copied() != Some(1)
    {
        return None;
    }

    let inner_callee_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    let pos_upvalue_slot = u16::from_le_bytes([bc[*pc + 4], bc[*pc + 5]]);
    *pc += 10;
    Some(ParsedOp::CapturedUpvalueAffineHelperPredicate {
        outer_callee_upvalue_slot: upvalue_slot,
        inner_callee_upvalue_slot,
        pos_upvalue_slot,
        offset: 0,
        resume_pc: *pc as u32,
    })
}

pub(super) fn parse_captured_upvalue_range_helper_predicate(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::LoadUpvalue)
        || !matches!(bc.get(*pc + 3).and_then(|b| op_from_byte(*b)), Some(Op::Lt))
        || !matches!(
            bc.get(*pc + 4).and_then(|b| op_from_byte(*b)),
            Some(Op::JumpIfFalseKeep)
        )
        || !matches!(
            bc.get(*pc + 9).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
        || !matches!(
            bc.get(*pc + 10).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 13).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 16).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        || !matches!(
            bc.get(*pc + 19).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 20).copied() != Some(1)
        || !matches!(
            bc.get(*pc + 21).and_then(|b| op_from_byte(*b)),
            Some(Op::Call)
        )
        || bc.get(*pc + 22).copied() != Some(1)
    {
        return Ok(None);
    }

    let end_upvalue_slot = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    let outer_callee_upvalue_slot = u16::from_le_bytes([bc[*pc + 11], bc[*pc + 12]]);
    let inner_callee_upvalue_slot = u16::from_le_bytes([bc[*pc + 14], bc[*pc + 15]]);
    let inner_arg_upvalue_slot = u16::from_le_bytes([bc[*pc + 17], bc[*pc + 18]]);
    if inner_arg_upvalue_slot == upvalue_slot {
        *pc += 23;
        Ok(Some(ParsedOp::CapturedUpvalueRangeHelperPredicate {
            pos_upvalue_slot: upvalue_slot,
            end_upvalue_slot,
            outer_callee_upvalue_slot,
            inner_callee_upvalue_slot,
            resume_pc: *pc as u32,
        }))
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: range-helper predicate shape has mismatched inner argument pos={upvalue_slot} inner_arg={inner_arg_upvalue_slot}"
        ))
    }
}

pub(super) fn parse_captured_upvalue_post_inc_store_dead(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::ToNumeric)
        || !matches!(
            bc.get(*pc + 1).and_then(|b| op_from_byte(*b)),
            Some(Op::Dup)
        )
        || !matches!(
            bc.get(*pc + 2).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreLocal)
        )
        || !matches!(
            bc.get(*pc + 5).and_then(|b| op_from_byte(*b)),
            Some(Op::Inc)
        )
        || !matches!(
            bc.get(*pc + 6).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreLocal)
        )
        || !matches!(
            bc.get(*pc + 9).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadLocal)
        )
        || !matches!(
            bc.get(*pc + 12).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreUpvalue | Op::StoreUpvalueRaw)
        )
        || !matches!(
            bc.get(*pc + 15).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadLocal)
        )
        || *pc + 18 >= bc.len()
        || !matches!(
            bc.get(*pc + 18).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
    {
        return Ok(None);
    }

    let old_slot = u16::from_le_bytes([bc[*pc + 3], bc[*pc + 4]]);
    let new_store_slot = u16::from_le_bytes([bc[*pc + 7], bc[*pc + 8]]);
    let new_load_slot = u16::from_le_bytes([bc[*pc + 10], bc[*pc + 11]]);
    let target_upvalue_slot = u16::from_le_bytes([bc[*pc + 13], bc[*pc + 14]]);
    let old_load_slot = u16::from_le_bytes([bc[*pc + 16], bc[*pc + 17]]);
    if new_store_slot == new_load_slot
        && old_slot == old_load_slot
        && target_upvalue_slot == upvalue_slot
    {
        *pc += 19;
        Ok(Some(ParsedOp::CapturedUpvaluePostIncStoreDead {
            upvalue_slot,
            resume_pc: *pc as u32,
        }))
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: post-inc captured update shape has mismatched slots old={old_slot}/{old_load_slot} new={new_store_slot}/{new_load_slot} target_upvalue={target_upvalue_slot} source_upvalue={upvalue_slot}"
        ))
    }
}

pub(super) fn parse_captured_upvalue_copy_dead(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: &mut usize,
) -> Option<ParsedOp> {
    if matches!(next_op, Op::Dup)
        && matches!(
            bc.get(*pc + 1).and_then(|b| op_from_byte(*b)),
            Some(Op::StoreUpvalue)
        )
        && matches!(
            bc.get(*pc + 4).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
    {
        let target_upvalue_slot = u16::from_le_bytes([bc[*pc + 2], bc[*pc + 3]]);
        *pc += 5;
        Some(ParsedOp::CapturedUpvalueCopyDead {
            source_upvalue_slot: upvalue_slot,
            target_upvalue_slot,
            resume_pc: *pc as u32,
        })
    } else {
        None
    }
}

pub(super) fn parse_local_captured_upvalue_lt(
    next_op: Op,
    upvalue_slot: u16,
    out: &mut Vec<(usize, ParsedOp)>,
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::Lt) {
        return Ok(None);
    }

    let Some((_, ParsedOp::LoadLocal(lhs_local_slot))) = out.last().copied() else {
        return Err(format!(
            "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by Lt requires preceding LoadLocal lhs"
        ));
    };
    out.pop();
    *pc += 1;
    Ok(Some(ParsedOp::LocalCapturedUpvalueLt {
        lhs_local_slot,
        rhs_upvalue_slot: upvalue_slot,
        resume_pc: *pc as u32,
    }))
}

pub(super) fn parse_local_captured_upvalue_scaled_lt(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    out: &mut Vec<(usize, ParsedOp)>,
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::Mul)
        || !matches!(bc.get(*pc + 1).and_then(|b| op_from_byte(*b)), Some(Op::Lt))
    {
        return Ok(None);
    }

    let Some((_, ParsedOp::PushI32(scale))) = out.last().copied() else {
        return Err(format!(
            "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by Mul/Lt requires preceding PushI32 scale"
        ));
    };
    let Some((_, ParsedOp::LoadLocal(lhs_local_slot))) =
        out.get(out.len().saturating_sub(2)).copied()
    else {
        return Err(format!(
            "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by Mul/Lt requires preceding LoadLocal lhs"
        ));
    };
    out.pop();
    out.pop();
    *pc += 2;
    Ok(Some(ParsedOp::LocalCapturedUpvalueScaledLt {
        lhs_local_slot,
        rhs_upvalue_slot: upvalue_slot,
        scale,
        resume_pc: *pc as u32,
    }))
}

pub(super) fn consume_stable_callee_preload_jump(
    next_op: Op,
    upvalue_slot: u16,
    stable_callee_preload_slots: &HashSet<u16>,
    bc: &[u8],
    out: &mut Vec<(usize, ParsedOp)>,
    pc: &mut usize,
    op_pc: usize,
) -> Result<bool, String> {
    if !matches!(next_op, Op::Jump) || *pc + 4 >= bc.len() {
        return Ok(false);
    }

    let disp = i32::from_le_bytes([bc[*pc + 1], bc[*pc + 2], bc[*pc + 3], bc[*pc + 4]]);
    let target = ((*pc + 5) as i32 + disp) as usize;
    if target >= 9
        && matches!(
            bc.get(target - 9).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadUpvalue)
        )
        && matches!(
            bc.get(target - 6).and_then(|b| op_from_byte(*b)),
            Some(Op::InitLocal | Op::StoreLocal)
        )
        && matches!(
            bc.get(target - 3).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadLocal)
        )
    {
        let materialized_slot = u16::from_le_bytes([bc[target - 5], bc[target - 4]]);
        let reloaded_slot = u16::from_le_bytes([bc[target - 2], bc[target - 1]]);
        if materialized_slot == reloaded_slot
            && stable_callee_preload_slots.contains(&materialized_slot)
        {
            *pc += 5;
            out.push((
                op_pc,
                ParsedOp::StableCalleePreload {
                    upvalue_slot,
                    local_slot: materialized_slot,
                },
            ));
            out.push((op_pc + 3, ParsedOp::Jump(target - 3)));
            return Ok(true);
        }
    }

    Err(format!(
        "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by Jump is unsupported in JIT alphabet outside stable preload"
    ))
}

pub(super) fn consume_stable_object_upvalue_dup_receiver_preload(
    next_op: Op,
    upvalue_slot: u16,
    out: &mut Vec<(usize, ParsedOp)>,
    op_pc: usize,
) -> Result<bool, String> {
    if !matches!(next_op, Op::Dup) {
        return Ok(false);
    }

    if let Some(spec) = entry_stable_object_upvalue_preload_spec(upvalue_slot) {
        out.push((op_pc, ParsedOp::LoadLocal(spec.local_slot)));
        return Ok(true);
    }

    Err(format!(
        "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by Dup requires stable object-upvalue duplicate receiver preload next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-OBJECT-UPVALUE-DUP-RECEIVER-PRELOAD-2026-09-14"
    ))
}

pub(super) fn refuse_loadupvalue_local_route_away(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    pc: usize,
    op_pc: usize,
    call3_property_arg_materialization_shape: bool,
) -> Result<bool, String> {
    if matches!(next_op, Op::LoadLocal)
        && matches!(
            bc.get(pc + 3).and_then(|b| op_from_byte(*b)),
            Some(Op::GetIndex)
        )
    {
        let key_local_slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
        return Err(format!(
            "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by LoadLocal {key_local_slot} and GetIndex requires upvalue/local stack-prefix deopt publication next=P-LEJIT-V8-WEBTOOLING-ACORN-UPVALUE-LOCAL-GETINDEX-STACK-PREFIX-DEOPT-PUBLICATION-2026-09-14"
        ));
    }

    if matches!(next_op, Op::LoadLocal) && call3_property_arg_materialization_shape {
        return Err(format!(
            "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by three property args and Call 3 requires upvalue-callee property-arg materialization next=P-LEJIT-V8-WEBTOOLING-ACORN-SIDEEFFECT-CALLDIRECT-ARITY3-UPVALUE-CALLEE-PROPERTY-ARG-MATERIALIZATION-2026-09-14"
        ));
    }

    Ok(false)
}

pub(super) fn consume_stable_object_upvalue_getprop_preload(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    out: &mut Vec<(usize, ParsedOp)>,
    pc: &mut usize,
    op_pc: usize,
) -> Result<bool, String> {
    if !matches!(next_op, Op::GetProp) || *pc + 2 >= bc.len() {
        return Ok(false);
    }

    let prop_idx = u16::from_le_bytes([bc[*pc + 1], bc[*pc + 2]]);
    if let Some(spec) = entry_stable_object_upvalue_preload_spec(upvalue_slot) {
        *pc += 3;
        out.push((op_pc, ParsedOp::LoadLocal(spec.local_slot)));
        out.push((op_pc + 3, ParsedOp::GetPropOnObject(prop_idx)));
        return Ok(true);
    }

    Err(format!(
        "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by GetProp {prop_idx} requires stable object-upvalue property preload map next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-OBJECT-UPVALUE-GETPROP-PRELOAD-2026-09-14"
    ))
}

pub(super) fn consume_stable_object_upvalue_index_receiver_preload(
    next_op: Op,
    upvalue_slot: u16,
    out: &mut Vec<(usize, ParsedOp)>,
    op_pc: usize,
) -> Result<bool, String> {
    if !matches!(next_op, Op::LoadLocal) {
        return Ok(false);
    }

    if let Some(spec) = entry_stable_object_upvalue_preload_spec(upvalue_slot) {
        out.push((op_pc, ParsedOp::LoadLocal(spec.local_slot)));
        return Ok(true);
    }

    Ok(false)
}

pub(super) fn consume_stable_object_upvalue_length_preload(
    next_op: Op,
    upvalue_slot: u16,
    bc: &[u8],
    out: &mut Vec<(usize, ParsedOp)>,
    pc: &mut usize,
    op_pc: usize,
) -> Result<bool, String> {
    if !matches!(next_op, Op::GetArrayLengthDirect) || *pc + 2 >= bc.len() {
        return Ok(false);
    }

    if let Some(spec) = entry_stable_object_upvalue_preload_spec(upvalue_slot) {
        *pc += 3;
        out.push((op_pc, ParsedOp::LoadLocal(spec.local_slot)));
        out.push((
            op_pc + 3,
            ParsedOp::IcPropertyGet(crate::ic_table::lookup_by_key("length").ok_or_else(|| {
                "stable object-upvalue length preload requires length IC entry".to_string()
            })?),
        ));
        return Ok(true);
    }

    Ok(false)
}

pub(super) fn parse_stable_string_upvalue_read_or_refuse(
    next_op: Op,
    upvalue_slot: u16,
    stable_string_upvalue_preload_slots: &HashSet<u16>,
    bc: &[u8],
    op_pc: usize,
) -> Result<ParsedOp, String> {
    if stable_string_upvalue_preload_slots.contains(&upvalue_slot) {
        return Ok(ParsedOp::StableStringUpvalueRead { upvalue_slot });
    }

    let trace_window = if env_flag_truthy("CRUFT_OSR_TRACE") {
        let mut cursor = op_pc;
        let mut parts = Vec::new();
        for _ in 0..14 {
            if cursor >= bc.len() {
                break;
            }
            let Some(op) = op_from_byte(bc[cursor]) else {
                parts.push(format!("{cursor}:<unknown 0x{:02x}>", bc[cursor]));
                break;
            };
            let operand = match op.operand_size() {
                1 if cursor + 1 < bc.len() => format!(" {}", bc[cursor + 1]),
                2 if cursor + 2 < bc.len() => {
                    format!(" {}", u16::from_le_bytes([bc[cursor + 1], bc[cursor + 2]]))
                }
                4 if cursor + 4 < bc.len() => format!(
                    " {}",
                    i32::from_le_bytes([
                        bc[cursor + 1],
                        bc[cursor + 2],
                        bc[cursor + 3],
                        bc[cursor + 4],
                    ])
                ),
                _ => String::new(),
            };
            parts.push(format!("{cursor}:{op:?}{operand}"));
            cursor += 1;
            cursor += op.operand_size();
        }
        format!(" window=[{}]", parts.join(";"))
    } else {
        String::new()
    };
    Err(format!(
        "LoadUpvalue at pc={op_pc}: upvalue_slot={upvalue_slot} followed by {next_op:?} is unsupported in JIT alphabet outside stable preload{trace_window}"
    ))
}

pub(super) fn parse_loadupvalue_store_stable_preload(
    next_op: Op,
    upvalue_slot: u16,
    stable_callee_preload_slots: &HashSet<u16>,
    stable_host_global_preload_slots: &HashMap<u16, crate::ic_table::HostGlobalObjectKind>,
    stable_host_object_preload_slots: &HashMap<u16, crate::ic_table::HostNativeObjectKind>,
    stable_object_upvalue_preload_slots: &HashSet<u16>,
    stable_numeric_upvalue_preload_slots: &HashSet<u16>,
    stable_string_upvalue_preload_slots: &HashSet<u16>,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(next_op, Op::InitLocal | Op::StoreLocal) {
        return Ok(None);
    }

    let store_pc = *pc;
    *pc += 1;
    if *pc + 1 >= bc.len() {
        return Err(format!(
            "LoadUpvalue at pc={op_pc}: truncated following {next_op:?}"
        ));
    }
    let local_slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    if let Some(object_kind) = stable_host_global_preload_slots.get(&local_slot) {
        Ok(Some(ParsedOp::StableHostGlobalObjectPreload {
            upvalue_slot,
            local_slot,
            object_kind: *object_kind,
        }))
    } else if let Some(object_kind) = stable_host_object_preload_slots.get(&local_slot) {
        Ok(Some(ParsedOp::StableHostObjectPreload {
            upvalue_slot,
            local_slot,
            object_kind: *object_kind,
        }))
    } else if stable_object_upvalue_preload_slots.contains(&local_slot) {
        Ok(Some(ParsedOp::StableObjectUpvaluePreload {
            upvalue_slot,
            local_slot,
        }))
    } else if stable_callee_preload_slots.contains(&local_slot) {
        Ok(Some(ParsedOp::StableCalleePreload {
            upvalue_slot,
            local_slot,
        }))
    } else if stable_numeric_upvalue_preload_slots.contains(&local_slot) {
        Ok(Some(ParsedOp::StableNumericUpvaluePreload {
            upvalue_slot,
            local_slot,
        }))
    } else if stable_string_upvalue_preload_slots.contains(&local_slot) {
        Ok(Some(ParsedOp::StableStringUpvaluePreload {
            upvalue_slot,
            local_slot,
        }))
    } else {
        Err(format!(
            "LoadUpvalue at pc={op_pc}: {next_op:?} local slot {local_slot} at pc={store_pc} has no stable direct-callee fact, stable host-object fact, stable object-upvalue fact, stable numeric-upvalue fact, or stable string-upvalue fact"
        ))
    }
}

pub(super) fn local_is_entry_this_alias(locals: &[LocalDescriptor], slot: u16) -> bool {
    if !entry_this_object_payload_policy_enabled() {
        return false;
    }
    let Some(local) = locals.get(slot as usize) else {
        return false;
    };
    let name = local.name.as_str();
    name == "this"
        || name == "_this"
        || name
            .strip_prefix("this$")
            .is_some_and(|suffix| suffix.chars().all(|ch| ch.is_ascii_digit()))
}

pub(super) fn entry_this_const_branch_setprop_receiver_admitted(out: &[(usize, ParsedOp)]) -> bool {
    if !entry_this_object_payload_policy_enabled() || out.len() < 8 {
        return false;
    }

    let tail = &out[out.len() - 8..];
    matches!(
        tail,
        [
            (_, ParsedOp::PushThis),
            (_, ParsedOp::GetPropOnObject(_)),
            (_, ParsedOp::PushI32(_)),
            (_, ParsedOp::StrictEq | ParsedOp::Eq),
            (_, ParsedOp::JumpIfFalse(_)),
            (_, ParsedOp::PushI32(_)),
            (_, ParsedOp::Jump(_)),
            (_, ParsedOp::PushI32(_)),
        ]
    ) && out
        .get(out.len().saturating_sub(9))
        .is_some_and(|(_, op)| matches!(op, ParsedOp::PushThis))
}

pub(super) fn bytecode_result_initializes_object_receiver(bc: &[u8], pc: usize) -> bool {
    let Some(init_op @ (Op::StoreLocal | Op::InitLocal)) =
        bc.get(pc).and_then(|b| op_from_byte(*b))
    else {
        return false;
    };
    if pc + 2 >= bc.len() {
        return false;
    }
    let stored_slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
    let mut cursor = pc + 1 + init_op.operand_size();
    while cursor < bc.len() {
        let Some(op) = bc.get(cursor).and_then(|b| op_from_byte(*b)) else {
            cursor += 1;
            continue;
        };
        match op {
            Op::StoreLocal | Op::InitLocal if cursor + 2 < bc.len() => {
                let write_slot = u16::from_le_bytes([bc[cursor + 1], bc[cursor + 2]]);
                if write_slot == stored_slot {
                    return false;
                }
            }
            Op::LoadLocal if cursor + 2 < bc.len() => {
                let load_slot = u16::from_le_bytes([bc[cursor + 1], bc[cursor + 2]]);
                if load_slot == stored_slot {
                    let next = cursor + 1 + op.operand_size();
                    if matches!(
                        bc.get(next).and_then(|b| op_from_byte(*b)),
                        Some(Op::GetProp | Op::GetIndex | Op::SetProp | Op::SetIndex)
                    ) {
                        return true;
                    }
                }
            }
            Op::Return | Op::ReturnUndef => return false,
            _ => {}
        }
        cursor += 1 + op.operand_size();
    }
    false
}

pub(super) fn parsed_result_feeds_string_concat<T>(_out: &[T], bc: &[u8], pc: usize) -> bool {
    matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Add))
}

pub(super) fn entry_this_string_property_name_known(key: &str) -> bool {
    matches!(key, "input" | "text")
}

pub(super) fn next_property_read_consumes_string_input(
    bc: &[u8],
    constants: &ConstantsPool,
    pc: usize,
    allow_stored_local_consumer: bool,
) -> bool {
    let limit = bc
        .len()
        .min(pc.saturating_add(if allow_stored_local_consumer { 24 } else { 6 }));
    let mut cursor = pc;
    let mut stored_candidate_slot = None;
    while cursor < limit {
        let Some(op) = bc.get(cursor).and_then(|b| op_from_byte(*b)) else {
            cursor += 1;
            continue;
        };
        if matches!(op, Op::Dup | Op::Pop) {
            cursor += 1;
            continue;
        }
        if matches!(op, Op::GetArrayLengthDirect) {
            return true;
        }
        if allow_stored_local_consumer
            && matches!(op, Op::StoreLocal | Op::InitLocal)
            && cursor + 2 < bc.len()
        {
            stored_candidate_slot = Some(u16::from_le_bytes([bc[cursor + 1], bc[cursor + 2]]));
            cursor += 1 + op.operand_size();
            continue;
        }
        if allow_stored_local_consumer && matches!(op, Op::LoadLocal) && cursor + 2 < bc.len() {
            let load_slot = u16::from_le_bytes([bc[cursor + 1], bc[cursor + 2]]);
            if stored_candidate_slot == Some(load_slot) {
                let next = cursor + 1 + op.operand_size();
                if matches!(
                    bc.get(next).and_then(|b| op_from_byte(*b)),
                    Some(Op::GetProp)
                ) && next + 2 < bc.len()
                {
                    return matches!(
                        constants.get(u16::from_le_bytes([bc[next + 1], bc[next + 2]])),
                        Some(Constant::String(s)) if matches!(
                            s.as_str(),
                            "charAt" | "charCodeAt" | "length" | "slice" | "substr"
                        )
                    );
                }
            }
            cursor += 1 + op.operand_size();
            continue;
        }
        if matches!(op, Op::GetProp) && cursor + 2 < bc.len() {
            return matches!(
                constants.get(u16::from_le_bytes([bc[cursor + 1], bc[cursor + 2]])),
                Some(Constant::String(s)) if matches!(
                    s.as_str(),
                    "charAt" | "charCodeAt" | "length" | "slice" | "substr"
                )
            );
        }
        cursor += 1;
    }
    false
}

pub(super) fn script_global_var_slot(
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
    idx: u16,
) -> Option<u16> {
    let name = match constants.get(idx)? {
        Constant::String(s) => s,
        _ => return None,
    };
    locals.iter().enumerate().find_map(|(slot, desc)| {
        if desc.script_global_var && desc.depth == 0 && desc.name == *name {
            u16::try_from(slot).ok()
        } else {
            None
        }
    })
}

pub(super) fn is_script_var_global_bind_helper(constants: &ConstantsPool, idx: u16) -> bool {
    matches!(
        constants.get(idx),
        Some(Constant::String(s)) if s == "__script_var_global_bind"
    )
}

pub(super) fn consume_for_in_receiver_object_identity_helper(
    bc: &[u8],
    pc: &mut usize,
    constants: &ConstantsPool,
    idx: u16,
) -> Option<u16> {
    if !matches!(constants.get(idx), Some(Constant::String(s)) if s == "__for_in_receiver") {
        return None;
    }
    let start = *pc;
    if !matches!(
        bc.get(*pc).and_then(|b| op_from_byte(*b)),
        Some(Op::LoadLocal)
    ) {
        return None;
    }
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return None;
    }
    let slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    if !matches!(bc.get(*pc).and_then(|b| op_from_byte(*b)), Some(Op::Call)) {
        *pc = start;
        return None;
    }
    *pc += 1;
    if *pc >= bc.len() {
        *pc = start;
        return None;
    }
    let argc = bc[*pc];
    *pc += 1;
    if argc == 1 {
        Some(slot)
    } else {
        *pc = start;
        None
    }
}

pub(super) fn consume_for_in_keys_object_helper(
    bc: &[u8],
    pc: &mut usize,
    constants: &ConstantsPool,
    idx: u16,
) -> Option<u16> {
    if !matches!(constants.get(idx), Some(Constant::String(s)) if s == "__for_in_keys") {
        return None;
    }
    let start = *pc;
    if !matches!(
        bc.get(*pc).and_then(|b| op_from_byte(*b)),
        Some(Op::LoadLocal)
    ) {
        return None;
    }
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return None;
    }
    let slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    if !matches!(bc.get(*pc).and_then(|b| op_from_byte(*b)), Some(Op::Call)) {
        *pc = start;
        return None;
    }
    *pc += 1;
    if *pc >= bc.len() {
        *pc = start;
        return None;
    }
    let argc = bc[*pc];
    *pc += 1;
    if argc == 1 {
        Some(slot)
    } else {
        *pc = start;
        None
    }
}

pub(super) fn consume_script_var_global_bind_mirror_nop(
    bc: &[u8],
    pc: &mut usize,
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
) -> bool {
    let start = *pc;
    let Some(Op::PushConst) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        return false;
    };
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return false;
    }
    let name_idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;

    let Some(Op::LoadLocal) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return false;
    }
    let slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;

    let Some(Op::PushTrue | Op::PushFalse) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Op::Call) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;
    if bc.get(*pc).copied() != Some(3) {
        *pc = start;
        return false;
    }
    *pc += 1;

    let Some(Op::Pop) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    if script_global_var_slot(constants, locals, name_idx) == Some(slot) {
        true
    } else {
        *pc = start;
        false
    }
}

pub(super) fn consume_script_var_global_bind_pure_local_decl_nop(
    bc: &[u8],
    pc: &mut usize,
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
) -> bool {
    let start = *pc;
    let Some(Op::PushConst) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        return false;
    };
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return false;
    }
    let name_idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;

    let Some(Op::PushUndef) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Op::PushFalse) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Op::PushFalse) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Op::Call) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;
    if bc.get(*pc).copied() != Some(4) {
        *pc = start;
        return false;
    }
    *pc += 1;

    let Some(Op::Pop) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Constant::String(name)) = constants.get(name_idx) else {
        *pc = start;
        return false;
    };
    if locals.iter().any(|desc| {
        desc.depth == 0 && desc.script_global_var && desc.pure_local_no_mirror && desc.name == *name
    }) {
        true
    } else {
        *pc = start;
        false
    }
}

fn pure_local_script_global_var_slot(
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
    name_idx: u16,
) -> Option<u16> {
    let name = match constants.get(name_idx)? {
        Constant::String(s) => s,
        _ => return None,
    };
    locals.iter().enumerate().find_map(|(slot, desc)| {
        if desc.depth == 0
            && desc.script_global_var
            && desc.pure_local_no_mirror
            && desc.name == *name
        {
            u16::try_from(slot).ok()
        } else {
            None
        }
    })
}

pub(super) fn consume_script_var_global_bind_pure_local_value_nop(
    bc: &[u8],
    pc: &mut usize,
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
) -> bool {
    let start = *pc;
    let Some(Op::PushConst) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        return false;
    };
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return false;
    }
    let name_idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;

    let Some(Op::LoadLocal) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;
    if *pc + 2 > bc.len() {
        *pc = start;
        return false;
    }
    let slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;

    let Some(Op::PushFalse) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Op::PushTrue | Op::PushFalse) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    let Some(Op::Call) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;
    if bc.get(*pc).copied() != Some(4) {
        *pc = start;
        return false;
    }
    *pc += 1;

    let Some(Op::Pop) = bc.get(*pc).and_then(|b| op_from_byte(*b)) else {
        *pc = start;
        return false;
    };
    *pc += 1;

    if pure_local_script_global_var_slot(constants, locals, name_idx) == Some(slot) {
        true
    } else {
        *pc = start;
        false
    }
}

pub(super) fn parse_load_global(
    bc: &[u8],
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
    pc: &mut usize,
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    if let Some(slot) = consume_for_in_receiver_object_identity_helper(bc, pc, constants, idx) {
        Ok(ParsedOp::LoadLocal(slot))
    } else if let Some(receiver_slot) = consume_for_in_keys_object_helper(bc, pc, constants, idx) {
        Ok(ParsedOp::ForInKeysObject { receiver_slot })
    } else if is_script_var_global_bind_helper(constants, idx)
        && (consume_script_var_global_bind_mirror_nop(bc, pc, constants, locals)
            || consume_script_var_global_bind_pure_local_decl_nop(bc, pc, constants, locals)
            || consume_script_var_global_bind_pure_local_value_nop(bc, pc, constants, locals))
    {
        Ok(ParsedOp::ResetLocalCellNop)
    } else {
        match script_global_var_slot(constants, locals, idx) {
            Some(slot) => Ok(ParsedOp::LoadLocal(slot)),
            None => {
                if matches!(constants.get(idx), Some(Constant::String(s)) if s == "globalThis") {
                    Ok(ParsedOp::GlobalThis)
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "undefined")
                {
                    Ok(ParsedOp::PushUndefined)
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "String") {
                    Ok(ParsedOp::PendingStringGlobal)
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "Number")
                    && matches!(
                        bc.get(*pc).and_then(|byte| op_from_byte(*byte)),
                        Some(Op::GetProp)
                    )
                {
                    Ok(ParsedOp::HostGlobalObject {
                        name_idx: idx,
                        object_kind: crate::ic_table::HostGlobalObjectKind::Number,
                        consumes_receiver: false,
                    })
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "Number") {
                    Ok(ParsedOp::PendingNumberGlobal)
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "Error")
                    && cold_error_throw_suffix(bc, constants, *pc)
                {
                    *pc += 6;
                    Ok(ParsedOp::ColdThrowDeopt {
                        resume_pc: op_pc as u32,
                    })
                } else if let Some(object_kind) =
                    constants.get(idx).and_then(|constant| match constant {
                        Constant::String(s) => {
                            crate::ic_table::lookup_host_global_object(s.as_str())
                        }
                        _ => None,
                    })
                {
                    Ok(ParsedOp::HostGlobalObject {
                        name_idx: idx,
                        object_kind,
                        consumes_receiver: false,
                    })
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "setImmediate")
                    && immediate_deferred_callback_suffix(bc, *pc)
                {
                    Err(format!(
                        "LoadGlobal at pc={op_pc}: setImmediate deferred callback suffix requires entry closure/cell materialization ABI before host-global callable lowering handoff=pre-suffix resume_pc={op_pc} operand_stack=empty prior_side_effects=committed_state_write next_receiver=P-LEJIT-ENTRY-CLOSURE-CELL-FRAME-SNAPSHOT-CONTRACT"
                    ))
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "__destr_iter_open")
                {
                    if env_flag_enabled_by_default("CRUFT_LEJIT_DESTR_ITER_HELPER_ADMISSION")
                        || env_flag_truthy("CRUFT_LEJIT_DESTR_ITER_HELPER_ADMISSION_PROBE")
                    {
                        if let Some((src_slot, iter_slot)) =
                            destructuring_iter_open_helper_topology(bc, *pc, locals)
                        {
                            *pc += 8;
                            return Ok(ParsedOp::DestructuringIterOpenObj {
                                source_slot: src_slot,
                                iter_slot,
                            });
                        }
                        return Err(format!(
                            "LoadGlobal at pc={op_pc}: __destr_iter_open helper admission probe found no destructuring iterator topology first_missing=tier-a-mouth-gate next_receiver=P-LEJIT-NEUTRAL-KNUCLEOTIDE-DESTRUCTURING-ITERATOR-STEP-BOUNDARY-2026-10-02"
                        ));
                    }
                    Err(format!(
                        "LoadGlobal at pc={op_pc}: __destr_iter_open destructuring iterator helper is not a script-global alias; route to P-LEJIT-NEUTRAL-KNUCLEOTIDE-DESTRUCTURING-ITERATOR-STEP-BOUNDARY-2026-10-01 before admitting helper-global lowering"
                    ))
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "__createRegExp")
                {
                    if let Some((pattern_idx, flags_idx)) =
                        regexp_literal_create_helper_topology(bc, *pc, constants)
                    {

                        *pc += 8;
                        Ok(ParsedOp::RegexpLiteralCreate {
                            pattern_idx,
                            flags_idx,
                        })
                    } else {
                        Err(format!(
                            "LoadGlobal at pc={op_pc}: __createRegExp lacks the exact two-string-constant literal envelope; preserve dynamic global semantics by refusing LeJIT admission"
                        ))
                    }
                } else if matches!(constants.get(idx), Some(Constant::String(s)) if s == "__destr_iter_close")
                {
                    if env_flag_enabled_by_default("CRUFT_LEJIT_DESTR_ITER_HELPER_ADMISSION")
                        || env_flag_truthy("CRUFT_LEJIT_DESTR_ITER_HELPER_ADMISSION_PROBE")
                    {
                        if let Some(iter_slot) =
                            destructuring_iter_close_helper_topology(bc, *pc, locals)
                        {
                            *pc += 6;
                            return Ok(ParsedOp::DestructuringIterClose { iter_slot });
                        }
                        return Err(format!(
                            "LoadGlobal at pc={op_pc}: __destr_iter_close helper admission probe found no destructuring close topology first_missing=tier-a-mouth-gate next_receiver=P-LEJIT-NEUTRAL-KNUCLEOTIDE-DESTRUCTURING-ITERATOR-CLOSE-HELPER-CALL-ABI-2026-10-02"
                        ));
                    }
                    Err(format!(
                        "LoadGlobal at pc={op_pc}: __destr_iter_close destructuring iterator helper is not a script-global alias; route to P-LEJIT-NEUTRAL-KNUCLEOTIDE-DESTRUCTURING-ITERATOR-CLOSE-HELPER-CALL-ABI-2026-10-02 before admitting helper-global lowering"
                    ))
                } else {
                    Err(format!(
                        "LoadGlobal at pc={op_pc}: {} not a script-global var alias (aliases: {})",
                        describe_constant_name(constants, idx),
                        describe_script_global_var_aliases(locals)
                    ))
                }
            }
        }
    }
}

pub(super) fn parse_push_constant_like(
    opcode: Op,
    constants: &ConstantsPool,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    match opcode {
        Op::PushConst => match constants.get(idx) {
            Some(Constant::Number(n)) => Ok(ParsedOp::PushConst(*n)),
            Some(Constant::String(s)) if string_literal_probe_enabled() => {
                Ok(ParsedOp::PushStringConst {
                    ptr: s.as_ptr() as i64,
                    len: s.len() as i64,
                })
            }
            Some(other) => Err(format!(
                "PushConst at pc={op_pc}: non-Number constant unsupported in JIT alphabet ({})",
                describe_constant_value(other)
            )),
            None => Err(format!(
                "PushConst at pc={op_pc}: constant idx {idx} out of bounds"
            )),
        },
        Op::PushLiteral => match constants.get_literal(idx as u32) {
            Some(Constant::Number(n)) => Ok(ParsedOp::PushConst(*n)),
            Some(Constant::String(s)) if string_literal_probe_enabled() => {
                Ok(ParsedOp::PushStringConst {
                    ptr: s.as_ptr() as i64,
                    len: s.len() as i64,
                })
            }
            Some(other) => Err(format!(
                "PushLiteral at pc={op_pc}: non-Number literal unsupported in JIT alphabet ({})",
                describe_constant_value(other)
            )),
            None => Err(format!(
                "PushLiteral at pc={op_pc}: literal idx {idx} out of bounds"
            )),
        },
        _ => unreachable!("parse_push_constant_like only accepts PushConst or PushLiteral"),
    }
}

pub(super) fn parse_getprop_key<'a>(
    constants: &'a ConstantsPool,
    idx: u16,
    op_pc: usize,
) -> Result<&'a str, String> {
    match constants.get(idx) {
        Some(Constant::String(s)) => Ok(s.as_str()),
        Some(_) => Err(format!("GetProp at pc={op_pc}: non-String key unsupported")),
        None => Err(format!(
            "GetProp at pc={op_pc}: constant idx {idx} out of bounds"
        )),
    }
}

pub(super) fn parse_string_from_char_code_getprop(
    key: &str,
    out: &mut Vec<(usize, ParsedOp)>,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    let string_from_char_code_receiver =
        if matches!(out.last(), Some((_, ParsedOp::PendingStringGlobal))) {
            out.pop();
            Some(false)
        } else if out.len() >= 2
            && matches!(out[out.len() - 2].1, ParsedOp::PendingStringGlobal)
            && matches!(out[out.len() - 1].1, ParsedOp::Dup)
        {
            out.pop();
            out.pop();
            Some(true)
        } else {
            None
        };

    let Some(has_method_receiver) = string_from_char_code_receiver else {
        return Ok(None);
    };

    if key == "fromCharCode" {
        if has_method_receiver {
            out.push((op_pc, ParsedOp::StringFromCharCodeReceiver));
        }
        Ok(Some(ParsedOp::StringFromCharCodeCallee))
    } else {
        Err(format!(
            "GetProp at pc={op_pc}: only String.fromCharCode is admitted in LeJIT string-producing concat/writeback substrate"
        ))
    }
}

pub(super) fn parse_global_this_getprop(
    key: &str,
    idx: u16,
    out: &[(usize, ParsedOp)],
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(out.last(), Some((_, ParsedOp::GlobalThis))) {
        return Ok(None);
    }

    if let Some(object_kind) = crate::ic_table::lookup_host_global_object(key) {
        Ok(Some(ParsedOp::HostGlobalObject {
            name_idx: idx,
            object_kind,
            consumes_receiver: true,
        }))
    } else {
        Err(format!(
            "GetProp at pc={op_pc}: globalThis key '{key}' has no host-global object fact"
        ))
    }
}

pub(super) fn parse_getprop_receiver_origin(
    out: &[(usize, ParsedOp)],
    stable_host_global_preload_slots: &HashMap<u16, HostGlobalObjectKind>,
) -> Option<Origin> {
    let receiver_origin = simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .and_then(|st| st.last().copied())
        .or_else(|| match out.last() {
            Some((_, ParsedOp::LoadLocal(slot))) => Some(Origin::Local(*slot)),
            Some((_, ParsedOp::PendingNumberGlobal)) => Some(Origin::HostGlobalObject(
                crate::ic_table::HostGlobalObjectKind::Number,
            )),
            _ => None,
        });

    match receiver_origin {
        Some(Origin::Local(slot)) => {
            if let Some(object_kind) = stable_host_global_preload_slots.get(&slot) {
                Some(Origin::HostGlobalObject(*object_kind))
            } else {
                host_native_object_local_origin(out, slot)
                    .map(Origin::HostNativeObject)
                    .or(Some(Origin::Local(slot)))
            }
        }
        other => other,
    }
}

pub(super) fn parse_getprop_host_object_prop(
    receiver_origin: Option<Origin>,
    idx: u16,
) -> Option<ParsedOp> {
    if let Some(Origin::HostGlobalObject(global_kind)) = receiver_origin {
        Some(ParsedOp::HostGlobalObjectProp {
            global_kind,
            prop_idx: idx,
        })
    } else if let Some(Origin::HostNativeObject(object_kind)) = receiver_origin {
        Some(ParsedOp::HostNativeObjectProp {
            object_kind,
            prop_idx: idx,
        })
    } else {
        None
    }
}

pub(super) fn parse_getprop_methodish_prop(
    key: &str,
    idx: u16,
    receiver_origin: Option<Origin>,
    out: &[(usize, ParsedOp)],
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if key == "join" && !array_join_probe_enabled() {
        Err(format!(
            "GetProp at pc={op_pc}: key '{key}' not in IC_TABLE (receiver not a direct local)"
        ))
    } else if key == "toString"
        && matches!(
            receiver_origin,
            Some(Origin::Other | Origin::DirectCallResult { .. })
        )
    {
        Ok(Some(ParsedOp::PrimitiveNumberMethod { prop_idx: idx }))
    } else if matches!(key, "charAt" | "slice" | "substr")
        && matches!(receiver_origin, Some(Origin::OwnedStringResult))
    {
        Ok(Some(ParsedOp::OwnedStringMethod { prop_idx: idx }))
    } else if matches!(key, "charAt" | "slice" | "substr")
        && matches!(out.last(), Some((_, ParsedOp::GetPropStringOnObject(_))))
    {
        Ok(Some(ParsedOp::OwnedStringMethod { prop_idx: idx }))
    } else if matches!(receiver_origin, Some(Origin::IndexedObjectCallee { .. })) {
        Ok(Some(ParsedOp::GetPropOnObject(idx)))
    } else {
        Ok(None)
    }
}

pub(super) fn parse_entry_this_string_getprop(
    key: &str,
    idx: u16,
    receiver_origin: Option<Origin>,
    locals: &[LocalDescriptor],
    bc: &[u8],
    constants: &ConstantsPool,
    pc: usize,
    op_pc: usize,
) -> Option<ParsedOp> {
    let entry_this_alias_receiver = matches!(receiver_origin, Some(Origin::ThisObject))
        || matches!(
            receiver_origin,
            Some(Origin::Local(slot)) if local_is_entry_this_alias(locals, slot)
        );
    let policy = entry_this_object_payload_policy_enabled();
    let feeds_string_consumer = next_property_read_consumes_string_input(bc, constants, pc, true);
    if env_flag_truthy("CRUFT_LEJIT_ENTRY_THIS_STRING_GETPROP_PARSE_TRACE")
        && (key == "input" || feeds_string_consumer)
    {
        eprintln!(
            "[lejit-entry-this-string-getprop-parse] op_pc={op_pc} pc={pc} key={key} receiver_origin={receiver_origin:?} entry_this_alias_receiver={entry_this_alias_receiver} policy={policy} feeds_string_consumer={feeds_string_consumer}"
        );
    }

    if entry_this_alias_receiver
        && policy
        && feeds_string_consumer
        && entry_this_string_property_name_known(key)
    {
        Some(ParsedOp::GetPropStringOnObject(idx))
    } else {
        None
    }
}

pub(super) fn parse_getprop_ic_table_prop(key: &str) -> Option<ParsedOp> {
    crate::ic_table::lookup_by_key(key).map(|entry_idx| {
        match crate::ic_table::IC_TABLE[entry_idx as usize].kind {
            crate::ic_table::IcEntryKind::PropertyGet => ParsedOp::IcPropertyGet(entry_idx),
            crate::ic_table::IcEntryKind::MethodCall { .. } => ParsedOp::IcMethodResolve(entry_idx),
        }
    })
}

pub(super) fn parse_getprop_direct_local_fallback(
    key: &str,
    idx: u16,
    receiver_origin: Option<Origin>,
    locals: &[LocalDescriptor],
    bc: &[u8],
    constants: &ConstantsPool,
    pc: usize,
    op_pc: usize,
) -> Result<ParsedOp, String> {
    if matches!(receiver_origin, Some(Origin::StableSymbolIndexedObject)) && key == "_receiver" {
        Ok(ParsedOp::StableHelperObjectPropArg { prop_idx: idx })
    } else if matches!(receiver_origin, Some(Origin::ObjectProperty { .. })) && key == "write" {
        Ok(ParsedOp::StableHelperObjectPropArg { prop_idx: idx })
    } else if matches!(receiver_origin, Some(Origin::ObjectProperty { .. }))
        && key == "shift"
        && matches!(
            bc.get(pc).and_then(|b| op_from_byte(*b)),
            Some(Op::CallMethod | Op::TailCallMethod)
        )
    {
        Ok(ParsedOp::StableHelperObjectPropArg { prop_idx: idx })
    } else if matches!(
        receiver_origin,
        Some(Origin::ObjectProperty {
            receiver_slot: Some(slot),
            ..
        }) if local_is_entry_this_alias(locals, slot)
    ) && entry_this_object_payload_policy_enabled()
    {
        Ok(ParsedOp::GetPropOnObject(idx))
    } else if matches!(receiver_origin, Some(Origin::ThisObjectProperty { .. }))
        && entry_this_object_payload_policy_enabled()
    {
        Ok(ParsedOp::GetPropOnObject(idx))
    } else if matches!(receiver_origin, Some(Origin::ThisObject)) && key == "pause" {
        Ok(ParsedOp::StableHelperObjectPropArg { prop_idx: idx })
    } else if matches!(receiver_origin, Some(Origin::ThisObject))
        && matches!(
            key,
            "getInfo"
                | "getPayloadLength16"
                | "getPayloadLength64"
                | "getMask"
                | "getData"
                | "consume"
                | "haveLength"
                | "controlMessage"
                | "emit"
        )
    {
        Ok(ParsedOp::StableHelperObjectPropArg { prop_idx: idx })
    } else if (matches!(receiver_origin, Some(Origin::ThisObject))
        || matches!(
            receiver_origin,
            Some(Origin::Local(slot)) if local_is_entry_this_alias(locals, slot)
        ))
        && entry_this_object_payload_policy_enabled()
        && next_property_read_consumes_string_input(bc, constants, pc, true)
        && entry_this_string_property_name_known(key)
    {
        Ok(ParsedOp::GetPropStringOnObject(idx))
    } else if (matches!(receiver_origin, Some(Origin::ThisObject))
        || matches!(
            receiver_origin,
            Some(Origin::Local(slot)) if local_is_entry_this_alias(locals, slot)
        ))
        && entry_this_object_payload_policy_enabled()
    {
        Ok(ParsedOp::GetPropOnObject(idx))
    } else if matches!(receiver_origin, Some(Origin::ThisObject))
        && matches!(
            key,
            "_loop" | "_masked" | "_fin" | "_allowSynchronousEvents"
        )
    {
        Ok(ParsedOp::GetPropTruthyOnObject(idx))
    } else if matches!(receiver_origin, Some(Origin::ThisObject)) && key == "_binaryType" {
        Ok(ParsedOp::EntryThisStringProp(idx))
    } else if next_property_read_consumes_string_input(bc, constants, pc, false)
        && entry_this_string_property_name_known(key)
        && matches!(
            receiver_origin,
            Some(
                Origin::Local(_)
                    | Origin::FreshObjectLiteral
                    | Origin::ObjectProperty { .. }
                    | Origin::StableSymbolIndexedObject
                    | Origin::IndexedObjectCallee { .. }
            )
        )
    {
        Ok(ParsedOp::GetPropStringOnObject(idx))
    } else if matches!(
        receiver_origin,
        Some(
            Origin::Local(_)
                | Origin::FreshObjectLiteral
                | Origin::StableSymbolIndexedObject
                | Origin::IndexedObjectCallee { .. }
                | Origin::ObjectProperty { .. }
        )
    ) {
        Ok(ParsedOp::GetPropOnObject(idx))
    } else {
        Err(format!(
            "GetProp at pc={op_pc}: key '{key}' not in IC_TABLE (receiver not a direct local)"
        ))
    }
}

fn branch_carried_callmethod_origin(
    out: &[(usize, ParsedOp)],
    arity: u8,
    call_pc: usize,
) -> Option<Origin> {
    let branch_index = out
        .iter()
        .rposition(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_)))?;
    let [(_, ParsedOp::JumpIfFalse(false_target)), (_, ParsedOp::PushStringConst { .. }), (_, ParsedOp::Jump(join_target)), (false_arm_pc, ParsedOp::PushStringConst { .. })] =
        out.get(branch_index..)?
    else {
        return None;
    };
    if *false_target != *false_arm_pc || *join_target != call_pc {
        return None;
    }
    let stack = simulate_block_stack(&out[..branch_index])?;
    let method_depth = stack.len().checked_sub(usize::from(arity) + 1)?;
    Some(stack[method_depth])
}

pub(super) fn parse_callmethod_origin(
    out: &[(usize, ParsedOp)],
    arity: u8,
    call_pc: usize,
) -> Option<Origin> {
    simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .and_then(|st| {
            let method_depth = st.len().checked_sub(usize::from(arity) + 1)?;
            Some(st[method_depth])
        })
        .or_else(|| branch_carried_callmethod_origin(out, arity, call_pc))
}

pub(super) fn parse_string_from_char_code_callmethod(
    method_origin: Option<Origin>,
    arity: u8,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !matches!(method_origin, Some(Origin::StringFromCharCodeCallee)) {
        return Ok(None);
    }

    if arity == 1 {
        Ok(Some(ParsedOp::CallStringFromCharCodeMethod))
    } else {
        Err(format!(
            "CallMethod at pc={op_pc}: String.fromCharCode arity {arity} unsupported in LeJIT string-producing concat/writeback substrate"
        ))
    }
}

pub(super) fn parse_primitive_owned_string_callmethod(
    constants: &ConstantsPool,
    method_origin: Option<Origin>,
    arity: u8,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    match method_origin {
        Some(Origin::PrimitiveNumberMethod { prop_idx }) if arity == 1 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if key == "toString" {
                Ok(Some(ParsedOp::PrimitiveNumberToRadixString { prop_idx }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: primitive number method '{key}' arity {arity} reached unsupported method gate"
                ))
            }
        }
        Some(Origin::PrimitiveNumberMethod { prop_idx }) => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            Err(format!(
                "CallMethod at pc={op_pc}: primitive number method '{key}' arity {arity} reached unsupported method gate"
            ))
        }
        Some(Origin::OwnedStringMethod { prop_idx }) if arity == 2 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if matches!(key, "slice" | "substr") {
                Ok(Some(ParsedOp::HostNativeMethod2String { prop_idx }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: owned-string method '{key}' arity {arity} reached unsupported method gate"
                ))
            }
        }
        Some(Origin::OwnedStringMethod { prop_idx }) if arity == 1 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if matches!(key, "charAt" | "slice" | "substr") {
                Ok(Some(ParsedOp::HostNativeMethod1OwnedString { prop_idx }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: owned-string method '{key}' arity {arity} reached unsupported method gate"
                ))
            }
        }
        Some(Origin::OwnedStringMethod { prop_idx }) => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            Err(format!(
                "CallMethod at pc={op_pc}: owned-string method '{key}' arity {arity} reached unsupported method gate"
            ))
        }
        _ => Ok(None),
    }
}

pub(super) fn parse_host_native_object_callmethod(
    constants: &ConstantsPool,
    method_origin: Option<Origin>,
    arity: u8,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    match method_origin {
        Some(Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        }) if arity == 0 => Ok(Some(ParsedOp::HostNativeObjectMethod0 {
            object_kind,
            prop_idx,
        })),
        Some(Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        }) if object_kind == crate::ic_table::HostNativeObjectKind::Buffer && arity == 2 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if key == "set" {
                Ok(Some(ParsedOp::HostNativeMethod2Void {
                    receiver_slot: 0,
                    prop_idx,
                    object_kind,
                }))
            } else {
                match crate::ic_table::lookup_by_key(key) {
                    Some(entry_idx)
                        if matches!(
                            crate::ic_table::IC_TABLE[entry_idx as usize].kind,
                            crate::ic_table::IcEntryKind::MethodCall { arity: 2 }
                        ) =>
                    {
                        Ok(Some(ParsedOp::IcMethodCall(entry_idx)))
                    }
                    _ => Err(format!(
                        "CallMethod at pc={op_pc}: host-native object {object_kind:?} method '{key}' arity {arity} reached unsupported object-result method gate"
                    )),
                }
            }
        }
        Some(Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        }) if object_kind == crate::ic_table::HostNativeObjectKind::Map && arity == 2 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if key == "set" {
                Ok(Some(ParsedOp::HostNativeMethod2Void {
                    receiver_slot: 0,
                    prop_idx,
                    object_kind,
                }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: host-native object {object_kind:?} method '{key}' arity {arity} reached unsupported object-result method gate"
                ))
            }
        }
        Some(Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        }) if object_kind == crate::ic_table::HostNativeObjectKind::Buffer && arity == 1 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if key == "toString" {
                Ok(Some(ParsedOp::HostNativeObjectMethod1String {
                    object_kind,
                    prop_idx,
                }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: host-native object {object_kind:?} method '{key}' arity {arity} reached unsupported object-result method gate"
                ))
            }
        }
        Some(Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        }) if object_kind == crate::ic_table::HostNativeObjectKind::Map && arity == 1 => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if key == "get" {
                Ok(Some(ParsedOp::HostNativeMethod1NumRet { prop_idx }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: host-native object {object_kind:?} method '{key}' arity {arity} reached unsupported object-result method gate"
                ))
            }
        }
        Some(Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        }) => {
            let key = match constants.get(prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            Err(format!(
                "CallMethod at pc={op_pc}: host-native object {object_kind:?} method '{key}' arity {arity} reached unsupported object-result method gate"
            ))
        }
        _ => Ok(None),
    }
}

pub(super) fn parse_host_global_object_callmethod(
    constants: &ConstantsPool,
    method_origin: Option<Origin>,
    arity: u8,
    out: &[(usize, ParsedOp)],
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    let Some(Origin::HostGlobalObjectProperty {
        global_kind,
        prop_idx,
    }) = method_origin
    else {
        return Ok(None);
    };

    let key = match constants.get(prop_idx) {
        Some(Constant::String(s)) => s.as_str(),
        _ => "<non-string>",
    };
    let receiver = crate::ic_table::host_global_object_candidate_name(global_kind);
    if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Math)
        && key == "imul"
        && arity == 2
    {
        Ok(Some(ParsedOp::MathImul))
    } else if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Math)
        && key == "max"
        && arity == 2
    {
        Ok(Some(ParsedOp::MathMax))
    } else if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Math)
        && key == "abs"
        && arity == 1
    {
        Ok(Some(ParsedOp::HostNativeMethod1NumRet { prop_idx }))
    } else if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Math)
        && matches!(key, "min" | "max")
        && arity == 2
    {
        Ok(Some(ParsedOp::HostNativeMethod2TaggedNumRet { prop_idx }))
    } else if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Math)
        && matches!(key, "min" | "max")
        && arity == 3
    {
        Ok(Some(ParsedOp::HostNativeMethod3TaggedNumRet { prop_idx }))
    } else if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Array)
        && key == "isArray"
        && arity == 1
    {
        Ok(Some(ParsedOp::ArrayIsArrayStatic))
    } else if matches!(global_kind, crate::ic_table::HostGlobalObjectKind::Console)
        && key == "log"
        && arity == 4
    {
        Ok(Some(ParsedOp::CallObjectMethod4MixedVoid { prop_idx }))
    } else if let Some(candidate) =
        crate::ic_table::lookup_host_native_method_candidate(receiver, key, arity)
    {
        if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Object
        ) && arity == 1
        {
            Ok(Some(ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot: 0,
                prop_idx,
                object_kind: candidate.object_kind.ok_or_else(|| {
                    format!(
                        "CallMethod at pc={op_pc}: host-global native candidate '{receiver}.{key}' object result lacks object kind"
                    )
                })?,
            }))
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Object
        ) && arity == 2
        {
            Ok(Some(ParsedOp::HostNativeMethod2ObjRet {
                receiver_slot: 0,
                prop_idx,
                object_kind: candidate.object_kind.ok_or_else(|| {
                    format!(
                        "CallMethod at pc={op_pc}: host-global native candidate '{receiver}.{key}' object result lacks object kind"
                    )
                })?,
            }))
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Number
        ) && arity == 0
        {
            Ok(Some(ParsedOp::HostNativeMethod0NumRet { prop_idx }))
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Number
                | crate::ic_table::HostNativeResultKind::Boolean
        ) && arity == 1
        {
            let stack = simulate_block_stack(out)
                .or_else(|| simulate_current_block_stack_suffix(out))
                .unwrap_or_default();
            let arg_origin = stack.last().copied();
            if receiver == "ArrayBuffer"
                && key == "isView"
                && matches!(
                    arg_origin,
                    Some(
                        Origin::Local(_)
                            | Origin::ThisObject
                            | Origin::ObjectProperty { .. }
                            | Origin::HostNativeObject(_)
                    )
                )
            {
                Ok(Some(ParsedOp::HostNativeMethod1ObjNumRet { prop_idx }))
            } else {
                Ok(Some(ParsedOp::HostNativeMethod1NumRet { prop_idx }))
            }
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::String
        ) && arity == 1
        {
            Ok(Some(ParsedOp::HostNativeMethod1String { prop_idx }))
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::String
        ) && arity == 4
        {
            Ok(Some(ParsedOp::HostNativeMethod4String { prop_idx }))
        } else {
            Err(format!(
                "CallMethod at pc={op_pc}: host-global native candidate '{receiver}.{key}' arity {arity} result {:?} reached unsupported host-native method gate",
                candidate.result
            ))
        }
    } else {
        Err(format!(
            "CallMethod at pc={op_pc}: host-global object method '{receiver}.{key}' arity {arity} reached method-call lowering gate"
        ))
    }
}

pub(super) fn parse_entry_this_object_callmethod(
    constants: &ConstantsPool,
    method_origin: Option<Origin>,
    arity: u8,
    out: &[(usize, ParsedOp)],
    bc: &[u8],
    pc: usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    if !entry_this_object_payload_policy_enabled() {
        return Ok(None);
    }

    let Some(Origin::ThisObjectProperty { prop_idx }) = method_origin else {
        return Ok(None);
    };

    let key = match constants.get(prop_idx) {
        Some(Constant::String(s)) => s.as_str(),
        _ => "<non-string>",
    };
    if arity == 0 && matches!(key, "curContext" | "curPosition") {
        Ok(Some(ParsedOp::CallObjectMethod0ObjRet { prop_idx }))
    } else if arity == 0 && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod0Void { prop_idx }))
    } else if arity == 1 && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod1MixedVoid { prop_idx }))
    } else if arity == 2
        && matches!(key, "raise" | "raiseRecoverable")
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod2MixedVoid { prop_idx }))
    } else if arity == 1 && matches!(key, "charCodeAt" | "codePointAt") {
        Ok(Some(ParsedOp::CallObjectMethod1MixedNumRet { prop_idx }))
    } else if arity == 2 && key == "finishToken" {
        Ok(Some(ParsedOp::CallObjectMethod2MixedVoid { prop_idx }))
    } else if arity == 1 {
        Ok(Some(ParsedOp::CallObjectMethod1MixedObjRet { prop_idx }))
    } else if arity == 2 && !matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod2MixedObjRet { prop_idx }))
    } else if arity == 3 && !matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod3MixedObjRet { prop_idx }))
    } else if arity == 4 && !matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod4MixedObjRet { prop_idx }))
    } else if arity == 5 && !matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod5MixedObjRet { prop_idx }))
    } else if arity == 4 && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod4MixedVoid { prop_idx }))
    } else if arity == 6 && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        Ok(Some(ParsedOp::CallObjectMethod6MixedVoid { prop_idx }))
    } else if arity == 0 && bytecode_result_initializes_object_receiver(bc, pc) {
        Ok(Some(ParsedOp::CallObjectMethod0ObjRet { prop_idx }))
    } else if arity == 0 {
        Ok(Some(ParsedOp::CallObjectMethod0NumRet { prop_idx }))
    } else {
        let stack_detail = entry_this_callmethod_stack_detail(out, arity);
        Err(format!(
            "CallMethod at pc={op_pc}: this-object method '{key}' arity {arity} reached method-call lowering gate {stack_detail}"
        ))
    }
}

fn entry_this_callmethod_stack_detail(out: &[(usize, ParsedOp)], arity: u8) -> String {
    let Some(stack) = simulate_block_stack(out) else {
        return "pre_call_stack=unavailable".to_string();
    };
    let want = usize::from(arity) + 2;
    if stack.len() < want {
        return format!("pre_call_stack=short len={} want={want}", stack.len());
    }
    let start = stack.len() - want;
    let roles = std::iter::once("receiver".to_string())
        .chain(std::iter::once("method".to_string()))
        .chain((0..arity).map(|idx| format!("arg{idx}")))
        .collect::<Vec<_>>();
    let parts = stack[start..]
        .iter()
        .zip(roles.iter())
        .map(|(origin, role)| format!("{role}:{origin:?}"))
        .collect::<Vec<_>>();
    format!("pre_call_stack=[{}]", parts.join(","))
}

fn object_property_callmethod_stack_detail(out: &[(usize, ParsedOp)], arity: u8) -> String {
    let Some(stack) = simulate_block_stack(out) else {
        return "pre_call_stack=unavailable".to_string();
    };
    let want = usize::from(arity) + 2;
    if stack.len() < want {
        return format!("pre_call_stack=short len={} want={want}", stack.len());
    }
    let start = stack.len() - want;
    let roles = std::iter::once("receiver".to_string())
        .chain(std::iter::once("method".to_string()))
        .chain((0..arity).map(|idx| format!("arg{idx}")))
        .collect::<Vec<_>>();
    let parts = stack[start..]
        .iter()
        .zip(roles.iter())
        .map(|(origin, role)| format!("{role}:{origin:?}"))
        .collect::<Vec<_>>();
    format!("pre_call_stack=[{}]", parts.join(","))
}

fn object_property_callmethod_receiver_is_this_object_property(
    out: &[(usize, ParsedOp)],
    arity: u8,
    prop_idx: u16,
) -> bool {
    let Some(stack) = simulate_block_stack(out) else {
        return false;
    };
    let want = usize::from(arity) + 2;
    if stack.len() < want {
        return false;
    }
    let start = stack.len() - want;
    matches!(stack[start], Origin::ThisObjectProperty { .. })
        && matches!(
            stack[start + 1],
            Origin::ObjectProperty {
                receiver_slot: None,
                prop_idx: method_prop_idx
            } if method_prop_idx == prop_idx
        )
}

pub(super) fn parse_object_property_callmethod(
    constants: &ConstantsPool,
    method_origin: Option<Origin>,
    arity: u8,
    locals: &[LocalDescriptor],
    out: &[(usize, ParsedOp)],
    bc: &[u8],
    pc: usize,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    let Some(Origin::ObjectProperty {
        receiver_slot,
        prop_idx,
    }) = method_origin
    else {
        return Ok(None);
    };

    let key = match constants.get(prop_idx) {
        Some(Constant::String(s)) => s.as_str(),
        _ => "<non-string>",
    };
    let receiver = receiver_slot
        .and_then(|slot| locals.get(usize::from(slot)))
        .map(|local| local.name.as_str())
        .unwrap_or("<unknown-receiver>");
    let receiver_kind = if receiver.starts_with("<osr.upvalue.") && receiver.ends_with(".string>") {
        "String"
    } else {
        receiver
    };
    if key == "call"
        && arity == 3
        && receiver_slot.is_some()
        && (matches!(receiver_kind, "protoOn" | "protoEmit")
            || receiver_kind.contains(".protoOn>")
            || receiver_kind.contains(".protoEmit>")
            || receiver_kind.starts_with("<scoped@"))
    {
        Ok(Some(ParsedOp::StableFunctionCall3Mixed {
            receiver_slot: receiver_slot.expect("checked receiver_slot above"),
        }))
    } else if key == "call" && arity == 2 && receiver_slot.is_some() {
        Ok(Some(ParsedOp::StableFunctionCall2Mixed {
            receiver_slot: receiver_slot.expect("checked receiver_slot above"),
        }))
    } else if key == "match" && arity == 1 && receiver_slot.is_some() {

        if matches!(
            out,
            [
                ..,
                (_, ParsedOp::LoadLocal(_)),
                (_, ParsedOp::Dup),
                (_, ParsedOp::GetPropOnObject(method_prop_idx)),
                (_, ParsedOp::RegexpLiteralCreate { .. }),
            ] if *method_prop_idx == prop_idx
        ) {
            Ok(Some(ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot: receiver_slot.expect("checked receiver_slot above"),
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Array,
            }))
        } else {
            Ok(Some(ParsedOp::RegexpMatchMethod {
                receiver_slot: receiver_slot.expect("checked receiver_slot above"),
                prop_idx,
            }))
        }
    } else if key == "emit" && arity == 1 {
        Ok(Some(ParsedOp::CallObjectMethod1MixedBool { prop_idx }))
    } else if key == "test" && arity == 1 {
        Ok(Some(ParsedOp::CallObjectMethod1MixedBool { prop_idx }))
    } else if matches!(key, "charCodeAt" | "codePointAt") && arity == 1 {
        match crate::ic_table::lookup_by_key(key) {
            Some(entry_idx)
                if matches!(
                    crate::ic_table::IC_TABLE[entry_idx as usize].kind,
                    crate::ic_table::IcEntryKind::MethodCall { arity: 1 }
                ) =>
            {
                Ok(Some(ParsedOp::IcMethodCall(entry_idx)))
            }
            _ => Ok(Some(ParsedOp::CallObjectMethod1MixedNumRet { prop_idx })),
        }
    } else if matches!(key, "listeners" | "rawListeners") && arity == 1 {
        Ok(Some(ParsedOp::CallObjectMethod1MixedObjRet { prop_idx }))
    } else if key == "emit" && arity == 2 {
        Ok(Some(ParsedOp::CallObjectMethod2MixedBool { prop_idx }))
    } else if key == "emit" && arity == 3 {
        Ok(Some(ParsedOp::CallObjectMethod3MixedBool { prop_idx }))
    } else if key == "emit" && arity == 4 {
        Ok(Some(ParsedOp::CallObjectMethod4MixedBool { prop_idx }))
    } else if key == "write" && arity == 1 {
        Ok(Some(ParsedOp::CallObjectMethod1ObjBool { prop_idx }))
    } else if matches!(
        key,
        "getInfo"
            | "getPayloadLength16"
            | "getPayloadLength64"
            | "getMask"
            | "getData"
            | "haveLength"
    ) && arity == 1
    {
        Ok(Some(ParsedOp::CallObjectMethod1ObjVoid { prop_idx }))
    } else if key == "consume" && arity == 1 {
        Ok(Some(ParsedOp::CallObjectMethod1MixedVoid { prop_idx }))
    } else if arity == 1
        && receiver_slot.is_some()
        && parsed_result_feeds_string_concat(out, bc, pc)
    {
        Ok(Some(ParsedOp::CallObjectMethod1MixedString { prop_idx }))
    } else if receiver_kind == "map" && key == "get" && arity == 1 {
        Ok(Some(ParsedOp::HostNativeMethod1NumRet { prop_idx }))
    } else if matches!(receiver_kind, "Buffer" | "map") && key == "set" && arity == 2 {
        if let Some(receiver_slot) = receiver_slot {
            Ok(Some(ParsedOp::HostNativeMethod2Void {
                receiver_slot,
                prop_idx,
                object_kind: if receiver_kind == "Buffer" {
                    crate::ic_table::HostNativeObjectKind::Buffer
                } else {
                    crate::ic_table::HostNativeObjectKind::Map
                },
            }))
        } else {
            Err(format!(
                "CallMethod at pc={op_pc}: {receiver_kind}.set arity {arity} lacks receiver slot for void method lowering"
            ))
        }
    } else if arity == 1
        && receiver_slot.is_some()
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod1MixedVoid { prop_idx }))
    } else if arity == 1 && receiver_slot.is_some() {
        Ok(Some(ParsedOp::CallObjectMethod1MixedObjRet { prop_idx }))
    } else if arity == 1
        && receiver_slot.is_none()
        && entry_this_object_payload_policy_enabled()
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod1MixedVoid { prop_idx }))
    } else if key == "controlMessage" && arity == 2 {
        Ok(Some(ParsedOp::CallObjectMethod2MixedVoid { prop_idx }))
    } else if arity == 2
        && receiver_slot.is_some()
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod2MixedVoid { prop_idx }))
    } else if arity == 2 && receiver_slot.is_some() {
        Ok(Some(ParsedOp::CallObjectMethod2MixedObjRet { prop_idx }))
    } else if arity == 3
        && receiver_slot.is_some()
        && !matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod3MixedObjRet { prop_idx }))
    } else if key == "getMask" && arity == 0 {
        Ok(Some(ParsedOp::CallObjectMethod0Void { prop_idx }))
    } else if key == "pause" && arity == 0 {
        Ok(Some(ParsedOp::CallObjectMethod0Void { prop_idx }))
    } else if matches!(key, "shift" | "@@iterator" | "next") && arity == 0 {
        Ok(Some(ParsedOp::CallObjectMethod0ObjRet { prop_idx }))
    } else if arity == 0
        && receiver_slot.is_some()
        && bytecode_result_initializes_object_receiver(bc, pc)
    {
        Ok(Some(ParsedOp::CallObjectMethod0ObjRet { prop_idx }))
    } else if arity == 0
        && receiver_slot.is_some()
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod0Void { prop_idx }))
    } else if arity == 0
        && receiver_slot.is_none()
        && object_property_callmethod_receiver_is_this_object_property(out, arity, prop_idx)
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod0Void { prop_idx }))
    } else if arity == 0 && receiver_slot.is_some() {
        Ok(Some(ParsedOp::CallObjectMethod0NumRet { prop_idx }))
    } else if arity == 6
        && entry_this_object_payload_policy_enabled()
        && matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop))
    {
        Ok(Some(ParsedOp::CallObjectMethod6MixedVoid { prop_idx }))
    } else if let Some(candidate) =
        crate::ic_table::lookup_host_native_method_candidate(receiver_kind, key, arity)
    {
        if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Object
        ) && arity == 1
        {
            if let Some(receiver_slot) = receiver_slot {
                Ok(Some(ParsedOp::HostNativeMethod1ObjRet {
                    receiver_slot,
                    prop_idx,
                    object_kind: candidate.object_kind.ok_or_else(|| {
                        format!(
                            "CallMethod at pc={op_pc}: host-native candidate '{receiver}.{key}' object result lacks object kind"
                        )
                    })?,
                }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: host-native candidate '{receiver}.{key}' arity {arity} lacks receiver slot for object-return method lowering"
                ))
            }
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Object
        ) && arity == 2
        {
            if let Some(receiver_slot) = receiver_slot {
                Ok(Some(ParsedOp::HostNativeMethod2ObjRet {
                    receiver_slot,
                    prop_idx,
                    object_kind: candidate.object_kind.ok_or_else(|| {
                        format!(
                            "CallMethod at pc={op_pc}: host-native candidate '{receiver}.{key}' object result lacks object kind"
                        )
                    })?,
                }))
            } else {
                Err(format!(
                    "CallMethod at pc={op_pc}: host-native candidate '{receiver}.{key}' arity {arity} lacks receiver slot for object-return method lowering"
                ))
            }
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::Number
                | crate::ic_table::HostNativeResultKind::Boolean
        ) && arity == 1
        {
            Ok(Some(ParsedOp::HostNativeMethod1NumRet { prop_idx }))
        } else if matches!(
            candidate.result,
            crate::ic_table::HostNativeResultKind::String
        ) && arity == 1
        {
            Ok(Some(ParsedOp::HostNativeMethod1String { prop_idx }))
        } else if matches!(key, "slice" | "substr") && arity == 2 && receiver_slot.is_some() {
            Ok(Some(ParsedOp::HostNativeMethod2String { prop_idx }))
        } else {
            Err(format!(
                "CallMethod at pc={op_pc}: host-native candidate '{receiver}.{key}' arity {arity} result {:?} reached unsupported host-native method gate",
                candidate.result
            ))
        }
    } else if matches!(key, "slice" | "substr") && arity == 2 && receiver_slot.is_some() {
        Ok(Some(ParsedOp::HostNativeMethod2String { prop_idx }))
    } else {
        let stack_detail = object_property_callmethod_stack_detail(out, arity);
        Err(format!(
            "CallMethod at pc={op_pc}: generic object method '{receiver}.{key}' arity {arity} reached method-call lowering gate {stack_detail}"
        ))
    }
}

pub(super) fn parse_indexed_object_callmethod(
    method_origin: Option<Origin>,
    arity: u8,
    op_pc: usize,
) -> Result<Option<ParsedOp>, String> {
    let Some(Origin::IndexedObjectCallee { receiver_slot, .. }) = method_origin else {
        return Ok(None);
    };

    if arity == 1 {
        if receiver_slot.is_some() {
            Ok(Some(ParsedOp::CallIndexedDirect1))
        } else {
            Err(format!(
                "CallMethod at pc={op_pc}: indexed callee lacks guarded receiver slot"
            ))
        }
    } else {
        Ok(None)
    }
}

fn recent_parsed_ops(out: &[(usize, ParsedOp)]) -> String {
    out.iter()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|(pc, op)| format!("{pc}:{op:?}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn previous_method_resolve_for_arity(out: &[(usize, ParsedOp)], arity: u8) -> Option<u8> {
    out.iter().rev().find_map(|(_, op)| {
        if let ParsedOp::IcMethodResolve(i) = op {
            if let crate::ic_table::IcEntryKind::MethodCall {
                arity: method_arity,
            } = crate::ic_table::IC_TABLE[*i as usize].kind
            {
                if method_arity == arity {
                    return Some(*i);
                }
            }
        }
        None
    })
}

fn previous_ic_resolved_optional_host_method1_numret(
    constants: &ConstantsPool,
    out: &[(usize, ParsedOp)],
    arity: u8,
) -> Option<u16> {
    if arity != 1 {
        return None;
    }
    out.iter().rev().find_map(|(_, op)| {
        let ParsedOp::IcMethodResolve(i) = op else {
            return None;
        };
        let entry = crate::ic_table::IC_TABLE.get(usize::from(*i))?;
        if entry.key != "indexOf" {
            return None;
        }
        constants
            .entries()
            .iter()
            .enumerate()
            .find_map(|(idx, constant)| match constant {
                Constant::String(s) if s.as_str() == entry.key => Some(idx as u16),
                _ => None,
            })
    })
}

fn parse_regexp_literal_string_replace(
    constants: &ConstantsPool,
    arity: u8,
    out: &[(usize, ParsedOp)],
) -> Option<ParsedOp> {
    if arity != 2
        || !matches!(
            out,
            [
                ..,
                (_, ParsedOp::LoadLocal(_)),
                (_, ParsedOp::Dup),
                (_, ParsedOp::GetPropOnObject(prop_idx)),
                (_, ParsedOp::RegexpLiteralCreate { .. }),
                (_, ParsedOp::PushStringConst { .. }),
            ] if matches!(constants.get(*prop_idx), Some(Constant::String(name)) if name == "replace")
        )
    {
        return None;
    }
    let (_, ParsedOp::GetPropOnObject(prop_idx)) = out[out.len() - 3] else {
        unreachable!("replace literal shape already proved GetPropOnObject")
    };
    Some(ParsedOp::HostNativeMethod2String { prop_idx })
}

pub(super) fn parse_callmethod_ic_fallback(
    constants: &ConstantsPool,
    arity: u8,
    out: &[(usize, ParsedOp)],
    op_pc: usize,
) -> Result<ParsedOp, String> {
    if arity == 2 {
        if let [.., (_, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::Dup), (
            _,
            ParsedOp::GetPropOnObject(prop_idx) | ParsedOp::StableHelperObjectPropArg { prop_idx },
        ), (_, ParsedOp::FunctionCallIgnoredThisArgUpvalue { .. }), (_, ParsedOp::LoadLocal(_)), (_, ParsedOp::PushI32(_)), (_, ParsedOp::BitAnd)] =
            out
        {
            let key = match constants.get(*prop_idx) {
                Some(Constant::String(s)) => s.as_str(),
                _ => "<non-string>",
            };
            if key == "call" {
                return Ok(ParsedOp::FunctionCallMethod {
                    receiver_slot: *receiver_slot,
                });
            }
            return Err(format!(
                "CallMethod at pc={op_pc}: ignored-thisArg method key '{key}' arity {arity} reached unsupported method gate"
            ));
        }
        if let [.., (_, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(method_idx)), (_, ParsedOp::FunctionCallIgnoredThisArgUpvalue { .. }), (_, ParsedOp::LoadLocal(_)), (_, ParsedOp::PushI32(_)), (_, ParsedOp::BitAnd)] =
            out
        {
            let key = crate::ic_table::IC_TABLE
                .get(usize::from(*method_idx))
                .map(|entry| entry.key)
                .unwrap_or("<missing-ic>");
            if key == "call" {
                return Ok(ParsedOp::FunctionCallMethod {
                    receiver_slot: *receiver_slot,
                });
            }
            return Err(format!(
                "CallMethod at pc={op_pc}: ignored-thisArg IC method key '{key}' arity {arity} reached unsupported method gate"
            ));
        }
    }

    match previous_method_resolve_for_arity(out, arity) {
        Some(i) => Ok(ParsedOp::IcMethodCall(i)),
        None if let Some(prop_idx) =
            previous_ic_resolved_optional_host_method1_numret(constants, out, arity) =>
        {
            Ok(ParsedOp::HostNativeMethod1NumRet { prop_idx })
        }
        None if let Some(parsed) = parse_regexp_literal_string_replace(constants, arity, out) => {
            Ok(parsed)
        }

        None if arity == 1
            && matches!(
                out,
                [
                    ..,
                    (_, ParsedOp::LoadLocal(receiver_slot)),
                    (_, ParsedOp::Dup),
                    (_, ParsedOp::GetPropOnObject(prop_idx)),
                    (_, ParsedOp::RegexpLiteralCreate { .. }),
                ] if matches!(constants.get(*prop_idx), Some(Constant::String(name)) if name == "match")
            ) =>
        {
            let (_, ParsedOp::LoadLocal(receiver_slot)) = out[out.len() - 4] else {
                unreachable!("match literal shape already proved LoadLocal")
            };
            let (_, ParsedOp::GetPropOnObject(prop_idx)) = out[out.len() - 2] else {
                unreachable!("match literal shape already proved GetPropOnObject")
            };
            Ok(ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot,
                prop_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Array,
            })
        }
        None => {
            let recent_parsed = recent_parsed_ops(out);
            Err(format!(
                "CallMethod at pc={op_pc}: arity {arity} has no preceding IcMethodResolve match in IC_TABLE recent_parsed=[{recent_parsed}]"
            ))
        }
    }
}

pub(super) fn parse_getprop_skip_for_method(
    constants: &ConstantsPool,
    bc: &[u8],
    pc: &mut usize,
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    let key = match constants.get(idx) {
        Some(Constant::String(s)) => s.as_str(),
        Some(_) => {
            return Err(format!(
                "GetPropSkipForMethod at pc={op_pc}: non-String key unsupported"
            ))
        }
        None => {
            return Err(format!(
                "GetPropSkipForMethod at pc={op_pc}: constant idx {idx} out of bounds"
            ))
        }
    };
    match crate::ic_table::lookup_by_key(key) {
        Some(entry_idx)
            if matches!(
                crate::ic_table::IC_TABLE[entry_idx as usize].kind,
                crate::ic_table::IcEntryKind::MethodCall { .. }
            ) =>
        {
            Ok(ParsedOp::IcMethodResolve(entry_idx))
        }
        Some(_) => Err(format!(
            "GetPropSkipForMethod at pc={op_pc}: key '{key}' is not a method-call IC entry"
        )),
        None => Err(format!(
            "GetPropSkipForMethod at pc={op_pc}: key '{key}' not in IC_TABLE"
        )),
    }
}

pub(super) fn parse_callmethod_ic_cached(
    ihi_entry_idx: u8,
    out: &[(usize, ParsedOp)],
    op_pc: usize,
) -> Result<ParsedOp, String> {
    match out
        .iter()
        .rev()
        .find_map(|(_, op)| {
            if let ParsedOp::IcMethodResolve(i) = op {
                if matches!(
                    crate::ic_table::IC_TABLE[*i as usize].kind,
                    crate::ic_table::IcEntryKind::MethodCall { .. }
                ) {
                    return Some(*i);
                }
            }
            None
        })
        .or_else(|| jit_ic_for_interpreter_cached_method(ihi_entry_idx))
    {
        Some(i) => Ok(ParsedOp::IcMethodCall(i)),
        None => Err(format!(
            "CallMethodIcCached at pc={op_pc}: cached IHI idx {ihi_entry_idx} has no preceding IcMethodResolve match in IC_TABLE"
        )),
    }
}

pub(super) fn parse_call_or_tail(
    arity: u8,
    out: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    bc: &[u8],
    stable_callee_preload_slots: &HashSet<u16>,
    stable_object_upvalue_preload_slots: &HashSet<u16>,
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let callee_origin = simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .and_then(|st| {
            let callee_depth = st.len().checked_sub(usize::from(arity) + 1)?;
            Some(st[callee_depth])
        })
        .or_else(|| stable_callee_tail_call_origin(out, arity, stable_callee_preload_slots));
    let object_upvalue_materialized_callee_slot = (arity == 2)
        .then(|| {
            stable_object_upvalue_call2_materialized_callee_slot(
                out,
                stable_object_upvalue_preload_slots,
            )
        })
        .flatten();
    match callee_origin {
        Some(Origin::StringFromCharCodeCallee) if arity == 1 => {
            Ok(ParsedOp::CallStringFromCharCode)
        }
        Some(Origin::StringFromCharCodeCallee) => Err(format!(
            "Call at pc={op_pc}: String.fromCharCode arity {arity} unsupported in LeJIT string-producing concat/writeback substrate"
        )),
        Some(Origin::PendingStringGlobal) if arity == 1 && string_ctor_probe_enabled() => {
            Ok(ParsedOp::CallStringCtor)
        }
        Some(Origin::PendingStringGlobal) => Err(format!(
            "Call at pc={op_pc}: String constructor arity {arity} unsupported in LeJIT string-producing concat/writeback substrate"
        )),
        Some(Origin::Local(callee_slot))
            if stable_callee_preload_slots.contains(&callee_slot)
                || object_upvalue_materialized_callee_slot == Some(callee_slot) =>
        {
            Ok(ParsedOp::CallDirect {
                arity,
                callee_slot,
            })
        }
        Some(Origin::Local(callee_slot))
            if env_flag_truthy("CRUFT_LEJIT_GENERIC_CALL_DIRECT_ADMISSION") =>
        {
            Ok(ParsedOp::CallDirect {
                arity,
                callee_slot,
            })
        }
        _ if let Some(callee_slot) = object_upvalue_materialized_callee_slot => {
            Ok(ParsedOp::CallDirect {
                arity,
                callee_slot,
            })
        }
        _ => {
            if env_flag_truthy("CRUFT_LEJIT_LOCAL_CALLEE_PAYLOAD_STATE_TRACE") {
                let full = simulate_block_stack(out);
                let suffix = simulate_current_block_stack_suffix(out);
                let recent_start = out.len().saturating_sub(12);
                let recent = out[recent_start..]
                    .iter()
                    .map(|(pc, op)| format!("{pc}:{op:?}"))
                    .collect::<Vec<_>>();
                let callee_slot = match callee_origin {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                let callee_name = callee_slot
                    .and_then(|slot| locals.get(usize::from(slot)))
                    .map(|local| local.name.as_str())
                    .unwrap_or("<nonlocal>");
                let stable_preload_ready = callee_slot.is_some_and(|slot| {
                    stable_callee_preload_slots.contains(&slot)
                        || object_upvalue_materialized_callee_slot == Some(slot)
                });
                let local_witness =
                    callee_slot.map(|slot| local_callee_slot_bytecode_witness(bc, slot, op_pc));
                let (
                    writes_before_call,
                    writes_from_call_onward,
                    loads_before_call,
                    loads_from_call_onward,
                    last_write_before_call_pc,
                    first_write_from_call_onward_pc,
                ) = local_witness
                    .map(|witness| {
                        (
                            witness.writes_before_call,
                            witness.writes_from_call_onward,
                            witness.loads_before_call,
                            witness.loads_from_call_onward,
                            witness.last_write_before_call_pc,
                            witness.first_write_from_call_onward_pc,
                        )
                    })
                    .unwrap_or((0, 0, 0, 0, None, None));
                eprintln!(
                    "[local-callee-payload-state-contract] status=translator-refused pc={op_pc} arity={arity} callee_origin={callee_origin:?} callee_slot={callee_slot:?} callee_name={callee_name} domain_publication=not-in-scope-before-call-lowering stable_preload_ready={stable_preload_ready} object_upvalue_materialized_callee_slot={object_upvalue_materialized_callee_slot:?} local_writes_before_call={writes_before_call} local_writes_from_call_onward={writes_from_call_onward} local_loads_before_call={loads_before_call} local_loads_from_call_onward={loads_from_call_onward} local_last_write_before_call_pc={last_write_before_call_pc:?} local_first_write_from_call_onward_pc={first_write_from_call_onward_pc:?} full_stack={full:?} suffix_stack={suffix:?} recent_parsed={recent:?} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-STABLE-LOCAL-CALLEE-PUBLICATION-BEFORE-CALL-LOWERING-2026-09-17"
                );
            }
            let stack_detail = if env_flag_truthy("CRUFT_OSR_TRACE") {
                let full = simulate_block_stack(out);
                let suffix = simulate_current_block_stack_suffix(out);
                let recent_start = out.len().saturating_sub(12);
                let recent = out[recent_start..]
                    .iter()
                    .map(|(pc, op)| format!("{pc}:{op:?}"))
                    .collect::<Vec<_>>()
                    .join(";");
                format!(" full_stack={full:?} suffix_stack={suffix:?} recent_parsed=[{recent}]")
            } else {
                String::new()
            };
            Err(format!(
                "Call at pc={op_pc}: callee not a direct local callee_origin={callee_origin:?}{stack_detail}"
            ))
        }
    }
}

pub(super) fn parse_new_constructor(
    arity: u8,
    out: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    stable_callee_preload_slots: &HashSet<u16>,
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let callee_origin = simulate_block_stack(out).and_then(|st| {
        let callee_depth = st.len().checked_sub(usize::from(arity) + 1)?;
        Some(st[callee_depth])
    });
    match callee_origin {
        Some(Origin::Local(slot)) => {
            let ctor_name = locals
                .get(usize::from(slot))
                .map(|local| local.name.as_str())
                .unwrap_or("<unknown-local>");
            if let Some(candidate) = lookup_host_native_constructor_candidate(ctor_name, arity) {
                if matches!(candidate.result, HostNativeResultKind::Object) && arity == 0 {
                    Ok(ParsedOp::HostNativeConstructor0ObjRet {
                        ctor_slot: slot,
                        object_kind: candidate.object_kind,
                    })
                } else if matches!(candidate.result, HostNativeResultKind::Object) && arity == 1 {
                    Ok(ParsedOp::HostNativeConstructor1ObjRet {
                        ctor_slot: slot,
                        object_kind: candidate.object_kind,
                    })
                } else if matches!(candidate.result, HostNativeResultKind::Object) && arity == 3 {
                    Ok(ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                        ctor_slot: slot,
                        object_kind: candidate.object_kind,
                    })
                } else {
                    Err(format!(
                        "New at pc={op_pc}: host-native constructor candidate '{ctor_name}' arity {arity} result {:?} reached unsupported host-native constructor gate",
                        candidate.result
                    ))
                }
            } else if stable_callee_preload_slots.contains(&slot) {
                match arity {
                    0 => Ok(ParsedOp::StableConstructor0ObjRet { ctor_slot: slot }),
                    1 => Ok(ParsedOp::StableConstructor1ObjRet { ctor_slot: slot }),
                    2 => Ok(ParsedOp::StableConstructor2NumNumObjRet { ctor_slot: slot }),
                    3 => {
                        if matches!(
                            out.last().map(|(_, op)| op),
                            Some(
                                ParsedOp::GetPropOnObject(_)
                                    | ParsedOp::GetPropStringOnObject(_)
                                    | ParsedOp::GetPropTruthyOnObject(_)
                            )
                        ) {
                            return Err(format!(
                                "New at pc={op_pc}: stable constructor local '{ctor_name}' arity 3 has property-read trailing argument with unproved numeric domain"
                            ));
                        }
                        Ok(ParsedOp::StableConstructor3ObjNumNumObjRet { ctor_slot: slot })
                    }
                    4 => Ok(ParsedOp::StableConstructor4ObjMixedNumNumObjRet {
                        ctor_slot: slot,
                    }),
                    _ => Err(format!(
                        "New at pc={op_pc}: stable constructor local '{ctor_name}' arity {arity} reached constructor lowering gate"
                    )),
                }
            } else {
                Err(format!(
                    "New at pc={op_pc}: constructor local '{ctor_name}' arity {arity} reached constructor lowering gate"
                ))
            }
        }
        Some(Origin::HostGlobalObject(object_kind)) => {
            let ctor_name = host_global_object_candidate_name(object_kind);
            if let Some(candidate) = lookup_host_native_constructor_candidate(ctor_name, arity) {
                if matches!(candidate.result, HostNativeResultKind::Object) && arity == 0 {
                    Ok(ParsedOp::HostNativeConstructor0ObjRet {
                        ctor_slot: 0,
                        object_kind: candidate.object_kind,
                    })
                } else if matches!(candidate.result, HostNativeResultKind::Object) && arity == 1 {
                    Ok(ParsedOp::HostNativeConstructor1ObjRet {
                        ctor_slot: 0,
                        object_kind: candidate.object_kind,
                    })
                } else if matches!(candidate.result, HostNativeResultKind::Object) && arity == 3 {
                    Ok(ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                        ctor_slot: 0,
                        object_kind: candidate.object_kind,
                    })
                } else {
                    Err(format!(
                        "New at pc={op_pc}: host-global constructor candidate '{ctor_name}' arity {arity} result {:?} reached unsupported host-native constructor gate",
                        candidate.result
                    ))
                }
            } else {
                Err(format!(
                    "New at pc={op_pc}: host-global constructor '{ctor_name}' arity {arity} reached constructor lowering gate"
                ))
            }
        }
        _ => Err(format!("New at pc={op_pc}: constructor not a direct local")),
    }
}

pub(super) fn parse_simple_scalar_opcode(
    opcode: Op,
    _out: &[(usize, ParsedOp)],
    bc: &[u8],
    pc: &mut usize,
    _op_pc: usize,
) -> Result<ParsedOp, String> {
    match opcode {
        Op::BitOr => Ok(ParsedOp::BitOr),
        Op::BitAnd => Ok(ParsedOp::BitAnd),
        Op::BitXor => Ok(ParsedOp::BitXor),
        Op::BitNot => Ok(ParsedOp::BitNot),
        Op::Shl => Ok(ParsedOp::Shl),
        Op::Shr => Ok(ParsedOp::Shr),

        Op::UShr => Ok(ParsedOp::UShr),
        Op::Mod => Ok(ParsedOp::Mod),
        Op::ResetLocalCell => {
            let _slot = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
            *pc += 2;
            Ok(ParsedOp::ResetLocalCellNop)
        }
        Op::TryEnter => {
            let _catch_off = u32::from_le_bytes([bc[*pc], bc[*pc + 1], bc[*pc + 2], bc[*pc + 3]]);
            *pc += 4;
            Ok(ParsedOp::Nop)
        }
        Op::TryExit => Ok(ParsedOp::Nop),
        Op::Nop => Ok(ParsedOp::Nop),
        Op::Add => Ok(ParsedOp::Add),
        Op::PushNull => Ok(ParsedOp::PushNull),
        Op::Sub => Ok(ParsedOp::Sub),
        Op::Neg => Ok(ParsedOp::Neg),

        Op::Pos => Ok(ParsedOp::ToNumeric),
        Op::Not => Ok(ParsedOp::Not),
        Op::Mul => Ok(ParsedOp::Mul),
        Op::Div => Ok(ParsedOp::Div),
        Op::ToNumeric => Ok(ParsedOp::ToNumeric),
        Op::Inc => Ok(ParsedOp::Inc),
        Op::Dec => Ok(ParsedOp::Dec),
        Op::Lt => Ok(ParsedOp::Lt),
        Op::Le => Ok(ParsedOp::Le),
        Op::Gt => Ok(ParsedOp::Gt),
        Op::Ge => Ok(ParsedOp::Ge),
        Op::Eq => Ok(ParsedOp::Eq),
        Op::Ne => Ok(ParsedOp::Ne),
        Op::StrictEq => Ok(ParsedOp::StrictEq),
        Op::StrictNe => Ok(ParsedOp::StrictNe),
        Op::Dup => Ok(ParsedOp::Dup),
        Op::Pop => Ok(ParsedOp::Pop),
        Op::AddI64 => Ok(ParsedOp::AddI64),
        Op::SubI64 => Ok(ParsedOp::SubI64),
        Op::MulI64 => Ok(ParsedOp::MulI64),
        Op::IncI64 => Ok(ParsedOp::IncI64),
        Op::DecI64 => Ok(ParsedOp::DecI64),
        Op::LtI64 => Ok(ParsedOp::LtI64),
        Op::LeI64 => Ok(ParsedOp::LeI64),
        Op::GtI64 => Ok(ParsedOp::GtI64),
        Op::GeI64 => Ok(ParsedOp::GeI64),
        Op::EqI64 => Ok(ParsedOp::EqI64),
        Op::NeI64 => Ok(ParsedOp::NeI64),
        _ => unreachable!("parse_simple_scalar_opcode received unsupported opcode"),
    }
}

pub(super) fn parse_conditional_relative_jump(opcode: Op, bc: &[u8], pc: &mut usize) -> ParsedOp {
    let disp = i32::from_le_bytes([bc[*pc], bc[*pc + 1], bc[*pc + 2], bc[*pc + 3]]);
    *pc += 4;
    let target = (*pc as i32 + disp) as usize;
    match opcode {
        Op::JumpIfTrue => ParsedOp::JumpIfTrue(target),
        Op::JumpIfFalse => ParsedOp::JumpIfFalse(target),
        Op::JumpIfTrueKeep => ParsedOp::JumpIfTrueKeep(target),
        Op::JumpIfFalseKeep => ParsedOp::JumpIfFalseKeep(target),
        _ => unreachable!("parse_conditional_relative_jump received unsupported opcode"),
    }
}

fn cold_dynamic_method_call_branch_deopt(
    bc: &[u8],
    cold_start: usize,
    normal_target: usize,
) -> Option<ParsedOp> {
    let mut pc = cold_start;
    if op_from_byte(*bc.get(pc)?)? != Op::LoadUpvalue {
        return None;
    }
    pc += 3;
    if op_from_byte(*bc.get(pc)?)? != Op::Dup {
        return None;
    }
    pc += 1;
    if op_from_byte(*bc.get(pc)?)? != Op::GetProp {
        return None;
    }
    pc += 3;
    if op_from_byte(*bc.get(pc)?)? != Op::LoadLocal {
        return None;
    }
    pc += 3;
    if op_from_byte(*bc.get(pc)?)? != Op::CallMethod || *bc.get(pc + 1)? != 1 {
        return None;
    }
    pc += 2;
    if op_from_byte(*bc.get(pc)?)? != Op::Pop {
        return None;
    }
    pc += 1;
    if op_from_byte(*bc.get(pc)?)? != Op::Jump {
        return None;
    }
    let _post_call_disp = i32::from_le_bytes([
        *bc.get(pc + 1)?,
        *bc.get(pc + 2)?,
        *bc.get(pc + 3)?,
        *bc.get(pc + 4)?,
    ]);
    pc += 5;

    let induction_slot = cold_branch_induction_slot(bc, normal_target)?;
    Some(ParsedOp::ColdDynamicMethodCallBranchDeopt {
        normal_target,
        resume_pc: cold_start as u32,
        induction_slot,
    })
}

fn cold_branch_induction_slot(bc: &[u8], normal_target: usize) -> Option<u16> {
    if op_from_byte(*bc.get(normal_target)?)? == Op::IncLocalNoResultJump {
        return bytecode_u16(bc, normal_target);
    }
    let load_slot = bytecode_u16(bc, normal_target)?;
    if op_from_byte(*bc.get(normal_target)?)? != Op::LoadLocal {
        return None;
    }
    let reset_pc = normal_target.checked_add(instruction_len_at(bc, normal_target)?)?;
    if op_from_byte(*bc.get(reset_pc)?)? != Op::ResetLocalCell
        || bytecode_u16(bc, reset_pc)? != load_slot
    {
        return None;
    }
    let store_pc = reset_pc.checked_add(instruction_len_at(bc, reset_pc)?)?;
    if op_from_byte(*bc.get(store_pc)?)? != Op::StoreLocal
        || bytecode_u16(bc, store_pc)? != load_slot
    {
        return None;
    }
    let increment_pc = store_pc.checked_add(instruction_len_at(bc, store_pc)?)?;
    if op_from_byte(*bc.get(increment_pc)?)? != Op::IncLocalNoResultJump
        || bytecode_u16(bc, increment_pc)? != load_slot
    {
        return None;
    }
    Some(load_slot)
}

fn cold_strict_mismatch_suffix_deopt(
    bc: &[u8],
    cold_start: usize,
    normal_target: usize,
) -> Option<ParsedOp> {
    let induction_slot = cold_branch_induction_slot(bc, normal_target)?;
    let mut pc = cold_start;
    while pc < normal_target {
        let opcode = op_from_byte(*bc.get(pc)?)?;
        let len = instruction_len_at(bc, pc)?;
        if opcode == Op::Jump {
            let jump_end = pc.checked_add(len)?;
            let disp = i32::from_le_bytes([
                *bc.get(pc + 1)?,
                *bc.get(pc + 2)?,
                *bc.get(pc + 3)?,
                *bc.get(pc + 4)?,
            ]);
            let target = (jump_end as i32).checked_add(disp)? as usize;
            if target >= normal_target && target <= bc.len() {
                return Some(ParsedOp::ColdDynamicMethodCallBranchDeopt {
                    normal_target,
                    resume_pc: cold_start as u32,
                    induction_slot,
                });
            }
            return None;
        }
        pc = pc.checked_add(len)?;
    }
    None
}

pub(super) fn parse_to_number_index_call(op_pc: usize) -> Result<ParsedOp, String> {
    if env_flag_truthy("CRUFT_LEJIT_REGEXP_SCAN_FULL_ADMIT") {
        Ok(ParsedOp::ToNumberIndexOnObject)
    } else {
        Err(format!(
            "ToNumberIndexCall at pc={op_pc}: regexp scan full-admission disabled"
        ))
    }
}

pub(super) fn parse_instanceof(
    out: &[(usize, ParsedOp)],
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let stack = simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .unwrap_or_default();
    let n = stack.len();
    if n < 2 {
        return Err(format!("Instanceof at pc={op_pc}: stack underflow"));
    }
    let value_origin = stack[n - 2];
    let ctor_origin = stack[n - 1];
    if let Origin::HostGlobalObject(global_kind) = ctor_origin {
        if global_kind != HostGlobalObjectKind::ArrayBuffer {
            return Err(format!(
                "Instanceof at pc={op_pc}: host-global constructor {global_kind:?} is not admitted in the ArrayBuffer type-test lane"
            ));
        }
        if matches!(
            value_origin,
            Origin::Local(_)
                | Origin::ThisObject
                | Origin::ObjectProperty { .. }
                | Origin::HostNativeObject(_)
        ) {
            Ok(ParsedOp::HostGlobalInstanceof { global_kind })
        } else {
            Err(format!(
                "Instanceof at pc={op_pc}: value is not an admitted object-origin payload"
            ))
        }
    } else {
        Err(format!(
            "Instanceof at pc={op_pc}: RHS is not an admitted host-global constructor"
        ))
    }
}

pub(super) fn parse_return_opcode(opcode: Op) -> ParsedOp {
    match opcode {
        Op::Return => ParsedOp::Return,
        Op::ReturnUndef => ParsedOp::ReturnUndef,
        _ => unreachable!("parse_return_opcode received unsupported opcode"),
    }
}

pub(super) fn parse_getprop_on_object(bc: &[u8], pc: &mut usize) -> ParsedOp {
    let prop_idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    ParsedOp::GetPropOnObject(prop_idx)
}

pub(super) fn parse_getindex(
    out: &mut Vec<(usize, ParsedOp)>,
    bc: &[u8],
    pc: usize,
    locals: &[LocalDescriptor],
    op_pc: usize,
) -> Result<ParsedOp, String> {
    let receiver_origin = simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .map(|st| {
            let n = st.len();
            if n >= 2 { Some(st[n - 2]) } else { None }
        })
        .unwrap_or(None)
        .or_else(|| {
            let tail = out.get(out.len().checked_sub(4)?..)?;
            match tail {
                [
                    (_, ParsedOp::LoadLocal(receiver_slot)),
                    (_, ParsedOp::LoadLocal(_index_slot)),
                    (_, ParsedOp::PushI32(_)),
                    (_, ParsedOp::Add),
                ] => Some(Origin::Local(*receiver_slot)),
                _ => None,
            }
        });
    let primitive_string_receiver_slot = match receiver_origin {
        Some(Origin::Local(slot)) if string_slot_hint_contains(slot) => Some(slot),
        _ => None,
    };
    let primitive_this_string_property_receiver =
        rewrite_this_string_property_length_minus_const_index_receiver(out, receiver_origin);
    let stable_string_upvalue_receiver = matches!(receiver_origin, Some(Origin::OwnedStringResult))
        && out
            .iter()
            .rev()
            .take(3)
            .any(|(_, op)| matches!(op, ParsedOp::StableStringUpvalueRead { .. }));

    let recv_is_local = matches!(
        receiver_origin,
        Some(Origin::Local(_) | Origin::HostNativeObject(_))
    );
    let object_property_result_flows_to_property_read = matches!(
        receiver_origin,
        Some(
            Origin::ThisObjectProperty { .. }
                | Origin::ObjectProperty { .. }
                | Origin::IndexedObjectCallee { .. }
        )
    ) && matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::GetProp | Op::GetArrayLengthDirect)
    );
    let object_property_result_flows_to_local = matches!(
        receiver_origin,
        Some(Origin::ThisObjectProperty { .. } | Origin::ObjectProperty { .. })
    ) && matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::StoreLocal | Op::InitLocal)
    );
    let object_property_result_flows_to_index_read = matches!(
        receiver_origin,
        Some(
            Origin::ThisObjectProperty { .. }
                | Origin::ObjectProperty { .. }
                | Origin::IndexedObjectCallee { .. }
        )
    );
    if let Some(receiver_slot) = primitive_string_receiver_slot {
        Ok(ParsedOp::PrimitiveStringIndexRead {
            predicate_pc: op_pc,
            accumulator_slot: receiver_slot,
            receiver_slot,
            index_slot: 0,
        })
    } else if primitive_this_string_property_receiver {
        Ok(ParsedOp::PrimitiveStringIndexRead {
            predicate_pc: op_pc,
            accumulator_slot: 0,
            receiver_slot: 0,
            index_slot: 0,
        })
    } else if recv_is_local
        || stable_string_upvalue_receiver
        || object_property_result_flows_to_property_read
        || object_property_result_flows_to_local
        || object_property_result_flows_to_index_read
    {
        Ok(ParsedOp::GetIndexOnObject)
    } else {
        trace_primitive_string_index_mouth(op_pc, out, locals);
        if primitive_string_index_admission_probe_enabled() {
            if let Some(candidate) = primitive_string_index_cross_block_candidate(out) {
                Ok(ParsedOp::PrimitiveStringIndexRead {
                    predicate_pc: candidate.predicate_pc,
                    accumulator_slot: candidate.accumulator_slot,
                    receiver_slot: candidate.receiver_slot,
                    index_slot: candidate.index_slot,
                })
            } else {
                let detail =
                    primitive_string_index_bail_detail(out, bc, pc, locals).unwrap_or_default();
                Err(format!(
                    "GetIndex at pc={op_pc}: receiver not a direct local{detail}"
                ))
            }
        } else {
            let detail =
                primitive_string_index_bail_detail(out, bc, pc, locals).unwrap_or_default();
            Err(format!(
                "GetIndex at pc={op_pc}: receiver not a direct local{detail}"
            ))
        }
    }
}

pub(super) fn parse_in_operator(
    out: &mut [(usize, ParsedOp)],
    op_pc: usize,
) -> Result<ParsedOp, String> {
    if out.len() >= 3
        && matches!(out[out.len() - 3].1, ParsedOp::GetIndexOnObject)
        && matches!(out[out.len() - 2].1, ParsedOp::Dup)
    {
        let key_read_idx = out.len() - 3;
        out[key_read_idx].1 = ParsedOp::GetIndexStringOnObject;
    }
    let stack = simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .unwrap_or_default();
    let n = stack.len();
    if n < 2 {
        return Err(format!("In at pc={op_pc}: stack underflow"));
    }
    let key_origin = stack[n - 2];
    let receiver_origin = stack[n - 1];
    if matches!(key_origin, Origin::OwnedStringResult)
        && matches!(
            receiver_origin,
            Origin::Local(_)
                | Origin::ThisObject
                | Origin::ObjectProperty { .. }
                | Origin::IndexedObjectCallee { .. }
        )
    {
        Ok(ParsedOp::InOwnedStringKeyOnObject)
    } else {
        Err(format!(
            "In at pc={op_pc}: only owned-string key over admitted object receiver is admitted (key={key_origin:?}, receiver={receiver_origin:?})"
        ))
    }
}

pub(super) fn parse_literal_creation_or_init_index(
    opcode: Op,
    op_pc: usize,
    bc: &[u8],
    pc: &mut usize,
) -> Result<ParsedOp, String> {
    match opcode {
        Op::NewObject => Ok(ParsedOp::NewObjectLiteral { capacity: 0 }),
        Op::NewObjectWithCapacity => {
            let raw = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
            *pc += 2;
            if (1..=6).contains(&raw) {
                Ok(ParsedOp::NewObjectLiteral { capacity: raw })
            } else {
                Err(format!(
                    "NewObjectWithCapacity at pc={op_pc}: only capacity 1..=6 object literals admitted; raw={raw}"
                ))
            }
        }
        Op::NewArray => {
            let raw = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
            *pc += 2;
            if raw == 0 {
                Ok(ParsedOp::NewArrayEmpty)
            } else if raw & 0x8000 == 0 && array_literal_probe_enabled() {
                Ok(ParsedOp::NewArrayLiteral { len: raw })
            } else {
                Err(format!(
                    "NewArray at pc={op_pc}: only empty non-holey arrays admitted; raw={raw}"
                ))
            }
        }
        Op::InitIndex => {
            let idx = u32::from_le_bytes([bc[*pc], bc[*pc + 1], bc[*pc + 2], bc[*pc + 3]]);
            *pc += 4;
            Ok(ParsedOp::InitIndex { idx })
        }
        _ => unreachable!("literal creation/init parser called with unsupported opcode"),
    }
}

pub(super) fn parse_init_prop_static_slot(
    op_pc: usize,
    bc: &[u8],
    pc: &mut usize,
    out: &[(usize, ParsedOp)],
) -> Result<ParsedOp, String> {
    let idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    let slot = u16::from_le_bytes([bc[*pc + 2], bc[*pc + 3]]);
    *pc += 4;
    let stack = simulate_block_stack(out).unwrap_or_default();
    let n = stack.len();
    let value_origin_admitted = matches!(
        stack.get(n.wrapping_sub(1)),
        Some(
            Origin::Local(_)
                | Origin::OwnedStringResult
                | Origin::FreshObjectLiteral
                | Origin::FreshArrayLiteral
                | Origin::ObjectProperty { .. }
                | Origin::DirectCallResult { .. }
                | Origin::Null
                | Origin::Other
        )
    );
    let receiver_on_stack = n >= 2 && matches!(stack[n - 2], Origin::FreshObjectLiteral);
    let receiver_home_slot = (n == 1)
        .then(|| fresh_object_literal_home_slot(out))
        .flatten();
    let receiver_in_home_slot = receiver_home_slot.is_some();
    if (receiver_on_stack || receiver_in_home_slot) && value_origin_admitted {
        Ok(ParsedOp::InitPropStaticObject {
            prop_idx: idx,
            slot,
            receiver_home_slot,
        })
    } else {
        let origin_detail =
            if std::env::var_os("CRUFT_LEJIT_INITPROP_STATIC_ORIGIN_PROBE").is_some() {
                let recent = out
                    .iter()
                    .rev()
                    .take(12)
                    .map(|(pc, op)| format!("{pc}:{op:?}"))
                    .collect::<Vec<_>>();
                format!(
                    " stack={:?} receiver={:?} value={:?} slot={} home={:?} recent={:?}",
                    stack,
                    stack.get(n.wrapping_sub(2)),
                    stack.get(n.wrapping_sub(1)),
                    slot,
                    receiver_home_slot,
                    recent
                )
            } else {
                String::new()
            };
        Err(format!(
            "InitPropStaticSlot at pc={op_pc}: only fresh-object static init with represented value domain admitted{origin_detail}"
        ))
    }
}

pub(super) fn parse_setprop_write(
    opcode: Op,
    op_pc: usize,
    bc: &[u8],
    pc: &mut usize,
    out: &mut Vec<(usize, ParsedOp)>,
    locals: &[LocalDescriptor],
) -> Result<ParsedOp, String> {
    let idx = u16::from_le_bytes([bc[*pc], bc[*pc + 1]]);
    *pc += 2;
    if matches!(bc.get(*pc).and_then(|b| op_from_byte(*b)), Some(Op::Pop)) {
        if let [.., (_, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::PushI32(raw_bool @ (0 | 1)))] =
            out.as_slice()
        {
            let receiver_slot = *receiver_slot;
            if local_is_entry_this_alias(locals, receiver_slot)
                && entry_this_object_payload_policy_enabled()
            {
                let value = *raw_bool != 0;
                out.pop();
                out.pop();
                *pc += 1;
                Ok(ParsedOp::SetThisPropBoolAndPop {
                    prop_idx: idx,
                    value,
                })
            } else {
                Ok(ParsedOp::SetPropOnObject(idx))
            }
        } else {
            parse_setprop_object_write(opcode, op_pc, idx, out)
        }
    } else {
        parse_setprop_object_write(opcode, op_pc, idx, out)
    }
}

fn parse_setprop_object_write(
    opcode: Op,
    op_pc: usize,
    idx: u16,
    out: &[(usize, ParsedOp)],
) -> Result<ParsedOp, String> {
    let recv_is_admitted_object = simulate_block_stack(out)
        .map(|st| {
            let n = st.len();
            n >= 2
                && matches!(
                    st[n - 2],
                    Origin::Local(_) | Origin::ThisObject | Origin::FreshObjectLiteral
                )
        })
        .unwrap_or(false)
        || matches!(
            out,
            [
                ..,
                (_, ParsedOp::LoadLocal(_) | ParsedOp::PushThis),
                (_, ParsedOp::LoadLocal(_))
            ]
        )
        || entry_this_const_branch_setprop_receiver_admitted(out);
    if recv_is_admitted_object {
        Ok(ParsedOp::SetPropOnObject(idx))
    } else {
        Err(format!(
            "{opcode:?} at pc={op_pc}: receiver not an admitted object (poisoned or computed receiver)"
        ))
    }
}

pub(super) fn parse_setindex_write(
    opcode: Op,
    op_pc: usize,
    out: &[(usize, ParsedOp)],
) -> Result<ParsedOp, String> {
    let op_name = if matches!(opcode, Op::SetIndexStrict) {
        "SetIndexStrict"
    } else {
        "SetIndex"
    };
    let recv_is_admitted_object = simulate_block_stack(out)
        .or_else(|| simulate_current_block_stack_suffix(out))
        .map(|st| {
            let n = st.len();
            n >= 3 && matches!(st[n - 3], Origin::Local(_) | Origin::ObjectProperty { .. })
        })
        .unwrap_or(false);
    if recv_is_admitted_object {
        Ok(ParsedOp::SetIndexOnObject)
    } else {
        let branch_joined_route = branch_joined_setindex_expression_payload_route(out, op_pc);
        if let (Some(route), Some(entry_payload)) = (
            branch_joined_route.as_ref(),
            branch_joined_setindex_entry_payload_hint(),
        ) {
            if route.true_branch_index_slot == Some(entry_payload.index_slot)
                && route.false_branch_index_slot == Some(entry_payload.index_slot)
            {
                Ok(ParsedOp::BranchJoinedSetIndexOnObject(entry_payload))
            } else {
                Err(format!(
                    "{op_name} at pc={op_pc}: branch-joined SetIndex entry payload index slot mismatch route={route:?} entry_payload={entry_payload:?}"
                ))
            }
        } else {
            let detail = if env_flag_truthy("CRUFT_OSR_TRACE") {
                let full = simulate_block_stack(out);
                let suffix = simulate_current_block_stack_suffix(out);
                let recent_start = out.len().saturating_sub(16);
                let recent = out[recent_start..]
                    .iter()
                    .map(|(pc, op)| format!("{pc}:{op:?}"))
                    .collect::<Vec<_>>()
                    .join(";");
                format!(
                    " full_stack={full:?} suffix_stack={suffix:?} branch_joined_setindex_route={branch_joined_route:?} recent_parsed=[{recent}]"
                )
            } else {
                String::new()
            };
            Err(format!(
                "{op_name} at pc={op_pc}: receiver not a direct local (poisoned or computed receiver){detail}"
            ))
        }
    }
}

pub(super) fn make_arrow_materialization_refusal(op_pc: usize, bc: &[u8]) -> String {
    let Some(bytes) = bc.get(op_pc + 1..op_pc + 3) else {
        return format!("MakeArrow at pc={op_pc}: truncated function constant operand");
    };
    let arrow_idx = u16::from_le_bytes([bytes[0], bytes[1]]);
    format!(
        "MakeArrow at pc={op_pc}: OSR region crosses synchronous arrow closure materialization constant={arrow_idx}; closure allocation/capture/this-cell state must be split before generated body admission next_receiver=P-LEJIT-ARROW-CLOSURE-MATERIALIZATION-BOUNDARY-NEUTRAL-ARRAY-TRANSFORM-2026-08-29"
    )
}

pub(super) fn unsupported_upvalue_opcode_refusal(
    opcode: Op,
    op_pc: usize,
    upvalue_slot: u16,
) -> String {
    format!(
        "first-cut JIT does not support op {:?} at pc={} upvalue_slot={}",
        opcode, op_pc, upvalue_slot
    )
}

pub(super) fn unsupported_opcode_refusal(opcode: Op, op_pc: usize) -> String {
    format!(
        "first-cut JIT does not support op {:?} at pc={}",
        opcode, op_pc
    )
}

pub(super) fn append_synthetic_forof_done_return(
    out: &mut Vec<(usize, ParsedOp)>,
    bytecode_len: usize,
    synthetic_forof_done_eof_return: bool,
    active_forof_done_target: Option<usize>,
) {
    if synthetic_forof_done_eof_return {
        out.push((bytecode_len, ParsedOp::ReturnUndef));
    } else if let Some(done_target) = active_forof_done_target {
        if done_target >= bytecode_len {
            out.push((done_target, ParsedOp::ReturnUndef));
        }
    }
}

pub(super) fn parse_store_upvalue_publication(
    opcode: Op,
    op_pc: usize,
    bc: &[u8],
    pc: usize,
    out: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    upvalue_slot: u16,
) -> Result<(ParsedOp, usize), String> {
    if let Some((arity, callee_slot, callee_name)) =
        stable_direct_call_return_upvalue_publication_source(out, locals)
    {
        if matches!(opcode, Op::StoreUpvalue) {
            let pop_pc = pc + 2;
            if bc.get(pop_pc).copied() == Some(Op::Pop as u8) {
                let resume_pc = pop_pc + 1;
                let parsed = match arity {
                    0 => ParsedOp::CallDirect0ValueStoreDead {
                        callee_slot,
                        upvalue_slot,
                        resume_pc: resume_pc as u32,
                    },
                    1 => ParsedOp::CallDirect1ValueStoreDead {
                        callee_slot,
                        upvalue_slot,
                        resume_pc: resume_pc as u32,
                    },
                    2 => ParsedOp::CallDirect2ValueStoreDead {
                        callee_slot,
                        upvalue_slot,
                        resume_pc: resume_pc as u32,
                    },
                    3 => ParsedOp::CallDirect3ValueStoreDead {
                        callee_slot,
                        upvalue_slot,
                        resume_pc: resume_pc as u32,
                    },
                    4 => ParsedOp::CallDirect4ValueStoreDead {
                        callee_slot,
                        upvalue_slot,
                        resume_pc: resume_pc as u32,
                    },
                    _ => {
                        return Err(format!(
                            "StoreUpvalue at pc={op_pc}: stable Call {arity} helper '{callee_name}' local_slot={callee_slot} result publication to captured upvalue_slot={upvalue_slot} requires nonnumeric captured-value writeback ABI"
                        ));
                    }
                };
                return Ok((parsed, resume_pc));
            } else {
                return Err(format!(
                    "StoreUpvalue at pc={op_pc}: stable Call {arity} helper '{callee_name}' local_slot={callee_slot} result publication to captured upvalue_slot={upvalue_slot} requires immediate dead Pop before bounded value-store lowering"
                ));
            }
        } else {
            return Err(format!(
                "StoreUpvalueRaw at pc={op_pc}: stable Call {arity} helper '{callee_name}' local_slot={callee_slot} result publication to captured upvalue_slot={upvalue_slot} requires nonnumeric captured-value writeback ABI"
            ));
        }
    }

    if matches!(opcode, Op::StoreUpvalue) {
        let pop_pc = pc + 2;
        if bc.get(pop_pc).copied() == Some(Op::Pop as u8)
            && matches!(out.last().map(|(_, op)| op), Some(ParsedOp::Dup))
        {
            let resume_pc = pop_pc + 1;
            return Ok((
                ParsedOp::ValueStoreDead {
                    upvalue_slot,
                    resume_pc: resume_pc as u32,
                },
                resume_pc,
            ));
        }
        if matches!(
            bc.get(pop_pc).and_then(|b| op_from_byte(*b)),
            Some(Op::LoadLocal)
        ) {
            let local_operand_pc = pop_pc + 1;
            let local_operand_end = local_operand_pc.checked_add(2).ok_or_else(|| {
                format!("StoreUpvalue at pc={op_pc}: delayed dead LoadLocal operand overflow")
            })?;
            if local_operand_end <= bc.len() {
                let delayed_dead_slot =
                    u16::from_le_bytes([bc[local_operand_pc], bc[local_operand_pc + 1]]);
                let delayed_pop_pc = local_operand_end;
                let delayed_dead_from_dup = out
                    .iter()
                    .rev()
                    .position(|(_, parsed)| {
                        matches!(
                            parsed,
                            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)
                                if *slot == delayed_dead_slot
                        )
                    })
                    .and_then(|rev_pos| {
                        let store_idx = out.len().checked_sub(1 + rev_pos)?;
                        store_idx.checked_sub(1)
                    })
                    .is_some_and(|prev_idx| {
                        matches!(out.get(prev_idx).map(|(_, op)| op), Some(ParsedOp::Dup))
                    });
                if bc.get(delayed_pop_pc).copied() == Some(Op::Pop as u8) && delayed_dead_from_dup {
                    let resume_pc = delayed_pop_pc + 1;
                    return Ok((
                        ParsedOp::ValueStoreKeep {
                            upvalue_slot,
                            resume_pc: resume_pc as u32,
                        },
                        resume_pc,
                    ));
                }
            }
        }
        if matches!(
            bc.get(pop_pc).and_then(|b| op_from_byte(*b)),
            Some(Op::Return | Op::ReturnUndef)
        ) && matches!(out.last().map(|(_, op)| op), Some(ParsedOp::Dup))
        {
            return Ok((
                ParsedOp::ValueStoreKeep {
                    upvalue_slot,
                    resume_pc: pop_pc as u32,
                },
                pop_pc,
            ));
        }
    }
    Err(format!(
        "StoreUpvalue at pc={op_pc}: non-call value publication to captured upvalue_slot={upvalue_slot} requires immediate dead Pop before bounded value-store lowering"
    ))
}

pub(super) fn immediate_deferred_callback_suffix(bc: &[u8], mut pc: usize) -> bool {
    if !matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::MakeArrow)
    ) {
        return false;
    }
    pc += 1 + Op::MakeArrow.operand_size();
    if !matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::CaptureLocal)
    ) {
        return false;
    }
    pc += 1 + Op::CaptureLocal.operand_size();
    if !matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::CaptureUpvalue)
    ) {
        return false;
    }
    pc += 1 + Op::CaptureUpvalue.operand_size();
    if !matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::CaptureLocal)
    ) {
        return false;
    }
    pc += 1 + Op::CaptureLocal.operand_size();
    matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Call))
}

pub(super) fn cold_error_throw_suffix(bc: &[u8], constants: &ConstantsPool, mut pc: usize) -> bool {
    if !matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::PushLiteral)
    ) {
        return false;
    }
    let Some(idx_bytes) = bc.get(pc + 1..pc + 3) else {
        return false;
    };
    let idx = u16::from_le_bytes([idx_bytes[0], idx_bytes[1]]);
    if !matches!(constants.get_literal(idx as u32), Some(Constant::String(_))) {
        return false;
    }
    pc += 1 + Op::PushLiteral.operand_size();

    if !matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::New)) {
        return false;
    }
    if bc.get(pc + 1).copied() != Some(1) {
        return false;
    }
    pc += 1 + Op::New.operand_size();

    matches!(bc.get(pc).and_then(|b| op_from_byte(*b)), Some(Op::Throw))
}

pub(super) fn validate_tdz_seed_strips(parsed: &[(usize, ParsedOp)]) -> Result<(), String> {
    for (seed_idx, (seed_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::TdzSeedLocal(slot) = *op else {
            continue;
        };
        let mut resolved = false;
        for (pc, later) in parsed.iter().skip(seed_idx + 1) {
            match *later {
                ParsedOp::LoadLocal(s) if s == slot => {
                    return Err(format!(
                        "PushTDZ seed at pc={seed_pc}: slot {slot} read before InitLocal at pc={pc}"
                    ));
                }
                ParsedOp::StoreLocal(s) if s == slot => {
                    return Err(format!(
                        "PushTDZ seed at pc={seed_pc}: slot {slot} ordinary StoreLocal before InitLocal at pc={pc}"
                    ));
                }
                ParsedOp::InitLocal(s) if s == slot => {
                    resolved = true;
                    break;
                }
                ParsedOp::ForOfFastNext { bind_slot, .. } if bind_slot == slot => {
                    resolved = true;
                    break;
                }
                ParsedOp::StableNumericUpvaluePreload { local_slot, .. } if local_slot == slot => {
                    resolved = true;
                    break;
                }
                ParsedOp::Return | ParsedOp::ReturnUndef => {

                    continue;
                }
                _ => {}
            }
        }
        if !resolved {

            continue;
        }
    }
    Ok(())
}

pub(super) fn parsed_op_reads_indexed_heap(op: &ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::InOwnedStringKeyOnObject
            | ParsedOp::SpectralCallReadMulAccumulate { .. }
    )
}

pub(super) fn entry_initialized_local_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut first_touch = std::collections::BTreeMap::<u16, &ParsedOp>::new();
    for (_, op) in parsed {
        match op {
            ParsedOp::LoadLocal(slot)
            | ParsedOp::StoreLocal(slot)
            | ParsedOp::InitLocal(slot)
            | ParsedOp::LocalUpdateNoResult { slot, .. } => {
                first_touch.entry(*slot).or_insert(op);
            }

            ParsedOp::TdzSeedLocal(_) => {}
            _ => {}
        }
    }
    first_touch
        .into_iter()
        .filter_map(|(slot, op)| {
            matches!(op, ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_)).then_some(slot)
        })
        .collect()
}

pub(super) fn remove_entry_initialized_receiver_guard_slots(
    parsed: &[(usize, ParsedOp)],
    receiver_slots: &mut Vec<u16>,
) {
    let entry_initialized_slots = entry_initialized_local_slots(parsed);
    receiver_slots.retain(|slot| !entry_initialized_slots.contains(slot));
}

pub(super) fn parse_bytecode_with_stable_callee_preloads(
    bc: &[u8],
    constants: &ConstantsPool,
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
    stable_callee_preload_slots: &std::collections::HashSet<u16>,
    stable_host_global_preload_slots: &std::collections::HashMap<
        u16,
        crate::ic_table::HostGlobalObjectKind,
    >,
    stable_host_object_preload_slots: &std::collections::HashMap<
        u16,
        crate::ic_table::HostNativeObjectKind,
    >,
    stable_object_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_numeric_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_string_upvalue_preload_slots: &std::collections::HashSet<u16>,
) -> Result<Vec<(usize, ParsedOp)>, String> {

    let mut stable_host_global_entries = stable_host_global_preload_slots
        .iter()
        .map(|(local_slot, object_kind)| (*local_slot, *object_kind))
        .collect::<Vec<_>>();
    stable_host_global_entries.sort_unstable_by_key(|(local_slot, _)| *local_slot);
    let mut out = stable_host_global_entries
        .into_iter()
        .map(|(local_slot, object_kind)| {
            (
                0,
                ParsedOp::StableHostGlobalObjectPreload {
                    upvalue_slot: u16::MAX,
                    local_slot,
                    object_kind,
                },
            )
        })
        .collect::<Vec<_>>();
    let mut local_i32_predicate_cmp_pcs = Vec::new();
    let mut pc = 0;
    let mut active_forof_done_target: Option<usize> = None;
    let mut synthetic_forof_done_eof_return = false;
    while pc < bc.len() {
        let op_pc = pc;
        let opcode = op_from_byte(bc[pc])
            .ok_or_else(|| format!("unknown opcode byte 0x{:02x} at pc={}", bc[pc], pc))?;
        pc += 1;
        let parsed = match opcode {
            Op::PushThis | Op::PushThisRaw => parse_entry_this_push(opcode, op_pc, bc, &mut pc)?,
            Op::LoadArg | Op::LoadLocal => {
                let parsed = parse_arg_or_local_load(opcode, bc, &mut pc);
                if let ParsedOp::LoadLocal(slot) = parsed {
                    if cold_forof_local_throw_suffix(bc, locals, slot, pc) {
                        pc += 1;
                        ParsedOp::ColdThrowDeopt {
                            resume_pc: op_pc as u32,
                        }
                    } else {
                        ParsedOp::LoadLocal(slot)
                    }
                } else {
                    parsed
                }
            }
            Op::LoadUpvalue => {
                let upvalue_slot = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                pc += 2;
                let Some(next_op) = bc.get(pc).and_then(|b| op_from_byte(*b)) else {
                    return Err(format!(
                        "LoadUpvalue at pc={op_pc}: missing following stable-callee preload store"
                    ));
                };
                trace_loadupvalue_successor(
                    next_op,
                    upvalue_slot,
                    stable_object_upvalue_preload_slots.contains(&upvalue_slot),
                    stable_string_upvalue_preload_slots.contains(&upvalue_slot),
                );
                if let Some(parsed) =
                    parse_stable_symbol_upvalue_index(next_op, op_pc, upvalue_slot, &mut pc)?
                {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_prefix(next_op, upvalue_slot, &out, &mut pc)
                {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_post_inc_store_dead(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_copy_dead(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_range_helper_predicate(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_relational_pair(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) = parse_local_captured_upvalue_lt(
                    next_op,
                    upvalue_slot,
                    &mut out,
                    &mut pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) = parse_local_captured_upvalue_scaled_lt(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut out,
                    &mut pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_affine_helper_const_compare(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                ) {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_affine_helper_zero_offset_predicate(
                        next_op,
                        upvalue_slot,
                        bc,
                        &mut pc,
                    )
                {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_affine_helper_predicate(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                ) {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_call1(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_call0(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_call1_bool_value_store_keep(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                ) {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_predicate_call2(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) = parse_captured_comment_directive_helper(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_affine_charcode_strict_eq(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_i32_store_dead(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_numeric_truthy_bitmask_keep_chain(
                        next_op,
                        upvalue_slot,
                        bc,
                        &mut pc,
                        op_pc,
                    )?
                {
                    parsed
                } else if let Some(parsed) =
                    parse_captured_upvalue_i32_predicate(next_op, upvalue_slot, bc, &mut pc)
                {
                    parsed
                } else if let Some(parsed) = parse_captured_upvalue_string_const_strict_eq(
                    next_op,
                    upvalue_slot,
                    bc,
                    constants,
                    &mut pc,
                ) {
                    parsed
                } else if consume_stable_callee_preload_jump(
                    next_op,
                    upvalue_slot,
                    stable_callee_preload_slots,
                    bc,
                    &mut out,
                    &mut pc,
                    op_pc,
                )? {
                    continue;
                } else if let Some(parsed) = parse_captured_upvalue_bool(next_op, upvalue_slot, pc)
                {
                    parsed
                } else if consume_stable_object_upvalue_dup_receiver_preload(
                    next_op,
                    upvalue_slot,
                    &mut out,
                    op_pc,
                )? {
                    continue;
                } else if consume_stable_object_upvalue_index_receiver_preload(
                    next_op,
                    upvalue_slot,
                    &mut out,
                    op_pc,
                )? {
                    continue;
                } else if consume_stable_object_upvalue_length_preload(
                    next_op,
                    upvalue_slot,
                    bc,
                    &mut out,
                    &mut pc,
                    op_pc,
                )? {
                    continue;
                } else if refuse_loadupvalue_local_route_away(
                    next_op,
                    upvalue_slot,
                    bc,
                    pc,
                    op_pc,
                    loadupvalue_call3_property_arg_materialization_shape(bc, pc),
                )? {
                    unreachable!("loadupvalue local route-away helper only returns false or Err")
                } else if let Some(parsed) =
                    parse_function_call_ignored_this_arg_upvalue(next_op, upvalue_slot, bc, pc)
                {
                    parsed
                } else {
                    if !matches!(next_op, Op::InitLocal | Op::StoreLocal) {
                        if consume_stable_object_upvalue_getprop_preload(
                            next_op,
                            upvalue_slot,
                            bc,
                            &mut out,
                            &mut pc,
                            op_pc,
                        )? {
                            continue;
                        } else {
                            parse_stable_string_upvalue_read_or_refuse(
                                next_op,
                                upvalue_slot,
                                stable_string_upvalue_preload_slots,
                                bc,
                                op_pc,
                            )?
                        }
                    } else if let Some(parsed) = parse_loadupvalue_store_stable_preload(
                        next_op,
                        upvalue_slot,
                        stable_callee_preload_slots,
                        stable_host_global_preload_slots,
                        stable_host_object_preload_slots,
                        stable_object_upvalue_preload_slots,
                        stable_numeric_upvalue_preload_slots,
                        stable_string_upvalue_preload_slots,
                        bc,
                        &mut pc,
                        op_pc,
                    )? {
                        parsed
                    } else {
                        unreachable!(
                            "store stable preload parser only receives InitLocal/StoreLocal"
                        )
                    }
                }
            }
            Op::LoadGlobal => parse_load_global(bc, constants, locals, &mut pc, op_pc)?,
            Op::PushUndef => ParsedOp::PushUndefined,
            Op::Void => ParsedOp::Void,
            Op::StoreLocal => {
                let s = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                pc += 2;
                if matches!(
                    out.last(),
                    Some((_, ParsedOp::StringConcatOwnedResult { left_slot }
                        | ParsedOp::StringConcatLocalValue { left_slot }
                        | ParsedOp::StringConcatLocalValuePreserveRight { left_slot })) if *left_slot != s
                ) {
                    return Err(format!(
                        "StoreLocal at pc={op_pc}: string concat/writeback destination slot {s} does not match left string local"
                    ));
                }
                ParsedOp::StoreLocal(s)
            }
            Op::InitLocal => {
                let s = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                pc += 2;
                ParsedOp::InitLocal(s)
            }
            Op::StoreGlobal => {
                let idx = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                pc += 2;
                match script_global_var_slot(constants, locals, idx) {
                    Some(slot) => ParsedOp::StoreScriptGlobalVar {
                        slot,
                        name_idx: idx,
                    },
                    None => {
                        return Err(format!(
                        "StoreGlobal at pc={op_pc}: {} not a script-global var alias (aliases: {})",
                        describe_constant_name(constants, idx),
                        describe_script_global_var_aliases(locals)
                    ))
                    }
                }
            }
            Op::ScriptGlobalBind => {
                let name_idx = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                let slot = u16::from_le_bytes([bc[pc + 2], bc[pc + 3]]);
                let mode = bc[pc + 4];
                pc += 5;
                if mode & SCRIPT_GLOBAL_BIND_DELETABLE == 0
                    && mode & !SCRIPT_GLOBAL_BIND_DELETABLE == SCRIPT_GLOBAL_BIND_ASSIGN
                    && slot != u16::MAX
                    && script_global_var_slot(constants, locals, name_idx) == Some(slot)
                {
                    ParsedOp::ScriptGlobalBindAssign { slot, name_idx }
                } else {
                    return Err(format!(
                        "ScriptGlobalBind at pc={op_pc}: unsupported normal-return effect form"
                    ));
                }
            }
            Op::PushI32 => {
                let n = i32::from_le_bytes([bc[pc], bc[pc + 1], bc[pc + 2], bc[pc + 3]]);
                pc += 4;
                ParsedOp::PushI32(n)
            }

            Op::PushTrue => {
                if boolean_literal_local_store_slot(bc, pc).is_some() {
                    ParsedOp::PushBooleanLiteral(true)
                } else {
                    ParsedOp::PushI32(1)
                }
            }
            Op::PushFalse => {
                if boolean_literal_local_store_slot(bc, pc).is_some() {
                    ParsedOp::PushBooleanLiteral(false)
                } else {
                    ParsedOp::PushI32(0)
                }
            }
            Op::PushTDZ => {
                let store_pc = pc;
                let next = op_from_byte(*bc.get(pc).ok_or_else(|| {
                    format!("PushTDZ at pc={op_pc}: missing following StoreLocal/InitLocal")
                })?)
                .ok_or_else(|| {
                    format!(
                        "PushTDZ at pc={op_pc}: unknown following opcode byte 0x{:02x}",
                        bc[pc]
                    )
                })?;
                pc += 1;
                if !matches!(next, Op::StoreLocal | Op::InitLocal) {
                    return Err(format!(
                        "PushTDZ at pc={op_pc}: expected StoreLocal/InitLocal seed, found {next:?} at pc={store_pc}"
                    ));
                }
                let slot = u16::from_le_bytes([
                    *bc.get(pc).ok_or_else(|| {
                        format!("PushTDZ at pc={op_pc}: missing StoreLocal/InitLocal slot low byte")
                    })?,
                    *bc.get(pc + 1).ok_or_else(|| {
                        format!(
                            "PushTDZ at pc={op_pc}: missing StoreLocal/InitLocal slot high byte"
                        )
                    })?,
                ]);
                pc += 2;
                ParsedOp::TdzSeedLocal(slot)
            }
            Op::PushConst | Op::PushLiteral => {
                parse_push_constant_like(opcode, constants, bc, &mut pc, op_pc)?
            }

            Op::GetProp | Op::GetArrayLengthDirect => {
                let idx = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                pc += 2;
                let key = parse_getprop_key(constants, idx, op_pc)?;
                if let Some(parsed) = parse_string_from_char_code_getprop(key, &mut out, op_pc)? {
                    parsed
                } else if let Some(parsed) = parse_global_this_getprop(key, idx, &out, op_pc)? {
                    parsed
                } else {
                    let receiver_origin =
                        parse_getprop_receiver_origin(&out, &stable_host_global_preload_slots);
                    if let Some(parsed) = parse_getprop_host_object_prop(receiver_origin, idx) {
                        parsed
                    } else if let Some(parsed) =
                        parse_getprop_methodish_prop(key, idx, receiver_origin, &out, op_pc)?
                    {
                        parsed
                    } else if let Some(parsed) = parse_entry_this_string_getprop(
                        key,
                        idx,
                        receiver_origin,
                        locals,
                        bc,
                        constants,
                        pc,
                        op_pc,
                    ) {
                        parsed
                    } else if let Some(parsed) = parse_getprop_ic_table_prop(key) {
                        parsed
                    } else {

                        parse_getprop_direct_local_fallback(
                            key,
                            idx,
                            receiver_origin,
                            locals,
                            bc,
                            constants,
                            pc,
                            op_pc,
                        )?
                    }
                }
            }

            Op::CallMethod | Op::TailCallMethod => {
                let n = bc[pc];
                pc += 1;
                let method_origin = parse_callmethod_origin(&out, n, op_pc);
                if let Some(parsed) =
                    parse_string_from_char_code_callmethod(method_origin, n, op_pc)?
                {
                    parsed
                } else if let Some(parsed) =
                    parse_primitive_owned_string_callmethod(constants, method_origin, n, op_pc)?
                {
                    parsed
                } else if let Some(parsed) = parse_regexp_literal_string_replace(constants, n, &out)
                {
                    parsed
                } else if let Some(parsed) =
                    parse_host_native_object_callmethod(constants, method_origin, n, op_pc)?
                {
                    parsed
                } else if let Some(parsed) =
                    parse_host_global_object_callmethod(constants, method_origin, n, &out, op_pc)?
                {
                    parsed
                } else if let Some(parsed) = parse_entry_this_object_callmethod(
                    constants,
                    method_origin,
                    n,
                    &out,
                    bc,
                    pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) = parse_object_property_callmethod(
                    constants,
                    method_origin,
                    n,
                    locals,
                    &out,
                    bc,
                    pc,
                    op_pc,
                )? {
                    parsed
                } else if let Some(parsed) =
                    parse_indexed_object_callmethod(method_origin, n, op_pc)?
                {
                    parsed
                } else {
                    parse_callmethod_ic_fallback(constants, n, &out, op_pc)?
                }
            }
            Op::GetPropSkipForMethod => {
                parse_getprop_skip_for_method(constants, bc, &mut pc, op_pc)?
            }
            Op::CallMethodIcCached => {
                let ihi_entry_idx = bc[pc];
                pc += 1;
                parse_callmethod_ic_cached(ihi_entry_idx, &out, op_pc)?
            }
            Op::Call | Op::TailCall => {
                let n = bc[pc];
                pc += 1;
                parse_call_or_tail(
                    n,
                    &out,
                    locals,
                    bc,
                    stable_callee_preload_slots,
                    stable_object_upvalue_preload_slots,
                    op_pc,
                )?
            }
            Op::New => {
                let n = bc[pc];
                pc += 1;
                parse_new_constructor(n, &out, locals, stable_callee_preload_slots, op_pc)?
            }
            Op::BitOr
            | Op::BitAnd
            | Op::BitXor
            | Op::BitNot
            | Op::Shl
            | Op::Shr
            | Op::UShr
            | Op::Mod
            | Op::ResetLocalCell
            | Op::TryEnter
            | Op::TryExit
            | Op::Nop
            | Op::Add
            | Op::PushNull
            | Op::Sub
            | Op::Neg
            | Op::Pos
            | Op::Not
            | Op::Mul
            | Op::Div
            | Op::ToNumeric
            | Op::Inc
            | Op::Dec
            | Op::Lt
            | Op::Le
            | Op::Gt
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::Dup
            | Op::Pop
            | Op::AddI64
            | Op::SubI64
            | Op::MulI64
            | Op::IncI64
            | Op::DecI64
            | Op::LtI64
            | Op::LeI64
            | Op::GtI64
            | Op::GeI64
            | Op::EqI64
            | Op::NeI64 => parse_simple_scalar_opcode(opcode, &out, bc, &mut pc, op_pc)?,
            Op::RequireObjectCoercible => match out.last() {

                Some((_, ParsedOp::LoadLocal(slot))) => {
                    ParsedOp::RequireObjectCoercibleLocal(*slot)
                }
                _ => {
                    return Err(format!(
                        "RequireObjectCoercible at pc={op_pc} lacks an adjacent local receiver"
                    ));
                }
            },
            Op::ToPropertyKey => match out.last() {
                Some((_, ParsedOp::LoadLocal(slot))) => ParsedOp::ToPropertyKeyLocal(*slot),
                _ => {
                    return Err(format!(
                        "ToPropertyKey at pc={op_pc} lacks an adjacent local key"
                    ));
                }
            },
            Op::Jump => {
                let disp = i32::from_le_bytes([bc[pc], bc[pc + 1], bc[pc + 2], bc[pc + 3]]);
                pc += 4;
                let target = (pc as i32 + disp) as usize;
                if target < op_pc {
                    if let Some(done_target) = active_forof_done_target {
                        if pc <= done_target && done_target <= bc.len() {
                            pc = done_target;
                            active_forof_done_target = None;
                            synthetic_forof_done_eof_return = done_target == bc.len();
                        }
                    }
                }
                ParsedOp::Jump(target)
            }
            Op::JumpIfTrue | Op::JumpIfFalse => {
                let jump = parse_conditional_relative_jump(opcode, bc, &mut pc);
                if matches!(opcode, Op::JumpIfFalse)
                    && matches!(out.last(), Some((_, ParsedOp::StrictNe)))
                {
                    if let ParsedOp::JumpIfFalse(normal_target) = jump {
                        if let Some(cold_branch) =
                            cold_dynamic_method_call_branch_deopt(bc, pc, normal_target).or_else(
                                || cold_strict_mismatch_suffix_deopt(bc, pc, normal_target),
                            )
                        {
                            pc = normal_target;
                            cold_branch
                        } else {
                            ParsedOp::JumpIfFalse(normal_target)
                        }
                    } else {
                        jump
                    }
                } else {
                    jump
                }
            }
            Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep => {
                let operand_len = if matches!(opcode, Op::LocalI32PredicateJumpKeep) {
                    14
                } else {
                    13
                };
                let Some(bytes) = bc.get(pc..pc + operand_len) else {
                    return Err(format!(
                        "{opcode:?} at pc={op_pc}: truncated carrier operands"
                    ));
                };
                let local_slot = u16::from_le_bytes([bytes[0], bytes[1]]);
                let rhs = i32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
                let cmp_op = op_from_byte(bytes[6]).ok_or_else(|| {
                    format!(
                        "{opcode:?} at pc={op_pc}: invalid cmp opcode byte 0x{:02x}",
                        bytes[6]
                    )
                })?;
                let jump_op = op_from_byte(bytes[8]).ok_or_else(|| {
                    format!(
                        "{opcode:?} at pc={op_pc}: invalid jump opcode byte 0x{:02x}",
                        bytes[8]
                    )
                })?;
                let disp = i32::from_le_bytes([bytes[9], bytes[10], bytes[11], bytes[12]]);
                pc += operand_len;

                let cmp = match cmp_op {
                    Op::StrictEq => ParsedOp::StrictEq,
                    Op::StrictNe => ParsedOp::StrictNe,
                    Op::Lt => ParsedOp::Lt,
                    Op::Gt => ParsedOp::Gt,
                    Op::Le => ParsedOp::Le,
                    Op::Ge => ParsedOp::Ge,
                    _ => {
                        return Err(format!(
                            "{opcode:?} at pc={op_pc}: unsupported cmp opcode {cmp_op:?}"
                        ));
                    }
                };

                let jump_base_pc = op_pc + 14;
                let target = (jump_base_pc as i32 + disp) as usize;
                let jump = match jump_op {
                    Op::JumpIfTrue => ParsedOp::JumpIfTrue(target),
                    Op::JumpIfFalse => ParsedOp::JumpIfFalse(target),
                    Op::JumpIfTrueKeep => ParsedOp::JumpIfTrueKeep(target),
                    Op::JumpIfFalseKeep => ParsedOp::JumpIfFalseKeep(target),
                    _ => {
                        return Err(format!(
                            "{opcode:?} at pc={op_pc}: unsupported jump opcode {jump_op:?}"
                        ));
                    }
                };

                out.push((op_pc, ParsedOp::LoadLocal(local_slot)));
                out.push((op_pc + 3, ParsedOp::PushI32(rhs)));
                out.push((op_pc + 8, cmp));
                out.push((op_pc + 9, jump));
                local_i32_predicate_cmp_pcs.push(op_pc + 8);
                if matches!(opcode, Op::LocalI32PredicateJumpKeep) {
                    out.push((op_pc + 14, ParsedOp::Pop));
                }
                continue;
            }
            Op::LocalRelationalJump => {
                let Some(bytes) = bc.get(pc..pc + 11) else {
                    return Err(format!(
                        "LocalRelationalJump at pc={op_pc}: truncated carrier operands"
                    ));
                };
                let lhs_slot = u16::from_le_bytes([bytes[0], bytes[1]]);
                let rhs_slot = u16::from_le_bytes([bytes[2], bytes[3]]);
                let cmp_op = op_from_byte(bytes[4]).ok_or_else(|| {
                    format!(
                        "LocalRelationalJump at pc={op_pc}: invalid cmp opcode byte 0x{:02x}",
                        bytes[4]
                    )
                })?;
                let jump_op = op_from_byte(bytes[5]).ok_or_else(|| {
                    format!(
                        "LocalRelationalJump at pc={op_pc}: invalid jump opcode byte 0x{:02x}",
                        bytes[5]
                    )
                })?;
                let disp = i32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]);
                pc += 11;

                let cmp = match cmp_op {
                    Op::Lt => ParsedOp::Lt,
                    Op::Gt => ParsedOp::Gt,
                    Op::Le => ParsedOp::Le,
                    Op::Ge => ParsedOp::Ge,
                    _ => {
                        return Err(format!(
                            "LocalRelationalJump at pc={op_pc}: unsupported cmp opcode {cmp_op:?}"
                        ));
                    }
                };
                let target = (pc as i32 + disp) as usize;
                let jump = match jump_op {
                    Op::JumpIfTrue => ParsedOp::JumpIfTrue(target),
                    Op::JumpIfFalse => ParsedOp::JumpIfFalse(target),
                    _ => {
                        return Err(format!(
                            "LocalRelationalJump at pc={op_pc}: unsupported jump opcode {jump_op:?}"
                        ));
                    }
                };

                out.push((op_pc, ParsedOp::LoadLocal(lhs_slot)));
                out.push((op_pc + 3, ParsedOp::LoadLocal(rhs_slot)));
                out.push((op_pc + 6, cmp));
                out.push((op_pc + 7, jump));
                continue;
            }
            Op::IncLocalNoResult | Op::DecLocalNoResult => {
                let Some(bytes) = bc.get(pc..pc + 2) else {
                    return Err(format!(
                        "{opcode:?} at pc={op_pc}: truncated local-slot operand"
                    ));
                };
                let slot = u16::from_le_bytes([bytes[0], bytes[1]]);
                pc += 2;
                out.push((
                    op_pc,
                    ParsedOp::LocalUpdateNoResult {
                        slot,
                        increment: matches!(opcode, Op::IncLocalNoResult),
                    },
                ));
                continue;
            }
            Op::IncLocalNoResultJump | Op::DecLocalNoResultJump => {
                let Some(bytes) = bc.get(pc..pc + 7) else {
                    return Err(format!(
                        "{opcode:?} at pc={op_pc}: truncated carrier operands"
                    ));
                };
                let slot = u16::from_le_bytes([bytes[0], bytes[1]]);
                if op_from_byte(bytes[2]) != Some(Op::Jump) {
                    return Err(format!(
                        "{opcode:?} at pc={op_pc}: invalid embedded jump opcode byte 0x{:02x}",
                        bytes[2]
                    ));
                }
                let disp = i32::from_le_bytes([bytes[3], bytes[4], bytes[5], bytes[6]]);
                pc += 7;
                let target = (pc as i32 + disp) as usize;
                out.push((
                    op_pc,
                    ParsedOp::LocalUpdateNoResult {
                        slot,
                        increment: matches!(opcode, Op::IncLocalNoResultJump),
                    },
                ));
                out.push((op_pc, ParsedOp::Jump(target)));
                continue;
            }
            Op::LocalI32AddStorePop | Op::LocalI32AddStorePopJump => {
                let operand_len = if matches!(opcode, Op::LocalI32AddStorePopJump) {
                    18
                } else {
                    13
                };
                let Some(bytes) = bc.get(pc..pc + operand_len) else {
                    return Err(format!(
                        "{opcode:?} at pc={op_pc}: truncated carrier operands"
                    ));
                };
                let local_slot = u16::from_le_bytes([bytes[0], bytes[1]]);
                let rhs = i32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
                let store_slot = u16::from_le_bytes([bytes[6], bytes[7]]);
                pc += operand_len;

                out.push((op_pc, ParsedOp::LoadLocal(local_slot)));
                out.push((op_pc + 3, ParsedOp::PushI32(rhs)));
                out.push((op_pc + 8, ParsedOp::Add));
                out.push((op_pc + 9, ParsedOp::Dup));
                out.push((op_pc + 10, ParsedOp::StoreLocal(store_slot)));
                out.push((op_pc + 13, ParsedOp::Pop));

                if matches!(opcode, Op::LocalI32AddStorePopJump) {
                    let jump_op = op_from_byte(bytes[13]).ok_or_else(|| {
                        format!(
                            "LocalI32AddStorePopJump at pc={op_pc}: invalid jump opcode byte 0x{:02x}",
                            bytes[13]
                        )
                    })?;
                    if !matches!(jump_op, Op::Jump) {
                        return Err(format!(
                            "LocalI32AddStorePopJump at pc={op_pc}: unsupported jump opcode {jump_op:?}"
                        ));
                    }
                    let disp = i32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
                    let target = (pc as i32 + disp) as usize;
                    out.push((op_pc + 14, ParsedOp::Jump(target)));
                }
                continue;
            }
            Op::ToNumberIndexCall => parse_to_number_index_call(op_pc)?,
            Op::JumpIfFalseKeep | Op::JumpIfTrueKeep => {
                parse_conditional_relative_jump(opcode, bc, &mut pc)
            }
            Op::ForOfFastNext => {
                let Some(bytes) = bc.get(pc..pc + 10) else {
                    return Err(format!(
                        "ForOfFastNext at pc={op_pc}: truncated iterator-step operands"
                    ));
                };
                let iter_slot = u16::from_le_bytes([bytes[0], bytes[1]]);
                let bind_slot = u16::from_le_bytes([bytes[2], bytes[3]]);
                let done_offset = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                let next_iter_offset = i16::from_le_bytes([bytes[8], bytes[9]]);
                pc += 10;
                let done_target = (pc as i64 + done_offset as i64) as usize;
                let next_iter_target = (pc as i64 + next_iter_offset as i64) as usize;
                if next_iter_target > pc && next_iter_target <= bc.len() {
                    pc = next_iter_target;
                    active_forof_done_target = Some(done_target);
                }
                ParsedOp::ForOfFastNext {
                    iter_slot,
                    bind_slot,
                    done_target,
                    next_iter_target,
                }
            }
            Op::Instanceof => parse_instanceof(&out, op_pc)?,
            Op::Throw => ParsedOp::ThrowValue,
            Op::Return | Op::ReturnUndef => parse_return_opcode(opcode),

            Op::GetPropOnObject => parse_getprop_on_object(bc, &mut pc),

            Op::GetIndex => parse_getindex(&mut out, bc, pc, locals, op_pc)?,
            Op::In => parse_in_operator(&mut out, op_pc)?,
            Op::NewObject | Op::NewObjectWithCapacity | Op::NewArray | Op::InitIndex => {
                parse_literal_creation_or_init_index(opcode, op_pc, bc, &mut pc)?
            }
            Op::InitPropStaticSlot => parse_init_prop_static_slot(op_pc, bc, &mut pc, &out)?,
            Op::SetProp | Op::SetPropStrict => {
                parse_setprop_write(opcode, op_pc, bc, &mut pc, &mut out, locals)?
            }
            Op::SetIndex | Op::SetIndexStrict => parse_setindex_write(opcode, op_pc, &out)?,
            other => {
                if matches!(
                    other,
                    Op::StoreUpvalue | Op::StoreUpvalueRaw | Op::DeleteUpvalue
                ) {
                    let upvalue_slot = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
                    if matches!(other, Op::StoreUpvalue | Op::StoreUpvalueRaw) {
                        let (parsed, next_pc) = parse_store_upvalue_publication(
                            other,
                            op_pc,
                            bc,
                            pc,
                            &out,
                            locals,
                            upvalue_slot,
                        )?;
                        pc = next_pc;
                        out.push((op_pc, parsed));
                        continue;
                    } else {
                        return Err(unsupported_upvalue_opcode_refusal(
                            other,
                            op_pc,
                            upvalue_slot,
                        ));
                    }
                }
                if matches!(other, Op::MakeArrow) {
                    return Err(make_arrow_materialization_refusal(op_pc, bc));
                }
                return Err(unsupported_opcode_refusal(other, op_pc));
            }
        };
        out.push((op_pc, parsed));
    }
    append_synthetic_forof_done_return(
        &mut out,
        bc.len(),
        synthetic_forof_done_eof_return,
        active_forof_done_target,
    );
    normalize_local_i32_predicate_cmp_backedges(&mut out, &local_i32_predicate_cmp_pcs);
    apply_post_parse_rewrites(&mut out, constants, locals)?;
    Ok(out)
}

pub(super) fn normalize_local_i32_predicate_cmp_backedges(
    parsed: &mut [(usize, ParsedOp)],
    local_i32_predicate_cmp_pcs: &[usize],
) {
    for (jump_pc, op) in parsed {
        let ParsedOp::Jump(target) = op else {
            continue;
        };
        if *target < *jump_pc && local_i32_predicate_cmp_pcs.contains(target) {
            *target -= 8;
        }
    }
}
