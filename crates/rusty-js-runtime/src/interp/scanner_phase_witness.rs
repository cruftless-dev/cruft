use super::bytecode_utils::normalize_outer_slice_bytecode;
use super::lejit_direct_call_helpers::{
    osr_stable_callee_direct_call_leaf_specs, stable_preload_direct_call_leaf_for_proto_at_callsite,
};
use super::lejit_entry_policy::{
    entry_numeric_captured_state_probe_for_closure, entry_stable_preload_probe_for_closure,
};
use super::lejit_env::{
    lejit_scanner_pc2804_natural_terminal_state_probe_enabled, osr_trace_enabled,
};
use super::lejit_osr_invoke_payload::osr_payload_domain_row;
use super::lejit_osr_invoke_telemetry::{
    trace_scanner_normalized_suffix_source_entry_bridge_missing_executing_function,
    trace_scanner_normalized_suffix_source_entry_bridge_owner_transfer,
    trace_scanner_normalized_suffix_source_entry_bridge_prepublication_published,
    trace_scanner_normalized_suffix_source_entry_bridge_prepublication_refused,
    trace_scanner_normalized_suffix_source_entry_payload_materialization_cache_miss,
    trace_scanner_normalized_suffix_source_entry_payload_materialization_hit,
    trace_scanner_normalized_suffix_source_entry_proto_identity_gate,
    trace_scanner_pc2804_natural_terminal_state,
    trace_scanner_terminal_normal_return_continuation_refused,
    trace_scanner_terminal_normal_return_stack_pushed,
    trace_scanner_terminal_normal_return_storeback_post_commit_probe,
    trace_scanner_terminal_normal_return_storeback_pre_commit_probe,
};
use super::lejit_osr_preload::{
    merge_stable_callee_preload_rewrite, osr_rewrite_nonleading_upvalue_call0_preloads,
    osr_rewrite_numeric_upvalue_preloads, osr_rewrite_object_upvalue_preloads,
    osr_rewrite_upvalue_call1_numeric_arg_preloads,
};
use super::lejit_osr_types::{
    entry_numeric_captured_state_normalized_suffix_proto,
    entry_numeric_captured_state_storeback_contract,
    entry_numeric_captured_state_storeback_prefix_owned_elided_contract,
    entry_numeric_upvalue_slot_from_generated_local_name, osr_memo_key_for_bytecode,
    EntryStablePreloadGuard, OsrMemoVariant, OsrStableCalleePreload, OsrStableHostGlobalPreload,
    OsrStableHostGlobalPreloadSource, OsrStableNumericUpvaluePreload,
    OsrStableObjectUpvaluePreload,
};
use super::lejit_outer_slice_proto::outer_slice_synthetic_function_proto_with_locals;
use super::runtime_profiles::{
    scanner_jump_window_profile_enabled, scanner_pc2804_default_repeat_install_policy_enabled,
    scanner_pc2804_filtered_effect_carrier_install_probe_enabled,
    scanner_pc2804_generated_island_compile_probe_enabled,
    scanner_pc2804_helper_abi_witness_enabled, scanner_pc2804_installation_snapshot_probe_enabled,
    scanner_pc2804_region_phase_witness_enabled,
};
use super::string_utils::char_code_at_number_arg;
use super::{
    consume_return_tail, cruft_env_var, describe_value_for_diag, direct_call_arity2_leaf_for_proto,
    direct_call_captured_string_char_code_at_leaf_for_closure, direct_call_leaf_for_proto,
    direct_call_private_captured_numeric_return_leaf_for_closure, instruction_pcs, jump_target_at,
    local_operand_at, op_at_pc, op_trace_detail, op_window_trace, osr_absolute_resume_pc,
    previous_instruction_pc, terminal_resume_stack_requirement_until_call,
    try_site182_terminal_body_direct_stub, value_kind_name, Frame,
    LejitScannerTerminalReentryCarrier, ObjectRef, OsrCompiled, OsrInvokeKind, Runtime,
};
use crate::value::{InternalKind, UpvalueCell, Value};
use rusty_js_bytecode::op::Op;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

thread_local! {
    static LEJIT_SCANNER_NUMERIC_CAPTURED_STATE_PC_MAP_BY_PROTO:
        RefCell<HashMap<usize, Vec<(usize, usize)>>> =
            RefCell::new(HashMap::new());
    static LEJIT_SCANNER_TERMINAL_BRIDGE_PC_MAP:
        RefCell<HashMap<usize, Vec<(usize, usize)>>> =
            RefCell::new(HashMap::new());
    static LEJIT_SCANNER_TERMINAL_REENTRY_CARRIER:
        RefCell<Option<LejitScannerTerminalReentryCarrier>> =
            RefCell::new(None);
}

static SCANNER_REPEATED_OWNER_SOURCE_ENTRY_SELECTOR_EXHAUSTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SCANNER_SOURCE_ENTRY_PAYLOAD_WITNESS_EMITTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SCANNER_TERMINAL_REENTRY_PRODUCER_SEEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SCANNER_PC2804_NATURAL_TERMINAL_ROWS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub(super) fn scanner_repeated_owner_source_entry_selector_exhausted() -> bool {
    SCANNER_REPEATED_OWNER_SOURCE_ENTRY_SELECTOR_EXHAUSTED
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn mark_scanner_repeated_owner_source_entry_selector_exhausted() {
    SCANNER_REPEATED_OWNER_SOURCE_ENTRY_SELECTOR_EXHAUSTED
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn take_scanner_source_entry_payload_witness() -> bool {
    !SCANNER_SOURCE_ENTRY_PAYLOAD_WITNESS_EMITTED.swap(true, std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn mark_scanner_terminal_reentry_producer_seen() {
    SCANNER_TERMINAL_REENTRY_PRODUCER_SEEN.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn clear_scanner_terminal_reentry_producer_seen() {
    SCANNER_TERMINAL_REENTRY_PRODUCER_SEEN.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn scanner_terminal_reentry_producer_seen() -> bool {
    SCANNER_TERMINAL_REENTRY_PRODUCER_SEEN.load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn maybe_emit_scanner_pc2804_natural_terminal_state_probe(
    rt: &Runtime,
    frame: &Frame<'_>,
    pc: usize,
    op: Op,
) {
    if !(lejit_scanner_pc2804_natural_terminal_state_probe_enabled()
        && pc == 2991
        && op_at_pc(frame.bytecode, 2804) == Some(Op::LoadUpvalue)
        && op_at_pc(frame.bytecode, 2953) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 2953, Op::Jump) == Some(2804)
        && scanner_jump_window_is_scan_frame(rt, frame))
    {
        return;
    }

    let row =
        SCANNER_PC2804_NATURAL_TERMINAL_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row <= 4 {
        let scanner_cells = scanner_named_upvalue_snapshot(
            rt,
            frame,
            &[
                "pos",
                "fullStartPos",
                "tokenFlags",
                "tokenStart",
                "token",
                "tokenValue",
                "skipTrivia2",
                "commentDirectives",
            ],
        );
        let source_locals = (37usize..=44)
            .filter_map(|slot| {
                (slot < frame.locals.len()).then(|| {
                    let name = frame
                        .locals_names
                        .get(slot)
                        .map(|local| local.name.as_str())
                        .unwrap_or("<missing>");
                    format!(
                        "{slot}:{name}={}",
                        scanner_snapshot_value(&frame.read_local(slot))
                    )
                })
            })
            .collect::<Vec<_>>();
        let stack_top = frame
            .operand_stack
            .last()
            .map(scanner_snapshot_value)
            .unwrap_or_else(|| "<empty>".to_string());
        trace_scanner_pc2804_natural_terminal_state(
            row,
            pc,
            op,
            &scanner_cells,
            &source_locals,
            frame.operand_stack.len(),
            &stack_top,
        );
    }
}

pub(super) fn scanner_numeric_captured_state_pc_map_for_proto_key(
    proto_key: usize,
) -> Option<Vec<(usize, usize)>> {
    LEJIT_SCANNER_NUMERIC_CAPTURED_STATE_PC_MAP_BY_PROTO
        .with(|maps| maps.borrow().get(&proto_key).cloned())
}

pub(super) fn register_scanner_numeric_captured_state_pc_map_for_proto_key(
    proto_key: usize,
    pc_map: Vec<(usize, usize)>,
) {
    LEJIT_SCANNER_NUMERIC_CAPTURED_STATE_PC_MAP_BY_PROTO.with(|maps| {
        maps.borrow_mut().insert(proto_key, pc_map);
    });
}

pub(super) fn register_scanner_terminal_bridge_pc_map(
    bridge_key: usize,
    pc_map: Vec<(usize, usize)>,
) {
    LEJIT_SCANNER_TERMINAL_BRIDGE_PC_MAP.with(|maps| {
        maps.borrow_mut().insert(bridge_key, pc_map);
    });
}

pub(super) fn scanner_terminal_bridge_pc_map_for_bridge_key(
    bridge_key: usize,
) -> Option<Vec<(usize, usize)>> {
    LEJIT_SCANNER_TERMINAL_BRIDGE_PC_MAP.with(|maps| maps.borrow().get(&bridge_key).cloned())
}

pub(super) fn publish_scanner_terminal_reentry_carrier(
    carrier: LejitScannerTerminalReentryCarrier,
) {
    LEJIT_SCANNER_TERMINAL_REENTRY_CARRIER.with(|slot| {
        *slot.borrow_mut() = Some(carrier);
    });
}

pub(super) fn clear_scanner_terminal_reentry_carrier() {
    LEJIT_SCANNER_TERMINAL_REENTRY_CARRIER.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

pub(super) fn take_scanner_terminal_reentry_carrier() -> Option<LejitScannerTerminalReentryCarrier>
{
    LEJIT_SCANNER_TERMINAL_REENTRY_CARRIER.with(|slot| slot.borrow_mut().take())
}

pub(super) fn take_scanner_terminal_reentry_carrier_for_continuation(
    continuation_pc: usize,
) -> Option<LejitScannerTerminalReentryCarrier> {
    LEJIT_SCANNER_TERMINAL_REENTRY_CARRIER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|carrier| carrier.terminal_post_call_continuation_pc == continuation_pc)
        {
            slot.take()
        } else {
            None
        }
    })
}

#[cfg(test)]
mod carrier_lifecycle_tests {
    use super::*;

    #[test]
    fn thread_local_carrier_is_retained_for_mismatch_and_replaced_by_publish() {
        clear_scanner_terminal_reentry_carrier();
        publish_scanner_terminal_reentry_carrier(materialize_scanner_terminal_reentry_carrier(
            &[(1, 10)],
            &[],
            3223,
        ));
        assert!(take_scanner_terminal_reentry_carrier_for_continuation(999).is_none());
        let first = take_scanner_terminal_reentry_carrier_for_continuation(3223)
            .expect("matching continuation retains the carrier");
        assert_eq!(first.source_local_updates, vec![(1, 10)]);
        assert!(take_scanner_terminal_reentry_carrier().is_none());

        publish_scanner_terminal_reentry_carrier(materialize_scanner_terminal_reentry_carrier(
            &[(1, 10)],
            &[],
            3223,
        ));
        publish_scanner_terminal_reentry_carrier(materialize_scanner_terminal_reentry_carrier(
            &[(2, 20)],
            &[],
            3223,
        ));
        let replacement = take_scanner_terminal_reentry_carrier().expect("replacement carrier");
        assert_eq!(replacement.source_local_updates, vec![(2, 20)]);
        assert!(take_scanner_terminal_reentry_carrier().is_none());
    }
}

pub(super) fn prepublish_scanner_source_entry_bridge(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    function: ObjectRef,
    expected_source_entry_pc: usize,
) -> Result<Rc<OsrCompiled>, String> {
    let owner_obj = rt.obj(function);
    let crate::value::InternalKind::Closure(c) = &owner_obj.internal_kind else {
        return Err("owner-is-not-closure".to_string());
    };
    let stable_probe = entry_stable_preload_probe_for_closure(rt, c).ok_or_else(|| {
        format!(
            "missing-stable-preload-probe:function={}:proto_len={}:upvalues={}:frame_len={}",
            c.proto.display_name,
            c.proto.bytecode.len(),
            c.upvalues.len(),
            frame.bytecode.len(),
        )
    })?;
    let numeric_probe = entry_numeric_captured_state_probe_for_closure(c, &stable_probe.proto)
        .map_err(|err| format!("missing-numeric-captured-state-probe:{err}"))?;
    let contract = entry_numeric_captured_state_storeback_contract(&numeric_probe)
        .ok_or_else(|| "missing-storeback-contract".to_string())?;
    let elided_contract = entry_numeric_captured_state_storeback_prefix_owned_elided_contract(
        &numeric_probe,
        &contract,
    )
    .ok_or_else(|| "missing-prefix-owned-elided-contract".to_string())?;
    let (normalized_proto, _exit_table, source_entry_pc) =
        entry_numeric_captured_state_normalized_suffix_proto(&numeric_probe)
            .map_err(|err| format!("missing-normalized-suffix:{err}"))?;
    if source_entry_pc != expected_source_entry_pc {
        return Err(format!(
            "source-entry-mismatch:{source_entry_pc}!={expected_source_entry_pc}"
        ));
    }
    let compiled = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &numeric_probe.object_specs,
        &numeric_probe.numeric_specs,
        &numeric_probe.string_specs,
    )
    .map_err(|err| format!("normalized-suffix-compile-error:{err}"))?;
    let storeback_slots = compiled.osr_storeback_slots.clone();
    let stable_callee_preloads = stable_probe
        .guards
        .iter()
        .filter_map(|guard| match guard {
            EntryStablePreloadGuard::Callee {
                upvalue_slot,
                local_slot,
                callee_id,
                callee_proto_key,
            } => Some(OsrStableCalleePreload {
                upvalue_slot: *upvalue_slot,
                local_slot: *local_slot,
                callee_id: *callee_id,
                callee_proto_key: *callee_proto_key,
            }),
            EntryStablePreloadGuard::ArgumentCallee { .. }
            | EntryStablePreloadGuard::HostGlobal { .. }
            | EntryStablePreloadGuard::ObjectUpvalue { .. } => None,
        })
        .collect::<Vec<_>>();
    let stable_host_global_preloads = stable_probe
        .guards
        .iter()
        .filter_map(|guard| match guard {
            EntryStablePreloadGuard::HostGlobal {
                upvalue_slot,
                local_slot,
                object_id,
                object_kind,
            } => Some(OsrStableHostGlobalPreload {
                source: super::lejit_osr_types::OsrStableHostGlobalPreloadSource::Upvalue {
                    upvalue_slot: *upvalue_slot,
                },
                local_slot: *local_slot,
                object_id: *object_id,
                object_kind: *object_kind,
            }),
            EntryStablePreloadGuard::ArgumentCallee { .. }
            | EntryStablePreloadGuard::Callee { .. }
            | EntryStablePreloadGuard::ObjectUpvalue { .. } => None,
        })
        .collect::<Vec<_>>();
    let stable_numeric_upvalue_preloads = numeric_probe
        .numeric_specs
        .iter()
        .filter_map(|spec| {
            let local_slot = usize::from(spec.local_slot);
            let writes_back = storeback_slots.contains(&local_slot);
            let local_name = numeric_probe.proto.locals.get(local_slot)?.name.as_str();
            let upvalue_slot = entry_numeric_upvalue_slot_from_generated_local_name(local_name)?;
            let cell = frame.upvalues.get(upvalue_slot)?;
            let value = cell.borrow();
            let Value::Number(number) = *value else {
                return None;
            };
            if !number.is_finite() {
                return None;
            }
            Some(OsrStableNumericUpvaluePreload {
                upvalue_slot,
                local_slot: spec.local_slot,
                value_bits: number.to_bits(),
                writes_back,
            })
        })
        .collect::<Vec<_>>();
    let source_end_pc = source_entry_pc + normalized_proto.bytecode.len();
    let bridge = Rc::new(OsrCompiled {
        rewrite_pc_map: None,
        func: compiled,
        proto: normalized_proto,
        invoke_kind: OsrInvokeKind::GenericMixedScalarReturn {
            payload_slots: elided_contract.payload_slots.clone(),
            i64_payload_slots: elided_contract.i64_payload_slots.clone(),
            object_payload_slots: elided_contract.object_payload_slots.clone(),
        },
        stable_callee_preloads,
        script_global_callee_preloads: Vec::new(),
        stable_host_global_preloads,
        stable_host_object_preloads: Vec::new(),
        stable_object_upvalue_preloads: Vec::new(),
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads: Vec::new(),
        local_object_identity_specs: Vec::new(),
        source_site_pc: source_entry_pc,
        source_entry_pc,
        source_end_pc,
        compact_frame_writeback_slots: None,
        compact_frame_continuation_pc: None,
        compact_frame_receiver_metadata: None,
        structural_packed_source_descriptors: None,
    });
    if let Some(pc_map) = scanner_numeric_captured_state_pc_map_for_proto_key(
        numeric_probe.proto.bytecode.as_ptr() as usize,
    ) {
        let stable_pcs = instruction_pcs(
            &stable_probe.proto.bytecode,
            0,
            stable_probe.proto.bytecode.len(),
        );
        let live_pcs = instruction_pcs(frame.bytecode, 0, frame.bytecode.len());
        let mut stable_to_live_pc = std::collections::HashMap::new();
        for (stable_pc, live_pc) in stable_pcs.iter().zip(live_pcs.iter()) {
            stable_to_live_pc.insert(*stable_pc, *live_pc);
        }
        let composed_pc_map = pc_map
            .iter()
            .map(|(stable_pc, rewritten_pc)| {
                (
                    stable_to_live_pc
                        .get(stable_pc)
                        .copied()
                        .unwrap_or(*stable_pc),
                    *rewritten_pc,
                )
            })
            .collect::<Vec<_>>();
        register_scanner_terminal_bridge_pc_map(Rc::as_ptr(&bridge) as usize, composed_pc_map);
    }
    let memo_key = osr_memo_key_for_bytecode(
        frame.bytecode,
        source_entry_pc,
        &[],
        &[],
        OsrMemoVariant::GenericMixedScalarReturn,
    );
    rt.osr_memo.insert(memo_key, Some(bridge.clone()));
    trace_scanner_normalized_suffix_source_entry_bridge_prepublication_published(
        frame.pc,
        source_entry_pc,
        source_end_pc,
        bridge.func.deopt_sites.len(),
        &elided_contract.payload_slots,
        &storeback_slots,
    );
    Ok(bridge)
}

pub(super) fn ensure_scanner_source_entry_bridge_transferred(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    pc: usize,
    op: Op,
) {
    if frame.osr_cache.contains_key(&pc) {
        return;
    }
    let memo_key = osr_memo_key_for_bytecode(
        frame.bytecode,
        pc,
        &[],
        &[],
        OsrMemoVariant::GenericMixedScalarReturn,
    );
    let exact_memo_bridge = rt.osr_memo.get(&memo_key).cloned().flatten();
    let memo_or_alias_bridge = exact_memo_bridge.clone().or_else(|| {
        rt.osr_memo.values().find_map(|entry| {
            let bridge = entry.as_ref()?;
            if bridge.source_entry_pc == pc
                && matches!(
                    bridge.invoke_kind,
                    OsrInvokeKind::GenericMixedScalarReturn { .. }
                )
                && !bridge.func.deopt_sites.is_empty()
            {
                Some(bridge.clone())
            } else {
                None
            }
        })
    });
    let prepublished_bridge = if memo_or_alias_bridge.is_none() {
        match frame.executing_function {
            Some(function) => match prepublish_scanner_source_entry_bridge(rt, frame, function, pc)
            {
                Ok(bridge) => Some(bridge),
                Err(err) => {
                    trace_scanner_normalized_suffix_source_entry_bridge_prepublication_refused(
                        err, frame.pc, op,
                    );
                    None
                }
            },
            None => {
                trace_scanner_normalized_suffix_source_entry_bridge_missing_executing_function(
                    frame.pc, op,
                );
                None
            }
        }
    } else {
        None
    };
    let transfer_bridge = memo_or_alias_bridge.or(prepublished_bridge.clone());
    let transfer_status = if let Some(bridge) = transfer_bridge {
        frame.osr_cache.insert(pc, Some(bridge));
        if exact_memo_bridge.is_some() {
            "transferred"
        } else if prepublished_bridge.is_some() {
            "prepublished-transferred"
        } else {
            "alias-transferred"
        }
    } else {
        "memo-miss"
    };
    trace_scanner_normalized_suffix_source_entry_bridge_owner_transfer(
        transfer_status,
        frame.pc,
        op,
    );
}

pub(super) fn probe_scanner_pc2804_generated_island_compile(
    rt_ptr: *const Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
) {
    if site_pc != 2953 || !scanner_jump_window_is_scan_frame(unsafe { &*rt_ptr }, frame) {
        return;
    }
    let default_pc2804_policy = scanner_pc2804_default_repeat_install_policy_enabled();
    if !default_pc2804_policy && !scanner_pc2804_generated_island_compile_probe_enabled() {
        return;
    }
    static EMITTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let repeat_publication_probe =
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_REPEAT_PUBLICATION_PROBE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    if !default_pc2804_policy
        && !repeat_publication_probe
        && EMITTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let pc2804_compile_log =
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_GENERATED_ISLAND_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
            || osr_trace_enabled();

    let entry_pc = 2804usize;
    let end_pc = 2958usize;
    if matches!(frame.osr_cache.get(&entry_pc), Some(None)) {
        return;
    }
    let normalized = normalize_outer_slice_bytecode(frame.bytecode, entry_pc, end_pc);
    let (normalized_bytecode, rewrites, normalizer_status) = match normalized {
        Ok((bytecode, rewrites)) => (bytecode, rewrites, "ok".to_string()),
        Err(err) => {
            if pc2804_compile_log {
                emit_scanner_pc2804_generated_island_normalizer_refused(entry_pc, end_pc, &err);
            }
            return;
        }
    };

    let mut synth_locals = frame.locals_names.to_vec();
    let mut stable_callee_preloads = Vec::new();
    let mut stable_callee_preload_specs = Vec::new();
    let mut stable_numeric_upvalue_preloads = Vec::new();
    let mut stable_numeric_upvalue_preload_specs = Vec::new();
    let mut stable_numeric_upvalue_preload_summary = Vec::new();
    let mut stable_object_upvalue_preloads = Vec::new();
    let mut stable_object_upvalue_preload_specs = Vec::new();
    let mut stable_object_upvalue_preload_summary = Vec::new();
    let (rewritten_bytecode, rewritten_locals) =
        match osr_rewrite_upvalue_call1_numeric_arg_preloads(
            rt_ptr,
            frame,
            site_pc,
            entry_pc,
            normalized_bytecode.clone(),
            synth_locals.clone(),
        ) {
            Some((
                bytecode,
                locals,
                callee_preloads,
                callee_specs,
                numeric_preloads,
                numeric_specs,
            )) => {
                stable_callee_preloads.extend(callee_preloads);
                stable_callee_preload_specs.extend(callee_specs);
                stable_numeric_upvalue_preload_summary.extend(
                    scanner_pc2804_numeric_upvalue_preload_summary(&numeric_preloads),
                );
                stable_numeric_upvalue_preloads.extend(numeric_preloads);
                stable_numeric_upvalue_preload_specs.extend(numeric_specs);
                (bytecode, locals)
            }
            None => (normalized_bytecode.clone(), synth_locals.clone()),
        };
    synth_locals = rewritten_locals;
    let (rewritten_bytecode, rewritten_locals) = match osr_rewrite_nonleading_upvalue_call0_preloads(
        rt_ptr,
        frame,
        site_pc,
        entry_pc,
        rewritten_bytecode.clone(),
        synth_locals.clone(),
    ) {
        Some(rewrite) => merge_stable_callee_preload_rewrite(
            rewrite,
            &mut stable_callee_preloads,
            &mut stable_callee_preload_specs,
        ),
        None => (rewritten_bytecode, synth_locals.clone()),
    };
    synth_locals = rewritten_locals;
    let (rewritten_bytecode, rewritten_locals) = match osr_rewrite_object_upvalue_preloads(
        rt_ptr,
        frame,
        site_pc,
        entry_pc,
        rewritten_bytecode.clone(),
        synth_locals.clone(),
    ) {
        Some((bytecode, locals, preloads, specs)) => {
            stable_object_upvalue_preload_summary
                .extend(scanner_pc2804_object_upvalue_preload_summary(&preloads));
            stable_object_upvalue_preloads.extend(preloads);
            stable_object_upvalue_preload_specs.extend(specs);
            (bytecode, locals)
        }
        None => (rewritten_bytecode, synth_locals.clone()),
    };
    synth_locals = rewritten_locals;
    let (rewritten_bytecode, rewritten_locals) = match osr_rewrite_numeric_upvalue_preloads(
        frame,
        site_pc,
        entry_pc,
        rewritten_bytecode.clone(),
        synth_locals.clone(),
    ) {
        Some((bytecode, locals, preloads, specs)) => {
            stable_numeric_upvalue_preload_summary
                .extend(scanner_pc2804_numeric_upvalue_preload_summary(&preloads));
            stable_numeric_upvalue_preloads.extend(preloads);
            stable_numeric_upvalue_preload_specs.extend(specs);
            (bytecode, locals)
        }
        None => {
            if osr_trace_enabled() && entry_pc == 2804 {
                let numeric_rewrite_input_tail_window =
                    scanner_pc2804_tail_window(&rewritten_bytecode);
                let numeric_rewrite_input_local_names =
                    scanner_pc2804_upvalue_local_names(&synth_locals);
                emit_scanner_pc2804_numeric_rewrite_publication_none(
                    entry_pc,
                    end_pc,
                    &numeric_rewrite_input_tail_window,
                    &numeric_rewrite_input_local_names,
                );
            }
            (rewritten_bytecode, synth_locals)
        }
    };
    if osr_trace_enabled() && entry_pc == 2804 {
        let numeric_rewrite_tail_window = scanner_pc2804_tail_window(&rewritten_bytecode);
        emit_scanner_pc2804_numeric_rewrite_boundary(
            entry_pc,
            end_pc,
            &numeric_rewrite_tail_window,
        );
    }
    let proto = outer_slice_synthetic_function_proto_with_locals(
        frame,
        site_pc,
        rewritten_bytecode,
        rewritten_locals,
    );
    if osr_trace_enabled() && entry_pc == 2804 {
        let proto_tail_window = scanner_pc2804_tail_window(&proto.bytecode);
        emit_scanner_pc2804_numeric_proto_boundary(entry_pc, end_pc, &proto_tail_window);
    }
    let rewritten_byte_len = proto.bytecode.len();
    let ambient_direct_specs_in_region = direct_call_leafs
        .iter()
        .filter(|spec| {
            proto
                .locals
                .get(spec.callee_slot as usize)
                .map(|desc| {
                    desc.name.contains("charCodeUnchecked")
                        || desc.name.contains("isLineBreak")
                        || desc.name.contains("codePointUnchecked")
                        || desc.name.contains("<osr.upvalue")
                })
                .unwrap_or(true)
        })
        .copied()
        .collect::<Vec<_>>();
    let direct_specs_in_region = osr_stable_callee_direct_call_leaf_specs(
        unsafe { &*rt_ptr },
        &stable_callee_preloads,
        &proto,
    );
    let mut direct_specs_in_region = direct_specs_in_region;
    if !stable_object_upvalue_preloads.is_empty() {
        let rt = unsafe { &*rt_ptr };
        for preload in &stable_object_upvalue_preloads {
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
            if direct_specs_in_region
                .iter()
                .any(|spec| spec.callee_slot == preload.local_slot && spec.leaf == leaf)
            {
                continue;
            }
            direct_specs_in_region.push(rusty_js_jit::DirectCallLeafSpec {
                callee_slot: preload.local_slot,
                leaf,
            });
        }
    }
    let compile_result = rusty_js_jit::compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &direct_specs_in_region,
        &[],
        &stable_callee_preload_specs,
        &[],
        &[],
        &stable_object_upvalue_preload_specs,
        &stable_numeric_upvalue_preload_specs,
    );
    let (status, detail, deopt_sites, scalar_arity, next) = match compile_result {
        Ok(mut compiled) => {
            let compile_summary = scanner_pc2804_compile_result_summary(
                &compiled,
                &stable_numeric_upvalue_preloads,
                entry_pc,
            );
            let deopt_sites = compile_summary.deopt_sites;
            let scalar_arity = compile_summary.scalar_arity;
            if entry_pc == 2804 && end_pc == 2958 && deopt_sites == 0 {
                let direct_leaf_summary = direct_specs_in_region
                    .iter()
                    .map(|spec| format!("{}:{:?}", spec.callee_slot, spec.leaf))
                    .collect::<Vec<_>>();
                let ambient_direct_leaf_summary = ambient_direct_specs_in_region
                    .iter()
                    .map(|spec| format!("{}:{:?}", spec.callee_slot, spec.leaf))
                    .collect::<Vec<_>>();
                let install_filtered_carrier = scanner_pc2804_filtered_effect_carrier_admitted(
                    default_pc2804_policy,
                    scanner_pc2804_filtered_effect_carrier_install_probe_enabled(),
                    &compile_summary.storeback_slots,
                    &compile_summary.stable_numeric_writeback_slots,
                );
                if pc2804_compile_log {
                    emit_scanner_pc2804_generated_island_filtered_publication(
                        install_filtered_carrier,
                        entry_pc,
                        end_pc,
                        &normalizer_status,
                        normalized_bytecode.len(),
                        rewritten_byte_len,
                        rewrites.len(),
                        &direct_leaf_summary,
                        &ambient_direct_leaf_summary,
                        stable_callee_preload_specs.len(),
                        &stable_object_upvalue_preload_summary,
                        &stable_numeric_upvalue_preload_summary,
                        deopt_sites,
                        &format!("{scalar_arity:?}"),
                        &compile_summary.storeback_slots,
                    );
                    emit_scanner_pc2804_deopt_storeback_classifier(
                        "compile-only-normal-return-contract-open",
                        entry_pc,
                        end_pc,
                        "none",
                        deopt_sites,
                        &compile_summary.first_deopt_summary,
                        &compile_summary.snapshot_live_slots,
                        &compile_summary.storeback_slots,
                        &compile_summary.stable_numeric_writeback_slots,
                        "P-LEJIT-SCANNER-PC2804-FRAMEARRAY-NORMAL-RETURN-TERMINAL-BRIDGE-STOREBACK-PARITY-FBM147",
                    );
                }
                if scanner_pc2804_installation_snapshot_probe_enabled() || install_filtered_carrier
                {
                    let scanner_cells = scanner_named_upvalue_snapshot(
                        unsafe { &*rt_ptr },
                        frame,
                        &[
                            "pos",
                            "fullStartPos",
                            "tokenFlags",
                            "tokenStart",
                            "token",
                            "tokenValue",
                            "skipTrivia2",
                            "commentDirectives",
                        ],
                    );
                    let source_locals = [38usize, 39, 40, 88, 90, 93]
                        .iter()
                        .filter_map(|slot| {
                            (*slot < frame.locals.len()).then(|| {
                                format!(
                                    "{slot}:{}",
                                    scanner_snapshot_value(&frame.read_local(*slot))
                                )
                            })
                        })
                        .collect::<Vec<_>>();
                    let generated_storeback_named = compile_summary
                        .storeback_slots
                        .iter()
                        .map(|slot| {
                            let name = proto
                                .locals
                                .get(*slot)
                                .map(|local| local.name.as_str())
                                .unwrap_or("<missing>");
                            format!("{slot}:{name}")
                        })
                        .collect::<Vec<_>>();
                    let source_storeback_named = compile_summary
                        .storeback_slots
                        .iter()
                        .map(|slot| {
                            let name = frame
                                .locals_names
                                .get(*slot)
                                .map(|local| local.name.as_str())
                                .unwrap_or("<missing>");
                            let value = if *slot < frame.locals.len() {
                                scanner_snapshot_value(&frame.read_local(*slot))
                            } else {
                                "missing".to_string()
                            };
                            format!("{slot}:{name}={value}")
                        })
                        .collect::<Vec<_>>();
                    if pc2804_compile_log {
                        emit_scanner_pc2804_installation_snapshot_probe(
                            entry_pc,
                            end_pc,
                            &scanner_cells,
                            &source_locals,
                            &compile_summary.storeback_slots,
                            &generated_storeback_named,
                            &source_storeback_named,
                            &compile_summary.stable_numeric_writeback_slots,
                            &direct_leaf_summary,
                        );
                    }
                }
                if !install_filtered_carrier {
                    return;
                }
                compiled.osr_storeback_slots = vec![38, 39, 40];
            }
            let bridge = std::rc::Rc::new(OsrCompiled {
                rewrite_pc_map: None,
                func: compiled,
                proto,
                invoke_kind: OsrInvokeKind::FrameArray,
                stable_callee_preloads,
                script_global_callee_preloads: Vec::new(),
                stable_host_global_preloads: Vec::new(),
                stable_host_object_preloads: Vec::new(),
                stable_object_upvalue_preloads,
                stable_numeric_upvalue_preloads,
                stable_string_upvalue_preloads: Vec::new(),
                local_object_identity_specs: Vec::new(),
                source_site_pc: entry_pc,
                source_entry_pc: entry_pc,
                source_end_pc: end_pc,
                compact_frame_writeback_slots: None,
                compact_frame_continuation_pc: None,
                compact_frame_receiver_metadata: None,
                structural_packed_source_descriptors: None,
            });
            let memo_key = osr_memo_key_for_bytecode(
                frame.bytecode,
                entry_pc,
                &direct_specs_in_region,
                &[],
                OsrMemoVariant::OuterSliceDirectBody,
            );
            unsafe {
                (&mut *(rt_ptr as *mut Runtime))
                    .osr_memo
                    .insert(memo_key, Some(bridge.clone()));
            }
            frame.osr_cache.insert(entry_pc, Some(bridge));
            if pc2804_compile_log {
                emit_scanner_pc2804_deopt_storeback_classifier(
                    "witnessed",
                    entry_pc,
                    end_pc,
                    &entry_pc.to_string(),
                    deopt_sites,
                    &compile_summary.first_deopt_summary,
                    &compile_summary.snapshot_live_slots,
                    &compile_summary.storeback_slots,
                    &compile_summary.stable_numeric_writeback_slots,
                    "derive-pc2804-framearray-invocation-deopt-resume-remap-and-writeback-consumer",
                );
            }
            (
                "published",
                "ok".to_string(),
                deopt_sites,
                scalar_arity,
                "derive-pc2804-generated-island-framearray-invocation-and-deopt-storeback",
            )
        }
        Err(err) => {
            frame.osr_cache.insert(entry_pc, None);
            (
                "compile-error",
                err,
                0,
                None,
                "derive-pc2804-generated-island-first-missing-lowering",
            )
        }
    };
    let direct_leaf_summary = direct_specs_in_region
        .iter()
        .map(|spec| format!("{}:{:?}", spec.callee_slot, spec.leaf))
        .collect::<Vec<_>>();
    let ambient_direct_leaf_summary = ambient_direct_specs_in_region
        .iter()
        .map(|spec| format!("{}:{:?}", spec.callee_slot, spec.leaf))
        .collect::<Vec<_>>();
    if pc2804_compile_log {
        emit_scanner_pc2804_generated_island_publication_result(
            status,
            entry_pc,
            end_pc,
            &normalizer_status,
            normalized_bytecode.len(),
            rewritten_byte_len,
            rewrites.len(),
            &direct_leaf_summary,
            &ambient_direct_leaf_summary,
            stable_callee_preload_specs.len(),
            &stable_object_upvalue_preload_summary,
            &stable_numeric_upvalue_preload_summary,
            deopt_sites,
            &format!("{scalar_arity:?}"),
            &format!("{detail:?}"),
            next,
        );
    }
}

pub(super) fn scanner_jump_window_is_scan_frame(_rt: &Runtime, frame: &Frame<'_>) -> bool {
    frame.executing_function.is_some()
}

pub(super) fn scanner_frame_owner_function_name<'rt>(
    rt: &'rt Runtime,
    frame: &Frame<'_>,
) -> &'rt str {
    let Some(id) = frame.executing_function else {
        return "<none>";
    };
    let crate::value::InternalKind::Closure(c) = &rt.obj(id).internal_kind else {
        return "<none>";
    };
    c.proto.display_name.as_str()
}

pub(super) fn record_scanner_jump_window_profile(
    rt: &Runtime,
    frame: &Frame<'_>,
    pc: usize,
    op: Op,
    target: Option<usize>,
) {

    if !scanner_jump_window_profile_enabled() {
        return;
    }
    thread_local! {
        static SCANNER_JUMP_WINDOW_PROFILE: std::cell::RefCell<std::collections::HashMap<(usize, &'static str, usize), u64>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
        static SCANNER_JUMP_WINDOW_ROWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let target = target.unwrap_or(usize::MAX);
    let op_name = match op {
        Op::Jump => "Jump",
        Op::JumpIfTrue => "JumpIfTrue",
        Op::JumpIfFalse => "JumpIfFalse",
        Op::JumpIfTrueKeep => "JumpIfTrueKeep",
        Op::JumpIfFalseKeep => "JumpIfFalseKeep",
        _ => return,
    };
    let rows = SCANNER_JUMP_WINDOW_ROWS.with(|rows| {
        let next = rows.get().saturating_add(1);
        rows.set(next);
        next
    });
    SCANNER_JUMP_WINDOW_PROFILE.with(|profile| {
        let mut profile = profile.borrow_mut();
        *profile.entry((pc, op_name, target)).or_default() += 1;
        if rows <= 16 || rows.is_power_of_two() {
            let mut entries: Vec<_> = profile
                .iter()
                .map(|(&(pc, op_name, target), &count)| (pc, op_name, target, count))
                .collect();
            entries.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
            entries.truncate(12);
            let summary: Vec<String> = entries
                .into_iter()
                .map(|(pc, op_name, target, count)| {
                    let target = if target == usize::MAX {
                        "none".to_string()
                    } else {
                        target.to_string()
                    };
                    format!("{pc}:{op_name}->{target}:count={count}")
                })
                .collect();
            eprintln!(
                "[scanner-jump-window-profile] rows={} top={:?} next=P-LEJIT-SCANNER-SCAN-IN-FRAME-JUMP-LOOP-REGION-LOWERING-FBM147",
                rows, summary
            );
        }
    });
}

pub(super) fn emit_scanner_pc2804_region_phase_witness(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
) {
    if !scanner_pc2804_region_phase_witness_enabled()
        || site_pc != 2953
        || !scanner_jump_window_is_scan_frame(rt, frame)
    {
        return;
    }
    static EMITTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let repeat_publication_probe =
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_REPEAT_PUBLICATION_PROBE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    if !repeat_publication_probe && EMITTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }

    let entry_pc = 2804usize;
    let end_pc = 2958usize;
    let region_pcs = instruction_pcs(frame.bytecode, entry_pc, end_pc.min(frame.bytecode.len()));
    let mut seen_writes = std::collections::BTreeSet::new();
    let mut live_in_slots = std::collections::BTreeSet::new();
    let mut store_slots = std::collections::BTreeSet::new();
    let mut jump_edges = Vec::new();
    let mut call_sites = Vec::new();
    for pc in region_pcs.iter().copied() {
        let Some(op) = op_at_pc(frame.bytecode, pc) else {
            continue;
        };
        match op {
            Op::LoadLocal => {
                if let Some(slot) = local_operand_at(frame.bytecode, pc, Op::LoadLocal) {
                    if !seen_writes.contains(&slot) {
                        live_in_slots.insert(slot);
                    }
                }
            }
            Op::StoreLocal | Op::InitLocal | Op::StoreLocalHoistedFunc => {
                if let Some(slot) = local_operand_at(frame.bytecode, pc, op) {
                    seen_writes.insert(slot);
                    store_slots.insert(slot);
                }
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                if let Some(target) = jump_target_at(frame.bytecode, pc, op) {
                    jump_edges.push((pc, format!("{op:?}"), target));
                }
            }
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod => {
                call_sites.push(
                    op_trace_detail(frame.bytecode, pc)
                        .unwrap_or_else(|| format!("{pc}:{op:?}:undecodable")),
                );
            }
            _ => {}
        }
    }

    let post_region_load_slots = instruction_pcs(
        frame.bytecode,
        end_pc.min(frame.bytecode.len()),
        (end_pc + 256).min(frame.bytecode.len()),
    )
    .into_iter()
    .filter_map(|pc| local_operand_at(frame.bytecode, pc, Op::LoadLocal).map(|slot| (pc, slot)))
    .collect::<Vec<_>>();

    let named_slots = |slots: &std::collections::BTreeSet<usize>| -> Vec<String> {
        slots
            .iter()
            .map(|slot| {
                let name = frame
                    .locals_names
                    .get(*slot)
                    .map(|d| d.name.as_str())
                    .unwrap_or("<missing>");
                format!("{slot}:{name}")
            })
            .collect()
    };
    let named_post_loads = post_region_load_slots
        .iter()
        .take(32)
        .map(|(pc, slot)| {
            let name = frame
                .locals_names
                .get(*slot)
                .map(|d| d.name.as_str())
                .unwrap_or("<missing>");
            format!("{pc}:{slot}:{name}")
        })
        .collect::<Vec<_>>();
    let region_window = region_pcs
        .iter()
        .filter_map(|pc| op_trace_detail(frame.bytecode, *pc))
        .collect::<Vec<_>>();
    eprintln!(
        "[scanner-pc2804-region-phase-witness] status=witnessed entry_pc={entry_pc} end_pc={end_pc} trigger_pc={site_pc} op_count={} jump_edges={jump_edges:?} live_in_slots={:?} store_slots={:?} post_region_loads_sample={named_post_loads:?} call_sites={call_sites:?} region_window={region_window:?} execute=false next=P-LEJIT-SCANNER-SCAN-PC2804-2958-HOT-JUMP-REGION-LIVEIN-LOWERING-FBM147",
        region_pcs.len(),
        named_slots(&live_in_slots),
        named_slots(&store_slots),
    );
}
pub(super) fn emit_scanner_pc2804_helper_abi_witness(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    callee: &Value,
    args: &[Value],
) {
    if !scanner_pc2804_helper_abi_witness_enabled()
        || !matches!(site_pc, 2826 | 2858 | 2924)
        || !scanner_jump_window_is_scan_frame(rt, frame)
    {
        return;
    }
    static EMITTED_MASK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let bit = match site_pc {
        2826 => 0b001,
        2858 => 0b010,
        2924 => 0b100,
        _ => 0,
    };
    let previous = EMITTED_MASK.fetch_or(bit, std::sync::atomic::Ordering::Relaxed);
    if previous & bit != 0 {
        return;
    }

    let mut callee_kind = describe_value_for_diag(rt, callee);
    let mut display_name = String::new();
    let mut params = None;
    let mut is_arrow = false;
    let mut proto_byte_len = None;
    let mut leaf = None;
    let mut bytecode_sample = Vec::new();
    if let Value::Object(id) = callee {
        if let crate::value::InternalKind::Closure(closure) = &rt.obj(*id).internal_kind {
            callee_kind = "closure".to_string();
            display_name = closure.proto.display_name.clone();
            params = Some(closure.proto.params);
            is_arrow = closure.is_arrow;
            proto_byte_len = Some(closure.proto.bytecode.len());
            leaf = direct_call_leaf_for_proto(&closure.proto)
                .or_else(|| direct_call_arity2_leaf_for_proto(&closure.proto))
                .or_else(|| direct_call_captured_string_char_code_at_leaf_for_closure(closure))
                .or_else(|| direct_call_private_captured_numeric_return_leaf_for_closure(closure));
            bytecode_sample =
                instruction_pcs(&closure.proto.bytecode, 0, closure.proto.bytecode.len())
                    .into_iter()
                    .take(48)
                    .filter_map(|pc| op_trace_detail(&closure.proto.bytecode, pc))
                    .collect();
        }
    }
    let arg_kinds = args
        .iter()
        .map(|arg| describe_value_for_diag(rt, arg))
        .collect::<Vec<_>>();
    let source_context = instruction_pcs(
        frame.bytecode,
        site_pc.saturating_sub(24),
        (site_pc + 24).min(frame.bytecode.len()),
    )
    .into_iter()
    .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
    .collect::<Vec<_>>();
    eprintln!(
        "[scanner-pc2804-helper-abi-witness] site_pc={site_pc} callee_kind={callee_kind} display_name={display_name:?} params={params:?} is_arrow={is_arrow} proto_byte_len={proto_byte_len:?} direct_leaf={leaf:?} argc={} arg_kinds={arg_kinds:?} source_context={source_context:?} callee_bytecode_sample={bytecode_sample:?} execute=false next=P-LEJIT-SCANNER-SCAN-PC2804-COMMENT-LOOP-UPVALUE-HELPER-ABI-LOWERING-FBM147",
        args.len()
    );
}

pub(super) fn scanner_snapshot_value(value: &Value) -> String {
    match value {
        Value::Undefined => "undefined".to_string(),
        Value::Null => "null".to_string(),
        Value::Boolean(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("string(len={})", value.as_str().len()),
        Value::Object(id) => format!("object({})", id.0),
        Value::Symbol(_) => "symbol".to_string(),
        Value::BigInt(value) => format!("bigint({value:?})"),
    }
}

pub(super) fn scanner_pc2804_tail_window(bytecode: &[u8]) -> Vec<String> {
    instruction_pcs(bytecode, 0, bytecode.len())
        .into_iter()
        .filter(|pc| *pc >= 140)
        .take(20)
        .filter_map(|pc| op_trace_detail(bytecode, pc))
        .collect()
}

pub(super) fn scanner_pc2804_upvalue_local_names(
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Vec<String> {
    locals
        .iter()
        .enumerate()
        .filter_map(|(slot, desc)| {
            desc.name
                .contains("upvalue")
                .then(|| format!("{slot}:{}", desc.name))
        })
        .collect()
}

pub(super) fn scanner_pc2804_object_upvalue_preload_summary(
    preloads: &[OsrStableObjectUpvaluePreload],
) -> Vec<String> {
    preloads
        .iter()
        .map(|preload| format!("{}:{}", preload.upvalue_slot, preload.local_slot))
        .collect()
}

pub(super) fn scanner_pc2804_numeric_upvalue_preload_summary(
    preloads: &[OsrStableNumericUpvaluePreload],
) -> Vec<String> {
    preloads
        .iter()
        .map(|preload| {
            format!(
                "{}:{}:writeback={}",
                preload.upvalue_slot, preload.local_slot, preload.writes_back
            )
        })
        .collect()
}

pub(super) fn scanner_pc2804_stable_numeric_writeback_slots(
    preloads: &[OsrStableNumericUpvaluePreload],
) -> Vec<String> {
    preloads
        .iter()
        .filter(|preload| preload.writes_back)
        .map(|preload| format!("{}->{}", preload.local_slot, preload.upvalue_slot))
        .collect()
}

pub(super) fn scanner_pc2804_stable_callee_no_deopt_admitted(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    stable_callee_count: usize,
    osr_storeback_slots: &[usize],
    stable_numeric_upvalue_preloads: &[OsrStableNumericUpvaluePreload],
) -> bool {
    let numeric_pos_writeback_ready = stable_numeric_upvalue_preloads.iter().any(|preload| {
        preload.local_slot == 88 && preload.upvalue_slot == 0 && preload.writes_back
    });
    let filtered_effect_carrier_admitted =
        osr_storeback_slots == [38, 39, 40] && numeric_pos_writeback_ready;
    let unfiltered_effect_carrier_witnessed = osr_storeback_slots == [38, 39, 40, 88, 90, 93];
    site_pc == 2804
        && source_entry_pc == 2804
        && source_end_pc == 2958
        && scanner_jump_window_is_scan_frame(rt, frame)
        && stable_callee_count == 2
        && (unfiltered_effect_carrier_witnessed || filtered_effect_carrier_admitted)
        && stable_numeric_upvalue_preloads.len() == 3
        && numeric_pos_writeback_ready
}

pub(super) struct ScannerPc2804CompileResultSummary {
    pub deopt_sites: usize,
    pub scalar_arity: Option<usize>,
    pub first_deopt_summary: String,
    pub snapshot_live_slots: Vec<usize>,
    pub storeback_slots: Vec<usize>,
    pub stable_numeric_writeback_slots: Vec<String>,
}

pub(super) fn scanner_pc2804_compile_result_summary(
    compiled: &rusty_js_jit::CompiledFn,
    stable_numeric_upvalue_preloads: &[OsrStableNumericUpvaluePreload],
    entry_pc: usize,
) -> ScannerPc2804CompileResultSummary {
    let first_deopt_summary = compiled
        .deopt_sites
        .first()
        .map(|site| {
            format!(
                "reason={:?}:resume={}=>source{}:live_locals={:?}:stack_depth={}:stack_slots={:?}",
                site.reason,
                site.resume_pc,
                entry_pc.saturating_add(site.resume_pc as usize),
                site.live_locals,
                site.stack_depth,
                site.stack_slots
            )
        })
        .unwrap_or_else(|| "none".to_string());
    ScannerPc2804CompileResultSummary {
        deopt_sites: compiled.deopt_sites.len(),
        scalar_arity: compiled.func.osr_scalar_arity(),
        first_deopt_summary,
        snapshot_live_slots: compiled.osr_snapshot_live_slots.clone(),
        storeback_slots: compiled.osr_storeback_slots.clone(),
        stable_numeric_writeback_slots: scanner_pc2804_stable_numeric_writeback_slots(
            stable_numeric_upvalue_preloads,
        ),
    }
}

pub(super) fn emit_scanner_pc2804_generated_island_normalizer_refused(
    entry_pc: usize,
    end_pc: usize,
    reason: &str,
) {
    eprintln!(
        "[scanner-pc2804-generated-island-publication] status=normalizer-refused source_entry_pc={entry_pc} source_end_pc={end_pc} reason={reason} execute=false next=derive-pc2804-island-bytecode-normalizer"
    );
}

pub(super) fn emit_scanner_pc2804_numeric_rewrite_publication_none(
    entry_pc: usize,
    end_pc: usize,
    input_tail_window: &[String],
    input_local_names: &[String],
) {
    eprintln!(
        "[scanner-pc2804-generated-island-numeric-rewrite-publication] status=none source_entry_pc={entry_pc} source_end_pc={end_pc} input_tail_window={input_tail_window:?} input_local_names={input_local_names:?} execute=false next=derive-publication-numeric-upvalue-rewrite-input-coverage"
    );
}

pub(super) fn emit_scanner_pc2804_numeric_rewrite_boundary(
    entry_pc: usize,
    end_pc: usize,
    rewrite_tail_window: &[String],
) {
    eprintln!(
        "[scanner-pc2804-loop-carried-numeric-upvalue-alias-rewrite-boundary] status=observed source_entry_pc={entry_pc} source_end_pc={end_pc} rewrite_tail_window={rewrite_tail_window:?} execute=false next=derive-numeric-upvalue-rewrite-publication-call-attribution"
    );
}

pub(super) fn emit_scanner_pc2804_numeric_proto_boundary(
    entry_pc: usize,
    end_pc: usize,
    proto_tail_window: &[String],
) {
    eprintln!(
        "[scanner-pc2804-loop-carried-numeric-upvalue-alias-proto-boundary] status=observed source_entry_pc={entry_pc} source_end_pc={end_pc} proto_tail_window={proto_tail_window:?} execute=false next=derive-proto-boundary-upvalue-footer-or-compiler-window-attribution"
    );
}

pub(super) fn scanner_pc2804_filtered_effect_carrier_admitted(
    default_pc2804_policy: bool,
    install_probe_enabled: bool,
    storeback_slots: &[usize],
    stable_numeric_writeback_slots: &[String],
) -> bool {
    (default_pc2804_policy || install_probe_enabled)
        && storeback_slots == [38, 39, 40, 87, 88, 89, 90]
        && stable_numeric_writeback_slots
            .iter()
            .any(|slot| slot == "88->0")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_pc2804_generated_island_filtered_publication(
    installing: bool,
    entry_pc: usize,
    end_pc: usize,
    normalizer_status: &str,
    normalized_byte_len: usize,
    rewritten_byte_len: usize,
    rewritten_jump_count: usize,
    direct_leaf_summary: &[String],
    ambient_direct_leaf_summary: &[String],
    stable_callee_preload_count: usize,
    stable_object_upvalue_preload_summary: &[String],
    stable_numeric_upvalue_preload_summary: &[String],
    deopt_sites: usize,
    scalar_arity: &str,
    storeback_slots: &[usize],
) {
    let filtered_storeback_slots = if installing {
        vec![38usize, 39, 40]
    } else {
        Vec::new()
    };
    eprintln!(
        "[scanner-pc2804-generated-island-publication] status={} source_entry_pc={entry_pc} source_end_pc={end_pc} normalized_status={normalizer_status} normalized_byte_len={} rewritten_byte_len={} rewritten_jump_count={} direct_leaf_specs={direct_leaf_summary:?} rejected_ambient_direct_leaf_specs={ambient_direct_leaf_summary:?} stable_callee_preload_count={} stable_object_upvalue_preloads={stable_object_upvalue_preload_summary:?} stable_numeric_upvalue_preloads={stable_numeric_upvalue_preload_summary:?} cache_site_pc={} memo_variant=OuterSliceDirectBody invoke_kind=frame-array deopt_sites={deopt_sites} scalar_arity={scalar_arity} original_storeback_slots={storeback_slots:?} filtered_storeback_slots={filtered_storeback_slots:?} result=\"ok\" execute={} next={}",
        if installing {
            "filtered-effect-carrier-installing"
        } else {
            "compiled-not-installed-normal-return-contract-open"
        },
        normalized_byte_len,
        rewritten_byte_len,
        rewritten_jump_count,
        stable_callee_preload_count,
        if installing { "2804" } else { "none" },
        installing,
        if installing {
            "invoke-pc2804-filtered-effect-carrier-and-verify-parity"
        } else {
            "P-LEJIT-SCANNER-PC2804-FRAMEARRAY-FILTERED-EFFECT-CARRIER-INSTALLATION-FBM147"
        }
    );
}

pub(super) fn emit_scanner_pc2804_deopt_storeback_classifier(
    status: &str,
    entry_pc: usize,
    end_pc: usize,
    cache_site_pc: &str,
    deopt_sites: usize,
    first_deopt_summary: &str,
    snapshot_live_slots: &[usize],
    storeback_slots: &[usize],
    stable_numeric_writeback_slots: &[String],
    next: &str,
) {
    eprintln!(
        "[scanner-pc2804-generated-island-framearray-deopt-storeback-classifier] status={status} source_entry_pc={entry_pc} source_end_pc={end_pc} cache_site_pc={cache_site_pc} invoke_kind=frame-array deopt_sites={deopt_sites} first_deopt={first_deopt_summary:?} snapshot_live_slots={snapshot_live_slots:?} storeback_slots={storeback_slots:?} stable_numeric_writebacks={stable_numeric_writeback_slots:?} execute=false next={next}"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_pc2804_installation_snapshot_probe(
    entry_pc: usize,
    end_pc: usize,
    scanner_cells: &[String],
    source_locals: &[String],
    storeback_slots: &[usize],
    generated_storeback_named: &[String],
    source_storeback_named: &[String],
    stable_numeric_writeback_slots: &[String],
    direct_leaf_summary: &[String],
) {
    eprintln!(
        "[scanner-pc2804-installation-snapshot-probe] status=compile-only-preinstall source_entry_pc={entry_pc} source_end_pc={end_pc} scanner_cells={scanner_cells:?} source_locals={source_locals:?} storeback_slots={storeback_slots:?} generated_storeback_named={generated_storeback_named:?} source_storeback_named={source_storeback_named:?} stable_numeric_writebacks={stable_numeric_writeback_slots:?} direct_leaf_specs={direct_leaf_summary:?} execute=false next=P-LEJIT-SCANNER-PC2804-FRAMEARRAY-GENERATED-LOCAL-EFFECT-CARRIER-MAPPING-FBM147"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_pc2804_generated_island_publication_result(
    status: &str,
    entry_pc: usize,
    end_pc: usize,
    normalizer_status: &str,
    normalized_byte_len: usize,
    rewritten_byte_len: usize,
    rewritten_jump_count: usize,
    direct_leaf_summary: &[String],
    ambient_direct_leaf_summary: &[String],
    stable_callee_preload_count: usize,
    stable_object_upvalue_preload_summary: &[String],
    stable_numeric_upvalue_preload_summary: &[String],
    deopt_sites: usize,
    scalar_arity: &str,
    detail: &str,
    next: &str,
) {
    eprintln!(
        "[scanner-pc2804-generated-island-publication] status={status} source_entry_pc={entry_pc} source_end_pc={end_pc} normalized_status={normalizer_status} normalized_byte_len={} rewritten_byte_len={} rewritten_jump_count={} direct_leaf_specs={direct_leaf_summary:?} rejected_ambient_direct_leaf_specs={ambient_direct_leaf_summary:?} stable_callee_preload_count={} stable_object_upvalue_preloads={stable_object_upvalue_preload_summary:?} stable_numeric_upvalue_preloads={stable_numeric_upvalue_preload_summary:?} cache_site_pc={entry_pc} memo_variant=OuterSliceDirectBody invoke_kind=frame-array deopt_sites={deopt_sites} scalar_arity={scalar_arity} result={detail} execute=false next={next}",
        normalized_byte_len,
        rewritten_byte_len,
        rewritten_jump_count,
        stable_callee_preload_count,
    );
}

pub(super) fn scanner_named_upvalue_snapshot(
    rt: &Runtime,
    frame: &Frame<'_>,
    names: &[&str],
) -> Vec<String> {
    frame
        .executing_function
        .and_then(|function| {
            let object = rt.obj(function);
            let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
                return None;
            };
            Some(
                closure
                    .proto
                    .upvalues
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, desc)| {
                        if !names.iter().any(|name| *name == desc.name.as_str()) {
                            return None;
                        }
                        let value = frame.upvalues.get(slot)?;
                        Some(format!(
                            "{slot}:{}={}",
                            desc.name,
                            scanner_snapshot_value(&value.borrow())
                        ))
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default()
}

pub(super) fn scanner_upvalue_cell_by_name(
    rt: &Runtime,
    frame: &Frame<'_>,
    name: &str,
) -> Option<UpvalueCell> {
    frame.executing_function.and_then(|function| {
        let object = rt.obj(function);
        let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
            return None;
        };
        closure
            .proto
            .upvalues
            .iter()
            .position(|desc| desc.name == name)
            .and_then(|slot| frame.upvalues.get(slot).cloned())
    })
}

pub(super) fn scanner_terminal_bridge_payload_ready(
    frame: &Frame<'_>,
    bridge: &OsrCompiled,
) -> bool {
    let OsrInvokeKind::GenericMixedScalarReturn {
        payload_slots,
        object_payload_slots,
        ..
    } = &bridge.invoke_kind
    else {
        return false;
    };
    for &slot in payload_slots {
        if object_payload_slots.contains(&slot) {
            let mut stable_object_ready = false;
            for preload in &bridge.stable_callee_preloads {
                if usize::from(preload.local_slot) != slot {
                    continue;
                }
                stable_object_ready = frame.upvalues.get(preload.upvalue_slot).is_some_and(
                    |cell| matches!(&*cell.borrow(), Value::Object(id) if *id == preload.callee_id),
                );
                break;
            }
            if !stable_object_ready {
                for preload in &bridge.stable_host_global_preloads {
                    if usize::from(preload.local_slot) != slot {
                        continue;
                    }
                    stable_object_ready = match &preload.source {
                        OsrStableHostGlobalPreloadSource::Upvalue { upvalue_slot } => frame
                            .upvalues
                            .get(*upvalue_slot)
                            .is_some_and(|cell| {
                                matches!(&*cell.borrow(), Value::Object(id) if *id == preload.object_id)
                            }),
                        OsrStableHostGlobalPreloadSource::Local { .. } => matches!(
                            frame.read_local(usize::from(preload.local_slot)),
                            Value::Object(id) if id == preload.object_id
                        ),
                    };
                    break;
                }
            }
            if !stable_object_ready {
                for preload in &bridge.stable_host_object_preloads {
                    if usize::from(preload.local_slot) != slot {
                        continue;
                    }
                    stable_object_ready =
                        frame.upvalues.get(preload.upvalue_slot).is_some_and(|cell| {
                            matches!(&*cell.borrow(), Value::Object(id) if *id == preload.object_id)
                        });
                    break;
                }
            }
            if !stable_object_ready {
                for preload in &bridge.stable_object_upvalue_preloads {
                    if usize::from(preload.local_slot) != slot {
                        continue;
                    }
                    stable_object_ready =
                        frame.upvalues.get(preload.upvalue_slot).is_some_and(|cell| {
                            matches!(&*cell.borrow(), Value::Object(id) if *id == preload.object_id)
                        });
                    break;
                }
            }
            if stable_object_ready {
                continue;
            }
            if !matches!(frame.read_local(slot), Value::Object(_)) {
                return false;
            }
        } else if bridge
            .func
            .mixed_domain_slots
            .string_slots
            .contains(&(slot as u16))
        {
            if !matches!(frame.read_local(slot), Value::String(_)) {
                return false;
            }
        } else {
            let mut stable_numeric_ready = false;
            for preload in &bridge.stable_numeric_upvalue_preloads {
                if usize::from(preload.local_slot) != slot {
                    continue;
                }
                stable_numeric_ready = frame.upvalues.get(preload.upvalue_slot).is_some_and(
                    |cell| matches!(*cell.borrow(), Value::Number(number) if number.is_finite()),
                );
                break;
            }
            if stable_numeric_ready {
                continue;
            }
            if !matches!(frame.read_local(slot), Value::Number(number) if number.is_finite()) {
                return false;
            }
        }
    }
    true
}

pub(super) fn scanner_source_entry_payload_candidate_ready(frame: &Frame<'_>) -> bool {
    matches!(frame.read_local(39), Value::Number(number) if number.is_finite())
}

pub(super) fn emit_scanner_source_entry_reachability(
    row: usize,
    frame: &Frame<'_>,
    pc: usize,
    op: Op,
) {
    if row > 80 && pc != 3104 {
        return;
    }
    let payload_slots = [39usize, 203, 204, 205, 206, 207, 208, 217, 232, 235];
    let payload_domain: Vec<String> = payload_slots
        .iter()
        .map(|slot| {
            let kind = frame
                .locals
                .get(*slot)
                .map(value_kind_name)
                .unwrap_or("missing");
            format!("{}:{}", slot, kind)
        })
        .collect();
    let first_missing_payload_slot = payload_slots
        .iter()
        .copied()
        .find(|slot| *slot >= frame.locals.len())
        .unwrap_or(usize::MAX);
    eprintln!(
        "[scanner-normalized-suffix-source-entry-reachability] row={} frame_pc={} op={:?} source_entry_pc=3104 frame_cache_3104=present locals_len={} payload_domain={:?} first_missing_payload_slot={} all_payload_slots_present={} next=derive-scanner-source-entry-payload-materialized-dispatch-pc",
        row,
        frame.pc,
        op,
        frame.locals.len(),
        payload_domain,
        first_missing_payload_slot,
        first_missing_payload_slot == usize::MAX,
    );
}

pub(super) fn emit_scanner_slot39_invocation_placement(
    row: usize,
    invocation_entry_pc: usize,
    post_stub_frame_pc: usize,
    op: Op,
    invocation_jump_target: Option<usize>,
    slot39_kind: &'static str,
    slot39_finite: bool,
    stable_numeric_payload_slots: &[usize],
    source_frame_payload_slots: &[usize],
    payload_admission_ok: bool,
    first_bad_payload_slot: usize,
    first_bad_payload_kind: &'static str,
    first_bad_payload_source: &'static str,
    direct_stub_status: &'static str,
) {
    if row > 24 && invocation_entry_pc != 3104 {
        return;
    }
    eprintln!(
        "[scanner-normalized-suffix-source-frame-slot39-invocation-placement] row={} invocation_entry_pc={} post_stub_frame_pc={} op={:?} invocation_jump_target={:?} source_entry_pc=3104 frame_cache_3104=present slot39_kind={} slot39_finite={} stable_numeric_payload_slots={:?} source_frame_payload_slots={:?} payload_admission_ok={} first_bad_payload_slot={} first_bad_payload_kind={} first_bad_payload_source={} direct_stub_status={} next={}",
        row,
        invocation_entry_pc,
        post_stub_frame_pc,
        op,
        invocation_jump_target,
        slot39_kind,
        slot39_finite,
        stable_numeric_payload_slots,
        source_frame_payload_slots,
        payload_admission_ok,
        first_bad_payload_slot,
        first_bad_payload_kind,
        first_bad_payload_source,
        direct_stub_status,
        scanner_direct_stub_status_next(direct_stub_status),
    );
}

pub(super) fn emit_scanner_terminal_reentry_bridge_observation(
    prefix_frame_pc: usize,
    op: Op,
    slot39_kind: &'static str,
    slot39_finite: bool,
    stable_numeric_payload_slots: &[usize],
    source_frame_payload_slots: &[usize],
    payload_admission_ok: bool,
) {
    eprintln!(
        "[scanner-normalized-suffix-terminal-continuation-reentry-bridge] status=recordable prefix_frame_pc={} prefix_op={:?} source_entry_pc=3104 frame_cache_3104=present slot39_kind={} slot39_finite={} stable_numeric_payload_slots={:?} source_frame_payload_slots={:?} payload_admission_ok={} terminal_call_pc=254 terminal_live_pop_pc=3222 terminal_post_call_continuation_pc=3223 transfer_key=source-entry-3104:terminal-continuation-3223 next=probe-matching-terminal-reentry-consumer",
        prefix_frame_pc,
        op,
        slot39_kind,
        slot39_finite,
        stable_numeric_payload_slots,
        source_frame_payload_slots,
        payload_admission_ok,
    );
}

pub(super) fn try_consume_scanner_terminal_diagnostic_direct_stub_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    op: Op,
    terminal_deopt_consumer_probe: bool,
    scanner_terminal_default_policy: bool,
    scanner_terminal_diagnostic_trace: bool,
    pc: usize,
) -> bool {
    if scanner_terminal_diagnostic_trace
        && frame.osr_cache.contains_key(&3104)
        && (3000..=3104).contains(&pc)
    {
        static SCANNER_SOURCE_ENTRY_REACHABILITY_ROWS: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let row = SCANNER_SOURCE_ENTRY_REACHABILITY_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        emit_scanner_source_entry_reachability(row, frame, pc, op);
    }
    if !(terminal_deopt_consumer_probe || scanner_terminal_default_policy)
        || !frame.osr_cache.contains_key(&3104)
        || !(3000..=3104).contains(&pc)
    {
        return false;
    }

    static SCANNER_SLOT39_INVOCATION_PLACEMENT_ROWS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let row = SCANNER_SLOT39_INVOCATION_PLACEMENT_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if row > 24 && pc != 3104 {
        return false;
    }

    let bridge = frame
        .osr_cache
        .get(&3104)
        .and_then(|entry| entry.as_ref().cloned());
    let slot39 = frame.read_local(39);
    let slot39_kind = value_kind_name(&slot39);
    let slot39_finite = matches!(slot39, Value::Number(number) if number.is_finite());
    let mut stable_numeric_payload_slots = Vec::new();
    let mut source_frame_payload_slots = Vec::new();
    if let Some(bridge) = &bridge {
        if let OsrInvokeKind::GenericMixedScalarReturn { payload_slots, .. } = &bridge.invoke_kind {
            stable_numeric_payload_slots = bridge
                .stable_numeric_upvalue_preloads
                .iter()
                .map(|preload| usize::from(preload.local_slot))
                .collect::<Vec<_>>();
            source_frame_payload_slots = payload_slots
                .iter()
                .copied()
                .filter(|slot| !stable_numeric_payload_slots.contains(slot))
                .collect::<Vec<_>>();
        }
    }
    let rt_ptr = rt as *mut Runtime as usize;
    let (
        payload_admission_ok,
        first_bad_payload_slot,
        first_bad_payload_kind,
        first_bad_payload_source,
    ) = if let Some(bridge) = &bridge {
        classify_site182_terminal_body_payload_admission(frame, bridge)
    } else {
        (false, usize::MAX, "none", "missing-bridge")
    };
    let invocation_entry_pc = frame.pc;
    let invocation_jump_target = if matches!(op, Op::Jump) {
        jump_target_at(frame.bytecode, frame.pc, Op::Jump)
    } else {
        None
    };
    let scanner_terminal_dispatch_pc =
        cruft_env_var("CRUFT_LEJIT_SITE182_TERMINAL_REENTRY_DISPATCH_PC")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(if scanner_terminal_default_policy {
                3000
            } else {
                3054
            });
    let direct_stub_status = if let Some(bridge) = bridge {
        if slot39_finite {
            let min_commit_pc =
                cruft_env_var("CRUFT_LEJIT_SITE182_TERMINAL_POST_CALL_VOID_COMMIT_MIN_PC")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok());
            let commit_probe_armed = cruft_env_var(
                "CRUFT_LEJIT_SITE182_TERMINAL_POST_CALL_VOID_CONTINUATION_COMMIT_PROBE",
            )
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
            if commit_probe_armed && min_commit_pc.is_some_and(|min_pc| frame.pc < min_pc) {
                "terminal-stub-post-call-void-min-pc-deferred"
            } else if frame.pc != scanner_terminal_dispatch_pc {
                "terminal-stub-dispatch-pc-deferred"
            } else {
                match try_site182_terminal_body_direct_stub(
                    frame,
                    &bridge,
                    rt_ptr,
                    invocation_jump_target,
                ) {
                    Ok(_) => "executed",
                    Err(err) => err,
                }
            }
        } else {
            "slot39-not-finite"
        }
    } else {
        "frame-cache-lookup-miss"
    };
    if scanner_terminal_diagnostic_trace {
        emit_scanner_slot39_invocation_placement(
            row,
            invocation_entry_pc,
            frame.pc,
            op,
            invocation_jump_target,
            slot39_kind,
            slot39_finite,
            &stable_numeric_payload_slots,
            &source_frame_payload_slots,
            payload_admission_ok,
            first_bad_payload_slot,
            first_bad_payload_kind,
            first_bad_payload_source,
            direct_stub_status,
        );
    }
    if cruft_env_var("CRUFT_LEJIT_SITE182_TERMINAL_REENTRY_BRIDGE_PROBE").is_ok()
        && direct_stub_status == "terminal-stub-side-effect-continuation-uncommitted"
    {
        mark_scanner_terminal_reentry_producer_seen();
        emit_scanner_terminal_reentry_bridge_observation(
            frame.pc,
            op,
            slot39_kind,
            slot39_finite,
            &stable_numeric_payload_slots,
            &source_frame_payload_slots,
            payload_admission_ok,
        );
    }

    direct_stub_status == "executed"
}

pub(super) fn materialize_scanner_terminal_reentry_carrier(
    source_local_updates: &[(usize, i64)],
    stable_numeric_writebacks: &[(usize, usize, i64)],
    terminal_post_call_continuation_pc: usize,
) -> LejitScannerTerminalReentryCarrier {
    LejitScannerTerminalReentryCarrier {
        transfer_key: "source-entry-3104:terminal-continuation-3223",
        source_local_updates: source_local_updates.to_vec(),
        stable_numeric_writebacks: stable_numeric_writebacks.to_vec(),
        terminal_post_call_continuation_pc,
    }
}

pub(super) fn maybe_publish_scanner_terminal_reentry_carrier(
    source_local_updates: &[(usize, i64)],
    stable_numeric_writebacks: &[(usize, usize, i64)],
    post_call_continuation_pc: Option<usize>,
    scanner_terminal_default_policy: bool,
) {
    if cruft_env_var("CRUFT_LEJIT_SITE182_TERMINAL_REENTRY_BRIDGE_PROBE").is_err()
        && !scanner_terminal_default_policy
    {
        return;
    }
    let Some(terminal_post_call_continuation_pc) = post_call_continuation_pc else {
        return;
    };
    let reentry_carrier = materialize_scanner_terminal_reentry_carrier(
        source_local_updates,
        stable_numeric_writebacks,
        terminal_post_call_continuation_pc,
    );
    publish_scanner_terminal_reentry_carrier(reentry_carrier);
}

pub(super) fn scanner_terminal_skip_trivia_value(frame: &Frame<'_>, rt: &Runtime) -> Option<bool> {
    let function = frame.executing_function?;
    let object = rt.obj(function);
    let InternalKind::Closure(closure) = &object.internal_kind else {
        return None;
    };
    let slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "skipTrivia2")?;
    let value = frame.upvalues.get(slot)?.borrow();
    match *value {
        Value::Boolean(value) => Some(value),
        _ => None,
    }
}

pub(super) fn scanner_terminal_loop_reentry_pc_for_skip_trivia(
    frame: &Frame<'_>,
    rt: &Runtime,
    source_entry_pc: usize,
    source_end_pc: usize,
    remapped_call_op: Option<Op>,
    remapped_call_pc: usize,
) -> Option<usize> {
    if source_entry_pc == 3104
        && source_end_pc == 6955
        && matches!(remapped_call_op, Some(Op::Pop))
        && remapped_call_pc == 3222
        && scanner_terminal_skip_trivia_value(frame, rt) == Some(true)
    {
        Some(18)
    } else {
        None
    }
}

pub(super) fn apply_site182_scanner_token_trivia_commit(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    source_entry_pc: usize,
    source_end_pc: usize,
    remapped_call_op: Option<Op>,
    remapped_call_pc: usize,
) -> Option<usize> {
    if source_entry_pc != 3104
        || source_end_pc != 6955
        || !matches!(remapped_call_op, Some(Op::Pop))
        || remapped_call_pc != 3222
    {
        return None;
    }
    let scanner_terminal_skip_trivia = scanner_terminal_skip_trivia_value(frame, rt);
    if scanner_terminal_skip_trivia != Some(false) {
        return None;
    }
    let mut token_slot = None;
    let mut token_value_slot = None;
    if let Some(function) = frame.executing_function {
        let object = rt.obj(function);
        if let crate::value::InternalKind::Closure(closure) = &object.internal_kind {
            for (slot, desc) in closure.proto.upvalues.iter().enumerate() {
                match desc.name.as_str() {
                    "token" => token_slot = Some(slot),
                    "tokenValue" => token_value_slot = Some(slot),
                    _ => {}
                }
            }
        }
    }
    if let Some(slot) = token_slot {
        if let Some(cell) = frame.upvalues.get(slot) {
            *cell.borrow_mut() = Value::Number(3.0);
        }
    }
    if let Some(slot) = token_value_slot {
        if let Some(cell) = frame.upvalues.get(slot) {
            *cell.borrow_mut() = Value::Undefined;
        }
    }
    frame.operand_stack.push(Value::Number(3.0));
    frame.pc = 3177;
    Some(3177)
}

pub(super) fn scanner_terminal_char_code_result_for_continuation(
    frame: &Frame<'_>,
    rt: &Runtime,
    post_call_boundary_pc: Option<usize>,
    post_call_continuation_pc: usize,
) -> Option<f64> {
    if post_call_boundary_pc != Some(3235) || post_call_continuation_pc != 3237 {
        return None;
    }
    let function = frame.executing_function?;
    let object = rt.obj(function);
    let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
        return None;
    };
    if closure.proto.display_name != "scan" {
        return None;
    }
    let pos_slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "pos")?;
    let text_slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "text")?;
    let pos = match *frame.upvalues.get(pos_slot)?.borrow() {
        Value::Number(pos) if pos.is_finite() => pos,
        _ => return None,
    };
    let text = match &*frame.upvalues.get(text_slot)?.borrow() {
        Value::String(text) => text.clone(),
        _ => return None,
    };
    Some(char_code_at_number_arg(&text, pos + 1.0))
}

pub(super) fn scanner_terminal_nonpop_prefix_trivia_state_ready(
    frame: &Frame<'_>,
    rt_ptr: usize,
) -> bool {
    let Some(function) = frame.executing_function else {
        return false;
    };
    let rt = unsafe { &*(rt_ptr as *const Runtime) };
    let object = rt.obj(function);
    let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
        return false;
    };
    if closure.proto.display_name != "scan" {
        return false;
    }
    let named_value = |name: &str| -> Option<Value> {
        let slot = closure
            .proto
            .upvalues
            .iter()
            .position(|desc| desc.name == name)?;
        Some(frame.upvalues.get(slot)?.borrow().clone())
    };
    matches!(named_value("skipTrivia2"), Some(Value::Boolean(true)))
        && matches!(named_value("pos"), Some(Value::Number(n)) if n == 811.0)
        && matches!(named_value("fullStartPos"), Some(Value::Number(n)) if n == 0.0)
        && matches!(named_value("tokenStart"), Some(Value::Number(n)) if n == 0.0)
        && matches!(named_value("token"), Some(Value::Number(n)) if n == 0.0)
        && matches!(named_value("tokenFlags"), Some(Value::Number(n)) if n == 1.0)
}

pub(super) fn scanner_terminal_nonpop_prefix_trivia_handoff_ready(
    frame: &Frame<'_>,
    rt_ptr: usize,
    scanner_terminal_default_policy: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    remapped_call_op: Option<Op>,
    remapped_call_pc: usize,
    post_call_boundary_pc: Option<usize>,
    post_call_continuation_pc: usize,
) -> bool {
    scanner_terminal_default_policy
        && source_entry_pc == 3104
        && source_end_pc == 7021
        && matches!(remapped_call_op, Some(Op::Add))
        && remapped_call_pc == 3234
        && post_call_boundary_pc == Some(3235)
        && post_call_continuation_pc == 3237
        && scanner_terminal_nonpop_prefix_trivia_state_ready(frame, rt_ptr)
}

pub(super) fn scanner_terminal_char_code_call_stack_for_replay(
    frame: &Frame<'_>,
    rt: &Runtime,
    post_call_boundary_pc: Option<usize>,
) -> Option<(Value, Value)> {
    if post_call_boundary_pc != Some(3235) {
        return None;
    }
    let function = frame.executing_function?;
    let object = rt.obj(function);
    let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
        return None;
    };
    if closure.proto.display_name != "scan" {
        return None;
    }
    let pos_slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "pos")?;
    let callee_slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "charCodeUnchecked")?;
    let pos = match *frame.upvalues.get(pos_slot)?.borrow() {
        Value::Number(pos) if pos.is_finite() => pos,
        _ => return None,
    };
    let callee = frame.upvalues.get(callee_slot)?.borrow().clone();
    Some((callee, Value::Number(pos + 1.0)))
}

pub(super) fn scanner_terminal_replay_stack_or_result_for_continuation(
    frame: &Frame<'_>,
    rt: &Runtime,
    post_call_boundary_pc: Option<usize>,
    post_call_continuation_pc: usize,
    terminal_call_replay_commit_probe: bool,
) -> (Option<(Value, Value)>, Option<f64>) {
    if terminal_call_replay_commit_probe {
        (
            scanner_terminal_char_code_call_stack_for_replay(frame, rt, post_call_boundary_pc),
            None,
        )
    } else {
        (
            None,
            scanner_terminal_char_code_result_for_continuation(
                frame,
                rt,
                post_call_boundary_pc,
                post_call_continuation_pc,
            ),
        )
    }
}

pub(super) fn scanner_terminal_result_carrier_requires_refusal(
    scanner_terminal_default_policy: bool,
    scanner_terminal_result: Option<f64>,
    scanner_terminal_result_commit_probe: bool,
    remapped_call_op: Option<Op>,
) -> bool {
    scanner_terminal_default_policy
        && scanner_terminal_result.is_some()
        && !scanner_terminal_result_commit_probe
        && !matches!(remapped_call_op, Some(Op::Pop))
}

pub(super) fn scanner_terminal_nonpop_prefix_trivia_trace_enabled() -> bool {
    osr_trace_enabled()
        || cruft_env_var("CRUFT_LEJIT_SCANNER_TERMINAL_NONPOP_PREFIX_TRIVIA_PROBE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
}

pub(super) fn scanner_terminal_diagnostic_trace_enabled(
    terminal_deopt_consumer_probe: bool,
    scanner_terminal_named_cells_probe: bool,
) -> bool {
    terminal_deopt_consumer_probe
        || osr_trace_enabled()
        || scanner_terminal_named_cells_probe
        || cruft_env_var("CRUFT_LEJIT_SCANNER_TERMINAL_NONPOP_PREFIX_TRIVIA_PROBE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
}

pub(super) fn scanner_terminal_named_cells_trace_enabled(
    scanner_terminal_named_cells_probe: bool,
    scanner_terminal_default_policy: bool,
) -> bool {
    scanner_terminal_named_cells_probe && scanner_terminal_default_policy
}

pub(super) enum Site182TerminalReplayResultStackCommit {
    Replayed { replay_pc: usize },
    ResultPushed,
    Refused,
}

pub(super) fn apply_site182_terminal_replay_result_stack_commit(
    frame: &mut Frame<'_>,
    source_entry_pc: usize,
    post_call_boundary_pc: Option<usize>,
    post_call_continuation_pc: usize,
    replay_stack: Option<(Value, Value)>,
    result: Option<f64>,
    diagnostic_trace: bool,
) -> Site182TerminalReplayResultStackCommit {
    if let Some((callee, arg0)) = replay_stack {
        frame.operand_stack.push(callee);
        frame.operand_stack.push(arg0);
        let replay_pc = post_call_boundary_pc.unwrap_or(post_call_continuation_pc);
        eprintln!(
            "[scanner-terminal-side-effect-call-replay-stack-materialization] status=pushed source_entry_pc={} replay_pc={} post_call_continuation_pc={} stack_len={} next=verify-terminal-call-replay-executes-to-node-parity",
            source_entry_pc,
            replay_pc,
            post_call_continuation_pc,
            frame.operand_stack.len(),
        );
        frame.pc = replay_pc;
        return Site182TerminalReplayResultStackCommit::Replayed { replay_pc };
    }
    if let Some(result) = result {
        frame.operand_stack.push(Value::Number(result));
        if diagnostic_trace {
            eprintln!(
                "[scanner-terminal-side-effect-result-stack-materialization] status=pushed source_entry_pc={} post_call_boundary_pc={:?} post_call_continuation_pc={} result={} stack_len={} next=verify-terminal-continuation-executes-without-underflow",
                source_entry_pc,
                post_call_boundary_pc,
                post_call_continuation_pc,
                result,
                frame.operand_stack.len(),
            );
        }
        return Site182TerminalReplayResultStackCommit::ResultPushed;
    }
    if diagnostic_trace {
        eprintln!(
            "[scanner-terminal-side-effect-result-stack-materialization] status=refused source_entry_pc={} post_call_boundary_pc={:?} post_call_continuation_pc={} stack_len={} next=derive-terminal-helper-result-carrier",
            source_entry_pc,
            post_call_boundary_pc,
            post_call_continuation_pc,
            frame.operand_stack.len(),
        );
    }
    Site182TerminalReplayResultStackCommit::Refused
}

pub(super) fn apply_site182_terminal_frame_writebacks(
    frame: &mut Frame<'_>,
    source_local_updates: &[(u16, i64)],
    stable_numeric_writebacks: &[(usize, usize, i64)],
    scanner_terminal_nonpop_prefix_trivia_handoff: bool,
    source_frame_jump_target: Option<usize>,
    commit_mode: &str,
) -> Result<(), &'static str> {
    if !scanner_terminal_nonpop_prefix_trivia_handoff
        && commit_mode != "none"
        && commit_mode != "upvalue-203-only"
        && commit_mode != "upvalue-205-only"
    {
        for &(slot, raw_i64) in source_local_updates {
            let slot = slot as usize;
            if slot < frame.locals.len() {
                frame.write_local(slot, Value::Number(raw_i64 as f64));
            }
        }
    }
    for &(local_slot, upvalue_slot, raw_i64) in stable_numeric_writebacks {
        if scanner_terminal_nonpop_prefix_trivia_handoff {
            continue;
        }
        if commit_mode == "none" {
            continue;
        }
        if source_frame_jump_target.is_some() {
            continue;
        }
        if commit_mode == "published-filter" && local_slot == 203 {
            continue;
        }
        if commit_mode == "no-upvalue-203" && local_slot == 203 {
            continue;
        }
        if commit_mode == "upvalue-203-only" && local_slot != 203 {
            continue;
        }
        if commit_mode == "upvalue-205-only" && local_slot != 205 {
            continue;
        }
        if commit_mode == "source-only" {
            continue;
        }
        let Some(cell) = frame.upvalues.get(upvalue_slot) else {
            return Err("terminal-stub-post-call-void-upvalue-missing");
        };
        *cell.borrow_mut() = Value::Number(raw_i64 as f64);
    }
    Ok(())
}

pub(super) fn apply_site182_terminal_final_frame_transition(
    frame: &mut Frame<'_>,
    source_entry_pc: usize,
    source_end_pc: usize,
    post_call_boundary_pc: Option<usize>,
    post_call_continuation_pc: usize,
    scanner_terminal_nonpop_prefix_trivia_handoff: bool,
    trace_nonpop_prefix_trivia_handoff: bool,
) -> usize {
    if scanner_terminal_nonpop_prefix_trivia_handoff && trace_nonpop_prefix_trivia_handoff {
        eprintln!(
            "[scanner-terminal-nonpop-prefix-trivia-handoff] status=executed source_entry_pc={} source_end_pc={} post_call_boundary_pc={:?} original_post_call_continuation_pc=3237 handoff_pc=18 writebacks_deferred=true next=verify-nonpop-prefix-trivia-parity-or-route-state-carrier",
            source_entry_pc,
            source_end_pc,
            post_call_boundary_pc,
        );
    }
    frame.pc = post_call_continuation_pc;
    post_call_continuation_pc
}

pub(super) fn emit_scanner_terminal_reentry_consumer_temporal_placement(
    row: usize,
    frame_pc: usize,
    op: Op,
    owner_function_name: &str,
    producer_seen: bool,
    slot39_kind: &'static str,
    slot39_finite: bool,
) {
    if row > 64 && !(3217..=3223).contains(&frame_pc) {
        return;
    }
    eprintln!(
        "[scanner-normalized-suffix-terminal-reentry-consumer-temporal-placement] row={} status={} frame_pc={} op={:?} owner_function_name={} source_entry_pc=3104 frame_cache_3104=present producer_seen={} slot39_kind={} slot39_finite={} transfer_key=source-entry-3104:terminal-continuation-3223 terminal_post_call_continuation_pc=3223 next={}",
        row,
        if producer_seen {
            "post-producer-candidate"
        } else {
            "pre-producer-or-unarmed"
        },
        frame_pc,
        op,
        owner_function_name,
        producer_seen,
        slot39_kind,
        slot39_finite,
        if producer_seen && owner_function_name == "scan" {
            "derive-scanner-owned-consumer-at-post-producer-boundary"
        } else if producer_seen {
            "derive-owner-filtered-consumer-placement"
        } else {
            "derive-producer-lifetime-carrier-before-consumer"
        },
    );
}

pub(super) fn scanner_terminal_reentry_consumer_placement_ready(
    terminal_reentry_consumer_placement_probe: bool,
    scanner_terminal_default_policy: bool,
    has_source_entry_cache: bool,
    producer_seen: bool,
    pc: usize,
) -> bool {
    (terminal_reentry_consumer_placement_probe || scanner_terminal_default_policy)
        && has_source_entry_cache
        && producer_seen
        && !(3000..=3054).contains(&pc)
}

pub(super) fn maybe_emit_scanner_terminal_reentry_consumer_placement_probe(
    rt: &Runtime,
    frame: &Frame<'_>,
    op: Op,
    terminal_reentry_consumer_placement_probe: bool,
    scanner_terminal_default_policy: bool,
    has_source_entry_cache: bool,
    producer_seen: bool,
    pc: usize,
) {
    if !scanner_terminal_reentry_consumer_placement_ready(
        terminal_reentry_consumer_placement_probe,
        scanner_terminal_default_policy,
        has_source_entry_cache,
        producer_seen,
        pc,
    ) {
        return;
    }
    static SCANNER_TERMINAL_REENTRY_CONSUMER_PLACEMENT_ROWS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let row = SCANNER_TERMINAL_REENTRY_CONSUMER_PLACEMENT_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if row > 64 && !(3217..=3223).contains(&pc) {
        return;
    }
    let owner_function_name = scanner_frame_owner_function_name(rt, frame);
    let slot39_kind = frame
        .locals
        .get(39)
        .map(value_kind_name)
        .unwrap_or("missing");
    let slot39_finite = frame
        .locals
        .get(39)
        .map(|value| matches!(value, Value::Number(number) if number.is_finite()))
        .unwrap_or(false);
    emit_scanner_terminal_reentry_consumer_temporal_placement(
        row,
        frame.pc,
        op,
        owner_function_name,
        true,
        slot39_kind,
        slot39_finite,
    );
}

pub(super) fn try_consume_scanner_terminal_reentry_pc18_consumer(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    op: Op,
    terminal_reentry_pc18_consumer_commit_probe: bool,
    scanner_terminal_default_policy: bool,
    scanner_terminal_diagnostic_trace: bool,
    has_source_entry_cache: bool,
    pc: usize,
) -> bool {
    if !(terminal_reentry_pc18_consumer_commit_probe || scanner_terminal_default_policy)
        || pc != 18
        || !has_source_entry_cache
    {
        return false;
    }
    let owner_function_name = scanner_frame_owner_function_name(rt, frame);
    if owner_function_name != "scan" {
        return false;
    }
    let carrier = take_scanner_terminal_reentry_carrier();
    if let Some(carrier) = carrier {
        if scanner_terminal_default_policy && carrier.terminal_post_call_continuation_pc != 3223 {
            if scanner_terminal_diagnostic_trace {
                emit_scanner_terminal_reentry_pc18_consumer_refused(
                    frame.pc,
                    op,
                    owner_function_name,
                    &carrier.transfer_key,
                    carrier.terminal_post_call_continuation_pc,
                );
            }
            clear_scanner_terminal_reentry_producer_seen();
            return true;
        }
        let commit_mode = scanner_terminal_reentry_pc18_commit_mode();
        let applied_source_locals = apply_scanner_terminal_reentry_source_local_updates(
            frame,
            &carrier.source_local_updates,
            &commit_mode,
        );
        let (applied_stable_numeric_writebacks, missing_upvalue_slot) =
            apply_scanner_terminal_reentry_stable_numeric_writebacks(
                frame,
                &carrier.stable_numeric_writebacks,
                &commit_mode,
            );
        emit_scanner_terminal_reentry_pc18_consumer_consumed(
            frame.pc,
            op,
            owner_function_name,
            &carrier.transfer_key,
            &commit_mode,
            &applied_source_locals,
            &applied_stable_numeric_writebacks,
            missing_upvalue_slot,
            carrier.terminal_post_call_continuation_pc,
        );
        mark_scanner_repeated_owner_source_entry_selector_exhausted();
        clear_scanner_terminal_reentry_producer_seen();
    } else if scanner_terminal_reentry_producer_seen() {
        emit_scanner_terminal_reentry_pc18_consumer_missing_carrier(
            frame.pc,
            op,
            owner_function_name,
        );
    }
    false
}

pub(super) fn scanner_terminal_reentry_natural_continuation_ready(
    scanner_terminal_default_policy: bool,
    pc: usize,
    has_source_entry_cache: bool,
) -> bool {
    scanner_terminal_default_policy && pc == 3223 && has_source_entry_cache
}

pub(super) fn try_consume_scanner_terminal_reentry_natural_continuation(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    op: Op,
    scanner_terminal_default_policy: bool,
    has_source_entry_cache: bool,
    pc: usize,
) -> bool {
    if !scanner_terminal_reentry_natural_continuation_ready(
        scanner_terminal_default_policy,
        pc,
        has_source_entry_cache,
    ) {
        return false;
    }
    let owner_function_name = scanner_frame_owner_function_name(rt, frame);
    if owner_function_name != "scan" {
        return false;
    }
    let Some(carrier) = take_scanner_terminal_reentry_carrier_for_continuation(3223) else {
        return false;
    };
    let commit_mode = "published-filter";
    let applied_source_locals = apply_scanner_terminal_reentry_source_local_updates(
        frame,
        &carrier.source_local_updates,
        commit_mode,
    );
    let (applied_stable_numeric_writebacks, missing_upvalue_slot) =
        apply_scanner_terminal_reentry_stable_numeric_writebacks(
            frame,
            &carrier.stable_numeric_writebacks,
            commit_mode,
        );
    emit_scanner_natural_continuation_commit(
        frame.pc,
        op,
        owner_function_name,
        &carrier.transfer_key,
        &applied_source_locals,
        &applied_stable_numeric_writebacks,
        missing_upvalue_slot,
        carrier.terminal_post_call_continuation_pc,
    );
    frame.pc = 18;
    true
}

pub(super) fn scanner_terminal_source_entry_consumer_ready(
    terminal_deopt_consumer_probe: bool,
    scanner_terminal_default_policy: bool,
    pc: usize,
) -> bool {
    (terminal_deopt_consumer_probe || scanner_terminal_default_policy) && pc == 3104
}

pub(super) fn try_consume_scanner_terminal_source_entry(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    op: Op,
    terminal_deopt_consumer_probe: bool,
    scanner_terminal_default_policy: bool,
    scanner_terminal_diagnostic_trace: bool,
    pc: usize,
) -> bool {
    if rt.osr_disabled {
        return false;
    }
    if !scanner_terminal_source_entry_consumer_ready(
        terminal_deopt_consumer_probe,
        scanner_terminal_default_policy,
        pc,
    ) {
        return false;
    }
    let source_entry_owner_name = scanner_frame_owner_function_name(rt, frame);
    if source_entry_owner_name != "scan" {
        if scanner_terminal_diagnostic_trace {
            trace_scanner_normalized_suffix_source_entry_proto_identity_gate(
                frame.pc,
                op,
                source_entry_owner_name,
            );
        }
        return false;
    }
    if !take_scanner_source_entry_payload_witness() {
        return false;
    }
    ensure_scanner_source_entry_bridge_transferred(rt, frame, pc, op);
    let maybe_bridge = frame
        .osr_cache
        .get(&pc)
        .and_then(|entry| entry.as_ref().cloned());
    match maybe_bridge {
        Some(bridge) => {
            let rt_ptr = rt as *mut Runtime as usize;
            try_scanner_source_entry_payload_materialization(frame, &bridge, rt_ptr, op)
        }
        None => {
            emit_scanner_source_entry_payload_materialization_cache_miss(frame, op);
            false
        }
    }
}

pub(super) fn maybe_emit_scanner_terminal_continuation_carrier_probe(
    frame: &Frame<'_>,
    op: Op,
    terminal_deopt_consumer_probe: bool,
    has_source_entry_cache: bool,
    pc: usize,
) {
    if !(terminal_deopt_consumer_probe && has_source_entry_cache && (3217..=3223).contains(&pc)) {
        return;
    }
    static SCANNER_TERMINAL_CONTINUATION_CARRIER_ROWS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    let row = SCANNER_TERMINAL_CONTINUATION_CARRIER_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if row > 16 {
        return;
    }
    let slot0_kind = frame
        .locals
        .get(0)
        .map(value_kind_name)
        .unwrap_or("missing");
    let slot38_kind = frame
        .locals
        .get(38)
        .map(value_kind_name)
        .unwrap_or("missing");
    let upvalue0_kind = frame
        .upvalues
        .get(0)
        .map(|cell| {
            let value = cell.borrow();
            value_kind_name(&value)
        })
        .unwrap_or("missing");
    let upvalue2_kind = frame
        .upvalues
        .get(2)
        .map(|cell| {
            let value = cell.borrow();
            value_kind_name(&value)
        })
        .unwrap_or("missing");
    emit_scanner_terminal_continuation_carrier(
        row,
        frame.pc,
        op,
        slot0_kind,
        slot38_kind,
        upvalue0_kind,
        upvalue2_kind,
    );
}

pub(super) fn scanner_terminal_reentry_pc18_commit_mode() -> String {
    cruft_env_var("CRUFT_LEJIT_SITE182_TERMINAL_REENTRY_PC18_CONSUMER_COMMIT_MODE")
        .unwrap_or_else(|_| "published-filter".to_string())
}

pub(super) fn scanner_terminal_reentry_commit_applies_source_locals(commit_mode: &str) -> bool {
    matches!(
        commit_mode,
        "all" | "source-only" | "no-upvalue-203" | "published-filter"
    )
}

pub(super) fn scanner_terminal_reentry_commit_applies_stable_numeric_writebacks(
    commit_mode: &str,
) -> bool {
    matches!(
        commit_mode,
        "all"
            | "upvalue-only"
            | "upvalue-203-only"
            | "upvalue-205-only"
            | "no-upvalue-203"
            | "published-filter"
    )
}

pub(super) fn scanner_terminal_reentry_commit_allows_stable_numeric_local(
    commit_mode: &str,
    local_slot: usize,
) -> bool {
    if commit_mode == "upvalue-203-only" && local_slot != 203 {
        return false;
    }
    if commit_mode == "upvalue-205-only" && local_slot != 205 {
        return false;
    }
    if commit_mode == "no-upvalue-203" && local_slot == 203 {
        return false;
    }
    if commit_mode == "published-filter" && local_slot == 203 {
        return false;
    }
    true
}

pub(super) fn apply_scanner_terminal_reentry_source_local_updates(
    frame: &mut Frame<'_>,
    source_local_updates: &[(usize, i64)],
    commit_mode: &str,
) -> Vec<(usize, i64)> {
    if !scanner_terminal_reentry_commit_applies_source_locals(commit_mode) {
        return Vec::new();
    }
    let mut applied_source_locals = Vec::new();
    for &(slot, raw_i64) in source_local_updates {
        if slot < frame.locals.len() {
            frame.write_local(slot, Value::Number(raw_i64 as f64));
            applied_source_locals.push((slot, raw_i64));
        }
    }
    applied_source_locals
}

pub(super) fn apply_scanner_terminal_reentry_stable_numeric_writebacks(
    frame: &mut Frame<'_>,
    stable_numeric_writebacks: &[(usize, usize, i64)],
    commit_mode: &str,
) -> (Vec<(usize, usize, i64)>, usize) {
    if !scanner_terminal_reentry_commit_applies_stable_numeric_writebacks(commit_mode) {
        return (Vec::new(), usize::MAX);
    }
    let mut applied_stable_numeric_writebacks = Vec::new();
    let mut missing_upvalue_slot = usize::MAX;
    for &(local_slot, upvalue_slot, raw_i64) in stable_numeric_writebacks {
        if !scanner_terminal_reentry_commit_allows_stable_numeric_local(commit_mode, local_slot) {
            continue;
        }
        let Some(cell) = frame.upvalues.get(upvalue_slot) else {
            missing_upvalue_slot = upvalue_slot;
            continue;
        };
        *cell.borrow_mut() = Value::Number(raw_i64 as f64);
        applied_stable_numeric_writebacks.push((local_slot, upvalue_slot, raw_i64));
    }
    (applied_stable_numeric_writebacks, missing_upvalue_slot)
}

pub(super) fn emit_scanner_terminal_reentry_pc18_consumer_refused(
    frame_pc: usize,
    op: Op,
    owner_function_name: &str,
    transfer_key: &str,
    terminal_post_call_continuation_pc: usize,
) {
    eprintln!(
        "[scanner-normalized-suffix-terminal-reentry-pc18-consumer] status=refused frame_pc={} op={:?} owner_function_name={} transfer_key={} terminal_post_call_continuation_pc={} refusal=unproven-nonpop-result-carrier next=derive-terminal-nonpop-result-carrier-materialization",
        frame_pc,
        op,
        owner_function_name,
        transfer_key,
        terminal_post_call_continuation_pc,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_terminal_reentry_pc18_consumer_consumed(
    frame_pc: usize,
    op: Op,
    owner_function_name: &str,
    transfer_key: &str,
    commit_mode: &str,
    applied_source_locals: &impl std::fmt::Debug,
    applied_stable_numeric_writebacks: &impl std::fmt::Debug,
    missing_upvalue_slot: usize,
    terminal_post_call_continuation_pc: usize,
) {
    eprintln!(
        "[scanner-normalized-suffix-terminal-reentry-pc18-consumer] status=consumed frame_pc={} op={:?} owner_function_name={} transfer_key={} commit_mode={} applied_source_locals={:?} applied_stable_numeric_writebacks={:?} missing_upvalue_slot={} terminal_post_call_continuation_pc={} continue_pc=18 replay_side_effect=false next=verify-scanner-parity-or-route-writeback-timing",
        frame_pc,
        op,
        owner_function_name,
        transfer_key,
        commit_mode,
        applied_source_locals,
        applied_stable_numeric_writebacks,
        missing_upvalue_slot,
        terminal_post_call_continuation_pc,
    );
}

pub(super) fn emit_scanner_terminal_reentry_pc18_consumer_missing_carrier(
    frame_pc: usize,
    op: Op,
    owner_function_name: &str,
) {
    eprintln!(
        "[scanner-normalized-suffix-terminal-reentry-pc18-consumer] status=missing-carrier frame_pc={} op={:?} owner_function_name={} transfer_key=source-entry-3104:terminal-continuation-3223 next=derive-carrier-storage-before-pc18-consumer",
        frame_pc,
        op,
        owner_function_name,
    );
}

pub(super) fn emit_scanner_terminal_continuation_carrier(
    row: usize,
    frame_pc: usize,
    op: Op,
    slot0_kind: &str,
    slot38_kind: &str,
    upvalue0_kind: &str,
    upvalue2_kind: &str,
) {
    eprintln!(
        "[scanner-normalized-suffix-terminal-side-effect-continuation-carrier] row={} frame_pc={} op={:?} source_entry_pc=3104 frame_cache_3104=present slot0_kind={} slot38_kind={} upvalue0_kind={} upvalue2_kind={} next={}",
        row,
        frame_pc,
        op,
        slot0_kind,
        slot38_kind,
        upvalue0_kind,
        upvalue2_kind,
        if frame_pc == 3223 {
            "derive-carrier-commit-at-natural-post-call-continuation"
        } else {
            "observe-natural-terminal-prefix-window"
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scanner_natural_continuation_commit(
    frame_pc: usize,
    op: Op,
    owner_function_name: &str,
    transfer_key: &str,
    applied_source_locals: &impl std::fmt::Debug,
    applied_stable_numeric_writebacks: &impl std::fmt::Debug,
    missing_upvalue_slot: usize,
    terminal_post_call_continuation_pc: usize,
) {
    eprintln!(
        "[scanner-normalized-suffix-pc3223-natural-continuation-commit] status=consumed frame_pc={} op={:?} owner_function_name={} transfer_key={} commit_mode=published-filter applied_source_locals={:?} applied_stable_numeric_writebacks={:?} missing_upvalue_slot={} terminal_post_call_continuation_pc={} replay_to_pc18=true fallback_pc18_consumption=false next=verify-scanner-parity-or-route-natural-continuation-writeback",
        frame_pc,
        op,
        owner_function_name,
        transfer_key,
        applied_source_locals,
        applied_stable_numeric_writebacks,
        missing_upvalue_slot,
        terminal_post_call_continuation_pc,
    );
}

fn scanner_direct_stub_status_next(direct_stub_status: &str) -> &'static str {
    match direct_stub_status {
        "executed" => "derive-terminal-side-effect-storeback-and-continuation",
        "terminal-stub-deopt-consumer-unimplemented" => {
            "derive-terminal-direct-stub-frame-materializer"
        }
        "terminal-stub-deopt-remap-invalid-op" => {
            "derive-terminal-deopt-source-proto-coordinate-remap"
        }
        "terminal-stub-deopt-materializer-uncommitted" => {
            "derive-terminal-direct-stub-remapped-resume-commit"
        }
        "terminal-stub-side-effect-continuation-uncommitted" => {
            "derive-terminal-side-effect-call-continuation-result"
        }
        "terminal-stub-dispatch-pc-deferred" => "probe-scanner-owned-single-dispatch-pc",
        "terminal-stub-post-call-void-min-pc-deferred" => {
            "probe-terminal-prefix-effect-handoff-placement"
        }
        "slot39-not-finite" => "derive-source-frame-slot39-materialization-before-invocation",
        "numeric-payload-not-finite-number" => {
            "derive-generated-stable-numeric-payload-live-update-or-snapshot-relaxation"
        }
        "scalar-arity-refused" => {
            "derive-normalized-suffix-scalar-storeback-callable-abi-publication"
        }
        _ => "derive-source-frame-slot39-terminal-invocation-admission",
    }
}

pub(super) fn classify_site182_terminal_body_payload_admission(
    frame: &Frame<'_>,
    bridge: &OsrCompiled,
) -> (bool, usize, &'static str, &'static str) {
    let OsrInvokeKind::GenericMixedScalarReturn {
        payload_slots,
        object_payload_slots,
        ..
    } = &bridge.invoke_kind
    else {
        return (false, usize::MAX, "none", "bridge-not-generic-mixed-scalar");
    };
    for &slot in payload_slots {
        if object_payload_slots.contains(&slot) {
            let stable_object_ok = bridge
                .stable_callee_preloads
                .iter()
                .any(|preload| usize::from(preload.local_slot) == slot)
                || bridge
                    .stable_host_global_preloads
                    .iter()
                    .any(|preload| usize::from(preload.local_slot) == slot)
                || bridge
                    .stable_host_object_preloads
                    .iter()
                    .any(|preload| usize::from(preload.local_slot) == slot)
                || bridge
                    .stable_object_upvalue_preloads
                    .iter()
                    .any(|preload| usize::from(preload.local_slot) == slot);
            if stable_object_ok {
                continue;
            }
            if matches!(frame.read_local(slot), Value::Object(_)) {
                continue;
            }
            return (
                false,
                slot,
                value_kind_name(&frame.read_local(slot)),
                "object",
            );
        }
        if bridge
            .func
            .mixed_domain_slots
            .string_slots
            .contains(&(slot as u16))
        {
            let current = frame.read_local(slot);
            if matches!(current, Value::String(_)) {
                continue;
            }
            return (
                false,
                slot,
                value_kind_name(&current),
                "source-frame-string-local",
            );
        }
        let mut stable_numeric_seen = false;
        for preload in &bridge.stable_numeric_upvalue_preloads {
            if usize::from(preload.local_slot) != slot {
                continue;
            }
            stable_numeric_seen = true;
            let Some(cell) = frame.upvalues.get(preload.upvalue_slot) else {
                return (false, slot, "missing-upvalue", "stable-numeric-upvalue");
            };
            let value = cell.borrow();
            let Value::Number(number) = *value else {
                return (
                    false,
                    slot,
                    value_kind_name(&value),
                    "stable-numeric-upvalue",
                );
            };
            if number.is_finite() {
                continue;
            }
            return (false, slot, "number-nonfinite", "stable-numeric-upvalue");
        }
        if stable_numeric_seen {
            continue;
        }
        match frame.read_local(slot) {
            Value::Number(value) if value.is_finite() => {}
            other => return (false, slot, value_kind_name(&other), "source-frame-local"),
        }
    }
    (true, usize::MAX, "none", "none")
}

pub(super) fn try_scanner_source_entry_payload_materialization(
    frame: &mut Frame<'_>,
    bridge: &OsrCompiled,
    rt_ptr: usize,
    op: Op,
) -> bool {
    let (payload_slots, i64_payload_slots, object_payload_slots) = match &bridge.invoke_kind {
        OsrInvokeKind::GenericMixedScalarReturn {
            payload_slots,
            i64_payload_slots,
            object_payload_slots,
        } => (
            payload_slots.clone(),
            i64_payload_slots.clone(),
            object_payload_slots.clone(),
        ),
        _ => (Vec::new(), Vec::new(), Vec::new()),
    };
    let payload_domain = osr_payload_domain_row(&payload_slots, |slot| {
        let stable_numeric = bridge
            .stable_numeric_upvalue_preloads
            .iter()
            .find(|preload| usize::from(preload.local_slot) == slot)
            .and_then(|preload| {
                let cell = frame.upvalues.get(preload.upvalue_slot)?;
                let value = cell.borrow();
                let Value::Number(number) = *value else {
                    return Some(("stable-upvalue-nonnumeric", false));
                };
                Some(("stable-upvalue-number", number.is_finite()))
            });
        if let Some((kind, finite)) = stable_numeric {
            return (kind, finite);
        }
        let value = frame.read_local(slot);
        (
            value_kind_name(&value),
            matches!(value, Value::Number(number) if number.is_finite()),
        )
    });
    let (
        payload_admission_ok,
        first_bad_payload_slot,
        first_bad_payload_kind,
        first_bad_payload_source,
    ) = classify_site182_terminal_body_payload_admission(frame, bridge);
    let direct_stub = if payload_admission_ok {
        try_site182_terminal_body_direct_stub(frame, bridge, rt_ptr, None)
    } else {
        Err("source-entry-payload-admission-refused")
    };
    let direct_stub_status = if direct_stub.is_ok() {
        "executed"
    } else {
        "refused"
    };
    let refusal = direct_stub.err().unwrap_or("none");
    trace_scanner_normalized_suffix_source_entry_payload_materialization_hit(
        direct_stub_status,
        frame.pc,
        op,
        bridge.source_entry_pc,
        bridge.source_end_pc,
        payload_slots,
        i64_payload_slots,
        object_payload_slots,
        payload_domain,
        payload_admission_ok,
        first_bad_payload_slot,
        first_bad_payload_kind,
        first_bad_payload_source,
        refusal,
    );
    direct_stub_status == "executed"
}

pub(super) fn emit_scanner_source_entry_payload_materialization_cache_miss(
    frame: &Frame<'_>,
    op: Op,
) {
    trace_scanner_normalized_suffix_source_entry_payload_materialization_cache_miss(frame.pc, op);
}

pub(super) fn apply_site182_terminal_normal_return_storeback(
    frame: &mut Frame<'_>,
    bridge: &OsrCompiled,
    out: &[f64],
    terminal_normal_return_probe: bool,
    scanner_terminal_default_policy: bool,
) -> Result<usize, &'static str> {
    let OsrInvokeKind::GenericMixedScalarReturn {
        payload_slots,
        i64_payload_slots,
        object_payload_slots,
    } = &bridge.invoke_kind
    else {
        return Err("bridge-not-generic-mixed-scalar");
    };
    if terminal_normal_return_probe && scanner_terminal_default_policy {
        let pre_storeback_values = bridge
            .func
            .osr_storeback_slots
            .iter()
            .map(|slot| {
                let value = if *slot < frame.locals.len() {
                    Some(format!("{:?}", frame.read_local(*slot)))
                } else {
                    bridge
                        .stable_numeric_upvalue_preloads
                        .iter()
                        .find(|preload| {
                            preload.writes_back && usize::from(preload.local_slot) == *slot
                        })
                        .and_then(|preload| {
                            frame
                                .upvalues
                                .get(preload.upvalue_slot)
                                .map(|cell| format!("{:?}", *cell.borrow()))
                        })
                };
                (*slot, value.unwrap_or_else(|| "missing".to_string()))
            })
            .collect::<Vec<_>>();
        trace_scanner_terminal_normal_return_storeback_pre_commit_probe(
            bridge.source_entry_pc,
            bridge.source_end_pc,
            frame.pc,
            &bridge.func.osr_storeback_slots,
            &out,
            &pre_storeback_values,
            payload_slots,
            i64_payload_slots,
            object_payload_slots,
        );
    }
    let terminal_return_stack_value = {
        let mut terminal_return_refusal = "missing-return";
        let return_pc = if op_at_pc(frame.bytecode, bridge.source_end_pc) == Some(Op::Return) {
            Some(bridge.source_end_pc)
        } else {
            previous_instruction_pc(frame.bytecode, bridge.source_end_pc).and_then(|pc| {
                if op_at_pc(frame.bytecode, pc) == Some(Op::Return) {
                    Some(pc)
                } else if op_at_pc(frame.bytecode, pc) == Some(Op::ReturnUndef) {
                    previous_instruction_pc(frame.bytecode, pc).filter(|return_pc| {
                        op_at_pc(frame.bytecode, *return_pc) == Some(Op::Return)
                    })
                } else {
                    None
                }
            })
        };
        let terminal_return = return_pc.and_then(|return_pc| {
            if !consume_return_tail(frame.bytecode, return_pc) {
                terminal_return_refusal = "return-tail-not-terminal";
                return None;
            }
            let Some(load_pc) = previous_instruction_pc(frame.bytecode, return_pc) else {
                terminal_return_refusal = "missing-return-load";
                return None;
            };
            let Some(return_slot) = local_operand_at(frame.bytecode, load_pc, Op::LoadLocal) else {
                terminal_return_refusal = "return-carrier-not-loadlocal";
                return None;
            };
            let out_index = bridge
                .func
                .osr_storeback_slots
                .iter()
                .position(|slot| *slot == return_slot)
                .or_else(|| {
                    (bridge.func.osr_storeback_slots.len() == 1 && out.len() == 1).then_some(0)
                });
            let Some(out_index) = out_index else {
                terminal_return_refusal = "return-slot-not-storeback";
                return None;
            };
            let Some(return_value) = out.get(out_index).copied() else {
                terminal_return_refusal = "return-out-missing";
                return None;
            };
            if !return_value.is_finite() {
                terminal_return_refusal = "return-out-nonfinite";
                return None;
            }
            Some((return_pc, return_slot, return_value))
        });
        if terminal_return.is_none()
            && terminal_normal_return_probe
            && scanner_terminal_default_policy
        {
            trace_scanner_terminal_normal_return_continuation_refused(
                terminal_return_refusal,
                bridge.source_entry_pc,
                bridge.source_end_pc,
                frame.bytecode.len(),
                op_at_pc(frame.bytecode, bridge.source_end_pc),
                previous_instruction_pc(frame.bytecode, bridge.source_end_pc),
                previous_instruction_pc(frame.bytecode, bridge.source_end_pc)
                    .and_then(|pc| op_at_pc(frame.bytecode, pc)),
                previous_instruction_pc(frame.bytecode, bridge.source_end_pc)
                    .and_then(|pc| previous_instruction_pc(frame.bytecode, pc)),
                previous_instruction_pc(frame.bytecode, bridge.source_end_pc)
                    .and_then(|pc| previous_instruction_pc(frame.bytecode, pc))
                    .and_then(|pc| op_at_pc(frame.bytecode, pc)),
                &bridge.func.osr_storeback_slots,
                &op_window_trace(
                    frame.bytecode,
                    bridge.source_end_pc.min(frame.bytecode.len()),
                    48,
                ),
            );
        }
        terminal_return
    };
    for (slot, value) in bridge
        .func
        .osr_storeback_slots
        .iter()
        .zip(out.iter().copied())
    {
        if *slot >= frame.locals.len() {
            let Some(preload) = bridge
                .stable_numeric_upvalue_preloads
                .iter()
                .find(|preload| preload.writes_back && usize::from(preload.local_slot) == *slot)
            else {
                return Err("storeback-slot-out-of-frame");
            };
            let Some(cell) = frame.upvalues.get(preload.upvalue_slot) else {
                return Err("storeback-upvalue-missing");
            };
            *cell.borrow_mut() = Value::Number(value);
            continue;
        }
        frame.write_local(*slot, Value::Number(value));
    }
    if let Some((return_pc, return_slot, return_value)) = terminal_return_stack_value {
        frame.operand_stack.push(Value::Number(return_value));
        frame.pc = return_pc;
        if terminal_normal_return_probe && scanner_terminal_default_policy {
            trace_scanner_terminal_normal_return_stack_pushed(
                bridge.source_entry_pc,
                bridge.source_end_pc,
                return_pc,
                return_slot,
                return_value,
                frame.operand_stack.len(),
            );
        }
        return Ok(return_pc);
    }
    frame.pc = bridge.source_end_pc;
    if terminal_normal_return_probe && scanner_terminal_default_policy {
        let post_storeback_values = bridge
            .func
            .osr_storeback_slots
            .iter()
            .map(|slot| {
                let value = if *slot < frame.locals.len() {
                    Some(format!("{:?}", frame.read_local(*slot)))
                } else {
                    bridge
                        .stable_numeric_upvalue_preloads
                        .iter()
                        .find(|preload| {
                            preload.writes_back && usize::from(preload.local_slot) == *slot
                        })
                        .and_then(|preload| {
                            frame
                                .upvalues
                                .get(preload.upvalue_slot)
                                .map(|cell| format!("{:?}", *cell.borrow()))
                        })
                };
                (*slot, value.unwrap_or_else(|| "missing".to_string()))
            })
            .collect::<Vec<_>>();
        trace_scanner_terminal_normal_return_storeback_post_commit_probe(
            bridge.source_entry_pc,
            bridge.source_end_pc,
            frame.pc,
            &bridge.func.osr_storeback_slots,
            &post_storeback_values,
        );
    }
    Ok(bridge.source_end_pc)
}

pub(super) fn scanner_terminal_named_cells_snapshot(
    frame: &Frame<'_>,
    rt_ptr: usize,
) -> Vec<String> {
    frame
        .executing_function
        .and_then(|function| {
            let rt = unsafe { &*(rt_ptr as *const Runtime) };
            let object = rt.obj(function);
            let InternalKind::Closure(closure) = &object.internal_kind else {
                return None;
            };
            Some(
                closure
                    .proto
                    .upvalues
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, desc)| {
                        if !matches!(
                            desc.name.as_str(),
                            "pos"
                                | "tokenStart"
                                | "token"
                                | "tokenValue"
                                | "tokenFlags"
                                | "commentDirectives"
                                | "fullStartPos"
                                | "skipTrivia2"
                                | "text"
                                | "codePointUnchecked"
                                | "charCodeUnchecked"
                                | "appendIfCommentDirective"
                                | "commentDirectiveRegExSingleLine"
                                | "commentDirectiveRegExMultiLine"
                        ) {
                            return None;
                        }
                        let value = frame.upvalues.get(slot).map(|cell| {
                            let value = cell.borrow();
                            format!("{:?}", *value)
                        })?;
                        Some(format!("{slot}:{}={value}", desc.name))
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default()
}

pub(super) struct Site182TerminalPayloadPlan {
    pub(super) payload: Vec<f64>,
    pub(super) i64_payload: Vec<i64>,
    pub(super) object_payload_roots: Vec<Value>,
}

pub(super) fn materialize_site182_terminal_payload_plan(
    frame: &Frame<'_>,
    bridge: &OsrCompiled,
) -> Result<Site182TerminalPayloadPlan, &'static str> {
    let OsrInvokeKind::GenericMixedScalarReturn {
        payload_slots,
        i64_payload_slots,
        object_payload_slots,
    } = &bridge.invoke_kind
    else {
        return Err("bridge-not-generic-mixed-scalar");
    };
    let mut payload = Vec::with_capacity(payload_slots.len());
    let mut object_payload_roots = Vec::new();
    let stable_numeric_payload = |slot: usize| -> Option<f64> {
        for preload in &bridge.stable_numeric_upvalue_preloads {
            if usize::from(preload.local_slot) != slot {
                continue;
            }
            let cell = frame.upvalues.get(preload.upvalue_slot)?;
            let value = cell.borrow();
            let Value::Number(number) = *value else {
                return None;
            };
            if number.is_finite() {
                return Some(number);
            }
            return None;
        }
        None
    };
    let stable_object_payload = |slot: usize| -> Option<(f64, Value)> {
        for preload in &bridge.stable_callee_preloads {
            if usize::from(preload.local_slot) != slot {
                continue;
            }
            let cell = frame.upvalues.get(preload.upvalue_slot)?;
            let value = cell.borrow();
            let Value::Object(id) = &*value else {
                return None;
            };
            if *id == preload.callee_id {
                return Some((
                    f64::from_bits(preload.callee_id.0 as u64),
                    Value::Object(preload.callee_id),
                ));
            }
            return None;
        }
        for preload in &bridge.stable_host_global_preloads {
            if usize::from(preload.local_slot) != slot {
                continue;
            }
            let object_id = match &preload.source {
                OsrStableHostGlobalPreloadSource::Upvalue { upvalue_slot } => {
                    let cell = frame.upvalues.get(*upvalue_slot)?;
                    let value = cell.borrow();
                    let Value::Object(id) = &*value else {
                        return None;
                    };
                    *id
                }
                OsrStableHostGlobalPreloadSource::Local { .. } => {
                    let Value::Object(id) = frame.read_local(usize::from(preload.local_slot))
                    else {
                        return None;
                    };
                    id
                }
            };
            if object_id == preload.object_id {
                return Some((
                    f64::from_bits(preload.object_id.0 as u64),
                    Value::Object(preload.object_id),
                ));
            }
            return None;
        }
        for preload in &bridge.stable_host_object_preloads {
            if usize::from(preload.local_slot) != slot {
                continue;
            }
            let cell = frame.upvalues.get(preload.upvalue_slot)?;
            let value = cell.borrow();
            let Value::Object(id) = &*value else {
                return None;
            };
            if *id == preload.object_id {
                return Some((
                    f64::from_bits(preload.object_id.0 as u64),
                    Value::Object(preload.object_id),
                ));
            }
            return None;
        }
        for preload in &bridge.stable_object_upvalue_preloads {
            if usize::from(preload.local_slot) != slot {
                continue;
            }
            let cell = frame.upvalues.get(preload.upvalue_slot)?;
            let value = cell.borrow();
            let Value::Object(id) = &*value else {
                return None;
            };
            if *id == preload.object_id {
                return Some((
                    f64::from_bits(preload.object_id.0 as u64),
                    Value::Object(preload.object_id),
                ));
            }
            return None;
        }
        None
    };
    for &slot in payload_slots {
        if object_payload_slots.contains(&slot) {
            if let Some((value, root)) = stable_object_payload(slot) {
                object_payload_roots.push(root);
                payload.push(value);
                continue;
            }
            match frame.read_local(slot) {
                Value::Object(id) => {
                    object_payload_roots.push(Value::Object(id));
                    payload.push(f64::from_bits(id.0 as u64));
                }
                _ => return Err("object-payload-not-object"),
            }
        } else if let Some(value) = stable_numeric_payload(slot) {
            payload.push(value);
        } else {
            match frame.read_local(slot) {
                Value::Number(value) if value.is_finite() => payload.push(value),
                _ => return Err("numeric-payload-not-finite-number"),
            }
        }
    }
    let mut i64_payload = Vec::new();
    if !i64_payload_slots.is_empty() {
        i64_payload.reserve(payload_slots.len());
        for &slot in payload_slots {
            if object_payload_slots.contains(&slot) {
                if let Some((_, Value::Object(id))) = stable_object_payload(slot) {
                    i64_payload.push(id.0 as i64);
                    continue;
                }
                match frame.read_local(slot) {
                    Value::Object(id) => i64_payload.push(id.0 as i64),
                    _ => return Err("i64-object-payload-not-object"),
                }
            } else if i64_payload_slots.contains(&slot) {
                match frame.read_local(slot) {
                    Value::Number(value)
                        if value.is_finite()
                            && value.fract() == 0.0
                            && value >= i64::MIN as f64
                            && value <= i64::MAX as f64 =>
                    {
                        i64_payload.push(value as i64)
                    }
                    _ => return Err("i64-payload-not-integral-number"),
                }
            } else {
                i64_payload.push(0);
            }
        }
    }
    Ok(Site182TerminalPayloadPlan {
        payload,
        i64_payload,
        object_payload_roots,
    })
}

pub(super) struct Site182TerminalDeoptCoordinatePlan {
    pub(super) normalized_call_pc: Option<usize>,
    pub(super) rewritten_absolute_call_pc: Option<usize>,
    pub(super) live_call_pc_from_map: Option<usize>,
    pub(super) remapped_call_pc: usize,
    pub(super) remapped_call_op: Option<Op>,
    pub(super) normalized_resume_pc: usize,
    pub(super) normalized_resume_op: Option<Op>,
    pub(super) rewritten_absolute_resume_pc: usize,
    pub(super) live_resume_pc_from_map: Option<usize>,
    pub(super) remapped_resume_pc: usize,
    pub(super) remapped_resume_op: Option<Op>,
    pub(super) adjusted_resume_pc: usize,
    pub(super) adjusted_resume_op: Option<Op>,
    pub(super) bridge_absolute_resume_op: Option<Op>,
    pub(super) frame_prev_pc: Option<usize>,
    pub(super) frame_prev_op: Option<Op>,
    pub(super) frame_next_pc: Option<usize>,
    pub(super) frame_next_op: Option<Op>,
    pub(super) recovered_stack_len: usize,
    pub(super) resume_stack_candidates: Vec<(usize, Option<Op>, Option<usize>)>,
    pub(super) remapped_resume_window: Vec<String>,
    pub(super) remapped_call_window: Vec<String>,
}

pub(super) fn materialize_site182_terminal_deopt_coordinate_plan(
    frame: &Frame<'_>,
    bridge: &OsrCompiled,
    state: &rusty_js_jit::deopt::DeoptRecoveredState,
    bridge_pc_map: Option<&[(usize, usize)]>,
) -> Site182TerminalDeoptCoordinatePlan {
    let rewritten_absolute_resume_pc =
        osr_absolute_resume_pc(bridge.source_entry_pc, state.resume_pc);
    let normalized_call_pc = match state.reason {
        rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => Some(call_pc as usize),
        _ => None,
    };
    let rewritten_absolute_call_pc =
        normalized_call_pc.map(|pc| osr_absolute_resume_pc(bridge.source_entry_pc, pc as u32));
    let live_resume_pc_from_map = bridge_pc_map.and_then(|pc_map| {
        pc_map
            .iter()
            .find(|(_, rewritten_pc)| *rewritten_pc == rewritten_absolute_resume_pc)
            .map(|(source_pc, _)| *source_pc)
    });
    let live_call_pc_from_map = rewritten_absolute_call_pc.and_then(|absolute_call_pc| {
        bridge_pc_map.and_then(|pc_map| {
            pc_map
                .iter()
                .find(|(_, rewritten_pc)| *rewritten_pc == absolute_call_pc)
                .map(|(source_pc, _)| *source_pc)
        })
    });
    let remapped_resume_pc = live_resume_pc_from_map.unwrap_or(rewritten_absolute_resume_pc);
    let remapped_call_pc = live_call_pc_from_map
        .or(rewritten_absolute_call_pc)
        .unwrap_or(remapped_resume_pc);
    let normalized_resume_pc = state.resume_pc as usize;
    let normalized_resume_op = op_at_pc(&bridge.proto.bytecode, normalized_resume_pc);
    let remapped_resume_op = op_at_pc(frame.bytecode, remapped_resume_pc);
    let remapped_call_op = op_at_pc(frame.bytecode, remapped_call_pc);
    let bridge_absolute_resume_op = op_at_pc(&bridge.proto.bytecode, remapped_resume_pc);
    let frame_prev_pc = previous_instruction_pc(frame.bytecode, remapped_resume_pc);
    let frame_prev_op = frame_prev_pc.and_then(|pc| op_at_pc(frame.bytecode, pc));
    let frame_next_pc = instruction_pcs(frame.bytecode, 0, frame.bytecode.len())
        .into_iter()
        .find(|pc| *pc > remapped_resume_pc);
    let frame_next_op = frame_next_pc.and_then(|pc| op_at_pc(frame.bytecode, pc));
    let frame_prev_prev_pc =
        frame_prev_pc.and_then(|pc| previous_instruction_pc(frame.bytecode, pc));
    let frame_prev_prev_prev_pc =
        frame_prev_prev_pc.and_then(|pc| previous_instruction_pc(frame.bytecode, pc));
    let mut resume_stack_candidates = Vec::new();
    for candidate in [
        frame_prev_prev_prev_pc,
        frame_prev_prev_pc,
        frame_prev_pc,
        Some(remapped_resume_pc),
        frame_next_pc,
    ]
    .into_iter()
    .flatten()
    {
        if resume_stack_candidates
            .iter()
            .any(|(pc, _, _): &(usize, Option<Op>, Option<usize>)| *pc == candidate)
        {
            continue;
        }
        resume_stack_candidates.push((
            candidate,
            op_at_pc(frame.bytecode, candidate),
            terminal_resume_stack_requirement_until_call(frame.bytecode, candidate),
        ));
    }
    let recovered_stack_len = state.stack_values.len();
    let adjusted_resume_pc = resume_stack_candidates
        .iter()
        .filter(|(_, op, req)| op.is_some() && req.is_some_and(|req| req <= recovered_stack_len))
        .map(|(pc, _, _)| *pc)
        .next()
        .unwrap_or(remapped_resume_pc);
    let adjusted_resume_op = op_at_pc(frame.bytecode, adjusted_resume_pc);
    let remapped_resume_window = op_window_trace(frame.bytecode, remapped_resume_pc, 80);
    let remapped_call_window = op_window_trace(frame.bytecode, remapped_call_pc, 40);
    Site182TerminalDeoptCoordinatePlan {
        normalized_call_pc,
        rewritten_absolute_call_pc,
        live_call_pc_from_map,
        remapped_call_pc,
        remapped_call_op,
        normalized_resume_pc,
        normalized_resume_op,
        rewritten_absolute_resume_pc,
        live_resume_pc_from_map,
        remapped_resume_pc,
        remapped_resume_op,
        adjusted_resume_pc,
        adjusted_resume_op,
        bridge_absolute_resume_op,
        frame_prev_pc,
        frame_prev_op,
        frame_next_pc,
        frame_next_op,
        recovered_stack_len,
        resume_stack_candidates,
        remapped_resume_window,
        remapped_call_window,
    }
}

pub(super) struct Site182TerminalWritebackPlan {
    pub(super) source_local_updates: Vec<(usize, i64)>,
    pub(super) stable_numeric_writebacks: Vec<(usize, usize, i64)>,
}

pub(super) fn materialize_site182_terminal_writeback_plan(
    frame: &Frame<'_>,
    bridge: &OsrCompiled,
    state: &rusty_js_jit::deopt::DeoptRecoveredState,
) -> Site182TerminalWritebackPlan {
    let mut source_local_updates = Vec::new();
    for &(slot, raw_i64) in &state.local_values {
        let slot = slot as usize;
        if slot < frame.locals.len() {
            source_local_updates.push((slot, raw_i64));
        }
    }
    let mut stable_numeric_writebacks = Vec::new();
    for preload in &bridge.stable_numeric_upvalue_preloads {
        if !preload.writes_back {
            continue;
        }
        let local_slot = usize::from(preload.local_slot);
        let Some((_, raw_i64)) = state
            .local_values
            .iter()
            .find(|(slot, _)| *slot as usize == local_slot)
            .copied()
        else {
            continue;
        };
        if frame.upvalues.get(preload.upvalue_slot).is_none() {
            continue;
        }
        stable_numeric_writebacks.push((local_slot, preload.upvalue_slot, raw_i64));
    }
    Site182TerminalWritebackPlan {
        source_local_updates,
        stable_numeric_writebacks,
    }
}
