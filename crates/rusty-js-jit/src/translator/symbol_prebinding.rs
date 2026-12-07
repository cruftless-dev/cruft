use cranelift_jit::JITBuilder;

use super::policy::{
    aria_generated_constraints_element_string_content_comparison_enabled, env_flag_truthy,
    env_flag_truthy_or_default_unless_disabled,
};
use super::site874_emission::register_site874_helper_symbols;

pub(super) struct InitialJitSymbolPrebindingFacts {
    pub(super) any_guard: bool,
    pub(super) indexed_post_write_fixed_trip: bool,
    pub(super) indexed_post_write_readback_forwarding: bool,
    pub(super) direct_object_field_rmw_dual_status_trip_for_lowering: bool,
    pub(super) primitive_string_index_owned_result_direct_probe: bool,
    pub(super) generated_value_profiler: bool,
    pub(super) has_site874_token_finalization_aggregate_produce: bool,
    pub(super) has_site874_word_run_continuation_produce: bool,
    pub(super) has_identifier_keyword_continuation_produce: bool,
    pub(super) has_numeric_literal_continuation_produce: bool,
    pub(super) has_whitespace_comment_scanner_body_produce: bool,
}

pub(super) fn register_initial_jit_builder_symbols(
    jit_builder: &mut JITBuilder,
    facts: InitialJitSymbolPrebindingFacts,
) {
    if facts.any_guard
        || facts.indexed_post_write_fixed_trip
        || facts.indexed_post_write_readback_forwarding
        || facts.direct_object_field_rmw_dual_status_trip_for_lowering
        || facts.primitive_string_index_owned_result_direct_probe
        || facts.has_identifier_keyword_continuation_produce
        || facts.has_numeric_literal_continuation_produce
        || facts.has_whitespace_comment_scanner_body_produce
    {

        jit_builder.symbol("deopt_trip", crate::deopt::deopt_trip as *const u8);
    }
    if facts.generated_value_profiler {
        jit_builder.symbol(
            "jit_lejit_generated_value_fact_counter",
            crate::deopt::jit_lejit_generated_value_fact_counter as *const u8,
        );
    }
    register_site874_helper_symbols(
        jit_builder,
        facts.has_site874_token_finalization_aggregate_produce,
        facts.has_site874_word_run_continuation_produce,
    );
    if facts.has_identifier_keyword_continuation_produce {
        jit_builder.symbol(
            "jit_identifier_keyword_continuation_pack",
            crate::deopt::jit_identifier_keyword_continuation_pack as *const u8,
        );
        jit_builder.symbol(
            "jit_identifier_keyword_hash_continuation",
            crate::deopt::jit_identifier_keyword_hash_continuation as *const u8,
        );
    }
    if facts.has_numeric_literal_continuation_produce {
        jit_builder.symbol(
            "jit_numeric_literal_continuation_pack",
            crate::deopt::jit_numeric_literal_continuation_pack as *const u8,
        );
        jit_builder.symbol(
            "jit_numeric_literal_total_continuation",
            crate::deopt::jit_numeric_literal_total_continuation as *const u8,
        );
    }
    if facts.has_whitespace_comment_scanner_body_produce {
        jit_builder.symbol(
            "jit_whitespace_comment_scanner_counts",
            crate::deopt::jit_whitespace_comment_scanner_counts as *const u8,
        );
        jit_builder.symbol(
            "jit_whitespace_comment_scanner_hash",
            crate::deopt::jit_whitespace_comment_scanner_hash as *const u8,
        );
    }
}

pub(super) struct FrameBaseDeoptSymbolPrebindingFacts {
    pub(super) cwc_suffix_frame_base_deopt: bool,
    pub(super) has_direct_call_leafs: bool,
    pub(super) mixed_direct_call_status_frame_base_ref: bool,
    pub(super) call_direct0_value_store_dead_frame_base_deopt: bool,
    pub(super) call_direct2_obj_num_void_frame_base_deopt: bool,
    pub(super) typed_array_multi_receiver_indexed_post_write_frame_base_trip: bool,
    pub(super) direct_object_field_rmw_frame_base_trip_for_lowering: bool,
    pub(super) direct_object_field_rmw_pre_write_trip_for_lowering: bool,
    pub(super) direct_object_field_rmw_dual_status_trip_for_lowering: bool,
    pub(super) primitive_string_index_owned_result_direct_probe: bool,
    pub(super) force_shape_trip_frame_base_helper_publication_probe: bool,

    pub(super) cold_dynamic_method_call_branch_deopt: bool,

    pub(super) runtime_payload_continuation_contract_present: bool,
}

pub(super) fn register_frame_base_deopt_symbols(
    jit_builder: &mut JITBuilder,
    facts: FrameBaseDeoptSymbolPrebindingFacts,
) {
    if facts.cwc_suffix_frame_base_deopt
        || facts.has_direct_call_leafs
        || facts.mixed_direct_call_status_frame_base_ref
        || facts.call_direct0_value_store_dead_frame_base_deopt
        || facts.call_direct2_obj_num_void_frame_base_deopt
        || facts.typed_array_multi_receiver_indexed_post_write_frame_base_trip
        || facts.direct_object_field_rmw_frame_base_trip_for_lowering
        || facts.direct_object_field_rmw_pre_write_trip_for_lowering
        || facts.direct_object_field_rmw_dual_status_trip_for_lowering
        || facts.primitive_string_index_owned_result_direct_probe
        || facts.force_shape_trip_frame_base_helper_publication_probe
        || facts.cold_dynamic_method_call_branch_deopt
        || facts.runtime_payload_continuation_contract_present
    {
        jit_builder.symbol(
            "deopt_trip_with_frame_base",
            crate::deopt::deopt_trip_with_frame_base as *const u8,
        );
    }
    if facts.direct_object_field_rmw_dual_status_trip_for_lowering
        || facts.direct_object_field_rmw_frame_base_trip_for_lowering
    {
        jit_builder.symbol(
            "jit_setprop_on_object_post_write_status",
            crate::deopt::jit_setprop_on_object_post_write_status as *const u8,
        );
        jit_builder.symbol(
            "jit_setprop_shape_numeric_post_write_status",
            crate::deopt::jit_setprop_shape_numeric_post_write_status as *const u8,
        );
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_DUAL_STATUS_BRANCH_TRACE") {
            jit_builder.symbol(
                "jit_object_field_rmw_dual_status_branch_trace",
                crate::deopt::jit_object_field_rmw_dual_status_branch_trace as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RAW_LOOKUP_MISS_TRACE") {
            jit_builder.symbol(
                "jit_object_field_rmw_raw_lookup_miss_trace",
                crate::deopt::jit_object_field_rmw_raw_lookup_miss_trace as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH")
            || env_flag_truthy(
                "CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_UNSAFE_D_NEGATIVE",
            )
        {
            jit_builder.symbol(
                "jit_object_field_rmw_value_cell_publish",
                crate::deopt::jit_object_field_rmw_value_cell_publish as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_INDEX") {
            jit_builder.symbol(
                "jit_object_field_rmw_value_cell_publish_index",
                crate::deopt::jit_object_field_rmw_value_cell_publish_index as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE") {
            jit_builder.symbol(
                "jit_object_field_rmw_value_cell_site_lookup_or_publish",
                crate::deopt::jit_object_field_rmw_value_cell_site_lookup_or_publish as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RECEIVER_SET_CELL_INDEX_CACHE")
            || env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RECEIVER_SET_INLINE_CONSUMPTION")
        {
            jit_builder.symbol(
                "jit_object_field_rmw_value_cell_receiver_set_lookup_or_publish",
                crate::deopt::jit_object_field_rmw_value_cell_receiver_set_lookup_or_publish
                    as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_VALUE_CELL_LOOKUP_HELPER") {
            jit_builder.symbol(
                "jit_object_field_rmw_value_cell_lookup",
                crate::deopt::jit_object_field_rmw_value_cell_lookup as *const u8,
            );
        }
    }
}

pub(super) struct GetpropSymbolPrebindingFacts {
    pub(super) has_getprop: bool,
    pub(super) mwor_guard_probe: bool,
    pub(super) lejit_stub: bool,
}

pub(super) fn register_getprop_symbols(
    jit_builder: &mut JITBuilder,
    facts: GetpropSymbolPrebindingFacts,
) {
    if facts.has_getprop {
        jit_builder.symbol(
            "jit_getprop_on_object",
            crate::deopt::jit_getprop_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getprop_value_tag_on_object",
            crate::deopt::jit_getprop_value_tag_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getprop_value_lane_on_object",
            crate::deopt::jit_getprop_value_lane_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getprop_number_f64_on_object",
            crate::deopt::jit_getprop_number_f64_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getprop_number_f64_on_object_sentinel",
            crate::deopt::jit_getprop_number_f64_on_object_sentinel as *const u8,
        );
        jit_builder.symbol(
            "jit_getprop_number_f64_on_object_with_deopt_site",
            crate::deopt::jit_getprop_number_f64_on_object_with_deopt_site as *const u8,
        );
        if facts.mwor_guard_probe {
            jit_builder.symbol(
                "jit_mwor_getprop_on_object",
                crate::deopt::jit_mwor_getprop_on_object as *const u8,
            );
        }

        if facts.lejit_stub {
            jit_builder.symbol(
                "jit_getprop_with_ic",
                crate::deopt::jit_getprop_with_ic as *const u8,
            );
        }
    }
}

pub(super) struct GetpropShapedSymbolPrebindingFacts {
    pub(super) has_getprop_object: bool,
    pub(super) has_getprop_object_or_null: bool,
    pub(super) has_getprop_string: bool,
    pub(super) has_getprop_truthy: bool,
}

pub(super) fn register_getprop_shaped_symbols(
    jit_builder: &mut JITBuilder,
    facts: GetpropShapedSymbolPrebindingFacts,
) {
    if facts.has_getprop_object {
        jit_builder.symbol(
            "jit_getprop_object_on_object",
            crate::deopt::jit_getprop_object_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getprop_object_on_object_with_deopt_site",
            crate::deopt::jit_getprop_object_on_object_with_deopt_site as *const u8,
        );
        if env_flag_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER") {
            jit_builder.symbol(
                "jit_getprop_object_payload_cell_lookup",
                crate::deopt::jit_getprop_object_payload_cell_lookup as *const u8,
            );
            jit_builder.symbol(
                "jit_getprop_object_payload_cell_last_index_lookup",
                crate::deopt::jit_getprop_object_payload_cell_last_index_lookup as *const u8,
            );
        }
    }
    if facts.has_getprop_object_or_null {
        jit_builder.symbol(
            "jit_getprop_object_or_null_on_object",
            crate::deopt::jit_getprop_object_or_null_on_object as *const u8,
        );
    }
    if facts.has_getprop_string {
        jit_builder.symbol(
            "jit_getprop_string_on_object",
            crate::deopt::jit_getprop_string_on_object as *const u8,
        );
        if env_flag_truthy("CRUFT_LEJIT_GETPROP_STRING_PAYLOAD_CELL_CONSUMER") {
            jit_builder.symbol(
                "jit_getprop_string_payload_cell_lookup",
                crate::deopt::jit_getprop_string_payload_cell_lookup as *const u8,
            );
        }
        if env_flag_truthy("CRUFT_LEJIT_GETPROP_STRING_BOOLEAN_CELL_CONSUMER") {
            jit_builder.symbol(
                "jit_getprop_string_boolean_cell_lookup",
                crate::deopt::jit_getprop_string_boolean_cell_lookup as *const u8,
            );
        }
    }
    if facts.has_getprop_truthy {
        jit_builder.symbol(
            "jit_getprop_truthy_on_object",
            crate::deopt::jit_getprop_truthy_on_object as *const u8,
        );
        if env_flag_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER",
            "CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER_DEFAULT_DISABLE",
        ) {
            jit_builder.symbol(
                "jit_getprop_truthy_boolean_cell_lookup",
                crate::deopt::jit_getprop_truthy_boolean_cell_lookup as *const u8,
            );
        }
    }
}

pub(super) struct MethodCwcStringSymbolPrebindingFacts {
    pub(super) has_call_object_method1_mixed_void: bool,
    pub(super) has_cwc_string_prop_length: bool,
    pub(super) has_cwc_boolean_prop_as_number: bool,
    pub(super) has_call_direct: bool,
    pub(super) has_string_prop_strict_eq: bool,
    pub(super) has_entry_this_string_prop_const_strict_eq: bool,
}

pub(super) fn register_method_cwc_string_symbols(
    jit_builder: &mut JITBuilder,
    facts: MethodCwcStringSymbolPrebindingFacts,
) {
    if facts.has_call_object_method1_mixed_void
        && env_flag_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_METHOD1_VOID_STABLE_ENTRY_CELL_CONSUMER",
            "CRUFT_LEJIT_METHOD1_VOID_STABLE_ENTRY_CELL_CONSUMER_DISABLE",
        )
    {
        jit_builder.symbol(
            "jit_method1_void_stable_entry_cell_lookup",
            crate::deopt::jit_method1_void_stable_entry_cell_lookup as *const u8,
        );
    }
    if facts.has_cwc_string_prop_length {
        jit_builder.symbol(
            "jit_cwc_string_prop_len",
            crate::deopt::jit_cwc_string_prop_len as *const u8,
        );
    }
    if facts.has_cwc_boolean_prop_as_number {
        jit_builder.symbol(
            "jit_cwc_boolean_prop_as_number",
            crate::deopt::jit_cwc_boolean_prop_as_number as *const u8,
        );
    }
    if facts.has_call_direct {
        jit_builder.symbol(
            "jit_direct_call_obj_prop_add_const",
            crate::deopt::jit_direct_call_obj_prop_add_const as *const u8,
        );
    }
    if facts.has_string_prop_strict_eq {
        jit_builder.symbol(
            "jit_string_prop_strict_eq",
            crate::deopt::jit_string_prop_strict_eq as *const u8,
        );
    }
    if facts.has_entry_this_string_prop_const_strict_eq {
        jit_builder.symbol(
            "jit_entry_this_string_prop_const_strict_eq",
            crate::deopt::jit_entry_this_string_prop_const_strict_eq as *const u8,
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct GetindexSymbolPrebindingFacts {
    pub(super) has_getindex: bool,
    pub(super) has_getindex_stable_symbol_obj: bool,
}

impl GetindexSymbolPrebindingFacts {
    pub(super) fn should_register(self) -> bool {
        self.has_getindex || self.has_getindex_stable_symbol_obj
    }
}

pub(super) fn register_getindex_symbols(
    jit_builder: &mut JITBuilder,
    facts: GetindexSymbolPrebindingFacts,
) {
    if facts.should_register() {
        jit_builder.symbol(
            "jit_getindex_on_object",
            crate::deopt::jit_getindex_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getindex_number_f64_on_object_with_deopt_site",
            crate::deopt::jit_getindex_number_f64_on_object_with_deopt_site as *const u8,
        );
        jit_builder.symbol(
            "jit_getindex_obj_on_object",
            crate::deopt::jit_getindex_obj_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_getindex_obj_on_object_with_deopt_site",
            crate::deopt::jit_getindex_obj_on_object_with_deopt_site as *const u8,
        );
        jit_builder.symbol(
            "jit_getindex_symbol_obj_on_object",
            crate::deopt::jit_getindex_symbol_obj_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_indexed_prototype_epoch",
            crate::deopt::jit_indexed_prototype_epoch as *const u8,
        );
    }
}

pub(super) fn register_raw_packed_read_thunk_symbol(
    jit_builder: &mut JITBuilder,
    getindex_symbol_prebinding: GetindexSymbolPrebindingFacts,
    packed_read_raw_probe: bool,
    packed_read_raw_observe: bool,
) -> Result<(), String> {
    if getindex_symbol_prebinding.should_register() && packed_read_raw_probe {
        let raw_thunk = crate::stub_aarch64::build_packed_array_read_raw_thunk(
            &crate::deopt::inline_ic_layout(),
        )
        .map_err(|e| format!("build raw packed-read thunk: {e:?}"))?;
        if packed_read_raw_observe {
            crate::stub_aarch64::install_raw_packed_read_probe_target(raw_thunk);
            eprintln!(
                "[rpar-raw-probe] bind thunk_ptr=0x{:x} wrapper=0x{:x}",
                raw_thunk.ptr() as usize,
                crate::stub_aarch64::jit_packed_read_raw_probe_thunk as *const u8 as usize
            );
            jit_builder.symbol(
                "jit_packed_read_raw_thunk",
                crate::stub_aarch64::jit_packed_read_raw_probe_thunk as *const u8,
            );
        } else {
            jit_builder.symbol("jit_packed_read_raw_thunk", raw_thunk.ptr());
        }
    }
    Ok(())
}

pub(super) struct ForInTypedArrayBufferSymbolPrebindingFacts {
    pub(super) has_for_in_keys_object: bool,
    pub(super) typed_array_direct_read: bool,
    pub(super) has_getindex: bool,
    pub(super) has_typed_array_length_ic: bool,
    pub(super) buffer_write_u32be_const_direct: bool,
    pub(super) has_captured_buffer_write_u32be_leaf: bool,
    pub(super) has_site320_full_continuation_kernel_abi: bool,
}

impl ForInTypedArrayBufferSymbolPrebindingFacts {
    fn should_register_typed_array_buffer_symbols(&self) -> bool {
        (self.typed_array_direct_read && (self.has_getindex || self.has_typed_array_length_ic))
            || self.buffer_write_u32be_const_direct
            || self.has_captured_buffer_write_u32be_leaf
            || self.has_site320_full_continuation_kernel_abi
    }
}

pub(super) fn register_for_in_typed_array_buffer_symbols(
    jit_builder: &mut JITBuilder,
    facts: ForInTypedArrayBufferSymbolPrebindingFacts,
) {
    if facts.has_for_in_keys_object {
        jit_builder.symbol(
            "jit_for_in_keys_object",
            crate::deopt::jit_for_in_keys_object as *const u8,
        );
    }
    if facts.should_register_typed_array_buffer_symbols() {
        jit_builder.symbol(
            "jit_typed_array_data_ptr",
            crate::deopt::jit_typed_array_data_ptr as *const u8,
        );
        jit_builder.symbol(
            "jit_typed_array_len",
            crate::deopt::jit_typed_array_len as *const u8,
        );
        jit_builder.symbol(
            "jit_typed_array_kind",
            crate::deopt::jit_typed_array_kind as *const u8,
        );
        jit_builder.symbol(
            "jit_typed_array_byte_mask_xor_inplace",
            crate::deopt::jit_typed_array_byte_mask_xor_inplace as *const u8,
        );
        jit_builder.symbol(
            "jit_typed_array_byte_mask_xor_source_output",
            crate::deopt::jit_typed_array_byte_mask_xor_source_output as *const u8,
        );
        jit_builder.symbol(
            "jit_buffer_backing_epoch",
            crate::deopt::jit_buffer_backing_epoch as *const u8,
        );
        if facts.has_site320_full_continuation_kernel_abi {
            jit_builder.symbol(
                "cruft_lejit_site320_typed_array_full_continuation_kernel",
                crate::deopt::cruft_lejit_site320_typed_array_full_continuation_kernel as *const u8,
            );
            jit_builder.symbol(
                "cruft_lejit_site320_trip_point_trace",
                crate::deopt::cruft_lejit_site320_trip_point_trace as *const u8,
            );
        }
    }
}

pub(super) struct StringMembershipMetadataSymbolPrebindingFacts {
    pub(super) has_in_owned_string_key_on_object: bool,
    pub(super) has_string_direct_metadata: bool,
}

pub(super) fn register_string_membership_metadata_symbols(
    jit_builder: &mut JITBuilder,
    facts: StringMembershipMetadataSymbolPrebindingFacts,
) {
    if facts.has_in_owned_string_key_on_object {
        jit_builder.symbol(
            "jit_in_owned_string_key_on_object",
            crate::deopt::jit_in_owned_string_key_on_object as *const u8,
        );
    }
    if facts.has_string_direct_metadata {
        jit_builder.symbol(
            "jit_string_direct_kind",
            crate::deopt::jit_string_direct_kind as *const u8,
        );
        jit_builder.symbol(
            "jit_string_direct_data_ptr",
            crate::deopt::jit_string_direct_data_ptr as *const u8,
        );
        jit_builder.symbol(
            "jit_string_direct_len",
            crate::deopt::jit_string_direct_len as *const u8,
        );
        jit_builder.symbol(
            "jit_string_direct_published_data_ptr",
            crate::deopt::jit_string_direct_published_data_ptr as *const u8,
        );
        jit_builder.symbol(
            "jit_string_direct_published_len",
            crate::deopt::jit_string_direct_published_len as *const u8,
        );
    }
}

pub(super) struct SetpropSymbolPrebindingFacts {
    pub(super) has_setprop: bool,
    pub(super) committed_write_continuation_candidate_present: bool,
    pub(super) fresh_object_factory_mixed_domain_admission: bool,
    pub(super) entry_this_constructor_field_store_mixed_value_admission: bool,
    pub(super) mwor_guard_probe: bool,
    pub(super) lejit_stub: bool,
}

pub(super) fn register_setprop_symbols(
    jit_builder: &mut JITBuilder,
    facts: SetpropSymbolPrebindingFacts,
) {
    if facts.has_setprop {
        jit_builder.symbol(
            "jit_setprop_on_object",
            crate::deopt::jit_setprop_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_setprop_on_object_status",
            crate::deopt::jit_setprop_on_object_status as *const u8,
        );
        jit_builder.symbol(
            "jit_setprop_value_on_object_status",
            crate::deopt::jit_setprop_value_on_object_status as *const u8,
        );
        if facts.committed_write_continuation_candidate_present {
            jit_builder.symbol(
                "jit_setprop_fresh_data_add_on_object",
                crate::deopt::jit_setprop_fresh_data_add_on_object as *const u8,
            );
        }
        if facts.fresh_object_factory_mixed_domain_admission {
            jit_builder.symbol(
                "jit_setprop_fresh_data_add_on_object_status",
                crate::deopt::jit_setprop_fresh_data_add_on_object_status as *const u8,
            );
            jit_builder.symbol(
                "jit_setprop_fresh_string_data_add_on_object_status",
                crate::deopt::jit_setprop_fresh_string_data_add_on_object_status as *const u8,
            );
        }
        if facts.entry_this_constructor_field_store_mixed_value_admission {
            jit_builder.symbol(
                "jit_setprop_fresh_value_data_add_on_object_status",
                crate::deopt::jit_setprop_fresh_value_data_add_on_object_status as *const u8,
            );
            jit_builder.symbol(
                "jit_setprop_fresh_tagged_value_data_add_on_object_status",
                crate::deopt::jit_setprop_fresh_tagged_value_data_add_on_object_status as *const u8,
            );
        }
        if facts.mwor_guard_probe {
            jit_builder.symbol(
                "jit_mwor_setprop_on_object",
                crate::deopt::jit_mwor_setprop_on_object as *const u8,
            );
        }

        if facts.lejit_stub {
            jit_builder.symbol(
                "jit_setprop_with_ic",
                crate::deopt::jit_setprop_with_ic as *const u8,
            );
        }
    }
}

pub(super) struct SetindexGlobalArraySymbolPrebindingFacts {
    pub(super) has_set_this_prop_bool: bool,
    pub(super) has_setindex: bool,
    pub(super) has_setglobal_var: bool,
    pub(super) parser_state_this_prop_array_push_local_value_contract: bool,
    pub(super) fresh_array_push_indexed_read_entry_contract: bool,
    pub(super) array_push_ic_loop_status_contract: bool,
    pub(super) array_mutator_object_push_direct: bool,
    pub(super) array_mutator_factory_object_push_direct: bool,
    pub(super) array_mutator_object_pop_contract: bool,
    pub(super) array_mutator_owned_string_push_contract: bool,
    pub(super) has_array_is_array_static: bool,
}

pub(super) fn register_setindex_global_array_symbols(
    jit_builder: &mut JITBuilder,
    facts: SetindexGlobalArraySymbolPrebindingFacts,
) {
    if facts.has_set_this_prop_bool {
        jit_builder.symbol(
            "jit_set_this_prop_bool",
            crate::deopt::jit_set_this_prop_bool as *const u8,
        );
    }
    if facts.has_setindex {
        jit_builder.symbol(
            "jit_setindex_on_object",
            crate::deopt::jit_setindex_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_setindex_on_object_status",
            crate::deopt::jit_setindex_on_object_status as *const u8,
        );
        jit_builder.symbol(
            "jit_setindex_obj_on_object",
            crate::deopt::jit_setindex_obj_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_setindex_value_on_object",
            crate::deopt::jit_setindex_value_on_object as *const u8,
        );
    }
    if facts.has_setglobal_var {
        jit_builder.symbol(
            "jit_setglobal_var",
            crate::deopt::jit_setglobal_var as *const u8,
        );
    }

    if facts.parser_state_this_prop_array_push_local_value_contract
        || facts.fresh_array_push_indexed_read_entry_contract
        || facts.array_push_ic_loop_status_contract
    {
        jit_builder.symbol(
            "jit_array_push1",
            crate::deopt::jit_array_push1 as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push1_status",
            crate::deopt::jit_array_push1_status as *const u8,
        );
    }
    if facts.array_mutator_object_push_direct
        || facts.array_mutator_factory_object_push_direct
        || facts.parser_state_this_prop_array_push_local_value_contract
    {
        jit_builder.symbol(
            "jit_array_push1_obj",
            crate::deopt::jit_array_push1_obj as *const u8,
        );
    }
    if facts.array_mutator_factory_object_push_direct {
        jit_builder.symbol(
            "jit_array_push1_obj_status",
            crate::deopt::jit_array_push1_obj_status as *const u8,
        );
    }
    if facts.array_mutator_object_pop_contract {
        jit_builder.symbol(
            "jit_array_pop_obj",
            crate::deopt::jit_array_pop_obj as *const u8,
        );
    }
    if facts.array_mutator_owned_string_push_contract {
        jit_builder.symbol(
            "jit_array_push1_owned_string",
            crate::deopt::jit_array_push1_owned_string as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push1_owned_string_status",
            crate::deopt::jit_array_push1_owned_string_status as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push1_literal_concat_value",
            crate::deopt::jit_array_push1_literal_concat_value as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push1_literal_concat_value_nostore",
            crate::deopt::jit_array_push1_literal_concat_value_nostore as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push1_literal_concat_i64_nostore",
            crate::deopt::jit_array_push1_literal_concat_i64_nostore as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push1_literal_concat_i64_no_len_update",
            crate::deopt::jit_array_push1_literal_concat_i64_no_len_update as *const u8,
        );
        jit_builder.symbol(
            "jit_array_push_method_epoch",
            crate::deopt::jit_array_push_method_epoch as *const u8,
        );
        jit_builder.symbol(
            "jit_array_virtual_length_read",
            crate::deopt::jit_array_virtual_length_read as *const u8,
        );
        jit_builder.symbol(
            "jit_array_virtual_length_writeback",
            crate::deopt::jit_array_virtual_length_writeback as *const u8,
        );
    }
    if facts.has_array_is_array_static {
        jit_builder.symbol(
            "jit_array_is_array",
            crate::deopt::jit_array_is_array as *const u8,
        );
    }
}

pub(super) struct CallDirectUpvalueSymbolPrebindingFacts {
    pub(super) has_call_direct: bool,
    pub(super) has_aria_parent_predicate_fusion: bool,
}

impl CallDirectUpvalueSymbolPrebindingFacts {
    fn should_register(&self) -> bool {
        self.has_call_direct || self.has_aria_parent_predicate_fusion
    }
}

pub(super) fn register_call_direct_upvalue_symbols(
    jit_builder: &mut JITBuilder,
    facts: CallDirectUpvalueSymbolPrebindingFacts,
) {
    if facts.should_register() {
        jit_builder.symbol(
            "jit_call_direct0",
            crate::deopt::jit_call_direct0 as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1",
            crate::deopt::jit_call_direct1 as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call1",
            crate::deopt::jit_captured_upvalue_call1 as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call1_const",
            crate::deopt::jit_captured_upvalue_call1_const as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call0",
            crate::deopt::jit_captured_upvalue_call0 as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call0_objret",
            crate::deopt::jit_captured_upvalue_call0_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_string_from_code_point",
            crate::deopt::jit_captured_upvalue_string_from_code_point as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_predicate_call2",
            crate::deopt::jit_captured_upvalue_predicate_call2 as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_affine_charcode_strict_eq",
            crate::deopt::jit_captured_upvalue_affine_charcode_strict_eq as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_range_helper_predicate",
            crate::deopt::jit_captured_upvalue_range_helper_predicate as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_affine_helper_const_strict_eq",
            crate::deopt::jit_captured_upvalue_affine_helper_const_strict_eq as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_affine_helper_predicate",
            crate::deopt::jit_captured_upvalue_affine_helper_predicate as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_comment_directive_helper",
            crate::deopt::jit_captured_comment_directive_helper as *const u8,
        );
        jit_builder.symbol(
            "jit_call_indexed_direct1",
            crate::deopt::jit_call_indexed_direct1 as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1_void",
            crate::deopt::jit_call_direct1_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct0_objret",
            crate::deopt::jit_call_direct0_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct0_value_store_dead_upvalue",
            crate::deopt::jit_call_direct0_value_store_dead_upvalue as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call0_value_store_dead",
            crate::deopt::jit_captured_upvalue_call0_value_store_dead as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call0_pop_token_return",
            crate::deopt::jit_captured_upvalue_call0_pop_token_return as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_call1_bool_value_store_keep",
            crate::deopt::jit_captured_upvalue_call1_bool_value_store_keep as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1_value_store_dead_lanes_upvalue",
            crate::deopt::jit_call_direct1_value_store_dead_lanes_upvalue as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_value_store_dead_lanes_upvalue",
            crate::deopt::jit_call_direct2_value_store_dead_lanes_upvalue as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct3_numret_lanes",
            crate::deopt::jit_call_direct3_numret_lanes as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct3_value_store_dead_lanes_upvalue",
            crate::deopt::jit_call_direct3_value_store_dead_lanes_upvalue as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct4_value_store_dead_lanes_upvalue",
            crate::deopt::jit_call_direct4_value_store_dead_lanes_upvalue as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_not",
            crate::deopt::jit_captured_upvalue_not as *const u8,
        );
        jit_builder.symbol(
            "jit_value_store_dead_lane_upvalue",
            crate::deopt::jit_value_store_dead_lane_upvalue as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_copy_dead",
            crate::deopt::jit_captured_upvalue_copy_dead as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_ge",
            crate::deopt::jit_captured_upvalue_ge as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_lt",
            crate::deopt::jit_captured_upvalue_lt as *const u8,
        );
        jit_builder.symbol(
            "jit_local_captured_upvalue_lt",
            crate::deopt::jit_local_captured_upvalue_lt as *const u8,
        );
        jit_builder.symbol(
            "jit_local_captured_upvalue_scaled_lt",
            crate::deopt::jit_local_captured_upvalue_scaled_lt as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_const_strict_eq",
            crate::deopt::jit_captured_upvalue_const_strict_eq as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_string_const_strict_eq",
            crate::deopt::jit_captured_upvalue_string_const_strict_eq as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_bitmask_truthy",
            crate::deopt::jit_captured_upvalue_bitmask_truthy as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_numeric_truthy_bitmask_keep_chain",
            crate::deopt::jit_captured_upvalue_numeric_truthy_bitmask_keep_chain as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_bitor_store_dead",
            crate::deopt::jit_captured_upvalue_bitor_store_dead as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_add_store_dead",
            crate::deopt::jit_captured_upvalue_add_store_dead as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_post_inc_store_dead",
            crate::deopt::jit_captured_upvalue_post_inc_store_dead as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_bool",
            crate::deopt::jit_captured_upvalue_bool as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1_objret",
            crate::deopt::jit_call_direct1_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1_obj_objret",
            crate::deopt::jit_call_direct1_obj_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1_objret_nonnull_guard",
            crate::deopt::jit_call_direct1_objret_nonnull_guard as *const u8,
        );
    }
}

pub(super) struct HostDirectCallSymbolPrebindingFacts {
    pub(super) has_call_direct: bool,
    pub(super) has_aria_parent_predicate_fusion: bool,
}

impl HostDirectCallSymbolPrebindingFacts {
    fn should_register(&self) -> bool {
        self.has_call_direct || self.has_aria_parent_predicate_fusion
    }
}

pub(super) fn register_host_direct_call_symbols(
    jit_builder: &mut JITBuilder,
    facts: HostDirectCallSymbolPrebindingFacts,
) {
    if facts.should_register() {
        jit_builder.symbol(
            "jit_host_method1_objret",
            crate::deopt::jit_host_method1_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method2_objret",
            crate::deopt::jit_host_method2_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method2_void",
            crate::deopt::jit_host_method2_void as *const u8,
        );
        jit_builder.symbol(
            "jit_host_map_string_key_increment",
            crate::deopt::jit_host_map_string_key_increment as *const u8,
        );
        jit_builder.symbol(
            "jit_host_map_substr_key_increment",
            crate::deopt::jit_host_map_substr_key_increment as *const u8,
        );
        jit_builder.symbol(
            "jit_host_map_substr_key_increment_num",
            crate::deopt::jit_host_map_substr_key_increment_num as *const u8,
        );
        jit_builder.symbol(
            "jit_host_map_substr_key_increment_batch",
            crate::deopt::jit_host_map_substr_key_increment_batch as *const u8,
        );
        jit_builder.symbol(
            "jit_host_map_storage_identity",
            crate::deopt::jit_host_map_storage_identity as *const u8,
        );
        jit_builder.symbol(
            "jit_host_map_storage_slice_key_increment",
            crate::deopt::jit_host_map_storage_slice_key_increment as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method0_numret",
            crate::deopt::jit_host_method0_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method1_numret",
            crate::deopt::jit_host_method1_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_helper_deopt_pending",
            crate::deopt::jit_helper_deopt_pending as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method2_tagged_numret",
            crate::deopt::jit_host_method2_tagged_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method3_tagged_numret",
            crate::deopt::jit_host_method3_tagged_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method1_obj_numret",
            crate::deopt::jit_host_method1_obj_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method1_string",
            crate::deopt::jit_host_method1_string as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method2_string",
            crate::deopt::jit_host_method2_string as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method2_string_len",
            crate::deopt::jit_host_method2_string_len as *const u8,
        );
        jit_builder.symbol(
            "jit_host_method4_string",
            crate::deopt::jit_host_method4_string as *const u8,
        );
        jit_builder.symbol(
            "jit_host_global_object",
            crate::deopt::jit_host_global_object as *const u8,
        );
        jit_builder.symbol(
            "jit_host_global_instanceof",
            crate::deopt::jit_host_global_instanceof as *const u8,
        );
        jit_builder.symbol(
            "jit_host_object_prop_string",
            crate::deopt::jit_host_object_prop_string as *const u8,
        );
        jit_builder.symbol(
            "jit_host_object_prop_numret",
            crate::deopt::jit_host_object_prop_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_object_method0_string",
            crate::deopt::jit_host_object_method0_string as *const u8,
        );
        jit_builder.symbol(
            "jit_host_object_method1_string",
            crate::deopt::jit_host_object_method1_string as *const u8,
        );
        jit_builder.symbol(
            "jit_host_construct0_objret",
            crate::deopt::jit_host_construct0_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_construct1_objret",
            crate::deopt::jit_host_construct1_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_construct1_objarg_objret",
            crate::deopt::jit_host_construct1_objarg_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_construct2_num_num_objret",
            crate::deopt::jit_host_construct2_num_num_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_construct3_obj_num_num_objret",
            crate::deopt::jit_host_construct3_obj_num_num_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_host_construct4_obj_mixed_num_num_objret",
            crate::deopt::jit_host_construct4_obj_mixed_num_num_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct1_obj",
            crate::deopt::jit_call_direct1_obj as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method1_obj_bool",
            crate::deopt::jit_call_object_method1_obj_bool as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method1_mixed_bool",
            crate::deopt::jit_call_object_method1_mixed_bool as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method1_mixed_numret",
            crate::deopt::jit_call_object_method1_mixed_numret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method1_mixed_objret",
            crate::deopt::jit_call_object_method1_mixed_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method1_mixed_void",
            crate::deopt::jit_call_object_method1_mixed_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method2_mixed_bool",
            crate::deopt::jit_call_object_method2_mixed_bool as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method2_mixed_objret",
            crate::deopt::jit_call_object_method2_mixed_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method2_mixed_void",
            crate::deopt::jit_call_object_method2_mixed_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method3_mixed_bool",
            crate::deopt::jit_call_object_method3_mixed_bool as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method3_mixed_objret",
            crate::deopt::jit_call_object_method3_mixed_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method5_mixed_objret",
            crate::deopt::jit_call_object_method5_mixed_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method4_mixed_objret",
            crate::deopt::jit_call_object_method4_mixed_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method4_mixed_bool",
            crate::deopt::jit_call_object_method4_mixed_bool as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method4_mixed_void",
            crate::deopt::jit_call_object_method4_mixed_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method6_mixed_void",
            crate::deopt::jit_call_object_method6_mixed_void as *const u8,
        );
        jit_builder.symbol(
            "jit_stable_function_call3_mixed",
            crate::deopt::jit_stable_function_call3_mixed as *const u8,
        );
        jit_builder.symbol(
            "jit_stable_function_call2_mixed",
            crate::deopt::jit_stable_function_call2_mixed as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method1_obj_void",
            crate::deopt::jit_call_object_method1_obj_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method0_void",
            crate::deopt::jit_call_object_method0_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method0_objret",
            crate::deopt::jit_call_object_method0_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_object_method0_numret",
            crate::deopt::jit_call_object_method0_numret as *const u8,
        );
        if env_flag_truthy("CRUFT_LEJIT_METHOD0_NUMRET_STABLE_ENTRY_CELL_CONSUMER") {
            jit_builder.symbol(
                "jit_method0_numret_stable_entry_cell_lookup",
                crate::deopt::jit_method0_numret_stable_entry_cell_lookup as *const u8,
            );
        }
        jit_builder.symbol(
            "jit_call_direct2_obj_num_objret",
            crate::deopt::jit_call_direct2_obj_num_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_num_num_objret",
            crate::deopt::jit_call_direct2_num_num_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_obj_num",
            crate::deopt::jit_call_direct2_obj_num as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_obj_num_void",
            crate::deopt::jit_call_direct2_obj_num_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_mixed_void",
            crate::deopt::jit_call_direct2_mixed_void as *const u8,
        );
        jit_builder.symbol(
            "jit_nbody_advance_many_obj_num_void",
            crate::deopt::jit_nbody_advance_many_obj_num_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct3_diag_obj_num_mixed_void",
            crate::deopt::jit_call_direct3_diag_obj_num_mixed_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct3_obj_obj_obj_void",
            crate::deopt::jit_call_direct3_obj_obj_obj_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct3_obj_obj_obj_objret",
            crate::deopt::jit_call_direct3_obj_obj_obj_objret as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_num_num",
            crate::deopt::jit_call_direct2_num_num as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_num_num_void",
            crate::deopt::jit_call_direct2_num_num_void as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_obj_obj_predicate",
            crate::deopt::jit_call_direct2_obj_obj_predicate as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_obj_num_predicate",
            crate::deopt::jit_call_direct2_obj_num_predicate as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_num_obj_predicate",
            crate::deopt::jit_call_direct2_num_obj_predicate as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_num_obj",
            crate::deopt::jit_call_direct2_num_obj as *const u8,
        );
        jit_builder.symbol(
            "jit_direct_call_completion_status",
            crate::deopt::jit_direct_call_completion_status as *const u8,
        );
        jit_builder.symbol(
            "jit_direct_call_begin",
            crate::deopt::jit_direct_call_begin as *const u8,
        );
        jit_builder.symbol(
            "jit_packed_range_membership_dense_ptr",
            crate::deopt::jit_packed_range_membership_dense_ptr as *const u8,
        );
        jit_builder.symbol(
            "jit_packed_range_membership_dense_len",
            crate::deopt::jit_packed_range_membership_dense_len as *const u8,
        );
        jit_builder.symbol(
            "jit_call_direct2_prop_predicate",
            crate::deopt::jit_call_direct2_prop_predicate as *const u8,
        );
        jit_builder.symbol(
            "jit_aria_parent_predicate_fusion",
            crate::deopt::jit_aria_parent_predicate_fusion as *const u8,
        );
        if aria_generated_constraints_element_string_content_comparison_enabled() {
            jit_builder.symbol(
                "jit_aria_string_content_eq",
                crate::deopt::jit_aria_string_content_eq as *const u8,
            );
        }
    }
}

pub(super) fn register_captured_call_leaf_symbols(
    jit_builder: &mut JITBuilder,
    has_captured_call_leaf: bool,
) {
    if has_captured_call_leaf {
        jit_builder.symbol(
            "jit_call_captured_add_arg_store",
            crate::deopt::jit_call_captured_add_arg_store as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_numeric_guard",
            crate::deopt::jit_call_captured_numeric_guard as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_lcg_ratio",
            crate::deopt::jit_call_captured_lcg_ratio as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_string_char_code_at",
            crate::deopt::jit_call_captured_string_char_code_at as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_string_char_code_at_upvalue_index",
            crate::deopt::jit_call_captured_string_char_code_at_upvalue_index as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_charcode_eq_advance",
            crate::deopt::jit_call_captured_charcode_eq_advance as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_charcode_eq_advance_i64",
            crate::deopt::jit_call_captured_charcode_eq_advance_i64 as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_ascii_ident_advance",
            crate::deopt::jit_call_captured_ascii_ident_advance as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_numeric_set",
            crate::deopt::jit_call_captured_numeric_set as *const u8,
        );
        jit_builder.symbol(
            "jit_call_captured_numeric_get",
            crate::deopt::jit_call_captured_numeric_get as *const u8,
        );
    }
}

pub(super) struct BufferBridgeSymbolPrebindingFacts {
    pub(super) has_buffer_write_u32be_integer_bridge: bool,
    pub(super) has_buffer_write_u32le_integer_bridge: bool,
    pub(super) has_buffer_write_u8_integer_bridge: bool,
    pub(super) has_buffer_write_u16be_integer_bridge: bool,
    pub(super) has_buffer_write_u16le_integer_bridge: bool,
    pub(super) has_buffer_numeric_read_integer_bridge: bool,
}

pub(super) fn register_buffer_bridge_symbols(
    jit_builder: &mut JITBuilder,
    facts: BufferBridgeSymbolPrebindingFacts,
) {
    if facts.has_buffer_write_u32be_integer_bridge {
        jit_builder.symbol(
            "jit_buffer_write_u32be_u32_offset",
            crate::deopt::jit_buffer_write_u32be_u32_offset as *const u8,
        );
    }
    if facts.has_buffer_write_u32le_integer_bridge {
        jit_builder.symbol(
            "jit_buffer_write_u32le_u32_offset",
            crate::deopt::jit_buffer_write_u32le_u32_offset as *const u8,
        );
    }
    if facts.has_buffer_write_u8_integer_bridge {
        jit_builder.symbol(
            "jit_buffer_write_u8_u32_offset",
            crate::deopt::jit_buffer_write_u8_u32_offset as *const u8,
        );
    }
    if facts.has_buffer_write_u16be_integer_bridge {
        jit_builder.symbol(
            "jit_buffer_write_u16be_u32_offset",
            crate::deopt::jit_buffer_write_u16be_u32_offset as *const u8,
        );
    }
    if facts.has_buffer_write_u16le_integer_bridge {
        jit_builder.symbol(
            "jit_buffer_write_u16le_u32_offset",
            crate::deopt::jit_buffer_write_u16le_u32_offset as *const u8,
        );
    }
    if facts.has_buffer_numeric_read_integer_bridge {
        jit_builder.symbol(
            "jit_buffer_read_u8_integer_offset",
            crate::deopt::jit_buffer_read_u8_integer_offset as *const u8,
        );
        jit_builder.symbol(
            "jit_buffer_read_u16be_integer_offset",
            crate::deopt::jit_buffer_read_u16be_integer_offset as *const u8,
        );
        jit_builder.symbol(
            "jit_buffer_read_u16le_integer_offset",
            crate::deopt::jit_buffer_read_u16le_integer_offset as *const u8,
        );
        jit_builder.symbol(
            "jit_buffer_read_u32be_integer_offset",
            crate::deopt::jit_buffer_read_u32be_integer_offset as *const u8,
        );
        jit_builder.symbol(
            "jit_buffer_read_u32le_integer_offset",
            crate::deopt::jit_buffer_read_u32le_integer_offset as *const u8,
        );
        jit_builder.symbol(
            "jit_buffer_read_i32be_integer_offset",
            crate::deopt::jit_buffer_read_i32be_integer_offset as *const u8,
        );
    }
}

pub(super) struct NumericStringScannerSymbolPrebindingFacts {
    pub(super) has_mod: bool,
    pub(super) has_helper_coercion_relational_lt: bool,
    pub(super) has_helper_coercion_relational_op: bool,
    pub(super) has_string_from_char_code: bool,
    pub(super) has_scanner_charcode_isdigit_pair: bool,
    pub(super) has_string_ctor: bool,
    pub(super) has_primitive_number_to_radix_string: bool,
    pub(super) has_string_literal: bool,
    pub(super) has_string_local_const_strict_eq: bool,
    pub(super) has_string_local_strict_eq: bool,
    pub(super) has_owned_string_result_length: bool,
    pub(super) has_owned_string_result_charcode: bool,
    pub(super) has_string_fnv1a_update_owned_value: bool,
    pub(super) has_string_concat_owned_result: bool,
    pub(super) has_string_concat_owned_value: bool,
    pub(super) has_string_append_primitive_code_unit: bool,
    pub(super) has_string_append_primitive_ascii_ident_run: bool,
    pub(super) has_string_append_primitive_ascii_non_ident_gt32_run: bool,
    pub(super) string_append_direct_ascii_code_unit: bool,
    pub(super) has_getindex_string: bool,
    pub(super) has_primitive_string_index_read: bool,
    pub(super) css_site813_hash_unit_trace: bool,
    pub(super) css_site813_hash_store_trace: bool,
    pub(super) css_site813_charcode_gate_trace: bool,
    pub(super) has_to_number_index: bool,
    pub(super) has_regexp_exec_global_object_or_null_ic: bool,
    pub(super) has_regexp_match_length_add: bool,
    pub(super) has_string_comma_if_truthy: bool,
    pub(super) has_destructuring_iter_open_obj: bool,
    pub(super) has_destructuring_iter_close: bool,
    pub(super) has_forof_fastnext: bool,
    pub(super) has_new_object: bool,
    pub(super) has_new_array: bool,
    pub(super) has_init_index: bool,
    pub(super) has_initprop_object: bool,
}

pub(super) fn register_numeric_string_scanner_symbols(
    jit_builder: &mut JITBuilder,
    facts: NumericStringScannerSymbolPrebindingFacts,
) {
    if facts.has_mod {
        jit_builder.symbol("jit_number_mod", crate::deopt::jit_number_mod as *const u8);
    }
    if facts.has_helper_coercion_relational_lt {
        jit_builder.symbol(
            "jit_helper_coercion_relational_lt",
            crate::deopt::jit_helper_coercion_relational_lt as *const u8,
        );
    }
    if facts.has_helper_coercion_relational_op {
        jit_builder.symbol(
            "jit_helper_coercion_relational_op",
            crate::deopt::jit_helper_coercion_relational_op as *const u8,
        );
    }
    if facts.has_string_from_char_code {
        jit_builder.symbol(
            "jit_string_from_char_code",
            crate::deopt::jit_string_from_char_code as *const u8,
        );
        jit_builder.symbol(
            "jit_string_from_code_point",
            crate::deopt::jit_string_from_code_point as *const u8,
        );
    }
    if facts.has_scanner_charcode_isdigit_pair {
        jit_builder.symbol(
            "jit_scanner_charcode_isdigit_pair",
            crate::deopt::jit_scanner_charcode_isdigit_pair as *const u8,
        );
    }
    if facts.has_string_ctor {
        jit_builder.symbol(
            "jit_string_ctor",
            crate::deopt::jit_string_ctor as *const u8,
        );
    }
    if facts.has_primitive_number_to_radix_string {
        jit_builder.symbol(
            "jit_primitive_number_to_radix_string",
            crate::deopt::jit_primitive_number_to_radix_string as *const u8,
        );
    }
    if facts.has_string_literal {
        jit_builder.symbol(
            "jit_string_literal",
            crate::deopt::jit_string_literal as *const u8,
        );
    }
    if facts.has_string_local_const_strict_eq {
        jit_builder.symbol(
            "jit_string_local_const_strict_eq",
            crate::deopt::jit_string_local_const_strict_eq as *const u8,
        );
    }
    if facts.has_string_local_strict_eq {
        jit_builder.symbol(
            "jit_string_local_strict_eq",
            crate::deopt::jit_string_local_strict_eq as *const u8,
        );
    }
    if facts.has_owned_string_result_length {
        jit_builder.symbol(
            "jit_owned_string_result_len",
            crate::deopt::jit_owned_string_result_len as *const u8,
        );
        jit_builder.symbol(
            "jit_owned_string_result_len_i64",
            crate::deopt::jit_owned_string_result_len_i64 as *const u8,
        );
    }
    if facts.has_owned_string_result_charcode {
        jit_builder.symbol(
            "jit_owned_string_result_char_code_at",
            crate::deopt::jit_owned_string_result_char_code_at as *const u8,
        );
        jit_builder.symbol(
            "jit_owned_string_result_direct_data_ptr",
            crate::deopt::jit_owned_string_result_direct_data_ptr as *const u8,
        );
        jit_builder.symbol(
            "jit_owned_string_result_direct_len",
            crate::deopt::jit_owned_string_result_direct_len as *const u8,
        );
    }
    if facts.has_string_fnv1a_update_owned_value {
        jit_builder.symbol(
            "jit_string_fnv1a_update_owned_value",
            crate::deopt::jit_string_fnv1a_update_owned_value as *const u8,
        );
    }
    if facts.has_string_concat_owned_result {
        jit_builder.symbol(
            "jit_string_concat_owned_result",
            crate::deopt::jit_string_concat_owned_result as *const u8,
        );
        jit_builder.symbol(
            "jit_string_concat_owned_result_writeback",
            crate::deopt::jit_string_concat_owned_result_writeback as *const u8,
        );
    }
    if facts.has_string_concat_owned_value {
        jit_builder.symbol(
            "jit_string_concat_owned_value",
            crate::deopt::jit_string_concat_owned_value as *const u8,
        );
        jit_builder.symbol(
            "jit_string_concat_value_owned",
            crate::deopt::jit_string_concat_value_owned as *const u8,
        );
        jit_builder.symbol(
            "jit_string_concat_owned_value_writeback",
            crate::deopt::jit_string_concat_owned_value_writeback as *const u8,
        );
        jit_builder.symbol(
            "jit_string_literal_concat_value",
            crate::deopt::jit_string_literal_concat_value as *const u8,
        );
        jit_builder.symbol(
            "jit_string_builder_row_literal_local_mod_literal_local",
            crate::deopt::jit_string_builder_row_literal_local_mod_literal_local as *const u8,
        );
        jit_builder.symbol(
            "jit_captured_upvalue_string_add",
            crate::deopt::jit_captured_upvalue_string_add as *const u8,
        );
        jit_builder.symbol(
            "jit_string_concat_owned_value_preserve_right",
            crate::deopt::jit_string_concat_owned_value_preserve_right as *const u8,
        );
    }
    if facts.has_string_append_primitive_code_unit
        || facts.has_string_append_primitive_ascii_ident_run
        || facts.has_string_append_primitive_ascii_non_ident_gt32_run
    {
        jit_builder.symbol(
            "jit_string_append_primitive_code_unit",
            crate::deopt::jit_string_append_primitive_code_unit as *const u8,
        );
    }
    if facts.string_append_direct_ascii_code_unit {
        jit_builder.symbol(
            "jit_string_append_primitive_direct_ascii_code_unit",
            crate::deopt::jit_string_append_primitive_direct_ascii_code_unit as *const u8,
        );
    }
    if facts.has_string_append_primitive_ascii_ident_run {
        jit_builder.symbol(
            "jit_primitive_string_ascii_ident_run_len",
            crate::deopt::jit_primitive_string_ascii_ident_run_len as *const u8,
        );
        jit_builder.symbol(
            "jit_string_append_primitive_ascii_ident_run",
            crate::deopt::jit_string_append_primitive_ascii_ident_run as *const u8,
        );
    }
    if facts.has_string_append_primitive_ascii_non_ident_gt32_run {
        jit_builder.symbol(
            "jit_primitive_string_ascii_non_ident_gt32_run_len",
            crate::deopt::jit_primitive_string_ascii_non_ident_gt32_run_len as *const u8,
        );
        jit_builder.symbol(
            "jit_string_append_primitive_ascii_non_ident_gt32_run",
            crate::deopt::jit_string_append_primitive_ascii_non_ident_gt32_run as *const u8,
        );
    }
    if facts.has_getindex_string {
        jit_builder.symbol(
            "jit_getindex_string_on_object",
            crate::deopt::jit_getindex_string_on_object as *const u8,
        );
    }
    if facts.has_primitive_string_index_read {
        jit_builder.symbol(
            "jit_primitive_string_index_owned",
            crate::deopt::jit_primitive_string_index_owned as *const u8,
        );
    }
    if facts.css_site813_hash_unit_trace {
        jit_builder.symbol(
            "jit_css_site813_hash_unit_trace",
            crate::deopt::jit_css_site813_hash_unit_trace as *const u8,
        );
    }
    if facts.css_site813_hash_store_trace {
        jit_builder.symbol(
            "jit_css_site813_hash_store_trace",
            crate::deopt::jit_css_site813_hash_store_trace as *const u8,
        );
    }
    if facts.css_site813_charcode_gate_trace {
        jit_builder.symbol(
            "jit_css_site813_charcode_gate_trace",
            crate::deopt::jit_css_site813_charcode_gate_trace as *const u8,
        );
    }
    if facts.has_to_number_index {
        jit_builder.symbol(
            "jit_to_number_index",
            crate::deopt::jit_to_number_index as *const u8,
        );
    }
    if facts.has_regexp_exec_global_object_or_null_ic {
        jit_builder.symbol(
            "jit_regexp_exec_global_object_or_null_ic",
            crate::deopt::jit_regexp_exec_global_object_or_null_ic as *const u8,
        );
    }
    if facts.has_regexp_match_length_add {
        jit_builder.symbol(
            "jit_regexp_match_length_count",
            crate::deopt::jit_regexp_match_length_count as *const u8,
        );
    }
    if facts.has_string_comma_if_truthy {
        jit_builder.symbol(
            "jit_string_comma_if_truthy",
            crate::deopt::jit_string_comma_if_truthy as *const u8,
        );
    }
    if facts.has_destructuring_iter_open_obj {
        jit_builder.symbol(
            "jit_destr_iter_open_obj",
            crate::deopt::jit_destr_iter_open_obj as *const u8,
        );
    }
    if facts.has_destructuring_iter_close {
        jit_builder.symbol(
            "jit_destr_iter_close",
            crate::deopt::jit_destr_iter_close as *const u8,
        );
    }
    if facts.has_forof_fastnext {
        jit_builder.symbol(
            "jit_forof_fastnext_object",
            crate::deopt::jit_forof_fastnext_object as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_object_status",
            crate::deopt::jit_forof_fastnext_object_status as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_commit",
            crate::deopt::jit_forof_fastnext_collection_commit as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_pair_destructure",
            crate::deopt::jit_forof_fastnext_collection_pair_destructure as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_pair_publish_commit",
            crate::deopt::jit_forof_fastnext_collection_pair_publish_commit as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_map_entry_parts_publish_commit",
            crate::deopt::jit_forof_fastnext_collection_map_entry_parts_publish_commit as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_map_storage_entry_publish",
            crate::deopt::jit_forof_fastnext_collection_map_storage_entry_publish as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_map_storage_entry_publish_direct_carrier",
            crate::deopt::jit_forof_fastnext_collection_map_storage_entry_publish_direct_carrier
                as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_map_storage_entry_published_commit",
            crate::deopt::jit_forof_fastnext_collection_map_storage_entry_published_commit
                as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_map_storage_generated_cursor_commit",
            crate::deopt::jit_forof_fastnext_collection_map_storage_generated_cursor_commit
                as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_collection_map_storage_stable_producer_handoff_witness",
            crate::deopt::jit_forof_fastnext_collection_map_storage_stable_producer_handoff_witness
                as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_scalar",
            crate::deopt::jit_forof_fastnext_scalar as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_scalar_status",
            crate::deopt::jit_forof_fastnext_scalar_status as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_pair_payload_status",
            crate::deopt::jit_forof_fastnext_pair_payload_status as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_pair_key_handle",
            crate::deopt::jit_forof_fastnext_pair_key_handle as *const u8,
        );
        jit_builder.symbol(
            "jit_forof_fastnext_pair_value",
            crate::deopt::jit_forof_fastnext_pair_value as *const u8,
        );
    }
    if facts.has_new_object {
        jit_builder.symbol("jit_new_object", crate::deopt::jit_new_object as *const u8);
    }
    if facts.has_new_array {
        jit_builder.symbol("jit_new_array", crate::deopt::jit_new_array as *const u8);
    }
    if facts.has_init_index {
        jit_builder.symbol(
            "jit_initindex_on_array",
            crate::deopt::jit_initindex_on_array as *const u8,
        );
    }
    if facts.has_initprop_object {
        jit_builder.symbol(
            "jit_initprop_object_on_object",
            crate::deopt::jit_initprop_object_on_object as *const u8,
        );
        jit_builder.symbol(
            "jit_initprop_value_on_object",
            crate::deopt::jit_initprop_value_on_object as *const u8,
        );
    }
}

pub(super) fn register_ic_table_symbols(jit_builder: &mut JITBuilder, ic_entry_used: &[bool]) {

    for (i, entry) in crate::ic_table::IC_TABLE.iter().enumerate() {
        if ic_entry_used[i] {
            jit_builder.symbol(entry.extern_name, entry.extern_ptr);
        }
    }
}
