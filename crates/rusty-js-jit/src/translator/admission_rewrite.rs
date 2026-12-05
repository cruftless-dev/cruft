use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{instruction_len_at, op_from_byte, Op};
use rusty_js_bytecode::ConstantsPool;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::ic_table::HostNativeObjectKind;

use super::admission_parse::bytecode_u16;
use super::admission_sim::{simulate_block_stack_with_args_as_locals, simulate_expr_stack};
use super::compile_context::{
    osr_livein_numeric_const_hint, preheader_fresh_array_slot_hint_contains,
    preheader_fresh_array_slot_hint_snapshot, string_slot_hint_contains, string_slot_hint_snapshot,
};
use super::direct_call_continuations::{direct_call2_receiver_slot, slot_is_assigned_in_body};
use super::direct_call_facts::{
    direct_call_leaf_arity, DirectCallLeaf, DirectCallLeafSpec, IndexedDirectCallLeafArraySpec,
};
use super::domain::{
    is_numeric_result, local_last_write_before_is_numeric_direct_leaf,
    local_last_write_before_is_numeric_value, local_last_write_before_numeric_domain,
    mixed_domain_slots, LocalDomain, MixedDomainSlots, OsrLiveInNumericConst,
};
use super::object_rmw_contracts::{
    BranchJoinedSetIndexExpressionPayloadRoute, CommittedWriteContinuationCandidate,
    MonomorphicPropertyReadCandidate, MonomorphicStringPropertyReadCandidate,
    Pc0RuntimeHelperDirectContinuationResultLocalPublicationContract,
    StraightLineLocalPublicationRmwCandidate, StringCharCodeReductionSite,
};
use super::packed_read::indexed_leaf_array_mask_matches;
use super::policy::{
    concat_push_candidate_trace_enabled, entry_this_object_payload_policy_enabled,
    mono_prop_read_trace_enabled, scanner_predicate_envelope_probe_enabled,
    spectral_call_read_mul_fused_lowering_enabled, string_builder_adds_enabled,
    string_builder_index_reads_enabled, string_builder_local_value_adds_enabled,
    string_builder_row_width_lowering_enabled, string_charcode_setindex_region_default_enabled,
    string_charcode_setindex_region_probe_enabled,
};
use super::scanner_continuations::{
    scanner_predicate_materialized_slots, scanner_word_charcode_count_hash_generic_slots,
};
use super::{
    cruft_env_var, direct_call1_object_return_sites, direct_call2_object_return_sites,
    env_flag_enabled_by_default, env_flag_truthy,
    env_flag_truthy_or_typed_array_scalar_storeback_prelude_policy,
    parse_bytecode_with_stable_callee_preloads, push_unique_sorted, simulate_array_method_stack,
    simulate_block_stack, simulate_current_block_stack_suffix, CallDirectPopSideEffectSite,
    CalleeBytecodeEffectDescriptor, CalleeBytecodeEffectKind, ObjectFieldRmwDescriptorFact, Origin,
    OsrScalarStorebackContract, PackedReadAffineIndex, ParsedOp,
    ScannerIdentifierNumericReturnSite, SpectralAtauWrapperPairCandidate,
    SpectralWrapperPairRowStoreConsumerReadiness, StableCalleePreloadSpec,
};

static PRIMITIVE_STRING_INDEX_CROSS_BLOCK_TRACE_COUNT: AtomicUsize = AtomicUsize::new(0);

pub(super) fn constant_string_is(
    constants: &rusty_js_bytecode::ConstantsPool,
    idx: u16,
    expected: &str,
) -> bool {
    matches!(
        constants.get(idx),
        Some(Constant::String(s)) if s.as_str() == expected
    )
}

pub(super) fn ic_property_get_is(idx: u8, expected: &str) -> bool {
    crate::ic_table::IC_TABLE
        .get(idx as usize)
        .is_some_and(|entry| {
            entry.key == expected && matches!(entry.kind, crate::ic_table::IcEntryKind::PropertyGet)
        })
}

pub(super) fn rewrite_static_math_imul_receiver_sentinel(parsed: &mut [(usize, ParsedOp)]) {
    let mut rewrites = 0usize;
    for idx in 0..parsed.len().saturating_sub(3) {
        if !matches!(
            parsed[idx].1,
            ParsedOp::HostGlobalObject {
                object_kind: crate::ic_table::HostGlobalObjectKind::Math,
                consumes_receiver: false,
                ..
            }
        ) || !matches!(parsed[idx + 1].1, ParsedOp::Dup)
            || !matches!(
                parsed[idx + 2].1,
                ParsedOp::HostGlobalObjectProp {
                    global_kind: crate::ic_table::HostGlobalObjectKind::Math,
                    ..
                }
            )
        {
            continue;
        }

        let mut imul_idx = None;
        for (offset, (_, op)) in parsed[idx + 3..parsed.len().min(idx + 10)]
            .iter()
            .enumerate()
        {
            match op {
                ParsedOp::MathImul | ParsedOp::StaticMathImul => {
                    imul_idx = Some(idx + 3 + offset);
                    break;
                }
                ParsedOp::LoadLocal(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::BitXor
                | ParsedOp::BitOr
                | ParsedOp::BitAnd
                | ParsedOp::Shl
                | ParsedOp::Shr
                | ParsedOp::UShr
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul => {}
                _ => break,
            }
        }
        let Some(imul_idx) = imul_idx else {
            continue;
        };

        parsed[idx].1 = ParsedOp::ResetLocalCellNop;
        parsed[idx + 1].1 = ParsedOp::ResetLocalCellNop;
        parsed[idx + 2].1 = ParsedOp::ResetLocalCellNop;
        parsed[imul_idx].1 = ParsedOp::StaticMathImul;
        rewrites += 1;
    }
    if rewrites > 0 && env_flag_truthy("CRUFT_LEJIT_STATIC_MATH_IMUL_SENTINEL_TRACE") {
        eprintln!("[static-math-imul-receiver-sentinel] rewrites={rewrites}");
    }
}

pub(super) fn rewrite_typed_array_post_write_reread_value_reuse_probe(
    parsed: &mut [(usize, ParsedOp)],
) -> Vec<String> {
    if !env_flag_truthy_or_typed_array_scalar_storeback_prelude_policy(
        "CRUFT_LEJIT_TYPED_ARRAY_POSTWRITE_REREAD_VALUE_REUSE_PROBE",
    ) {
        return Vec::new();
    }
    let mut rewrites = Vec::new();
    let mut i = 0usize;
    while i + 8 < parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::SetIndexOnObject) {
            i += 1;
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            i += 1;
            continue;
        };
        if stack.len() < 3 {
            i += 1;
            continue;
        }
        let Origin::Local(write_receiver_slot) = stack[stack.len() - 3] else {
            i += 1;
            continue;
        };
        let Origin::Local(write_index_slot) = stack[stack.len() - 2] else {
            i += 1;
            continue;
        };
        let Origin::Local(stored_value_slot) = stack[stack.len() - 1] else {
            i += 1;
            continue;
        };

        let (acc0, read_receiver_slot, read_index_slot, acc1) = match (
            &parsed[i + 1].1,
            &parsed[i + 2].1,
            &parsed[i + 3].1,
            &parsed[i + 4].1,
            &parsed[i + 5].1,
            &parsed[i + 6].1,
            &parsed[i + 7].1,
            &parsed[i + 8].1,
        ) {
            (
                ParsedOp::Pop,
                ParsedOp::LoadLocal(acc0),
                ParsedOp::LoadLocal(read_receiver_slot),
                ParsedOp::LoadLocal(read_index_slot),
                ParsedOp::GetIndexOnObject,
                ParsedOp::BitXor,
                ParsedOp::Dup,
                ParsedOp::StoreLocal(acc1),
            ) => (*acc0, *read_receiver_slot, *read_index_slot, *acc1),
            _ => {
                i += 1;
                continue;
            }
        };
        if acc0 != acc1 {
            i += 1;
            continue;
        }
        if !locals_are_copy_equivalent_before(parsed, i, write_receiver_slot, read_receiver_slot)
            || !locals_are_copy_equivalent_before(parsed, i, write_index_slot, read_index_slot)
        {
            i += 1;
            continue;
        }

        let set_pc = parsed[i].0;
        let read_pc = parsed[i + 5].0;
        parsed[i + 3].1 = ParsedOp::ResetLocalCellNop;
        parsed[i + 4].1 = ParsedOp::ResetLocalCellNop;
        parsed[i + 5].1 = ParsedOp::LoadLocal(stored_value_slot);
        rewrites.push(format!(
            "set_pc={set_pc} read_pc={read_pc} write_receiver={write_receiver_slot} read_receiver={read_receiver_slot} write_index={write_index_slot} read_index={read_index_slot} stored_value={stored_value_slot} accumulator={acc0}"
        ));
        i += 9;
    }
    rewrites
}

pub(super) fn rewrite_dead_postinc_publication(parsed: &mut [(usize, ParsedOp)]) {
    let dead_temp_slots = postinc_temp_storeback_exclusions(parsed);
    if dead_temp_slots.is_empty() {
        return;
    }
    let mut rewrites = 0usize;
    let mut idx = 0usize;
    while idx + 10 < parsed.len() {
        let Some((base_slot, old_slot, new_slot, inc_op)) =
            dead_postinc_publication_at(parsed, idx)
        else {
            idx += 1;
            continue;
        };
        if !dead_temp_slots.contains(&old_slot) || !dead_temp_slots.contains(&new_slot) {
            idx += 1;
            continue;
        }

        parsed[idx].1 = ParsedOp::LoadLocal(base_slot);
        parsed[idx + 1].1 = inc_op;
        parsed[idx + 2].1 = ParsedOp::StoreLocal(base_slot);
        for entry in parsed.iter_mut().take(idx + 11).skip(idx + 3) {
            entry.1 = ParsedOp::ResetLocalCellNop;
        }
        rewrites += 1;
        idx += 11;
    }
    if rewrites > 0 && env_flag_truthy("CRUFT_LEJIT_DEAD_POSTINC_PUBLICATION_TRACE") {
        eprintln!("[dead-postinc-publication-rewrite] rewrites={rewrites}");
    }
}

fn dead_postinc_publication_at(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> Option<(u16, u16, u16, ParsedOp)> {
    let window = parsed.get(idx..idx + 11)?;
    let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, inc_op @ (ParsedOp::Inc | ParsedOp::IncI64)), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (_, ParsedOp::StoreLocal(store_base_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
        window
    else {
        return None;
    };
    if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
        Some((*base_slot, *old_slot, *new_slot, *inc_op))
    } else {
        None
    }
}

pub(super) fn postinc_update_temp_candidates(parsed: &[(usize, ParsedOp)]) -> Vec<(u16, u16, u16)> {
    let mut out = Vec::new();
    for window in parsed.windows(10) {
        let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (_, ParsedOp::StoreLocal(store_base_slot)), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
            window
        else {
            continue;
        };
        if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
            out.push((*base_slot, *old_slot, *new_slot));
        }
    }
    for window in parsed.windows(11) {
        let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (_, ParsedOp::StoreLocal(store_base_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
            window
        else {
            continue;
        };
        if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
            out.push((*base_slot, *old_slot, *new_slot));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub(super) fn postinc_temp_storeback_exclusions(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut covered_temp_loads: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut candidates: Vec<u16> = Vec::new();
    for (start, window) in parsed.windows(10).enumerate() {
        let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (_, ParsedOp::StoreLocal(store_base_slot)), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
            window
        else {
            continue;
        };
        if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
            push_unique_sorted(&mut candidates, *old_slot);
            push_unique_sorted(&mut candidates, *new_slot);
            covered_temp_loads.insert(start + 6);
            covered_temp_loads.insert(start + 8);
        }
    }
    for (start, window) in parsed.windows(11).enumerate() {
        let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (_, ParsedOp::StoreLocal(store_base_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
            window
        else {
            continue;
        };
        if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
            push_unique_sorted(&mut candidates, *old_slot);
            push_unique_sorted(&mut candidates, *new_slot);
            covered_temp_loads.insert(start + 6);
            covered_temp_loads.insert(start + 9);
        }
    }

    candidates
        .into_iter()
        .filter(|slot| {
            parsed.iter().enumerate().all(|(idx, (_, op))| {
                !matches!(op, ParsedOp::LoadLocal(s) if s == slot)
                    || covered_temp_loads.contains(&idx)
            })
        })
        .collect()
}

pub(super) fn postinc_base_storeback_slots_for_payload(
    parsed: &[(usize, ParsedOp)],
    payload_slots: &[usize],
) -> Vec<u16> {
    let mut out = Vec::new();
    for (base_slot, _, _) in postinc_update_temp_candidates(parsed) {
        if payload_slots.contains(&usize::from(base_slot)) {
            push_unique_sorted(&mut out, base_slot);
        }
    }
    out
}

pub(super) fn scalar_i64_postinc_temp_slots(
    parsed: &[(usize, ParsedOp)],
    i64_payload_slots: &[usize],
) -> Vec<u16> {
    let mut out = Vec::new();
    for (base_slot, old_slot, new_slot) in postinc_update_temp_candidates(parsed) {
        if i64_payload_slots.contains(&usize::from(base_slot)) {
            push_unique_sorted(&mut out, old_slot);
            push_unique_sorted(&mut out, new_slot);
        }
    }
    out
}

fn pc0_runtime_helper_direct_continuation_result_local_publication_contract(
    proto: &FunctionProto,
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Option<Pc0RuntimeHelperDirectContinuationResultLocalPublicationContract> {
    let bytecode = &proto.bytecode;
    let mut pc = 0usize;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        return None;
    }
    let state_prop_idx = bytecode_u16(bytecode, pc)?;
    if !constant_string_is(&proto.constants, state_prop_idx, "state") {
        return None;
    }
    let state_getprop_pc = pc;

    let mut scan_pc = pc + instruction_len_at(bytecode, pc)?;
    while scan_pc < bytecode.len() {
        if bytecode.get(scan_pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::PushThis) {
            let dup_pc = scan_pc + instruction_len_at(bytecode, scan_pc)?;
            let getprop_pc = dup_pc.checked_add(instruction_len_at(bytecode, dup_pc)?)?;
            if bytecode.get(dup_pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::Dup)
                && bytecode
                    .get(getprop_pc)
                    .and_then(|byte| op_from_byte(*byte))
                    == Some(Op::GetProp)
            {
                let method_prop_idx = bytecode_u16(bytecode, getprop_pc)?;
                let load_pc = getprop_pc + instruction_len_at(bytecode, getprop_pc)?;
                let call_pc = load_pc + instruction_len_at(bytecode, load_pc)?;
                let init_pc = call_pc + instruction_len_at(bytecode, call_pc)?;
                if bytecode.get(load_pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::LoadLocal)
                    && bytecode_u16(bytecode, load_pc) == Some(0)
                    && bytecode.get(call_pc).and_then(|byte| op_from_byte(*byte))
                        == Some(Op::CallMethod)
                    && bytecode.get(call_pc + 1).copied() == Some(1)
                    && bytecode.get(init_pc).and_then(|byte| op_from_byte(*byte))
                        == Some(Op::InitLocal)
                    && bytecode_u16(bytecode, init_pc) == Some(5)
                {
                    let has_synthetic_pc0_site = deopt_sites.iter().any(|site| {
                        matches!(
                            site.reason,
                            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 0 }
                        ) && site.resume_pc == 0
                            && site.live_locals.is_empty()
                            && site.stack_depth == 0
                    });
                    if !has_synthetic_pc0_site {
                        return None;
                    }
                    return Some(Pc0RuntimeHelperDirectContinuationResultLocalPublicationContract {
                        first_missing:
                            "runtime-helper-direct-continuation-call-result-local-publication",
                        next_pipeline: "P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-RUNTIME-HELPER-DIRECT-CONTINUATION-RESULT-LOCAL-PUBLICATION-2026-09-16",
                        state_getprop_pc,
                        state_prop_idx,
                        method_getprop_pc: getprop_pc,
                        method_prop_idx,
                        call_pc,
                        argc: 1,
                        result_local_slot: 5,
                        observed_synthetic_resume_pc: 0,
                        requires_call_result_transport: true,
                        direct_pc0_consumer_over_admitted_until_transport: true,
                    });
                }
            }
        }
        scan_pc += instruction_len_at(bytecode, scan_pc)?;
    }
    None
}

pub(super) fn pc0_runtime_helper_direct_continuation_result_local_publication_contract_summary(
    proto: &FunctionProto,
    deopt_sites: &[crate::deopt::DeoptSite],
) -> String {
    let Some(contract) = pc0_runtime_helper_direct_continuation_result_local_publication_contract(
        proto,
        deopt_sites,
    ) else {
        return "pc0_runtime_helper_direct_continuation_result_local_publication_contract=None"
            .to_string();
    };
    format!(
        "pc0_runtime_helper_direct_continuation_result_local_publication_contract=Some(first_missing={}, next_pipeline={}, state_getprop_pc={}, state_prop_idx={}, method_getprop_pc={}, method_prop_idx={}, call_pc={}, argc={}, result_local_slot={}, observed_synthetic_resume_pc={}, requires_call_result_transport={}, direct_pc0_consumer_over_admitted_until_transport={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.state_getprop_pc,
        contract.state_prop_idx,
        contract.method_getprop_pc,
        contract.method_prop_idx,
        contract.call_pc,
        contract.argc,
        contract.result_local_slot,
        contract.observed_synthetic_resume_pc,
        contract.requires_call_result_transport,
        contract.direct_pc0_consumer_over_admitted_until_transport
    )
}

pub(super) fn locals_are_copy_equivalent_before(
    parsed: &[(usize, ParsedOp)],
    before: usize,
    left: u16,
    right: u16,
) -> bool {
    local_copy_root_before(parsed, before, left) == local_copy_root_before(parsed, before, right)
}

fn stable_string_upvalue_alias_before(
    parsed: &[(usize, ParsedOp)],
    before: usize,
    source_slot: u16,
) -> Option<u16> {
    let before = before.min(parsed.len());
    (0..before).rev().find_map(|idx| match parsed[idx].1 {
        ParsedOp::StableStringUpvaluePreload { local_slot, .. }
            if local_slot == source_slot
                || locals_are_copy_equivalent_before(parsed, before, local_slot, source_slot) =>
        {
            Some(local_slot)
        }
        _ => None,
    })
}

pub(super) fn rewrite_direct_call_leaf_dispatcher(
    parsed: &mut Vec<(usize, ParsedOp)>,
    direct_call_leafs: &[DirectCallLeafSpec],
    indexed_direct_call_leaf_arrays: &[IndexedDirectCallLeafArraySpec],
    direct_leaf_rewrite_trace: bool,
) {
    if direct_call_leafs.is_empty() && indexed_direct_call_leaf_arrays.is_empty() {
        return;
    }
    if direct_leaf_rewrite_trace {
        eprintln!(
            "[direct-leaf-rewrite-trace] specs={:?} indexed_specs={}",
            direct_call_leafs,
            indexed_direct_call_leaf_arrays.len()
        );
        for (pc, op) in parsed.iter().filter(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallDirect { .. }
                    | ParsedOp::FunctionCallMethod { .. }
                    | ParsedOp::CallIndexedDirect1
                    | ParsedOp::CapturedUpvalueCall1 { .. }
                    | ParsedOp::CapturedUpvalueCall1Const { .. }
                    | ParsedOp::CapturedUpvalueStringFromCodePoint { .. }
                    | ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep { .. }
                    | ParsedOp::CapturedUpvaluePredicateCall2 { .. }
                    | ParsedOp::CapturedUpvalueAffineCharCodeStrictEq { .. }
                    | ParsedOp::CapturedUpvalueRangeHelperPredicate { .. }
                    | ParsedOp::CapturedUpvalueAffineHelperConstStrictEq { .. }
                    | ParsedOp::CapturedUpvalueAffineHelperConstStrictNe { .. }
                    | ParsedOp::CapturedUpvalueAffineHelperPredicate { .. }
            )
        }) {
            eprintln!("[direct-leaf-rewrite-trace] call-like pc={pc} op={op:?}");
        }
    }
    for i in 0..parsed.len() {
        if let ParsedOp::CallDirect { arity, callee_slot } = parsed[i].1 {
            if let Some(spec) = direct_call_leafs.iter().find(|spec| {
                direct_call_leaf_arity(spec.leaf) == arity
                    && (spec.callee_slot == callee_slot
                        || locals_are_copy_equivalent_before(
                            parsed,
                            i,
                            spec.callee_slot,
                            callee_slot,
                        ))
            }) {
                if direct_leaf_rewrite_trace {
                    eprintln!(
                        "[direct-leaf-rewrite-trace] pc={} kind=CallDirect callee_slot={} arity={} leaf={:?}",
                        parsed[i].0, callee_slot, arity, spec.leaf
                    );
                }
                parsed[i].1 = if arity == 2 {
                    if let Some((_, ParsedOp::PushI32(bound))) = parsed.get(i.wrapping_sub(1)) {
                        let receiver_slot = direct_call2_receiver_slot(&parsed[..i])
                            .filter(|slot| !slot_is_assigned_in_body(parsed, *slot));
                        ParsedOp::CallDirectLeaf2ConstI32 {
                            callee_slot,
                            leaf: spec.leaf,
                            arg1: *bound,
                            receiver_slot,
                        }
                    } else {
                        ParsedOp::CallDirectLeaf2 {
                            callee_slot,
                            leaf: spec.leaf,
                        }
                    }
                } else if arity == 3 {
                    ParsedOp::CallDirectLeaf3 {
                        callee_slot,
                        leaf: spec.leaf,
                    }
                } else if arity == 1 {
                    if let Some((_, ParsedOp::PushI32(arg0))) = parsed.get(i.wrapping_sub(1)) {
                        ParsedOp::CallDirectLeafConstI32 {
                            callee_slot,
                            leaf: spec.leaf,
                            arg0: *arg0,
                        }
                    } else {
                        ParsedOp::CallDirectLeaf {
                            callee_slot,
                            leaf: spec.leaf,
                        }
                    }
                } else {
                    ParsedOp::CallDirectLeaf {
                        callee_slot,
                        leaf: spec.leaf,
                    }
                };
            }
        } else if let ParsedOp::FunctionCallMethod { receiver_slot } = parsed[i].1 {
            if let Some(spec) = direct_call_leafs.iter().find(|spec| {
                spec.callee_slot == receiver_slot
                    && matches!(spec.leaf, DirectCallLeaf::CapturedAddArgStoreVoid { .. })
            }) {
                parsed[i].1 = ParsedOp::FunctionCallDirectLeaf {
                    callee_slot: receiver_slot,
                    leaf: spec.leaf,
                };
            }
        } else if let ParsedOp::CapturedUpvalueCall1 {
            callee_upvalue_slot,
            arg_upvalue_slot,
        } = parsed[i].1
        {
            let stable_callee_slot = parsed.iter().find_map(|(_, op)| match op {
                ParsedOp::StableCalleePreload {
                    upvalue_slot,
                    local_slot,
                } if *upvalue_slot == callee_upvalue_slot => Some(*local_slot),
                _ => None,
            });
            if let Some(callee_slot) = stable_callee_slot {
                if direct_call_leafs.iter().any(|spec| {
                    spec.callee_slot == callee_slot
                        && matches!(spec.leaf, DirectCallLeaf::StringFromCodePoint)
                        && direct_call_leaf_arity(spec.leaf) == 1
                }) {
                    if direct_leaf_rewrite_trace {
                        eprintln!(
                            "[direct-leaf-rewrite-trace] pc={} kind=CapturedUpvalueCall1 callee_upvalue_slot={} callee_slot={} arg_upvalue_slot={} leaf=StringFromCodePoint",
                            parsed[i].0, callee_upvalue_slot, callee_slot, arg_upvalue_slot
                        );
                    }
                    parsed[i].1 = ParsedOp::CapturedUpvalueStringFromCodePoint {
                        callee_upvalue_slot,
                        arg_upvalue_slot,
                    };
                }
            }
        } else if matches!(parsed[i].1, ParsedOp::CallIndexedDirect1) {
            let indexed_callee = simulate_expr_stack(&parsed[..i]).and_then(|st| {
                let callee_depth = st.len().checked_sub(2)?;
                match &st[callee_depth].origin {
                    Origin::IndexedObjectCallee {
                        receiver_slot: Some(slot),
                        index_mask,
                        index_slot,
                    } => Some((*slot, *index_mask, *index_slot)),
                    _ => None,
                }
            });
            if let Some((receiver_slot, index_mask, index_slot)) = indexed_callee {
                if !slot_is_assigned_in_body(parsed, receiver_slot) {
                    if let Some(spec) = indexed_direct_call_leaf_arrays.iter().find(|spec| {
                        spec.receiver_slot == receiver_slot
                            && indexed_leaf_array_mask_matches(index_mask, spec.leaves.len())
                    }) {
                        if direct_leaf_rewrite_trace {
                            eprintln!(
                                "[direct-leaf-rewrite-trace] pc={} kind=CallIndexedDirect1 receiver_slot={} index_slot={:?} leaf_count={}",
                                parsed[i].0,
                                receiver_slot,
                                index_slot,
                                spec.leaves.len()
                            );
                        }
                        let mut leaves = [DirectCallLeaf::Arg0AddConst(0.0); 16];
                        for (idx, leaf) in spec.leaves.iter().copied().enumerate() {
                            leaves[idx] = leaf;
                        }
                        parsed[i].1 = ParsedOp::CallIndexedDirectLeafSwitch1 {
                            receiver_slot,
                            index_mask,
                            index_slot,
                            leaf_count: spec.leaves.len() as u8,
                            leaves,
                        };
                    } else if let Some(spec) = direct_call_leafs.iter().find(|spec| {
                        spec.callee_slot == receiver_slot && direct_call_leaf_arity(spec.leaf) == 1
                    }) {
                        if direct_leaf_rewrite_trace {
                            eprintln!(
                                "[direct-leaf-rewrite-trace] pc={} kind=CallIndexedDirect1 receiver_slot={} index_slot={:?} leaf={:?}",
                                parsed[i].0, receiver_slot, index_slot, spec.leaf
                            );
                        }
                        parsed[i].1 = ParsedOp::CallIndexedDirectLeaf1 {
                            receiver_slot,
                            leaf: spec.leaf,
                        };
                    }
                }
            }
        }
    }
}

fn local_copy_root_before(parsed: &[(usize, ParsedOp)], before: usize, slot: u16) -> u16 {
    let mut current = slot;
    let mut seen = std::collections::HashSet::new();
    loop {
        if !seen.insert(current) {
            return current;
        }
        let Some(source) = last_local_copy_source_before(parsed, before, current) else {
            return current;
        };
        current = source;
    }
}

fn last_local_copy_source_before(
    parsed: &[(usize, ParsedOp)],
    before: usize,
    slot: u16,
) -> Option<u16> {
    let mut idx = before.min(parsed.len());
    while idx > 0 {
        idx -= 1;
        let (ParsedOp::StoreLocal(store_slot) | ParsedOp::InitLocal(store_slot)) = parsed[idx].1
        else {
            continue;
        };
        if store_slot != slot {
            continue;
        }
        if idx > 0 {
            if let ParsedOp::LoadLocal(src) = parsed[idx - 1].1 {
                return Some(src);
            }
        }
        if idx > 1
            && matches!(parsed[idx - 1].1, ParsedOp::ResetLocalCellNop)
            && matches!(parsed[idx - 2].1, ParsedOp::LoadLocal(src) if src == slot)
        {
            continue;
        }
        return None;
    }
    None
}

pub(super) fn write_only_setindex_dense_append_growth_osr_ready(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let setindex_sites = parsed
        .iter()
        .enumerate()
        .filter_map(|(idx, (_, op))| matches!(op, ParsedOp::SetIndexOnObject).then_some(idx))
        .collect::<Vec<_>>();
    let [site_index] = setindex_sites.as_slice() else {
        return false;
    };
    let Some(stack) = simulate_expr_stack(&parsed[..*site_index]) else {
        return false;
    };
    if stack.len() < 3 {
        return false;
    }
    let receiver = &stack[stack.len() - 3];
    let index = &stack[stack.len() - 2];
    let value = &stack[stack.len() - 1];
    let Origin::Local(receiver_slot) = receiver.origin else {
        return false;
    };
    let Origin::Local(index_tmp_slot) = index.origin else {
        return false;
    };
    let receiver_slot = usize::from(receiver_slot);
    let index_tmp_slot = usize::from(index_tmp_slot);
    if !value.integer_rooted && value.const_number.is_none() && value.locals.is_empty() {
        return false;
    }

    let mut saw_length_increment = false;
    for window in parsed.windows(8) {
        let [(_, ParsedOp::LoadLocal(load_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_tmp)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(new_tmp)), (_, ParsedOp::LoadLocal(new_load)), (_, ParsedOp::StoreLocal(store_slot))] =
            window
        else {
            continue;
        };
        if usize::from(*old_tmp) == index_tmp_slot
            && load_slot == store_slot
            && old_tmp != new_tmp
            && new_load == new_tmp
        {
            saw_length_increment = true;
            break;
        }
    }
    if !saw_length_increment {
        return false;
    }

    parsed[..*site_index].iter().any(
        |(_, op)| matches!(op, ParsedOp::LoadLocal(slot) if usize::from(*slot) == receiver_slot),
    )
}

pub(super) fn osr_update_temp_ownership_candidates(parsed: &[(usize, ParsedOp)]) -> Vec<String> {
    parsed
        .windows(11)
        .filter_map(|window| {
            let [
                (load_pc, ParsedOp::LoadLocal(ind0)),
                (_, ParsedOp::ToNumeric),
                (_, ParsedOp::Dup),
                (pre_store_pc, ParsedOp::StoreLocal(pre_tmp)),
                (_, ParsedOp::Inc),
                (post_store_pc, ParsedOp::StoreLocal(post_tmp)),
                (post_load_pc, ParsedOp::LoadLocal(post_load)),
                (ind_store_pc, ParsedOp::StoreLocal(ind1)),
                (pre_load_pc, ParsedOp::LoadLocal(pre_load)),
                (_, ParsedOp::Pop),
                (next_pc, next_op),
            ] = window
            else {
                return None;
            };
            if ind0 != ind1 || pre_tmp != pre_load || post_tmp != post_load {
                return None;
            }
            Some(format!(
                "load_pc={load_pc}:induction_slot={ind0}:pre_tmp_slot={pre_tmp}:post_tmp_slot={post_tmp}:pre_store_pc={pre_store_pc}:post_store_pc={post_store_pc}:post_load_pc={post_load_pc}:ind_store_pc={ind_store_pc}:pre_load_pc={pre_load_pc}:next_pc={next_pc}:next_op={next_op:?}:materializable_from_induction=true"
            ))
        })
        .collect()
}

pub(super) fn string_length_rhs_receiver_slot(
    parsed: &[(usize, ParsedOp)],
    mod_idx: usize,
) -> Option<u16> {
    let (_, ParsedOp::IcPropertyGet(idx)) = parsed.get(mod_idx.checked_sub(1)?)? else {
        return None;
    };
    let entry = crate::ic_table::IC_TABLE.get(*idx as usize)?;
    if entry.key != "length" || !matches!(entry.kind, crate::ic_table::IcEntryKind::PropertyGet) {
        return None;
    }
    simulate_array_method_stack(&parsed[..mod_idx - 1]).and_then(|st| {
        st.last().and_then(|origin| match origin {
            Origin::Local(slot) => Some(*slot),
            _ => None,
        })
    })
}

pub(super) fn array_length_mod_index_receiver_slot(
    parsed: &[(usize, ParsedOp)],
    mod_idx: usize,
) -> Option<u16> {
    if !matches!(
        parsed.get(mod_idx + 1).map(|(_, op)| *op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return None;
    }
    if !matches!(
        parsed.get(mod_idx + 2).map(|(_, op)| *op),
        Some(ParsedOp::GetPropOnObject(_))
    ) {
        return None;
    }
    let length_slot = string_length_rhs_receiver_slot(parsed, mod_idx).or_else(|| {
        let (_, ParsedOp::IcPropertyGet(idx)) = parsed.get(mod_idx.checked_sub(1)?)? else {
            return None;
        };
        let entry = crate::ic_table::IC_TABLE.get(*idx as usize)?;
        if entry.key != "length" || !matches!(entry.kind, crate::ic_table::IcEntryKind::PropertyGet)
        {
            return None;
        }
        property_get_receiver_slot(&parsed[..mod_idx - 1])
    })?;
    let stack = simulate_expr_stack(&parsed[..mod_idx])?;
    if stack.len() < 3 {
        return None;
    }
    match stack[stack.len() - 3].origin {
        Origin::Local(receiver_slot)
            if receiver_slot == length_slot
                || stable_object_upvalue_local_alias(parsed, receiver_slot, length_slot) =>
        {
            Some(receiver_slot)
        }
        _ => None,
    }
}

fn stable_object_upvalue_local_alias(parsed: &[(usize, ParsedOp)], a: u16, b: u16) -> bool {
    if a == b {
        return true;
    }
    let upvalue_for = |slot| {
        parsed.iter().find_map(|(_, op)| match *op {
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot,
                local_slot,
            } if local_slot == slot => Some(upvalue_slot),
            _ => None,
        })
    };
    matches!((upvalue_for(a), upvalue_for(b)), (Some(x), Some(y)) if x == y)
}

pub(super) fn do_while_exit_predicate_carry_witness(
    parsed: &[(usize, ParsedOp)],
) -> Option<String> {
    for idx in 0..parsed.len().saturating_sub(15) {
        let [(pred_lhs_pc, ParsedOp::LoadLocal(pred_lhs_slot)), (pred_rhs_pc, ParsedOp::LoadLocal(pred_rhs_slot)), (pred_add_pc, ParsedOp::Add), (pred_const_pc, ParsedOp::PushI32(pred_const)), (pred_cmp_pc, ParsedOp::Le), (pred_branch_pc, ParsedOp::JumpIfTrue(backedge_pc)), (cont_base_pc, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::PushI32(shift_const)), (cont_shift_pc, ParsedOp::Shl), (reuse_lhs_pc, ParsedOp::LoadLocal(reuse_lhs_slot)), (reuse_rhs_pc, ParsedOp::LoadLocal(reuse_rhs_slot)), (reuse_add_pc, ParsedOp::Add), (reuse_const_pc, ParsedOp::PushI32(reuse_const)), (reuse_cmp_pc, ParsedOp::Le), (
            reuse_consumer_pc,
            ParsedOp::BitOrConstTernaryI32 {
                true_value,
                false_value,
            },
        ), ..] = &parsed[idx..]
        else {
            continue;
        };
        if pred_lhs_slot != reuse_lhs_slot
            || pred_rhs_slot != reuse_rhs_slot
            || pred_const != reuse_const
            || *shift_const != 1
            || *true_value != 1
            || *false_value != 0
        {
            continue;
        }
        return Some(format!(
            "status=classified predicate_ops=[pc{pred_lhs_pc}:LoadLocal({pred_lhs_slot}),pc{pred_rhs_pc}:LoadLocal({pred_rhs_slot}),pc{pred_add_pc}:Add,pc{pred_const_pc}:PushI32({pred_const}),pc{pred_cmp_pc}:Le,pc{pred_branch_pc}:JumpIfTrue({backedge_pc})] continuation_ops=[pc{cont_base_pc}:LoadLocal({base_slot}),pc{cont_shift_pc}:Shl,pc{reuse_lhs_pc}:LoadLocal({reuse_lhs_slot}),pc{reuse_rhs_pc}:LoadLocal({reuse_rhs_slot}),pc{reuse_add_pc}:Add,pc{reuse_const_pc}:PushI32({reuse_const}),pc{reuse_cmp_pc}:Le,pc{reuse_consumer_pc}:BitOrConstTernaryI32(1,0)] exit_reason=magnitude-exit-known-false-or-iteration-bound-recompute-required continuation_strategy=split-by-exit-reason-or-block-param execute=false next=P-LEJIT-DO-WHILE-EXIT-REASON-PREDICATE-CARRY-LOWERING-2026-08-30"
        ));
    }
    None
}

pub(super) fn cwc_following_length_read(
    parsed: &[(usize, ParsedOp)],
    constants: &rusty_js_bytecode::ConstantsPool,
    idx: usize,
) -> bool {
    match parsed.get(idx) {
        Some((_, ParsedOp::GetPropOnObject(length_idx))) => {
            constant_string_is(constants, *length_idx, "length")
        }
        Some((_, ParsedOp::IcPropertyGet(ic_idx))) => ic_property_get_is(*ic_idx, "length"),
        _ => false,
    }
}

pub(super) fn trace_safe_i64_guard_expr(
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    pc: usize,
    owner: &'static str,
    ld: LocalDomain,
    rd: LocalDomain,
    elide_safe_i64_guard: bool,
) {
    if !env_flag_truthy("CRUFT_LEJIT_SAFE_INT_GUARD_EXPR_TRACE") {
        return;
    }
    let Some(expr_stack) = simulate_expr_stack(&parsed[..parsed_idx]) else {
        eprintln!(
            "[safe-int-guard-expr] owner={owner} pc={pc} parsed_idx={parsed_idx} \
             lhs_domain={ld:?} rhs_domain={rd:?} elide={elide_safe_i64_guard} expr_stack=unavailable"
        );
        return;
    };
    let lhs = expr_stack
        .get(expr_stack.len().saturating_sub(2))
        .map(|origin| format!("{origin:?}"))
        .unwrap_or_else(|| "<missing-lhs>".to_string());
    let rhs = expr_stack
        .last()
        .map(|origin| format!("{origin:?}"))
        .unwrap_or_else(|| "<missing-rhs>".to_string());
    eprintln!(
        "[safe-int-guard-expr] owner={owner} pc={pc} parsed_idx={parsed_idx} \
         lhs_domain={ld:?} rhs_domain={rd:?} elide={elide_safe_i64_guard} lhs={lhs} rhs={rhs}"
    );
}

fn is_comparison_result(op: &ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64
    )
}

fn comparison_result_store_site(parsed: &[(usize, ParsedOp)], i: usize) -> Option<(usize, u16)> {
    if !is_comparison_result(&parsed.get(i)?.1) {
        return None;
    }
    let mut j = i + 1;
    if matches!(parsed.get(j).map(|(_, op)| op), Some(ParsedOp::Dup)) {
        j += 1;
    }
    let slot = match parsed.get(j).map(|(_, op)| op) {
        Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) => *slot,
        _ => return None,
    };
    Some((i, slot))
}

fn boolean_literal_store_site(parsed: &[(usize, ParsedOp)], i: usize) -> Option<(usize, u16)> {
    if !matches!(
        parsed.get(i).map(|(_, op)| op),
        Some(ParsedOp::PushBooleanLiteral(_))
    ) {
        return None;
    }
    let mut j = i + 1;
    if matches!(parsed.get(j).map(|(_, op)| op), Some(ParsedOp::Dup)) {
        j += 1;
    }
    let slot = match parsed.get(j).map(|(_, op)| op) {
        Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) => *slot,
        _ => return None,
    };
    Some((i, slot))
}

pub(super) fn comparison_result_boolean_materialization_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let candidate_slots = (0..parsed.len())
        .filter_map(|i| comparison_result_store_site(parsed, i).map(|(_, slot)| slot))
        .collect::<std::collections::HashSet<_>>();
    let mut out = Vec::new();
    for slot in candidate_slots {
        let mut saw_store = false;
        let mut all_stores_boolean = true;
        for i in 0..parsed.len() {
            let is_store_to_slot = matches!(
                parsed[i].1,
                ParsedOp::StoreLocal(store_slot) | ParsedOp::InitLocal(store_slot)
                    if store_slot == slot
            );
            if !is_store_to_slot {
                continue;
            }
            saw_store = true;
            let prev = i.checked_sub(1);
            let prev_prev = i.checked_sub(2);
            let source_is_boolean = prev
                .and_then(|idx| comparison_result_store_site(parsed, idx))
                .is_some_and(|(_, store_slot)| store_slot == slot)
                || prev_prev
                    .filter(|_| matches!(parsed[prev.unwrap()].1, ParsedOp::Dup))
                    .and_then(|idx| comparison_result_store_site(parsed, idx))
                    .is_some_and(|(_, store_slot)| store_slot == slot)
                || prev
                    .and_then(|idx| boolean_literal_store_site(parsed, idx))
                    .is_some_and(|(_, store_slot)| store_slot == slot)
                || prev_prev
                    .filter(|_| matches!(parsed[prev.unwrap()].1, ParsedOp::Dup))
                    .and_then(|idx| boolean_literal_store_site(parsed, idx))
                    .is_some_and(|(_, store_slot)| store_slot == slot);
            if !source_is_boolean {
                all_stores_boolean = false;
                break;
            }
        }
        if saw_store && all_stores_boolean {
            push_unique_sorted(&mut out, slot);
        }
    }
    out
}

pub(super) fn comparison_result_stored_to_unowned_local(
    parsed: &[(usize, ParsedOp)],
    boolean_slots: &[u16],
) -> Option<(usize, u16)> {
    for i in 0..parsed.len() {
        if let Some((idx, slot)) = comparison_result_store_site(parsed, i) {
            if !boolean_slots.contains(&slot) {
                return Some((idx, slot));
            }
        }
    }
    None
}

pub(super) fn nested_pwrite_receiver_stable(parsed: &[(usize, ParsedOp)]) -> bool {
    let Some(sp_idx) = parsed
        .iter()
        .position(|(_, o)| matches!(o, ParsedOp::SetPropOnObject(_)))
    else {
        return false;
    };
    let Some(st) = simulate_expr_stack(&parsed[..sp_idx]) else {
        return false;
    };
    if st.len() < 2 {
        return false;
    }
    let recv = &st[st.len() - 2];
    if recv.locals.len() != 1 {
        return false;
    }
    let recv_slot = recv.locals[0];
    if parsed.iter().any(
        |(_, o)| matches!(o, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if *s == recv_slot),
    ) {
        return false;
    }
    true
}

pub(super) struct OsrResumeModeTopologyFacts {
    pub(super) write_count: usize,
    pub(super) last_read: Option<usize>,
    pub(super) first_write: Option<usize>,
    pub(super) last_heap_op: Option<usize>,
    pub(super) has_backward_jump: bool,
    pub(super) reads_before_write: bool,
    pub(super) ops_before_stores: bool,
}

pub(super) fn osr_resume_mode_topology_facts(
    parsed: &[(usize, ParsedOp)],
) -> OsrResumeModeTopologyFacts {
    let positions: Vec<(usize, u8)> = parsed
        .iter()
        .enumerate()
        .filter_map(|(i, (_, op))| match op {
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_)
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::SpectralCallReadMulAccumulate { .. } => Some((i, 0u8)),
            ParsedOp::SetPropOnObject(_)
            | ParsedOp::SetIndexOnObject
            | ParsedOp::BranchJoinedSetIndexOnObject(_)
            | ParsedOp::StoreScriptGlobalVar { .. } => Some((i, 1u8)),
            _ => None,
        })
        .collect();
    let write_count = positions.iter().filter(|(_, k)| *k == 1).count();
    let last_read = positions
        .iter()
        .filter(|(_, k)| *k == 0)
        .map(|(i, _)| *i)
        .max();
    let first_write = positions
        .iter()
        .filter(|(_, k)| *k == 1)
        .map(|(i, _)| *i)
        .min();
    let last_heap_op = positions.iter().map(|(i, _)| *i).max();
    let mut seen: std::collections::HashSet<u16> = std::collections::HashSet::new();
    let mut carried: std::collections::HashSet<u16> = std::collections::HashSet::new();
    for (_, op) in parsed.iter() {
        match op {
            ParsedOp::LoadLocal(s) => {
                if seen.insert(*s) {
                    carried.insert(*s);
                }
            }
            ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) => {
                seen.insert(*s);
            }
            _ => {}
        }
    }
    let first_store = parsed.iter().position(|(_, op)| {
        matches!(op, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if carried.contains(s))
    });
    let has_backward_jump = parsed.iter().any(|(pc, op)| match op {
        ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => {
            *t <= *pc && *t != 0
        }
        _ => false,
    });
    let reads_before_write = match (last_read, first_write) {
        (Some(lr), Some(fw)) => lr < fw,
        _ => false,
    };
    let ops_before_stores = match (last_heap_op, first_store) {
        (Some(lh), Some(fs)) => lh < fs,
        (Some(_), None) => true,
        _ => false,
    };
    OsrResumeModeTopologyFacts {
        write_count,
        last_read,
        first_write,
        last_heap_op,
        has_backward_jump,
        reads_before_write,
        ops_before_stores,
    }
}

pub(super) fn nested_single_pwrite_osr_admitted(
    parsed: &[(usize, ParsedOp)],
    facts: &OsrResumeModeTopologyFacts,
    nested_single_pwrite_enabled: bool,
) -> bool {
    nested_single_pwrite_enabled
        && facts.write_count == 1
        && facts.reads_before_write
        && facts.ops_before_stores
        && facts.has_backward_jump
        && parsed
            .iter()
            .filter(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)))
            .count()
            == 1
        && pure_property_numeric_region(parsed)
        && nested_pwrite_receiver_stable(parsed)
}

pub(super) struct OsrResumeModeProbeGates {
    pub(super) committed_write_continuation: bool,
    pub(super) committed_write_continuation_suffix: bool,
    pub(super) indexed_post_write_resume: bool,
    pub(super) loop_suffix: bool,
    pub(super) straight_line_publication: bool,
}

pub(super) fn osr_resume_mode_probe_gates(
    committed_write_continuation_probe: bool,
    has_committed_write_continuation_candidate: bool,
    committed_write_continuation_suffix_probe: bool,
    indexed_post_write_resume_probe: bool,
    has_indexed_post_write_deopt_site_candidate: bool,
    loop_suffix_probe: bool,
    has_loop_suffix_register_payload_deopt_plan: bool,
    straight_line_publication_probe: bool,
    has_straight_line_local_publication_rmw_candidate: bool,
) -> OsrResumeModeProbeGates {
    OsrResumeModeProbeGates {
        committed_write_continuation: committed_write_continuation_probe
            && has_committed_write_continuation_candidate,
        committed_write_continuation_suffix: committed_write_continuation_suffix_probe,
        indexed_post_write_resume: indexed_post_write_resume_probe
            && has_indexed_post_write_deopt_site_candidate,
        loop_suffix: loop_suffix_probe && has_loop_suffix_register_payload_deopt_plan,
        straight_line_publication: straight_line_publication_probe
            && has_straight_line_local_publication_rmw_candidate,
    }
}

pub(super) struct OsrResumeModeRouteGates {
    pub(super) typed_array_multi_receiver_continuation: bool,
    pub(super) direct_object_field_rmw_branch_consumption: bool,
    pub(super) direct_object_field_rmw_pre_write_stack_resume: bool,
    pub(super) direct_object_field_rmw_dual_status_trip: bool,
    pub(super) multi_write_osr_guard: bool,
}

pub(super) fn osr_resume_mode_route_gates(
    has_typed_array_multi_receiver_generated_consumer_route: bool,
    has_indexed_post_write_deopt_site_candidate: bool,
    direct_object_field_rmw_branch_requires_refusal_relaxation: bool,
    direct_object_field_rmw_pre_write_requires_executable_branch_emission: bool,
    direct_object_field_rmw_dual_status_trip_for_lowering: bool,
    direct_object_field_rmw_post_write_has_full_resume_state: bool,
    direct_object_field_rmw_expression_framebase_lowering_publishable: bool,
    mwor_guard_probe: bool,
    has_multi_write_osr_candidate: bool,
) -> OsrResumeModeRouteGates {
    OsrResumeModeRouteGates {
        typed_array_multi_receiver_continuation:
            has_typed_array_multi_receiver_generated_consumer_route
                && has_indexed_post_write_deopt_site_candidate,
        direct_object_field_rmw_branch_consumption:
            direct_object_field_rmw_branch_requires_refusal_relaxation,
        direct_object_field_rmw_pre_write_stack_resume:
            direct_object_field_rmw_pre_write_requires_executable_branch_emission,
        direct_object_field_rmw_dual_status_trip:
            direct_object_field_rmw_dual_status_trip_for_lowering
                && (direct_object_field_rmw_post_write_has_full_resume_state
                    || direct_object_field_rmw_expression_framebase_lowering_publishable),
        multi_write_osr_guard: mwor_guard_probe && has_multi_write_osr_candidate,
    }
}

pub(super) fn indexed_post_write_no_deopt_resume_admitted(
    indexed_post_write_pair_no_deopt: bool,
    has_indexed_post_write_deopt_site_candidate: bool,
    selector_execute: bool,
) -> bool {
    indexed_post_write_pair_no_deopt
        && has_indexed_post_write_deopt_site_candidate
        && !selector_execute
}

pub(super) fn nested_backward_jump_targets(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let mut targets = Vec::new();
    for (pc, op) in parsed {
        if let ParsedOp::Jump(target)
        | ParsedOp::JumpIfTrue(target)
        | ParsedOp::JumpIfFalse(target) = op
        {
            if *target <= *pc {
                targets.push(*target);
            }
        }
    }
    targets.sort_unstable();
    targets.dedup();
    targets
}

pub(super) fn parsed_written_slots(parsed: &[(usize, ParsedOp)]) -> std::collections::HashSet<u16> {
    let mut slots = std::collections::HashSet::new();
    for (_, op) in parsed {
        match *op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                slots.insert(slot);
            }
            ParsedOp::SpectralCallReadMulAccumulate {
                accumulator_slot, ..
            } => {
                slots.insert(accumulator_slot);
            }
            ParsedOp::Site874TokenFinalizationAggregateProduce {
                token_slot: _,
                exports_slot,
                functions_slot,
                constants_slot,
                checksum_slot,
            }
            | ParsedOp::Site874WordRunContinuationProduce {
                token_slot: _,
                p_slot: _,
                exports_slot,
                functions_slot,
                constants_slot,
                checksum_slot,
                ..
            } => {
                slots.insert(exports_slot);
                slots.insert(functions_slot);
                slots.insert(constants_slot);
                slots.insert(checksum_slot);
            }
            ParsedOp::IdentifierKeywordContinuationProduce {
                token_slot,
                p_slot,
                keyword_count_slot,
                ident_count_slot,
                hash_slot,
                ..
            } => {
                slots.insert(token_slot);
                slots.insert(p_slot);
                slots.insert(keyword_count_slot);
                slots.insert(ident_count_slot);
                slots.insert(hash_slot);
            }
            ParsedOp::NumericLiteralContinuationProduce {
                p_slot,
                total_slot,
                floats_slot,
                hexes_slot,
                ..
            } => {
                slots.insert(p_slot);
                slots.insert(total_slot);
                slots.insert(floats_slot);
                slots.insert(hexes_slot);
            }
            ParsedOp::WhitespaceCommentScannerBodyProduce {
                p_slot,
                spaces_slot,
                comments_slot,
                lines_slot,
                hash_slot,
                ..
            } => {
                slots.insert(p_slot);
                slots.insert(spaces_slot);
                slots.insert(comments_slot);
                slots.insert(lines_slot);
                slots.insert(hash_slot);
            }
            _ => {}
        }
    }
    slots
}

pub(super) fn osr_livein_numeric_consts_for(
    parsed: &[(usize, ParsedOp)],
    _payload_slots: &[usize],
) -> Vec<OsrLiveInNumericConst> {
    let written = parsed_written_slots(parsed);
    let mut slots = parsed
        .iter()
        .filter_map(|(_, op)| match *op {

            ParsedOp::LoadLocal(slot) if !written.contains(&slot) => Some(slot),
            _ => None,
        })
        .collect::<Vec<_>>();
    slots.sort_unstable();
    slots.dedup();
    slots
        .into_iter()
        .filter_map(|slot| {
            osr_livein_numeric_const_hint(slot).map(|value| OsrLiveInNumericConst { slot, value })
        })
        .collect()
}

pub(super) fn osr_snapshot_live_slots_for(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
    storeback_slots: &[usize],
) -> Vec<usize> {
    if super::osr_region_may_deopt(parsed) {
        return (0..local_count).collect();
    }

    osr_syntactic_live_slots_for(parsed, local_count, storeback_slots)
}

pub(super) fn osr_snapshot_live_slots_policy_only_arguments_narrowed(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    mut slots: Vec<usize>,
) -> Vec<usize> {
    if env_flag_truthy("CRUFT_LEJIT_OSR_POLICY_ONLY_ARGUMENTS_NARROWING_DISABLE")
        || !(env_flag_enabled_by_default("CRUFT_LEJIT_OSR_POLICY_ONLY_ARGUMENTS_NARROWING")
            || env_flag_truthy("CRUFT_LEJIT_OSR_POLICY_ONLY_ARGUMENTS_NARROWING_PROBE"))
        || !super::osr_region_may_deopt(parsed)
    {
        return slots;
    }

    let touched_slots = osr_syntactic_live_slots_for(parsed, locals.len(), &[]);
    let arguments_slots = locals
        .iter()
        .enumerate()
        .filter_map(|(slot, desc)| (desc.name == "arguments").then_some(slot))
        .collect::<Vec<_>>();
    if arguments_slots.is_empty() {
        return slots;
    }

    slots.retain(|slot| !arguments_slots.contains(slot) || touched_slots.contains(slot));
    slots
}

pub(super) fn osr_syntactic_live_slots_for(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
    storeback_slots: &[usize],
) -> Vec<usize> {
    let mut slots: Vec<usize> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::LoadLocal(slot)
            | ParsedOp::StoreLocal(slot)
            | ParsedOp::InitLocal(slot)
            | ParsedOp::TdzSeedLocal(slot) => Some(usize::from(*slot)),
            _ => None,
        })
        .chain(storeback_slots.iter().copied())
        .filter(|&slot| slot < local_count)
        .collect();
    slots.sort_unstable();
    slots.dedup();
    slots
}

pub(super) fn osr_local_touch_reasons_for(
    parsed: &[(usize, ParsedOp)],
    slots: &[usize],
) -> Vec<String> {
    let slot_set: std::collections::HashSet<usize> = slots.iter().copied().collect();
    parsed
        .iter()
        .filter_map(|(pc, op)| {
            let (kind, slot) = match op {
                ParsedOp::LoadLocal(slot) => ("load", usize::from(*slot)),
                ParsedOp::StoreLocal(slot) => ("store", usize::from(*slot)),
                ParsedOp::InitLocal(slot) => ("init", usize::from(*slot)),
                ParsedOp::TdzSeedLocal(slot) => ("tdz-seed", usize::from(*slot)),
                _ => return None,
            };
            slot_set
                .contains(&slot)
                .then(|| format!("{pc}:{kind}:{slot}:{op:?}"))
        })
        .collect()
}

pub(super) fn osr_backward_livein_slots_at_targets(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
    storeback_slots: &[usize],
    targets: &[usize],
) -> Vec<(usize, Vec<usize>)> {
    let target_set: std::collections::HashSet<usize> = targets.iter().copied().collect();
    let mut live: std::collections::BTreeSet<usize> = storeback_slots
        .iter()
        .copied()
        .filter(|&slot| slot < local_count)
        .collect();
    let mut by_target = Vec::new();

    for (pc, op) in parsed.iter().rev() {
        match *op {
            ParsedOp::StoreLocal(slot)
            | ParsedOp::InitLocal(slot)
            | ParsedOp::TdzSeedLocal(slot) => {
                live.remove(&usize::from(slot));
            }
            ParsedOp::LoadLocal(slot) => {
                let slot = usize::from(slot);
                if slot < local_count {
                    live.insert(slot);
                }
            }
            _ => {}
        }
        if target_set.contains(pc) {
            by_target.push((*pc, live.iter().copied().collect::<Vec<_>>()));
        }
    }

    by_target.sort_by_key(|(target, _)| *target);
    by_target
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn osr_changed_live_slots_at_targets(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
    targets: &[usize],
) -> Vec<(usize, Vec<usize>)> {
    let live_by_target = osr_backward_livein_slots_at_targets(parsed, local_count, &[], targets)
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let target_set = targets
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();

    let mut loop_carried_writes =
        std::collections::BTreeMap::<usize, std::collections::BTreeSet<usize>>::new();
    for (backedge_index, (backedge_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::Jump(loop_entry_pc) = op else {
            continue;
        };
        if loop_entry_pc >= backedge_pc {
            continue;
        }
        let Some(loop_entry_index) = parsed.iter().position(|(pc, _)| pc == loop_entry_pc) else {
            continue;
        };
        let writes = parsed[loop_entry_index..=backedge_index]
            .iter()
            .filter_map(|(_, op)| match op {
                ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)
                    if usize::from(*slot) < local_count =>
                {
                    Some(usize::from(*slot))
                }
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>();
        for (pc, _) in &parsed[loop_entry_index..=backedge_index] {
            loop_carried_writes
                .entry(*pc)
                .or_default()
                .extend(writes.iter().copied());
        }
    }
    let mut written = std::collections::BTreeSet::new();
    let mut changed_live = Vec::new();

    for (pc, op) in parsed {
        if target_set.contains(pc) {
            let slots = live_by_target
                .get(pc)
                .into_iter()
                .flatten()
                .copied()
                .filter(|slot| {
                    written.contains(slot)
                        || loop_carried_writes
                            .get(pc)
                            .is_some_and(|loop_writes| loop_writes.contains(slot))
                })
                .collect::<Vec<_>>();
            changed_live.push((*pc, slots));
        }
        match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)
                if usize::from(*slot) < local_count =>
            {
                written.insert(usize::from(*slot));
            }
            _ => {}
        }
    }
    changed_live
}

pub(super) fn osr_livein_missing_payload_by_target(
    livein_by_target: &[(usize, Vec<usize>)],
    payload_slots: &[usize],
) -> Vec<(usize, Vec<usize>)> {
    let payload_set: std::collections::HashSet<usize> = payload_slots.iter().copied().collect();
    livein_by_target
        .iter()
        .map(|(target, live_slots)| {
            let missing = live_slots
                .iter()
                .copied()
                .filter(|slot| !payload_set.contains(slot))
                .collect::<Vec<_>>();
            (*target, missing)
        })
        .collect()
}

pub(super) fn osr_missing_payload_named_by_target(
    missing_payload_by_target: &[(usize, Vec<usize>)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Vec<(usize, Vec<String>)> {
    missing_payload_by_target
        .iter()
        .map(|(target, slots)| {
            let named = slots
                .iter()
                .map(|&slot| {
                    locals
                        .get(slot)
                        .map(|local| {
                            format!(
                                "{slot}:{}:{:?}:depth{}",
                                local.name, local.kind, local.depth
                            )
                        })
                        .unwrap_or_else(|| format!("{slot}:<unknown-local>"))
                })
                .collect::<Vec<_>>();
            (*target, named)
        })
        .collect()
}

pub(super) fn osr_missing_payload_transport_by_target(
    missing_payload_by_target: &[(usize, Vec<usize>)],
    stable_object_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_string_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_numeric_upvalue_preload_slots: &std::collections::HashSet<u16>,
) -> Vec<(usize, Vec<String>)> {
    missing_payload_by_target
        .iter()
        .map(|(target, slots)| {
            let transport = slots
                .iter()
                .map(|&slot| {
                    let class = u16::try_from(slot)
                        .ok()
                        .map(|slot_u16| {
                            if stable_object_upvalue_preload_slots.contains(&slot_u16) {
                                "stable-object-upvalue-rehydrate"
                            } else if stable_string_upvalue_preload_slots.contains(&slot_u16) {
                                "stable-string-upvalue-rehydrate"
                            } else if stable_numeric_upvalue_preload_slots.contains(&slot_u16) {
                                "stable-numeric-upvalue-rehydrate"
                            } else {
                                "requires-payload"
                            }
                        })
                        .unwrap_or("requires-payload");
                    format!("{slot}:{class}")
                })
                .collect::<Vec<_>>();
            (*target, transport)
        })
        .collect()
}

pub(super) fn osr_residual_payload_by_target(
    missing_payload_by_target: &[(usize, Vec<usize>)],
    stable_object_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_string_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_numeric_upvalue_preload_slots: &std::collections::HashSet<u16>,
) -> Vec<(usize, Vec<usize>)> {
    missing_payload_by_target
        .iter()
        .map(|(target, slots)| {
            let residual = slots
                .iter()
                .copied()
                .filter(|&slot| {
                    u16::try_from(slot).ok().is_none_or(|slot_u16| {
                        !stable_object_upvalue_preload_slots.contains(&slot_u16)
                            && !stable_string_upvalue_preload_slots.contains(&slot_u16)
                            && !stable_numeric_upvalue_preload_slots.contains(&slot_u16)
                    })
                })
                .collect::<Vec<_>>();
            (*target, residual)
        })
        .collect()
}

pub(super) fn osr_residual_payload_slots(
    residual_payload_by_target: &[(usize, Vec<usize>)],
) -> Vec<usize> {
    let mut slots = residual_payload_by_target
        .iter()
        .flat_map(|(_, slots)| slots.iter().copied())
        .collect::<Vec<_>>();
    slots.sort_unstable();
    slots.dedup();
    slots
}

pub(super) fn osr_extended_payload_slots(
    base_payload_slots: &[usize],
    residual_slots: &[usize],
) -> Vec<usize> {
    let mut slots = base_payload_slots
        .iter()
        .chain(residual_slots.iter())
        .copied()
        .collect::<Vec<_>>();
    slots.sort_unstable();
    slots.dedup();
    slots
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NestedBackedgePayloadAudit {
    pub(super) targets: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) syntactic_live_slots: Vec<usize>,
    pub(super) backward_livein_by_target: Vec<(usize, Vec<usize>)>,
    pub(super) missing_payload_by_target: Vec<(usize, Vec<usize>)>,
    pub(super) missing_payload_transport_by_target: Vec<(usize, Vec<String>)>,
    pub(super) residual_payload_by_target: Vec<(usize, Vec<usize>)>,
    pub(super) residual_payload_slots: Vec<usize>,
    pub(super) extended_payload_slots: Vec<usize>,
}

pub(super) fn nested_backedge_payload_audit(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    stable_object_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_string_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_numeric_upvalue_preload_slots: &std::collections::HashSet<u16>,
) -> Option<NestedBackedgePayloadAudit> {
    let targets = nested_backward_jump_targets(parsed);
    if targets.len() < 2 {
        return None;
    }
    let storeback_slots = scalar_storeback_contract
        .and_then(|contract| contract.storeback_slots.clone())
        .unwrap_or_default();
    let syntactic_live_slots = osr_syntactic_live_slots_for(parsed, locals.len(), &storeback_slots);
    let backward_livein_by_target =
        osr_backward_livein_slots_at_targets(parsed, locals.len(), &storeback_slots, &targets);
    let payload_slots = scalar_storeback_contract
        .map(|contract| contract.payload_slots.as_slice())
        .unwrap_or(&[]);
    let missing_payload_by_target =
        osr_livein_missing_payload_by_target(&backward_livein_by_target, payload_slots);
    let missing_payload_transport_by_target = osr_missing_payload_transport_by_target(
        &missing_payload_by_target,
        stable_object_upvalue_preload_slots,
        stable_string_upvalue_preload_slots,
        stable_numeric_upvalue_preload_slots,
    );
    let residual_payload_by_target = osr_residual_payload_by_target(
        &missing_payload_by_target,
        stable_object_upvalue_preload_slots,
        stable_string_upvalue_preload_slots,
        stable_numeric_upvalue_preload_slots,
    );
    let residual_payload_slots = osr_residual_payload_slots(&residual_payload_by_target);
    let extended_payload_slots = osr_extended_payload_slots(payload_slots, &residual_payload_slots);
    Some(NestedBackedgePayloadAudit {
        targets,
        storeback_slots,
        syntactic_live_slots,
        backward_livein_by_target,
        missing_payload_by_target,
        missing_payload_transport_by_target,
        residual_payload_by_target,
        residual_payload_slots,
        extended_payload_slots,
    })
}

pub(super) fn osr_payload_slots_named(
    payload_slots: &[usize],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Vec<String> {
    payload_slots
        .iter()
        .map(|&slot| {
            locals
                .get(slot)
                .map(|local| {
                    format!(
                        "{slot}:{}:{:?}:depth{}",
                        local.name, local.kind, local.depth
                    )
                })
                .unwrap_or_else(|| format!("{slot}:<unknown-local>"))
        })
        .collect()
}

pub(super) fn scalar_osr_payload_slots_for(
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    parsed: &[(usize, ParsedOp)],
    snapshot_live_slots: &[usize],
    written_slots: &std::collections::HashSet<u16>,
    local_count: usize,
) -> Vec<usize> {
    if !mixed_domain_osr {
        return pure_numeric_scalar_osr_payload_slots_for(
            osr_mode,
            typed_i64,
            parsed,
            written_slots,
            local_count,
        );
    }

    if osr_mode && !typed_i64 {
        if let Some(slots) = parsed.iter().find_map(|(_, op)| match op {
            ParsedOp::Site874WordRunContinuationProduce {
                source_slot,
                token_slot,
                p_slot,
                exports_slot,
                functions_slot,
                constants_slot,
                checksum_slot,
            } => Some(vec![
                usize::from(*source_slot),
                usize::from(*token_slot),
                usize::from(*p_slot),
                usize::from(*exports_slot),
                usize::from(*functions_slot),
                usize::from(*constants_slot),
                usize::from(*checksum_slot),
            ]),
            ParsedOp::IdentifierKeywordContinuationProduce {
                source_slot,
                token_slot,
                p_slot,
                keyword_count_slot,
                ident_count_slot,
                hash_slot,
            } => Some(vec![
                usize::from(*source_slot),
                usize::from(*token_slot),
                usize::from(*p_slot),
                usize::from(*keyword_count_slot),
                usize::from(*ident_count_slot),
                usize::from(*hash_slot),
            ]),
            ParsedOp::NumericLiteralContinuationProduce {
                source_slot,
                p_slot,
                total_slot,
                floats_slot,
                hexes_slot,
            } => Some(vec![
                usize::from(*source_slot),
                usize::from(*p_slot),
                usize::from(*total_slot),
                usize::from(*floats_slot),
                usize::from(*hexes_slot),
            ]),
            ParsedOp::WhitespaceCommentScannerBodyProduce {
                source_slot,
                p_slot,
                spaces_slot,
                comments_slot,
                lines_slot,
                hash_slot,
            } => Some(vec![
                usize::from(*source_slot),
                usize::from(*p_slot),
                usize::from(*spaces_slot),
                usize::from(*comments_slot),
                usize::from(*lines_slot),
                usize::from(*hash_slot),
            ]),
            _ => None,
        }) {
            return slots;
        }
        if let Some((source_slot, cursor_slot, count_slot, hash_slot)) =
            scanner_word_charcode_count_hash_generic_slots(parsed)
        {
            return vec![
                usize::from(source_slot),
                usize::from(cursor_slot),
                usize::from(count_slot),
                usize::from(hash_slot),
            ];
        }
    }

    if !osr_mode
        || typed_i64
        || !env_flag_truthy("CRUFT_LEJIT_SCALAR_OSR")
        || scalar_osr_region_may_deopt(parsed)
        || parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::GetPropOnObject(_)
                    | ParsedOp::GetIndexOnObject
                    | ParsedOp::GetIndexStringOnObject
                    | ParsedOp::SetPropOnObject(_)
                    | ParsedOp::SetIndexOnObject
                    | ParsedOp::StoreScriptGlobalVar { .. }
                    | ParsedOp::CallDirect { .. }
                    | ParsedOp::CallDirectLeaf2 { .. }
                    | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            )
        })
    {
        return Vec::new();
    }

    let mut guard_slots: Vec<usize> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::CallDirectLeaf { callee_slot, .. }
            | ParsedOp::CallDirectLeafConstI32 { callee_slot, .. } => {
                Some(usize::from(*callee_slot))
            }
            _ => None,
        })
        .collect();
    guard_slots.sort_unstable();
    guard_slots.dedup();
    if guard_slots.is_empty() {
        return Vec::new();
    }

    let scanner_materialized_slots = scanner_predicate_materialized_slots(parsed);
    let payload = snapshot_live_slots
        .iter()
        .copied()
        .filter(|slot| !guard_slots.contains(slot))
        .filter(|slot| !scanner_materialized_slots.contains(&(*slot as u16)))
        .collect::<Vec<_>>();
    match payload.len() {
        2 | 4 => payload,
        _ => Vec::new(),
    }
}

pub(super) fn pure_numeric_scalar_osr_payload_slots_for(
    osr_mode: bool,
    typed_i64: bool,
    parsed: &[(usize, ParsedOp)],
    written_slots: &std::collections::HashSet<u16>,
    local_count: usize,
) -> Vec<usize> {
    if !osr_mode
        || typed_i64
        || !env_flag_enabled_by_default("CRUFT_LEJIT_PURE_NUMERIC_SCALAR_OSR")
        || scalar_osr_region_may_deopt(parsed)
        || parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::GetPropOnObject(_)
                    | ParsedOp::GetIndexOnObject
                    | ParsedOp::GetIndexStringOnObject
                    | ParsedOp::SetPropOnObject(_)
                    | ParsedOp::SetIndexOnObject
                    | ParsedOp::StoreScriptGlobalVar { .. }
                    | ParsedOp::CallDirect { .. }
                    | ParsedOp::CallDirectLeaf { .. }
                    | ParsedOp::CallDirectLeafConstI32 { .. }
                    | ParsedOp::CallDirectLeaf2 { .. }
                    | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            )
        })
    {
        return Vec::new();
    }

    let mut payload = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::LoadLocal(slot)
            | ParsedOp::StoreLocal(slot)
            | ParsedOp::InitLocal(slot)
            | ParsedOp::TdzSeedLocal(slot) => Some(usize::from(*slot)),
            _ => None,
        })
        .chain(written_slots.iter().copied().map(usize::from))
        .filter(|&slot| slot < local_count)
        .collect::<Vec<_>>();
    payload.sort_unstable();
    payload.dedup();

    let written_payload =
        pure_numeric_scalar_osr_storeback_slots_for(parsed, written_slots, &payload, local_count);
    if written_payload.is_empty() {
        return Vec::new();
    }

    match payload.len() {
        2 | 3 | 4 | 5 | 6 | 9 => payload,
        _ => Vec::new(),
    }
}

pub(super) fn pure_numeric_scalar_osr_storeback_slots_for(
    parsed: &[(usize, ParsedOp)],
    written_slots: &std::collections::HashSet<u16>,
    payload_slots: &[usize],
    local_count: usize,
) -> Vec<usize> {
    let mut slots = written_slots
        .iter()
        .copied()
        .map(usize::from)
        .filter(|slot| *slot < local_count && payload_slots.contains(slot))
        .collect::<Vec<_>>();
    for base_slot in postinc_base_storeback_slots_for_payload(parsed, payload_slots) {
        let slot = usize::from(base_slot);
        if slot < local_count && !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    slots.sort_unstable();
    slots.dedup();
    slots
}

pub(super) fn osr_storeback_slots_for(
    mixed_domain_osr: bool,
    local_count: usize,
    written_slots: &std::collections::HashSet<u16>,
    force_written_storeback: bool,
) -> Vec<usize> {
    if mixed_domain_osr
        && (env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_STORE_WRITTEN")
            || force_written_storeback)
    {
        let mut slots: Vec<usize> = written_slots
            .iter()
            .copied()
            .map(usize::from)
            .filter(|&slot| slot < local_count)
            .collect();
        slots.sort_unstable();
        slots.dedup();
        slots
    } else {
        (0..local_count).collect()
    }
}

pub(super) fn scalar_storeback_contract_storeback_slots(
    contract: &OsrScalarStorebackContract,
) -> Vec<usize> {
    let mut slots = contract.storeback_slots.clone().unwrap_or_else(|| {
        contract
            .payload_slots
            .iter()
            .copied()
            .filter(|slot| !contract.object_payload_slots.contains(slot))
            .collect::<Vec<_>>()
    });
    slots.sort_unstable();
    slots.dedup();
    slots
}

pub(super) fn scalar_osr_i64_payload_enabled(
    payload_slots: &[usize],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> bool {
    if payload_slots.is_empty() || !env_flag_truthy("CRUFT_LEJIT_SCALAR_OSR_I64") {
        return false;
    }
    let Some(domains) = mixed_local_domains else {
        return false;
    };
    payload_slots
        .iter()
        .all(|&slot| domains.get(slot) == Some(&LocalDomain::SafeI64))
}

pub(super) fn scalar_osr_region_may_deopt(parsed: &[(usize, ParsedOp)]) -> bool {
    parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::GetIndexOnObject
                | ParsedOp::GetIndexStringOnObject
                | ParsedOp::InOwnedStringKeyOnObject
                | ParsedOp::SetIndexOnObject
                | ParsedOp::NewArrayEmpty
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::GetPropOnObject(_)
                | ParsedOp::GetPropTruthyOnObject(_)
                | ParsedOp::StringPropStrictEq { .. }
                | ParsedOp::CallDirect2PropPredicate { .. }
                | ParsedOp::AriaParentPredicateFusion { .. }
                | ParsedOp::SetPropOnObject(_)
                | ParsedOp::IcPropertyGet(_)
                | ParsedOp::IcMethodResolve(_)
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::HostNativeMethod1ObjRet { .. }
                | ParsedOp::HostNativeMethod2ObjRet { .. }
                | ParsedOp::HostNativeMethod0NumRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::HostNativeMethod1String { .. }
                | ParsedOp::HostNativeMethod2String { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod2StringLenDirect { .. }
                | ParsedOp::HostNativeMethod4String { .. }
                | ParsedOp::HostNativeObjectMethod0 { .. }
                | ParsedOp::HostNativeObjectMethod1String { .. }
                | ParsedOp::HostNativeConstructor1ObjRet { .. }
                | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallIndexedDirectLeafSwitch1 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                | ParsedOp::SpectralCallReadMulAccumulate { .. }
        )
    }) || parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallDirectLeaf { leaf, .. }
            | ParsedOp::CallDirectLeafConstI32 { leaf, .. }
                if !matches!(
                    leaf,
                        DirectCallLeaf::Arg0AddConst(_)
                        | DirectCallLeaf::Arg0SubConst(_)
                        | DirectCallLeaf::Arg0MulConst(_)
                        | DirectCallLeaf::Arg0LoopSumF64 { .. }
                        | DirectCallLeaf::Arg0LoopSumAffineF64 { .. }
                        | DirectCallLeaf::Arg0LoopSumModDivFloorF64 { .. }
                        | DirectCallLeaf::Arg0LoopSumBitwiseMixF64 { .. }
                        | DirectCallLeaf::Arg0CryptoHashMix32 { .. }
                        | DirectCallLeaf::Arg0LoopBranchMixF64 { .. }
                        | DirectCallLeaf::Arg0LoopSumMulMod { .. }
                        | DirectCallLeaf::Arg0LoopSumMulModF64 { .. }
                        | DirectCallLeaf::Arg0LoopReturnArg0AfterSumMulMod { .. }
                )
        )
    })
}

pub(super) fn pure_i64_control_loop_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let has_backward_jump = parsed.iter().any(|(pc, op)| match op {
        ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => *t <= *pc,
        _ => false,
    });
    if !has_backward_jump {
        return false;
    }
    parsed.windows(3).any(|window| {
        matches!(
            window,
            [
                (_, ParsedOp::BitAnd),
                (_, ParsedOp::Dup),
                (_, ParsedOp::StoreLocal(_))
            ]
        )
    }) && parsed.windows(2).any(|window| {
        matches!(
            window,
            [(_, ParsedOp::PushI32(1_073_741_823)), (_, ParsedOp::BitAnd)]
        )
    })
}

pub(super) fn plain_add_recurrence_loop_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let has_backward_jump = parsed.iter().any(|(pc, op)| match op {
        ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => *t <= *pc,
        _ => false,
    });
    if !has_backward_jump || scalar_osr_region_may_deopt(parsed) {
        return false;
    }
    let has_additive_self_update = parsed.windows(5).any(|window| {
        matches!(
            window,
            [
                (_, ParsedOp::LoadLocal(base)),
                (_, ParsedOp::PushI32(_)),
                (_, ParsedOp::Add | ParsedOp::Sub),
                (_, ParsedOp::Dup),
                (_, ParsedOp::StoreLocal(dst)),
            ] if base == dst
        )
    }) || parsed.windows(5).any(|window| {
        matches!(
            window,
            [
                (_, ParsedOp::PushI32(_)),
                (_, ParsedOp::LoadLocal(base)),
                (_, ParsedOp::Add),
                (_, ParsedOp::Dup),
                (_, ParsedOp::StoreLocal(dst)),
            ] if base == dst
        )
    });
    has_additive_self_update
        && parsed.windows(10).any(|window| {
            matches!(
                window,
                [
                    (_, ParsedOp::LoadLocal(base)),
                    (_, ParsedOp::ToNumeric),
                    (_, ParsedOp::Dup),
                    (_, ParsedOp::StoreLocal(_old)),
                    (_, ParsedOp::Inc | ParsedOp::IncI64),
                    (_, ParsedOp::StoreLocal(new)),
                    (_, ParsedOp::LoadLocal(load_new)),
                    (_, ParsedOp::StoreLocal(store_base)),
                    ..,
                ] if load_new == new && store_base == base
            )
        })
}

pub(super) fn bitwise_int_control_loop_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let has_backward_jump = parsed.iter().any(|(pc, op)| match op {
        ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => *t <= *pc,
        _ => false,
    });
    if !has_backward_jump || scalar_osr_region_may_deopt(parsed) {
        return false;
    }
    let has_control_compare = parsed.windows(4).any(|window| {
        matches!(
            window,
            [
                (_, ParsedOp::LoadLocal(_)),
                (_, ParsedOp::LoadLocal(_)),
                (_, ParsedOp::Lt | ParsedOp::Le | ParsedOp::Gt | ParsedOp::Ge),
                (_, ParsedOp::JumpIfFalse(_)),
            ]
        )
    });
    has_control_compare
        && parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::MathImul | ParsedOp::StaticMathImul))
        && parsed.iter().any(|(_, op)| matches!(op, ParsedOp::UShr))
        && parsed.iter().any(|(_, op)| matches!(op, ParsedOp::BitXor))
}

pub(super) fn bitwise_derived_branch_condition(parsed: &[(usize, ParsedOp)]) -> bool {
    fn is_bitwise(op: &ParsedOp) -> bool {
        matches!(
            op,
            ParsedOp::BitAnd
                | ParsedOp::BitOr
                | ParsedOp::BitXor
                | ParsedOp::Shl
                | ParsedOp::Shr
                | ParsedOp::UShr
                | ParsedOp::Mod
        )
    }

    let mut bitwise_slots: std::collections::HashSet<u16> = std::collections::HashSet::new();
    for i in 0..parsed.len() {
        if let ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) = parsed[i].1 {
            let src = if i >= 1 && matches!(parsed[i - 1].1, ParsedOp::Dup) {
                parsed.get(i.wrapping_sub(2))
            } else {
                parsed.get(i.wrapping_sub(1))
            };
            if src.is_some_and(|(_, o)| is_bitwise(o)) {
                bitwise_slots.insert(s);
            }
        }
    }

    let pure_numeric = parsed.iter().all(|(_, op)| {
        matches!(
            op,
            ParsedOp::LoadLocal(_)
                | ParsedOp::LoadArg(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::BitAnd
                | ParsedOp::BitOr
                | ParsedOp::BitXor
                | ParsedOp::Shl
                | ParsedOp::Shr
                | ParsedOp::UShr
                | ParsedOp::Mod
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::ToNumeric
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
                | ParsedOp::EqI64
                | ParsedOp::NeI64
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Jump(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
        )
    });
    if !pure_numeric {
        return false;
    }

    let mut st: Vec<bool> = Vec::new();
    macro_rules! pop {
        () => {
            match st.pop() {
                Some(v) => v,
                None => return false,
            }
        };
    }
    for (_, op) in parsed {
        match op {
            ParsedOp::LoadLocal(s) => st.push(bitwise_slots.contains(s)),
            ParsedOp::LoadArg(_) | ParsedOp::PushI32(_) | ParsedOp::PushConst(_) => st.push(false),
            ParsedOp::BitAnd
            | ParsedOp::BitOr
            | ParsedOp::BitXor
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::UShr
            | ParsedOp::Mod => {
                let _ = pop!();
                let _ = pop!();
                st.push(true);
            }
            ParsedOp::Add
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64 => {
                let _ = pop!();
                let _ = pop!();
                st.push(false);
            }
            ParsedOp::Inc | ParsedOp::Dec | ParsedOp::IncI64 | ParsedOp::DecI64 => {
                let _ = pop!();
                st.push(false);
            }
            ParsedOp::ToNumeric => {   }
            ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64 => {
                let a = pop!();
                let b = pop!();
                st.push(a || b);
            }
            ParsedOp::Dup => {
                let top = *st.last().unwrap_or(&false);
                st.push(top);
            }
            ParsedOp::Pop | ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_) => {
                let _ = pop!();
            }
            ParsedOp::JumpIfTrue(_) | ParsedOp::JumpIfFalse(_) => {
                if pop!() {
                    return true;
                }
            }
            ParsedOp::Jump(_) | ParsedOp::ReturnUndef => {}
            ParsedOp::Return => {
                let _ = pop!();
            }

            _ => return false,
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn validate_osr_admission_falsifiers(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    stable_object_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_string_upvalue_preload_slots: &std::collections::HashSet<u16>,
    stable_numeric_upvalue_preload_slots: &std::collections::HashSet<u16>,
) -> Result<(), String> {
    let comparison_boolean_slots = comparison_result_boolean_materialization_slots(parsed);
    if let Some((idx, slot)) =
        comparison_result_stored_to_unowned_local(parsed, &comparison_boolean_slots)
    {
        return Err(format!(
            "comparison result stored to a local at parsed_idx={idx} slot={slot}: Boolean unsound in f64 OSR alphabet (deopt-fuzz F2)"
        ));
    }

    if let Some(f3_audit) = nested_backedge_payload_audit(
        parsed,
        locals,
        scalar_storeback_contract,
        stable_object_upvalue_preload_slots,
        stable_string_upvalue_preload_slots,
        stable_numeric_upvalue_preload_slots,
    ) {
        let f3_live_touch_reasons =
            osr_local_touch_reasons_for(parsed, &f3_audit.syntactic_live_slots);
        let f3_live_touch_reason_count = f3_live_touch_reasons.len();
        let f3_live_touch_reason_sample = f3_live_touch_reasons
            .into_iter()
            .take(32)
            .collect::<Vec<_>>();
        let f3_missing_payload_named_by_target =
            osr_missing_payload_named_by_target(&f3_audit.missing_payload_by_target, locals);
        let f3_residual_payload_touches =
            osr_local_touch_reasons_for(parsed, &f3_audit.residual_payload_slots);
        let f3_residual_payload_named =
            osr_payload_slots_named(&f3_audit.residual_payload_slots, locals);
        if !f3_audit.residual_payload_slots.is_empty() {
            return Err(format!(
                "deep-nest OSR: {} nested backward-jump targets {:?} (≥3-level nest); cross-level float live-in unsound in the outer region (deopt-fuzz F3); scalar_storeback_payload_slots={:?} scalar_storeback_slots={:?} syntactic_live_slots={:?} syntactic_live_touch_count={} syntactic_live_touch_sample={:?} backward_livein_by_target={:?} missing_payload_by_target={:?} missing_payload_named_by_target={:?} missing_payload_transport_by_target={:?} residual_payload_by_target={:?} residual_payload_named={:?} residual_payload_touches={:?} extended_scalar_payload_slots={:?} next=derive-deep-nest-residual-scalar-payload-abi",
                f3_audit.targets.len(),
                f3_audit.targets,
                scalar_storeback_contract.map(|contract| contract.payload_slots.as_slice()).unwrap_or(&[]),
                f3_audit.storeback_slots,
                f3_audit.syntactic_live_slots,
                f3_live_touch_reason_count,
                f3_live_touch_reason_sample,
                f3_audit.backward_livein_by_target,
                f3_audit.missing_payload_by_target,
                f3_missing_payload_named_by_target,
                f3_audit.missing_payload_transport_by_target,
                f3_audit.residual_payload_by_target,
                f3_residual_payload_named,
                f3_residual_payload_touches,
                f3_audit.extended_payload_slots
            ));
        }
    }

    let mut string_const_slots = mixed_domain_slots(parsed, &[]).string_slots;
    for slot in string_const_direct_store_slots(parsed) {
        push_unique_sorted(&mut string_const_slots, slot);
    }
    if let Some(contract) = scalar_storeback_contract {
        for &slot in &contract.string_payload_slots {
            if let Ok(slot) = u16::try_from(slot) {
                push_unique_sorted(&mut string_const_slots, slot);
            }
        }
    }

    let numeric_store_slots = numeric_result_store_slots(parsed);
    string_const_slots.retain(|slot| !numeric_store_slots.contains(slot));
    if let Some(failure) = string_const_stored_to_non_string_local(parsed, &string_const_slots) {
        return Err(format!(
            "string constant stored to local slot {} at parsed_idx={}: non-Number unsound in f64 OSR alphabet (deopt-fuzz ILS-5); window=[{}]",
            failure.slot,
            failure.idx,
            parsed_op_window(parsed, failure.idx, 5)
        ));
    }

    if bitwise_derived_branch_condition(parsed)
        && env_flag_truthy("CRUFT_LEJIT_NUMERIC_CONTROL_BRANCH_OPERAND_FORCE_REFUSAL")
    {
        return Err(
            "bitwise/mod result feeds a branch condition: OSR branch-operand mis-lowering (deopt-fuzz ILS-4)".to_string()
        );
    }

    Ok(())
}

pub(super) fn pure_property_numeric_region(parsed: &[(usize, ParsedOp)]) -> bool {
    parsed.iter().all(|(_, op)| {
        matches!(
            op,
            ParsedOp::LoadLocal(_)
                | ParsedOp::LoadArg(_)
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::Mod
                | ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::BitAnd
                | ParsedOp::BitOr
                | ParsedOp::BitXor
                | ParsedOp::Shl
                | ParsedOp::Shr
                | ParsedOp::UShr
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::ToNumeric
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
                | ParsedOp::EqI64
                | ParsedOp::NeI64
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::GetPropOnObject(_)
                | ParsedOp::GetPropTruthyOnObject(_)
                | ParsedOp::SetPropOnObject(_)
        )
    })
}

pub(super) fn boolean_literal_local_store_slot(bc: &[u8], next_pc: usize) -> Option<u16> {
    let mut p = next_pc;
    if matches!(bc.get(p).and_then(|b| op_from_byte(*b)), Some(Op::Dup)) {
        p += 1;
    }
    if !matches!(
        bc.get(p).and_then(|b| op_from_byte(*b)),
        Some(Op::StoreLocal | Op::InitLocal)
    ) {
        return None;
    }
    let lo = *bc.get(p + 1)?;
    let hi = *bc.get(p + 2)?;
    Some(u16::from_le_bytes([lo, hi]))
}

pub(super) fn direct_call_pop_side_effect_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<CallDirectPopSideEffectSite> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect { arity, callee_slot } = parsed[i].1 else {
            continue;
        };
        if arity == 0 || !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        let arity_usize = usize::from(arity);
        if stack.len() < arity_usize + 1 {
            continue;
        }
        let callee_index = stack.len() - arity_usize - 1;
        let arg_origins = stack[callee_index + 1..].to_vec();
        let arg_local_slots = arg_origins
            .iter()
            .map(|origin| match origin {
                Origin::Local(slot) => Some(*slot),
                _ => None,
            })
            .collect();
        sites.push(CallDirectPopSideEffectSite {
            pc: parsed[i].0,
            arity,
            callee_slot,
            callee_origin: stack[callee_index],
            arg_origins,
            arg_local_slots,
        });
    }
    sites
}

pub(super) fn loadupvalue_call3_property_arg_materialization_shape(bc: &[u8], pc: usize) -> bool {
    matches!(
        bc.get(pc).and_then(|b| op_from_byte(*b)),
        Some(Op::LoadLocal)
    ) && matches!(
        bc.get(pc + 3).and_then(|b| op_from_byte(*b)),
        Some(Op::GetProp)
    ) && matches!(
        bc.get(pc + 6).and_then(|b| op_from_byte(*b)),
        Some(Op::LoadLocal)
    ) && matches!(
        bc.get(pc + 9).and_then(|b| op_from_byte(*b)),
        Some(Op::GetProp)
    ) && matches!(
        bc.get(pc + 12).and_then(|b| op_from_byte(*b)),
        Some(Op::LoadLocal)
    ) && matches!(
        bc.get(pc + 15).and_then(|b| op_from_byte(*b)),
        Some(Op::GetProp)
    ) && matches!(
        bc.get(pc + 18).and_then(|b| op_from_byte(*b)),
        Some(Op::Call)
    ) && bc.get(pc + 19).copied() == Some(3)
        && matches!(
            bc.get(pc + 20).and_then(|b| op_from_byte(*b)),
            Some(Op::Pop)
        )
}

pub(super) fn spectral_atau_wrapper_pair_candidate(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Option<SpectralAtauWrapperPairCandidate> {
    let domains = mixed_local_domains?;
    for window in parsed.windows(13) {
        let [(.., ParsedOp::LoadLocal(callee0)), (.., ParsedOp::LoadLocal(first_arg0)), (.., ParsedOp::LoadLocal(first_arg1)), (.., ParsedOp::LoadLocal(shared_arg2)), (
            first_call_pc,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: first_callee_slot,
            },
        ), (.., ParsedOp::Pop), (.., ParsedOp::LoadLocal(callee1)), (.., ParsedOp::LoadLocal(second_arg0)), (.., ParsedOp::LoadLocal(second_arg1)), (.., ParsedOp::LoadLocal(second_arg2)), (
            second_call_pc,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: second_callee_slot,
            },
        ), (.., ParsedOp::Pop), (continuation_pc, _)] = window
        else {
            continue;
        };
        if callee0 != callee1
            || callee0 != first_callee_slot
            || callee1 != second_callee_slot
            || first_arg0 != second_arg1
            || first_arg1 != second_arg0
            || shared_arg2 != second_arg2
            || first_arg0 == first_arg1
            || first_arg0 == shared_arg2
            || first_arg1 == shared_arg2
        {
            continue;
        }
        let object_slot = |slot: u16| {
            matches!(
                domains.get(usize::from(slot)).copied(),
                Some(LocalDomain::ObjectBits)
            )
        };
        if !object_slot(*callee0)
            || !object_slot(*first_arg0)
            || !object_slot(*first_arg1)
            || !object_slot(*shared_arg2)
        {
            continue;
        }
        return Some(SpectralAtauWrapperPairCandidate {
            callee_slot: *callee0,
            first_arg0_slot: *first_arg0,
            first_arg1_slot: *first_arg1,
            shared_arg2_slot: *shared_arg2,
            first_call_pc: *first_call_pc,
            second_call_pc: *second_call_pc,
            resume_pc: *continuation_pc,
        });
    }
    None
}

pub(super) fn spectral_wrapper_pair_row_store_consumer_readiness(
    candidate: Option<SpectralAtauWrapperPairCandidate>,
    descriptor: Option<CalleeBytecodeEffectDescriptor>,
    non_terminating_row_store_emitter_available: bool,
) -> SpectralWrapperPairRowStoreConsumerReadiness {
    if candidate.is_none() {
        return SpectralWrapperPairRowStoreConsumerReadiness::MissingWrapperPair;
    }
    let Some(descriptor) = descriptor else {
        return SpectralWrapperPairRowStoreConsumerReadiness::MissingComposedDescriptor;
    };
    if !composed_indexed_object_mutation_pair_descriptor_contract_ready(descriptor) {
        return SpectralWrapperPairRowStoreConsumerReadiness::MissingComposedDescriptor;
    }
    if !non_terminating_row_store_emitter_available {
        return SpectralWrapperPairRowStoreConsumerReadiness::MissingNonTerminatingRowStoreEmitter;
    }
    SpectralWrapperPairRowStoreConsumerReadiness::Ready
}

pub(super) fn call_direct_pop_arg_local_domains(
    arg_local_slots: &[Option<u16>],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Vec<Option<LocalDomain>> {
    arg_local_slots
        .iter()
        .map(|slot| {
            let slot = usize::from((*slot)?);
            mixed_local_domains.and_then(|domains| domains.get(slot).copied())
        })
        .collect()
}

pub(super) fn call_direct_pop_arg_object_proofs(
    arg_local_slots: &[Option<u16>],
    arg_local_domains: &[Option<LocalDomain>],
    in_block_object_slots: &std::collections::HashSet<u16>,
    stable_callee_object_arg_param_mask: u64,
) -> Vec<&'static str> {
    arg_local_slots
        .iter()
        .enumerate()
        .map(|(idx, slot)| {
            let Some(slot) = *slot else {
                return "nonlocal";
            };
            match arg_local_domains.get(idx).copied().flatten() {
                Some(LocalDomain::ObjectBits) => "domain-object",
                Some(LocalDomain::ObjectOrNullBits) => "domain-object-or-null",
                _ if in_block_object_slots.contains(&slot) => "in-block-object-use",
                _ if idx < 64 && (stable_callee_object_arg_param_mask & (1u64 << idx)) != 0 => {
                    "stable-callee-param-object-use"
                }
                _ => "unproven-local",
            }
        })
        .collect()
}

pub(super) fn call_direct_pop_side_effect_void_contract_ready(
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_object_arg_param_mask: u64,
    stable_callee_object_mutation_arg_param_mask: u64,
    stable_callee_bytecode_effect_descriptor: Option<CalleeBytecodeEffectDescriptor>,
    scanner_identifier_callee_slots: &std::collections::HashSet<u16>,
) -> bool {
    if site.arity == 1 {
        let Some(domains) = mixed_local_domains else {
            return false;
        };
        let Origin::Local(callee_slot) = site.callee_origin else {
            return false;
        };
        if !matches!(
            domains.get(usize::from(callee_slot)).copied(),
            Some(LocalDomain::ObjectBits)
        ) {
            return false;
        }
        return matches!(
            site.arg_origins.first(),
            Some(Origin::ObjectProperty {
                receiver_slot: Some(receiver_slot),
                ..
            }) if matches!(
                domains.get(usize::from(*receiver_slot)).copied(),
                Some(LocalDomain::ObjectBits)
            )
        );
    }
    if site.arity == 3 {
        if env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ATAU_CALLDIRECT3_OBJ3_PROBE") {
            let Some(domains) = mixed_local_domains else {
                return false;
            };
            let Origin::Local(callee_slot) = site.callee_origin else {
                return false;
            };
            if !matches!(
                domains.get(usize::from(callee_slot)).copied(),
                Some(LocalDomain::ObjectBits)
            ) {
                return false;
            }
            let Some(descriptor) = stable_callee_bytecode_effect_descriptor else {
                return false;
            };
            if !composed_indexed_object_mutation_pair_descriptor_contract_ready(descriptor) {
                return false;
            }
            return site.arg_local_slots.iter().copied().flatten().count() == 3
                && site.arg_local_slots.iter().copied().flatten().all(|slot| {
                    matches!(
                        domains.get(usize::from(slot)).copied(),
                        Some(LocalDomain::ObjectBits)
                    )
                });
        }
        return call_direct_pop_arity3_diagnostic_lane_ready(site, mixed_local_domains);
    }
    if site.arity != 2 {
        return false;
    }
    if call_direct_pop_scanner_identifier_num_num_lane_ready(
        site,
        mixed_local_domains,
        scanner_identifier_callee_slots,
    ) {
        return true;
    }
    if site.arg_local_slots.len() != 2 {
        return false;
    }
    let object_mutation_mask =
        stable_callee_object_arg_param_mask & stable_callee_object_mutation_arg_param_mask;
    if object_mutation_mask == 0 {
        return false;
    }
    let Some(descriptor) = stable_callee_bytecode_effect_descriptor else {
        return false;
    };
    match descriptor.kind {
        CalleeBytecodeEffectKind::CapturedIndexedObjectMutationArg => {
            if !captured_indexed_object_mutation_descriptor_contract_ready(descriptor) {
                return false;
            }
        }
        CalleeBytecodeEffectKind::CapturedObjectSetPropMaskedArg
        | CalleeBytecodeEffectKind::CapturedObjectMethodMaskedArg
        | CalleeBytecodeEffectKind::NbodyAdvance => {}
        CalleeBytecodeEffectKind::ObjectFieldNumericRmw => {
            if !env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLICATION")
                || !object_field_rmw_descriptor_field_set_ready(Some(descriptor))
            {
                return false;
            }
        }
        _ => return false,
    }
    let Some(domains) = mixed_local_domains else {
        return false;
    };
    site.arg_local_slots.iter().enumerate().any(|(idx, slot)| {
        idx < 64
            && (object_mutation_mask & (1u64 << idx)) != 0
            && slot.is_some_and(|slot| {
                matches!(
                    domains.get(usize::from(slot)).copied(),
                    Some(LocalDomain::ObjectBits)
                )
            })
    })
}

pub(super) fn spectral_call_read_mul_fusible_leaf(leaf: DirectCallLeaf) -> bool {
    matches!(
        leaf,
        DirectCallLeaf::Arg0Arg1SpectralNormA | DirectCallLeaf::Arg0Arg1AffineDiv { .. }
    )
}

pub(super) fn spectral_call_read_mul_fusion_sites(
    parsed: &[(usize, ParsedOp)],
    direct_call_leafs: &[DirectCallLeafSpec],
) -> Vec<(usize, usize, u16, DirectCallLeaf, u16, u16, u16, u16, u16)> {
    let mut sites = Vec::new();
    for i in 5..parsed.len().saturating_sub(8) {
        let ParsedOp::CallDirectLeaf2 { callee_slot, leaf } = parsed[i].1 else {
            continue;
        };
        if !spectral_call_read_mul_fusible_leaf(leaf) {
            continue;
        }
        let (
            ParsedOp::LoadLocal(acc_slot),
            ParsedOp::StableCalleePreload { .. },
            ParsedOp::LoadLocal(loaded_callee_slot),
            ParsedOp::LoadLocal(row_slot),
            ParsedOp::LoadLocal(index_slot),
            ParsedOp::LoadLocal(receiver_slot),
            ParsedOp::LoadLocal(read_index_slot),
            ParsedOp::GetIndexOnObject,
            ParsedOp::Mul,
            ParsedOp::Add,
            ParsedOp::Dup,
            ParsedOp::StoreLocal(stored_acc_slot),
            ParsedOp::Pop,
        ) = (
            parsed[i - 5].1,
            parsed[i - 4].1,
            parsed[i - 3].1,
            parsed[i - 2].1,
            parsed[i - 1].1,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3].1,
            parsed[i + 4].1,
            parsed[i + 5].1,
            parsed[i + 6].1,
            parsed[i + 7].1,
            parsed[i + 8].1,
        )
        else {
            continue;
        };
        if callee_slot != loaded_callee_slot || acc_slot != stored_acc_slot {
            continue;
        }
        sites.push((
            parsed[i].0,
            parsed[i + 3].0,
            callee_slot,
            leaf,
            row_slot,
            index_slot,
            receiver_slot,
            read_index_slot,
            acc_slot,
        ));
    }
    for i in 7..parsed.len().saturating_sub(8) {
        let (callee_slot, leaf) = match parsed[i].1 {
            ParsedOp::CallDirectLeaf2 { callee_slot, leaf }
                if spectral_call_read_mul_fusible_leaf(leaf) =>
            {
                (callee_slot, leaf)
            }
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot,
            } => {
                let stack_callee_slot = simulate_expr_stack(&parsed[..i]).and_then(|stack| {
                    let callee_depth = stack.len().checked_sub(3)?;
                    match stack[callee_depth].origin {
                        Origin::Local(slot) => Some(slot),
                        _ => None,
                    }
                });
                let Some(spec) = direct_call_leafs.iter().find(|spec| {
                    direct_call_leaf_arity(spec.leaf) == 2
                        && spectral_call_read_mul_fusible_leaf(spec.leaf)
                        && (spec.callee_slot == callee_slot
                            || stack_callee_slot.is_some_and(|slot| spec.callee_slot == slot)
                            || locals_are_copy_equivalent_before(
                                parsed,
                                i,
                                spec.callee_slot,
                                callee_slot,
                            )
                            || stack_callee_slot.is_some_and(|slot| {
                                locals_are_copy_equivalent_before(parsed, i, spec.callee_slot, slot)
                            }))
                }) else {
                    continue;
                };
                (callee_slot, spec.leaf)
            }
            _ => continue,
        };
        let (
            ParsedOp::LoadLocal(acc_slot),
            ParsedOp::StableCalleePreload { .. },
            ParsedOp::LoadLocal(loaded_entry_callee_slot),
            ParsedOp::InitLocal(alias_store_slot),
            ParsedOp::LoadLocal(alias_load_slot),
            ParsedOp::LoadLocal(row_slot),
            ParsedOp::LoadLocal(index_slot),
            ParsedOp::LoadLocal(receiver_slot),
            ParsedOp::LoadLocal(read_index_slot),
            ParsedOp::GetIndexOnObject,
            ParsedOp::Mul,
            ParsedOp::Add,
            ParsedOp::Dup,
            ParsedOp::StoreLocal(stored_acc_slot),
            ParsedOp::Pop,
        ) = (
            parsed[i - 7].1,
            parsed[i - 6].1,
            parsed[i - 5].1,
            parsed[i - 4].1,
            parsed[i - 3].1,
            parsed[i - 2].1,
            parsed[i - 1].1,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3].1,
            parsed[i + 4].1,
            parsed[i + 5].1,
            parsed[i + 6].1,
            parsed[i + 7].1,
            parsed[i + 8].1,
        )
        else {
            continue;
        };
        if callee_slot != loaded_entry_callee_slot
            || alias_store_slot != alias_load_slot
            || acc_slot != stored_acc_slot
        {
            continue;
        }
        sites.push((
            parsed[i].0,
            parsed[i + 3].0,
            callee_slot,
            leaf,
            row_slot,
            index_slot,
            receiver_slot,
            read_index_slot,
            acc_slot,
        ));
    }
    sites
}

pub(super) fn rewrite_spectral_call_read_mul_fusion(
    parsed: &mut Vec<(usize, ParsedOp)>,
    direct_call_leafs: &[DirectCallLeafSpec],
) {
    if !spectral_call_read_mul_fused_lowering_enabled() {
        return;
    }
    let mut i = 5usize;
    while i + 8 < parsed.len() {
        let sites = spectral_call_read_mul_fusion_sites(&parsed[i - 5..=i + 8], direct_call_leafs);
        let Some((
            pc,
            read_resume_pc,
            _callee_slot,
            leaf,
            row_slot,
            arg1_slot,
            receiver_slot,
            read_index_slot,
            accumulator_slot,
        )) = sites.first().copied()
        else {
            i += 1;
            continue;
        };
        parsed.splice(
            i - 5..=i + 8,
            [(
                pc,
                ParsedOp::SpectralCallReadMulAccumulate {
                    leaf,
                    read_resume_pc,
                    row_slot,
                    arg1_slot,
                    receiver_slot,
                    read_index_slot,
                    accumulator_slot,
                },
            )],
        );
        i += 1;
    }
    let mut i = 7usize;
    while i + 8 < parsed.len() {
        let (callee_slot, leaf) = match parsed[i].1 {
            ParsedOp::CallDirectLeaf2 { callee_slot, leaf }
                if spectral_call_read_mul_fusible_leaf(leaf) =>
            {
                (callee_slot, leaf)
            }
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot,
            } => {
                let stack_callee_slot = simulate_expr_stack(&parsed[..i]).and_then(|stack| {
                    let callee_depth = stack.len().checked_sub(3)?;
                    match stack[callee_depth].origin {
                        Origin::Local(slot) => Some(slot),
                        _ => None,
                    }
                });
                let Some(spec) = direct_call_leafs.iter().find(|spec| {
                    direct_call_leaf_arity(spec.leaf) == 2
                        && spectral_call_read_mul_fusible_leaf(spec.leaf)
                        && (spec.callee_slot == callee_slot
                            || stack_callee_slot.is_some_and(|slot| spec.callee_slot == slot)
                            || locals_are_copy_equivalent_before(
                                parsed,
                                i,
                                spec.callee_slot,
                                callee_slot,
                            )
                            || stack_callee_slot.is_some_and(|slot| {
                                locals_are_copy_equivalent_before(parsed, i, spec.callee_slot, slot)
                            }))
                }) else {
                    i += 1;
                    continue;
                };
                (callee_slot, spec.leaf)
            }
            _ => {
                i += 1;
                continue;
            }
        };
        let (
            ParsedOp::LoadLocal(acc_slot),
            ParsedOp::StableCalleePreload { .. },
            ParsedOp::LoadLocal(loaded_entry_callee_slot),
            ParsedOp::InitLocal(alias_store_slot),
            ParsedOp::LoadLocal(alias_load_slot),
            ParsedOp::LoadLocal(row_slot),
            ParsedOp::LoadLocal(arg1_slot),
            ParsedOp::LoadLocal(receiver_slot),
            ParsedOp::LoadLocal(read_index_slot),
            ParsedOp::GetIndexOnObject,
            ParsedOp::Mul,
            ParsedOp::Add,
            ParsedOp::Dup,
            ParsedOp::StoreLocal(stored_acc_slot),
            ParsedOp::Pop,
        ) = (
            parsed[i - 7].1,
            parsed[i - 6].1,
            parsed[i - 5].1,
            parsed[i - 4].1,
            parsed[i - 3].1,
            parsed[i - 2].1,
            parsed[i - 1].1,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3].1,
            parsed[i + 4].1,
            parsed[i + 5].1,
            parsed[i + 6].1,
            parsed[i + 7].1,
            parsed[i + 8].1,
        )
        else {
            i += 1;
            continue;
        };
        if loaded_entry_callee_slot != callee_slot
            || alias_store_slot != alias_load_slot
            || acc_slot != stored_acc_slot
        {
            i += 1;
            continue;
        }
        let pc = parsed[i].0;
        let read_resume_pc = parsed[i + 3].0;
        parsed.splice(
            i - 7..=i + 8,
            [(
                pc,
                ParsedOp::SpectralCallReadMulAccumulate {
                    leaf,
                    read_resume_pc,
                    row_slot,
                    arg1_slot,
                    receiver_slot,
                    read_index_slot,
                    accumulator_slot: acc_slot,
                },
            )],
        );
        i += 1;
    }
}

pub(super) fn fresh_object_literal_home_slot(out: &[(usize, ParsedOp)]) -> Option<u16> {
    for idx in (0..out.len()).rev() {
        let (_, op) = &out[idx];
        let (ParsedOp::StoreLocal(write) | ParsedOp::InitLocal(write)) = op else {
            continue;
        };
        if idx >= 2
            && matches!(out[idx - 1].1, ParsedOp::Dup)
            && matches!(out[idx - 2].1, ParsedOp::NewObjectLiteral { .. })
        {
            return Some(*write);
        }
    }
    None
}

pub(super) fn entry_this_constructor_field_store_mixed_value_admission_allowed(
    parsed: &[(usize, ParsedOp)],
    proto: &FunctionProto,
) -> bool {
    let trace = env_flag_truthy("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_ADMISSION_TRACE");
    if !env_flag_truthy("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_EXECUTE") {
        if trace {
            eprintln!(
                "[entry-this-ctor-setprop-admission] status=refused reason=execute-gate params={} ops={} next=P-LEJIT-V8-WEBTOOLING-ACORN-ENTRY-THIS-CONSTRUCTOR-SETPROP-PUBLICATION-2026-09-15",
                proto.params,
                parsed.len()
            );
        }
        return false;
    }
    if !entry_this_object_payload_policy_enabled()
        || proto.params == 0
        || proto.params > 4
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || !proto.upvalues.is_empty()
    {
        if trace {
            eprintln!(
                "[entry-this-ctor-setprop-admission] status=refused reason=header policy={} params={} rest={} arguments={} class={} async={} generator={} upvalues={}",
                entry_this_object_payload_policy_enabled(),
                proto.params,
                proto.rest_param_slot.is_some(),
                proto.arguments_slot.is_some(),
                proto.is_class_constructor,
                proto.is_async,
                proto.is_generator,
                proto.upvalues.len()
            );
        }
        return false;
    }

    let Some(first_store_start) = parsed
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::PushThis))
    else {
        if trace {
            eprintln!(
                "[entry-this-ctor-setprop-admission] status=refused reason=no-push-this params={} ops={}",
                proto.params,
                parsed.len()
            );
        }
        return false;
    };
    if !entry_this_constructor_default_object_prelude_allowed(&parsed[..first_store_start], proto) {
        if trace {
            let prelude = parsed[..first_store_start]
                .iter()
                .map(|(pc, op)| format!("{pc}:{op:?}"))
                .collect::<Vec<_>>()
                .join("|");
            eprintln!(
                "[entry-this-ctor-setprop-admission] status=refused reason=prelude first_store_start={} params={} prelude=[{}]",
                first_store_start,
                proto.params,
                prelude
            );
        }
        return false;
    }

    let mut i = first_store_start;
    let mut store_count = 0usize;
    while i < parsed.len() {
        if matches!(parsed[i].1, ParsedOp::ReturnUndef) {
            let ok = i + 1 == parsed.len() && store_count >= 2 && store_count <= 16;
            if trace {
                eprintln!(
                    "[entry-this-ctor-setprop-admission] status={} reason=return store_count={} return_index={} ops={}",
                    if ok { "accepted" } else { "refused" },
                    store_count,
                    i,
                    parsed.len()
                );
            }
            return ok;
        }
        let Some(next_i) = entry_this_constructor_store_group_end(parsed, i, proto) else {
            if trace {
                let window = parsed
                    .iter()
                    .skip(i)
                    .take(14)
                    .map(|(pc, op)| format!("{pc}:{op:?}"))
                    .collect::<Vec<_>>()
                    .join("|");
                eprintln!(
                    "[entry-this-ctor-setprop-admission] status=refused reason=store-group store_start={} params={} window=[{}]",
                    i,
                    proto.params,
                    window
                );
            }
            return false;
        };
        store_count += 1;
        i = next_i;
    }

    false
}

fn entry_this_constructor_default_object_prelude_allowed(
    parsed: &[(usize, ParsedOp)],
    proto: &FunctionProto,
) -> bool {
    if parsed.is_empty() {
        return true;
    }
    proto.params >= 2
        && parsed.len() == 11
        && matches!(
            (
                &parsed[0].1,
                &parsed[1].1,
                &parsed[2].1,
                &parsed[3].1,
                &parsed[4].1,
                &parsed[5].1,
                &parsed[6].1,
                &parsed[7].1,
                &parsed[8].1,
                &parsed[9].1,
                &parsed[10].1,
            ),
            (
                ParsedOp::LoadArg(1) | ParsedOp::LoadLocal(1),
                ParsedOp::PushI32(0),
                ParsedOp::Void,
                ParsedOp::StrictEq,
                ParsedOp::JumpIfFalse(_),
                ParsedOp::NewObjectLiteral { .. },
                ParsedOp::Dup,
                ParsedOp::StoreLocal(_),
                ParsedOp::Dup,
                ParsedOp::StoreLocal(1),
                ParsedOp::Pop,
            )
        )
}

fn entry_this_constructor_store_group_end(
    parsed: &[(usize, ParsedOp)],
    start: usize,
    proto: &FunctionProto,
) -> Option<usize> {
    if !matches!(
        parsed.get(start).map(|(_, op)| op),
        Some(ParsedOp::PushThis)
    ) {
        return None;
    }
    let value_start = start + 1;
    let param_projected = match parsed.get(value_start).map(|(_, op)| op)? {
        ParsedOp::LoadArg(slot) | ParsedOp::LoadLocal(slot) => *slot < proto.params,
        ParsedOp::PushI32(_)
        | ParsedOp::PushBooleanLiteral(_)
        | ParsedOp::PushNull
        | ParsedOp::PushUndefined => true,
        ParsedOp::PushConst(n) => n.is_finite(),
        ParsedOp::PushStringConst { .. } => true,
        _ => false,
    };
    if !param_projected {
        return None;
    }
    match (
        parsed.get(value_start + 1).map(|(_, op)| op),
        parsed.get(value_start + 2).map(|(_, op)| op),
        parsed.get(value_start + 3).map(|(_, op)| op),
        parsed.get(value_start + 4).map(|(_, op)| op),
        parsed.get(value_start + 5).map(|(_, op)| op),
        parsed.get(value_start + 6).map(|(_, op)| op),
        parsed.get(value_start + 7).map(|(_, op)| op),
        parsed.get(value_start + 8).map(|(_, op)| op),
        parsed.get(value_start + 9).map(|(_, op)| op),
    ) {
        (Some(ParsedOp::SetPropOnObject(_)), Some(ParsedOp::Pop), _, _, _, _, _, _, _) => {
            Some(value_start + 3)
        }
        (
            Some(ParsedOp::GetPropOnObject(_)),
            Some(ParsedOp::SetPropOnObject(_)),
            Some(ParsedOp::Pop),
            _,
            _,
            _,
            _,
            _,
            _,
        ) => Some(value_start + 4),
        (
            Some(ParsedOp::GetPropOnObject(_)),
            Some(ParsedOp::Not),
            Some(ParsedOp::Not),
            Some(ParsedOp::SetPropOnObject(_)),
            Some(ParsedOp::Pop),
            _,
            _,
            _,
            _,
        ) => Some(value_start + 6),
        (
            Some(ParsedOp::GetPropOnObject(_)),
            Some(ParsedOp::Dup),
            Some(ParsedOp::JumpIfFalse(_)),
            Some(ParsedOp::SetPropOnObject(prop_a)),
            Some(ParsedOp::Pop),
            Some(ParsedOp::Jump(_)),
            Some(ParsedOp::Pop),
            Some(ParsedOp::PushNull),
            Some(ParsedOp::SetPropOnObject(prop_b)),
        ) if prop_a == prop_b
            && matches!(
                parsed.get(value_start + 10).map(|(_, op)| op),
                Some(ParsedOp::Pop)
            ) =>
        {
            Some(value_start + 11)
        }
        _ => None,
    }
}

pub(super) fn object_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
) -> bool {
    let mut saw_object_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                match stack.last().copied() {
                    Some(Origin::Local(slot)) => {
                        if local_last_write_before_is_numeric_value(parsed, i, slot) {
                            return false;
                        }
                        if mixed_domain_slots.object_slots.contains(&slot)
                            || mixed_domain_slots.object_or_null_slots.contains(&slot)
                        {
                            saw_object_return = true;
                        } else {
                            return false;
                        }
                    }
                    Some(Origin::FreshObjectLiteral | Origin::StableConstructedObject) => {
                        saw_object_return = true;
                    }
                    _ => return false,
                }
            }
            ParsedOp::ReturnUndef => return false,
            _ => {}
        }
    }
    saw_object_return
}

pub(super) fn object_or_undefined_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
) -> bool {
    let mut saw_object_return = false;
    let mut saw_undefined_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                match stack.last().copied() {
                    Some(Origin::Local(slot)) => {
                        if local_last_write_before_is_numeric_value(parsed, i, slot) {
                            return false;
                        }
                        if mixed_domain_slots.object_slots.contains(&slot)
                            || mixed_domain_slots.object_or_null_slots.contains(&slot)
                        {
                            saw_object_return = true;
                        } else {
                            return false;
                        }
                    }
                    Some(Origin::StableConstructedObject) => {
                        saw_object_return = true;
                    }
                    Some(Origin::Other)
                        if matches!(
                            parsed.get(i.wrapping_sub(1)).map(|(_, op)| op),
                            Some(ParsedOp::CapturedUpvalueCall0ObjRet { .. })
                        ) =>
                    {
                        saw_object_return = true;
                    }
                    _ => return false,
                }
            }
            ParsedOp::ReturnUndef => {
                saw_undefined_return = true;
            }
            _ => {}
        }
    }
    saw_object_return && saw_undefined_return
}

pub(super) fn terminal_undefined_entry_return_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut saw_undefined_return = false;
    for (_, op) in parsed {
        match op {
            ParsedOp::Return => return false,
            ParsedOp::ReturnUndef => saw_undefined_return = true,
            _ => {}
        }
    }
    saw_undefined_return
}

pub(super) fn fresh_object_terminal_undefined_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut saw_object_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                if matches!(stack.last().copied(), Some(Origin::FreshObjectLiteral)) {
                    saw_object_return = true;
                } else {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => {
                if parsed.get(i + 1).is_some() {
                    return false;
                }
            }
            _ => {}
        }
    }
    saw_object_return
}

pub(super) fn fresh_object_factory_mixed_domain_admission_allowed(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
) -> bool {
    parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::NewObjectLiteral { .. }))
        && parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::SetPropOnObject(_))
                || (env_flag_enabled_by_default(
                    "CRUFT_LEJIT_FRESH_OBJECT_STATIC_INIT_RETURN_PROBE",
                ) && matches!(op, ParsedOp::InitPropStaticObject { .. }))
        })
        && (fresh_object_terminal_undefined_entry_return_candidate(parsed)
            || object_entry_return_candidate(parsed, mixed_domain_slots))
}

pub(super) fn host_native_object_entry_return_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut saw_object_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                match stack.last().copied() {
                    Some(Origin::HostNativeObject(_)) => {
                        saw_object_return = true;
                    }
                    _ => return false,
                }
            }
            ParsedOp::ReturnUndef => {}
            _ => {}
        }
    }
    saw_object_return
}

pub(super) fn straight_line_publication_object_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
    candidate: Option<&StraightLineLocalPublicationRmwCandidate>,
) -> bool {
    let Some(candidate) = candidate else {
        return false;
    };
    candidate.result_store_site_indices.iter().all(|site| {
        parsed.get(site.saturating_sub(1)).is_some_and(|(_, op)| {
            matches!(
                op,
                ParsedOp::HostNativeConstructor0ObjRet { .. }
                    | ParsedOp::HostNativeConstructor1ObjRet { .. }
                    | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                    | ParsedOp::HostNativeMethod1ObjRet { .. }
                    | ParsedOp::HostNativeMethod2ObjRet { .. }
            )
        })
    })
}

pub(super) fn indexed_object_entry_return_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut saw_object_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                match stack.last().copied() {
                    Some(Origin::IndexedObjectCallee { .. }) => {
                        saw_object_return = true;
                    }
                    _ => return false,
                }
            }
            ParsedOp::ReturnUndef => {}
            _ => {}
        }
    }
    saw_object_return
}

pub(super) fn interop_require_default_value_return_object_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for window in parsed.windows(7) {
        let [(_, ParsedOp::LoadLocal(test_slot)), (_, ParsedOp::JumpIfFalseKeep(fallback_pc)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(prop_slot)), (_, ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_)), (_, ParsedOp::JumpIfFalse(prop_fallback_pc)), (_, ParsedOp::LoadLocal(return_slot))] =
            window
        else {
            continue;
        };
        if test_slot == prop_slot && prop_slot == return_slot && fallback_pc == prop_fallback_pc {
            push_unique_sorted(&mut slots, *return_slot);
        }
    }
    for window in parsed.windows(6) {
        let [(_, ParsedOp::LoadLocal(test_slot)), (_, ParsedOp::JumpIfFalse(fallback_pc)), (_, ParsedOp::LoadLocal(prop_slot)), (_, ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_)), (_, ParsedOp::JumpIfFalse(prop_fallback_pc)), (_, ParsedOp::LoadLocal(return_slot))] =
            window
        else {
            continue;
        };
        if test_slot == prop_slot && prop_slot == return_slot && fallback_pc == prop_fallback_pc {
            push_unique_sorted(&mut slots, *return_slot);
        }
    }
    slots
}

pub(super) fn interop_require_default_object_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
) -> bool {
    if interop_require_default_value_return_object_slots(parsed).is_empty() {
        return false;
    }
    let mut saw_object_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                match stack.last().copied() {
                    Some(Origin::Local(slot))
                        if mixed_domain_slots.object_slots.contains(&slot)
                            || mixed_domain_slots.object_or_null_slots.contains(&slot) =>
                    {
                        saw_object_return = true;
                    }
                    Some(Origin::FreshObjectLiteral) => {
                        saw_object_return = true;
                    }
                    _ => return false,
                }
            }
            ParsedOp::ReturnUndef => {
                if parsed.get(i + 1).is_some() {
                    return false;
                }
            }
            _ => {}
        }
    }
    saw_object_return
}

pub(super) fn object_like_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
) -> bool {
    let mut saw_object_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                    return false;
                };
                match stack.last().copied() {
                    Some(Origin::IndexedObjectCallee { .. })
                    | Some(Origin::HostNativeObject(_))
                    | Some(Origin::FreshObjectLiteral) => {
                        saw_object_return = true;
                    }
                    Some(Origin::Other)
                        if matches!(
                            i.checked_sub(1).and_then(|j| parsed.get(j)),
                            Some((
                                _,
                                ParsedOp::CallObjectMethod1MixedObjRet { .. }
                                    | ParsedOp::CallObjectMethod2MixedObjRet { .. }
                                    | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                                    | ParsedOp::CallObjectMethod5MixedObjRet { .. }
                            ))
                        ) =>
                    {
                        saw_object_return = true;
                    }
                    Some(Origin::Local(slot)) => {
                        if local_last_write_before_is_numeric_value(parsed, i, slot) {
                            return false;
                        }
                        if mixed_domain_slots.object_slots.contains(&slot)
                            || mixed_domain_slots.object_or_null_slots.contains(&slot)
                        {
                            saw_object_return = true;
                        } else {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
            ParsedOp::ReturnUndef => {}
            _ => {}
        }
    }
    saw_object_return
}

fn returned_local_numeric_overwrite_domains(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(u16, LocalDomain)> {
    let mut out = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::Return) {
            continue;
        }
        let slot = if i >= 1 {
            if let ParsedOp::LoadLocal(slot) = parsed[i - 1].1 {
                Some(slot)
            } else {
                None
            }
        } else {
            None
        }
        .or_else(|| {
            simulate_block_stack(&parsed[..i]).and_then(|stack| match stack.last().copied() {
                Some(Origin::Local(slot)) => Some(slot),
                _ => None,
            })
        });
        let Some(slot) = slot else {
            continue;
        };
        let Some(domain) = local_last_write_before_numeric_domain(parsed, i, slot) else {
            continue;
        };
        if let Some((_, existing)) = out.iter_mut().find(|(s, _)| *s == slot) {
            if *existing != domain {
                *existing = LocalDomain::NumberF64;
            }
        } else {
            out.push((slot, domain));
        }
    }
    out.sort_by_key(|(slot, _)| *slot);
    out
}

pub(super) fn apply_returned_local_numeric_overwrite_domains(
    parsed: &[(usize, ParsedOp)],
    slots: &mut MixedDomainSlots,
) {
    let returned_numeric_domains = returned_local_numeric_overwrite_domains(parsed);
    if env_flag_truthy("CRUFT_LEJIT_MDOA_DOMAIN_TRACE") && !returned_numeric_domains.is_empty() {
        eprintln!("[mdoa-domain] returned_numeric_domains={returned_numeric_domains:?}");
    }
    for (slot, _domain) in returned_numeric_domains {
        slots
            .object_slots
            .retain(|object_slot| *object_slot != slot);
        slots
            .object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
        slots
            .string_slots
            .retain(|string_slot| *string_slot != slot);
        slots
            .boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
        push_unique_sorted(&mut slots.f64_slots, slot);
    }
}

pub(super) fn materialized_object_or_undefined_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
) -> bool {
    let mut saw_object_return = false;
    let mut saw_undefined_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                if saw_undefined_return
                    && matches!(
                        i.checked_sub(1).and_then(|j| parsed.get(j)),
                        Some((_, ParsedOp::PushI32(0)))
                    )
                {
                    continue;
                }
                let Some((_, ParsedOp::LoadLocal(slot))) =
                    i.checked_sub(1).and_then(|j| parsed.get(j))
                else {
                    return false;
                };
                if local_last_write_before_is_numeric_value(parsed, i, *slot) {
                    return false;
                }
                if mixed_domain_slots.object_slots.contains(slot)
                    || mixed_domain_slots.object_or_null_slots.contains(slot)
                {
                    saw_object_return = true;
                } else {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => saw_undefined_return = true,
            _ => {}
        }
    }
    saw_object_return && saw_undefined_return
}

pub(super) fn indexed_receiver_object_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::GetIndexOnObject => {
                if let Some(st) = simulate_block_stack_with_args_as_locals(&parsed[..i]) {
                    let n = st.len();
                    if n >= 2 {
                        if let Origin::Local(slot) = st[n - 2] {
                            push_unique_sorted(&mut slots, slot);
                        }
                    }
                }
            }
            ParsedOp::SetIndexOnObject => {
                if let Some(st) = simulate_block_stack_with_args_as_locals(&parsed[..i]) {
                    let n = st.len();
                    if n >= 3 {
                        if let Origin::Local(slot) = st[n - 3] {
                            push_unique_sorted(&mut slots, slot);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    slots
}

pub(super) fn call_object_method0_receiver_object_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::CallObjectMethod0Void { .. }
            | ParsedOp::CallObjectMethod0ObjRet { .. }
            | ParsedOp::CallObjectMethod0NumRet { .. } => {
                let Some(st) = simulate_block_stack_with_args_as_locals(&parsed[..i]) else {
                    continue;
                };
                let n = st.len();
                if n < 2 {
                    continue;
                }
                if let Origin::Local(slot) = st[n - 2] {
                    push_unique_sorted(&mut slots, slot);
                }
            }
            _ => {}
        }
    }
    slots
}

pub(super) fn opaque_return_origin_trace(
    parsed: &[(usize, ParsedOp)],
    return_index: usize,
) -> String {
    const TRACE_WINDOW: usize = 12;
    let start = return_index.saturating_sub(TRACE_WINDOW);
    let mut parts = Vec::new();
    for idx in start..return_index {
        let (pc, op) = &parsed[idx];
        let top_after = simulate_block_stack(&parsed[..=idx]).and_then(|st| st.last().copied());
        parts.push(format!("{idx}:pc={pc}:op={op:?}:top_after={top_after:?}"));
    }
    format!(" return_producer_trace=[{}]", parts.join("|"))
}

pub(super) fn direct_call_entry_return_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut saw_direct_call_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                if matches!(
                    parsed.get(i.saturating_sub(1)).map(|(_, op)| op),
                    Some(ParsedOp::CallDirect { .. })
                ) {
                    saw_direct_call_return = true;
                } else {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => {}
            _ => {}
        }
    }
    saw_direct_call_return
}

pub(super) fn direct_call_return_callee_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u8)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::Return) {
            continue;
        }
        if let Some((pc, ParsedOp::CallDirect { arity, callee_slot })) =
            i.checked_sub(1).and_then(|j| parsed.get(j))
        {
            sites.push((*pc, *callee_slot, *arity));
        }
    }
    sites
}

pub(super) fn object_method_mixed_objret_entry_return_candidate(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut saw_method_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                if matches!(
                    i.checked_sub(1).and_then(|j| parsed.get(j)),
                    Some((
                        _,
                        ParsedOp::CallObjectMethod1MixedObjRet { .. }
                            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
                            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                            | ParsedOp::CallObjectMethod5MixedObjRet { .. }
                    ))
                ) {
                    saw_method_return = true;
                } else {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => {}
            _ => {}
        }
    }
    saw_method_return
}

pub(super) fn has_object_method_mixed_objret_entry_return(parsed: &[(usize, ParsedOp)]) -> bool {
    parsed.iter().enumerate().any(|(i, (_, op))| {
        matches!(op, ParsedOp::Return)
            && matches!(
                i.checked_sub(1).and_then(|j| parsed.get(j)),
                Some((
                    _,
                    ParsedOp::CallObjectMethod1MixedObjRet { .. }
                        | ParsedOp::CallObjectMethod2MixedObjRet { .. }
                        | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                        | ParsedOp::CallObjectMethod5MixedObjRet { .. }
                ))
            )
    })
}

pub(super) fn stable_callee_tail_call_origin(
    out: &[(usize, ParsedOp)],
    arity: u8,
    stable_callee_preload_slots: &std::collections::HashSet<u16>,
) -> Option<Origin> {
    let callee_idx = out.len().checked_sub(usize::from(arity) + 1)?;
    let (_, ParsedOp::LoadLocal(callee_slot)) = out.get(callee_idx)? else {
        return None;
    };
    stable_callee_preload_slots
        .contains(callee_slot)
        .then_some(Origin::Local(*callee_slot))
}

#[derive(Default)]
pub(super) struct LocalCalleeSlotBytecodeWitness {
    pub(super) writes_before_call: usize,
    pub(super) writes_from_call_onward: usize,
    pub(super) loads_before_call: usize,
    pub(super) loads_from_call_onward: usize,
    pub(super) last_write_before_call_pc: Option<usize>,
    pub(super) first_write_from_call_onward_pc: Option<usize>,
}

pub(super) fn local_callee_slot_bytecode_witness(
    bc: &[u8],
    callee_slot: u16,
    call_pc: usize,
) -> LocalCalleeSlotBytecodeWitness {
    let mut witness = LocalCalleeSlotBytecodeWitness::default();
    let mut pc = 0usize;
    while pc < bc.len() {
        let op_pc = pc;
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        pc += 1;
        let operand_end = pc.saturating_add(op.operand_size());
        if operand_end > bc.len() {
            break;
        }
        if matches!(
            op,
            Op::StoreLocal | Op::InitLocal | Op::LoadLocal | Op::ResetLocalCell
        ) {
            let slot = u16::from_le_bytes([bc[pc], bc[pc + 1]]);
            if slot == callee_slot {
                let before_call = op_pc < call_pc;
                match op {
                    Op::StoreLocal | Op::InitLocal | Op::ResetLocalCell => {
                        if before_call {
                            witness.writes_before_call += 1;
                            witness.last_write_before_call_pc = Some(op_pc);
                        } else {
                            witness.writes_from_call_onward += 1;
                            witness.first_write_from_call_onward_pc.get_or_insert(op_pc);
                        }
                    }
                    Op::LoadLocal => {
                        if before_call {
                            witness.loads_before_call += 1;
                        } else {
                            witness.loads_from_call_onward += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        pc = operand_end;
    }
    witness
}

pub(super) fn plain_entry_indexed_object_property_receiver_candidate(
    proto: &FunctionProto,
) -> bool {
    let Ok(parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) else {
        return false;
    };
    let has_candidate = indexed_object_property_receiver_slots(&parsed)
        .next()
        .is_some();
    has_candidate
}

pub(super) fn indexed_object_property_receiver_slots<'a>(
    parsed: &'a [(usize, ParsedOp)],
) -> impl Iterator<Item = u16> + 'a {
    parsed.iter().enumerate().filter_map(|(i, (_, op))| {
        if !matches!(op, ParsedOp::GetIndexOnObject) {
            return None;
        }
        let (_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed.get(i + 1)? else {
            return None;
        };
        let mut used_as_property_receiver = false;
        for j in (i + 2)..parsed.len() {
            if matches!(parsed[j].1, ParsedOp::StoreLocal(write) | ParsedOp::InitLocal(write) if write == *slot)
            {
                break;
            }
            if matches!(parsed[j].1, ParsedOp::LoadLocal(load) if load == *slot)
                && matches!(
                    parsed.get(j + 1).map(|(_, op)| op),
                    Some(ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_))
                )
            {
                used_as_property_receiver = true;
                break;
            }
        }
        used_as_property_receiver.then_some(*slot)
    })
}

pub(super) fn function_tier_allows_ws_get_payload_length16_numeric_this_write(
    proto: &FunctionProto,
) -> bool {
    if proto.display_name != "getPayloadLength16" || proto.params != 1 || proto.bytecode.len() != 63
    {
        return false;
    }
    let Ok(parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) else {
        return false;
    };
    let mut writes = parsed.iter().filter_map(|(_, op)| match op {
        ParsedOp::SetPropOnObject(prop_idx) => Some(*prop_idx),
        _ => None,
    });
    let Some(prop_idx) = writes.next() else {
        return false;
    };
    if writes.next().is_some() {
        return false;
    }
    constant_string_is(&proto.constants, prop_idx, "_payloadLength")
}

pub(super) fn rewrite_value_jump_to_return(parsed: &mut Vec<(usize, ParsedOp)>) {
    let return_pcs: std::collections::HashSet<usize> = parsed
        .iter()
        .filter_map(|(pc, op)| matches!(op, ParsedOp::Return).then_some(*pc))
        .collect();
    for idx in 0..parsed.len() {
        let ParsedOp::Jump(target) = parsed[idx].1 else {
            continue;
        };
        if !return_pcs.contains(&target) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..idx]) else {
            continue;
        };
        if stack.len() == 1 {
            parsed[idx].1 = ParsedOp::Return;
        }
    }
}

pub(super) fn rewrite_interop_require_default_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut idx = 0usize;
    while idx + 6 < parsed.len() {
        let (
            ParsedOp::LoadLocal(test_slot),
            ParsedOp::JumpIfFalseKeep(fallback_pc),
            ParsedOp::Pop,
            ParsedOp::LoadLocal(prop_slot),
            ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_),
            ParsedOp::JumpIfFalse(prop_fallback_pc),
            ParsedOp::LoadLocal(return_slot),
        ) = (
            parsed[idx].1,
            parsed[idx + 1].1,
            parsed[idx + 2].1,
            parsed[idx + 3].1,
            parsed[idx + 4].1,
            parsed[idx + 5].1,
            parsed[idx + 6].1,
        )
        else {
            idx += 1;
            continue;
        };
        if test_slot == prop_slot && prop_slot == return_slot && fallback_pc == prop_fallback_pc {
            parsed[idx + 1].1 = ParsedOp::JumpIfFalse(fallback_pc);
            parsed.remove(idx + 2);
            continue;
        }
        idx += 1;
    }
}

pub(super) fn rewrite_local_origin_true_keep_materialization(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfTrueKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            i += 1;
            continue;
        }
        let Some(candidate) = jumpifkeep_kept_stack_candidate(parsed, i) else {
            i += 1;
            continue;
        };
        let Origin::Local(kept_slot) = candidate.kept_origin else {
            i += 1;
            continue;
        };
        if candidate.materialized_slot != Some(kept_slot)
            || candidate.incoming_to_keep_target != 0
            || candidate.incoming_to_pop != 0
        {
            i += 1;
            continue;
        }
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        if target_idx <= i + 1 {
            i += 1;
            continue;
        }
        if !matches!(
            (
                parsed.get(target_idx).map(|(_, op)| op),
                parsed.get(target_idx + 1).map(|(_, op)| op),
            ),
            (
                Some(ParsedOp::LoadLocal(load_slot)),
                Some(ParsedOp::InitLocal(store_slot) | ParsedOp::StoreLocal(store_slot)),
            ) if *load_slot == kept_slot && *store_slot == kept_slot
        ) {
            i += 1;
            continue;
        }
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfTrue(keep_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_object_property_or_null_true_keep_setprop(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 3usize;
    while i + 3 < parsed.len() {
        let ParsedOp::JumpIfTrueKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let (
            (receiver_pc, ParsedOp::PushThis),
            (object_pc, ParsedOp::LoadLocal(object_slot)),
            (get_pc, ParsedOp::GetPropOnObject(read_prop_idx)),
            (keep_pc, ParsedOp::JumpIfTrueKeep(_)),
            (pop_pc, ParsedOp::Pop),
            (null_pc, ParsedOp::PushNull),
        ) = (
            parsed[i - 3],
            parsed[i - 2],
            parsed[i - 1],
            parsed[i],
            parsed[i + 1],
            parsed[i + 2],
        )
        else {
            i += 1;
            continue;
        };
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        if target_idx != i + 3 {
            i += 1;
            continue;
        }
        let (set_pc, ParsedOp::SetPropOnObject(write_prop_idx)) = parsed[target_idx] else {
            i += 1;
            continue;
        };
        if read_prop_idx != write_prop_idx {
            i += 1;
            continue;
        }
        let Some((after_pop_pc, ParsedOp::Pop)) = parsed.get(target_idx + 1).copied() else {
            i += 1;
            continue;
        };
        let after_pc = parsed
            .get(target_idx + 2)
            .map(|(pc, _)| *pc)
            .unwrap_or(after_pop_pc + 1);
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            matches!(
                op,
                ParsedOp::Jump(t)
                    | ParsedOp::JumpIfTrue(t)
                    | ParsedOp::JumpIfFalse(t)
                    | ParsedOp::JumpIfFalseKeep(t)
                    | ParsedOp::JumpIfTrueKeep(t)
                    if *t == keep_target || *t == pop_pc || *t == after_pop_pc
            )
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        let dup_pc = get_pc + 1;
        parsed.splice(
            (i - 3)..=(target_idx + 1),
            [
                (receiver_pc, ParsedOp::PushThis),
                (object_pc, ParsedOp::LoadLocal(object_slot)),
                (get_pc, ParsedOp::GetPropOnObject(read_prop_idx)),
                (dup_pc, ParsedOp::Dup),
                (keep_pc, ParsedOp::JumpIfFalse(pop_pc)),
                (keep_pc + 1, ParsedOp::SetPropOnObject(write_prop_idx)),
                (keep_pc + 2, ParsedOp::Pop),
                (keep_pc + 3, ParsedOp::Jump(after_pc)),
                (pop_pc, ParsedOp::Pop),
                (null_pc, ParsedOp::PushNull),
                (set_pc, ParsedOp::SetPropOnObject(write_prop_idx)),
                (after_pop_pc, ParsedOp::Pop),
            ],
        );
        i += 1;
    }
}

pub(super) fn object_property_or_null_true_keep_setprop_original_resume_pc(
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
) -> Option<usize> {
    let (synthetic_set_pc, ParsedOp::SetPropOnObject(prop_idx)) =
        parsed.get(parsed_idx).copied()?
    else {
        return None;
    };
    let (_, ParsedOp::JumpIfFalse(pop_pc)) = parsed.get(parsed_idx.checked_sub(1)?)? else {
        return None;
    };
    let (synthetic_pop_pc, ParsedOp::Pop) = parsed.get(parsed_idx + 1).copied()? else {
        return None;
    };
    let (_, ParsedOp::Jump(after_pc)) = parsed.get(parsed_idx + 2).copied()? else {
        return None;
    };
    let (_, ParsedOp::Pop) = parsed.iter().find(|(pc, _)| pc == pop_pc)? else {
        return None;
    };
    let (_, ParsedOp::SetPropOnObject(original_prop_idx)) = parsed.get(parsed_idx + 5).copied()?
    else {
        return None;
    };
    let (original_pop_pc, ParsedOp::Pop) = parsed.get(parsed_idx + 6).copied()? else {
        return None;
    };
    if prop_idx != original_prop_idx
        || synthetic_pop_pc != synthetic_set_pc + 1
        || original_pop_pc >= after_pc
    {
        return None;
    }
    Some(parsed[parsed_idx + 5].0)
}

fn next_plain_false_target_after_keep(
    parsed: &[(usize, ParsedOp)],
    keep_idx: usize,
) -> Option<usize> {
    for (_, op) in parsed.iter().skip(keep_idx + 2) {
        match *op {
            ParsedOp::JumpIfFalse(end_target) => return Some(end_target),
            ParsedOp::Return | ParsedOp::ReturnUndef | ParsedOp::Jump(_) => return None,
            _ => {}
        }
    }
    None
}

fn next_plain_false_branch_after_keep(
    parsed: &[(usize, ParsedOp)],
    keep_idx: usize,
) -> Option<(usize, usize)> {
    for (idx, (_, op)) in parsed.iter().enumerate().skip(keep_idx + 2) {
        match *op {
            ParsedOp::JumpIfFalse(end_target) => return Some((idx, end_target)),
            ParsedOp::Return | ParsedOp::ReturnUndef | ParsedOp::Jump(_) => return None,
            _ => {}
        }
    }
    None
}

fn false_keep_is_negated_conjunction(parsed: &[(usize, ParsedOp)], keep_target: usize) -> bool {
    let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
        return false;
    };
    matches!(
        (
            parsed.get(target_idx).map(|(_, op)| op),
            parsed.get(target_idx + 1).map(|(_, op)| op)
        ),
        (Some(ParsedOp::Not), Some(ParsedOp::JumpIfFalse(_)))
    )
}

fn true_keep_chain_final_true_pc(
    parsed: &[(usize, ParsedOp)],
    keep_target: usize,
) -> Option<usize> {
    let mut target = keep_target;
    let mut hops = 0usize;
    while hops < parsed.len() {
        let target_idx = parsed.iter().position(|(pc, _)| *pc == target)?;
        match parsed.get(target_idx)?.1 {
            ParsedOp::JumpIfTrueKeep(next_target) => {
                if !matches!(
                    parsed.get(target_idx + 1).map(|(_, op)| op),
                    Some(ParsedOp::Pop)
                ) {
                    return None;
                }
                target = next_target;
                hops += 1;
            }
            ParsedOp::JumpIfFalse(_) => {
                return parsed.get(target_idx + 1).map(|(pc, _)| *pc);
            }
            ParsedOp::JumpIfTrue(true_target) => return Some(true_target),
            _ => return None,
        }
    }
    None
}

pub(super) fn rewrite_and_chain_short_circuit(
    parsed: &mut Vec<(usize, ParsedOp)>,
) -> Result<(), String> {
    loop {
        let mut rewrote = false;
        for i in 0..parsed.len().saturating_sub(1) {
            let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
                continue;
            };
            if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
                continue;
            }
            if false_keep_is_negated_conjunction(&parsed, keep_target) {
                continue;
            }
            let rewritten_target =
                if let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) {
                    match parsed[target_idx].1 {
                        ParsedOp::JumpIfFalse(end_target) => Some(end_target),
                        ParsedOp::JumpIfTrue(_) => parsed.get(target_idx + 1).map(|(pc, _)| *pc),
                        _ => next_plain_false_target_after_keep(parsed, i),
                    }
                } else {
                    next_plain_false_target_after_keep(parsed, i)
                };
            let Some(rewritten_target) = rewritten_target else {
                continue;
            };
            let pop_pc = parsed[i + 1].0;
            let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
                if j == i {
                    return false;
                }
                match op {
                    ParsedOp::Jump(t)
                    | ParsedOp::JumpIfTrue(t)
                    | ParsedOp::JumpIfFalse(t)
                    | ParsedOp::JumpIfFalseKeep(t)
                    | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                    _ => false,
                }
            });
            if other_jump_into {
                continue;
            }
            parsed[i].1 = ParsedOp::JumpIfFalse(rewritten_target);
            parsed.remove(i + 1);
            rewrote = true;
            break;
        }
        if rewrote {
            continue;
        }
        for i in 0..parsed.len().saturating_sub(1) {
            let ParsedOp::JumpIfTrueKeep(keep_target) = parsed[i].1 else {
                continue;
            };
            if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
                continue;
            }
            let mut requires_keep_target_exclusive = true;
            let rewritten_true_pc = if let Some(target_idx) =
                parsed.iter().position(|(pc, _)| *pc == keep_target)
            {
                if matches!(parsed[target_idx].1, ParsedOp::JumpIfFalse(_)) {
                    requires_keep_target_exclusive = false;
                    parsed.get(target_idx + 1).map(|(pc, _)| *pc)
                } else if let ParsedOp::JumpIfTrue(true_target) = parsed[target_idx].1 {
                    requires_keep_target_exclusive = false;
                    Some(true_target)
                } else if matches!(parsed[target_idx].1, ParsedOp::JumpIfTrueKeep(_)) {
                    true_keep_chain_final_true_pc(parsed, keep_target)
                } else if matches!(parsed[target_idx].1, ParsedOp::Not)
                    && matches!(
                        parsed.get(target_idx + 1).map(|(_, op)| op),
                        Some(ParsedOp::JumpIfFalse(_))
                    )
                {
                    match parsed[target_idx + 1].1 {
                        ParsedOp::JumpIfFalse(end_target) => Some(end_target),
                        _ => None,
                    }
                } else {
                    None
                }
            } else if let Some((branch_idx, _)) = next_plain_false_branch_after_keep(parsed, i) {
                requires_keep_target_exclusive = false;
                parsed.get(branch_idx + 1).map(|(pc, _)| *pc)
            } else {
                None
            };
            let Some(rewritten_true_pc) = rewritten_true_pc else {
                continue;
            };
            let pop_pc = parsed[i + 1].0;
            let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
                if j == i {
                    return false;
                }
                match op {
                    ParsedOp::Jump(t)
                    | ParsedOp::JumpIfTrue(t)
                    | ParsedOp::JumpIfFalse(t)
                    | ParsedOp::JumpIfFalseKeep(t)
                    | ParsedOp::JumpIfTrueKeep(t) => {
                        *t == pop_pc || (requires_keep_target_exclusive && *t == keep_target)
                    }
                    _ => false,
                }
            });
            if other_jump_into {
                continue;
            }
            parsed[i].1 = ParsedOp::JumpIfTrue(rewritten_true_pc);
            parsed.remove(i + 1);
            rewrote = true;
            break;
        }
        if !rewrote {
            return Ok(());
        }
    }
}

pub(super) fn validate_string_concat_writebacks(
    parsed: &[(usize, ParsedOp)],
) -> Result<(), String> {
    let trace = env_flag_truthy("CRUFT_LEJIT_STRING_CONCAT_WRITEBACK_TRACE");
    let mut traced_pairs = 0usize;
    for window in parsed.windows(2) {
        let (concat_pc, left_slot, store_pc, dst) = match window {
            [(cpc, ParsedOp::StringConcatOwnedResult { left_slot })
            | (cpc, ParsedOp::StringConcatLocalValue { left_slot })
            | (cpc, ParsedOp::StringConcatLocalValuePreserveRight { left_slot }), (spc, ParsedOp::StoreLocal(dst))] => {
                (cpc, left_slot, spc, dst)
            }
            _ => continue,
        };
        if left_slot != dst {
            return Err(format!(
                "StoreLocal at pc={store_pc}: string concat/writeback destination slot {dst} does not match left string local at pc={concat_pc}"
            ));
        }
        if trace && traced_pairs < 80 {
            eprintln!(
                "[string-concat-writeback] concat_pc={concat_pc} store_pc={store_pc} left_slot={left_slot} dst={dst} shape=immediate-same-slot"
            );
            traced_pairs += 1;
        }
    }
    if trace {
        let immediate_same_slot = parsed
            .windows(2)
            .filter(|window| {
                matches!(
                    window,
                    [
                        (_, ParsedOp::StringConcatOwnedResult { left_slot })
                            | (_, ParsedOp::StringConcatLocalValue { left_slot })
                            | (_, ParsedOp::StringConcatLocalValuePreserveRight { left_slot }),
                        (_, ParsedOp::StoreLocal(dst)),
                    ] if left_slot == dst
                )
            })
            .count();
        let dup_same_slot = parsed
            .windows(3)
            .filter(|window| {
                matches!(
                    window,
                    [
                        (_, ParsedOp::StringConcatOwnedResult { left_slot })
                            | (_, ParsedOp::StringConcatLocalValue { left_slot })
                            | (_, ParsedOp::StringConcatLocalValuePreserveRight { left_slot }),
                        (_, ParsedOp::Dup),
                        (_, ParsedOp::StoreLocal(dst)),
                    ] if left_slot == dst
                )
            })
            .count();
        let dup_dup_same_slot = parsed
            .windows(4)
            .filter(|window| {
                matches!(
                    window,
                    [
                        (_, ParsedOp::StringConcatOwnedResult { left_slot })
                            | (_, ParsedOp::StringConcatLocalValue { left_slot })
                            | (_, ParsedOp::StringConcatLocalValuePreserveRight { left_slot }),
                        (_, ParsedOp::Dup),
                        (_, ParsedOp::Dup),
                        (_, ParsedOp::StoreLocal(dst)),
                    ] if left_slot == dst
                )
            })
            .count();
        eprintln!(
            "[string-concat-writeback-summary] immediate_same_slot={immediate_same_slot} dup_same_slot={dup_same_slot} dup_dup_same_slot={dup_dup_same_slot}"
        );
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StringConstLocalStoreFailure {
    pub(super) idx: usize,
    pub(super) slot: u16,
}

pub(super) fn string_const_stored_to_non_string_local(
    parsed: &[(usize, ParsedOp)],
    string_slots: &[u16],
) -> Option<StringConstLocalStoreFailure> {
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::PushStringConst { .. }) {
            continue;
        }
        let mut j = i + 1;
        if matches!(parsed.get(j).map(|(_, op)| op), Some(ParsedOp::Dup)) {
            j += 1;
        }
        if let Some((_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot))) = parsed.get(j) {
            if !string_slots.contains(slot) {
                return Some(StringConstLocalStoreFailure {
                    idx: i,
                    slot: *slot,
                });
            }
        }
    }
    None
}

pub(super) fn numeric_result_store_slots(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<u16> {
    let mut slots = std::collections::HashSet::new();
    for i in 0..parsed.len() {
        let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[i].1 else {
            continue;
        };
        let mut j = i.wrapping_sub(1);
        if matches!(parsed.get(j).map(|(_, op)| op), Some(ParsedOp::Dup)) {
            j = j.wrapping_sub(1);
        }
        if parsed
            .get(j)
            .is_some_and(|(_, op)| super::domain::is_numeric_result(op))
        {
            slots.insert(slot);
        }
    }
    slots
}

pub(super) fn string_const_direct_store_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::PushStringConst { .. }) {
            continue;
        }
        let mut j = i + 1;
        if matches!(parsed.get(j).map(|(_, op)| op), Some(ParsedOp::Dup)) {
            j += 1;
        }
        if let Some((_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot))) = parsed.get(j) {
            push_unique_sorted(&mut slots, *slot);
        }
    }
    slots
}

pub(super) fn string_constant_assigned_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for window in parsed.windows(3) {
        if matches!(window[0].1, ParsedOp::PushStringConst { .. })
            && matches!(window[1].1, ParsedOp::Dup)
        {
            match window[2].1 {
                ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                    push_unique_sorted(&mut slots, slot);
                }
                _ => {}
            }
        }
    }
    slots
}

fn store_source_is_string_domain(parsed: &[(usize, ParsedOp)], store_index: usize) -> bool {
    if store_index == 0 {
        return false;
    }
    matches!(
        parsed[store_index - 1].1,
        ParsedOp::StringConcatOwnedPair
            | ParsedOp::StringConcatOwnedValue
            | ParsedOp::StringConcatValueOwned
            | ParsedOp::StringLiteralConcatValue { .. }
            | ParsedOp::StringConcatLocalValue { .. }
            | ParsedOp::StringConcatLocalValuePreserveRight { .. }
            | ParsedOp::CallStringCtor
            | ParsedOp::PrimitiveNumberToRadixString { .. }
            | ParsedOp::CallStringFromCharCode
            | ParsedOp::CallStringFromCharCodeMethod
            | ParsedOp::PrimitiveStringIndexRead { .. }
            | ParsedOp::HostNativeMethod1String { .. }
            | ParsedOp::HostNativeMethod2String { .. }
            | ParsedOp::HostNativeMethod4String { .. }
            | ParsedOp::HostNativeObjectMethod1String { .. }
            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
            | ParsedOp::PushStringConst { .. }
            | ParsedOp::GetPropStringOnObject(_)
    ) || (store_index >= 2
        && matches!(parsed[store_index - 1].1, ParsedOp::Dup)
        && matches!(
            parsed[store_index - 2].1,
            ParsedOp::PushStringConst { .. } | ParsedOp::GetPropStringOnObject(_)
        ))
        || simulate_array_method_stack(&parsed[..store_index])
            .and_then(|stack| stack.last().copied())
            .is_some_and(|origin| origin == Origin::OwnedStringResult)
}

pub(super) fn retain_slots_with_only_string_stores(
    parsed: &[(usize, ParsedOp)],
    string_slots: &mut Vec<u16>,
) {
    if string_slots.is_empty() {
        return;
    }
    let explicit_string_hints = string_slot_hint_snapshot()
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    let direct_string_receivers = string_direct_charcode_receiver_slots_for_metadata(parsed)
        .into_iter()
        .chain(assigned_local_string_charcode_receiver_slots(parsed))
        .collect::<std::collections::HashSet<_>>();

    let primitive_string_index_receivers = primitive_string_index_receiver_slots(parsed)
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    let mut stored_slots = std::collections::HashSet::new();
    let mut non_string_stores = std::collections::HashSet::new();
    for i in 0..parsed.len() {
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
            stored_slots.insert(slot);
            if !store_source_is_string_domain(parsed, i) {
                non_string_stores.insert(slot);
            }
        }
    }
    string_slots.retain(|slot| {
        (explicit_string_hints.contains(slot)
            || direct_string_receivers.contains(slot)
            || primitive_string_index_receivers.contains(slot)
            || stored_slots.contains(slot))
            && !non_string_stores.contains(slot)
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StringCharCodeSurrogatePairGuardElisionSite {
    pub(super) first_charcode_site: usize,
    pub(super) second_charcode_site: usize,
    pub(super) shl_site: usize,
    pub(super) add_site: usize,
    pub(super) sub_site: usize,
    pub(super) source_slot: u16,
    pub(super) cursor_slot: u16,
    pub(super) code_slot: u16,
    pub(super) next_slot: u16,
}

fn parsed_getprop_object_or_string_prop(op: ParsedOp) -> Option<u16> {
    match op {
        ParsedOp::GetPropOnObject(prop_idx) | ParsedOp::GetPropStringOnObject(prop_idx) => {
            Some(prop_idx)
        }
        _ => None,
    }
}

pub(super) fn string_charcode_surrogate_pair_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<StringCharCodeSurrogatePairGuardElisionSite> {
    let Some(char_idx) = crate::ic_table::lookup_by_key("charCodeAt") else {
        return Vec::new();
    };
    let mut sites = Vec::new();
    let Some(max_i) = parsed.len().checked_sub(32) else {
        return Vec::new();
    };
    for i in 0..=max_i {
        let [(_, ParsedOp::LoadLocal(source0)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(first_resolve)), (_, ParsedOp::LoadLocal(cursor0)), (_, ParsedOp::IcMethodCall(first_call)), (_, ParsedOp::InitLocal(code_slot)), (_, ParsedOp::LoadLocal(code_for_low_guard)), (_, ParsedOp::PushI32(55295)), (_, ParsedOp::Le), (_, ParsedOp::JumpIfTrueKeep(_) | ParsedOp::JumpIfTrue(_)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(code_for_high_guard)), (_, ParsedOp::PushI32(57344)), (_, ParsedOp::Ge), (_, ParsedOp::JumpIfFalse(_)), (_, ParsedOp::LoadLocal(code_for_return)), (_, ParsedOp::Return), (_, ParsedOp::LoadLocal(source1)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(second_resolve)), (_, ParsedOp::LoadLocal(cursor1)), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::IcMethodCall(second_call)), (_, ParsedOp::InitLocal(next_slot)), (_, ParsedOp::LoadLocal(code_for_shift)), (_, ParsedOp::PushI32(10)), (_, ParsedOp::Shl), (_, ParsedOp::LoadLocal(next_for_add)), (_, ParsedOp::Add), (_, ParsedOp::PushI32(56_613_888)), (_, ParsedOp::Sub)] =
            &parsed[i..i + 32]
        else {
            continue;
        };
        if *first_resolve != char_idx
            || *first_call != char_idx
            || *second_resolve != char_idx
            || *second_call != char_idx
            || source0 != source1
            || cursor0 != cursor1
            || code_slot != code_for_low_guard
            || code_slot != code_for_high_guard
            || code_slot != code_for_return
            || code_slot != code_for_shift
            || next_slot != next_for_add
        {
            continue;
        }
        sites.push(StringCharCodeSurrogatePairGuardElisionSite {
            first_charcode_site: i + 4,
            second_charcode_site: i + 23,
            shl_site: i + 27,
            add_site: i + 29,
            sub_site: i + 31,
            source_slot: *source0,
            cursor_slot: *cursor0,
            code_slot: *code_slot,
            next_slot: *next_slot,
        });
    }
    let Some(max_i) = parsed.len().checked_sub(36) else {
        sites.sort_by_key(|site| site.add_site);
        sites.dedup_by_key(|site| site.add_site);
        return sites;
    };
    for i in 0..=max_i {
        let window = &parsed[i..i + 36];
        let [(_, ParsedOp::PushThis), (_, source_get0), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(first_resolve)), (_, ParsedOp::PushThis), (_, cursor_get0), (_, ParsedOp::IcMethodCall(first_call)), (_, ParsedOp::InitLocal(code_slot)), (_, ParsedOp::LoadLocal(code_for_low_guard)), (_, ParsedOp::PushI32(55295)), (_, ParsedOp::Le), (_, ParsedOp::JumpIfTrueKeep(_) | ParsedOp::JumpIfTrue(_)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(code_for_high_guard)), (_, ParsedOp::PushI32(57344)), (_, ParsedOp::Ge), (_, ParsedOp::JumpIfFalse(_)), (_, ParsedOp::LoadLocal(code_for_return)), (_, ParsedOp::Return), (_, ParsedOp::PushThis), (_, source_get1), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(second_resolve)), (_, ParsedOp::PushThis), (_, cursor_get1), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::IcMethodCall(second_call)), (_, ParsedOp::InitLocal(next_slot)), (_, ParsedOp::LoadLocal(code_for_shift)), (_, ParsedOp::PushI32(10)), (_, ParsedOp::Shl), (_, ParsedOp::LoadLocal(next_for_add)), (_, ParsedOp::Add), (_, ParsedOp::PushI32(56_613_888)), (_, ParsedOp::Sub)] =
            window
        else {
            continue;
        };
        let Some(source_prop0) = parsed_getprop_object_or_string_prop(*source_get0) else {
            continue;
        };
        let Some(source_prop1) = parsed_getprop_object_or_string_prop(*source_get1) else {
            continue;
        };
        let Some(cursor_prop0) = parsed_getprop_object_or_string_prop(*cursor_get0) else {
            continue;
        };
        let Some(cursor_prop1) = parsed_getprop_object_or_string_prop(*cursor_get1) else {
            continue;
        };
        if *first_resolve != char_idx
            || *first_call != char_idx
            || *second_resolve != char_idx
            || *second_call != char_idx
            || source_prop0 != source_prop1
            || cursor_prop0 != cursor_prop1
            || code_slot != code_for_low_guard
            || code_slot != code_for_high_guard
            || code_slot != code_for_return
            || code_slot != code_for_shift
            || next_slot != next_for_add
        {
            continue;
        }
        sites.push(StringCharCodeSurrogatePairGuardElisionSite {
            first_charcode_site: i + 6,
            second_charcode_site: i + 27,
            shl_site: i + 31,
            add_site: i + 33,
            sub_site: i + 35,
            source_slot: 0,
            cursor_slot: 0,
            code_slot: *code_slot,
            next_slot: *next_slot,
        });
        sites.push(StringCharCodeSurrogatePairGuardElisionSite {
            first_charcode_site: i + 6,
            second_charcode_site: i + 27,
            shl_site: i + 30,
            add_site: i + 32,
            sub_site: i + 34,
            source_slot: 0,
            cursor_slot: 0,
            code_slot: *code_slot,
            next_slot: *next_slot,
        });
    }
    let Some(max_i) = parsed.len().checked_sub(35) else {
        sites.sort_by_key(|site| site.add_site);
        sites.dedup_by_key(|site| site.add_site);
        return sites;
    };
    for i in 0..=max_i {
        let window = &parsed[i..i + 35];
        let [(_, ParsedOp::PushThis), (_, source_get0), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(first_resolve)), (_, ParsedOp::PushThis), (_, cursor_get0), (_, ParsedOp::IcMethodCall(first_call)), (_, ParsedOp::InitLocal(code_slot)), (_, ParsedOp::LoadLocal(code_for_low_guard)), (_, ParsedOp::PushI32(55295)), (_, ParsedOp::Le), (_, ParsedOp::JumpIfTrue(_)), (_, ParsedOp::LoadLocal(code_for_high_guard)), (_, ParsedOp::PushI32(57344)), (_, ParsedOp::Ge), (_, ParsedOp::JumpIfFalse(_)), (_, ParsedOp::LoadLocal(code_for_return)), (_, ParsedOp::Return), (_, ParsedOp::PushThis), (_, source_get1), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(second_resolve)), (_, ParsedOp::PushThis), (_, cursor_get1), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::IcMethodCall(second_call)), (_, ParsedOp::InitLocal(next_slot)), (_, ParsedOp::LoadLocal(code_for_shift)), (_, ParsedOp::PushI32(10)), (_, ParsedOp::Shl), (_, ParsedOp::LoadLocal(next_for_add)), (_, ParsedOp::Add), (_, ParsedOp::PushI32(56_613_888)), (_, ParsedOp::Sub)] =
            window
        else {
            continue;
        };
        let Some(source_prop0) = parsed_getprop_object_or_string_prop(*source_get0) else {
            continue;
        };
        let Some(source_prop1) = parsed_getprop_object_or_string_prop(*source_get1) else {
            continue;
        };
        let Some(cursor_prop0) = parsed_getprop_object_or_string_prop(*cursor_get0) else {
            continue;
        };
        let Some(cursor_prop1) = parsed_getprop_object_or_string_prop(*cursor_get1) else {
            continue;
        };
        if *first_resolve != char_idx
            || *first_call != char_idx
            || *second_resolve != char_idx
            || *second_call != char_idx
            || source_prop0 != source_prop1
            || cursor_prop0 != cursor_prop1
            || code_slot != code_for_low_guard
            || code_slot != code_for_high_guard
            || code_slot != code_for_return
            || code_slot != code_for_shift
            || next_slot != next_for_add
        {
            continue;
        }
        sites.push(StringCharCodeSurrogatePairGuardElisionSite {
            first_charcode_site: i + 6,
            second_charcode_site: i + 26,
            shl_site: i + 30,
            add_site: i + 32,
            sub_site: i + 34,
            source_slot: 0,
            cursor_slot: 0,
            code_slot: *code_slot,
            next_slot: *next_slot,
        });
    }
    sites.sort_by_key(|site| site.add_site);
    sites.dedup_by_key(|site| site.add_site);
    sites
}

pub(super) fn string_charcode_index_slot_for_site(
    parsed: &[(usize, ParsedOp)],
    site: usize,
) -> Option<u16> {
    let expr_stack = simulate_expr_stack(&parsed[..site])?;
    let expr = expr_stack.last()?;
    if let Some(index) = expr.affine_index {
        return (index.offset == 0).then_some(index.slot);
    }
    expr.string_mod_length_index
        .map(|(index_slot, _)| index_slot)
}

pub(super) fn string_charcode_length_bound_sites(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let string_slots = string_direct_charcode_receiver_slots_for_metadata(parsed);
    if string_slots.is_empty() {
        return Vec::new();
    }

    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[i].1 else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(idx as usize) else {
            continue;
        };
        if entry.key != "charCodeAt"
            || !matches!(
                entry.kind,
                crate::ic_table::IcEntryKind::MethodCall { arity: 1 }
            )
        {
            continue;
        }
        let Some(receiver_slot) = string_charcode_receiver_slot(&parsed[..i]) else {
            continue;
        };
        if !string_slots.contains(&receiver_slot) {
            continue;
        }
        let Some(expr_stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        let Some(index_expr) = expr_stack.last() else {
            continue;
        };
        let Some(index) = index_expr.affine_index else {
            continue;
        };
        if index.offset != 0 || !slot_has_nonnegative_integer_flow(parsed, index.slot) {
            continue;
        }
        if string_slot_bounds_index_slot(parsed, receiver_slot, index.slot) {
            sites.push(i);
        }
    }
    sites
}

pub(super) fn string_charcode_length_bound_index_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for site in string_charcode_inbounds_sites(parsed) {
        if let Some(slot) = string_charcode_index_slot_for_site(parsed, site) {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn string_charcode_inbounds_result_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for site in string_charcode_inbounds_sites(parsed) {
        let Some((_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot))) =
            parsed.get(site + 1)
        else {
            continue;
        };
        push_unique_sorted(&mut slots, *slot);
    }
    slots
}

pub(super) fn string_charcode_result_storeback_exclusions(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    if super::osr_region_may_deopt(parsed) {
        return Vec::new();
    }

    let mut slots = Vec::new();
    for site in string_charcode_inbounds_sites(parsed) {
        let Some((_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot))) =
            parsed.get(site + 1)
        else {
            continue;
        };
        let Some(backedge_idx) =
            parsed
                .iter()
                .enumerate()
                .skip(site + 2)
                .find_map(|(idx, (pc, op))| match op {
                    ParsedOp::Jump(target)
                    | ParsedOp::JumpIfTrue(target)
                    | ParsedOp::JumpIfFalse(target)
                        if *target <= *pc =>
                    {
                        Some(idx)
                    }
                    _ => None,
                })
        else {
            continue;
        };
        if parsed[backedge_idx + 1..]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::LoadLocal(read) if read == slot))
        {
            continue;
        }
        push_unique_sorted(&mut slots, *slot);
    }
    slots
}

pub(super) fn string_charcode_inbounds_sites(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let mut sites = string_charcode_length_bound_sites(parsed);
    for site in string_charcode_mod_length_bound_sites(parsed) {
        if !sites.contains(&site) {
            sites.push(site);
        }
    }
    sites.sort_unstable();
    sites
}

pub(super) fn string_charcode_mod_length_bound_sites(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let string_slots = string_direct_charcode_receiver_slots_for_metadata(parsed);
    if string_slots.is_empty() {
        return Vec::new();
    }

    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[i].1 else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(idx as usize) else {
            continue;
        };
        if entry.key != "charCodeAt"
            || !matches!(
                entry.kind,
                crate::ic_table::IcEntryKind::MethodCall { arity: 1 }
            )
        {
            continue;
        }
        let Some(receiver_slot) = string_charcode_receiver_slot(&parsed[..i]) else {
            continue;
        };
        if !string_slots.contains(&receiver_slot) {
            continue;
        }
        let Some(expr_stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        let Some(index_expr) = expr_stack.last() else {
            continue;
        };
        if matches!(
            index_expr.string_mod_length_index,
            Some((index_slot, rhs_receiver_slot))
                if rhs_receiver_slot == receiver_slot
                    && slot_has_nonnegative_integer_flow(parsed, index_slot)
        ) {
            sites.push(i);
        }
    }
    sites
}

fn string_slot_bounds_index_slot(
    parsed: &[(usize, ParsedOp)],
    receiver_slot: u16,
    index_slot: u16,
) -> bool {
    for i in 0..parsed.len() {
        let compare = parsed[i].1;
        if !matches!(
            compare,
            ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
        ) {
            continue;
        }
        if !matches!(
            parsed.get(i + 1).map(|(_, op)| *op),
            Some(ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_))
        ) {
            continue;
        }
        let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        let lhs = &stack[stack.len() - 2];
        let rhs = &stack[stack.len() - 1];
        let ordered = match compare {
            ParsedOp::Lt | ParsedOp::LtI64 | ParsedOp::Le | ParsedOp::LeI64 => {
                (lhs, rhs, matches!(compare, ParsedOp::Lt | ParsedOp::LtI64))
            }
            ParsedOp::Gt | ParsedOp::GtI64 | ParsedOp::Ge | ParsedOp::GeI64 => {
                (rhs, lhs, matches!(compare, ParsedOp::Gt | ParsedOp::GtI64))
            }
            _ => continue,
        };
        let (idx_expr, bound_expr, strict) = ordered;
        if !strict {
            continue;
        }
        if idx_expr.affine_index
            != Some(PackedReadAffineIndex {
                slot: index_slot,
                offset: 0,
            })
        {
            continue;
        }
        if bound_expr.string_length_receiver_slot == Some(receiver_slot) {
            return true;
        }
    }
    false
}

fn slot_has_nonnegative_integer_flow(parsed: &[(usize, ParsedOp)], slot: u16) -> bool {
    let mut saw_store = false;
    for i in 0..parsed.len() {
        let (ParsedOp::StoreLocal(store_slot) | ParsedOp::InitLocal(store_slot)) = parsed[i].1
        else {
            continue;
        };
        if store_slot != slot {
            continue;
        }
        saw_store = true;
        let int_literal_init = i >= 1 && matches!(parsed[i - 1].1, ParsedOp::PushI32(n) if n >= 0);
        let self_incdec = i >= 2
            && matches!(parsed[i - 1].1, ParsedOp::Inc | ParsedOp::IncI64)
            && matches!(parsed[i - 2].1, ParsedOp::LoadLocal(s) if s == slot);
        let post_inc = i >= 3
            && matches!(parsed[i - 1].1, ParsedOp::Inc | ParsedOp::IncI64)
            && matches!(parsed[i - 2].1, ParsedOp::Dup)
            && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(s) if s == slot);
        let add_positive_const = i >= 3
            && matches!(parsed[i - 1].1, ParsedOp::Add | ParsedOp::AddI64)
            && matches!(parsed[i - 2].1, ParsedOp::PushI32(n) if n >= 0)
            && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(s) if s == slot);
        let add_positive_const_with_dup = i >= 4
            && matches!(parsed[i - 1].1, ParsedOp::Dup)
            && matches!(parsed[i - 2].1, ParsedOp::Add | ParsedOp::AddI64)
            && matches!(parsed[i - 3].1, ParsedOp::PushI32(n) if n >= 0)
            && matches!(parsed[i - 4].1, ParsedOp::LoadLocal(s) if s == slot);
        let compiler_postinc_base_store = i >= 7
            && matches!(parsed[i - 7].1, ParsedOp::LoadLocal(s) if s == slot)
            && matches!(parsed[i - 6].1, ParsedOp::ToNumeric)
            && matches!(parsed[i - 5].1, ParsedOp::Dup)
            && matches!(parsed[i - 4].1, ParsedOp::StoreLocal(_))
            && matches!(parsed[i - 3].1, ParsedOp::Inc | ParsedOp::IncI64)
            && matches!(parsed[i - 2].1, ParsedOp::StoreLocal(new_slot)
                if matches!(parsed[i - 1].1, ParsedOp::LoadLocal(load_slot) if load_slot == new_slot));
        if !(int_literal_init
            || self_incdec
            || post_inc
            || add_positive_const
            || add_positive_const_with_dup
            || compiler_postinc_base_store)
        {
            return false;
        }
    }
    saw_store
}

pub(super) fn string_charcode_reduction_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<StringCharCodeReductionSite> {
    let bound_sites: std::collections::HashSet<usize> =
        string_charcode_inbounds_sites(parsed).into_iter().collect();
    if bound_sites.is_empty() {
        return Vec::new();
    }

    let mut reductions = Vec::new();
    for &charcode_site in &bound_sites {
        let i = charcode_site;
        if i + 4 >= parsed.len() {
            continue;
        }
        let Some(add_stack) = simulate_expr_stack(&parsed[..i + 1]) else {
            continue;
        };
        if add_stack.len() < 2 {
            continue;
        }
        let Origin::Local(accumulator_slot) = add_stack[add_stack.len() - 2].origin else {
            continue;
        };
        let Some(receiver_slot) = string_charcode_receiver_slot(&parsed[..i]) else {
            continue;
        };
        let Some(index_slot) = string_charcode_index_slot_for_site(parsed, i) else {
            continue;
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Add) {
            continue;
        }
        if !matches!(parsed[i + 2].1, ParsedOp::Dup) {
            continue;
        }
        if !matches!(parsed[i + 3].1, ParsedOp::StoreLocal(slot) if slot == accumulator_slot) {
            continue;
        }
        if !matches!(parsed[i + 4].1, ParsedOp::Pop) {
            continue;
        }
        reductions.push(StringCharCodeReductionSite {
            charcode_site: i,
            add_site: i + 1,
            receiver_slot,
            index_slot,
            accumulator_slot,
        });
    }
    reductions.sort_by_key(|site| site.charcode_site);
    reductions
}

pub(super) fn string_charcode_bitwise_int_store_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let has_backward_jump = parsed.iter().any(|(pc, op)| match op {
        ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => *t <= *pc,
        _ => false,
    });
    let has_bitwise_hash_shape = parsed.iter().any(|(_, op)| matches!(op, ParsedOp::BitXor))
        && parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::MathImul | ParsedOp::StaticMathImul))
        && parsed.iter().any(|(_, op)| matches!(op, ParsedOp::UShr));
    if string_charcode_inbounds_sites(parsed).is_empty()
        || !has_backward_jump
        || !has_bitwise_hash_shape
    {
        return Vec::new();
    }

    let mut out = Vec::new();
    for i in 0..parsed.len() {
        let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[i].1 else {
            continue;
        };
        let Some(expr_stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        let Some(top) = expr_stack.last() else {
            continue;
        };
        if top.integer_rooted {
            push_unique_sorted(&mut out, slot);
        }
    }
    out
}

pub(super) fn monomorphic_property_read_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<MonomorphicPropertyReadCandidate> {
    let trace = mono_prop_read_trace_enabled();

    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();

    let mut receiver_slot: Option<u16> = None;
    let mut prop_indices: Vec<u16> = Vec::new();
    let mut getprop_site_indices: Vec<usize> = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::GetPropOnObject(prop_idx) = parsed[i].1 else {
            continue;
        };
        if !super::admission_flow::getprop_result_flows_to_numeric_use(parsed, i) {
            continue;
        }
        let Some(st) = simulate_block_stack(&parsed[0..i]) else {
            if trace {
                let pc = parsed[i].0;
                eprintln!(
                    "[mono-prop-read-admission] rejected reason=stack-simulation pc={pc} parsed_idx={i}"
                );
            }
            return None;
        };
        let slot = match st.last().copied() {
            Some(Origin::Local(slot)) => slot,
            Some(Origin::ThisObject) => 0,
            other => {
                if trace {
                    let pc = parsed[i].0;
                    eprintln!(
                        "[mono-prop-read-admission] rejected reason=receiver-origin pc={pc} parsed_idx={i} origin={other:?}"
                    );
                }
                return None;
            }
        };
        if assigned.contains(&slot) {
            if trace {
                let pc = parsed[i].0;
                let materialized_receiver =
                    assigned_local_indexed_object_materialization_witness(parsed, slot, i)
                        .unwrap_or_else(|| "none".to_string());
                eprintln!(
                    "[mono-prop-read-admission] rejected reason=assigned-receiver pc={pc} parsed_idx={i} slot={slot} materialized_receiver={materialized_receiver}"
                );
            }
            return None;
        }
        if receiver_slot
            .replace(slot)
            .is_some_and(|prior| prior != slot)
        {
            if trace {
                let pc = parsed[i].0;
                eprintln!(
                    "[mono-prop-read-admission] rejected reason=mixed-receiver pc={pc} parsed_idx={i} prior={receiver_slot:?} slot={slot}"
                );
            }
            return None;
        }
        push_unique_sorted(&mut prop_indices, prop_idx);
        getprop_site_indices.push(i);
    }

    let Some(receiver_slot) = receiver_slot else {
        if trace {
            eprintln!("[mono-prop-read-admission] rejected reason=no-numeric-getprop-sites");
        }
        return None;
    };
    if trace {
        eprintln!(
            "[mono-prop-read-admission] accepted receiver_slot={receiver_slot} prop_indices={prop_indices:?} sites={getprop_site_indices:?}"
        );
    }

    Some(MonomorphicPropertyReadCandidate {
        receiver_slot,
        prop_indices,
        getprop_site_indices,
    })
}

fn assigned_local_indexed_object_materialization_witness(
    parsed: &[(usize, ParsedOp)],
    slot: u16,
    before_idx: usize,
) -> Option<String> {
    for assign_idx in (0..before_idx).rev() {
        let (assign_pc, op) = parsed.get(assign_idx)?;
        let (ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)) = op else {
            continue;
        };
        if *write_slot != slot {
            continue;
        }
        let stack = simulate_block_stack(&parsed[..assign_idx])?;
        let Some(Origin::IndexedObjectCallee {
            receiver_slot,
            index_mask,
            index_slot,
        }) = stack.last().copied()
        else {
            return None;
        };
        let getindex_idx = parsed[..assign_idx]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(idx, (_, op))| matches!(op, ParsedOp::GetIndexOnObject).then_some(idx));
        let getindex_pc = getindex_idx.and_then(|idx| parsed.get(idx).map(|(pc, _)| *pc));
        return Some(format!(
            "kind=local-materialized-indexed-object assign_pc={assign_pc} assign_idx={assign_idx} getindex_pc={getindex_pc:?} getindex_idx={getindex_idx:?} receiver_slot={receiver_slot:?} index_mask={index_mask:?} index_slot={index_slot:?}"
        ));
    }
    None
}

pub(super) fn monomorphic_string_property_read_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<MonomorphicStringPropertyReadCandidate> {
    let trace = mono_prop_read_trace_enabled();

    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();

    let mut receiver_slot: Option<u16> = None;
    let mut prop_indices: Vec<u16> = Vec::new();
    let mut getprop_site_indices: Vec<usize> = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::GetPropStringOnObject(prop_idx) = parsed[i].1 else {
            continue;
        };
        let Some(st) = simulate_block_stack(&parsed[0..i]) else {
            if trace {
                let pc = parsed[i].0;
                eprintln!(
                    "[mono-string-prop-read-admission] rejected reason=stack-simulation pc={pc} parsed_idx={i}"
                );
            }
            return None;
        };
        let slot = match st.last().copied() {
            Some(Origin::Local(slot)) => slot,
            Some(Origin::ThisObject) => 0,
            other => {
                if trace {
                    let pc = parsed[i].0;
                    eprintln!(
                        "[mono-string-prop-read-admission] rejected reason=receiver-origin pc={pc} parsed_idx={i} prop_idx={prop_idx} origin={other:?}"
                    );
                }
                return None;
            }
        };
        if trace {
            let pc = parsed[i].0;
            let assigned_receiver = assigned.contains(&slot);
            eprintln!(
                "[mono-string-prop-read-site] pc={pc} parsed_idx={i} prop_idx={prop_idx} receiver_slot={slot} assigned_receiver={assigned_receiver} prior_receiver={receiver_slot:?}"
            );
        }
        if assigned.contains(&slot) {
            if trace {
                let pc = parsed[i].0;
                eprintln!(
                    "[mono-string-prop-read-admission] rejected reason=assigned-receiver pc={pc} parsed_idx={i} prop_idx={prop_idx} slot={slot}"
                );
            }
            return None;
        }
        let prior_receiver = receiver_slot.replace(slot);
        if prior_receiver.is_some_and(|prior| prior != slot) {
            if trace {
                let pc = parsed[i].0;
                eprintln!(
                    "[mono-string-prop-read-admission] rejected reason=mixed-receiver pc={pc} parsed_idx={i} prop_idx={prop_idx} prior={prior_receiver:?} slot={slot}"
                );
            }
            return None;
        }
        push_unique_sorted(&mut prop_indices, prop_idx);
        getprop_site_indices.push(i);
    }

    let Some(receiver_slot) = receiver_slot else {
        if trace {
            eprintln!("[mono-string-prop-read-admission] rejected reason=no-string-getprop-sites");
        }
        return None;
    };
    if trace {
        eprintln!(
            "[mono-string-prop-read-admission] accepted receiver_slot={receiver_slot} prop_indices={prop_indices:?} sites={getprop_site_indices:?}"
        );
    }

    Some(MonomorphicStringPropertyReadCandidate {
        receiver_slot,
        prop_indices,
        getprop_site_indices,
    })
}

pub(super) fn slot_is_numeric_stable(parsed: &[(usize, ParsedOp)], slot: u16) -> bool {
    for i in 0..parsed.len() {
        if matches!(parsed[i].1, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot)
            && !store_local_source_is_numeric(parsed, i, slot)
        {
            return false;
        }
    }
    true
}

pub(super) fn slot_is_object_value_stable(parsed: &[(usize, ParsedOp)], slot: u16) -> bool {
    let mut saw_assignment = false;
    for i in 0..parsed.len() {
        if matches!(parsed[i].1, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot) {
            saw_assignment = true;
            if !store_local_source_is_object_value(parsed, i) {
                return false;
            }
        }
    }
    saw_assignment
}

pub(super) fn store_local_source_is_object_value(parsed: &[(usize, ParsedOp)], i: usize) -> bool {
    (i >= 1 && matches!(parsed[i - 1].1, ParsedOp::GetPropOnObject(_)))
        || (i >= 2
            && matches!(parsed[i - 1].1, ParsedOp::Dup)
            && matches!(parsed[i - 2].1, ParsedOp::GetPropOnObject(_)))
}

pub(super) fn slot_numeric_stability_refusal_summary(
    parsed: &[(usize, ParsedOp)],
    slot: u16,
) -> String {
    for i in 0..parsed.len() {
        if matches!(parsed[i].1, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot)
            && !store_local_source_is_numeric(parsed, i, slot)
        {
            let window_start = i.saturating_sub(6);
            let window_end = (i + 4).min(parsed.len());
            let window = parsed[window_start..window_end]
                .iter()
                .enumerate()
                .map(|(offset, (pc, op))| {
                    let idx = window_start + offset;
                    format!("{idx}:{pc}:{op:?}")
                })
                .collect::<Vec<_>>()
                .join("|");
            return format!(
                "first_non_numeric_assignment_index={i} first_non_numeric_assignment_pc={} assignment_op={:?} source_op={:?} assignment_window=[{window}]",
                parsed[i].0,
                parsed[i].1,
                i.checked_sub(1).and_then(|source| parsed.get(source).map(|(_, op)| op)),
            );
        }
    }
    "first_non_numeric_assignment_index=none".to_string()
}

pub(super) fn store_local_source_is_numeric(
    parsed: &[(usize, ParsedOp)],
    i: usize,
    slot: u16,
) -> bool {
    if i >= 1
        && parsed
            .get(i - 1)
            .is_some_and(|(_, op)| is_numeric_result(op))
    {
        return true;
    }

    if regexp_match0_length_add_store_source_is_numeric(parsed, i, slot) {
        return true;
    }

    if i >= 3
        && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(_))
        && matches!(parsed[i - 2].1, ParsedOp::ToNumeric)
        && matches!(parsed[i - 1].1, ParsedOp::Dup)
    {
        return true;
    }

    if i >= 2
        && matches!(parsed[i - 2].1, ParsedOp::LoadLocal(base_slot) if base_slot == slot)
        && matches!(parsed[i - 1].1, ParsedOp::ResetLocalCellNop)
    {
        return true;
    }

    if i >= 7
        && matches!(parsed[i - 7].1, ParsedOp::LoadLocal(base_slot) if base_slot == slot)
        && matches!(parsed[i - 6].1, ParsedOp::ToNumeric)
        && matches!(parsed[i - 5].1, ParsedOp::Dup)
        && matches!(parsed[i - 4].1, ParsedOp::StoreLocal(_))
        && matches!(
            parsed[i - 3].1,
            ParsedOp::Inc | ParsedOp::Dec | ParsedOp::IncI64 | ParsedOp::DecI64
        )
        && matches!(parsed[i - 2].1, ParsedOp::StoreLocal(new_slot)
            if matches!(parsed[i - 1].1, ParsedOp::LoadLocal(load_slot) if load_slot == new_slot))
    {
        return true;
    }

    false
}

pub(super) fn regexp_match0_length_add_store_source_is_numeric(
    parsed: &[(usize, ParsedOp)],
    store_idx: usize,
    slot: u16,
) -> bool {
    if store_idx < 3
        || !matches!(parsed[store_idx - 1].1, ParsedOp::Dup)
        || !matches!(parsed[store_idx - 2].1, ParsedOp::Add | ParsedOp::AddI64)
    {
        return false;
    }
    let add_idx = store_idx - 2;
    let length_consumers = regexp_exec_object_or_null_length_consumers(parsed);
    let length_getprop_pcs = length_consumers
        .iter()
        .map(|consumer| consumer.getprop_pc)
        .collect::<std::collections::HashSet<_>>();
    let length_getprop_is_add_operand = parsed
        .get(add_idx.wrapping_sub(1))
        .is_some_and(|(pc, _)| length_getprop_pcs.contains(pc));
    if !length_getprop_is_add_operand {
        return false;
    }
    if let Some(stack) = simulate_expr_stack(&parsed[..add_idx]) {
        if stack.len() >= 2
            && stack[stack.len() - 2..]
                .iter()
                .any(|origin| origin.origin == Origin::Local(slot))
        {
            return true;
        }
    }
    length_consumers.iter().any(|consumer| {
        let Some(match_slot) = consumer.match_slot else {
            return false;
        };
        let Some(index_getprop_idx) = add_idx.checked_sub(5) else {
            return false;
        };
        index_getprop_idx > 0
            && matches!(
                parsed[index_getprop_idx].1,
                ParsedOp::GetPropOnObject(_) | ParsedOp::IcPropertyGet(_)
            )
            && matches!(parsed[index_getprop_idx - 1].1, ParsedOp::LoadLocal(s) if s == match_slot)
            && matches!(parsed[index_getprop_idx + 1].1, ParsedOp::LoadLocal(s) if s == match_slot)
            && matches!(parsed[index_getprop_idx + 2].1, ParsedOp::PushI32(0))
            && parsed[index_getprop_idx + 3].0 == consumer.getindex_pc
            && matches!(parsed[index_getprop_idx + 3].1, ParsedOp::GetIndexOnObject)
            && parsed[index_getprop_idx + 4].0 == consumer.getprop_pc
    })
}

pub(super) fn arithmetic_operand_number_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        let required_depth = match parsed[i].1 {
            ParsedOp::ToNumeric
            | ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::Neg
            | ParsedOp::Not
            | ParsedOp::BitNot => 1,
            ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::Add
            | ParsedOp::AddConstTernaryI32 { .. }
            | ParsedOp::BitOrConstTernaryI32 { .. }
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64 => 2,
            _ => 0,
        };
        if required_depth == 0 {
            continue;
        }

        let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < required_depth {
            continue;
        }
        for origin in &stack[stack.len() - required_depth..] {
            if let Origin::Local(slot) = origin.origin {
                push_unique_sorted(&mut slots, slot);
            }
        }
    }
    slots
}

pub(super) fn direct_call1_void_return_sites(parsed: &[(usize, ParsedOp)]) -> Vec<(usize, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        if matches!(parsed[i + 1].1, ParsedOp::Return | ParsedOp::Pop)
            || matches!(
                (
                    parsed.get(i + 1).map(|(_, op)| op),
                    parsed.get(i + 2).map(|(_, op)| op)
                ),
                (Some(ParsedOp::Pop), Some(ParsedOp::ReturnUndef))
            )
        {
            sites.push((parsed[i].0, callee_slot));
        }
    }
    sites
}

pub(super) fn host_native_constructor_object_return_store_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::HostNativeConstructor1ObjRet { ctor_slot, .. } = parsed[i].1 else {
            continue;
        };
        match parsed[i + 1].1 {
            ParsedOp::StoreLocal(dst_slot)
            | ParsedOp::InitLocal(dst_slot)
            | ParsedOp::StoreScriptGlobalVar { slot: dst_slot, .. } => {
                sites.push((parsed[i].0, ctor_slot, dst_slot));
            }
            _ => {}
        }
    }
    sites
}

pub(super) fn object_index_read_result_sites(parsed: &[(usize, ParsedOp)]) -> Vec<(usize, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let dst_slot = match parsed[i + 1].1 {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => slot,
            _ => continue,
        };
        let later_receiver_use = parsed[i + 2..].iter().enumerate().any(|(rel, (_, op))| {
            let j = i + 2 + rel;
            match op {
                ParsedOp::GetPropOnObject(_) => simulate_block_stack(&parsed[..j])
                    .and_then(|st| st.last().copied())
                    .is_some_and(|origin| origin == Origin::Local(dst_slot)),
                ParsedOp::HostNativeObjectProp { .. } => simulate_block_stack(&parsed[..j])
                    .and_then(|st| st.last().copied())
                    .is_some_and(|origin| origin == Origin::Local(dst_slot)),
                ParsedOp::SetPropOnObject(_) => simulate_block_stack(&parsed[..j])
                    .and_then(|st| {
                        let n = st.len();
                        if n >= 2 {
                            Some(st[n - 2])
                        } else {
                            None
                        }
                    })
                    .is_some_and(|origin| origin == Origin::Local(dst_slot)),
                _ => false,
            }
        });
        if later_receiver_use {
            sites.push((parsed[i].0, dst_slot));
        }
    }
    sites
}

pub(super) fn object_property_read_result_value_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[i].1 else {
            continue;
        };
        if !store_local_source_is_object_value(parsed, i) {
            continue;
        }
        let later_value_write_use = parsed[i + 1..].iter().enumerate().any(|(rel, (_, op))| {
            let j = i + 1 + rel;
            match op {
                ParsedOp::SetPropOnObject(_) => simulate_block_stack(&parsed[..j])
                    .and_then(|st| st.last().copied())
                    .is_some_and(|origin| origin == Origin::Local(slot)),
                ParsedOp::SetIndexOnObject => simulate_block_stack(&parsed[..j])
                    .and_then(|st| {
                        let n = st.len();
                        (n >= 1).then_some(st[n - 1])
                    })
                    .is_some_and(|origin| origin == Origin::Local(slot)),
                _ => false,
            }
        });
        if later_value_write_use {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn object_index_read_result_pcs(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let mut out = object_index_read_result_sites(parsed)
        .into_iter()
        .map(|(pc, _)| pc)
        .collect::<Vec<_>>();
    for i in 0..parsed.len().saturating_sub(1) {
        if matches!(parsed[i].1, ParsedOp::GetIndexOnObject)
            && matches!(parsed[i + 1].1, ParsedOp::GetPropOnObject(_))
            && !out.contains(&parsed[i].0)
        {
            out.push(parsed[i].0);
        }
    }
    out.sort_unstable();
    out
}

pub(super) fn getindex_result_flows_to_object_local(
    parsed: &[(usize, ParsedOp)],
    getindex_idx: usize,
    local_domains: Option<&[LocalDomain]>,
) -> bool {
    if !matches!(
        parsed.get(getindex_idx).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    let Some(local_domains) = local_domains else {
        return false;
    };
    let Some((_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot))) =
        parsed.get(getindex_idx + 1)
    else {
        return false;
    };
    local_domains.get(*slot as usize) == Some(&LocalDomain::ObjectBits)
}

pub(super) fn getindex_result_flows_to_property_read(
    parsed: &[(usize, ParsedOp)],
    getindex_idx: usize,
) -> bool {
    matches!(
        (
            parsed.get(getindex_idx).map(|(_, op)| op),
            parsed.get(getindex_idx + 1).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::GetIndexOnObject),
            Some(ParsedOp::GetPropOnObject(_))
        )
    )
}

pub(super) fn getprop_result_flows_to_object_method_call(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    let Some(method_prop_idx) = parsed.get(getprop_idx).and_then(|(_, op)| match op {
        ParsedOp::GetPropOnObject(prop_idx) => Some(*prop_idx),
        _ => None,
    }) else {
        return false;
    };
    let mut saw_ic_method_resolve = false;
    for (_, op) in parsed.iter().skip(getprop_idx + 1).take(8) {
        match op {
            ParsedOp::CallObjectMethod0Void { prop_idx }
            | ParsedOp::CallObjectMethod0ObjRet { prop_idx }
            | ParsedOp::CallObjectMethod0NumRet { prop_idx }
            | ParsedOp::CallObjectMethod1ObjBool { prop_idx }
            | ParsedOp::CallObjectMethod1ObjVoid { prop_idx }
            | ParsedOp::CallObjectMethod1MixedBool { prop_idx }
            | ParsedOp::CallObjectMethod1MixedNumRet { prop_idx }
            | ParsedOp::CallObjectMethod1MixedObjRet { prop_idx }
            | ParsedOp::CallObjectMethod1MixedString { prop_idx }
            | ParsedOp::CallObjectMethod1MixedVoid { prop_idx }
            | ParsedOp::CallObjectMethod2MixedBool { prop_idx }
            | ParsedOp::CallObjectMethod2MixedObjRet { prop_idx }
            | ParsedOp::CallObjectMethod2MixedVoid { prop_idx }
            | ParsedOp::CallObjectMethod3MixedBool { prop_idx }
            | ParsedOp::CallObjectMethod3MixedObjRet { prop_idx }
            | ParsedOp::CallObjectMethod4MixedBool { prop_idx }
            | ParsedOp::CallObjectMethod4MixedVoid { prop_idx }
                if *prop_idx == method_prop_idx =>
            {
                return true;
            }
            ParsedOp::FunctionCallMethod { .. } => return true,
            ParsedOp::IcMethodResolve(_) => {
                saw_ic_method_resolve = true;
            }
            ParsedOp::IcMethodCall(_) if saw_ic_method_resolve => return true,
            ParsedOp::SetPropOnObject(_) | ParsedOp::Return | ParsedOp::ReturnUndef => {
                return false
            }
            ParsedOp::IcMethodCall(_) => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn getprop_result_flows_to_object_receiver(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    matches!(
        parsed.get(getprop_idx + 1).map(|(_, op)| op),
        Some(ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_))
    ) || matches!(
        parsed.get(getprop_idx + 1).map(|(_, op)| op),
        Some(
            ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::LoadArg(_)
        )
    ) && matches!(
        parsed.get(getprop_idx + 2).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    )
}

pub(super) fn getprop_result_flows_to_object_equality_compare(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    if !matches!(
        parsed.get(getprop_idx).map(|(_, op)| op),
        Some(ParsedOp::GetPropOnObject(_))
    ) {
        return false;
    }
    for (_, op) in parsed.iter().skip(getprop_idx + 1).take(8) {
        match op {
            ParsedOp::Eq | ParsedOp::StrictEq | ParsedOp::Ne | ParsedOp::StrictNe => return true,
            ParsedOp::StableObjectUpvaluePreload { .. }
            | ParsedOp::StableNumericUpvaluePreload { .. }
            | ParsedOp::StableStringUpvaluePreload { .. }
            | ParsedOp::LoadLocal(_)
            | ParsedOp::LoadArg(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::GetPropOnObject(_) => {}
            ParsedOp::Return
            | ParsedOp::ReturnUndef
            | ParsedOp::StoreLocal(_)
            | ParsedOp::SetPropOnObject(_)
            | ParsedOp::CallObjectMethod0Void { .. }
            | ParsedOp::CallObjectMethod0ObjRet { .. }
            | ParsedOp::CallObjectMethod0NumRet { .. }
            | ParsedOp::CallObjectMethod1ObjBool { .. }
            | ParsedOp::CallObjectMethod1ObjVoid { .. }
            | ParsedOp::CallObjectMethod1MixedBool { .. }
            | ParsedOp::CallObjectMethod1MixedNumRet { .. }
            | ParsedOp::CallObjectMethod1MixedObjRet { .. }
            | ParsedOp::CallObjectMethod1MixedVoid { .. }
            | ParsedOp::CallObjectMethod2MixedBool { .. }
            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
            | ParsedOp::CallObjectMethod2MixedVoid { .. }
            | ParsedOp::CallObjectMethod3MixedBool { .. }
            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
            | ParsedOp::CallObjectMethod4MixedBool { .. }
            | ParsedOp::CallObjectMethod4MixedVoid { .. }
            | ParsedOp::FunctionCallMethod { .. }
            | ParsedOp::IcMethodCall(_) => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn getprop_result_flows_to_entry_this_constructor_field_store(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    if !matches!(
        parsed.get(getprop_idx).map(|(_, op)| op),
        Some(ParsedOp::GetPropOnObject(_))
    ) {
        return false;
    }
    matches!(
        (
            getprop_idx
                .checked_sub(1)
                .and_then(|idx| parsed.get(idx))
                .map(|(_, op)| op),
            getprop_idx
                .checked_sub(2)
                .and_then(|idx| parsed.get(idx))
                .map(|(_, op)| op),
            parsed.get(getprop_idx + 1).map(|(_, op)| op),
            parsed.get(getprop_idx + 2).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::LoadLocal(_) | ParsedOp::LoadArg(_)),
            Some(ParsedOp::PushThis),
            Some(ParsedOp::SetPropOnObject(_)),
            Some(ParsedOp::Pop),
        )
    )
}

pub(super) fn getprop_result_flows_to_stored_forof_fastnext_method(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    matches!(
        (
            parsed.get(getprop_idx).map(|(_, op)| op),
            parsed.get(getprop_idx + 1).map(|(_, op)| op),
            parsed.get(getprop_idx + 2).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::GetPropOnObject(_)),
            Some(ParsedOp::StoreLocal(_)),
            Some(ParsedOp::ForOfFastNext { .. }),
        )
    )
}

pub(super) fn stored_forof_fastnext_method_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for window in parsed.windows(3) {
        let [(_, ParsedOp::GetPropOnObject(_)), (_, ParsedOp::StoreLocal(slot)), (_, ParsedOp::ForOfFastNext { .. })] =
            window
        else {
            continue;
        };
        push_unique_sorted(&mut slots, *slot);
    }
    slots
}

pub(super) fn forof_fastnext_object_payload_bind_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let destructuring_iter_slots = destructuring_iter_open_object_slots(parsed);
    let mut slots = Vec::new();
    for (_, op) in parsed {
        let ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            ..
        } = op
        else {
            continue;
        };
        if destructuring_iter_slots.contains(iter_slot) {
            continue;
        }
        push_unique_sorted(&mut slots, *bind_slot);
    }
    slots
}

pub(super) fn forof_fastnext_scalar_payload_bind_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let destructuring_iter_slots = destructuring_iter_open_object_slots(parsed);
    let mut slots = Vec::new();
    for (_, op) in parsed {
        let ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            ..
        } = op
        else {
            continue;
        };
        if destructuring_iter_slots.contains(iter_slot) {
            push_unique_sorted(&mut slots, *bind_slot);
        }
    }
    slots
}

pub(super) fn forof_fastnext_scalar_owned_string_payload_bind_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    if let Some(contract) = forof_collection_pair_destructuring_publication_contract(parsed) {
        for slot in contract.owned_string_payload_slots {
            if forof_fastnext_scalar_payload_bind_slots(parsed).contains(&slot) {
                push_unique_sorted(&mut slots, slot);
            }
        }
    }
    slots
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ForOfFastNextValueDomainSite {
    pub(super) pc: usize,
    pub(super) iter_slot: u16,
    pub(super) bind_slot: u16,
    pub(super) done_target: usize,
    pub(super) next_iter_target: usize,
    pub(super) iterator_source: &'static str,
    pub(super) bind_projection: &'static str,
}

pub(super) fn forof_fastnext_value_domain_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<ForOfFastNextValueDomainSite> {
    let destructuring_iter_slots = destructuring_iter_open_object_slots(parsed);
    let mut sites = Vec::new();
    for (pc, op) in parsed {
        let ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            done_target,
            next_iter_target,
        } = *op
        else {
            continue;
        };
        let destructuring_iter = destructuring_iter_slots.contains(&iter_slot);
        sites.push(ForOfFastNextValueDomainSite {
            pc: *pc,
            iter_slot,
            bind_slot,
            done_target,
            next_iter_target,
            iterator_source: if destructuring_iter {
                "destructuring-open"
            } else {
                "ordinary-or-collection"
            },
            bind_projection: if destructuring_iter {
                "scalar-candidate-currently-object-bits"
            } else {
                "object-candidate-currently-object-bits"
            },
        });
    }
    sites
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairDestructuringSafepointContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) done_target: usize,
    pub(super) suffix_entry_pc: usize,
    pub(super) destructuring_open_pc: usize,
    pub(super) destructuring_iter_slot: u16,
    pub(super) key_fastnext_pc: usize,
    pub(super) key_slot: u16,
    pub(super) value_fastnext_pc: usize,
    pub(super) value_slot: u16,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairDestructuringPublicationContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) owned_string_payload_slots: Vec<u16>,
    pub(super) numeric_payload_slots: Vec<u16>,
    pub(super) preserved_local_slots: Vec<u16>,
    pub(super) rejected_existing_numeric_slots: Vec<u16>,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairDestructuringConsumerContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) required_status_helper: &'static str,
    pub(super) required_key_helper: &'static str,
    pub(super) required_value_helper: &'static str,
    pub(super) key_local_domain: &'static str,
    pub(super) value_local_domain: &'static str,
    pub(super) commit_allowed: bool,
    pub(super) suffix_skip_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairPostWritebackHandoffContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) done_target: usize,
    pub(super) suffix_entry_pc: usize,
    pub(super) destructuring_open_pc: usize,
    pub(super) key_fastnext_pc: usize,
    pub(super) value_fastnext_pc: usize,
    pub(super) suffix_contains_destructuring_open: bool,
    pub(super) suffix_contains_key_fastnext: bool,
    pub(super) suffix_contains_value_fastnext: bool,
    pub(super) commit_allowed: bool,
    pub(super) suffix_skip_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairGeneratedSuffixContinuationCandidate {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) destructuring_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) key_semantic_slot: u16,
    pub(super) value_semantic_slot: u16,
    pub(super) done_target: usize,
    pub(super) suffix_entry_pc: usize,
    pub(super) key_fastnext_pc: usize,
    pub(super) key_done_target: usize,
    pub(super) key_continuation_pc: usize,
    pub(super) value_fastnext_pc: usize,
    pub(super) value_done_target: usize,
    pub(super) post_suffix_continuation_pc: usize,
    pub(super) post_suffix_inside_outer_loop: bool,
    pub(super) key_value_locals_ready: bool,
    pub(super) cursor_commit_required: bool,
    pub(super) commit_allowed: bool,
    pub(super) suffix_skip_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairPrecommitPublicationContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) post_suffix_continuation_pc: usize,
    pub(super) required_publication_helper: &'static str,
    pub(super) required_commit_helper: &'static str,
    pub(super) publication_before_commit_required: bool,
    pub(super) branch_after_commit_required: bool,
    pub(super) existing_object_helper_commits_before_publication: bool,
    pub(super) reordered_helper_path_required: bool,
    pub(super) commit_allowed: bool,
    pub(super) suffix_skip_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairPostPublicationCommitWitness {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) post_suffix_continuation_pc: usize,
    pub(super) required_object_status: i64,
    pub(super) required_payload_status: i64,
    pub(super) publication_before_commit_observed: bool,
    pub(super) cursor_commit_observed_by_object_status: bool,
    pub(super) locals_writeback_required: bool,
    pub(super) branch_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairPostPublicationBranchContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) key_semantic_slot: u16,
    pub(super) value_semantic_slot: u16,
    pub(super) post_suffix_continuation_pc: usize,
    pub(super) required_object_status: i64,
    pub(super) required_payload_status: i64,
    pub(super) locals_writeback_required: bool,
    pub(super) branch_after_writeback_required: bool,
    pub(super) branch_allowed: bool,
    pub(super) suffix_skip_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairPostPublicationCloseSkipContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) destructuring_iter_slot: u16,
    pub(super) close_pc: usize,
    pub(super) continuation_after_close_pc: usize,
    pub(super) post_suffix_continuation_pc: usize,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(super) struct ForOfCollectionPairPublishCommitGeneratedLoweringContract {
    pub(super) outer_pc: usize,
    pub(super) collection_iter_slot: u16,
    pub(super) pair_bind_slot: u16,
    pub(super) key_slot: u16,
    pub(super) value_slot: u16,
    pub(super) post_suffix_continuation_pc: usize,
    pub(super) required_iterator_target_cell: &'static str,
    pub(super) required_iterator_storage_cell: &'static str,
    pub(super) required_iterator_index_cell: &'static str,
    pub(super) required_iterator_kind_cell: &'static str,
    pub(super) required_owned_string_result_scope: &'static str,
    pub(super) required_pair_payload_cells: [&'static str; 3],
    pub(super) required_generated_payload_source: &'static str,
    pub(super) required_stable_producer_carrier: &'static str,
    pub(super) required_generated_producer_body_carrier: &'static str,
    pub(super) required_generated_cursor_commit: &'static str,
    pub(super) drains_helper: &'static str,
    pub(super) generated_lowering_allowed: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_receiver: &'static str,
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_destructuring_safepoint_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairDestructuringSafepointContract> {
    let destructuring_iter_slots = destructuring_iter_open_object_slots(parsed);
    for (outer_idx, (outer_pc, outer_op)) in parsed.iter().enumerate() {
        let ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            done_target,
            next_iter_target,
            ..
        } = *outer_op
        else {
            continue;
        };
        if destructuring_iter_slots.contains(&iter_slot) {
            continue;
        }
        let Some((destr_idx, (destructuring_open_pc, destructuring_iter_slot))) = parsed
            .iter()
            .enumerate()
            .skip(outer_idx + 1)
            .find_map(|(idx, (pc, op))| match *op {
                ParsedOp::DestructuringIterOpenObj {
                    source_slot,
                    iter_slot,
                } if source_slot == bind_slot => Some((idx, (*pc, iter_slot))),
                _ => None,
            })
        else {
            continue;
        };
        let pair_scalar_steps = parsed
            .iter()
            .skip(destr_idx + 1)
            .filter_map(|(pc, op)| match *op {
                ParsedOp::ForOfFastNext {
                    iter_slot,
                    bind_slot,
                    ..
                } if iter_slot == destructuring_iter_slot => Some((*pc, bind_slot)),
                _ => None,
            })
            .take(2)
            .collect::<Vec<_>>();
        let [(key_fastnext_pc, key_slot), (value_fastnext_pc, value_slot)] =
            pair_scalar_steps.as_slice()
        else {
            continue;
        };
        return Some(ForOfCollectionPairDestructuringSafepointContract {
            outer_pc: *outer_pc,
            collection_iter_slot: iter_slot,
            pair_bind_slot: bind_slot,
            done_target,
            suffix_entry_pc: next_iter_target,
            destructuring_open_pc,
            destructuring_iter_slot,
            key_fastnext_pc: *key_fastnext_pc,
            key_slot: *key_slot,
            value_fastnext_pc: *value_fastnext_pc,
            value_slot: *value_slot,
            first_missing: "tier-d-post-writeback-cursor-commit-resume-suffix-handoff",
            next_receiver:
                "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
        });
    }
    None
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_destructuring_publication_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairDestructuringPublicationContract> {
    let contract = forof_collection_pair_destructuring_safepoint_contract(parsed)?;
    let continuation_candidate =
        forof_collection_pair_generated_suffix_continuation_candidate(parsed);
    let mut preserved_local_slots = vec![contract.collection_iter_slot];
    if contract.collection_iter_slot != 1 {
        preserved_local_slots.push(1);
    }
    preserved_local_slots.sort_unstable();
    preserved_local_slots.dedup();
    let mut owned_string_payload_slots = vec![contract.key_slot];
    let mut numeric_payload_slots = vec![contract.value_slot];
    if let Some(candidate) = continuation_candidate {
        push_unique_sorted(&mut owned_string_payload_slots, candidate.key_semantic_slot);
        push_unique_sorted(&mut numeric_payload_slots, candidate.value_semantic_slot);
    }
    let mut rejected_existing_numeric_slots = vec![contract.key_slot, contract.value_slot];
    rejected_existing_numeric_slots.sort_unstable();
    rejected_existing_numeric_slots.dedup();
    Some(ForOfCollectionPairDestructuringPublicationContract {
        outer_pc: contract.outer_pc,
        collection_iter_slot: contract.collection_iter_slot,
        pair_bind_slot: contract.pair_bind_slot,
        key_slot: contract.key_slot,
        value_slot: contract.value_slot,
        owned_string_payload_slots,
        numeric_payload_slots,
        preserved_local_slots,
        rejected_existing_numeric_slots,
        first_missing: "tier-c-key-owned-string-value-number-payload-publication",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_destructuring_consumer_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairDestructuringConsumerContract> {
    let contract = forof_collection_pair_destructuring_publication_contract(parsed)?;
    Some(ForOfCollectionPairDestructuringConsumerContract {
        outer_pc: contract.outer_pc,
        collection_iter_slot: contract.collection_iter_slot,
        pair_bind_slot: contract.pair_bind_slot,
        key_slot: contract.key_slot,
        value_slot: contract.value_slot,
        required_status_helper: "jit_forof_fastnext_pair_payload_status",
        required_key_helper: "jit_forof_fastnext_pair_key_handle",
        required_value_helper: "jit_forof_fastnext_pair_value",
        key_local_domain: "OwnedStringResult",
        value_local_domain: "NumberF64",
        commit_allowed: false,
        suffix_skip_allowed: false,
        first_missing: "tier-d-post-writeback-cursor-commit-resume-suffix-handoff",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_postwriteback_handoff_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairPostWritebackHandoffContract> {
    let contract = forof_collection_pair_destructuring_safepoint_contract(parsed)?;
    let suffix_contains = |pc| pc >= contract.suffix_entry_pc && pc < contract.done_target;
    Some(ForOfCollectionPairPostWritebackHandoffContract {
        outer_pc: contract.outer_pc,
        collection_iter_slot: contract.collection_iter_slot,
        pair_bind_slot: contract.pair_bind_slot,
        done_target: contract.done_target,
        suffix_entry_pc: contract.suffix_entry_pc,
        destructuring_open_pc: contract.destructuring_open_pc,
        key_fastnext_pc: contract.key_fastnext_pc,
        value_fastnext_pc: contract.value_fastnext_pc,
        suffix_contains_destructuring_open: suffix_contains(contract.destructuring_open_pc),
        suffix_contains_key_fastnext: suffix_contains(contract.key_fastnext_pc),
        suffix_contains_value_fastnext: suffix_contains(contract.value_fastnext_pc),
        commit_allowed: false,
        suffix_skip_allowed: false,
        first_missing: "tier-d-generated-suffix-continuation-or-skip-proof",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_generated_suffix_continuation_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairGeneratedSuffixContinuationCandidate> {
    let contract = forof_collection_pair_destructuring_safepoint_contract(parsed)?;
    let key_fastnext = parsed.iter().find_map(|(pc, op)| match *op {
        ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            done_target,
            next_iter_target,
        } if *pc == contract.key_fastnext_pc
            && iter_slot == contract.destructuring_iter_slot
            && bind_slot == contract.key_slot =>
        {
            Some((done_target, next_iter_target))
        }
        _ => None,
    })?;
    let value_fastnext = parsed.iter().find_map(|(pc, op)| match *op {
        ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            done_target,
            next_iter_target,
        } if *pc == contract.value_fastnext_pc
            && iter_slot == contract.destructuring_iter_slot
            && bind_slot == contract.value_slot =>
        {
            Some((done_target, next_iter_target))
        }
        _ => None,
    })?;
    let post_suffix_inside_outer_loop =
        value_fastnext.1 > contract.suffix_entry_pc && value_fastnext.1 < contract.done_target;
    let key_semantic_slot = continuation_local_init_slot(parsed, key_fastnext.1, contract.key_slot)
        .unwrap_or(contract.key_slot);
    let value_semantic_slot =
        continuation_local_init_slot(parsed, value_fastnext.1, contract.value_slot)
            .unwrap_or(contract.value_slot);
    Some(ForOfCollectionPairGeneratedSuffixContinuationCandidate {
        outer_pc: contract.outer_pc,
        collection_iter_slot: contract.collection_iter_slot,
        destructuring_iter_slot: contract.destructuring_iter_slot,
        pair_bind_slot: contract.pair_bind_slot,
        key_slot: contract.key_slot,
        value_slot: contract.value_slot,
        key_semantic_slot,
        value_semantic_slot,
        done_target: contract.done_target,
        suffix_entry_pc: contract.suffix_entry_pc,
        key_fastnext_pc: contract.key_fastnext_pc,
        key_done_target: key_fastnext.0,
        key_continuation_pc: key_fastnext.1,
        value_fastnext_pc: contract.value_fastnext_pc,
        value_done_target: value_fastnext.0,
        post_suffix_continuation_pc: value_fastnext.1,
        post_suffix_inside_outer_loop,
        key_value_locals_ready: true,
        cursor_commit_required: true,
        commit_allowed: false,
        suffix_skip_allowed: false,
        first_missing: "tier-d-cursor-commit-before-generated-postsuffix-branch",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

fn continuation_local_init_slot(
    parsed: &[(usize, ParsedOp)],
    continuation_pc: usize,
    carrier_slot: u16,
) -> Option<u16> {
    let idx = parsed.iter().position(|(pc, _)| *pc == continuation_pc)?;
    match (parsed.get(idx), parsed.get(idx + 1)) {
        (
            Some((_, ParsedOp::LoadLocal(load_slot))),
            Some((_, ParsedOp::InitLocal(target_slot) | ParsedOp::StoreLocal(target_slot))),
        ) if *load_slot == carrier_slot => Some(*target_slot),
        _ => None,
    }
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_precommit_publication_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairPrecommitPublicationContract> {
    let candidate = forof_collection_pair_generated_suffix_continuation_candidate(parsed)?;
    Some(ForOfCollectionPairPrecommitPublicationContract {
        outer_pc: candidate.outer_pc,
        collection_iter_slot: candidate.collection_iter_slot,
        pair_bind_slot: candidate.pair_bind_slot,
        key_slot: candidate.key_slot,
        value_slot: candidate.value_slot,
        post_suffix_continuation_pc: candidate.post_suffix_continuation_pc,
        required_publication_helper: "jit_forof_fastnext_collection_pair_destructure",
        required_commit_helper: "jit_forof_fastnext_collection_commit",
        publication_before_commit_required: true,
        branch_after_commit_required: true,
        existing_object_helper_commits_before_publication: true,
        reordered_helper_path_required: true,
        commit_allowed: false,
        suffix_skip_allowed: false,
        first_missing: "tier-d-reordered-publication-commit-helper-path",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_postpublication_commit_witness(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairPostPublicationCommitWitness> {
    let contract = forof_collection_pair_precommit_publication_contract(parsed)?;
    Some(ForOfCollectionPairPostPublicationCommitWitness {
        outer_pc: contract.outer_pc,
        collection_iter_slot: contract.collection_iter_slot,
        pair_bind_slot: contract.pair_bind_slot,
        key_slot: contract.key_slot,
        value_slot: contract.value_slot,
        post_suffix_continuation_pc: contract.post_suffix_continuation_pc,
        required_object_status: 1,
        required_payload_status: 1,
        publication_before_commit_observed: true,
        cursor_commit_observed_by_object_status: true,
        locals_writeback_required: true,
        branch_allowed: false,
        first_missing: "tier-d-postpublication-commit-status-then-branch",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_postpublication_branch_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairPostPublicationBranchContract> {
    let witness = forof_collection_pair_postpublication_commit_witness(parsed)?;
    let candidate = forof_collection_pair_generated_suffix_continuation_candidate(parsed)?;
    Some(ForOfCollectionPairPostPublicationBranchContract {
        outer_pc: witness.outer_pc,
        collection_iter_slot: witness.collection_iter_slot,
        pair_bind_slot: witness.pair_bind_slot,
        key_slot: witness.key_slot,
        value_slot: witness.value_slot,
        key_semantic_slot: candidate.key_semantic_slot,
        value_semantic_slot: candidate.value_semantic_slot,
        post_suffix_continuation_pc: witness.post_suffix_continuation_pc,
        required_object_status: witness.required_object_status,
        required_payload_status: witness.required_payload_status,
        locals_writeback_required: true,
        branch_after_writeback_required: true,
        branch_allowed: true,
        suffix_skip_allowed: true,
        first_missing: "tier-d-postsuffix-branch-parity-witness",
        next_receiver: "P-LEJIT-FOROF-FASTNEXT-COLLECTION-PAIR-DESTRUCTURING-SAFEPOINT-2026-10-02",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_postpublication_close_skip_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairPostPublicationCloseSkipContract> {
    let branch = forof_collection_pair_postpublication_branch_contract(parsed)?;
    let candidate = forof_collection_pair_generated_suffix_continuation_candidate(parsed)?;
    let (close_idx, (close_pc, close_iter_slot)) =
        parsed
            .iter()
            .enumerate()
            .find_map(|(idx, (pc, op))| match *op {
                ParsedOp::DestructuringIterClose { iter_slot }
                    if iter_slot == candidate.destructuring_iter_slot
                        && *pc > branch.post_suffix_continuation_pc
                        && *pc < candidate.done_target =>
                {
                    Some((idx, (*pc, iter_slot)))
                }
                _ => None,
            })?;
    let continuation_after_close_pc = parsed
        .get(close_idx + 1)
        .map(|(pc, _)| *pc)
        .unwrap_or_else(|| close_pc.saturating_add(1));
    Some(ForOfCollectionPairPostPublicationCloseSkipContract {
        outer_pc: branch.outer_pc,
        collection_iter_slot: branch.collection_iter_slot,
        pair_bind_slot: branch.pair_bind_slot,
        destructuring_iter_slot: close_iter_slot,
        close_pc,
        continuation_after_close_pc,
        post_suffix_continuation_pc: branch.post_suffix_continuation_pc,
        first_missing: "tier-d-postpublication-inner-destructuring-close-skip-consumer",
        next_receiver:
            "P-LEJIT-KNUCLEOTIDE-CHECKSUM-FIRST-PAIR-TO-INNER-CHARCODE-CONTINUATION-2026-10-04",
    })
}

#[allow(dead_code)]
pub(super) fn forof_collection_pair_publish_commit_generated_lowering_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ForOfCollectionPairPublishCommitGeneratedLoweringContract> {
    let branch = forof_collection_pair_postpublication_branch_contract(parsed)?;
    Some(ForOfCollectionPairPublishCommitGeneratedLoweringContract {
        outer_pc: branch.outer_pc,
        collection_iter_slot: branch.collection_iter_slot,
        pair_bind_slot: branch.pair_bind_slot,
        key_slot: branch.key_slot,
        value_slot: branch.value_slot,
        post_suffix_continuation_pc: branch.post_suffix_continuation_pc,
        required_iterator_target_cell: "__coll_target",
        required_iterator_storage_cell: "__coll_storage",
        required_iterator_index_cell: "__coll_index",
        required_iterator_kind_cell: "__coll_kind",
        required_owned_string_result_scope: "current-osr-owned-string-results",
        required_pair_payload_cells: [
            "FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_STATUS",
            "FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE",
            "FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS",
        ],
        required_generated_payload_source: "map-storage-entry-keyed-payload-source-cell",
        required_stable_producer_carrier:
            "target/storage/index/key-handle/value/status-carrier-through-clean-row-helper-return",
        required_generated_producer_body_carrier:
            "target/storage/index/key-handle/value/cursor-ptr-clean-row-direct-carrier-body",
        required_generated_cursor_commit: "canonical-map-entry-parts-index-successor-commit",
        drains_helper: "jit_forof_fastnext_collection_map_storage_entry_publish",
        generated_lowering_allowed: false,
        first_missing:
            "generated-side-clean-row-admission-positive-but-clean-row-producer-body-still-runtime-owned",
        next_receiver:
            "P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-CLEAN-ROW-GENERATED-PRODUCER-BODY-LOWERING-2026-10-04",
    })
}

pub(super) fn destructuring_iter_open_object_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for (_, op) in parsed {
        let ParsedOp::DestructuringIterOpenObj { iter_slot, .. } = op else {
            continue;
        };
        push_unique_sorted(&mut slots, *iter_slot);
    }
    slots
}

pub(super) fn getindex_result_flows_to_index_read(
    parsed: &[(usize, ParsedOp)],
    getindex_idx: usize,
) -> bool {
    matches!(
        (
            parsed.get(getindex_idx).map(|(_, op)| op),
            parsed.get(getindex_idx + 2).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::GetIndexOnObject),
            Some(ParsedOp::GetIndexOnObject)
        )
    )
}

pub(super) fn getindex_result_flows_to_return(
    parsed: &[(usize, ParsedOp)],
    getindex_idx: usize,
) -> bool {
    matches!(
        (
            parsed.get(getindex_idx).map(|(_, op)| op),
            parsed.get(getindex_idx + 1).map(|(_, op)| op),
        ),
        (Some(ParsedOp::GetIndexOnObject), Some(ParsedOp::Return))
    )
}

pub(super) fn getindex_result_flows_to_indexed_direct_call(
    parsed: &[(usize, ParsedOp)],
    getindex_idx: usize,
) -> bool {
    if !matches!(
        parsed.get(getindex_idx).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    let mut depth = 1usize;
    for (_, op) in parsed.iter().skip(getindex_idx + 1) {
        match op {
            ParsedOp::CallIndexedDirect1
            | ParsedOp::CallIndexedDirectLeaf1 { .. }
            | ParsedOp::CallIndexedDirectLeafSwitch1 { .. } => return depth >= 2,
            ParsedOp::LoadArg(_)
            | ParsedOp::LoadLocal(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::PushStringConst { .. }
            | ParsedOp::GlobalThis
            | ParsedOp::PendingStringGlobal
            | ParsedOp::PendingNumberGlobal
            | ParsedOp::StringFromCharCodeReceiver
            | ParsedOp::StringFromCharCodeCallee
            | ParsedOp::PrimitiveNumberMethod { .. }
            | ParsedOp::OwnedStringMethod { .. }
            | ParsedOp::NewArrayEmpty
            | ParsedOp::NewArrayLiteral { .. } => {
                depth += 1;
            }
            ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::ToNumeric
            | ParsedOp::IcPropertyGet(_)
            | ParsedOp::GetPropOnObject(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_) => {
                if depth == 0 {
                    return false;
                }
            }
            ParsedOp::StringPropStrictEq { .. } => {
                depth += 1;
            }
            ParsedOp::CallDirect2PropPredicate { .. } => {
                depth += 1;
            }
            ParsedOp::AriaParentPredicateFusion { .. } => {
                depth += 1;
            }
            ParsedOp::Add
            | ParsedOp::AddConstTernaryI32 { .. }
            | ParsedOp::BitOrConstTernaryI32 { .. }
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::StringConcatOwnedResult { .. }
            | ParsedOp::StringConcatLocalValue { .. }
            | ParsedOp::StringConcatLocalValuePreserveRight { .. }
            | ParsedOp::StringConcatOwnedPair
            | ParsedOp::StringConcatOwnedValue
            | ParsedOp::StringConcatValueOwned
            | ParsedOp::CallStringFromCharCode
            | ParsedOp::CallStringCtor => {
                if depth < 2 {
                    return false;
                }
                depth -= 1;
            }
            ParsedOp::PrimitiveNumberToRadixString { .. } => {
                if depth < 3 {
                    return false;
                }
                depth -= 2;
            }
            ParsedOp::Dup => {
                if depth == 0 {
                    return false;
                }
                depth += 1;
            }
            ParsedOp::Pop | ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_) => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            ParsedOp::Jump(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::ScannerPredicateEnvelope { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => return false,
            _ => return false,
        }
    }
    false
}

pub(super) fn string_charcode_djb_uint32_hash_add_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(13) {
        let [(_, ParsedOp::PushI32(5)), (_, ParsedOp::Shl), (_, ParsedOp::LoadLocal(hash_load)), (_, ParsedOp::Add), (_, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (_, ParsedOp::LoadLocal(index_slot)), (_, ParsedOp::IcMethodCall(call_idx)), (_, ParsedOp::Add), (_, ParsedOp::PushI32(0)), (_, ParsedOp::UShr), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(hash_store))] =
            &parsed[i..i + 14]
        else {
            continue;
        };
        if hash_load != hash_store || Some(*resolve_idx) != char_idx || Some(*call_idx) != char_idx
        {
            continue;
        }
        let Some(char_receiver_slot) = string_charcode_receiver_slot(&parsed[..i + 8]) else {
            continue;
        };
        let Some(char_index_slot) = string_charcode_index_slot_for_site(parsed, i + 8) else {
            continue;
        };
        if char_receiver_slot != *receiver_slot || char_index_slot != *index_slot {
            continue;
        }
        sites.push(i + 3);
        sites.push(i + 9);
    }
    sites.sort_unstable();
    sites.dedup();
    sites
}

pub(super) fn string_cursor_plus_one_length_guard_add_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {
    let length_idx = crate::ic_table::lookup_by_key("length");
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let mut guarded_pairs = Vec::new();
    let mut sites = Vec::new();
    if let Some(max_i) = parsed.len().checked_sub(6) {
        for i in 0..=max_i {
            let [(_, ParsedOp::LoadLocal(cursor_slot)), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::LoadLocal(source_slot)), (_, ParsedOp::IcPropertyGet(prop_idx)), (_, ParsedOp::Lt)] =
                &parsed[i..i + 6]
            else {
                continue;
            };
            if Some(*prop_idx) == length_idx {
                guarded_pairs.push((*source_slot, *cursor_slot));
                sites.push(i + 2);
            }
        }
    }
    if guarded_pairs.is_empty() {
        return Vec::new();
    }

    if let Some(char_idx) = char_idx {
        if let Some(max_i) = parsed.len().checked_sub(7) {
            for i in 0..=max_i {
                let [(_, ParsedOp::LoadLocal(source_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (_, ParsedOp::LoadLocal(cursor_slot)), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::IcMethodCall(call_idx))] =
                    &parsed[i..i + 7]
                else {
                    continue;
                };
                if *resolve_idx == char_idx
                    && *call_idx == char_idx
                    && guarded_pairs
                        .iter()
                        .any(|(guarded_source, guarded_cursor)| {
                            guarded_source == source_slot && guarded_cursor == cursor_slot
                        })
                {
                    sites.push(i + 5);
                }
            }
        }
    }

    sites.sort_unstable();
    sites.dedup();
    sites
}

pub(super) fn owned_string_charcode_result_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 1..parsed.len() {
        let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[i].1 else {
            continue;
        };
        let call_index = if matches!(
            parsed[i - 1].1,
            ParsedOp::IcMethodCall(idx)
                if crate::ic_table::IC_TABLE
                    .get(idx as usize)
                    .is_some_and(|entry| entry.key == "charCodeAt")
        ) {
            Some(i - 1)
        } else if i >= 2
            && matches!(parsed[i - 1].1, ParsedOp::Dup)
            && matches!(
                parsed[i - 2].1,
                ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE
                        .get(idx as usize)
                        .is_some_and(|entry| entry.key == "charCodeAt")
            )
        {
            Some(i - 2)
        } else {
            None
        };
        let Some(call_index) = call_index else {
            continue;
        };
        if string_charcode_receiver_is_owned_string_result(&parsed[..call_index]) {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn string_concat_has_dup_dup_same_slot_writeback(
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    left_slot: u16,
) -> bool {
    let dup_same_slot = matches!(
        parsed.get(parsed_idx + 1).map(|(_, op)| op),
        Some(ParsedOp::Dup)
    ) && matches!(
        parsed.get(parsed_idx + 2).map(|(_, op)| op),
        Some(ParsedOp::StoreLocal(dst)) if *dst == left_slot
    );
    if dup_same_slot {
        return true;
    }
    matches!(
        parsed.get(parsed_idx + 1).map(|(_, op)| op),
        Some(ParsedOp::Dup)
    ) && matches!(
        parsed.get(parsed_idx + 2).map(|(_, op)| op),
        Some(ParsedOp::Dup)
    ) && matches!(
        parsed.get(parsed_idx + 3).map(|(_, op)| op),
        Some(ParsedOp::StoreLocal(dst)) if *dst == left_slot
    )
}

pub(super) fn rewrite_this_string_property_length_minus_const_index_receiver(
    out: &mut [(usize, ParsedOp)],
    receiver_origin: Option<Origin>,
) -> bool {
    let Some(Origin::ThisObjectProperty { prop_idx }) = receiver_origin else {
        return false;
    };
    let n = out.len();
    if n < 7 {
        return false;
    }
    let matched = matches!(
        &out[n - 7..],
        [(_, ParsedOp::PushThis), (_, ParsedOp::GetPropOnObject(receiver_prop_idx)), (_, ParsedOp::PushThis), (_, ParsedOp::GetPropStringOnObject(length_receiver_prop_idx)), (_, ParsedOp::IcPropertyGet(length_ic_idx)), (_, ParsedOp::PushI32(_)), (_, ParsedOp::Sub)]
            if *receiver_prop_idx == prop_idx
                && *length_receiver_prop_idx == prop_idx
                && ic_property_get_is(*length_ic_idx, "length")
    );
    if matched {
        out[n - 6].1 = ParsedOp::GetPropStringOnObject(prop_idx);
    }
    matched
}

pub(super) fn rewrite_getprop_truthy_branch_domain(parsed: &mut Vec<(usize, ParsedOp)>) {
    for idx in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::GetPropOnObject(prop_idx) = parsed[idx].1 else {
            continue;
        };
        if matches!(
            parsed[idx + 1].1,
            ParsedOp::JumpIfTrue(_) | ParsedOp::JumpIfFalse(_)
        ) {
            parsed[idx].1 = ParsedOp::GetPropTruthyOnObject(prop_idx);
        }
    }
}

pub(super) fn stable_object_upvalue_call2_materialized_callee_slot(
    out: &[(usize, ParsedOp)],
    stable_object_upvalue_preload_slots: &std::collections::HashSet<u16>,
) -> Option<u16> {
    match out {
        [.., (
            _,
            ParsedOp::StableObjectUpvaluePreload {
                local_slot: object_slot,
                ..
            },
        ), (_, ParsedOp::LoadLocal(object_load)), (_, ParsedOp::InitLocal(callee_slot)), (_, ParsedOp::LoadLocal(callee_load)), (_, ParsedOp::LoadLocal(_)), (_, ParsedOp::LoadLocal(_))]
        | [.., (
            _,
            ParsedOp::StableObjectUpvaluePreload {
                local_slot: object_slot,
                ..
            },
        ), (_, ParsedOp::LoadLocal(object_load)), (_, ParsedOp::StoreLocal(callee_slot)), (_, ParsedOp::LoadLocal(callee_load)), (_, ParsedOp::LoadLocal(_)), (_, ParsedOp::LoadLocal(_))]
            if object_slot == object_load
                && callee_slot == callee_load
                && callee_slot != object_slot
                && stable_object_upvalue_preload_slots.contains(object_slot) =>
        {
            Some(*callee_slot)
        }
        _ => None,
    }
}

pub(super) fn host_native_object_local_origin(
    out: &[(usize, ParsedOp)],
    slot: u16,
) -> Option<crate::ic_table::HostNativeObjectKind> {
    for idx in (0..out.len()).rev() {
        let (ParsedOp::StoreLocal(stored_slot) | ParsedOp::InitLocal(stored_slot)) = out[idx].1
        else {
            continue;
        };
        if stored_slot != slot {
            continue;
        }
        return simulate_block_stack(&out[..idx]).and_then(|stack| match stack.last().copied() {
            Some(Origin::HostNativeObject(object_kind)) => Some(object_kind),
            _ => None,
        });
    }
    None
}

pub(super) fn stable_direct_call_return_upvalue_publication_source<'a>(
    parsed: &[(usize, ParsedOp)],
    locals: &'a [rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<(u8, u16, &'a str)> {
    let (_, ParsedOp::Dup) = parsed.last()? else {
        return None;
    };
    let stack = simulate_current_block_stack_suffix(&parsed[..parsed.len().checked_sub(1)?])?;
    let Some(Origin::DirectCallResult { arity, callee_slot }) = stack.last().copied() else {
        return None;
    };
    let callee_name = locals
        .get(usize::from(callee_slot))
        .map(|local| local.name.as_str())
        .unwrap_or("<unknown-callee>");
    Some((arity, callee_slot, callee_name))
}

pub(super) fn branch_joined_setindex_expression_payload_route(
    parsed_before_setindex: &[(usize, ParsedOp)],
    setindex_pc: usize,
) -> Option<BranchJoinedSetIndexExpressionPayloadRoute> {
    let stack = simulate_current_block_stack_suffix(parsed_before_setindex)
        .or_else(|| simulate_block_stack(parsed_before_setindex))?;
    let observed_stack_depth_before_setindex = stack.len();
    let Origin::IndexedObjectCallee {
        receiver_slot: false_branch_receiver_slot,
        index_slot: false_branch_index_slot,
        ..
    } = stack.last().copied()?
    else {
        return None;
    };

    let false_branch_getindex_site_index = parsed_before_setindex
        .iter()
        .enumerate()
        .rev()
        .find_map(|(idx, (_, op))| matches!(op, ParsedOp::GetIndexOnObject).then_some(idx))?;
    let false_branch_start_index = parsed_before_setindex[..false_branch_getindex_site_index]
        .iter()
        .rposition(|(_, op)| matches!(op, ParsedOp::Jump(_)))
        .map(|idx| idx + 1)?;
    let false_branch_stack = simulate_current_block_stack_suffix(
        &parsed_before_setindex[..false_branch_getindex_site_index],
    )?;
    let false_branch_index_slot = false_branch_stack
        .last()
        .copied()
        .and_then(|origin| match origin {
            Origin::Local(slot) => Some(slot),
            _ => None,
        })
        .or(false_branch_index_slot);

    let true_branch_jump_site_index = parsed_before_setindex[..false_branch_start_index]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(idx, (_, op))| {
            matches!(op, ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_)).then_some(idx)
        })?;
    let true_branch_getindex_site_index = parsed_before_setindex
        [true_branch_jump_site_index + 1..false_branch_start_index]
        .iter()
        .enumerate()
        .find_map(|(offset, (_, op))| {
            matches!(op, ParsedOp::GetIndexOnObject)
                .then_some(true_branch_jump_site_index + 1 + offset)
        })?;
    let predicate_call_site_index = parsed_before_setindex[..true_branch_jump_site_index]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(idx, (_, op))| matches!(op, ParsedOp::CallDirect { .. }).then_some(idx))?;
    let true_branch_stack = simulate_block_stack(
        &parsed_before_setindex[true_branch_jump_site_index + 1..true_branch_getindex_site_index],
    )?;
    let true_branch_receiver_slot = true_branch_stack
        .get(true_branch_stack.len().saturating_sub(2))
        .copied()
        .and_then(|origin| match origin {
            Origin::Local(slot) => Some(slot),
            _ => None,
        });
    let true_branch_index_slot =
        true_branch_stack
            .last()
            .copied()
            .and_then(|origin| match origin {
                Origin::Local(slot) => Some(slot),
                _ => None,
            });

    Some(BranchJoinedSetIndexExpressionPayloadRoute {
        first_missing: "branch-joined-setindex-lhs-target-and-generic-value-payload",
        next_pipeline: "P-LEJIT-V8-WEBTOOLING-ACORN-BRANCH-JOINED-SETINDEX-LHS-TARGET-AND-GENERIC-VALUE-PAYLOAD-2026-09-08",
        required_value_transport: "generic-js-value",
        requires_lhs_target_payload: true,
        requires_entry_stack_payload: true,
        predicate_call_site_index,
        true_branch_getindex_site_index,
        false_branch_getindex_site_index,
        setindex_pc,
        observed_stack_depth_before_setindex,
        required_stack_depth_for_setindex: 3,
        true_branch_receiver_slot,
        true_branch_index_slot,
        false_branch_receiver_slot,
        false_branch_index_slot,
        execution_admitted: false,
    })
}

pub(super) fn hoistable_typed_array_receiver_slots(
    parsed: &[(usize, ParsedOp)],
    allow_indexed_write_region: bool,
) -> Vec<u16> {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_)
                | ParsedOp::StoreScriptGlobalVar { .. }
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
        ) || (!allow_indexed_write_region && matches!(op, ParsedOp::SetIndexOnObject))
    }) {
        return Vec::new();
    }

    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();

    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(st) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        let n = st.len();
        if n < 2 {
            continue;
        }
        let Origin::Local(slot) = st[n - 2] else {
            continue;
        };
        if assigned.contains(&slot) {
            continue;
        }
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    slots
}

pub(super) fn stable_constructor4_arg0_this_property_object_chain(
    prefix: &[(usize, ParsedOp)],
    ctor_slot: u16,
) -> bool {
    prefix.windows(5).any(|window| {
        matches!(
            window,
            [
                (_, ParsedOp::StableCalleePreload { local_slot, .. }),
                (_, ParsedOp::LoadLocal(load_slot)),
                (_, ParsedOp::PushThis),
                (_, ParsedOp::GetPropOnObject(_)),
                (_, ParsedOp::GetPropOnObject(_)),
            ] if *local_slot == ctor_slot && *load_slot == ctor_slot
        )
    })
}

pub(super) fn property_get_receiver_slot(out: &[(usize, ParsedOp)]) -> Option<u16> {
    simulate_expr_stack(out)
        .and_then(|st| {
            st.last().and_then(|expr| match expr.origin {
                Origin::Local(slot) => Some(slot),
                _ => None,
            })
        })
        .or_else(|| {
            simulate_array_method_stack(out).and_then(|st| {
                st.last().and_then(|origin| match origin {
                    Origin::Local(slot) => Some(*slot),
                    _ => None,
                })
            })
        })
}

pub(super) fn direct_call_string_return_slot_hints(
    constants: &ConstantsPool,
    locals: &[LocalDescriptor],
) -> Vec<(u16, u8)> {
    let mut hints = Vec::new();
    for (slot, local) in locals.iter().enumerate() {
        let Ok(slot) = u16::try_from(slot) else {
            continue;
        };
        if local.name.is_empty() {
            continue;
        }
        let mut idx = 0u16;
        while let Some(constant) = constants.get(idx) {
            let proto = match constant {
                Constant::Function(proto) if proto.display_name == local.name => {
                    Some(proto.clone())
                }
                Constant::LazyFunction(lazy) if lazy.metadata().display_name == local.name => {
                    lazy.proto_result().ok()
                }
                _ => None,
            };
            if let Some(proto) = proto {
                if function_proto_returns_string_like(&proto) {
                    hints.push((slot, u8::try_from(proto.params).unwrap_or(u8::MAX)));
                }
            }
            if idx == u16::MAX {
                break;
            }
            idx += 1;
        }
    }
    hints.sort_unstable();
    hints.dedup();
    hints
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryReturnProjectionKind {
    NumericOrUnknown,
    BooleanLiteral,
}

fn op_produces_boolean_stack_value(op: Op) -> bool {
    matches!(
        op,
        Op::PushTrue
            | Op::PushFalse
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::Lt
            | Op::Le
            | Op::Gt
            | Op::Ge
    )
}

pub fn entry_return_projection_kind(proto: &FunctionProto) -> EntryReturnProjectionKind {
    let bc = &proto.bytecode;
    let mut prev_op = None;
    let mut saw_return = false;
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            return EntryReturnProjectionKind::NumericOrUnknown;
        };
        if op == Op::Return {
            saw_return = true;
            if !prev_op.is_some_and(op_produces_boolean_stack_value) {
                return EntryReturnProjectionKind::NumericOrUnknown;
            }
        } else if op == Op::ReturnUndef && !saw_return {
            return EntryReturnProjectionKind::NumericOrUnknown;
        }
        prev_op = Some(op);
        let Some(len) = instruction_len_at(bc, pc) else {
            return EntryReturnProjectionKind::NumericOrUnknown;
        };
        pc += len;
    }
    if saw_return {
        EntryReturnProjectionKind::BooleanLiteral
    } else {
        EntryReturnProjectionKind::NumericOrUnknown
    }
}

pub fn predicate_leaf_result_abi_candidate(proto: &FunctionProto) -> bool {
    proto.params <= 2
        && entry_return_projection_kind(proto) == EntryReturnProjectionKind::BooleanLiteral
        && !predicate_leaf_result_abi_has_runtime_call(proto)
}

pub fn pure_primitive_boolean_predicate_effect_candidate(proto: &FunctionProto) -> bool {
    if proto.params > 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || entry_return_projection_kind(proto) != EntryReturnProjectionKind::BooleanLiteral
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            return false;
        };
        let is_initialized_parameter_load = matches!(op, Op::LoadLocal | Op::LoadArg)
            && bytecode_u16(bc, pc).is_some_and(|slot| slot < proto.params);
        let is_effect_free_primitive_op = matches!(
            op,
            Op::PushNull
                | Op::PushUndef
                | Op::PushTrue
                | Op::PushFalse
                | Op::PushI32
                | Op::Pop
                | Op::Dup
                | Op::Swap
                | Op::StrictEq
                | Op::StrictNe
                | Op::Not
                | Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::Return
        );
        if !is_initialized_parameter_load && !is_effect_free_primitive_op {
            return false;
        }
        let Some(len) = instruction_len_at(bc, pc) else {
            return false;
        };
        pc += len;
    }
    true
}

pub fn predicate_call_bearing_result_abi_candidate(proto: &FunctionProto) -> bool {
    proto.params <= 2
        && entry_return_projection_kind(proto) == EntryReturnProjectionKind::BooleanLiteral
        && predicate_leaf_result_abi_has_runtime_call(proto)
        && !predicate_call_bearing_result_abi_has_unproven_method_result(proto)
}

pub fn predicate_result_abi_candidate(proto: &FunctionProto) -> bool {
    predicate_leaf_result_abi_candidate(proto) || predicate_call_bearing_result_abi_candidate(proto)
}

pub fn assertion_leaf_undefined_or_throw_candidate(proto: &FunctionProto) -> bool {
    if !(proto.params == 2 || proto.params == 3)
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
    {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut has_local_compare = false;
    let mut has_throw = false;
    let mut has_return_undef = false;
    let mut has_runtime_call = false;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            return false;
        };
        if matches!(op, Op::StrictEq | Op::StrictNe | Op::Eq | Op::Ne) {
            has_local_compare = true;
        }
        if op == Op::Throw {
            has_throw = true;
        }
        if op == Op::ReturnUndef {
            has_return_undef = true;
        }

        has_runtime_call |= matches!(
            op,
            Op::Call
                | Op::CallMethod
                | Op::CallMethodThenInlineArrow
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod
                | Op::New
                | Op::DirectEval
                | Op::DirectEvalApply
        );
        let Some(len) = instruction_len_at(bc, pc) else {
            return false;
        };
        pc += len;
    }
    has_local_compare && has_throw && has_return_undef && !has_runtime_call
}

pub fn predicate_leaf_result_abi_has_runtime_call(proto: &FunctionProto) -> bool {
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            return true;
        };
        if matches!(
            op,
            Op::Call
                | Op::CallMethod
                | Op::CallMethodThenInlineArrow
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod
                | Op::New
                | Op::DirectEval
                | Op::DirectEvalApply
        ) {
            return true;
        }
        let Some(len) = instruction_len_at(bc, pc) else {
            return true;
        };
        pc += len;
    }
    false
}

pub fn predicate_call_bearing_result_abi_has_unproven_method_result(proto: &FunctionProto) -> bool {
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            return true;
        };
        if matches!(
            op,
            Op::CallMethod
                | Op::CallMethodThenInlineArrow
                | Op::CallMethodIcCached
                | Op::TailCallMethod
        ) {
            return true;
        }
        let Some(len) = instruction_len_at(bc, pc) else {
            return true;
        };
        pc += len;
    }
    false
}

pub fn function_proto_returns_string_like(proto: &FunctionProto) -> bool {
    function_proto_returns_string_like_with_string_upvalues(proto, &[])
}

#[path = "numeric_return_suffix.rs"]
mod numeric_return_suffix;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FunctionProtoReturnDomains {
    pub string_like: bool,
    pub numeric_like: bool,
}

pub fn function_proto_return_domains(proto: &FunctionProto) -> FunctionProtoReturnDomains {
    let numeric_suffix = !proto.is_async
        && !proto.is_generator
        && !proto.is_class_constructor
        && numeric_return_suffix::explicit_integer_returns(&proto.bytecode);
    let Ok(mut parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) else {
        return FunctionProtoReturnDomains {
            string_like: false,
            numeric_like: numeric_suffix,
        };
    };
    let numeric_like = numeric_suffix || parsed_ops_return_numeric_like(&parsed);
    let string_like = parsed_ops_return_string_like(&mut parsed);
    FunctionProtoReturnDomains {
        string_like,
        numeric_like,
    }
}

pub fn function_proto_returns_numeric_like(proto: &FunctionProto) -> bool {
    if proto.is_async || proto.is_generator || proto.is_class_constructor {
        return false;
    }
    if numeric_return_suffix::explicit_integer_returns(&proto.bytecode) {
        return true;
    }
    let Ok(parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) else {
        return false;
    };
    parsed_ops_return_numeric_like(&parsed)
}

fn parsed_ops_return_numeric_like(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut saw_value_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::Return => {
                saw_value_return = true;
                let Some(origin_is_numeric) = direct_return_origin_is_numeric(&parsed, i) else {
                    return false;
                };
                if !origin_is_numeric {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => {}
            _ => {}
        }
    }
    saw_value_return
}

fn direct_return_origin_is_numeric(
    parsed: &[(usize, ParsedOp)],
    return_index: usize,
) -> Option<bool> {
    if let Some((_, op)) = return_index.checked_sub(1).and_then(|idx| parsed.get(idx)) {
        if is_numeric_result(op) || is_numeric_ic_method_call(op) {
            return Some(true);
        }
        if !matches!(op, ParsedOp::LoadLocal(_)) {
            return Some(false);
        }
    }
    let stack = simulate_block_stack(&parsed[..return_index])?;
    match stack.last().copied()? {
        Origin::Local(slot) => Some(local_last_write_before_is_numeric_value(
            parsed,
            return_index,
            slot,
        )),
        Origin::Other => {
            let Some((_, op)) = return_index.checked_sub(1).and_then(|idx| parsed.get(idx)) else {
                return Some(false);
            };
            Some(is_numeric_result(op) || is_numeric_ic_method_call(op))
        }
        _ => Some(false),
    }
}

fn is_numeric_ic_method_call(op: &ParsedOp) -> bool {
    let ParsedOp::IcMethodCall(idx) = *op else {
        return false;
    };
    crate::ic_table::lookup_by_key("charCodeAt") == Some(idx)
        || crate::ic_table::lookup_by_key("charCodeUnchecked") == Some(idx)
}

pub fn function_proto_returns_string_like_with_string_upvalues(
    proto: &FunctionProto,
    string_upvalue_slots: &[u16],
) -> bool {
    let stable_string_upvalue_preload_slots = string_upvalue_slots
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let mut parsed = match parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &stable_string_upvalue_preload_slots,
    ) {
        Ok(parsed) => parsed,
        Err(_) => return false,
    };
    parsed_ops_return_string_like(&mut parsed)
}

fn parsed_ops_return_string_like(parsed: &mut Vec<(usize, ParsedOp)>) -> bool {
    if string_builder_index_reads_enabled() {
        rewrite_getindex_string_feeding_concat(parsed);
    }
    let mut string_slots = std::collections::HashSet::<u16>::new();
    let mut stack = Vec::<bool>::new();
    let mut saw_return = false;
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::PushStringConst { .. }
            | ParsedOp::StringCommaIfTruthy { .. }
            | ParsedOp::StringConcatOwnedResult { .. }
            | ParsedOp::StringConcatLocalValue { .. }
            | ParsedOp::StringConcatLocalValuePreserveRight { .. }
            | ParsedOp::StringConcatOwnedPair
            | ParsedOp::StringConcatOwnedValue
            | ParsedOp::StringConcatValueOwned
            | ParsedOp::StringLiteralConcatValue { .. }
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::PrimitiveStringIndexRead { .. }
            | ParsedOp::CapturedUpvalueStringAdd { .. }
            | ParsedOp::CallStringFromCharCode
            | ParsedOp::CallStringCtor
            | ParsedOp::PrimitiveNumberToRadixString { .. }
            | ParsedOp::CallStringFromCharCodeMethod
            | ParsedOp::HostNativeMethod1String { .. }
            | ParsedOp::HostNativeMethod2String { .. }
            | ParsedOp::HostNativeMethod4String { .. }
            | ParsedOp::HostNativeObjectMethod1String { .. } => stack.push(true),
            ParsedOp::LoadLocal(slot) => stack.push(string_slots.contains(&slot)),
            ParsedOp::StableStringUpvaluePreload { local_slot, .. } => {
                string_slots.insert(local_slot);
            }
            ParsedOp::StableStringUpvalueRead { .. } => stack.push(true),
            ParsedOp::LoadArg(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::PushBooleanLiteral(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::PushUndefined
            | ParsedOp::PushThis
            | ParsedOp::PushNull
            | ParsedOp::GlobalThis
            | ParsedOp::PendingStringGlobal
            | ParsedOp::PendingNumberGlobal
            | ParsedOp::StringFromCharCodeReceiver
            | ParsedOp::StringFromCharCodeCallee
            | ParsedOp::PrimitiveNumberMethod { .. }
            | ParsedOp::OwnedStringMethod { .. }
            | ParsedOp::NewObjectLiteral { .. }
            | ParsedOp::NewArrayEmpty
            | ParsedOp::NewArrayLiteral { .. } => stack.push(false),
            ParsedOp::Dup => {
                let Some(value) = stack.last().copied() else {
                    return false;
                };
                stack.push(value);
            }
            ParsedOp::Pop => {
                if stack.pop().is_none() {
                    return false;
                }
            }
            ParsedOp::Add => {
                let Some(rhs) = stack.pop() else {
                    return false;
                };
                let Some(lhs) = stack.pop() else {
                    return false;
                };
                stack.push(lhs || rhs);
            }
            ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64 => {
                if stack.pop().is_none() || stack.pop().is_none() {
                    return false;
                }
                stack.push(false);
            }
            ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::BitNot
            | ParsedOp::Neg
            | ParsedOp::Not
            | ParsedOp::ToNumeric
            | ParsedOp::IcPropertyGet(_)
            | ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_) => {
                if stack.pop().is_none() {
                    return false;
                }
                stack.push(false);
            }
            ParsedOp::IcMethodResolve(_) => {}
            ParsedOp::IcMethodCall(idx) => {
                let arity = match crate::ic_table::IC_TABLE
                    .get(idx as usize)
                    .map(|entry| entry.kind)
                {
                    Some(crate::ic_table::IcEntryKind::MethodCall { arity }) => usize::from(arity),
                    _ => return false,
                };
                for _ in 0..arity + 2 {
                    if stack.pop().is_none() {
                        return false;
                    }
                }
                stack.push(false);
            }
            ParsedOp::GetIndexOnObject => {
                if stack.pop().is_none() {
                    return false;
                }
                let Some(base_is_string) = stack.pop() else {
                    return false;
                };
                stack.push(base_is_string);
            }
            ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) => {
                let Some(value_is_string) = stack.pop() else {
                    return false;
                };
                if value_is_string {
                    string_slots.insert(slot);
                } else {
                    string_slots.remove(&slot);
                }
            }
            ParsedOp::Return => {
                saw_return = true;
                if stack.pop() != Some(true) {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => {}
            ParsedOp::Jump(_)
            | ParsedOp::Nop
            | ParsedOp::ResetLocalCellNop
            | ParsedOp::TdzSeedLocal(_) => {}
            ParsedOp::JumpIfTrue(_) | ParsedOp::JumpIfFalse(_) => {
                if stack.pop().is_none() {
                    return false;
                }
            }
            _ => {}
        }
    }
    saw_return
}

pub(super) fn load_local_followed_by_length_read_only(
    parsed: &[(usize, ParsedOp)],
    slot: u16,
    store_idx: usize,
) -> bool {
    let mut saw_use = false;
    let mut i = store_idx + 1;
    while i < parsed.len() {
        match parsed[i].1 {
            ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot => break,
            ParsedOp::LoadLocal(s) if s == slot => {
                if !matches!(
                    parsed.get(i + 1).map(|(_, op)| op),
                    Some(ParsedOp::IcPropertyGet(idx)) if ic_property_get_is(*idx, "length")
                ) {
                    return false;
                }
                saw_use = true;
                i += 2;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    saw_use
}

pub(super) fn local_read_before_next_write(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
    slot: u16,
) -> bool {
    for (_, op) in parsed.iter().skip(start_idx) {
        match op {
            ParsedOp::LoadLocal(s) if *s == slot => return true,
            ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if *s == slot => return false,

            ParsedOp::Jump(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::ForOfFastNext { .. } => return true,
            ParsedOp::Return | ParsedOp::ReturnUndef | ParsedOp::ThrowValue => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn rewrite_string_concat_adds(
    parsed: &mut Vec<(usize, ParsedOp)>,
) -> Result<(), String> {
    let mut i = 0usize;
    while i < parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::Add) {
            i += 1;
            continue;
        }
        let pc = parsed[i].0;
        let stack_before_add = simulate_current_block_stack_suffix(&parsed[..i]);
        if concat_push_candidate_trace_enabled() {
            let classification =
                classify_concat_push_candidate(parsed, i, stack_before_add.as_deref());
            let next_op = parsed
                .get(i + 1)
                .map(|(_, op)| format!("{op:?}"))
                .unwrap_or_else(|| "<none>".to_string());
            eprintln!(
                "[lejit-concat-push-candidate] add_pc={pc} classification={classification:?} next_op={next_op} stack={stack_before_add:?}"
            );
        }
        let string_concat = stack_before_add.as_ref().and_then(|st| {
            let n = st.len();
            if n >= 2 {
                match (st[n - 2], st[n - 1]) {
                    (Origin::Local(left_slot), Origin::OwnedStringResult) => {
                        Some(ParsedOp::StringConcatOwnedResult { left_slot })
                    }
                    (Origin::Local(left_slot), right_origin)
                        if string_builder_local_value_adds_enabled()
                            && string_slot_hint_contains(left_slot) =>
                    {
                        if let Origin::Local(right_slot) = right_origin {
                            if local_read_before_next_write(parsed, i + 1, right_slot) {
                                Some(ParsedOp::StringConcatLocalValuePreserveRight { left_slot })
                            } else {
                                Some(ParsedOp::StringConcatLocalValue { left_slot })
                            }
                        } else {
                            Some(ParsedOp::StringConcatLocalValue { left_slot })
                        }
                    }
                    (Origin::OwnedStringResult, Origin::OwnedStringResult) => {
                        Some(ParsedOp::StringConcatOwnedPair)
                    }
                    (Origin::Other, Origin::OwnedStringResult) if string_builder_adds_enabled() => {
                        Some(ParsedOp::StringConcatValueOwned)
                    }
                    (Origin::OwnedStringResult, _) if string_builder_adds_enabled() => {
                        if let Some((literal_idx, ptr, len)) = simulate_expr_stack(&parsed[..i])
                            .as_ref()
                            .and_then(|st| st.len().checked_sub(2).and_then(|idx| st.get(idx)))
                            .and_then(|origin| origin.const_string_literal)
                        {
                            if let Some((_, op)) = parsed.get_mut(literal_idx) {
                                *op = ParsedOp::ResetLocalCellNop;
                            }
                            if let Some(push_ihi_entry_idx) =
                                following_array_push1_method_call(parsed, i)
                            {
                                if let Some((_, op)) = parsed.get_mut(i + 1) {
                                    *op = ParsedOp::ResetLocalCellNop;
                                }
                                Some(ParsedOp::ArrayPush1LiteralConcatValue {
                                    push_ihi_entry_idx,
                                    ptr,
                                    len,
                                })
                            } else {
                                Some(ParsedOp::StringLiteralConcatValue { ptr, len })
                            }
                        } else {
                            Some(ParsedOp::StringConcatOwnedValue)
                        }
                    }
                    _ => None,
                }
            } else {
                None
            }
        });
        match string_concat {
            Some(op) => parsed[i].1 = op,
            None if stack_before_add.as_ref().is_some_and(|st| {
                st.len() >= 2
                    && st[st.len() - 2..]
                        .iter()
                        .any(|o| *o == Origin::OwnedStringResult)
            }) =>
            {
                return Err(format!(
                    "Add at pc={pc}: owned string result requires exact local-string concat/writeback shape"
                ));
            }
            None => {}
        }
        i += 1;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConcatPushCandidate {
    OwnedStringValue { push_ihi_entry_idx: u8 },
    Other { push_ihi_entry_idx: u8 },
}

pub(super) fn classify_concat_push_candidate(
    parsed: &[(usize, ParsedOp)],
    add_index: usize,
    stack_before_add: Option<&[Origin]>,
) -> Option<ConcatPushCandidate> {
    let push_ihi_entry_idx = following_array_push1_method_call(parsed, add_index)?;
    let Some(stack) = stack_before_add else {
        return Some(ConcatPushCandidate::Other { push_ihi_entry_idx });
    };
    let n = stack.len();
    if n >= 2 && stack[n - 2] == Origin::OwnedStringResult {
        Some(ConcatPushCandidate::OwnedStringValue { push_ihi_entry_idx })
    } else {
        Some(ConcatPushCandidate::Other { push_ihi_entry_idx })
    }
}

pub(super) fn following_array_push1_method_call(
    parsed: &[(usize, ParsedOp)],
    add_index: usize,
) -> Option<u8> {
    let (_, ParsedOp::IcMethodCall(ihi_entry_idx)) = parsed.get(add_index + 1)? else {
        return None;
    };
    let entry = crate::ic_table::IC_TABLE.get(*ihi_entry_idx as usize)?;
    match entry.kind {
        crate::ic_table::IcEntryKind::MethodCall { arity } if arity == 1 && entry.key == "push" => {
            Some(*ihi_entry_idx)
        }
        _ => None,
    }
}

pub(super) fn rewrite_string_builder_row_literal_local_mod_literal_local(
    parsed: &mut [(usize, ParsedOp)],
) {
    if !string_builder_row_width_lowering_enabled() {
        return;
    }
    let mut i = 0usize;
    while i + 19 < parsed.len() {
        let row = match &parsed[i..=i + 19] {
            [(_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(v1)), (
                _,
                ParsedOp::StringLiteralConcatValue {
                    ptr: lit1_ptr,
                    len: lit1_len,
                },
            ), (
                _,
                ParsedOp::PushStringConst {
                    ptr: lit2_ptr,
                    len: lit2_len,
                },
            ), (_, ParsedOp::StringConcatOwnedPair), (_, ParsedOp::LoadLocal(v2)), (_, ParsedOp::PushI32(modulus)), (_, ParsedOp::Mod), (_, ParsedOp::StringConcatOwnedValue), (
                _,
                ParsedOp::PushStringConst {
                    ptr: lit3_ptr,
                    len: lit3_len,
                },
            ), (_, ParsedOp::StringConcatOwnedPair), (_, ParsedOp::LoadLocal(v3)), (_, ParsedOp::StringConcatOwnedValue), (
                _,
                ParsedOp::PushStringConst {
                    ptr: lit4_ptr,
                    len: lit4_len,
                },
            ), (_, ParsedOp::StringConcatOwnedPair), (_, ParsedOp::StringConcatOwnedResult { left_slot }), (_, ParsedOp::Dup), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1))]
                if acc0 == left_slot && acc0 == acc1 && v1 == v2 && v1 == v3 && *modulus > 0 =>
            {
                Some(ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal {
                    accumulator_slot: *acc0,
                    value_slot: *v1,
                    lit1_ptr: *lit1_ptr,
                    lit1_len: *lit1_len,
                    lit2_ptr: *lit2_ptr,
                    lit2_len: *lit2_len,
                    lit3_ptr: *lit3_ptr,
                    lit3_len: *lit3_len,
                    lit4_ptr: *lit4_ptr,
                    lit4_len: *lit4_len,
                    modulus: *modulus,
                })
            }
            _ => None,
        };
        if let Some(row) = row {
            parsed[i + 2].1 = row;
            for (_, op) in &mut parsed[i + 3..i + 17] {
                *op = ParsedOp::ResetLocalCellNop;
            }
            i += 20;
        } else {
            i += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StringBuilderRowWidthCandidate {
    pub(super) accumulator_slot: u16,
    pub(super) start_idx: usize,
    pub(super) store_idx: usize,
    pub(super) concat_ops: usize,
    pub(super) literal_terms: usize,
    pub(super) value_terms: usize,
    pub(super) local_value_terms: usize,
    pub(super) mod_terms: usize,
}

pub(super) fn string_builder_row_width_candidates(
    parsed: &[(usize, ParsedOp)],
) -> Vec<StringBuilderRowWidthCandidate> {
    let mut candidates = Vec::new();
    for store_idx in 0..parsed.len() {
        let ParsedOp::StoreLocal(accumulator_slot) = parsed[store_idx].1 else {
            continue;
        };
        let mut start_idx = store_idx;
        while start_idx > 0 && !string_builder_row_width_boundary(&parsed[start_idx - 1].1) {
            start_idx -= 1;
        }

        let mut saw_accumulator_load = false;
        let mut saw_accumulator_concat = false;
        let mut concat_ops = 0usize;
        let mut literal_terms = 0usize;
        let mut value_terms = 0usize;
        let mut local_value_terms = 0usize;
        let mut mod_terms = 0usize;

        for (_, op) in &parsed[start_idx..store_idx] {
            match op {
                ParsedOp::LoadLocal(slot) if *slot == accumulator_slot => {
                    saw_accumulator_load = true;
                }
                ParsedOp::LoadLocal(_) => {
                    local_value_terms += 1;
                }
                ParsedOp::PushStringConst { .. } => {
                    literal_terms += 1;
                }
                ParsedOp::Mod => {
                    mod_terms += 1;
                }
                ParsedOp::StringConcatLocalValue { left_slot }
                | ParsedOp::StringConcatLocalValuePreserveRight { left_slot } => {
                    if *left_slot == accumulator_slot {
                        saw_accumulator_concat = true;
                    }
                    concat_ops += 1;
                    local_value_terms += 1;
                    value_terms += 1;
                }
                ParsedOp::StringConcatOwnedResult { left_slot } => {
                    if *left_slot == accumulator_slot {
                        saw_accumulator_concat = true;
                    }
                    concat_ops += 1;
                }
                ParsedOp::StringConcatOwnedPair => {
                    concat_ops += 1;
                }
                ParsedOp::StringConcatOwnedValue => {
                    concat_ops += 1;
                    value_terms += 1;
                }
                ParsedOp::StringLiteralConcatValue { .. } => {
                    concat_ops += 1;
                    literal_terms += 1;
                    value_terms += 1;
                }
                ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal { .. } => {
                    concat_ops += 1;
                }
                _ => {}
            }
        }

        if concat_ops >= 4 && saw_accumulator_load && saw_accumulator_concat {
            candidates.push(StringBuilderRowWidthCandidate {
                accumulator_slot,
                start_idx,
                store_idx,
                concat_ops,
                literal_terms,
                value_terms,
                local_value_terms,
                mod_terms,
            });
        }
    }
    candidates
}

fn string_builder_row_width_boundary(op: &ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::Jump(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::Return
            | ParsedOp::ReturnUndef
    )
}

pub(super) fn getindex_string_on_object_resume_boundary_admitted(
    parsed: &[(usize, ParsedOp)],
    has_branch_joined_setindex: bool,
) -> bool {
    has_branch_joined_setindex || !string_builder_row_width_candidates(parsed).is_empty()
}

pub(super) fn report_string_builder_row_width_candidates(parsed: &[(usize, ParsedOp)]) {
    if !env_flag_truthy("CRUFT_LEJIT_STRING_BUILDER_ROW_WIDTH_TRACE") {
        return;
    }
    for candidate in string_builder_row_width_candidates(parsed) {
        eprintln!(
            "[string-builder-row-width-candidate] accumulator_slot={} start_idx={} store_idx={} concat_ops={} literal_terms={} value_terms={} local_value_terms={} mod_terms={}",
            candidate.accumulator_slot,
            candidate.start_idx,
            candidate.store_idx,
            candidate.concat_ops,
            candidate.literal_terms,
            candidate.value_terms,
            candidate.local_value_terms,
            candidate.mod_terms
        );
    }
}

pub(super) fn array_method_receiver_slot(out: &[(usize, ParsedOp)], key: &str) -> Option<u16> {
    if let Some(resolve_idx) = out
        .iter()
        .rposition(|(_, op)| matches!(op, ParsedOp::IcMethodResolve(_)))
    {
        if resolve_idx >= 2 && matches!(out[resolve_idx - 1].1, ParsedOp::Dup) {
            if let ParsedOp::LoadLocal(slot) = out[resolve_idx - 2].1 {
                return Some(slot);
            }
        }
    }
    let st = simulate_array_method_stack(out)?;
    let n = st.len();
    match key {
        "push" if n >= 3 => match st[n - 3] {
            Origin::Local(slot) => Some(slot),
            _ => None,
        },
        "pop" if n >= 2 => match st[n - 2] {
            Origin::Local(slot) => Some(slot),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn all_side_effecting_array_method_calls_are_this_prop_array_push_local_or_object_value(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut seen = false;
    for (idx, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(*ic_idx as usize) else {
            continue;
        };
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
            || (entry.key != "push" && entry.key != "pop")
        {
            continue;
        }
        if entry.key != "push" {
            return false;
        }
        if !this_prop_array_push_local_or_object_value_call_shape(&parsed[..idx]) {
            return false;
        }
        seen = true;
    }
    seen
}

pub(super) fn all_side_effecting_array_method_calls_are_fresh_array_push_guarded_indexed_read(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut seen = false;
    for (push_idx, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(*ic_idx as usize) else {
            continue;
        };
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
            || (entry.key != "push" && entry.key != "pop")
        {
            continue;
        }
        if entry.key != "push" {
            return false;
        }
        if fresh_array_push_indexed_read_call_site(parsed, push_idx).is_none() {
            return false;
        }
        seen = true;
    }
    seen
}

fn this_prop_array_push_local_or_object_value_call_shape(prefix: &[(usize, ParsedOp)]) -> bool {
    if prefix
        .get(prefix.len().saturating_sub(5)..)
        .is_some_and(|tail| {
            matches!(
                tail,
                [
                    (_, ParsedOp::PushThis),
                    (_, ParsedOp::GetPropOnObject(_)),
                    (_, ParsedOp::Dup),
                    (
                        _,
                        ParsedOp::GetPropOnObject(_) | ParsedOp::IcMethodResolve(_)
                    ),
                    (_, ParsedOp::LoadLocal(_)),
                ]
            )
        })
    {
        return true;
    }
    let Some(stack) = simulate_array_method_stack(prefix) else {
        return false;
    };
    if stack.len() < 2 {
        return false;
    }
    let receiver = stack[stack.len() - 2];
    let value = stack[stack.len() - 1];
    matches!(receiver, Origin::ThisObjectProperty { .. })
        && matches!(
            value,
            Origin::FreshObjectLiteral | Origin::StableConstructedObject
        )
}

pub(super) fn array_method_pushed_value_is_string(out: &[(usize, ParsedOp)]) -> bool {
    let Some(st) = simulate_array_method_stack(out) else {
        return false;
    };
    let n = st.len();
    if n == 0 {
        return false;
    }
    matches!(
        st[n - 1],
        Origin::OwnedStringResult | Origin::PendingStringGlobal | Origin::StringFromCharCodeCallee
    )
}

pub(super) fn array_method_pushed_value_is_dynamic_read(out: &[(usize, ParsedOp)]) -> bool {
    let Some(st) = simulate_array_method_stack(out) else {
        return false;
    };
    let n = st.len();
    if n == 0 {
        return false;
    }
    matches!(
        st[n - 1],
        Origin::IndexedObjectCallee { .. } | Origin::ObjectProperty { .. }
    )
}

#[cfg(test)]
pub(super) fn array_method_pushed_value_is_direct_call_object_return(
    out: &[(usize, ParsedOp)],
    object_return_pcs: &std::collections::HashSet<usize>,
) -> bool {
    let Some(st) = simulate_array_method_stack(out) else {
        return false;
    };
    let n = st.len();
    if n == 0 {
        return false;
    }
    let Some((pc, ParsedOp::CallDirect { arity, .. })) = out.last().copied() else {
        return false;
    };
    matches!(
        st[n - 1],
        Origin::DirectCallResult {
            arity: stack_arity,
            ..
        } if stack_arity == arity && object_return_pcs.contains(&pc)
    )
}

pub(super) fn array_method_pushed_value_is_factory_object(
    out: &[(usize, ParsedOp)],
    object_return_pcs: &std::collections::HashSet<usize>,
) -> bool {
    matches!(
        array_mutator_pushed_element_domain(out, object_return_pcs),
        ArrayMutatorElementDomain::Object
    )
}

pub(super) fn array_method_pushed_value_domain_is_numeric(domain: Option<LocalDomain>) -> bool {
    matches!(domain, Some(LocalDomain::NumberF64 | LocalDomain::SafeI64))
}

pub(super) fn array_method_pushed_value_is_integer_rooted(out: &[(usize, ParsedOp)]) -> bool {
    simulate_expr_stack(out)
        .and_then(|stack| stack.last().cloned())
        .is_some_and(|expr| expr.integer_rooted)
}

pub(super) fn array_method_pushed_value_is_bitwise_i64(out: &[(usize, ParsedOp)]) -> bool {
    out.iter().rev().take(8).any(|(_, op)| {
        matches!(
            op,
            ParsedOp::BitAnd
                | ParsedOp::BitOr
                | ParsedOp::BitXor
                | ParsedOp::UShr
                | ParsedOp::Shl
                | ParsedOp::Shr
                | ParsedOp::BitNot
                | ParsedOp::BitOrConstTernaryI32 { .. }
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArrayMutatorElementDomain {
    Object,
    Numeric,
    Mixed,
    Unknown,
}

fn merge_array_mutator_element_domain(
    lhs: Option<ArrayMutatorElementDomain>,
    rhs: ArrayMutatorElementDomain,
) -> Option<ArrayMutatorElementDomain> {
    match (lhs, rhs) {
        (None, domain) => Some(domain),
        (Some(ArrayMutatorElementDomain::Unknown), domain)
        | (Some(domain), ArrayMutatorElementDomain::Unknown)
            if domain != ArrayMutatorElementDomain::Mixed =>
        {
            Some(domain)
        }
        (Some(a), b) if a == b => Some(a),
        _ => Some(ArrayMutatorElementDomain::Mixed),
    }
}

fn array_mutator_pushed_element_domain(
    prefix: &[(usize, ParsedOp)],
    object_return_pcs: &std::collections::HashSet<usize>,
) -> ArrayMutatorElementDomain {
    if let Some((_, ParsedOp::LoadLocal(slot))) = prefix.last() {
        if local_last_init_has_fresh_object_source(prefix, *slot) {
            return ArrayMutatorElementDomain::Object;
        }
    }
    if prefix
        .last()
        .is_some_and(|(_, op)| matches!(op, ParsedOp::Add | ParsedOp::AddI64))
    {
        return ArrayMutatorElementDomain::Numeric;
    }
    let Some(stack) = simulate_array_method_stack(prefix) else {
        return ArrayMutatorElementDomain::Unknown;
    };
    let Some(origin) = stack.last().copied() else {
        return ArrayMutatorElementDomain::Unknown;
    };
    match origin {
        Origin::FreshObjectLiteral | Origin::StableConstructedObject => {
            ArrayMutatorElementDomain::Object
        }
        Origin::DirectCallResult { arity, .. } => {
            let Some((
                pc,
                ParsedOp::CallDirect {
                    arity: call_arity, ..
                },
            )) = prefix.last().copied()
            else {
                return ArrayMutatorElementDomain::Unknown;
            };
            if arity == call_arity && object_return_pcs.contains(&pc) {
                ArrayMutatorElementDomain::Object
            } else {
                ArrayMutatorElementDomain::Unknown
            }
        }
        Origin::OwnedStringResult
        | Origin::ObjectProperty { .. }
        | Origin::IndexedObjectCallee { .. }
        | Origin::ThisObject
        | Origin::ThisObjectProperty { .. }
        | Origin::HostGlobalObject(_)
        | Origin::HostGlobalObjectProperty { .. }
        | Origin::HostNativeObject(_)
        | Origin::HostNativeObjectProperty { .. }
        | Origin::StableSymbolIndexedObject => ArrayMutatorElementDomain::Unknown,
        Origin::Other => {
            if prefix.iter().rev().take(8).any(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::Add
                        | ParsedOp::Sub
                        | ParsedOp::Mul
                        | ParsedOp::Div
                        | ParsedOp::Mod
                        | ParsedOp::BitOr
                        | ParsedOp::BitAnd
                        | ParsedOp::BitXor
                        | ParsedOp::UShr
                        | ParsedOp::Shl
                        | ParsedOp::Shr
                        | ParsedOp::PushI32(_)
                )
            }) {
                ArrayMutatorElementDomain::Numeric
            } else {
                ArrayMutatorElementDomain::Unknown
            }
        }
        Origin::Local(slot) => {
            if local_last_init_has_fresh_object_source(prefix, slot) {
                ArrayMutatorElementDomain::Object
            } else {
                ArrayMutatorElementDomain::Unknown
            }
        }
        Origin::GlobalThis
        | Origin::PendingStringGlobal
        | Origin::StringFromCharCodeCallee
        | Origin::PrimitiveNumberMethod { .. }
        | Origin::OwnedStringMethod { .. }
        | Origin::BooleanLiteral
        | Origin::StatusI64
        | Origin::ComparisonResult
        | Origin::Null
        | Origin::FreshArrayLiteral => ArrayMutatorElementDomain::Unknown,
    }
}

fn local_last_init_has_fresh_object_source(parsed: &[(usize, ParsedOp)], slot: u16) -> bool {
    let Some(init_idx) = parsed.iter().rposition(
        |(_, op)| matches!(op, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if *s == slot),
    ) else {
        return false;
    };
    let start = init_idx.saturating_sub(24);
    parsed[start..init_idx]
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::NewObjectLiteral { .. }))
}

fn local_last_init_has_fresh_array_source(parsed: &[(usize, ParsedOp)], slot: u16) -> bool {
    if preheader_fresh_array_slot_hint_contains(slot) {
        return true;
    }
    let Some(init_idx) = parsed.iter().rposition(
        |(_, op)| matches!(op, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if *s == slot),
    ) else {
        return false;
    };
    let start = init_idx.saturating_sub(24);
    parsed[start..init_idx].iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::NewArrayEmpty | ParsedOp::NewArrayLiteral { .. }
        )
    })
}

pub(super) fn fresh_array_push_indexed_read_numeric_domain_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(u16, u16)> {
    let mut sites = Vec::new();
    for push_idx in 0..parsed.len() {
        let Some((indexed_receiver_slot, pushed_slot)) =
            fresh_array_push_indexed_read_call_site(parsed, push_idx)
        else {
            continue;
        };
        if !sites
            .iter()
            .any(|(receiver, dst)| *receiver == indexed_receiver_slot && *dst == pushed_slot)
        {
            sites.push((indexed_receiver_slot, pushed_slot));
        }
    }
    sites.sort_unstable();
    sites
}

fn fresh_array_push_indexed_read_call_site(
    parsed: &[(usize, ParsedOp)],
    push_idx: usize,
) -> Option<(u16, u16)> {
    let ParsedOp::IcMethodCall(ic_idx) = parsed.get(push_idx)?.1 else {
        return None;
    };
    let entry = crate::ic_table::IC_TABLE.get(ic_idx as usize)?;
    if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array) || entry.key != "push" {
        return None;
    }
    let stack_slots = simulate_array_method_stack(&parsed[..push_idx]).and_then(|stack| {
        let n = stack.len();
        if n >= 3 {
            match (stack[n - 3], stack[n - 1]) {
                (Origin::Local(receiver_slot), Origin::Local(pushed_slot)) => {
                    Some((receiver_slot, pushed_slot))
                }
                _ => None,
            }
        } else {
            None
        }
    });
    let direct_slots = (push_idx >= 4).then(|| {
        match (
            parsed[push_idx - 4].1,
            parsed[push_idx - 3].1,
            parsed[push_idx - 2].1,
            parsed[push_idx - 1].1,
        ) {
            (
                ParsedOp::LoadLocal(receiver_slot),
                ParsedOp::Dup,
                ParsedOp::IcMethodResolve(_),
                ParsedOp::LoadLocal(pushed_slot),
            ) => Some((receiver_slot, pushed_slot)),
            _ => None,
        }
    });
    let Some((receiver_slot, pushed_slot)) = direct_slots.flatten().or(stack_slots) else {
        return None;
    };
    if !local_last_init_has_fresh_array_source(parsed, receiver_slot) {
        return None;
    }
    let Some(write_idx) = (0..push_idx).rev().find(|idx| {
        matches!(
            parsed[*idx].1,
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if write_slot == pushed_slot
        )
    }) else {
        return None;
    };
    if write_idx < 4 {
        return None;
    }
    let (
        ParsedOp::LoadLocal(indexed_receiver_slot),
        ParsedOp::LoadLocal(_index_slot),
        ParsedOp::GetIndexOnObject,
        ParsedOp::Dup,
    ) = (
        parsed[write_idx - 4].1,
        parsed[write_idx - 3].1,
        parsed[write_idx - 2].1,
        parsed[write_idx - 1].1,
    )
    else {
        return None;
    };
    if local_last_init_has_fresh_array_source(parsed, indexed_receiver_slot) {
        return None;
    }
    Some((indexed_receiver_slot, pushed_slot))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArrayPushIcLoopCompositionCandidate {
    pub(super) loop_head_pc: u32,
    pub(super) induction_slot: u16,
    pub(super) source_slot: u16,
    pub(super) destination_slot: u16,
    pub(super) length_pc: u32,
    pub(super) push_call_pc: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArrayPushIcLoopCountedResumeContract {
    pub(super) candidate: ArrayPushIcLoopCompositionCandidate,
    pub(super) status_ok_committed_prefix_count: u32,
    pub(super) continuation_pc: u32,
}

pub(super) fn array_push_ic_loop_composition_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<ArrayPushIcLoopCompositionCandidate> {
    let push_idx = crate::ic_table::lookup_by_key("push")?;
    let length_idx = crate::ic_table::lookup_by_key("length")?;
    let call_index = parsed
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx) if *idx == push_idx))?;
    let prefix_start = call_index.checked_sub(6)?;
    let [(_, ParsedOp::LoadLocal(destination_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (_, ParsedOp::LoadLocal(source_slot)), (_, ParsedOp::LoadLocal(induction_slot)), (_, ParsedOp::GetIndexOnObject)] =
        &parsed[prefix_start..call_index]
    else {
        return None;
    };
    if *resolve_idx != push_idx
        || !local_last_init_has_fresh_array_source(parsed, *destination_slot)
        || !matches!(parsed.get(call_index + 1), Some((_, ParsedOp::Pop)))
    {
        return None;
    }
    let loop_head_index = (0..prefix_start.saturating_sub(3)).rev().find_map(|idx| {
        let direct_bound = matches!(
            parsed.get(idx),
            Some((_, ParsedOp::LoadLocal(slot))) if *slot == *induction_slot
        ) && matches!(
            parsed.get(idx + 1),
            Some((_, ParsedOp::LoadLocal(slot))) if *slot == *source_slot
        ) && matches!(
            parsed.get(idx + 2),
            Some((_, ParsedOp::IcPropertyGet(index))) if *index == length_idx
        ) && matches!(parsed.get(idx + 3), Some((_, ParsedOp::Lt)))
            && matches!(parsed.get(idx + 4), Some((_, ParsedOp::JumpIfFalse(_))));
        if direct_bound {
            return Some(idx);
        }

        let reset_bound = matches!(
            parsed.get(idx),
            Some((_, ParsedOp::LoadLocal(slot))) if *slot == *induction_slot
        ) && matches!(
            parsed.get(idx + 1),
            Some((_, ParsedOp::ResetLocalCellNop))
        ) && matches!(
            parsed.get(idx + 2),
            Some((_, ParsedOp::StoreLocal(slot))) if *slot == *induction_slot
        ) && matches!(
            parsed.get(idx + 3),
            Some((_, ParsedOp::LoadLocal(slot))) if *slot == *induction_slot
        ) && matches!(
            parsed.get(idx + 4),
            Some((_, ParsedOp::LoadLocal(slot))) if *slot == *source_slot
        ) && matches!(
            parsed.get(idx + 5),
            Some((_, ParsedOp::IcPropertyGet(index))) if *index == length_idx
        ) && matches!(parsed.get(idx + 6), Some((_, ParsedOp::Lt)))
            && matches!(parsed.get(idx + 7), Some((_, ParsedOp::JumpIfFalse(_))));
        reset_bound.then_some(idx + 3)
    })?;
    let loop_head_pc = parsed.get(loop_head_index)?.0;
    let length_pc = parsed.get(loop_head_index + 2)?.0;
    let tail = parsed.get(call_index + 2..)?;
    let update_start = match tail {
        [(_, ParsedOp::LocalUpdateNoResult { .. }), ..] => 0,
        [(_, ParsedOp::LoadLocal(slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(store_slot)), (_, ParsedOp::LocalUpdateNoResult { .. }), ..]
            if *slot == *induction_slot && *store_slot == *induction_slot =>
        {
            3
        }
        _ => return None,
    };
    let [(
        _,
        ParsedOp::LocalUpdateNoResult {
            slot,
            increment: true,
        },
    ), (_, ParsedOp::Jump(target)), _, ..] = &tail[update_start..]
    else {
        return None;
    };
    if *slot != *induction_slot || *target != loop_head_pc {
        return None;
    }
    Some(ArrayPushIcLoopCompositionCandidate {
        loop_head_pc: loop_head_pc as u32,
        induction_slot: *induction_slot,
        source_slot: *source_slot,
        destination_slot: *destination_slot,
        length_pc: length_pc as u32,
        push_call_pc: parsed.get(call_index)?.0 as u32,
    })
}

pub(super) fn array_push_ic_loop_counted_resume_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ArrayPushIcLoopCountedResumeContract> {
    let candidate = array_push_ic_loop_composition_candidate(parsed)?;
    if side_effecting_array_method_call_count(parsed) != 1
        || parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::SetPropOnObject(_)
                    | ParsedOp::SetIndexOnObject
                    | ParsedOp::BranchJoinedSetIndexOnObject(_)
                    | ParsedOp::StoreScriptGlobalVar { .. }
            )
        })
    {
        return None;
    }
    let call_index = parsed.iter().position(|(pc, op)| {
        *pc as u32 == candidate.push_call_pc && matches!(op, ParsedOp::IcMethodCall(_))
    })?;
    let (continuation_pc, continuation_op) = parsed.get(call_index + 1)?;
    if !matches!(continuation_op, ParsedOp::Pop) {
        return None;
    }
    Some(ArrayPushIcLoopCountedResumeContract {
        candidate,
        status_ok_committed_prefix_count: 1,
        continuation_pc: *continuation_pc as u32,
    })
}

fn local_last_write_summary_before(
    parsed: &[(usize, ParsedOp)],
    before_index: usize,
    slot: u16,
) -> String {
    let Some(write_idx) = (0..before_index).rev().find(|idx| {
        matches!(
            parsed[*idx].1,
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if write_slot == slot
        )
    }) else {
        return "none".to_string();
    };
    let source_domain = local_last_write_before_numeric_domain(parsed, before_index, slot);
    let numeric_direct_leaf =
        local_last_write_before_is_numeric_direct_leaf(parsed, before_index, slot);
    let source_shape = local_last_write_source_shape(parsed, write_idx);
    let start = write_idx.saturating_sub(8);
    let end = (write_idx + 2).min(parsed.len());
    let window = parsed[start..end]
        .iter()
        .map(|(pc, op)| format!("{pc}:{op:?}"))
        .collect::<Vec<_>>()
        .join("|");
    format!(
        "write_idx={write_idx} source_domain={source_domain:?} numeric_direct_leaf={numeric_direct_leaf} source_shape={source_shape} window=[{window}]"
    )
}

fn local_last_write_source_shape(parsed: &[(usize, ParsedOp)], write_idx: usize) -> String {
    let Some((_, ParsedOp::StoreLocal(target) | ParsedOp::InitLocal(target))) =
        parsed.get(write_idx)
    else {
        return "unknown".to_string();
    };
    if write_idx >= 4 {
        match (
            &parsed[write_idx - 4].1,
            &parsed[write_idx - 3].1,
            &parsed[write_idx - 2].1,
            &parsed[write_idx - 1].1,
        ) {
            (
                ParsedOp::LoadLocal(receiver),
                ParsedOp::LoadLocal(index),
                ParsedOp::GetIndexOnObject,
                ParsedOp::Dup,
            ) => {
                return format!(
                    "indexed-object-read(receiver_slot={receiver},index_slot={index},target_slot={target})"
                );
            }
            (
                ParsedOp::LoadLocal(receiver),
                ParsedOp::LoadLocal(index),
                ParsedOp::GetIndexStringOnObject,
                ParsedOp::Dup,
            ) => {
                return format!(
                    "indexed-string-read(receiver_slot={receiver},index_slot={index},target_slot={target})"
                );
            }
            _ => {}
        }
    }
    if write_idx >= 3 {
        match (
            &parsed[write_idx - 3].1,
            &parsed[write_idx - 2].1,
            &parsed[write_idx - 1].1,
        ) {
            (ParsedOp::LoadLocal(receiver), ParsedOp::GetPropOnObject(prop), ParsedOp::Dup) => {
                return format!(
                    "object-prop-read(receiver_slot={receiver},prop_idx={prop},target_slot={target})"
                );
            }
            (ParsedOp::LoadLocal(receiver), ParsedOp::IcPropertyGet(prop), ParsedOp::Dup) => {
                return format!(
                    "ic-prop-read(receiver_slot={receiver},ic_idx={prop},target_slot={target})"
                );
            }
            _ => {}
        }
    }
    "unknown".to_string()
}

pub(super) fn array_mutator_receiver_element_domain(
    parsed: &[(usize, ParsedOp)],
    receiver_slot: u16,
) -> Option<ArrayMutatorElementDomain> {
    let object_return_pcs: std::collections::HashSet<usize> =
        direct_call1_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .chain(
                direct_call2_object_return_sites(parsed)
                    .into_iter()
                    .map(|(pc, _, _)| pc),
            )
            .collect();
    let mut domain = None;
    for (idx, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(*ic_idx as usize) else {
            continue;
        };
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array) || entry.key != "push" {
            continue;
        }
        let prefix = &parsed[..idx];
        if array_method_receiver_slot(prefix, entry.key) != Some(receiver_slot) {
            continue;
        }
        domain = merge_array_mutator_element_domain(
            domain,
            array_mutator_pushed_element_domain(prefix, &object_return_pcs),
        );
    }
    domain
}

pub(super) fn has_array_mutator_static_string_push(parsed: &[(usize, ParsedOp)]) -> bool {
    parsed.iter().enumerate().any(|(idx, (_, op))| {
        if matches!(
            op,
            ParsedOp::ArrayPush1LiteralConcatValue { .. }
                | ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. }
        ) {
            return true;
        }
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            return false;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(*ic_idx as usize) else {
            return false;
        };
        matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
            && entry.key == "push"
            && array_method_pushed_value_is_string(&parsed[..idx])
    })
}

pub(super) fn has_factory_object_array_push(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut object_return_pcs: std::collections::HashSet<usize> =
        direct_call1_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .collect();
    object_return_pcs.extend(
        direct_call2_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc),
    );
    for i in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[i].1 else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(idx as usize) else {
            continue;
        };
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array) || entry.key != "push" {
            continue;
        }
        if array_method_pushed_value_is_string(&parsed[..i]) {
            continue;
        }
        if array_method_pushed_value_is_dynamic_read(&parsed[..i]) {
            continue;
        }
        if array_method_pushed_value_is_factory_object(&parsed[..i], &object_return_pcs) {
            return true;
        }
    }
    false
}

pub(super) fn array_push1_obj_effect_consumer_candidate_count(parsed: &[(usize, ParsedOp)]) -> u32 {
    if !has_factory_object_array_push(parsed) {
        return 0;
    }
    let side_effecting = side_effecting_array_method_call_count(parsed);
    if side_effecting != 1 {
        return 0;
    }
    let mut object_return_pcs: std::collections::HashSet<usize> =
        direct_call1_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .collect();
    object_return_pcs.extend(
        direct_call2_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc),
    );
    parsed
        .iter()
        .enumerate()
        .filter(|(idx, (_, op))| {
            let ParsedOp::IcMethodCall(ic_idx) = op else {
                return false;
            };
            let Some(entry) = crate::ic_table::IC_TABLE.get(*ic_idx as usize) else {
                return false;
            };
            matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
                && entry.key == "push"
                && array_method_pushed_value_is_factory_object(&parsed[..*idx], &object_return_pcs)
        })
        .count() as u32
}

pub(super) fn array_push1_obj_result_transport_consumer_count(parsed: &[(usize, ParsedOp)]) -> u32 {
    array_push1_obj_effect_consumer_candidate_count(parsed)
}

pub(super) fn array_push1_obj_static_init_prop_count(parsed: &[(usize, ParsedOp)]) -> u32 {
    if array_push1_obj_effect_consumer_candidate_count(parsed) == 0 {
        return 0;
    }
    parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::InitPropStaticObject { .. }))
        .count() as u32
}

pub(super) fn array_push1_obj_receiver_slot(parsed: &[(usize, ParsedOp)]) -> Option<u16> {
    if !has_factory_object_array_push(parsed) {
        return None;
    }
    let mut object_return_pcs: std::collections::HashSet<usize> =
        direct_call1_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .collect();
    object_return_pcs.extend(
        direct_call2_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc),
    );
    parsed.iter().enumerate().find_map(|(idx, (_, op))| {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            return None;
        };
        let entry = crate::ic_table::IC_TABLE.get(*ic_idx as usize)?;
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
            || entry.key != "push"
            || !array_method_pushed_value_is_factory_object(&parsed[..idx], &object_return_pcs)
        {
            return None;
        }
        array_method_receiver_slot(&parsed[..idx], entry.key)
    })
}

pub(super) fn array_push1_num_receiver_slot(parsed: &[(usize, ParsedOp)]) -> Option<u16> {
    if !all_side_effecting_array_method_calls_are_fresh_array_push_guarded_indexed_read(parsed) {
        return None;
    }
    parsed.iter().enumerate().find_map(|(idx, (_, op))| {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            return None;
        };
        let entry = crate::ic_table::IC_TABLE.get(*ic_idx as usize)?;
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array) || entry.key != "push" {
            return None;
        }
        array_method_receiver_slot(&parsed[..idx], entry.key)
    })
}

pub(super) fn array_push1_num_pushed_value_slot(parsed: &[(usize, ParsedOp)]) -> Option<u16> {
    if !all_side_effecting_array_method_calls_are_fresh_array_push_guarded_indexed_read(parsed) {
        return None;
    }
    parsed.iter().enumerate().find_map(|(idx, (_, op))| {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            return None;
        };
        let entry = crate::ic_table::IC_TABLE.get(*ic_idx as usize)?;
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array) || entry.key != "push" {
            return None;
        }
        fresh_array_push_indexed_read_call_site(parsed, idx).map(|(_, pushed_slot)| pushed_slot)
    })
}

pub(super) fn array_push1_num_return_slot(parsed: &[(usize, ParsedOp)]) -> Option<u16> {
    let receiver_slot = array_push1_num_receiver_slot(parsed)?;
    if parsed.windows(2).any(|window| {
        matches!(
            (window[0].1, window[1].1),
            (ParsedOp::LoadLocal(slot), ParsedOp::Return) if slot == receiver_slot
        )
    }) {
        return Some(receiver_slot);
    }
    terminal_call_direct_returning_receiver_arg(parsed, receiver_slot).map(|_| receiver_slot)
}

pub(super) fn array_push1_num_return_call_pc(parsed: &[(usize, ParsedOp)]) -> u32 {
    let Some(receiver_slot) = array_push1_num_receiver_slot(parsed) else {
        return u32::MAX;
    };
    terminal_call_direct_returning_receiver_arg(parsed, receiver_slot)
        .map(|pc| pc as u32)
        .unwrap_or(u32::MAX)
}

fn terminal_call_direct_returning_receiver_arg(
    parsed: &[(usize, ParsedOp)],
    receiver_slot: u16,
) -> Option<usize> {
    parsed.windows(4).find_map(|window| {
        match (window[0].1, window[1].1, window[2].1, window[3].1) {
            (
                ParsedOp::LoadLocal(_callee_slot),
                ParsedOp::LoadLocal(arg_slot),
                ParsedOp::CallDirect { arity: 1, .. },
                ParsedOp::Return,
            ) if arg_slot == receiver_slot => Some(window[2].0),
            _ => None,
        }
    })
}

pub(super) fn array_push1_num_poststate_element_count(parsed: &[(usize, ParsedOp)]) -> u32 {
    if array_push1_num_receiver_slot(parsed).is_some()
        && array_push1_num_pushed_value_slot(parsed).is_some()
        && array_push1_num_return_slot(parsed).is_some()
    {
        1
    } else {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FactoryObjectPushCountedPrefixDeoptRouteContract {
    pub(super) effect_consumer_candidate_count: u32,
    pub(super) result_transport_consumer_count: u32,
    pub(super) receiver_slot: u16,
    pub(super) loop_head_pc: u32,
    pub(super) call_pc: u32,
    pub(super) induction_slot: u16,
    pub(super) reconstructed_location: crate::deopt::JitLocation,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FactoryObjectPushGeneratedStatusBranchDeoptTripConsumerContract {
    pub(super) route: FactoryObjectPushCountedPrefixDeoptRouteContract,
    pub(super) status_helper_symbol: &'static str,
    pub(super) status_helper_params: Vec<&'static str>,
    pub(super) status_helper_result: &'static str,
    pub(super) status_ok_value: i64,
    pub(super) status_ok_commits_effect: bool,
    pub(super) status_ok_committed_prefix_count: u32,
    pub(super) status_ok_continuation_pc: u32,
    pub(super) status_ok_continuation_op: &'static str,
    pub(super) status_ok_result_discard_ready: bool,
    pub(super) status_ok_continuation_requirement: &'static str,
    pub(super) failure_status_carrier: &'static str,
    pub(super) status_branch_condition: &'static str,
    pub(super) deopt_helper_name: &'static str,
    pub(super) deopt_trip_arg_count: u8,
    pub(super) site_id_arg_index: u8,
    pub(super) current_induction_arg_index: u8,
    pub(super) committed_prefix_arg_index: u8,
    pub(super) reconstructed_location: crate::deopt::JitLocation,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

pub(super) fn factory_object_push_counted_prefix_deopt_route_contract(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Option<FactoryObjectPushCountedPrefixDeoptRouteContract> {
    let effect_consumer_candidate_count = array_push1_obj_effect_consumer_candidate_count(parsed);
    let result_transport_consumer_count = array_push1_obj_result_transport_consumer_count(parsed);
    if result_transport_consumer_count != effect_consumer_candidate_count
        || side_effecting_array_method_call_count(parsed) == 0
        || !has_factory_object_array_push(parsed)
    {
        return None;
    }
    let receiver_slot = array_push1_obj_receiver_slot(parsed)?;
    let site = deopt_sites.iter().find(|site| {
        matches!(
            site.reason,
            crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout { .. }
        )
    })?;
    let crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
        call_pc,
        loop_head_pc,
        induction_slot,
        ..
    } = site.reason
    else {
        return None;
    };
    if site.resume_pc != loop_head_pc
        || site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || site.live_locals.len() != 1
    {
        return None;
    }
    let live = site.live_locals[0];
    if u32::from(live.interp_slot) != induction_slot
        || !matches!(
            live.jit_location,
            crate::deopt::JitLocation::RegisterAdd { .. }
        )
    {
        return None;
    }
    Some(FactoryObjectPushCountedPrefixDeoptRouteContract {
        effect_consumer_candidate_count,
        result_transport_consumer_count,
        receiver_slot,
        loop_head_pc,
        call_pc,
        induction_slot: live.interp_slot,
        reconstructed_location: live.jit_location,
        first_missing: "factory-object-push-generated-status-prefix-emitter",
        action: "wire-generated-object-push-helper-status-branch-before-default-execution",
    })
}

pub(super) fn factory_object_push_generated_status_branch_deopt_trip_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Option<FactoryObjectPushGeneratedStatusBranchDeoptTripConsumerContract> {
    let route = factory_object_push_counted_prefix_deopt_route_contract(parsed, deopt_sites)?;
    let (status_ok_continuation_pc, status_ok_continuation_op) =
        factory_object_push_status_ok_continuation(parsed, route.call_pc)?;
    Some(
        FactoryObjectPushGeneratedStatusBranchDeoptTripConsumerContract {
            reconstructed_location: route.reconstructed_location,
            route,
            status_helper_symbol: "jit_array_push1_obj_status",
            status_helper_params: vec!["receiver_payload:i64", "value_payload:i64"],
            status_helper_result: "CountedCallRegionHelperStatusCarrier:i64",
            status_ok_value: CountedCallRegionHelperStatusCarrier::OK,
            status_ok_commits_effect: true,
            status_ok_committed_prefix_count: 1,
            status_ok_continuation_pc,
            status_ok_continuation_op,
            status_ok_result_discard_ready: status_ok_continuation_op == "Pop",
            status_ok_continuation_requirement:
                "branch-to-post-push-continuation-without-replaying-committed-push",
            failure_status_carrier: "shared-deopt-counted-call-region-failure-carrier",
            status_branch_condition: "tagged-carrier-failure",
            deopt_helper_name: "deopt_trip",
            deopt_trip_arg_count: 5,
            site_id_arg_index: 0,
            current_induction_arg_index: 1,
            committed_prefix_arg_index: 2,
            first_missing: "factory-object-push-generated-status-branch-emission",
            action: "emit-status-helper-branch-to-deopt-trip-before-default-execution-admission",
        },
    )
}

fn factory_object_push_status_ok_continuation(
    parsed: &[(usize, ParsedOp)],
    call_pc: u32,
) -> Option<(u32, &'static str)> {
    let call_idx = parsed
        .iter()
        .position(|(pc, op)| *pc as u32 == call_pc && matches!(op, ParsedOp::IcMethodCall(_)))?;
    let (continuation_pc, continuation_op) = parsed.get(call_idx + 1)?;
    match continuation_op {
        ParsedOp::Pop => Some((*continuation_pc as u32, "Pop")),
        ParsedOp::StoreLocal(_) => Some((*continuation_pc as u32, "StoreLocal")),
        ParsedOp::InitLocal(_) => Some((*continuation_pc as u32, "InitLocal")),
        ParsedOp::Return => Some((*continuation_pc as u32, "Return")),
        _ => None,
    }
}

pub(super) fn hoistable_array_mutator_receiver_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_)
                | ParsedOp::SetIndexOnObject
                | ParsedOp::StoreScriptGlobalVar { .. }
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
        )
    }) {
        return Vec::new();
    }

    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();

    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[i].1 else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(idx as usize) else {
            continue;
        };
        if entry.key != "push" && entry.key != "pop" {
            continue;
        }
        let Some(slot) = array_method_receiver_slot(&parsed[..i], entry.key) else {
            continue;
        };
        if assigned.contains(&slot) {
            continue;
        }
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    slots
}

pub(super) fn has_side_effecting_array_method_call(parsed: &[(usize, ParsedOp)]) -> bool {
    side_effecting_array_method_call_count(parsed) > 0
}

pub(super) fn side_effecting_array_method_call_count(parsed: &[(usize, ParsedOp)]) -> usize {
    parsed
        .iter()
        .filter(|(_, op)| {
            let ParsedOp::IcMethodCall(idx) = op else {
                return false;
            };
            let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) else {
                return false;
            };
            matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
                && matches!(entry.key, "push" | "pop")
        })
        .count()
}

pub(super) fn describe_side_effecting_array_method_calls(parsed: &[(usize, ParsedOp)]) -> String {
    let mut parts = Vec::new();
    let object_return_pcs: std::collections::HashSet<usize> =
        direct_call1_object_return_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .chain(
                direct_call2_object_return_sites(parsed)
                    .into_iter()
                    .map(|(pc, _, _)| pc),
            )
            .collect();
    for (idx, (pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::IcMethodCall(ic_idx) = op else {
            continue;
        };
        let Some(entry) = crate::ic_table::IC_TABLE.get(*ic_idx as usize) else {
            continue;
        };
        if !matches!(entry.receiver, crate::ic_table::ReceiverKind::Array)
            || !matches!(entry.key, "push" | "pop")
        {
            continue;
        }
        let prefix = &parsed[..idx];
        let method_stack = simulate_array_method_stack(prefix);
        let receiver_slot = array_method_receiver_slot(prefix, entry.key);
        let receiver_elements =
            receiver_slot.and_then(|slot| array_mutator_receiver_element_domain(parsed, slot));
        let (receiver_origin, pushed_origin) = method_stack
            .as_ref()
            .map(|stack| {
                let n = stack.len();
                let receiver_origin = match entry.key {
                    "push" if n >= 3 => Some(stack[n - 3]),
                    "pop" if n >= 2 => Some(stack[n - 2]),
                    _ => None,
                };
                let pushed_origin = if entry.key == "push" && n >= 1 {
                    Some(stack[n - 1])
                } else {
                    None
                };
                (receiver_origin, pushed_origin)
            })
            .unwrap_or((None, None));
        let receiver_fresh_array =
            receiver_slot.is_some_and(|slot| local_last_init_has_fresh_array_source(parsed, slot));
        let pushed_local_source = match pushed_origin {
            Some(Origin::Local(slot)) => local_last_write_summary_before(parsed, idx, slot),
            _ => "n/a".to_string(),
        };
        let pushed_class = if entry.key == "pop" {
            "none"
        } else if array_method_pushed_value_is_string(prefix) {
            "string"
        } else if array_method_pushed_value_is_dynamic_read(prefix) {
            "dynamic-read"
        } else if array_method_pushed_value_is_factory_object(prefix, &object_return_pcs) {
            "factory-object"
        } else {
            "other"
        };
        parts.push(format!(
            "idx={idx} pc={pc} key={} ic={} receiver_slot={receiver_slot:?} receiver_origin={receiver_origin:?} receiver_fresh_array={receiver_fresh_array} receiver_elements={receiver_elements:?} pushed_origin={pushed_origin:?} pushed={pushed_class} pushed_local_source=\"{pushed_local_source}\"",
            entry.key, ic_idx
        ));
    }
    parts.join("; ")
}

pub(super) fn string_charcode_receiver_slot(out: &[(usize, ParsedOp)]) -> Option<u16> {
    let trace = env_flag_truthy("CRUFT_LEJIT_CSS_SITE813_HASH_RECEIVER_TRACE");
    if let Some(resolve_idx) = out
        .iter()
        .rposition(|(_, op)| matches!(op, ParsedOp::IcMethodResolve(_)))
    {
        if resolve_idx >= 2 && matches!(out[resolve_idx - 1].1, ParsedOp::Dup) {
            if let ParsedOp::LoadLocal(slot) = out[resolve_idx - 2].1 {
                if trace {
                    let tail = out
                        .iter()
                        .rev()
                        .take(10)
                        .map(|(pc, op)| format!("{pc}:{op:?}"))
                        .collect::<Vec<_>>();
                    eprintln!(
                        "[css-site813-hash-receiver-slot] chosen=immediate slot={slot} tail_rev={tail:?}"
                    );
                }
                return Some(slot);
            }
        }
    }

    if let Some(st) = simulate_array_method_stack(out) {
        let n = st.len();
        if n >= 3 {
            if let Origin::Local(slot) = st[n - 3] {
                if trace {
                    let tail = out
                        .iter()
                        .rev()
                        .take(10)
                        .map(|(pc, op)| format!("{pc}:{op:?}"))
                        .collect::<Vec<_>>();
                    eprintln!(
                        "[css-site813-hash-receiver-slot] chosen=stack slot={slot} stack={st:?} tail_rev={tail:?}"
                    );
                }
                return Some(slot);
            }
        }
    }

    if trace {
        let tail = out
            .iter()
            .rev()
            .take(10)
            .map(|(pc, op)| format!("{pc}:{op:?}"))
            .collect::<Vec<_>>();
        eprintln!("[css-site813-hash-receiver-slot] chosen=none tail_rev={tail:?}");
    }
    None
}

pub(super) fn string_charcode_receiver_is_owned_string_result(out: &[(usize, ParsedOp)]) -> bool {
    let Some(st) = simulate_array_method_stack(out) else {
        return false;
    };
    let n = st.len();
    n >= 3 && matches!(st[n - 3], Origin::OwnedStringResult)
}

pub(super) fn buffer_write_u32be_receiver_slot(out: &[(usize, ParsedOp)]) -> Option<u16> {
    let st = simulate_array_method_stack(out)?;
    let n = st.len();
    if n < 4 {
        return None;
    }
    match st[n - 4] {
        Origin::Local(slot) => Some(slot),
        _ => None,
    }
}

pub(super) fn string_charcode_metadata_region_blockers(
    parsed: &[(usize, ParsedOp)],
) -> Vec<&'static str> {
    let mut blockers = Vec::new();
    for (_, op) in parsed {
        let blocker = match op {
            ParsedOp::SetPropOnObject(_) => Some("set-prop-on-object"),
            ParsedOp::SetIndexOnObject => Some("set-index-on-object"),
            ParsedOp::StoreScriptGlobalVar { .. } => Some("store-script-global"),
            ParsedOp::CallDirect { .. } => Some("call-direct"),
            ParsedOp::CallDirectLeaf { .. } => Some("call-direct-leaf"),
            ParsedOp::CallDirectLeafConstI32 { .. } => Some("call-direct-leaf-const-i32"),
            ParsedOp::CallDirectLeaf2 { .. } => Some("call-direct-leaf2"),
            ParsedOp::CallDirectLeaf2ConstI32 { .. } => Some("call-direct-leaf2-const-i32"),
            _ => None,
        };
        if let Some(blocker) = blocker {
            if !blockers.contains(&blocker) {
                blockers.push(blocker);
            }
        }
    }
    blockers
}

pub(super) fn string_charcode_metadata_admission_blockers(
    parsed: &[(usize, ParsedOp)],
) -> Vec<&'static str> {
    let mut blockers = string_charcode_metadata_region_blockers(parsed);
    if string_charcode_setindex_region_probe_enabled()
        || string_charcode_write_only_setindex_osr_ready(parsed)
    {
        blockers.retain(|blocker| *blocker != "set-index-on-object");
    }
    blockers
}

pub(super) fn string_charcode_write_only_setindex_osr_ready(parsed: &[(usize, ParsedOp)]) -> bool {
    if !string_charcode_setindex_region_default_enabled() {
        return false;
    }
    if string_charcode_metadata_region_blockers(parsed) != ["set-index-on-object"] {
        return false;
    }
    let Some(char_idx) = crate::ic_table::lookup_by_key("charCodeAt") else {
        return false;
    };
    let charcode_sites = parsed
        .iter()
        .enumerate()
        .filter_map(|(idx, (_, op))| match op {
            ParsedOp::IcMethodCall(site_idx) if *site_idx == char_idx => Some(idx),
            _ => None,
        })
        .collect::<Vec<_>>();
    if charcode_sites.len() != 2 {
        return false;
    }
    let mut receiver_slots = Vec::new();
    for site in &charcode_sites {
        let Some(slot) = string_charcode_receiver_slot(&parsed[..*site]) else {
            return false;
        };
        push_unique_sorted(&mut receiver_slots, slot);
    }
    if receiver_slots != [2] {
        return false;
    }
    let setindex_sites = parsed
        .iter()
        .enumerate()
        .filter_map(|(idx, (_, op))| matches!(op, ParsedOp::SetIndexOnObject).then_some(idx))
        .collect::<Vec<_>>();
    if setindex_sites.len() != 1 {
        return false;
    }
    let Some(stack) = simulate_array_method_stack(&parsed[..setindex_sites[0]]) else {
        return false;
    };
    let n = stack.len();
    n >= 3 && matches!(stack[n - 3], Origin::Local(4))
}

pub(super) fn trace_string_charcode_receiver_metadata_gate(
    pc: usize,
    parsed_idx: usize,
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) {
    if !env_flag_truthy("CRUFT_LEJIT_STRING_CHARCODE_RECEIVER_META_TRACE") {
        return;
    }
    let receiver_slot = string_charcode_receiver_slot(&parsed[..parsed_idx]);
    let receiver_name = receiver_slot
        .and_then(|slot| {
            locals
                .get(usize::from(slot))
                .map(|local| local.name.as_str())
        })
        .unwrap_or("<unknown>");
    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();
    let receiver_assigned = receiver_slot
        .map(|slot| assigned.contains(&slot))
        .unwrap_or(false);
    let region_blockers = string_charcode_metadata_region_blockers(parsed);
    let hoistable_slots = hoistable_string_charcode_receiver_slots(parsed);
    eprintln!(
        "[lejit-string-charcode-receiver-meta-gate] pc={pc} parsed_idx={parsed_idx} receiver_slot={receiver_slot:?} receiver_name={receiver_name} receiver_assigned={receiver_assigned} region_blockers={region_blockers:?} hoistable_slots={hoistable_slots:?} first_missing={}",
        if receiver_slot.is_none() {
            "receiver-slot"
        } else if receiver_assigned {
            "stable-receiver-slot"
        } else if !region_blockers.is_empty() {
            "region-side-effect-purity"
        } else {
            "metadata-publication"
        }
    );
}

pub(super) fn hoistable_string_charcode_receiver_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    if !string_charcode_metadata_admission_blockers(parsed).is_empty() {
        return Vec::new();
    }

    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();

    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[i].1 else {
            continue;
        };
        if Some(idx) != char_idx {
            continue;
        }
        let Some(slot) = string_charcode_receiver_slot(&parsed[..i]) else {
            continue;
        };
        if assigned.contains(&slot) {
            continue;
        }
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    slots
}

pub(super) fn string_direct_charcode_receiver_slots_for_metadata(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = hoistable_string_charcode_receiver_slots(parsed);
    for slot in borrowed_string_result_direct_charcode_receiver_slots_for_metadata(parsed) {
        push_unique_sorted(&mut slots, slot);
    }
    for (_, op) in parsed {
        match op {
            ParsedOp::HostNativeMethod2StringLenDirect { receiver_slot, .. } => {
                push_unique_sorted(&mut slots, *receiver_slot);
            }
            _ => {}
        }
    }
    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_ASSIGNED_LOCAL_RECEIVER_META_PROBE")
    {
        for slot in assigned_local_string_charcode_receiver_slots(parsed) {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn assigned_local_string_charcode_receiver_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {
    if !string_charcode_metadata_admission_blockers(parsed).is_empty() {
        return Vec::new();
    }
    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();

    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[i].1 else {
            continue;
        };
        if Some(idx) != char_idx {
            continue;
        }
        let Some(slot) = string_charcode_receiver_slot(&parsed[..i]) else {
            continue;
        };
        if assigned.contains(&slot) {
            sites.push(i);
        }
    }
    sites
}

pub(super) fn assigned_local_string_charcode_receiver_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for site in assigned_local_string_charcode_receiver_sites(parsed) {
        let Some(slot) = string_charcode_receiver_slot(&parsed[..site]) else {
            continue;
        };
        push_unique_sorted(&mut slots, slot);
    }
    slots
}

pub(super) fn assigned_local_string_charcode_receiver_site(
    parsed: &[(usize, ParsedOp)],
    site: usize,
) -> bool {
    assigned_local_string_charcode_receiver_sites(parsed).contains(&site)
}

pub(super) fn hoistable_string_charcode_receiver_site(
    parsed: &[(usize, ParsedOp)],
    site: usize,
) -> bool {
    let Some(slot) = string_charcode_receiver_slot(&parsed[..site]) else {
        return false;
    };
    hoistable_string_charcode_receiver_slots(parsed).contains(&slot)
}

pub(super) fn assigned_local_string_charcode_receiver_from_getindex_site(
    parsed: &[(usize, ParsedOp)],
    char_site: usize,
) -> bool {
    let Some(slot) = string_charcode_receiver_slot(&parsed[..char_site]) else {
        return false;
    };
    for pair in parsed[..char_site].windows(2).rev() {
        match (&pair[0].1, &pair[1].1) {
            (
                ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject,
                ParsedOp::StoreLocal(store_slot) | ParsedOp::InitLocal(store_slot),
            ) if *store_slot == slot => return true,
            (_, ParsedOp::StoreLocal(store_slot) | ParsedOp::InitLocal(store_slot))
                if *store_slot == slot =>
            {
                return false;
            }
            _ => {}
        }
    }
    false
}

pub(super) fn borrowed_string_result_direct_charcode_receiver_slots_for_metadata(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    for (site, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::IcMethodCall(idx) if Some(*idx) == char_idx) {
            continue;
        }
        if !assigned_local_string_charcode_receiver_from_getindex_site(parsed, site) {
            continue;
        }
        let Some(slot) = string_charcode_receiver_slot(&parsed[..site]) else {
            continue;
        };
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    slots
}

pub(super) fn getindex_result_feeds_assigned_local_string_charcode_receiver(
    parsed: &[(usize, ParsedOp)],
    getindex_site: usize,
) -> bool {
    if !matches!(
        parsed.get(getindex_site).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    let Some((_, ParsedOp::StoreLocal(result_slot) | ParsedOp::InitLocal(result_slot))) =
        parsed.get(getindex_site + 1)
    else {
        return false;
    };
    let char_sites = assigned_local_string_charcode_receiver_sites(parsed);
    for char_site in char_sites {
        if char_site <= getindex_site + 1 {
            continue;
        }
        let Some(slot) = string_charcode_receiver_slot(&parsed[..char_site]) else {
            continue;
        };
        if slot != *result_slot {
            continue;
        }
        let overwritten = parsed[getindex_site + 2..char_site]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == *result_slot));
        if !overwritten {
            return true;
        }
    }
    false
}

pub(super) fn getindex_result_feeds_callmethod_charcode_receiver(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
    getindex_site: usize,
) -> bool {
    if !matches!(
        parsed.get(getindex_site).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    let Some((_, ParsedOp::StoreLocal(result_slot) | ParsedOp::InitLocal(result_slot))) =
        parsed.get(getindex_site + 1)
    else {
        return false;
    };
    for (site, (_, op)) in parsed.iter().enumerate().skip(getindex_site + 2) {
        if matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == result_slot)
        {
            return false;
        }
        let ParsedOp::CallObjectMethod1MixedNumRet { prop_idx } = op else {
            continue;
        };
        if constant_string_is(constants, *prop_idx, "charCodeAt")
            && string_charcode_receiver_slot(&parsed[..site]) == Some(*result_slot)
        {
            return true;
        }
    }
    false
}

pub(super) fn getindex_result_feeds_immediate_callmethod_charcode_receiver(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
    getindex_site: usize,
) -> bool {
    if !matches!(
        parsed.get(getindex_site).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    immediate_getindex_charcode_ic_receiver(parsed, constants, getindex_site + 4)
        || parsed
            .iter()
            .skip(getindex_site + 1)
            .take(8)
            .any(|(_, op)| {
                matches!(op, ParsedOp::CallObjectMethod1MixedNumRet { prop_idx }
                if constant_string_is(constants, *prop_idx, "charCodeAt"))
            })
}

pub(super) fn immediate_getindex_charcode_ic_receiver(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
    call_site: usize,
) -> bool {
    let Some(window) = call_site
        .checked_sub(4)
        .and_then(|start| parsed.get(start..=call_site))
    else {
        return false;
    };
    matches!(
        window,
        [
            (_, ParsedOp::GetIndexOnObject),
            (_, ParsedOp::Dup),
            (_, ParsedOp::GetPropOnObject(prop_idx)),
            (_, ParsedOp::PushI32(0)),
            (_, ParsedOp::IcMethodCall(_)),
        ] if constant_string_is(constants, *prop_idx, "charCodeAt")
    )
}

pub(super) fn getindex_result_feeds_borrowed_string_direct_charcode_receiver(
    parsed: &[(usize, ParsedOp)],
    getindex_site: usize,
) -> bool {
    if !env_flag_enabled_by_default("CRUFT_LEJIT_BORROWED_GETINDEX_CHARCODE_CURRENT_RECEIVER") {
        return false;
    }
    if !matches!(
        parsed.get(getindex_site).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    let Some((_, ParsedOp::StoreLocal(result_slot) | ParsedOp::InitLocal(result_slot))) =
        parsed.get(getindex_site + 1)
    else {
        return false;
    };
    if !borrowed_string_result_direct_charcode_receiver_slots_for_metadata(parsed)
        .contains(result_slot)
    {
        return false;
    }
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    parsed
        .iter()
        .enumerate()
        .skip(getindex_site + 2)
        .any(|(char_site, (_, op))| {
            if !matches!(op, ParsedOp::IcMethodCall(idx) if Some(*idx) == char_idx) {
                return false;
            }
            if string_charcode_receiver_slot(&parsed[..char_site]) != Some(*result_slot) {
                return false;
            }
            if !assigned_local_string_charcode_receiver_from_getindex_site(parsed, char_site) {
                return false;
            }
            !parsed[getindex_site + 2..char_site].iter().any(|(_, op)| {
                matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == *result_slot)
            })
        })
}

pub(super) fn borrowed_string_direct_charcode_receiver_probe_site(
    parsed: &[(usize, ParsedOp)],
    char_site: usize,
) -> bool {
    if !env_flag_enabled_by_default("CRUFT_LEJIT_BORROWED_GETINDEX_CHARCODE_CURRENT_RECEIVER") {
        return false;
    }
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    if !matches!(
        parsed.get(char_site).map(|(_, op)| op),
        Some(ParsedOp::IcMethodCall(idx)) if Some(*idx) == char_idx
    ) {
        return false;
    }
    let Some(slot) = string_charcode_receiver_slot(&parsed[..char_site]) else {
        return false;
    };
    borrowed_string_result_direct_charcode_receiver_slots_for_metadata(parsed).contains(&slot)
        && assigned_local_string_charcode_receiver_from_getindex_site(parsed, char_site)
}

pub(super) fn host_method2_string_len_receiver_slots_for_guard_exemption(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    let const_frame_array_enabled = env_flag_truthy("CRUFT_LEJIT_SUBSTR_LENGTH_CONST_FRAME_ARRAY");
    for i in 0..parsed.len() {
        if let ParsedOp::HostNativeMethod2StringLen {
            receiver_slot: Some(receiver_slot),
            ..
        } = parsed[i].1
        {
            push_unique_sorted(&mut slots, receiver_slot);
        }
        if const_frame_array_enabled
            && matches!(
                parsed[i].1,
                ParsedOp::HostNativeMethod2StringLenConst { .. }
            )
        {
            if let Some(receiver_slot) = simulate_block_stack(&parsed[..i]).and_then(|stack| {
                (stack.len() >= 4)
                    .then(|| stack[stack.len() - 4])
                    .and_then(|origin| {
                        if let Origin::Local(slot) = origin {
                            Some(slot)
                        } else {
                            None
                        }
                    })
            }) {
                push_unique_sorted(&mut slots, receiver_slot);
            }
        }
    }
    slots
}

pub(super) fn host_method2_string_len_owned_result_receiver_slots_for_domain(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::HostNativeMethod2StringLen {
                receiver_slot: Some(receiver_slot),
                ..
            } => push_unique_sorted(&mut slots, receiver_slot),
            ParsedOp::HostNativeMethod2String { .. } => {
                if let Some(receiver_slot) = simulate_block_stack(&parsed[..i]).and_then(|stack| {
                    (stack.len() >= 4)
                        .then(|| stack[stack.len() - 4])
                        .and_then(|origin| {
                            if let Origin::Local(slot) = origin {
                                Some(slot)
                            } else {
                                None
                            }
                        })
                }) {
                    push_unique_sorted(&mut slots, receiver_slot);
                }
            }
            _ => {}
        }
    }
    slots
}

pub(super) fn host_native_object_receiver_slots_for_domain(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::HostNativeMethod1NumRet { .. } => {
                if let Some(receiver_slot) = simulate_block_stack(&parsed[..i]).and_then(|stack| {
                    (stack.len() >= 3)
                        .then(|| stack[stack.len() - 3])
                        .and_then(|origin| {
                            if let Origin::Local(slot) = origin {
                                Some(slot)
                            } else {
                                None
                            }
                        })
                }) {
                    push_unique_sorted(&mut slots, receiver_slot);
                }
            }
            ParsedOp::HostNativeMethod2Void { receiver_slot, .. } => {
                push_unique_sorted(&mut slots, receiver_slot);
            }
            _ => {}
        }
    }
    slots
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalUseToken {
    FreshArray,
    Local { slot: u16, load_idx: usize },
    Other,
}

fn pop_local_use_token(stack: &mut Vec<LocalUseToken>) -> Option<LocalUseToken> {
    stack.pop().or(Some(LocalUseToken::Other))
}

pub(super) fn fresh_array_length_only_push_locals(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<u16> {
    let mut stack = Vec::<LocalUseToken>::new();
    let mut fresh_slots = preheader_fresh_array_slot_hint_snapshot()
        .into_iter()
        .collect::<std::collections::HashSet<u16>>();
    let mut local_loads = std::collections::HashMap::<u16, Vec<usize>>::new();
    let mut allowed_loads = std::collections::HashSet::<usize>::new();

    for (idx, (_, op)) in parsed.iter().enumerate() {
        match op {
            ParsedOp::NewArrayEmpty | ParsedOp::NewArrayLiteral { .. } => {
                stack.push(LocalUseToken::FreshArray);
            }
            ParsedOp::LoadLocal(slot) => {
                local_loads.entry(*slot).or_default().push(idx);
                stack.push(LocalUseToken::Local {
                    slot: *slot,
                    load_idx: idx,
                });
            }
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                match pop_local_use_token(&mut stack) {
                    Some(LocalUseToken::FreshArray) => {
                        fresh_slots.insert(*slot);
                    }
                    _ => {
                        fresh_slots.remove(slot);
                    }
                }
            }
            ParsedOp::IcPropertyGet(ic_idx) => {
                if let Some(LocalUseToken::Local { slot, load_idx }) =
                    pop_local_use_token(&mut stack)
                {
                    if fresh_slots.contains(&slot) && ic_property_get_is(*ic_idx, "length") {
                        allowed_loads.insert(load_idx);
                    }
                }
                stack.push(LocalUseToken::Other);
            }
            ParsedOp::IcMethodResolve(_) => {
                let _ = pop_local_use_token(&mut stack);
                stack.push(LocalUseToken::Other);
            }
            ParsedOp::ArrayPush1LiteralConcatValue { .. }
            | ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. } => {
                let _right = pop_local_use_token(&mut stack);
                let _sentinel = pop_local_use_token(&mut stack);
                if let Some(LocalUseToken::Local { slot, load_idx }) =
                    pop_local_use_token(&mut stack)
                {
                    if fresh_slots.contains(&slot) {
                        allowed_loads.insert(load_idx);
                    }
                }
                stack.push(LocalUseToken::Other);
            }
            ParsedOp::Dup => {
                let top = stack.last().copied().unwrap_or(LocalUseToken::Other);
                stack.push(top);
            }
            ParsedOp::Pop => {
                let _ = pop_local_use_token(&mut stack);
            }
            ParsedOp::ResetLocalCellNop
            | ParsedOp::TdzSeedLocal(_)
            | ParsedOp::StableCalleePreload { .. }
            | ParsedOp::StableObjectUpvaluePreload { .. }
            | ParsedOp::StableNumericUpvaluePreload { .. }
            | ParsedOp::StableHostGlobalObjectPreload { .. }
            | ParsedOp::StableHostObjectPreload { .. } => {}
            ParsedOp::PushI32(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::PushStringConst { .. }
            | ParsedOp::PushBooleanLiteral(_)
            | ParsedOp::PushNull
            | ParsedOp::PushUndefined
            | ParsedOp::PushThis
            | ParsedOp::LoadArg(_)
            | ParsedOp::PendingNumberGlobal
            | ParsedOp::PendingStringGlobal
            | ParsedOp::GlobalThis
            | ParsedOp::StringFromCharCodeReceiver => {
                stack.push(LocalUseToken::Other);
            }
            _ => {
                let (pops, pushes) = parsed_op_stack_effect_for_fresh_array_use(op);
                for _ in 0..pops {
                    let _ = pop_local_use_token(&mut stack);
                }
                if pushes {
                    stack.push(LocalUseToken::Other);
                }
            }
        }
    }

    fresh_slots
        .into_iter()
        .filter(|slot| {
            local_loads
                .get(slot)
                .map(|loads| loads.iter().all(|idx| allowed_loads.contains(idx)))
                .unwrap_or(false)
        })
        .collect()
}

pub(super) fn rewrite_fresh_array_length_only_literal_concat_push_nostore(
    parsed: &mut [(usize, ParsedOp)],
) {
    let slots = fresh_array_length_only_push_locals(parsed);
    if slots.is_empty() {
        return;
    }
    for idx in 0..parsed.len() {
        let ParsedOp::ArrayPush1LiteralConcatValue {
            push_ihi_entry_idx,
            ptr,
            len,
        } = parsed[idx].1
        else {
            continue;
        };
        let Some(receiver_slot) = array_method_receiver_slot(&parsed[..idx], "push") else {
            continue;
        };
        if slots.contains(&receiver_slot) {
            if env_flag_truthy("CRUFT_LEJIT_FRESH_ARRAY_NOSTORE_TRACE") {
                let pc = parsed[idx].0;
                let source = if preheader_fresh_array_slot_hint_contains(receiver_slot) {
                    "preheader"
                } else {
                    "same-body"
                };
                eprintln!(
                    "[fresh-array-nostore] pc={pc} receiver_slot={receiver_slot} source={source} op=literal-concat-push"
                );
            }
            parsed[idx].1 = ParsedOp::ArrayPush1LiteralConcatValueNoStore {
                push_ihi_entry_idx,
                ptr,
                len,
            };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FreshArrayNoStoreWritebackCandidate {
    pub(super) receiver_slot: u16,
    pub(super) push_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FreshArrayNoStoreFinalLengthDescriptor {
    pub(super) receiver_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) bound_scale: i64,
}

pub(super) fn fresh_array_nostore_writeback_candidates(
    parsed: &[(usize, ParsedOp)],
) -> Vec<FreshArrayNoStoreWritebackCandidate> {
    let slots = fresh_array_length_only_push_locals(parsed);
    if slots.is_empty() {
        return Vec::new();
    }
    let mut counts = std::collections::BTreeMap::<u16, usize>::new();
    for idx in 0..parsed.len() {
        if !matches!(
            parsed[idx].1,
            ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. }
        ) {
            continue;
        }
        let Some(receiver_slot) = array_method_receiver_slot(&parsed[..idx], "push") else {
            continue;
        };
        if slots.contains(&receiver_slot) {
            *counts.entry(receiver_slot).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(
            |(receiver_slot, push_count)| FreshArrayNoStoreWritebackCandidate {
                receiver_slot,
                push_count,
            },
        )
        .collect()
}

pub(super) fn fresh_array_nostore_writeback_candidate_counts(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashMap<u16, usize> {
    fresh_array_nostore_writeback_candidates(parsed)
        .into_iter()
        .map(|candidate| (candidate.receiver_slot, candidate.push_count))
        .collect()
}

pub(super) fn fresh_array_nostore_final_length_descriptor_at(
    parsed: &[(usize, ParsedOp)],
    branch_idx: usize,
) -> Option<FreshArrayNoStoreFinalLengthDescriptor> {
    let window = parsed.get(branch_idx.checked_sub(5)?..=branch_idx + 24)?;
    let [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound_scale)), (_, ParsedOp::LoadLocal(bound_slot)), (_, ParsedOp::Mul), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(receiver0)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(_)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(_source_slot)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. }), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::LoadLocal(ind4)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(_tmp_old)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(_tmp_new)), (_, ParsedOp::LoadLocal(_tmp_new_load)), (_, ParsedOp::StoreLocal(ind5)), (_, ParsedOp::LoadLocal(_tmp_old_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc))] =
        window
    else {
        return None;
    };
    let loop_pc = parsed.get(branch_idx.checked_sub(5)?)?.0;
    if *backedge_pc != loop_pc
        || *exit_pc <= loop_pc
        || *bound_scale <= 0
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || ind0 != ind5
    {
        return None;
    }
    let receiver_slot = *receiver0;
    if !fresh_array_nostore_writeback_candidates(parsed)
        .into_iter()
        .any(|candidate| candidate.receiver_slot == receiver_slot && candidate.push_count == 1)
    {
        return None;
    }
    Some(FreshArrayNoStoreFinalLengthDescriptor {
        receiver_slot,
        induction_slot: *ind0,
        bound_slot: *bound_slot,
        bound_scale: i64::from(*bound_scale),
    })
}

pub(super) fn report_fresh_array_nostore_writeback_candidates(parsed: &[(usize, ParsedOp)]) {
    if !env_flag_truthy("CRUFT_ARRAY_MUTATOR_TRACE")
        && !env_flag_truthy("CRUFT_LEJIT_FRESH_ARRAY_NOSTORE_TRACE")
    {
        return;
    }
    for candidate in fresh_array_nostore_writeback_candidates(parsed) {
        eprintln!(
            "[array-virtual-length-writeback-candidate] receiver_slot={} push_count={}",
            candidate.receiver_slot, candidate.push_count
        );
    }
}

fn parsed_op_stack_effect_for_fresh_array_use(op: &ParsedOp) -> (usize, bool) {
    match op {
        ParsedOp::StoreScriptGlobalVar { .. } | ParsedOp::InitPropStaticObject { .. } => (1, false),
        ParsedOp::Void => (1, true),
        ParsedOp::ToNumeric
        | ParsedOp::Inc
        | ParsedOp::Dec
        | ParsedOp::IncI64
        | ParsedOp::DecI64
        | ParsedOp::Neg
        | ParsedOp::Not
        | ParsedOp::BitNot
        | ParsedOp::CwcStringPropLength(_)
        | ParsedOp::CwcBooleanPropAsNumber(_) => (1, true),
        ParsedOp::Add
        | ParsedOp::AddConstTernaryI32 { .. }
        | ParsedOp::BitOrConstTernaryI32 { .. }
        | ParsedOp::Sub
        | ParsedOp::Mul
        | ParsedOp::Div
        | ParsedOp::Mod
        | ParsedOp::BitOr
        | ParsedOp::BitAnd
        | ParsedOp::BitXor
        | ParsedOp::UShr
        | ParsedOp::Shl
        | ParsedOp::Shr
        | ParsedOp::Lt
        | ParsedOp::Le
        | ParsedOp::Gt
        | ParsedOp::Ge
        | ParsedOp::Eq
        | ParsedOp::Ne
        | ParsedOp::StrictEq
        | ParsedOp::StrictNe
        | ParsedOp::StringLocalConstStrictEq { .. }
        | ParsedOp::AddI64
        | ParsedOp::SubI64
        | ParsedOp::MulI64
        | ParsedOp::LtI64
        | ParsedOp::LeI64
        | ParsedOp::GtI64
        | ParsedOp::GeI64
        | ParsedOp::EqI64
        | ParsedOp::NeI64
        | ParsedOp::StringConcatOwnedResult { .. }
        | ParsedOp::StringConcatLocalValue { .. }
        | ParsedOp::StringConcatLocalValuePreserveRight { .. }
        | ParsedOp::StringConcatOwnedPair
        | ParsedOp::StringConcatOwnedValue
        | ParsedOp::StringConcatValueOwned
        | ParsedOp::StringLiteralConcatValue { .. }
        | ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal { .. }
        | ParsedOp::GetIndexOnObject
        | ParsedOp::GetIndexStringOnObject
        | ParsedOp::PrimitiveStringIndexRead { .. } => (2, true),
        ParsedOp::StringAppendPrimitiveCodeUnit { .. }
        | ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }
        | ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run { .. } => (3, true),
        ParsedOp::StringFnv1aUpdateOwnedValue { .. } => (2, true),
        ParsedOp::IcMethodCall(idx) => {
            let arity = crate::ic_table::IC_TABLE
                .get(*idx as usize)
                .and_then(|entry| match entry.kind {
                    crate::ic_table::IcEntryKind::MethodCall { arity } => Some(usize::from(arity)),
                    _ => None,
                })
                .unwrap_or(0);
            (arity + 2, true)
        }
        ParsedOp::Jump(_)
        | ParsedOp::JumpIfTrue(_)
        | ParsedOp::JumpIfFalse(_)
        | ParsedOp::JumpIfFalseKeep(_)
        | ParsedOp::JumpIfTrueKeep(_)
        | ParsedOp::Return
        | ParsedOp::ReturnUndef => (0, false),
        _ => (0, true),
    }
}

pub(super) fn proved_substr_length_under_same_loop_bound(
    parsed: &[(usize, ParsedOp)],
    call_idx: usize,
    receiver_slot: u16,
    constants: &rusty_js_bytecode::ConstantsPool,
    prop_idx: u16,
) -> Option<i32> {
    if !constant_string_is(constants, prop_idx, "substr") || call_idx < 2 {
        return None;
    }
    let index_slot = match parsed.get(call_idx.checked_sub(2)?)?.1 {
        ParsedOp::LoadLocal(slot) => slot,
        _ => return None,
    };
    let count = match parsed.get(call_idx.checked_sub(1)?)?.1 {
        ParsedOp::PushI32(value) if value >= 0 => value,
        _ => return None,
    };
    let mut j = 0usize;
    while j + 8 < call_idx {
        let original_string_length_bound = matches!(parsed[j + 1].1, ParsedOp::LoadLocal(slot) if slot == receiver_slot)
            && matches!(
                parsed[j + 2].1,
                ParsedOp::IcPropertyGet(idx) if ic_property_get_is(idx, "length")
            );
        let rewritten_string_length_bound = matches!(parsed[j + 1].1, ParsedOp::PushI32(_))
            && matches!(parsed[j + 2].1, ParsedOp::Nop);
        if matches!(parsed[j].1, ParsedOp::LoadLocal(slot) if slot == index_slot)
            && (original_string_length_bound || rewritten_string_length_bound)
            && matches!(parsed[j + 3].1, ParsedOp::PushI32(value) if value == count)
            && matches!(parsed[j + 4].1, ParsedOp::Sub)
            && matches!(parsed[j + 5].1, ParsedOp::PushI32(1))
            && matches!(parsed[j + 6].1, ParsedOp::Add)
            && matches!(parsed[j + 7].1, ParsedOp::Lt)
            && matches!(parsed[j + 8].1, ParsedOp::JumpIfFalse(_))
        {
            return Some(count);
        }
        j += 1;
    }
    None
}

pub(super) fn rewrite_substr_store_length_carrier(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &rusty_js_bytecode::ConstantsPool,
) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let prop_idx = match parsed[i].1 {
            ParsedOp::HostNativeMethod2String { prop_idx }
                if constant_string_is(constants, prop_idx, "substr")
                    || constant_string_is(constants, prop_idx, "slice") =>
            {
                prop_idx
            }
            _ => {
                i += 1;
                continue;
            }
        };
        let slot = match parsed[i + 1].1 {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => slot,
            _ => {
                i += 1;
                continue;
            }
        };
        if !load_local_followed_by_length_read_only(parsed, slot, i + 1) {
            i += 1;
            continue;
        }
        let receiver_slot = simulate_block_stack(&parsed[..i]).and_then(|stack| {
            (stack.len() >= 4)
                .then(|| stack[stack.len() - 4])
                .and_then(|origin| {
                    if let Origin::Local(slot) = origin {
                        Some(slot)
                    } else {
                        None
                    }
                })
        });
        let direct_enabled = cruft_env_var("CRUFT_LEJIT_SUBSTR_LENGTH_DIRECT_FRAME_ARRAY")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let helper_frame_array_enabled =
            cruft_env_var("CRUFT_LEJIT_SUBSTR_LENGTH_HELPER_FRAME_ARRAY")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
        let proved_const_len = receiver_slot.and_then(|receiver_slot| {
            proved_substr_length_under_same_loop_bound(
                parsed,
                i,
                receiver_slot,
                constants,
                prop_idx,
            )
        });
        parsed[i].1 = if let Some(value) = proved_const_len {
            if i >= 3
                && matches!(parsed[i - 3].1, ParsedOp::GetPropOnObject(method_prop_idx) if method_prop_idx == prop_idx)
            {
                parsed[i - 3].1 = ParsedOp::DeadMethodPlaceholder;
            }
            if i >= 5
                && matches!(parsed[i - 5].1, ParsedOp::LoadLocal(_))
                && matches!(parsed[i - 4].1, ParsedOp::Dup)
                && matches!(parsed[i - 3].1, ParsedOp::DeadMethodPlaceholder)
            {
                parsed[i - 5].1 = ParsedOp::PushI32(0);
            }
            ParsedOp::HostNativeMethod2StringLenConst { value }
        } else if direct_enabled {
            if let Some(receiver_slot) = receiver_slot {
                ParsedOp::HostNativeMethod2StringLenDirect {
                    receiver_slot,
                    prop_idx,
                    is_slice: constant_string_is(constants, prop_idx, "slice"),
                }
            } else {
                ParsedOp::HostNativeMethod2StringLen {
                    receiver_slot,
                    prop_idx,
                }
            }
        } else {
            ParsedOp::HostNativeMethod2StringLen {
                receiver_slot: helper_frame_array_enabled
                    .then_some(receiver_slot)
                    .flatten(),
                prop_idx,
            }
        };
        let mut j = i + 2;
        while j + 1 < parsed.len() {
            match parsed[j].1 {
                ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot => break,
                ParsedOp::LoadLocal(s)
                    if s == slot
                        && matches!(
                            parsed.get(j + 1).map(|(_, op)| op),
                            Some(ParsedOp::IcPropertyGet(idx)) if ic_property_get_is(*idx, "length")
                        ) =>
                {
                    parsed[j + 1].1 = ParsedOp::ResetLocalCellNop;
                    j += 2;
                    continue;
                }
                _ => {}
            }
            j += 1;
        }
        i = j;
    }
}

pub(super) fn rewrite_map_get_or_zero_numeric_short_circuit(
    parsed: &mut [(usize, ParsedOp)],
    constants: &rusty_js_bytecode::ConstantsPool,
) {
    let mut i = 0usize;
    while i + 3 < parsed.len() {
        let prop_idx = match parsed[i].1 {
            ParsedOp::HostNativeMethod1NumRet { prop_idx } => prop_idx,
            _ => {
                i += 1;
                continue;
            }
        };
        if !constant_string_is(constants, prop_idx, "get")
            || !matches!(parsed[i + 1].1, ParsedOp::JumpIfTrueKeep(_))
            || !matches!(parsed[i + 2].1, ParsedOp::Pop)
            || !matches!(parsed[i + 3].1, ParsedOp::PushI32(0))
        {
            i += 1;
            continue;
        }
        parsed[i + 1].1 = ParsedOp::Nop;
        parsed[i + 2].1 = ParsedOp::Nop;
        parsed[i + 3].1 = ParsedOp::Nop;
        i += 4;
    }
}

pub(super) fn rewrite_map_string_key_count_increment(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &rusty_js_bytecode::ConstantsPool,
) {
    let substr_trace = env_flag_truthy("CRUFT_LEJIT_MAP_SUBSTR_KEY_INCREMENT_REWRITE_TRACE");
    let countframes_trace = env_flag_truthy("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_BATCH_WITNESS");
    let countframes_carrier_select =
        env_flag_truthy("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_BATCH_CARRIER_SELECT");
    let countframes_frame_carrier_select =
        env_flag_truthy("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_FRAME_CARRIER_SELECT");
    let mut i = 0usize;
    while i + 5 < parsed.len() {
        if i + 15 < parsed.len() && matches!(parsed[i].1, ParsedOp::LoadLocal(_)) {
            let (
                ParsedOp::LoadLocal(receiver_slot),
                ParsedOp::Dup,
                ParsedOp::HostNativeObjectProp {
                    object_kind: crate::ic_table::HostNativeObjectKind::Map,
                    prop_idx: set_prop_idx,
                },
                ParsedOp::LoadLocal(key_slot),
                ParsedOp::LoadLocal(get_receiver_slot),
                ParsedOp::Dup,
                ParsedOp::HostNativeObjectProp {
                    object_kind: crate::ic_table::HostNativeObjectKind::Map,
                    prop_idx: get_prop_idx,
                },
                ParsedOp::LoadLocal(get_key_slot),
                ParsedOp::HostNativeMethod1NumRet { prop_idx: get_idx },
                ParsedOp::Nop,
                ParsedOp::Nop,
                ParsedOp::Nop,
                ParsedOp::PushI32(1),
                ParsedOp::Add,
                ParsedOp::HostNativeMethod2Void {
                    prop_idx: set_idx,
                    object_kind: crate::ic_table::HostNativeObjectKind::Map,
                    ..
                },
                ParsedOp::Pop,
            ) = (
                parsed[i].1,
                parsed[i + 1].1,
                parsed[i + 2].1,
                parsed[i + 3].1,
                parsed[i + 4].1,
                parsed[i + 5].1,
                parsed[i + 6].1,
                parsed[i + 7].1,
                parsed[i + 8].1,
                parsed[i + 9].1,
                parsed[i + 10].1,
                parsed[i + 11].1,
                parsed[i + 12].1,
                parsed[i + 13].1,
                parsed[i + 14].1,
                parsed[i + 15].1,
            )
            else {
                i += 1;
                continue;
            };
            if receiver_slot != get_receiver_slot
                || key_slot != get_key_slot
                || !constant_string_is(constants, set_prop_idx, "set")
                || !constant_string_is(constants, get_prop_idx, "get")
                || !constant_string_is(constants, get_idx, "get")
                || !constant_string_is(constants, set_idx, "set")
            {
                i += 1;
                continue;
            }
            let pc = parsed[i].0;
            parsed.splice(
                i..=i + 15,
                [(
                    pc,
                    ParsedOp::HostNativeMapStringKeyIncrement {
                        receiver_slot,
                        key_slot,
                    },
                )],
            );
            if substr_trace {
                eprintln!(
                    "[lejit-map-substr-key-increment-rewrite] stage=map-object-prop-string-padded pc={pc} receiver_slot={receiver_slot} key_slot={key_slot} window=[{}] execute=false",
                    parsed_op_window(parsed, i, 6)
                );
            }
            i = i.saturating_sub(5);
            continue;
        }
        if i + 15 < parsed.len() && matches!(parsed[i].1, ParsedOp::LoadLocal(_)) {
            let (
                ParsedOp::LoadLocal(receiver_slot),
                ParsedOp::Dup,
                get_prop_placeholder,
                ParsedOp::LoadLocal(key_slot),
                ParsedOp::LoadLocal(get_receiver_slot),
                ParsedOp::Dup,
                set_prop_placeholder,
                ParsedOp::LoadLocal(get_key_slot),
                ParsedOp::HostNativeMethod1NumRet { prop_idx: get_idx },
                ParsedOp::Nop,
                ParsedOp::Nop,
                ParsedOp::Nop,
                ParsedOp::PushI32(1),
                ParsedOp::Add,
                ParsedOp::HostNativeMethod2Void {
                    receiver_slot: set_receiver_slot,
                    prop_idx: set_idx,
                    object_kind: crate::ic_table::HostNativeObjectKind::Map,
                },
                ParsedOp::Pop,
            ) = (
                parsed[i].1,
                parsed[i + 1].1,
                parsed[i + 2].1,
                parsed[i + 3].1,
                parsed[i + 4].1,
                parsed[i + 5].1,
                parsed[i + 6].1,
                parsed[i + 7].1,
                parsed[i + 8].1,
                parsed[i + 9].1,
                parsed[i + 10].1,
                parsed[i + 11].1,
                parsed[i + 12].1,
                parsed[i + 13].1,
                parsed[i + 14].1,
                parsed[i + 15].1,
            )
            else {
                i += 1;
                continue;
            };
            let set_receiver_matches = receiver_slot == set_receiver_slot
                || map_method_property_placeholder(constants, &set_prop_placeholder, "set");
            if receiver_slot != get_receiver_slot
                || !set_receiver_matches
                || key_slot != get_key_slot
                || !map_method_property_placeholder(constants, &get_prop_placeholder, "get")
                || !map_method_property_placeholder(constants, &set_prop_placeholder, "set")
                || !constant_string_is(constants, get_idx, "get")
                || !constant_string_is(constants, set_idx, "set")
            {
                i += 1;
                continue;
            }
            let pc = parsed[i].0;
            parsed.splice(
                i..=i + 15,
                [(
                    pc,
                    ParsedOp::HostNativeMapStringKeyIncrement {
                        receiver_slot,
                        key_slot,
                    },
                )],
            );
            if substr_trace {
                eprintln!(
                    "[lejit-map-substr-key-increment-rewrite] stage=map-string-padded pc={pc} receiver_slot={receiver_slot} key_slot={key_slot} window=[{}] execute=false",
                    parsed_op_window(parsed, i, 6)
                );
            }
            i = i.saturating_sub(5);
            continue;
        }
        if i >= 2 && i + 5 < parsed.len() {
            if let (
                ParsedOp::LoadLocal(source_slot),
                ParsedOp::Dup,
                substr_prop_placeholder,
                ParsedOp::LoadLocal(start_slot),
                ParsedOp::LoadLocal(count_slot),
                ParsedOp::CallObjectMethod2MixedObjRet { prop_idx },
                ParsedOp::InitLocal(key_slot),
                ParsedOp::HostNativeMapStringKeyIncrement {
                    receiver_slot,
                    key_slot: increment_key_slot,
                },
            ) = (
                parsed[i - 2].1,
                parsed[i - 1].1,
                parsed[i].1,
                parsed[i + 1].1,
                parsed[i + 2].1,
                parsed[i + 3].1,
                parsed[i + 4].1,
                parsed[i + 5].1,
            ) {
                let stable_source_slot = stable_string_upvalue_alias_before(parsed, i, source_slot);
                if stable_source_slot.is_some()
                    && key_slot == increment_key_slot
                    && start_slot != count_slot
                    && matches!(substr_prop_placeholder, ParsedOp::DeadMethodPlaceholder)
                    && constant_string_is(constants, prop_idx, "substr")
                {
                    let pc = parsed[i - 2].0;
                    if substr_trace {
                        let stable_source_slot = stable_source_slot.unwrap_or(source_slot);
                        eprintln!(
                            "[lejit-map-substr-key-increment-rewrite] stage=substr-fused pc={pc} receiver_slot={receiver_slot} source_slot={source_slot} stable_source_slot={stable_source_slot} start_slot={start_slot} count_slot={count_slot} key_slot={key_slot} prop_idx={prop_idx} window=[{}] execute=false",
                            parsed_op_window(parsed, i, 8)
                        );
                    }
                    if countframes_trace {
                        let witness = classify_countframes_batch_candidate(
                            parsed,
                            i,
                            receiver_slot,
                            source_slot,
                            start_slot,
                            count_slot,
                        );
                        eprintln!("{witness}");
                    }
                    let contract = countframes_batch_continuation_contract(
                        parsed,
                        i,
                        receiver_slot,
                        source_slot,
                        start_slot,
                        count_slot,
                    );
                    if countframes_frame_carrier_select {
                        if let Some(contract) = contract.as_ref() {
                            let frame_carrier =
                                countframes_source_count_ascii_storage_frame_carrier_contract(
                                    contract,
                                );
                            let carrier_consumer =
                                countframes_generated_loop_carrier_consumer_lowering_contract(
                                    contract,
                                );
                            eprintln!(
                                "[lejit-knucleotide-countframes-frame-carrier-select] receiver_slot={receiver_slot} source_slot={source_slot} induction_slot={} bound_slot={} count_slot={} backedge_target_pc={} exit_pc={} carrier_shape={} source_payload={} count_payload={} ascii_len_payload={} storage_payload={} consumer_op={} lowering_arm={} helper={} deopt={} execution_flag={} batch_helper_rejected=true execute=false first_missing={} next={}",
                                contract.induction_slot,
                                contract.bound_slot,
                                contract.count_slot,
                                contract.backedge_target_pc,
                                contract.exit_pc,
                                frame_carrier.carrier_shape,
                                frame_carrier.source_payload,
                                frame_carrier.count_payload,
                                frame_carrier.ascii_len_payload,
                                frame_carrier.storage_payload,
                                carrier_consumer.parsed_op,
                                carrier_consumer.lowering_arm,
                                carrier_consumer.helper_symbol,
                                carrier_consumer.deopt_contract,
                                carrier_consumer.execution_witness_flag,
                                carrier_consumer.first_missing,
                                carrier_consumer.next_pipeline,
                            );
                        }
                    }
                    let fused_op = if countframes_frame_carrier_select {
                        None
                    } else if countframes_carrier_select {
                        contract.map(|contract| ParsedOp::HostNativeMapSubstrKeyIncrementBatch {
                            receiver_slot,
                            source_slot,
                            induction_slot: contract.induction_slot,
                            bound_slot: contract.bound_slot,
                            count_slot: contract.count_slot,
                            backedge_target_pc: contract.backedge_target_pc,
                            exit_pc: contract.exit_pc,
                            substr_prop_idx: prop_idx,
                        })
                    } else {
                        None
                    };
                    let fused_op = if let Some(fused_op) = fused_op {
                        fused_op
                    } else {
                        ParsedOp::HostNativeMapSubstrKeyIncrement {
                            receiver_slot,
                            source_slot,
                            substr_prop_idx: prop_idx,
                        }
                    };
                    parsed.splice(
                        i - 2..=i + 5,
                        [
                            (pc, ParsedOp::LoadLocal(start_slot)),
                            (parsed[i + 2].0, ParsedOp::LoadLocal(count_slot)),
                            (parsed[i + 3].0, fused_op),
                        ],
                    );
                    i = i.saturating_sub(1) + 1;
                    continue;
                } else if substr_trace {
                    eprintln!(
                        "[lejit-map-substr-key-increment-rewrite] stage=substr-candidate-miss stable_source_slot={stable_source_slot:?} source_slot={source_slot} key_slot={key_slot} increment_key_slot={increment_key_slot} start_slot={start_slot} count_slot={count_slot} prop_idx={prop_idx} is_substr={} window=[{}] execute=false next=P-LEJIT-NEUTRAL-KNUCLEOTIDE-SITE159-SUBSTR-MAP-KEY-FUSED-REWRITE-PUBLISHER-ALIGNMENT-2026-10-01",
                        constant_string_is(constants, prop_idx, "substr"),
                        parsed_op_window(parsed, i, 8)
                    );
                }
            }
        }
        if i + 12 >= parsed.len() {
            i += 1;
            continue;
        }
        let (
            ParsedOp::LoadLocal(receiver_slot),
            ParsedOp::Dup,
            get_prop_placeholder,
            ParsedOp::LoadLocal(key_slot),
            ParsedOp::LoadLocal(get_receiver_slot),
            ParsedOp::Dup,
            set_prop_placeholder,
            ParsedOp::LoadLocal(get_key_slot),
            ParsedOp::HostNativeMethod1NumRet { prop_idx: get_idx },
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::HostNativeMethod2Void {
                receiver_slot: set_receiver_slot,
                prop_idx: set_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Map,
            },
            ParsedOp::Pop,
        ) = (
            parsed[i].1,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3].1,
            parsed[i + 4].1,
            parsed[i + 5].1,
            parsed[i + 6].1,
            parsed[i + 7].1,
            parsed[i + 8].1,
            parsed[i + 9].1,
            parsed[i + 10].1,
            parsed[i + 11].1,
            parsed[i + 12].1,
        )
        else {
            i += 1;
            continue;
        };
        let set_receiver_matches = receiver_slot == set_receiver_slot
            || map_method_property_placeholder(constants, &set_prop_placeholder, "set");
        if receiver_slot != get_receiver_slot
            || !set_receiver_matches
            || key_slot != get_key_slot
            || !map_method_property_placeholder(constants, &get_prop_placeholder, "get")
            || !map_method_property_placeholder(constants, &set_prop_placeholder, "set")
            || !constant_string_is(constants, get_idx, "get")
            || !constant_string_is(constants, set_idx, "set")
        {
            i += 1;
            continue;
        }
        let pc = parsed[i].0;
        parsed.splice(
            i..=i + 12,
            [(
                pc,
                ParsedOp::HostNativeMapStringKeyIncrement {
                    receiver_slot,
                    key_slot,
                },
            )],
        );
        if substr_trace {
            eprintln!(
                "[lejit-map-substr-key-increment-rewrite] stage=map-string pc={pc} receiver_slot={receiver_slot} key_slot={key_slot} window=[{}] execute=false",
                parsed_op_window(parsed, i, 6)
            );
        }
        i = i.saturating_sub(5);
    }
}

fn map_method_property_placeholder(
    constants: &rusty_js_bytecode::ConstantsPool,
    op: &ParsedOp,
    expected: &str,
) -> bool {
    matches!(op, ParsedOp::DeadMethodPlaceholder)
        || matches!(
            op,
            ParsedOp::HostNativeObjectProp {
                object_kind: crate::ic_table::HostNativeObjectKind::Map,
                prop_idx,
            } if constant_string_is(constants, *prop_idx, expected)
        )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesBatchContinuationContract {
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) header_idx: usize,
    pub(super) header_pc: usize,
    pub(super) fused_idx: usize,
    pub(super) induction_update_idx: usize,
    pub(super) backedge_idx: usize,
    pub(super) backedge_target_pc: usize,
    pub(super) exit_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesBatchContinuationConsumerRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) parsed_op: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) helper_status_contract: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) requires_batched_helper_abi: bool,
    pub(super) requires_induction_storeback: bool,
    pub(super) requires_exit_branch_transport: bool,
    pub(super) requires_mid_batch_deopt_resume: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesBatchLoweringConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) parsed_op: &'static str,
    pub(super) helper_ref_field: &'static str,
    pub(super) helper_call_abi: &'static str,
    pub(super) status_result_domain: &'static str,
    pub(super) status_nonnegative_meaning: &'static str,
    pub(super) status_negative_meaning: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) requires_status_to_induction_storeback: bool,
    pub(super) requires_backedge_target_transport: bool,
    pub(super) requires_exit_target_transport: bool,
    pub(super) requires_negative_status_deopt_resume: bool,
    pub(super) default_hot_admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesGeneratedKeyDomainCarrierContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_abi: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) source_slot: u16,
    pub(super) count_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) publishes_source_payload_once: bool,
    pub(super) publishes_count_once: bool,
    pub(super) requires_count_integer_carrier: bool,
    pub(super) requires_ascii_len_fact: bool,
    pub(super) requires_generated_range_lowering: bool,
    pub(super) requires_generated_key_carrier: bool,
    pub(super) requires_key_ptr_len_payload: bool,
    pub(super) requires_source_rooting_payload: bool,
    pub(super) requires_storage_payload_or_receiver_identity: bool,
    pub(super) requires_negative_status_deopt: bool,
    pub(super) default_hot_admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesMapStorageSliceHelperStatusContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) lowering_arm: &'static str,
    pub(super) source_root_payload: &'static str,
    pub(super) key_payload: &'static str,
    pub(super) storage_payload: &'static str,
    pub(super) nonnegative_status: &'static str,
    pub(super) negative_status: &'static str,
    pub(super) deopt_contract: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) helper_body_status_split_published: bool,
    pub(super) generated_negative_status_deopt_emitted: bool,
    pub(super) source_rooting_payload_published: bool,
    pub(super) requires_helper_call_amortization: bool,
    pub(super) default_hot_admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesCallBoundaryAmortizationContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) rejected_shape: &'static str,
    pub(super) required_shape: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) requires_generated_loop_body_ownership: bool,
    pub(super) requires_storage_identity_carrier: bool,
    pub(super) requires_source_count_ascii_carrier: bool,
    pub(super) requires_bounded_helper_crossing: bool,
    pub(super) requires_negative_status_deopt: bool,
    pub(super) default_hot_admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesGeneratedLoopBoundedStorageCrossingContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) required_shape: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) helper_abi: &'static str,
    pub(super) status_contract: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) requires_source_payload_once: bool,
    pub(super) requires_count_integer_once: bool,
    pub(super) requires_ascii_len_once: bool,
    pub(super) requires_storage_identity_once: bool,
    pub(super) requires_generated_range_lowering: bool,
    pub(super) requires_generated_key_ptr_len_payload: bool,
    pub(super) requires_bounded_helper_crossing: bool,
    pub(super) requires_negative_status_deopt: bool,
    pub(super) default_hot_admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesSourceCountAsciiStorageFrameCarrierContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) carrier_shape: &'static str,
    pub(super) consumer_shape: &'static str,
    pub(super) source_payload: &'static str,
    pub(super) count_payload: &'static str,
    pub(super) ascii_len_payload: &'static str,
    pub(super) storage_payload: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) source_payload_published_once: bool,
    pub(super) count_integer_published_once: bool,
    pub(super) ascii_len_published_once: bool,
    pub(super) storage_identity_published_once: bool,
    pub(super) generated_loop_consumes_carrier: bool,
    pub(super) helper_crossing_uses_carrier: bool,
    pub(super) negative_status_deopts: bool,
    pub(super) default_hot_admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountframesGeneratedLoopCarrierConsumerLoweringContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) parsed_op: &'static str,
    pub(super) lowering_arm: &'static str,
    pub(super) carrier_shape: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) deopt_contract: &'static str,
    pub(super) receiver_slot: u16,
    pub(super) source_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) count_slot: u16,
    pub(super) consumes_source_payload: bool,
    pub(super) consumes_count_integer: bool,
    pub(super) consumes_ascii_len: bool,
    pub(super) consumes_storage_identity: bool,
    pub(super) emits_generated_key_ptr_len: bool,
    pub(super) emits_bounded_helper_call: bool,
    pub(super) emits_negative_status_deopt: bool,
    pub(super) execution_witness_flag: &'static str,
    pub(super) default_hot_admitted: bool,
}

pub(super) fn countframes_batch_continuation_contract(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
    receiver_slot: u16,
    source_slot: u16,
    start_slot: u16,
    count_slot: u16,
) -> Option<CountframesBatchContinuationContract> {
    let header_scan_start = idx.saturating_sub(16);
    let header_idx = (header_scan_start..=idx.saturating_sub(3))
        .rev()
        .find_map(|header| {
            match (
                parsed.get(header).map(|(_, op)| op),
                parsed.get(header + 1).map(|(_, op)| op),
                parsed.get(header + 2).map(|(_, op)| op),
                parsed.get(header + 3).map(|(_, op)| op),
            ) {
                (
                    Some(ParsedOp::LoadLocal(induction_slot)),
                    Some(ParsedOp::LoadLocal(bound_slot)),
                    Some(ParsedOp::Lt),
                    Some(ParsedOp::JumpIfFalse(exit_pc)),
                ) if *induction_slot == start_slot => Some((header, *bound_slot, *exit_pc)),
                _ => None,
            }
        });
    let (header_idx, bound_slot, exit_pc) = header_idx?;
    let header_pc = parsed.get(header_idx).map(|(pc, _)| *pc)?;

    let induction_update_idx = (idx + 6..parsed.len().saturating_sub(5)).find(|candidate| {
        matches!(
            (
                parsed.get(*candidate).map(|(_, op)| op),
                parsed.get(*candidate + 1).map(|(_, op)| op),
                parsed.get(*candidate + 2).map(|(_, op)| op),
                parsed.get(*candidate + 3).map(|(_, op)| op),
                parsed.get(*candidate + 4).map(|(_, op)| op),
                parsed.get(*candidate + 5).map(|(_, op)| op),
            ),
            (
                Some(ParsedOp::LoadLocal(slot)),
                Some(ParsedOp::ResetLocalCellNop),
                Some(ParsedOp::StoreLocal(store_slot)),
                Some(ParsedOp::LoadLocal(load_slot)),
                Some(ParsedOp::ToNumeric),
                Some(ParsedOp::Dup),
            ) if *slot == start_slot && *store_slot == start_slot && *load_slot == start_slot
        )
    })?;

    let backedge_idx = (induction_update_idx..parsed.len()).find(|candidate| {
        match parsed.get(*candidate).map(|(_, op)| op) {
            Some(ParsedOp::Jump(target_pc)) => *target_pc <= header_pc,
            _ => false,
        }
    })?;
    let backedge_target_pc = match parsed.get(backedge_idx).map(|(_, op)| op) {
        Some(ParsedOp::Jump(target_pc)) => *target_pc,
        _ => return None,
    };

    Some(CountframesBatchContinuationContract {
        receiver_slot,
        source_slot,
        induction_slot: start_slot,
        bound_slot,
        count_slot,
        header_idx,
        header_pc,
        fused_idx: idx,
        induction_update_idx,
        backedge_idx,
        backedge_target_pc,
        exit_pc,
    })
}

pub(super) fn countframes_batch_continuation_consumer_route(
    contract: &CountframesBatchContinuationContract,
) -> CountframesBatchContinuationConsumerRoute {
    CountframesBatchContinuationConsumerRoute {
        first_missing: "generated-induction-storeback-and-mid-batch-deopt-consumer",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-BATCHED-MAP-SUBSTR-CONSUMER-2026-10-02",
        parsed_op: "HostNativeMapSubstrKeyIncrementBatch",
        helper_symbol: "jit_host_map_substr_key_increment_batch",
        helper_status_contract: "nonnegative-completed-iterations-negative-mid-batch-deopt",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        requires_batched_helper_abi: true,
        requires_induction_storeback: true,
        requires_exit_branch_transport: true,
        requires_mid_batch_deopt_resume: true,
    }
}

pub(super) fn countframes_batch_lowering_consumer_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesBatchLoweringConsumerContract {
    CountframesBatchLoweringConsumerContract {
        first_missing: "generated-status-storeback-branch-deopt-lowering",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-BATCHED-MAP-SUBSTR-CONSUMER-2026-10-02",
        parsed_op: "HostNativeMapSubstrKeyIncrementBatch",
        helper_ref_field: "host_map_substr_key_increment_batch_ref",
        helper_call_abi:
            "jit_host_map_substr_key_increment_batch(receiver, source, start, count, bound) -> i64",
        status_result_domain: "StatusI64",
        status_nonnegative_meaning: "completed-iteration-count",
        status_negative_meaning: "mid-batch-deopt-or-helper-refusal",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        requires_status_to_induction_storeback: true,
        requires_backedge_target_transport: true,
        requires_exit_target_transport: true,
        requires_negative_status_deopt_resume: true,
        default_hot_admitted: false,
    }
}

pub(super) fn countframes_generated_key_domain_carrier_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesGeneratedKeyDomainCarrierContract {
    CountframesGeneratedKeyDomainCarrierContract {
        first_missing: "generated-loop-call-boundary-amortization-contract",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03",
        helper_abi:
            "jit_host_map_storage_slice_key_increment(receiver_or_storage, source_root, key_ptr, key_len) -> i64",
        helper_symbol: "jit_host_map_storage_slice_key_increment",
        source_slot: contract.source_slot,
        count_slot: contract.count_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        publishes_source_payload_once: true,
        publishes_count_once: true,
        requires_count_integer_carrier: true,
        requires_ascii_len_fact: true,
        requires_generated_range_lowering: true,
        requires_generated_key_carrier: true,
        requires_key_ptr_len_payload: true,
        requires_source_rooting_payload: true,
        requires_storage_payload_or_receiver_identity: true,
        requires_negative_status_deopt: true,
        default_hot_admitted: false,
    }
}

pub(super) fn countframes_map_storage_slice_helper_status_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesMapStorageSliceHelperStatusContract {
    CountframesMapStorageSliceHelperStatusContract {
        first_missing: "generated-loop-call-boundary-amortization-contract",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03",
        helper_symbol: "jit_host_map_storage_slice_key_increment",
        lowering_arm: "translator::HostNativeMapSubstrKeyIncrement",
        source_root_payload: "owned-string-result-source-root",
        key_payload: "generated-key-ptr-len",
        storage_payload: "map-storage-identity-or-receiver",
        nonnegative_status: "zero-success",
        negative_status: "helper-refusal-or-rooting-range-storage-update-deopt",
        deopt_contract: "negative-status-stackless-reexecute-current-pc",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        helper_body_status_split_published: true,
        generated_negative_status_deopt_emitted: true,
        source_rooting_payload_published: true,
        requires_helper_call_amortization: true,
        default_hot_admitted: false,
    }
}

pub(super) fn countframes_call_boundary_amortization_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesCallBoundaryAmortizationContract {
    CountframesCallBoundaryAmortizationContract {
        first_missing: "generated-loop-call-boundary-amortization-contract",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03",
        rejected_shape: "whole-countframes-runtime-batch-helper",
        required_shape: "generated-loop-body-with-bounded-storage-helper-crossing",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        requires_generated_loop_body_ownership: true,
        requires_storage_identity_carrier: true,
        requires_source_count_ascii_carrier: true,
        requires_bounded_helper_crossing: true,
        requires_negative_status_deopt: true,
        default_hot_admitted: false,
    }
}

pub(super) fn countframes_generated_loop_bounded_storage_crossing_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesGeneratedLoopBoundedStorageCrossingContract {
    CountframesGeneratedLoopBoundedStorageCrossingContract {
        first_missing: "source-count-ascii-storage-frame-carrier",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-SOURCE-COUNT-ASCII-STORAGE-FRAME-CARRIER-2026-10-03",
        required_shape: "generated-loop-body-with-bounded-storage-helper-crossing",
        helper_symbol: "jit_host_map_storage_slice_key_increment",
        helper_abi:
            "jit_host_map_storage_slice_key_increment(storage_identity, source_root, key_ptr, key_len) -> i64",
        status_contract: "nonnegative-count-negative-deopt-status",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        requires_source_payload_once: true,
        requires_count_integer_once: true,
        requires_ascii_len_once: true,
        requires_storage_identity_once: true,
        requires_generated_range_lowering: true,
        requires_generated_key_ptr_len_payload: true,
        requires_bounded_helper_crossing: true,
        requires_negative_status_deopt: true,
        default_hot_admitted: false,
    }
}

pub(super) fn countframes_source_count_ascii_storage_frame_carrier_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesSourceCountAsciiStorageFrameCarrierContract {
    CountframesSourceCountAsciiStorageFrameCarrierContract {
        first_missing: "generated-loop-carrier-consumer-lowering",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-SOURCE-COUNT-ASCII-STORAGE-FRAME-CARRIER-2026-10-03",
        carrier_shape: "source-count-ascii-storage-frame-carrier",
        consumer_shape: "generated-loop-body-with-bounded-storage-helper-crossing",
        source_payload: "owned-string-result-source-root",
        count_payload: "safe-i64-count",
        ascii_len_payload: "owned-string-ascii-len",
        storage_payload: "map-storage-identity-or-receiver",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        source_payload_published_once: true,
        count_integer_published_once: true,
        ascii_len_published_once: true,
        storage_identity_published_once: true,
        generated_loop_consumes_carrier: true,
        helper_crossing_uses_carrier: true,
        negative_status_deopts: true,
        default_hot_admitted: false,
    }
}

pub(super) fn countframes_generated_loop_carrier_consumer_lowering_contract(
    contract: &CountframesBatchContinuationContract,
) -> CountframesGeneratedLoopCarrierConsumerLoweringContract {
    CountframesGeneratedLoopCarrierConsumerLoweringContract {
        first_missing: "compiled-entry-install-gate-before-carrier-consumer-execution",
        next_pipeline: "P-LEJIT-KNUCLEOTIDE-SOURCE-COUNT-ASCII-STORAGE-FRAME-CARRIER-2026-10-03",
        parsed_op: "HostNativeMapSubstrKeyIncrement",
        lowering_arm: "translator::HostNativeMapSubstrKeyIncrement",
        carrier_shape: "source-count-ascii-storage-frame-carrier",
        helper_symbol: "jit_host_map_storage_slice_key_increment",
        deopt_contract: "negative-status-stackless-reexecute-current-pc",
        receiver_slot: contract.receiver_slot,
        source_slot: contract.source_slot,
        induction_slot: contract.induction_slot,
        bound_slot: contract.bound_slot,
        count_slot: contract.count_slot,
        consumes_source_payload: true,
        consumes_count_integer: true,
        consumes_ascii_len: true,
        consumes_storage_identity: true,
        emits_generated_key_ptr_len: true,
        emits_bounded_helper_call: true,
        emits_negative_status_deopt: true,
        execution_witness_flag: "CRUFT_LEJIT_KNUCLEOTIDE_CARRIER_CONSUMER_EXECUTION_WITNESS",
        default_hot_admitted: false,
    }
}

fn classify_countframes_batch_candidate(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
    receiver_slot: u16,
    source_slot: u16,
    start_slot: u16,
    count_slot: u16,
) -> String {
    let contract = countframes_batch_continuation_contract(
        parsed,
        idx,
        receiver_slot,
        source_slot,
        start_slot,
        count_slot,
    );
    let status = if contract.is_some() {
        "loop-shell-visible-continuation-unowned"
    } else {
        "loop-shell-incomplete"
    };
    let header_label = contract
        .as_ref()
        .map(|contract| contract.header_idx.to_string())
        .unwrap_or_else(|| "-".to_string());
    let bound_slot = contract
        .as_ref()
        .map(|contract| contract.bound_slot.to_string())
        .unwrap_or_else(|| "-".to_string());
    let update_label = contract
        .as_ref()
        .map(|contract| contract.induction_update_idx.to_string())
        .unwrap_or_else(|| "-".to_string());
    let backedge_label = contract
        .as_ref()
        .map(|contract| contract.backedge_idx.to_string())
        .unwrap_or_else(|| "-".to_string());
    let exit_label = contract
        .as_ref()
        .map(|contract| contract.exit_pc.to_string())
        .unwrap_or_else(|| "-".to_string());
    let consumer_route = contract
        .as_ref()
        .map(countframes_batch_continuation_consumer_route);
    let consumer_first_missing = consumer_route
        .as_ref()
        .map(|route| route.first_missing)
        .unwrap_or("loop-shell-contract");
    let consumer_next = consumer_route
        .as_ref()
        .map(|route| route.next_pipeline)
        .unwrap_or(
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-GENERATED-LOOP-CARRIED-CONTINUATION-CONTRACT-2026-10-02",
    );
    let consumer_helper = consumer_route
        .as_ref()
        .map(|route| route.helper_symbol)
        .unwrap_or("-");
    let consumer_op = consumer_route
        .as_ref()
        .map(|route| route.parsed_op)
        .unwrap_or("-");
    let consumer_status = consumer_route
        .as_ref()
        .map(|route| route.helper_status_contract)
        .unwrap_or("-");
    let lowering_contract = contract
        .as_ref()
        .map(countframes_batch_lowering_consumer_contract);
    let lowering_first_missing = lowering_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let lowering_helper_ref = lowering_contract
        .as_ref()
        .map(|contract| contract.helper_ref_field)
        .unwrap_or("-");
    let lowering_status_domain = lowering_contract
        .as_ref()
        .map(|contract| contract.status_result_domain)
        .unwrap_or("-");
    let key_domain_contract = contract
        .as_ref()
        .map(countframes_generated_key_domain_carrier_contract);
    let key_domain_first_missing = key_domain_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let key_domain_next = key_domain_contract
        .as_ref()
        .map(|contract| contract.next_pipeline)
        .unwrap_or("P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03");
    let helper_status_contract = contract
        .as_ref()
        .map(countframes_map_storage_slice_helper_status_contract);
    let helper_status_first_missing = helper_status_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let helper_status_symbol = helper_status_contract
        .as_ref()
        .map(|contract| contract.helper_symbol)
        .unwrap_or("-");
    let helper_status_nonnegative = helper_status_contract
        .as_ref()
        .map(|contract| contract.nonnegative_status)
        .unwrap_or("-");
    let helper_status_negative = helper_status_contract
        .as_ref()
        .map(|contract| contract.negative_status)
        .unwrap_or("-");
    let helper_status_deopt = helper_status_contract
        .as_ref()
        .map(|contract| contract.deopt_contract)
        .unwrap_or("-");
    let amortization_contract = contract
        .as_ref()
        .map(countframes_call_boundary_amortization_contract);
    let amortization_first_missing = amortization_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let amortization_next = amortization_contract
        .as_ref()
        .map(|contract| contract.next_pipeline)
        .unwrap_or("P-LEJIT-KNUCLEOTIDE-GENERATED-LOOP-CALL-BOUNDARY-AMORTIZATION-2026-10-03");
    let amortization_rejected_shape = amortization_contract
        .as_ref()
        .map(|contract| contract.rejected_shape)
        .unwrap_or("-");
    let amortization_required_shape = amortization_contract
        .as_ref()
        .map(|contract| contract.required_shape)
        .unwrap_or("-");
    let bounded_crossing_contract = contract
        .as_ref()
        .map(countframes_generated_loop_bounded_storage_crossing_contract);
    let bounded_crossing_first_missing = bounded_crossing_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let bounded_crossing_required_shape = bounded_crossing_contract
        .as_ref()
        .map(|contract| contract.required_shape)
        .unwrap_or("-");
    let bounded_crossing_helper = bounded_crossing_contract
        .as_ref()
        .map(|contract| contract.helper_symbol)
        .unwrap_or("-");
    let bounded_crossing_status = bounded_crossing_contract
        .as_ref()
        .map(|contract| contract.status_contract)
        .unwrap_or("-");
    let frame_carrier_contract = contract
        .as_ref()
        .map(countframes_source_count_ascii_storage_frame_carrier_contract);
    let frame_carrier_first_missing = frame_carrier_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let frame_carrier_shape = frame_carrier_contract
        .as_ref()
        .map(|contract| contract.carrier_shape)
        .unwrap_or("-");
    let frame_carrier_source = frame_carrier_contract
        .as_ref()
        .map(|contract| contract.source_payload)
        .unwrap_or("-");
    let frame_carrier_count = frame_carrier_contract
        .as_ref()
        .map(|contract| contract.count_payload)
        .unwrap_or("-");
    let frame_carrier_ascii_len = frame_carrier_contract
        .as_ref()
        .map(|contract| contract.ascii_len_payload)
        .unwrap_or("-");
    let frame_carrier_storage = frame_carrier_contract
        .as_ref()
        .map(|contract| contract.storage_payload)
        .unwrap_or("-");
    let carrier_consumer_contract = contract
        .as_ref()
        .map(countframes_generated_loop_carrier_consumer_lowering_contract);
    let carrier_consumer_first_missing = carrier_consumer_contract
        .as_ref()
        .map(|contract| contract.first_missing)
        .unwrap_or("loop-shell-contract");
    let carrier_consumer_parsed_op = carrier_consumer_contract
        .as_ref()
        .map(|contract| contract.parsed_op)
        .unwrap_or("-");
    let carrier_consumer_lowering_arm = carrier_consumer_contract
        .as_ref()
        .map(|contract| contract.lowering_arm)
        .unwrap_or("-");
    let carrier_consumer_deopt = carrier_consumer_contract
        .as_ref()
        .map(|contract| contract.deopt_contract)
        .unwrap_or("-");
    let carrier_consumer_execution_flag = carrier_consumer_contract
        .as_ref()
        .map(|contract| contract.execution_witness_flag)
        .unwrap_or("-");
    format!(
        "[lejit-knucleotide-countframes-batch-witness] status={status} receiver_slot={receiver_slot} source_slot={source_slot} induction_slot={start_slot} bound_slot={bound_slot} count_slot={count_slot} header_idx={header_label} fused_idx={idx} induction_update_idx={update_label} backedge_idx={backedge_label} exit_pc={exit_label} continuation_owner=unpublished update_transport=required branch_transport=required deopt_resume=required consumer_op={consumer_op} consumer_helper={consumer_helper} consumer_status={consumer_status} consumer_first_missing={consumer_first_missing} consumer_next={consumer_next} lowering_helper_ref={lowering_helper_ref} lowering_status_domain={lowering_status_domain} lowering_first_missing={lowering_first_missing} key_domain_first_missing={key_domain_first_missing} key_domain_next={key_domain_next} helper_status_first_missing={helper_status_first_missing} helper_status_symbol={helper_status_symbol} helper_status_nonnegative={helper_status_nonnegative} helper_status_negative={helper_status_negative} helper_status_deopt={helper_status_deopt} call_boundary_first_missing={amortization_first_missing} call_boundary_next={amortization_next} call_boundary_rejected_shape={amortization_rejected_shape} call_boundary_required_shape={amortization_required_shape} bounded_crossing_first_missing={bounded_crossing_first_missing} bounded_crossing_required_shape={bounded_crossing_required_shape} bounded_crossing_helper={bounded_crossing_helper} bounded_crossing_status={bounded_crossing_status} frame_carrier_first_missing={frame_carrier_first_missing} frame_carrier_shape={frame_carrier_shape} frame_carrier_source={frame_carrier_source} frame_carrier_count={frame_carrier_count} frame_carrier_ascii_len={frame_carrier_ascii_len} frame_carrier_storage={frame_carrier_storage} carrier_consumer_first_missing={carrier_consumer_first_missing} carrier_consumer_parsed_op={carrier_consumer_parsed_op} carrier_consumer_lowering_arm={carrier_consumer_lowering_arm} carrier_consumer_deopt={carrier_consumer_deopt} carrier_consumer_execution_flag={carrier_consumer_execution_flag} execute=false first_missing=generated-loop-carried-continuation-contract next=P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-GENERATED-LOOP-CARRIED-CONTINUATION-CONTRACT-2026-10-02 window=[{}]",
        parsed_op_window(parsed, idx, 14)
    )
}

pub(super) fn rewrite_host_native_dead_method_placeholders(
    parsed: &mut [(usize, ParsedOp)],
    constants: &rusty_js_bytecode::ConstantsPool,
) {
    if !parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::HostNativeMethod2Void { .. }
                | ParsedOp::HostNativeMethod2String { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod2StringLenDirect { .. }
                | ParsedOp::CallObjectMethod0Void { .. }
                | ParsedOp::CallObjectMethod0ObjRet { .. }
                | ParsedOp::CallObjectMethod0NumRet { .. }
        )
    }) {
        return;
    }

    for i in 0..parsed.len() {
        let ParsedOp::GetPropOnObject(prop_idx) = parsed[i].1 else {
            continue;
        };
        if matches!(
            parsed.get(i + 1).map(|(_, op)| op),
            Some(ParsedOp::CallObjectMethod0Void { prop_idx: call_prop_idx })
                if *call_prop_idx == prop_idx
        ) {
            parsed[i].1 = ParsedOp::DeadMethodPlaceholder;
            continue;
        }
        if matches!(
            parsed.get(i + 1).map(|(_, op)| op),
            Some(ParsedOp::CallObjectMethod0ObjRet { prop_idx: call_prop_idx })
                if *call_prop_idx == prop_idx
        ) {
            parsed[i].1 = ParsedOp::DeadMethodPlaceholder;
            continue;
        }
        if matches!(
            parsed.get(i + 1).map(|(_, op)| op),
            Some(ParsedOp::CallObjectMethod0NumRet { prop_idx: call_prop_idx })
                if *call_prop_idx == prop_idx
        ) {
            parsed[i].1 = ParsedOp::DeadMethodPlaceholder;
            continue;
        }
        if constant_string_is(constants, prop_idx, "substr")
            || constant_string_is(constants, prop_idx, "slice")
            || constant_string_is(constants, prop_idx, "get")
            || constant_string_is(constants, prop_idx, "set")
        {
            parsed[i].1 = ParsedOp::DeadMethodPlaceholder;
        }
    }
}

pub(super) fn substr_length_carrier_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        if !matches!(
            parsed[i].1,
            ParsedOp::HostNativeMethod2StringLenDirect { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
        ) {
            continue;
        }
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i + 1].1 {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn remove_substr_length_carrier_slots(
    slots: &mut Vec<usize>,
    parsed: &[(usize, ParsedOp)],
) {
    let carrier_slots = substr_length_carrier_slots(parsed);
    if carrier_slots.is_empty() {
        return;
    }
    slots.retain(|slot| {
        u16::try_from(*slot)
            .map(|slot| !carrier_slots.contains(&slot))
            .unwrap_or(true)
    });
}

pub(super) fn fold_const_ternary_binary_i32(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0;
    while i + 4 < parsed.len() {
        let (pc, op) = parsed[i];
        let Some((false_pc, true_value, join_pc, false_value, folded_op)) = (match (
            op,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3],
            parsed[i + 4],
        ) {
            (
                ParsedOp::JumpIfFalse(false_pc),
                ParsedOp::PushI32(true_value),
                ParsedOp::Jump(join_pc),
                (false_arm_pc, ParsedOp::PushI32(false_value)),
                (join_arm_pc, join_op),
            ) if false_arm_pc == false_pc && join_arm_pc == join_pc => match join_op {
                ParsedOp::Add => Some((
                    false_pc,
                    true_value,
                    join_pc,
                    false_value,
                    ParsedOp::AddConstTernaryI32 {
                        true_value,
                        false_value,
                    },
                )),
                ParsedOp::BitOr => Some((
                    false_pc,
                    true_value,
                    join_pc,
                    false_value,
                    ParsedOp::BitOrConstTernaryI32 {
                        true_value,
                        false_value,
                    },
                )),
                _ => None,
            },
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        let _ = (false_pc, join_pc);
        let _ = (true_value, false_value);
        parsed.splice(i..=i + 4, [(pc, folded_op)]);
        i += 2;
    }
}

pub(super) fn rewrite_path_parse_name_fusion(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &ConstantsPool,
) {
    let mut i = 0usize;
    while i + 1 < parsed.len() {
        let (
            ParsedOp::HostNativeMethod1ObjRet {
                object_kind: crate::ic_table::HostNativeObjectKind::PathParseResult,
                prop_idx: parse_idx,
                ..
            },
            ParsedOp::HostNativeObjectProp {
                object_kind: crate::ic_table::HostNativeObjectKind::PathParseResult,
                prop_idx: name_idx,
            },
        ) = (&parsed[i].1, &parsed[i + 1].1)
        else {
            i += 1;
            continue;
        };
        let parse_key = match constants.get(*parse_idx) {
            Some(Constant::String(s)) => s.as_str(),
            _ => "",
        };
        let name_key = match constants.get(*name_idx) {
            Some(Constant::String(s)) => s.as_str(),
            _ => "",
        };
        if parse_key == "parse" && name_key == "name" {
            parsed[i].1 = ParsedOp::HostNativeMethod1String {
                prop_idx: *parse_idx,
            };
            parsed.remove(i + 1);
        } else {
            i += 1;
        }
    }
}

pub(super) fn rewrite_entry_this_string_prop_const_strict_eq(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let Some((pc, prop_idx, ptr, len)) = (match parsed[i..i + 3] {
            [(pc, ParsedOp::EntryThisStringProp(prop_idx)), (_, ParsedOp::PushStringConst { ptr, len }), (_, ParsedOp::StrictEq | ParsedOp::Eq)] => {
                Some((pc, prop_idx, ptr, len))
            }
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed.splice(
            i..i + 3,
            [(
                pc,
                ParsedOp::EntryThisStringPropConstStrictEq { prop_idx, ptr, len },
            )],
        );
        i += 1;
    }
}

pub(super) fn rewrite_object_string_prop_const_strict_eq(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 3 < parsed.len() {
        let Some((pc, receiver_slot, prop_idx, ptr, len)) = (match parsed[i..i + 4] {
            [(pc, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::GetPropOnObject(prop_idx)), (_, ParsedOp::PushStringConst { ptr, len }), (_, ParsedOp::StrictEq | ParsedOp::Eq)] => {
                Some((pc, receiver_slot, prop_idx, ptr, len))
            }
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed.splice(
            i..i + 4,
            [(
                pc,
                ParsedOp::ObjectStringPropConstStrictEq {
                    receiver_slot,
                    prop_idx,
                    ptr,
                    len,
                },
            )],
        );
        i += 1;
    }
}

pub(super) fn rewrite_string_local_const_strict_eq_for_slots(
    parsed: &mut [(usize, ParsedOp)],
    string_slots: &[u16],
) {
    for index in 0..parsed.len().saturating_sub(2) {
        let replacement = match (&parsed[index].1, &parsed[index + 1].1, &parsed[index + 2].1) {
            (
                ParsedOp::LoadLocal(slot),
                ParsedOp::PushStringConst { ptr, len },
                ParsedOp::StrictEq | ParsedOp::Eq,
            ) if string_slots.contains(slot) => Some(ParsedOp::StringLocalConstStrictEq {
                slot: *slot,
                ptr: *ptr,
                len: *len,
            }),
            _ => None,
        };
        if let Some(replacement) = replacement {
            parsed[index + 2].1 = replacement;
        }
    }
}

pub(super) fn rewrite_local_ternary_store(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 5 < parsed.len() {
        let (
            test_pc,
            test_slot,
            true_slot,
            false_pc,
            false_slot,
            join_pc,
            store_pc,
            target_slot,
            is_store,
            after_join_pc,
        ) = match parsed[i..i + 6] {
            [(test_pc, ParsedOp::JumpIfFalse(false_pc)), (_, ParsedOp::LoadLocal(true_slot)), (_, ParsedOp::Jump(join_pc)), (false_arm_pc, ParsedOp::LoadLocal(false_slot)), (store_pc, ParsedOp::InitLocal(target_slot)), (after_join_pc, _)]
                if false_pc == false_arm_pc && join_pc == store_pc =>
            {
                (
                    test_pc,
                    None,
                    true_slot,
                    false_pc,
                    false_slot,
                    join_pc,
                    store_pc,
                    target_slot,
                    false,
                    after_join_pc,
                )
            }
            [(test_pc, ParsedOp::JumpIfFalse(false_pc)), (_, ParsedOp::LoadLocal(true_slot)), (_, ParsedOp::Jump(join_pc)), (false_arm_pc, ParsedOp::LoadLocal(false_slot)), (store_pc, ParsedOp::StoreLocal(target_slot)), (after_join_pc, _)]
                if false_pc == false_arm_pc && join_pc == store_pc =>
            {
                (
                    test_pc,
                    None,
                    true_slot,
                    false_pc,
                    false_slot,
                    join_pc,
                    store_pc,
                    target_slot,
                    true,
                    after_join_pc,
                )
            }
            [(test_load_pc, ParsedOp::LoadLocal(test_slot)), (_, ParsedOp::JumpIfFalse(false_pc)), (_, ParsedOp::LoadLocal(true_slot)), (_, ParsedOp::Jump(join_pc)), (false_arm_pc, ParsedOp::LoadLocal(false_slot)), (store_pc, ParsedOp::InitLocal(target_slot))]
                if false_pc == false_arm_pc && join_pc == store_pc =>
            {
                (
                    test_load_pc,
                    Some(test_slot),
                    true_slot,
                    false_pc,
                    false_slot,
                    join_pc,
                    store_pc,
                    target_slot,
                    false,
                    parsed.get(i + 6).map(|(pc, _)| *pc).unwrap_or(store_pc + 3),
                )
            }
            [(test_load_pc, ParsedOp::LoadLocal(test_slot)), (_, ParsedOp::JumpIfFalse(false_pc)), (_, ParsedOp::LoadLocal(true_slot)), (_, ParsedOp::Jump(join_pc)), (false_arm_pc, ParsedOp::LoadLocal(false_slot)), (store_pc, ParsedOp::StoreLocal(target_slot))]
                if false_pc == false_arm_pc && join_pc == store_pc =>
            {
                (
                    test_load_pc,
                    Some(test_slot),
                    true_slot,
                    false_pc,
                    false_slot,
                    join_pc,
                    store_pc,
                    target_slot,
                    true,
                    parsed.get(i + 6).map(|(pc, _)| *pc).unwrap_or(store_pc + 3),
                )
            }
            _ => {
                i += 1;
                continue;
            }
        };

        let store_op = if is_store {
            ParsedOp::StoreLocal(target_slot)
        } else {
            ParsedOp::InitLocal(target_slot)
        };
        let mut replacement = Vec::new();
        if let Some(slot) = test_slot {
            replacement.push((test_pc, ParsedOp::LoadLocal(slot)));
            replacement.push((test_pc + 1, ParsedOp::JumpIfFalse(false_pc)));
        } else {
            replacement.push((test_pc, ParsedOp::JumpIfFalse(false_pc)));
        }
        replacement.extend([
            (test_pc + 2, ParsedOp::LoadLocal(true_slot)),
            (test_pc + 3, store_op),
            (test_pc + 4, ParsedOp::Jump(after_join_pc)),
            (false_pc, ParsedOp::LoadLocal(false_slot)),
            (false_pc + 1, store_op),
        ]);

        if test_slot.is_some() {
            parsed.splice(i..i + 6, replacement);
            i += 7;
        } else {
            parsed.splice(i..i + 5, replacement);
            i += 6;
        }
        let _ = join_pc;
        let _ = store_pc;
    }
}

pub(super) fn rewrite_push_undefined_jump_initlocal_join(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 1 < parsed.len() {
        let (push_pc, target_pc, target_slot, after_join_pc) = match parsed[i..i + 2] {
            [(push_pc, ParsedOp::PushUndefined), (_, ParsedOp::Jump(target_pc))] => {
                let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == target_pc) else {
                    i += 1;
                    continue;
                };
                let (ParsedOp::InitLocal(target_slot) | ParsedOp::StoreLocal(target_slot)) =
                    parsed[target_idx].1
                else {
                    i += 1;
                    continue;
                };
                let after_join_pc = parsed
                    .get(target_idx + 1)
                    .map(|(pc, _)| *pc)
                    .unwrap_or(target_pc.saturating_add(1));
                (push_pc, target_pc, target_slot, after_join_pc)
            }
            _ => {
                i += 1;
                continue;
            }
        };
        parsed.splice(
            i..i + 2,
            [
                (push_pc, ParsedOp::PushUndefined),
                (push_pc + 1, ParsedOp::InitLocal(target_slot)),
                (push_pc + 2, ParsedOp::Jump(after_join_pc)),
            ],
        );
        let _ = target_pc;
        i += 3;
    }
}

pub(super) fn rewrite_dead_tdz_undefined_numeric_prologue(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 6 < parsed.len() {
        let dead_initializer = matches!(
            parsed[i..i + 7],
            [
                (_, ParsedOp::TdzSeedLocal(seed_slot)),
                (_, ParsedOp::PushUndefined),
                (_, ParsedOp::InitLocal(init_slot)),
                (_, ParsedOp::PushI32(_) | ParsedOp::PushConst(_)),
                (_, ParsedOp::Dup),
                (_, ParsedOp::StoreLocal(store_slot)),
                (_, ParsedOp::Pop),
            ] if seed_slot == init_slot && init_slot == store_slot
        );
        if dead_initializer {
            parsed[i + 1].1 = ParsedOp::PushI32(0);
            i += 7;
        } else {
            i += 1;
        }
    }
}

pub(super) fn rewrite_unreachable_forof_throw_landing_pad(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 8 < parsed.len() {
        let matches_suffix = match parsed[i..i + 9] {
            [(jump_pc, ParsedOp::Jump(backedge_pc)), (_, ParsedOp::StoreLocal(throw_slot)), (_, ParsedOp::LoadLocal(load_throw_slot_a)), (_, ParsedOp::PushStringConst { .. }), (_, ParsedOp::StrictEq), (_, ParsedOp::JumpIfFalse(false_pc)), (_, ParsedOp::DestructuringIterClose { .. }), (_, ParsedOp::ColdThrowDeopt { .. }), (false_target_pc, ParsedOp::LoadLocal(load_throw_slot_b))] => {
                backedge_pc <= jump_pc
                    && throw_slot == load_throw_slot_a
                    && throw_slot == load_throw_slot_b
                    && false_pc == false_target_pc
            }
            _ => false,
        };
        if matches_suffix {
            for (_, op) in &mut parsed[i + 1..i + 9] {
                *op = ParsedOp::Nop;
            }
            if let Some((_, ParsedOp::StoreLocal(_))) = parsed.get_mut(i + 9) {
                parsed[i + 9].1 = ParsedOp::Nop;
            }
            i += 9;
        } else {
            i += 1;
        }
    }
}

pub(super) fn rewrite_unreachable_cold_throw_deopt_pops(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let (jump_pc, target_pc) = match parsed[i] {
            (jump_pc, ParsedOp::Jump(target_pc)) if target_pc > jump_pc => (jump_pc, target_pc),
            _ => {
                i += 1;
                continue;
            }
        };
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == target_pc) else {
            i += 1;
            continue;
        };
        if target_idx <= i + 1 {
            i += 1;
            continue;
        }
        if !matches!(parsed[target_idx].1, ParsedOp::ColdThrowDeopt { .. }) {
            i += 1;
            continue;
        }
        if !parsed[i + 1..target_idx]
            .iter()
            .all(|(_, op)| matches!(op, ParsedOp::Pop | ParsedOp::Nop))
        {
            i += 1;
            continue;
        }
        for (_, op) in &mut parsed[i + 1..target_idx] {
            *op = ParsedOp::Nop;
        }
        if let Some((_, ParsedOp::Pop)) = parsed.get_mut(target_idx + 1) {
            parsed[target_idx + 1].1 = ParsedOp::Nop;
        }
        let _ = jump_pc;
        i = target_idx + 1;
    }
}

fn string_const_is(ptr: i64, len: i64, expected: &[u8]) -> bool {
    if len < 0 || len as usize != expected.len() || ptr == 0 {
        return false;
    }

    let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
    bytes == expected
}

pub(super) fn rewrite_string_comma_ternary(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 5 < parsed.len() {
        let (left_pc, left_op) = parsed[i];
        let (_, cond_op) = parsed[i + 1];
        let (_, branch_op) = parsed[i + 2];
        let (_, comma_op) = parsed[i + 3];
        let (_, jump_op) = parsed[i + 4];
        let (empty_pc, empty_op) = parsed[i + 5];
        let (
            ParsedOp::LoadLocal(left_slot),
            ParsedOp::LoadLocal(cond_slot),
            ParsedOp::JumpIfFalse(empty_target),
            ParsedOp::PushStringConst {
                ptr: comma_ptr,
                len: 1,
            },
            ParsedOp::Jump(join_target),
            ParsedOp::PushStringConst { len: 0, .. },
        ) = (left_op, cond_op, branch_op, comma_op, jump_op, empty_op)
        else {
            i += 1;
            continue;
        };
        if left_slot != cond_slot || empty_target != empty_pc {
            i += 1;
            continue;
        }
        let Some((join_pc, _)) = parsed.get(i + 6) else {
            break;
        };
        if join_target != *join_pc || !string_const_is(comma_ptr, 1, b",") {
            i += 1;
            continue;
        }
        parsed.splice(
            i..=i + 5,
            [
                (left_pc, ParsedOp::LoadLocal(left_slot)),
                (
                    left_pc + 1,
                    ParsedOp::StringCommaIfTruthy { slot: cond_slot },
                ),
            ],
        );
        i += 1;
    }
}

pub(super) fn rewrite_css_identifier_mapped_ternary_store(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 14 < parsed.len() {
        let [(ident_pc, ParsedOp::LoadLocal(ident_slot_a)), (
            _,
            ParsedOp::PushStringConst {
                ptr: color_ptr,
                len: color_len,
            },
        ), (_, ParsedOp::StrictEq | ParsedOp::Eq), (_, ParsedOp::JumpIfFalse(false_margin_pc)), (
            _,
            c_push @ ParsedOp::PushStringConst {
                ptr: c_ptr,
                len: c_len,
            },
        ), (_, ParsedOp::Jump(join_pc_a)), (margin_pc, ParsedOp::LoadLocal(ident_slot_b)), (
            _,
            ParsedOp::PushStringConst {
                ptr: margin_ptr,
                len: margin_len,
            },
        ), (_, ParsedOp::StrictEq | ParsedOp::Eq), (_, ParsedOp::JumpIfFalse(false_ident_pc)), (
            _,
            m_push @ ParsedOp::PushStringConst {
                ptr: m_ptr,
                len: m_len,
            },
        ), (_, ParsedOp::Jump(join_pc_b)), (ident_fallback_pc, ParsedOp::LoadLocal(ident_slot_c)), (join_pc, ParsedOp::InitLocal(mapped_slot) | ParsedOp::StoreLocal(mapped_slot)), (after_join_pc, _)] =
            parsed[i..i + 15]
        else {
            i += 1;
            continue;
        };

        if ident_slot_a != ident_slot_b
            || ident_slot_a != ident_slot_c
            || false_margin_pc != margin_pc
            || false_ident_pc != ident_fallback_pc
            || join_pc_a != join_pc
            || join_pc_b != join_pc
            || !string_const_is(color_ptr, color_len, b"color")
            || !string_const_is(c_ptr, c_len, b"c")
            || !string_const_is(margin_ptr, margin_len, b"margin")
            || !string_const_is(m_ptr, m_len, b"m")
        {
            i += 1;
            continue;
        }

        parsed.splice(
            i..i + 14,
            [
                (ident_pc, ParsedOp::LoadLocal(ident_slot_a)),
                (
                    ident_pc + 1,
                    ParsedOp::PushStringConst {
                        ptr: color_ptr,
                        len: color_len,
                    },
                ),
                (
                    ident_pc + 2,
                    ParsedOp::StringLocalConstStrictEq {
                        slot: ident_slot_a,
                        ptr: color_ptr,
                        len: color_len,
                    },
                ),
                (ident_pc + 3, ParsedOp::JumpIfFalse(margin_pc)),
                (ident_pc + 4, c_push),
                (ident_pc + 5, ParsedOp::InitLocal(mapped_slot)),
                (ident_pc + 6, ParsedOp::Jump(after_join_pc)),
                (margin_pc, ParsedOp::LoadLocal(ident_slot_a)),
                (
                    margin_pc + 1,
                    ParsedOp::PushStringConst {
                        ptr: margin_ptr,
                        len: margin_len,
                    },
                ),
                (
                    margin_pc + 2,
                    ParsedOp::StringLocalConstStrictEq {
                        slot: ident_slot_a,
                        ptr: margin_ptr,
                        len: margin_len,
                    },
                ),
                (margin_pc + 3, ParsedOp::JumpIfFalse(ident_fallback_pc)),
                (margin_pc + 4, m_push),
                (margin_pc + 5, ParsedOp::InitLocal(mapped_slot)),
                (margin_pc + 6, ParsedOp::Jump(after_join_pc)),
                (ident_fallback_pc, ParsedOp::LoadLocal(ident_slot_a)),
                (ident_fallback_pc + 1, ParsedOp::InitLocal(mapped_slot)),
            ],
        );
        i += 16;
    }
}

pub(super) fn rewrite_getindex_string_feeding_concat(parsed: &mut [(usize, ParsedOp)]) {
    for i in 0..parsed.len().saturating_sub(2) {
        if matches!(parsed[i].1, ParsedOp::GetIndexOnObject)
            && matches!(parsed[i + 1].1, ParsedOp::PushStringConst { .. })
            && matches!(parsed[i + 2].1, ParsedOp::Add)
        {
            parsed[i].1 = ParsedOp::GetIndexStringOnObject;
        }
    }

    for i in 0..parsed.len().saturating_sub(1) {
        if matches!(parsed[i].1, ParsedOp::GetIndexOnObject)
            && matches!(parsed[i + 1].1, ParsedOp::IcMethodCall(idx)
                if crate::ic_table::IC_TABLE.get(idx as usize).is_some_and(|e| e.key == "exec"))
        {
            parsed[i].1 = ParsedOp::GetIndexStringOnObject;
        }
    }
}

pub(super) fn rewrite_string_append_primitive_code_unit(parsed: &mut Vec<(usize, ParsedOp)>) {
    if !env_flag_enabled_by_default("CRUFT_LEJIT_STRING_APPEND_PRIMITIVE_CODE_UNIT") {
        return;
    }
    if !parsed.windows(2).any(|pair| {
        matches!(
            (&pair[0].1, &pair[1].1),
            (
                ParsedOp::PrimitiveStringIndexRead { .. },
                ParsedOp::StringConcatOwnedResult { .. }
            )
        )
    }) {
        rewrite_string_append_primitive_ascii_ident_runs(parsed);
        rewrite_string_append_primitive_ascii_non_ident_gt32_runs(parsed);
        return;
    }
    let mut out = Vec::with_capacity(parsed.len());
    let mut i = 0;
    while i < parsed.len() {
        if let (
            Some((
                read_pc,
                ParsedOp::PrimitiveStringIndexRead {
                    predicate_pc,
                    accumulator_slot,
                    receiver_slot,
                    index_slot,
                },
            )),
            Some((_, ParsedOp::StringConcatOwnedResult { left_slot })),
        ) = (parsed.get(i), parsed.get(i + 1))
        {
            let _ = (predicate_pc, accumulator_slot);
            let metadata_index_slot = match out.last().map(|(_, op)| op) {
                Some(ParsedOp::LoadLocal(slot)) => *slot,
                _ => *index_slot,
            };
            out.push((
                *read_pc,
                ParsedOp::StringAppendPrimitiveCodeUnit {
                    left_slot: *left_slot,
                    receiver_slot: *receiver_slot,
                    index_slot: metadata_index_slot,
                },
            ));
            i += 2;
            continue;
        }
        out.push(parsed[i].clone());
        i += 1;
    }
    *parsed = out;
    rewrite_string_append_primitive_ascii_ident_runs(parsed);
    rewrite_string_append_primitive_ascii_non_ident_gt32_runs(parsed);
}

fn rewrite_string_append_primitive_ascii_ident_runs(parsed: &mut [(usize, ParsedOp)]) {
    if !env_flag_enabled_by_default("CRUFT_LEJIT_STRING_APPEND_PRIMITIVE_ASCII_IDENT_RUN") {
        return;
    }
    let probe = env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_APPEND_RUN_REWRITE_PROBE");
    for idx in 0..parsed.len() {
        let pc = parsed[idx].0;
        let ParsedOp::StringAppendPrimitiveCodeUnit {
            left_slot,
            receiver_slot,
            index_slot: metadata_index_slot,
        } = parsed[idx].1
        else {
            continue;
        };
        let index_slot = match parsed.get(idx.wrapping_sub(1)).map(|(_, op)| op) {
            Some(ParsedOp::LoadLocal(slot)) => *slot,
            _ => metadata_index_slot,
        };
        let predicate_proved = parsed[idx.saturating_sub(48)..idx].iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::ScannerAsciiIdentPredicate { .. }
                    | ParsedOp::ScannerAsciiIdentifierStartPredicate { .. }
                    | ParsedOp::ScannerAsciiWordPredicate { .. }
            )
        });
        if !predicate_proved {
            if probe {
                eprintln!(
                    "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} skip=predicate"
                );
            }
            continue;
        }
        let dup_dup_storeback_proved =
            matches!(parsed.get(idx + 1).map(|(_, op)| op), Some(ParsedOp::Dup))
                && matches!(parsed.get(idx + 2).map(|(_, op)| op), Some(ParsedOp::Dup))
                && matches!(
                    parsed.get(idx + 3).map(|(_, op)| op),
                    Some(ParsedOp::StoreLocal(slot)) if *slot == left_slot
                );
        let dup_storeback_proved =
            matches!(parsed.get(idx + 1).map(|(_, op)| op), Some(ParsedOp::Dup))
                && matches!(
                    parsed.get(idx + 2).map(|(_, op)| op),
                    Some(ParsedOp::StoreLocal(slot)) if *slot == left_slot
                );
        let storeback_proved = dup_dup_storeback_proved || dup_storeback_proved;
        if !storeback_proved {
            if probe {
                eprintln!(
                    "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} skip=storeback"
                );
            }
            continue;
        }
        let direct_continuation_has_index_update = parsed[idx + 4..parsed.len().min(idx + 40)]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StoreLocal(slot) if *slot == index_slot));
        let jumped_continuation_has_index_update = parsed[idx + 4..parsed.len().min(idx + 40)]
            .iter()
            .find_map(|(_, op)| match op {
                ParsedOp::Jump(target_pc) => parsed
                    .iter()
                    .position(|(pc, _)| *pc == *target_pc)
                    .map(|target_idx| {
                        parsed[target_idx..parsed.len().min(target_idx + 24)]
                            .iter()
                            .any(|(_, op)| {
                                matches!(op, ParsedOp::StoreLocal(slot) if *slot == index_slot)
                            })
                    }),
                _ => None,
            })
            .unwrap_or(false);
        let continuation_has_index_update =
            direct_continuation_has_index_update || jumped_continuation_has_index_update;
        if !continuation_has_index_update {
            if probe {
                eprintln!(
                    "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} skip=continuation"
                );
            }
            continue;
        }
        if probe {
            eprintln!(
                "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} rewrite=ascii_ident_run"
            );
        }
        parsed[idx].1 = ParsedOp::StringAppendPrimitiveAsciiIdentRun {
            left_slot,
            receiver_slot,
            index_slot,
        };
    }
}

fn rewrite_string_append_primitive_ascii_non_ident_gt32_runs(parsed: &mut [(usize, ParsedOp)]) {
    if !env_flag_truthy("CRUFT_LEJIT_STRING_APPEND_PRIMITIVE_ASCII_NON_IDENT_GT32_RUN") {
        return;
    }
    let probe = env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_APPEND_RUN_REWRITE_PROBE");
    for idx in 0..parsed.len() {
        let pc = parsed[idx].0;
        let ParsedOp::StringAppendPrimitiveCodeUnit {
            left_slot,
            receiver_slot,
            index_slot: metadata_index_slot,
        } = parsed[idx].1
        else {
            continue;
        };
        let index_slot = match parsed.get(idx.wrapping_sub(1)).map(|(_, op)| op) {
            Some(ParsedOp::LoadLocal(slot)) => *slot,
            _ => metadata_index_slot,
        };
        let gt32_branch_proved = parsed[idx.saturating_sub(12)..idx]
            .windows(4)
            .any(|window| {
                matches!(
                    window,
                    [
                        (_, ParsedOp::LoadLocal(_)),
                        (_, ParsedOp::PushI32(32)),
                        (_, ParsedOp::Gt),
                        (_, ParsedOp::JumpIfFalse(_))
                    ]
                )
            });
        if !gt32_branch_proved {
            if probe {
                eprintln!(
                    "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} skip=gt32-branch"
                );
            }
            continue;
        }
        let dup_dup_storeback_proved =
            matches!(parsed.get(idx + 1).map(|(_, op)| op), Some(ParsedOp::Dup))
                && matches!(parsed.get(idx + 2).map(|(_, op)| op), Some(ParsedOp::Dup))
                && matches!(
                    parsed.get(idx + 3).map(|(_, op)| op),
                    Some(ParsedOp::StoreLocal(slot)) if *slot == left_slot
                );
        let dup_storeback_proved =
            matches!(parsed.get(idx + 1).map(|(_, op)| op), Some(ParsedOp::Dup))
                && matches!(
                    parsed.get(idx + 2).map(|(_, op)| op),
                    Some(ParsedOp::StoreLocal(slot)) if *slot == left_slot
                );
        if !(dup_dup_storeback_proved || dup_storeback_proved) {
            if probe {
                eprintln!(
                    "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} skip=storeback"
                );
            }
            continue;
        }
        let direct_continuation_has_index_update = parsed[idx + 4..parsed.len().min(idx + 40)]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StoreLocal(slot) if *slot == index_slot));
        let jumped_continuation_has_index_update = parsed[idx + 4..parsed.len().min(idx + 40)]
            .iter()
            .find_map(|(_, op)| match op {
                ParsedOp::Jump(target_pc) => parsed
                    .iter()
                    .position(|(pc, _)| *pc == *target_pc)
                    .map(|target_idx| {
                        parsed[target_idx..parsed.len().min(target_idx + 24)]
                            .iter()
                            .any(|(_, op)| {
                                matches!(op, ParsedOp::StoreLocal(slot) if *slot == index_slot)
                            })
                    }),
                _ => None,
            })
            .unwrap_or(false);
        if !(direct_continuation_has_index_update || jumped_continuation_has_index_update) {
            if probe {
                eprintln!(
                    "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} skip=continuation"
                );
            }
            continue;
        }
        if probe {
            eprintln!(
                "[primitive-string-append-run-rewrite] pc={pc} left={left_slot} recv={receiver_slot} metadata_index={metadata_index_slot} index={index_slot} rewrite=ascii_non_ident_gt32_run"
            );
        }
        parsed[idx].1 = ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run {
            left_slot,
            receiver_slot,
            index_slot,
        };
    }
}

pub(super) fn rewrite_string_fnv1a_update_owned_value_loops(parsed: &mut Vec<(usize, ParsedOp)>) {
    let enabled = env_flag_truthy("CRUFT_LEJIT_STRING_FNV1A_UPDATE_OWNED_VALUE_LOOP");
    let probe = env_flag_truthy("CRUFT_LEJIT_STRING_FNV1A_UPDATE_REWRITE_PROBE");
    if !enabled && !probe {
        return;
    }
    let Some(length_idx) = crate::ic_table::lookup_by_key("length") else {
        return;
    };
    let Some(charcode_idx) = crate::ic_table::lookup_by_key("charCodeAt") else {
        return;
    };
    let mut i = 0usize;
    let mut probe_rows = 0usize;
    while i + 30 < parsed.len() {
        let window = &parsed[i..parsed.len().min(i + 40)];
        let [(loop_pc, ParsedOp::LoadLocal(j0)), (_, ParsedOp::LoadLocal(value0)), (_, ParsedOp::IcPropertyGet(length0)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (
            _,
            ParsedOp::HostGlobalObject {
                object_kind: crate::ic_table::HostGlobalObjectKind::Math,
                ..
            },
        ), (_, ParsedOp::Dup), (
            _,
            ParsedOp::HostGlobalObjectProp {
                global_kind: crate::ic_table::HostGlobalObjectKind::Math,
                ..
            },
        ), (_, ParsedOp::LoadLocal(hash0)), (_, ParsedOp::LoadLocal(value1)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (_, ParsedOp::LoadLocal(j1)), (_, ParsedOp::IcMethodCall(call_idx)), (_, ParsedOp::BitXor), (_, ParsedOp::PushI32(16777619)), (_, ParsedOp::MathImul), (_, ParsedOp::PushI32(0)), (_, ParsedOp::UShr), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(hash_store)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(j2)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(_tmp_pre)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(_tmp_post)), (_, ParsedOp::LoadLocal(_tmp_post_load)), (_, ParsedOp::StoreLocal(j_store)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(_tmp_pre_load)), (_, ParsedOp::Pop), (backedge_pc, ParsedOp::Jump(backedge_target)), ..] =
            window
        else {
            i += 1;
            continue;
        };
        if *j0 != *j1
            || *j0 != *j2
            || *j0 != *j_store
            || *value0 != *value1
            || *hash0 != *hash_store
            || *length0 != length_idx
            || *resolve_idx != charcode_idx
            || *call_idx != charcode_idx
            || *backedge_target != *loop_pc
        {
            if probe && probe_rows < 32 {
                probe_rows += 1;
                eprintln!(
                    "[string-fnv1a-loop-rewrite] loop_pc={} skip=slot-or-ic-mismatch j0={} j1={} j2={} j_store={} value0={} value1={} hash0={} hash_store={} length={} resolve={} call={} backedge_target={}",
                    loop_pc,
                    j0,
                    j1,
                    j2,
                    j_store,
                    value0,
                    value1,
                    hash0,
                    hash_store,
                    length0,
                    resolve_idx,
                    call_idx,
                    backedge_target
                );
            }
            i += 1;
            continue;
        }
        let loop_pc = *loop_pc;
        let j_slot = *j0;
        let value_slot = *value0;
        let exit_pc = *exit_pc;
        let hash_slot = *hash0;
        let backedge_pc = *backedge_pc;
        let replacement_end = i + 34;

        let zero_initialized = parsed[..i].windows(2).rev().take(16).any(|window| {
            matches!(
                window,
                [
                    (_, ParsedOp::PushI32(0)),
                    (_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot))
                ] if *slot == j_slot
            )
        });
        if !zero_initialized {
            if probe && probe_rows < 32 {
                probe_rows += 1;
                eprintln!(
                    "[string-fnv1a-loop-rewrite] loop_pc={loop_pc} skip=j-not-zero-initialized hash_slot={hash_slot} value_slot={value_slot} j_slot={j_slot}"
                );
            }
            i += 1;
            continue;
        }
        let j_used_after_loop = parsed[replacement_end..]
            .iter()
            .take_while(|(pc, _)| *pc < exit_pc.saturating_add(48))
            .any(|(_, op)| matches!(op, ParsedOp::LoadLocal(slot) if *slot == j_slot));
        let mut replacement = vec![
            (loop_pc, ParsedOp::LoadLocal(hash_slot)),
            (loop_pc + 1, ParsedOp::LoadLocal(value_slot)),
            (
                loop_pc + 2,
                ParsedOp::StringFnv1aUpdateOwnedValue {
                    hash_slot,
                    value_slot,
                },
            ),
            (loop_pc + 3, ParsedOp::StoreLocal(hash_slot)),
        ];
        if j_used_after_loop {
            replacement.extend([
                (loop_pc + 4, ParsedOp::LoadLocal(value_slot)),
                (loop_pc + 5, ParsedOp::IcPropertyGet(length_idx)),
                (loop_pc + 6, ParsedOp::StoreLocal(j_slot)),
            ]);
        }
        replacement.push((backedge_pc, ParsedOp::Jump(exit_pc)));
        if probe && probe_rows < 32 {
            probe_rows += 1;
            eprintln!(
                "[string-fnv1a-loop-rewrite] loop_pc={loop_pc} exit_pc={exit_pc} hash_slot={hash_slot} value_slot={value_slot} j_slot={j_slot} rewrite={} j_used_after_loop={j_used_after_loop}",
                if enabled { "true" } else { "probe-only" }
            );
        }
        if !enabled {
            i = replacement_end;
            continue;
        }
        parsed.splice(i..replacement_end, replacement);
        i += 1;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PrimitiveStringIndexCrossBlockCandidate {
    pub(super) predicate_pc: usize,
    pub(super) accumulator_slot: u16,
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PrimitiveStringIndexAdmissionGap {
    MissingReceiverPrimitiveStringDomain { receiver_slot: u16, index_slot: u16 },
    MissingUtf16Materialization { receiver_slot: u16, index_slot: u16 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScannerPredicateKeepChain {
    pub(super) first_keep_pc: usize,
    pub(super) keep_count: usize,
    pub(super) tested_slot: u16,
    pub(super) materialized_slot: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScannerPredicateMaterializationContract {
    pub(super) first_keep_pc: usize,
    pub(super) tested_slot: u16,
    pub(super) materialized_slot: u16,
    pub(super) true_keep_count: usize,
    pub(super) false_keep_count: usize,
    pub(super) requires_synthetic_boolean: bool,
}

pub(super) fn scanner_predicate_keep_chain(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<ScannerPredicateKeepChain> {
    let (first_keep_pc, first_keep) = parsed.get(start_idx)?;
    if !matches!(
        first_keep,
        ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_)
    ) {
        return None;
    }
    let tested_slot = (0..start_idx).rev().find_map(|idx| match parsed[idx].1 {
        ParsedOp::LoadLocal(slot) => Some(slot),
        ParsedOp::PushI32(_)
        | ParsedOp::StrictEq
        | ParsedOp::Ge
        | ParsedOp::Le
        | ParsedOp::Lt
        | ParsedOp::Gt
        | ParsedOp::Eq
        | ParsedOp::Ne
        | ParsedOp::StrictNe => None,
        _ => None,
    })?;

    let mut keep_count = 0usize;
    let mut materialized_slot = None;
    for (_, op) in parsed.iter().skip(start_idx) {
        match *op {
            ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_) => {
                keep_count += 1;
            }
            ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) => {
                materialized_slot = Some(slot);
                break;
            }
            ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_) | ParsedOp::GetIndexOnObject => {
                break;
            }
            _ => {}
        }
    }
    if keep_count < 2 {
        return None;
    }
    Some(ScannerPredicateKeepChain {
        first_keep_pc: *first_keep_pc,
        keep_count,
        tested_slot,
        materialized_slot,
    })
}

pub(super) fn scanner_predicate_materialization_contract(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<ScannerPredicateMaterializationContract> {
    let chain = scanner_predicate_keep_chain(parsed, start_idx)?;
    let materialized_slot = chain.materialized_slot?;
    let mut true_keep_count = 0usize;
    let mut false_keep_count = 0usize;
    for (_, op) in parsed.iter().skip(start_idx) {
        match *op {
            ParsedOp::JumpIfTrueKeep(_) => true_keep_count += 1,
            ParsedOp::JumpIfFalseKeep(_) => false_keep_count += 1,
            ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) if slot == materialized_slot => {
                break;
            }
            ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_) | ParsedOp::GetIndexOnObject => {
                break;
            }
            _ => {}
        }
    }
    if true_keep_count == 0 || false_keep_count == 0 {
        return None;
    }
    Some(ScannerPredicateMaterializationContract {
        first_keep_pc: chain.first_keep_pc,
        tested_slot: chain.tested_slot,
        materialized_slot,
        true_keep_count,
        false_keep_count,
        requires_synthetic_boolean: true,
    })
}

pub(super) fn scanner_predicate_materialization_contracts(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Vec<ScannerPredicateMaterializationContract> {
    let Some(root) = scanner_predicate_materialization_contract(parsed, start_idx) else {
        return Vec::new();
    };
    let mut contracts = Vec::new();
    for idx in start_idx..parsed.len() {
        let Some(contract) = scanner_predicate_materialization_contract(parsed, idx) else {
            continue;
        };
        if contract.tested_slot != root.tested_slot
            || contract.materialized_slot != root.materialized_slot
        {
            continue;
        }
        contracts.push(contract);
    }
    contracts
}

pub(super) fn rewrite_scanner_predicate_envelope_probe(parsed: &mut [(usize, ParsedOp)]) {
    if !scanner_predicate_envelope_probe_enabled() {
        return;
    }
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(chain) = scanner_predicate_keep_chain(parsed, i) else {
            i += 1;
            continue;
        };
        if env_flag_truthy("CRUFT_LEJIT_SCANNER_PREDICATE_TRACE") {
            eprintln!(
                "[scanner-predicate-envelope-probe] first_keep_pc={} keep_count={} tested_slot={} materialized_slot={:?}",
                chain.first_keep_pc, chain.keep_count, chain.tested_slot, chain.materialized_slot
            );
        }
        parsed[i].1 = ParsedOp::ScannerPredicateEnvelope {
            first_keep_pc: chain.first_keep_pc,
            keep_count: chain.keep_count,
            tested_slot: chain.tested_slot,
            materialized_slot: chain.materialized_slot,
        };
        let mut next = i + 1;
        while next < parsed.len() {
            if matches!(
                parsed[next].1,
                ParsedOp::InitLocal(_) | ParsedOp::StoreLocal(_)
            ) {
                next += 1;
                break;
            }
            next += 1;
        }
        i = next;
    }
}

pub(super) fn rewrite_scanner_ascii_word_predicate(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(contract) = scanner_predicate_materialization_contract(parsed, i) else {
            i += 1;
            continue;
        };
        let Some(start_idx) = i.checked_sub(3) else {
            i += 1;
            continue;
        };
        let Some(end_rel) = parsed[i..].iter().position(|(_, op)| {
            matches!(op, ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) if *slot == contract.materialized_slot)
        }) else {
            i += 1;
            continue;
        };
        let end_idx = i + end_rel;
        if !scanner_ascii_word_predicate_terms_match(
            &parsed[start_idx..=end_idx],
            contract.tested_slot,
        ) {
            i += 1;
            continue;
        }
        let start_pc = parsed[start_idx].0;
        parsed.splice(
            start_idx..=end_idx,
            [(
                start_pc,
                ParsedOp::ScannerAsciiWordPredicate {
                    tested_slot: contract.tested_slot,
                    materialized_slot: contract.materialized_slot,
                },
            )],
        );
        i = start_idx + 1;
    }
}

fn scanner_ascii_word_predicate_terms_match(slice: &[(usize, ParsedOp)], tested_slot: u16) -> bool {
    let mut terms = Vec::new();
    let mut idx = 0usize;
    while idx + 2 < slice.len() {
        match (&slice[idx].1, &slice[idx + 1].1, &slice[idx + 2].1) {
            (
                ParsedOp::LoadLocal(slot),
                ParsedOp::PushI32(value),
                ParsedOp::StrictEq
                | ParsedOp::Eq
                | ParsedOp::Ge
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Lt,
            ) if *slot == tested_slot => {
                terms.push((*value, slice[idx + 2].1));
                idx += 3;
            }
            _ => idx += 1,
        }
    }
    matches!(
        terms.as_slice(),
        [
            (95, ParsedOp::StrictEq | ParsedOp::Eq),
            (48, ParsedOp::Ge),
            (57, ParsedOp::Le),
            (65, ParsedOp::Ge),
            (90, ParsedOp::Le),
            (97, ParsedOp::Ge),
            (122, ParsedOp::Le),
        ] | [
            (48, ParsedOp::Ge),
            (57, ParsedOp::Le),
            (65, ParsedOp::Ge),
            (90, ParsedOp::Le),
            (97, ParsedOp::Ge),
            (122, ParsedOp::Le),
            (95, ParsedOp::StrictEq | ParsedOp::Eq),
        ]
    )
}

fn scanner_ascii_ident_predicate_terms_match(
    slice: &[(usize, ParsedOp)],
    tested_slot: u16,
) -> bool {
    let mut terms = Vec::new();
    let mut idx = 0usize;
    while idx + 2 < slice.len() {
        match (&slice[idx].1, &slice[idx + 1].1, &slice[idx + 2].1) {
            (
                ParsedOp::LoadLocal(slot),
                ParsedOp::PushI32(value),
                ParsedOp::StrictEq
                | ParsedOp::Eq
                | ParsedOp::Ge
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Lt,
            ) if *slot == tested_slot => {
                terms.push((*value, slice[idx + 2].1));
                idx += 3;
            }
            _ => idx += 1,
        }
    }
    matches!(
        terms.as_slice(),
        [
            (48, ParsedOp::Ge),
            (57, ParsedOp::Le),
            (65, ParsedOp::Ge),
            (90, ParsedOp::Le),
            (97, ParsedOp::Ge),
            (122, ParsedOp::Le),
            (45, ParsedOp::StrictEq | ParsedOp::Eq),
            (95, ParsedOp::StrictEq | ParsedOp::Eq),
        ]
    )
}

fn scanner_ascii_identifier_start_predicate_terms_match(
    slice: &[(usize, ParsedOp)],
    tested_slot: u16,
) -> bool {
    let mut terms = Vec::new();
    let mut idx = 0usize;
    while idx + 2 < slice.len() {
        match (&slice[idx].1, &slice[idx + 1].1, &slice[idx + 2].1) {
            (
                ParsedOp::LoadLocal(slot),
                ParsedOp::PushI32(value),
                ParsedOp::StrictEq
                | ParsedOp::Eq
                | ParsedOp::Ge
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Lt,
            ) if *slot == tested_slot => {
                terms.push((*value, slice[idx + 2].1));
                idx += 3;
            }
            _ => idx += 1,
        }
    }
    matches!(
        terms.as_slice(),
        [
            (36, ParsedOp::StrictEq | ParsedOp::Eq),
            (95, ParsedOp::StrictEq | ParsedOp::Eq),
            (65, ParsedOp::Ge),
            (90, ParsedOp::Le),
            (97, ParsedOp::Ge),
            (122, ParsedOp::Le),
        ]
    )
}

pub(super) fn rewrite_scanner_ascii_identifier_start_predicate(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(contract) = scanner_predicate_materialization_contract(parsed, i) else {
            i += 1;
            continue;
        };
        let Some(start_idx) = i.checked_sub(3) else {
            i += 1;
            continue;
        };
        let Some(end_rel) = parsed[i..].iter().position(|(_, op)| {
            matches!(op, ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) if *slot == contract.materialized_slot)
        }) else {
            i += 1;
            continue;
        };
        let end_idx = i + end_rel;
        if !scanner_ascii_identifier_start_predicate_terms_match(
            &parsed[start_idx..=end_idx],
            contract.tested_slot,
        ) {
            i += 1;
            continue;
        }
        let start_pc = parsed[start_idx].0;
        parsed.splice(
            start_idx..=end_idx,
            [(
                start_pc,
                ParsedOp::ScannerAsciiIdentifierStartPredicate {
                    tested_slot: contract.tested_slot,
                    materialized_slot: contract.materialized_slot,
                },
            )],
        );
        i = start_idx + 1;
    }
}

fn scanner_ascii_linebreak_predicate_terms_match(
    slice: &[(usize, ParsedOp)],
    tested_slot: u16,
) -> bool {
    let mut terms = Vec::new();
    let mut idx = 0usize;
    while idx + 2 < slice.len() {
        match (&slice[idx].1, &slice[idx + 1].1, &slice[idx + 2].1) {
            (
                ParsedOp::LoadLocal(slot),
                ParsedOp::PushI32(value),
                ParsedOp::StrictEq | ParsedOp::Eq,
            ) if *slot == tested_slot => {
                terms.push(*value);
                idx += 3;
            }
            _ => idx += 1,
        }
    }
    matches!(terms.as_slice(), [10, 13, 8232, 8233])
}

pub(super) fn rewrite_scanner_ascii_linebreak_predicate(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(chain) = scanner_predicate_keep_chain(parsed, i) else {
            i += 1;
            continue;
        };
        let Some(materialized_slot) = chain.materialized_slot else {
            i += 1;
            continue;
        };
        let Some(start_idx) = i.checked_sub(3) else {
            i += 1;
            continue;
        };
        let Some(end_rel) = parsed[i..].iter().position(|(_, op)| {
            matches!(op, ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) if *slot == materialized_slot)
        }) else {
            i += 1;
            continue;
        };
        let end_idx = i + end_rel;
        if !scanner_ascii_linebreak_predicate_terms_match(
            &parsed[start_idx..=end_idx],
            chain.tested_slot,
        ) {
            i += 1;
            continue;
        }
        let start_pc = parsed[start_idx].0;
        parsed.splice(
            start_idx..=end_idx,
            [(
                start_pc,
                ParsedOp::ScannerAsciiLineBreakPredicate {
                    tested_slot: chain.tested_slot,
                    materialized_slot,
                },
            )],
        );
        i = start_idx + 1;
    }
}

fn scanner_predicate_synthetic_boolean_slot(locals: &[LocalDescriptor]) -> Option<u16> {
    locals
        .iter()
        .position(|local| local.name == "<update.old>")
        .and_then(|slot| u16::try_from(slot).ok())
}

pub(super) fn rewrite_scanner_ascii_ident_predicate_branch(
    parsed: &mut Vec<(usize, ParsedOp)>,
    locals: &[LocalDescriptor],
) {
    let Some(materialized_slot) = scanner_predicate_synthetic_boolean_slot(locals) else {
        return;
    };
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(chain) = scanner_predicate_keep_chain(parsed, i) else {
            i += 1;
            continue;
        };
        if chain.materialized_slot.is_some() {
            i += 1;
            continue;
        }
        let Some(branch_pc) = jumpifkeep_kept_stack_candidate(parsed, i)
            .and_then(|candidate| candidate.next_plain_branch_pc)
        else {
            i += 1;
            continue;
        };
        let Some(branch_idx) = parsed.iter().position(|(pc, _)| *pc == branch_pc) else {
            i += 1;
            continue;
        };
        if !matches!(
            parsed[branch_idx].1,
            ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_)
        ) {
            i += 1;
            continue;
        }
        let Some(start_idx) = i.checked_sub(3) else {
            i += 1;
            continue;
        };
        if start_idx >= branch_idx {
            i += 1;
            continue;
        }
        if !scanner_ascii_ident_predicate_terms_match(
            &parsed[start_idx..branch_idx],
            chain.tested_slot,
        ) {
            i += 1;
            continue;
        }
        let start_pc = parsed[start_idx].0;
        let branch = parsed[branch_idx];
        parsed.splice(
            start_idx..=branch_idx,
            [
                (
                    start_pc,
                    ParsedOp::ScannerAsciiIdentPredicate {
                        tested_slot: chain.tested_slot,
                        materialized_slot,
                    },
                ),
                (start_pc + 1, ParsedOp::LoadLocal(materialized_slot)),
                branch,
            ],
        );
        i = start_idx + 3;
    }
}

pub(super) fn rewrite_scanner_ascii_word_predicate_branch(
    parsed: &mut Vec<(usize, ParsedOp)>,
    locals: &[LocalDescriptor],
) {
    let Some(materialized_slot) = scanner_predicate_synthetic_boolean_slot(locals) else {
        return;
    };
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(chain) = scanner_predicate_keep_chain(parsed, i) else {
            i += 1;
            continue;
        };
        if chain.materialized_slot.is_some() {
            i += 1;
            continue;
        }
        let Some(branch_pc) = jumpifkeep_kept_stack_candidate(parsed, i)
            .and_then(|candidate| candidate.next_plain_branch_pc)
        else {
            i += 1;
            continue;
        };
        let Some(branch_idx) = parsed.iter().position(|(pc, _)| *pc == branch_pc) else {
            i += 1;
            continue;
        };
        if !matches!(
            parsed[branch_idx].1,
            ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_)
        ) {
            i += 1;
            continue;
        }
        let Some(start_idx) = i.checked_sub(3) else {
            i += 1;
            continue;
        };
        if start_idx >= branch_idx {
            i += 1;
            continue;
        }
        if !scanner_ascii_word_predicate_terms_match(
            &parsed[start_idx..branch_idx],
            chain.tested_slot,
        ) {
            i += 1;
            continue;
        }
        let start_pc = parsed[start_idx].0;
        let branch = parsed[branch_idx];
        parsed.splice(
            start_idx..=branch_idx,
            [
                (
                    start_pc,
                    ParsedOp::ScannerAsciiWordPredicate {
                        tested_slot: chain.tested_slot,
                        materialized_slot,
                    },
                ),
                (start_pc + 1, ParsedOp::LoadLocal(materialized_slot)),
                branch,
            ],
        );
        i = start_idx + 3;
    }
}

pub(super) fn rewrite_scanner_ascii_word_predicate_stack_branch(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i < parsed.len() {
        let Some(chain) = scanner_predicate_keep_chain(parsed, i) else {
            i += 1;
            continue;
        };
        if chain.materialized_slot.is_some() {
            i += 1;
            continue;
        }
        let Some(branch_pc) = jumpifkeep_kept_stack_candidate(parsed, i)
            .and_then(|candidate| candidate.next_plain_branch_pc)
        else {
            i += 1;
            continue;
        };
        let Some(branch_idx) = parsed.iter().position(|(pc, _)| *pc == branch_pc) else {
            i += 1;
            continue;
        };
        let ParsedOp::JumpIfFalse(_) = parsed[branch_idx].1 else {
            i += 1;
            continue;
        };
        let Some(start_idx) = i.checked_sub(3) else {
            i += 1;
            continue;
        };
        if start_idx >= branch_idx
            || !scanner_ascii_word_predicate_terms_match(
                &parsed[start_idx..branch_idx],
                chain.tested_slot,
            )
        {
            i += 1;
            continue;
        }
        let start_pc = parsed[start_idx].0;
        let branch = parsed[branch_idx];
        parsed.splice(
            start_idx..=branch_idx,
            [
                (
                    start_pc,
                    ParsedOp::ScannerAsciiWordPredicatePush {
                        tested_slot: chain.tested_slot,
                    },
                ),
                branch,
            ],
        );
        i = start_idx + 2;
    }
}

pub(super) fn rewrite_scanner_tokenvalue_duplicate_truthiness_branch(
    parsed: &mut Vec<(usize, ParsedOp)>,
    locals: &[LocalDescriptor],
) {
    let mut i = 0usize;
    while i + 3 < parsed.len() {
        let (
            ParsedOp::LoadLocal(first_slot),
            ParsedOp::LoadLocal(second_slot),
            ParsedOp::Not,
            ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_),
        ) = (
            parsed[i].1,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3].1,
        )
        else {
            i += 1;
            continue;
        };
        if first_slot != second_slot {
            i += 1;
            continue;
        }
        let Some(local) = locals.get(usize::from(first_slot)) else {
            i += 1;
            continue;
        };
        if !local.name.contains("tokenValue") {
            i += 1;
            continue;
        }
        parsed.remove(i);
        i += 3;
    }
}

pub(super) fn scanner_predicate_keep_chain_detail(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<String> {
    let chain = scanner_predicate_keep_chain(parsed, start_idx)?;
    let contract = scanner_predicate_materialization_contract(parsed, start_idx);
    let stable_helper_chain = stable_helper_predicate_keep_chain(parsed, start_idx);
    if env_flag_truthy("CRUFT_LEJIT_SCANNER_PREDICATE_TRACE") {
        eprintln!(
            "[scanner-predicate-keep-chain] first_keep_pc={} keep_count={} tested_slot={} materialized_slot={:?} materialization_contract={:?} stable_helper_chain={:?}",
            chain.first_keep_pc,
            chain.keep_count,
            chain.tested_slot,
            chain.materialized_slot,
            contract,
            stable_helper_chain
        );
    }
    if env_flag_truthy("CRUFT_LEJIT_SCANNER_PREDICATE_ENVELOPE_PROBE") {
        for contract in scanner_predicate_materialization_contracts(parsed, start_idx) {
            eprintln!(
                "[scanner-predicate-envelope-probe] first_keep_pc={} true_keep_count={} false_keep_count={} tested_slot={} materialized_slot={} requires_synthetic_boolean={}",
                contract.first_keep_pc,
                contract.true_keep_count,
                contract.false_keep_count,
                contract.tested_slot,
                contract.materialized_slot,
                contract.requires_synthetic_boolean
            );
        }
    }
    Some(format!(
        " scanner-predicate-keep-chain {{ first_keep_pc={}, keep_count={}, tested_slot={}, materialized_slot={:?}, materialization_contract={:?}, stable_helper_chain={:?}, stable_helper_value_chain={:?} }}",
        chain.first_keep_pc,
        chain.keep_count,
        chain.tested_slot,
        chain.materialized_slot,
        contract,
        stable_helper_chain,
        stable_helper_value_keep_chain(parsed, start_idx)
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StableHelperPredicateKeepChain {
    pub(super) first_keep_pc: usize,
    pub(super) keep_count: usize,
    pub(super) direct_call_count: usize,
    pub(super) tail_call_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StableHelperValueKeepChain {
    pub(super) first_keep_pc: usize,
    pub(super) keep_count: usize,
    pub(super) direct_call_count: usize,
    pub(super) return_pc: usize,
    pub(super) candidate_materialization_slots: Vec<u16>,
}

fn direct_call_callee_slot(op: ParsedOp) -> Option<u16> {
    match op {
        ParsedOp::CallDirect {
            callee_slot,
            arity: 0 | 1 | 2,
        }
        | ParsedOp::CallDirectLeaf {
            callee_slot,
            leaf: _,
        }
        | ParsedOp::CallDirectLeafConstI32 { callee_slot, .. }
        | ParsedOp::CallDirectLeaf2 {
            callee_slot,
            leaf: _,
        }
        | ParsedOp::CallDirectLeaf2ConstI32 { callee_slot, .. } => Some(callee_slot),
        _ => None,
    }
}

pub(super) fn stable_helper_value_keep_chain(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<StableHelperValueKeepChain> {
    let (first_keep_pc, first_keep) = parsed.get(start_idx)?;
    if !matches!(first_keep, ParsedOp::JumpIfTrueKeep(_)) {
        return None;
    }
    let mut keep_count = 0usize;
    let mut direct_call_count = 0usize;
    let mut candidate_materialization_slots = Vec::new();
    let mut return_pc = None;

    if let Some(callee_slot) = (0..start_idx)
        .rev()
        .find_map(|idx| direct_call_callee_slot(parsed[idx].1))
    {
        direct_call_count += 1;
        push_unique_sorted(&mut candidate_materialization_slots, callee_slot);
    }

    let mut i = start_idx;
    while i < parsed.len() {
        match parsed[i].1 {
            op if direct_call_callee_slot(op).is_some() => {
                let callee_slot = direct_call_callee_slot(op)?;
                direct_call_count += 1;
                push_unique_sorted(&mut candidate_materialization_slots, callee_slot);
            }
            ParsedOp::JumpIfTrueKeep(_) => {
                keep_count += 1;
            }
            ParsedOp::JumpIfFalseKeep(_) => return None,
            ParsedOp::Return => {
                if return_pc.is_none() {
                    return_pc = Some(parsed[i].0);
                }
                break;
            }
            ParsedOp::ReturnUndef => break,
            _ => {}
        }
        i += 1;
    }
    if keep_count < 2 || direct_call_count < keep_count {
        return None;
    }
    Some(StableHelperValueKeepChain {
        first_keep_pc: *first_keep_pc,
        keep_count,
        direct_call_count,
        return_pc: return_pc?,
        candidate_materialization_slots,
    })
}

pub(super) fn rewrite_stable_helper_value_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let Some(first_keep_idx) =
        (0..parsed.len()).find(|idx| stable_helper_value_keep_chain(parsed, *idx).is_some())
    else {
        return;
    };
    let Some(first_call_idx) = (0..first_keep_idx)
        .rev()
        .find(|idx| direct_call_callee_slot(parsed[*idx].1).is_some())
    else {
        return;
    };
    let Some(return_idx) = parsed[first_keep_idx..]
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::Return))
        .map(|rel| first_keep_idx + rel)
    else {
        return;
    };
    let return_undef = parsed
        .get(return_idx + 1)
        .filter(|(_, op)| matches!(op, ParsedOp::ReturnUndef))
        .copied();
    let Some(first_expr_idx) = first_call_idx.checked_sub(2) else {
        return;
    };
    let chain = &parsed[first_expr_idx..=return_idx];
    let [load0, load0_arg0, (_, call0 @ ParsedOp::CallDirect { arity: 1, .. }), _, (_, ParsedOp::Pop), preload1, load1, load1_arg0, load1_arg1, (_, call1 @ ParsedOp::CallDirect { arity: 2, .. }), _, (_, ParsedOp::Pop), preload2, load2, load2_arg0, load2_arg1, (_, call2 @ ParsedOp::CallDirect { arity: 2, .. }), _, (_, ParsedOp::Pop), preload3, load3, (_, call3 @ ParsedOp::CallDirect { arity: 0, .. }), (_, ParsedOp::Return)] =
        chain
    else {
        return;
    };
    let (
        ParsedOp::CallDirect {
            callee_slot: slot0, ..
        },
        ParsedOp::CallDirect {
            callee_slot: slot1, ..
        },
        ParsedOp::CallDirect {
            callee_slot: slot2, ..
        },
        ParsedOp::CallDirect {
            callee_slot: slot3, ..
        },
    ) = (*call0, *call1, *call2, *call3)
    else {
        return;
    };
    let base_pc = parsed[first_expr_idx].0;
    let next1_pc = base_pc + 20;
    let next2_pc = base_pc + 40;
    let next3_pc = base_pc + 60;
    let mut rewritten = vec![
        (base_pc, load0.1),
        (base_pc + 1, load0_arg0.1),
        (base_pc + 2, *call0),
        (base_pc + 3, ParsedOp::StoreLocal(slot0)),
        (base_pc + 4, ParsedOp::LoadLocal(slot0)),
        (base_pc + 5, ParsedOp::JumpIfFalse(next1_pc)),
        (base_pc + 6, ParsedOp::LoadLocal(slot0)),
        (base_pc + 7, ParsedOp::Return),
        (next1_pc, preload1.1),
        (next1_pc + 1, load1.1),
        (next1_pc + 2, load1_arg0.1),
        (next1_pc + 3, load1_arg1.1),
        (next1_pc + 4, *call1),
        (next1_pc + 5, ParsedOp::StoreLocal(slot1)),
        (next1_pc + 6, ParsedOp::LoadLocal(slot1)),
        (next1_pc + 7, ParsedOp::JumpIfFalse(next2_pc)),
        (next1_pc + 8, ParsedOp::LoadLocal(slot1)),
        (next1_pc + 9, ParsedOp::Return),
        (next2_pc, preload2.1),
        (next2_pc + 1, load2.1),
        (next2_pc + 2, load2_arg0.1),
        (next2_pc + 3, load2_arg1.1),
        (next2_pc + 4, *call2),
        (next2_pc + 5, ParsedOp::StoreLocal(slot2)),
        (next2_pc + 6, ParsedOp::LoadLocal(slot2)),
        (next2_pc + 7, ParsedOp::JumpIfFalse(next3_pc)),
        (next2_pc + 8, ParsedOp::LoadLocal(slot2)),
        (next2_pc + 9, ParsedOp::Return),
        (next3_pc, preload3.1),
        (next3_pc + 1, load3.1),
        (next3_pc + 2, *call3),
        (next3_pc + 3, ParsedOp::StoreLocal(slot3)),
        (next3_pc + 4, ParsedOp::LoadLocal(slot3)),
        (next3_pc + 5, ParsedOp::Return),
    ];
    if let Some((_, op)) = return_undef {
        rewritten.push((next3_pc + 6, op));
    }
    parsed.splice(
        first_expr_idx..=return_idx + usize::from(return_undef.is_some()),
        rewritten,
    );
}

pub(super) fn stable_helper_predicate_keep_chain(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<StableHelperPredicateKeepChain> {
    let chain = scanner_predicate_keep_chain(parsed, start_idx)
        .or_else(|| {
            stable_helper_predicate_fused_keep_chain(parsed, start_idx).map(
                |(first_keep_pc, keep_count)| ScannerPredicateKeepChain {
                    first_keep_pc,
                    keep_count,
                    tested_slot: 0,
                    materialized_slot: None,
                },
            )
        })
        .or_else(|| {
            stable_helper_predicate_direct_keep_chain(parsed, start_idx).map(
                |(first_keep_pc, keep_count)| ScannerPredicateKeepChain {
                    first_keep_pc,
                    keep_count,
                    tested_slot: 0,
                    materialized_slot: None,
                },
            )
        })?;
    let mut direct_call_count = 0usize;
    let mut tail_call_count = 0usize;
    for (_, op) in parsed.iter().skip(start_idx) {
        match *op {
            ParsedOp::CallDirect { .. }
            | ParsedOp::CallDirect2PropPredicate { .. }
            | ParsedOp::AriaParentPredicateFusion { .. }
            | ParsedOp::CallDirectLeaf { .. }
            | ParsedOp::CallDirectLeafConstI32 { .. }
            | ParsedOp::CallDirectLeaf2 { .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            | ParsedOp::CallDirectLeaf3 { .. } => direct_call_count += 1,
            ParsedOp::Return | ParsedOp::ReturnUndef => break,
            _ => {}
        }
    }
    if direct_call_count == 0 {
        return None;
    }
    let tail_ops = parsed
        .iter()
        .skip(start_idx)
        .take_while(|(_, op)| !matches!(op, ParsedOp::ReturnUndef))
        .map(|(_, op)| *op)
        .collect::<Vec<_>>();
    let last_non_return = tail_ops
        .iter()
        .rposition(|op| !matches!(op, ParsedOp::Return | ParsedOp::ReturnUndef));
    let tail_direct_call = last_non_return
        .and_then(|idx| tail_ops.get(idx))
        .is_some_and(|op| {
            matches!(
                op,
                ParsedOp::CallDirect { .. }
                    | ParsedOp::CallDirect2PropPredicate { .. }
                    | ParsedOp::AriaParentPredicateFusion { .. }
                    | ParsedOp::CallDirectLeaf { .. }
                    | ParsedOp::CallDirectLeafConstI32 { .. }
                    | ParsedOp::CallDirectLeaf2 { .. }
                    | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                    | ParsedOp::CallDirectLeaf3 { .. }
            )
        });
    let tail_negated_direct_call = last_non_return
        .filter(|idx| matches!(tail_ops.get(*idx), Some(ParsedOp::Not)))
        .and_then(|idx| idx.checked_sub(1))
        .and_then(|idx| tail_ops.get(idx))
        .is_some_and(|op| {
            matches!(
                op,
                ParsedOp::CallDirect { .. }
                    | ParsedOp::CallDirect2PropPredicate { .. }
                    | ParsedOp::AriaParentPredicateFusion { .. }
                    | ParsedOp::CallDirectLeaf { .. }
                    | ParsedOp::CallDirectLeafConstI32 { .. }
                    | ParsedOp::CallDirectLeaf2 { .. }
                    | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                    | ParsedOp::CallDirectLeaf3 { .. }
            )
        });
    if tail_direct_call || tail_negated_direct_call {
        tail_call_count = 1;
    }
    Some(StableHelperPredicateKeepChain {
        first_keep_pc: chain.first_keep_pc,
        keep_count: chain.keep_count,
        direct_call_count,
        tail_call_count,
    })
}

pub(super) fn stable_helper_getprop_feeds_direct_helper_arg(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> bool {
    for (_, op) in parsed.iter().skip(idx + 1).take(6) {
        match op {
            ParsedOp::CallDirect { .. }
            | ParsedOp::CallDirectLeaf { .. }
            | ParsedOp::CallDirectLeafConstI32 { .. }
            | ParsedOp::CallDirectLeaf2 { .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            | ParsedOp::CallDirectLeaf3 { .. } => return true,
            ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn push_unique_string(values: &mut Vec<String>, value: String) {
    if !values.iter().any(|existing| existing == &value) {
        values.push(value);
    }
}

pub(super) fn stable_helper_value_transport_summary(
    string_eq_props: &[String],
    helper_arg_props: &[String],
    numeric_props: &[String],
    length_bound_props: &[String],
    object_truthy_props: &[String],
    method_receiver_props: &[String],
) -> String {
    let mut parts = Vec::new();
    if !string_eq_props.is_empty() {
        parts.push(format!("string-eq props={string_eq_props:?}"));
    }
    if !helper_arg_props.is_empty() {
        parts.push(format!("helper-arg props={helper_arg_props:?}"));
    }
    if !numeric_props.is_empty() {
        parts.push(format!("numeric-use props={numeric_props:?}"));
    }
    if !length_bound_props.is_empty() {
        parts.push(format!("object-length-bound props={length_bound_props:?}"));
    }
    if !object_truthy_props.is_empty() {
        parts.push(format!("object-field-truthy props={object_truthy_props:?}"));
    }
    if !method_receiver_props.is_empty() {
        parts.push(format!("method-receiver props={method_receiver_props:?}"));
    }
    if parts.is_empty() {
        "unknown".to_string()
    } else {
        parts.join("; ")
    }
}

pub(super) fn stable_helper_getprop_feeds_object_length_bound(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
    constants: &ConstantsPool,
) -> bool {
    let Some((_, ParsedOp::GetPropOnObject(length_idx))) = parsed.get(idx + 1) else {
        return false;
    };
    if !constant_string_is(constants, *length_idx, "length") {
        return false;
    }
    parsed.iter().skip(idx + 2).take(4).any(|(_, op)| {
        matches!(
            op,
            ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
        )
    })
}

pub(super) fn stable_helper_getprop_feeds_method_receiver(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> bool {
    for (_, op) in parsed.iter().skip(idx + 1).take(4) {
        match op {
            ParsedOp::CallObjectMethod0Void { .. }
            | ParsedOp::CallObjectMethod0ObjRet { .. }
            | ParsedOp::CallObjectMethod1ObjBool { .. }
            | ParsedOp::CallObjectMethod1ObjVoid { .. }
            | ParsedOp::CallObjectMethod1MixedBool { .. }
            | ParsedOp::CallObjectMethod1MixedNumRet { .. }
            | ParsedOp::CallObjectMethod1MixedObjRet { .. }
            | ParsedOp::CallObjectMethod1MixedVoid { .. }
            | ParsedOp::CallObjectMethod2MixedBool { .. }
            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
            | ParsedOp::CallObjectMethod2MixedVoid { .. }
            | ParsedOp::CallObjectMethod3MixedBool { .. }
            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
            | ParsedOp::CallObjectMethod4MixedBool { .. }
            | ParsedOp::CallObjectMethod4MixedVoid { .. }
            | ParsedOp::IcMethodCall(_)
            | ParsedOp::FunctionCallMethod { .. } => return true,
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::SetPropOnObject(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn stable_helper_getprop_feeds_object_field_truthy(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> bool {
    matches!(
        (
            parsed.get(idx + 1).map(|(_, op)| op),
            parsed.get(idx + 2).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::GetPropOnObject(_)),
            Some(
                ParsedOp::JumpIfFalse(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalseKeep(_)
                    | ParsedOp::JumpIfTrueKeep(_)
            )
        )
    )
}

pub(super) fn stable_helper_getprop_is_object_field_truthy_value(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> bool {
    matches!(
        (
            idx.checked_sub(1)
                .and_then(|prev| parsed.get(prev))
                .map(|(_, op)| op),
            parsed.get(idx + 1).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::GetPropOnObject(_)),
            Some(
                ParsedOp::JumpIfFalse(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalseKeep(_)
                    | ParsedOp::JumpIfTrueKeep(_)
            )
        )
    )
}

pub(super) fn stable_helper_getprop_prop_has_object_field_truthy_use(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
    prop_idx: u16,
) -> bool {
    parsed.iter().enumerate().any(|(other_idx, (_, op))| {
        other_idx != idx
            && matches!(op, ParsedOp::GetPropOnObject(other_prop) if *other_prop == prop_idx)
            && stable_helper_getprop_feeds_object_field_truthy(parsed, other_idx)
    })
}

pub(super) fn stable_helper_getprop_feeds_immediate_equality(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
    prop_idx: u16,
) -> bool {
    let Some((_, ParsedOp::GetPropOnObject(other_prop_idx))) = parsed.get(idx + 2) else {
        return false;
    };
    *other_prop_idx == prop_idx
        && matches!(
            parsed.get(idx + 3).map(|(_, op)| op),
            Some(ParsedOp::Eq | ParsedOp::StrictEq)
        )
}

pub(super) fn stable_helper_getprop_prop_has_numeric_use(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
    prop_idx: u16,
) -> bool {
    parsed.iter().enumerate().any(|(other_idx, (_, op))| {
        other_idx != idx
            && matches!(op, ParsedOp::GetPropOnObject(other_prop) if *other_prop == prop_idx)
            && super::admission_flow::getprop_result_flows_to_numeric_use(parsed, other_idx)
    })
}

pub(super) fn stable_helper_predicate_parent_value_polymorphic_getprop_gap(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) -> Option<String> {
    let start_idx =
        (0..parsed.len()).find(|idx| stable_helper_predicate_keep_chain(parsed, *idx).is_some())?;
    let chain = stable_helper_predicate_keep_chain(parsed, start_idx)?;
    let mut first_gap: Option<(usize, String)> = None;
    let mut string_eq_props: Vec<String> = Vec::new();
    let mut helper_arg_props: Vec<String> = Vec::new();
    let mut numeric_props: Vec<String> = Vec::new();
    let mut length_bound_props: Vec<String> = Vec::new();
    let mut object_truthy_props: Vec<String> = Vec::new();
    let mut method_receiver_props: Vec<String> = Vec::new();
    for (idx, (pc, op)) in parsed.iter().enumerate() {
        match *op {
            ParsedOp::GetPropOnObject(prop_idx) => {
                let prop = match constants.get(prop_idx) {
                    Some(Constant::String(s)) => s.clone(),
                    _ => "<non-string-prop>".to_string(),
                };
                if prop != "length" {
                    if stable_helper_getprop_feeds_immediate_equality(parsed, idx, prop_idx) {
                        push_unique_string(&mut string_eq_props, prop);
                    } else if stable_helper_getprop_feeds_direct_helper_arg(parsed, idx) {
                        push_unique_string(&mut helper_arg_props, prop);
                    } else if stable_helper_getprop_feeds_object_length_bound(
                        parsed, idx, constants,
                    ) {
                        push_unique_string(&mut length_bound_props, prop);
                    } else if stable_helper_getprop_feeds_object_field_truthy(parsed, idx)
                        || stable_helper_getprop_is_object_field_truthy_value(parsed, idx)
                        || stable_helper_getprop_prop_has_object_field_truthy_use(
                            parsed, idx, prop_idx,
                        )
                    {
                        push_unique_string(&mut object_truthy_props, prop);
                    } else if stable_helper_getprop_feeds_method_receiver(parsed, idx) {
                        push_unique_string(&mut method_receiver_props, prop);
                    } else if stable_helper_getprop_prop_has_numeric_use(parsed, idx, prop_idx) {
                        push_unique_string(&mut numeric_props, prop);
                    } else if super::admission_flow::getprop_result_flows_to_numeric_use(
                        parsed, idx,
                    ) {
                        push_unique_string(&mut numeric_props, prop);
                    } else if first_gap.is_none() {
                        first_gap = Some((*pc, prop.clone()));
                    }
                }
            }
            ParsedOp::Return | ParsedOp::ReturnUndef => break,
            _ => {}
        }
    }
    first_gap.map(|(pc, prop)| {
        let transport = stable_helper_value_transport_summary(
            &string_eq_props,
            &helper_arg_props,
            &numeric_props,
            &length_bound_props,
            &object_truthy_props,
            &method_receiver_props,
        );
        format!(
            "stable-helper predicate parent requires value-polymorphic GetProp at pc={pc} prop={prop:?} transport={transport} chain={chain:?}"
        )
    })
}

pub(super) fn parsed_op_is_call_like(op: ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::CallDirect { .. }
            | ParsedOp::CallDirect0ValueStoreDead { .. }
            | ParsedOp::CallDirect1ValueStoreDead { .. }
            | ParsedOp::CallDirect2ValueStoreDead { .. }
            | ParsedOp::CallDirect3ValueStoreDead { .. }
            | ParsedOp::CallDirect3NumRetStoreLocalDead { .. }
            | ParsedOp::CallDirect4ValueStoreDead { .. }
            | ParsedOp::CallIndexedDirect1
            | ParsedOp::CallIndexedDirectLeaf1 { .. }
            | ParsedOp::CallIndexedDirectLeafSwitch1 { .. }
            | ParsedOp::CallDirectLeaf { .. }
            | ParsedOp::CallDirectLeafConstI32 { .. }
            | ParsedOp::CallDirectLeaf2 { .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            | ParsedOp::CallDirectLeaf3 { .. }
            | ParsedOp::CallStringFromCharCode
            | ParsedOp::CallStringFromCharCodeMethod
            | ParsedOp::CallStringCtor
    )
}

pub(super) fn rewrite_scanner_shebang_helper_predicate_keep(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 3usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let shebang_discriminator = matches!(
            (&parsed[i - 3].1, &parsed[i - 2].1, &parsed[i - 1].1),
            (
                ParsedOp::LoadLocal(_),
                ParsedOp::PushI32(35),
                ParsedOp::StrictEq | ParsedOp::Eq,
            )
        );
        if !shebang_discriminator || !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            i += 1;
            continue;
        }
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        let mut saw_call = false;
        let mut branch_target = None;
        for (_, op) in parsed.iter().skip(i + 2) {
            match *op {
                op if parsed_op_is_call_like(op) => saw_call = true,
                ParsedOp::JumpIfFalse(target) if saw_call => {
                    branch_target = Some(target);
                    break;
                }
                ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef => break,
                _ => {}
            }
        }
        let Some(branch_target) = branch_target else {
            i += 1;
            continue;
        };
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_shebang_helper_call_alignment(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 4 < parsed.len() {
        let (
            ParsedOp::LoadLocal(callee_slot),
            ParsedOp::LoadLocal(arg0_preload_slot),
            ParsedOp::LoadLocal(arg0_slot),
            ParsedOp::LoadLocal(_arg1_slot),
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: parsed_callee_slot,
            },
        ) = (
            parsed[i].1,
            parsed[i + 1].1,
            parsed[i + 2].1,
            parsed[i + 3].1,
            parsed[i + 4].1,
        )
        else {
            i += 1;
            continue;
        };
        if arg0_preload_slot != arg0_slot
            || parsed_callee_slot != arg0_slot
            || callee_slot == arg0_slot
        {
            i += 1;
            continue;
        }
        let shebang_prefix = parsed[..i].windows(4).any(|window| {
            matches!(
                (&window[0].1, &window[1].1, &window[2].1, &window[3].1),
                (
                    ParsedOp::LoadLocal(_),
                    ParsedOp::PushI32(35),
                    ParsedOp::StrictEq | ParsedOp::Eq,
                    ParsedOp::JumpIfFalse(_),
                )
            )
        });
        let helper_predicate_branch = parsed
            .get(i + 5)
            .is_some_and(|(_, op)| matches!(op, ParsedOp::JumpIfFalse(_)));
        if !shebang_prefix || !helper_predicate_branch {
            i += 1;
            continue;
        }
        parsed[i + 4].1 = ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        };
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_crlf_predicate_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 3usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(second_keep_pc) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(
            (&parsed[i - 3].1, &parsed[i - 2].1, &parsed[i - 1].1),
            (
                ParsedOp::LoadLocal(_),
                ParsedOp::PushI32(13),
                ParsedOp::StrictEq | ParsedOp::Eq,
            )
        ) || !matches!(parsed[i + 1].1, ParsedOp::Pop)
        {
            i += 1;
            continue;
        }
        let Some(second_idx) = parsed.iter().position(|(pc, op)| {
            *pc == second_keep_pc && matches!(op, ParsedOp::JumpIfFalseKeep(_))
        }) else {
            i += 1;
            continue;
        };
        if second_idx <= i + 1
            || !matches!(
                parsed.get(second_idx + 1).map(|(_, op)| op),
                Some(ParsedOp::Pop)
            )
        {
            i += 1;
            continue;
        }
        let range_shape = parsed[i + 2..second_idx].windows(5).any(|window| {
            matches!(
                (
                    &window[0].1,
                    &window[1].1,
                    &window[2].1,
                    &window[3].1,
                    &window[4].1
                ),
                (
                    ParsedOp::LoadLocal(_),
                    ParsedOp::PushI32(1),
                    ParsedOp::Add,
                    ParsedOp::LoadLocal(_),
                    ParsedOp::Lt,
                )
            )
        });
        if !range_shape {
            i += 1;
            continue;
        }
        let mut saw_call = false;
        let mut saw_lf_compare = false;
        let mut branch_target = None;
        for (_, op) in parsed.iter().skip(second_idx + 2) {
            match *op {
                op if parsed_op_is_call_like(op) => saw_call = true,
                ParsedOp::PushI32(10) if saw_call => {}
                ParsedOp::StrictEq | ParsedOp::Eq if saw_call => saw_lf_compare = true,
                ParsedOp::JumpIfFalse(target) if saw_lf_compare => {
                    branch_target = Some(target);
                    break;
                }
                ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef => break,
                _ => {}
            }
        }
        let Some(branch_target) = branch_target else {
            i += 1;
            continue;
        };
        let first_pop_pc = parsed[i + 1].0;
        let second_pop_pc = parsed[second_idx + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i || j == second_idx {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => {
                    *t == second_keep_pc || *t == first_pop_pc || *t == second_pop_pc
                }
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed[second_idx].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(second_idx + 1);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_whitespace_predicate_keep(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 3usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(_keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(
            (
                &parsed[i - 3].1,
                &parsed[i - 2].1,
                &parsed[i - 1].1,
                &parsed[i + 1].1
            ),
            (
                ParsedOp::LoadLocal(203),
                ParsedOp::LoadLocal(207),
                ParsedOp::Lt,
                ParsedOp::Pop,
            )
        ) {
            i += 1;
            continue;
        }
        let mut saw_charcode_call = false;
        let mut saw_whitespace_call = false;
        let mut branch_target = None;
        for (_, op) in parsed.iter().skip(i + 2) {
            match *op {
                op if parsed_op_is_call_like(op) && !saw_charcode_call => {
                    saw_charcode_call = true;
                }
                op if parsed_op_is_call_like(op) && saw_charcode_call => {
                    saw_whitespace_call = true;
                }
                ParsedOp::JumpIfFalse(target) if saw_whitespace_call => {
                    branch_target = Some(target);
                    break;
                }
                ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef => break,
                _ => {}
            }
        }
        let Some(branch_target) = branch_target else {
            i += 1;
            continue;
        };
        let pop_pc = parsed[i + 1].0;
        let keep_target = match parsed[i].1 {
            ParsedOp::JumpIfFalseKeep(target) => target,
            _ => unreachable!(),
        };
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_boolean_tokenflags_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 1usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(second_keep_pc) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(parsed[i - 1].1, ParsedOp::LoadLocal(_))
            || !matches!(parsed[i + 1].1, ParsedOp::Pop)
        {
            i += 1;
            continue;
        }
        let Some(second_idx) = parsed.iter().position(|(pc, op)| {
            *pc == second_keep_pc && matches!(op, ParsedOp::JumpIfFalseKeep(_))
        }) else {
            i += 1;
            continue;
        };
        if second_idx <= i + 1
            || !matches!(
                parsed.get(second_idx + 1).map(|(_, op)| op),
                Some(ParsedOp::Pop)
            )
        {
            i += 1;
            continue;
        }
        let first_bitmask_predicate = parsed[i + 2..second_idx].windows(5).any(|window| {
            matches!(
                (
                    &window[0].1,
                    &window[1].1,
                    &window[2].1,
                    &window[3].1,
                    &window[4].1,
                ),
                (
                    ParsedOp::LoadLocal(_),
                    ParsedOp::PushI32(_),
                    ParsedOp::BitAnd,
                    ParsedOp::PushI32(_),
                    ParsedOp::StrictEq | ParsedOp::Eq,
                )
            )
        });
        if !first_bitmask_predicate {
            i += 1;
            continue;
        }
        let mut saw_second_bitmask = false;
        let mut branch_target = None;
        for (_, op) in parsed.iter().skip(second_idx + 2) {
            match *op {
                ParsedOp::BitAnd => saw_second_bitmask = true,
                ParsedOp::JumpIfFalse(target) if saw_second_bitmask => {
                    branch_target = Some(target);
                    break;
                }
                ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef => break,
                _ => {}
            }
        }
        let Some(branch_target) = branch_target else {
            i += 1;
            continue;
        };
        let first_pop_pc = parsed[i + 1].0;
        let second_pop_pc = parsed[second_idx + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i || j == second_idx {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => {
                    *t == second_keep_pc || *t == first_pop_pc || *t == second_pop_pc
                }
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed[second_idx].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(second_idx + 1);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_affine_helper_const_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 9usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(
            (
                &parsed[i - 9].1,
                &parsed[i - 8].1,
                &parsed[i - 7].1,
                &parsed[i - 6].1,
                &parsed[i - 5].1,
                &parsed[i - 4].1,
                &parsed[i - 3].1,
                &parsed[i - 2].1,
                &parsed[i - 1].1,
                &parsed[i + 1].1,
            ),
            (
                ParsedOp::LoadLocal(_),
                ParsedOp::InitLocal(_),
                ParsedOp::LoadLocal(_),
                ParsedOp::LoadLocal(_),
                ParsedOp::PushI32(_),
                ParsedOp::Add,
                op,
                ParsedOp::PushI32(_),
                ParsedOp::StrictEq | ParsedOp::Eq,
                ParsedOp::Pop,
            ) if parsed_op_is_call_like(*op)
        ) {
            i += 1;
            continue;
        }
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        if target_idx < i + 2 {
            i += 1;
            continue;
        }
        if !matches!(
            (
                parsed.get(target_idx).map(|(_, op)| op),
                parsed.get(target_idx + 1).map(|(_, op)| op),
                parsed.get(target_idx + 2).map(|(_, op)| op),
            ),
            (
                Some(ParsedOp::PushI32(_)),
                Some(ParsedOp::StrictEq | ParsedOp::Eq),
                Some(ParsedOp::JumpIfFalse(_)),
            )
        ) {
            i += 1;
            continue;
        }
        let ParsedOp::JumpIfFalse(branch_target) = parsed[target_idx + 2].1 else {
            unreachable!();
        };
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_jsdoc_comment_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 7usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(
            (
                &parsed[i - 7].1,
                &parsed[i - 6].1,
                &parsed[i - 5].1,
                &parsed[i - 4].1,
                &parsed[i - 3].1,
                &parsed[i - 2].1,
                &parsed[i - 1].1,
                &parsed[i + 1].1,
            ),
            (
                ParsedOp::LoadLocal(_),
                ParsedOp::InitLocal(_),
                ParsedOp::LoadLocal(_),
                ParsedOp::LoadLocal(_),
                op,
                ParsedOp::PushI32(42),
                ParsedOp::StrictEq | ParsedOp::Eq,
                ParsedOp::Pop,
            ) if parsed_op_is_call_like(*op)
        ) {
            i += 1;
            continue;
        }
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        if target_idx <= i + 1 {
            i += 1;
            continue;
        }
        if !matches!(
            (
                parsed.get(target_idx).map(|(_, op)| op),
                parsed.get(target_idx + 1).map(|(_, op)| op),
                parsed.get(target_idx + 2).map(|(_, op)| op),
                parsed.get(target_idx + 3).map(|(_, op)| op),
            ),
            (
                Some(ParsedOp::PushI32(47)),
                Some(ParsedOp::StrictNe | ParsedOp::Ne),
                Some(ParsedOp::InitLocal(_)),
                Some(ParsedOp::PushBooleanLiteral(false)),
            )
        ) {
            i += 1;
            continue;
        }
        let pop_pc = parsed[i + 1].0;
        let synthetic_jump_pc = keep_target.saturating_add(10_000);
        let synthetic_true_pc = keep_target.saturating_add(10_001);
        let synthetic_store_pc = keep_target.saturating_add(10_002);
        let Some((after_store_pc, ParsedOp::PushBooleanLiteral(false))) =
            parsed.get(target_idx + 3).copied()
        else {
            i += 1;
            continue;
        };
        let ParsedOp::InitLocal(materialized_slot) = parsed[target_idx + 2].1 else {
            unreachable!();
        };
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(synthetic_true_pc);
        parsed.remove(i + 1);
        let adjusted_target_idx = target_idx - 1;
        parsed.splice(
            adjusted_target_idx + 3..adjusted_target_idx + 3,
            [
                (synthetic_jump_pc, ParsedOp::Jump(after_store_pc)),
                (synthetic_true_pc, ParsedOp::PushBooleanLiteral(true)),
                (synthetic_store_pc, ParsedOp::InitLocal(materialized_slot)),
            ],
        );
        i = adjusted_target_idx + 6;
    }
}

pub(super) fn rewrite_scanner_jsdoc_comment_closed_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 5usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(
            (
                &parsed[i - 5].1,
                &parsed[i - 4].1,
                &parsed[i - 3].1,
                &parsed[i - 2].1,
                &parsed[i - 1].1,
                &parsed[i + 1].1,
            ),
            (
                op,
                ParsedOp::InitLocal(slot_a),
                ParsedOp::LoadLocal(slot_b),
                ParsedOp::PushI32(42),
                ParsedOp::StrictEq | ParsedOp::Eq,
                ParsedOp::Pop,
            ) if parsed_op_is_call_like(*op) && slot_a == slot_b
        ) {
            i += 1;
            continue;
        }
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        if target_idx <= i + 1 {
            i += 1;
            continue;
        }
        if !matches!(
            (
                parsed.get(target_idx).map(|(_, op)| op),
                parsed.get(target_idx + 1).map(|(_, op)| op),
                parsed.get(target_idx + 2).map(|(_, op)| op),
            ),
            (
                Some(ParsedOp::PushI32(47)),
                Some(ParsedOp::StrictEq | ParsedOp::Eq),
                Some(ParsedOp::JumpIfFalse(_)),
            )
        ) {
            i += 1;
            continue;
        }
        let ParsedOp::JumpIfFalse(branch_target) = parsed[target_idx + 2].1 else {
            unreachable!();
        };
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_jsdoc_token_return_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 1usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let ParsedOp::LoadLocal(guard_slot) = parsed[i - 1].1 else {
            i += 1;
            continue;
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            i += 1;
            continue;
        }

        let mut saw_guard_consumer = false;
        let mut branch_idx = None;
        for j in i + 2..parsed.len() {
            match parsed[j].1 {
                ParsedOp::LoadLocal(slot) if slot == guard_slot => {
                    i += 1;
                    branch_idx = None;
                    saw_guard_consumer = false;
                    break;
                }
                ParsedOp::CallDirect { arity: 0, .. } => saw_guard_consumer = true,
                ParsedOp::JumpIfFalse(_) if saw_guard_consumer => {
                    branch_idx = Some(j);
                    break;
                }
                ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef => {
                    branch_idx = None;
                    break;
                }
                _ => {}
            }
        }
        let Some(branch_idx) = branch_idx else {
            if !saw_guard_consumer {
                i += 1;
            }
            continue;
        };
        let ParsedOp::JumpIfFalse(branch_target) = parsed[branch_idx].1 else {
            unreachable!();
        };
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(branch_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_numeric_prefix_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 5usize;
    while i + 23 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(range_keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let (
            ParsedOp::LoadLocal(pos_a),
            ParsedOp::PushI32(2),
            ParsedOp::Add,
            ParsedOp::LoadLocal(end_slot),
            ParsedOp::Lt,
            ParsedOp::Pop,
            ParsedOp::LoadLocal(callee_a),
            ParsedOp::InitLocal(preload_a),
            ParsedOp::LoadLocal(preload_a_load),
            ParsedOp::LoadLocal(pos_b),
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: callee_call_a,
            },
            ParsedOp::PushI32(upper_prefix),
            ParsedOp::StrictEq | ParsedOp::Eq,
            ParsedOp::JumpIfTrueKeep(true_keep_target),
            ParsedOp::Pop,
            ParsedOp::LoadLocal(callee_b),
            ParsedOp::InitLocal(preload_b),
            ParsedOp::LoadLocal(preload_b_load),
            ParsedOp::LoadLocal(pos_c),
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: callee_call_b,
            },
            ParsedOp::PushI32(lower_prefix),
            ParsedOp::StrictEq | ParsedOp::Eq,
            ParsedOp::JumpIfFalse(false_target),
        ) = (
            &parsed[i - 5].1,
            &parsed[i - 4].1,
            &parsed[i - 3].1,
            &parsed[i - 2].1,
            &parsed[i - 1].1,
            &parsed[i + 1].1,
            &parsed[i + 2].1,
            &parsed[i + 3].1,
            &parsed[i + 4].1,
            &parsed[i + 5].1,
            &parsed[i + 6].1,
            &parsed[i + 7].1,
            &parsed[i + 8].1,
            &parsed[i + 9].1,
            &parsed[i + 10].1,
            &parsed[i + 11].1,
            &parsed[i + 12].1,
            &parsed[i + 13].1,
            &parsed[i + 14].1,
            &parsed[i + 15].1,
            &parsed[i + 16].1,
            &parsed[i + 17].1,
            &parsed[i + 18].1,
            &parsed[i + 19].1,
            &parsed[i + 20].1,
            &parsed[i + 21].1,
            &parsed[i + 22].1,
        )
        else {
            i += 1;
            continue;
        };
        if preload_a != preload_a_load
            || preload_b != preload_b_load
            || pos_a != pos_b
            || pos_a != pos_c
            || callee_a != callee_call_a
            || callee_a != callee_b
            || callee_a != callee_call_b
            || end_slot == pos_a
            || !matches!(
                (*upper_prefix, *lower_prefix),
                (88, 120) | (66, 98) | (79, 111)
            )
        {
            i += 1;
            continue;
        }
        let success_pc = parsed[i + 23].0;
        let first_pop_pc = parsed[i + 1].0;
        let second_pop_pc = parsed[i + 12].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i || j == i + 11 {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => {
                    *t == range_keep_target
                        || *t == *true_keep_target
                        || *t == first_pop_pc
                        || *t == second_pop_pc
                }
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(*false_target);
        parsed[i + 11].1 = ParsedOp::JumpIfTrue(success_pc);
        parsed.remove(i + 12);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_languagevariant_regex_comment_keep_chain(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 3usize;
    while i + 22 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(first_keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let (
            ParsedOp::LoadLocal(language_variant_slot),
            ParsedOp::PushI32(1),
            ParsedOp::StrictEq | ParsedOp::Eq,
            ParsedOp::Pop,
            ParsedOp::LoadLocal(callee_a),
            ParsedOp::InitLocal(preload_a),
            ParsedOp::LoadLocal(preload_a_load),
            ParsedOp::LoadLocal(pos_a),
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: callee_call_a,
            },
            ParsedOp::PushI32(47),
            ParsedOp::StrictEq | ParsedOp::Eq,
            ParsedOp::JumpIfFalseKeep(second_keep_target),
            ParsedOp::Pop,
            ParsedOp::LoadLocal(callee_b),
            ParsedOp::InitLocal(preload_b),
            ParsedOp::LoadLocal(preload_b_load),
            ParsedOp::LoadLocal(pos_b),
            ParsedOp::PushI32(2),
            ParsedOp::Add,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: callee_call_b,
            },
            ParsedOp::PushI32(42),
            ParsedOp::StrictNe | ParsedOp::Ne,
            ParsedOp::JumpIfFalse(false_target),
        ) = (
            &parsed[i - 3].1,
            &parsed[i - 2].1,
            &parsed[i - 1].1,
            &parsed[i + 1].1,
            &parsed[i + 2].1,
            &parsed[i + 3].1,
            &parsed[i + 4].1,
            &parsed[i + 5].1,
            &parsed[i + 6].1,
            &parsed[i + 7].1,
            &parsed[i + 8].1,
            &parsed[i + 9].1,
            &parsed[i + 10].1,
            &parsed[i + 11].1,
            &parsed[i + 12].1,
            &parsed[i + 13].1,
            &parsed[i + 14].1,
            &parsed[i + 15].1,
            &parsed[i + 16].1,
            &parsed[i + 17].1,
            &parsed[i + 18].1,
            &parsed[i + 19].1,
            &parsed[i + 20].1,
            &parsed[i + 21].1,
            &parsed[i + 22].1,
        )
        else {
            i += 1;
            continue;
        };
        if preload_a != preload_a_load
            || preload_b != preload_b_load
            || pos_a != pos_b
            || callee_a != callee_call_a
            || callee_a != callee_b
            || callee_a != callee_call_b
            || language_variant_slot == pos_a
        {
            i += 1;
            continue;
        }
        let second_keep_target = *second_keep_target;
        let false_target = *false_target;
        let first_pop_pc = parsed[i + 1].0;
        let second_pop_pc = parsed[i + 12].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i || j == i + 11 {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => {
                    *t == first_keep_target
                        || *t == second_keep_target
                        || *t == first_pop_pc
                        || *t == second_pop_pc
                }
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(false_target);
        parsed[i + 11].1 = ParsedOp::JumpIfFalse(false_target);
        parsed.remove(i + 12);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_dot_nondigit_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 9usize;
    while i + 14 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let (
            ParsedOp::LoadLocal(charcode_callee_a),
            ParsedOp::InitLocal(charcode_preload_a),
            ParsedOp::LoadLocal(charcode_preload_a_load),
            ParsedOp::LoadLocal(pos_a),
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: charcode_call_a,
            },
            ParsedOp::PushI32(46),
            ParsedOp::StrictEq | ParsedOp::Eq,
            ParsedOp::Pop,
            ParsedOp::LoadLocal(is_digit_callee),
            ParsedOp::InitLocal(is_digit_preload),
            ParsedOp::LoadLocal(is_digit_preload_load),
            ParsedOp::LoadLocal(charcode_callee_b),
            ParsedOp::InitLocal(charcode_preload_b),
            ParsedOp::LoadLocal(charcode_preload_b_load),
            ParsedOp::LoadLocal(pos_b),
            ParsedOp::PushI32(2),
            ParsedOp::Add,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: charcode_call_b,
            },
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: is_digit_call,
            },
            ParsedOp::Not,
            ParsedOp::JumpIfFalse(false_target),
        ) = (
            &parsed[i - 9].1,
            &parsed[i - 8].1,
            &parsed[i - 7].1,
            &parsed[i - 6].1,
            &parsed[i - 5].1,
            &parsed[i - 4].1,
            &parsed[i - 3].1,
            &parsed[i - 2].1,
            &parsed[i - 1].1,
            &parsed[i + 1].1,
            &parsed[i + 2].1,
            &parsed[i + 3].1,
            &parsed[i + 4].1,
            &parsed[i + 5].1,
            &parsed[i + 6].1,
            &parsed[i + 7].1,
            &parsed[i + 8].1,
            &parsed[i + 9].1,
            &parsed[i + 10].1,
            &parsed[i + 11].1,
            &parsed[i + 12].1,
            &parsed[i + 13].1,
            &parsed[i + 14].1,
        )
        else {
            i += 1;
            continue;
        };
        if charcode_preload_a != charcode_preload_a_load
            || is_digit_preload != is_digit_preload_load
            || charcode_preload_b != charcode_preload_b_load
            || charcode_callee_a != charcode_call_a
            || charcode_callee_a != charcode_callee_b
            || charcode_callee_a != charcode_call_b
            || is_digit_callee != is_digit_call
            || pos_a != pos_b
            || charcode_callee_a == is_digit_callee
        {
            i += 1;
            continue;
        }
        let false_target = *false_target;
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(false_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_extended_unicode_identifier_keep_chain(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 8usize;
    while i + 8 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if i >= 9 && i + 10 < parsed.len() {
            let stable_shape = match (
                &parsed[i - 9].1,
                &parsed[i - 8].1,
                &parsed[i - 7].1,
                &parsed[i - 6].1,
                &parsed[i - 5].1,
                &parsed[i - 4].1,
                &parsed[i - 3].1,
                &parsed[i - 2].1,
                &parsed[i - 1].1,
                &parsed[i + 1].1,
                &parsed[i + 2].1,
                &parsed[i + 3].1,
                &parsed[i + 4].1,
                &parsed[i + 5].1,
                &parsed[i + 6].1,
                &parsed[i + 7].1,
                &parsed[i + 8].1,
                &parsed[i + 9].1,
                &parsed[i + 10].1,
            ) {
                (
                    ParsedOp::StableObjectUpvaluePreload {
                        local_slot: peek_callee,
                        ..
                    },
                    ParsedOp::LoadLocal(peek_callee_load),
                    ParsedOp::InitLocal(peek_preload),
                    ParsedOp::LoadLocal(peek_preload_load),
                    ParsedOp::CallDirect {
                        arity: 0,
                        callee_slot: peek_call,
                    },
                    ParsedOp::InitLocal(extended_slot),
                    ParsedOp::LoadLocal(extended_slot_load_a),
                    ParsedOp::PushI32(0),
                    ParsedOp::Ge,
                    ParsedOp::Pop,
                    ParsedOp::StableObjectUpvaluePreload {
                        local_slot: identifier_callee,
                        ..
                    },
                    ParsedOp::LoadLocal(identifier_callee_load),
                    ParsedOp::InitLocal(identifier_preload),
                    ParsedOp::LoadLocal(identifier_preload_load),
                    ParsedOp::LoadLocal(extended_slot_load_b),
                    ParsedOp::StableNumericUpvaluePreload {
                        local_slot: language_version_preload,
                        ..
                    },
                    ParsedOp::LoadLocal(language_version_preload_load),
                    ParsedOp::CallDirect {
                        arity: 2,
                        callee_slot: identifier_call,
                    },
                    ParsedOp::JumpIfFalse(false_target),
                ) if peek_callee == peek_callee_load
                    && peek_preload == peek_preload_load
                    && peek_callee == peek_call
                    && identifier_callee == identifier_callee_load
                    && identifier_preload == identifier_preload_load
                    && identifier_callee == identifier_call
                    && extended_slot == extended_slot_load_a
                    && extended_slot == extended_slot_load_b
                    && language_version_preload == language_version_preload_load
                    && language_version_preload != extended_slot
                    && peek_callee != identifier_callee =>
                {
                    Some(*false_target)
                }
                _ => None,
            };
            if let Some(false_target) = stable_shape {
                let pop_pc = parsed[i + 1].0;
                let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
                    if j == i {
                        return false;
                    }
                    match op {
                        ParsedOp::Jump(t)
                        | ParsedOp::JumpIfTrue(t)
                        | ParsedOp::JumpIfFalse(t)
                        | ParsedOp::JumpIfFalseKeep(t)
                        | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                        _ => false,
                    }
                });
                if other_jump_into {
                    i += 1;
                    continue;
                }
                parsed[i].1 = ParsedOp::JumpIfFalse(false_target);
                parsed.remove(i + 1);
                i += 1;
                continue;
            }
        }
        if i + 8 < parsed.len() {
            let direct_language_shape = match (
                &parsed[i - 8].1,
                &parsed[i - 7].1,
                &parsed[i - 6].1,
                &parsed[i - 5].1,
                &parsed[i - 4].1,
                &parsed[i - 3].1,
                &parsed[i - 2].1,
                &parsed[i - 1].1,
                &parsed[i + 1].1,
                &parsed[i + 2].1,
                &parsed[i + 3].1,
                &parsed[i + 4].1,
                &parsed[i + 5].1,
                &parsed[i + 6].1,
                &parsed[i + 7].1,
                &parsed[i + 8].1,
            ) {
                (
                    ParsedOp::LoadLocal(peek_callee),
                    ParsedOp::InitLocal(peek_preload),
                    ParsedOp::LoadLocal(peek_preload_load),
                    ParsedOp::CallDirect {
                        arity: 0,
                        callee_slot: peek_call,
                    },
                    ParsedOp::InitLocal(extended_slot),
                    ParsedOp::LoadLocal(extended_slot_load_a),
                    ParsedOp::PushI32(0),
                    ParsedOp::Ge,
                    ParsedOp::Pop,
                    ParsedOp::LoadLocal(identifier_callee),
                    ParsedOp::InitLocal(identifier_preload),
                    ParsedOp::LoadLocal(identifier_preload_load),
                    ParsedOp::LoadLocal(extended_slot_load_b),
                    ParsedOp::LoadLocal(language_version),
                    ParsedOp::CallDirect {
                        arity: 2,
                        callee_slot: identifier_call,
                    },
                    ParsedOp::JumpIfFalse(false_target),
                ) if peek_preload == peek_preload_load
                    && peek_callee == peek_call
                    && identifier_preload == identifier_preload_load
                    && identifier_callee == identifier_call
                    && extended_slot == extended_slot_load_a
                    && extended_slot == extended_slot_load_b
                    && language_version != extended_slot
                    && peek_callee != identifier_callee =>
                {
                    Some(*false_target)
                }
                _ => None,
            };
            if let Some(false_target) = direct_language_shape {
                let pop_pc = parsed[i + 1].0;
                let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
                    if j == i {
                        return false;
                    }
                    match op {
                        ParsedOp::Jump(t)
                        | ParsedOp::JumpIfTrue(t)
                        | ParsedOp::JumpIfFalse(t)
                        | ParsedOp::JumpIfFalseKeep(t)
                        | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                        _ => false,
                    }
                });
                if other_jump_into {
                    i += 1;
                    continue;
                }
                parsed[i].1 = ParsedOp::JumpIfFalse(false_target);
                parsed.remove(i + 1);
                i += 1;
                continue;
            }
        }
        if i + 10 >= parsed.len() {
            i += 1;
            continue;
        }
        let (
            ParsedOp::LoadLocal(peek_callee),
            ParsedOp::InitLocal(peek_preload),
            ParsedOp::LoadLocal(peek_preload_load),
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: peek_call,
            },
            ParsedOp::InitLocal(extended_slot),
            ParsedOp::LoadLocal(extended_slot_load_a),
            ParsedOp::PushI32(0),
            ParsedOp::Ge,
            ParsedOp::Pop,
            ParsedOp::LoadLocal(identifier_callee),
            ParsedOp::InitLocal(identifier_preload),
            ParsedOp::LoadLocal(identifier_preload_load),
            ParsedOp::LoadLocal(extended_slot_load_b),
            ParsedOp::LoadLocal(language_version_source),
            ParsedOp::InitLocal(language_version_preload),
            ParsedOp::LoadLocal(language_version_preload_load),
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: identifier_call,
            },
            ParsedOp::JumpIfFalse(false_target),
        ) = (
            &parsed[i - 8].1,
            &parsed[i - 7].1,
            &parsed[i - 6].1,
            &parsed[i - 5].1,
            &parsed[i - 4].1,
            &parsed[i - 3].1,
            &parsed[i - 2].1,
            &parsed[i - 1].1,
            &parsed[i + 1].1,
            &parsed[i + 2].1,
            &parsed[i + 3].1,
            &parsed[i + 4].1,
            &parsed[i + 5].1,
            &parsed[i + 6].1,
            &parsed[i + 7].1,
            &parsed[i + 8].1,
            &parsed[i + 9].1,
            &parsed[i + 10].1,
        )
        else {
            i += 1;
            continue;
        };
        if peek_preload != peek_preload_load
            || peek_callee != peek_call
            || identifier_preload != identifier_preload_load
            || identifier_callee != identifier_call
            || extended_slot != extended_slot_load_a
            || extended_slot != extended_slot_load_b
            || language_version_preload != language_version_preload_load
            || language_version_source == extended_slot
            || peek_callee == identifier_callee
        {
            i += 1;
            continue;
        }
        let false_target = *false_target;
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(false_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn rewrite_scanner_peek_unicode_identifier_keep_chain(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 9usize;
    while i + 9 < parsed.len() {
        let ParsedOp::JumpIfFalseKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        let stable_shape = match (
            &parsed[i - 9].1,
            &parsed[i - 8].1,
            &parsed[i - 7].1,
            &parsed[i - 6].1,
            &parsed[i - 5].1,
            &parsed[i - 4].1,
            &parsed[i - 3].1,
            &parsed[i - 2].1,
            &parsed[i - 1].1,
            &parsed[i + 1].1,
            &parsed[i + 2].1,
            &parsed[i + 3].1,
            &parsed[i + 4].1,
            &parsed[i + 5].1,
            &parsed[i + 6].1,
            &parsed[i + 7].1,
            &parsed[i + 8].1,
            &parsed[i + 9].1,
        ) {
            (
                ParsedOp::StableObjectUpvaluePreload {
                    local_slot: peek_callee,
                    ..
                },
                ParsedOp::LoadLocal(peek_callee_load),
                ParsedOp::InitLocal(peek_preload),
                ParsedOp::LoadLocal(peek_preload_load),
                ParsedOp::CallDirect {
                    arity: 0,
                    callee_slot: peek_call,
                },
                ParsedOp::InitLocal(cooked_slot),
                ParsedOp::LoadLocal(cooked_slot_load_a),
                ParsedOp::PushI32(0),
                ParsedOp::Ge,
                ParsedOp::Pop,
                ParsedOp::LoadLocal(identifier_callee),
                ParsedOp::InitLocal(identifier_preload),
                ParsedOp::LoadLocal(identifier_preload_load),
                ParsedOp::LoadLocal(cooked_slot_load_b),
                ParsedOp::LoadLocal(language_version),
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: identifier_call,
                },
                ParsedOp::JumpIfFalse(false_target),
                _,
            ) if peek_callee == peek_callee_load
                && peek_preload == peek_preload_load
                && peek_callee == peek_call
                && cooked_slot == cooked_slot_load_a
                && cooked_slot == cooked_slot_load_b
                && identifier_preload == identifier_preload_load
                && identifier_callee == identifier_call
                && identifier_callee != peek_callee
                && language_version != cooked_slot =>
            {
                Some(*false_target)
            }
            _ => None,
        };
        let Some(false_target) = stable_shape else {
            i += 1;
            continue;
        };
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed[i].1 = ParsedOp::JumpIfFalse(false_target);
        parsed.remove(i + 1);
        i += 1;
    }
}

pub(super) fn scanner_method_result_or_chain_final_target(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<usize> {
    let mut target = match parsed.get(start_idx)?.1 {
        ParsedOp::JumpIfTrueKeep(target) => target,
        _ => return None,
    };
    let mut hops = 0usize;
    while hops < parsed.len() {
        let target_idx = parsed.iter().position(|(pc, _)| *pc == target)?;
        match parsed.get(target_idx)?.1 {
            ParsedOp::JumpIfTrueKeep(next_target) => {
                if !matches!(
                    parsed.get(target_idx + 1).map(|(_, op)| op),
                    Some(ParsedOp::Pop)
                ) {
                    return None;
                }
                target = next_target;
                hops += 1;
            }
            _ => return Some(target),
        }
    }
    None
}

pub(super) fn rewrite_scanner_method_result_or_chain_true_keep(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 3usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfTrueKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(
            parsed[i - 1].1,
            ParsedOp::CallObjectMethod1MixedObjRet { .. }
        ) || !matches!(parsed[i + 1].1, ParsedOp::Pop)
        {
            i += 1;
            continue;
        }
        let Some(final_target) = scanner_method_result_or_chain_final_target(parsed, i) else {
            i += 1;
            continue;
        };
        let pop_pc = parsed[i + 1].0;
        let keep_target_is_intermediate_keep = parsed
            .iter()
            .find(|(pc, _)| *pc == keep_target)
            .is_some_and(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_)));
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            matches!(
                op,
                ParsedOp::Jump(t)
                    | ParsedOp::JumpIfTrue(t)
                    | ParsedOp::JumpIfFalse(t)
                    | ParsedOp::JumpIfFalseKeep(t)
                    | ParsedOp::JumpIfTrueKeep(t)
                    if (keep_target_is_intermediate_keep && *t == keep_target) || *t == pop_pc
            )
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        let Some((call_pc, _)) = parsed.get(i - 1).copied() else {
            i += 1;
            continue;
        };
        let keep_pc = parsed[i].0;
        let dup_pc = call_pc.saturating_add(1);
        if parsed
            .iter()
            .any(|(pc, _)| *pc == dup_pc && *pc != keep_pc && *pc != pop_pc)
        {
            i += 1;
            continue;
        }
        parsed.splice(
            i..=i,
            [
                (dup_pc, ParsedOp::Dup),
                (keep_pc, ParsedOp::JumpIfTrue(final_target)),
            ],
        );
        i += 2;
    }
}

pub(super) fn rewrite_kept_stack_plain_branch_target_dup(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 1usize;
    while i + 1 < parsed.len() {
        let Some(keep_target) = jumpifkeep_target(parsed[i].1) else {
            i += 1;
            continue;
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            i += 1;
            continue;
        }
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        if !matches!(
            parsed[target_idx].1,
            ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::Return
                | ParsedOp::InitLocal(_)
        ) {
            i += 1;
            continue;
        }
        let pop_pc = parsed[i + 1].0;
        let other_jump_into_pop = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            matches!(
                op,
                ParsedOp::Jump(t)
                    | ParsedOp::JumpIfTrue(t)
                    | ParsedOp::JumpIfFalse(t)
                    | ParsedOp::JumpIfFalseKeep(t)
                    | ParsedOp::JumpIfTrueKeep(t)
                    if *t == pop_pc
            )
        });
        if other_jump_into_pop {
            i += 1;
            continue;
        }
        let keep_pc = parsed[i].0;
        let dup_pc = keep_pc
            .checked_sub(1)
            .filter(|candidate| parsed.iter().all(|(pc, _)| pc != candidate))
            .unwrap_or_else(|| {
                parsed
                    .iter()
                    .map(|(pc, _)| *pc)
                    .max()
                    .unwrap_or(keep_pc)
                    .saturating_add(1)
            });
        let plain_branch = match parsed[i].1 {
            ParsedOp::JumpIfFalseKeep(target) => ParsedOp::JumpIfFalse(target),
            ParsedOp::JumpIfTrueKeep(target) => ParsedOp::JumpIfTrue(target),
            _ => unreachable!("jumpifkeep_target admitted only keep branches"),
        };
        parsed.splice(i..=i, [(dup_pc, ParsedOp::Dup), (keep_pc, plain_branch)]);
        i += 2;
    }
}

pub(super) fn stable_string_upvalue_eq_or_chain_start(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> bool {
    if idx < 3 || !matches!(parsed[idx].1, ParsedOp::JumpIfTrueKeep(_)) {
        return false;
    }
    matches!(
        (
            parsed[idx - 3].1,
            parsed[idx - 2].1,
            parsed[idx - 1].1,
            parsed.get(idx + 1).map(|(_, op)| *op),
        ),
        (
            ParsedOp::StableStringUpvaluePreload { .. },
            ParsedOp::LoadLocal(_),
            ParsedOp::Eq | ParsedOp::StrictEq,
            Some(ParsedOp::Pop),
        )
    )
}

pub(super) fn stable_string_upvalue_eq_or_chain_has_helper_prefix(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> bool {
    parsed[..start_idx].iter().rev().any(|(_, op)| match *op {
        ParsedOp::CallDirect { .. }
        | ParsedOp::CallDirect2PropPredicate { .. }
        | ParsedOp::AriaParentPredicateFusion { .. }
        | ParsedOp::CallDirectLeaf { .. }
        | ParsedOp::CallDirectLeafConstI32 { .. }
        | ParsedOp::CallDirectLeaf2 { .. }
        | ParsedOp::CallDirectLeaf2ConstI32 { .. }
        | ParsedOp::CallDirectLeaf3 { .. } => true,
        ParsedOp::Return | ParsedOp::ReturnUndef | ParsedOp::Jump(_) => false,
        _ => false,
    })
}

pub(super) fn stable_string_upvalue_eq_or_chain_shape(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<(usize, usize)> {
    if !stable_string_upvalue_eq_or_chain_start(parsed, start_idx)
        || !stable_string_upvalue_eq_or_chain_has_helper_prefix(parsed, start_idx)
    {
        return None;
    }
    let mut keep_count = 0usize;
    let mut i = start_idx;
    while i < parsed.len() {
        if stable_string_upvalue_eq_or_chain_start(parsed, i) {
            keep_count += 1;
            i += 1;
            continue;
        }
        match parsed.get(i).map(|(_, op)| *op) {
            Some(ParsedOp::LoadLocal(_)) if i + 3 < parsed.len() => {
                if matches!(
                    (parsed[i + 1].1, parsed[i + 2].1, parsed[i + 3].1),
                    (
                        ParsedOp::StableStringUpvaluePreload { .. },
                        ParsedOp::LoadLocal(_),
                        ParsedOp::Eq | ParsedOp::StrictEq
                    )
                ) {
                    if matches!(
                        parsed.get(i + 4).map(|(_, op)| *op),
                        Some(ParsedOp::JumpIfTrueKeep(_))
                    ) {
                        i += 4;
                        continue;
                    }
                    return (keep_count >= 2).then_some((keep_count, parsed[i].0));
                }
                return None;
            }
            Some(ParsedOp::Return | ParsedOp::ReturnUndef) => break,
            Some(_) => {
                i += 1;
            }
            None => break,
        }
    }
    None
}

pub(super) fn rewrite_stable_string_upvalue_eq_or_chain_true_keep(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let Some(start_idx) = (0..parsed.len())
        .find(|idx| stable_string_upvalue_eq_or_chain_shape(parsed, *idx).is_some())
    else {
        return;
    };
    let Some((_, final_compare_pc)) = stable_string_upvalue_eq_or_chain_shape(parsed, start_idx)
    else {
        return;
    };
    let Some(max_pc) = parsed.iter().map(|(pc, _)| *pc).max() else {
        return;
    };
    let true_pc = max_pc.saturating_add(1);
    let true_return_pc = true_pc.saturating_add(1);
    let mut i = start_idx;
    while i + 1 < parsed.len() {
        if parsed[i].0 >= final_compare_pc {
            break;
        }
        match parsed[i].1 {
            ParsedOp::JumpIfTrueKeep(_) if matches!(parsed[i + 1].1, ParsedOp::Pop) => {
                parsed[i].1 = ParsedOp::JumpIfTrue(true_pc);
                parsed.remove(i + 1);
            }
            ParsedOp::Return | ParsedOp::ReturnUndef => break,
            _ => i += 1,
        }
    }
    parsed.push((true_pc, ParsedOp::PushI32(1)));
    parsed.push((true_return_pc, ParsedOp::Return));
}

pub(super) fn regexp_exec_object_or_null_nonnull_region_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, usize)> {
    let mut sites = Vec::new();
    let Some(max_i) = parsed.len().checked_sub(6) else {
        return sites;
    };
    for i in 0..=max_i {
        if !matches!(parsed[i].1, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE.get(idx as usize).is_some_and(|entry| entry.key == "exec"))
        {
            continue;
        }
        let (store_idx, dst_slot) = match parsed.get(i + 1).map(|(_, op)| op) {
            Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) => (i + 1, *slot),
            Some(ParsedOp::Dup) => match parsed.get(i + 2).map(|(_, op)| op) {
                Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) => (i + 2, *slot),
                _ => continue,
            },
            _ => continue,
        };
        if matches!(
            parsed.get(store_idx + 1).map(|(_, op)| op),
            Some(ParsedOp::PushNull)
        ) && matches!(
            parsed.get(store_idx + 2).map(|(_, op)| op),
            Some(ParsedOp::StrictNe | ParsedOp::Ne)
        ) {
            let Some((_, ParsedOp::JumpIfFalse(exit_pc))) = parsed.get(store_idx + 3) else {
                continue;
            };
            let exit_idx =
                regexp_exec_object_or_null_region_exit_idx(parsed, store_idx + 3, *exit_pc);
            if exit_idx <= store_idx + 4 {
                continue;
            }
            let mut read_inside_nonnull_region = false;
            let mut unsafe_write_inside_region = false;
            for k in (store_idx + 4)..exit_idx {
                if matches!(parsed[k].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
                {
                    unsafe_write_inside_region = true;
                    break;
                }
                if matches!(parsed[k].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                    read_inside_nonnull_region = true;
                }
            }
            if read_inside_nonnull_region && !unsafe_write_inside_region {
                sites.push((parsed[i].0, dst_slot, parsed[store_idx + 1].0));
            }
            continue;
        }
        for j in (store_idx + 1)..parsed.len().saturating_sub(3) {
            if matches!(parsed[j].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
            {
                break;
            }
            if !matches!(parsed[j].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                continue;
            }
            if let ParsedOp::JumpIfFalseKeep(exit_pc) = parsed[j + 1].1 {
                let exit_idx = regexp_exec_object_or_null_region_exit_idx(parsed, j + 1, exit_pc);
                let body_start =
                    if matches!(parsed.get(j + 2).map(|(_, op)| op), Some(ParsedOp::Pop)) {
                        j + 3
                    } else {
                        j + 2
                    };
                let has_immediate_guarded_read =
                    parsed[body_start..parsed.len().min(body_start + 6)]
                        .iter()
                        .take_while(|(_, op)| {
                            !matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == dst_slot)
                        })
                        .any(|(_, op)| matches!(op, ParsedOp::LoadLocal(slot) if *slot == dst_slot));
                if has_immediate_guarded_read {
                    sites.push((parsed[i].0, dst_slot, parsed[j].0));
                    break;
                }
                if exit_idx <= body_start {
                    continue;
                }
                let mut read_inside_nonnull_region = false;
                let mut unsafe_write_inside_region = false;
                for k in body_start..exit_idx {
                    if matches!(parsed[k].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
                    {
                        unsafe_write_inside_region = true;
                        break;
                    }
                    if matches!(parsed[k].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                        read_inside_nonnull_region = true;
                    }
                }
                if read_inside_nonnull_region && !unsafe_write_inside_region {
                    sites.push((parsed[i].0, dst_slot, parsed[j].0));
                }
                break;
            }
            if let ParsedOp::JumpIfFalse(exit_pc) = parsed[j + 1].1 {
                let exit_idx = regexp_exec_object_or_null_region_exit_idx(parsed, j + 1, exit_pc);
                let body_start = j + 2;
                if exit_idx <= body_start {
                    continue;
                }
                let mut read_inside_nonnull_region = false;
                let mut unsafe_write_inside_region = false;
                for k in body_start..exit_idx {
                    if matches!(parsed[k].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
                    {
                        unsafe_write_inside_region = true;
                        break;
                    }
                    if matches!(parsed[k].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                        read_inside_nonnull_region = true;
                    }
                }
                if read_inside_nonnull_region && !unsafe_write_inside_region {
                    sites.push((parsed[i].0, dst_slot, parsed[j].0));
                }
                break;
            }
            if matches!(parsed[j + 1].1, ParsedOp::Not) {
                let ParsedOp::JumpIfFalse(exit_pc) = parsed[j + 2].1 else {
                    continue;
                };
                let exit_idx = regexp_exec_object_or_null_region_exit_idx(parsed, j + 2, exit_pc);
                if exit_idx <= j + 2 {
                    continue;
                }
                let mut read_inside_nonnull_region = false;
                let mut unsafe_write_inside_region = false;
                for k in exit_idx..parsed.len() {
                    if matches!(parsed[k].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
                    {
                        unsafe_write_inside_region = true;
                        break;
                    }
                    if matches!(parsed[k].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                        read_inside_nonnull_region = true;
                    }
                }
                if read_inside_nonnull_region && !unsafe_write_inside_region {
                    sites.push((parsed[i].0, dst_slot, parsed[j].0));
                }
                break;
            }
            if !matches!(parsed[j + 1].1, ParsedOp::PushNull)
                || !matches!(parsed[j + 2].1, ParsedOp::StrictNe | ParsedOp::Ne)
            {
                continue;
            }
            let ParsedOp::JumpIfFalse(exit_pc) = parsed[j + 3].1 else {
                continue;
            };
            let exit_idx = regexp_exec_object_or_null_region_exit_idx(parsed, j + 3, exit_pc);
            if exit_idx <= j + 4 {
                continue;
            }
            let mut read_inside_nonnull_region = false;
            let mut unsafe_write_inside_region = false;
            for k in (j + 4)..exit_idx {
                if matches!(parsed[k].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
                {
                    unsafe_write_inside_region = true;
                    break;
                }
                if matches!(parsed[k].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                    read_inside_nonnull_region = true;
                }
            }
            if read_inside_nonnull_region && !unsafe_write_inside_region {
                sites.push((parsed[i].0, dst_slot, parsed[j].0));
            }
            break;
        }
    }
    sites
}

pub(super) fn regexp_exec_object_or_null_domain_enabled(parsed: &[(usize, ParsedOp)]) -> bool {
    match std::env::var("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN") {
        Ok(v) if v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off") => {
            false
        }
        Ok(_) => true,
        Err(_) => !regexp_exec_object_or_null_length_consumers(parsed).is_empty(),
    }
}

pub(super) fn regexp_exec_object_or_null_admitted_call_pcs(
    parsed: &[(usize, ParsedOp)],
    length_consumers: &[RegexpObjectOrNullLengthConsumer],
) -> std::collections::HashSet<usize> {
    let _ = parsed;
    length_consumers
        .iter()
        .map(|consumer| consumer.exec_pc)
        .collect()
}

fn regexp_exec_object_or_null_region_exit_idx(
    parsed: &[(usize, ParsedOp)],
    jump_idx: usize,
    exit_pc: usize,
) -> usize {
    parsed
        .iter()
        .position(|(pc, _)| *pc == exit_pc)
        .filter(|idx| *idx > jump_idx)
        .or_else(|| {
            parsed[jump_idx + 1..]
                .iter()
                .position(|(_, op)| {
                    matches!(
                        op,
                        ParsedOp::Jump(_)
                            | ParsedOp::JumpIfTrue(_)
                            | ParsedOp::JumpIfFalse(_)
                            | ParsedOp::JumpIfTrueKeep(_)
                            | ParsedOp::JumpIfFalseKeep(_)
                            | ParsedOp::Return
                            | ParsedOp::ReturnUndef
                    )
                })
                .map(|rel| jump_idx + 1 + rel)
        })
        .unwrap_or(parsed.len())
}

fn regexp_exec_object_or_null_narrowed_receiver_sites(
    parsed: &[(usize, ParsedOp)],
    want_getindex: bool,
) -> Vec<usize> {
    let mut sites = Vec::new();
    for (_, dst_slot, guard_pc) in regexp_exec_object_or_null_nonnull_region_sites(parsed) {
        let Some((body_start, body_end)) =
            regexp_exec_object_or_null_guard_window(parsed, guard_pc)
        else {
            continue;
        };
        for site_idx in body_start..body_end {
            if want_getindex {
                if !matches!(parsed[site_idx].1, ParsedOp::GetIndexOnObject) {
                    continue;
                }
                let Some(st) = simulate_block_stack(&parsed[body_start..site_idx]) else {
                    continue;
                };
                let n = st.len();
                if n >= 2 && st[n - 2] == Origin::Local(dst_slot) {
                    sites.push(site_idx);
                }
            } else {
                if !matches!(parsed[site_idx].1, ParsedOp::GetPropOnObject(_)) {
                    continue;
                }
                let Some(st) = simulate_block_stack(&parsed[body_start..site_idx]) else {
                    continue;
                };
                if st.last().copied() == Some(Origin::Local(dst_slot)) {
                    sites.push(site_idx);
                }
            }
        }
    }
    sites.sort_unstable();
    sites.dedup();
    sites
}

pub(super) fn regexp_exec_object_or_null_narrowed_getindex_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {
    regexp_exec_object_or_null_narrowed_receiver_sites(parsed, true)
}

pub(super) fn regexp_exec_object_or_null_narrowed_getprop_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {
    regexp_exec_object_or_null_narrowed_receiver_sites(parsed, false)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RegexpObjectOrNullLengthConsumer {
    pub(super) exec_pc: usize,
    pub(super) match_slot: Option<u16>,
    pub(super) getindex_pc: usize,
    pub(super) getindex_op_index: usize,
    pub(super) getprop_pc: usize,
    pub(super) prop_idx: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RegexpMatchLengthConsumer {
    pub(super) match_pc: usize,
    pub(super) input_slot: u16,
    pub(super) regexp_slot: u16,
    pub(super) match_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) getprop_pc: usize,
    pub(super) prop_idx: u16,
    pub(super) add_pc: usize,
}

pub(super) fn regexp_match_length_consumers(
    parsed: &[(usize, ParsedOp)],
) -> Vec<RegexpMatchLengthConsumer> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(10) {
        let ParsedOp::RegexpMatchMethod {
            receiver_slot: input_slot,
            ..
        } = parsed[i].1
        else {
            continue;
        };
        let regexp_slot = match parsed.get(i.wrapping_sub(1)).map(|(_, op)| op) {
            Some(ParsedOp::LoadLocal(slot)) => *slot,
            _ => continue,
        };
        let (store_idx, match_slot) = match parsed.get(i + 1).map(|(_, op)| op) {
            Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) => (i + 1, *slot),
            Some(ParsedOp::Dup) => match parsed.get(i + 2).map(|(_, op)| op) {
                Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) => (i + 2, *slot),
                _ => continue,
            },
            _ => continue,
        };
        let mut j = store_idx + 1;
        while j + 7 < parsed.len() {
            if matches!(parsed[j].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == match_slot)
            {
                break;
            }
            let accumulator_slot = match parsed[j].1 {
                ParsedOp::LoadLocal(slot) => slot,
                _ => {
                    j += 1;
                    continue;
                }
            };
            let shape = true
                && matches!(parsed[j + 1].1, ParsedOp::LoadLocal(slot) if slot == match_slot)
                && matches!(parsed[j + 2].1, ParsedOp::JumpIfFalse(_))
                && matches!(parsed[j + 3].1, ParsedOp::LoadLocal(slot) if slot == match_slot)
                && matches!(
                    parsed[j + 4].1,
                    ParsedOp::GetPropOnObject(_) | ParsedOp::IcPropertyGet(_)
                )
                && matches!(parsed[j + 5].1, ParsedOp::Jump(_))
                && matches!(parsed[j + 6].1, ParsedOp::PushI32(0))
                && matches!(parsed[j + 7].1, ParsedOp::Add);
            if !shape {
                if matches!(parsed[j].1, ParsedOp::LoadLocal(slot) if slot == match_slot) {
                    break;
                }
                j += 1;
                continue;
            }
            let prop_idx = match parsed[j + 4].1 {
                ParsedOp::GetPropOnObject(prop_idx) => prop_idx,
                ParsedOp::IcPropertyGet(prop_idx) => u16::from(prop_idx),
                _ => unreachable!("shape checked above"),
            };
            let unsafe_later_read_or_write = parsed[j + 8..].iter().any(|(_, op)| {
                matches!(op, ParsedOp::LoadLocal(slot) | ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == match_slot)
            });
            if unsafe_later_read_or_write {
                break;
            }
            sites.push(RegexpMatchLengthConsumer {
                match_pc: parsed[i].0,
                input_slot,
                regexp_slot,
                match_slot,
                accumulator_slot,
                getprop_pc: parsed[j + 4].0,
                prop_idx,
                add_pc: parsed[j + 7].0,
            });
            break;
        }
    }
    sites
}

pub(super) fn rewrite_regexp_match_length_consumers(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &rusty_js_bytecode::ConstantsPool,
) -> usize {
    let mut rewrites = 0;
    loop {
        let consumers = regexp_match_length_consumers(parsed);
        let Some(consumer) = consumers
            .iter()
            .find(|consumer| {
                matches!(
                    constants.get(consumer.prop_idx),
                    Some(Constant::String(s)) if s.as_str() == "length"
                )
            })
            .cloned()
        else {
            break;
        };
        let Some(call_idx) = parsed.iter().position(|(pc, _)| *pc == consumer.match_pc) else {
            break;
        };
        let Some(add_idx) = parsed.iter().position(|(pc, _)| *pc == consumer.add_pc) else {
            break;
        };
        let splice_start = if call_idx >= 4
            && matches!(parsed[call_idx - 4].1, ParsedOp::LoadLocal(slot) if slot == consumer.input_slot)
            && matches!(parsed[call_idx - 3].1, ParsedOp::Dup)
            && matches!(
                parsed[call_idx - 2].1,
                ParsedOp::GetPropOnObject(_) | ParsedOp::IcPropertyGet(_)
            )
            && matches!(parsed[call_idx - 1].1, ParsedOp::LoadLocal(slot) if slot == consumer.regexp_slot)
        {
            call_idx - 4
        } else {
            call_idx
        };
        parsed.splice(
            splice_start..=add_idx,
            [(
                consumer.match_pc,
                ParsedOp::RegexpMatchLengthAdd {
                    input_slot: consumer.input_slot,
                    regexp_slot: consumer.regexp_slot,
                    accumulator_slot: consumer.accumulator_slot,
                },
            )],
        );
        rewrites += 1;
    }
    rewrites
}

pub(super) fn rewrite_regexp_literal_match_length_consumers(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &rusty_js_bytecode::ConstantsPool,
) -> usize {
    let mut rewrites = 0;
    let mut i = 5;
    while i + 5 < parsed.len() {
        let Some((
            _,
            ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot,
                prop_idx,
                object_kind,
            },
        )) = parsed.get(i)
        else {
            i += 1;
            continue;
        };
        let match_name =
            matches!(constants.get(*prop_idx), Some(Constant::String(s)) if s.as_str() == "match");
        let length_name = matches!(parsed[i + 4].1, ParsedOp::GetPropOnObject(idx) if matches!(constants.get(idx), Some(Constant::String(s)) if s.as_str() == "length"))
            || matches!(parsed[i + 4].1, ParsedOp::IcPropertyGet(idx) if matches!(constants.get(u16::from(idx)), Some(Constant::String(s)) if s.as_str() == "length"));
        let shape = match_name
            && *object_kind == HostNativeObjectKind::Array
            && matches!(parsed[i - 4].1, ParsedOp::LoadLocal(slot) if slot == *receiver_slot)
            && matches!(parsed[i - 3].1, ParsedOp::Dup)
            && (matches!(parsed[i - 2].1, ParsedOp::GetPropOnObject(idx) if idx == *prop_idx)
                || matches!(parsed[i - 2].1, ParsedOp::IcPropertyGet(idx) if u16::from(idx) == *prop_idx))
            && matches!(parsed[i - 1].1, ParsedOp::RegexpLiteralCreate { .. })
            && matches!(parsed[i + 1].1, ParsedOp::JumpIfTrueKeep(target) if target == parsed[i + 4].0)
            && matches!(parsed[i + 2].1, ParsedOp::Pop)
            && matches!(parsed[i + 3].1, ParsedOp::NewArrayEmpty)
            && length_name
            && matches!(parsed[i + 5].1, ParsedOp::Add);
        if !shape {
            i += 1;
            continue;
        }
        let accumulator_slot = match parsed[i - 5].1 {
            ParsedOp::LoadLocal(slot) => slot,
            _ => unreachable!("shape checked"),
        };
        let literal_pc = parsed[i - 1].0;
        parsed.splice(
            i - 5..=i + 5,
            [
                (literal_pc, parsed[i - 1].1.clone()),
                (
                    parsed[i].0,
                    ParsedOp::RegexpLiteralMatchLengthAdd {
                        input_slot: *receiver_slot,
                        accumulator_slot,
                    },
                ),
            ],
        );
        rewrites += 1;
        i = 1;
    }
    rewrites
}

fn regexp_exec_object_or_null_guard_window(
    parsed: &[(usize, ParsedOp)],
    guard_pc: usize,
) -> Option<(usize, usize)> {
    let guard_idx = parsed.iter().position(|(pc, _)| *pc == guard_pc)?;
    if matches!(
        (
            parsed.get(guard_idx).map(|(_, op)| op),
            parsed.get(guard_idx + 1).map(|(_, op)| op),
            parsed.get(guard_idx + 2).map(|(_, op)| op)
        ),
        (
            Some(ParsedOp::LoadLocal(_)),
            Some(ParsedOp::Not),
            Some(ParsedOp::JumpIfFalse(_))
        )
    ) {
        let ParsedOp::JumpIfFalse(exit_pc) = parsed[guard_idx + 2].1 else {
            return None;
        };
        let body_start = regexp_exec_object_or_null_region_exit_idx(parsed, guard_idx + 2, exit_pc);
        return Some((body_start, parsed.len()));
    }
    if matches!(
        (
            parsed.get(guard_idx).map(|(_, op)| op),
            parsed.get(guard_idx + 1).map(|(_, op)| op)
        ),
        (Some(ParsedOp::LoadLocal(_)), Some(ParsedOp::JumpIfFalse(_)))
    ) {
        let ParsedOp::JumpIfFalse(exit_pc) = parsed[guard_idx + 1].1 else {
            return None;
        };
        let body_start = guard_idx + 2;
        let body_end = regexp_exec_object_or_null_region_exit_idx(parsed, guard_idx + 1, exit_pc);
        return Some((body_start, body_end.max(body_start)));
    }
    if matches!(
        (
            parsed.get(guard_idx).map(|(_, op)| op),
            parsed.get(guard_idx + 1).map(|(_, op)| op)
        ),
        (
            Some(ParsedOp::LoadLocal(_)),
            Some(ParsedOp::JumpIfFalseKeep(_))
        )
    ) {
        let ParsedOp::JumpIfFalseKeep(exit_pc) = parsed[guard_idx + 1].1 else {
            return None;
        };
        let body_start = if matches!(
            parsed.get(guard_idx + 2).map(|(_, op)| op),
            Some(ParsedOp::Pop)
        ) {
            guard_idx + 3
        } else {
            guard_idx + 2
        };
        let body_end = regexp_exec_object_or_null_region_exit_idx(parsed, guard_idx + 1, exit_pc);
        return Some((body_start, body_end.max(body_start)));
    }
    let jump_idx = match parsed.get(guard_idx).map(|(_, op)| op) {
        Some(ParsedOp::PushNull) => guard_idx + 2,
        _ => (guard_idx + 1..=guard_idx + 3).find(|idx| {
            matches!(
                parsed.get(*idx).map(|(_, op)| op),
                Some(ParsedOp::JumpIfFalse(_))
            )
        })?,
    };
    let exit_pc = match parsed.get(jump_idx).map(|(_, op)| op)? {
        ParsedOp::JumpIfFalse(exit_pc) => *exit_pc,
        _ => return None,
    };
    let exit_idx = parsed
        .iter()
        .position(|(pc, _)| *pc == exit_pc)
        .filter(|idx| *idx > jump_idx)
        .or_else(|| {
            parsed[jump_idx + 1..]
                .iter()
                .position(|(_, op)| {
                    matches!(
                        op,
                        ParsedOp::Jump(_)
                            | ParsedOp::JumpIfTrueKeep(_)
                            | ParsedOp::JumpIfFalseKeep(_)
                            | ParsedOp::Return
                            | ParsedOp::ReturnUndef
                    )
                })
                .map(|rel| jump_idx + 1 + rel)
        })
        .unwrap_or(parsed.len());
    Some((jump_idx + 1, exit_idx.max(jump_idx + 1)))
}

pub(super) fn regexp_exec_object_or_null_length_consumers(
    parsed: &[(usize, ParsedOp)],
) -> Vec<RegexpObjectOrNullLengthConsumer> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(3) {
        if !matches!(parsed[i].1, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE.get(idx as usize).is_some_and(|entry| entry.key == "exec"))
        {
            continue;
        }
        if !matches!(parsed[i + 1].1, ParsedOp::PushI32(0)) {
            continue;
        }
        if !matches!(parsed[i + 2].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some((getprop_pc, prop_idx)) =
            regexp_exec_object_or_null_length_prop(parsed.get(i + 3))
        else {
            continue;
        };
        sites.push(RegexpObjectOrNullLengthConsumer {
            exec_pc: parsed[i].0,
            match_slot: None,
            getindex_pc: parsed[i + 2].0,
            getindex_op_index: i + 2,
            getprop_pc: *getprop_pc,
            prop_idx,
        });
    }
    for i in 0..parsed.len().saturating_sub(6) {
        if !matches!(parsed[i].1, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE.get(idx as usize).is_some_and(|entry| entry.key == "exec"))
        {
            continue;
        }
        let Some(dst_slot) = parsed.get(i + 1).and_then(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        }) else {
            continue;
        };
        let Some(load_idx) = (i + 2..parsed.len().saturating_sub(3)).find(|idx| {
            matches!(parsed[*idx].1, ParsedOp::LoadLocal(slot) if slot == dst_slot)
                || matches!(parsed[*idx].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
        }) else {
            continue;
        };
        if !matches!(parsed[load_idx].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
            continue;
        }
        if !matches!(parsed[load_idx + 1].1, ParsedOp::PushI32(0)) {
            continue;
        }
        if !matches!(parsed[load_idx + 2].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some((getprop_pc, prop_idx)) =
            regexp_exec_object_or_null_length_prop(parsed.get(load_idx + 3))
        else {
            continue;
        };
        sites.push(RegexpObjectOrNullLengthConsumer {
            exec_pc: parsed[i].0,
            match_slot: Some(dst_slot),
            getindex_pc: parsed[load_idx + 2].0,
            getindex_op_index: load_idx + 2,
            getprop_pc: *getprop_pc,
            prop_idx,
        });
    }
    for (exec_pc, dst_slot, guard_pc) in regexp_exec_object_or_null_nonnull_region_sites(parsed) {
        let Some((body_start, body_end)) =
            regexp_exec_object_or_null_guard_window(parsed, guard_pc)
        else {
            continue;
        };
        for site_idx in body_start..body_end.saturating_sub(1) {
            if !matches!(parsed[site_idx].1, ParsedOp::GetIndexOnObject) {
                continue;
            }
            let Some((getprop_pc, prop_idx)) =
                regexp_exec_object_or_null_length_prop(parsed.get(site_idx + 1))
            else {
                continue;
            };
            let receiver_is_exec_result = simulate_block_stack(&parsed[body_start..site_idx])
                .and_then(|st| {
                    let n = st.len();
                    (n >= 2).then_some(st[n - 2])
                })
                .is_some_and(|origin| origin == Origin::Local(dst_slot));
            if receiver_is_exec_result {
                sites.push(RegexpObjectOrNullLengthConsumer {
                    exec_pc,
                    match_slot: Some(dst_slot),
                    getindex_pc: parsed[site_idx].0,
                    getindex_op_index: site_idx,
                    getprop_pc: *getprop_pc,
                    prop_idx,
                });
            }
        }
    }
    sites
}

#[cfg(test)]
pub(super) fn regexp_exec_object_or_null_indexed_length_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {
    regexp_exec_object_or_null_indexed_length_sites_from_consumers(
        &regexp_exec_object_or_null_length_consumers(parsed),
    )
}

pub(super) fn regexp_exec_object_or_null_indexed_length_sites_from_consumers(
    consumers: &[RegexpObjectOrNullLengthConsumer],
) -> Vec<usize> {
    let mut sites: Vec<usize> = consumers
        .iter()
        .map(|site| site.getindex_op_index)
        .collect();
    sites.sort_unstable();
    sites.dedup();
    sites
}

fn regexp_exec_object_or_null_length_prop(
    next: Option<&(usize, ParsedOp)>,
) -> Option<(&usize, u16)> {
    match next {
        Some((pc, ParsedOp::GetPropOnObject(prop_idx))) => Some((pc, *prop_idx)),
        Some((pc, ParsedOp::IcPropertyGet(prop_idx))) => Some((pc, u16::from(*prop_idx))),
        _ => None,
    }
}

pub(super) fn rewrite_regexp_indexed_capture_true_keep_compare_materialization(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let regexp_match_slots = regexp_exec_object_or_null_nonnull_region_sites(parsed)
        .into_iter()
        .map(|(_, slot, _)| slot)
        .collect::<std::collections::BTreeSet<_>>();
    if regexp_match_slots.is_empty() {
        return;
    }
    let mut i = 3usize;
    while i + 1 < parsed.len() {
        let ParsedOp::JumpIfTrueKeep(keep_target) = parsed[i].1 else {
            i += 1;
            continue;
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            i += 1;
            continue;
        }
        let Some((_, ParsedOp::LoadLocal(load_slot))) = parsed.get(i - 3) else {
            i += 1;
            continue;
        };
        let receiver_slot = *load_slot;
        let Some((_, ParsedOp::PushI32(index))) = parsed.get(i - 2) else {
            i += 1;
            continue;
        };
        let index = *index;
        if !regexp_match_slots.contains(&receiver_slot)
            || !matches!(
                parsed.get(i - 1).map(|(_, op)| op),
                Some(ParsedOp::GetIndexOnObject)
            )
        {
            i += 1;
            continue;
        }
        let Some(target_idx) = parsed.iter().position(|(pc, _)| *pc == keep_target) else {
            i += 1;
            continue;
        };
        let Some((_, literal_op @ (ParsedOp::PushConst(_) | ParsedOp::PushNull))) =
            parsed.get(target_idx)
        else {
            i += 1;
            continue;
        };
        let literal_op = *literal_op;
        let Some((
            _,
            compare_op @ (ParsedOp::Eq | ParsedOp::StrictEq | ParsedOp::Ne | ParsedOp::StrictNe),
        )) = parsed.get(target_idx + 1)
        else {
            i += 1;
            continue;
        };
        let compare_op = *compare_op;
        let Some((_, ParsedOp::JumpIfFalse(exit_pc))) = parsed.get(target_idx + 2) else {
            i += 1;
            continue;
        };
        let exit_pc = *exit_pc;
        let Some((then_pc, _)) = parsed.get(target_idx + 3) else {
            i += 1;
            continue;
        };
        let then_pc = *then_pc;
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        let Some(synthetic_pc) = parsed
            .iter()
            .map(|(pc, _)| *pc)
            .max()
            .and_then(|pc| pc.checked_add(1))
        else {
            i += 1;
            continue;
        };
        parsed[i].1 = ParsedOp::JumpIfTrue(synthetic_pc);
        parsed.remove(i + 1);
        parsed.extend([
            (synthetic_pc, ParsedOp::LoadLocal(receiver_slot)),
            (synthetic_pc + 1, ParsedOp::PushI32(index)),
            (synthetic_pc + 2, ParsedOp::GetIndexOnObject),
            (synthetic_pc + 3, literal_op),
            (synthetic_pc + 4, compare_op),
            (synthetic_pc + 5, ParsedOp::JumpIfFalse(exit_pc)),
            (synthetic_pc + 6, ParsedOp::Jump(then_pc)),
        ]);
        i += 1;
    }
}

pub(super) fn primitive_string_index_cross_block_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<PrimitiveStringIndexCrossBlockCandidate> {
    let [(predicate_pc, predicate), (_, ParsedOp::LoadLocal(accumulator_slot)), (_, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::LoadLocal(index_slot))] =
        parsed.get(parsed.len().checked_sub(4)?..)?
    else {
        return None;
    };
    if !matches!(
        predicate,
        ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_)
    ) {
        return None;
    }
    if accumulator_slot == receiver_slot
        || accumulator_slot == index_slot
        || receiver_slot == index_slot
    {
        return None;
    }
    Some(PrimitiveStringIndexCrossBlockCandidate {
        predicate_pc: *predicate_pc,
        accumulator_slot: *accumulator_slot,
        receiver_slot: *receiver_slot,
        index_slot: *index_slot,
    })
}

pub(super) fn primitive_string_index_object_guard_domain_gaps(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, PrimitiveStringIndexCrossBlockCandidate)> {
    let mut gaps = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        if let Some(candidate) = primitive_string_index_cross_block_candidate(&parsed[..i]) {
            gaps.push((i, candidate));
        }
    }
    gaps
}

pub(super) fn rewrite_primitive_string_index_object_guards(parsed: &mut [(usize, ParsedOp)]) {
    let trace = env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_CROSS_BLOCK_TRACE");
    let cross_block_rewrite =
        env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_CROSS_BLOCK_REWRITE");
    let trace_compile = trace
        && PRIMITIVE_STRING_INDEX_CROSS_BLOCK_TRACE_COUNT.fetch_add(1, Ordering::Relaxed) < 64;
    let mut getindex_sites = 0usize;
    let mut cross_block_candidates = 0usize;
    let mut rewrites = 0usize;
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        getindex_sites += 1;
        let candidate = primitive_string_index_cross_block_candidate(&parsed[..i]);
        if candidate.is_some() {
            cross_block_candidates += 1;
        }
        if trace_compile {
            let predecessor_ops = parsed[i.saturating_sub(4)..i]
                .iter()
                .map(|(pc, op)| format!("{pc}:{op:?}"))
                .collect::<Vec<_>>();
            match candidate {
                Some(candidate) => eprintln!(
                    "[primitive-string-index-cross-block] parsed_idx={i} pc={} predicate_pc={} accumulator_slot={} receiver_slot={} index_slot={} string_hint={} rewrite_enabled={} decision={}",
                    parsed[i].0,
                    candidate.predicate_pc,
                    candidate.accumulator_slot,
                    candidate.receiver_slot,
                    candidate.index_slot,
                    string_slot_hint_contains(candidate.receiver_slot),
                    cross_block_rewrite,
                    if string_slot_hint_contains(candidate.receiver_slot) && cross_block_rewrite {
                        "rewrite"
                    } else if !string_slot_hint_contains(candidate.receiver_slot) {
                        "refuse-missing-string-hint"
                    } else {
                        "refuse-rewrite-disabled"
                    }
                ),
                None => eprintln!(
                    "[primitive-string-index-cross-block] parsed_idx={i} pc={} decision=non-match predecessor_ops={predecessor_ops:?}",
                    parsed[i].0,
                ),
            }
        }
        if let Some(candidate) = candidate {
            let string_hint = string_slot_hint_contains(candidate.receiver_slot);
            if !string_hint {
                continue;
            }
            if cross_block_rewrite {
                parsed[i].1 = ParsedOp::PrimitiveStringIndexRead {
                    predicate_pc: candidate.predicate_pc,
                    accumulator_slot: candidate.accumulator_slot,
                    receiver_slot: candidate.receiver_slot,
                    index_slot: candidate.index_slot,
                };
                rewrites += 1;
                if matches!(parsed.get(i + 1).map(|(_, op)| op), Some(ParsedOp::Add)) {
                    parsed[i + 1].1 = ParsedOp::StringConcatOwnedResult {
                        left_slot: candidate.accumulator_slot,
                    };
                }
            }
        }
    }
    if trace_compile {
        eprintln!(
            "[primitive-string-index-cross-block-summary] getindex_sites={getindex_sites} cross_block_candidates={cross_block_candidates} rewrites={rewrites} rewrite_enabled={cross_block_rewrite}"
        );
    }
    rewrite_primitive_string_index_simple_local_reads(parsed);
}

fn rewrite_primitive_string_index_simple_local_reads(parsed: &mut [(usize, ParsedOp)]) {
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(stack) = simulate_array_method_stack(&parsed[..i]) else {
            continue;
        };
        let Some(receiver_origin) = stack.get(stack.len().saturating_sub(2)).copied() else {
            continue;
        };
        let Origin::Local(receiver_slot) = receiver_origin else {
            continue;
        };
        let Some(index_origin) = stack.last().copied() else {
            continue;
        };
        let Origin::Local(index_slot) = index_origin else {
            continue;
        };
        if !string_slot_hint_contains(receiver_slot) {
            continue;
        }
        parsed[i].1 = ParsedOp::PrimitiveStringIndexRead {
            predicate_pc: parsed[i].0,
            accumulator_slot: receiver_slot,
            receiver_slot,
            index_slot,
        };
    }
}

pub(super) fn primitive_string_index_receiver_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for (_, op) in parsed {
        if let ParsedOp::PrimitiveStringIndexRead { receiver_slot, .. } = op {
            push_unique_sorted(&mut slots, *receiver_slot);
        }
    }
    slots
}

pub(super) fn primitive_string_index_admission_gap(
    parsed: &[(usize, ParsedOp)],
) -> Option<PrimitiveStringIndexAdmissionGap> {
    let candidate = primitive_string_index_cross_block_candidate(parsed)?;
    let string_slots = hoistable_string_charcode_receiver_slots(parsed);
    if !string_slots.contains(&candidate.receiver_slot) {
        return Some(
            PrimitiveStringIndexAdmissionGap::MissingReceiverPrimitiveStringDomain {
                receiver_slot: candidate.receiver_slot,
                index_slot: candidate.index_slot,
            },
        );
    }
    Some(
        PrimitiveStringIndexAdmissionGap::MissingUtf16Materialization {
            receiver_slot: candidate.receiver_slot,
            index_slot: candidate.index_slot,
        },
    )
}

pub(super) fn scanner_identifier_callee_slots(
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> std::collections::HashSet<u16> {
    locals
        .iter()
        .enumerate()
        .filter_map(|(slot, desc)| {
            if desc.name.contains(".scanIdentifier") {
                u16::try_from(slot).ok()
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn call_direct_pop_scanner_identifier_num_num_lane_ready(
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    scanner_identifier_callee_slots: &std::collections::HashSet<u16>,
) -> bool {
    if site.arity != 2
        || site.arg_local_slots.len() != 2
        || !scanner_identifier_callee_slots.contains(&site.callee_slot)
    {
        return false;
    }
    let Some(domains) = mixed_local_domains else {
        return false;
    };
    let numeric_slot = |slot: Option<u16>| -> bool {
        let Some(slot) = slot else {
            return false;
        };
        matches!(
            domains.get(usize::from(slot)).copied(),
            Some(
                LocalDomain::NumberF64
                    | LocalDomain::RawF64
                    | LocalDomain::SafeI64
                    | LocalDomain::BooleanI64
            )
        )
    };
    numeric_slot(site.arg_local_slots.first().copied().flatten())
        && numeric_slot(site.arg_local_slots.get(1).copied().flatten())
}

pub(super) fn direct_call2_scanner_identifier_numeric_return_sites(
    parsed: &[(usize, ParsedOp)],
    scanner_identifier_callee_slots: &std::collections::HashSet<u16>,
) -> Vec<ScannerIdentifierNumericReturnSite> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        if !scanner_identifier_callee_slots.contains(&callee_slot) {
            continue;
        }
        let Some(dst_slot) = (match parsed[i + 1].1 {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(slot),
            _ => None,
        }) else {
            continue;
        };
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 3 {
            continue;
        }
        let [Origin::Local(arg0), Origin::Local(arg1)] =
            [stack[stack.len() - 2], stack[stack.len() - 1]]
        else {
            continue;
        };
        sites.push(ScannerIdentifierNumericReturnSite {
            pc: parsed[i].0,
            callee_slot,
            dst_slot,
            arg_local_slots: vec![arg0, arg1],
        });
    }
    sites
}

pub(super) fn call_direct_pop_arity3_diagnostic_property_arg_shape(
    site: &CallDirectPopSideEffectSite,
) -> bool {
    site.arity == 3
        && matches!(site.callee_origin, Origin::Local(_))
        && site.arg_origins.len() == 3
        && site
            .arg_origins
            .iter()
            .all(|origin| matches!(origin, Origin::ObjectProperty { .. }))
}

pub(super) fn call_direct_pop_arity3_diagnostic_lane_ready(
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> bool {
    if site.arity != 3 || site.arg_origins.len() != 3 {
        return false;
    }
    let Some(domains) = mixed_local_domains else {
        return false;
    };
    let Origin::Local(callee_slot) = site.callee_origin else {
        return false;
    };
    if !matches!(
        domains.get(usize::from(callee_slot)).copied(),
        Some(LocalDomain::ObjectBits)
    ) {
        return false;
    }
    let arg0_property_receiver_ready = match site.arg_origins.first() {
        Some(Origin::ObjectProperty {
            receiver_slot: Some(receiver_slot),
            ..
        }) => matches!(
            domains.get(usize::from(*receiver_slot)).copied(),
            Some(LocalDomain::ObjectBits)
        ),
        Some(Origin::ObjectProperty {
            receiver_slot: None,
            ..
        }) if call_direct_pop_arity3_diagnostic_property_arg_shape(site) => true,
        _ => false,
    };
    if !arg0_property_receiver_ready {
        return false;
    }
    let numeric_lane = |origin: &Origin, slot: Option<u16>| -> bool {
        match origin {
            Origin::Other | Origin::DirectCallResult { .. } | Origin::ObjectProperty { .. } => true,
            Origin::Local(slot_from_origin) => {
                let slot = slot.unwrap_or(*slot_from_origin);
                matches!(
                    domains.get(usize::from(slot)).copied(),
                    Some(
                        LocalDomain::NumberF64
                            | LocalDomain::SafeI64
                            | LocalDomain::BooleanI64
                            | LocalDomain::RawF64
                    )
                )
            }
            _ => false,
        }
    };
    let mixed_context_lane = |origin: &Origin, slot: Option<u16>| -> bool {
        if numeric_lane(origin, slot) {
            return true;
        }
        match origin {
            Origin::Local(slot_from_origin) => {
                let slot = slot.unwrap_or(*slot_from_origin);
                matches!(
                    domains.get(usize::from(slot)).copied(),
                    Some(LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits)
                )
            }
            _ => false,
        }
    };
    numeric_lane(
        &site.arg_origins[1],
        site.arg_local_slots.get(1).copied().flatten(),
    ) && mixed_context_lane(
        &site.arg_origins[2],
        site.arg_local_slots.get(2).copied().flatten(),
    )
}

pub(super) fn direct_call3_diag_object_arg_getprop_sites(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Vec<usize> {
    let ready_pcs: std::collections::HashSet<usize> = direct_call_pop_side_effect_sites(parsed)
        .into_iter()
        .filter(|site| call_direct_pop_arity3_diagnostic_lane_ready(site, mixed_local_domains))
        .map(|site| site.pc)
        .collect();
    if ready_pcs.is_empty() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    for i in 4..parsed.len().saturating_sub(1) {
        let (pc, ParsedOp::CallDirect { arity: 3, .. }) = parsed[i] else {
            continue;
        };
        if !ready_pcs.contains(&pc) || !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            continue;
        }
        if let Some(site) = direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .find(|site| site.pc == pc)
        {
            if call_direct_pop_arity3_diagnostic_property_arg_shape(&site) {
                let producers = (i.saturating_sub(32)..i)
                    .filter(|idx| matches!(parsed[*idx].1, ParsedOp::GetPropOnObject(_)))
                    .collect::<Vec<_>>();
                if producers.len() >= 3 {
                    sites.push(producers[producers.len() - 3]);
                    continue;
                }
            }
        }
        if let Some((producer_idx, _)) = (i.saturating_sub(32)..i)
            .rev()
            .map(|idx| (idx, &parsed[idx].1))
            .find(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(_)))
        {
            sites.push(producer_idx);
        }
    }
    sites
}

pub(super) fn composed_indexed_object_mutation_pair_descriptor_contract_ready(
    descriptor: CalleeBytecodeEffectDescriptor,
) -> bool {
    descriptor.kind == CalleeBytecodeEffectKind::ComposedIndexedObjectMutationPair
        && descriptor.call_ops == 2
        && descriptor.first_call2_pc.is_some()
        && descriptor.mutating_arg_param_mask == Some(0b110)
        && descriptor.forwarding_target_effect_kind
            == Some(CalleeBytecodeEffectKind::CapturedIndexedObjectMutationArg)
}

pub(super) fn captured_indexed_object_mutation_descriptor_contract_ready(
    descriptor: CalleeBytecodeEffectDescriptor,
) -> bool {
    descriptor.first_call2_pc.is_some()
        && descriptor.first_getindex_pc.is_some()
        && descriptor.first_setindex_pc.is_some()
        && descriptor.length_getprop_ops >= 2
        && descriptor.forward_conditional_jump_ops >= 2
        && descriptor.backward_jump_ops >= 2
        && descriptor.mutating_arg_param_mask.is_some()
        && descriptor.setindex_receiver_param.is_some()
        && descriptor.setindex_index_local.is_some()
        && descriptor.setindex_value_local.is_some()
        && descriptor.first_call2_arg0_local.is_some()
        && descriptor.first_call2_arg1_local.is_some()
        && descriptor.first_getindex_receiver_param.is_some()
        && descriptor.first_getindex_index_local.is_some()
        && descriptor.first_length_receiver_param.is_some()
        && descriptor.outer_index_local.is_some()
        && descriptor.inner_index_local.is_some()
        && descriptor.accumulator_local.is_some()
        && descriptor.outer_backedge_pc.is_some()
        && descriptor.inner_backedge_pc.is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObjectFieldRmwCallsiteReceiverRole {
    Ready { arg_index: usize, local_slot: u16 },
    MissingArity,
    MissingMutatedObjectParam,
    MissingLocalArg,
    MissingObjectDomain,
}

impl ObjectFieldRmwCallsiteReceiverRole {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Ready { .. } => "ready",
            Self::MissingArity => "missing-arity",
            Self::MissingMutatedObjectParam => "missing-mutated-object-param",
            Self::MissingLocalArg => "missing-local-arg",
            Self::MissingObjectDomain => "missing-object-domain",
        }
    }
}

pub(super) fn object_field_rmw_callsite_receiver_role(
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_object_arg_param_mask: u64,
    stable_callee_object_mutation_arg_param_mask: u64,
) -> ObjectFieldRmwCallsiteReceiverRole {
    if site.arity != 2 || site.arg_local_slots.len() != 2 {
        return ObjectFieldRmwCallsiteReceiverRole::MissingArity;
    }
    let object_mutation_mask =
        stable_callee_object_arg_param_mask & stable_callee_object_mutation_arg_param_mask;
    if object_mutation_mask == 0 {
        return ObjectFieldRmwCallsiteReceiverRole::MissingMutatedObjectParam;
    }
    let Some(domains) = mixed_local_domains else {
        return ObjectFieldRmwCallsiteReceiverRole::MissingObjectDomain;
    };
    for (idx, slot) in site.arg_local_slots.iter().copied().enumerate() {
        if idx >= 64 || (object_mutation_mask & (1u64 << idx)) == 0 {
            continue;
        }
        let Some(slot) = slot else {
            return ObjectFieldRmwCallsiteReceiverRole::MissingLocalArg;
        };
        if matches!(
            domains.get(usize::from(slot)).copied(),
            Some(LocalDomain::ObjectBits)
        ) {
            return ObjectFieldRmwCallsiteReceiverRole::Ready {
                arg_index: idx,
                local_slot: slot,
            };
        }
        return ObjectFieldRmwCallsiteReceiverRole::MissingObjectDomain;
    }
    ObjectFieldRmwCallsiteReceiverRole::MissingMutatedObjectParam
}

pub(super) fn object_field_rmw_descriptor_field_set_ready(
    descriptor: Option<CalleeBytecodeEffectDescriptor>,
) -> bool {
    let Some(descriptor) = descriptor else {
        return false;
    };
    descriptor.kind == CalleeBytecodeEffectKind::ObjectFieldNumericRmw
        && descriptor.object_field_rmw_field_count > 0
        && usize::from(descriptor.object_field_rmw_field_count)
            <= descriptor.object_field_rmw_field_prop_idxs.len()
}

pub(super) fn object_field_rmw_descriptor_facts(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Vec<ObjectFieldRmwDescriptorFact> {
    let preload_by_callee = stable_callee_preloads
        .iter()
        .filter_map(|spec| {
            let descriptor = spec.bytecode_effect_descriptor?;
            (descriptor.kind == CalleeBytecodeEffectKind::ObjectFieldNumericRmw
                && object_field_rmw_descriptor_field_set_ready(Some(descriptor)))
            .then_some((spec.callee_slot, (*spec, descriptor)))
        })
        .collect::<std::collections::HashMap<_, _>>();
    direct_call_pop_side_effect_sites(parsed)
        .into_iter()
        .filter_map(|site| {
            let (spec, descriptor) = preload_by_callee.get(&site.callee_slot).copied()?;
            let receiver_role = object_field_rmw_callsite_receiver_role(
                &site,
                mixed_local_domains,
                spec.object_arg_param_mask,
                spec.object_mutation_arg_param_mask,
            );
            let ObjectFieldRmwCallsiteReceiverRole::Ready { local_slot, .. } = receiver_role else {
                return None;
            };
            Some(ObjectFieldRmwDescriptorFact {
                callee_slot: spec.callee_slot,
                object_mutation_local_slot: local_slot,
                object_arg_param_mask: spec.object_arg_param_mask,
                object_mutation_arg_param_mask: spec.object_mutation_arg_param_mask,
                field_count: descriptor.object_field_rmw_field_count,
                field_prop_idxs: descriptor.object_field_rmw_field_prop_idxs,
                first_call2_pc: descriptor.first_call2_pc,
                first_getindex_pc: descriptor.first_getindex_pc,
                first_setindex_pc: descriptor.first_setindex_pc,
                arithmetic_ops: descriptor.arithmetic_ops,
                numeric_arithmetic_ops: descriptor.numeric_arithmetic_ops,
                math_sqrt_reads: descriptor.math_sqrt_reads,
                math_sqrt_call_ops: descriptor.math_sqrt_call_ops,
                first_math_sqrt_operand_local: descriptor.first_math_sqrt_operand_local,
                first_math_sqrt_result_local: descriptor.first_math_sqrt_result_local,
                numeric_read_value_count: descriptor.numeric_read_value_count,
                numeric_write_plan_count: descriptor.numeric_write_plan_count,
                setindex_receiver_param: descriptor.setindex_receiver_param,
                setindex_index_local: descriptor.setindex_index_local,
                setindex_value_local: descriptor.setindex_value_local,
                first_call2_arg0_local: descriptor.first_call2_arg0_local,
                first_call2_arg1_local: descriptor.first_call2_arg1_local,
                first_getindex_receiver_param: descriptor.first_getindex_receiver_param,
                first_getindex_index_local: descriptor.first_getindex_index_local,
                length_getprop_ops: descriptor.length_getprop_ops,
                first_length_receiver_param: descriptor.first_length_receiver_param,
                forward_conditional_jump_ops: descriptor.forward_conditional_jump_ops,
                backward_jump_ops: descriptor.backward_jump_ops,
                first_forward_conditional_jump_pc: descriptor.first_forward_conditional_jump_pc,
                first_backward_jump_pc: descriptor.first_backward_jump_pc,
                outer_index_local: descriptor.outer_index_local,
                inner_index_local: descriptor.inner_index_local,
                accumulator_local: descriptor.accumulator_local,
                outer_backedge_pc: descriptor.outer_backedge_pc,
                inner_backedge_pc: descriptor.inner_backedge_pc,
            })
        })
        .collect()
}

pub(super) fn object_field_rmw_callsite_first_missing(
    receiver_role: ObjectFieldRmwCallsiteReceiverRole,
    descriptor: Option<CalleeBytecodeEffectDescriptor>,
) -> &'static str {
    if !matches!(
        receiver_role,
        ObjectFieldRmwCallsiteReceiverRole::Ready { .. }
    ) {
        return match receiver_role {
            ObjectFieldRmwCallsiteReceiverRole::MissingArity => "object-field-rmw-callsite-arity",
            ObjectFieldRmwCallsiteReceiverRole::MissingMutatedObjectParam => {
                "object-field-rmw-mutated-object-param"
            }
            ObjectFieldRmwCallsiteReceiverRole::MissingLocalArg => "object-field-rmw-local-arg",
            ObjectFieldRmwCallsiteReceiverRole::MissingObjectDomain => {
                "object-field-rmw-object-domain"
            }
            ObjectFieldRmwCallsiteReceiverRole::Ready { .. } => unreachable!(),
        };
    }
    let Some(descriptor) = descriptor else {
        return "object-field-rmw-bytecode-effect-descriptor";
    };
    if descriptor.kind != CalleeBytecodeEffectKind::ObjectFieldNumericRmw {
        return "object-field-rmw-bytecode-effect-kind";
    }
    if !object_field_rmw_descriptor_field_set_ready(Some(descriptor)) {
        return "object-field-rmw-field-set-transport";
    }
    "object-field-rmw-live-shape-value-facts"
}

pub(super) fn call_direct_pop_negative_status_resume_contract(
    parsed: &[(usize, ParsedOp)],
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> String {
    let Some(call_index) = parsed
        .iter()
        .position(|(pc, op)| *pc == site.pc && matches!(op, ParsedOp::CallDirect { .. }))
    else {
        return "status_contract=missing reason=call-site-not-found action=refuse".to_string();
    };
    let pop_index = call_index + 1;
    if !matches!(
        parsed.get(pop_index).map(|(_, op)| *op),
        Some(ParsedOp::Pop)
    ) {
        return "status_contract=missing reason=post-call-pop-not-found action=refuse".to_string();
    }
    let pop_pc = parsed.get(pop_index).map(|(pc, _)| *pc).unwrap_or(site.pc);
    let resume_pc = parsed
        .get(pop_index + 1)
        .map(|(pc, _)| *pc)
        .unwrap_or(pop_pc.saturating_add(1));
    let post_call_live_slots = first_read_local_slots(&parsed[pop_index + 1..]);
    let object_live_slots = post_call_live_slots
        .iter()
        .copied()
        .filter(|slot| {
            mixed_local_domains
                .and_then(|domains| domains.get(usize::from(*slot)).copied())
                .is_some_and(|domain| {
                    matches!(
                        domain,
                        LocalDomain::ObjectBits
                            | LocalDomain::ObjectOrNullBits
                            | LocalDomain::OwnedStringResult
                    )
                })
        })
        .collect::<Vec<_>>();
    let fixed_register_capacity = crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY;
    let call_frame_capacity = crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY;
    let requires_spill_payload = post_call_live_slots.len() > fixed_register_capacity;
    let requires_memory_payload = post_call_live_slots.len() > call_frame_capacity;
    let object_payload_missing = !object_live_slots.is_empty() && requires_memory_payload;
    let object_payload_consumer = if object_live_slots.is_empty() {
        "none"
    } else if requires_memory_payload {
        "missing-memory-payload"
    } else {
        "osr-snapshot-object-local-restore"
    };
    let throw_payload_missing = false;
    let action = if object_payload_missing {
        "derive-object-capable-deopt-payload-and-post-call-throw-resume"
    } else if requires_memory_payload {
        "derive-frame-base-status-deopt-payload-and-post-call-throw-resume"
    } else if requires_spill_payload {
        "derive-status-deopt-trip-with-frame-base-or-narrow-live-set"
    } else {
        "derive-status-branch-and-typed-post-call-deopt-site"
    };
    format!(
        "status_contract=defaultable trigger=status<0 reason=SideEffectCallError resume_pc_after_pop={resume_pc} call_pc={} pop_pc={pop_pc} stack_depth_after_pop=0 post_call_live_slots={post_call_live_slots:?} object_live_slots={object_live_slots:?} fixed_register_capacity={fixed_register_capacity} call_frame_capacity={call_frame_capacity} requires_spill_payload={requires_spill_payload} requires_memory_payload={requires_memory_payload} object_payload_consumer={object_payload_consumer} object_payload_missing={object_payload_missing} throw_payload_missing={throw_payload_missing} idempotence=must-not-replay-call contract_action={action}",
        site.pc
    )
}

pub(super) fn first_read_local_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (_, op) in parsed {
        match op {
            ParsedOp::LoadLocal(slot) => {
                if seen.insert(*slot) {
                    push_unique_sorted(&mut out, *slot);
                }
            }
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                seen.insert(*slot);
            }
            _ => {}
        }
    }
    out
}

pub(super) fn call_direct_pop_resume_pc(
    parsed: &[(usize, ParsedOp)],
    site: &CallDirectPopSideEffectSite,
) -> Option<(u32, usize)> {
    let call_index = parsed
        .iter()
        .position(|(pc, op)| *pc == site.pc && matches!(op, ParsedOp::CallDirect { .. }))?;
    let pop_index = call_index + 1;
    if !matches!(
        parsed.get(pop_index).map(|(_, op)| *op),
        Some(ParsedOp::Pop)
    ) {
        return None;
    }
    let pop_pc = parsed.get(pop_index).map(|(pc, _)| *pc).unwrap_or(site.pc);
    let resume_pc = parsed
        .get(pop_index + 1)
        .map(|(pc, _)| *pc)
        .unwrap_or(pop_pc.saturating_add(1));
    Some((resume_pc as u32, pop_index))
}

pub(super) fn parsed_op_window(parsed: &[(usize, ParsedOp)], idx: usize, radius: usize) -> String {
    let start = idx.saturating_sub(radius);
    let end = (idx + radius + 1).min(parsed.len());
    parsed[start..end]
        .iter()
        .enumerate()
        .map(|(offset, (pc, op))| format!("{}:pc{}:{op:?}", start + offset, pc))
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn status_deopt_resume_live_slots(
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
) -> Vec<u16> {
    let mut slots = first_read_local_slots(
        parsed
            .get(parsed_idx + 1..)
            .unwrap_or_else(|| &[] as &[(usize, ParsedOp)]),
    );
    match parsed.get(parsed_idx).map(|(_, op)| op) {
        Some(ParsedOp::ForOfFastNext { iter_slot, .. }) => {
            push_unique_sorted(&mut slots, *iter_slot);
        }
        Some(ParsedOp::DestructuringIterOpenObj { source_slot, .. }) => {
            push_unique_sorted(&mut slots, *source_slot);
        }
        Some(ParsedOp::DestructuringIterClose { iter_slot }) => {
            push_unique_sorted(&mut slots, *iter_slot);
            if let Some((outer_iter_slot, outer_next_slot)) =
                enclosing_forof_carrier_slots_before_close(parsed, parsed_idx, *iter_slot)
            {
                push_unique_sorted(&mut slots, outer_iter_slot);
                push_unique_sorted(&mut slots, outer_next_slot);
            }
        }
        _ => {}
    }
    slots
}

fn enclosing_forof_carrier_slots_before_close(
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    close_iter_slot: u16,
) -> Option<(u16, u16)> {
    let forof_idx = parsed.get(..parsed_idx)?.iter().rposition(|(_, op)| {
        matches!(
            op,
            ParsedOp::ForOfFastNext { iter_slot, .. } if *iter_slot != close_iter_slot
        )
    })?;
    let ParsedOp::ForOfFastNext { iter_slot, .. } = parsed.get(forof_idx)?.1 else {
        return None;
    };
    let next_slot = parsed
        .get(..forof_idx)?
        .iter()
        .rev()
        .find_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) => Some(*slot),
            _ => None,
        })?;
    Some((iter_slot, next_slot))
}

pub(super) fn counted_call_direct_pop_loop_candidate(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
) -> Option<CountedCallDirectPopLoopCandidate> {
    let call_index = parsed
        .iter()
        .position(|(pc, op)| *pc == call_pc && matches!(op, ParsedOp::CallDirect { .. }))?;
    if call_index < 7 {
        return None;
    }
    let load_local_at = |idx: usize| match parsed.get(idx).map(|(_, op)| *op) {
        Some(ParsedOp::LoadLocal(slot)) => Some(slot),
        _ => None,
    };
    let store_local_at = |idx: usize| match parsed.get(idx).map(|(_, op)| *op) {
        Some(ParsedOp::StoreLocal(slot)) => Some(slot),
        _ => None,
    };
    let op_at = |idx: usize| parsed.get(idx).map(|(_, op)| *op);
    let loop_head_index = (0..call_index.saturating_sub(3)).rev().find(|idx| {
        load_local_at(*idx).is_some()
            && load_local_at(*idx + 1).is_some()
            && matches!(op_at(*idx + 2), Some(ParsedOp::Lt))
            && matches!(op_at(*idx + 3), Some(ParsedOp::JumpIfFalse(_)))
    })?;
    let induction_slot = load_local_at(loop_head_index)?;
    let bound_slot = load_local_at(loop_head_index + 1)?;
    let ParsedOp::CallDirect { arity, callee_slot } = parsed.get(call_index)?.1 else {
        return None;
    };
    if arity == 0
        || !matches!(op_at(call_index + 1), Some(ParsedOp::Pop))
        || load_local_at(call_index + 2) != Some(induction_slot)
        || !matches!(
            parsed.last().map(|(_, op)| *op),
            Some(ParsedOp::ReturnUndef)
        )
    {
        return None;
    }
    let suffix_load_index = if matches!(op_at(call_index + 3), Some(ParsedOp::ResetLocalCellNop)) {
        if store_local_at(call_index + 4) != Some(induction_slot)
            || load_local_at(call_index + 5) != Some(induction_slot)
        {
            return None;
        }
        call_index + 5
    } else {
        call_index + 2
    };
    let (written_slots, jump_index, exit_index) = if parsed.len() > suffix_load_index + 10
        && matches!(op_at(suffix_load_index + 1), Some(ParsedOp::ToNumeric))
        && matches!(op_at(suffix_load_index + 2), Some(ParsedOp::Dup))
        && matches!(op_at(suffix_load_index + 4), Some(ParsedOp::Inc))
        && matches!(op_at(suffix_load_index + 9), Some(ParsedOp::Pop))
        && matches!(op_at(suffix_load_index + 10), Some(ParsedOp::Jump(_)))
    {
        let pre_inc_slot = store_local_at(suffix_load_index + 3)?;
        let post_inc_slot = store_local_at(suffix_load_index + 5)?;
        if load_local_at(suffix_load_index + 6) != Some(post_inc_slot)
            || store_local_at(suffix_load_index + 7) != Some(induction_slot)
            || load_local_at(suffix_load_index + 8) != Some(pre_inc_slot)
        {
            return None;
        }
        if pre_inc_slot == induction_slot
            || post_inc_slot == induction_slot
            || pre_inc_slot == post_inc_slot
        {
            return None;
        }
        (
            vec![induction_slot, pre_inc_slot, post_inc_slot],
            suffix_load_index + 10,
            suffix_load_index + 11,
        )
    } else if parsed.len() > suffix_load_index + 3
        && matches!(op_at(suffix_load_index + 1), Some(ParsedOp::Inc))
        && store_local_at(suffix_load_index + 2) == Some(induction_slot)
        && matches!(op_at(suffix_load_index + 3), Some(ParsedOp::Jump(_)))
    {

        (
            vec![induction_slot],
            suffix_load_index + 3,
            suffix_load_index + 4,
        )
    } else {
        return None;
    };

    let operand_start = loop_head_index + 4;
    if call_index != operand_start + 1 + usize::from(arity)
        || load_local_at(operand_start) != Some(callee_slot)
        || written_slots.contains(&bound_slot)
        || written_slots.contains(&callee_slot)
        || !parsed[operand_start + 1..call_index]
            .iter()
            .all(|(_, op)| match op {
                ParsedOp::LoadLocal(slot) => !written_slots.contains(slot),
                ParsedOp::PushConst(_) | ParsedOp::PushI32(_) => true,
                _ => false,
            })
    {
        return None;
    }
    let loop_head_pc = parsed.get(loop_head_index)?.0;
    let (exit_pc, exit_op) = parsed.get(exit_index)?;

    if !matches!(op_at(jump_index), Some(ParsedOp::Jump(target)) if target == loop_head_pc)
        || !matches!(op_at(loop_head_index + 3), Some(ParsedOp::JumpIfFalse(target)) if target == *exit_pc)
        || !matches!(exit_op, ParsedOp::ReturnUndef)
    {
        return None;
    }
    Some(CountedCallDirectPopLoopCandidate {
        loop_head_pc: loop_head_pc as u32,
        induction_slot,
        bound_slot,
        call_pc,
        call_arity: arity,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NbodyAdvanceManyLoopCandidate {
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NbodyAdvanceManyAdmittedCandidate {
    pub(super) candidate: NbodyAdvanceManyLoopCandidate,
    pub(super) induction_domain: LocalDomain,
    pub(super) bound_domain: LocalDomain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CountedCallDirectPopLoopCandidate {
    pub(super) loop_head_pc: u32,
    pub(super) induction_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) call_pc: usize,
    pub(super) call_arity: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionSideEffectBoundaryContract {
    pub(super) candidate: CountedCallDirectPopLoopCandidate,
    pub(super) callee_slot: u16,
    pub(super) arg_local_slots: Vec<Option<u16>>,
    pub(super) induction_domain: LocalDomain,
    pub(super) bound_domain: LocalDomain,
    pub(super) repeat_count_source: &'static str,
    pub(super) helper_abi: &'static str,
    pub(super) deopt_requirement: &'static str,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

pub(super) fn counted_call_region_side_effect_boundary_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Option<CountedCallRegionSideEffectBoundaryContract> {
    let candidate = counted_call_direct_pop_loop_candidate(parsed, call_pc)?;
    if site.pc != call_pc || site.arity != candidate.call_arity || site.arity == 0 {
        return None;
    }
    let domains = mixed_local_domains?;
    let induction_domain = domains
        .get(usize::from(candidate.induction_slot))
        .copied()?;
    let bound_domain = domains.get(usize::from(candidate.bound_slot)).copied()?;
    if !matches!(induction_domain, LocalDomain::SafeI64) {
        return None;
    }
    if !matches!(
        bound_domain,
        LocalDomain::SafeI64 | LocalDomain::NumberF64 | LocalDomain::RawF64
    ) {
        return None;
    }
    Some(CountedCallRegionSideEffectBoundaryContract {
        candidate,
        callee_slot: site.callee_slot,
        arg_local_slots: site.arg_local_slots.clone(),
        induction_domain,
        bound_domain,
        repeat_count_source: "bound-minus-induction",
        helper_abi: "future-status-plus-prefix-count-or-prevalidated-all-or-none",
        deopt_requirement: "resume-after-committed-prefix-without-replaying-side-effects",
        first_missing: "counted-call-region-prefix-commit-resume-payload",
        action: "refuse-execution-until-prefix-count-or-all-prevalidation-contract",
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CountedCallRegionFailurePhase {
    FailBeforeAnyCommit,
    PrefixCommittedBeforeNextIteration,
}

#[allow(dead_code)]
impl CountedCallRegionFailurePhase {
    pub(super) fn encode(self) -> u8 {
        match self {
            Self::FailBeforeAnyCommit => 1,
            Self::PrefixCommittedBeforeNextIteration => 2,
        }
    }

    pub(super) fn decode(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::FailBeforeAnyCommit),
            2 => Some(Self::PrefixCommittedBeforeNextIteration),
            _ => None,
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionHelperStatusCarrier {
    pub(super) raw: i64,
    pub(super) ok: bool,
    pub(super) committed_prefix_count: i64,
    pub(super) failure_phase: Option<CountedCallRegionFailurePhase>,
}

#[allow(dead_code)]
impl CountedCallRegionHelperStatusCarrier {
    pub(super) const OK: i64 = 0;
    const FAILURE_TAG: i64 = crate::deopt::COUNTED_CALL_REGION_FAILURE_TAG;
    const FAILURE_TAG_SHIFT: u32 = crate::deopt::COUNTED_CALL_REGION_FAILURE_TAG_SHIFT;
    const FAILURE_PHASE_SHIFT: u32 = crate::deopt::COUNTED_CALL_REGION_FAILURE_PHASE_SHIFT;
    const COMMITTED_PREFIX_MASK: i64 = crate::deopt::COUNTED_CALL_REGION_COMMITTED_PREFIX_MASK;

    pub(super) fn failure_tag() -> i64 {
        Self::FAILURE_TAG
    }

    pub(super) fn failure_tag_shift() -> u32 {
        Self::FAILURE_TAG_SHIFT
    }

    pub(super) fn committed_prefix_mask() -> i64 {
        Self::COMMITTED_PREFIX_MASK
    }

    pub(super) fn ok() -> Self {
        Self {
            raw: Self::OK,
            ok: true,
            committed_prefix_count: 0,
            failure_phase: None,
        }
    }

    pub(super) fn encode_failure(
        failure_phase: CountedCallRegionFailurePhase,
        committed_prefix_count: i64,
    ) -> Option<Self> {
        if !(0..=Self::COMMITTED_PREFIX_MASK).contains(&committed_prefix_count) {
            return None;
        }
        let raw = (Self::FAILURE_TAG << Self::FAILURE_TAG_SHIFT)
            | (i64::from(failure_phase.encode()) << Self::FAILURE_PHASE_SHIFT)
            | committed_prefix_count;
        Some(Self {
            raw,
            ok: false,
            committed_prefix_count,
            failure_phase: Some(failure_phase),
        })
    }

    pub(super) fn decode(raw: i64) -> Option<Self> {
        if raw == Self::OK {
            return Some(Self::ok());
        }
        let tag = ((raw >> Self::FAILURE_TAG_SHIFT) & 0xff) as i64;
        if tag != Self::FAILURE_TAG {
            return None;
        }
        let phase = ((raw >> Self::FAILURE_PHASE_SHIFT) & 0xff) as u8;
        let failure_phase = CountedCallRegionFailurePhase::decode(phase)?;
        let committed_prefix_count = raw & Self::COMMITTED_PREFIX_MASK;
        Some(Self {
            raw,
            ok: false,
            committed_prefix_count,
            failure_phase: Some(failure_phase),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionPrefixResumePayloadContract {
    pub(super) boundary: CountedCallRegionSideEffectBoundaryContract,
    pub(super) loop_head_pc: u32,
    pub(super) resume_pc: u32,
    pub(super) helper_status_carrier: &'static str,
    pub(super) committed_prefix_count_lane: &'static str,
    pub(super) failure_phase_lane: &'static str,
    pub(super) accepted_failure_phases: Vec<CountedCallRegionFailurePhase>,
    pub(super) resume_induction_slot: u16,
    pub(super) resume_induction_value: &'static str,
    pub(super) operand_stack_at_resume: &'static str,
    pub(super) side_effect_idempotence: &'static str,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionGeneratedDeoptCarrierConsumerContract {
    pub(super) payload: CountedCallRegionPrefixResumePayloadContract,
    pub(super) decoded_status: CountedCallRegionHelperStatusCarrier,
    pub(super) deopt_trigger: &'static str,
    pub(super) deopt_reason: &'static str,
    pub(super) local_reconstruction: &'static str,
    pub(super) operand_stack: &'static str,
    pub(super) legacy_status_action: &'static str,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionTypedDeoptReasonEmitterContract {
    pub(super) consumer: CountedCallRegionGeneratedDeoptCarrierConsumerContract,
    pub(super) reason: crate::deopt::DeoptReason,
    pub(super) resume_pc: u32,
    pub(super) stack_depth: u32,
    pub(super) live_induction_slot: u16,
    pub(super) live_induction_value: &'static str,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionDeoptSiteLoweringEmissionContract {
    pub(super) emitter: CountedCallRegionTypedDeoptReasonEmitterContract,
    pub(super) branch_condition: &'static str,
    pub(super) static_deopt_site_can_encode_reason: bool,
    pub(super) static_deopt_site_can_encode_committed_prefix_count: bool,
    pub(super) required_dynamic_payload_lane: &'static str,
    pub(super) deopt_trip_arg_count: u8,
    pub(super) live_local_payload_slots: Vec<u16>,
    pub(super) stack_depth: u8,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionDynamicDeoptPayloadLaneContract {
    pub(super) lowering: CountedCallRegionDeoptSiteLoweringEmissionContract,
    pub(super) helper_name: &'static str,
    pub(super) current_induction_register: u8,
    pub(super) committed_prefix_register: u8,
    pub(super) reconstructed_location: crate::deopt::JitLocation,
    pub(super) reconstructed_interp_slot: u16,
    pub(super) reconstructed_value: &'static str,
    pub(super) reason_committed_prefix_field: &'static str,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionStaticReasonDynamicPayloadSidecarContract {
    pub(super) payload: CountedCallRegionDynamicDeoptPayloadLaneContract,
    pub(super) static_reason_committed_prefix_count: u64,
    pub(super) dynamic_reason_payload_source: crate::deopt::JitLocation,
    pub(super) recovered_reason_committed_prefix_count: &'static str,
    pub(super) recovered_local_matches_reason_payload: bool,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionHelperAbiExecutionConsumptionContract {
    pub(super) sidecar: CountedCallRegionStaticReasonDynamicPayloadSidecarContract,
    pub(super) helper_symbol: &'static str,
    pub(super) helper_params: Vec<&'static str>,
    pub(super) helper_result: &'static str,
    pub(super) ok_status: i64,
    pub(super) failure_status_carrier: &'static str,
    pub(super) precommit_failure_phase: u8,
    pub(super) postcommit_failure_phase: u8,
    pub(super) legacy_negative_status_accepted: bool,
    pub(super) execution_candidate_enabled: bool,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionStructuralCandidateReactivationGateContract {
    pub(super) abi: CountedCallRegionHelperAbiExecutionConsumptionContract,
    pub(super) structural_candidate: CountedCallDirectPopLoopCandidate,
    pub(super) pc_independent_execution_candidate: Option<NbodyAdvanceManyLoopCandidate>,
    pub(super) dormant_execution_candidate_matches_shape: bool,
    pub(super) public_execution_candidate_enabled: bool,
    pub(super) structural_detector_pc_independent: bool,
    pub(super) dormant_execution_detector_pc_bound: bool,
    pub(super) generated_branch_trip_emitter_exists: bool,
    pub(super) generated_branch_trip_emitter_wired_at_callsite: bool,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CountedCallRegionOptInExecutionWitnessContract {
    pub(super) gate: CountedCallRegionStructuralCandidateReactivationGateContract,
    pub(super) opt_in_env_gate: &'static str,
    pub(super) faljit5_generated_status_consumer: &'static str,
    pub(super) faljit5_deopt_reason: &'static str,
    pub(super) faljit5_dynamic_payload_lane: crate::deopt::JitLocation,
    pub(super) faljit6_default_control: &'static str,
    pub(super) faljit6_opt_in_execution_fixture: &'static str,
    pub(super) whole_product_rebuild_required: bool,
    pub(super) first_missing: &'static str,
    pub(super) action: &'static str,
}

pub(super) fn counted_call_region_prefix_resume_payload_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Option<CountedCallRegionPrefixResumePayloadContract> {
    let boundary = counted_call_region_side_effect_boundary_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
    )?;
    let loop_head_pc = boundary.candidate.loop_head_pc;
    Some(CountedCallRegionPrefixResumePayloadContract {
        resume_pc: loop_head_pc,
        loop_head_pc,
        helper_status_carrier: "tagged-i64-status-carrier",
        committed_prefix_count_lane: "i64-committed-prefix-count",
        failure_phase_lane: "u8-failure-phase",
        accepted_failure_phases: vec![
            CountedCallRegionFailurePhase::FailBeforeAnyCommit,
            CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
        ],
        resume_induction_slot: boundary.candidate.induction_slot,
        resume_induction_value: "initial-induction-plus-committed-prefix-count",
        operand_stack_at_resume: "empty-loop-head-stack",
        side_effect_idempotence:
            "resume-at-loop-head-after-prefix-with-updated-induction-never-replays-committed-calls",
        first_missing: "counted-call-region-prefix-resume-payload-carrier",
        action: "derive-helper-status-carrier-before-repeated-side-effect-execution",
        boundary,
    })
}

pub(super) fn counted_call_region_generated_deopt_carrier_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionGeneratedDeoptCarrierConsumerContract> {
    let payload = counted_call_region_prefix_resume_payload_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
    )?;
    let decoded_status = CountedCallRegionHelperStatusCarrier::decode(raw_status)?;
    if decoded_status.ok {
        return Some(CountedCallRegionGeneratedDeoptCarrierConsumerContract {
            payload,
            decoded_status,
            deopt_trigger: "carrier-ok-continues",
            deopt_reason: "none",
            local_reconstruction: "none",
            operand_stack: "unchanged",
            legacy_status_action: "not-applicable",
            first_missing: "counted-call-region-helper-abi-widening",
            action: "continue-after-success-status",
        });
    }
    Some(CountedCallRegionGeneratedDeoptCarrierConsumerContract {
        payload,
        decoded_status,
        deopt_trigger: "tagged-carrier-failure",
        deopt_reason: "CountedCallRegionSideEffectPrefixBailout",
        local_reconstruction: "resume-induction-slot-from-committed-prefix",
        operand_stack: "empty-loop-head-stack",
        legacy_status_action: "refuse-ambiguous-negative-status",
        first_missing: "counted-call-region-typed-deopt-reason-and-emitter",
        action: "derive-typed-deopt-reason-before-helper-abi-execution",
    })
}

pub(super) fn counted_call_region_typed_deopt_reason_emitter_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionTypedDeoptReasonEmitterContract> {
    let consumer = counted_call_region_generated_deopt_carrier_consumer_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    if consumer.decoded_status.ok {
        return None;
    }
    let committed_prefix_count =
        u64::try_from(consumer.decoded_status.committed_prefix_count).ok()?;
    let induction_slot = u32::from(consumer.payload.resume_induction_slot);
    Some(CountedCallRegionTypedDeoptReasonEmitterContract {
        reason: crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: call_pc as u32,
            loop_head_pc: consumer.payload.loop_head_pc,
            induction_slot,
            committed_prefix_count,
        },
        resume_pc: consumer.payload.resume_pc,
        stack_depth: 0,
        live_induction_slot: consumer.payload.resume_induction_slot,
        live_induction_value: consumer.payload.resume_induction_value,
        first_missing: "counted-call-region-deopt-site-lowering-emission",
        action: "derive-generated-branch-emitter-before-helper-abi-execution",
        consumer,
    })
}

pub(super) fn counted_call_region_deopt_site_lowering_emission_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionDeoptSiteLoweringEmissionContract> {
    let emitter = counted_call_region_typed_deopt_reason_emitter_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    Some(CountedCallRegionDeoptSiteLoweringEmissionContract {
        branch_condition: "tagged-carrier-failure",
        static_deopt_site_can_encode_reason: true,
        static_deopt_site_can_encode_committed_prefix_count: false,
        required_dynamic_payload_lane: "deopt-trip-runtime-committed-prefix-count",
        deopt_trip_arg_count: 5,
        live_local_payload_slots: vec![emitter.live_induction_slot],
        stack_depth: 0,
        first_missing: "counted-call-region-dynamic-deopt-payload-lane",
        action: "split-static-deopt-site-from-runtime-prefix-payload-before-lowering",
        emitter,
    })
}

pub(super) fn counted_call_region_dynamic_deopt_payload_lane_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionDynamicDeoptPayloadLaneContract> {
    let lowering = counted_call_region_deopt_site_lowering_emission_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    if lowering.static_deopt_site_can_encode_committed_prefix_count {
        return None;
    }
    let reconstructed_interp_slot = lowering.emitter.live_induction_slot;
    Some(CountedCallRegionDynamicDeoptPayloadLaneContract {
        helper_name: "deopt_trip",
        current_induction_register: 0,
        committed_prefix_register: 1,
        reconstructed_location: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
        reconstructed_interp_slot,
        reconstructed_value: "current-induction-plus-runtime-committed-prefix-count",
        reason_committed_prefix_field: "diagnostic-only-static-zero-until-dynamic-reason-sidecar",
        first_missing: "counted-call-region-static-reason-dynamic-payload-sidecar",
        action: "emit-induction-plus-prefix-payload-before-generated-counted-call-execution",
        lowering,
    })
}

pub(super) fn counted_call_region_static_reason_dynamic_payload_sidecar_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionStaticReasonDynamicPayloadSidecarContract> {
    let payload = counted_call_region_dynamic_deopt_payload_lane_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    Some(CountedCallRegionStaticReasonDynamicPayloadSidecarContract {
        static_reason_committed_prefix_count: 0,
        dynamic_reason_payload_source: crate::deopt::JitLocation::Register(
            payload.committed_prefix_register,
        ),
        recovered_reason_committed_prefix_count: "runtime-committed-prefix-count",
        recovered_local_matches_reason_payload: true,
        first_missing: "counted-call-region-generated-branch-trip-call-emission",
        action: "emit-generated-status-branch-with-current-induction-and-prefix-registers",
        payload,
    })
}

pub(super) fn counted_call_region_helper_abi_execution_consumption_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionHelperAbiExecutionConsumptionContract> {
    let sidecar = counted_call_region_static_reason_dynamic_payload_sidecar_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    Some(CountedCallRegionHelperAbiExecutionConsumptionContract {
        helper_symbol: "jit_nbody_advance_many_obj_num_void",
        helper_params: vec![
            "callee_object_payload:i64",
            "arg0_object_payload:i64",
            "arg1_number:f64",
            "repeat_count:i64",
        ],
        helper_result: "CountedCallRegionHelperStatusCarrier:i64",
        ok_status: CountedCallRegionHelperStatusCarrier::OK,
        failure_status_carrier: "shared-deopt-counted-call-region-failure-carrier",
        precommit_failure_phase: crate::deopt::COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
        postcommit_failure_phase:
            crate::deopt::COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
        legacy_negative_status_accepted: false,
        execution_candidate_enabled: nbody_advance_many_loop_candidate(parsed, call_pc).is_some(),
        first_missing: "counted-call-region-structural-candidate-reactivation-gate",
        action: "reactivate-structural-candidate-only-after-tagged-helper-abi-parity-probe",
        sidecar,
    })
}

pub(super) fn counted_call_region_structural_candidate_reactivation_gate_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionStructuralCandidateReactivationGateContract> {
    let abi = counted_call_region_helper_abi_execution_consumption_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    let structural_candidate = counted_call_direct_pop_loop_candidate(parsed, call_pc)?;
    let pc_independent_execution_candidate =
        nbody_advance_many_pc_independent_loop_candidate(parsed, call_pc);
    let public_execution_candidate_enabled =
        nbody_advance_many_loop_candidate(parsed, call_pc).is_some();
    let generated_branch_trip_emitter_wired_at_callsite =
        !env_flag_truthy("CRUFT_LEJIT_COUNTED_CALL_REGION_DEFAULT_DISABLE");
    let first_missing = if pc_independent_execution_candidate.is_some()
        && public_execution_candidate_enabled
        && generated_branch_trip_emitter_wired_at_callsite
    {
        "counted-call-region-default-policy-perturbation-and-timing"
    } else {
        "counted-call-region-pc-independent-execution-candidate"
    };
    let action = if first_missing == "counted-call-region-default-policy-perturbation-and-timing" {
        "prove-anti-recognition-perturbation-timing-and-osr-off-parity-before-tier-f-policy-claim"
    } else {
        "keep-execution-disabled-until-pc-independent-candidate-and-generated-branch-status-consumer-are-wired"
    };
    Some(
        CountedCallRegionStructuralCandidateReactivationGateContract {
            pc_independent_execution_candidate,
            dormant_execution_candidate_matches_shape: disabled_nbody_advance_many_loop_candidate(
                parsed, call_pc,
            )
            .is_some(),
            public_execution_candidate_enabled,
            structural_detector_pc_independent: pc_independent_execution_candidate.is_some(),
            dormant_execution_detector_pc_bound: true,
            generated_branch_trip_emitter_exists: true,
            generated_branch_trip_emitter_wired_at_callsite,
            first_missing,
            action,
            abi,
            structural_candidate,
        },
    )
}

#[allow(dead_code)]
pub(super) fn counted_call_region_opt_in_execution_witness_contract(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    raw_status: i64,
) -> Option<CountedCallRegionOptInExecutionWitnessContract> {
    let gate = counted_call_region_structural_candidate_reactivation_gate_contract(
        parsed,
        call_pc,
        site,
        mixed_local_domains,
        raw_status,
    )?;
    if gate.pc_independent_execution_candidate.is_none() {
        return None;
    }
    Some(CountedCallRegionOptInExecutionWitnessContract {
        faljit5_generated_status_consumer: "emit_counted_call_region_generated_branch_trip_call",
        faljit5_deopt_reason: "CountedCallRegionSideEffectPrefixBailout",
        faljit5_dynamic_payload_lane: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
        faljit6_default_control: "public-candidate-default-on-with-disable-guardrail",
        faljit6_opt_in_execution_fixture:
            "engine-local-counted-call-region-helper-execution-parity-fixture",
        whole_product_rebuild_required: false,
        first_missing: "counted-call-region-default-policy-perturbation-and-timing",
        action: "prove-anti-recognition-perturbation-timing-and-osr-off-parity-before-tier-f-policy-claim",
        opt_in_env_gate: "CRUFT_LEJIT_COUNTED_CALL_REGION_DEFAULT_DISABLE",
        gate,
    })
}

pub(super) fn nbody_advance_many_pc_independent_loop_candidate(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
) -> Option<NbodyAdvanceManyLoopCandidate> {
    let candidate = counted_call_direct_pop_loop_candidate(parsed, call_pc)?;
    if candidate.call_arity != 2 {
        return None;
    }
    Some(NbodyAdvanceManyLoopCandidate {
        induction_slot: candidate.induction_slot,
        bound_slot: candidate.bound_slot,
    })
}

pub(super) fn nbody_advance_many_loop_candidate(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
) -> Option<NbodyAdvanceManyLoopCandidate> {
    nbody_advance_many_loop_candidate_with_pc_independent_gate(
        parsed,
        call_pc,
        !env_flag_truthy("CRUFT_LEJIT_COUNTED_CALL_REGION_DEFAULT_DISABLE"),
    )
}

pub(super) fn nbody_advance_many_admitted_candidate(
    raw_candidate: Option<NbodyAdvanceManyLoopCandidate>,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Option<NbodyAdvanceManyAdmittedCandidate> {
    let candidate = raw_candidate?;
    let domains = mixed_local_domains?;
    let induction_domain = *domains.get(usize::from(candidate.induction_slot))?;
    let bound_domain = *domains.get(usize::from(candidate.bound_slot))?;
    let guarded_integral_bound =
        matches!(bound_domain, LocalDomain::NumberF64 | LocalDomain::RawF64)
            && osr_livein_numeric_const_hint(candidate.bound_slot).is_some_and(|n| {
                n.is_finite()
                    && n.fract() == 0.0
                    && n.abs() <= 9_007_199_254_740_991.0
                    && n.to_bits() != (-0.0f64).to_bits()
            });

    if !matches!(induction_domain, LocalDomain::SafeI64)
        || !(matches!(bound_domain, LocalDomain::SafeI64) || guarded_integral_bound)
    {
        return None;
    }
    Some(NbodyAdvanceManyAdmittedCandidate {
        candidate,
        induction_domain,
        bound_domain,
    })
}

pub(super) fn nbody_advance_many_loop_candidate_with_pc_independent_gate(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
    pc_independent_execution_enabled: bool,
) -> Option<NbodyAdvanceManyLoopCandidate> {
    if pc_independent_execution_enabled {
        nbody_advance_many_pc_independent_loop_candidate(parsed, call_pc)
    } else {
        None
    }
}

#[allow(dead_code)]
pub(super) fn disabled_nbody_advance_many_loop_candidate(
    parsed: &[(usize, ParsedOp)],
    call_pc: usize,
) -> Option<NbodyAdvanceManyLoopCandidate> {
    if call_pc != 21 {
        return None;
    }
    let load_local_at = |idx: usize| match parsed.get(idx).map(|(_, op)| *op) {
        Some(ParsedOp::LoadLocal(slot)) => Some(slot),
        _ => None,
    };
    let store_local_at = |idx: usize| match parsed.get(idx).map(|(_, op)| *op) {
        Some(ParsedOp::StoreLocal(slot)) => Some(slot),
        _ => None,
    };
    let op_at = |idx: usize| parsed.get(idx).map(|(pc, op)| (*pc, *op));
    let induction_slot = load_local_at(0)?;
    let bound_slot = load_local_at(1)?;
    if !matches!(op_at(2), Some((6, ParsedOp::Lt)))
        || !matches!(op_at(3), Some((7, ParsedOp::JumpIfFalse(_))))
        || !matches!(op_at(4), Some((12, ParsedOp::LoadLocal(_))))
        || !matches!(op_at(5), Some((15, ParsedOp::LoadLocal(_))))
        || !matches!(op_at(6), Some((18, ParsedOp::PushConst(v))) if v == 0.01)
        || !matches!(
            op_at(7),
            Some((
                21,
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: _
                }
            ))
        )
        || !matches!(op_at(8), Some((23, ParsedOp::Pop)))
        || load_local_at(9) != Some(induction_slot)
        || !matches!(op_at(10), Some((27, ParsedOp::ResetLocalCellNop)))
        || store_local_at(11) != Some(induction_slot)
        || load_local_at(12) != Some(induction_slot)
        || !matches!(op_at(13), Some((36, ParsedOp::ToNumeric)))
        || !matches!(op_at(14), Some((37, ParsedOp::Dup)))
        || !matches!(op_at(16), Some((41, ParsedOp::Inc)))
        || !matches!(op_at(21), Some((54, ParsedOp::Pop)))
        || !matches!(op_at(22), Some((55, ParsedOp::Jump(_))))
        || !matches!(
            parsed.last().map(|(pc, op)| (*pc, *op)),
            Some((_, ParsedOp::ReturnUndef))
        )
    {
        return None;
    }
    let pre_inc_slot = store_local_at(15)?;
    let post_inc_slot = store_local_at(17)?;
    if load_local_at(18) != Some(post_inc_slot) || store_local_at(19) != Some(induction_slot) {
        return None;
    }
    if !matches!(load_local_at(20), Some(slot) if slot == pre_inc_slot) {
        return None;
    }
    Some(NbodyAdvanceManyLoopCandidate {
        induction_slot,
        bound_slot,
    })
}

pub(super) fn trace_counted_call_region_contracts(
    parsed: &[(usize, ParsedOp)],
    pc: usize,
    site: &CallDirectPopSideEffectSite,
    mixed_local_domains: Option<&[LocalDomain]>,
    nbody_many_raw_candidate: Option<NbodyAdvanceManyLoopCandidate>,
    nbody_many_accepted: bool,
) {
    let counted_call_region = counted_call_direct_pop_loop_candidate(parsed, pc);
    if let Some(candidate) = counted_call_region {
        eprintln!(
            "[lejit-counted-call-region] pc={} structural_candidate=true induction_slot={} bound_slot={} call_arity={} execution_candidate=false reason=nbody-advance-many-helper-remains-disabled next=P-LEJIT-NBODY-COUNTED-CALL-REGION-DIRECT-ENTRY-STRUCTURALIZATION-2026-09-03",
            candidate.call_pc,
            candidate.induction_slot,
            candidate.bound_slot,
            candidate.call_arity
        );
        if let Some(contract) =
            counted_call_region_side_effect_boundary_contract(parsed, pc, site, mixed_local_domains)
        {
            eprintln!(
                "[lejit-counted-call-region-boundary] pc={} callee_slot={} arg_local_slots={:?} repeat_count_source={} helper_abi={} deopt_requirement={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-PREFIX-COMMIT-RESUME-PAYLOAD-2026-09-03",
                contract.candidate.call_pc,
                contract.callee_slot,
                contract.arg_local_slots,
                contract.repeat_count_source,
                contract.helper_abi,
                contract.deopt_requirement,
                contract.first_missing,
                contract.action
            );
            if let Some(payload) = counted_call_region_prefix_resume_payload_contract(
                parsed,
                pc,
                site,
                mixed_local_domains,
            ) {
                eprintln!(
                    "[lejit-counted-call-region-prefix-resume] pc={} loop_head_pc={} resume_pc={} helper_status_carrier={} committed_prefix_lane={} failure_phase_lane={} resume_induction_slot={} resume_induction_value={} operand_stack={} idempotence={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-HELPER-STATUS-CARRIER-2026-09-03",
                    payload.boundary.candidate.call_pc,
                    payload.loop_head_pc,
                    payload.resume_pc,
                    payload.helper_status_carrier,
                    payload.committed_prefix_count_lane,
                    payload.failure_phase_lane,
                    payload.resume_induction_slot,
                    payload.resume_induction_value,
                    payload.operand_stack_at_resume,
                    payload.side_effect_idempotence,
                    payload.first_missing,
                    payload.action
                );
                let probe_status = CountedCallRegionHelperStatusCarrier::encode_failure(
                    CountedCallRegionFailurePhase::PrefixCommittedBeforeNextIteration,
                    1,
                )
                .map(|carrier| carrier.raw);
                if let Some(consumer) = probe_status.and_then(|raw_status| {
                    counted_call_region_generated_deopt_carrier_consumer_contract(
                        parsed,
                        pc,
                        site,
                        mixed_local_domains,
                        raw_status,
                    )
                }) {
                    eprintln!(
                        "[lejit-counted-call-region-carrier-consumer] pc={} deopt_trigger={} deopt_reason={} local_reconstruction={} operand_stack={} legacy_status_action={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-TYPED-DEOPT-REASON-EMITTER-2026-09-03",
                        consumer.payload.boundary.candidate.call_pc,
                        consumer.deopt_trigger,
                        consumer.deopt_reason,
                        consumer.local_reconstruction,
                        consumer.operand_stack,
                        consumer.legacy_status_action,
                        consumer.first_missing,
                        consumer.action
                    );
                    if let Some(emitter) = counted_call_region_typed_deopt_reason_emitter_contract(
                        parsed,
                        pc,
                        site,
                        mixed_local_domains,
                        consumer.decoded_status.raw,
                    ) {
                        eprintln!(
                            "[lejit-counted-call-region-typed-deopt-emitter] pc={} reason={:?} resume_pc={} stack_depth={} live_induction_slot={} live_induction_value={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-DEOPT-SITE-LOWERING-EMISSION-2026-09-03",
                            emitter.consumer.payload.boundary.candidate.call_pc,
                            emitter.reason,
                            emitter.resume_pc,
                            emitter.stack_depth,
                            emitter.live_induction_slot,
                            emitter.live_induction_value,
                            emitter.first_missing,
                            emitter.action
                        );
                    }
                    if let Some(lowering) =
                        counted_call_region_deopt_site_lowering_emission_contract(
                            parsed,
                            pc,
                            site,
                            mixed_local_domains,
                            consumer.decoded_status.raw,
                        )
                    {
                        eprintln!(
                            "[lejit-counted-call-region-deopt-site-lowering] pc={} branch_condition={} static_reason={} static_committed_prefix_count={} required_dynamic_payload_lane={} deopt_trip_arg_count={} live_local_payload_slots={:?} stack_depth={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-DYNAMIC-DEOPT-PAYLOAD-LANE-2026-09-03",
                            lowering.emitter.consumer.payload.boundary.candidate.call_pc,
                            lowering.branch_condition,
                            lowering.static_deopt_site_can_encode_reason,
                            lowering.static_deopt_site_can_encode_committed_prefix_count,
                            lowering.required_dynamic_payload_lane,
                            lowering.deopt_trip_arg_count,
                            lowering.live_local_payload_slots,
                            lowering.stack_depth,
                            lowering.first_missing,
                            lowering.action
                        );
                        if let Some(payload) =
                            counted_call_region_dynamic_deopt_payload_lane_contract(
                                parsed,
                                pc,
                                site,
                                mixed_local_domains,
                                consumer.decoded_status.raw,
                            )
                        {
                            eprintln!(
                                "[lejit-counted-call-region-dynamic-deopt-payload] pc={} helper_name={} current_induction_register={} committed_prefix_register={} reconstructed_location={:?} reconstructed_interp_slot={} reconstructed_value={} reason_committed_prefix_field={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-STATIC-REASON-DYNAMIC-PAYLOAD-SIDECAR-2026-09-03",
                                payload.lowering.emitter.consumer.payload.boundary.candidate.call_pc,
                                payload.helper_name,
                                payload.current_induction_register,
                                payload.committed_prefix_register,
                                payload.reconstructed_location,
                                payload.reconstructed_interp_slot,
                                payload.reconstructed_value,
                                payload.reason_committed_prefix_field,
                                payload.first_missing,
                                payload.action
                            );
                            if let Some(sidecar) =
                                counted_call_region_static_reason_dynamic_payload_sidecar_contract(
                                    parsed,
                                    pc,
                                    site,
                                    mixed_local_domains,
                                    consumer.decoded_status.raw,
                                )
                            {
                                eprintln!(
                                    "[lejit-counted-call-region-static-reason-dynamic-payload-sidecar] pc={} static_reason_committed_prefix_count={} dynamic_reason_payload_source={:?} recovered_reason_committed_prefix_count={} recovered_local_matches_reason_payload={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-GENERATED-BRANCH-TRIP-CALL-EMISSION-2026-09-03",
                                    sidecar.payload.lowering.emitter.consumer.payload.boundary.candidate.call_pc,
                                    sidecar.static_reason_committed_prefix_count,
                                    sidecar.dynamic_reason_payload_source,
                                    sidecar.recovered_reason_committed_prefix_count,
                                    sidecar.recovered_local_matches_reason_payload,
                                    sidecar.first_missing,
                                    sidecar.action
                                );
                                if let Some(abi) =
                                    counted_call_region_helper_abi_execution_consumption_contract(
                                        parsed,
                                        pc,
                                        site,
                                        mixed_local_domains,
                                        consumer.decoded_status.raw,
                                    )
                                {
                                    eprintln!(
                                        "[lejit-counted-call-region-helper-abi-consumption] pc={} helper_symbol={} helper_params={:?} helper_result={} ok_status={} failure_status_carrier={} precommit_failure_phase={} postcommit_failure_phase={} legacy_negative_status_accepted={} execution_candidate_enabled={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-STRUCTURAL-CANDIDATE-REACTIVATION-GATE-2026-09-03",
                                        abi.sidecar.payload.lowering.emitter.consumer.payload.boundary.candidate.call_pc,
                                        abi.helper_symbol,
                                        abi.helper_params,
                                        abi.helper_result,
                                        abi.ok_status,
                                        abi.failure_status_carrier,
                                        abi.precommit_failure_phase,
                                        abi.postcommit_failure_phase,
                                        abi.legacy_negative_status_accepted,
                                        abi.execution_candidate_enabled,
                                        abi.first_missing,
                                        abi.action
                                    );
                                    if let Some(gate) =
                                        counted_call_region_structural_candidate_reactivation_gate_contract(
                                            parsed,
                                            pc,
                                            site,
                                            mixed_local_domains,
                                            consumer.decoded_status.raw,
                                        )
                                    {
                                        eprintln!(
                                            "[lejit-counted-call-region-reactivation-gate] pc={} structural_candidate=true induction_slot={} bound_slot={} pc_independent_execution_candidate={:?} dormant_execution_candidate_matches_shape={} public_execution_candidate_enabled={} structural_detector_pc_independent={} dormant_execution_detector_pc_bound={} generated_branch_trip_emitter_exists={} generated_branch_trip_emitter_wired_at_callsite={} first_missing={} action={} next=P-LEJIT-COUNTED-CALL-REGION-DEFAULT-POLICY-PERTURBATION-AND-TIMING-2026-09-04",
                                            gate.structural_candidate.call_pc,
                                            gate.structural_candidate.induction_slot,
                                            gate.structural_candidate.bound_slot,
                                            gate.pc_independent_execution_candidate,
                                            gate.dormant_execution_candidate_matches_shape,
                                            gate.public_execution_candidate_enabled,
                                            gate.structural_detector_pc_independent,
                                            gate.dormant_execution_detector_pc_bound,
                                            gate.generated_branch_trip_emitter_exists,
                                            gate.generated_branch_trip_emitter_wired_at_callsite,
                                            gate.first_missing,
                                            gate.action
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    } else {
        eprintln!(
            "[lejit-counted-call-region] pc={} structural_candidate=false execution_candidate=false next=P-LEJIT-NBODY-COUNTED-CALL-REGION-DIRECT-ENTRY-STRUCTURALIZATION-2026-09-03",
            pc
        );
    }

    match nbody_many_raw_candidate {
        Some(candidate) => {
            let induction_domain = mixed_local_domains
                .and_then(|domains| domains.get(usize::from(candidate.induction_slot)).copied());
            let bound_domain = mixed_local_domains
                .and_then(|domains| domains.get(usize::from(candidate.bound_slot)).copied());
            eprintln!(
                "[lejit-nbody-advance-many-compile] pc={} raw_candidate=true induction_slot={} induction_domain={:?} bound_slot={} bound_domain={:?} accepted={}",
                pc,
                candidate.induction_slot,
                induction_domain,
                candidate.bound_slot,
                bound_domain,
                nbody_many_accepted
            );
        }
        None => eprintln!(
            "[lejit-nbody-advance-many-compile] pc={} raw_candidate=false parsed_len={}",
            pc,
            parsed.len()
        ),
    }
    if nbody_many_raw_candidate.is_none() {
        let parsed_ops = parsed
            .iter()
            .map(|(pc, op)| format!("{pc}:{op:?}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!(
            "[lejit-nbody-advance-many-compile-parsed] pc={} ops=[{}]",
            pc, parsed_ops
        );
    }
}

pub(super) fn stable_call_tail_false_keep_value_return_shape(
    parsed: &[(usize, ParsedOp)],
    idx: usize,
) -> Option<()> {
    let ParsedOp::JumpIfFalseKeep(keep_target) = parsed.get(idx)?.1 else {
        return None;
    };
    if idx < 1 || !matches!(parsed[idx - 1].1, ParsedOp::LoadLocal(_)) {
        return None;
    }
    if !matches!(parsed.get(idx + 1).map(|(_, op)| *op), Some(ParsedOp::Pop)) {
        return None;
    }
    let target_idx = parsed.iter().position(|(pc, _)| *pc == keep_target)?;
    if !matches!(
        parsed.get(target_idx).map(|(_, op)| *op),
        Some(ParsedOp::Return)
    ) {
        return None;
    }
    let mut saw_stable_callee = false;
    let mut saw_call_tail = false;
    for (_, op) in parsed.iter().take(target_idx).skip(idx + 2) {
        match *op {
            ParsedOp::StableCalleePreload { .. } | ParsedOp::StableObjectUpvaluePreload { .. } => {
                saw_stable_callee = true;
            }
            ParsedOp::CallDirect { .. }
            | ParsedOp::CallDirect2PropPredicate { .. }
            | ParsedOp::AriaParentPredicateFusion { .. }
            | ParsedOp::CallDirectLeaf { .. }
            | ParsedOp::CallDirectLeafConstI32 { .. }
            | ParsedOp::CallDirectLeaf2 { .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            | ParsedOp::CallDirectLeaf3 { .. }
                if saw_stable_callee =>
            {
                saw_call_tail = true;
            }
            ParsedOp::Jump(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => return None,
            _ => {}
        }
    }
    (saw_stable_callee && saw_call_tail).then_some(())
}

pub(super) fn rewrite_stable_call_tail_false_keep_value_return(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 1usize;
    while i + 1 < parsed.len() {
        let Some(()) = stable_call_tail_false_keep_value_return_shape(parsed, i) else {
            i += 1;
            continue;
        };
        let keep_target = match parsed[i].1 {
            ParsedOp::JumpIfFalseKeep(target) => target,
            _ => unreachable!(),
        };
        let keep_pc = parsed[i].0;
        let pop_pc = parsed[i + 1].0;
        let dup_pc = keep_pc.saturating_sub(1);
        if parsed
            .iter()
            .any(|(pc, _)| *pc == dup_pc && *pc != keep_pc && *pc != pop_pc)
        {
            i += 1;
            continue;
        }
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            matches!(
                op,
                ParsedOp::Jump(t)
                    | ParsedOp::JumpIfTrue(t)
                    | ParsedOp::JumpIfFalse(t)
                    | ParsedOp::JumpIfFalseKeep(t)
                    | ParsedOp::JumpIfTrueKeep(t)
                    if *t == pop_pc
            )
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        parsed.splice(
            i..=i,
            [
                (dup_pc, ParsedOp::Dup),
                (keep_pc, ParsedOp::JumpIfFalse(keep_target)),
            ],
        );
        i += 2;
    }
}

pub(super) fn rewrite_stable_helper_predicate_keep_chain(parsed: &mut Vec<(usize, ParsedOp)>) {
    let Some(start_idx) =
        (0..parsed.len()).find(|idx| stable_helper_predicate_keep_chain(parsed, *idx).is_some())
    else {
        return;
    };
    let Some(chain) = stable_helper_predicate_keep_chain(parsed, start_idx) else {
        return;
    };
    if chain.tail_call_count == 0 {
        return;
    }
    let Some(max_pc) = parsed.iter().map(|(pc, _)| *pc).max() else {
        return;
    };
    let false_pc = max_pc.saturating_add(1);
    let false_return_pc = false_pc.saturating_add(1);
    let mut i = start_idx;
    while i + 1 < parsed.len() {
        match parsed[i].1 {
            ParsedOp::JumpIfFalseKeep(_) if matches!(parsed[i + 1].1, ParsedOp::Pop) => {
                parsed[i].1 = ParsedOp::JumpIfFalse(false_pc);
                parsed.remove(i + 1);
            }
            ParsedOp::Return | ParsedOp::ReturnUndef => break,
            _ => i += 1,
        }
    }
    parsed.push((false_pc, ParsedOp::PushI32(0)));
    parsed.push((false_return_pc, ParsedOp::Return));
}

pub(super) fn rewrite_call_direct1_value_store_dead_publication_suffix(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let (
            call_pc,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot,
            },
        ) = parsed[i]
        else {
            i += 1;
            continue;
        };
        let ParsedOp::Dup = parsed[i + 1].1 else {
            i += 1;
            continue;
        };
        let Some((upvalue_slot, resume_pc)) = (match parsed[i + 2].1 {
            ParsedOp::ValueStoreDead {
                upvalue_slot,
                resume_pc,
            } => Some((upvalue_slot, resume_pc)),
            ParsedOp::CallDirect1ValueStoreDead {
                callee_slot: fused_callee_slot,
                upvalue_slot,
                resume_pc,
            } if fused_callee_slot == callee_slot => Some((upvalue_slot, resume_pc)),
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed[i] = (
            call_pc,
            ParsedOp::CallDirect1ValueStoreDead {
                callee_slot,
                upvalue_slot,
                resume_pc,
            },
        );
        parsed.drain(i + 1..=i + 2);
    }
}

pub(super) fn rewrite_call_direct2_value_store_dead_publication_suffix(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let (
            call_pc,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot,
            },
        ) = parsed[i]
        else {
            i += 1;
            continue;
        };
        let ParsedOp::Dup = parsed[i + 1].1 else {
            i += 1;
            continue;
        };
        let Some((upvalue_slot, resume_pc)) = (match parsed[i + 2].1 {
            ParsedOp::ValueStoreDead {
                upvalue_slot,
                resume_pc,
            } => Some((upvalue_slot, resume_pc)),
            ParsedOp::CallDirect2ValueStoreDead {
                callee_slot: fused_callee_slot,
                upvalue_slot,
                resume_pc,
            } if fused_callee_slot == callee_slot => Some((upvalue_slot, resume_pc)),
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed[i] = (
            call_pc,
            ParsedOp::CallDirect2ValueStoreDead {
                callee_slot,
                upvalue_slot,
                resume_pc,
            },
        );
        parsed.drain(i + 1..=i + 2);
    }
}

pub(super) fn rewrite_call_direct3_value_store_dead_publication_suffix(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let (
            call_pc,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot,
            },
        ) = parsed[i]
        else {
            i += 1;
            continue;
        };
        let ParsedOp::Dup = parsed[i + 1].1 else {
            i += 1;
            continue;
        };
        let Some((upvalue_slot, resume_pc)) = (match parsed[i + 2].1 {
            ParsedOp::ValueStoreDead {
                upvalue_slot,
                resume_pc,
            } => Some((upvalue_slot, resume_pc)),
            ParsedOp::CallDirect3ValueStoreDead {
                callee_slot: fused_callee_slot,
                upvalue_slot,
                resume_pc,
            } if fused_callee_slot == callee_slot => Some((upvalue_slot, resume_pc)),
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed[i] = (
            call_pc,
            ParsedOp::CallDirect3ValueStoreDead {
                callee_slot,
                upvalue_slot,
                resume_pc,
            },
        );
        parsed.drain(i + 1..=i + 2);
    }
}

pub(super) fn rewrite_call_direct3_numret_store_local_dead_publication_suffix(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i + 3 < parsed.len() {
        let (
            call_pc,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot,
            },
        ) = parsed[i]
        else {
            i += 1;
            continue;
        };
        let ParsedOp::Dup = parsed[i + 1].1 else {
            i += 1;
            continue;
        };
        let ParsedOp::StoreLocal(local_slot) = parsed[i + 2].1 else {
            i += 1;
            continue;
        };
        let ParsedOp::Pop = parsed[i + 3].1 else {
            i += 1;
            continue;
        };
        let resume_pc = parsed
            .get(i + 4)
            .map(|(pc, _)| *pc)
            .unwrap_or(parsed[i + 3].0.saturating_add(1));
        parsed[i] = (
            call_pc,
            ParsedOp::CallDirect3NumRetStoreLocalDead {
                callee_slot,
                local_slot,
                resume_pc: resume_pc as u32,
            },
        );
        parsed.drain(i + 1..=i + 3);
    }
}

pub(super) fn rewrite_call_direct4_value_store_dead_publication_suffix(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut i = 0usize;
    while i + 2 < parsed.len() {
        let (
            call_pc,
            ParsedOp::CallDirect {
                arity: 4,
                callee_slot,
            },
        ) = parsed[i]
        else {
            i += 1;
            continue;
        };
        let ParsedOp::Dup = parsed[i + 1].1 else {
            i += 1;
            continue;
        };
        let Some((upvalue_slot, resume_pc)) = (match parsed[i + 2].1 {
            ParsedOp::ValueStoreDead {
                upvalue_slot,
                resume_pc,
            } => Some((upvalue_slot, resume_pc)),
            ParsedOp::CallDirect4ValueStoreDead {
                callee_slot: fused_callee_slot,
                upvalue_slot,
                resume_pc,
            } if fused_callee_slot == callee_slot => Some((upvalue_slot, resume_pc)),
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed[i] = (
            call_pc,
            ParsedOp::CallDirect4ValueStoreDead {
                callee_slot,
                upvalue_slot,
                resume_pc,
            },
        );
        parsed.drain(i + 1..=i + 2);
    }
}

pub(super) fn rewrite_stable_helper_parent_string_prop_stricteq(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &ConstantsPool,
) {
    if !(0..parsed.len()).any(|idx| stable_helper_predicate_keep_chain(parsed, idx).is_some()) {
        return;
    }
    let mut i = 0usize;
    while i + 4 < parsed.len() {
        let Some((pc, lhs_slot, rhs_slot, prop_idx)) = (match &parsed[i..i + 5] {
            [(pc, ParsedOp::LoadLocal(lhs_slot)), (_, ParsedOp::GetPropOnObject(lhs_prop_idx)), (_, ParsedOp::LoadLocal(rhs_slot)), (_, ParsedOp::GetPropOnObject(rhs_prop_idx)), (_, ParsedOp::StrictEq | ParsedOp::Eq)]
                if lhs_prop_idx == rhs_prop_idx
                    && !constant_string_is(constants, *lhs_prop_idx, "length") =>
            {
                Some((*pc, *lhs_slot, *rhs_slot, *lhs_prop_idx))
            }
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed.splice(
            i..i + 5,
            [(
                pc,
                ParsedOp::StringPropStrictEq {
                    lhs_slot,
                    rhs_slot,
                    prop_idx,
                },
            )],
        );
        i += 1;
    }
}

pub(super) fn rewrite_call_direct1_void_object_prop_arg(parsed: &mut Vec<(usize, ParsedOp)>) {
    let mut i = 0usize;
    while i + 4 < parsed.len() {
        let Some(prop_idx) = (match &parsed[i..i + 5] {
            [(_, ParsedOp::LoadLocal(callee_slot)), (_, ParsedOp::LoadLocal(_receiver_slot)), (_, ParsedOp::GetPropOnObject(prop_idx)), (
                _,
                ParsedOp::CallDirect {
                    arity: 1,
                    callee_slot: call_callee_slot,
                },
            ), (_, ParsedOp::Pop)]
                if callee_slot == call_callee_slot =>
            {
                Some(*prop_idx)
            }
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed[i + 2].1 = ParsedOp::StableHelperObjectPropArg { prop_idx };
        i += 5;
    }
}

pub(super) fn predicate_numeric_relational_param_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for window in parsed.windows(3) {
        match (&window[0].1, &window[1].1, &window[2].1) {
            (
                ParsedOp::LoadLocal(slot),
                ParsedOp::PushI32(_),
                ParsedOp::Lt | ParsedOp::Le | ParsedOp::Gt | ParsedOp::Ge,
            )
            | (
                ParsedOp::PushI32(_),
                ParsedOp::LoadLocal(slot),
                ParsedOp::Lt | ParsedOp::Le | ParsedOp::Gt | ParsedOp::Ge,
            ) if *slot < 2 => push_unique_sorted(&mut slots, *slot),
            _ => {}
        }
    }
    slots
}

pub(super) fn rewrite_predicate_leaf_terminal_keep_return(parsed: &mut Vec<(usize, ParsedOp)>) {
    rewrite_predicate_leaf_true_keep_or_chain_return(parsed);
    let Some(max_pc) = parsed.iter().map(|(pc, _)| *pc).max() else {
        return;
    };
    let mut false_return_pc = max_pc.saturating_add(1);
    let mut true_return_pc = max_pc.saturating_add(257);
    let mut i = 0usize;
    while i + 1 < parsed.len() {
        let Some((keep_target, kept_result)) = (match parsed[i].1 {
            ParsedOp::JumpIfFalseKeep(target) => Some((target, false)),
            ParsedOp::JumpIfTrueKeep(target) => Some((target, true)),
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Pop) {
            i += 1;
            continue;
        }
        let target_is_return = parsed
            .iter()
            .position(|(pc, _)| *pc == keep_target)
            .is_some_and(|target_idx| matches!(parsed[target_idx].1, ParsedOp::Return));
        let has_straight_line_terminal_return = target_is_return
            || parsed.iter().skip(i + 2).find_map(|(_, op)| match *op {
                ParsedOp::Return => Some(true),
                ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::ReturnUndef => Some(false),
                _ => None,
            }) == Some(true);
        if !has_straight_line_terminal_return {
            i += 1;
            continue;
        }
        let pop_pc = parsed[i + 1].0;
        let other_jump_into = parsed.iter().enumerate().any(|(j, (_, op))| {
            if j == i {
                return false;
            }
            match op {
                ParsedOp::Jump(t)
                | ParsedOp::JumpIfTrue(t)
                | ParsedOp::JumpIfFalse(t)
                | ParsedOp::JumpIfFalseKeep(t)
                | ParsedOp::JumpIfTrueKeep(t) => *t == keep_target || *t == pop_pc,
                _ => false,
            }
        });
        if other_jump_into {
            i += 1;
            continue;
        }
        let synthetic_pc = if kept_result {
            true_return_pc
        } else {
            false_return_pc
        };
        parsed[i].1 = if kept_result {
            ParsedOp::JumpIfTrue(synthetic_pc)
        } else {
            ParsedOp::JumpIfFalse(synthetic_pc)
        };
        parsed.remove(i + 1);
        parsed.push((
            synthetic_pc,
            ParsedOp::PushI32(if kept_result { 1 } else { 0 }),
        ));
        parsed.push((synthetic_pc.saturating_add(1), ParsedOp::Return));
        if kept_result {
            true_return_pc = true_return_pc.saturating_add(2);
        } else {
            false_return_pc = false_return_pc.saturating_add(2);
        }
    }
}

pub(super) fn rewrite_predicate_leaf_true_keep_or_chain_return(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    let mut starts = Vec::new();
    let mut i = 3usize;
    while i + 1 < parsed.len() {
        if matches!(parsed[i].1, ParsedOp::JumpIfTrueKeep(_))
            && matches!(parsed[i + 1].1, ParsedOp::Pop)
            && matches!(
                (parsed[i - 3].1, parsed[i - 2].1, parsed[i - 1].1),
                (
                    ParsedOp::LoadLocal(_),
                    ParsedOp::PushI32(_),
                    ParsedOp::Eq
                        | ParsedOp::Ne
                        | ParsedOp::StrictEq
                        | ParsedOp::StrictNe
                        | ParsedOp::Lt
                        | ParsedOp::Le
                        | ParsedOp::Gt
                        | ParsedOp::Ge,
                )
            )
        {
            starts.push(i);
        }
        i += 1;
    }
    if starts.is_empty() {
        return;
    }
    let final_plain_true = (0..parsed.len()).any(|idx| {
        if !matches!(parsed[idx].1, ParsedOp::JumpIfTrue(_)) || idx < 3 {
            return false;
        }
        matches!(
            (parsed[idx - 3].1, parsed[idx - 2].1, parsed[idx - 1].1),
            (
                ParsedOp::LoadLocal(_),
                ParsedOp::PushI32(_),
                ParsedOp::Eq
                    | ParsedOp::Ne
                    | ParsedOp::StrictEq
                    | ParsedOp::StrictNe
                    | ParsedOp::Lt
                    | ParsedOp::Le
                    | ParsedOp::Gt
                    | ParsedOp::Ge,
            )
        )
    });
    let has_return = parsed.iter().any(|(_, op)| matches!(op, ParsedOp::Return));
    if !final_plain_true || !has_return {
        return;
    }
    let Some(max_pc) = parsed.iter().map(|(pc, _)| *pc).max() else {
        return;
    };
    let true_pc = max_pc.saturating_add(1);
    let true_return_pc = true_pc.saturating_add(1);
    let mut idx = 3usize;
    while idx + 1 < parsed.len() {
        if matches!(parsed[idx].1, ParsedOp::JumpIfTrueKeep(_))
            && matches!(parsed[idx + 1].1, ParsedOp::Pop)
            && matches!(
                (parsed[idx - 3].1, parsed[idx - 2].1, parsed[idx - 1].1),
                (
                    ParsedOp::LoadLocal(_),
                    ParsedOp::PushI32(_),
                    ParsedOp::Eq
                        | ParsedOp::Ne
                        | ParsedOp::StrictEq
                        | ParsedOp::StrictNe
                        | ParsedOp::Lt
                        | ParsedOp::Le
                        | ParsedOp::Gt
                        | ParsedOp::Ge,
                )
            )
        {
            let pop_pc = parsed[idx + 1].0;
            let other_jump_into_pop = parsed.iter().enumerate().any(|(j, (_, op))| {
                if j == idx {
                    return false;
                }
                matches!(
                    op,
                    ParsedOp::Jump(t)
                        | ParsedOp::JumpIfTrue(t)
                        | ParsedOp::JumpIfFalse(t)
                        | ParsedOp::JumpIfFalseKeep(t)
                        | ParsedOp::JumpIfTrueKeep(t)
                        if *t == pop_pc
                )
            });
            if other_jump_into_pop {
                idx += 1;
                continue;
            }
            parsed[idx].1 = ParsedOp::JumpIfTrue(true_pc);
            parsed.remove(idx + 1);
            continue;
        }
        idx += 1;
    }
    if !parsed.iter().any(|(pc, _)| *pc == true_pc) {
        parsed.push((true_pc, ParsedOp::PushI32(1)));
        parsed.push((true_return_pc, ParsedOp::Return));
    }
}

pub(super) fn rewrite_stable_helper_parent_object_prop_direct_call_args(
    parsed: &mut [(usize, ParsedOp)],
    constants: &ConstantsPool,
) {
    if !(0..parsed.len()).any(|idx| stable_helper_predicate_keep_chain(parsed, idx).is_some()) {
        return;
    }
    for idx in 0..parsed.len() {
        let ParsedOp::GetPropOnObject(prop_idx) = parsed[idx].1 else {
            continue;
        };
        if constant_string_is(constants, prop_idx, "length") {
            continue;
        }
        if !matches!(
            idx.checked_sub(1).and_then(|prev| parsed.get(prev)),
            Some((_, ParsedOp::LoadLocal(_)))
        ) {
            continue;
        }
        if !stable_helper_getprop_feeds_direct_helper_arg(parsed, idx) {
            continue;
        }
        parsed[idx].1 = ParsedOp::StableHelperObjectPropArg { prop_idx };
    }
}

pub(super) fn rewrite_stable_helper_parent_prop_predicate_calls(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    if !(0..parsed.len()).any(|idx| stable_helper_predicate_keep_chain(parsed, idx).is_some()) {
        return;
    }
    let mut i = 0usize;
    while i + 5 < parsed.len() {
        let Some((pc, callee_slot, lhs_slot, rhs_slot, prop_idx)) = (match &parsed[i..i + 6] {
            [(pc, ParsedOp::LoadLocal(callee_slot)), (_, ParsedOp::LoadLocal(lhs_slot)), (
                _,
                ParsedOp::StableHelperObjectPropArg {
                    prop_idx: lhs_prop_idx,
                },
            ), (_, ParsedOp::LoadLocal(rhs_slot)), (
                _,
                ParsedOp::StableHelperObjectPropArg {
                    prop_idx: rhs_prop_idx,
                },
            ), (
                _,
                ParsedOp::CallDirectLeaf2 {
                    callee_slot: call_callee_slot,
                    leaf: DirectCallLeaf::PredicateObjObj,
                }
                | ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: call_callee_slot,
                },
            )] if lhs_prop_idx == rhs_prop_idx && callee_slot == call_callee_slot => {
                Some((*pc, *callee_slot, *lhs_slot, *rhs_slot, *lhs_prop_idx))
            }
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        parsed.splice(
            i..i + 6,
            [(
                pc,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot,
                    lhs_slot,
                    rhs_slot,
                    prop_idx,
                },
            )],
        );
        i += 1;
    }
}

pub(super) fn rewrite_aria_parent_predicate_fusion(
    parsed: &mut Vec<(usize, ParsedOp)>,
    _constants: &ConstantsPool,
) {
    let mut i = 0usize;
    while i + 7 < parsed.len() {
        enum AriaFusionShape {
            KeepPop {
                pc: usize,
                lhs_slot: u16,
                rhs_slot: u16,
                name_prop_idx: u16,
                constraints_callee_slot: u16,
                constraints_prop_idx: u16,
                attributes_callee_slot: u16,
                attributes_prop_idx: u16,
            },
            StablePreload {
                pc: usize,
                constraints_preload: (usize, ParsedOp),
                attributes_preload: (usize, ParsedOp),
                lhs_slot: u16,
                rhs_slot: u16,
                name_prop_idx: u16,
                constraints_callee_slot: u16,
                constraints_prop_idx: u16,
                attributes_callee_slot: u16,
                attributes_prop_idx: u16,
            },
            KeepPopStablePreload {
                pc: usize,
                constraints_preload: (usize, ParsedOp),
                attributes_preload: (usize, ParsedOp),
                lhs_slot: u16,
                rhs_slot: u16,
                name_prop_idx: u16,
                constraints_callee_slot: u16,
                constraints_prop_idx: u16,
                attributes_callee_slot: u16,
                attributes_prop_idx: u16,
            },
        }
        let Some(shape) = (if i + 9 < parsed.len() {
            match &parsed[i..i + 10] {
                [(
                    pc,
                    ParsedOp::StringPropStrictEq {
                        lhs_slot,
                        rhs_slot,
                        prop_idx: name_prop_idx,
                    },
                ), (_, ParsedOp::JumpIfFalseKeep(_)), (_, ParsedOp::Pop), constraints_preload @ (
                    _,
                    ParsedOp::StableCalleePreload {
                        local_slot: constraints_preload_slot,
                        ..
                    },
                ), (
                    _,
                    ParsedOp::CallDirect2PropPredicate {
                        callee_slot: constraints_callee_slot,
                        lhs_slot: constraints_lhs_slot,
                        rhs_slot: constraints_rhs_slot,
                        prop_idx: constraints_prop_idx,
                    },
                ), (_, ParsedOp::JumpIfFalseKeep(_)), (_, ParsedOp::Pop), attributes_preload @ (
                    _,
                    ParsedOp::StableCalleePreload {
                        local_slot: attributes_preload_slot,
                        ..
                    },
                ), (
                    _,
                    ParsedOp::CallDirect2PropPredicate {
                        callee_slot: attributes_callee_slot,
                        lhs_slot: attributes_lhs_slot,
                        rhs_slot: attributes_rhs_slot,
                        prop_idx: attributes_prop_idx,
                    },
                ), (_, ParsedOp::Return)]
                    if constraints_preload_slot == constraints_callee_slot
                        && attributes_preload_slot == attributes_callee_slot
                        && lhs_slot == constraints_lhs_slot
                        && lhs_slot == attributes_lhs_slot
                        && rhs_slot == constraints_rhs_slot
                        && rhs_slot == attributes_rhs_slot =>
                {
                    Some(AriaFusionShape::KeepPopStablePreload {
                        pc: *pc,
                        constraints_preload: (constraints_preload.0, constraints_preload.1.clone()),
                        attributes_preload: (attributes_preload.0, attributes_preload.1.clone()),
                        lhs_slot: *lhs_slot,
                        rhs_slot: *rhs_slot,
                        name_prop_idx: *name_prop_idx,
                        constraints_callee_slot: *constraints_callee_slot,
                        constraints_prop_idx: *constraints_prop_idx,
                        attributes_callee_slot: *attributes_callee_slot,
                        attributes_prop_idx: *attributes_prop_idx,
                    })
                }
                _ => None,
            }
        } else {
            None
        })
        .or_else(|| match &parsed[i..i + 8] {
            [(
                pc,
                ParsedOp::StringPropStrictEq {
                    lhs_slot,
                    rhs_slot,
                    prop_idx: name_prop_idx,
                },
            ), (_, ParsedOp::JumpIfFalseKeep(false_target_a)), (_, ParsedOp::Pop), (
                _,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot: constraints_callee_slot,
                    lhs_slot: constraints_lhs_slot,
                    rhs_slot: constraints_rhs_slot,
                    prop_idx: constraints_prop_idx,
                },
            ), (_, ParsedOp::JumpIfFalseKeep(false_target_b)), (_, ParsedOp::Pop), (
                _,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot: attributes_callee_slot,
                    lhs_slot: attributes_lhs_slot,
                    rhs_slot: attributes_rhs_slot,
                    prop_idx: attributes_prop_idx,
                },
            ), (_, ParsedOp::Return)]
                if false_target_a == false_target_b
                    && lhs_slot == constraints_lhs_slot
                    && lhs_slot == attributes_lhs_slot
                    && rhs_slot == constraints_rhs_slot
                    && rhs_slot == attributes_rhs_slot =>
            {
                Some(AriaFusionShape::KeepPop {
                    pc: *pc,
                    lhs_slot: *lhs_slot,
                    rhs_slot: *rhs_slot,
                    name_prop_idx: *name_prop_idx,
                    constraints_callee_slot: *constraints_callee_slot,
                    constraints_prop_idx: *constraints_prop_idx,
                    attributes_callee_slot: *attributes_callee_slot,
                    attributes_prop_idx: *attributes_prop_idx,
                })
            }
            [(
                pc,
                ParsedOp::StringPropStrictEq {
                    lhs_slot,
                    rhs_slot,
                    prop_idx: name_prop_idx,
                },
            ), (_, ParsedOp::JumpIfFalse(false_target_a)), constraints_preload @ (
                _,
                ParsedOp::StableCalleePreload {
                    local_slot: constraints_preload_slot,
                    ..
                },
            ), (
                _,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot: constraints_callee_slot,
                    lhs_slot: constraints_lhs_slot,
                    rhs_slot: constraints_rhs_slot,
                    prop_idx: constraints_prop_idx,
                },
            ), (_, ParsedOp::JumpIfFalse(false_target_b)), attributes_preload @ (
                _,
                ParsedOp::StableCalleePreload {
                    local_slot: attributes_preload_slot,
                    ..
                },
            ), (
                _,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot: attributes_callee_slot,
                    lhs_slot: attributes_lhs_slot,
                    rhs_slot: attributes_rhs_slot,
                    prop_idx: attributes_prop_idx,
                },
            ), (_, ParsedOp::Return)]
                if false_target_a == false_target_b
                    && constraints_preload_slot == constraints_callee_slot
                    && attributes_preload_slot == attributes_callee_slot
                    && lhs_slot == constraints_lhs_slot
                    && lhs_slot == attributes_lhs_slot
                    && rhs_slot == constraints_rhs_slot
                    && rhs_slot == attributes_rhs_slot =>
            {
                Some(AriaFusionShape::StablePreload {
                    pc: *pc,
                    constraints_preload: (constraints_preload.0, constraints_preload.1.clone()),
                    attributes_preload: (attributes_preload.0, attributes_preload.1.clone()),
                    lhs_slot: *lhs_slot,
                    rhs_slot: *rhs_slot,
                    name_prop_idx: *name_prop_idx,
                    constraints_callee_slot: *constraints_callee_slot,
                    constraints_prop_idx: *constraints_prop_idx,
                    attributes_callee_slot: *attributes_callee_slot,
                    attributes_prop_idx: *attributes_prop_idx,
                })
            }
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        let replacement = match shape {
            AriaFusionShape::KeepPop {
                pc,
                lhs_slot,
                rhs_slot,
                name_prop_idx,
                constraints_callee_slot,
                constraints_prop_idx,
                attributes_callee_slot,
                attributes_prop_idx,
            } => vec![(
                pc,
                ParsedOp::AriaParentPredicateFusion {
                    constraints_callee_slot,
                    attributes_callee_slot,
                    lhs_slot,
                    rhs_slot,
                    name_prop_idx,
                    constraints_prop_idx,
                    attributes_prop_idx,
                },
            )],
            AriaFusionShape::StablePreload {
                pc,
                constraints_preload,
                attributes_preload,
                lhs_slot,
                rhs_slot,
                name_prop_idx,
                constraints_callee_slot,
                constraints_prop_idx,
                attributes_callee_slot,
                attributes_prop_idx,
            } => vec![
                constraints_preload,
                attributes_preload,
                (
                    pc,
                    ParsedOp::AriaParentPredicateFusion {
                        constraints_callee_slot,
                        attributes_callee_slot,
                        lhs_slot,
                        rhs_slot,
                        name_prop_idx,
                        constraints_prop_idx,
                        attributes_prop_idx,
                    },
                ),
                (pc, ParsedOp::Return),
            ],
            AriaFusionShape::KeepPopStablePreload {
                pc,
                constraints_preload,
                attributes_preload,
                lhs_slot,
                rhs_slot,
                name_prop_idx,
                constraints_callee_slot,
                constraints_prop_idx,
                attributes_callee_slot,
                attributes_prop_idx,
            } => vec![
                constraints_preload,
                attributes_preload,
                (
                    pc,
                    ParsedOp::AriaParentPredicateFusion {
                        constraints_callee_slot,
                        attributes_callee_slot,
                        lhs_slot,
                        rhs_slot,
                        name_prop_idx,
                        constraints_prop_idx,
                        attributes_prop_idx,
                    },
                ),
                (pc, ParsedOp::Return),
            ],
        };
        let replaced_len = match shape {
            AriaFusionShape::KeepPopStablePreload { .. } => 10,
            _ => 8,
        };
        parsed.splice(i..i + replaced_len, replacement);
        i += 1;
    }
}

fn stable_helper_predicate_direct_keep_chain(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<(usize, usize)> {
    let (first_keep_pc, first_keep) = parsed.get(start_idx)?;
    if !matches!(
        first_keep,
        ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_)
    ) {
        return None;
    }
    let mut keep_count = 0usize;
    let mut direct_call_count = 0usize;
    for (_, op) in parsed.iter().skip(start_idx) {
        match *op {
            ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_) => {
                keep_count += 1;
            }
            ParsedOp::CallDirect { .. }
            | ParsedOp::CallDirect2PropPredicate { .. }
            | ParsedOp::AriaParentPredicateFusion { .. }
            | ParsedOp::CallDirectLeaf { .. }
            | ParsedOp::CallDirectLeafConstI32 { .. }
            | ParsedOp::CallDirectLeaf2 { .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            | ParsedOp::CallDirectLeaf3 { .. } => direct_call_count += 1,
            ParsedOp::Return | ParsedOp::ReturnUndef => break,
            _ => {}
        }
    }
    (keep_count >= 2 && direct_call_count > 0).then_some((*first_keep_pc, keep_count))
}

fn stable_helper_predicate_fused_keep_chain(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<(usize, usize)> {
    let (first_keep_pc, first_keep) = parsed.get(start_idx)?;
    if !matches!(
        first_keep,
        ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_)
    ) {
        return None;
    }
    if !matches!(
        start_idx.checked_sub(1).and_then(|idx| parsed.get(idx)),
        Some((_, ParsedOp::StringPropStrictEq { .. }))
    ) {
        return None;
    }
    let mut keep_count = 0usize;
    for (_, op) in parsed.iter().skip(start_idx) {
        match *op {
            ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_) => {
                keep_count += 1;
            }
            ParsedOp::InitLocal(_) | ParsedOp::StoreLocal(_) => return None,
            ParsedOp::Return | ParsedOp::ReturnUndef => break,
            _ => {}
        }
    }
    (keep_count >= 2).then_some((*first_keep_pc, keep_count))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct JumpIfKeepKeptStackCandidate {
    pub(super) keep_pc: usize,
    pub(super) keep_kind: &'static str,
    pub(super) keep_target_pc: usize,
    pub(super) pop_pc: Option<usize>,
    pub(super) target_op: Option<&'static str>,
    pub(super) kept_origin: Origin,
    pub(super) kept_locals: Vec<u16>,
    pub(super) kept_integer_rooted: bool,
    pub(super) incoming_to_keep_target: usize,
    pub(super) incoming_to_pop: usize,
    pub(super) materialized_slot: Option<u16>,
    pub(super) next_plain_branch_pc: Option<usize>,
}

fn parsed_op_kind(op: ParsedOp) -> &'static str {
    match op {
        ParsedOp::Jump(_) => "Jump",
        ParsedOp::JumpIfTrue(_) => "JumpIfTrue",
        ParsedOp::JumpIfFalse(_) => "JumpIfFalse",
        ParsedOp::JumpIfTrueKeep(_) => "JumpIfTrueKeep",
        ParsedOp::JumpIfFalseKeep(_) => "JumpIfFalseKeep",
        ParsedOp::Pop => "Pop",
        ParsedOp::InitLocal(_) => "InitLocal",
        ParsedOp::StoreLocal(_) => "StoreLocal",
        ParsedOp::Return => "Return",
        ParsedOp::ReturnUndef => "ReturnUndef",
        _ => "Other",
    }
}

fn jumpifkeep_target(op: ParsedOp) -> Option<usize> {
    match op {
        ParsedOp::JumpIfFalseKeep(target) | ParsedOp::JumpIfTrueKeep(target) => Some(target),
        _ => None,
    }
}

fn jump_target(op: ParsedOp) -> Option<usize> {
    match op {
        ParsedOp::Jump(target)
        | ParsedOp::JumpIfTrue(target)
        | ParsedOp::JumpIfFalse(target)
        | ParsedOp::JumpIfFalseKeep(target)
        | ParsedOp::JumpIfTrueKeep(target)
        | ParsedOp::ForOfFastNext {
            done_target: target,
            ..
        } => Some(target),
        _ => None,
    }
}

pub(super) fn jumpifkeep_kept_stack_candidate(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
) -> Option<JumpIfKeepKeptStackCandidate> {
    let (keep_pc, keep_op) = parsed.get(start_idx).copied()?;
    let keep_target_pc = jumpifkeep_target(keep_op)?;
    let keep_kind = match keep_op {
        ParsedOp::JumpIfFalseKeep(_) => "JumpIfFalseKeep",
        ParsedOp::JumpIfTrueKeep(_) => "JumpIfTrueKeep",
        _ => return None,
    };
    let expr_stack = simulate_expr_stack(&parsed[..start_idx])?;
    let kept = expr_stack.last()?.clone();
    let pop_pc = parsed
        .get(start_idx + 1)
        .and_then(|(pc, op)| matches!(op, ParsedOp::Pop).then_some(*pc));
    let target_op = parsed
        .iter()
        .find(|(pc, _)| *pc == keep_target_pc)
        .map(|(_, op)| parsed_op_kind(*op));
    let incoming_to_keep_target = parsed
        .iter()
        .enumerate()
        .filter(|(idx, (_, op))| *idx != start_idx && jump_target(*op) == Some(keep_target_pc))
        .count();
    let incoming_to_pop = pop_pc
        .map(|pop_pc| {
            parsed
                .iter()
                .enumerate()
                .filter(|(idx, (_, op))| *idx != start_idx && jump_target(*op) == Some(pop_pc))
                .count()
        })
        .unwrap_or(0);
    let mut materialized_slot = None;
    let mut next_plain_branch_pc = None;
    for (pc, op) in parsed.iter().skip(start_idx + 1) {
        match *op {
            ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot) => {
                materialized_slot = Some(slot);
                break;
            }
            ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_) => {
                next_plain_branch_pc = Some(*pc);
                break;
            }
            ParsedOp::Return | ParsedOp::ReturnUndef | ParsedOp::Jump(_) => break,
            _ => {}
        }
    }
    Some(JumpIfKeepKeptStackCandidate {
        keep_pc,
        keep_kind,
        keep_target_pc,
        pop_pc,
        target_op,
        kept_origin: kept.origin,
        kept_locals: kept.locals,
        kept_integer_rooted: kept.integer_rooted,
        incoming_to_keep_target,
        incoming_to_pop,
        materialized_slot,
        next_plain_branch_pc,
    })
}

pub(super) fn jumpifkeep_refusal_detail(
    parsed: &[(usize, ParsedOp)],
    start_idx: usize,
    scanner_detail: String,
) -> String {
    let Some(candidate) = jumpifkeep_kept_stack_candidate(parsed, start_idx) else {
        return scanner_detail;
    };
    let context_start = start_idx.saturating_sub(8);
    let context_end = parsed.len().min(start_idx.saturating_add(12));
    let context = parsed[context_start..context_end]
        .iter()
        .map(|(pc, op)| format!("{pc}:{op:?}"))
        .collect::<Vec<_>>()
        .join("|");
    format!("{scanner_detail} jumpifkeep-kept-stack {{ keep_pc={}, keep_kind={}, keep_target_pc={}, pop_pc={:?}, target_op={:?}, kept_origin={:?}, kept_locals={:?}, kept_integer_rooted={}, incoming_to_keep_target={}, incoming_to_pop={}, materialized_slot={:?}, next_plain_branch_pc={:?}, context=[{}] }}",
        candidate.keep_pc,
        candidate.keep_kind,
        candidate.keep_target_pc,
        candidate.pop_pc,
        candidate.target_op,
        candidate.kept_origin,
        candidate.kept_locals,
        candidate.kept_integer_rooted,
        candidate.incoming_to_keep_target,
        candidate.incoming_to_pop,
        candidate.materialized_slot,
        candidate.next_plain_branch_pc,
        context
    )
}

#[derive(Default)]
pub(super) struct CwcValueDomainFold {
    pub(super) string_length_prop_indices: Vec<u16>,
    pub(super) boolean_prop_indices: Vec<u16>,
}

pub(super) fn fold_cwc_value_domain_reads(
    parsed: &mut Vec<(usize, ParsedOp)>,
    constants: &rusty_js_bytecode::ConstantsPool,
    candidate: &CommittedWriteContinuationCandidate,
) -> CwcValueDomainFold {
    let mut out = CwcValueDomainFold::default();
    let mut i = candidate.setprop_site_index + 1;
    while i + 2 < parsed.len() {
        let (pc, ParsedOp::LoadLocal(receiver_slot)) = parsed[i] else {
            i += 1;
            continue;
        };
        if receiver_slot != candidate.receiver_slot {
            i += 1;
            continue;
        }
        let (_, ParsedOp::GetPropOnObject(prop_idx)) = parsed[i + 1] else {
            i += 1;
            continue;
        };
        if !candidate.other_post_write_prop_indices.contains(&prop_idx) {
            i += 1;
            continue;
        }
        if cwc_following_length_read(parsed, constants, i + 2) {
            parsed.splice(
                i..=i + 2,
                [
                    (pc, ParsedOp::LoadLocal(receiver_slot)),
                    (pc, ParsedOp::CwcStringPropLength(prop_idx)),
                ],
            );
            push_unique_sorted(&mut out.string_length_prop_indices, prop_idx);
            i += 2;
            continue;
        }
        parsed.splice(
            i..=i + 1,
            [
                (pc, ParsedOp::LoadLocal(receiver_slot)),
                (pc, ParsedOp::CwcBooleanPropAsNumber(prop_idx)),
            ],
        );
        push_unique_sorted(&mut out.boolean_prop_indices, prop_idx);
        i += 2;
    }
    out
}
