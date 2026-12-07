
use super::StableObjectUpvaluePreloadSpec;
use crate::deopt::ShapeTripFrameBaseCarrierRequest;

pub(super) fn mwor_guard_probe_enabled() -> bool {
    cruft_env_var("CRUFT_MWOR_GUARD_PROBE")
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
}

pub(super) fn mono_prop_read_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_MONO_PROP_READ")
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
}

pub(super) fn mono_prop_read_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_MONO_PROP_READ_TRACE")
}

pub(super) fn committed_write_continuation_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_CWC_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn indexed_post_write_resume_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn loop_suffix_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn straight_line_publication_probe_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn indexed_post_write_force_edge_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_INDEXED_POST_WRITE_FORCE_EDGE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn site320_default_indexed_post_write_edge_enabled() -> bool {
    env_flag_truthy_or_default_unless_disabled(
        "CRUFT_LEJIT_SITE320_DEFAULT_EDGE_ENABLE",
        "CRUFT_LEJIT_SITE320_DEFAULT_EDGE_DISABLE",
    )
}

pub(super) fn site320_forced_indexed_post_write_edge_enabled() -> bool {
    indexed_post_write_force_edge_enabled()
        && cruft_env_var("CRUFT_LEJIT_SITE320_FORCE_EDGE_EXECUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
}

pub(super) fn indexed_post_write_pair_no_deopt_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_INDEXED_POST_WRITE_PAIR_NO_DEOPT")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn packed_array_unrolled_scalar_factor() -> i64 {
    match cruft_env_var("CRUFT_LEJIT_PACKED_ARRAY_UNROLLED_SCALAR_FACTOR")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
    {
        Some(factor @ (8 | 16)) => factor,
        _ => 4,
    }
}

pub(super) fn bitwise_scalar_return_unroll_factor() -> i64 {
    match cruft_env_var("CRUFT_LEJIT_BITWISE_SCALAR_RETURN_UNROLL_FACTOR")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
    {
        Some(factor @ (4 | 8 | 16)) => factor,
        _ => 16,
    }
}

thread_local! {
    static TYPED_ARRAY_SCALAR_STOREBACK_PRELUDE_POLICY: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    static TYPED_ARRAY_BYTE_MASK_ENTRY_POLICY: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    static ENTRY_THIS_OBJECT_PAYLOAD_POLICY: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    static ENTRY_STABLE_SYMBOL_UPVALUE_INDEX_SPECS: std::cell::RefCell<Vec<StableSymbolUpvalueIndexSpec>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static ENTRY_STABLE_OBJECT_UPVALUE_PRELOAD_SPECS: std::cell::RefCell<Vec<StableObjectUpvaluePreloadSpec>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static SHAPE_TRIP_FRAME_BASE_CARRIER_REQUEST: std::cell::RefCell<Option<ShapeTripFrameBaseCarrierRequest>> =
        const { std::cell::RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StableSymbolUpvalueIndexSpec {
    pub upvalue_slot: u16,
    pub symbol_ptr: i64,
}

pub(super) fn typed_array_scalar_storeback_prelude_policy_enabled() -> bool {
    TYPED_ARRAY_SCALAR_STOREBACK_PRELUDE_POLICY.with(|enabled| enabled.get())
}

pub(super) fn with_typed_array_scalar_storeback_prelude_policy<R>(f: impl FnOnce() -> R) -> R {
    TYPED_ARRAY_SCALAR_STOREBACK_PRELUDE_POLICY.with(|enabled| {
        let prior = enabled.replace(true);
        let result = f();
        enabled.set(prior);
        result
    })
}

pub(super) fn typed_array_byte_mask_entry_policy_enabled() -> bool {
    TYPED_ARRAY_BYTE_MASK_ENTRY_POLICY.with(|enabled| enabled.get())
}

pub(super) fn entry_this_object_payload_policy_enabled() -> bool {
    ENTRY_THIS_OBJECT_PAYLOAD_POLICY.with(|enabled| enabled.get())
}

pub(super) fn with_typed_array_byte_mask_entry_policy<R>(f: impl FnOnce() -> R) -> R {
    TYPED_ARRAY_SCALAR_STOREBACK_PRELUDE_POLICY.with(|prelude_enabled| {
        TYPED_ARRAY_BYTE_MASK_ENTRY_POLICY.with(|byte_mask_enabled| {
            let prior_prelude = prelude_enabled.replace(true);
            let prior_byte_mask = byte_mask_enabled.replace(true);
            let result = f();
            byte_mask_enabled.set(prior_byte_mask);
            prelude_enabled.set(prior_prelude);
            result
        })
    })
}

pub(super) fn with_entry_this_object_payload_policy<R>(f: impl FnOnce() -> R) -> R {
    ENTRY_THIS_OBJECT_PAYLOAD_POLICY.with(|this_enabled| {
        let prior_this = this_enabled.replace(true);
        let result = f();
        this_enabled.set(prior_this);
        result
    })
}

pub(super) fn with_shape_trip_frame_base_carrier_request<R>(
    request: &ShapeTripFrameBaseCarrierRequest,
    f: impl FnOnce() -> R,
) -> R {
    SHAPE_TRIP_FRAME_BASE_CARRIER_REQUEST.with(|cell| {
        let prior = cell.replace(Some(request.clone()));
        let result = f();
        cell.replace(prior);
        result
    })
}

pub(super) fn shape_trip_frame_base_carrier_request() -> Option<ShapeTripFrameBaseCarrierRequest> {
    SHAPE_TRIP_FRAME_BASE_CARRIER_REQUEST.with(|cell| cell.borrow().clone())
}

pub(super) fn with_entry_stable_symbol_upvalue_index_specs<R>(
    specs: &[StableSymbolUpvalueIndexSpec],
    f: impl FnOnce() -> R,
) -> R {
    ENTRY_STABLE_SYMBOL_UPVALUE_INDEX_SPECS.with(|cell| {
        let prior = cell.replace(specs.to_vec());
        let result = f();
        cell.replace(prior);
        result
    })
}

pub(super) fn entry_stable_symbol_upvalue_index_spec(
    upvalue_slot: u16,
) -> Option<StableSymbolUpvalueIndexSpec> {
    ENTRY_STABLE_SYMBOL_UPVALUE_INDEX_SPECS.with(|cell| {
        cell.borrow()
            .iter()
            .copied()
            .find(|spec| spec.upvalue_slot == upvalue_slot && spec.symbol_ptr != 0)
    })
}

pub(super) fn with_entry_stable_object_upvalue_preload_specs<R>(
    specs: &[StableObjectUpvaluePreloadSpec],
    f: impl FnOnce() -> R,
) -> R {
    ENTRY_STABLE_OBJECT_UPVALUE_PRELOAD_SPECS.with(|cell| {
        let prior = cell.replace(specs.to_vec());
        let result = f();
        cell.replace(prior);
        result
    })
}

pub(super) fn entry_stable_object_upvalue_preload_spec(
    upvalue_slot: u16,
) -> Option<StableObjectUpvaluePreloadSpec> {
    ENTRY_STABLE_OBJECT_UPVALUE_PRELOAD_SPECS.with(|cell| {
        cell.borrow()
            .iter()
            .copied()
            .find(|spec| spec.upvalue_slot == Some(upvalue_slot))
    })
}

pub(super) fn spectral_pair_generated_consumption_trace_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_SPECTRAL_PAIR_CONSUME_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn site338_post343_suffix_edge_writer_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_SITE338_POST343_SUFFIX_EDGE_WRITER_WITNESS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn mandelbrot_scale10_generated_row_batch_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_MANDELBROT_SCALE10_GENERATED_ROW_BATCH_WITNESS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn mandelbrot_scale10_generated_consumer_contract_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_MANDELBROT_SCALE10_GENERATED_CONSUMER_CONTRACT_WITNESS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn helper_coercion_relational_lt_lowering_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_HELPER_COERCION_RELATIONAL_LT_LOWERING_WITNESS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn guard_overflow_enabled() -> bool {
    cruft_env_var("CRUFT_JIT_GUARD_OVERFLOW")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn force_shape_trip_enabled() -> bool {
    cruft_env_var("CRUFT_JIT_FORCE_SHAPE_TRIP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn lejit_stub_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_STUB")
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
}

pub(super) fn lejit_vti_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_VTI")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn cruft_env_var(name: &str) -> Result<String, std::env::VarError> {
    std::env::var(name).or_else(|err| {
        if let Some(rest) = name.strip_prefix("CRUFT_") {
            std::env::var(format!("CRUFTLESS_{rest}"))
        } else {
            Err(err)
        }
    })
}

pub(super) fn cruft_env_var_os(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).or_else(|| {
        name.strip_prefix("CRUFT_")
            .and_then(|rest| std::env::var_os(format!("CRUFTLESS_{rest}")))
    })
}

pub(super) fn env_flag_truthy(name: &str) -> bool {
    cruft_env_var(name)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub(super) fn env_flag_truthy_or_default_unless_disabled(name: &str, disable_name: &str) -> bool {
    if env_flag_truthy(disable_name) {
        return false;
    }
    cruft_env_var(name)
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
}

pub(super) fn env_flag_truthy_or_typed_array_scalar_storeback_prelude_policy(name: &str) -> bool {
    cruft_env_var(name)
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or_else(|_| typed_array_scalar_storeback_prelude_policy_enabled())
}

pub(super) fn counters_enabled() -> bool {
    static COUNTERS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *COUNTERS.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_COUNTERS"))
}

pub(super) fn aria_inline_consumption_classifier_enabled() -> bool {
    static CLASSIFIER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIFIER.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_INLINE_CONSUMPTION_CLASSIFIER"))
}

pub(super) fn aria_inline_emitter_feasibility_enabled() -> bool {
    static CLASSIFIER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIFIER.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_INLINE_EMITTER_FEASIBILITY"))
}

pub(super) fn aria_heap_property_load_contract_enabled() -> bool {
    static CLASSIFIER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIFIER.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_HEAP_PROPERTY_LOAD_CONTRACT"))
}

pub(super) fn aria_entry_table_consumption_contract_enabled() -> bool {
    static CLASSIFIER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIFIER.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_ENTRY_TABLE_CONSUMPTION_CONTRACT"))
}

pub(super) fn aria_generated_entry_table_load_opcode_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_ENTRY_TABLE_LOAD_OPCODE"))
}

pub(super) fn aria_generated_entry_table_prebody_publication_contract_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_ENTRY_TABLE_PREBODY_PUBLICATION_CONTRACT")
    })
}

pub(super) fn aria_generated_tag_payload_dereference_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_TAG_PAYLOAD_DEREFERENCE"))
}

pub(super) fn aria_generated_predicate_body_consumption_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED
        .get_or_init(|| env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_PREDICATE_BODY_CONSUMPTION"))
}

pub(super) fn aria_generated_child_predicate_comparison_contract_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_CHILD_PREDICATE_COMPARISON_CONTRACT")
    })
}

pub(super) fn aria_generated_constraints_dense_string_array_comparison_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_CONSTRAINTS_DENSE_STRING_ARRAY_COMPARISON")
    })
}

pub(super) fn aria_generated_constraints_element_string_comparison_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_CONSTRAINTS_ELEMENT_STRING_COMPARISON")
    })
}

pub(super) fn aria_generated_constraints_element_value_dereference_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_CONSTRAINTS_ELEMENT_VALUE_DEREFERENCE")
    })
}

pub(super) fn aria_generated_constraints_element_string_payload_comparison_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_CONSTRAINTS_ELEMENT_STRING_PAYLOAD_COMPARISON")
    })
}

pub(super) fn aria_generated_constraints_element_string_content_comparison_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        env_flag_truthy("CRUFT_LEJIT_ARIA_GENERATED_CONSTRAINTS_ELEMENT_STRING_CONTENT_COMPARISON")
    })
}

pub(super) fn dump_filter_matches(name: &str, function_name: &str) -> bool {
    let Ok(value) = cruft_env_var(name) else {
        return false;
    };
    let filter = value.trim();
    filter.is_empty()
        || filter == "1"
        || filter.eq_ignore_ascii_case("true")
        || function_name.contains(filter)
}

pub(super) fn env_flag_enabled_by_default(name: &str) -> bool {
    cruft_env_var(name)
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off")))
        .unwrap_or(true)
}

pub(super) fn fast_const_mod_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_FAST_CONST_MOD")
}

pub(super) fn string_literal_probe_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_LITERAL_PROBE")
}

pub(super) fn site874_token_literal_eq_rewrite_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_TOKEN_LITERAL_EQ_REWRITE_PROBE")
}

pub(super) fn site874_token_finalization_body_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_BODY_PROBE")
}

pub(super) fn site874_token_finalization_lowering_prereq_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_LOWERING_PREREQ_PROBE")
}

pub(super) fn site874_generated_aggregate_production_contract_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_GENERATED_AGGREGATE_PRODUCTION_CONTRACT_PROBE")
}

pub(super) fn site874_token_finalization_mouth_gate_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_MOUTH_GATE")
}

pub(super) fn site874_token_finalization_unit_lowering_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_UNIT_LOWERING")
}

pub(super) fn site874_word_run_continuation_unit_lowering_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_UNIT_LOWERING")
        && !env_flag_truthy("CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_DEFAULT_DISABLE")
}

pub(super) fn site874_word_run_continuation_lowering_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_LOWERING_TRACE")
}

pub(super) fn site874_word_run_continuation_shape_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_SHAPE_PROBE")
}

pub(super) fn identifier_keyword_continuation_lowering_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_IDENTIFIER_KEYWORD_CONTINUATION_LOWERING")
        && !env_flag_truthy("CRUFT_LEJIT_IDENTIFIER_KEYWORD_CONTINUATION_DEFAULT_DISABLE")
}

pub(super) fn identifier_keyword_continuation_lowering_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_IDENTIFIER_KEYWORD_CONTINUATION_LOWERING_TRACE")
}

pub(super) fn numeric_literal_continuation_lowering_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_NUMERIC_LITERAL_CONTINUATION_LOWERING")
        && !env_flag_truthy("CRUFT_LEJIT_NUMERIC_LITERAL_CONTINUATION_DEFAULT_DISABLE")
}

pub(super) fn numeric_literal_continuation_lowering_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_NUMERIC_LITERAL_CONTINUATION_LOWERING_TRACE")
}

pub(super) fn whitespace_comment_scanner_body_lowering_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_WHITESPACE_COMMENT_SCANNER_BODY_LOWERING")
        && !env_flag_truthy("CRUFT_LEJIT_WHITESPACE_COMMENT_SCANNER_BODY_LOWERING_DEFAULT_DISABLE")
}

pub(super) fn whitespace_comment_scanner_body_lowering_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_WHITESPACE_COMMENT_SCANNER_BODY_LOWERING_TRACE")
}

pub(super) fn osr_empty_stack_admission_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_OSR_EMPTY_STACK_ADMISSION_TRACE")
}

pub(super) fn site874_aggregate_full_loop_trip_proof_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SITE874_FULL_LOOP_ADMISSION")
        || env_flag_truthy("CRUFT_LEJIT_SITE874_AGGREGATE_FULL_LOOP_TRIP_PROOF")
}

pub(super) fn string_ctor_probe_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CTOR_PROBE")
}

pub(super) fn array_literal_probe_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_ARRAY_LITERAL_PROBE")
}

pub(super) fn array_join_probe_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_ARRAY_JOIN_PROBE")
}

pub(super) fn nested_single_pwrite_osr_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_NESTED_PWRITE_OSR")
}

pub(super) fn osr_resume_mode_provenance_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_OSR_RESUME_MODE_PROVENANCE_TRACE")
}

pub(super) fn string_charcode_setindex_region_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_PROBE")
}

pub(super) fn string_charcode_setindex_region_default_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_SETINDEX_REGION_DEFAULT")
}

pub(super) fn spectral_call_read_mul_fused_lowering_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSED_LOWERING")
}

pub(super) fn scanner_predicate_envelope_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SCANNER_PREDICATE_ENVELOPE_PROBE")
}

pub(super) fn scanner_predicate_envelope_rewrite_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_SCANNER_PREDICATE_ENVELOPE_REWRITE")
}

pub(super) fn scanner_charcode_isdigit_pair_executable_lowering_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_SCANNER_CHARCODE_ISDIGIT_PAIR_EXECUTABLE_LOWERING")
}

pub(super) fn string_builder_row_width_lowering_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_STRING_BUILDER_ROW_WIDTH_LOWERING")
}

pub(super) fn concat_push_candidate_trace_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_CONCAT_PUSH_CANDIDATE_TRACE")
}

pub(super) fn string_concat_writeback_consume_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_STRING_CONCAT_WRITEBACK_CONSUME")
}

pub(super) fn string_concat_writeback_inplace_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CONCAT_WRITEBACK_INPLACE")
        || string_concat_writeback_consume_enabled()
}

pub(super) fn string_builder_adds_enabled() -> bool {
    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_BUILDER_ADDS")
}

pub fn string_builder_local_value_adds_enabled() -> bool {

    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_BUILDER_LOCAL_VALUE_ADDS")
}

pub(super) fn string_builder_index_reads_enabled() -> bool {

    env_flag_enabled_by_default("CRUFT_LEJIT_STRING_BUILDER_INDEX_READS")
}

pub(super) fn primitive_string_index_admission_probe_enabled() -> bool {
    env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_ADMISSION_PROBE")
}
