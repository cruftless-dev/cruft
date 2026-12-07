
use rusty_js_bytecode::op::{op_from_byte, Op};

use super::lejit_entry_deopt::{
    entry_object_return_callmethod_stack_prefix_domain_map_contract_missing,
    entry_object_return_callmethod_stack_prefix_domain_map_ready,
    entry_object_return_callmethod_stack_prefix_domain_map_required_shape,
    entry_object_return_callmethod_stack_prefix_replay_continuation_allowed,
    entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing,
    entry_object_return_callmethod_stack_prefix_result_materialization_sites_allowed,
    entry_object_return_side_effect_setprop_storeback_sites_allowed,
    summarize_entry_deopt_local_payloads_for_trace, summarize_entry_deopt_resume_windows_for_trace,
    summarize_entry_deopt_sites_for_trace,
};
use super::runtime_env::{cruft_env_var, runtime_env_truthy};

pub(super) fn trace_stable_preload_invoke_refusal(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    method: &str,
    args_len: usize,
    guard_count: usize,
    receiver: &str,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_STABLE_PRELOAD_INVOKE_REFUSAL_TRACE") {
        return;
    }
    if cruft_env_var("CRUFT_LEJIT_STABLE_PRELOAD_INVOKE_REFUSAL_TRACE_NAME")
        .is_ok_and(|name| name != proto.display_name)
    {
        return;
    }
    static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if row >= 64 {
        return;
    }
    eprintln!(
        "[lejit-stable-preload-invoke-refusal] row={row} name={} method={} params={} args={} guard_count={} deopt_sites={} deopt={} resume_windows={} local_payloads={} receiver={} next=P-PERF-OPCALL-GENERIC-DISPATCH-DIRECT-CALLEE-ADMISSION-2026-08-23",
        proto.display_name,
        method,
        proto.params,
        args_len,
        guard_count,
        compiled.deopt_sites.len(),
        summarize_entry_deopt_sites_for_trace(&compiled.deopt_sites),
        summarize_entry_deopt_resume_windows_for_trace(proto, &compiled.deopt_sites),
        summarize_entry_deopt_local_payloads_for_trace(proto, &compiled.deopt_sites),
        receiver,
    );
}

pub(super) fn trace_generic_opcall_site135_resume_lease(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    args_len: usize,
    owner_closure_id: Option<rusty_js_gc::ObjectId>,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_GENERIC_OPCALL_SITE135_RESUME_TRACE") {
        return;
    }
    static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if row >= 64 {
        return;
    }
    eprintln!(
        "[lejit-generic-opcall-site135-resume] row={row} name={} params={} args={} owner_closure_id={} deopt={} resume_windows={} action=leased-typed-packet-consumer",
        proto.display_name,
        proto.params,
        args_len,
        owner_closure_id.map(|id| id.0.to_string()).unwrap_or_else(|| "none".to_string()),
        summarize_entry_deopt_sites_for_trace(&compiled.deopt_sites),
        summarize_entry_deopt_resume_windows_for_trace(proto, &compiled.deopt_sites),
    );
}

pub(super) fn lejit_single_payload_storeback_contract_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> String {
    let mut helper_bailouts = 0usize;
    let mut side_effect_call_errors = 0usize;
    let mut setprop_call_errors = 0usize;
    let mut call_method_errors = 0usize;
    let mut tail_call_method_errors = 0usize;
    let mut other_call_errors = 0usize;
    let mut live_local_payload_sites = 0usize;
    let mut stack_payload_sites = 0usize;
    for site in sites {
        if !site.live_locals.is_empty() {
            live_local_payload_sites += 1;
        }
        if site.stack_depth != 0 || !site.stack_slots.is_empty() {
            stack_payload_sites += 1;
        }
        match site.reason {
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. } => {
                helper_bailouts += 1;
            }
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => {
                side_effect_call_errors += 1;
                match proto
                    .bytecode
                    .get(call_pc as usize)
                    .and_then(|byte| op_from_byte(*byte))
                {
                    Some(Op::SetPropStrict) => setprop_call_errors += 1,
                    Some(Op::CallMethod) => call_method_errors += 1,
                    Some(Op::TailCallMethod) => tail_call_method_errors += 1,
                    _ => other_call_errors += 1,
                }
            }
            _ => {}
        }
    }
    let covered_tail_setprop =
        entry_object_return_side_effect_setprop_storeback_sites_allowed(proto, sites);
    let first_missing = if covered_tail_setprop {
        "covered-tail-setprop-storeback"
    } else if helper_bailouts != 0 && (live_local_payload_sites != 0 || stack_payload_sites != 0) {
        "helper-resume-payload-reconstruction"
    } else if call_method_errors != 0 || tail_call_method_errors != 0 {
        "callmethod-side-effect-transaction"
    } else if helper_bailouts != 0 {
        "helper-resume-contract"
    } else if setprop_call_errors != 0 {
        "multi-setprop-storeback-contract"
    } else {
        "unclassified-deopt-storeback-contract"
    };
    format!(
        "helper_bailouts={} side_effect_call_errors={} setprop_call_errors={} call_method_errors={} tail_call_method_errors={} other_call_errors={} live_local_payload_sites={} stack_payload_sites={} covered_tail_setprop={} first_missing={}",
        helper_bailouts,
        side_effect_call_errors,
        setprop_call_errors,
        call_method_errors,
        tail_call_method_errors,
        other_call_errors,
        live_local_payload_sites,
        stack_payload_sites,
        covered_tail_setprop,
        first_missing
    )
}

pub(super) fn lejit_object_return_side_effect_materialization_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    let mut side_effect_call_errors = 0usize;
    let mut non_side_effect_sites = 0usize;
    let mut call_method_errors = 0usize;
    let mut callmethod_replay_resume_sites = 0usize;
    let mut callmethod_zero_stack_route_below_call_sites = 0usize;
    let mut tail_call_method_errors = 0usize;
    let mut live_local_payload_sites = 0usize;
    let mut stack_prefix_payload_sites = 0usize;
    let mut domain_map_matches = 0usize;
    let mut ready_domain_map_matches = 0usize;
    let mut replay_continuation_allowed_sites = 0usize;
    let mut materialized_live_slots = 0usize;
    let mut materialized_stack_slots = 0usize;
    let mut details = Vec::new();
    for (site_id, site) in sites.iter().enumerate() {
        let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
            non_side_effect_sites += 1;
            details.push(format!(
                "site{}:reason{:?}:resume_pc{}:locals{}:stack_depth{}:stack_slots{}",
                site_id,
                site.reason,
                site.resume_pc,
                site.live_locals.len(),
                site.stack_depth,
                site.stack_slots.len()
            ));
            continue;
        };
        side_effect_call_errors += 1;
        let op_name = match proto
            .bytecode
            .get(call_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
        {
            Some(Op::CallMethod) => {
                call_method_errors += 1;
                "CallMethod"
            }
            Some(Op::TailCallMethod) => {
                tail_call_method_errors += 1;
                "TailCallMethod"
            }
            Some(Op::SetPropStrict) => "SetPropStrict",
            _ => "Other",
        };
        let callmethod_replay_resume = matches!(op_name, "CallMethod")
            && site.resume_pc == call_pc
            && site.stack_depth == 0
            && site.stack_slots.is_empty();
        if callmethod_replay_resume {
            callmethod_replay_resume_sites += 1;
            if !site.live_locals.is_empty() {
                callmethod_zero_stack_route_below_call_sites += 1;
            }
        }
        if !site.live_locals.is_empty() {
            live_local_payload_sites += 1;
        }
        if site.stack_depth != 0 || !site.stack_slots.is_empty() {
            stack_prefix_payload_sites += 1;
        }
        if entry_object_return_callmethod_stack_prefix_replay_continuation_allowed(
            proto,
            site,
            domain_maps,
        ) {
            replay_continuation_allowed_sites += 1;
        }
        let domain_map = domain_maps
            .iter()
            .find(|map| map.resume_pc == site.resume_pc);
        if let Some(map) = domain_map {
            domain_map_matches += 1;
            if map.ready_for_mixed_domain_frame_snapshot
                && (!matches!(op_name, "CallMethod" | "TailCallMethod")
                    || entry_object_return_callmethod_stack_prefix_domain_map_ready(site, map))
            {
                ready_domain_map_matches += 1;
            }
            materialized_live_slots += site
                .live_locals
                .iter()
                .filter(|live| map.materialized_local_slots.contains(&live.interp_slot))
                .count();
            materialized_stack_slots += site
                .stack_slots
                .iter()
                .filter(|slot| map.object_stack_indices.contains(&(slot.interp_slot as u8)))
                .count();
        }
        let resume_window =
            summarize_entry_deopt_resume_windows_for_trace(proto, std::slice::from_ref(site));
        let required_shape = entry_object_return_callmethod_stack_prefix_domain_map_required_shape(
            proto, true, site,
        )
        .map(|shape| {
            format!(
                "resume{}:stack{:?}:locals{:?}",
                shape.resume_pc, shape.object_stack_indices, shape.materialized_local_slots
            )
        })
        .unwrap_or_else(|| "none".to_string());
        details.push(format!(
            "site{}:op{}:call_pc{}:resume_pc{}:locals{}:stack_depth{}:stack_slots{}:callmethod_replay_resume{}:domain_map{}:ready{}:required_shape{}:window{}",
            site_id,
            op_name,
            call_pc,
            site.resume_pc,
            site.live_locals.len(),
            site.stack_depth,
            site.stack_slots.len(),
            callmethod_replay_resume,
            domain_map.is_some(),
            domain_map.is_some_and(|map| map.ready_for_mixed_domain_frame_snapshot),
            required_shape,
            resume_window
        ));
    }
    let stack_prefix_domain_map_missing =
        entry_object_return_callmethod_stack_prefix_domain_map_contract_missing(
            proto,
            true,
            sites,
            domain_maps,
        );
    let stack_prefix_replay_continuation_missing =
        entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
            proto,
            true,
            sites,
            domain_maps,
        );
    let stack_prefix_result_materialization_allowed =
        entry_object_return_callmethod_stack_prefix_result_materialization_sites_allowed(
            proto,
            true,
            sites,
            domain_maps,
        );
    let below_call_storage_route_allowed =
        super::lejit_entry_deopt::entry_object_return_callmethod_below_call_storage_route_sites_allowed(
            proto,
            true,
            sites,
            domain_maps,
        );
    let first_missing = if side_effect_call_errors == 0 {
        if non_side_effect_sites != 0 {
            "object-return-deopt-reason-route-away"
        } else {
            "no-side-effect-call-error-site"
        }
    } else if callmethod_zero_stack_route_below_call_sites != 0 {
        "callmethod-route-below-call-storage-update-contract"
    } else if callmethod_replay_resume_sites != 0 {
        "callmethod-replay-resume-materialization-contract"
    } else if call_method_errors != 0 || tail_call_method_errors != 0 {
        if stack_prefix_domain_map_missing {
            "callmethod-stack-prefix-domain-map-contract"
        } else if stack_prefix_replay_continuation_missing {
            "callmethod-stack-prefix-replay-continuation-contract"
        } else if stack_prefix_result_materialization_allowed || below_call_storage_route_allowed {
            "none"
        } else if stack_prefix_payload_sites != 0 {
            "callmethod-stack-prefix-result-materialization-contract"
        } else if live_local_payload_sites != 0
            && ready_domain_map_matches != side_effect_call_errors
        {
            "callmethod-live-local-domain-map"
        } else {
            "callmethod-side-effect-result-materialization-contract"
        }
    } else if domain_map_matches != side_effect_call_errors {
        "side-effect-domain-map"
    } else if ready_domain_map_matches != side_effect_call_errors {
        "side-effect-ready-domain-map"
    } else {
        "side-effect-materialization-contract"
    };
    format!(
        "side_effect_call_errors={} non_side_effect_sites={} call_method_errors={} callmethod_replay_resume_sites={} callmethod_zero_stack_route_below_call_sites={} tail_call_method_errors={} live_local_payload_sites={} stack_prefix_payload_sites={} domain_map_matches={} ready_domain_map_matches={} replay_continuation_allowed_sites={} materialized_live_slots={} materialized_stack_slots={} stack_prefix_domain_map_missing={} stack_prefix_replay_continuation_missing={} stack_prefix_result_materialization_allowed={} below_call_storage_route_allowed={} first_missing={} details=[{}]",
        side_effect_call_errors,
        non_side_effect_sites,
        call_method_errors,
        callmethod_replay_resume_sites,
        callmethod_zero_stack_route_below_call_sites,
        tail_call_method_errors,
        live_local_payload_sites,
        stack_prefix_payload_sites,
        domain_map_matches,
        ready_domain_map_matches,
        replay_continuation_allowed_sites,
        materialized_live_slots,
        materialized_stack_slots,
        stack_prefix_domain_map_missing,
        stack_prefix_replay_continuation_missing,
        stack_prefix_result_materialization_allowed,
        below_call_storage_route_allowed,
        first_missing,
        details.join(";")
    )
}

pub(super) fn lejit_object_return_side_effect_materialization_next_pipeline(
    summary: &str,
) -> &'static str {
    if summary.contains("first_missing=object-return-deopt-reason-route-away") {
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-OBJECT-RETURN-DEOPT-REASON-SURFACE-2026-10-03"
    } else if summary.contains("first_missing=callmethod-route-below-call-storage-update-contract")
    {
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-ROUTE-BELOW-CALL-STORAGE-UPDATE-2026-10-03"
    } else {
        "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-OBJECT-RETURN-SIDEEFFECT-DEOPT-MATERIALIZATION-2026-10-03"
    }
}

pub(super) fn lejit_object_return_side_effect_materialization_first_missing(
    summary: &str,
) -> &'static str {
    if summary.contains("first_missing=object-return-deopt-reason-route-away") {
        "object-return-deopt-reason-surface"
    } else if summary.contains("first_missing=callmethod-route-below-call-storage-update-contract")
    {
        "callmethod-route-below-call-storage-update"
    } else {
        "object-return-side-effect-deopt"
    }
}

pub(super) fn lejit_helper_resume_payload_reconstruction_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> String {
    let mut helper_parts = Vec::new();
    let mut helper_sites = 0usize;
    let mut helper_live_local_payloads = 0usize;
    let mut helper_stack_payloads = 0usize;
    let mut register_backed_payloads = 0usize;
    let mut stackslot_backed_payloads = 0usize;
    let mut constant_payloads = 0usize;
    let mut register_add_payloads = 0usize;
    for (site_id, site) in sites.iter().enumerate() {
        let rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } = site.reason else {
            continue;
        };
        helper_sites += 1;
        helper_live_local_payloads += site.live_locals.len();
        helper_stack_payloads += site.stack_slots.len();
        let mut payload_parts = Vec::new();
        for live in site.live_locals.iter().chain(site.stack_slots.iter()) {
            match live.jit_location {
                rusty_js_jit::deopt::JitLocation::Register(reg) => {
                    register_backed_payloads += 1;
                    payload_parts.push(format!("local{}=reg{}", live.interp_slot, reg));
                }
                rusty_js_jit::deopt::JitLocation::StackSlot(offset) => {
                    stackslot_backed_payloads += 1;
                    payload_parts.push(format!("local{}=stack{}", live.interp_slot, offset));
                }
                rusty_js_jit::deopt::JitLocation::Constant(value) => {
                    constant_payloads += 1;
                    payload_parts.push(format!("local{}=const{}", live.interp_slot, value));
                }
                rusty_js_jit::deopt::JitLocation::RegisterAdd { lhs, rhs } => {
                    register_add_payloads += 1;
                    payload_parts.push(format!("local{}=reg{}+reg{}", live.interp_slot, lhs, rhs));
                }
            }
        }
        let resume_window =
            summarize_entry_deopt_resume_windows_for_trace(proto, std::slice::from_ref(site));
        helper_parts.push(format!(
            "site{}:helper{}:resume_pc{}:locals{}:stack_depth{}:stack_slots{}:payloads{}:window{}",
            site_id,
            helper_id,
            site.resume_pc,
            site.live_locals.len(),
            site.stack_depth,
            site.stack_slots.len(),
            payload_parts.join("|"),
            resume_window
        ));
    }
    let materialization_ready = helper_sites != 0
        && stackslot_backed_payloads == 0
        && register_add_payloads == 0
        && helper_stack_payloads == 0;
    let first_missing = if helper_sites == 0 {
        "no-helper-bailout"
    } else if stackslot_backed_payloads != 0 || register_add_payloads != 0 {
        "non-register-helper-payload-materialization"
    } else if helper_stack_payloads != 0 {
        "helper-operand-stack-payload-reconstruction"
    } else {
        "helper-live-local-register-payload-publication"
    };
    format!(
        "helper_sites={} helper_live_local_payloads={} helper_stack_payloads={} register_backed_payloads={} stackslot_backed_payloads={} constant_payloads={} register_add_payloads={} materialization_ready={} first_missing={} helper_details=[{}]",
        helper_sites,
        helper_live_local_payloads,
        helper_stack_payloads,
        register_backed_payloads,
        stackslot_backed_payloads,
        constant_payloads,
        register_add_payloads,
        materialization_ready,
        first_missing,
        helper_parts.join(";")
    )
}

pub(super) fn lejit_helper67_stackslot0_materialization_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    let mut matched_sites = 0usize;
    let mut domain_map_matches = 0usize;
    let mut ready_domain_map_matches = 0usize;
    let mut materialized_slot_matches = 0usize;
    let mut object_domain_matches = 0usize;
    let mut numeric_domain_matches = 0usize;
    let mut f64_bits_domain_matches = 0usize;
    let mut owned_string_domain_matches = 0usize;
    let mut details = Vec::new();
    for (site_id, site) in sites.iter().enumerate() {
        let rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } = site.reason else {
            continue;
        };
        if helper_id != 67 {
            continue;
        }
        for live in &site.live_locals {
            let rusty_js_jit::deopt::JitLocation::StackSlot(offset) = live.jit_location else {
                continue;
            };
            if offset != 0 {
                continue;
            }
            matched_sites += 1;
            let domain_map = domain_maps
                .iter()
                .find(|map| map.resume_pc == site.resume_pc);
            let (
                domain_map_present,
                ready,
                materialized,
                object_domain,
                numeric_domain,
                f64_bits_domain,
                owned_string_domain,
            ) = if let Some(map) = domain_map {
                domain_map_matches += 1;
                if map.ready_for_mixed_domain_frame_snapshot {
                    ready_domain_map_matches += 1;
                }
                let materialized = map.materialized_local_slots.contains(&live.interp_slot);
                if materialized {
                    materialized_slot_matches += 1;
                }
                let object_domain = map.object_local_slots.contains(&live.interp_slot);
                if object_domain {
                    object_domain_matches += 1;
                }
                let numeric_domain = map.numeric_local_slots.contains(&live.interp_slot);
                if numeric_domain {
                    numeric_domain_matches += 1;
                }
                let f64_bits_domain = map.f64_bits_local_slots.contains(&live.interp_slot);
                if f64_bits_domain {
                    f64_bits_domain_matches += 1;
                }
                let owned_string_domain = map.owned_string_local_slots.contains(&live.interp_slot);
                if owned_string_domain {
                    owned_string_domain_matches += 1;
                }
                (
                    true,
                    map.ready_for_mixed_domain_frame_snapshot,
                    materialized,
                    object_domain,
                    numeric_domain,
                    f64_bits_domain,
                    owned_string_domain,
                )
            } else {
                (false, false, false, false, false, false, false)
            };
            let resume_window =
                summarize_entry_deopt_resume_windows_for_trace(proto, std::slice::from_ref(site));
            details.push(format!(
                "site{}:resume_pc{}:local{}=stack{}:domain_map_present{}:ready{}:materialized{}:object{}:numeric{}:f64_bits{}:owned_string{}:window{}",
                site_id,
                site.resume_pc,
                live.interp_slot,
                offset,
                domain_map_present,
                ready,
                materialized,
                object_domain,
                numeric_domain,
                f64_bits_domain,
                owned_string_domain,
                resume_window
            ));
        }
    }
    let carrier_ready = matched_sites != 0
        && matched_sites == ready_domain_map_matches
        && matched_sites == materialized_slot_matches
        && matched_sites
            == object_domain_matches
                + numeric_domain_matches
                + f64_bits_domain_matches
                + owned_string_domain_matches;
    let first_missing = if matched_sites == 0 {
        "no-helper67-stackslot0-live-local"
    } else if domain_map_matches != matched_sites {
        "helper67-stackslot0-domain-map"
    } else if ready_domain_map_matches != matched_sites {
        "helper67-stackslot0-ready-domain-map"
    } else if materialized_slot_matches != matched_sites {
        "helper67-stackslot0-materialized-local-slot"
    } else if object_domain_matches
        + numeric_domain_matches
        + f64_bits_domain_matches
        + owned_string_domain_matches
        != matched_sites
    {
        "helper67-stackslot0-local-domain-kind"
    } else {
        "helper67-stackslot0-carrier-ready"
    };
    format!(
        "helper67_stackslot0_sites={} domain_map_matches={} ready_domain_map_matches={} materialized_slot_matches={} object_domain_matches={} numeric_domain_matches={} f64_bits_domain_matches={} owned_string_domain_matches={} carrier_ready={} first_missing={} details=[{}]",
        matched_sites,
        domain_map_matches,
        ready_domain_map_matches,
        materialized_slot_matches,
        object_domain_matches,
        numeric_domain_matches,
        f64_bits_domain_matches,
        owned_string_domain_matches,
        carrier_ready,
        first_missing,
        details.join(";")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_jit::deopt::JitLocation;

    fn test_proto(
        display_name: &str,
        params: u16,
        bytecode: Vec<u8>,
    ) -> rusty_js_bytecode::compiler::FunctionProto {
        rusty_js_bytecode::compiler::FunctionProto {
            bytecode,
            constants: rusty_js_bytecode::constants::ConstantsPool::new(),
            params,
            display_name: display_name.to_string(),
            function_length: params,
            has_simple_parameters: true,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: Vec::new(),
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: std::rc::Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: false,
            is_method: false,
            arguments_forbidden: false,
            is_class_constructor: false,
        }
    }

    #[test]
    fn object_return_callmethod_replay_resume_routes_below_call_storage_update() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(2);
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let proto = test_proto("countFrames", 1, bytecode);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: call_pc as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: call_pc as u32,
            object_local_slots: vec![1],
            numeric_local_slots: vec![3],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1, 3],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        let summary =
            lejit_object_return_side_effect_materialization_summary(&proto, &sites, &domain_maps);

        assert!(summary.contains("callmethod_replay_resume_sites=1"));
        assert!(summary.contains("callmethod_zero_stack_route_below_call_sites=1"));
        assert!(
            summary.contains("first_missing=callmethod-route-below-call-storage-update-contract")
        );
        assert_eq!(
            lejit_object_return_side_effect_materialization_next_pipeline(&summary),
            "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-ROUTE-BELOW-CALL-STORAGE-UPDATE-2026-10-03"
        );
        assert_eq!(
            lejit_object_return_side_effect_materialization_first_missing(&summary),
            "callmethod-route-below-call-storage-update"
        );
    }
}
