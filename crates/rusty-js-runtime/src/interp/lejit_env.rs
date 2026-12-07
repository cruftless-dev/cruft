
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    OnceLock,
};

use super::{
    cruft_env_var, cruft_env_var_os, env_flag_memo, runtime_env_truthy,
    runtime_env_truthy_or_default_unless_disabled,
};

#[derive(Clone, Copy)]
pub(super) struct OsrScalarReturnPolicy {
    pub(super) direct_leaf_scalar_return_override: Option<bool>,
    pub(super) typed_array_scalar_return_enabled: bool,
    pub(super) typed_array_bound_elided_compile_probe: bool,
    pub(super) typed_array_nested_storeback_admit_enabled: bool,
    pub(super) typed_array_role_filtered_storeback_admit_enabled: bool,
    pub(super) typed_array_role_filtered_storeback_shape_probe: bool,
    pub(super) packed_array_scalar_return_enabled: bool,
    pub(super) generic_mixed_scalar_return_override: Option<bool>,
}

fn osr_scalar_return_policy_from_env() -> OsrScalarReturnPolicy {
    let enabled = |name| {
        cruft_env_var(name)
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    };
    OsrScalarReturnPolicy {
        direct_leaf_scalar_return_override: cruft_env_var("CRUFT_LEJIT_DIRECT_LEAF_SCALAR_RETURN")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true")),
        typed_array_scalar_return_enabled: enabled("CRUFT_LEJIT_TYPED_ARRAY_SCALAR_RETURN"),
        typed_array_bound_elided_compile_probe: enabled(
            "CRUFT_LEJIT_TYPED_ARRAY_BOUND_ELIDED_ABI_COMPILE_PROBE",
        ),
        typed_array_nested_storeback_admit_enabled: cruft_env_var(
            "CRUFT_LEJIT_TYPED_ARRAY_NESTED_STOREBACK_ADMIT",
        )
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off")))
        .unwrap_or(true),
        typed_array_role_filtered_storeback_admit_enabled: cruft_env_var(
            "CRUFT_LEJIT_TYPED_ARRAY_ROLE_FILTERED_STOREBACK_ADMIT",
        )
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true),
        typed_array_role_filtered_storeback_shape_probe: enabled(
            "CRUFT_LEJIT_TYPED_ARRAY_ROLE_FILTERED_STOREBACK_SHAPE_PROBE",
        ),
        packed_array_scalar_return_enabled: cruft_env_var("CRUFT_LEJIT_PACKED_ARRAY_SCALAR_RETURN")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(true),
        generic_mixed_scalar_return_override: cruft_env_var(
            "CRUFT_LEJIT_GENERIC_MIXED_SCALAR_RETURN",
        )
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true")),
    }
}

pub(super) fn osr_scalar_return_policy() -> OsrScalarReturnPolicy {
    if cfg!(test) {
        return osr_scalar_return_policy_from_env();
    }
    static POLICY: OnceLock<OsrScalarReturnPolicy> = OnceLock::new();
    *POLICY.get_or_init(osr_scalar_return_policy_from_env)
}

pub const OSR_BACK_EDGE_THRESHOLD: u32 = 1000;

pub fn osr_back_edge_threshold() -> u32 {
    static T: OnceLock<u32> = OnceLock::new();
    *T.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| v.max(1))
            .unwrap_or(OSR_BACK_EDGE_THRESHOLD)
    })
}

pub(super) fn lejit_osr_invoke_site_denied(site_pc: usize) -> bool {
    static DENY: OnceLock<Option<Vec<usize>>> = OnceLock::new();
    DENY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OSR_INVOKE_DENY_SITE")
            .ok()
            .map(|raw| {
                raw.split(',')
                    .filter_map(|part| part.trim().parse::<usize>().ok())
                    .collect::<Vec<_>>()
            })
            .filter(|sites| !sites.is_empty())
    })
    .as_ref()
    .map(|sites| sites.contains(&site_pc))
    .unwrap_or(false)
}

pub(super) fn lejit_entry_focused_compile_probe_name() -> Option<&'static str> {
    static CACHED: OnceLock<Option<String>> = OnceLock::new();
    CACHED
        .get_or_init(|| cruft_env_var("CRUFT_LEJIT_ENTRY_FOCUSED_COMPILE_PROBE_NAME").ok())
        .as_deref()
        .filter(|name| !name.is_empty())
}

pub(super) fn lejit_stable_string_return_preload_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_STABLE_STRING_RETURN_PRELOAD_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_TIMING")
            .or_else(|_| cruft_env_var("CRUFT_OSR_TIMING"))
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_backedge_phase_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_BACKEDGE_PHASE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_backedge_phase_detail_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_BACKEDGE_PHASE_DETAIL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_invoke_detail_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_INVOKE_DETAIL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn scanner_codeunit_shell_timing_enabled() -> bool {
    cruft_env_var_os("CRUFT_LEJIT_SCANNER_CODEUNIT_SHELL_TIMING").is_some()
}

pub(super) fn sampled_string_fnv_checksum_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_SAMPLED_STRING_FNV_CHECKSUM_PROBE",
            "CRUFT_LEJIT_SAMPLED_STRING_FNV_CHECKSUM_DEFAULT_DISABLE",
        )
    })
}

pub(super) fn lejit_scanner_pc2804_natural_terminal_state_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_SCANNER_PC2804_NATURAL_TERMINAL_STATE_PROBE")
    })
}

pub(super) fn lejit_arrow_prefix_source_entry_hook_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_ARROW_PREFIX_SOURCE_ENTRY_HOOK_TRACE"))
}

pub(super) fn lejit_arrow_prefix_source_entry_execute_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_ARROW_PREFIX_SOURCE_ENTRY_EXECUTE"))
}

pub(super) fn lejit_interpreter_specialized_hook_ladder_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        lejit_fannkuch_whole_body_execute_probe()
            || lejit_fannkuch_generated_whole_body_probe()
            || lejit_fannkuch_coalesced_tail_execute_probe()
            || lejit_fannkuch_generated_coalesced_tail_probe()
            || lejit_fannkuch_post319_whole_region_execute_probe()
            || lejit_fannkuch_post319_generated_whole_region_probe()
            || lejit_fannkuch_permutation_advance_execute_probe()
            || lejit_fannkuch_generated_permutation_advance_probe()
            || lejit_fannkuch_score_advance_execute_probe()
            || lejit_fannkuch_generated_score_advance_probe()
            || lejit_fannkuch_site485_swap_trip_execute_probe()
            || lejit_fannkuch_site485_generated_swap_trip_probe()
            || lejit_arrow_prefix_source_entry_hook_trace_enabled()
            || lejit_arrow_prefix_source_entry_execute_enabled()
            || lejit_site338_post343_condition_pc_reachability_witness()
            || lejit_site338_post343_tail_reachability_probe()
            || lejit_site338_post343_outer_induction_backedge_segment_execute()
            || lejit_scanner_pc2804_natural_terminal_state_probe_enabled()
    })
}

pub(super) fn lejit_upvalue_read_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_UPVALUE_READ_TRACE"))
}

pub(super) fn lejit_upvalue_write_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_UPVALUE_WRITE_TRACE"))
}

pub(super) fn lejit_json_neutral_record_generation_batch_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_JSON_NEUTRAL_RECORD_GENERATION_BATCH_PROBE")
    })
}

pub(super) fn lejit_loadlocal_object_payload_classifier_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_LOADLOCAL_OBJECT_PAYLOAD_CLASSIFIER"))
}

pub(super) fn lejit_script_var_global_bind_fast_path_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_SCRIPT_VAR_GLOBAL_BIND_FAST_PATH_DEFAULT_DISABLE")
    })
}

pub(super) fn lejit_script_var_global_bind_fast_path_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_SCRIPT_VAR_GLOBAL_BIND_FAST_PATH_TRACE"))
}

pub(super) fn lejit_callmethod_runtime_fact_derived_policy_execute_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_CALLMETHOD_RUNTIME_FACT_DERIVED_POLICY_EXECUTE")
    })
}

pub(super) fn lejit_dynamic_call_generated_liveness_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_DYNAMIC_CALL_GENERATED_LIVENESS_PROBE"))
}

pub(super) fn lejit_call_frontdoor_observers_enabled() -> bool {
    if cfg!(test) {

        return true;
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        lejit_call_arity_shape_counters_enabled()
            || lejit_spectral_pair_fact_trace_enabled()
            || cruft_env_var("CRUFT_LEJIT_CALL_ARG_OBJECT_PAYLOAD_PUBLICATION_CLASSIFIER")
                .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                .unwrap_or(false)
            || runtime_env_truthy("CRUFT_LEJIT_TYPESCRIPT_COMPARATOR_PAIR_FOCUSED_TRACE")
            || lejit_dynamic_call_generated_liveness_probe_enabled()
            || lejit_acorn_parser_callgraph_progress_witness_enabled()
    })
}

pub(super) fn lejit_call_inner_observers_enabled() -> bool {
    if cfg!(test) {
        return true;
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_LARGE_NONENTRY_CLASSIFIER_TIMING")
            || runtime_env_truthy("CRUFT_LEJIT_NUMERIC_STOREBACK_PREDISPATCH_TIMING")
            || runtime_env_truthy("CRUFT_LEJIT_NUMERIC_STOREBACK_SPARSE_PHASE_TIMING")
            || lejit_call_inner_dispatch_timing_enabled()
            || lejit_compartment_call_dispatch_timing_enabled()
            || lejit_call_inner_sparse_timing_enabled()
            || lejit_call_preframe_sparse_timing_enabled()
    })
}

pub(super) fn lejit_runtime_payload_no_payload_pop_discard_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_NOPAYLOAD_POP_DISCARD_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_method2_value_payload_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_VALUE_PAYLOAD_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_method2_loadlocal_continuation_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_LOADLOCAL_CONTINUATION_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_method2_loadlocal_frame_state_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_LOADLOCAL_FRAME_STATE_WITNESS")
    })
}

pub(super) fn lejit_runtime_payload_method2_value_continuation_choice_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_VALUE_CONTINUATION_CHOICE_WITNESS")
    })
}

pub(super) fn lejit_runtime_payload_method2_receiver_marker_continuation_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_RECEIVER_MARKER_CONTINUATION_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_method2_shifted_pop_induction_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_METHOD2_SHIFTED_POP_INDUCTION_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_consumer_generated_call_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_GENERATED_CALL_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_consumer_deopt_install_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_DEOPT_INSTALL_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_consumer_deopt_pc_coordinate_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_DEOPT_PC_COORDINATE_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_consumer_deopt_source_pc_policy_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_DEOPT_SOURCE_PC_POLICY_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_consumer_phase_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_PHASE_TIMING"))
}

pub(super) fn lejit_runtime_payload_consumer_census_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_CENSUS"))
}

pub(super) fn lejit_runtime_payload_consumer_storeback_commit_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CONSUMER_STOREBACK_COMMIT_TRACE")
    })
}

pub(super) fn lejit_runtime_payload_callmethod_stack_sideeffect_execute_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CALLMETHOD_STACK_SIDEEFFECT_EXECUTE_PROBE")
    })
}

pub(super) fn lejit_runtime_payload_callmethod_stack_substr_contract_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CALLMETHOD_STACK_SUBSTR_CONTRACT_WITNESS")
    })
}

pub(super) fn lejit_runtime_payload_callmethod_stack_substr_candidate_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CALLMETHOD_STACK_SUBSTR_CANDIDATE_WITNESS")
    })
}

pub(super) fn lejit_runtime_payload_callmethod_stack_substr_execute_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_RUNTIME_PAYLOAD_CALLMETHOD_STACK_SUBSTR_EXECUTE_PROBE")
    })
}

pub(super) fn lejit_call_side_effect_narrow_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_CALL_SIDE_EFFECT_NARROW_PROBE"))
}

fn terminal_callmethod_return_normal_return_mouth_gate_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_TERMINAL_CALLMETHOD_RETURN_NORMAL_RETURN_MOUTH_GATE")
    })
}

pub(super) fn terminal_callmethod_return_liveness_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        runtime_env_truthy("CRUFT_LEJIT_TERMINAL_CALLMETHOD_RETURN_LIVENESS_PROBE")
            && !terminal_callmethod_return_normal_return_mouth_gate_enabled()
            && (lejit_dynamic_call_generated_liveness_probe_enabled()
                || runtime_env_truthy("CRUFT_LEJIT_TERMINAL_CALLMETHOD_RETURN_REENTRY_PROBE"))
    })
}

pub(super) fn terminal_callmethod_return_resume_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_TERMINAL_CALLMETHOD_RETURN_RESUME_PROBE"))
}

pub(super) fn lejit_acorn_parser_callgraph_progress_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_ACORN_PARSER_CALLGRAPH_PROGRESS_WITNESS"))
}

pub(super) fn lejit_acorn_site564_cursor_writeback_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_ACORN_SITE564_CURSOR_WRITEBACK_WITNESS"))
}

pub(super) fn lejit_packed_range_membership_shell_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED
        .get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_PACKED_RANGE_MEMBERSHIP_SHELL_DISABLE"))
}

pub(super) fn lejit_reflect_set_false_trace_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_REFLECT_SET_FALSE_TRACE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn lejit_stable_upvalue_shape_trace_limit() -> Option<usize> {
    cruft_env_var("CRUFT_LEJIT_STABLE_UPVALUE_SHAPE_TRACE_LIMIT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .or_else(|| runtime_env_truthy("CRUFT_LEJIT_STABLE_UPVALUE_SHAPE_TRACE").then_some(512))
}

pub(super) fn lejit_stable_upvalue_pubadmit_trace_limit() -> Option<usize> {
    cruft_env_var("CRUFT_LEJIT_STABLE_UPVALUE_PUBADMIT_TRACE_LIMIT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .or_else(|| runtime_env_truthy("CRUFT_LEJIT_STABLE_UPVALUE_PUBADMIT_TRACE").then_some(512))
}

pub(super) fn lejit_entry_deopt_snapshot_domain_trace_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_ENTRY_DEOPT_SNAPSHOT_DOMAIN_TRACE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn lejit_entry_object_factory_side_effect_trace_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_ENTRY_OBJECT_FACTORY_SIDE_EFFECT_TRACE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn lejit_entry_rmw_midexpr_callmethod_resume_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_ENTRY_RMW_MIDEXPR_CALLMETHOD_RESUME_PROBE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn lejit_callmethod_underflow_trace_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_CALLMETHOD_UNDERFLOW_TRACE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn json_parse_length_only_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_JSON_PARSE_LENGTH_ONLY_PROBE")
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
}

pub(super) fn json_roundtrip_structural_round_loop_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_JSON_ROUNDTRIP_STRUCTURAL_ROUND_LOOP_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn site320_default_execution_enabled() -> bool {
    runtime_env_truthy_or_default_unless_disabled(
        "CRUFT_LEJIT_SITE320_DEFAULT_EDGE_ENABLE",
        "CRUFT_LEJIT_SITE320_DEFAULT_EDGE_DISABLE",
    )
}

pub(super) fn site320_forced_edge_execution_requested() -> bool {
    cruft_env_var("CRUFT_LEJIT_INDEXED_POST_WRITE_FORCE_EDGE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && cruft_env_var("CRUFT_LEJIT_SITE320_FORCE_EDGE_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
}

pub(super) fn lejit_entry_deopt_runframe_resume_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_DEOPT_RUNFRAME_RESUME")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_consume_deopt_publication_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_CONSUME_DEOPT_PUBLICATION_PROBE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn lejit_side_effect_fixed_register_default_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_SIDE_EFFECT_FIXED_REGISTER_DEFAULT_PROBE")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn osr_suffix_detail_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SUFFIX_DETAIL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_pre_snapshot_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_PRE_SNAPSHOT_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn osr_invoke_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_INVOKE_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_fannkuch_writeback_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_WRITEBACK_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_fannkuch_site485_invoke_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE485_INVOKE_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_fannkuch_site485_indexed_raw_pc_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE485_INDEXED_RAW_PC_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site485_swap_trip_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE485_SWAP_TRIP_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site485_generated_swap_trip_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE485_GENERATED_SWAP_TRIP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_post319_whole_region_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_POST319_WHOLE_REGION_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_post319_generated_whole_region_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_POST319_GENERATED_WHOLE_REGION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_permutation_advance_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_PERMUTATION_ADVANCE_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_generated_permutation_advance_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_GENERATED_PERMUTATION_ADVANCE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_score_advance_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SCORE_ADVANCE_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_generated_score_advance_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_GENERATED_SCORE_ADVANCE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_coalesced_tail_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_COALESCED_TAIL_EXECUTE_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_generated_coalesced_tail_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_GENERATED_COALESCED_TAIL_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_whole_body_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_WHOLE_BODY_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_generated_whole_body_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_GENERATED_WHOLE_BODY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_compact_writeback_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_COMPACT_WRITEBACK")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_envelope_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_ENVELOPE_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_fannkuch_frame_payload_footprint_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_FRAME_PAYLOAD_FOOTPRINT_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_fannkuch_direct_continuation_candidate_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_DIRECT_CONTINUATION_CANDIDATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_continuation_coordinate_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_CONTINUATION_COORDINATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_loop_trip_owner_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_LOOP_TRIP_OWNER_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_active_trip_gate_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_ACTIVE_TRIP_GATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn regexp_token_guard_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_GUARD_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_phase_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_PHASE_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_phase_gate_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_PHASE_GATE_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_outer_owner_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_OUTER_OWNER_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_contract_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_CONTRACT_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_bind_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_BIND_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_replay_plan_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_REPLAY_PLAN_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_invoke_plan_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_INVOKE_PLAN_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_commit_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_COMMIT_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_commit_surface_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_COMMIT_SURFACE_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_transaction_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_TRANSACTION_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_accumulator_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_ACCUMULATOR_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_outer_compose_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_OUTER_COMPOSE_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_enable_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_ENABLE_TRACE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub(super) fn regexp_token_wrapper_execute_enabled() -> bool {
    match cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_EXECUTE") {
        Ok(v) if v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off") => {
            false
        }
        Ok(_) => true,
        Err(_) => true,
    }
}

pub(super) fn regexp_token_wrapper_execute_trace_enabled() -> bool {
    cruft_env_var("CRUFT_REGEXP_TOKEN_WRAPPER_EXECUTE_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn json_mapped_array_stringify_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_MAPPED_ARRAY_STRINGIFY_FAST")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn json_records_payload_parse_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_PAYLOAD_PARSE_FAST")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn json_records_defer_inline_ic_refresh_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_DEFER_INLINE_IC_REFRESH")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn json_records_direct_materialize_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_DIRECT_MATERIALIZE")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn json_records_direct_materialize_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_DIRECT_MATERIALIZE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_records_proto_prefill_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_PROTO_PREFILL")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn json_records_proto_prefill_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_PROTO_PREFILL_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_records_tags_materialize_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_TAGS_MATERIALIZE")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn json_records_tags_materialize_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_TAGS_MATERIALIZE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_records_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_RECORDS_PHASE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_stringify_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_STRINGIFY_PHASE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_sampled_owner_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_SAMPLED_OWNER_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_parse_via_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_PARSE_VIA_PHASE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_parse_call_boundary_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_PARSE_CALL_BOUNDARY_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_parse_transform_fused_phase_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_PARSE_TRANSFORM_FUSED_PHASE")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_parse_transform_fused_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_PARSE_TRANSFORM_FUSED_PHASE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_fused_byte_output_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_FUSED_BYTE_OUTPUT")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn json_fused_byte_output_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JSON_FUSED_BYTE_OUTPUT_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn safepoint_gc_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_SAFEPOINT_GC_PHASE_COUNTERS")
            .map(|v| v != "0")
            .unwrap_or(false)
    })
}

pub(super) fn object_shape_churn_consumer_loop_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_OBJECT_SHAPE_CHURN_CONSUMER_LOOP")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn string_builder_scan_phase_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_STRING_BUILDER_SCAN_PHASE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn regexp_scan_phase_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_REGEXP_SCAN_PHASE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn direct_loop_bounds_phase_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_DIRECT_LOOP_BOUNDS_PHASE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn direct_loop_drift_phase_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_DIRECT_LOOP_DRIFT_PHASE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn array_accessor_index_guard_phase_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_ARRAY_ACCESSOR_INDEX_GUARD_PHASE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn array_callback_arrow_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ARRAY_CALLBACK_ALLOW_ARROW_FAST")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn array_callback_reduce_bitor_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ARRAY_CALLBACK_REDUCE_BITOR_FAST")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub(super) fn array_callback_object_row_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_ARRAY_CALLBACK_OBJECT_ROW_FAST")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn private_captured_numeric_leaf_ownership_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PRIVATE_CAPTURED_NUMERIC_LEAF_OWNERSHIP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_loop_reduction_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_LOOP_REDUCTION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_objret_factory_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_OBJRET_FACTORY")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn direct_objret_nonnull_guard_cache_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_OBJRET_NONNULL_GUARD_CACHE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn closure_factory_exact_runtime_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CLOSURE_FACTORY_EXACT_RUNTIME_FAST")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn many_small_objects_bulk_literal_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_OBJECT_LITERAL_BULK_MANY_SMALL_OBJECTS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn many_small_objects_consumer_loop_enabled() -> bool {
    thread_local! {
        static ENABLED: bool = cruft_env_var("CRUFT_OBJECT_LITERAL_MANY_SMALL_OBJECTS_CONSUMER_LOOP")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    }
    ENABLED.with(|enabled| *enabled)
}

pub(super) fn lejit_scanner_pc2804_false_arm_remap_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_FALSE_ARM_REMAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_scanner_pc2804_stack_continuation_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_STACK_CONTINUATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_scanner_pc2804_semantic_continuation_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_SEMANTIC_CONTINUATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_scanner_pc2804_terminal_effect_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCANNER_PC2804_TERMINAL_EFFECT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_dispatch_gate_trace_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_DISPATCH_GATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_call_array_push_pop_candidate_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARRAY_PUSH_POP_DIRECT_LOOP_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn stable_self_recursion_leaf_publication_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_STABLE_SELF_RECURSION_DIRECT_LEAF")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_call_leaf_spec_augment_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_DIRECT_CALL_LEAF_SPEC_AUGMENT_PROBE")
            .map(|v| {
                !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off"))
            })
            .unwrap_or(true)
    })
}

pub(super) fn call_direct2_callee_body_admission_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CALLEE_BODY_ADMISSION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_prefix_continuation_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_PREFIX_CONTINUATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_leaf_outer_osr_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_DIRECT_LEAF_OUTER_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn direct_leaf_additive_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !direct_leaf_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_DIRECT_LEAF_ADDITIVE_OUTER_OSR_THRESHOLD")
            .ok()
            .or_else(|| cruft_env_var("CRUFT_LEJIT_DIRECT_LEAF_OUTER_OSR_THRESHOLD").ok())
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(2)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn direct_leaf_packed_read_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !direct_leaf_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_DIRECT_LEAF_PACKED_READ_OUTER_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(2)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn direct_leaf_predicate_branch_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !direct_leaf_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_DIRECT_LEAF_PREDICATE_BRANCH_OUTER_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(2)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn direct_leaf_scalar_i64_return_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_DIRECT_LEAF_SCALAR_I64_RETURN")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_loop_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_LOOP_OUTER_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(2)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn lejit_typed_array_byte_mask_side_effect_default_enabled() -> bool {
    let disabled = |value: String| {
        value == "1"
            || value.eq_ignore_ascii_case("true")
            || value.eq_ignore_ascii_case("on")
            || value.eq_ignore_ascii_case("yes")
    };
    if cruft_env_var("CRUFT_LEJIT_BYTE_MASK_SIDE_EFFECT_DISABLE")
        .map(disabled)
        .unwrap_or(false)
    {
        return false;
    }
    cruft_env_var("CRUFT_LEJIT_BYTE_MASK_HOT_INNER_SIDE_EFFECT_ADMIT")
        .map(|value| {
            !(value == "0"
                || value.eq_ignore_ascii_case("false")
                || value.eq_ignore_ascii_case("off"))
        })
        .unwrap_or(true)
}

pub(super) fn outer_slice_dispatch_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_OUTER_SLICE_DISPATCH_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn recurrence_closed_form_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_RECURRENCE_CLOSED_FORM")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn indexed_additive_closure_closed_form_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_INDEXED_ADDITIVE_CLOSURE_CLOSED_FORM")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn buffer_write_u32be_sink_closed_form_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_SINK_CLOSED_FORM")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn early_string_direct_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_EARLY_STRING_DIRECT_OUTER_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn string_direct_entry_guard_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEJIT_STRING_DIRECT_ENTRY_GUARD")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_op_call_phase_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OP_CALL_PHASE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_op_call_sparse_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OP_CALL_SPARSE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_op_call_admission_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OP_CALL_ADMISSION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_op_call_receiver_shape_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OP_CALL_RECEIVER_SHAPE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_destructuring_iter_helper_direct_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DESTRUCTURING_ITER_HELPER_DIRECT")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_destructuring_iter_helper_direct_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DESTRUCTURING_ITER_HELPER_DIRECT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_forof_fastnext_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FOROF_FASTNEXT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_forof_fastnext_trace_all_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FOROF_FASTNEXT_TRACE_ALL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_caller_loop_body_subphase_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_CALLER_LOOP_BODY_SUBPHASE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_call_arity_shape_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_ARITY_SHAPE_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_object_non_callable_call_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OBJECT_NONCALLABLE_CALL_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_callmethod_candidate_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALLMETHOD_CANDIDATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_callmethod_site_stability_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALLMETHOD_SITE_STABILITY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_call_fast_admission_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_FAST_ADMISSION_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_callmethod_direct_gate_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALLMETHOD_DIRECT_GATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_shape_value_cell_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_SHAPE_VALUE_CELL_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_dictionary_value_cell_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_DICTIONARY_VALUE_CELL_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_accessor_proxy_refusal_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_ACCESSOR_PROXY_REFUSAL_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_gc_root_validity_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_GC_ROOT_VALIDITY_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_generated_tag_payload_consumption_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_GENERATED_TAG_PAYLOAD_CONSUMPTION_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_admission_time_cell_publication_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_ADMISSION_TIME_CELL_PUBLICATION_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_generated_entry_table_prebody_publication_contract_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_GENERATED_ENTRY_TABLE_PREBODY_PUBLICATION_CONTRACT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_pre_root_captured_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PRE_ROOT_CAPTURED_PHASE_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_closure_call_frame_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CLOSURE_CALL_FRAME_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_native_call_boundary_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_NATIVE_CALL_BOUNDARY_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn timer_native_boundary_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_TIMER_NATIVE_BOUNDARY_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn timer_call_site_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_TIMER_CALL_SITE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn timer_direct_native_call_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_TIMER_DIRECT_NATIVE_CALL")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_construct_phase_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CONSTRUCT_PHASE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn event_emit_native_boundary_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_EVENT_EMIT_NATIVE_BOUNDARY_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn buffer_static_byte_length_direct_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_STATIC_BYTELENGTH_DIRECT")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_method_byte_length_direct_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_METHOD_BYTELENGTH_DIRECT")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_static_alloc_direct_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_STATIC_ALLOC_DIRECT")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    })
}

pub(super) fn buffer_method_alloc_direct_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_METHOD_ALLOC_DIRECT")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_alloc_zeroed_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_ALLOC_ZEROED_FAST")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_ihi_getprop_skip_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_IHI_GETPROP_SKIP")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    })
}

pub(super) fn buffer_write_u32be_getprop_skip_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_WRITE_U32BE_GETPROP_SKIP")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_read_u32be_getprop_skip_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_READ_U32BE_GETPROP_SKIP")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_numeric_method_epoch_guard_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_NUMERIC_METHOD_EPOCH_GUARD")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn buffer_static_call_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_STATIC_CALL_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn buffer_cached_call_phase_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_BUFFER_CACHED_CALL_PHASE_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_upvalue_fact_reason_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_UPVALUE_FACT_REASON_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_gc_boundary_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_GC_BOUNDARY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_call_dispatch_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DISPATCH_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_compartment_call_dispatch_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_COMPARTMENT_CALL_DISPATCH_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_call_function_sparse_frontdoor_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_FUNCTION_SPARSE_FRONTDOOR_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_call_inner_dispatch_timing_enabled() -> bool {
    lejit_call_dispatch_timing_enabled() || {
        static CACHED: OnceLock<bool> = OnceLock::new();
        *CACHED.get_or_init(|| {
            cruft_env_var("CRUFT_LEJIT_CALL_INNER_DISPATCH_TIMING")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
        })
    }
}

pub(super) fn lejit_call_inner_sparse_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_INNER_SPARSE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_call_preframe_sparse_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_PREFRAME_SPARSE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_webtooling_call_body_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_WEBTOOLING_CALL_BODY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_webtooling_entry_deopt_owner_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_WEBTOOLING_ENTRY_DEOPT_OWNER_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_babel_visitor_object_state_callback_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BABEL_VISITOR_OBJECT_STATE_CALLBACK_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_call_boundary_profiler_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_CALL_BOUNDARY_PROFILER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_call_boundary_proto_shape_labels_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_CALL_BOUNDARY_PROTO_SHAPE_LABELS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_generated_value_profiler_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_GENERATED_VALUE_PROFILER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_call_profile_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_CALLS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn interp_call_profile_source_names_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROFILE_CALLS_BY_SOURCE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_prop_predicate_bridge_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PROP_PREDICATE_BRIDGE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_parent_fusion_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_PARENT_FUSION_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_obj_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_OBJ_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_obj_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_OBJ_FAST")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_producer_consumer_fusion_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_PRODUCER_CONSUMER_FUSION")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_producer_consumer_fusion_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_PRODUCER_CONSUMER_FUSION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_objret_virtual_depth_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_OBJRET_VIRTUAL_DEPTH_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_longlived_virtual_lifetime_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_LONGLIVED_VIRTUAL_LIFETIME")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_longlived_virtual_lifetime_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_LONGLIVED_VIRTUAL_LIFETIME_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn direct_numeric_fast_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_NUMERIC_FAST")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn direct_numeric_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_NUMERIC_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry0_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY0")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry0_ignored_actuals_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY0_IGNORED_ACTUALS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_parseexprops_mapped_continuation_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PARSEEXPROPS_MAPPED_CONTINUATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_consume_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_CONSUME_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_callee_effect_descriptor_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    static ROWS: AtomicUsize = AtomicUsize::new(0);
    let enabled = *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALLEE_EFFECT_DESCRIPTOR_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    });
    if !enabled {
        return false;
    }

    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    row <= 64 || row.is_power_of_two()
}

pub(super) fn lejit_entry_drain_gc_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_DRAIN_GC")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn jit_globally_disabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_JIT_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

enum LejitClosureSelector {
    Named(String, u16, usize),
    AnonymousFingerprint(u16, usize, u64),
    FingerprintBucket(u64, u64),
}

fn parse_lejit_closure_selectors(env_name: &str) -> Vec<LejitClosureSelector> {
    let mut selectors = Vec::new();
    if let Ok(raw) = cruft_env_var(env_name) {
        for selector in raw.split(',') {
            let mut fields = selector.trim().split(':');
            let Some(name) = fields.next().map(str::trim) else {
                continue;
            };
            if name == "bucket" {
                let Some(modulus) = fields.next().and_then(|field| field.trim().parse().ok())
                else {
                    continue;
                };
                let Some(remainder) = fields.next().and_then(|field| field.trim().parse().ok())
                else {
                    continue;
                };
                if modulus > 0 && remainder < modulus && fields.next().is_none() {
                    selectors.push(LejitClosureSelector::FingerprintBucket(modulus, remainder));
                }
                continue;
            }
            let Some(params) = fields.next().and_then(|field| field.trim().parse().ok()) else {
                continue;
            };
            let Some(bytecode_len) = fields.next().and_then(|field| field.trim().parse().ok())
            else {
                continue;
            };
            if name == "anon" {
                let Some(fingerprint) = fields.next().and_then(|field| {
                    u64::from_str_radix(field.trim().trim_start_matches("0x"), 16).ok()
                }) else {
                    continue;
                };
                if fields.next().is_none() {
                    selectors.push(LejitClosureSelector::AnonymousFingerprint(
                        params,
                        bytecode_len,
                        fingerprint,
                    ));
                }
            } else if !name.is_empty() && fields.next().is_none() {
                selectors.push(LejitClosureSelector::Named(
                    name.to_owned(),
                    params,
                    bytecode_len,
                ));
            }
        }
    }
    selectors
}

fn lejit_closure_selector_matches(
    selectors: &[LejitClosureSelector],
    proto: &rusty_js_bytecode::FunctionProto,
) -> bool {
    selectors.iter().any(|selector| match selector {
        LejitClosureSelector::Named(name, params, bytecode_len) => {
            name == &proto.display_name
                && *params == proto.params
                && *bytecode_len == proto.bytecode.len()
        }
        LejitClosureSelector::AnonymousFingerprint(params, bytecode_len, fingerprint) => {
            proto.display_name.is_empty()
                && *params == proto.params
                && *bytecode_len == proto.bytecode.len()
                && *fingerprint
                    == rusty_js_bytecode::constants::FunctionConstantMetadata::from_proto(proto)
                        .recipe_fingerprint
        }
        LejitClosureSelector::FingerprintBucket(modulus, remainder) => {
            rusty_js_bytecode::constants::FunctionConstantMetadata::from_proto(proto)
                .recipe_fingerprint
                % modulus
                == *remainder
        }
    })
}

pub(super) fn lejit_closure_jit_disable_selector_matches(
    proto: &rusty_js_bytecode::FunctionProto,
) -> bool {
    static SELECTORS: OnceLock<Vec<LejitClosureSelector>> = OnceLock::new();
    lejit_closure_selector_matches(
        SELECTORS.get_or_init(|| {
            parse_lejit_closure_selectors("CRUFT_LEJIT_CLOSURE_JIT_DISABLE_SELECTOR")
        }),
        proto,
    )
}

pub(super) fn lejit_entry_trace_selector_matches(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    static SELECTORS: OnceLock<Vec<LejitClosureSelector>> = OnceLock::new();
    lejit_closure_selector_matches(
        SELECTORS.get_or_init(|| parse_lejit_closure_selectors("CRUFT_LEJIT_ENTRY_TRACE_SELECTOR")),
        proto,
    )
}

pub(super) fn lejit_entry_state_snapshot_selector_matches(
    proto: &rusty_js_bytecode::FunctionProto,
) -> bool {
    static SELECTORS: OnceLock<Vec<LejitClosureSelector>> = OnceLock::new();
    lejit_closure_selector_matches(
        SELECTORS.get_or_init(|| {
            parse_lejit_closure_selectors("CRUFT_LEJIT_ENTRY_STATE_SNAPSHOT_SELECTOR")
        }),
        proto,
    )
}

pub(super) fn lejit_interp_op_counter_selector_matches(
    proto: &rusty_js_bytecode::FunctionProto,
) -> bool {
    static SELECTORS: OnceLock<Vec<LejitClosureSelector>> = OnceLock::new();
    lejit_closure_selector_matches(
        SELECTORS.get_or_init(|| {
            parse_lejit_closure_selectors("CRUFT_LEJIT_INTERP_OP_COUNTER_SELECTOR")
        }),
        proto,
    )
}

pub(super) fn lejit_interp_op_frame_counter_selector_matches(
    params: u16,
    bytecode_len: usize,
    bytecode_hash: u64,
) -> bool {
    static SELECTOR: OnceLock<Option<(u16, usize, u64)>> = OnceLock::new();
    let selector = SELECTOR.get_or_init(|| {
        let raw = cruft_env_var("CRUFT_LEJIT_INTERP_OP_FRAME_COUNTER_SELECTOR").ok()?;
        let mut fields = raw.trim().split(':');
        let params = fields.next()?.trim().parse().ok()?;
        let bytecode_len = fields.next()?.trim().parse().ok()?;
        let bytecode_hash =
            u64::from_str_radix(fields.next()?.trim().trim_start_matches("0x"), 16).ok()?;
        fields
            .next()
            .is_none()
            .then_some((params, bytecode_len, bytecode_hash))
    });
    selector.is_some_and(|(selected_params, selected_len, selected_hash)| {
        selected_params == params && selected_len == bytecode_len && selected_hash == bytecode_hash
    })
}

pub(super) fn lejit_closure_jit_disable_selector_configured() -> bool {
    static CONFIGURED: OnceLock<bool> = OnceLock::new();
    *CONFIGURED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CLOSURE_JIT_DISABLE_SELECTOR")
            .map(|raw| !raw.trim().is_empty())
            .unwrap_or(false)
    })
}

pub(super) fn lejit_closure_jit_disable_selector_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_CLOSURE_JIT_DISABLE_SELECTOR_TRACE"))
}

pub(super) fn lejit_closure_jit_disabled_birth_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| cruft_env_var_os("CRUFT_LEJIT_CLOSURE_JIT_DISABLED_BIRTH_TRACE").is_some())
}

pub(super) fn lejit_closure_materialization_census_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_CLOSURE_MATERIALIZATION_CENSUS"))
}

pub(super) fn lejit_closure_materialization_phase_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_CLOSURE_MATERIALIZATION_PHASE_TIMING"))
}

pub(super) fn lejit_shared_entry_execution_census_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_SHARED_ENTRY_EXECUTION_CENSUS"))
}

pub(super) fn lejit_generic_osr_dispatch_census_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_GENERIC_OSR_DISPATCH_CENSUS"))
}

pub(super) fn lejit_shared_entry_execution_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_SHARED_ENTRY_EXECUTION_DISABLE"))
}

pub(super) fn lejit_shared_entry_admission_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| runtime_env_truthy("CRUFT_LEJIT_SHARED_ENTRY_ADMISSION_DISABLE"))
}

pub(super) fn lejit_entry_upvalue_preload_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_UPVALUE_PRELOAD_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_upvalue_preload_execute_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_UPVALUE_PRELOAD_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_parser_state_this_payload_execute_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PARSER_STATE_THIS_PAYLOAD_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_entry_this_constructor_field_store_execute_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_THIS_CONSTRUCTOR_FIELD_STORE_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_object_first_transaction_entry_probe_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OBJECT_FIRST_TRANSACTION_ENTRY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_upvalue_preload_execute_name_denied(display_name: &str) -> bool {
    static CACHED: OnceLock<Option<String>> = OnceLock::new();
    let Some(denylist) = CACHED
        .get_or_init(|| cruft_env_var("CRUFT_LEJIT_ENTRY_UPVALUE_PRELOAD_EXECUTE_DENY_NAME").ok())
        .as_deref()
    else {
        return false;
    };
    denylist
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .any(|name| name == display_name)
}

pub(super) fn lejit_compiled_entry_callsite_execute_denied(callsite: &str) -> bool {
    static CACHED: OnceLock<Option<String>> = OnceLock::new();
    let Some(denylist) = CACHED
        .get_or_init(|| cruft_env_var("CRUFT_LEJIT_COMPILED_ENTRY_CALLSITE_EXECUTE_DENY").ok())
        .as_deref()
    else {
        return false;
    };
    denylist
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .any(|name| name == callsite)
}

pub(super) fn straight_line_publication_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_captured_entry_hostglobal_kind_guard_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CAPTURED_ENTRY_HOSTGLOBAL_KIND_GUARD_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_stable_callee_preload_auto_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_STABLE_CALLEE_PRELOAD_AUTO")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_entry_upvalue_preload_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_UPVALUE_PRELOAD_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_upvalue_fast_shell_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_UPVALUE_FAST_SHELL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_plain_fast_shell_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_PLAIN_FAST_SHELL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_entry_direct_candidate_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_DIRECT_CANDIDATE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_plain_recursive_closure_direct_entry_admission_probe() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_BINARY_TREES_PLAIN_RECURSIVE_CLOSURE_DIRECT_ENTRY_ADMISSION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_plain_recursive_closure_direct_entry_compile_gate_probe() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_BINARY_TREES_PLAIN_RECURSIVE_CLOSURE_DIRECT_ENTRY_COMPILE_GATE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn lejit_binary_trees_self_recursive_object_entry_contract_probe() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_SELF_RECURSIVE_OBJECT_ENTRY_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_self_recursive_stable_preload_entry_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SELF_RECURSIVE_STABLE_PRELOAD_ENTRY")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_self_recursive_stable_preload_execute_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SELF_RECURSIVE_STABLE_PRELOAD_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_self_recursive_deopt_progress_probe_name_matches(name: &str) -> bool {
    cruft_env_var("CRUFT_LEJIT_SELF_RECURSIVE_DEOPT_PROGRESS_PROBE_NAME")
        .map(|wanted| wanted == name)
        .unwrap_or(false)
}

pub(super) fn lejit_binary_trees_direct_recursive_entry_helper_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_BINARY_TREES_DIRECT_RECURSIVE_ENTRY_HELPER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_captured_lcg0_direct_shell_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CAPTURED_LCG0_DIRECT_SHELL")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_optional_direct_shell_dispatch_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(lejit_captured_lcg0_direct_shell_enabled)
}

pub(super) fn lejit_knucleotide_checksum_early_entry_threshold_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_KNUCLEOTIDE_CHECKSUM_EARLY_ENTRY_THRESHOLD")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_knucleotide_countframes_early_entry_threshold_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_EARLY_ENTRY_THRESHOLD")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site874_frame_writeback_continuation_probe() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE874_FRAME_WRITEBACK_CONTINUATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site874_token_finalization_continuation_contract_probe() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_CONTINUATION_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site874_continuation_override_execute_requested() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        let admission = cruft_env_var("CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if admission {
            return true;
        }
        cruft_env_var("CRUFT_LEJIT_SITE874_CONTINUATION_OVERRIDE_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn promise_lazy_arrow_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_PROMISE_LAZY_ARROW_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn toplevel_var_pure_local_enabled() -> bool {
    static MEMO: OnceLock<bool> = OnceLock::new();
    *MEMO.get_or_init(|| {
        cruft_env_var("CRUFT_TOPLEVEL_VAR_PURE_LOCAL")
            .map(|v| v == "1")
            .unwrap_or(false)
    })
}

pub(super) fn osr_trace_enabled() -> bool {
    static MEMO: OnceLock<bool> = OnceLock::new();
    *MEMO.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_TRACE")
            .map(|v| v == "1")
            .unwrap_or(false)
    })
}

pub(super) fn lejit_host_global_preload_trace_enabled() -> bool {
    static MEMO: OnceLock<bool> = OnceLock::new();
    *MEMO.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_HOST_GLOBAL_PRELOAD_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_scalar_osr_trace_enabled() -> bool {
    static MEMO: OnceLock<bool> = OnceLock::new();
    *MEMO.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCALAR_OSR_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn array_callback_trace_enabled() -> bool {
    static MEMO: OnceLock<bool> = OnceLock::new();
    *MEMO.get_or_init(|| {
        cruft_env_var("CRUFT_ARRAY_CALLBACK_TRACE")
            .map(|v| v == "1")
            .unwrap_or(false)
    })
}

pub(super) fn direct_call_arity2_packed_sum_leaf_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_PACKED_SUM_LEAF")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn direct_call_arity2_spectral_norm_a_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_SPECTRAL_A_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn entry_ic_shape_guard_fact_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ENTRY_IC_SHAPE_GUARD_FACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn object_bool_flag_shape_domain_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OBJECT_BOOL_FLAG_SHAPE_DOMAIN_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"))
            .unwrap_or(false)
    })
}

pub(super) fn early_typed_array_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_TYPED_ARRAY_OUTER_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn early_packed_read_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_PACKED_READ_OUTER_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn early_poly_prop_upvalue_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_POLY_PROP_UPVALUE_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn early_factory_object_push_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_FACTORY_OBJECT_PUSH_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn poly_prop_upvalue_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !early_poly_prop_upvalue_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_POLY_PROP_UPVALUE_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn factory_object_push_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !early_factory_object_push_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_FACTORY_OBJECT_PUSH_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn array_literal_concat_push_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARRAY_LITERAL_CONCAT_PUSH_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn numeric_mod_push_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_NUMERIC_MOD_PUSH_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn dense_lcg_call_push_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DENSE_LCG_CALL_PUSH_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn packed_read_push_copy_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PACKED_READ_PUSH_COPY_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn packed_read_reduce_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_PACKED_READ_REDUCE_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn mandelbrot_scale10_generated_full_tail_early_site403_policy_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_SCALE10_GENERATED_FULL_TAIL_EARLY_SITE403_POLICY")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn mandelbrot_scale10_generated_full_tail_early_site403_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !mandelbrot_scale10_generated_full_tail_early_site403_policy_enabled() {
            return None;
        }
        cruft_env_var(
            "CRUFT_LEJIT_MANDELBROT_SCALE10_GENERATED_FULL_TAIL_EARLY_SITE403_OSR_THRESHOLD",
        )
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .map(|v| if v == 0 { None } else { Some(v.max(1)) })
        .unwrap_or(Some(1))
    })
}

pub(super) fn mandelbrot_structural_full_tail_witness_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !cruft_env_var("CRUFT_LEJIT_MANDELBROT_STRUCTURAL_FULL_TAIL_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_STRUCTURAL_FULL_TAIL_WITNESS_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(1))
    })
}

pub(super) fn scaled_upvalue_bound_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SCALED_UPVALUE_BOUND_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn early_numeric_control_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_NUMERIC_CONTROL_OUTER_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn early_host_native_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_HOST_NATIVE_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn host_native_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !early_host_native_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_HOST_NATIVE_OUTER_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(2)) })
            .unwrap_or(Some(10))
    })
}

pub(super) fn early_nbody_outer_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_EARLY_NBODY_OUTER_OSR")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn nbody_outer_osr_threshold() -> Option<u32> {
    static THRESHOLD: OnceLock<Option<u32>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        if !early_nbody_outer_osr_enabled() {
            return None;
        }
        cruft_env_var("CRUFT_LEJIT_NBODY_OUTER_OSR_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| if v == 0 { None } else { Some(v.max(1)) })
            .unwrap_or(Some(1))
    })
}

pub(super) fn direct_packed_read_f64_fallback_memo_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_PACKED_READ_F64_FALLBACK_MEMO")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn mixed_domain_osr_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MDOA")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_post_loop_storeback_narrowing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_POST_LOOP_STOREBACK_NARROWING")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_surface_stress_site135_249_storeback_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SURFACE_STRESS_SITE135_249_STOREBACK_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_frame_array_object_storeback_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FRAME_ARRAY_OBJECT_STOREBACK_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_getindex_string_borrowed_result_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_GETINDEX_STRING_BORROWED_RESULT")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_fannkuch_active_trip_effect_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_ACTIVE_TRIP_EFFECT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_active_trip_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_active_trip_execute_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(
        || match cruft_env_var("CRUFT_LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE") {
            Ok(value) if value == "0" || value.eq_ignore_ascii_case("false") => {
                lejit_fannkuch_active_trip_execute_probe()
            }
            Ok(_) => true,
            Err(_) => false,
        },
    )
}

pub(super) fn lejit_fannkuch_active_trip_execute_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_ACTIVE_TRIP_EXECUTE_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_fannkuch_site314_compact_active_trip_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_COMPACT_ACTIVE_TRIP_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_generated_active_row_entry_plan_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_GENERATED_ACTIVE_ROW_ENTRY_PLAN_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_generated_entry_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_GENERATED_ENTRY_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_generated_corrected_entry_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_GENERATED_CORRECTED_ENTRY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_generated_boundary_timing_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_GENERATED_BOUNDARY_TIMING_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_generated_wide_loop_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_GENERATED_WIDE_LOOP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site721_generated_entry_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE721_GENERATED_ENTRY_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site721_generated_wide_loop_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE721_GENERATED_WIDE_LOOP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site721_terminal_tail_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE721_TERMINAL_TAIL_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_tail_decomposition_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_TAIL_DECOMPOSITION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_prefix_branch_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_PREFIX_BRANCH_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_prefix_helper_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_PREFIX_HELPER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lazy_promise_arrow_tiny_direct_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_PROMISE_LAZY_ARROW_TINY_DIRECT")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lazy_promise_arrow_capture_this_cell_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_PROMISE_LAZY_ARROW_CAPTURE_THIS_CELL")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_final_write_suffix_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_FINAL_WRITE_SUFFIX_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_generated_suffix_emitter_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_GENERATED_SUFFIX_EMITTER_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_raw_suffix_backedge_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_RAW_SUFFIX_BACKEDGE_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_default_policy_readiness_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_DEFAULT_POLICY_READINESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_selector_resume_contract_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_SELECTOR_RESUME_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_generated_suffix_selector_fact_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_GENERATED_SUFFIX_SELECTOR_FACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_suffix_temp_synthesis_descriptor_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_SUFFIX_TEMP_SYNTHESIS_DESCRIPTOR_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_suffix_temp_synthesis_execute_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_SUFFIX_TEMP_SYNTHESIS_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_suffix_backedge_consumer_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_SUFFIX_BACKEDGE_CONSUMER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_outer_slice_ir_asm_emitter_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_OUTER_SLICE_IR_ASM_EMITTER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_mixed_domain_slot_summary_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_MIXED_DOMAIN_SLOT_SUMMARY")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_typed_array_byte_mask_scalar_storeback_continuation_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_TYPED_ARRAY_BYTE_MASK_SCALAR_STOREBACK_CONTINUATION_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_typed_array_byte_mask_include_index_storeback_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_TYPED_ARRAY_BYTE_MASK_INCLUDE_INDEX_STOREBACK")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_typed_array_byte_mask_include_inner_index_payload_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_TYPED_ARRAY_BYTE_MASK_INCLUDE_INNER_INDEX_PAYLOAD")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn lejit_site182_suffix_storeback_writeback_generated_consumer_execute_requested() -> bool
{
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_SUFFIX_STOREBACK_WRITEBACK_GENERATED_CONSUMER_EXECUTE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_suffix_backedge_generated_consumer_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_SUFFIX_BACKEDGE_GENERATED_CONSUMER_EXECUTE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_generated_fixed_fast_envelope_admission_classifier_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_GENERATED_FIXED_FAST_ENVELOPE_ADMISSION_CLASSIFIER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_default_selector_consumer_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_DEFAULT_SELECTOR_CONSUMER_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_default_owner_ordering_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_DEFAULT_OWNER_ORDERING_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_post_writeback_handoff_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_POST_WRITEBACK_HANDOFF_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_deopt_edge_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_DEOPT_EDGE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_packed_guard_elision_proof_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_PACKED_GUARD_ELISION_PROOF")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_resume_stack_contract_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_RESUME_STACK_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_no_deopt_selector_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_NO_DEOPT_SELECTOR_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_refusal_no_cache_poison_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_REFUSAL_NO_CACHE_POISON_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_preinvoke_mouth_gate_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_PREINVOKE_MOUTH_GATE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site182_deopt_bearing_bridge_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE182_DEOPT_BEARING_BRIDGE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_osr_outer_slice_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OSR_OUTER_SLICE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_branch_arm_tail_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_BRANCH_ARM_TAIL_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_true_arm_reversal_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_TRUE_ARM_REVERSAL_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_canonical_reversal_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_CANONICAL_REVERSAL_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_true_arm_reversal_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_TRUE_ARM_REVERSAL_EXECUTE_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_false_arm_score_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_FALSE_ARM_SCORE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post319_false_arm_score_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST319_FALSE_ARM_SCORE_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post600_tail_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST600_TAIL_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post600_perm1_rotate_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST600_PERM1_ROTATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post600_perm1_rotate_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST600_PERM1_ROTATE_EXECUTE_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post726_count_r_tail_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST726_COUNT_R_TAIL_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post726_sparse_count_contract_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST726_SPARSE_COUNT_CONTRACT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_site314_post726_sparse_count_tail_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_SITE314_POST726_SPARSE_COUNT_TAIL_EXECUTE_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_active_continuation_metadata_consume_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_ACTIVE_CONTINUATION_METADATA_CONSUME_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_dense_packed_counted_region_readiness_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DENSE_PACKED_COUNTED_REGION_READINESS_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_dense_packed_whole_body_readiness_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DENSE_PACKED_WHOLE_BODY_READINESS_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_terminal_handoff_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_TERMINAL_HANDOFF_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_terminal_handoff_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_TERMINAL_HANDOFF")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_callsite_direct_entry_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_CALLSITE_DIRECT_ENTRY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_callsite_direct_entry_summary_every() -> u64 {
    static CACHED: OnceLock<u64> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_CALLSITE_DIRECT_ENTRY_SUMMARY_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    })
}

pub(super) fn lejit_aria_callsite_direct_entry_execute_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_callsite_direct_entry_execute_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_CALLSITE_DIRECT_ENTRY_EXECUTE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_runtime_direct_continuation_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_RUNTIME_DIRECT_CONTINUATION_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_aria_entry_frame_loop_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_ARIA_ENTRY_FRAME_LOOP_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_captured_add_store_shell_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CAPTURED_ADD_STORE_SHELL_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_captured_add_store_shape_sample_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CAPTURED_ADD_STORE_SHAPE_SAMPLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_shape_add_body_classifier_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SHAPE_ADD_BODY_CLASSIFIER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_conditional_add_store_contract_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CONDITIONAL_ADD_STORE_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_conditional_add_store_compile_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CONDITIONAL_ADD_STORE_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_conditional_add_store_numeric_execute_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        if let Ok(v) = cruft_env_var("CRUFT_LEJIT_CONDITIONAL_ADD_STORE_NUMERIC_EXECUTE") {
            return !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off"));
        }
        cruft_env_var("CRUFT_LEJIT_CONDITIONAL_ADD_STORE_NUMERIC_EXECUTE_PROBE")
            .map(|v| {
                !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off"))
            })
            .unwrap_or(true)
    })
}

pub(super) fn lejit_conditional_add_store_call_boundary_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CONDITIONAL_ADD_STORE_CALL_BOUNDARY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_conditional_add_store_call_boundary_execute_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CONDITIONAL_ADD_STORE_CALL_BOUNDARY_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_method_argc_wrapper_classifier_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_METHOD_ARGC_WRAPPER_CLASSIFIER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_method_argc_wrapper_compile_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_METHOD_ARGC_WRAPPER_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_method_argc_wrapper_target_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_METHOD_ARGC_WRAPPER_TARGET_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_candidate_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_CANDIDATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_compile_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_localize_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_LOCALIZE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_void_leaf_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_VOID_LEAF_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_void_leaf_compile_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_VOID_LEAF_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_void_leaf_execute_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_VOID_LEAF_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_void_leaf_phase_timing_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_VOID_LEAF_PHASE_TIMING")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_direct_tailcall_void_leaf_admission_counters_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DIRECT_TAILCALL_VOID_LEAF_ADMISSION_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_spectral_pair_fact_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SPECTRAL_PAIR_FACT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_spectral_pair_admission_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SPECTRAL_PAIR_ADMISSION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_final_write_fast_store_probe_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FINAL_WRITE_FAST_STORE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_object_state_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_OBJECT_STATE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_fannkuch_packed_length_admission_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_FANNKUCH_PACKED_LENGTH_ADMISSION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_subtimers_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_SUBTIMERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_skip_numeric_domain_guards_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SKIP_NUMERIC_DOMAIN_GUARDS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_continuation_live_local_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_CONTINUATION_LIVE_LOCAL_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_generic_opcall_site135_resume_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_GENERIC_OPCALL_SITE135_RESUME_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    })
}

pub(super) fn osr_site135_compact_frame_writeback_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_FRAME_WRITEBACK_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_generated_entry_compile_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_GENERATED_ENTRY_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_generated_entry_execute_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_GENERATED_ENTRY_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_index_mapped_entry_dispatch_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_INDEX_MAPPED_ENTRY_DISPATCH_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_sparse_frame_array_materialization_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SPARSE_FRAME_ARRAY_MATERIALIZATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_scalar_callable_payload_contract_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_SCALAR_CALLABLE_PAYLOAD_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_runtime_composed_compact_entry_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let disabled = cruft_env_var("CRUFT_OSR_SITE135_RUNTIME_COMPOSED_COMPACT_ENTRY_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        osr_site135_runtime_composed_compact_entry_forced_probe() && !disabled
    })
}

pub(super) fn osr_site135_runtime_composed_compact_entry_forced_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_RUNTIME_COMPOSED_COMPACT_ENTRY_EXECUTE_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_generated_continuation_plan_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_GENERATED_CONTINUATION_PLAN_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_index_map_contract_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_INDEX_MAP_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_generated_body_lowering_contract_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_GENERATED_BODY_LOWERING_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_final_write_slice_owner_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_FINAL_WRITE_SLICE_OWNER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_heap_continuation_abi_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_HEAP_CONTINUATION_ABI_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_runtime_direct_continuation_stub_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_RUNTIME_DIRECT_CONTINUATION_STUB_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_entry_non_array_abi_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_ENTRY_NON_ARRAY_ABI_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_entry_metadata_mapped_stub_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_ENTRY_METADATA_MAPPED_STUB_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_generated_fixed_publication_consumer_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_GENERATED_FIXED_PUBLICATION_CONSUMER_EXECUTE_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_generated_fixed_publication_phase_split_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_GENERATED_FIXED_PUBLICATION_PHASE_SPLIT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_site182_representation_transfer_witness_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SITE182_REPRESENTATION_TRANSFER_WITNESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_entry_fixed_publication_forced_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_ENTRY_FIXED_PUBLICATION_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_receiver_output_contract_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_RECEIVER_OUTPUT_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_receiver_input_facts_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_RECEIVER_INPUT_FACTS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_receiver_body_formula_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_RECEIVER_BODY_FORMULA_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_receiver_body_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_RECEIVER_BODY_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site135_scalar_direct_receiver_body_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE135_SCALAR_DIRECT_RECEIVER_BODY_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_storeback_value_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_STOREBACK_VALUE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_outer_continuation_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_OUTER_CONTINUATION_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_suffix_ownership_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_SUFFIX_OWNERSHIP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_interpreter_handoff_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_INTERPRETER_HANDOFF_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_reentry_contract_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_REENTRY_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_direct_bridge_sim_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_DIRECT_BRIDGE_SIM_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_admission_suppression_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_ADMISSION_SUPPRESSION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_frame_token_suppress_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_FRAME_TOKEN_SUPPRESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_token_lifetime_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_TOKEN_LIFETIME_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_bridge_owner_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_BRIDGE_OWNER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_owner_surface_inventory_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_OWNER_SURFACE_INVENTORY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_scalar_transaction_plan_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_SCALAR_TRANSACTION_PLAN_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_scalar_commit_transaction_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SCALAR_COMMIT_TRANSACTION_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_scalar_commit_transaction_clear_token_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SCALAR_COMMIT_TRANSACTION_CLEAR_TOKEN_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_reentry_cadence_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_REENTRY_CADENCE_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn osr_site135_outer_slice_bypass_witness_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_OUTER_SLICE_BYPASS_WITNESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_handoff_admission_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_HANDOFF_ADMISSION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_publication_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_PUBLICATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_invoke_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_invoke_effect_witness_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_INVOKE_EFFECT_WITNESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_same_entry_reference_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_SAME_ENTRY_REFERENCE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_heap_effect_journal_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_HEAP_EFFECT_JOURNAL_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_journal_backed_reference_consumer_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_JOURNAL_BACKED_REFERENCE_CONSUMER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_journal_backed_reference_replay_driver_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_JOURNAL_BACKED_REFERENCE_REPLAY_DRIVER_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_isolated_frame_runner_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_ISOLATED_FRAME_RUNNER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_heap_object_retarget_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_HEAP_OBJECT_RETARGET_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_cloned_identity_map_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CLONED_IDENTITY_MAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_clone_object_allocation_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CLONE_OBJECT_ALLOCATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_clone_dense_field_copy_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CLONE_DENSE_FIELD_COPY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_frame_retarget_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_FRAME_RETARGET_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_isolated_run_frame_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_ISOLATED_RUN_FRAME_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_run_frame_invocation_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_RUN_FRAME_INVOCATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_isolated_replay_comparison_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_ISOLATED_REPLAY_COMPARISON_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_admission_policy_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_ADMISSION_POLICY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_live_commit_writeback_transition_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_LIVE_COMMIT_WRITEBACK_TRANSITION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_source_graph_live_mutation_policy_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_SOURCE_GRAPH_LIVE_MUTATION_POLICY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_live_commit_apply_operation_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_LIVE_COMMIT_APPLY_OPERATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_live_commit_apply_execution_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_LIVE_COMMIT_APPLY_EXECUTION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_live_commit_writeback_admission_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_LIVE_COMMIT_WRITEBACK_ADMISSION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_fast_arm_integration_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_FAST_ARM_INTEGRATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_pre_call_fast_path_entry_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_PRE_CALL_FAST_PATH_ENTRY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_fast_arm_execution_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_FAST_ARM_EXECUTION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_pre_call_effect_payload_source_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_PRE_CALL_EFFECT_PAYLOAD_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_pre_call_effect_transform_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_PRE_CALL_EFFECT_TRANSFORM_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_closed_form_effect_recipe_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_CLOSED_FORM_EFFECT_RECIPE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_callee_bytecode_effect_model_probe() -> bool
{
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_CALLEE_BYTECODE_EFFECT_MODEL_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_operator_coverage_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_OPERATOR_COVERAGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_payload_admission_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_PAYLOAD_ADMISSION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_payload_materialization_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_PAYLOAD_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_payload_execution_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_PAYLOAD_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_fast_arm_admission_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_FAST_ARM_ADMISSION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_fast_arm_execution_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_FAST_ARM_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_entry_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_ENTRY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_DISPATCH_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_DEFAULT_ENABLE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_DEFAULT_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_FALJIT_EVIDENCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_FALJIT6_NEUTRAL_PARITY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_POLICY_DISPOSITION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_COST_AND_ADJACENT_ROW_POLICY_METRIC_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_DEFAULT_PROMOTION_REFUSAL_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe(
) -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_BRANCH_CLOSE_PROBE_ONLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn osr_site135_to_site182_bridge_entry_reference_oracle_ready() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_TO_SITE182_BRIDGE_ENTRY_REFERENCE_ORACLE_READY")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_slot10_payload_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_SLOT10_PAYLOAD_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_slot10_publication_frame_map_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SLOT10_PUBLICATION_FRAME_MAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_callable_publication_frame_map_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_CALLABLE_PUBLICATION_FRAME_MAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_static_compact_frame_construct_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !cruft_env_var("CRUFT_OSR_SITE135_STATIC_COMPACT_FRAME_CONSTRUCT_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
            || cruft_env_var("CRUFT_OSR_SITE135_STATIC_COMPACT_FRAME_CONSTRUCT_PROBE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_frame_array_route_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_FRAME_ARRAY_ROUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_frame_array_token_policy_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_FRAME_ARRAY_TOKEN_POLICY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_scalar_default_gate_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_SCALAR_DEFAULT_GATE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_receiver_direct_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_RECEIVER_DIRECT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_receiver_direct_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_RECEIVER_DIRECT_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_frame_payload_footprint_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_FRAME_PAYLOAD_FOOTPRINT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_frame_array_boundary_fact_summary_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_FRAME_ARRAY_BOUNDARY_FACT_SUMMARY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_frame_array_boundary_fact_summary_site_matches(site_pc: usize) -> bool {
    let Ok(sites) = cruft_env_var("CRUFT_OSR_FRAME_ARRAY_BOUNDARY_FACT_SUMMARY_SITES") else {
        return true;
    };
    sites
        .split(',')
        .filter_map(|site| site.trim().parse::<usize>().ok())
        .any(|site| site == site_pc)
}

pub(super) fn osr_compact_frame_metadata_probe_site_matches(site_pc: usize) -> bool {
    let Ok(sites) = cruft_env_var("CRUFT_OSR_COMPACT_FRAME_METADATA_PROBE_SITES") else {
        return false;
    };
    sites
        .split(',')
        .filter_map(|site| site.trim().parse::<usize>().ok())
        .any(|site| site == site_pc)
}

pub(super) fn lejit_site338_prehot_prefix_timing_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_PREHOT_PREFIX_TIMING_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or_else(|_| lejit_site338_fused_generated_pc51_body_timing_witness())
    })
}

pub(super) fn lejit_site338_numeric_domain_boundary_fact_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_NUMERIC_DOMAIN_BOUNDARY_FACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_direct_entry_index_map_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_DIRECT_ENTRY_INDEX_MAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_direct_entry_index_map_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_DIRECT_ENTRY_INDEX_MAP_EXECUTE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or_else(|_| lejit_site338_fused_generated_pc51_body_execute())
    })
}

pub(super) fn lejit_mandelbrot_function_frame_coordinate_reanchor_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_FUNCTION_FRAME_COORDINATE_REANCHOR_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_mandelbrot_function_frame_full_tail_payload_compile_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_FUNCTION_FRAME_FULL_TAIL_PAYLOAD_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_mandelbrot_function_frame_full_tail_execute_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_FUNCTION_FRAME_FULL_TAIL_EXECUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_mandelbrot_function_frame_full_tail_policy_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_FUNCTION_FRAME_FULL_TAIL_POLICY")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_mandelbrot_scale10_row_batch_contract_classifier() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_MANDELBROT_SCALE10_ROW_BATCH_CONTRACT_CLASSIFIER")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_payload_index_map_semantic_alignment_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_PAYLOAD_INDEX_MAP_SEMANTIC_ALIGNMENT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_numeric_dispatch_execution_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_NUMERIC_DISPATCH_EXECUTION_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_terminal_scalar_return_summary_every() -> Option<u64> {
    static EVERY: OnceLock<Option<u64>> = OnceLock::new();
    *EVERY.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_TERMINAL_SCALAR_RETURN_SUMMARY_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
}

pub(super) fn lejit_site338_generated_sum_continuation_boundary_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_GENERATED_SUM_CONTINUATION_BOUNDARY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_generated_suffix_contract_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_GENERATED_SUFFIX_CONTRACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_generated_suffix_owner_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_GENERATED_SUFFIX_OWNER_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_suffix_body_materialization_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_SUFFIX_BODY_MATERIALIZATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_suffix_segment_executor_plan_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_SUFFIX_SEGMENT_EXECUTOR_PLAN_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_generated_consumer_selector_fact_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_GENERATED_CONSUMER_SELECTOR_FACT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_generated_consumer_emitter_plan_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_GENERATED_CONSUMER_EMITTER_PLAN_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_cranelift_suffix_block_compile_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CRANELIFT_SUFFIX_BLOCK_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_suffix_block_normalizer_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_SUFFIX_BLOCK_NORMALIZER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_region_exit_boundary_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_REGION_EXIT_BOUNDARY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_boundary_lowered_compile_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_BOUNDARY_LOWERED_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_continuation_exit_abi_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CONTINUATION_EXIT_ABI_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_exit_tag_pc_outptr_layout_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_EXIT_TAG_PC_OUTPTR_LAYOUT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_exit_tag_pc_outptr_jit_writer_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_EXIT_TAG_PC_OUTPTR_JIT_WRITER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_exit_tag_pc_outptr_runtime_consumer_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_EXIT_TAG_PC_OUTPTR_RUNTIME_CONSUMER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_boundary_lowered_function_publication_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_BOUNDARY_LOWERED_FUNCTION_PUBLICATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_dynamic_continuation_pc_dispatch_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_DYNAMIC_CONTINUATION_PC_DISPATCH_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_condition_state_storeback_abi_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CONDITION_STATE_STOREBACK_ABI_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_condition_state_publication_parity_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CONDITION_STATE_PUBLICATION_PARITY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_condition_state_entry_coordinate_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CONDITION_STATE_ENTRY_COORDINATE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_runtime_edge_reachability_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_RUNTIME_EDGE_REACHABILITY_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_tag1_phase_accounting_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_TAG1_PHASE_ACCOUNTING_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_tag1_synthetic_continuation_contract_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_TAG1_SYNTHETIC_CONTINUATION_CONTRACT_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_generated_continuation_owner_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC130_GENERATED_CONTINUATION_OWNER_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_generated_continuation_body_compile_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC130_GENERATED_CONTINUATION_BODY_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_continuation_pc_dispatch_publication_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CONTINUATION_PC_DISPATCH_PUBLICATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_generated_continuation_invoke_abi_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC130_GENERATED_CONTINUATION_INVOKE_ABI_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_generated_continuation_entry_publisher_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_SITE338_POST343_PC130_GENERATED_CONTINUATION_ENTRY_PUBLISHER_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_generated_entry_direct_invoke_admission_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_SITE338_POST343_PC130_GENERATED_ENTRY_DIRECT_INVOKE_ADMISSION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_f64_storeback_suffix_direct_invoke_consumer_probe() -> bool
{
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_SITE338_POST343_PC130_F64_STOREBACK_SUFFIX_DIRECT_INVOKE_CONSUMER_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_continuation_semantics_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC130_CONTINUATION_SEMANTICS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or_else(|_| lejit_site338_fused_generated_pc51_body_execute())
    })
}

pub(super) fn lejit_site338_post343_pc130_generated_entry_no_deopt_body_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC130_GENERATED_ENTRY_NO_DEOPT_BODY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_fused_generated_pc51_body_owner_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_FUSED_GENERATED_PC51_BODY_OWNER_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_fused_generated_pc51_body_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        if jit_globally_disabled() {
            return false;
        }
        cruft_env_var("CRUFT_LEJIT_SITE338_FUSED_GENERATED_PC51_BODY_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_fused_generated_pc51_body_timing_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_FUSED_GENERATED_PC51_BODY_TIMING_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_fused_pc51_tail_generated_boundary_policy_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_FUSED_PC51_TAIL_GENERATED_BOUNDARY_POLICY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc130_overflow_proof_map_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC130_OVERFLOW_PROOF_MAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_condition_pc_reachability_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_CONDITION_PC_REACHABILITY_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_boundary_lowered_function_optin_publish() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_BOUNDARY_LOWERED_FUNCTION_OPTIN_PUBLISH")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or_else(|_| lejit_site338_fused_generated_pc51_body_execute())
    })
}

pub(super) fn lejit_site338_post343_pc343_entry_optin_publish() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC343_ENTRY_OPTIN_PUBLISH")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc343_entry_parity_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC343_ENTRY_PARITY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_pc343_escape_state_parity_witness() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_PC343_ESCAPE_STATE_PARITY_WITNESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_numeric_prefix_segment_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_NUMERIC_PREFIX_SEGMENT_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_sum_first_forward_exit_segment_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_SUM_FIRST_FORWARD_EXIT_SEGMENT_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_inner_induction_backedge_segment_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_INNER_INDUCTION_BACKEDGE_SEGMENT_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_tail_reachability_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_TAIL_REACHABILITY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_outer_induction_backedge_segment_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_OUTER_INDUCTION_BACKEDGE_SEGMENT_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site338_post343_hot_segment_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE338_POST343_HOT_SEGMENT_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_runtime_composed_compact_entry_report_enabled() -> bool {
    osr_trace_enabled()
        || osr_invoke_summary_every().is_some()
        || osr_site135_runtime_composed_compact_entry_forced_probe()
}

pub(super) fn osr_site135_direct_entry_fixed_publication_execute_probe() -> bool {
    osr_site135_direct_entry_fixed_publication_forced_probe()
}

pub(super) fn osr_site135_direct_entry_fixed_publication_report_enabled() -> bool {
    osr_trace_enabled() || osr_site135_direct_entry_fixed_publication_forced_probe()
}

pub(super) fn osr_site135_boundary_fact_summary_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_BOUNDARY_FACT_SUMMARY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_prevalidated_summary_consumer_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_PREVALIDATED_SUMMARY_CONSUMER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site135_site182_generated_hot_path_transfer_consumer_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE135_SITE182_GENERATED_HOT_PATH_TRANSFER_CONSUMER_PROBE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site135_direct_generated_loop_body_continuation_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE135_DIRECT_GENERATED_LOOP_BODY_CONTINUATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site135_direct_generated_loop_body_continuation_execute_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE135_DIRECT_GENERATED_LOOP_BODY_CONTINUATION_EXECUTE")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_default_owner_route_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DEFAULT_OWNER_ROUTE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_runtime_boundary_writeback_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_RUNTIME_BOUNDARY_WRITEBACK_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_direct_entry_envelope_witness_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_DIRECT_ENTRY_ENVELOPE_WITNESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_compact_frame_index_map_bound_probe_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_COMPACT_FRAME_INDEX_MAP_BOUND_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_suffix_envelope_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SUFFIX_ENVELOPE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_live_receiver_state_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_LIVE_RECEIVER_STATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_suffix_binding_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SUFFIX_BINDING_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_setindex_flow_candidate_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_SETINDEX_FLOW_CANDIDATE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_runtime_composed_compact_entry_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_RUNTIME_COMPOSED_COMPACT_ENTRY_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site135_helperless_packed_read_execute() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE135_HELPERLESS_PACKED_READ_EXECUTE")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_site135_frame_call_effect_probe() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_OSR_SITE135_FRAME_CALL_EFFECT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn lejit_site135_representation_trace() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_SITE135_REPRESENTATION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_snapshot_materializer_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_SNAPSHOT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_resume_readiness_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_RESUME_READINESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_context_wrapper_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CONTEXT_WRAPPER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_run_frame_preflight_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_RUN_FRAME_PREFLIGHT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_prefix_side_effect_carrier_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        if call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled()
        {
            return true;
        }
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_PREFIX_SIDE_EFFECT_CARRIER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_side_effect_idempotence_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        if call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled()
        {
            return true;
        }
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_SIDE_EFFECT_IDEMPOTENCE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_heap_transaction_snapshot_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        if call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled()
        {
            return true;
        }
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_HEAP_TX_SNAPSHOT_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_object_graph_tx_log_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        if call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled()
        {
            return true;
        }
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_OBJECT_GRAPH_TX_LOG_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_transaction_rollback_apply_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        if call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled()
            || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled()
        {
            return true;
        }
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_TX_ROLLBACK_APPLY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_replay_harness_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_REPLAY_HARNESS_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_graph_clone_identity_map_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_GRAPH_CLONE_ID_MAP_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_graph_clone_allocation_copy_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_GRAPH_CLONE_ALLOC_COPY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_clone_frame_retarget_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CLONE_FRAME_RETARGET_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_run_frame_comparison_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_RUN_FRAME_COMPARISON_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_run_frame_execution_harness_probe_enabled() -> bool
{
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_RUN_FRAME_EXECUTION_HARNESS_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_substrate_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_SUBSTRATE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_allocation_rooting_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_ALLOCATION_ROOTING_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_object_table_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OBJECT_TABLE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_cloned_identity_map_frame_retarget_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CLONED_IDENTITY_MAP_FRAME_RETARGET_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_real_clone_arena_object_table_allocation_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_REAL_CLONE_ARENA_OBJECT_TABLE_ALLOCATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_root_scope_probe_enabled() -> bool
{
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_ROOT_SCOPE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_allocation_rooting_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_ALLOCATION_ROOTING_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_materialization_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_ALLOCATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_ALLOCATION_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_materialization_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_STOREBACK_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_STOREBACK_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_STOREBACK_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_MATERIALIZATION_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_post_apply_materialization_admission_gate_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_POST_APPLY_MATERIALIZATION_ADMISSION_GATE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_replay_harness_post_apply_admission_merge_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_REPLAY_HARNESS_POST_APPLY_ADMISSION_MERGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_execution_admission_consumer_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_EXECUTION_ADMISSION_CONSUMER_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_execution_admission_policy_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_EXECUTION_ADMISSION_POLICY_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_live_commit_writeback_transition_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_LIVE_COMMIT_WRITEBACK_TRANSITION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_source_graph_live_mutation_policy_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_SOURCE_GRAPH_LIVE_MUTATION_POLICY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_live_commit_apply_operation_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_LIVE_COMMIT_APPLY_OPERATION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_live_commit_apply_execution_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_LIVE_COMMIT_APPLY_EXECUTION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_live_commit_writeback_admission_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_LIVE_COMMIT_WRITEBACK_ADMISSION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_fast_arm_integration_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_FAST_ARM_INTEGRATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_fast_path_entry_probe_enabled() -> bool
{
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_PRE_CALL_FAST_PATH_ENTRY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_fast_arm_execution_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_FAST_ARM_EXECUTION_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_effect_payload_probe_enabled() -> bool
{
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_PRE_CALL_EFFECT_PAYLOAD_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_effect_payload_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_PRE_CALL_EFFECT_PAYLOAD_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_effect_transform_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_PRE_CALL_EFFECT_TRANSFORM_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_closed_form_effect_recipe_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_CLOSED_FORM_EFFECT_RECIPE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_callee_bytecode_effect_model_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_CALLEE_BYTECODE_EFFECT_MODEL_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_operator_coverage_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_OPERATOR_COVERAGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_coverage_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_COVERAGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_value_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_VALUE_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_mass_value_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_MASS_VALUE_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_unknown_value_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_UNKNOWN_VALUE_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_array_iterator_method_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_ARRAY_ITERATOR_METHOD_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_next_method_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_ITERATOR_NEXT_METHOD_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_result_value_source_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_READ_ITERATOR_RESULT_VALUE_SOURCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_index_iteration_coverage_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_INDEX_ITERATION_COVERAGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_write_coverage_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PROPERTY_WRITE_COVERAGE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_operator_coverage_reentry_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_OPERATOR_COVERAGE_REENTRY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_payload_admission_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PAYLOAD_ADMISSION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_payload_materialization_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PAYLOAD_MATERIALIZATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_payload_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_PAYLOAD_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_admission_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_FAST_ARM_ADMISSION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_FAST_ARM_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_entry_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_ENTRY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_DISPATCH_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_DEFAULT_ENABLE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_DEFAULT_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_FALJIT_EVIDENCE_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_FALJIT6_NEUTRAL_PARITY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_POLICY_DISPOSITION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_COST_AND_ADJACENT_ROW_POLICY_METRIC_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_DEFAULT_PROMOTION_REFUSAL_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_CALL_DIRECT2_BYTECODE_EFFECT_RUNTIME_FAST_ARM_TIER_F_BRANCH_CLOSE_PROBE_ONLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_probe_enabled(
) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var(
            "CRUFT_LEJIT_CALL_DIRECT2_CONTINUATION_ISOLATED_CLONE_ARENA_OWNER_TOKEN_STORAGE_BACKING_OBJECT_MATERIALIZATION_STATE_AVAILABILITY_EXECUTION_SUBSTRATE_APPLY_MATERIALIZATION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_EXECUTION_APPLICATION_COMMIT_APPLY_PROBE",
        )
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    })
}
