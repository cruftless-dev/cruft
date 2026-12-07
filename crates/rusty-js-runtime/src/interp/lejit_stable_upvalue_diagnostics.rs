
use std::sync::atomic::{AtomicUsize, Ordering};

use super::lejit_entry_deopt::{
    summarize_entry_deopt_domain_maps_for_trace, summarize_entry_deopt_local_payloads_for_trace,
    summarize_entry_deopt_resume_windows_for_trace, summarize_entry_deopt_sites_for_trace,
};
use super::lejit_env::{
    lejit_stable_upvalue_pubadmit_trace_limit, lejit_stable_upvalue_shape_trace_limit,
};
use super::lejit_osr_types::EntryStablePreloadGuard;
use super::runtime_env::runtime_env_truthy;

pub(super) fn trace_lejit_stable_upvalue_pubadmit(
    phase: &str,
    stable_callee_count: usize,
    stable_host_global_count: usize,
    stable_object_upvalue_count: usize,
    direct_leaf_count: usize,
    entry_object_param_slot_count: usize,
    compiled: &rusty_js_jit::CompiledFn,
    entry_this_payload_required: bool,
    path_auto_admissible: bool,
    side_effect_resume_auto_admissible: bool,
    publication: &str,
    reason: &str,
) {
    let Some(limit) = lejit_stable_upvalue_pubadmit_trace_limit() else {
        return;
    };
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > limit {
        return;
    }
    let admitted_after_deopt_gate = path_auto_admissible
        && (compiled.deopt_sites.is_empty() || side_effect_resume_auto_admissible);
    let deopt_summary = if compiled.deopt_sites.is_empty() {
        "none".to_string()
    } else {
        summarize_entry_deopt_sites_for_trace(&compiled.deopt_sites)
    };
    eprintln!(
        "[lejit-stable-upvalue-pubadmit] row={} phase={} stable_callee_count={} stable_host_global_count={} stable_object_upvalue_count={} direct_leaf_count={} entry_object_param_slot_count={} deopt_sites={} deopt_summary={} result_contract_object_or_undefined={} vti={} entry_this_payload_required={} stable_object_upvalue_execute_ready={} path_auto_admissible={} side_effect_resume_auto_admissible={} admitted_after_deopt_gate={} publication={} reason={} next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-STABLE-UPVALUE-PRELOAD-PUBLICATION-ADMISSION-SPLIT-2026-09-15",
        row,
        phase,
        stable_callee_count,
        stable_host_global_count,
        stable_object_upvalue_count,
        direct_leaf_count,
        entry_object_param_slot_count,
        compiled.deopt_sites.len(),
        deopt_summary,
        compiled.entry_object_or_undefined_return,
        compiled.vti_enabled,
        entry_this_payload_required,
        compiled.stable_object_upvalue_entry_execute_ready,
        path_auto_admissible,
        side_effect_resume_auto_admissible,
        admitted_after_deopt_gate,
        publication,
        reason
    );
}

pub(super) fn trace_lejit_stable_upvalue_shape(
    phase: &str,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    guards: &[EntryStablePreloadGuard],
    direct_leaf_count: usize,
    entry_object_param_slot_count: usize,
    compiled: &rusty_js_jit::CompiledFn,
    entry_this_payload_required: bool,
    auto_admissible: bool,
    stable_preload_execute_enabled: bool,
    guards_valid: bool,
    deopt_materialization_context_available: bool,
    outcome: &str,
    denial: &str,
) {
    let Some(limit) = lejit_stable_upvalue_shape_trace_limit() else {
        return;
    };
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > limit {
        return;
    }
    let guard_callee = guards
        .iter()
        .filter(|guard| matches!(guard, EntryStablePreloadGuard::Callee { .. }))
        .count();
    let guard_arg_callee = guards
        .iter()
        .filter(|guard| matches!(guard, EntryStablePreloadGuard::ArgumentCallee { .. }))
        .count();
    let guard_object_upvalue = guards
        .iter()
        .filter(|guard| matches!(guard, EntryStablePreloadGuard::ObjectUpvalue { .. }))
        .count();
    let deopt_summary = if compiled.deopt_sites.is_empty() {
        "none".to_string()
    } else {
        summarize_entry_deopt_sites_for_trace(&compiled.deopt_sites)
    };
    let resume_windows = if compiled.deopt_sites.is_empty() {
        "none".to_string()
    } else {
        summarize_entry_deopt_resume_windows_for_trace(proto, &compiled.deopt_sites)
    };
    let local_payloads = if compiled.deopt_sites.is_empty() {
        "none".to_string()
    } else {
        summarize_entry_deopt_local_payloads_for_trace(proto, &compiled.deopt_sites)
    };
    let domain_maps = if phase == "consume-found" {
        summarize_entry_deopt_domain_maps_for_trace(&compiled.object_field_rmw_deopt_domain_maps)
    } else {
        "post-invoke-skipped".to_string()
    };
    eprintln!(
        "[lejit-stable-upvalue-shape] row={} phase={} source_url={} bytecode_len={} display_name={} guard_callee={} guard_arg_callee={} guard_object_upvalue={} deopt_sites={} deopt_summary={} resume_windows={} local_payloads={} domain_maps={} result_contract_object_or_undefined={} vti={} entry_this_payload_required={} stable_object_upvalue_execute_ready={} direct_leaf_count={} entry_object_param_slot_count={} auto_admissible={} execute_enabled={} guards_valid={} deopt_materialization_context_available={} outcome={} denial={} next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-STABLE-UPVALUE-PRELOAD-PUBLICATION-ADMISSION-SPLIT-2026-09-15",
        row,
        phase,
        proto.source_url,
        proto.bytecode.len(),
        proto.display_name,
        guard_callee,
        guard_arg_callee,
        guard_object_upvalue,
        compiled.deopt_sites.len(),
        deopt_summary,
        resume_windows,
        local_payloads,
        domain_maps,
        compiled.entry_object_or_undefined_return,
        compiled.vti_enabled,
        entry_this_payload_required,
        compiled.stable_object_upvalue_entry_execute_ready,
        direct_leaf_count,
        entry_object_param_slot_count,
        auto_admissible,
        stable_preload_execute_enabled,
        guards_valid,
        deopt_materialization_context_available,
        outcome,
        denial
    );
}

pub(super) fn lejit_stable_upvalue_error_shape_denial_matches(
    guards: &[EntryStablePreloadGuard],
    direct_leaf_count: usize,
    entry_object_param_slot_count: usize,
    compiled: &rusty_js_jit::CompiledFn,
    entry_this_payload_required: bool,
    auto_admissible: bool,
    stable_preload_execute_enabled: bool,
    guards_valid: bool,
    deopt_materialization_context_available: bool,
) -> bool {
    if !runtime_env_truthy("CRUFT_LEJIT_STABLE_UPVALUE_ERROR_SHAPE_DENY") {
        return false;
    }
    let guard_callee = guards
        .iter()
        .filter(|guard| matches!(guard, EntryStablePreloadGuard::Callee { .. }))
        .count();
    let guard_arg_callee = guards
        .iter()
        .filter(|guard| matches!(guard, EntryStablePreloadGuard::ArgumentCallee { .. }))
        .count();
    let guard_object_upvalue = guards
        .iter()
        .filter(|guard| matches!(guard, EntryStablePreloadGuard::ObjectUpvalue { .. }))
        .count();
    guard_callee == 0
        && guard_arg_callee == 0
        && guard_object_upvalue == 2
        && compiled.deopt_sites.len() == 5
        && !compiled.entry_object_or_undefined_return
        && !compiled.vti_enabled
        && entry_this_payload_required
        && compiled.stable_object_upvalue_entry_execute_ready
        && direct_leaf_count == 0
        && entry_object_param_slot_count == 0
        && auto_admissible
        && !stable_preload_execute_enabled
        && guards_valid
        && deopt_materialization_context_available
}

pub(super) fn lejit_stable_upvalue_deopt_payload_bounds_ready(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    lejit_stable_upvalue_deopt_site_payload_bounds_ready(proto, &compiled.deopt_sites)
}

fn lejit_stable_upvalue_deopt_site_payload_bounds_ready(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    lejit_stable_upvalue_deopt_site_payload_bounds_ready_for_local_count(proto.locals.len(), sites)
}

fn lejit_stable_upvalue_deopt_site_payload_bounds_ready_for_local_count(
    local_count: usize,
    sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    sites.iter().all(|site| {
        site.live_locals
            .iter()
            .all(|live| usize::from(live.interp_slot) < local_count)
            && site
                .stack_slots
                .iter()
                .all(|live| live.interp_slot < u16::from(site.stack_depth))
    })
}

#[cfg(test)]
mod tests {
    use super::lejit_stable_upvalue_deopt_site_payload_bounds_ready_for_local_count;
    use rusty_js_jit::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    #[test]
    fn stable_upvalue_deopt_payload_bounds_accept_existing_locals_and_stack() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 0 },
            resume_pc: 1,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(1),
            }],
        }];
        assert!(lejit_stable_upvalue_deopt_site_payload_bounds_ready_for_local_count(2, &sites));
    }

    #[test]
    fn stable_upvalue_deopt_payload_bounds_reject_out_of_range_local() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 0 },
            resume_pc: 1,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 2,
                jit_location: JitLocation::Constant(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        assert!(!lejit_stable_upvalue_deopt_site_payload_bounds_ready_for_local_count(2, &sites));
    }

    #[test]
    fn stable_upvalue_deopt_payload_bounds_reject_out_of_range_stack_slot() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 0 },
            resume_pc: 1,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            }],
        }];
        assert!(!lejit_stable_upvalue_deopt_site_payload_bounds_ready_for_local_count(1, &sites));
    }
}
