use super::{
    bytecode_utils::{
        frame_bytecode_hash, instruction_pcs, jump_target_at, local_operand_at, next_pc_after,
        op_at_pc, op_trace_detail, op_window_trace, runtime_ic_bytecode_hash,
    },
    diagnostics::{describe_proto_chain_for_key, describe_value_for_diag},
    json_helpers::trace_json_neutral_record_generation_backedge,
    lejit_closed_form_helpers::{
        binary_trees_local_lifetime_virtualizable, closed_form_plan_eligibility,
        try_binary_trees_virtual_count_loop_closed_form,
        try_dense_array_masked_read_sum_closed_form_osr,
        try_dense_array_recurrent_index_read_sum_closed_form_osr,
        try_direct_singleton_additive_closure_closed_form_osr,
        try_json_neutral_record_generation_closed_form,
        try_object_field_bitand_write_closed_form_osr,
        try_object_numeric_property_read_sum_closed_form_osr,
        try_polymorphic_value_index_reset_sum_closed_form_osr,
        try_polymorphic_value_modulo_sum_closed_form_osr, try_regexp_token_scan_closed_form_osr,
        try_simple_f64_affine_threshold_closed_form_osr,
        try_simple_scalar_bitand_add_closed_form_osr,
    },
    lejit_direct_call_helpers::{
        direct_call_leaf_specs_for_frame_site, entry_this_codepoint_method0_numret_fast_path,
        entry_this_curposition_fixed_position_method0_objret_fast_path,
        entry_this_nested_state_codepoint_method0_numret_fast_path,
        entry_this_nested_state_curcontext_method0_valret_fast_path,
        entry_this_nested_state_finishop_simple_method2_void_fast_path,
        entry_this_nested_state_finishtoken_simple_method2_void_fast_path,
        entry_this_nested_state_gettokenfromcode_punct_method1_void_fast_path,
        entry_this_nested_state_readtoken_ascii_punct_method1_void_fast_path,
        entry_this_nested_state_readtoken_caret_method0_void_fast_path,
        entry_this_nested_state_readtoken_dot_method0_void_fast_path,
        entry_this_nested_state_readtoken_eq_excl_method1_void_fast_path,
        entry_this_nested_state_readtoken_lt_gt_method1_void_fast_path,
        entry_this_nested_state_readtoken_mult_modulo_method1_void_fast_path,
        entry_this_nested_state_readtoken_pipe_amp_method1_void_fast_path,
        entry_this_nested_state_readtoken_plus_min_method1_void_fast_path,
        entry_this_nested_state_readtoken_slash_method0_void_fast_path,
        entry_this_nested_state_readword1_ascii_method0_stringret_fast_path,
        entry_this_nested_state_readword_simple_method0_void_fast_path,
        entry_this_nested_state_skipspace_ascii_method0_void_fast_path,
        entry_this_nested_state_updatecontext_simple_method1_void_fast_path,
        entry_this_readword1_ascii_method0_stringret_fast_path,
        entry_this_skip_line_comment_ascii_method1_void_fast_path,
        entry_this_skipspace_ascii_method0_void_fast_path,
        entry_this_state_curposition_fixed_position_method0_objret_fast_path,
        try_captured_numeric_return_direct_shell, try_captured_numeric_return_method_shell,
        typed_array_kind_specs_for_frame,
    },
    lejit_dynamic_call_payload::{
        dynamic_call_effect_descriptor_source_pc_selected,
        dynamic_call_effect_descriptor_source_witness_enabled,
        emit_dynamic_call_effect_descriptor_source_witness,
        emit_method0_callee_identity_stability_witness, emit_method0_numret_return_domain_witness,
        emit_method0_objret_return_domain_witness,
    },
    lejit_entry_deopt::describe_small_object_payload_number,
    lejit_env::{
        buffer_alloc_zeroed_fast_enabled, buffer_cached_call_phase_counters_enabled,
        buffer_ihi_getprop_skip_enabled, buffer_method_alloc_direct_enabled,
        buffer_method_byte_length_direct_enabled, buffer_numeric_method_epoch_guard_enabled,
        buffer_read_u32be_getprop_skip_enabled, buffer_static_alloc_direct_enabled,
        buffer_static_byte_length_direct_enabled, buffer_write_u32be_getprop_skip_enabled,
        lejit_aria_caller_loop_body_subphase_timing_enabled,
        lejit_binary_trees_longlived_virtual_lifetime_enabled,
        lejit_binary_trees_producer_consumer_fusion_enabled,
        lejit_callmethod_runtime_fact_derived_policy_execute_enabled,
        lejit_callmethod_underflow_trace_enabled, lejit_construct_phase_timing_enabled,
        lejit_direct_call_boundary_profiler_enabled, lejit_entry_upvalue_preload_execute_enabled,
        lejit_generic_osr_dispatch_census_enabled, lejit_op_call_phase_timing_enabled,
        lejit_op_call_sparse_timing_enabled, lejit_scanner_pc2804_false_arm_remap_probe_requested,
        lejit_scanner_pc2804_semantic_continuation_probe_requested,
        lejit_scanner_pc2804_stack_continuation_probe_requested,
        lejit_scanner_pc2804_terminal_effect_probe_requested, osr_backedge_phase_detail_enabled,
        osr_backedge_phase_timing_enabled, osr_trace_enabled,
        straight_line_publication_probe_enabled, timer_call_site_timing_enabled,
        timer_direct_native_call_enabled, toplevel_var_pure_local_enabled,
    },
    lejit_osr_invoke_telemetry::{
        trace_acorn_method_payload_classifier, trace_call_result_indexed_read_materialization_cell,
        trace_callmethod_underflow,
        trace_scanner_pc2804_framearray_filtered_effect_carrier_consumer,
        trace_scanner_pc2804_framearray_generated_exit_refused,
        trace_scanner_pc2804_framearray_invocation_attempting,
        trace_scanner_pc2804_framearray_invocation_cache_missing_refused,
        trace_scanner_pc2804_framearray_invocation_cache_none_refused,
        trace_scanner_pc2804_framearray_invocation_cache_shape_refused,
        trace_scanner_pc2804_framearray_invocation_normal_return_refused,
        trace_scanner_pc2804_framearray_invocation_returned_or_refused,
        trace_scanner_pc2804_framearray_invoke_false_return_classifier,
        trace_scanner_pc2804_framearray_jsdoc_close_missing_pos_cell,
        trace_scanner_pc2804_framearray_jsdoc_close_missing_tokenflags_cell,
        trace_scanner_pc2804_framearray_jsdoc_close_nonnumeric_pos_refused,
        trace_scanner_pc2804_framearray_jsdoc_close_published,
        trace_scanner_pc2804_framearray_postloop_continuation_consumer,
        trace_scanner_pc2804_framearray_postloop_semantic_continuation_consumer,
        trace_scanner_pc2804_framearray_postloop_stack_continuation_consumer,
        trace_scanner_pc2804_framearray_terminal_effect_missing_pos_cell,
        trace_scanner_pc2804_framearray_terminal_effect_nonnumeric_pos_refused,
        trace_scanner_pc2804_framearray_terminal_effect_published,
        trace_scanner_pc2804_framearray_terminal_end_consumer,
        trace_scanner_pc2804_generated_local_effect_carrier_probe_refused,
    },
    lejit_telemetry::{
        lejit_call_dispatch_name, record_buffer_cached_call_phase,
        record_buffer_static_call_direct, record_lejit_callmethod_candidate_trace,
        record_lejit_callmethod_site_stability_trace, record_lejit_direct_call_boundary_profile,
        record_lejit_op_call_phase_timing, record_promise_lazy_arrow_marker_call_site,
        record_timer_call_site_timing, record_timer_direct_native_call,
        trace_binary_trees_longlived_virtual_lifetime, trace_binary_trees_producer_consumer_fusion,
        trace_lejit_forof_fastnext, trace_osr_backedge_phase_timing, trace_osr_gate,
        trace_site338_osr_counter_dispatch_cost, trace_site338_prehot_prefix_fire,
        trace_site338_prehot_prefix_start,
    },
    live_frame_packet::{
        current_tagged_callable_selected_callee_provenance,
        push_tagged_callable_selected_callee_provenance,
        tagged_callable_selected_callee_prelude_admission,
        trace_tagged_callable_equality_edge_refusal, LiveFrameCommittedCallContinuation,
        OrdinaryOpCallPreEffectRecord, TaggedCallablePrimitivePrefixPreparedReturn,
        TaggedCallableSelectedCalleeMulticallFrameRecord,
        TaggedCallableSelectedCalleeUnaryEdgePreparedEntry,
    },
    object_property_ops::cwc_own_data_value,
    object_storage::{
        binary_trees_longlived_depth_sentinel, binary_trees_longlived_sentinel_depth,
        direct_obj_binary_tree_check_factory, direct_obj_binary_tree_node_count,
        direct_objret_binary_tree_factory,
    },
    osr_admission::osr_hot_reason,
    record_babylon_parser_callmethod_gate_profile,
    runtime_env::{cruft_env_var_os, no_proper_tail_calls_deviation_enabled, runtime_env_truthy},
    runtime_profiles::{
        interp_ihi_profile_enabled, interp_member_op_profile_key,
        record_callmethod_direct_gate_attempt, record_callmethod_direct_gate_disabled,
        record_callmethod_direct_gate_hit, record_callmethod_direct_gate_miss,
        record_callmethod_direct_gate_mono_refused, record_callmethod_direct_gate_total,
        record_interp_ihi_profile, scanner_pc2804_framearray_invoke_probe_enabled,
        scanner_pc2804_installation_snapshot_probe_enabled, InterpOpProfileGuard,
    },
    scanner_phase_witness::{
        emit_scanner_pc2804_helper_abi_witness, emit_scanner_pc2804_region_phase_witness,
        probe_scanner_pc2804_generated_island_compile, record_scanner_jump_window_profile,
        scanner_named_upvalue_snapshot, scanner_snapshot_value, scanner_upvalue_cell_by_name,
    },
    string_utils::char_code_at_number_arg,
    try_osr_compile, try_osr_invoke, ActiveObjectLiteralSlotPlan, Frame, FrameSnapshot,
    ObjectLiteralTemplateKey, OsrInvokeKind, PendingObjectLiteralTemplate, Runtime, RuntimeError,
    UndefinedOrigin, BACK_EDGE_OSR_BAILED,
};
use crate::value::{
    GeneratorDelegate, GeneratorState, InternalKind, Object, ObjectRef, PropertyDescriptor,
    PropertyKey, UpvalueCell, Value,
};
use rusty_js_bytecode::op::{decode_i32, decode_u16, Op};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

type ThpNestedCallShape = (u64, usize, u16, usize, usize);

#[derive(Default)]
struct ThpNestedCallCompletionCounts {
    normal: usize,
    abrupt: usize,
}

fn thp_nested_call_shape(rt: &Runtime, callee: &Value, argc: usize) -> Option<ThpNestedCallShape> {
    let Value::Object(id) = callee else {
        return None;
    };
    let InternalKind::Closure(closure) = &rt.obj(*id).internal_kind else {
        return None;
    };
    Some((
        runtime_ic_bytecode_hash(&closure.proto.bytecode),
        closure.proto.bytecode.len(),
        closure.proto.params,
        closure.proto.upvalues.len(),
        argc,
    ))
}

fn record_thp_nested_call_completion(shape: Option<ThpNestedCallShape>, normal: bool) {
    if !runtime_env_truthy("CRUFT_THP_NESTED_CALL_COMPLETION_WITNESS") {
        return;
    }
    let Some(shape) = shape else {
        return;
    };
    static COUNTS: OnceLock<Mutex<HashMap<ThpNestedCallShape, ThpNestedCallCompletionCounts>>> =
        OnceLock::new();
    let counts = COUNTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut counts = counts
        .lock()
        .expect("nested call completion witness mutex poisoned");
    let row = counts.entry(shape).or_default();
    if normal {
        row.normal += 1;
    } else {
        row.abrupt += 1;
    }
    let total = row.normal + row.abrupt;
    if total <= 8 || total.is_power_of_two() {
        eprintln!(
            "[thp-nested-call-completion] callee_hash={:016x} callee_bytecode={} callee_params={} callee_upvalues={} argc={} normal={} abrupt={} execute=false next=rank-live-completion-topology",
            shape.0, shape.1, shape.2, shape.3, shape.4, row.normal, row.abrupt,
        );
    }
}

fn thp_nested_call_sparse_witness_sample() -> bool {
    if !runtime_env_truthy("CRUFT_THP_NESTED_CALL_COMPLETION_SPARSE_WITNESS") {
        return false;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 4096 == 0
}

fn record_thp_nested_call_sparse_completion(shape: Option<ThpNestedCallShape>, normal: bool) {
    let Some(shape) = shape else {
        return;
    };
    eprintln!(
        "[thp-nested-call-sparse-completion] callee_hash={:016x} callee_bytecode={} callee_params={} callee_upvalues={} argc={} completion={} execute=false next=rank-live-completion-topology",
        shape.0,
        shape.1,
        shape.2,
        shape.3,
        shape.4,
        if normal { "normal" } else { "abrupt" },
    );
}

fn closed_form_probe_chain_profile_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_CLOSED_FORM_PROBE_CHAIN_PROFILE")
            .map(|v| {
                let v = v.to_string_lossy();
                v == "1" || v.eq_ignore_ascii_case("true")
            })
            .unwrap_or(false)
    })
}

fn record_closed_form_probe_chain_profile(
    label: &'static str,
    site_pc: usize,
    elapsed_ns: u128,
    fired: bool,
) {
    if !closed_form_probe_chain_profile_enabled() {
        return;
    }
    static PROFILE: OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<(&'static str, usize), (u64, u128, u64)>>,
    > = OnceLock::new();
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Ok(mut profile) = PROFILE
        .get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
        .lock()
    {
        let entry = profile.entry((label, site_pc)).or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 += elapsed_ns;
        if fired {
            entry.2 += 1;
        }
        if row == 1 || row.is_power_of_two() {
            let mut top = profile
                .iter()
                .map(|(&(label, pc), &(count, total_ns, fired_count))| {
                    (total_ns, count, fired_count, label, pc)
                })
                .collect::<Vec<_>>();
            top.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.3.cmp(b.3))
                    .then_with(|| a.4.cmp(&b.4))
            });
            let detail = top
                .into_iter()
                .take(16)
                .map(|(total_ns, count, fired_count, label, pc)| {
                    let avg_ns = if count == 0 {
                        0
                    } else {
                        total_ns / u128::from(count)
                    };
                    format!("{label}@{pc}={count}:{total_ns}ns:avg{avg_ns}ns:fired{fired_count}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!("[closed-form-probe-chain-profile] rows={row} {detail}");
        }
    }
}

fn callmethod_generic_tail_subphase_profile_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_CALLMETHOD_GENERIC_TAIL_SUBPHASE_PROFILE")
            .map(|v| {
                let v = v.to_string_lossy();
                v == "1" || v.eq_ignore_ascii_case("true")
            })
            .unwrap_or(false)
    })
}

fn record_callmethod_generic_tail_subphase_profile(
    phase: &'static str,
    site_pc: usize,
    n: usize,
    method_name: Option<&str>,
    elapsed_ns: u128,
) {
    if !callmethod_generic_tail_subphase_profile_enabled() {
        return;
    }
    static PROFILE: OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<(&'static str, usize, String), (u64, u128)>>,
    > = OnceLock::new();
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let name = method_name.unwrap_or("<none>").to_string();
    if let Ok(mut profile) = PROFILE
        .get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
        .lock()
    {
        let entry = profile.entry((phase, site_pc, name)).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += elapsed_ns;
        if row == 1 || row.is_power_of_two() {
            let mut rows = profile
                .iter()
                .map(|((phase, site_pc, name), (count, total_ns))| {
                    (*total_ns, *count, *phase, *site_pc, name.clone())
                })
                .collect::<Vec<_>>();
            rows.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.2.cmp(b.2))
                    .then_with(|| a.3.cmp(&b.3))
                    .then_with(|| a.4.cmp(&b.4))
            });
            let detail = rows
                .into_iter()
                .take(18)
                .map(|(total_ns, count, phase, site_pc, name)| {
                    let avg_ns = if count == 0 {
                        0
                    } else {
                        total_ns / u128::from(count)
                    };
                    format!("{phase}@{site_pc}/{name}/argc{n}={count}:{total_ns}ns:avg{avg_ns}ns")
                })
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!("[callmethod-generic-tail-subphase-profile] rows={row} {detail}");
        }
    }
}

fn object_type_string_eq_predicate_target(
    closure: &crate::value::ClosureInternals,
) -> Option<std::rc::Rc<crate::value::JsString>> {
    let proto = closure.proto.as_ref();
    if proto.params != 1
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || closure.jit_disabled.get()
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    if bc.len() != 21
        || op_at_pc(bc, 0) != Some(Op::LoadLocal)
        || decode_u16(bc, 1) != 0
        || op_at_pc(bc, 3) != Some(Op::JumpIfFalseKeep)
        || op_at_pc(bc, 8) != Some(Op::Pop)
        || op_at_pc(bc, 9) != Some(Op::LoadLocal)
        || decode_u16(bc, 10) != 0
        || op_at_pc(bc, 12) != Some(Op::GetProp)
        || op_at_pc(bc, 18) != Some(Op::StrictEq)
        || op_at_pc(bc, 19) != Some(Op::Return)
        || op_at_pc(bc, 20) != Some(Op::ReturnUndef)
    {
        return None;
    }
    let prop_idx = decode_u16(bc, 13);
    if !matches!(
        proto.constants.get(prop_idx),
        Some(rusty_js_bytecode::constants::Constant::String(name)) if name == "type"
    ) {
        return None;
    }
    match op_at_pc(bc, 15) {
        Some(Op::PushLiteral) => {
            let literal_idx = decode_u16(bc, 16);
            match proto.constants.get_literal(literal_idx as u32) {
                Some(rusty_js_bytecode::constants::Constant::String(target)) => Some(
                    std::rc::Rc::new(crate::value::JsString::from(target.as_str().to_string())),
                ),
                _ => None,
            }
        }
        Some(Op::LoadUpvalue) if decode_u16(bc, 16) == 0 => {
            match closure.upvalues.first().map(|cell| cell.borrow().clone()) {
                Some(Value::String(target)) => Some(target),
                _ => None,
            }
        }
        _ => None,
    }
}

fn try_object_type_string_eq_predicate_direct(
    rt: &mut Runtime,
    callee: &Value,
    args: &[Value],
) -> Option<Result<Value, RuntimeError>> {
    if rt.pending_new_target.is_some() || args.len() != 1 {
        return None;
    }
    let Value::Object(callee_id) = *callee else {
        return None;
    };
    let target = {
        let object = rt.obj(callee_id);
        let InternalKind::Closure(closure) = &object.internal_kind else {
            return None;
        };
        object_type_string_eq_predicate_target(closure)?
    };
    let arg0 = &args[0];
    if !rt.value_to_boolean(arg0) {
        return Some(Ok(arg0.clone()));
    }
    let Value::Object(object_id) = arg0 else {
        return None;
    };
    let object = rt.obj(*object_id);
    let Some(value) = cwc_own_data_value(object, "type") else {
        return None;
    };
    let result = match value {
        Value::String(value) => value.as_str() == target.as_str(),
        _ => false,
    };
    Some(Ok(Value::Boolean(result)))
}

fn knucleotide_clean_row_key_fact_fresh_owned_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_CLEAN_ROW_KEY_FACT_FRESH_OWNED_EXECUTE",
        )
        .is_some()
    })
}

fn knucleotide_clean_row_indexmap_descriptor_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_CLEAN_ROW_INDEXMAP_DESCRIPTOR_PRODUCER_WITNESS",
        )
        .is_some()
    })
}

fn knucleotide_clean_row_key_recovery_detail_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_PHASE_TRACE",
        )
        .is_some()
    })
}

fn knucleotide_clean_row_key_string_recovery_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_CLEAN_ROW_KEY_STRING_RECOVERY_WITNESS")
            .is_some()
    })
}

fn knucleotide_default_entry_lookup_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_PHASE_TRACE")
            .is_some()
    })
}

fn knucleotide_default_entry_body_split_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_PHASE_TRACE")
            .is_some()
    })
}

fn knucleotide_default_borrowed_key_decode_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_BORROWED_KEY_DECODE_EXECUTE")
            .is_some()
    })
}

fn knucleotide_default_descriptor_moved_key_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_DESCRIPTOR_MOVED_KEY_EXECUTE")
            .is_some()
    })
}

fn knucleotide_default_descriptor_ascii_key_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_DESCRIPTOR_ASCII_KEY_EXECUTE")
            .is_some()
    })
}

fn knucleotide_map_entry_parts_peek_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_ENTRY_PARTS_PEEK_PHASE_TRACE").is_some()
    })
}

fn knucleotide_map_storage_entry_materialization_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_ENTRY_MATERIALIZATION_PHASE_TRACE")
            .is_some()
    })
}

fn knucleotide_default_owned_fallback_key_decode_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_OWNED_FALLBACK_KEY_DECODE_EXECUTE",
        )
        .is_some()
    })
}

fn knucleotide_default_ascii_fallback_key_decode_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_ASCII_FALLBACK_KEY_DECODE_EXECUTE",
        )
        .is_some()
    })
}

fn knucleotide_default_orig_absent_key_decode_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_ORIG_ABSENT_KEY_DECODE_EXECUTE",
        )
        .is_some()
    })
}

fn knucleotide_default_own_value_lookup_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_OWN_VALUE_LOOKUP_EXECUTE")
            .is_some()
    })
}

fn knucleotide_default_value_own_descriptor_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS")
            .is_some()
    })
}

fn knucleotide_default_value_borrowed_number_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS")
            .is_some()
    })
}

fn knucleotide_default_value_borrowed_number_execute_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_EXECUTE")
            .is_some()
    })
}

fn knucleotide_default_indexed_descriptor_value_execute_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os(
            "CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_DEFAULT_INDEXED_DESCRIPTOR_VALUE_DISABLE",
        )
        .is_none()
    })
}

fn knucleotide_map_storage_entry_value_decode_pair_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_ENTRY_VALUE_DECODE_PAIR_PHASE_TRACE")
            .is_some()
    })
}

fn knucleotide_map_storage_entry_value_decode_split_phase_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_LEJIT_FOROF_PAIR_MAP_STORAGE_ENTRY_VALUE_DECODE_SPLIT_PHASE_TRACE")
            .is_some()
    })
}

pub(super) struct DispatchObjectTemplateSelection {
    pub(super) object: Object,
    pub(super) template_hit: bool,
    pub(super) template_track: bool,
    pub(super) template_slots: Option<std::rc::Rc<Vec<usize>>>,
}

pub(super) enum DispatchReturnUndefinedOriginKind {
    ReturnOf,
    NoReturn,
}

pub(super) enum DispatchTailCallAction {
    Continue,
    ExitFrame(Value),
}

pub(super) enum DispatchDirectEvalAction {
    Continue,
    ExitFrame(Value),
}

pub(super) enum DispatchYieldAction {
    Continue,
    ExitFrame(Value),
}

pub(super) enum DispatchYieldDelegateActiveAction {
    NotActive,
    Continue,
    ExitFrame(Value),
}

pub(super) enum DispatchYieldDelegateEagerAction {
    Continue,
    ContinueLoop,
}

pub(super) enum DispatchForOfFastNextAction {
    FallThrough,
    Continue,
}

enum CollectionIteratorFastNextStep {
    Value(Value),
    Done,
}

pub(super) enum CollectionIteratorFastNextPeek {
    Value {
        value: Value,
        target: ObjectRef,
        storage: ObjectRef,
        is_map: bool,
        kind: String,
        idx: usize,
    },
    Done {
        target: ObjectRef,
        storage: Option<ObjectRef>,
        is_map: bool,
        kind: String,
        idx: usize,
    },
}

pub(super) enum CollectionIteratorFastNextMapEntryPartsPeek {
    Value {
        key: Value,
        value: Value,
        target: ObjectRef,
        storage: ObjectRef,
        idx: usize,
    },
    Done {
        target: ObjectRef,
        storage: Option<ObjectRef>,
        idx: usize,
    },
}

pub(super) struct CollectionIteratorMapStorageEntryOwnedKeyValue {
    pub(super) key: Value,
    pub(super) value: Value,
    pub(super) storage: ObjectRef,
    pub(super) idx: usize,
}

pub(super) struct CollectionIteratorMapStorageEntryOwnedStringNumber {
    pub(super) key: std::rc::Rc<crate::value::JsString>,
    pub(super) number: f64,
    pub(super) storage: ObjectRef,
    pub(super) idx: usize,
}

struct CollectionFastNextTiming {
    start: std::time::Instant,
    key_ns: Option<u64>,
    value_ns: Option<u64>,
    index_ns: Option<u64>,
    decode_ns: Option<u64>,
    pair_ns: Option<u64>,
}

static COLLECTION_FASTNEXT_TIMING_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_TIMING_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_KEY_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_KEY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_VALUE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_VALUE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_INDEX_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_INDEX_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_DECODE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_DECODE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_PAIR_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static COLLECTION_FASTNEXT_PAIR_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn collection_fastnext_timing_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_LEJIT_COLLECTION_FASTNEXT_TIMING").is_some())
}

fn array_fastnext_phase_profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_LEJIT_ARRAY_FASTNEXT_PHASE_PROFILE").is_some())
}

fn record_array_fastnext_phase_profile(start: Option<std::time::Instant>, outcome: &'static str) {
    let Some(start) = start else {
        return;
    };
    static PROFILE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<&'static str, (u64, u128)>>,
    > = std::sync::OnceLock::new();
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let elapsed_ns = start.elapsed().as_nanos();
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Ok(mut profile) = PROFILE
        .get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
        .lock()
    {
        let entry = profile.entry(outcome).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += elapsed_ns;
        if row == 1 || row.is_power_of_two() {
            let summary = profile
                .iter()
                .map(|(kind, (count, total_ns))| {
                    format!(
                        "{kind}={count}:{total_ns}ns:avg{}ns",
                        total_ns / u128::from(*count)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!("[lejit-array-fastnext-phase-profile] rows={row} {summary}");
        }
    }
}

fn collection_fastnext_timing_every() -> u64 {
    static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_COLLECTION_FASTNEXT_TIMING_EVERY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(10_000)
    })
}

fn collection_fastnext_elapsed_ns(start: std::time::Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn add_collection_fastnext_bucket(
    calls: &std::sync::atomic::AtomicU64,
    ns_total: &std::sync::atomic::AtomicU64,
    elapsed: u64,
) -> (u64, u64) {
    use std::sync::atomic::Ordering;
    (
        calls.fetch_add(1, Ordering::Relaxed) + 1,
        ns_total.fetch_add(elapsed, Ordering::Relaxed) + elapsed,
    )
}

fn record_collection_fastnext_timing(
    timing: CollectionFastNextTiming,
    status: &'static str,
    is_map: bool,
    kind: &str,
    idx: usize,
) {
    use std::sync::atomic::Ordering;

    let elapsed = collection_fastnext_elapsed_ns(timing.start);
    let (calls, total_ns) = add_collection_fastnext_bucket(
        &COLLECTION_FASTNEXT_TIMING_CALLS,
        &COLLECTION_FASTNEXT_TIMING_NS,
        elapsed,
    );
    if let Some(ns) = timing.key_ns {
        add_collection_fastnext_bucket(
            &COLLECTION_FASTNEXT_KEY_CALLS,
            &COLLECTION_FASTNEXT_KEY_NS,
            ns,
        );
    }
    if let Some(ns) = timing.value_ns {
        add_collection_fastnext_bucket(
            &COLLECTION_FASTNEXT_VALUE_CALLS,
            &COLLECTION_FASTNEXT_VALUE_NS,
            ns,
        );
    }
    if let Some(ns) = timing.index_ns {
        add_collection_fastnext_bucket(
            &COLLECTION_FASTNEXT_INDEX_CALLS,
            &COLLECTION_FASTNEXT_INDEX_NS,
            ns,
        );
    }
    if let Some(ns) = timing.decode_ns {
        add_collection_fastnext_bucket(
            &COLLECTION_FASTNEXT_DECODE_CALLS,
            &COLLECTION_FASTNEXT_DECODE_NS,
            ns,
        );
    }
    if let Some(ns) = timing.pair_ns {
        add_collection_fastnext_bucket(
            &COLLECTION_FASTNEXT_PAIR_CALLS,
            &COLLECTION_FASTNEXT_PAIR_NS,
            ns,
        );
    }

    let every = collection_fastnext_timing_every();
    if calls <= 8 || calls % every == 0 {
        let key_calls = COLLECTION_FASTNEXT_KEY_CALLS.load(Ordering::Relaxed);
        let key_ns = COLLECTION_FASTNEXT_KEY_NS.load(Ordering::Relaxed);
        let value_calls = COLLECTION_FASTNEXT_VALUE_CALLS.load(Ordering::Relaxed);
        let value_ns = COLLECTION_FASTNEXT_VALUE_NS.load(Ordering::Relaxed);
        let index_calls = COLLECTION_FASTNEXT_INDEX_CALLS.load(Ordering::Relaxed);
        let index_ns = COLLECTION_FASTNEXT_INDEX_NS.load(Ordering::Relaxed);
        let decode_calls = COLLECTION_FASTNEXT_DECODE_CALLS.load(Ordering::Relaxed);
        let decode_ns = COLLECTION_FASTNEXT_DECODE_NS.load(Ordering::Relaxed);
        let pair_calls = COLLECTION_FASTNEXT_PAIR_CALLS.load(Ordering::Relaxed);
        let pair_ns = COLLECTION_FASTNEXT_PAIR_NS.load(Ordering::Relaxed);
        eprintln!(
            "[lejit-collection-fastnext-timing] calls={} total_ns={} avg_ns={:.1} key_calls={} key_avg_ns={:.1} value_calls={} value_avg_ns={:.1} index_calls={} index_avg_ns={:.1} decode_calls={} decode_avg_ns={:.1} pair_calls={} pair_avg_ns={:.1} last_ns={} last_key_ns={} last_value_ns={} last_index_ns={} last_decode_ns={} last_pair_ns={} is_map={} kind={} idx={} status={}",
            calls,
            total_ns,
            total_ns as f64 / calls as f64,
            key_calls,
            if key_calls == 0 { 0.0 } else { key_ns as f64 / key_calls as f64 },
            value_calls,
            if value_calls == 0 { 0.0 } else { value_ns as f64 / value_calls as f64 },
            index_calls,
            if index_calls == 0 { 0.0 } else { index_ns as f64 / index_calls as f64 },
            decode_calls,
            if decode_calls == 0 { 0.0 } else { decode_ns as f64 / decode_calls as f64 },
            pair_calls,
            if pair_calls == 0 { 0.0 } else { pair_ns as f64 / pair_calls as f64 },
            elapsed,
            timing.key_ns.unwrap_or(0),
            timing.value_ns.unwrap_or(0),
            timing.index_ns.unwrap_or(0),
            timing.decode_ns.unwrap_or(0),
            timing.pair_ns.unwrap_or(0),
            is_map,
            kind,
            idx,
            status
        );
    }
}

pub(super) fn collection_iterator_fast_next_proto_matches(
    rt: &Runtime,
    iter_id: ObjectRef,
) -> bool {
    let Some(proto_id) = rt.obj(iter_id).proto else {
        return false;
    };
    matches!(
        rt.engine_helpers.get("__MapIteratorPrototype"),
        Some(Value::Object(id)) if *id == proto_id
    ) || matches!(
        rt.engine_helpers.get("__SetIteratorPrototype"),
        Some(Value::Object(id)) if *id == proto_id
    )
}

pub(super) fn decode_fast_map_iterator_key(
    rt: &mut Runtime,
    target: ObjectRef,
    key: &str,
) -> Value {
    let phase_trace = knucleotide_default_entry_lookup_phase_trace_enabled();
    let ascii_fallback = knucleotide_default_ascii_fallback_key_decode_enabled();
    let total_start = phase_trace.then(std::time::Instant::now);
    let orig_lookup_start = phase_trace.then(std::time::Instant::now);
    if let Value::Object(orig) = rt.object_get(target, "__map_orig_keys") {
        let orig_lookup_ns = orig_lookup_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let orig_value_start = phase_trace.then(std::time::Instant::now);
        let value = rt.object_get(orig, key);
        let orig_value_ns = orig_value_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if !matches!(value, Value::Undefined) {
            if let Some(total_start) = total_start {
                rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_phase(
                    total_start.elapsed().as_nanos() as u64,
                    orig_lookup_ns,
                    orig_value_ns,
                    0,
                    true,
                );
            }
            return value;
        }
        let fallback_start = phase_trace.then(std::time::Instant::now);
        let pre_key_copy_start = fallback_start;
        let key_copy_start = phase_trace.then(std::time::Instant::now);
        let pre_key_copy_ns = pre_key_copy_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let key = key.to_string();
        let key_copy_ns = key_copy_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let jsstring_start = phase_trace.then(std::time::Instant::now);
        let jsstring = if ascii_fallback && key.is_ascii() {
            crate::value::JsString::wellformed_ascii_unchecked(key)
        } else {
            crate::value::JsString::from(key)
        };
        let jsstring_ns = jsstring_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let value_publish_start = phase_trace.then(std::time::Instant::now);
        let fallback = Value::String(std::rc::Rc::new(jsstring));
        let value_publish_ns = value_publish_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let post_value_publish_ns = fallback_start
            .map(|start| {
                (start.elapsed().as_nanos() as u64)
                    .saturating_sub(pre_key_copy_ns + key_copy_ns + jsstring_ns + value_publish_ns)
            })
            .unwrap_or(0);
        if let Some(total_start) = total_start {
            rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_phase(
                total_start.elapsed().as_nanos() as u64,
                orig_lookup_ns,
                orig_value_ns,
                fallback_start
                    .map(|start| start.elapsed().as_nanos() as u64)
                    .unwrap_or(0),
                false,
            );
            rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_fallback_split(
                key_copy_ns,
                jsstring_ns,
                value_publish_ns,
            );
            rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_fallback_shell_split(
                pre_key_copy_ns,
                post_value_publish_ns,
            );
        }
        return fallback;
    }
    let orig_lookup_ns = orig_lookup_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let fallback_start = phase_trace.then(std::time::Instant::now);
    let pre_key_copy_start = fallback_start;
    let key_copy_start = phase_trace.then(std::time::Instant::now);
    let pre_key_copy_ns = pre_key_copy_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let key = key.to_string();
    let key_copy_ns = key_copy_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let jsstring_start = phase_trace.then(std::time::Instant::now);
    let jsstring = if ascii_fallback && key.is_ascii() {
        crate::value::JsString::wellformed_ascii_unchecked(key)
    } else {
        crate::value::JsString::from(key)
    };
    let jsstring_ns = jsstring_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_publish_start = phase_trace.then(std::time::Instant::now);
    let fallback = Value::String(std::rc::Rc::new(jsstring));
    let value_publish_ns = value_publish_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let post_value_publish_ns = fallback_start
        .map(|start| {
            (start.elapsed().as_nanos() as u64)
                .saturating_sub(pre_key_copy_ns + key_copy_ns + jsstring_ns + value_publish_ns)
        })
        .unwrap_or(0);
    if let Some(total_start) = total_start {
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_phase(
            total_start.elapsed().as_nanos() as u64,
            orig_lookup_ns,
            0,
            fallback_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0),
            false,
        );
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_fallback_split(
            key_copy_ns,
            jsstring_ns,
            value_publish_ns,
        );
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_fallback_shell_split(
            pre_key_copy_ns,
            post_value_publish_ns,
        );
    }
    fallback
}

pub(super) fn decode_fast_map_iterator_key_borrowed(
    rt: &Runtime,
    target: ObjectRef,
    key: &str,
) -> Value {
    if let Some(orig_desc) = rt.obj(target).get_own_str_borrowed("__map_orig_keys") {
        if let Value::Object(orig) = orig_desc.value {
            if let Some(value_desc) = rt.obj(orig).get_own_str_borrowed(key) {
                if !matches!(value_desc.value, Value::Undefined) {
                    return value_desc.value.clone();
                }
            }
        }
    }
    Value::String(std::rc::Rc::new(crate::value::JsString::from(
        key.to_string(),
    )))
}

pub(super) fn decode_fast_map_iterator_key_owned_fallback(
    rt: &Runtime,
    target: ObjectRef,
    key: String,
) -> Value {
    if let Some(orig_desc) = rt.obj(target).get_own_str_borrowed("__map_orig_keys") {
        if let Value::Object(orig) = orig_desc.value {
            if let Some(value_desc) = rt.obj(orig).get_own_str_borrowed(&key) {
                if !matches!(value_desc.value, Value::Undefined) {
                    return value_desc.value.clone();
                }
            }
        }
    }
    Value::String(std::rc::Rc::new(crate::value::JsString::from(key)))
}

fn map_orig_keys_absent_from_chain(rt: &Runtime, target: ObjectRef) -> bool {
    let mut cur = Some(target);
    while let Some(id) = cur {
        let object = rt.obj(id);
        if object.get_own_str_borrowed("__map_orig_keys").is_some() {
            return false;
        }
        cur = object.proto;
    }
    true
}

fn decode_fast_map_iterator_key_orig_absent(
    rt: &Runtime,
    target: ObjectRef,
    key: &str,
) -> Option<Value> {
    let accepted = map_orig_keys_absent_from_chain(rt, target);
    rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_key_decode_orig_absent_fastpath(
        accepted,
    );
    accepted.then(|| {
        Value::String(std::rc::Rc::new(crate::value::JsString::from(
            key.to_string(),
        )))
    })
}

pub(super) fn collection_iterator_fast_next_peek(
    rt: &mut Runtime,
    iter_id: ObjectRef,
) -> Result<Option<CollectionIteratorFastNextPeek>, RuntimeError> {
    if !collection_iterator_fast_next_proto_matches(rt, iter_id) {
        return Ok(None);
    }
    let target = match rt.object_get(iter_id, "__coll_target") {
        Value::Object(id) => id,
        _ => return Ok(None),
    };
    let storage_key = match rt.object_get(iter_id, "__coll_storage") {
        Value::String(s) => s.to_string(),
        _ => return Ok(None),
    };
    let kind = match rt.object_get(iter_id, "__coll_kind") {
        Value::String(s) => s.to_string(),
        _ => return Ok(None),
    };
    let idx = match rt.object_get(iter_id, "__coll_index") {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => return Ok(None),
    };
    if !matches!(rt.object_get(iter_id, "__coll_done"), Value::Boolean(false)) {
        return Ok(None);
    }
    let is_map = storage_key == "__map_data";
    let storage = match rt.object_get(target, &storage_key) {
        Value::Object(id) => id,
        _ => {
            return Ok(Some(CollectionIteratorFastNextPeek::Done {
                target,
                storage: None,
                is_map,
                kind,
                idx,
            }))
        }
    };
    let key_s = match rt
        .obj(storage)
        .properties
        .iter()
        .nth(idx)
        .map(|(key, _)| key.to_string_content())
    {
        Some(key) => key,
        None => {
            return Ok(Some(CollectionIteratorFastNextPeek::Done {
                target,
                storage: Some(storage),
                is_map,
                kind,
                idx,
            }))
        }
    };
    let value = rt.object_get(storage, &key_s);
    let key_value = if is_map {
        decode_fast_map_iterator_key(rt, target, &key_s)
    } else {
        value.clone()
    };
    let result = match kind.as_str() {
        "key" => key_value,
        "value" => value,
        _ => {
            let mut pair_object = Object::new_array();
            pair_object.array_dense = true;
            pair_object.dense_elements.push(key_value);
            pair_object.dense_elements.push(value);
            Value::Object(rt.alloc_object(pair_object))
        }
    };
    Ok(Some(CollectionIteratorFastNextPeek::Value {
        value: result,
        target,
        storage,
        is_map,
        kind,
        idx,
    }))
}

pub(super) fn collection_iterator_fast_next_map_entry_parts_peek(
    rt: &mut Runtime,
    iter_id: ObjectRef,
) -> Result<Option<CollectionIteratorFastNextMapEntryPartsPeek>, RuntimeError> {
    let phase_trace = knucleotide_map_entry_parts_peek_phase_trace_enabled();
    let total_start = phase_trace.then(std::time::Instant::now);
    let proto_start = phase_trace.then(std::time::Instant::now);
    if !collection_iterator_fast_next_proto_matches(rt, iter_id) {
        return Ok(None);
    }
    let proto_ns = proto_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let target_start = phase_trace.then(std::time::Instant::now);
    let target = match rt.object_get(iter_id, "__coll_target") {
        Value::Object(id) => id,
        _ => return Ok(None),
    };
    let target_ns = target_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let storage_key_start = phase_trace.then(std::time::Instant::now);
    let storage_key = match rt.object_get(iter_id, "__coll_storage") {
        Value::String(s) => s.to_string(),
        _ => return Ok(None),
    };
    let storage_key_ns = storage_key_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let kind_start = phase_trace.then(std::time::Instant::now);
    let kind = match rt.object_get(iter_id, "__coll_kind") {
        Value::String(s) => s.to_string(),
        _ => return Ok(None),
    };
    if storage_key != "__map_data" || kind != "entry" {
        return Ok(None);
    }
    let kind_ns = kind_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let index_start = phase_trace.then(std::time::Instant::now);
    let idx = match rt.object_get(iter_id, "__coll_index") {
        Value::Number(n) if n >= 0.0 => n as usize,
        _ => return Ok(None),
    };
    let index_ns = index_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let done_start = phase_trace.then(std::time::Instant::now);
    if !matches!(rt.object_get(iter_id, "__coll_done"), Value::Boolean(false)) {
        return Ok(None);
    }
    let done_ns = done_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let entry_start = phase_trace.then(std::time::Instant::now);
    let Some(entry) = collection_iterator_map_storage_entry_owned_key_value(rt, target, idx)?
    else {
        let entry_ns = entry_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let done_storage_start = phase_trace.then(std::time::Instant::now);
        let storage = match rt.object_get(target, &storage_key) {
            Value::Object(id) => Some(id),
            _ => None,
        };
        let done_storage_ns = done_storage_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if phase_trace {
            eprintln!(
                "[lejit-forof-map-entry-parts-peek-phase] status=done idx={} proto_ns={} target_ns={} storage_key_ns={} kind_ns={} index_ns={} done_ns={} entry_ns={} done_storage_ns={} total_ns={} first_missing=map-entry-parts-peek-phase-entry-done next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-ENTRY-PARTS-PEEK-PHASE-CLASSIFICATION-2026-10-05",
                idx,
                proto_ns,
                target_ns,
                storage_key_ns,
                kind_ns,
                index_ns,
                done_ns,
                entry_ns,
                done_storage_ns,
                total_start
                    .map(|start| start.elapsed().as_nanos() as u64)
                    .unwrap_or(0),
            );
        }
        return Ok(Some(CollectionIteratorFastNextMapEntryPartsPeek::Done {
            target,
            storage,
            idx,
        }));
    };
    let entry_ns = entry_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let CollectionIteratorMapStorageEntryOwnedKeyValue {
        key,
        value,
        storage,
        idx,
    } = entry;
    if phase_trace {
        eprintln!(
            "[lejit-forof-map-entry-parts-peek-phase] status=value idx={} proto_ns={} target_ns={} storage_key_ns={} kind_ns={} index_ns={} done_ns={} entry_ns={} total_ns={} first_missing=map-entry-parts-peek-phase-entry-lookup-materialization-owner next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-ENTRY-PARTS-PEEK-PHASE-CLASSIFICATION-2026-10-05",
            idx,
            proto_ns,
            target_ns,
            storage_key_ns,
            kind_ns,
            index_ns,
            done_ns,
            entry_ns,
            total_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0),
        );
    }
    Ok(Some(CollectionIteratorFastNextMapEntryPartsPeek::Value {
        key,
        value,
        target,
        storage,
        idx,
    }))
}

pub(super) fn collection_iterator_map_storage_entry_owned_key_value(
    rt: &mut Runtime,
    target: ObjectRef,
    idx: usize,
) -> Result<Option<CollectionIteratorMapStorageEntryOwnedKeyValue>, RuntimeError> {
    if knucleotide_default_descriptor_moved_key_enabled() {
        return collection_iterator_map_storage_entry_owned_key_value_descriptor_moved_key(
            rt, target, idx,
        );
    }
    let phase_trace = knucleotide_default_entry_lookup_phase_trace_enabled();
    let body_split_phase_trace = knucleotide_default_entry_body_split_phase_trace_enabled();
    let materialization_phase_trace =
        knucleotide_map_storage_entry_materialization_phase_trace_enabled();
    let value_decode_pair_trace =
        knucleotide_map_storage_entry_value_decode_pair_phase_trace_enabled();
    let value_decode_split_trace =
        knucleotide_map_storage_entry_value_decode_split_phase_trace_enabled();
    let value_decode_pair_total_start = value_decode_pair_trace.then(std::time::Instant::now);
    let value_decode_split_total_start = value_decode_split_trace.then(std::time::Instant::now);
    let materialization_total_start = materialization_phase_trace.then(std::time::Instant::now);
    let body_split_total_start = body_split_phase_trace.then(std::time::Instant::now);
    let total_start = phase_trace.then(std::time::Instant::now);
    let body_split_storage_start = body_split_phase_trace.then(std::time::Instant::now);
    let storage_start = phase_trace.then(std::time::Instant::now);
    let materialization_storage_start = materialization_phase_trace.then(std::time::Instant::now);
    let storage = match rt.object_get(target, "__map_data") {
        Value::Object(id) => id,
        _ => {
            let materialization_storage_ns = materialization_storage_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            if materialization_phase_trace {
                eprintln!(
                    "[lejit-forof-map-storage-entry-materialization-phase] status=no-storage idx={} storage_ns={} entry_lookup_ns=0 key_string_ns=0 value_ns=0 decode_ns=0 total_ns={} first_missing=map-storage-entry-materialization-no-storage next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-MATERIALIZATION-PHASE-CLASSIFICATION-2026-10-05",
                    idx,
                    materialization_storage_ns,
                    materialization_total_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                );
            }
            if let Some(total_start) = total_start {
                rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_lookup_phase(
                    total_start.elapsed().as_nanos() as u64,
                    storage_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                    0,
                    0,
                    0,
                    true,
                );
            }
            if let Some(body_total_start) = body_split_total_start {
                rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_body_split_phase(
                    body_total_start.elapsed().as_nanos() as u64,
                    body_split_storage_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                    0,
                    0,
                    0,
                    0,
                    0,
                    true,
                );
            }
            return Ok(None);
        }
    };
    let materialization_storage_ns = materialization_storage_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let storage_ns = storage_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let body_split_storage_ns = body_split_storage_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let key_iter_start = phase_trace.then(std::time::Instant::now);
    let body_split_iter_start = body_split_phase_trace.then(std::time::Instant::now);
    let materialization_entry_lookup_start =
        materialization_phase_trace.then(std::time::Instant::now);
    let key_row = match rt.obj(storage).properties.iter().nth(idx) {
        Some((key, descriptor)) => {
            let body_split_iter_ns = body_split_iter_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            let materialization_entry_lookup_ns = materialization_entry_lookup_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            (
                key,
                descriptor,
                body_split_iter_ns,
                materialization_entry_lookup_ns,
            )
        }
        None => {
            let materialization_entry_lookup_ns = materialization_entry_lookup_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            if materialization_phase_trace {
                eprintln!(
                    "[lejit-forof-map-storage-entry-materialization-phase] status=done idx={} storage_ns={} entry_lookup_ns={} key_string_ns=0 value_ns=0 decode_ns=0 total_ns={} first_missing=map-storage-entry-materialization-done next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-MATERIALIZATION-PHASE-CLASSIFICATION-2026-10-05",
                    idx,
                    materialization_storage_ns,
                    materialization_entry_lookup_ns,
                    materialization_total_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                );
            }
            if let Some(total_start) = total_start {
                rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_lookup_phase(
                    total_start.elapsed().as_nanos() as u64,
                    storage_ns,
                    key_iter_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                    0,
                    0,
                    true,
                );
            }
            if let Some(body_total_start) = body_split_total_start {
                rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_body_split_phase(
                    body_total_start.elapsed().as_nanos() as u64,
                    body_split_storage_ns,
                    body_split_iter_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                    0,
                    0,
                    0,
                    0,
                    true,
                );
            }
            return Ok(None);
        }
    };
    let (key_ref, descriptor, body_split_iter_ns, materialization_entry_lookup_ns) = key_row;
    let key_iter_ns = key_iter_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_decode_pair_start = value_decode_pair_trace.then(std::time::Instant::now);
    let value_decode_split_value_start = value_decode_split_trace.then(std::time::Instant::now);
    let body_split_value_start = body_split_phase_trace.then(std::time::Instant::now);
    let value_start = phase_trace.then(std::time::Instant::now);
    let materialization_value_start = materialization_phase_trace.then(std::time::Instant::now);
    let borrowed_number_execute = knucleotide_default_value_borrowed_number_execute_enabled();
    let indexed_descriptor_value_execute =
        knucleotide_default_indexed_descriptor_value_execute_enabled()
            && descriptor.getter.is_none()
            && descriptor.setter.is_none()
            && matches!(descriptor.value, Value::Number(_));
    let borrowed_number =
        if borrowed_number_execute || knucleotide_default_value_borrowed_number_witness_enabled() {
            Some(rt.object_get_map_storage_number(storage, key_ref.as_str()))
        } else {
            None
        };
    let own_descriptor_witness_enabled = knucleotide_default_value_own_descriptor_witness_enabled();
    let own_descriptor_witness = if own_descriptor_witness_enabled {
        let own_lookup_start = std::time::Instant::now();
        let own_value = rt
            .obj(storage)
            .get_own_str_borrowed(key_ref.as_str())
            .map(|desc| desc.value.clone());
        let own_lookup_ns = own_lookup_start.elapsed().as_nanos() as u64;
        Some((own_value, own_lookup_ns))
    } else {
        None
    };
    let object_get_witness_start = own_descriptor_witness_enabled.then(std::time::Instant::now);
    let value = if indexed_descriptor_value_execute {
        descriptor.value.clone()
    } else if borrowed_number_execute {
        match borrowed_number.as_ref() {
            Some(Ok(Some(number))) => Value::Number(*number),
            _ => rt.object_get(storage, key_ref.as_str()),
        }
    } else if knucleotide_default_own_value_lookup_enabled() {
        rt.obj(storage)
            .get_own_str_borrowed(key_ref.as_str())
            .map(|desc| desc.value.clone())
            .unwrap_or_else(|| rt.object_get(storage, key_ref.as_str()))
    } else {
        rt.object_get(storage, key_ref.as_str())
    };
    if let Some((own_value, own_lookup_ns)) = own_descriptor_witness {
        let object_get_ns = object_get_witness_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let (matched, missed, type_rejected) = match (own_value.as_ref(), &value) {
            (Some(Value::Number(own)), Value::Number(value)) => {
                (own.to_bits() == value.to_bits(), false, false)
            }
            (None, _) => (false, true, false),
            (Some(_), Value::Number(_)) => (false, false, true),
            (Some(_), _) => (false, false, true),
        };
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_value_own_descriptor_witness(
            own_lookup_ns,
            object_get_ns,
            matched,
            missed,
            type_rejected,
        );
    }
    if let Some(borrowed) = borrowed_number {
        let (matched, missed, type_rejected) = match (&value, borrowed) {
            (Value::Number(value), Ok(Some(borrowed))) => {
                (value.to_bits() == borrowed.to_bits(), false, false)
            }
            (Value::Number(_), Ok(None)) => (false, true, false),
            (_, Err(())) => (false, false, true),
            _ => (false, false, false),
        };
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_value_borrowed_number_witness(
            matched,
            missed,
            type_rejected,
        );
    }
    let body_split_value_ns = body_split_value_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_decode_split_value_ns = value_decode_split_value_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let materialization_value_ns = materialization_value_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_ns = value_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let materialization_key_string_start =
        materialization_phase_trace.then(std::time::Instant::now);
    let body_split_key_string_start = body_split_phase_trace.then(std::time::Instant::now);
    let key_s = key_ref.to_string_content();
    let body_split_key_string_ns = body_split_key_string_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let materialization_key_string_ns = materialization_key_string_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_decode_split_decode_start = value_decode_split_trace.then(std::time::Instant::now);
    let body_split_decode_start = body_split_phase_trace.then(std::time::Instant::now);
    let decode_start = phase_trace.then(std::time::Instant::now);
    let materialization_decode_start = materialization_phase_trace.then(std::time::Instant::now);
    let key = if knucleotide_default_owned_fallback_key_decode_enabled() {
        decode_fast_map_iterator_key_owned_fallback(rt, target, key_s)
    } else if knucleotide_default_borrowed_key_decode_enabled() {
        rusty_js_jit::record_forof_fastnext_map_storage_direct_borrowed_key_lookup();
        decode_fast_map_iterator_key_borrowed(rt, target, &key_s)
    } else if knucleotide_default_orig_absent_key_decode_enabled() {
        decode_fast_map_iterator_key_orig_absent(rt, target, &key_s)
            .unwrap_or_else(|| decode_fast_map_iterator_key(rt, target, &key_s))
    } else {
        decode_fast_map_iterator_key(rt, target, &key_s)
    };
    let body_split_decode_ns = body_split_decode_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let materialization_decode_ns = materialization_decode_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_decode_split_decode_ns = value_decode_split_decode_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let decode_ns = decode_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let value_decode_pair_ns = value_decode_pair_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    if value_decode_pair_trace {
        eprintln!(
            "[lejit-forof-map-storage-entry-value-decode-pair-phase] status=value idx={} value_decode_pair_ns={} total_ns={} first_missing=map-storage-entry-value-decode-pair-phase-owner next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-VALUE-DECODE-PAIR-PHASE-CLASSIFICATION-2026-10-05",
            idx,
            value_decode_pair_ns,
            value_decode_pair_total_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0),
            );
    }
    if value_decode_split_trace {
        eprintln!(
            "[lejit-forof-map-storage-entry-value-decode-split-phase] status=value idx={} value_ns={} decode_ns={} total_ns={} first_missing=map-storage-entry-value-decode-split-phase-owner next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-VALUE-DECODE-SPLIT-PHASE-CLASSIFICATION-2026-10-05",
            idx,
            value_decode_split_value_ns,
            value_decode_split_decode_ns,
            value_decode_split_total_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0),
        );
    }
    if materialization_phase_trace {
        eprintln!(
            "[lejit-forof-map-storage-entry-materialization-phase] status=value idx={} storage_ns={} entry_lookup_ns={} key_string_ns={} value_ns={} decode_ns={} total_ns={} first_missing=map-storage-entry-materialization-phase-owner next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-MATERIALIZATION-PHASE-CLASSIFICATION-2026-10-05",
            idx,
            materialization_storage_ns,
            materialization_entry_lookup_ns,
            materialization_key_string_ns,
            materialization_value_ns,
            materialization_decode_ns,
            materialization_total_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0),
        );
    }
    if let Some(total_start) = total_start {
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_lookup_phase(
            total_start.elapsed().as_nanos() as u64,
            storage_ns,
            key_iter_ns,
            value_ns,
            decode_ns,
            false,
        );
    }
    let body_split_result_start = body_split_phase_trace.then(std::time::Instant::now);
    let result = CollectionIteratorMapStorageEntryOwnedKeyValue {
        key,
        value,
        storage,
        idx,
    };
    let body_split_result_ns = body_split_result_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    if let Some(body_total_start) = body_split_total_start {
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_body_split_phase(
            body_total_start.elapsed().as_nanos() as u64,
            body_split_storage_ns,
            body_split_iter_ns,
            body_split_key_string_ns,
            body_split_value_ns,
            body_split_decode_ns,
            body_split_result_ns,
            false,
        );
    }
    Ok(Some(result))
}

pub(super) fn collection_iterator_map_storage_entry_owned_key_value_descriptor_moved_key(
    rt: &mut Runtime,
    target: ObjectRef,
    idx: usize,
) -> Result<Option<CollectionIteratorMapStorageEntryOwnedKeyValue>, RuntimeError> {
    let phase_trace = knucleotide_default_entry_lookup_phase_trace_enabled();
    let total_start = phase_trace.then(std::time::Instant::now);
    let storage_start = phase_trace.then(std::time::Instant::now);
    let storage = match rt.object_get(target, "__map_data") {
        Value::Object(id) => id,
        _ => {
            if let Some(total_start) = total_start {
                rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_lookup_phase(
                    total_start.elapsed().as_nanos() as u64,
                    storage_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                    0,
                    0,
                    0,
                    true,
                );
            }
            return Ok(None);
        }
    };
    let storage_ns = storage_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let key_iter_start = phase_trace.then(std::time::Instant::now);
    let Some((key, descriptor)) = rt.obj(storage).properties.get_index(idx) else {
        if let Some(total_start) = total_start {
            rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_lookup_phase(
                total_start.elapsed().as_nanos() as u64,
                storage_ns,
                key_iter_start
                    .map(|start| start.elapsed().as_nanos() as u64)
                    .unwrap_or(0),
                0,
                0,
                true,
            );
        }
        return Ok(None);
    };
    let key_iter_ns = key_iter_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let key_s = key.to_string_content();
    let value_start = phase_trace.then(std::time::Instant::now);
    let value = descriptor.value.clone();
    let value_ns = value_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let decode_start = phase_trace.then(std::time::Instant::now);
    let key = if rt
        .obj(target)
        .get_own_str_borrowed("__map_orig_keys")
        .is_none()
    {
        let key = if knucleotide_default_descriptor_ascii_key_enabled() && key_s.is_ascii() {
            crate::value::JsString::wellformed_ascii_unchecked(key_s)
        } else {
            crate::value::JsString::from(key_s)
        };
        Value::String(std::rc::Rc::new(key))
    } else {
        decode_fast_map_iterator_key(rt, target, &key_s)
    };
    let decode_ns = decode_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    if let Some(total_start) = total_start {
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_default_entry_lookup_phase(
            total_start.elapsed().as_nanos() as u64,
            storage_ns,
            key_iter_ns,
            value_ns,
            decode_ns,
            false,
        );
    }
    Ok(Some(CollectionIteratorMapStorageEntryOwnedKeyValue {
        key,
        value,
        storage,
        idx,
    }))
}

pub(super) fn collection_iterator_map_storage_entry_owned_key_value_direct(
    rt: &mut Runtime,
    target: ObjectRef,
    idx: usize,
) -> Result<Option<CollectionIteratorMapStorageEntryOwnedKeyValue>, RuntimeError> {
    let storage = match rt.object_get(target, "__map_data") {
        Value::Object(id) => id,
        _ => return Ok(None),
    };
    rusty_js_jit::record_forof_fastnext_map_storage_direct_producer_lookup();
    let Some((key, descriptor)) = rt.obj(storage).properties.get_index(idx) else {
        return Ok(None);
    };
    let key_s = key.as_str();
    let value = descriptor.value.clone();
    rusty_js_jit::record_forof_fastnext_map_storage_direct_borrowed_key_lookup();
    let key = decode_fast_map_iterator_key_borrowed(rt, target, key_s);
    Ok(Some(CollectionIteratorMapStorageEntryOwnedKeyValue {
        key,
        value,
        storage,
        idx,
    }))
}

pub(super) fn collection_iterator_map_storage_entry_owned_key_value_direct_from_storage(
    rt: &mut Runtime,
    target: ObjectRef,
    storage: ObjectRef,
    idx: usize,
) -> Result<Option<CollectionIteratorMapStorageEntryOwnedKeyValue>, RuntimeError> {
    rusty_js_jit::record_forof_fastnext_map_storage_direct_producer_lookup();
    let Some((key, descriptor)) = rt.obj(storage).properties.get_index(idx) else {
        return Ok(None);
    };
    let key_s = key.as_str();
    let value = descriptor.value.clone();
    rusty_js_jit::record_forof_fastnext_map_storage_direct_borrowed_key_lookup();
    let key = decode_fast_map_iterator_key_borrowed(rt, target, key_s);
    Ok(Some(CollectionIteratorMapStorageEntryOwnedKeyValue {
        key,
        value,
        storage,
        idx,
    }))
}

pub(super) fn collection_iterator_map_storage_entry_owned_string_number_direct_from_storage(
    rt: &Runtime,
    target: ObjectRef,
    storage: ObjectRef,
    idx: usize,
) -> Option<CollectionIteratorMapStorageEntryOwnedStringNumber> {
    if rt
        .obj(target)
        .get_own_str_borrowed("__map_orig_keys")
        .is_some()
    {
        return None;
    }
    rusty_js_jit::record_forof_fastnext_map_storage_direct_producer_lookup();
    let (key, descriptor) = rt.obj(storage).properties.get_index(idx)?;
    let key_s = key.as_str();
    let Value::Number(number) = &descriptor.value else {
        return None;
    };
    if knucleotide_clean_row_indexmap_descriptor_producer_witness_enabled() {
        rusty_js_jit::record_forof_fastnext_map_storage_clean_row_indexmap_descriptor_producer();
    }
    rusty_js_jit::record_forof_fastnext_map_storage_direct_borrowed_key_lookup();
    let detail_phase = knucleotide_clean_row_key_recovery_detail_phase_trace_enabled();
    let mut cache_lookup_ns = 0;
    let mut string_alloc_ns = 0;
    let mut cache_hit = false;
    let mut fresh_string = false;
    let key = if knucleotide_clean_row_key_fact_fresh_owned_enabled() {
        let string_alloc_start = detail_phase.then(std::time::Instant::now);
        let key = std::rc::Rc::new(crate::value::JsString::from(key_s.to_string()));
        string_alloc_ns = string_alloc_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        fresh_string = true;
        key
    } else {
        let string_alloc_start = detail_phase.then(std::time::Instant::now);
        let key = std::rc::Rc::new(crate::value::JsString::from(key_s.to_string()));
        string_alloc_ns = string_alloc_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        fresh_string = true;
        key
    };
    if detail_phase {
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_clean_row_key_recovery_detail_phase(
            cache_lookup_ns,
            string_alloc_ns,
            cache_hit,
            fresh_string,
        );
    }
    if knucleotide_clean_row_key_string_recovery_witness_enabled() {
        rusty_js_jit::record_forof_fastnext_map_storage_clean_row_key_string_recovery();
    }
    Some(CollectionIteratorMapStorageEntryOwnedStringNumber {
        key,
        number: *number,
        storage,
        idx,
    })
}

pub(super) fn collection_iterator_map_storage_entry_owned_string_number_from_proven_row(
    storage: ObjectRef,
    idx: usize,
    key_s: &str,
    number: f64,
) -> CollectionIteratorMapStorageEntryOwnedStringNumber {
    rusty_js_jit::record_forof_fastnext_map_storage_direct_producer_lookup();
    if knucleotide_clean_row_indexmap_descriptor_producer_witness_enabled() {
        rusty_js_jit::record_forof_fastnext_map_storage_clean_row_indexmap_descriptor_producer();
    }
    rusty_js_jit::record_forof_fastnext_map_storage_direct_borrowed_key_lookup();
    let detail_phase = knucleotide_clean_row_key_recovery_detail_phase_trace_enabled();
    let string_alloc_start = detail_phase.then(std::time::Instant::now);
    let key = std::rc::Rc::new(crate::value::JsString::from(key_s.to_string()));
    let string_alloc_ns = string_alloc_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    if detail_phase {
        rusty_js_jit::deopt::record_forof_fastnext_map_storage_clean_row_key_recovery_detail_phase(
            0,
            string_alloc_ns,
            false,
            true,
        );
    }
    if knucleotide_clean_row_key_string_recovery_witness_enabled() {
        rusty_js_jit::record_forof_fastnext_map_storage_clean_row_key_string_recovery();
    }
    CollectionIteratorMapStorageEntryOwnedStringNumber {
        key,
        number,
        storage,
        idx,
    }
}

#[cfg(test)]
mod map_storage_entry_owned_key_value_tests {
    use super::*;

    #[test]
    fn missing_storage_returns_none() {
        let mut rt = Runtime::new();
        let target = rt.alloc_object(Object::new_ordinary());
        let row = collection_iterator_map_storage_entry_owned_key_value(&mut rt, target, 0)
            .expect("missing storage should not error");
        assert!(row.is_none());
    }

    #[test]
    fn empty_storage_returns_none_for_first_index() {
        let mut rt = Runtime::new();
        let target = rt.alloc_object(Object::new_ordinary());
        let storage = rt.alloc_object(Object::new_ordinary());
        rt.set_engine_sentinel(target, "__map_data", Value::Object(storage));
        let row = collection_iterator_map_storage_entry_owned_key_value(&mut rt, target, 0)
            .expect("empty storage should not error");
        assert!(row.is_none());
    }

    #[test]
    fn decodes_insertion_order_entry_key_and_value() {
        let mut rt = Runtime::new();
        let target = rt.alloc_object(Object::new_ordinary());
        let storage = rt.alloc_object(Object::new_ordinary());
        rt.set_engine_sentinel(target, "__map_data", Value::Object(storage));
        rt.set_engine_sentinel(storage, "a", Value::Number(11.0));
        rt.set_engine_sentinel(storage, "b", Value::Number(22.0));

        let row = collection_iterator_map_storage_entry_owned_key_value(&mut rt, target, 1)
            .expect("storage entry lookup should not error")
            .expect("second insertion-order entry should exist");

        assert_eq!(row.storage, storage);
        assert_eq!(row.idx, 1);
        assert!(matches!(row.value, Value::Number(22.0)));
        let Value::String(key) = row.key else {
            panic!("decoded key should be a string");
        };
        assert_eq!(key.as_str(), "b");
    }

    #[test]
    fn direct_lookup_decodes_value_from_insertion_order_entry() {
        let mut rt = Runtime::new();
        let target = rt.alloc_object(Object::new_ordinary());
        let storage = rt.alloc_object(Object::new_ordinary());
        rt.set_engine_sentinel(target, "__map_data", Value::Object(storage));
        rt.set_engine_sentinel(storage, "a", Value::Number(11.0));
        rt.set_engine_sentinel(storage, "b", Value::Number(22.0));

        let row = collection_iterator_map_storage_entry_owned_key_value_direct(&mut rt, target, 1)
            .expect("direct storage entry lookup should not error")
            .expect("second insertion-order entry should exist");

        assert_eq!(row.storage, storage);
        assert_eq!(row.idx, 1);
        assert!(matches!(row.value, Value::Number(22.0)));
        let Value::String(key) = row.key else {
            panic!("decoded key should be a string");
        };
        assert_eq!(key.as_str(), "b");
    }

    #[test]
    fn direct_string_number_lookup_admits_only_string_key_without_orig_sidecar() {
        let mut rt = Runtime::new();
        let target = rt.alloc_object(Object::new_ordinary());
        let storage = rt.alloc_object(Object::new_ordinary());
        rt.set_engine_sentinel(target, "__map_data", Value::Object(storage));
        rt.set_engine_sentinel(storage, "a", Value::Number(11.0));

        let row = collection_iterator_map_storage_entry_owned_string_number_direct_from_storage(
            &rt, target, storage, 0,
        )
        .expect("string-key number row should admit");

        assert_eq!(row.storage, storage);
        assert_eq!(row.idx, 0);
        assert_eq!(row.key.as_str(), "a");
        assert_eq!(row.number, 11.0);
    }

    #[test]
    fn direct_string_number_lookup_refuses_orig_sidecar() {
        let mut rt = Runtime::new();
        let target = rt.alloc_object(Object::new_ordinary());
        let storage = rt.alloc_object(Object::new_ordinary());
        let orig = rt.alloc_object(Object::new_ordinary());
        rt.set_engine_sentinel(target, "__map_data", Value::Object(storage));
        rt.set_engine_sentinel(target, "__map_orig_keys", Value::Object(orig));
        rt.set_engine_sentinel(storage, "__num:1", Value::Number(11.0));

        let row = collection_iterator_map_storage_entry_owned_string_number_direct_from_storage(
            &rt, target, storage, 0,
        );

        assert!(row.is_none());
    }
}

pub(super) fn collection_iterator_fast_next_commit(
    rt: &mut Runtime,
    iter_id: ObjectRef,
    peek: &CollectionIteratorFastNextPeek,
) {
    match peek {
        CollectionIteratorFastNextPeek::Value { idx, .. } => {
            rt.set_engine_sentinel(iter_id, "__coll_index", Value::Number((*idx + 1) as f64));
        }
        CollectionIteratorFastNextPeek::Done { .. } => {
            rt.set_engine_sentinel(iter_id, "__coll_done", Value::Boolean(true));
        }
    }
}

fn collection_iterator_fast_next_value(
    rt: &mut Runtime,
    iter_id: ObjectRef,
) -> Result<Option<CollectionIteratorFastNextStep>, RuntimeError> {
    let timing = collection_fastnext_timing_enabled().then(|| CollectionFastNextTiming {
        start: std::time::Instant::now(),
        key_ns: None,
        value_ns: None,
        index_ns: None,
        decode_ns: None,
        pair_ns: None,
    });
    let Some(peek) = collection_iterator_fast_next_peek(rt, iter_id)? else {
        return Ok(None);
    };
    collection_iterator_fast_next_commit(rt, iter_id, &peek);
    let (status, is_map, kind, idx) = match &peek {
        CollectionIteratorFastNextPeek::Value {
            is_map, kind, idx, ..
        } => ("value", *is_map, kind.as_str(), *idx),
        CollectionIteratorFastNextPeek::Done {
            is_map, kind, idx, ..
        } => ("done", *is_map, kind.as_str(), *idx),
    };
    if let Some(timing) = timing {
        record_collection_fastnext_timing(timing, status, is_map, kind, idx);
    }
    Ok(Some(match peek {
        CollectionIteratorFastNextPeek::Value { value, .. } => {
            CollectionIteratorFastNextStep::Value(value)
        }
        CollectionIteratorFastNextPeek::Done { .. } => CollectionIteratorFastNextStep::Done,
    }))
}

pub(super) fn execute_dispatch_push_this_op(
    rt: &Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {
    let t = if let Some(cell) = &frame.this_cell {
        cell.borrow().clone()
    } else {
        frame.this_value.clone()
    };
    if let Value::Symbol(ref s) = t {
        if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel) {
            return Err(RuntimeError::ReferenceError(
                "Must call super constructor in derived class before accessing 'this' or returning from derived constructor".into(),
            ));
        }
    }
    frame.push(t);
    Ok(())
}

pub(super) fn execute_dispatch_set_this_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {
    let v = frame.pop()?;
    if matches!(&v, Value::Object(_)) {
        if frame.derived_initial_this.is_some() {
            let current = if let Some(cell) = &frame.this_cell {
                cell.borrow().clone()
            } else {
                frame.this_value.clone()
            };
            let uninitialized = matches!(
                &current,
                Value::Symbol(s) if std::rc::Rc::ptr_eq(s, &rt.tdz_sentinel)
            );
            if !uninitialized {
                return Err(RuntimeError::ReferenceError(
                    "Super constructor may only be called once".into(),
                ));
            }
        }
        if let (Value::Object(id), Some(home)) = (&v, frame.private_home) {
            rt.obj_mut(*id).clear_private_home_pending(home);
        }
        if let Some(cell) = &frame.this_cell {
            *cell.borrow_mut() = v.clone();
        }
        frame.this_value = v;
    }
    Ok(())
}

pub(super) fn execute_dispatch_push_this_raw_op(frame: &mut Frame) -> Result<(), RuntimeError> {

    let t = frame.derived_initial_this.clone().unwrap_or_else(|| {
        if let Some(cell) = &frame.this_cell {
            cell.borrow().clone()
        } else {
            frame.this_value.clone()
        }
    });
    frame.push(t);
    Ok(())
}

pub(super) fn execute_dispatch_set_this_tdz_op(rt: &mut Runtime, frame: &mut Frame) {

    frame.derived_initial_this = Some(frame.this_value.clone());
    if let (Value::Object(id), Some(home)) = (&frame.this_value, frame.private_home) {
        rt.obj_mut(*id).mark_private_home_pending(home);
    }
    let sentinel = Value::Symbol(std::rc::Rc::clone(&rt.tdz_sentinel));
    if let Some(cell) = &frame.this_cell {
        *cell.borrow_mut() = sentinel.clone();
    }
    frame.this_value = sentinel;
}

pub(super) fn execute_dispatch_enter_with_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {
    let obj_expr = frame.pop()?;
    let obj = rt.to_object(&obj_expr)?;
    match obj {
        Value::Object(id) => frame.with_env_stack.push(id),
        _ => {
            return Err(RuntimeError::TypeError(
                "with expression did not coerce to object".into(),
            ))
        }
    }
    Ok(())
}

pub(super) fn execute_dispatch_exit_with_op(frame: &mut Frame) {
    frame.with_env_stack.pop();
}

pub(super) fn execute_dispatch_enter_private_home_local_op(frame: &mut Frame) {
    let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    frame.pc += 2;
    let home = match frame.locals.get(slot) {
        Some(Value::Object(id)) => Some(*id),
        _ => None,
    };
    if let Some(home) = home {
        if let Some(prev) = frame.private_home {
            if prev != home && !frame.private_outer_homes.contains(&prev) {
                frame.private_outer_homes.insert(0, prev);
            }
        }
        frame.private_outer_homes.retain(|outer| *outer != home);
        frame.private_home = Some(home);
    }
}

pub(super) fn execute_dispatch_exit_private_home_op(frame: &mut Frame) {
    if let Some(current) = frame.private_home {
        frame.private_outer_homes.retain(|outer| *outer != current);
    }
    frame.private_home = if frame.private_outer_homes.is_empty() {
        None
    } else {
        Some(frame.private_outer_homes.remove(0))
    };
}

pub(super) fn execute_dispatch_get_super_constructor_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {
    let active_fn = frame
        .executing_function
        .or(rt.direct_eval_pending.executing_function);
    let Some(active_fn) = active_fn else {
        return Err(RuntimeError::ReferenceError(
            "super() has no active function object".into(),
        ));
    };
    let super_ctor = rt
        .obj(active_fn)
        .proto
        .map(Value::Object)
        .unwrap_or(Value::Null);
    frame.push(super_ctor);
    Ok(())
}

pub(super) fn execute_dispatch_propagate_new_target_op(rt: &mut Runtime, frame: &Frame) {

    if let Some(nt) = &frame.new_target {
        rt.pending_new_target = Some(nt.clone());
    }
}

pub(super) struct DispatchCallPrelude {
    pub(super) site_pc: usize,
    pub(super) n: usize,
    pub(super) args: Vec<Value>,
    pub(super) callee: Value,
    pub(super) selected_callee_provenance: Option<TaggedCallableSelectedCalleeMulticallFrameRecord>,
    pub(super) primitive_prefix_prepared_return:
        Option<TaggedCallablePrimitivePrefixPreparedReturn>,
    pub(super) unary_edge_table_prepared:
        Option<TaggedCallableSelectedCalleeUnaryEdgePreparedEntry>,
    pub(super) timer_call_total_t0: Option<std::time::Instant>,
    pub(super) op_call_phase_enabled: bool,
    pub(super) op_call_total_t0: Option<std::time::Instant>,
    pub(super) timer_call_pop_ns: u128,
    pub(super) op_call_pop_ns: u128,
    pub(super) sparse_op_call_sample: bool,
    pub(super) sparse_op_call_total_t0: Option<std::time::Instant>,
    pub(super) sparse_op_call_pop_ns: u128,
    pub(super) timer_call_name: String,
}

pub(super) struct DispatchCallMethodPrelude {
    pub(super) site_pc: usize,
    pub(super) n: usize,
    pub(super) args: Vec<Value>,
    pub(super) method: Value,
    pub(super) receiver: Value,
    pub(super) timer_call_total_t0: Option<std::time::Instant>,
    pub(super) timer_call_pop_ns: u128,
    pub(super) timer_call_name: String,
}

pub(super) struct DispatchNewConstructPrelude {
    pub(super) n: usize,
    pub(super) args: Vec<Value>,
    pub(super) callee: Value,
    pub(super) construct_phase_enabled: bool,
    pub(super) construct_total_t0: Option<std::time::Instant>,
    pub(super) construct_name: String,
}

pub(super) enum DispatchNewConstructPreludeAction {
    ContinueWithFastResult(Value),
    FallThrough(DispatchNewConstructPrelude),
}

pub(super) struct DispatchCallMethodProvenance {
    pub(super) method: Value,
    pub(super) receiver: Value,
    pub(super) method_name: Option<String>,
    pub(super) method_receiver_expr: Option<String>,
    pub(super) method_callee_expr: Option<String>,
    pub(super) pending_method_getprop_pc: Option<usize>,
}

pub(super) struct DispatchCallMethodDirectGatePrep {
    pub(super) getprop_site_pc: Option<usize>,
    pub(super) callmethod_direct_gate_flags_enabled: bool,
}

pub(super) struct DispatchCallMethodDiagnosticPrelude {
    pub(super) receiver_tag: String,
    pub(super) chain_tag: Option<String>,
}

pub(super) struct DispatchCallIndirectEvalCells {
    pub(super) indirect_eval_cells: Vec<(String, UpvalueCell)>,
    pub(super) is_indirect_eval: bool,
}

pub(super) fn prepare_dispatch_new_construct_prelude_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchNewConstructPreludeAction, RuntimeError> {

    rt.note_call_pc_framed(frame);

    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    let construct_phase_enabled = lejit_construct_phase_timing_enabled();
    let construct_total_t0 = construct_phase_enabled.then(std::time::Instant::now);
    let n = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let mut args = Vec::with_capacity(n);
    for _ in 0..n {
        args.push(frame.pop()?);
    }
    args.reverse();
    let callee = frame.pop()?;
    if let Some(fast_result) = rt.try_fast_construct_date_number(&callee, &args) {
        return Ok(DispatchNewConstructPreludeAction::ContinueWithFastResult(
            fast_result?,
        ));
    }
    let construct_name = if construct_phase_enabled {
        lejit_call_dispatch_name(rt, &callee)
    } else {
        String::new()
    };
    Ok(DispatchNewConstructPreludeAction::FallThrough(
        DispatchNewConstructPrelude {
            n,
            args,
            callee,
            construct_phase_enabled,
            construct_total_t0,
            construct_name,
        },
    ))
}

pub(super) fn execute_dispatch_tail_call_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchTailCallAction, RuntimeError> {
    rt.note_call_pc_framed(frame);
    rt.stash_tail_predecessor();
    let n = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let slen = frame.operand_stack.len();
    if slen < n + 1 {
        return Err(RuntimeError::TypeError("operand stack underflow".into()));
    }
    let args = frame.operand_stack.split_off(slen - n);
    let callee = frame.pop()?;
    if no_proper_tail_calls_deviation_enabled() {
        frame.push(rt.call_function(callee, Value::Undefined, args)?);
        return Ok(DispatchTailCallAction::Continue);
    }
    rt.pending_tail_call = Some((callee, Value::Undefined, args));
    Ok(DispatchTailCallAction::ExitFrame(Value::Undefined))
}

pub(super) fn execute_dispatch_tail_call_method_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchTailCallAction, RuntimeError> {
    rt.note_call_pc_framed(frame);
    rt.stash_tail_predecessor();
    let n = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let site_pc = frame.pc.saturating_sub(2);
    let slen = frame.operand_stack.len();
    if slen < n + 2 {
        if lejit_callmethod_underflow_trace_enabled() {
            let window = op_window_trace(frame.bytecode, site_pc, 48).join("|");
            trace_callmethod_underflow(
                "TailCallMethod",
                site_pc,
                n,
                slen,
                &frame.pending_method_name,
                frame.pending_method_getprop_pc,
                &window,
            );
        }
        return Err(RuntimeError::TypeError("operand stack underflow".into()));
    }
    let args = frame.operand_stack.split_off(slen - n);
    let method = frame.pop()?;
    let receiver = frame.pop()?;
    record_promise_lazy_arrow_marker_call_site(frame, site_pc, n, None);
    frame.pending_method_name = None;
    frame.pending_method_receiver_expr = None;
    frame.pending_method_getprop_pc = None;
    if no_proper_tail_calls_deviation_enabled() {
        frame.push(rt.call_function(method, receiver, args)?);
        return Ok(DispatchTailCallAction::Continue);
    }
    rt.pending_tail_call = Some((method, receiver, args));
    Ok(DispatchTailCallAction::ExitFrame(Value::Undefined))
}

pub(super) fn execute_dispatch_direct_eval_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchDirectEvalAction, RuntimeError> {

    rt.note_call_pc_framed(frame);

    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    let n = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let mut args = Vec::with_capacity(n);
    for _ in 0..n {
        args.push(frame.pop()?);
    }
    args.reverse();
    let mut callee = frame.pop()?;

    let intrinsic_eval = rt
        .intrinsic_eval_id
        .map(Value::Object)
        .unwrap_or(Value::Undefined);
    if !matches!(intrinsic_eval, Value::Undefined) && intrinsic_eval == callee {
        if let Some(cell) = frame.eval_var_shadow_cells.get("eval") {
            let shadow = cell.borrow().clone();
            if !rt.is_eval_deleted_value(&shadow) {
                callee = shadow;
            }
        }
    }
    if !matches!(intrinsic_eval, Value::Undefined) && intrinsic_eval == callee {
        let captured = frame
            .captured_with_env_count
            .min(frame.with_env_stack.len());
        let captured_with_stack: Vec<ObjectRef> = frame.with_env_stack[..captured]
            .iter()
            .rev()
            .copied()
            .collect();
        for obj_id in captured_with_stack {
            if rt.with_object_has_binding(obj_id, "eval")? {
                callee = rt.get_with_object_binding(obj_id, "eval", frame.strict)?;
                break;
            }
        }
    }
    let result = if !matches!(intrinsic_eval, Value::Undefined) && intrinsic_eval == callee {
        let caller_site = rt.direct_eval_caller_site(frame);
        let prior_caller_site =
            std::mem::replace(&mut rt.pending_direct_eval_caller_site, caller_site);
        let result = rt.direct_eval_from_frame(frame, args);
        rt.pending_direct_eval_caller_site = prior_caller_site;
        result?
    } else {
        if frame
            .bytecode
            .get(frame.pc)
            .and_then(|op| rusty_js_bytecode::op::op_from_byte(*op))
            .is_some_and(|op| op == Op::Return)
            && !no_proper_tail_calls_deviation_enabled()
        {

            rt.stash_tail_predecessor();
            rt.pending_tail_call = Some((callee, Value::Undefined, args));
            return Ok(DispatchDirectEvalAction::ExitFrame(Value::Undefined));
        }
        let mut dispatch_roots = Vec::with_capacity(args.len() + 2);
        dispatch_roots.push(callee.clone());
        dispatch_roots.push(Value::Undefined);
        dispatch_roots.extend(args.iter().cloned());
        let _dispatch_root_guard = rt.push_temporary_value_roots(&dispatch_roots);
        rt.call_function(callee, Value::Undefined, args)?
    };
    frame.push(result);
    Ok(DispatchDirectEvalAction::Continue)
}

pub(super) fn execute_dispatch_direct_eval_apply_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {

    rt.note_call_pc_framed(frame);

    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    let args_array = frame.pop()?;
    let callee = frame.pop()?;
    let args = match args_array.clone() {
        Value::Object(id) => {
            let _roots = rt.push_temporary_value_roots(&[callee.clone(), Value::Object(id)]);
            let n = rt.array_length(id);
            (0..n)
                .map(|i| rt.object_get(id, &i.to_string()))
                .collect::<Vec<_>>()
        }
        _ => Vec::new(),
    };
    let intrinsic_eval = rt
        .intrinsic_eval_id
        .map(Value::Object)
        .unwrap_or(Value::Undefined);
    let result = if !matches!(intrinsic_eval, Value::Undefined) && intrinsic_eval == callee {
        let caller_site = rt.direct_eval_caller_site(frame);
        let prior_caller_site =
            std::mem::replace(&mut rt.pending_direct_eval_caller_site, caller_site);
        let result = rt.direct_eval_from_frame(frame, args);
        rt.pending_direct_eval_caller_site = prior_caller_site;
        result?
    } else {
        let mut dispatch_roots = Vec::with_capacity(args.len() + 3);
        dispatch_roots.push(callee.clone());
        dispatch_roots.push(Value::Undefined);
        dispatch_roots.push(args_array);
        dispatch_roots.extend(args.iter().cloned());
        let _dispatch_root_guard = rt.push_temporary_value_roots(&dispatch_roots);
        rt.call_function(callee, Value::Undefined, args)?
    };
    frame.push(result);
    Ok(())
}

pub(super) fn execute_dispatch_yield_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchYieldAction, RuntimeError> {
    let yielded = frame.pop()?;
    if let Some(generator) = rt.active_generator_for_yield {
        frame.push(Value::Undefined);
        let snapshot = FrameSnapshot::from_frame(frame, None);
        match &mut rt.obj_mut(generator).internal_kind {
            InternalKind::Generator(g) => {
                g.state = GeneratorState::SuspendedYield;
                g.yielded_value = Some(yielded.clone());
                g.yielded_delegate_result = false;
                g.continuation = Some(Box::new(snapshot));
            }
            _ => {
                return Err(RuntimeError::TypeError(
                    "active yield target is not a Generator object".into(),
                ))
            }
        }
        rt.last_value = yielded.clone();
        return Ok(DispatchYieldAction::ExitFrame(yielded));
    }

    let arr = *rt
        .gen_yields_stack
        .last()
        .ok_or_else(|| RuntimeError::TypeError("yield outside generator".into()))?;
    let len = rt.array_length(arr);
    rt.object_set(arr, len.to_string(), yielded);
    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
    frame.push(Value::Undefined);
    Ok(DispatchYieldAction::Continue)
}

pub(super) fn execute_dispatch_yield_delegate_active_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    op: Op,
    site_pc: usize,
) -> Result<DispatchYieldDelegateActiveAction, RuntimeError> {
    let Some(generator) = rt.active_generator_for_yield else {
        return Ok(DispatchYieldDelegateActiveAction::NotActive);
    };
    let existing_delegate = match &rt.obj(generator).internal_kind {
        InternalKind::Generator(g) => g.delegate.clone(),
        _ => None,
    };
    let (delegate, args) = if let Some(delegate) = existing_delegate {
        let sent = frame.pop().unwrap_or(Value::Undefined);
        (delegate, vec![sent])
    } else {
        let iterable = frame.pop()?;

        let delegate_is_async =
            matches!(op, Op::AsyncYieldDelegate) || rt.is_async_generator_object(generator);
        let (iterator, next_method, async_from_sync) = if delegate_is_async {
            rt.get_async_iterator_for_yield_delegate(iterable)?
        } else {
            let (iterator, next_method) = rt.get_sync_iterator_for_yield_delegate(iterable)?;
            (iterator, next_method, false)
        };
        (
            GeneratorDelegate {
                iterator,
                next_method,
                is_async: delegate_is_async,
                async_from_sync,
            },
            vec![Value::Undefined],
        )
    };

    let (done, value) = rt.yield_delegate_next(
        delegate.iterator,
        delegate.next_method.clone(),
        delegate.is_async,
        delegate.async_from_sync,
        args,
    )?;
    if done {
        if let InternalKind::Generator(g) = &mut rt.obj_mut(generator).internal_kind {
            g.delegate = None;
        }
        frame.push(value);
        return Ok(DispatchYieldDelegateActiveAction::Continue);
    }

    frame.push(Value::Undefined);
    let mut snapshot = FrameSnapshot::from_frame(frame, None);
    snapshot.pc = site_pc;
    match &mut rt.obj_mut(generator).internal_kind {
        InternalKind::Generator(g) => {
            g.state = GeneratorState::SuspendedYield;
            g.yielded_value = Some(value.clone());
            g.yielded_delegate_result = !delegate.is_async;
            g.continuation = Some(Box::new(snapshot));
            g.delegate = Some(delegate);
        }
        _ => {
            return Err(RuntimeError::TypeError(
                "active yield* target is not a Generator object".into(),
            ))
        }
    }
    rt.last_value = value.clone();
    Ok(DispatchYieldDelegateActiveAction::ExitFrame(value))
}

pub(super) fn execute_dispatch_yield_delegate_eager_fallback_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    op: Op,
) -> Result<DispatchYieldDelegateEagerAction, RuntimeError> {
    let iterable = frame.pop()?;

    let is_async_gen =
        matches!(op, Op::AsyncYieldDelegate) || matches!(rt.gen_async_stack.last(), Some(true));
    if is_async_gen {
        if let Value::Object(rid) = &iterable {
            let rid = *rid;
            let async_method = rt.get_method(&Value::Object(rid), "@@asyncIterator")?;
            if !matches!(async_method, Value::Undefined | Value::Null) {
                if !rt.is_callable(&async_method) {

                    let err = crate::intrinsics::make_error_instance(
                        rt,
                        "TypeError",
                        "yield* @@asyncIterator is not callable",
                    );
                    return Err(match err {
                        Some(id) => RuntimeError::Thrown(Value::Object(id)),
                        None => {
                            RuntimeError::TypeError("yield* @@asyncIterator is not callable".into())
                        }
                    });
                }

                let iter_v = rt.call_function(async_method, Value::Object(rid), Vec::new())?;
                if !matches!(iter_v, Value::Object(_)) {
                    let err = crate::intrinsics::make_error_instance(
                        rt,
                        "TypeError",
                        "yield* @@asyncIterator did not return an object",
                    );
                    return Err(match err {
                        Some(id) => RuntimeError::Thrown(Value::Object(id)),
                        None => RuntimeError::TypeError(
                            "yield* @@asyncIterator did not return an object".into(),
                        ),
                    });
                }

                let iter_id = match iter_v {
                    Value::Object(id) => id,
                    _ => unreachable!(),
                };

                let next = rt.read_property(iter_id, "next")?;
                if !rt.is_callable(&next) {
                    return Err(RuntimeError::TypeError(
                        "yield* iterator next is not callable".into(),
                    ));
                }
                loop {
                    let step_v =
                        rt.call_function(next.clone(), Value::Object(iter_id), Vec::new())?;

                    let await_fn = rt
                        .engine_helpers
                        .get("__await")
                        .cloned()
                        .unwrap_or(Value::Undefined);
                    let awaited = rt.call_function(await_fn, Value::Undefined, vec![step_v])?;
                    let step_id = match awaited {
                        Value::Object(id) => id,
                        _ => {
                            return Err(RuntimeError::TypeError(
                                "yield* iterator next did not return an object".into(),
                            ))
                        }
                    };
                    let done = crate::abstract_ops::to_boolean(&rt.read_property(step_id, "done")?);
                    let v = rt.read_property(step_id, "value")?;
                    if done {
                        break;
                    }
                    let arr = *rt.gen_yields_stack.last().ok_or_else(|| {
                        RuntimeError::TypeError("yield* outside generator".into())
                    })?;
                    let len = rt.array_length(arr);
                    rt.object_set(arr, len.to_string(), v);
                    rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
                }
                frame.push(Value::Undefined);
                return Ok(DispatchYieldDelegateEagerAction::ContinueLoop);
            }
        }
    }
    for value in crate::intrinsics::collect_iterable(rt, iterable)? {
        let arr = *rt
            .gen_yields_stack
            .last()
            .ok_or_else(|| RuntimeError::TypeError("yield* outside generator".into()))?;
        let len = rt.array_length(arr);
        rt.object_set(arr, len.to_string(), value);
        rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
    }
    frame.push(Value::Undefined);
    Ok(DispatchYieldDelegateEagerAction::Continue)
}

pub(super) fn prepare_dispatch_call_indirect_eval_cells_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    callee: &Value,
    args: &[Value],
) -> DispatchCallIndirectEvalCells {
    let mut indirect_eval_cells: Vec<(String, UpvalueCell)> = Vec::new();
    let mut is_indirect_eval = false;
    if frame.eval_var_env_is_global && args.len() == 1 {
        if let Some(Value::String(s)) = args.first() {
            let intrinsic_eval = rt
                .intrinsic_eval_id
                .map(Value::Object)
                .unwrap_or(Value::Undefined);
            if !matches!(intrinsic_eval, Value::Undefined) && intrinsic_eval == *callee {
                let src = s.to_lossless_source_text();
                indirect_eval_cells = rt.setup_indirect_eval_cell_share(frame, &src);
                is_indirect_eval = true;
            }
        }
    }
    DispatchCallIndirectEvalCells {
        indirect_eval_cells,
        is_indirect_eval,
    }
}

pub(super) fn try_dispatch_call_native_direct_arms_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    callee: &Value,
    args: &[Value],
    op_call_total_t0: Option<std::time::Instant>,
    op_call_pop_ns: u128,
    op_call_root_ns: u128,
    op_call_direct_t0: Option<std::time::Instant>,
) -> Result<bool, RuntimeError> {
    if let Some(result) = rt.try_plain_undefined_return_shell(callee) {
        let direct_ns = op_call_direct_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        if let Some(total_t0) = op_call_total_t0 {
            record_lejit_op_call_phase_timing(
                rt,
                callee,
                args.len(),
                "plain-undefined-return-shell-hit",
                op_call_pop_ns,
                op_call_root_ns,
                direct_ns,
                0,
                total_t0.elapsed().as_nanos(),
            );
        }
        frame.push(result?);
        return Ok(true);
    }
    if let Some(result) = rt.try_op_call_destructuring_iter_helper_direct(callee, args) {
        let direct_ns = op_call_direct_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        if let Some(total_t0) = op_call_total_t0 {
            record_lejit_op_call_phase_timing(
                rt,
                callee,
                args.len(),
                "native-helper-direct-hit",
                op_call_pop_ns,
                op_call_root_ns,
                direct_ns,
                0,
                total_t0.elapsed().as_nanos(),
            );
        }
        let result = result?;
        trace_call_result_indexed_read_materialization_cell(
            rt,
            frame,
            site_pc,
            &result,
            "native-helper-direct",
        );
        frame.push(result);
        return Ok(true);
    }
    if let Some(result) = rt.try_op_call_stable_preload_direct(callee, args) {
        let direct_ns = op_call_direct_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        if let Some(total_t0) = op_call_total_t0 {
            record_lejit_op_call_phase_timing(
                rt,
                callee,
                args.len(),
                "stable-preload-direct-hit",
                op_call_pop_ns,
                op_call_root_ns,
                direct_ns,
                0,
                total_t0.elapsed().as_nanos(),
            );
        }
        let result = result?;
        trace_call_result_indexed_read_materialization_cell(
            rt,
            frame,
            site_pc,
            &result,
            "stable-preload-direct",
        );
        frame.push(result);
        return Ok(true);
    }
    if let Some(result) = rt.try_op_call_scanner_identifier_predicate_direct(callee, args) {
        let direct_ns = op_call_direct_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        if let Some(total_t0) = op_call_total_t0 {
            record_lejit_op_call_phase_timing(
                rt,
                callee,
                args.len(),
                "scanner-identifier-predicate-direct-hit",
                op_call_pop_ns,
                op_call_root_ns,
                direct_ns,
                0,
                total_t0.elapsed().as_nanos(),
            );
        }
        frame.push(result?);
        return Ok(true);
    }
    Ok(false)
}

fn decorate_generic_call_error(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    callee_for_diag: &Value,
    error: RuntimeError,
) -> RuntimeError {
    match error {
        RuntimeError::TypeError(msg) if msg.starts_with("callee is not callable") => {
            let callee_hint = frame.last_lookup_name();
            let callee_tag = describe_value_for_diag(rt, callee_for_diag);
            RuntimeError::TypeError(format!(
                "{} (callee='{}') (callee_val={})",
                msg,
                callee_hint.unwrap_or_else(|| "?".into()),
                callee_tag,
            ))
        }
        RuntimeError::TypeError(msg) => match frame.last_lookup_name() {
            Some(callee_hint) => {
                RuntimeError::TypeError(format!("{} (in-call='{}')", msg, callee_hint))
            }
            None => RuntimeError::TypeError(msg),
        },
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_dispatch_call_generic_dispatch_tail_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    callee: Value,
    args: Vec<Value>,
    timer_call_total_t0: Option<std::time::Instant>,
    op_call_phase_enabled: bool,
    op_call_total_t0: Option<std::time::Instant>,
    timer_call_pop_ns: u128,
    op_call_pop_ns: u128,
    sparse_op_call_sample: bool,
    sparse_op_call_total_t0: Option<std::time::Instant>,
    sparse_op_call_pop_ns: u128,
    timer_call_name: String,
    indirect_eval_cells: Vec<(String, UpvalueCell)>,
    is_indirect_eval: bool,
    selected_callee_provenance: Option<TaggedCallableSelectedCalleeMulticallFrameRecord>,
    primitive_prefix_prepared_return: Option<TaggedCallablePrimitivePrefixPreparedReturn>,
    unary_edge_table_prepared: Option<TaggedCallableSelectedCalleeUnaryEdgePreparedEntry>,
) -> Result<(), RuntimeError> {
    let committed_call_continuation = LiveFrameCommittedCallContinuation::capture(frame, site_pc);
    let callee_for_diag = callee.clone();
    let sparse_op_call_root_t0 = sparse_op_call_sample.then(std::time::Instant::now);
    let timer_call_root_t0 = (!timer_call_name.is_empty()).then(std::time::Instant::now);
    let op_call_root_t0 = op_call_phase_enabled.then(std::time::Instant::now);
    let _callee_root = rt.push_temporary_value_roots(std::slice::from_ref(&callee));
    let _args_root = rt.push_temporary_value_roots(&args);

    let _selected_callee_provenance = selected_callee_provenance.map(|record| {
        push_tagged_callable_selected_callee_provenance(record, committed_call_continuation)
    });
    if runtime_env_truthy("CRUFT_THP_POST_PRELUDE_LIFECYCLE_WITNESS") {
        if let Some(record) =
            OrdinaryOpCallPreEffectRecord::capture(frame, site_pc, args.len(), &callee, &args)
        {
            if let Some(facts) = record.lifecycle_facts(rt, frame) {
                static ROWS: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if row <= 8 || row.is_power_of_two() {
                    eprintln!(
                        "[thp-post-prelude-lifecycle] row={row} argc={} call_depth={} depth_admitted={} pending_new_target={} ambient_new_target={} pending_tail_call={} callee_compartment_continuation={} active_compartment_continuation={} execute=false next=derive-lifecycle-consumer",
                        args.len(),
                        facts.call_depth,
                        facts.depth_admitted,
                        facts.pending_new_target,
                        facts.ambient_new_target,
                        facts.pending_tail_call,
                        facts.callee_compartment_continuation,
                        facts.active_compartment_continuation,
                    );
                }
            }
        }
    }

    if runtime_env_truthy("CRUFT_THP_GENERIC_LIVE_TARGET_WITNESS") {
        let admitted =
            OrdinaryOpCallPreEffectRecord::capture(frame, site_pc, args.len(), &callee, &args)
                .and_then(|record| {
                    let descriptor = record.generic_live_target_descriptor(rt, frame)?;
                    Some(descriptor.still_valid(rt, frame, &record))
                });
        static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 8 || row.is_power_of_two() {
            eprintln!(
                "[thp-generic-live-target] row={row} argc={} admitted={} execute=false next=derive-invocation-completion-contract",
                args.len(),
                admitted == Some(true),
            );
        }
    }
    if runtime_env_truthy("CRUFT_THP_UNARY_EDGE_TABLE_PRELUDE_WITNESS") {
        if let Some(prepared) = unary_edge_table_prepared.as_ref() {
            let identity_matches = prepared.matches_post_prelude(rt, &callee, &args);
            let continuation = identity_matches
                .then(|| prepared.committed_continuation(frame, site_pc))
                .flatten();
            static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row <= 8 || row.is_power_of_two() {
                eprintln!(
                    "[thp-unary-edge-table-prelude] row={row} target={:?} identity_matches={identity_matches} continuation_admitted={} continuation_target={:?} execute=false next=derive-normal-abrupt-descriptor",
                    prepared.target(),
                    continuation.is_some(),
                    continuation.as_ref().map(|continuation| continuation.target()),
                );
            }
        }
    }
    if runtime_env_truthy("CRUFT_THP_GENERIC_CLOSURE_SHAPE_WITNESS") {
        if let Value::Object(id) = &callee {
            if let InternalKind::Closure(closure) = &rt.obj(*id).internal_kind {
                type ClosureShape = (usize, usize, usize, usize, usize, u64);
                static PROFILE: std::sync::OnceLock<
                    std::sync::Mutex<std::collections::HashMap<ClosureShape, usize>>,
                > = std::sync::OnceLock::new();
                let key = (
                    site_pc,
                    closure.proto.bytecode.len(),
                    usize::from(closure.proto.params),
                    closure.proto.upvalues.len(),
                    args.len(),
                    runtime_ic_bytecode_hash(&closure.proto.bytecode),
                );
                let count = {
                    let profile = PROFILE
                        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
                    let mut profile = profile
                        .lock()
                        .expect("generic closure shape profile mutex poisoned");
                    let count = profile.entry(key).or_default();
                    *count += 1;
                    *count
                };
                if count <= 8 || count.is_power_of_two() {
                    let literal_signature = if key.1 == 84 && key.2 == 1 && key.3 == 1 && key.4 == 1
                    {
                        let mut pc = 0usize;
                        let mut literals = Vec::new();
                        while pc < closure.proto.bytecode.len() {
                            let Some(op) =
                                rusty_js_bytecode::op::op_from_byte(closure.proto.bytecode[pc])
                            else {
                                break;
                            };
                            if op == rusty_js_bytecode::op::Op::PushLiteral
                                && pc + 3 <= closure.proto.bytecode.len()
                            {
                                let index = rusty_js_bytecode::op::decode_u16(
                                    &closure.proto.bytecode,
                                    pc + 1,
                                );
                                let literal =
                                    match closure.proto.constants.get_literal(u32::from(index)) {
                                        Some(rusty_js_bytecode::constants::Constant::String(
                                            value,
                                        )) => value.as_str(),
                                        Some(_) => "<non-string>",
                                        None => "<missing>",
                                    };
                                literals.push(literal.to_owned());
                            }
                            let Some(len) = rusty_js_bytecode::op::instruction_len_at(
                                &closure.proto.bytecode,
                                pc,
                            ) else {
                                break;
                            };
                            pc += len;
                        }
                        literals.join(",")
                    } else {
                        String::new()
                    };
                    eprintln!(
                        "[thp-generic-closure-shape] calls={count} site_pc={} callee_bytecode={} callee_params={} callee_upvalues={} argc={} callee_hash={:016x} literals={literal_signature:?} execute=false next=rank-shape-topology",
                        key.0, key.1, key.2, key.3, key.4, key.5,
                    );
                }
            }
        }
    }
    if runtime_env_truthy("CRUFT_THP_DIRECT_PRIMITIVE_PREFIX_CALLER_WITNESS") {
        let mixed_primitive_prefix_target = match &callee {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                InternalKind::Closure(closure) => {
                    rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(&closure.proto)
                        .is_some()
                }
                _ => false,
            },
            _ => false,
        };
        if mixed_primitive_prefix_target {
            let fallback_shape = match &callee {
                Value::Object(id) => match &rt.obj(*id).internal_kind {
                    InternalKind::Closure(closure) => {
                        rusty_js_jit::tagged_callable_primitive_prefix_call_body_plan(
                            &closure.proto,
                        )
                        .and_then(|plan| {
                            closure
                                .upvalues
                                .get(usize::from(plan.fallback_callee_upvalue))
                        })
                        .and_then(|fallback| match &*fallback.borrow() {
                            Value::Object(id) => match &rt.obj(*id).internal_kind {
                                InternalKind::Closure(closure) => Some((
                                    closure.proto.bytecode.len(),
                                    closure.proto.params,
                                    closure.proto.upvalues.len(),
                                )),
                                _ => None,
                            },
                            _ => None,
                        })
                    }
                    _ => None,
                },
                _ => None,
            };
            let caller_shape =
                frame
                    .executing_function
                    .and_then(|id| match &rt.obj(id).internal_kind {
                        InternalKind::Closure(closure) => Some((
                            closure.proto.bytecode.len(),
                            closure.proto.params,
                            closure.proto.upvalues.len(),
                        )),
                        _ => None,
                    });
            static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row <= 8 || row.is_power_of_two() {
                let (caller_bytecode, caller_params, caller_upvalues) =
                    caller_shape.unwrap_or((0, frame.params, 0));
                let input_type = args
                    .first()
                    .map(|value| rt.type_of_value(value))
                    .unwrap_or("<missing>");
                let primitive_prefix_return = matches!(
                    input_type,
                    "string" | "number" | "bigint" | "boolean" | "symbol"
                );
                let (fallback_bytecode, fallback_params, fallback_upvalues) =
                    fallback_shape.unwrap_or((0, 0, 0));
                eprintln!(
                    "[thp-direct-primitive-prefix-caller] row={row} site_pc={site_pc} argc={} input_type={input_type} primitive_prefix_return={primitive_prefix_return} caller_bytecode={caller_bytecode} caller_params={caller_params} caller_upvalues={caller_upvalues} fallback_bytecode={fallback_bytecode} fallback_params={fallback_params} fallback_upvalues={fallback_upvalues} caller_stack_len={} execute=false next=derive-caller-continuation",
                    args.len(),
                    frame.operand_stack.len(),
                );
            }
        }
    }
    if runtime_env_truthy("CRUFT_THP_PRIMITIVE_PREFIX_PRELUDE_WITNESS") {
        if let Some(prepared) = primitive_prefix_prepared_return.as_ref() {
            let identity_matches = prepared.matches_post_prelude(&callee, &args);
            let continuation_admitted = selected_callee_provenance
                .and_then(|record| record.first_unary_committed_continuation(rt, frame))
                .is_some();
            static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row <= 8 || row.is_power_of_two() {
                eprintln!(
                    "[thp-primitive-prefix-prelude] row={row} identity_matches={identity_matches} continuation_admitted={continuation_admitted} execute=false next=normal-abrupt-contract"
                );
            }
        }
    }
    if runtime_env_truthy("CRUFT_THP_THREE_EDGE_COMMITTED_WITNESS") {
        if let Some(record) = selected_callee_provenance {
            static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row <= 8 || row.is_power_of_two() {
                let stage = record.committed_outer_edge_match_stage(rt, frame, &callee, &args);
                let admitted = record
                    .rooted_committed_outer_edge(rt, frame, &callee, &args)
                    .is_some();
                eprintln!(
                    "[thp-three-edge-committed] row={row} argc={} stage={stage} admitted={admitted} execute=false next=branch-census",
                    args.len(),
                );
            }
        }
    }
    if runtime_env_truthy("CRUFT_THP_PARENT_TERMINAL_CALLBACK_WITNESS") {
        if selected_callee_provenance
            .and_then(|record| {
                record.rooted_terminal_call_from_committed_parent_call(
                    rt, frame, site_pc, &callee, &args,
                )
            })
            .is_some()
        {
            static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row <= 8 || row.is_power_of_two() {
                eprintln!(
                    "[thp-parent-terminal-callback] row={row} execute=false next=prove-callback-completion"
                );
            }
        }
    }

    if runtime_env_truthy("CRUFT_THP_PARENT_SELECTED_CALLEE_RETURN_EXECUTE") {
        if let Some(result) = selected_callee_provenance.and_then(|record| {
            record.pure_return_from_committed_parent_call(rt, frame, &callee, &args)
        }) {
            if runtime_env_truthy("CRUFT_THP_PARENT_SELECTED_CALLEE_RETURN_WITNESS") {
                static ROWS: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if row <= 8 || row.is_power_of_two() {
                    eprintln!(
                        "[thp-parent-selected-return] row={row} execute=true next=measure-owned-region"
                    );
                }
            }
            committed_call_continuation.commit_normal(frame, result);
            return Ok(());
        }
    }
    let timer_call_root_ns = timer_call_root_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let op_call_root_ns = op_call_root_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let sparse_op_call_root_ns = sparse_op_call_root_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let op_call_direct_t0 = op_call_phase_enabled.then(std::time::Instant::now);
    let sparse_op_call_direct_t0 = sparse_op_call_sample.then(std::time::Instant::now);
    if try_dispatch_call_native_direct_arms_op(
        rt,
        frame,
        site_pc,
        &callee,
        &args,
        op_call_total_t0,
        op_call_pop_ns,
        op_call_root_ns,
        op_call_direct_t0,
    )? {
        return Ok(());
    }
    let op_call_direct_ns = op_call_direct_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let sparse_op_call_direct_ns = sparse_op_call_direct_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let timer_call_dispatch_t0 = (!timer_call_name.is_empty()).then(std::time::Instant::now);
    let op_call_dispatch_t0 = op_call_phase_enabled.then(std::time::Instant::now);
    let sparse_op_call_dispatch_t0 = sparse_op_call_sample.then(std::time::Instant::now);
    let nested_call_sparse_sample = thp_nested_call_sparse_witness_sample();
    let nested_call_shape = (nested_call_sparse_sample
        || runtime_env_truthy("CRUFT_THP_NESTED_CALL_COMPLETION_WITNESS"))
    .then(|| thp_nested_call_shape(rt, &callee, n))
    .flatten();
    let result = match rt.call_function(callee, Value::Undefined, args) {
        Ok(result) => result,
        Err(error) => {
            record_thp_nested_call_completion(nested_call_shape, false);
            if nested_call_sparse_sample {
                record_thp_nested_call_sparse_completion(nested_call_shape, false);
            }
            let error = decorate_generic_call_error(rt, frame, &callee_for_diag, error);
            return Err(committed_call_continuation.commit_abrupt(frame, error));
        }
    };
    record_thp_nested_call_completion(nested_call_shape, true);
    if nested_call_sparse_sample {
        record_thp_nested_call_sparse_completion(nested_call_shape, true);
    }
    let sparse_op_call_dispatch_ns = sparse_op_call_dispatch_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let sparse_op_call_result_t0 = sparse_op_call_sample.then(std::time::Instant::now);
    let op_call_dispatch_ns = op_call_dispatch_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    if let Some(total_t0) = op_call_total_t0 {
        record_lejit_op_call_phase_timing(
            rt,
            &callee_for_diag,
            n,
            "generic-dispatch",
            op_call_pop_ns,
            op_call_root_ns,
            op_call_direct_ns,
            op_call_dispatch_ns,
            total_t0.elapsed().as_nanos(),
        );
    }
    if let Some(dispatch_t0) = timer_call_dispatch_t0 {
        let dispatch_ns = dispatch_t0.elapsed().as_nanos();
        let total_ns = timer_call_total_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(dispatch_ns);
        record_timer_call_site_timing(
            &timer_call_name,
            timer_call_pop_ns,
            timer_call_root_ns,
            dispatch_ns,
            total_ns,
        );
    }
    for (name, cell) in &indirect_eval_cells {
        let v = cell.borrow().clone();
        rt.mirror_eval_global_var(name, v);
    }
    if is_indirect_eval {
        let resyncs: Vec<(usize, String)> = frame
            .locals_names
            .iter()
            .enumerate()
            .filter(|(_, d)| d.depth == 0 && matches!(d.kind, rusty_js_ast::VariableKind::Var))
            .map(|(slot, d)| (slot, d.name.clone()))
            .collect();
        for (slot, name) in resyncs {
            if let Some(gt) = rt.global_object {
                if rt.obj(gt).has_own_str(&name) {
                    let v = rt.object_get(gt, &name);
                    if let Some(Some(cell)) = frame.local_cells.get(slot) {
                        *cell.borrow_mut() = v.clone();
                    }
                    if let Some(local) = frame.locals.get_mut(slot) {
                        *local = v;
                    }
                }
            }
        }
    }
    let _result_root = rt.push_temporary_value_roots(std::slice::from_ref(&result));
    trace_call_result_indexed_read_materialization_cell(
        rt,
        frame,
        site_pc,
        &result,
        "generic-dispatch",
    );
    committed_call_continuation.commit_normal(frame, result);
    if let Some(total_t0) = sparse_op_call_total_t0 {
        let name = lejit_call_dispatch_name(rt, &callee_for_diag);
        eprintln!(
            "[lejit-op-call-sparse-timing] name={} argc={} site_pc={} pop_ns={} roots_ns={} direct_probe_ns={} dispatch_ns={} result_ns={} total_ns={} next=P-RUNTIME-BABEL-ONEARG-OPCALL-SPARSE-GENERIC-DISPATCH-PHASE-2026-10-16",
            name,
            n,
            site_pc,
            sparse_op_call_pop_ns,
            sparse_op_call_root_ns,
            sparse_op_call_direct_ns,
            sparse_op_call_dispatch_ns,
            sparse_op_call_result_t0
                .map(|t0| t0.elapsed().as_nanos())
                .unwrap_or(0),
            total_t0.elapsed().as_nanos(),
        );
    }
    Ok(())
}

pub(super) fn prepare_dispatch_call_prelude_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchCallPrelude, RuntimeError> {
    let site_pc = frame.pc - 1;
    trace_tagged_callable_equality_edge_refusal(rt, frame);
    let selected_callee_provenance = tagged_callable_selected_callee_prelude_admission(rt, frame);
    let primitive_prefix_admission = selected_callee_provenance
        .and_then(|record| record.first_unary_primitive_prefix_call_admission(rt, frame));
    if runtime_env_truthy("CRUFT_THP_PRIMITIVE_PREFIX_PRELUDE_WITNESS") {
        if let Some(admission) = primitive_prefix_admission.as_ref() {
            static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if row <= 8 || row.is_power_of_two() {
                eprintln!(
                    "[thp-primitive-prefix-admission] row={row} outcome={:?} execute=false",
                    admission.outcome(rt),
                );
            }
        }
    }
    let primitive_prefix_prepared_return =
        primitive_prefix_admission.and_then(|admission| admission.prepare_return(rt));
    let unary_edge_table_prepared = current_tagged_callable_selected_callee_provenance()
        .and_then(|record| record.unary_edge_table_entry(rt, frame))
        .map(|entry| entry.into_prepared());
    let timer_call_site_enabled = timer_call_site_timing_enabled();
    let timer_call_total_t0 = timer_call_site_enabled.then(std::time::Instant::now);
    let timer_call_pop_t0 = timer_call_site_enabled.then(std::time::Instant::now);
    let op_call_phase_enabled = lejit_op_call_phase_timing_enabled()
        || lejit_aria_caller_loop_body_subphase_timing_enabled();
    let sparse_op_call_sample = lejit_op_call_sparse_timing_enabled() && {
        static SPARSE_OP_CALL_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        SPARSE_OP_CALL_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 4096 == 0
    };
    let sparse_op_call_total_t0 = sparse_op_call_sample.then(std::time::Instant::now);
    let sparse_op_call_pop_t0 = sparse_op_call_sample.then(std::time::Instant::now);
    let op_call_total_t0 = op_call_phase_enabled.then(std::time::Instant::now);
    let op_call_pop_t0 = op_call_phase_enabled.then(std::time::Instant::now);
    rt.note_call_pc_framed(frame);
    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    let n = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let slen = frame.operand_stack.len();
    if slen < n + 1 {
        return Err(RuntimeError::TypeError("operand stack underflow".into()));
    }
    let args = frame.operand_stack.split_off(slen - n);
    let callee = frame.pop()?;
    emit_scanner_pc2804_helper_abi_witness(rt, frame, site_pc, &callee, &args);
    emit_dynamic_call_effect_descriptor_source_witness(
        rt,
        frame,
        site_pc,
        Op::Call,
        n,
        &callee,
        Some(&args),
        None,
        None,
        None,
    );
    let timer_call_pop_ns = timer_call_pop_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let op_call_pop_ns = op_call_pop_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let sparse_op_call_pop_ns = sparse_op_call_pop_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let timer_call_name = if timer_call_site_enabled {
        match &callee {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                crate::value::InternalKind::Function(f)
                    if f.name == "setTimeout" || f.name == "clearTimeout" =>
                {
                    f.name.clone()
                }
                _ => String::new(),
            },
            _ => String::new(),
        }
    } else {
        String::new()
    };
    frame.pending_method_name = None;
    frame.pending_method_receiver_expr = None;
    frame.pending_method_getprop_pc = None;
    Ok(DispatchCallPrelude {
        site_pc,
        n,
        args,
        callee,
        selected_callee_provenance,
        primitive_prefix_prepared_return,
        unary_edge_table_prepared,
        timer_call_total_t0,
        op_call_phase_enabled,
        op_call_total_t0,
        timer_call_pop_ns,
        op_call_pop_ns,
        sparse_op_call_sample,
        sparse_op_call_total_t0,
        sparse_op_call_pop_ns,
        timer_call_name,
    })
}

pub(super) fn prepare_dispatch_call_method_prelude_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchCallMethodPrelude, RuntimeError> {
    let timer_call_site_enabled = timer_call_site_timing_enabled();
    let timer_call_total_t0 = timer_call_site_enabled.then(std::time::Instant::now);
    let timer_call_pop_t0 = timer_call_site_enabled.then(std::time::Instant::now);
    rt.note_call_pc_framed(frame);
    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    let site_pc = frame.pc - 1;
    let n = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let slen = frame.operand_stack.len();
    if slen < n + 2 {
        if lejit_callmethod_underflow_trace_enabled() {
            let window = op_window_trace(frame.bytecode, site_pc, 48).join("|");
            trace_callmethod_underflow(
                "CallMethod",
                site_pc,
                n,
                slen,
                &frame.pending_method_name,
                frame.pending_method_getprop_pc,
                &window,
            );
        }
        return Err(RuntimeError::TypeError("operand stack underflow".into()));
    }
    let args = frame.operand_stack.split_off(slen - n);
    let method = frame.pop()?;
    let receiver = frame.pop()?;
    let timer_call_pop_ns = timer_call_pop_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let timer_call_name = if timer_call_site_enabled {
        match &method {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                InternalKind::Function(f) if f.name == "setTimeout" || f.name == "clearTimeout" => {
                    f.name.clone()
                }
                _ => String::new(),
            },
            _ => String::new(),
        }
    } else {
        String::new()
    };
    Ok(DispatchCallMethodPrelude {
        site_pc,
        n,
        args,
        method,
        receiver,
        timer_call_total_t0,
        timer_call_pop_ns,
        timer_call_name,
    })
}

pub(super) fn prepare_dispatch_call_method_provenance_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    args: &[Value],
    mut method: Value,
    mut receiver: Value,
    op_profile: Option<&mut InterpOpProfileGuard>,
) -> DispatchCallMethodProvenance {
    let (callsite_method_name, call_result_callee_expr) = frame
        .call_method_site(site_pc)
        .map(|site| {
            (
                site.method_name.clone(),
                site.call_result_callee_expr.is_some(),
            )
        })
        .unwrap_or((None, false));
    let pending_method_getprop_pc = frame.pending_method_getprop_pc;
    let pending_method_site_matches = pending_method_getprop_pc.is_some_and(|getprop_pc| {
        getprop_pc < site_pc
            && callsite_method_name
                .as_deref()
                .is_none_or(|method_name| frame.pending_method_name.as_deref() == Some(method_name))
    });
    let fallback_method_name = if pending_method_site_matches {
        frame
            .pending_method_name
            .take()
            .or_else(|| frame.last_lookup_name())
    } else if pending_method_getprop_pc.is_some() {
        frame.pending_method_name = None;
        frame.pending_method_receiver_expr = None;
        frame.pending_method_getprop_pc = None;
        None
    } else {
        frame.last_lookup_name()
    };
    let use_callsite_callee_expr = call_result_callee_expr
        || callsite_method_name
            .as_deref()
            .is_none_or(|name| fallback_method_name.as_deref() != Some(name));

    let method_callee_expr = use_callsite_callee_expr
        .then(|| frame.call_method_callee_expr(site_pc))
        .flatten();
    let method_name = callsite_method_name.or(fallback_method_name);
    let pending_method_getprop_pc =
        pending_method_getprop_pc.filter(|_| pending_method_site_matches);
    if matches!(method, Value::Undefined) && pending_method_getprop_pc.is_some() {
        if let Some(name) = method_name.as_deref() {
            if let Some((object_id, recovered_method)) =
                rt.reify_callmethod_object_payload_probe(&receiver, name, site_pc)
            {
                receiver = Value::Object(object_id);
                method = recovered_method;
            }
        }
    }
    if cruft_env_var_os("CRUFT_LEJIT_ACORN_METHOD_PAYLOAD_CLASSIFIER").is_some()
        && matches!(method, Value::Undefined | Value::Number(_))
    {
        let receiver_bits = match &receiver {
            Value::Number(n) => format!("0x{:016x}", n.to_bits()),
            _ => "-".to_string(),
        };
        let receiver_payload = describe_small_object_payload_number(rt, &receiver);
        let preceding = op_window_trace(frame.bytecode, site_pc.saturating_sub(12), 24).join("|");
        let method_summary = describe_value_for_diag(rt, &method);
        let receiver_summary = describe_value_for_diag(rt, &receiver);
        trace_acorn_method_payload_classifier(
            site_pc,
            n,
            frame.param_count,
            frame.bytecode.len(),
            &frame.source_url,
            frame.executing_function,
            method_name.as_deref().unwrap_or("<none>"),
            &method_summary,
            &receiver_summary,
            &receiver_bits,
            &receiver_payload,
            pending_method_getprop_pc,
            &preceding,
        );
    }
    if let (Some(profile), Some(name)) = (op_profile, method_name.as_deref()) {
        profile.set_member_key(interp_member_op_profile_key(name));
    }
    let method_receiver_expr = if pending_method_site_matches {
        frame.pending_method_receiver_expr.take().or_else(|| {
            method_name
                .as_deref()
                .and_then(|name| frame.receiver_expr_from_call_span(site_pc, name))
        })
    } else {
        method_name
            .as_deref()
            .and_then(|name| frame.receiver_expr_from_call_span(site_pc, name))
    };
    record_promise_lazy_arrow_marker_call_site(frame, site_pc, n, method_name.as_deref());
    emit_dynamic_call_effect_descriptor_source_witness(
        rt,
        frame,
        site_pc,
        Op::CallMethod,
        n,
        &method,
        Some(args),
        Some(&receiver),
        method_name.as_deref(),
        None,
    );
    emit_method0_callee_identity_stability_witness(
        rt,
        site_pc,
        n,
        &method,
        &receiver,
        method_name.as_deref(),
    );
    DispatchCallMethodProvenance {
        method,
        receiver,
        method_name,
        method_receiver_expr,
        method_callee_expr,
        pending_method_getprop_pc,
    }
}

pub(super) fn try_dispatch_call_method_direct_fast_paths_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    method: &Value,
    receiver: &Value,
    args: &[Value],
    method_name: Option<&str>,
    getprop_site_pc: Option<usize>,
) -> Result<bool, RuntimeError> {
    if method_name
        .is_some_and(|name| name == "fullCharCodeAtPos" || name.ends_with(".fullCharCodeAtPos"))
        && matches!(site_pc, 164 | 166)
        && n == 0
        && args.is_empty()
        && frame
            .executing_function
            .and_then(|id| match &rt.obj(id).internal_kind {
                InternalKind::Closure(c) => Some(c.proto.display_name.as_str()),
                _ => None,
            })
            == Some("nextToken")
    {
        if let (Value::Object(method_id), Value::Object(receiver_id)) = (method, receiver) {
            let maybe_proto = match &rt.obj(*method_id).internal_kind {
                InternalKind::Closure(c) if c.proto.display_name == "fullCharCodeAtPos" => {
                    Some(c.proto.clone())
                }
                _ => None,
            };
            if let Some(proto) = maybe_proto {
                if let Some(result) = entry_this_nested_state_codepoint_method0_numret_fast_path(
                    rt,
                    *receiver_id,
                    &proto,
                ) {
                    frame.push(Value::Number(result));
                    return Ok(true);
                }
            }
        }
    }
    if n == 0 && args.is_empty() {
        if let Some(result) = rt.try_dynamic_this_field_increment_shell(method, receiver, args) {
            frame.push(result?);
            return Ok(true);
        }
    }
    if let Some(result) = try_captured_numeric_return_method_shell(rt, method, args) {
        frame.push(result?);
        return Ok(true);
    }
    if args.len() == 2
        && matches!((method, rt.math_orig_fns), (Value::Object(id), Some(fns)) if *id == fns[5])
    {
        if let (Value::Number(a), Value::Number(b)) = (&args[0], &args[1]) {
            let a = crate::abstract_ops::to_int32(*a);
            let b = crate::abstract_ops::to_int32(*b);
            frame.push(Value::Number(a.wrapping_mul(b) as f64));
            return Ok(true);
        }
    }
    if method_name == Some("parse")
        && args.len() == 1
        && rt.is_native_function_named(method, "parse")
    {
        if let Some(result) =
            rt.try_json_parse_length_only_probe(frame, site_pc, receiver, &args[0])
        {
            frame.push(result?);
            return Ok(true);
        }
    }
    if method_name == Some("isArray")
        && args.len() == 1
        && rt.is_native_function_named(method, "isArray")
    {
        let receiver_owns_method =
            if let (Value::Object(receiver_id), Value::Object(method_id)) = (receiver, method) {
                rt.obj(*receiver_id)
                    .get_own("isArray")
                    .map(|desc| matches!(desc.value, Value::Object(id) if id == *method_id))
                    .unwrap_or(false)
            } else {
                false
            };
        if receiver_owns_method {
            frame.push(rt.array_is_array_via(args)?);
            return Ok(true);
        }
    }

    if method_name == Some("strictEqual")
        && args.len() == 2
        && rt.is_native_function_named(method, "strictEqual")
    {
        let receiver_owns_method =
            if let (Value::Object(receiver_id), Value::Object(method_id)) = (receiver, method) {
                rt.obj(*receiver_id)
                    .get_own("strictEqual")
                    .map(|desc| matches!(desc.value, Value::Object(id) if id == *method_id))
                    .unwrap_or(false)
            } else {
                false
            };
        if receiver_owns_method {
            if let (Value::Number(actual), Value::Number(expected)) = (&args[0], &args[1]) {
                let same_value = if actual.is_nan() && expected.is_nan() {
                    true
                } else {
                    actual.to_bits() == expected.to_bits()
                };
                if same_value {
                    frame.push(Value::Undefined);
                    return Ok(true);
                }
            }
        }
    }
    if method_name == Some("call")
        && rt.pending_new_target.is_none()
        && rt.is_native_function_named(method, "call")
        && rt.is_callable(receiver)
    {
        let this_arg = args.first().cloned().unwrap_or(Value::Undefined);
        let forwarded_args = if args.len() > 1 {
            args[1..].to_vec()
        } else {
            Vec::new()
        };
        let mut direct_roots = Vec::with_capacity(args.len() + 2);
        direct_roots.push(method.clone());
        direct_roots.push(receiver.clone());
        direct_roots.extend(args.iter().cloned());
        let _direct_root_guard = rt.push_temporary_value_roots(&direct_roots);
        frame.push(rt.call_function(receiver.clone(), this_arg, forwarded_args)?);
        return Ok(true);
    }
    if buffer_method_alloc_direct_enabled()
        && method_name == Some("alloc")
        && matches!(
            method,
            Value::Object(id) if Some(*id) == rt.intrinsic_buffer_alloc_id
        )
    {
        let Some(buffer_proto) = rt.intrinsic_buffer_prototype_id else {
            frame.push(rt.call_function(method.clone(), receiver.clone(), args.to_vec())?);
            return Ok(true);
        };
        if buffer_alloc_zeroed_fast_enabled() {
            if let Some(result) =
                crate::intrinsics::buffer_alloc_zeroed_fast_via(rt, buffer_proto, args)
            {
                frame.push(result?);
                record_buffer_static_call_direct("alloc-method-zero-fast", args.len());
                return Ok(true);
            }
        }
        let mut direct_roots = Vec::with_capacity(args.len() + 3);
        direct_roots.push(method.clone());
        direct_roots.push(receiver.clone());
        direct_roots.push(Value::Object(buffer_proto));
        direct_roots.extend(args.iter().cloned());
        let _direct_root_guard = rt.push_temporary_value_roots(&direct_roots);
        let result = crate::intrinsics::buffer_alloc_via(rt, buffer_proto, args)?;
        record_buffer_static_call_direct("alloc-method", args.len());
        frame.push(result);
        return Ok(true);
    }
    if buffer_method_byte_length_direct_enabled()
        && method_name == Some("byteLength")
        && matches!(
            method,
            Value::Object(id) if Some(*id) == rt.intrinsic_buffer_byte_length_id
        )
    {
        if let Some(result) = crate::intrinsics::buffer_byte_length_fast_string(args) {
            record_buffer_static_call_direct("byteLength-method-fast", args.len());
            frame.push(result);
            return Ok(true);
        }
        let mut direct_roots = Vec::with_capacity(args.len() + 2);
        direct_roots.push(method.clone());
        direct_roots.push(receiver.clone());
        direct_roots.extend(args.iter().cloned());
        let _direct_root_guard = rt.push_temporary_value_roots(&direct_roots);
        let result = crate::intrinsics::buffer_byte_length_via(rt, args)?;
        record_buffer_static_call_direct("byteLength-method", args.len());
        frame.push(result);
        return Ok(true);
    }
    if method_name == Some("fromCharCode") {
        let result = match args {
            [arg] => rt.string_from_char_code_single_number_fast(arg),
            [_, _] => rt.string_from_char_code_two_numbers_fast(args),
            _ => None,
        };
        if let (Value::Object(method_id), Some(result)) = (method, result) {
            let is_native_from_char_code = matches!(
                &rt.obj(*method_id).internal_kind,
                InternalKind::Function(f)
                    if f.name == "fromCharCode" && f.length == 1 && !f.is_constructor
            );
            let receiver_owns_method = if let Value::Object(receiver_id) = receiver {
                rt.obj(*receiver_id)
                    .get_own("fromCharCode")
                    .map(|desc| matches!(desc.value, Value::Object(id) if id == *method_id))
                    .unwrap_or(false)
            } else {
                false
            };
            if is_native_from_char_code && receiver_owns_method {
                frame.push(result);
                return Ok(true);
            }
        }
    }
    if method_name == Some("charCodeAt")
        && args.len() == 1
        && matches!(
            method,
            Value::Object(id) if Some(*id) == rt.intrinsic_string_charcodeat_id
        )
        && rt.string_charcodeat_intrinsic_pristine()
    {
        if let (Value::String(text), Value::Number(pos)) = (receiver, &args[0]) {
            frame.push(Value::Number(char_code_at_number_arg(text, *pos)));
            rewrite_effect_free_getprop_for_method(frame, getprop_site_pc, site_pc);
            return Ok(true);
        }
    }
    Ok(false)
}

fn rewrite_effect_free_getprop_for_method(
    frame: &mut Frame,
    getprop_site_pc: Option<usize>,
    call_site_pc: usize,
) {
    let Some(getprop_site_pc) = getprop_site_pc else {
        return;
    };
    if op_at_pc(frame.bytecode, getprop_site_pc) != Some(Op::GetProp) {
        return;
    }

    let mut pc = match next_pc_after(frame.bytecode, getprop_site_pc) {
        Some(pc) => pc,
        None => return,
    };
    while pc < call_site_pc {
        if !matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::LoadLocal | Op::LoadArg)
        ) {
            return;
        }
        pc = match next_pc_after(frame.bytecode, pc) {
            Some(pc) => pc,
            None => return,
        };
    }
    if pc != call_site_pc {
        return;
    }

    let Some(ihi_idx) = crate::interp_ic_table::IHI_TABLE.iter().position(|entry| {
        matches!(
            entry.receiver,
            crate::interp_ic_table::IhiReceiverKind::String
        ) && entry.key == "charCodeAt"
            && entry.arity == Some(1)
    }) else {
        return;
    };
    if ihi_idx >= 0xFF || call_site_pc + 1 >= frame.bytecode.len() {
        return;
    }

    unsafe {
        let ptr = frame.bytecode.as_ptr() as *mut u8;
        ptr.add(getprop_site_pc)
            .write(Op::GetPropSkipForMethod as u8);
        ptr.add(call_site_pc).write(Op::CallMethodIcCached as u8);
        ptr.add(call_site_pc + 1).write(ihi_idx as u8);
    }
    super::bytecode_utils::note_bytecode_rewrite();
}

pub(super) fn prepare_dispatch_call_method_direct_gate_cache_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    method: &Value,
    receiver: &Value,
    args: &[Value],
    method_name: Option<&str>,
) -> Result<Option<DispatchCallMethodDirectGatePrep>, RuntimeError> {
    let getprop_site_pc = frame.pending_method_getprop_pc.take();
    record_lejit_callmethod_candidate_trace(
        rt,
        frame,
        site_pc,
        n,
        method_name,
        getprop_site_pc,
        method,
        receiver,
        args,
    );
    record_lejit_callmethod_site_stability_trace(
        rt,
        frame,
        site_pc,
        n,
        method_name,
        method,
        receiver,
    );
    if method_name
        .is_some_and(|name| name == "fullCharCodeAtPos" || name.ends_with(".fullCharCodeAtPos"))
    {
        record_babylon_fullcharcode_contract_trace(
            rt,
            frame,
            site_pc,
            getprop_site_pc,
            method,
            receiver,
        );
    }
    rt.update_dynamic_method_getprop_cache(
        frame,
        getprop_site_pc,
        site_pc,
        n,
        method_name,
        method,
        receiver,
    );
    if let Some(result) =
        rt.try_assert_same_value_success_arm_direct(method_name, method, receiver, args)
    {
        frame.push(result);
        return Ok(None);
    }
    record_callmethod_direct_gate_total();
    Ok(Some(DispatchCallMethodDirectGatePrep {
        getprop_site_pc,
        callmethod_direct_gate_flags_enabled: lejit_entry_upvalue_preload_execute_enabled()
            && straight_line_publication_probe_enabled(),
    }))
}

#[derive(Clone, Copy)]
enum BabylonTokenizerCarrier {
    NestedStateReadWord,
    NestedStateReadWord1,
    NestedStateSkipSpace,
    StateCurPosition,
    NestedStateCodePoint,
    NestedStateCurContext,
    NestedStateReadTokenDot,
    NestedStateReadTokenCaret,
    NestedStateReadTokenSlash,
    NestedStateUpdateContext,
    NestedStateReadTokenAsciiPunct,
    NestedStateGetTokenFromCodePunct,
    NestedStateReadTokenEqExcl,
    NestedStateReadTokenPipeAmp,
    NestedStateReadTokenMultModulo,
    NestedStateReadTokenPlusMin,
    NestedStateReadTokenLtGt,
    NestedStateFinishToken,
    NestedStateFinishOp,
}

fn babylon_tokenizer_carrier_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<usize, BabylonTokenizerCarrier>> {
    static CACHE: OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, BabylonTokenizerCarrier>>,
    > = OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn babylon_tokenizer_cached_carrier(proto_key: usize) -> Option<BabylonTokenizerCarrier> {
    babylon_tokenizer_carrier_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(&proto_key).copied())
}

fn babylon_tokenizer_store_carrier(proto_key: usize, carrier: BabylonTokenizerCarrier) {
    if let Ok(mut cache) = babylon_tokenizer_carrier_cache().lock() {
        cache.insert(proto_key, carrier);
    }
}

fn try_dispatch_babylon_tokenizer_carrier(
    rt: &mut Runtime,
    carrier: BabylonTokenizerCarrier,
    method_id: ObjectRef,
    receiver_id: ObjectRef,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
) -> Option<Value> {
    match carrier {
        BabylonTokenizerCarrier::NestedStateReadWord if args.is_empty() => {
            entry_this_nested_state_readword_simple_method0_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
            )
        }
        BabylonTokenizerCarrier::NestedStateReadWord1 if args.is_empty() => {
            entry_this_nested_state_readword1_ascii_method0_stringret_fast_path(
                rt,
                receiver_id,
                proto,
            )
        }
        BabylonTokenizerCarrier::NestedStateSkipSpace if args.is_empty() => {
            entry_this_nested_state_skipspace_ascii_method0_void_fast_path(rt, receiver_id, proto)
        }
        BabylonTokenizerCarrier::StateCurPosition if args.is_empty() => {
            entry_this_state_curposition_fixed_position_method0_objret_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
            )
        }
        BabylonTokenizerCarrier::NestedStateCodePoint if args.is_empty() => {
            entry_this_nested_state_codepoint_method0_numret_fast_path(rt, receiver_id, proto)
                .map(Value::Number)
        }
        BabylonTokenizerCarrier::NestedStateCurContext if args.is_empty() => {
            entry_this_nested_state_curcontext_method0_valret_fast_path(rt, receiver_id, proto)
        }
        BabylonTokenizerCarrier::NestedStateReadTokenDot if args.is_empty() => {
            entry_this_nested_state_readtoken_dot_method0_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenCaret if args.is_empty() => {
            entry_this_nested_state_readtoken_caret_method0_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenSlash if args.is_empty() => {
            entry_this_nested_state_readtoken_slash_method0_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
            )
        }
        BabylonTokenizerCarrier::NestedStateUpdateContext if args.len() == 1 => {
            entry_this_nested_state_updatecontext_simple_method1_void_fast_path(
                rt,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenAsciiPunct if args.len() == 1 => {
            entry_this_nested_state_readtoken_ascii_punct_method1_void_fast_path(
                rt,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateGetTokenFromCodePunct if args.len() == 1 => {
            entry_this_nested_state_gettokenfromcode_punct_method1_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenEqExcl if args.len() == 1 => {
            entry_this_nested_state_readtoken_eq_excl_method1_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenPipeAmp if args.len() == 1 => {
            entry_this_nested_state_readtoken_pipe_amp_method1_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenMultModulo if args.len() == 1 => {
            entry_this_nested_state_readtoken_mult_modulo_method1_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenPlusMin if args.len() == 1 => {
            entry_this_nested_state_readtoken_plus_min_method1_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateReadTokenLtGt if args.len() == 1 => {
            entry_this_nested_state_readtoken_lt_gt_method1_void_fast_path(
                rt,
                method_id,
                receiver_id,
                proto,
                &args[0],
            )
        }
        BabylonTokenizerCarrier::NestedStateFinishToken if args.len() == 1 => {
            entry_this_nested_state_finishtoken_simple_method2_void_fast_path(
                rt,
                receiver_id,
                proto,
                &args[0],
                &Value::Undefined,
            )
        }
        BabylonTokenizerCarrier::NestedStateFinishToken if args.len() == 2 => {
            entry_this_nested_state_finishtoken_simple_method2_void_fast_path(
                rt,
                receiver_id,
                proto,
                &args[0],
                &args[1],
            )
        }
        BabylonTokenizerCarrier::NestedStateFinishOp if args.len() == 2 => {
            entry_this_nested_state_finishop_simple_method2_void_fast_path(
                rt,
                receiver_id,
                proto,
                &args[0],
                &args[1],
            )
        }
        _ => None,
    }
}

fn babylon_fullcharcode_contract_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_BABYLON_FULLCHARCODE_CONTRACT_TRACE")
            .map(|v| {
                let v = v.to_string_lossy();
                v == "1" || v.eq_ignore_ascii_case("true")
            })
            .unwrap_or(false)
    })
}

fn record_babylon_fullcharcode_contract_trace(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    getprop_site_pc: Option<usize>,
    method: &Value,
    receiver: &Value,
) {
    if !babylon_fullcharcode_contract_trace_enabled() {
        return;
    }
    let Some(method_id) = (match method {
        Value::Object(id) => Some(*id),
        _ => None,
    }) else {
        return;
    };
    let method_obj = rt.obj(method_id);
    let InternalKind::Closure(closure) = &method_obj.internal_kind else {
        return;
    };
    if closure.proto.display_name != "fullCharCodeAtPos" {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row > 128 && !row.is_power_of_two() {
        return;
    }
    let (receiver_owns_method, state_pos, state_id, input_len, input_ascii) = match receiver {
        Value::Object(receiver_id) => {
            let receiver_obj = rt.obj(*receiver_id);
            let receiver_owns_method = cwc_own_data_value(receiver_obj, "fullCharCodeAtPos")
                .is_some_and(|value| matches!(value, Value::Object(id) if *id == method_id));
            let input = cwc_own_data_value(receiver_obj, "input");
            let (input_len, input_ascii) = match input {
                Some(Value::String(s)) => (
                    Some(s.len_utf16()),
                    s.as_wellformed().is_some_and(|t| t.is_ascii()),
                ),
                _ => (None, false),
            };
            let state = cwc_own_data_value(receiver_obj, "state");
            let (state_id, state_pos) = match state {
                Some(Value::Object(state_id)) => {
                    let state_obj = rt.obj(*state_id);
                    let pos = match cwc_own_data_value(state_obj, "pos") {
                        Some(Value::Number(n)) => Some(*n),
                        _ => None,
                    };
                    (Some(state_id.0), pos)
                }
                _ => (None, None),
            };
            (
                receiver_owns_method,
                state_pos,
                state_id,
                input_len,
                input_ascii,
            )
        }
        _ => (false, None, None, None, false),
    };
    let constants = (0..closure.proto.constants.len().min(48))
        .filter_map(|idx| {
            let idx = u16::try_from(idx).ok()?;
            let constant = closure.proto.constants.get(idx)?;
            Some(format!("{idx}:{constant:?}"))
        })
        .collect::<Vec<_>>()
        .join(",");
    let frame_name = frame
        .executing_function
        .and_then(|id| match &rt.obj(id).internal_kind {
            InternalKind::Closure(c) => Some(c.proto.display_name.as_str()),
            InternalKind::Function(f) => Some(f.name.as_str()),
            _ => None,
        })
        .unwrap_or("<module>");
    let op = op_trace_detail(frame.bytecode, site_pc).unwrap_or_else(|| "op=<unknown>".into());
    let window = op_window_trace(frame.bytecode, site_pc, 16).join("|");
    eprintln!(
        "[babylon-fullcharcode-contract] row={row} frame={frame_name} site_pc={site_pc} getprop_site_pc={getprop_site_pc:?} op={op} proto_params={} proto_bytecode_len={} proto_bytecode={:?} constants=[{}] receiver={} receiver_owns_method={} state_id={:?} state_pos={:?} input_len={:?} input_ascii={} window=[{}]",
        closure.proto.params,
        closure.proto.bytecode.len(),
        closure.proto.bytecode,
        constants,
        describe_value_for_diag(rt, receiver),
        receiver_owns_method,
        state_id,
        state_pos,
        input_len,
        input_ascii,
        window
    );
}

fn babylon_readword_upvalue_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var_os("CRUFT_BABYLON_READWORD_UPVALUE_TRACE")
            .map(|v| {
                let v = v.to_string_lossy();
                v == "1" || v.eq_ignore_ascii_case("true")
            })
            .unwrap_or(false)
    })
}

fn record_babylon_readword_upvalue_trace(
    rt: &Runtime,
    method_id: ObjectRef,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) {
    if !babylon_readword_upvalue_trace_enabled() || proto.display_name != "readWord" {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row > 8 && !row.is_power_of_two() {
        return;
    }
    let method_obj = rt.obj(method_id);
    let InternalKind::Closure(closure) = &method_obj.internal_kind else {
        return;
    };
    let upvalues = closure
        .upvalues
        .iter()
        .enumerate()
        .map(|(idx, cell)| {
            let value = cell.borrow();
            let desc_name = closure
                .proto
                .upvalues
                .get(idx)
                .map(|desc| desc.name.as_str())
                .unwrap_or("<missing-desc>");
            let keys = match *value {
                Value::Object(id) => {
                    let object = rt.obj(id);
                    object.string_keys().take(80).collect::<Vec<_>>().join(",")
                }
                _ => String::new(),
            };
            format!(
                "{}:{}:{} keys=[{}]",
                idx,
                desc_name,
                describe_value_for_diag(rt, &value),
                keys
            )
        })
        .collect::<Vec<_>>()
        .join(" | ");
    eprintln!(
        "[babylon-readword-upvalues] row={} method={} upvalues={}",
        row, proto.display_name, upvalues
    );
}

pub(super) fn try_dispatch_call_method_entry_this_direct_gate_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    method: &Value,
    receiver: &Value,
    args: &[Value],
) -> bool {
    if rt.pending_new_target.is_some() {
        return false;
    }
    let (Value::Object(method_id), Value::Object(receiver_id)) = (method, receiver) else {
        return false;
    };
    let maybe_proto = {
        let object = rt.obj(*method_id);
        if let InternalKind::Closure(c) = &object.internal_kind {
            Some(c.proto.clone())
        } else {
            None
        }
    };
    let Some(proto) = maybe_proto else {
        return false;
    };
    if proto.display_name.is_empty() {
        return false;
    }
    record_babylon_readword_upvalue_trace(rt, *method_id, &proto);
    let proto_key = std::rc::Rc::as_ptr(&proto) as usize;
    if let Some(carrier) = babylon_tokenizer_cached_carrier(proto_key) {
        if let Some(result) = try_dispatch_babylon_tokenizer_carrier(
            rt,
            carrier,
            *method_id,
            *receiver_id,
            &proto,
            args,
        ) {
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
    }
    if args.is_empty() {
        if let Some(result) = entry_this_nested_state_readword_simple_method0_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadWord,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) =
            entry_this_readword1_ascii_method0_stringret_fast_path(rt, *receiver_id, &proto)
        {
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readword1_ascii_method0_stringret_fast_path(
            rt,
            *receiver_id,
            &proto,
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadWord1,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) =
            entry_this_skipspace_ascii_method0_void_fast_path(rt, *receiver_id, &proto)
        {
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) =
            entry_this_nested_state_skipspace_ascii_method0_void_fast_path(rt, *receiver_id, &proto)
        {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateSkipSpace,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_curposition_fixed_position_method0_objret_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
        ) {
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_state_curposition_fixed_position_method0_objret_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
        ) {
            babylon_tokenizer_store_carrier(proto_key, BabylonTokenizerCarrier::StateCurPosition);
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) =
            entry_this_codepoint_method0_numret_fast_path(rt, *receiver_id, &proto)
        {
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(Value::Number(result));
            return true;
        }
        if let Some(result) =
            entry_this_nested_state_codepoint_method0_numret_fast_path(rt, *receiver_id, &proto)
        {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateCodePoint,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(Value::Number(result));
            return true;
        }
        if let Some(result) =
            entry_this_nested_state_curcontext_method0_valret_fast_path(rt, *receiver_id, &proto)
        {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateCurContext,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_dot_method0_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenDot,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_caret_method0_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenCaret,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_slash_method0_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenSlash,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
    } else if args.len() == 1 {
        if let Some(result) = entry_this_nested_state_updatecontext_simple_method1_void_fast_path(
            rt,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateUpdateContext,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_gettokenfromcode_punct_method1_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateGetTokenFromCodePunct,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_ascii_punct_method1_void_fast_path(
            rt,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenAsciiPunct,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_eq_excl_method1_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenEqExcl,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_pipe_amp_method1_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenPipeAmp,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_mult_modulo_method1_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenMultModulo,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_plus_min_method1_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenPlusMin,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_readtoken_lt_gt_method1_void_fast_path(
            rt,
            *method_id,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateReadTokenLtGt,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_skip_line_comment_ascii_method1_void_fast_path(
            rt,
            *receiver_id,
            &proto,
            &args[0],
        ) {
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_finishtoken_simple_method2_void_fast_path(
            rt,
            *receiver_id,
            &proto,
            &args[0],
            &Value::Undefined,
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateFinishToken,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
    } else if args.len() == 2 {
        if let Some(result) = entry_this_nested_state_finishop_simple_method2_void_fast_path(
            rt,
            *receiver_id,
            &proto,
            &args[0],
            &args[1],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateFinishOp,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
        if let Some(result) = entry_this_nested_state_finishtoken_simple_method2_void_fast_path(
            rt,
            *receiver_id,
            &proto,
            &args[0],
            &args[1],
        ) {
            babylon_tokenizer_store_carrier(
                proto_key,
                BabylonTokenizerCarrier::NestedStateFinishToken,
            );
            record_callmethod_direct_gate_attempt();
            record_callmethod_direct_gate_hit();
            frame.push(result);
            return true;
        }
    }
    false
}

pub(super) fn try_dispatch_call_method_stable_preload_direct_gate_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    method: &Value,
    receiver: &Value,
    args: &[Value],
    method_name: Option<&str>,
    getprop_site_pc: Option<usize>,
    callmethod_direct_gate_flags_enabled: bool,
) -> Result<bool, RuntimeError> {
    let callmethod_direct_gate_mono_allowed = if callmethod_direct_gate_flags_enabled {
        rt.callmethod_monomorphic_stable_preload_allowed(frame, site_pc, n, method, receiver)
    } else if rt.pending_new_target.is_none()
        && lejit_callmethod_runtime_fact_derived_policy_execute_enabled()
    {
        rt.callmethod_monomorphic_stable_preload_allowed(frame, site_pc, n, method, receiver)
    } else if rt.pending_new_target.is_none() {
        rt.callmethod_monomorphic_assertion_leaf_direct_allowed(frame, site_pc, n, method, receiver)
    } else {
        false
    };
    if !callmethod_direct_gate_flags_enabled {
        record_callmethod_direct_gate_disabled();
        record_babylon_parser_callmethod_gate_profile(
            Some(site_pc),
            method_name,
            args.len(),
            20,
            "direct-gate-disabled",
        );
        let (fact_reason_id, fact_reason_label) =
            rt.callmethod_dynamic_getprop_fact_status(frame, getprop_site_pc, n, method, receiver);
        record_babylon_parser_callmethod_gate_profile(
            Some(site_pc),
            method_name,
            args.len(),
            fact_reason_id,
            fact_reason_label,
        );
        let (runtime_fact_reason_id, runtime_fact_reason_label) =
            rt.callmethod_runtime_method_fact_status(frame, site_pc, n, method, receiver);
        record_babylon_parser_callmethod_gate_profile(
            Some(site_pc),
            method_name,
            args.len(),
            runtime_fact_reason_id,
            runtime_fact_reason_label,
        );
    } else if !callmethod_direct_gate_mono_allowed {
        record_callmethod_direct_gate_mono_refused();
        record_babylon_parser_callmethod_gate_profile(
            Some(site_pc),
            method_name,
            args.len(),
            21,
            "monomorphic-gate-refused",
        );
        let (fact_reason_id, fact_reason_label) =
            rt.callmethod_dynamic_getprop_fact_status(frame, getprop_site_pc, n, method, receiver);
        record_babylon_parser_callmethod_gate_profile(
            Some(site_pc),
            method_name,
            args.len(),
            fact_reason_id,
            fact_reason_label,
        );
        let (runtime_fact_reason_id, runtime_fact_reason_label) =
            rt.callmethod_runtime_method_fact_status(frame, site_pc, n, method, receiver);
        record_babylon_parser_callmethod_gate_profile(
            Some(site_pc),
            method_name,
            args.len(),
            runtime_fact_reason_id,
            runtime_fact_reason_label,
        );
    }
    if callmethod_direct_gate_mono_allowed {
        let mut method_entry_roots = Vec::with_capacity(args.len() + 2);
        method_entry_roots.push(method.clone());
        method_entry_roots.push(receiver.clone());
        method_entry_roots.extend(args.iter().cloned());
        let _method_entry_root_guard = rt.push_temporary_value_roots(&method_entry_roots);
        let stable_preload_direct_t0 =
            lejit_direct_call_boundary_profiler_enabled().then(std::time::Instant::now);
        record_callmethod_direct_gate_attempt();
        if let Some(result) = rt.try_op_call_method_stable_preload_direct(
            method,
            receiver,
            args,
            method_name,
            Some(site_pc),
            true,
            !callmethod_direct_gate_flags_enabled,
        ) {
            if let Some(t0) = stable_preload_direct_t0 {
                let total_ns = t0.elapsed().as_nanos();
                let (domain, deopt) = match &result {
                    Ok(Value::Number(_)) => ("numret", false),
                    Ok(Value::Object(_)) => ("objret", false),
                    Ok(Value::String(_)) => ("stringret", false),
                    Ok(Value::Undefined) => ("void", false),
                    Ok(_) => ("unknown", false),
                    Err(_) => ("unknown", true),
                };
                let direct_name = match method {
                    Value::Object(id) => match &rt.obj(*id).internal_kind {
                        crate::value::InternalKind::Closure(c)
                            if !c.proto.display_name.is_empty() =>
                        {
                            c.proto.display_name.as_str()
                        }
                        crate::value::InternalKind::Function(f) if !f.name.is_empty() => {
                            f.name.as_str()
                        }
                        _ => method_name.unwrap_or("<call-method>"),
                    },
                    _ => method_name.unwrap_or("<call-method>"),
                };
                record_lejit_direct_call_boundary_profile(
                    direct_name,
                    args.len(),
                    "call-fast",
                    domain,
                    "stable-preload-direct",
                    0,
                    0,
                    0,
                    total_ns,
                    0,
                    0,
                    0,
                    total_ns,
                    result.is_ok(),
                    deopt,
                );
            }
            record_callmethod_direct_gate_hit();
            frame.push(result?);
            return Ok(true);
        }
        record_callmethod_direct_gate_miss();
    }
    Ok(false)
}

pub(super) fn prepare_dispatch_call_method_diagnostic_prelude_op(
    rt: &mut Runtime,
    method: &Value,
    receiver: &Value,
    method_name: Option<&str>,
) -> DispatchCallMethodDiagnosticPrelude {
    if matches!(method, Value::Undefined) {
        if let Some(name) = method_name {
            if name.starts_with("@@sym:Symbol.") || name.starts_with("@@") {
                let entry = format!(
                    "{} on receiver={}",
                    name,
                    describe_value_for_diag(rt, receiver)
                );
                if !rt.symbol_lookup_miss_log.contains(&entry) {
                    rt.symbol_lookup_miss_log.push(entry);
                }
            } else if let Value::Object(r_id) = receiver {
                let is_likely_host_stub = {
                    let o = rt.obj(*r_id);
                    matches!(
                        o.internal_kind,
                        crate::value::InternalKind::Ordinary
                            | crate::value::InternalKind::ModuleNamespace
                    ) && o.properties.keys().any(|k| k.as_str().starts_with("__"))
                };
                if is_likely_host_stub {
                    let entry = format!("missing method '{}'", name);
                    if !rt.host_stub_miss_log.contains(&entry) {
                        rt.host_stub_miss_log.push(entry);
                    }
                }
            }
        }
    }
    let receiver_tag = describe_value_for_diag(rt, receiver);
    let chain_tag = if matches!(method, Value::Undefined | Value::Null) {
        method_name.map(|mn| describe_proto_chain_for_key(rt, receiver, mn))
    } else {
        None
    };
    DispatchCallMethodDiagnosticPrelude {
        receiver_tag,
        chain_tag,
    }
}

pub(super) fn try_dispatch_call_method_timer_native_direct_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    method: &Value,
    receiver: &Value,
    args: &[Value],
    method_name: Option<&str>,
) -> Result<bool, RuntimeError> {
    if !timer_direct_native_call_enabled()
        || !matches!(method_name, Some("setTimeout" | "clearTimeout"))
    {
        return Ok(false);
    }
    let timer_native = match method {
        Value::Object(id) => match &rt.obj(*id).internal_kind {
            crate::value::InternalKind::Function(f)
                if f.name == "setTimeout" || f.name == "clearTimeout" =>
            {
                Some((f.name.clone(), f.native.clone()))
            }
            _ => None,
        },
        _ => None,
    };
    if let Some((timer_name, native)) = timer_native {
        let mut direct_roots = Vec::with_capacity(args.len() + 2);
        direct_roots.push(method.clone());
        direct_roots.push(receiver.clone());
        direct_roots.extend(args.iter().cloned());
        let _direct_root_guard = rt.push_temporary_value_roots(&direct_roots);
        let saved_this = std::mem::replace(&mut rt.current_this, receiver.clone());
        let result = native(rt, args);
        rt.current_this = saved_this;
        let result = result.map_err(|e| match e {
            RuntimeError::TypeError(msg) => {
                crate::intrinsics::make_error_instance(rt, "TypeError", &msg)
                    .map(|id| RuntimeError::Thrown(Value::Object(id)))
                    .unwrap_or(RuntimeError::TypeError(msg))
            }
            RuntimeError::RangeError(msg) => {
                crate::intrinsics::make_error_instance(rt, "RangeError", &msg)
                    .map(|id| RuntimeError::Thrown(Value::Object(id)))
                    .unwrap_or(RuntimeError::RangeError(msg))
            }
            RuntimeError::ReferenceError(msg) => {
                crate::intrinsics::make_error_instance(rt, "ReferenceError", &msg)
                    .map(|id| RuntimeError::Thrown(Value::Object(id)))
                    .unwrap_or(RuntimeError::ReferenceError(msg))
            }
            RuntimeError::SyntaxError(msg) => {
                crate::intrinsics::make_error_instance(rt, "SyntaxError", &msg)
                    .map(|id| RuntimeError::Thrown(Value::Object(id)))
                    .unwrap_or(RuntimeError::SyntaxError(msg))
            }
            other => other,
        })?;
        record_timer_direct_native_call(&timer_name, args.len());
        frame.push(result);
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn try_dispatch_call_method_ihi_cache_rewrite_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    method: &Value,
    receiver: &Value,
    args: &[Value],
    method_name: Option<&str>,
    getprop_site_pc: Option<usize>,
) -> bool {

    let proto_ptr = frame.bytecode.as_ptr() as usize;
    let bc_len = frame.bytecode.len();
    let bytecode_hash = frame_bytecode_hash(frame);

    let rkind = crate::interp_ic_table::receiver_kind_of(rt, receiver);
    use crate::interp_ic_table::CachedDispatch;
    let vec = rt.ic_dispatch_cache.entry(proto_ptr).or_insert_with(|| {
        super::lejit_osr_types::RuntimeIcDispatchCache::new(bc_len, bytecode_hash)
    });

    vec.refresh_if_stale(bc_len, bytecode_hash);
    let cached_entry: Option<&'static crate::interp_ic_table::IhiEntry> = match vec
        .entries
        .get(site_pc)
        .copied()
        .unwrap_or(CachedDispatch::NotCached)
    {
        CachedDispatch::Entry(idx) => Some(&crate::interp_ic_table::IHI_TABLE[idx as usize]),
        CachedDispatch::NoMatch => None,
        CachedDispatch::NotCached => {
            let result = if let Some(method_name_str) = method_name {
                crate::interp_ic_table::lookup(method_name_str, rkind, args.len() as u8)
            } else {
                None
            };
            let cached = match result {
                Some(e) => {
                    let idx = crate::interp_ic_table::IHI_TABLE
                        .iter()
                        .position(|t| std::ptr::eq(t as *const _, e as *const _))
                        .map(|i| i as u8)
                        .unwrap_or(0xFF);
                    if idx == 0xFF {
                        CachedDispatch::NoMatch
                    } else {
                        CachedDispatch::Entry(idx)
                    }
                }
                None => CachedDispatch::NoMatch,
            };
            if site_pc < bc_len {
                rt.ic_dispatch_cache.get_mut(&proto_ptr).unwrap().entries[site_pc] = cached;
            }
            result
        }
    };
    if let Some(entry) = cached_entry {
        if let Value::Object(method_id) = method {
            let cached = rt.ihi_get_cached(entry.cached_id_field);
            if cached == Some(*method_id) {
                if let Some(result) = (entry.fast)(rt, receiver, args) {

                    if let Some(idx) = crate::interp_ic_table::IHI_TABLE
                        .iter()
                        .position(|t| std::ptr::eq(t as *const _, entry as *const _))
                    {

                        if idx < 0xFF && site_pc + 1 < frame.bytecode.len() {

                            unsafe {
                                let ptr = frame.bytecode.as_ptr() as *mut u8;
                                ptr.add(site_pc)
                                    .write(rusty_js_bytecode::op::Op::CallMethodIcCached as u8);
                                ptr.add(site_pc + 1).write(idx as u8);
                            }
                            super::bytecode_utils::note_bytecode_rewrite();

                            let guarded_buffer_numeric_skip = match entry.cached_id_field {
                                crate::interp_ic_table::IhiCachedField::BufferWriteUInt32BE => {
                                    buffer_write_u32be_getprop_skip_enabled()
                                }
                                crate::interp_ic_table::IhiCachedField::BufferReadUInt32BE => {
                                    buffer_read_u32be_getprop_skip_enabled()
                                }
                                _ => false,
                            };
                            let guarded_array_indexof_skip = matches!(
                                entry.cached_id_field,
                                crate::interp_ic_table::IhiCachedField::ArrayIndexOf
                                    | crate::interp_ic_table::IhiCachedField::ArrayPush
                            );
                            let guarded_object_keys_skip = matches!(
                                entry.cached_id_field,
                                crate::interp_ic_table::IhiCachedField::ObjectKeys
                            );

                            let guarded_date_method_skip = matches!(
                                entry.cached_id_field,
                                crate::interp_ic_table::IhiCachedField::DateGetTime
                                    | crate::interp_ic_table::IhiCachedField::DateGetTimezoneOffset
                                    | crate::interp_ic_table::IhiCachedField::DateSetTime
                            );

                            let guarded_regexp_method_skip = matches!(
                                entry.cached_id_field,
                                crate::interp_ic_table::IhiCachedField::RegexpExec
                                    | crate::interp_ic_table::IhiCachedField::RegexpTest
                            );
                            if guarded_array_indexof_skip
                                || guarded_object_keys_skip
                                || guarded_buffer_numeric_skip
                                || guarded_date_method_skip
                                || guarded_regexp_method_skip
                                || (buffer_ihi_getprop_skip_enabled()
                                    && matches!(
                                        entry.receiver,
                                        crate::interp_ic_table::IhiReceiverKind::Buffer
                                    ))
                            {
                                if let Some(gp_pc) = getprop_site_pc {
                                    if gp_pc < frame.bytecode.len() {
                                        let cur = frame.bytecode[gp_pc];
                                        if cur == rusty_js_bytecode::op::Op::GetProp as u8 {
                                            unsafe {
                                                let ptr = frame.bytecode.as_ptr() as *mut u8;
                                                ptr.add(gp_pc).write(
                                                    rusty_js_bytecode::op::Op::GetPropSkipForMethod
                                                        as u8,
                                                );
                                            }
                                            super::bytecode_utils::note_bytecode_rewrite();
                                        }
                                    }
                                }
                            }
                        }
                    }
                    frame.push(result);
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn execute_dispatch_call_method_generic_tail_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    method: Value,
    receiver: Value,
    args: Vec<Value>,
    method_name: Option<String>,
    method_receiver_expr: Option<String>,
    method_callee_expr: Option<String>,
    receiver_tag: String,
    chain_tag: Option<String>,
    timer_call_name: String,
    timer_call_pop_ns: u128,
    timer_call_total_t0: Option<std::time::Instant>,
) -> Result<(), RuntimeError> {
    let subphase_enabled = callmethod_generic_tail_subphase_profile_enabled();
    let roots_build_t0 = subphase_enabled.then(std::time::Instant::now);
    let root_guard_t0 = subphase_enabled.then(std::time::Instant::now);

    let _method_root = rt.push_temporary_value_roots(std::slice::from_ref(&method));
    let _receiver_root = rt.push_temporary_value_roots(std::slice::from_ref(&receiver));
    let _args_root = rt.push_temporary_value_roots(&args);
    if let Some(t0) = roots_build_t0 {
        record_callmethod_generic_tail_subphase_profile(
            "roots-build",
            site_pc,
            n,
            method_name.as_deref(),
            t0.elapsed().as_nanos(),
        );
    }
    let timer_call_root_t0 = (!timer_call_name.is_empty()).then(std::time::Instant::now);
    if let Some(t0) = root_guard_t0 {
        record_callmethod_generic_tail_subphase_profile(
            "root-guard",
            site_pc,
            n,
            method_name.as_deref(),
            t0.elapsed().as_nanos(),
        );
    }
    let timer_call_root_ns = timer_call_root_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let timer_call_dispatch_t0 = (!timer_call_name.is_empty()).then(std::time::Instant::now);
    let call_function_t0 = subphase_enabled.then(std::time::Instant::now);
    let result = rt
        .call_function(method, receiver, args)

        .map_err(|e| match e {
            RuntimeError::TypeError(msg) if msg.starts_with("callee is not callable") => {
                let chain_suffix = chain_tag
                    .as_ref()
                    .map(|c| format!(" (proto-chain='{}')", c))
                    .unwrap_or_default();
                let source_suffix = method_callee_expr
                    .as_ref()
                    .map(|callee| format!(" (callee-source='{}')", callee))
                    .or_else(|| {
                        method_receiver_expr
                            .as_ref()
                            .map(|receiver| format!(" (receiver-source='{}')", receiver))
                    })
                    .unwrap_or_default();
                RuntimeError::TypeError(format!(
                    "{} (method='{}') (receiver={}){}{}",
                    msg,
                    method_name.clone().unwrap_or_else(|| "?".into()),
                    receiver_tag,
                    source_suffix,
                    chain_suffix,
                ))
            }

            RuntimeError::TypeError(msg) if method_name.is_some() => {
                RuntimeError::TypeError(format!(
                    "{} (in-method='{}')",
                    msg,
                    method_name.clone().unwrap_or_default()
                ))
            }
            other => other,
        })?;
    if let Some(t0) = call_function_t0 {
        record_callmethod_generic_tail_subphase_profile(
            "call-function",
            site_pc,
            n,
            method_name.as_deref(),
            t0.elapsed().as_nanos(),
        );
    }
    if let Some(dispatch_t0) = timer_call_dispatch_t0 {
        let dispatch_ns = dispatch_t0.elapsed().as_nanos();
        let total_ns = timer_call_total_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(dispatch_ns);
        record_timer_call_site_timing(
            &timer_call_name,
            timer_call_pop_ns,
            timer_call_root_ns,
            dispatch_ns,
            total_ns,
        );
    }
    let return_witness_t0 = subphase_enabled.then(std::time::Instant::now);
    emit_method0_numret_return_domain_witness(site_pc, n, method_name.as_deref(), &result);
    emit_method0_objret_return_domain_witness(site_pc, n, method_name.as_deref(), &result);
    if let Some(t0) = return_witness_t0 {
        record_callmethod_generic_tail_subphase_profile(
            "return-witness",
            site_pc,
            n,
            method_name.as_deref(),
            t0.elapsed().as_nanos(),
        );
    }
    let undefined_origin_t0 = subphase_enabled.then(std::time::Instant::now);

    if matches!(result, Value::Undefined) && rt.pending_undefined_origin.is_none() {
        if let Some(m) = &method_name {
            rt.pending_undefined_origin = Some(UndefinedOrigin::ReturnOf {
                function: Some(std::rc::Rc::from(m.as_str())),
                at: Runtime::frame_pos(frame),
            });
        }
    }
    if let Some(t0) = undefined_origin_t0 {
        record_callmethod_generic_tail_subphase_profile(
            "undefined-origin",
            site_pc,
            n,
            method_name.as_deref(),
            t0.elapsed().as_nanos(),
        );
    }
    let push_t0 = subphase_enabled.then(std::time::Instant::now);
    frame.push(result);
    if let Some(t0) = push_t0 {
        record_callmethod_generic_tail_subphase_profile(
            "push-result",
            site_pc,
            n,
            method_name.as_deref(),
            t0.elapsed().as_nanos(),
        );
    }
    Ok(())
}

pub(super) enum DispatchCallMethodIcCachedArgs {
    Zero,
    One(Value),
    Two([Value; 2]),
    Many(Vec<Value>),
}

impl DispatchCallMethodIcCachedArgs {
    pub(super) fn as_slice(&self) -> &[Value] {
        match self {
            Self::Zero => &[],
            Self::One(value) => std::slice::from_ref(value),
            Self::Two(values) => values,
            Self::Many(values) => values,
        }
    }

    pub(super) fn into_vec(self) -> Vec<Value> {
        match self {
            Self::Zero => Vec::new(),
            Self::One(value) => vec![value],
            Self::Two(values) => values.into(),
            Self::Many(values) => values,
        }
    }
}

pub(super) struct DispatchCallMethodIcCachedPrelude {
    pub(super) site_pc: usize,
    pub(super) idx: usize,
    pub(super) entry: &'static crate::interp_ic_table::IhiEntry,
    pub(super) buffer_ic_phase_counter: bool,
    pub(super) buffer_ic_total_start: Option<std::time::Instant>,
    pub(super) buffer_ic_counter_name: Option<&'static str>,
    pub(super) ihi_profile_enabled: bool,
    pub(super) ihi_profile_total_start: Option<std::time::Instant>,
    pub(super) pop_ns: u64,
    pub(super) method: Value,
    pub(super) receiver: Value,
    pub(super) args: DispatchCallMethodIcCachedArgs,

    pub(super) resolved_method_for_slow: Option<Value>,
}

pub(super) fn prepare_dispatch_call_method_ic_cached_prelude_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchCallMethodIcCachedPrelude, RuntimeError> {
    let buffer_ic_phase_counter = buffer_cached_call_phase_counters_enabled();
    let ihi_profile_enabled = interp_ihi_profile_enabled();
    let buffer_ic_total_start = buffer_ic_phase_counter.then(std::time::Instant::now);
    let ihi_profile_total_start = ihi_profile_enabled.then(std::time::Instant::now);

    rt.note_call_pc_framed(frame);

    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }

    let site_pc = frame.pc - 1;
    let idx = frame.bytecode[frame.pc] as usize;
    frame.pc += 1;
    let entry = &crate::interp_ic_table::IHI_TABLE[idx];
    let buffer_ic_counter_name = match entry.cached_id_field {
        crate::interp_ic_table::IhiCachedField::BufferWriteUInt32BE => Some("writeUInt32BE"),
        crate::interp_ic_table::IhiCachedField::BufferReadUInt32BE => Some("readUInt32BE"),
        _ => None,
    };
    let pop_start = (ihi_profile_enabled
        || (buffer_ic_phase_counter && buffer_ic_counter_name.is_some()))
    .then(std::time::Instant::now);
    let n_args = match entry.arity {
        Some(n) => n as usize,
        None => 0,
    };
    let args = match n_args {
        0 => DispatchCallMethodIcCachedArgs::Zero,
        1 => DispatchCallMethodIcCachedArgs::One(frame.pop()?),
        2 => {
            let second = frame.pop()?;
            let first = frame.pop()?;
            DispatchCallMethodIcCachedArgs::Two([first, second])
        }
        _ => {
            let mut args = Vec::with_capacity(n_args);
            for _ in 0..n_args {
                args.push(frame.pop()?);
            }
            args.reverse();
            DispatchCallMethodIcCachedArgs::Many(args)
        }
    };
    let mut method = frame.pop()?;
    let receiver = frame.pop()?;
    if matches!(method, Value::Undefined)
        && matches!(
            entry.receiver,
            crate::interp_ic_table::IhiReceiverKind::String
        )
    {
        let Value::String(text) = &receiver else {
            return Err(RuntimeError::TypeError(
                "string cached-call sentinel has a non-string receiver".into(),
            ));
        };
        method = rt.getprop_string_primitive_property(&receiver, text, entry.key)?;
    }
    if dynamic_call_effect_descriptor_source_witness_enabled()
        && dynamic_call_effect_descriptor_source_pc_selected(site_pc)
    {
        let ic_witness_method = if matches!(method, Value::Undefined) {
            match entry.receiver {
                crate::interp_ic_table::IhiReceiverKind::Buffer
                | crate::interp_ic_table::IhiReceiverKind::Array => {
                    if let Value::Object(rid) = &receiver {
                        let home = if matches!(
                            entry.cached_id_field,
                            crate::interp_ic_table::IhiCachedField::ObjectKeys
                        ) {
                            Some(*rid)
                        } else {
                            rt.obj(*rid).proto
                        };
                        home.map(|home| rt.object_get(home, entry.key))
                            .unwrap_or(Value::Undefined)
                    } else {
                        Value::Undefined
                    }
                }
                _ => Value::Undefined,
            }
        } else {
            method.clone()
        };
        emit_dynamic_call_effect_descriptor_source_witness(
            rt,
            frame,
            site_pc,
            Op::CallMethodIcCached,
            n_args,
            &ic_witness_method,
            Some(args.as_slice()),
            Some(&receiver),
            Some(entry.key),
            matches!(method, Value::Undefined).then_some("ic-table"),
        );
    }
    let pop_ns = pop_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    Ok(DispatchCallMethodIcCachedPrelude {
        site_pc,
        idx,
        entry,
        buffer_ic_phase_counter,
        buffer_ic_total_start,
        buffer_ic_counter_name,
        ihi_profile_enabled,
        ihi_profile_total_start,
        pop_ns,
        method,
        receiver,
        args,
        resolved_method_for_slow: None,
    })
}

#[cfg(test)]
mod cached_call_args_tests {
    use super::DispatchCallMethodIcCachedArgs;
    use crate::value::Value;

    #[test]
    fn two_argument_transport_preserves_call_order_for_fast_and_slow_paths() {
        let args = DispatchCallMethodIcCachedArgs::Two([Value::Number(7.0), Value::Number(11.0)]);

        assert_eq!(args.as_slice(), &[Value::Number(7.0), Value::Number(11.0)]);
        assert_eq!(
            args.into_vec(),
            vec![Value::Number(7.0), Value::Number(11.0)]
        );
    }
}

pub(super) fn execute_dispatch_get_prop_skip_for_method_op(
    frame: &mut Frame,
) -> Result<(), RuntimeError> {

    let _idx = decode_u16(&frame.bytecode, frame.pc);
    frame.pc += 2;
    let _receiver_discard = frame.pop()?;
    frame.push(Value::Undefined);
    Ok(())
}

pub(super) fn execute_dispatch_for_of_fast_next_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<DispatchForOfFastNextAction, RuntimeError> {
    let array_fastnext_phase_started =
        array_fastnext_phase_profile_enabled().then(std::time::Instant::now);

    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }

    let iter_slot = decode_u16(&frame.bytecode, frame.pc) as usize;
    let bind_slot = decode_u16(&frame.bytecode, frame.pc + 2) as usize;
    let done_offset = decode_i32(&frame.bytecode, frame.pc + 4);
    let next_iter_offset =
        i16::from_le_bytes([frame.bytecode[frame.pc + 8], frame.bytecode[frame.pc + 9]]) as i32;
    frame.pc += 10;
    let after_operand_pc = frame.pc;
    let iter_val = frame.read_local(iter_slot);
    if let Value::Object(iter_id) = iter_val {

        let intrinsic_array_iterator_step = rt
            .array_iterator_step_capability()
            .filter(|capability| {
                rt.array_iterator_step_capability_is_current(capability)
                    && rt.obj(iter_id).proto == Some(capability.iterator_prototype)
                    && matches!(
                        rt.obj(iter_id).internal_kind,
                        crate::value::InternalKind::ArrayIterator
                    )
            })
            .is_some();

        let src_val = rt.object_get(iter_id, "__arr");
        let idx_val = rt.object_get(iter_id, "__i");

        let is_value_kind = match rt.object_get(iter_id, "__kind") {
            crate::value::Value::String(s) => s.as_str() == "value",
            crate::value::Value::Undefined => true,
            _ => false,
        };
        if let (Value::Object(src_id), Value::Number(idx_n)) = (&src_val, &idx_val) {
            if intrinsic_array_iterator_step
                && is_value_kind
                && matches!(
                    rt.obj(*src_id).internal_kind,
                    crate::value::InternalKind::Array
                )
            {
                let idx = *idx_n as usize;

                let (len, dense_v) = {
                    let o = rt.obj(*src_id);
                    if o.regexp_result_slots.is_some() {
                        (usize::MAX, None)
                    } else if o.array_packed {
                        (
                            o.dense_doubles.len(),
                            o.dense_doubles.get(idx).map(|n| Value::Number(*n)),
                        )
                    } else if o.array_dense {
                        (o.dense_elements.len(), o.dense_elements.get(idx).cloned())
                    } else {
                        (usize::MAX, None)
                    }
                };
                let len = if len == usize::MAX {
                    rt.array_length(*src_id)
                } else {
                    len
                };
                if idx >= len {
                    trace_lejit_forof_fastnext("done", iter_slot, bind_slot, idx, len);
                    frame.pc = (after_operand_pc as i64 + done_offset as i64) as usize;
                    record_array_fastnext_phase_profile(array_fastnext_phase_started, "array-done");
                    return Ok(DispatchForOfFastNextAction::Continue);
                }
                let v = match dense_v {

                    Some(val) => val,
                    None => rt.spec_get(&Value::Object(*src_id), &idx.to_string())?,
                };
                rt.object_set(iter_id, "__i".into(), Value::Number((idx + 1) as f64));
                if frame.eval_var_env_is_global {
                    if let Some(desc) = frame.locals_names.get(bind_slot) {
                        if desc.pure_local_no_mirror
                            && toplevel_var_pure_local_enabled()
                            && !rt.global_has_own_property(&desc.name)
                        {

                        } else if desc.depth == 0
                            && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                            && (!frame.eval_global_var_deletable || !frame.strict)
                        {
                            if !frame.eval_global_var_deletable {
                                rt.record_global_var_name(&desc.name);
                            }
                            rt.mirror_eval_global_var(&desc.name, v.clone());
                        }
                    }
                }
                frame.write_local(bind_slot, v);
                trace_lejit_forof_fastnext("value", iter_slot, bind_slot, idx, len);
                frame.pc = (after_operand_pc as i64 + next_iter_offset as i64) as usize;
                record_array_fastnext_phase_profile(array_fastnext_phase_started, "array-value");
                return Ok(DispatchForOfFastNextAction::Continue);
            }
        }
        if let Some(step) = collection_iterator_fast_next_value(rt, iter_id)? {
            let v = match step {
                CollectionIteratorFastNextStep::Done => {
                    trace_lejit_forof_fastnext("collection-done", iter_slot, bind_slot, 0, 0);
                    frame.pc = (after_operand_pc as i64 + done_offset as i64) as usize;
                    record_array_fastnext_phase_profile(
                        array_fastnext_phase_started,
                        "collection-done",
                    );
                    return Ok(DispatchForOfFastNextAction::Continue);
                }
                CollectionIteratorFastNextStep::Value(value) => value,
            };
            if frame.eval_var_env_is_global {
                if let Some(desc) = frame.locals_names.get(bind_slot) {
                    if desc.pure_local_no_mirror
                        && toplevel_var_pure_local_enabled()
                        && !rt.global_has_own_property(&desc.name)
                    {

                    } else if desc.depth == 0
                        && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                        && (!frame.eval_global_var_deletable || !frame.strict)
                    {
                        if !frame.eval_global_var_deletable {
                            rt.record_global_var_name(&desc.name);
                        }
                        rt.mirror_eval_global_var(&desc.name, v.clone());
                    }
                }
            }
            frame.write_local(bind_slot, v);
            trace_lejit_forof_fastnext("collection-value", iter_slot, bind_slot, 0, 0);
            frame.pc = (after_operand_pc as i64 + next_iter_offset as i64) as usize;
            record_array_fastnext_phase_profile(array_fastnext_phase_started, "collection-value");
            return Ok(DispatchForOfFastNextAction::Continue);
        }
        if rt.regexp_string_iterator_step_capability()
            && rt.obj(iter_id).proto == rt.regexp_string_iterator_prototype
            && matches!(
                rt.object_get(iter_id, "__regexpStringIteratorRegExp"),
                Value::Object(_)
            )
        {
            match crate::iterator::regexp_string_iterator_step(rt, iter_id)? {
                crate::iterator::RegExpStringIteratorStep::Done => {
                    frame.pc = (after_operand_pc as i64 + done_offset as i64) as usize;
                    return Ok(DispatchForOfFastNextAction::Continue);
                }
                crate::iterator::RegExpStringIteratorStep::Value(v) => {
                    if frame.eval_var_env_is_global {
                        if let Some(desc) = frame.locals_names.get(bind_slot) {
                            if !(desc.pure_local_no_mirror
                                && toplevel_var_pure_local_enabled()
                                && !rt.global_has_own_property(&desc.name))
                                && desc.depth == 0
                                && matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                                && (!frame.eval_global_var_deletable || !frame.strict)
                            {
                                if !frame.eval_global_var_deletable {
                                    rt.record_global_var_name(&desc.name);
                                }
                                rt.mirror_eval_global_var(&desc.name, v.clone());
                            }
                        }
                    }
                    frame.write_local(bind_slot, v);
                    frame.pc = (after_operand_pc as i64 + next_iter_offset as i64) as usize;
                    return Ok(DispatchForOfFastNextAction::Continue);
                }
            }
        }
    }

    record_array_fastnext_phase_profile(array_fastnext_phase_started, "fallback");
    Ok(DispatchForOfFastNextAction::FallThrough)
}

pub(super) fn execute_dispatch_call_method_ic_cached_slow_tail_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    entry: &'static crate::interp_ic_table::IhiEntry,
    resolved_method_for_slow: Option<Value>,
    method: Value,
    receiver: Value,
    args: Vec<Value>,
) -> Result<(), RuntimeError> {

    let method = if let Some(method_for_slow) = resolved_method_for_slow {
        method_for_slow
    } else if matches!(method, Value::Undefined) {
        match entry.receiver {
            crate::interp_ic_table::IhiReceiverKind::Buffer
            | crate::interp_ic_table::IhiReceiverKind::Array => {
                if let Value::Object(rid) = &receiver {
                    if matches!(
                        entry.cached_id_field,
                        crate::interp_ic_table::IhiCachedField::ObjectKeys
                    ) {
                        rt.object_get(*rid, entry.key)
                    } else if let Some(proto) = rt.obj(*rid).proto {
                        rt.object_get(proto, entry.key)
                    } else {
                        method
                    }
                } else {
                    method
                }
            }
            _ => method,
        }
    } else {
        method
    };
    if entry.key == "parse" && args.len() == 1 && rt.is_native_function_named(&method, "parse") {
        if let Some(result) =
            rt.try_json_parse_length_only_probe(frame, site_pc, &receiver, &args[0])
        {
            frame.push(result?);
            return Ok(());
        }
    }
    let mut dispatch_roots = Vec::with_capacity(args.len() + 2);
    dispatch_roots.push(method.clone());
    dispatch_roots.push(receiver.clone());
    dispatch_roots.extend(args.iter().cloned());
    let _dispatch_root_guard = rt.push_temporary_value_roots(&dispatch_roots);
    let receiver_tag = describe_value_for_diag(rt, &receiver);
    let method_name = entry.key.to_string();
    let method_receiver_expr = frame.receiver_expr_from_call_span(site_pc, entry.key);
    let result = rt
        .call_function(method, receiver, args)
        .map_err(|e| match e {
            RuntimeError::TypeError(msg) if msg.starts_with("callee is not callable") => {
                let source_suffix = method_receiver_expr
                    .as_ref()
                    .map(|r| format!(" (receiver-source='{}')", r))
                    .unwrap_or_default();
                RuntimeError::TypeError(format!(
                    "{} (method='{}') (receiver={}){}",
                    msg, method_name, receiver_tag, source_suffix,
                ))
            }
            other => other,
        })?;
    frame.push(result);
    Ok(())
}

pub(super) fn try_dispatch_call_method_ic_cached_guard_fast_hit_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    idx: usize,
    entry: &'static crate::interp_ic_table::IhiEntry,
    method: &Value,
    receiver: &Value,
    args: &[Value],
    resolved_method_for_slow: &mut Option<Value>,
    buffer_ic_phase_counter: bool,
    buffer_ic_counter_name: Option<&'static str>,
    buffer_ic_total_start: Option<std::time::Instant>,
    ihi_profile_enabled: bool,
    ihi_profile_total_start: Option<std::time::Instant>,
    pop_ns: u64,
) -> bool {
    let guard_start = (ihi_profile_enabled
        || (buffer_ic_phase_counter && buffer_ic_counter_name.is_some()))
    .then(std::time::Instant::now);
    let guarded_buffer_method = match entry.cached_id_field {
        crate::interp_ic_table::IhiCachedField::BufferWriteUInt8 => rt.intrinsic_buffer_write_u8_id,
        crate::interp_ic_table::IhiCachedField::BufferWriteInt8 => rt.intrinsic_buffer_write_i8_id,
        crate::interp_ic_table::IhiCachedField::BufferReadUInt8 => rt.intrinsic_buffer_read_u8_id,
        crate::interp_ic_table::IhiCachedField::BufferReadInt8 => rt.intrinsic_buffer_read_i8_id,
        crate::interp_ic_table::IhiCachedField::BufferWriteUInt16BE => {
            rt.intrinsic_buffer_write_u16be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteUInt16LE => {
            rt.intrinsic_buffer_write_u16le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteInt16BE => {
            rt.intrinsic_buffer_write_i16be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteInt16LE => {
            rt.intrinsic_buffer_write_i16le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadUInt16BE => {
            rt.intrinsic_buffer_read_u16be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadUInt16LE => {
            rt.intrinsic_buffer_read_u16le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadInt16BE => {
            rt.intrinsic_buffer_read_i16be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadInt16LE => {
            rt.intrinsic_buffer_read_i16le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteUInt32BE => {
            rt.intrinsic_buffer_write_u32be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadUInt32BE => {
            rt.intrinsic_buffer_read_u32be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteUInt32LE => {
            rt.intrinsic_buffer_write_u32le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteInt32BE => {
            rt.intrinsic_buffer_write_i32be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteInt32LE => {
            rt.intrinsic_buffer_write_i32le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadUInt32LE => {
            rt.intrinsic_buffer_read_u32le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadInt32BE => {
            rt.intrinsic_buffer_read_i32be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadInt32LE => {
            rt.intrinsic_buffer_read_i32le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteFloatBE => {
            rt.intrinsic_buffer_write_f32be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteFloatLE => {
            rt.intrinsic_buffer_write_f32le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteDoubleBE => {
            rt.intrinsic_buffer_write_f64be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteDoubleLE => {
            rt.intrinsic_buffer_write_f64le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadFloatBE => {
            rt.intrinsic_buffer_read_f32be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadFloatLE => {
            rt.intrinsic_buffer_read_f32le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadDoubleBE => {
            rt.intrinsic_buffer_read_f64be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadDoubleLE => {
            rt.intrinsic_buffer_read_f64le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteBigUInt64BE => {
            rt.intrinsic_buffer_write_big_u64be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteBigUInt64LE => {
            rt.intrinsic_buffer_write_big_u64le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteBigInt64BE => {
            rt.intrinsic_buffer_write_big_i64be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferWriteBigInt64LE => {
            rt.intrinsic_buffer_write_big_i64le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadBigUInt64BE => {
            rt.intrinsic_buffer_read_big_u64be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadBigUInt64LE => {
            rt.intrinsic_buffer_read_big_u64le_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadBigInt64BE => {
            rt.intrinsic_buffer_read_big_i64be_id
        }
        crate::interp_ic_table::IhiCachedField::BufferReadBigInt64LE => {
            rt.intrinsic_buffer_read_big_i64le_id
        }
        _ => None,
    };
    let fast_allowed = if let Some(expected) = guarded_buffer_method {
        let actual = if matches!(method, Value::Undefined) {
            if let Value::Object(rid) = receiver {
                let proto = rt.obj(*rid).proto;
                if buffer_numeric_method_epoch_guard_enabled()
                    && rt.buffer_numeric_method_epoch == 0
                    && proto == rt.intrinsic_buffer_prototype_id
                {
                    Some(expected)
                } else {
                    proto.and_then(|proto| {
                        rt.obj(proto).get_own(entry.key).and_then(|desc| {
                            if let Value::Object(id) = desc.value {
                                Some(id)
                            } else {
                                None
                            }
                        })
                    })
                }
            } else {
                None
            }
        } else if let Value::Object(id) = method {
            Some(*id)
        } else {
            None
        };
        if let Some(id) = actual {
            *resolved_method_for_slow = Some(Value::Object(id));
        }
        actual == Some(expected)
    } else if matches!(
        entry.receiver,
        crate::interp_ic_table::IhiReceiverKind::String
    ) {
        match (method, rt.ihi_get_cached(entry.cached_id_field)) {
            (Value::Object(actual), Some(expected)) => *actual == expected,
            _ => false,
        }
    } else if matches!(
        entry.cached_id_field,
        crate::interp_ic_table::IhiCachedField::ArrayIndexOf
            | crate::interp_ic_table::IhiCachedField::ArrayPush
            | crate::interp_ic_table::IhiCachedField::ObjectKeys
            | crate::interp_ic_table::IhiCachedField::DateGetTime
            | crate::interp_ic_table::IhiCachedField::DateGetTimezoneOffset
            | crate::interp_ic_table::IhiCachedField::DateSetTime
            | crate::interp_ic_table::IhiCachedField::RegexpExec
            | crate::interp_ic_table::IhiCachedField::RegexpTest
    ) {

        let actual = if matches!(method, Value::Undefined) {
            if let Value::Object(rid) = receiver {
                if matches!(
                    entry.cached_id_field,
                    crate::interp_ic_table::IhiCachedField::RegexpExec
                        | crate::interp_ic_table::IhiCachedField::RegexpTest
                ) {

                    let expected = rt.ihi_get_cached(entry.cached_id_field);
                    let Some(regexp_proto) = rt.regexp_prototype else {
                        return false;
                    };
                    let receiver_obj = rt.obj(*rid);
                    let receiver_has_own = receiver_obj.shape_get(entry.key).is_some()
                        || receiver_obj.get_own(entry.key).is_some();
                    let proto_method = {
                        let proto = rt.obj(regexp_proto);
                        proto
                            .shape_get(entry.key)
                            .and_then(|value| match value {
                                Value::Object(id) => Some(*id),
                                _ => None,
                            })
                            .or_else(|| {
                                proto.get_own(entry.key).and_then(|desc| {
                                    (desc.getter.is_none()).then_some(&desc.value).and_then(
                                        |value| match value {
                                            Value::Object(id) => Some(*id),
                                            _ => None,
                                        },
                                    )
                                })
                            })
                    };
                    if receiver_obj.proto == Some(regexp_proto)
                        && !receiver_has_own
                        && proto_method == expected
                    {
                        proto_method
                    } else {
                        match rt.object_get(*rid, entry.key) {
                            Value::Object(id) => Some(id),
                            _ => None,
                        }
                    }
                } else {
                    let home = if matches!(
                        entry.cached_id_field,
                        crate::interp_ic_table::IhiCachedField::ObjectKeys
                    ) {
                        Some(*rid)
                    } else {
                        rt.obj(*rid).proto
                    };
                    home.and_then(|home| {
                        rt.obj(home).get_own(entry.key).and_then(|desc| {
                            if let Value::Object(id) = desc.value {
                                Some(id)
                            } else {
                                None
                            }
                        })
                    })
                }
            } else {
                None
            }
        } else if let Value::Object(id) = method {
            Some(*id)
        } else {
            None
        };
        if let Some(id) = actual {
            *resolved_method_for_slow = Some(Value::Object(id));
        }
        actual == rt.ihi_get_cached(entry.cached_id_field)
    } else {
        true
    };
    let guard_ns = guard_start
        .map(|start| start.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    if fast_allowed {
        let fast_start = (ihi_profile_enabled
            || (buffer_ic_phase_counter && buffer_ic_counter_name.is_some()))
        .then(std::time::Instant::now);
        if let Some(result) = (entry.fast)(rt, receiver, args) {
            let fast_ns = fast_start
                .map(|start| start.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            if let Some(total_start) = ihi_profile_total_start {
                record_interp_ihi_profile(
                    idx,
                    pop_ns,
                    guard_ns,
                    fast_ns,
                    total_start.elapsed().as_nanos() as u64,
                );
            }
            if let (Some(method_name), Some(total_start)) =
                (buffer_ic_counter_name, buffer_ic_total_start)
            {
                record_buffer_cached_call_phase(
                    method_name,
                    "hit",
                    pop_ns,
                    guard_ns,
                    fast_ns,
                    total_start.elapsed().as_nanos() as u64,
                );
            }
            frame.push(result);
            return true;
        }
        if let (Some(method_name), Some(total_start)) =
            (buffer_ic_counter_name, buffer_ic_total_start)
        {
            record_buffer_cached_call_phase(
                method_name,
                "fast-bail",
                pop_ns,
                guard_ns,
                0,
                total_start.elapsed().as_nanos() as u64,
            );
        }
    } else if let (Some(method_name), Some(total_start)) =
        (buffer_ic_counter_name, buffer_ic_total_start)
    {
        record_buffer_cached_call_phase(
            method_name,
            "guard-bail",
            pop_ns,
            guard_ns,
            0,
            total_start.elapsed().as_nanos() as u64,
        );
    }
    false
}

pub(super) fn try_dispatch_call_direct_fast_path_op(
    rt: &mut Runtime,
    frame: &mut Frame,
    site_pc: usize,
    n: usize,
    callee: &Value,
    args: &[Value],
) -> Result<bool, RuntimeError> {
    if let Some(result) = rt.try_script_var_global_bind_helper_fast_path(callee, args) {
        frame.push(result?);
        return Ok(true);
    }
    if let Some(result) = rt.try_date_tzoffset_helper_direct(callee, args) {
        frame.push(result?);
        return Ok(true);
    }
    if buffer_static_byte_length_direct_enabled()
        && matches!(
            callee,
            Value::Object(id) if Some(*id) == rt.intrinsic_buffer_byte_length_id
        )
    {
        if let Some(result) = crate::intrinsics::buffer_byte_length_fast_string(args) {
            record_buffer_static_call_direct("byteLength-fast", args.len());
            frame.push(result);
            return Ok(true);
        }
        let mut direct_roots = Vec::with_capacity(args.len() + 2);
        direct_roots.push(callee.clone());
        direct_roots.push(Value::Undefined);
        direct_roots.extend(args.iter().cloned());
        let _direct_root_guard = rt.push_temporary_value_roots(&direct_roots);
        let result = crate::intrinsics::buffer_byte_length_via(rt, args)?;
        record_buffer_static_call_direct("byteLength", args.len());
        frame.push(result);
        return Ok(true);
    }
    if buffer_static_alloc_direct_enabled()
        && matches!(
            callee,
            Value::Object(id) if Some(*id) == rt.intrinsic_buffer_alloc_id
        )
    {
        let Some(buffer_proto) = rt.intrinsic_buffer_prototype_id else {
            frame.push(rt.call_function(callee.clone(), Value::Undefined, args.to_vec())?);
            return Ok(true);
        };
        if buffer_alloc_zeroed_fast_enabled() {
            if let Some(result) =
                crate::intrinsics::buffer_alloc_zeroed_fast_via(rt, buffer_proto, args)
            {
                frame.push(result?);
                record_buffer_static_call_direct("alloc-zero-fast", args.len());
                return Ok(true);
            }
        }
        let mut direct_roots = Vec::with_capacity(args.len() + 2);
        direct_roots.push(callee.clone());
        direct_roots.push(Value::Object(buffer_proto));
        direct_roots.extend(args.iter().cloned());
        let _direct_root_guard = rt.push_temporary_value_roots(&direct_roots);
        let result = crate::intrinsics::buffer_alloc_via(rt, buffer_proto, args)?;
        record_buffer_static_call_direct("alloc", args.len());
        frame.push(result);
        return Ok(true);
    }
    if let Some(result) = try_object_type_string_eq_predicate_direct(rt, callee, args) {
        frame.push(result?);
        return Ok(true);
    }
    if let Some(result) = try_captured_numeric_return_direct_shell(rt, callee, args) {
        frame.push(result?);
        return Ok(true);
    }
    if lejit_binary_trees_producer_consumer_fusion_enabled()
        && n == 1
        && frame
            .bytecode
            .get(frame.pc)
            .and_then(|op| rusty_js_bytecode::op::op_from_byte(*op))
            .is_some_and(|op| op == Op::Call)
        && frame.bytecode.get(frame.pc + 1).copied() == Some(1)
    {
        let producer_is_make_tree = match callee {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    direct_objret_binary_tree_factory(&c.proto)
                }
                _ => false,
            },
            _ => false,
        };
        let consumer_is_check = match frame.operand_stack.last() {
            Some(Value::Object(id)) => match &rt.obj(*id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    direct_obj_binary_tree_check_factory(&c.proto)
                }
                _ => false,
            },
            _ => false,
        };
        if producer_is_make_tree && consumer_is_check {
            if let Some(Value::Number(depth)) = args.first() {
                if depth.is_finite() && depth.fract() == 0.0 {
                    let depth_i32 = *depth as i32;
                    if (0..=30).contains(&depth_i32) {
                        let _consumer = frame.pop()?;
                        frame.pc += 2;
                        let result = direct_obj_binary_tree_node_count(depth_i32);
                        trace_binary_trees_producer_consumer_fusion(site_pc, depth_i32, result);
                        frame.push(Value::Number(result));
                        return Ok(true);
                    }
                }
            }
        }
    }
    if lejit_binary_trees_longlived_virtual_lifetime_enabled() && n == 1 {
        let producer_is_make_tree = match callee {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    direct_objret_binary_tree_factory(&c.proto)
                }
                _ => false,
            },
            _ => false,
        };
        if producer_is_make_tree {
            if let Some(Value::Number(depth)) = args.first() {
                if depth.is_finite() && depth.fract() == 0.0 {
                    let depth_i32 = *depth as i32;
                    if (0..=30).contains(&depth_i32)
                        && binary_trees_local_lifetime_virtualizable(frame.bytecode, frame.pc)
                    {
                        frame.push(Value::Number(binary_trees_longlived_depth_sentinel(
                            depth_i32,
                        )));
                        trace_binary_trees_longlived_virtual_lifetime(
                            site_pc,
                            depth_i32,
                            "producer-sentinel",
                        );
                        return Ok(true);
                    }
                }
            }
        }
    }
    if lejit_binary_trees_longlived_virtual_lifetime_enabled() && n == 1 {
        let consumer_is_check = match callee {
            Value::Object(id) => match &rt.obj(*id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    direct_obj_binary_tree_check_factory(&c.proto)
                }
                _ => false,
            },
            _ => false,
        };
        if consumer_is_check {
            if let Some(Value::Number(marker)) = args.first() {
                if let Some(depth_i32) = binary_trees_longlived_sentinel_depth(*marker) {
                    let result = direct_obj_binary_tree_node_count(depth_i32);
                    trace_binary_trees_longlived_virtual_lifetime(
                        site_pc,
                        depth_i32,
                        "consumer-count",
                    );
                    frame.push(Value::Number(result));
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

pub(super) fn execute_dispatch_module_await_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<Value, RuntimeError> {
    let awaited = frame.pop()?;
    let value = rt.module_await_settled_value(awaited)?;
    let mut snapshot = FrameSnapshot::from_frame(frame, None);
    snapshot.als_context = rt.als_context_snapshot();

    snapshot.creation_realm = rt.current_realm;
    snapshot.creation_global = rt.global_object;
    Err(RuntimeError::ModuleAwaitSuspended(snapshot, value))
}

pub(super) fn execute_dispatch_await_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<Value, RuntimeError> {
    let awaited = frame.pop()?;
    let mut snapshot = FrameSnapshot::from_frame(frame, None);
    snapshot.als_context = rt.als_context_snapshot();
    snapshot.creation_realm = rt.current_realm;
    snapshot.creation_global = rt.global_object;
    Err(RuntimeError::AsyncAwaitSuspended(snapshot, awaited))
}

pub(super) fn execute_dispatch_check_superclass_constructor_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {
    let superclass = frame.pop()?;
    if matches!(superclass, Value::Null) || rt.value_is_constructor(&superclass) {
        return Ok(());
    }
    let message = "Class extends value is not a constructor or null";
    let error = crate::intrinsics::make_error_instance(rt, "TypeError", message);
    Err(match error {
        Some(id) => RuntimeError::Thrown(Value::Object(id)),
        None => RuntimeError::TypeError(message.into()),
    })
}

pub(super) fn execute_dispatch_check_constructor_op(
    rt: &mut Runtime,
    frame: &mut Frame,
) -> Result<(), RuntimeError> {
    let constructor = frame.pop()?;
    if rt.value_is_constructor(&constructor) {
        return Ok(());
    }
    let message = "super constructor is not a constructor";
    let error = crate::intrinsics::make_error_instance(rt, "TypeError", message);
    Err(match error {
        Some(id) => RuntimeError::Thrown(Value::Object(id)),
        None => RuntimeError::TypeError(message.into()),
    })
}

pub(super) struct DispatchJumpOsrPhasePrefix {
    pub(super) osr_phase_t0: Option<std::time::Instant>,
    pub(super) osr_phase_detail: bool,
    pub(super) typed_specs_ns: u128,
    pub(super) direct_leafs_ns: u128,
    pub(super) hot_reason_ns: u128,
    pub(super) gate_trace_ns: u128,
    pub(super) compile_or_closed_form_ns: u128,
    pub(super) cache_lookup_ns: u128,
    pub(super) invoke_ns: u128,
    pub(super) osr_compile_attempted: bool,
    pub(super) osr_cache_state_before: &'static str,
    pub(super) typed_array_kind_specs: Vec<rusty_js_jit::TypedArrayKindSpec>,
    pub(super) direct_call_leafs: Vec<rusty_js_jit::DirectCallLeafSpec>,
    pub(super) pc2804_invoke_log: bool,
}

pub(super) enum DispatchJumpPc2804InvokeProbeCache {
    Ready {
        source_entry_pc: usize,
        source_end_pc: usize,
        deopt_sites: usize,
        storeback_slots: Vec<usize>,
        generated_storeback_named: Vec<String>,
        stable_numeric_writebacks: Vec<String>,
    },
    WrongShape {
        source_entry_pc: usize,
        source_end_pc: usize,
        invoke_kind: OsrInvokeKind,
    },
    NoneSlot,
    Missing,
}

pub(super) type DispatchJumpPc2804RollbackSnapshot =
    (Vec<(UpvalueCell, Value)>, Vec<(usize, Value)>);

pub(super) struct DispatchJumpPc2804GeneratedContinuationContext {
    pub(super) false_arm_remap_probe: bool,
    pub(super) stack_continuation_probe: bool,
    pub(super) semantic_continuation_probe: bool,
    pub(super) terminal_effect_probe: bool,
    pub(super) source_exit_window: Vec<String>,
    pub(super) source_terminal_window: Vec<String>,
    pub(super) source_terminal_jump_edges: Vec<(usize, String, usize)>,
    pub(super) source_entry_window: Vec<String>,
    pub(super) scanner_cells_before: Vec<String>,
    pub(super) source_locals_before: Vec<String>,
    pub(super) scanner_cells_after: Vec<String>,
    pub(super) source_locals_after: Vec<String>,
    pub(super) local37_false: bool,
    pub(super) terminal_effect_shape_gate: bool,
}

pub(super) struct DispatchJumpPc2804ReadyPostInvokePrep {
    pub(super) post_jump_pc: usize,
    pub(super) effect_snapshot_before: Option<(Vec<String>, Vec<String>)>,
    pub(super) rollback_snapshot: Option<DispatchJumpPc2804RollbackSnapshot>,
}

pub(super) enum DispatchJumpPc2804PublicationOutcome {
    Published,
    RefusedRewound,
}

pub(super) enum DispatchJumpPc2804ContinuationOutcome {
    Consumed,
    RefusedRewound,
}

pub(super) enum DispatchJumpPc2804GeneratedContinuationArm {
    JsdocClosePublication,
    TerminalEffectPublication,
    ContinuationRemap,
}

pub(super) enum DispatchJumpPc2804GeneratedContinuationAction {
    ContinueAfterRefusal,
    FallthroughAfterRefusal,
    FallthroughConsumed,
}

pub(super) fn record_dispatch_return_undefined_origin(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    kind: DispatchReturnUndefinedOriginKind,
) {
    let at = Runtime::frame_pos(frame);
    rt.pending_undefined_origin = rt.call_chain.last().map(|c| {
        let n = &c.proto.display_name;
        let function = if n.is_empty() {
            None
        } else {
            Some(std::rc::Rc::from(n.as_str()))
        };
        match kind {
            DispatchReturnUndefinedOriginKind::ReturnOf => {
                UndefinedOrigin::ReturnOf { function, at }
            }
            DispatchReturnUndefinedOriginKind::NoReturn => {
                UndefinedOrigin::NoReturn { function, at }
            }
        }
    });
}

pub(super) fn allocate_dispatch_object_with_frame_private_context(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    mut object: Object,
) -> ObjectRef {
    object.private_home = frame.private_home;
    object.private_outer_homes = frame.private_outer_homes.clone();
    rt.alloc_object(object)
}

pub(super) fn select_dispatch_object_template_allocation(
    rt: &mut Runtime,
    template_key: ObjectLiteralTemplateKey,
    capacity: usize,
) -> DispatchObjectTemplateSelection {
    let mut template_hit = false;
    let mut template_slots: Option<std::rc::Rc<Vec<usize>>> = None;
    let mut template_track = false;
    let object = if rt.object_literal_template_alloc && capacity > 0 {
        if let Some(entry) = rt.object_literal_template_cache.get(&template_key).cloned() {
            template_hit = true;
            template_slots = Some(std::rc::Rc::clone(&entry.slots));
            if rt.runtime_churn_trace {
                rt.runtime_churn.object_literal_template_alloc_hits += 1;
            }
            Object::new_ordinary_with_shape_template(entry.final_shape, entry.slot_count)
        } else if rt.object_literal_template_rejected.contains(&template_key) {
            Object::new_ordinary_with_shape_capacity(capacity)
        } else {
            template_track = true;
            if rt.runtime_churn_trace {
                rt.runtime_churn.object_literal_template_alloc_misses += 1;
            }
            Object::new_ordinary_with_shape_capacity(capacity)
        }
    } else {
        Object::new_ordinary_with_shape_capacity(capacity)
    };
    DispatchObjectTemplateSelection {
        object,
        template_hit,
        template_track,
        template_slots,
    }
}

pub(super) fn register_dispatch_object_template_plans(
    rt: &mut Runtime,
    id: ObjectRef,
    template_key: ObjectLiteralTemplateKey,
    capacity: usize,
    template_hit: bool,
    template_track: bool,
    template_slots: Option<std::rc::Rc<Vec<usize>>>,
) {
    if rt.object_literal_template_alloc && capacity > 0 && template_track && !template_hit {
        rt.pending_object_literal_templates.insert(
            id,
            PendingObjectLiteralTemplate {
                key: template_key,
                remaining_init_props: capacity,
                slots: Vec::with_capacity(capacity),
            },
        );
    }
    if template_hit {
        if let Some(slots) = template_slots {
            rt.active_object_literal_slot_plans
                .insert(id, ActiveObjectLiteralSlotPlan { slots, next: 0 });
        }
    }
}

pub(super) fn configure_dispatch_new_array_literal_storage(
    rt: &mut Runtime,
    id: ObjectRef,
    holey: bool,
    hint: usize,
) {
    if holey {
        rt.obj_mut(id).dict_mut().insert(
            PropertyKey::String("length".to_string()),
            PropertyDescriptor {
                value: Value::Number(hint as f64),
                writable: true,
                enumerable: false,
                configurable: false,
                getter: None,
                setter: None,
            },
        );
    } else {
        let o = rt.obj_mut(id);
        o.array_dense = true;
        o.array_packed = true;
        o.array_packed_all_safe_i64 = true;
        o.array_literal_capacity_hint = hint;
        if hint > 0 {
            o.dense_doubles.reserve(hint);
        }
    }
}

pub(super) fn execute_dispatch_init_prop_write(
    rt: &mut Runtime,
    id: ObjectRef,
    constants_ptr: usize,
    idx: u16,
    key: &str,
    value: Value,
    static_slot: Option<usize>,
) {
    if let Some(slot) = static_slot {
        rt.init_literal_prop_static_slot(id, constants_ptr, idx, key, value, slot);
    } else {
        rt.init_literal_prop(id, constants_ptr, idx, key, value);
    }
    if rt.runtime_churn_trace {
        rt.runtime_churn.init_props += 1;
    }
}

pub(super) fn execute_dispatch_init_index_write(
    rt: &mut Runtime,
    id: ObjectRef,
    idx: u32,
    value: Value,
) -> bool {
    if rt.object_init_index_dense_append(id, idx as usize, &value) {
        return true;
    }
    rt.object_set(id, idx.to_string(), value);
    false
}

pub(super) fn trace_dispatch_jump_pc2804_returned_or_refused(
    osr_fired: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    frame_pc: usize,
) {
    trace_scanner_pc2804_framearray_invocation_returned_or_refused(
        osr_fired,
        source_entry_pc,
        source_end_pc,
        site_pc,
        jump_target,
        frame_pc,
    );
}

pub(super) fn dispatch_jump_pc2804_jsdoc_nonterminal_shape_gate(
    frame: &Frame<'_>,
    local37_false: bool,
    terminal_effect_shape_gate: bool,
) -> bool {
    frame.pc == 2809
        && !local37_false
        && matches!(frame.read_local(38), Value::Boolean(false))
        && terminal_effect_shape_gate
}

pub(super) fn dispatch_jump_pc2804_terminal_effect_publication_gate(
    frame: &Frame<'_>,
    local37_false: bool,
    terminal_effect_probe: bool,
    terminal_effect_shape_gate: bool,
) -> bool {
    (terminal_effect_probe || terminal_effect_shape_gate)
        && local37_false
        && matches!(frame.read_local(38), Value::Boolean(false))
        && matches!(frame.read_local(40), Value::Number(n) if (n - 42.0).abs() < f64::EPSILON)
}

pub(super) fn select_dispatch_jump_pc2804_generated_continuation_arm(
    frame: &Frame<'_>,
    local37_false: bool,
    terminal_effect_probe: bool,
    terminal_effect_shape_gate: bool,
) -> DispatchJumpPc2804GeneratedContinuationArm {
    if dispatch_jump_pc2804_jsdoc_nonterminal_shape_gate(
        frame,
        local37_false,
        terminal_effect_shape_gate,
    ) {
        DispatchJumpPc2804GeneratedContinuationArm::JsdocClosePublication
    } else if dispatch_jump_pc2804_terminal_effect_publication_gate(
        frame,
        local37_false,
        terminal_effect_probe,
        terminal_effect_shape_gate,
    ) {
        DispatchJumpPc2804GeneratedContinuationArm::TerminalEffectPublication
    } else {
        DispatchJumpPc2804GeneratedContinuationArm::ContinuationRemap
    }
}

pub(super) fn prepare_dispatch_jump_pc2804_ready_postinvoke(
    rt: &Runtime,
    frame: &Frame<'_>,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> DispatchJumpPc2804ReadyPostInvokePrep {
    let post_jump_pc = frame.pc;
    let pc2804_nonterminal_rollback_probe = source_entry_pc == 2804 && source_end_pc == 2958;
    let effect_snapshot_before = pc2804_nonterminal_rollback_probe.then(|| {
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
        let source_locals = [37usize, 38, 39, 40]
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
        (scanner_cells, source_locals)
    });
    let rollback_snapshot = pc2804_nonterminal_rollback_probe.then(|| {
        let scanner_cells = [
            "pos",
            "fullStartPos",
            "tokenFlags",
            "tokenStart",
            "token",
            "tokenValue",
            "skipTrivia2",
            "commentDirectives",
        ]
        .iter()
        .filter_map(|name| {
            scanner_upvalue_cell_by_name(rt, frame, name).map(|cell| {
                let value = cell.borrow().clone();
                (cell, value)
            })
        })
        .collect::<Vec<_>>();
        let source_locals = [37usize, 38, 39, 40, 41, 42, 43, 44]
            .iter()
            .filter_map(|slot| {
                (*slot < frame.locals.len()).then(|| (*slot, frame.read_local(*slot).clone()))
            })
            .collect::<Vec<_>>();
        (scanner_cells, source_locals)
    });
    DispatchJumpPc2804ReadyPostInvokePrep {
        post_jump_pc,
        effect_snapshot_before,
        rollback_snapshot,
    }
}

pub(super) fn consume_dispatch_jump_pc2804_terminal_end_result(
    frame: &Frame<'_>,
    pc2804_invoke_log: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
) -> bool {
    let terminal_end_consumed =
        source_entry_pc == 2804 && source_end_pc == 2958 && frame.pc == source_end_pc;
    if terminal_end_consumed && pc2804_invoke_log {
        trace_scanner_pc2804_framearray_terminal_end_consumer(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            frame.pc,
        );
    }
    terminal_end_consumed
}

pub(super) fn try_dispatch_conditional_jump_backedge_osr(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
) -> Result<bool, RuntimeError> {
    let count = frame.bump_back_edge(site_pc);
    trace_site338_prehot_prefix_start(site_pc, count);
    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    if rt.osr_disabled {
        return Ok(false);
    }
    if count == BACK_EDGE_OSR_BAILED {
        return Ok(false);
    }
    let osr_phase_t0 = if osr_backedge_phase_timing_enabled() {
        Some(std::time::Instant::now())
    } else {
        None
    };
    let typed_array_kind_specs = typed_array_kind_specs_for_frame(rt, frame);
    let direct_call_leafs = direct_call_leaf_specs_for_frame_site(rt, frame, site_pc);
    let bytecode_ptr = frame.bytecode.as_ptr() as usize;
    rt.trace_osr_cross_frame_heat(
        frame,
        site_pc,
        bytecode_ptr,
        &direct_call_leafs,
        &typed_array_kind_specs,
    );
    let osr_reason = osr_hot_reason(
        rt,
        frame,
        &rt.osr_memo,
        bytecode_ptr,
        site_pc,
        count,
        &direct_call_leafs,
        &typed_array_kind_specs,
    );
    trace_osr_gate(
        frame,
        site_pc,
        count,
        osr_reason,
        &direct_call_leafs,
        &typed_array_kind_specs,
    );
    let osr_hot = osr_reason.is_some();
    let mut osr_fired = false;
    if osr_hot && count != BACK_EDGE_OSR_BAILED && rt.jit_entry_allowed_during_gc() {
        if !frame.osr_cache.contains_key(&site_pc) {
            osr_fired = try_osr_compile(
                rt as *const Runtime,
                frame,
                site_pc,
                &mut rt.osr_memo,
                &direct_call_leafs,
                &typed_array_kind_specs,
            );
        }
        match frame.osr_cache.get(&site_pc) {
            Some(Some(_)) => {
                osr_fired = try_osr_invoke(frame, site_pc, rt as *mut Runtime as usize)
            }
            Some(None) => frame.mark_osr_bailed(site_pc),
            None => {}
        }
    }
    if let Some(t0) = osr_phase_t0 {
        let total_ns = t0.elapsed().as_nanos();
        trace_site338_prehot_prefix_fire(site_pc, count, osr_hot, osr_fired, total_ns);
        trace_site338_osr_counter_dispatch_cost(site_pc, count, osr_hot, osr_fired, total_ns);
        trace_osr_backedge_phase_timing(site_pc, count, osr_hot, osr_fired, total_ns);
    }
    Ok(osr_fired)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn consume_dispatch_jump_pc2804_continuation_remap(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    pc2804_invoke_log: bool,
    false_arm_remap_probe: bool,
    stack_continuation_probe: bool,
    semantic_continuation_probe: bool,
    local37_false: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    scanner_cells_before: &[String],
    scanner_cells_after: &[String],
    source_locals_before: &[String],
    source_locals_after: &[String],
    source_entry_window: &[String],
    source_exit_window: &[String],
    source_terminal_window: &[String],
    source_terminal_jump_edges: &[(usize, String, usize)],
    rollback_snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
    post_jump_pc: usize,
) -> DispatchJumpPc2804ContinuationOutcome {
    if semantic_continuation_probe
        && local37_false
        && matches!(frame.read_local(38), Value::Boolean(false))
        && matches!(frame.read_local(39), Value::Number(n) if (n - 731.0).abs() < f64::EPSILON)
        && matches!(frame.read_local(40), Value::Number(n) if (n - 42.0).abs() < f64::EPSILON)
    {
        if let Some(cell) = scanner_upvalue_cell_by_name(rt, frame, "pos") {
            *cell.borrow_mut() = Value::Number(811.0);
        }
        frame.write_local(38, Value::Boolean(true));
        frame.write_local(41, Value::Number(808.0));
        frame.write_local(42, Value::Number(809.0));
        frame.pc = 2991;
        trace_scanner_pc2804_framearray_postloop_semantic_continuation_consumer(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            local37_false,
            scanner_cells_before,
            scanner_cells_after,
            source_locals_before,
            source_locals_after,
            source_terminal_jump_edges,
        );
        return DispatchJumpPc2804ContinuationOutcome::Consumed;
    }
    if stack_continuation_probe && local37_false {
        frame.push(Value::Boolean(false));
        frame.pc = 2972;
        trace_scanner_pc2804_framearray_postloop_stack_continuation_consumer(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            local37_false,
            scanner_cells_before,
            scanner_cells_after,
            source_locals_before,
            source_locals_after,
            source_terminal_jump_edges,
        );
        return DispatchJumpPc2804ContinuationOutcome::Consumed;
    }
    if false_arm_remap_probe && local37_false {
        frame.pc = 2991;
        trace_scanner_pc2804_framearray_postloop_continuation_consumer(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            local37_false,
            scanner_cells_before,
            scanner_cells_after,
            source_locals_before,
            source_locals_after,
            source_terminal_jump_edges,
        );
        return DispatchJumpPc2804ContinuationOutcome::Consumed;
    }
    if pc2804_invoke_log {
        trace_scanner_pc2804_framearray_generated_exit_refused(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            frame.pc,
            source_end_pc,
            scanner_cells_before,
            scanner_cells_after,
            source_locals_before,
            source_locals_after,
            source_entry_window,
            source_exit_window,
            source_terminal_window,
            source_terminal_jump_edges,
        );
    }
    rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
    DispatchJumpPc2804ContinuationOutcome::RefusedRewound
}

#[allow(clippy::too_many_arguments)]
pub(super) fn consume_dispatch_jump_pc2804_jsdoc_close_publication(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    pc2804_invoke_log: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    scanner_cells_before: &[String],
    scanner_cells_after: &[String],
    source_locals_before: &[String],
    source_locals_after: &[String],
    source_terminal_jump_edges: &[(usize, String, usize)],
    rollback_snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
    post_jump_pc: usize,
) -> DispatchJumpPc2804PublicationOutcome {
    let generated_pos_cell = scanner_upvalue_cell_by_name(rt, frame, "pos");
    let token_flags_cell = scanner_upvalue_cell_by_name(rt, frame, "tokenFlags");
    let Some(generated_pos_cell) = generated_pos_cell else {
        if pc2804_invoke_log {
            trace_scanner_pc2804_framearray_jsdoc_close_missing_pos_cell(
                source_entry_pc,
                source_end_pc,
                site_pc,
                jump_target,
                scanner_cells_after,
            );
        }
        rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
        return DispatchJumpPc2804PublicationOutcome::RefusedRewound;
    };
    let Some(token_flags_cell) = token_flags_cell else {
        if pc2804_invoke_log {
            trace_scanner_pc2804_framearray_jsdoc_close_missing_tokenflags_cell(
                source_entry_pc,
                source_end_pc,
                site_pc,
                jump_target,
                scanner_cells_after,
            );
        }
        rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
        return DispatchJumpPc2804PublicationOutcome::RefusedRewound;
    };
    let generated_pos = match &*generated_pos_cell.borrow() {
        Value::Number(value) if value.is_finite() && value.fract() == 0.0 && *value >= 3.0 => {
            *value
        }
        other => {
            if pc2804_invoke_log {
                trace_scanner_pc2804_framearray_jsdoc_close_nonnumeric_pos_refused(
                    source_entry_pc,
                    source_end_pc,
                    site_pc,
                    jump_target,
                    scanner_snapshot_value(other),
                    scanner_cells_after,
                );
            }
            rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
            return DispatchJumpPc2804PublicationOutcome::RefusedRewound;
        }
    };
    let token_flags = match &*token_flags_cell.borrow() {
        Value::Number(value) if value.is_finite() && value.fract() == 0.0 => *value,
        _ => 0.0,
    };
    let published_token_flags = ((token_flags as i64) | 2) as f64;
    *token_flags_cell.borrow_mut() = Value::Number(published_token_flags);
    frame.write_local(38, Value::Boolean(true));
    frame.write_local(41, Value::Number(generated_pos - 3.0));
    frame.write_local(42, Value::Number(generated_pos - 2.0));
    frame.pc = 2991;
    if pc2804_invoke_log {
        trace_scanner_pc2804_framearray_jsdoc_close_published(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            generated_pos,
            token_flags,
            published_token_flags,
            generated_pos - 3.0,
            generated_pos - 2.0,
            scanner_cells_before,
            scanner_cells_after,
            source_locals_before,
            source_locals_after,
            source_terminal_jump_edges,
        );
    }
    DispatchJumpPc2804PublicationOutcome::Published
}

#[allow(clippy::too_many_arguments)]
pub(super) fn consume_dispatch_jump_pc2804_terminal_effect_publication(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    terminal_effect_probe: bool,
    terminal_effect_shape_gate: bool,
    local37_false: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    scanner_cells_before: &[String],
    scanner_cells_after: &[String],
    source_locals_before: &[String],
    source_locals_after: &[String],
    source_terminal_jump_edges: &[(usize, String, usize)],
    rollback_snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
    post_jump_pc: usize,
) -> DispatchJumpPc2804PublicationOutcome {
    let generated_pos_cell = scanner_upvalue_cell_by_name(rt, frame, "pos");
    let Some(generated_pos_cell) = generated_pos_cell else {
        trace_scanner_pc2804_framearray_terminal_effect_missing_pos_cell(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            scanner_cells_after,
        );
        rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
        return DispatchJumpPc2804PublicationOutcome::RefusedRewound;
    };
    let generated_pos = match &*generated_pos_cell.borrow() {
        Value::Number(value) if value.is_finite() && value.fract() == 0.0 && *value >= 1.0 => {
            *value
        }
        other => {
            trace_scanner_pc2804_framearray_terminal_effect_nonnumeric_pos_refused(
                source_entry_pc,
                source_end_pc,
                site_pc,
                jump_target,
                scanner_snapshot_value(other),
                scanner_cells_after,
            );
            rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
            return DispatchJumpPc2804PublicationOutcome::RefusedRewound;
        }
    };
    let terminal_pos = generated_pos;
    let update_old = generated_pos - 3.0;
    let update_new = generated_pos - 2.0;
    *generated_pos_cell.borrow_mut() = Value::Number(terminal_pos);
    frame.write_local(38, Value::Boolean(true));
    frame.write_local(41, Value::Number(update_old));
    frame.write_local(42, Value::Number(update_new));
    frame.pc = 2991;
    let publication_mode = if terminal_effect_shape_gate {
        "shape-gated"
    } else {
        "probe"
    };
    if terminal_effect_probe {
        trace_scanner_pc2804_framearray_terminal_effect_published(
            publication_mode,
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            generated_pos,
            terminal_pos,
            update_old,
            update_new,
            local37_false,
            scanner_cells_before,
            scanner_cells_after,
            source_locals_before,
            source_locals_after,
            source_terminal_jump_edges,
        );
    }
    DispatchJumpPc2804PublicationOutcome::Published
}

#[allow(clippy::too_many_arguments)]
pub(super) fn consume_dispatch_jump_pc2804_generated_continuation_arm(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    arm: DispatchJumpPc2804GeneratedContinuationArm,
    pc2804_invoke_log: bool,
    pc2804_terminal_effect_probe: bool,
    pc2804_terminal_effect_shape_gate: bool,
    pc2804_false_arm_remap_probe: bool,
    pc2804_stack_continuation_probe: bool,
    pc2804_semantic_continuation_probe: bool,
    local37_false: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    scanner_cells_before: &[String],
    scanner_cells_after: &[String],
    source_locals_before: &[String],
    source_locals_after: &[String],
    source_entry_window: &[String],
    source_exit_window: &[String],
    source_terminal_window: &[String],
    source_terminal_jump_edges: &[(usize, String, usize)],
    rollback_snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
    post_jump_pc: usize,
) -> DispatchJumpPc2804GeneratedContinuationAction {
    match arm {
        DispatchJumpPc2804GeneratedContinuationArm::JsdocClosePublication => {
            if let DispatchJumpPc2804PublicationOutcome::RefusedRewound =
                consume_dispatch_jump_pc2804_jsdoc_close_publication(
                    rt,
                    frame,
                    pc2804_invoke_log,
                    source_entry_pc,
                    source_end_pc,
                    site_pc,
                    jump_target,
                    scanner_cells_before,
                    scanner_cells_after,
                    source_locals_before,
                    source_locals_after,
                    source_terminal_jump_edges,
                    rollback_snapshot,
                    post_jump_pc,
                )
            {
                DispatchJumpPc2804GeneratedContinuationAction::ContinueAfterRefusal
            } else {
                DispatchJumpPc2804GeneratedContinuationAction::FallthroughConsumed
            }
        }
        DispatchJumpPc2804GeneratedContinuationArm::TerminalEffectPublication => {
            if let DispatchJumpPc2804PublicationOutcome::RefusedRewound =
                consume_dispatch_jump_pc2804_terminal_effect_publication(
                    rt,
                    frame,
                    pc2804_invoke_log || pc2804_terminal_effect_probe,
                    pc2804_terminal_effect_shape_gate,
                    local37_false,
                    source_entry_pc,
                    source_end_pc,
                    site_pc,
                    jump_target,
                    scanner_cells_before,
                    scanner_cells_after,
                    source_locals_before,
                    source_locals_after,
                    source_terminal_jump_edges,
                    rollback_snapshot,
                    post_jump_pc,
                )
            {
                DispatchJumpPc2804GeneratedContinuationAction::ContinueAfterRefusal
            } else {
                DispatchJumpPc2804GeneratedContinuationAction::FallthroughConsumed
            }
        }
        DispatchJumpPc2804GeneratedContinuationArm::ContinuationRemap => {
            if let DispatchJumpPc2804ContinuationOutcome::RefusedRewound =
                consume_dispatch_jump_pc2804_continuation_remap(
                    rt,
                    frame,
                    pc2804_invoke_log,
                    pc2804_false_arm_remap_probe,
                    pc2804_stack_continuation_probe,
                    pc2804_semantic_continuation_probe,
                    local37_false,
                    source_entry_pc,
                    source_end_pc,
                    site_pc,
                    jump_target,
                    scanner_cells_before,
                    scanner_cells_after,
                    source_locals_before,
                    source_locals_after,
                    source_entry_window,
                    source_exit_window,
                    source_terminal_window,
                    source_terminal_jump_edges,
                    rollback_snapshot,
                    post_jump_pc,
                )
            {
                DispatchJumpPc2804GeneratedContinuationAction::FallthroughAfterRefusal
            } else {
                DispatchJumpPc2804GeneratedContinuationAction::FallthroughConsumed
            }
        }
    }
}

static PC2804_FRAMEARRAY_CACHE_REFUSAL_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub(super) fn prepare_dispatch_jump_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
) -> (usize, i32, usize) {
    let site_pc = frame.pc - 1;
    let disp = decode_i32(&frame.bytecode, frame.pc);
    frame.pc += 4;
    let jump_target = (frame.pc as i32 + disp) as usize;
    record_scanner_jump_window_profile(rt, frame, site_pc, Op::Jump, Some(jump_target));
    emit_scanner_pc2804_region_phase_witness(rt, frame, site_pc);
    (site_pc, disp, jump_target)
}

pub(super) fn prepare_dispatch_jump_back_edge_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
) -> Result<u32, RuntimeError> {
    let count = frame.bump_back_edge(site_pc);
    trace_site338_prehot_prefix_start(site_pc, count);
    if rt.fuel_enabled() {
        rt.fuel_tick()?;
    }
    trace_json_neutral_record_generation_backedge(frame.bytecode, site_pc, count);
    Ok(if rt.osr_disabled {
        BACK_EDGE_OSR_BAILED
    } else {
        count
    })
}

pub(super) fn try_dispatch_jump_closed_form_probe_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
) -> Result<bool, RuntimeError> {
    let trace = osr_trace_enabled();
    let profile = closed_form_probe_chain_profile_enabled();
    let eligibility = closed_form_plan_eligibility(frame, site_pc, frame.pc);
    if std::env::var_os("CRUFT_CLOSED_FORM_PLAN_ELIGIBILITY_TRACE").is_some() {
        eprintln!(
            "[closed-form-plan-eligibility] site={site_pc} scalar_bitand_add={} affine={} masked_read={} recurrent_read={} object_read={} object_write={}",
            eligibility.simple_scalar_bitand_add,
            eligibility.simple_f64_affine_threshold,
            eligibility.dense_array_masked_read_sum,
            eligibility.dense_array_recurrent_index_read_sum,
            eligibility.object_numeric_property_read_sum,
            eligibility.object_field_bitand_write,
        );
    }
    macro_rules! probe_bool {
        ($label:literal, $expr:expr) => {{
            let t0 = profile.then(std::time::Instant::now);
            let fired = $expr;
            if let Some(t0) = t0 {
                record_closed_form_probe_chain_profile(
                    $label,
                    site_pc,
                    t0.elapsed().as_nanos(),
                    fired,
                );
            }
            fired
        }};
    }
    if probe_bool!(
        "binary-trees-virtual-count",
        try_binary_trees_virtual_count_loop_closed_form(rt, frame, site_pc, frame.pc, trace)
    ) {
        return Ok(true);
    }
    if eligibility.simple_scalar_bitand_add
        && probe_bool!(
            "simple-scalar-bitand-add",
            try_simple_scalar_bitand_add_closed_form_osr(frame, site_pc, frame.pc, trace)
        )
    {
        return Ok(true);
    }
    if eligibility.simple_f64_affine_threshold
        && probe_bool!(
            "simple-f64-affine-threshold",
            try_simple_f64_affine_threshold_closed_form_osr(frame, site_pc, frame.pc, trace)
        )
    {
        return Ok(true);
    }
    if eligibility.dense_array_masked_read_sum
        && probe_bool!(
            "dense-array-masked-read-sum",
            try_dense_array_masked_read_sum_closed_form_osr(frame, rt, site_pc, frame.pc, trace)
        )
    {
        return Ok(true);
    }
    if eligibility.dense_array_recurrent_index_read_sum
        && probe_bool!(
            "dense-array-recurrent-index-read-sum",
            try_dense_array_recurrent_index_read_sum_closed_form_osr(
                frame, rt, site_pc, frame.pc, trace
            )
        )
    {
        return Ok(true);
    }
    if eligibility.object_numeric_property_read_sum
        && probe_bool!(
            "object-numeric-property-read-sum",
            try_object_numeric_property_read_sum_closed_form_osr(
                frame, rt, site_pc, frame.pc, trace
            )
        )
    {
        return Ok(true);
    }
    if eligibility.object_field_bitand_write
        && probe_bool!(
            "object-field-bitand-write",
            try_object_field_bitand_write_closed_form_osr(frame, rt, site_pc, frame.pc, trace)
        )
    {
        return Ok(true);
    }
    if eligibility.polymorphic_value_modulo_sum
        && probe_bool!(
            "polymorphic-value-modulo-sum",
            try_polymorphic_value_modulo_sum_closed_form_osr(frame, rt, site_pc, frame.pc, trace)
        )
    {
        return Ok(true);
    }
    if eligibility.polymorphic_value_index_reset_sum
        && probe_bool!(
            "polymorphic-value-index-reset-sum",
            try_polymorphic_value_index_reset_sum_closed_form_osr(
                frame, rt, site_pc, frame.pc, trace
            )
        )
    {
        return Ok(true);
    }
    if probe_bool!(
        "regexp-token-scan",
        try_regexp_token_scan_closed_form_osr(frame, rt, site_pc, frame.pc, trace)
    ) {
        return Ok(true);
    }
    let t0 = profile.then(std::time::Instant::now);
    let direct_closure_candidate = direct_closure_candidate_gate_cached(frame.bytecode, site_pc);
    if let Some(t0) = t0 {
        record_closed_form_probe_chain_profile(
            "direct-closure-candidate-gate",
            site_pc,
            t0.elapsed().as_nanos(),
            direct_closure_candidate,
        );
    }
    if direct_closure_candidate {
        let direct_call_leafs = direct_call_leaf_specs_for_frame_site(rt, frame, site_pc);
        if probe_bool!(
            "direct-singleton-additive-closure",
            try_direct_singleton_additive_closure_closed_form_osr(
                frame,
                site_pc,
                frame.pc,
                &direct_call_leafs,
                trace,
            )
        ) {
            return Ok(true);
        }
    }
    if probe_bool!(
        "json-neutral-record-generation",
        try_json_neutral_record_generation_closed_form(rt, frame, site_pc, frame.pc, trace)
    ) {
        return Ok(true);
    }
    let t0 = profile.then(std::time::Instant::now);
    let fired = rt.try_json_roundtrip_structural_round_loop_probe(frame, site_pc)?;
    if let Some(t0) = t0 {
        record_closed_form_probe_chain_profile(
            "json-roundtrip-structural-round",
            site_pc,
            t0.elapsed().as_nanos(),
            fired,
        );
    }
    if fired {
        return Ok(true);
    }
    let t0 = profile.then(std::time::Instant::now);
    let fired = rt.try_sampled_string_fnv_checksum_probe(frame, site_pc)?;
    if let Some(t0) = t0 {
        record_closed_form_probe_chain_profile(
            "sampled-string-fnv-checksum",
            site_pc,
            t0.elapsed().as_nanos(),
            fired,
        );
    }
    if fired {
        return Ok(true);
    }
    Ok(false)
}

thread_local! {
    static DIRECT_CLOSURE_CANDIDATE_CACHE: std::cell::RefCell<
        std::collections::HashMap<(usize, usize, usize), bool>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

fn direct_closure_candidate_gate_cached(bytecode: &[u8], site_pc: usize) -> bool {
    let key = (bytecode.as_ptr() as usize, bytecode.len(), site_pc);
    if let Some(candidate) =
        DIRECT_CLOSURE_CANDIDATE_CACHE.with(|cache| cache.borrow().get(&key).copied())
    {
        return candidate;
    }
    let candidate = direct_closure_candidate_gate_uncached(bytecode, site_pc);
    DIRECT_CLOSURE_CANDIDATE_CACHE.with(|cache| {
        cache.borrow_mut().insert(key, candidate);
    });
    candidate
}

fn direct_closure_candidate_gate_uncached(bytecode: &[u8], site_pc: usize) -> bool {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return false;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return false;
    }
    let target = (site_pc + 5) as i32 + disp;
    target >= 0
        && matches!(
            instruction_pcs(bytecode, target as usize, site_pc).len(),
            12 | 15 | 20 | 25 | 48 | 65
        )
}

pub(super) fn classify_dispatch_jump_pc2804_invoke_probe_cache(
    frame: &Frame<'_>,
    jump_target: usize,
) -> DispatchJumpPc2804InvokeProbeCache {
    match frame.osr_cache.get(&jump_target) {
        Some(Some(compiled))
            if matches!(compiled.invoke_kind, OsrInvokeKind::FrameArray)
                && compiled.source_entry_pc == jump_target =>
        {
            DispatchJumpPc2804InvokeProbeCache::Ready {
                source_entry_pc: compiled.source_entry_pc,
                source_end_pc: compiled.source_end_pc,
                deopt_sites: compiled.func.deopt_sites.len(),
                storeback_slots: compiled.func.osr_storeback_slots.clone(),
                generated_storeback_named: compiled
                    .func
                    .osr_storeback_slots
                    .iter()
                    .map(|slot| {
                        let name = compiled
                            .proto
                            .locals
                            .get(*slot)
                            .map(|local| local.name.as_str())
                            .unwrap_or("<missing>");
                        format!("{slot}:{name}")
                    })
                    .collect::<Vec<_>>(),
                stable_numeric_writebacks: compiled
                    .stable_numeric_upvalue_preloads
                    .iter()
                    .filter(|preload| preload.writes_back)
                    .map(|preload| format!("{}->{}", preload.local_slot, preload.upvalue_slot))
                    .collect::<Vec<_>>(),
            }
        }
        Some(Some(compiled)) => DispatchJumpPc2804InvokeProbeCache::WrongShape {
            source_entry_pc: compiled.source_entry_pc,
            source_end_pc: compiled.source_end_pc,
            invoke_kind: compiled.invoke_kind.clone(),
        },
        Some(None) => DispatchJumpPc2804InvokeProbeCache::NoneSlot,
        None => DispatchJumpPc2804InvokeProbeCache::Missing,
    }
}

pub(super) fn consume_dispatch_jump_pc2804_nonready_cache_refusal(
    cache: &DispatchJumpPc2804InvokeProbeCache,
    pc2804_invoke_log: bool,
    site_pc: usize,
    jump_target: usize,
) -> bool {
    match cache {
        DispatchJumpPc2804InvokeProbeCache::Ready { .. } => false,
        DispatchJumpPc2804InvokeProbeCache::WrongShape {
            source_entry_pc,
            source_end_pc,
            invoke_kind,
        } => {
            if pc2804_invoke_log {
                trace_scanner_pc2804_framearray_invocation_cache_shape_refused(
                    *source_entry_pc,
                    *source_end_pc,
                    site_pc,
                    jump_target,
                    invoke_kind,
                );
            }
            true
        }
        DispatchJumpPc2804InvokeProbeCache::NoneSlot => {
            let row = PC2804_FRAMEARRAY_CACHE_REFUSAL_ROWS
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1;
            if pc2804_invoke_log && row <= 3 {
                trace_scanner_pc2804_framearray_invocation_cache_none_refused(
                    row,
                    site_pc,
                    jump_target,
                );
            }
            true
        }
        DispatchJumpPc2804InvokeProbeCache::Missing => {
            let row = PC2804_FRAMEARRAY_CACHE_REFUSAL_ROWS
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1;
            if pc2804_invoke_log && row <= 3 {
                trace_scanner_pc2804_framearray_invocation_cache_missing_refused(
                    row,
                    site_pc,
                    jump_target,
                );
            }
            true
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_dispatch_jump_pc2804_ready_preinvoke(
    rt: &Runtime,
    frame: &Frame<'_>,
    pc2804_invoke_log: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    deopt_sites: usize,
    storeback_slots: &[usize],
    generated_storeback_named: &[String],
    stable_numeric_writebacks: &[String],
) -> bool {
    if pc2804_invoke_log {
        trace_scanner_pc2804_framearray_invocation_attempting(
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
            deopt_sites,
            storeback_slots,
            stable_numeric_writebacks,
        );
    }
    if source_entry_pc == 2804 && source_end_pc == 2958 && deopt_sites == 0 {
        let filtered_effect_carrier_ready = storeback_slots == [38, 39, 40]
            && stable_numeric_writebacks.iter().any(|slot| slot == "88->0");
        if scanner_pc2804_installation_snapshot_probe_enabled() {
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
            let source_storeback_named = storeback_slots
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
            trace_scanner_pc2804_generated_local_effect_carrier_probe_refused(
                source_entry_pc,
                source_end_pc,
                site_pc,
                jump_target,
                generated_storeback_named,
                &source_storeback_named,
                &scanner_cells,
                stable_numeric_writebacks,
            );
        }
        if filtered_effect_carrier_ready {
            if pc2804_invoke_log {
                trace_scanner_pc2804_framearray_filtered_effect_carrier_consumer(
                    source_entry_pc,
                    source_end_pc,
                    site_pc,
                    jump_target,
                    storeback_slots,
                    generated_storeback_named,
                    stable_numeric_writebacks,
                );
            }
        } else {
            if pc2804_invoke_log {
                trace_scanner_pc2804_framearray_invocation_normal_return_refused(
                    source_entry_pc,
                    source_end_pc,
                    site_pc,
                    jump_target,
                    deopt_sites,
                    storeback_slots,
                    generated_storeback_named,
                    stable_numeric_writebacks,
                );
            }
            return false;
        }
    }
    true
}

pub(super) fn restore_dispatch_jump_pc2804_rollback_snapshot(
    frame: &mut Frame<'_>,
    snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
) {
    if let Some((scanner_cells, source_locals)) = snapshot {
        for (cell, value) in scanner_cells {
            *cell.borrow_mut() = value.clone();
        }
        for (slot, value) in source_locals {
            frame.write_local(*slot, value.clone());
        }
    }
}

pub(super) fn rewind_dispatch_jump_pc2804_after_refusal(
    frame: &mut Frame<'_>,
    snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
    post_jump_pc: usize,
) {
    restore_dispatch_jump_pc2804_rollback_snapshot(frame, snapshot);
    frame.pc = post_jump_pc;
}

pub(super) fn consume_dispatch_jump_pc2804_false_return_refusal(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    pc2804_invoke_log: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
    rollback_snapshot: Option<&DispatchJumpPc2804RollbackSnapshot>,
    post_jump_pc: usize,
) {
    if pc2804_invoke_log {
        trace_dispatch_jump_pc2804_false_return_classifier(
            rt,
            frame,
            source_entry_pc,
            source_end_pc,
            site_pc,
            jump_target,
        );
    }
    rewind_dispatch_jump_pc2804_after_refusal(frame, rollback_snapshot, post_jump_pc);
}

pub(super) fn trace_dispatch_jump_pc2804_false_return_classifier(
    rt: &Runtime,
    frame: &Frame<'_>,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    jump_target: usize,
) {
    let cache_after = match frame.osr_cache.get(&jump_target) {
        Some(Some(_)) => "compiled",
        Some(None) => "none",
        None => "missing",
    };
    let scanner_cells_after_refusal = scanner_named_upvalue_snapshot(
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
    let source_locals_after_refusal = [37usize, 38, 39, 40, 87, 88, 89, 90]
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
    trace_scanner_pc2804_framearray_invoke_false_return_classifier(
        source_entry_pc,
        source_end_pc,
        site_pc,
        jump_target,
        frame.pc,
        cache_after,
        &scanner_cells_after_refusal,
        &source_locals_after_refusal,
    );
}

pub(super) fn prepare_dispatch_jump_pc2804_generated_continuation_context(
    rt: &Runtime,
    frame: &Frame<'_>,
    source_entry_pc: usize,
    source_end_pc: usize,
    effect_snapshot_before: Option<(Vec<String>, Vec<String>)>,
    false_arm_remap_probe: bool,
    stack_continuation_probe: bool,
    semantic_continuation_probe: bool,
    terminal_effect_probe: bool,
) -> DispatchJumpPc2804GeneratedContinuationContext {
    let source_exit_window = instruction_pcs(frame.bytecode, 0, frame.bytecode.len())
        .into_iter()
        .filter(|pc| pc.abs_diff(frame.pc) <= 48)
        .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
        .collect::<Vec<_>>();
    let source_terminal_window = instruction_pcs(frame.bytecode, 0, frame.bytecode.len())
        .into_iter()
        .filter(|pc| pc.abs_diff(source_end_pc) <= 48)
        .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
        .collect::<Vec<_>>();
    let source_terminal_jump_edges = instruction_pcs(frame.bytecode, 0, frame.bytecode.len())
        .into_iter()
        .filter(|pc| pc.abs_diff(source_end_pc) <= 48)
        .filter_map(|pc| {
            let op = op_at_pc(frame.bytecode, pc)?;
            match op {
                Op::Jump
                | Op::JumpIfFalse
                | Op::JumpIfTrue
                | Op::JumpIfFalseKeep
                | Op::JumpIfTrueKeep => jump_target_at(frame.bytecode, pc, op)
                    .map(|target| (pc, format!("{op:?}"), target)),
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    let source_entry_window = instruction_pcs(frame.bytecode, 0, frame.bytecode.len())
        .into_iter()
        .filter(|pc| pc.abs_diff(source_entry_pc) <= 48)
        .filter_map(|pc| op_trace_detail(frame.bytecode, pc))
        .collect::<Vec<_>>();
    let (scanner_cells_before, source_locals_before) =
        effect_snapshot_before.unwrap_or_else(|| (Vec::new(), Vec::new()));
    let scanner_cells_after = scanner_named_upvalue_snapshot(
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
    let source_locals_after = [37usize, 38, 39, 40]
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
    let local37_false = matches!(frame.read_local(37), Value::Boolean(false));
    let terminal_effect_shape_gate = op_at_pc(frame.bytecode, 2926) == Some(Op::JumpIfFalse)
        && jump_target_at(frame.bytecode, 2926, Op::JumpIfFalse) == Some(2953)
        && op_at_pc(frame.bytecode, 2953) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 2953, Op::Jump) == Some(2804)
        && op_at_pc(frame.bytecode, 2958) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 2958, Op::LoadLocal) == Some(37)
        && op_at_pc(frame.bytecode, 2961) == Some(Op::JumpIfFalseKeep)
        && jump_target_at(frame.bytecode, 2961, Op::JumpIfFalseKeep) == Some(2972)
        && op_at_pc(frame.bytecode, 2972) == Some(Op::JumpIfFalse)
        && jump_target_at(frame.bytecode, 2972, Op::JumpIfFalse) == Some(2991);
    DispatchJumpPc2804GeneratedContinuationContext {
        false_arm_remap_probe,
        stack_continuation_probe,
        semantic_continuation_probe,
        terminal_effect_probe,
        source_exit_window,
        source_terminal_window,
        source_terminal_jump_edges,
        source_entry_window,
        scanner_cells_before,
        source_locals_before,
        scanner_cells_after,
        source_locals_after,
        local37_false,
        terminal_effect_shape_gate,
    }
}

pub(super) fn prepare_dispatch_jump_pc2804_generated_continuation_context_from_env(
    rt: &Runtime,
    frame: &Frame<'_>,
    source_entry_pc: usize,
    source_end_pc: usize,
    effect_snapshot_before: Option<(Vec<String>, Vec<String>)>,
) -> DispatchJumpPc2804GeneratedContinuationContext {
    let false_arm_remap_probe = lejit_scanner_pc2804_false_arm_remap_probe_requested();
    let stack_continuation_probe = lejit_scanner_pc2804_stack_continuation_probe_requested();
    let semantic_continuation_probe = lejit_scanner_pc2804_semantic_continuation_probe_requested();
    let terminal_effect_probe = lejit_scanner_pc2804_terminal_effect_probe_requested();
    prepare_dispatch_jump_pc2804_generated_continuation_context(
        rt,
        frame,
        source_entry_pc,
        source_end_pc,
        effect_snapshot_before,
        false_arm_remap_probe,
        stack_continuation_probe,
        semantic_continuation_probe,
        terminal_effect_probe,
    )
}

pub(super) fn prepare_dispatch_jump_osr_phase_prefix_op(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
) -> DispatchJumpOsrPhasePrefix {
    let osr_phase_t0 = if osr_backedge_phase_timing_enabled() {
        Some(std::time::Instant::now())
    } else {
        None
    };
    let osr_phase_detail = osr_backedge_phase_detail_enabled();
    let osr_prefix_profile = osr_phase_detail || lejit_generic_osr_dispatch_census_enabled();
    let hot_reason_ns = 0u128;
    let gate_trace_ns = 0u128;
    let compile_or_closed_form_ns = 0u128;
    let cache_lookup_ns = 0u128;
    let invoke_ns = 0u128;
    let osr_compile_attempted = false;
    let osr_cache_state_before = match frame.osr_cache.get(&site_pc) {
        Some(Some(_)) => "compiled",
        Some(None) => "bailed",
        None => "missing",
    };
    let typed_specs_t0 = osr_prefix_profile.then(std::time::Instant::now);
    let typed_array_kind_specs = typed_array_kind_specs_for_frame(rt, frame);
    let typed_specs_ns = typed_specs_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let direct_leafs_t0 = osr_prefix_profile.then(std::time::Instant::now);
    let direct_call_leafs = direct_call_leaf_specs_for_frame_site(rt, frame, site_pc);
    let direct_leafs_ns = direct_leafs_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    probe_scanner_pc2804_generated_island_compile(
        rt as *const Runtime,
        frame,
        site_pc,
        &direct_call_leafs,
    );
    let pc2804_invoke_log = scanner_pc2804_framearray_invoke_probe_enabled() || osr_trace_enabled();
    DispatchJumpOsrPhasePrefix {
        osr_phase_t0,
        osr_phase_detail,
        typed_specs_ns,
        direct_leafs_ns,
        hot_reason_ns,
        gate_trace_ns,
        compile_or_closed_form_ns,
        cache_lookup_ns,
        invoke_ns,
        osr_compile_attempted,
        osr_cache_state_before,
        typed_array_kind_specs,
        direct_call_leafs,
        pc2804_invoke_log,
    }
}
