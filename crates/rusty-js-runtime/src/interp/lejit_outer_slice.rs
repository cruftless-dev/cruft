
use super::bytecode_utils::{
    compute_loop_region, direct_live_in_load_slots_until, instruction_pcs, jump_target_at,
    local_operand_at, next_pc_after, normalize_outer_slice_bytecode, op_at_pc, op_trace_detail,
    op_window_trace, osr_outer_slice_length_guard_op, post_loop_direct_load_local_slots,
};
use super::lejit_direct_call_helpers::stable_preload_direct_call_leaf_for_proto_at_callsite;
use super::lejit_env::{
    osr_site135_compact_outer_continuation_execute_probe, osr_site135_suffix_binding_trace,
};
use super::lejit_osr_preload::rewrite_coordinates::RewritePcMap;
use super::lejit_osr_types::{
    osr_scalar_storeback_jitfn_arity_supported, OsrCompactFrameReceiverMetadata,
    OsrStableCalleePreload, OsrStableObjectUpvaluePreload,
};
use super::osr_admission::{enclosing_loop_regions_for_slice, slice_local_flow_event_trace};
use super::runtime_env::cruft_env_var;
use super::runtime_types::value_kind_name;
use super::{Frame, Runtime};
use crate::value::{InternalKind, Value};
use rusty_js_bytecode::op::Op;
use std::cell::RefCell;
use std::collections::HashMap;

pub(super) fn outer_slice_stable_preload_direct_call_leaf_specs(
    rt: &Runtime,
    frame: &Frame<'_>,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    stable_callee_preloads: &[OsrStableCalleePreload],
    stable_object_upvalue_preloads: &[OsrStableObjectUpvaluePreload],
) -> Vec<rusty_js_jit::DirectCallLeafSpec> {
    let mut direct_call_leaf_specs = Vec::new();
    for preload in stable_callee_preloads {
        let object = rt.obj(preload.callee_id);
        let InternalKind::Closure(callee) = &object.internal_kind else {
            continue;
        };
        if callee.is_arrow
            || callee.proto.is_class_constructor
            || callee.proto.is_async
            || callee.proto.is_generator
            || callee.jit_disabled.get()
        {
            continue;
        }
        let Some(leaf) = stable_preload_direct_call_leaf_for_proto_at_callsite(
            &callee.proto,
            proto.bytecode.as_slice(),
            preload.local_slot,
            frame,
        ) else {
            continue;
        };
        direct_call_leaf_specs.push(rusty_js_jit::DirectCallLeafSpec {
            callee_slot: preload.local_slot,
            leaf,
        });
    }
    for preload in stable_object_upvalue_preloads {
        let object = rt.obj(preload.object_id);
        let InternalKind::Closure(callee) = &object.internal_kind else {
            continue;
        };
        if callee.is_arrow
            || callee.proto.is_class_constructor
            || callee.proto.is_async
            || callee.proto.is_generator
            || callee.jit_disabled.get()
        {
            continue;
        }
        let Some(leaf) = stable_preload_direct_call_leaf_for_proto_at_callsite(
            &callee.proto,
            proto.bytecode.as_slice(),
            preload.local_slot,
            frame,
        ) else {
            continue;
        };
        if direct_call_leaf_specs
            .iter()
            .any(|spec| spec.callee_slot == preload.local_slot && spec.leaf == leaf)
        {
            continue;
        }
        direct_call_leaf_specs.push(rusty_js_jit::DirectCallLeafSpec {
            callee_slot: preload.local_slot,
            leaf,
        });
    }
    direct_call_leaf_specs
}

fn parse_flow_local_event(event: &str, op: &str) -> Option<(usize, usize)> {
    let mut parts = event.split(':');
    let pc = parts.next()?.parse::<usize>().ok()?;
    if parts.next()? != op {
        return None;
    }
    let slot = parts.next()?.parse::<usize>().ok()?;
    Some((pc, slot))
}
fn parse_flow_load_slot_event(event: &str) -> Option<(usize, usize)> {
    let mut parts = event.split(':');
    let pc = parts.next()?.parse::<usize>().ok()?;
    if !matches!(parts.next()?, "LoadLocal" | "LoadArg") {
        return None;
    }
    let slot = parts.next()?.parse::<usize>().ok()?;
    Some((pc, slot))
}
fn parse_flow_pc_event(event: &str, op: &str) -> Option<usize> {
    let mut parts = event.split(':');
    let pc = parts.next()?.parse::<usize>().ok()?;
    (parts.next()? == op).then_some(pc)
}
fn parse_flow_length_guard_event(event: &str) -> Option<usize> {
    let mut parts = event.split(':');
    let pc = parts.next()?.parse::<usize>().ok()?;
    matches!(
        parts.next()?,
        "GetProp" | "GetPropOnObject" | "GetPropSkipForMethod" | "GetArrayLengthDirect"
    )
    .then_some(pc)
}
pub(super) fn flow_event_outer_slice_contract_candidate(
    events: &[String],
    outer_site_pc: usize,
    outer_entry_pc: usize,
    outer_end_pc: usize,
) -> Option<OsrOuterSliceContractCandidate> {
    let mut outer_induction_slot = None;
    let mut bound_receiver_slot = None;
    let mut inner_induction_slot = None;
    let mut inner_guard_pc = None;
    let mut inner_read_receiver_slot = None;
    let mut inner_read_pc = None;
    let mut accumulator_slot = None;
    let mut accumulator_store_pc = None;
    let mut final_write_pc = None;
    let mut final_write_resume_pc = None;
    let mut write_receiver_slot = None;
    let mut inner_backedge_pc = None;

    for window in events.windows(4) {
        if let (
            Some((guard_pc, index_slot)),
            Some((_receiver_pc, receiver_slot)),
            Some(_get_pc),
            Some(_jump_pc),
        ) = (
            parse_flow_load_slot_event(&window[0]),
            parse_flow_load_slot_event(&window[1]),
            parse_flow_length_guard_event(&window[2]),
            parse_flow_pc_event(&window[3], "JumpIfFalse"),
        ) {
            if guard_pc == outer_entry_pc {
                outer_induction_slot = Some(index_slot);
                bound_receiver_slot = Some(receiver_slot);
            } else {
                inner_induction_slot = Some(index_slot);
                inner_guard_pc = Some(guard_pc);
            }
        }
        if let (Some((read_pc, receiver_slot)), Some((_index_pc, index_slot)), Some(get_pc)) = (
            parse_flow_local_event(&window[0], "LoadLocal"),
            parse_flow_local_event(&window[1], "LoadLocal"),
            parse_flow_pc_event(&window[2], "GetIndex"),
        ) {
            if Some(index_slot) == inner_induction_slot {
                inner_read_receiver_slot = Some(receiver_slot);
                inner_read_pc = Some(get_pc);
                let _ = read_pc;
            }
        }
    }

    for window in events.windows(2) {
        if let (Some(read_pc), Some((store_pc, slot))) = (
            inner_read_pc,
            parse_flow_local_event(&window[1], "StoreLocal"),
        ) {
            if parse_flow_pc_event(&window[0], "GetIndex") == Some(read_pc) {
                accumulator_store_pc = Some(store_pc);
                accumulator_slot = Some(slot);
            }
        }
        if let Some(pc) = parse_flow_pc_event(&window[0], "Jump") {
            if pc != outer_site_pc {
                inner_backedge_pc = Some(pc);
            }
        }
    }

    for window in events.windows(4) {
        if let (
            Some((receiver_pc, receiver_slot)),
            Some((_index_pc, index_slot)),
            Some((_value_pc, value_slot)),
            Some(write_pc),
        ) = (
            parse_flow_local_event(&window[0], "LoadLocal"),
            parse_flow_local_event(&window[1], "LoadLocal"),
            parse_flow_local_event(&window[2], "LoadLocal"),
            parse_flow_pc_event(&window[3], "SetIndexStrict")
                .or_else(|| parse_flow_pc_event(&window[3], "SetIndex")),
        ) {
            if Some(index_slot) == outer_induction_slot && Some(value_slot) == accumulator_slot {
                write_receiver_slot = Some(receiver_slot);
                final_write_pc = Some(write_pc);
                final_write_resume_pc = Some(write_pc + 2);
                let _ = receiver_pc;
            }
        }
    }

    if inner_read_receiver_slot? != bound_receiver_slot? {
        return None;
    }
    Some(OsrOuterSliceContractCandidate {
        bound_receiver_slot: bound_receiver_slot?,
        write_receiver_slot: write_receiver_slot?,
        outer_induction_slot: outer_induction_slot?,
        inner_induction_slot: inner_induction_slot?,
        accumulator_slot: accumulator_slot?,
        inner_read_receiver_slot: inner_read_receiver_slot?,
        outer_guard_pc: outer_entry_pc,
        inner_guard_pc: inner_guard_pc?,
        inner_read_pc: inner_read_pc?,
        accumulator_store_pc: accumulator_store_pc?,
        final_write_pc: final_write_pc?,
        final_write_resume_pc: final_write_resume_pc?,
        inner_backedge_pc: inner_backedge_pc?,
        outer_backedge_pc: outer_site_pc,
        outer_exit_pc: outer_end_pc,
    })
}
#[derive(Debug, Clone)]
pub(super) struct OsrCallResultIndexedReadReceiverCarrier {
    pub(super) bound_receiver_slot: Option<usize>,
    pub(super) outer_induction_slot: usize,
    pub(super) inner_induction_slot: usize,
    pub(super) inner_guard_pc: usize,
    pub(super) call_pc: usize,
    pub(super) call_arg_slots: Vec<usize>,
    pub(super) inner_read_receiver_slot: Option<usize>,
    pub(super) inner_read_pc: usize,
    pub(super) accumulator_store_pc: usize,
    pub(super) accumulator_slot: usize,
    pub(super) write_receiver_slot: usize,
    pub(super) final_write_pc: usize,
}
#[derive(Debug, Clone)]
pub(super) struct OsrCallResultIndexedReadMaterializationContinuation {
    pub(super) index_slot: usize,
    pub(super) inner_read_pc: usize,
    pub(super) accumulator_store_pc: usize,
    pub(super) accumulator_slot: usize,
}
pub(super) fn flow_event_call_result_indexed_read_receiver_carrier(
    events: &[String],
    outer_entry_pc: usize,
    outer_end_pc: usize,
) -> Option<OsrCallResultIndexedReadReceiverCarrier> {
    let mut outer_induction_slot = None;
    let mut bound_receiver_slot = None;
    let mut inner_induction_slot = None;
    let mut inner_guard_pc = None;
    for window in events.windows(4) {
        if let (
            Some((guard_pc, index_slot)),
            Some((_receiver_pc, receiver_slot)),
            Some(_get_pc),
            Some(_jump_pc),
        ) = (
            parse_flow_load_slot_event(&window[0]),
            parse_flow_load_slot_event(&window[1]),
            parse_flow_length_guard_event(&window[2]),
            parse_flow_pc_event(&window[3], "JumpIfFalse"),
        ) {
            if guard_pc == outer_entry_pc {
                outer_induction_slot = Some(index_slot);
                bound_receiver_slot = Some(receiver_slot);
            } else if guard_pc > outer_entry_pc {
                inner_induction_slot = Some(index_slot);
                inner_guard_pc = Some(guard_pc);
            }
        }
    }
    for window in events.windows(2) {
        if let (Some((guard_pc, slot)), Some(jump_pc)) = (
            parse_flow_load_slot_event(&window[0]),
            parse_flow_pc_event(&window[1], "JumpIfFalse"),
        ) {
            if guard_pc == outer_entry_pc {
                outer_induction_slot = Some(slot);
            } else if jump_pc < outer_end_pc {
                inner_induction_slot = Some(slot);
                inner_guard_pc = Some(guard_pc);
            }
        }
    }

    let outer_induction_slot = outer_induction_slot?;
    let inner_induction_slot = inner_induction_slot?;
    let inner_guard_pc = inner_guard_pc?;
    let mut call_pc = None;
    let mut call_event_index = None;
    for (event_index, event) in events.iter().enumerate() {
        let Some(pc) = parse_flow_pc_event(event, "Call") else {
            continue;
        };
        if pc > inner_guard_pc && pc < outer_end_pc {
            call_pc = Some(pc);
            call_event_index = Some(event_index);
            break;
        }
    }
    let call_pc = call_pc?;
    let call_event_index = call_event_index?;
    let mut call_arg_slots = Vec::new();
    for event in events[..call_event_index].iter().rev() {
        if parse_flow_pc_event(event, "JumpIfFalse").is_some()
            || parse_flow_pc_event(event, "Jump").is_some()
        {
            break;
        }
        if let Some((_pc, slot)) = parse_flow_load_slot_event(event) {
            call_arg_slots.push(slot);
        }
    }
    call_arg_slots.reverse();

    let mut inner_read_pc = None;
    let mut inner_read_receiver_slot = None;
    let mut accumulator_store_pc = None;
    let mut accumulator_slot = None;
    for window in events.windows(4) {
        if let (
            Some((_receiver_pc, receiver_slot)),
            Some((_index_pc, index_slot)),
            Some(get_pc),
            Some((store_pc, slot)),
        ) = (
            parse_flow_load_slot_event(&window[0]),
            parse_flow_load_slot_event(&window[1]),
            parse_flow_pc_event(&window[2], "GetIndex"),
            parse_flow_local_event(&window[3], "StoreLocal"),
        ) {
            if index_slot == inner_induction_slot && get_pc > call_pc {
                inner_read_receiver_slot = Some(receiver_slot);
                inner_read_pc = Some(get_pc);
                accumulator_store_pc = Some(store_pc);
                accumulator_slot = Some(slot);
                break;
            }
        }
    }

    let accumulator_slot = accumulator_slot?;
    let mut write_receiver_slot = None;
    let mut final_write_pc = None;
    for window in events.windows(4) {
        if let (
            Some((_receiver_pc, receiver_slot)),
            Some((_index_pc, index_slot)),
            Some((_value_pc, value_slot)),
            Some(write_pc),
        ) = (
            parse_flow_load_slot_event(&window[0]),
            parse_flow_load_slot_event(&window[1]),
            parse_flow_load_slot_event(&window[2]),
            parse_flow_pc_event(&window[3], "SetIndexStrict")
                .or_else(|| parse_flow_pc_event(&window[3], "SetIndex")),
        ) {
            if index_slot == outer_induction_slot && value_slot == accumulator_slot {
                write_receiver_slot = Some(receiver_slot);
                final_write_pc = Some(write_pc);
                break;
            }
        }
    }

    Some(OsrCallResultIndexedReadReceiverCarrier {
        bound_receiver_slot,
        outer_induction_slot,
        inner_induction_slot,
        inner_guard_pc,
        call_pc,
        call_arg_slots,
        inner_read_receiver_slot,
        inner_read_pc: inner_read_pc?,
        accumulator_store_pc: accumulator_store_pc?,
        accumulator_slot,
        write_receiver_slot: write_receiver_slot?,
        final_write_pc: final_write_pc?,
    })
}
pub(super) fn call_result_factor_indexed_read_continuation_contract(
    bytecode: &[u8],
    outer_site_pc: usize,
    outer_entry_pc: usize,
    outer_end_pc: usize,
) -> Option<OsrCallResultIndexedReadReceiverCarrier> {
    let pcs = instruction_pcs(bytecode, outer_entry_pc, outer_end_pc);
    let outer_induction_slot = local_operand_at(bytecode, outer_entry_pc, Op::LoadLocal)?;
    let outer_guard_get_pc = pcs
        .iter()
        .copied()
        .find(|pc| osr_outer_slice_length_guard_op(op_at_pc(bytecode, *pc)))?;
    let (outer_guard_index_slot, bound_receiver_slot) =
        load_local_pair_before(bytecode, &pcs, outer_guard_get_pc)?;
    if outer_guard_index_slot != outer_induction_slot {
        return None;
    }
    let outer_guard_jump_pc = next_pc_after(bytecode, outer_guard_get_pc)?;
    if jump_target_at(bytecode, outer_guard_jump_pc, Op::JumpIfFalse)? != outer_end_pc {
        return None;
    }

    let mut inner_entry_pc = None;
    let mut inner_end_pc = None;
    for pc in pcs.iter().copied() {
        if pc == outer_site_pc {
            continue;
        }
        if op_at_pc(bytecode, pc) == Some(Op::Jump) {
            if let Some((entry_pc, end_pc)) = compute_loop_region(bytecode, pc) {
                if outer_entry_pc < entry_pc && end_pc < outer_end_pc {
                    inner_entry_pc = Some(entry_pc);
                    inner_end_pc = Some(end_pc);
                    break;
                }
            }
        }
    }
    let inner_entry_pc = inner_entry_pc?;
    let inner_end_pc = inner_end_pc?;
    let inner_pcs = instruction_pcs(bytecode, inner_entry_pc, inner_end_pc);
    let inner_induction_slot = local_operand_at(bytecode, inner_entry_pc, Op::LoadLocal)?;
    let inner_guard_get_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| osr_outer_slice_length_guard_op(op_at_pc(bytecode, *pc)))?;
    let (inner_guard_index_slot, _inner_bound_receiver_slot) =
        load_local_pair_before(bytecode, &inner_pcs, inner_guard_get_pc)?;
    if inner_guard_index_slot != inner_induction_slot {
        return None;
    }
    let inner_guard_jump_pc = next_pc_after(bytecode, inner_guard_get_pc)?;
    if jump_target_at(bytecode, inner_guard_jump_pc, Op::JumpIfFalse)? != inner_end_pc {
        return None;
    }

    let call_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| op_at_pc(bytecode, *pc) == Some(Op::Call))?;
    let mut call_arg_slots = Vec::new();
    for pc in inner_pcs.iter().copied().rev().filter(|pc| *pc < call_pc) {
        if op_at_pc(bytecode, pc) == Some(Op::LoadLocal) {
            call_arg_slots.push(local_operand_at(bytecode, pc, Op::LoadLocal)?);
            if call_arg_slots.len() == 3 {
                break;
            }
        }
    }
    call_arg_slots.reverse();

    let inner_read_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| *pc > call_pc && op_at_pc(bytecode, *pc) == Some(Op::GetIndex))?;
    let (inner_read_receiver_slot, inner_read_index_slot) =
        load_local_pair_before(bytecode, &inner_pcs, inner_read_pc)?;
    if inner_read_index_slot != inner_induction_slot {
        return None;
    }
    let accumulator_store_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| *pc > inner_read_pc && op_at_pc(bytecode, *pc) == Some(Op::StoreLocal))?;
    let accumulator_slot = local_operand_at(bytecode, accumulator_store_pc, Op::StoreLocal)?;

    let final_write_pc = pcs.iter().copied().find(|pc| {
        *pc >= inner_end_pc
            && matches!(
                op_at_pc(bytecode, *pc),
                Some(Op::SetIndex | Op::SetIndexStrict)
            )
    })?;
    let (write_receiver_slot, write_index_slot, write_value_slot) =
        load_local_triple_before(bytecode, &pcs, final_write_pc)?;
    if write_index_slot != outer_induction_slot || write_value_slot != accumulator_slot {
        return None;
    }

    Some(OsrCallResultIndexedReadReceiverCarrier {
        bound_receiver_slot: Some(bound_receiver_slot),
        outer_induction_slot,
        inner_induction_slot,
        inner_guard_pc: inner_entry_pc,
        call_pc,
        call_arg_slots,
        inner_read_receiver_slot: Some(inner_read_receiver_slot),
        inner_read_pc,
        accumulator_store_pc,
        accumulator_slot,
        write_receiver_slot,
        final_write_pc,
    })
}
pub(super) fn factor_read_carrier_outer_slice_candidate(
    bytecode: &[u8],
    outer_site_pc: usize,
    outer_entry_pc: usize,
    outer_end_pc: usize,
    carrier: &OsrCallResultIndexedReadReceiverCarrier,
    effective_bound_receiver_slot: usize,
) -> Option<OsrOuterSliceContractCandidate> {
    let pcs = instruction_pcs(bytecode, outer_entry_pc, outer_end_pc);
    let inner_backedge_pc = pcs
        .iter()
        .copied()
        .filter(|pc| *pc != outer_site_pc)
        .find(|pc| {
            op_at_pc(bytecode, *pc) == Some(Op::Jump)
                && compute_loop_region(bytecode, *pc)
                    .map(|(entry_pc, end_pc)| {
                        entry_pc == carrier.inner_guard_pc && end_pc <= carrier.final_write_pc
                    })
                    .unwrap_or(false)
        })?;
    let final_write_resume_pc = next_pc_after(bytecode, carrier.final_write_pc)?;
    Some(OsrOuterSliceContractCandidate {
        bound_receiver_slot: effective_bound_receiver_slot,
        write_receiver_slot: carrier.write_receiver_slot,
        outer_induction_slot: carrier.outer_induction_slot,
        inner_induction_slot: carrier.inner_induction_slot,
        accumulator_slot: carrier.accumulator_slot,
        inner_read_receiver_slot: carrier.inner_read_receiver_slot?,
        outer_guard_pc: outer_entry_pc,
        inner_guard_pc: carrier.inner_guard_pc,
        inner_read_pc: carrier.inner_read_pc,
        accumulator_store_pc: carrier.accumulator_store_pc,
        final_write_pc: carrier.final_write_pc,
        final_write_resume_pc,
        inner_backedge_pc,
        outer_backedge_pc: outer_site_pc,
        outer_exit_pc: outer_end_pc,
    })
}
pub(super) fn call_result_indexed_read_materialization_continuation(
    bytecode: &[u8],
    continuation_pc: usize,
) -> Option<OsrCallResultIndexedReadMaterializationContinuation> {
    if op_at_pc(bytecode, continuation_pc)? != Op::LoadLocal {
        return None;
    }
    let index_slot = local_operand_at(bytecode, continuation_pc, Op::LoadLocal)?;
    let inner_read_pc = next_pc_after(bytecode, continuation_pc)?;
    if op_at_pc(bytecode, inner_read_pc)? != Op::GetIndex {
        return None;
    }
    let accumulator_store_pc = next_pc_after(bytecode, inner_read_pc)?;
    if op_at_pc(bytecode, accumulator_store_pc)? != Op::StoreLocal {
        return None;
    }
    let accumulator_slot = local_operand_at(bytecode, accumulator_store_pc, Op::StoreLocal)?;
    Some(OsrCallResultIndexedReadMaterializationContinuation {
        index_slot,
        inner_read_pc,
        accumulator_store_pc,
        accumulator_slot,
    })
}
fn load_local_pair_before(bytecode: &[u8], pcs: &[usize], op_pc: usize) -> Option<(usize, usize)> {
    let index = pcs.iter().position(|pc| *pc == op_pc)?;
    if index < 2 {
        return None;
    }
    let first_pc = pcs[index - 2];
    let second_pc = pcs[index - 1];
    Some((
        local_operand_at(bytecode, first_pc, Op::LoadLocal)?,
        local_operand_at(bytecode, second_pc, Op::LoadLocal)?,
    ))
}
fn load_local_triple_before(
    bytecode: &[u8],
    pcs: &[usize],
    op_pc: usize,
) -> Option<(usize, usize, usize)> {
    let index = pcs.iter().position(|pc| *pc == op_pc)?;
    if index < 3 {
        return None;
    }
    let first_pc = pcs[index - 3];
    let second_pc = pcs[index - 2];
    let third_pc = pcs[index - 1];
    Some((
        local_operand_at(bytecode, first_pc, Op::LoadLocal)?,
        local_operand_at(bytecode, second_pc, Op::LoadLocal)?,
        local_operand_at(bytecode, third_pc, Op::LoadLocal)?,
    ))
}
pub(super) fn strict_outer_slice_contract_candidate(
    bytecode: &[u8],
    outer_site_pc: usize,
    outer_entry_pc: usize,
    outer_end_pc: usize,
) -> Option<OsrOuterSliceContractCandidate> {
    let pcs = instruction_pcs(bytecode, outer_entry_pc, outer_end_pc);
    let outer_induction_slot = local_operand_at(bytecode, outer_entry_pc, Op::LoadLocal)?;
    let outer_guard_get_pc = pcs
        .iter()
        .copied()
        .find(|pc| osr_outer_slice_length_guard_op(op_at_pc(bytecode, *pc)))?;
    let (outer_guard_index_slot, bound_receiver_slot) =
        load_local_pair_before(bytecode, &pcs, outer_guard_get_pc)?;
    if outer_guard_index_slot != outer_induction_slot {
        return None;
    }
    let outer_guard_jump_pc = next_pc_after(bytecode, outer_guard_get_pc)?;
    if jump_target_at(bytecode, outer_guard_jump_pc, Op::JumpIfFalse)? != outer_end_pc {
        return None;
    }

    let mut inner_backedge = None;
    let mut inner_entry_pc = None;
    let mut inner_end_pc = None;
    for pc in pcs.iter().copied() {
        if pc == outer_site_pc {
            continue;
        }
        if op_at_pc(bytecode, pc) == Some(Op::Jump) {
            if let Some((entry_pc, end_pc)) = compute_loop_region(bytecode, pc) {
                if outer_entry_pc < entry_pc && end_pc < outer_end_pc {
                    inner_backedge = Some(pc);
                    inner_entry_pc = Some(entry_pc);
                    inner_end_pc = Some(end_pc);
                    break;
                }
            }
        }
    }
    let inner_backedge_pc = inner_backedge?;
    let inner_entry_pc = inner_entry_pc?;
    let inner_end_pc = inner_end_pc?;
    let inner_pcs = instruction_pcs(bytecode, inner_entry_pc, inner_end_pc);
    let inner_induction_slot = local_operand_at(bytecode, inner_entry_pc, Op::LoadLocal)?;
    let inner_guard_get_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| osr_outer_slice_length_guard_op(op_at_pc(bytecode, *pc)))?;
    let (inner_guard_index_slot, inner_bound_receiver_slot) =
        load_local_pair_before(bytecode, &inner_pcs, inner_guard_get_pc)?;
    if inner_guard_index_slot != inner_induction_slot
        || inner_bound_receiver_slot != bound_receiver_slot
    {
        return None;
    }
    let inner_guard_jump_pc = next_pc_after(bytecode, inner_guard_get_pc)?;
    if jump_target_at(bytecode, inner_guard_jump_pc, Op::JumpIfFalse)? != inner_end_pc {
        return None;
    }

    let inner_read_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| op_at_pc(bytecode, *pc) == Some(Op::GetIndex))?;
    let (inner_read_receiver_slot, inner_read_index_slot) =
        load_local_pair_before(bytecode, &inner_pcs, inner_read_pc)?;
    if inner_read_index_slot != inner_induction_slot
        || inner_read_receiver_slot != bound_receiver_slot
    {
        return None;
    }
    let accumulator_store_pc = inner_pcs
        .iter()
        .copied()
        .find(|pc| *pc > inner_read_pc && op_at_pc(bytecode, *pc) == Some(Op::StoreLocal))?;
    let accumulator_slot = local_operand_at(bytecode, accumulator_store_pc, Op::StoreLocal)?;

    let final_write_pc = pcs.iter().copied().find(|pc| {
        *pc >= inner_end_pc
            && matches!(
                op_at_pc(bytecode, *pc),
                Some(Op::SetIndex | Op::SetIndexStrict)
            )
    })?;
    let (write_receiver_slot, write_index_slot, write_value_slot) =
        load_local_triple_before(bytecode, &pcs, final_write_pc)?;
    if write_index_slot != outer_induction_slot || write_value_slot != accumulator_slot {
        return None;
    }
    let final_write_resume_pc = next_pc_after(bytecode, final_write_pc)?;
    Some(OsrOuterSliceContractCandidate {
        bound_receiver_slot,
        write_receiver_slot,
        outer_induction_slot,
        inner_induction_slot,
        accumulator_slot,
        inner_read_receiver_slot,
        outer_guard_pc: outer_entry_pc,
        inner_guard_pc: inner_entry_pc,
        inner_read_pc,
        accumulator_store_pc,
        final_write_pc,
        final_write_resume_pc,
        inner_backedge_pc,
        outer_backedge_pc: outer_site_pc,
        outer_exit_pc: outer_end_pc,
    })
}
pub(super) fn outer_slice_writeback_resume_plan(
    bytecode: &[u8],
    local_count: usize,
    compiled_storeback_slots: &[usize],
    candidate: &OsrOuterSliceContractCandidate,
) -> OsrOuterSliceWritebackResumePlan {
    let mut pre_write_deopt_live_slots = vec![
        candidate.bound_receiver_slot,
        candidate.write_receiver_slot,
        candidate.outer_induction_slot,
        candidate.inner_induction_slot,
        candidate.accumulator_slot,
    ];
    pre_write_deopt_live_slots.sort_unstable();
    pre_write_deopt_live_slots.dedup();

    let contract_storeback_slots = [candidate.accumulator_slot, candidate.inner_induction_slot];
    let contract_storeback_slots_present = contract_storeback_slots
        .iter()
        .all(|slot| compiled_storeback_slots.contains(slot));
    let post_write_resume_live_in_slots = direct_live_in_load_slots_until(
        bytecode,
        candidate.final_write_resume_pc,
        candidate.outer_backedge_pc,
        local_count,
    );
    let requires_memory_payload = pre_write_deopt_live_slots.len() > 8;

    OsrOuterSliceWritebackResumePlan {
        compiled_storeback_slots: compiled_storeback_slots.to_vec(),
        contract_storeback_slots_present,
        pre_write_deopt_live_slots,
        post_write_resume_live_in_slots,
        final_heap_write_receiver_slot: candidate.write_receiver_slot,
        final_heap_write_index_slot: candidate.outer_induction_slot,
        final_heap_write_value_slot: candidate.accumulator_slot,
        resume_pc: candidate.final_write_resume_pc,
        deopt_fixed_register_capacity: 8,
        requires_memory_payload,
    }
}
pub(super) fn outer_induction_suffix_continuation_probe(
    bytecode: &[u8],
    candidate: &OsrOuterSliceContractCandidate,
) -> Option<OsrOuterInductionSuffixContinuationProbe> {
    let mut pc = candidate.final_write_resume_pc;
    if op_at_pc(bytecode, pc) == Some(Op::Pop) {
        pc = next_pc_after(bytecode, pc)?;
    }
    let suffix_start_pc = pc;
    if local_operand_at(bytecode, pc, Op::LoadLocal)? != candidate.outer_induction_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::ResetLocalCell)? != candidate.outer_induction_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let suffix_store_pc = pc;
    if local_operand_at(bytecode, pc, Op::StoreLocal)? != candidate.outer_induction_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::LoadLocal)? != candidate.outer_induction_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::ToNumeric) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::Dup) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let pre_inc_tmp_slot = local_operand_at(bytecode, pc, Op::StoreLocal)?;
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::Inc) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let post_inc_tmp_slot = local_operand_at(bytecode, pc, Op::StoreLocal)?;
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::LoadLocal)? != post_inc_tmp_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::StoreLocal)? != candidate.outer_induction_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::LoadLocal)? != pre_inc_tmp_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::Pop) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let suffix_backedge_pc = pc;
    if op_at_pc(bytecode, pc) != Some(Op::Jump) {
        return None;
    }
    if jump_target_at(bytecode, pc, Op::Jump)? != candidate.outer_guard_pc {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if pc != candidate.outer_exit_pc || op_at_pc(bytecode, pc) != Some(Op::ReturnUndef) {
        return None;
    }
    let mut required_storeback_slots = vec![
        candidate.outer_induction_slot,
        pre_inc_tmp_slot,
        post_inc_tmp_slot,
    ];
    required_storeback_slots.sort_unstable();
    required_storeback_slots.dedup();
    let mut storeback_tmp_slots = vec![pre_inc_tmp_slot, post_inc_tmp_slot];
    storeback_tmp_slots.sort_unstable();
    storeback_tmp_slots.dedup();
    Some(OsrOuterInductionSuffixContinuationProbe {
        status: "recognized",
        suffix_start_pc,
        suffix_store_pc,
        suffix_backedge_pc,
        suffix_exit_pc: pc,
        induction_slot: candidate.outer_induction_slot,
        pre_inc_tmp_slot,
        post_inc_tmp_slot,
        required_storeback_slots,
        storeback_tmp_slots,
        op_shape: vec![
            "LoadLocal induction",
            "ResetLocalCell induction",
            "StoreLocal induction",
            "LoadLocal induction",
            "ToNumeric",
            "Dup",
            "StoreLocal pre_inc_tmp",
            "Inc",
            "StoreLocal post_inc_tmp",
            "LoadLocal post_inc_tmp",
            "StoreLocal induction",
            "LoadLocal pre_inc_tmp",
            "Pop",
            "Jump outer_guard",
            "ReturnUndef",
        ],
        next_step: "derive-generated-or-interpreter-suffix-continuation-contract",
    })
}
pub(super) fn site182_raw_outer_induction_suffix_probe(
    bytecode: &[u8],
    suffix_start_pc: usize,
    suffix_exit_pc: usize,
) -> Option<OsrOuterInductionSuffixContinuationProbe> {
    let mut pc = suffix_start_pc;
    let induction_slot = local_operand_at(bytecode, pc, Op::LoadLocal)?;
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::ToNumeric) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::Dup) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let pre_inc_tmp_slot = local_operand_at(bytecode, pc, Op::StoreLocal)?;
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::Inc) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let post_inc_tmp_slot = local_operand_at(bytecode, pc, Op::StoreLocal)?;
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::LoadLocal)? != post_inc_tmp_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::StoreLocal)? != induction_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if local_operand_at(bytecode, pc, Op::LoadLocal)? != pre_inc_tmp_slot {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    if op_at_pc(bytecode, pc) != Some(Op::Pop) {
        return None;
    }
    pc = next_pc_after(bytecode, pc)?;
    let suffix_backedge_pc = pc;
    if op_at_pc(bytecode, pc) != Some(Op::Jump) {
        return None;
    }
    jump_target_at(bytecode, pc, Op::Jump)?;
    pc = next_pc_after(bytecode, pc)?;
    if pc != suffix_exit_pc || op_at_pc(bytecode, pc) != Some(Op::ReturnUndef) {
        return None;
    }
    let mut required_storeback_slots = vec![induction_slot, pre_inc_tmp_slot, post_inc_tmp_slot];
    required_storeback_slots.sort_unstable();
    required_storeback_slots.dedup();
    let mut storeback_tmp_slots = vec![pre_inc_tmp_slot, post_inc_tmp_slot];
    storeback_tmp_slots.sort_unstable();
    storeback_tmp_slots.dedup();
    Some(OsrOuterInductionSuffixContinuationProbe {
        status: "recognized-raw-site182-suffix",
        suffix_start_pc,
        suffix_store_pc: suffix_start_pc,
        suffix_backedge_pc,
        suffix_exit_pc: pc,
        induction_slot,
        pre_inc_tmp_slot,
        post_inc_tmp_slot,
        required_storeback_slots,
        storeback_tmp_slots,
        op_shape: vec![
            "LoadLocal induction",
            "ToNumeric",
            "Dup",
            "StoreLocal pre_inc_tmp",
            "Inc",
            "StoreLocal post_inc_tmp",
            "LoadLocal post_inc_tmp",
            "StoreLocal induction",
            "LoadLocal pre_inc_tmp",
            "Pop",
            "Jump outer_guard",
            "ReturnUndef",
        ],
        next_step: "derive-generated-suffix-backedge-owner",
    })
}
pub(super) fn site135_inner_update_temp_ownership_probe(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    induction_slot: usize,
) -> Option<OsrInnerUpdateTempOwnershipProbe> {
    let mut pc = source_entry_pc;
    while pc < source_end_pc {
        let load_pc = pc;
        if local_operand_at(bytecode, pc, Op::LoadLocal) != Some(induction_slot) {
            pc = next_pc_after(bytecode, pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        if op_at_pc(bytecode, pc) != Some(Op::ToNumeric) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        if op_at_pc(bytecode, pc) != Some(Op::Dup) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        let pre_store_pc = pc;
        let pre_tmp_slot = local_operand_at(bytecode, pc, Op::StoreLocal)?;
        pc = next_pc_after(bytecode, pc)?;
        if op_at_pc(bytecode, pc) != Some(Op::Inc) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        let post_store_pc = pc;
        let post_tmp_slot = local_operand_at(bytecode, pc, Op::StoreLocal)?;
        pc = next_pc_after(bytecode, pc)?;
        let post_load_pc = pc;
        if local_operand_at(bytecode, pc, Op::LoadLocal) != Some(post_tmp_slot) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        let induction_store_pc = pc;
        if local_operand_at(bytecode, pc, Op::StoreLocal) != Some(induction_slot) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        let pre_load_pc = pc;
        if local_operand_at(bytecode, pc, Op::LoadLocal) != Some(pre_tmp_slot) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        pc = next_pc_after(bytecode, pc)?;
        if op_at_pc(bytecode, pc) != Some(Op::Pop) {
            pc = next_pc_after(bytecode, load_pc)?;
            continue;
        }
        let next_pc = next_pc_after(bytecode, pc)?;
        return Some(OsrInnerUpdateTempOwnershipProbe {
            status: "recognized",
            load_pc,
            induction_slot,
            pre_tmp_slot,
            post_tmp_slot,
            pre_store_pc,
            post_store_pc,
            post_load_pc,
            induction_store_pc,
            pre_load_pc,
            next_pc,
            next_op: op_at_pc(bytecode, next_pc),
            materializable_from_induction: true,
        });
    }
    None
}
pub(super) fn site135_local_touch_pcs(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    slot: usize,
) -> Vec<String> {
    let mut touches = Vec::new();
    let mut pc = source_entry_pc;
    while pc < source_end_pc {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        let kind = match op {
            Op::LoadLocal => Some("load"),
            Op::StoreLocal | Op::StoreLocalHoistedFunc => Some("store"),
            Op::InitLocal => Some("init"),
            _ => None,
        };
        if let Some(kind) = kind {
            if local_operand_at(bytecode, pc, op) == Some(slot) {
                touches.push(format!("{pc}:{kind}:{op:?}"));
            }
        }
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        pc = next_pc;
    }
    touches
}
pub(super) fn site135_compact_generated_entry_abi_probe(
    publish_slots: &[usize],
    snapshot: &[Value],
    metadata: Option<&OsrCompactFrameReceiverMetadata>,
    inner_update_temp_ownership: Option<&OsrInnerUpdateTempOwnershipProbe>,
) -> OsrCompactGeneratedEntryAbiProbe {
    let mut payload_slots = publish_slots.to_vec();
    payload_slots.sort_unstable();
    payload_slots.dedup();

    let mut object_payload_slots = payload_slots
        .iter()
        .copied()
        .filter(|slot| {
            if *slot == 10 && osr_site135_compact_outer_continuation_execute_probe() {
                return true;
            }
            snapshot
                .get(*slot)
                .is_some_and(|value| matches!(value, Value::Object(_)))
        })
        .collect::<Vec<_>>();
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();

    let mut numeric_payload_slots = payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .collect::<Vec<_>>();
    numeric_payload_slots.sort_unstable();
    numeric_payload_slots.dedup();

    let mut suffix_materialized_temp_slots = metadata
        .filter(|metadata| {
            payload_slots.contains(&metadata.pre_inc_tmp_slot)
                && payload_slots.contains(&metadata.post_inc_tmp_slot)
        })
        .map(|metadata| vec![metadata.pre_inc_tmp_slot, metadata.post_inc_tmp_slot])
        .unwrap_or_default();
    suffix_materialized_temp_slots.sort_unstable();
    suffix_materialized_temp_slots.dedup();

    let mut inner_materialized_temp_slots = inner_update_temp_ownership
        .filter(|probe| {
            probe.materializable_from_induction
                && payload_slots.contains(&probe.induction_slot)
                && !payload_slots.contains(&probe.pre_tmp_slot)
                && !payload_slots.contains(&probe.post_tmp_slot)
        })
        .map(|probe| vec![probe.pre_tmp_slot, probe.post_tmp_slot])
        .unwrap_or_default();
    inner_materialized_temp_slots.sort_unstable();
    inner_materialized_temp_slots.dedup();

    let mut materialized_temp_slots = suffix_materialized_temp_slots.clone();
    materialized_temp_slots.extend(inner_materialized_temp_slots.iter().copied());
    materialized_temp_slots.sort_unstable();
    materialized_temp_slots.dedup();

    let mut storeback_slots = metadata
        .map(|metadata| {
            vec![
                metadata.outer_induction_slot,
                metadata.accumulator_slot,
                metadata.inner_induction_slot,
            ]
        })
        .unwrap_or_default();
    storeback_slots.sort_unstable();
    storeback_slots.dedup();

    let current_payload_arity = payload_slots.len();
    let numeric_payload_arity = numeric_payload_slots.len();
    let current_jitfn_arity_supported =
        osr_scalar_storeback_jitfn_arity_supported(current_payload_arity);
    let split_numeric_jitfn_arity_supported =
        osr_scalar_storeback_jitfn_arity_supported(numeric_payload_arity);
    let current_entry_binds_object_payload_slots = object_payload_slots
        .iter()
        .all(|slot| payload_slots.contains(slot));
    let numeric_only_payload_requires_new_entry_binding =
        !object_payload_slots.is_empty() && current_entry_binds_object_payload_slots;
    let materialization_ready = inner_update_temp_ownership.is_some_and(|probe| {
        probe.materializable_from_induction
            && payload_slots.contains(&probe.induction_slot)
            && !payload_slots.contains(&probe.pre_tmp_slot)
            && !payload_slots.contains(&probe.post_tmp_slot)
    });

    let (status, refused_reason, next_step) = if !materialization_ready {
        (
            "blocked",
            "inner-update-temp-materialization-fact-missing",
            "derive-inner-update-temp-materialization-fact",
        )
    } else if current_jitfn_arity_supported {
        (
            "representable-current-abi",
            "none",
            "derive-opt-in-compact-generated-entry-dispatch",
        )
    } else if split_numeric_jitfn_arity_supported {
        (
            "blocked",
            "object-payload-entry-binding-counted-in-scalar-arity",
            "derive-object-entry-binding-side-channel-or-arity7-jitfn",
        )
    } else {
        (
            "blocked",
            "unsupported-compact-payload-arity",
            "derive-narrow-compact-jitfn-arity",
        )
    };

    OsrCompactGeneratedEntryAbiProbe {
        status,
        payload_slots,
        object_payload_slots,
        numeric_payload_slots,
        materialized_temp_slots,
        inner_materialized_temp_slots,
        suffix_materialized_temp_slots,
        storeback_slots,
        current_payload_arity,
        numeric_payload_arity,
        current_jitfn_arity_supported,
        split_numeric_jitfn_arity_supported,
        current_entry_binds_object_payload_slots,
        numeric_only_payload_requires_new_entry_binding,
        refused_reason,
        next_step,
    }
}
pub(super) fn site135_runtime_admission_token_key(
    site_pc: usize,
    metadata: &OsrCompactFrameReceiverMetadata,
    source_entry_pc: usize,
    source_end_pc: usize,
    pre_outer: Option<f64>,
    post_outer: Option<f64>,
) -> String {
    format!(
        "site={site_pc}:outer_site={}:continuation={}:slice={source_entry_pc}..{source_end_pc}:outer_slot={}:pre={pre_outer:?}:post={post_outer:?}",
        metadata.outer_site_pc, metadata.continuation_pc, metadata.outer_induction_slot
    )
}
pub(super) fn outer_slice_lowering_contract(
    candidate: &OsrOuterSliceContractCandidate,
    plan: &OsrOuterSliceWritebackResumePlan,
) -> OsrOuterSliceLoweringContract {
    let mut padded_register_payload_slots = plan
        .pre_write_deopt_live_slots
        .iter()
        .copied()
        .map(Some)
        .collect::<Vec<_>>();
    while padded_register_payload_slots.len() < plan.deopt_fixed_register_capacity {
        padded_register_payload_slots.push(None);
    }
    OsrOuterSliceLoweringContract {
        helper_setindex: "jit_setindex_on_object",
        helper_deopt: "deopt_trip",
        generated_entry_pc: candidate.outer_guard_pc,
        generated_exit_pc: candidate.outer_exit_pc,
        final_write_pc: candidate.final_write_pc,
        resume_pc: plan.resume_pc,
        register_payload_slots: plan.pre_write_deopt_live_slots.clone(),
        padded_register_payload_slots,
        frame_base_required: plan.requires_memory_payload,
        setindex_semantics: "strict-existing-overwrite-or-deopt",
        execution_gate: "compile-disabled-until-generated-code-parity",
    }
}
pub(super) fn outer_slice_generated_body_probe(
    candidate: &OsrOuterSliceContractCandidate,
    plan: &OsrOuterSliceWritebackResumePlan,
    lowering: &OsrOuterSliceLoweringContract,
) -> OsrOuterSliceGeneratedBodyProbe {
    let mut storeback_slots = vec![candidate.accumulator_slot, candidate.inner_induction_slot];
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    let deopt_edges = if lowering.frame_base_required {
        vec!["post-setindex-frame-base-deopt"]
    } else {
        vec!["post-setindex-fixed-register-deopt"]
    };
    let mut helper_calls = vec![lowering.helper_setindex, lowering.helper_deopt];
    helper_calls.sort_unstable();
    helper_calls.dedup();
    OsrOuterSliceGeneratedBodyProbe {
        lowering_status: "planned-not-emitted",
        block_shape: vec![
            "outer-guard",
            "inner-loop",
            "inner-call-read-accumulate",
            "strict-indexed-write",
            "post-write-deopt-check",
            "outer-induction-update",
            "outer-backedge-or-exit",
        ],
        helper_calls,
        deopt_edges,
        storeback_slots,
        refused_reason: if plan.contract_storeback_slots_present {
            "ir-asm-emitter-not-derived"
        } else {
            "storeback-contract-missing"
        },
    }
}
pub(super) fn outer_slice_direct_body_abi_probe(
    candidate: &OsrOuterSliceContractCandidate,
    plan: &OsrOuterSliceWritebackResumePlan,
    translator: &OsrOuterSliceTranslatorEmitterProbe,
) -> OsrOuterSliceDirectBodyAbiProbe {
    let mut object_payload_slots = vec![
        candidate.bound_receiver_slot,
        candidate.write_receiver_slot,
        candidate.inner_read_receiver_slot,
    ];
    object_payload_slots.extend(translator.stable_callee_preload_slots.iter().copied());
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();

    let mut numeric_payload_slots = plan
        .pre_write_deopt_live_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .collect::<Vec<_>>();
    numeric_payload_slots.push(candidate.outer_induction_slot);
    numeric_payload_slots.push(candidate.inner_induction_slot);
    numeric_payload_slots.push(candidate.accumulator_slot);
    numeric_payload_slots.sort_unstable();
    numeric_payload_slots.dedup();

    let mut storeback_slots = vec![
        candidate.outer_induction_slot,
        candidate.accumulator_slot,
        candidate.inner_induction_slot,
    ];
    storeback_slots.sort_unstable();
    storeback_slots.dedup();

    let deopt_site_count = translator.deopt_site_count.unwrap_or(0);
    let helper_boundary_count = usize::from(deopt_site_count != 0)
        + usize::from(plan.contract_storeback_slots_present)
        + translator.stable_callee_preload_slots.len();

    OsrOuterSliceDirectBodyAbiProbe {
        status: "candidate-only",
        object_payload_slots,
        numeric_payload_slots,
        storeback_slots,
        stable_callee_preload_slots: translator.stable_callee_preload_slots.clone(),
        deopt_site_count,
        requires_resume_mode: true,
        helper_boundary_count,
        invoke_kind_candidate: "outer-slice-direct-body",
        refused_reason: "jit-callable-abi-not-published",
        next_step: "derive-outer-slice-jit-callable-abi-publication",
    }
}
pub(super) fn outer_slice_direct_body_dispatch_probe(
    abi: &OsrOuterSliceDirectBodyAbiProbe,
    translator: &OsrOuterSliceTranslatorEmitterProbe,
) -> OsrOuterSliceDirectBodyDispatchProbe {
    let refused_reason = if translator.status != "ok" {
        "translator-emitter-not-callable"
    } else if translator.scalar_arity != Some(None) {
        "unexpected-existing-scalar-abi"
    } else {
        "missing-jitfn-outer-slice-direct-body-abi"
    };

    OsrOuterSliceDirectBodyDispatchProbe {
        status: "refused",
        invoke_kind_candidate: abi.invoke_kind_candidate,
        compiled_scalar_arity: translator.scalar_arity,
        compiled_deopt_site_count: translator.deopt_site_count,
        object_payload_slots: abi.object_payload_slots.clone(),
        numeric_payload_slots: abi.numeric_payload_slots.clone(),
        storeback_slots: abi.storeback_slots.clone(),
        required_jitfn_abi: "object-payload+numeric-payload+storeback+resume",
        refused_reason,
        next_step: "derive-jitfn-outer-slice-direct-body-call-abi-before-dispatch",
    }
}
pub(super) fn outer_slice_ir_asm_emitter_probe(
    bytecode: &[u8],
    candidate: &OsrOuterSliceContractCandidate,
    lowering: &OsrOuterSliceLoweringContract,
) -> OsrOuterSliceIrAsmEmitterProbe {
    let entry_pc = lowering.generated_entry_pc;
    let exit_pc = lowering.generated_exit_pc;
    let mut jump_rewrites = Vec::new();
    for pc in instruction_pcs(bytecode, entry_pc, exit_pc) {
        let Some(op) = op_at_pc(bytecode, pc) else {
            continue;
        };
        if !matches!(
            op,
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep
        ) {
            continue;
        }
        let Some(target) = jump_target_at(bytecode, pc, op) else {
            continue;
        };
        if (entry_pc..=exit_pc).contains(&target) {
            jump_rewrites.push(format!(
                "{pc}->{target}=>{}->{}",
                pc.saturating_sub(entry_pc),
                target.saturating_sub(entry_pc)
            ));
        }
    }

    OsrOuterSliceIrAsmEmitterProbe {
        lowering_status: "blocked-before-emit",
        normalized_entry_pc: 0,
        normalized_exit_pc: exit_pc.saturating_sub(entry_pc),
        normalized_final_write_pc: candidate.final_write_pc.saturating_sub(entry_pc),
        normalized_resume_pc: lowering.resume_pc.saturating_sub(entry_pc),
        normalized_inner_backedge_pc: candidate.inner_backedge_pc.saturating_sub(entry_pc),
        normalized_outer_backedge_pc: candidate.outer_backedge_pc.saturating_sub(entry_pc),
        jump_rewrites,
        required_proto_step: "outer-slice-synthetic-proto-pc-normalizer",
        refused_reason: "outer-slice-synthetic-proto-pc-normalizer-missing",
    }
}
pub(super) fn outer_slice_synthetic_proto_normalizer_probe(
    bytecode: &[u8],
    candidate: &OsrOuterSliceContractCandidate,
    lowering: &OsrOuterSliceLoweringContract,
) -> Result<OsrOuterSliceSyntheticProtoNormalizerProbe, &'static str> {
    let (normalized, normalized_jump_rewrites) = normalize_outer_slice_bytecode(
        bytecode,
        lowering.generated_entry_pc,
        lowering.generated_exit_pc,
    )?;
    let normalized_final_write_pc = candidate
        .final_write_pc
        .checked_sub(lowering.generated_entry_pc)
        .ok_or("final-write-before-outer-slice")?;
    if op_at_pc(&normalized, normalized_final_write_pc)
        != Some(op_at_pc(bytecode, candidate.final_write_pc).ok_or("missing-final-write-op")?)
    {
        return Err("normalized-final-write-op-mismatch");
    }
    let mut boundaries = instruction_pcs(
        bytecode,
        lowering.generated_entry_pc,
        lowering.generated_exit_pc,
    );
    boundaries.push(lowering.generated_exit_pc);
    let source_coordinate_map = RewritePcMap::new(
        boundaries
            .into_iter()
            .map(|pc| {
                let relative = pc - lowering.generated_entry_pc;
                (relative, relative)
            })
            .collect(),
    )
    .ok_or("outer-slice-coordinate-map-invalid")?;
    let normalized_resume_pc = lowering
        .resume_pc
        .checked_sub(lowering.generated_entry_pc)
        .ok_or("resume-before-outer-slice")?;
    if source_coordinate_map.source_pc(normalized_final_write_pc, lowering.generated_entry_pc)
        != Some(candidate.final_write_pc)
    {
        return Err("normalized-final-write-source-coordinate-mismatch");
    }
    if source_coordinate_map.source_pc(normalized_resume_pc, lowering.generated_entry_pc)
        != Some(lowering.resume_pc)
    {
        return Err("normalized-resume-source-coordinate-mismatch");
    }
    Ok(OsrOuterSliceSyntheticProtoNormalizerProbe {
        status: "ok",
        normalized_bytecode: normalized.clone(),
        normalized_byte_len: normalized.len(),
        rewritten_jump_count: normalized_jump_rewrites.len(),
        normalized_jump_rewrites,
        source_coordinate_map,
        final_write_opcode_pc: normalized_final_write_pc,
        resume_pc: normalized_resume_pc,
        next_step: "feed-normalized-proto-to-compile-disabled-translator-emitter",
    })
}

pub(super) fn nested_osr_region_record(
    source_site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    normalizer: &OsrOuterSliceSyntheticProtoNormalizerProbe,
    payload_slots: &[usize],
    storeback_slots: &[usize],
    normal_exit_source_pc: usize,
    deopt_resume_source_pc: usize,
) -> Result<OsrNestedRegionRecord, &'static str> {
    if source_entry_pc >= source_end_pc
        || !(source_entry_pc..=source_end_pc).contains(&source_site_pc)
        || normalizer.normalized_byte_len != source_end_pc - source_entry_pc
    {
        return Err("nested-region-source-range-invalid");
    }
    let source_to_normalized = |source_pc: usize| {
        source_pc
            .checked_sub(source_entry_pc)
            .filter(|pc| *pc <= normalizer.normalized_byte_len)
            .and_then(|normalized_pc| {
                normalizer
                    .source_coordinate_map
                    .source_pc(normalized_pc, source_entry_pc)
                    .map(|mapped_source_pc| (normalized_pc, mapped_source_pc))
            })
    };
    let (normal_exit_normalized_pc, normal_exit_mapped_source_pc) =
        source_to_normalized(normal_exit_source_pc)
            .ok_or("nested-region-normal-exit-coordinate-missing")?;
    if normal_exit_mapped_source_pc != normal_exit_source_pc {
        return Err("nested-region-normal-exit-coordinate-mismatch");
    }
    let (deopt_resume_normalized_pc, deopt_resume_mapped_source_pc) =
        source_to_normalized(deopt_resume_source_pc)
            .ok_or("nested-region-deopt-resume-coordinate-missing")?;
    if deopt_resume_mapped_source_pc != deopt_resume_source_pc {
        return Err("nested-region-deopt-resume-coordinate-mismatch");
    }
    let mut payload_slots = payload_slots.to_vec();
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let mut storeback_slots = storeback_slots.to_vec();
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    if payload_slots.is_empty()
        || storeback_slots
            .iter()
            .any(|slot| !payload_slots.contains(slot))
    {
        return Err("nested-region-storeback-not-contained-in-payload");
    }
    Ok(OsrNestedRegionRecord {
        source_site_pc,
        source_entry_pc,
        source_end_pc,
        normalized_proto: normalizer.normalized_bytecode.clone(),
        source_coordinate_map: normalizer.source_coordinate_map.clone(),
        payload_slots,
        storeback_slots,
        normal_exit_normalized_pc,
        normal_exit_source_pc,
        deopt_resume_normalized_pc,
        deopt_resume_source_pc,
    })
}

pub(super) fn nested_osr_region_mixed_domain_map(
    record: &OsrNestedRegionRecord,
    snapshot: &[Value],
) -> Result<OsrNestedRegionMixedDomainMap, &'static str> {
    let mut object_payload_slots = Vec::new();
    let mut numeric_payload_slots = Vec::new();
    let mut rooted_object_payloads = Vec::new();
    for slot in &record.payload_slots {
        match snapshot.get(*slot) {
            Some(Value::Object(id)) => {
                object_payload_slots.push(*slot);
                rooted_object_payloads.push((*slot, *id));
            }
            Some(Value::Number(number)) if number.is_finite() => {
                numeric_payload_slots.push(*slot);
            }
            _ => return Err("nested-region-payload-domain-unproven"),
        }
    }
    if record
        .storeback_slots
        .iter()
        .any(|slot| !numeric_payload_slots.contains(slot))
    {
        return Err("nested-region-storeback-domain-not-numeric");
    }
    Ok(OsrNestedRegionMixedDomainMap {
        object_payload_slots,
        numeric_payload_slots,
        rooted_object_payloads,
        object_rooting_owner: "interpreter-frame-snapshot",
    })
}

pub(super) fn nested_osr_region_forced_deopt_packet(
    record: &OsrNestedRegionRecord,
    domains: &OsrNestedRegionMixedDomainMap,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &[Value],
) -> Result<OsrNestedRegionForcedDeoptPacket, &'static str> {
    if state.resume_pc as usize != record.deopt_resume_normalized_pc
        || record.deopt_resume_source_pc != record.normal_exit_source_pc
        || record.deopt_resume_source_pc != record.source_end_pc
        || !state.stack_values.is_empty()
    {
        return Err("nested-region-terminal-deopt-coordinate-or-stack-mismatch");
    }
    let mut numeric_values = state.local_values.clone();
    numeric_values.sort_unstable_by_key(|(slot, _)| *slot);
    if numeric_values
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>()
        != domains.numeric_payload_slots
    {
        return Err("nested-region-deopt-numeric-live-set-mismatch");
    }
    let mut recovered_locals = Vec::new();
    for &(slot, object_id) in &domains.rooted_object_payloads {
        if !matches!(snapshot.get(slot), Some(Value::Object(id)) if *id == object_id) {
            return Err("nested-region-deopt-rooted-object-mismatch");
        }
        recovered_locals.push((slot, Value::Object(object_id)));
    }
    for (slot, raw) in numeric_values {
        let slot = usize::from(slot);
        let number = f64::from_bits(raw as u64);
        if !matches!(snapshot.get(slot), Some(Value::Number(expected)) if expected.to_bits() == number.to_bits())
        {
            return Err("nested-region-deopt-numeric-value-mismatch");
        }
        recovered_locals.push((slot, Value::Number(number)));
    }
    recovered_locals.sort_unstable_by_key(|(slot, _)| *slot);
    Ok(OsrNestedRegionForcedDeoptPacket {
        reason: state.reason,
        source_resume_pc: record.deopt_resume_source_pc,
        recovered_locals,
        stack_is_empty: true,
        no_replay_boundary: "terminal-normal-exit",
    })
}

pub(super) fn nested_osr_region_compile_disabled_probe(
    record: &OsrNestedRegionRecord,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> OsrNestedRegionCompileDisabledProbe {
    if proto.bytecode.as_slice() != record.normalized_proto.as_slice() {
        return OsrNestedRegionCompileDisabledProbe {
            status: "refused",
            compiled_deopt_sites: 0,
            uses_frame_base_transport: false,
            deopt_rows: Vec::new(),
            domain_map_rows: Vec::new(),
            deopt_domain_association_rows: Vec::new(),
            emitted_deopt_coordinate_rows: Vec::new(),
            emitted_deopt_pair_rows: Vec::new(),
            refusal_reason: Some("nested-region-proto-does-not-match-record".to_string()),
        };
    }
    match rusty_js_jit::compile_function_osr(proto) {
        Ok(compiled) => {
            let emitted_deopt_pair_rows = super::lejit_object_field_rmw::
                direct_object_field_rmw_paired_helper_transaction_contract(
                    &record.normalized_proto,
                    0,
                    &compiled.deopt_sites,
                )
                .map(|contract| {
                    contract
                        .pairs
                        .iter()
                        .enumerate()
                        .map(|(pair_id, pair)| {
                            let prewrite_site_id = compiled
                                .deopt_sites
                                .iter()
                                .position(|site| site.resume_pc == pair.prewrite_resume_pc);
                            let postwrite_site_id = compiled
                                .deopt_sites
                                .iter()
                                .position(|site| site.resume_pc == pair.postwrite_resume_pc);
                            let prewrite_source = record.source_coordinate_map.source_pc(
                                pair.prewrite_resume_pc as usize,
                                record.source_entry_pc,
                            );
                            let postwrite_source = record.source_coordinate_map.source_pc(
                                pair.postwrite_resume_pc as usize,
                                record.source_entry_pc,
                            );
                            format!(
                                "pair={pair_id}:prewrite_site={prewrite_site_id:?}:prewrite_normalized={}:prewrite_source={prewrite_source:?}:postwrite_site={postwrite_site_id:?}:postwrite_normalized={}:postwrite_source={postwrite_source:?}:prewrite_locals={}:postwrite_locals={}:replay=true:no_replay=true",
                                pair.prewrite_resume_pc,
                                pair.postwrite_resume_pc,
                                pair.prewrite_local_count,
                                pair.postwrite_local_count,
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            OsrNestedRegionCompileDisabledProbe {
            status: "compiled",
            compiled_deopt_sites: compiled.deopt_sites.len(),
            uses_frame_base_transport: compiled.deopt_sites.iter().any(|site| {
                site.live_locals.len()
                    > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
            }),
            deopt_rows: compiled
                .deopt_sites
                .iter()
                .enumerate()
                .map(|(site_id, site)| {
                    format!(
                        "id={site_id}:reason={:?}:resume={}:locals={:?}:stack={:?}",
                        site.reason,
                        site.resume_pc,
                        site.live_locals
                            .iter()
                            .map(|live| live.interp_slot)
                            .collect::<Vec<_>>(),
                        site.stack_slots
                            .iter()
                            .map(|live| live.interp_slot)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect(),
            domain_map_rows: compiled
                .object_field_rmw_deopt_domain_maps
                .iter()
                .map(|map| {
                    format!(
                        "resume={}:objects={:?}:numeric={:?}:f64={:?}:locals={:?}:stack_objects={:?}:stack_f64={:?}:ready={}",
                        map.resume_pc,
                        map.object_local_slots,
                        map.numeric_local_slots,
                        map.f64_bits_local_slots,
                        map.materialized_local_slots,
                        map.object_stack_indices,
                        map.f64_bits_stack_indices,
                        map.ready_for_mixed_domain_frame_snapshot,
                    )
                })
                .collect(),
            deopt_domain_association_rows: compiled
                .deopt_sites
                .iter()
                .enumerate()
                .map(|(site_id, site)| {
                    let mut live_locals = site
                        .live_locals
                        .iter()
                        .map(|live| live.interp_slot)
                        .collect::<Vec<_>>();
                    live_locals.sort_unstable();
                    live_locals.dedup();
                    let matching_maps = compiled
                        .object_field_rmw_deopt_domain_maps
                        .iter()
                        .filter(|map| map.resume_pc == site.resume_pc)
                        .collect::<Vec<_>>();
                    let exact_live_local_maps = matching_maps
                        .iter()
                        .filter(|map| {
                            let mut materialized = map.materialized_local_slots.clone();
                            materialized.sort_unstable();
                            materialized.dedup();
                            materialized == live_locals
                        })
                        .count();
                    let classification = match (matching_maps.len(), exact_live_local_maps) {
                        (0, _) => "no-resume-map",
                        (1, 1) => "unique-local-layout-match",
                        (1, _) => "local-layout-mismatch",
                        (_, 0) => "resume-coordinate-collision-no-local-match",
                        _ => "resume-coordinate-collision",
                    };
                    format!(
                        "id={site_id}:resume={}:live_locals={live_locals:?}:maps={}:exact_local_maps={exact_live_local_maps}:class={classification}",
                        site.resume_pc,
                        matching_maps.len(),
                    )
                })
                .collect(),
            emitted_deopt_coordinate_rows: compiled
                .deopt_sites
                .iter()
                .enumerate()
                .map(|(site_id, site)| {
                    let source_resume = record.source_coordinate_map.source_pc(
                        site.resume_pc as usize,
                        record.source_entry_pc,
                    );
                    format!(
                        "id={site_id}:normalized_resume={}:source_resume={source_resume:?}:record_target={}",
                        site.resume_pc,
                        source_resume == Some(record.deopt_resume_source_pc),
                    )
                })
                .collect(),
            emitted_deopt_pair_rows,
            refusal_reason: None,
        }
        }
        Err(reason) => OsrNestedRegionCompileDisabledProbe {
            status: "refused",
            compiled_deopt_sites: 0,
            uses_frame_base_transport: false,
            deopt_rows: Vec::new(),
            domain_map_rows: Vec::new(),
            deopt_domain_association_rows: Vec::new(),
            emitted_deopt_coordinate_rows: Vec::new(),
            emitted_deopt_pair_rows: Vec::new(),
            refusal_reason: Some(reason),
        },
    }
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceWritebackResumePlan {
    pub(super) compiled_storeback_slots: Vec<usize>,
    pub(super) contract_storeback_slots_present: bool,
    pub(super) pre_write_deopt_live_slots: Vec<usize>,
    pub(super) post_write_resume_live_in_slots: Vec<usize>,
    pub(super) final_heap_write_receiver_slot: usize,
    pub(super) final_heap_write_index_slot: usize,
    pub(super) final_heap_write_value_slot: usize,
    pub(super) resume_pc: usize,
    pub(super) deopt_fixed_register_capacity: usize,
    pub(super) requires_memory_payload: bool,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceContractCandidate {
    pub(super) bound_receiver_slot: usize,
    pub(super) write_receiver_slot: usize,
    pub(super) outer_induction_slot: usize,
    pub(super) inner_induction_slot: usize,
    pub(super) accumulator_slot: usize,
    pub(super) inner_read_receiver_slot: usize,
    pub(super) outer_guard_pc: usize,
    pub(super) inner_guard_pc: usize,
    pub(super) inner_read_pc: usize,
    pub(super) accumulator_store_pc: usize,
    pub(super) final_write_pc: usize,
    pub(super) final_write_resume_pc: usize,
    pub(super) inner_backedge_pc: usize,
    pub(super) outer_backedge_pc: usize,
    pub(super) outer_exit_pc: usize,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterInductionSuffixContinuationProbe {
    pub(super) status: &'static str,
    pub(super) suffix_start_pc: usize,
    pub(super) suffix_store_pc: usize,
    pub(super) suffix_backedge_pc: usize,
    pub(super) suffix_exit_pc: usize,
    pub(super) induction_slot: usize,
    pub(super) pre_inc_tmp_slot: usize,
    pub(super) post_inc_tmp_slot: usize,
    pub(super) required_storeback_slots: Vec<usize>,
    pub(super) storeback_tmp_slots: Vec<usize>,
    pub(super) op_shape: Vec<&'static str>,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrInnerUpdateTempOwnershipProbe {
    pub(super) status: &'static str,
    pub(super) load_pc: usize,
    pub(super) induction_slot: usize,
    pub(super) pre_tmp_slot: usize,
    pub(super) post_tmp_slot: usize,
    pub(super) pre_store_pc: usize,
    pub(super) post_store_pc: usize,
    pub(super) post_load_pc: usize,
    pub(super) induction_store_pc: usize,
    pub(super) pre_load_pc: usize,
    pub(super) next_pc: usize,
    pub(super) next_op: Option<rusty_js_bytecode::op::Op>,
    pub(super) materializable_from_induction: bool,
}
#[derive(Debug, Clone)]
pub(super) struct OsrCompactGeneratedEntryAbiProbe {
    pub(super) status: &'static str,
    pub(super) payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) materialized_temp_slots: Vec<usize>,
    pub(super) inner_materialized_temp_slots: Vec<usize>,
    pub(super) suffix_materialized_temp_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) current_payload_arity: usize,
    pub(super) numeric_payload_arity: usize,
    pub(super) current_jitfn_arity_supported: bool,
    pub(super) split_numeric_jitfn_arity_supported: bool,
    pub(super) current_entry_binds_object_payload_slots: bool,
    pub(super) numeric_only_payload_requires_new_entry_binding: bool,
    pub(super) refused_reason: &'static str,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrPostcallSuffixBinding {
    pub(super) outer_site_pc: usize,
    pub(super) candidate: OsrOuterSliceContractCandidate,
    pub(super) suffix: OsrOuterInductionSuffixContinuationProbe,
}
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub(super) struct OsrPostcallSuffixBindingKey {
    pub(super) bytecode_ptr: usize,
    pub(super) source_entry_pc: usize,
    pub(super) source_end_pc: usize,
    pub(super) local_count: usize,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) receiver_slots: Vec<u16>,
}
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub(super) struct OsrCompactFrameWritebackKey {
    pub(super) bytecode_ptr: usize,
    pub(super) source_end_pc: usize,
    pub(super) local_count: usize,
    pub(super) osr_storeback_slots: Vec<usize>,
    pub(super) suffix_required_storeback_slots: Vec<usize>,
    pub(super) suffix_storeback_tmp_slots: Vec<usize>,
    pub(super) suffix_induction_slot: usize,
    pub(super) write_receiver_slot: usize,
    pub(super) outer_induction_slot: usize,
    pub(super) accumulator_slot: usize,
    pub(super) inner_induction_slot: usize,
}

thread_local! {
    static OSR_POSTCALL_SUFFIX_BINDING_CACHE:
        RefCell<HashMap<OsrPostcallSuffixBindingKey, std::rc::Rc<Vec<OsrPostcallSuffixBinding>>>> =
            RefCell::new(HashMap::new());
    static OSR_COMPACT_FRAME_WRITEBACK_SLOT_CACHE:
        RefCell<HashMap<OsrCompactFrameWritebackKey, std::rc::Rc<Vec<usize>>>> =
            RefCell::new(HashMap::new());
}

static OSR_COMPACT_FRAME_WRITEBACK_SOURCE_PROBE_PRINTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(super) fn postcall_suffix_bindings_for_frame_array(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    local_count: usize,
    osr_storeback_slots: &[usize],
    receiver_slots: &[u16],
) -> std::rc::Rc<Vec<OsrPostcallSuffixBinding>> {
    let mut storeback_slots = osr_storeback_slots.to_vec();
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    let mut receiver_slots = receiver_slots.to_vec();
    receiver_slots.sort_unstable();
    receiver_slots.dedup();
    let key = OsrPostcallSuffixBindingKey {
        bytecode_ptr: bytecode.as_ptr() as usize,
        source_entry_pc,
        source_end_pc,
        local_count,
        storeback_slots,
        receiver_slots,
    };
    if let Some(cached) =
        OSR_POSTCALL_SUFFIX_BINDING_CACHE.with(|cache| cache.borrow().get(&key).cloned())
    {
        return cached;
    }

    let source_post_loop_live_slots =
        post_loop_direct_load_local_slots(bytecode, source_end_pc, local_count);
    let mut bindings = Vec::new();
    let suffix_binding_trace = osr_site135_suffix_binding_trace();
    let enclosing_regions =
        enclosing_loop_regions_for_slice(bytecode, source_entry_pc, source_end_pc, local_count);
    if suffix_binding_trace {
        eprintln!(
            "[osr-site135-suffix-binding-trace] source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} local_count={local_count} storeback_slots={:?} receiver_slots={:?} source_post_loop_live_slots={source_post_loop_live_slots:?} enclosing_region_count={} event=begin",
            key.storeback_slots,
            key.receiver_slots,
            enclosing_regions.len()
        );
    }
    for (outer_site_pc, outer_entry_pc, outer_end_pc, outer_post_loop_live_slots) in
        enclosing_regions
    {
        let mut outer_flow_slots = key.storeback_slots.clone();
        outer_flow_slots.extend(source_post_loop_live_slots.iter().copied());
        outer_flow_slots.extend(key.receiver_slots.iter().map(|slot| usize::from(*slot)));
        outer_flow_slots.sort_unstable();
        outer_flow_slots.dedup();
        let outer_flow_events = slice_local_flow_event_trace(
            bytecode,
            outer_entry_pc,
            outer_end_pc,
            &outer_flow_slots,
            64,
        );
        let strict_candidate = strict_outer_slice_contract_candidate(
            bytecode,
            outer_site_pc,
            outer_entry_pc,
            outer_end_pc,
        );
        let flow_candidate = if strict_candidate.is_none() {
            flow_event_outer_slice_contract_candidate(
                &outer_flow_events,
                outer_site_pc,
                outer_entry_pc,
                outer_end_pc,
            )
        } else {
            None
        };
        let Some(candidate) = strict_candidate.or(flow_candidate) else {
            if suffix_binding_trace {
                eprintln!(
                    "[osr-site135-suffix-binding-trace] outer_site_pc={outer_site_pc} outer_entry_pc={outer_entry_pc} outer_end_pc={outer_end_pc} outer_post_loop_live_slots={outer_post_loop_live_slots:?} outer_flow_slots={outer_flow_slots:?} outer_flow_events={outer_flow_events:?} candidate_status=missing suffix_status=skipped event=region"
                );
            }
            continue;
        };
        let Some(suffix) = outer_induction_suffix_continuation_probe(bytecode, &candidate) else {
            if suffix_binding_trace {
                eprintln!(
                    "[osr-site135-suffix-binding-trace] outer_site_pc={outer_site_pc} outer_entry_pc={outer_entry_pc} outer_end_pc={outer_end_pc} outer_post_loop_live_slots={outer_post_loop_live_slots:?} outer_flow_slots={outer_flow_slots:?} candidate_status=recognized candidate={candidate:?} suffix_status=missing event=region"
                );
            }
            continue;
        };
        if suffix_binding_trace {
            eprintln!(
                "[osr-site135-suffix-binding-trace] outer_site_pc={outer_site_pc} outer_entry_pc={outer_entry_pc} outer_end_pc={outer_end_pc} outer_post_loop_live_slots={outer_post_loop_live_slots:?} outer_flow_slots={outer_flow_slots:?} candidate_status=recognized candidate={candidate:?} suffix_status=recognized suffix={suffix:?} event=region"
            );
        }
        bindings.push(OsrPostcallSuffixBinding {
            outer_site_pc,
            candidate,
            suffix,
        });
    }
    if suffix_binding_trace {
        eprintln!(
            "[osr-site135-suffix-binding-trace] source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} binding_count={} event=end",
            bindings.len()
        );
    }
    let bindings = std::rc::Rc::new(bindings);
    OSR_POSTCALL_SUFFIX_BINDING_CACHE.with(|cache| {
        cache.borrow_mut().insert(key, bindings.clone());
    });
    bindings
}

pub(super) fn compact_frame_writeback_slots_for(
    bytecode: &[u8],
    source_end_pc: usize,
    local_count: usize,
    osr_storeback_slots: &[usize],
    candidate: &OsrOuterSliceContractCandidate,
    suffix: &OsrOuterInductionSuffixContinuationProbe,
) -> std::rc::Rc<Vec<usize>> {
    let mut osr_storeback_slots = osr_storeback_slots.to_vec();
    osr_storeback_slots.sort_unstable();
    osr_storeback_slots.dedup();
    let mut suffix_required_storeback_slots = suffix.required_storeback_slots.clone();
    suffix_required_storeback_slots.sort_unstable();
    suffix_required_storeback_slots.dedup();
    let mut suffix_storeback_tmp_slots = suffix.storeback_tmp_slots.clone();
    suffix_storeback_tmp_slots.sort_unstable();
    suffix_storeback_tmp_slots.dedup();
    let key = OsrCompactFrameWritebackKey {
        bytecode_ptr: bytecode.as_ptr() as usize,
        source_end_pc,
        local_count,
        osr_storeback_slots,
        suffix_required_storeback_slots,
        suffix_storeback_tmp_slots,
        suffix_induction_slot: suffix.induction_slot,
        write_receiver_slot: candidate.write_receiver_slot,
        outer_induction_slot: candidate.outer_induction_slot,
        accumulator_slot: candidate.accumulator_slot,
        inner_induction_slot: candidate.inner_induction_slot,
    };
    if let Some(cached) =
        OSR_COMPACT_FRAME_WRITEBACK_SLOT_CACHE.with(|cache| cache.borrow().get(&key).cloned())
    {
        return cached;
    }

    let source_post_loop_live_slots =
        post_loop_direct_load_local_slots(bytecode, source_end_pc, local_count);
    let mut publish_slots = key.osr_storeback_slots.clone();
    publish_slots.extend(key.suffix_required_storeback_slots.iter().copied());
    publish_slots.extend(key.suffix_storeback_tmp_slots.iter().copied());
    publish_slots.push(key.suffix_induction_slot);
    publish_slots.push(key.write_receiver_slot);
    publish_slots.push(key.outer_induction_slot);
    publish_slots.push(key.accumulator_slot);
    publish_slots.push(key.inner_induction_slot);
    publish_slots.extend(source_post_loop_live_slots.iter().copied());
    publish_slots.sort_unstable();
    publish_slots.dedup();
    if cruft_env_var("CRUFT_LEJIT_COMPACT_FRAME_WRITEBACK_SOURCE_PROBE").is_ok()
        && !OSR_COMPACT_FRAME_WRITEBACK_SOURCE_PROBE_PRINTED
            .swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        let candidate_operand_slots = [
            key.suffix_induction_slot,
            key.write_receiver_slot,
            key.outer_induction_slot,
            key.accumulator_slot,
            key.inner_induction_slot,
        ];
        let mut slots_without_post_loop_live = key.osr_storeback_slots.clone();
        slots_without_post_loop_live.extend(key.suffix_required_storeback_slots.iter().copied());
        slots_without_post_loop_live.extend(key.suffix_storeback_tmp_slots.iter().copied());
        slots_without_post_loop_live.extend(candidate_operand_slots.iter().copied());
        slots_without_post_loop_live.sort_unstable();
        slots_without_post_loop_live.dedup();
        let post_loop_only_slots = source_post_loop_live_slots
            .iter()
            .copied()
            .filter(|slot| !slots_without_post_loop_live.contains(slot))
            .collect::<Vec<_>>();
        eprintln!(
            "[osr-compact-frame-writeback-source-probe] source_end_pc={source_end_pc} local_count={local_count} osr_storeback_slots={:?} suffix_required_storeback_slots={:?} suffix_storeback_tmp_slots={:?} candidate_operand_slots={candidate_operand_slots:?} source_post_loop_live_slots={source_post_loop_live_slots:?} slots_without_post_loop_live={slots_without_post_loop_live:?} post_loop_only_slots={post_loop_only_slots:?} publish_slots={publish_slots:?} execute=false next={}",
            key.osr_storeback_slots,
            key.suffix_required_storeback_slots,
            key.suffix_storeback_tmp_slots,
            if post_loop_only_slots.is_empty() {
                "derive-suffix-or-candidate-payload-partition"
            } else {
                "derive-post-loop-live-slot-effect-contract"
            }
        );
    }
    let publish_slots = std::rc::Rc::new(publish_slots);
    OSR_COMPACT_FRAME_WRITEBACK_SLOT_CACHE.with(|cache| {
        cache.borrow_mut().insert(key, publish_slots.clone());
    });
    publish_slots
}

pub(super) fn osr_deopt_site_remap_samples(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    source_entry_pc: usize,
) -> (Vec<String>, Vec<String>) {
    let deopt_resume_remaps = deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| {
            format!(
                "{}:{}->{}",
                site_id,
                site.resume_pc,
                site.resume_pc.saturating_add(source_entry_pc as u32)
            )
        })
        .collect::<Vec<_>>();
    let deopt_reason_payload_remaps = deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| match site.reason {
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => format!(
                "{}:SideEffectCallError.call_pc:{}->{}",
                site_id,
                call_pc,
                call_pc.saturating_add(source_entry_pc as u32)
            ),
            rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } => format!(
                "{}:IntegerOverflow.op_pc:{}->{}",
                site_id,
                op_pc,
                op_pc.saturating_add(source_entry_pc as u32)
            ),
            rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } => format!(
                "{}:Site135HolePrototypeMiss.read_pc:{}->{}",
                site_id,
                read_pc,
                read_pc.saturating_add(source_entry_pc as u32)
            ),
            ref reason => format!("{}:{reason:?}:no-pc-payload", site_id),
        })
        .collect::<Vec<_>>();
    (deopt_resume_remaps, deopt_reason_payload_remaps)
}

pub(super) fn osr_deopt_site_source_windows(
    bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    source_entry_pc: usize,
) -> Vec<String> {
    deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| {
            let source_pc = match site.reason {
                rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => {
                    call_pc.saturating_add(source_entry_pc as u32) as usize
                }
                rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } => {
                    op_pc.saturating_add(source_entry_pc as u32) as usize
                }
                rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } => {
                    read_pc.saturating_add(source_entry_pc as u32) as usize
                }
                _ => site.resume_pc.saturating_add(source_entry_pc as u32) as usize,
            };
            format!(
                "{site_id}@{source_pc}:{:?}",
                op_window_trace(bytecode, source_pc, 12)
            )
        })
        .collect()
}

#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceLoweringContract {
    pub(super) helper_setindex: &'static str,
    pub(super) helper_deopt: &'static str,
    pub(super) generated_entry_pc: usize,
    pub(super) generated_exit_pc: usize,
    pub(super) final_write_pc: usize,
    pub(super) resume_pc: usize,
    pub(super) register_payload_slots: Vec<usize>,
    pub(super) padded_register_payload_slots: Vec<Option<usize>>,
    pub(super) frame_base_required: bool,
    pub(super) setindex_semantics: &'static str,
    pub(super) execution_gate: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceGeneratedBodyProbe {
    pub(super) lowering_status: &'static str,
    pub(super) block_shape: Vec<&'static str>,
    pub(super) helper_calls: Vec<&'static str>,
    pub(super) deopt_edges: Vec<&'static str>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) refused_reason: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceDirectBodyAbiProbe {
    pub(super) status: &'static str,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) stable_callee_preload_slots: Vec<usize>,
    pub(super) deopt_site_count: usize,
    pub(super) requires_resume_mode: bool,
    pub(super) helper_boundary_count: usize,
    pub(super) invoke_kind_candidate: &'static str,
    pub(super) refused_reason: &'static str,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceDirectBodyContractCarrier {
    pub(super) payload_slots: Vec<usize>,
    pub(super) i64_payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) contract: rusty_js_jit::OsrScalarStorebackContract,
}

pub(super) fn outer_slice_direct_body_contract_carrier(
    bytecode: &[u8],
    candidate: &OsrOuterSliceContractCandidate,
    abi: &OsrOuterSliceDirectBodyAbiProbe,
    suffix_storeback_widen_probe: bool,
) -> OsrOuterSliceDirectBodyContractCarrier {
    let mut numeric_payload_slots = abi.numeric_payload_slots.clone();
    let mut storeback_slots = abi.storeback_slots.clone();
    let mut i64_payload_slots = Vec::new();
    if suffix_storeback_widen_probe {
        if let Some(suffix) = outer_induction_suffix_continuation_probe(bytecode, candidate) {
            numeric_payload_slots.extend(suffix.required_storeback_slots.iter().copied());
            storeback_slots.extend(suffix.required_storeback_slots.iter().copied());
            i64_payload_slots.extend(
                suffix
                    .required_storeback_slots
                    .iter()
                    .copied()
                    .filter(|slot| *slot != 2),
            );
            numeric_payload_slots.sort_unstable();
            numeric_payload_slots.dedup();
            storeback_slots.sort_unstable();
            storeback_slots.dedup();
            i64_payload_slots.sort_unstable();
            i64_payload_slots.dedup();
            eprintln!(
                "[site182-suffix-storeback-widen-probe] status=armed payload_slots={numeric_payload_slots:?} i64_payload_slots={i64_payload_slots:?} storeback_slots={storeback_slots:?} suffix_required_storeback_slots={:?} execute=false next=compile-widened-direct-body-contract",
                suffix.required_storeback_slots
            );
        } else {
            eprintln!(
                "[site182-suffix-storeback-widen-probe] status=unrecognized payload_slots={numeric_payload_slots:?} storeback_slots={storeback_slots:?} execute=false next=derive-suffix-shape-classifier"
            );
        }
    }
    let mut payload_slots = abi.object_payload_slots.clone();
    payload_slots.extend(numeric_payload_slots.iter().copied());
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let contract = rusty_js_jit::OsrScalarStorebackContract {
        payload_slots: payload_slots.clone(),
        i64_payload_slots: i64_payload_slots.clone(),
        object_payload_slots: abi.object_payload_slots.clone(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(storeback_slots.clone()),
        storeback_suffix_literals: Vec::new(),
    };
    OsrOuterSliceDirectBodyContractCarrier {
        payload_slots,
        i64_payload_slots,
        object_payload_slots: abi.object_payload_slots.clone(),
        storeback_slots,
        contract,
    }
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceDirectBodyDispatchProbe {
    pub(super) status: &'static str,
    pub(super) invoke_kind_candidate: &'static str,
    pub(super) compiled_scalar_arity: Option<Option<usize>>,
    pub(super) compiled_deopt_site_count: Option<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) required_jitfn_abi: &'static str,
    pub(super) refused_reason: &'static str,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceCallableAbiPublicationProbe {
    pub(super) status: &'static str,
    pub(super) payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) stable_callee_preload_slots: Vec<usize>,
    pub(super) compile_status: String,
    pub(super) published_scalar_arity: Option<Option<usize>>,
    pub(super) deopt_site_count: Option<usize>,
    pub(super) deopt_resume_remaps: Vec<String>,
    pub(super) deopt_reason_payload_remaps: Vec<String>,
    pub(super) deopt_reason_source_windows: Vec<String>,
    pub(super) refused_reason: &'static str,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceIrAsmEmitterProbe {
    pub(super) lowering_status: &'static str,
    pub(super) normalized_entry_pc: usize,
    pub(super) normalized_exit_pc: usize,
    pub(super) normalized_final_write_pc: usize,
    pub(super) normalized_resume_pc: usize,
    pub(super) normalized_inner_backedge_pc: usize,
    pub(super) normalized_outer_backedge_pc: usize,
    pub(super) jump_rewrites: Vec<String>,
    pub(super) required_proto_step: &'static str,
    pub(super) refused_reason: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceSyntheticProtoNormalizerProbe {
    pub(super) status: &'static str,
    pub(super) normalized_bytecode: Vec<u8>,
    pub(super) normalized_byte_len: usize,
    pub(super) rewritten_jump_count: usize,
    pub(super) normalized_jump_rewrites: Vec<String>,
    pub(super) source_coordinate_map: RewritePcMap,
    pub(super) final_write_opcode_pc: usize,
    pub(super) resume_pc: usize,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrNestedRegionRecord {
    pub(super) source_site_pc: usize,
    pub(super) source_entry_pc: usize,
    pub(super) source_end_pc: usize,
    pub(super) normalized_proto: Vec<u8>,
    pub(super) source_coordinate_map: RewritePcMap,
    pub(super) payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) normal_exit_normalized_pc: usize,
    pub(super) normal_exit_source_pc: usize,
    pub(super) deopt_resume_normalized_pc: usize,
    pub(super) deopt_resume_source_pc: usize,
}
#[derive(Debug, Clone)]
pub(super) struct OsrNestedRegionMixedDomainMap {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) rooted_object_payloads: Vec<(usize, rusty_js_gc::ObjectId)>,
    pub(super) object_rooting_owner: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrNestedRegionForcedDeoptPacket {
    pub(super) reason: rusty_js_jit::DeoptReason,
    pub(super) source_resume_pc: usize,
    pub(super) recovered_locals: Vec<(usize, Value)>,
    pub(super) stack_is_empty: bool,
    pub(super) no_replay_boundary: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrNestedRegionCompileDisabledProbe {
    pub(super) status: &'static str,
    pub(super) compiled_deopt_sites: usize,
    pub(super) uses_frame_base_transport: bool,
    pub(super) deopt_rows: Vec<String>,
    pub(super) domain_map_rows: Vec<String>,
    pub(super) deopt_domain_association_rows: Vec<String>,
    pub(super) emitted_deopt_coordinate_rows: Vec<String>,
    pub(super) emitted_deopt_pair_rows: Vec<String>,
    pub(super) refusal_reason: Option<String>,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceTranslatorEmitterProbe {
    pub(super) status: &'static str,
    pub(super) normalized_byte_len: usize,
    pub(super) rewritten_byte_len: usize,
    pub(super) stable_callee_preload_count: usize,
    pub(super) stable_callee_preload_slots: Vec<usize>,
    pub(super) compile_status: String,
    pub(super) deopt_site_count: Option<usize>,
    pub(super) scalar_arity: Option<Option<usize>>,
    pub(super) refused_reason: &'static str,
    pub(super) bridge_cache_site_pc: Option<usize>,
    pub(super) bridge_source_entry_pc: Option<usize>,
    pub(super) bridge_source_end_pc: Option<usize>,
    pub(super) bridge_invoke_kind: Option<&'static str>,
    pub(super) bridge_install_gate: &'static str,
    pub(super) next_step: &'static str,
}
#[derive(Debug, Clone)]
pub(super) struct OsrOuterSliceLoadUpvalueContextProbe {
    pub(super) status: &'static str,
    pub(super) normalized_pc: usize,
    pub(super) source_pc: usize,
    pub(super) upvalue_slot: Option<usize>,
    pub(super) materialized_local_slot: Option<usize>,
    pub(super) upvalue_name: String,
    pub(super) upvalue_value_kind: &'static str,
    pub(super) window: Vec<String>,
    pub(super) call_shape: &'static str,
    pub(super) refused_reason: &'static str,
    pub(super) next_step: &'static str,
}
pub(super) fn outer_slice_load_upvalue_context_probe(
    frame: &Frame<'_>,
    normalizer: &OsrOuterSliceSyntheticProtoNormalizerProbe,
    source_entry_pc: usize,
    compile_status: &str,
) -> Option<OsrOuterSliceLoadUpvalueContextProbe> {
    load_upvalue_context_probe_from_bytecode(
        frame,
        &normalizer.normalized_bytecode,
        normalizer.normalized_byte_len,
        source_entry_pc,
        compile_status,
    )
}
pub(super) fn load_upvalue_context_probe_from_bytecode(
    frame: &Frame<'_>,
    bytecode: &[u8],
    byte_len: usize,
    source_entry_pc: usize,
    compile_status: &str,
) -> Option<OsrOuterSliceLoadUpvalueContextProbe> {
    let marker = "LoadUpvalue at pc=";
    let normalized_pc = compile_status
        .split(marker)
        .nth(1)
        .and_then(|tail| tail.split(':').next())
        .and_then(|pc| pc.parse::<usize>().ok())?;
    if op_at_pc(bytecode, normalized_pc) != Some(Op::LoadUpvalue) {
        return None;
    }
    let upvalue_slot = local_operand_at(bytecode, normalized_pc, Op::LoadUpvalue);
    let materialized_local_slot = next_pc_after(bytecode, normalized_pc).and_then(|store_pc| {
        match op_at_pc(bytecode, store_pc) {
            Some(Op::InitLocal | Op::StoreLocal) => {
                let op = op_at_pc(bytecode, store_pc)?;
                local_operand_at(bytecode, store_pc, op)
            }
            _ => None,
        }
    });
    let upvalue_name = upvalue_slot
        .and_then(|slot| frame.upvalue_names.get(slot))
        .map(|desc| desc.name.clone())
        .unwrap_or_else(|| "<unnamed>".to_string());
    let upvalue_value_kind = upvalue_slot
        .and_then(|slot| frame.upvalues.get(slot))
        .map(|cell| {
            let value = cell.borrow();
            value_kind_name(&value)
        })
        .unwrap_or("missing");
    let pcs = instruction_pcs(bytecode, 0, byte_len);
    let index = pcs.iter().position(|pc| *pc == normalized_pc)?;
    let start = index.saturating_sub(3);
    let end = (index + 5).min(pcs.len());
    let window = pcs[start..end]
        .iter()
        .filter_map(|pc| op_trace_detail(bytecode, *pc))
        .collect::<Vec<_>>();
    let call_shape = pcs[index + 1..]
        .iter()
        .copied()
        .take(4)
        .find_map(|pc| match op_at_pc(bytecode, pc) {
            Some(Op::Call) => Some(match bytecode.get(pc + 1).copied() {
                Some(0) => "load-upvalue-call0",
                Some(1) => "load-upvalue-call1",
                Some(2) => "load-upvalue-call2",
                Some(_) => "load-upvalue-calln",
                None => "load-upvalue-call-truncated",
            }),
            Some(Op::CallMethod | Op::CallMethodIcCached | Op::TailCall | Op::TailCallMethod) => {
                Some("load-upvalue-nonplain-call")
            }
            _ => None,
        })
        .unwrap_or("load-upvalue-noncall");
    Some(OsrOuterSliceLoadUpvalueContextProbe {
        status: "ok",
        normalized_pc,
        source_pc: source_entry_pc + normalized_pc,
        upvalue_slot,
        materialized_local_slot,
        upvalue_name,
        upvalue_value_kind,
        window,
        call_shape,
        refused_reason: "translator-emitter-loadupvalue-context-only",
        next_step: match call_shape {
            "load-upvalue-call0" | "load-upvalue-call1" => {
                "repair-existing-stable-callee-preload-for-normalized-outer-slice"
            }
            "load-upvalue-call2" => "derive-stable-callee-call2-preload-for-normalized-outer-slice",
            _ => "derive-narrow-translator-alphabet-fact-for-normalized-loadupvalue",
        },
    })
}
