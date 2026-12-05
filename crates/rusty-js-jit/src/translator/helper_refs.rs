use cranelift_codegen::ir::FuncRef;
use cranelift_frontend::FunctionBuilder;
use cranelift_jit::JITModule;
use cranelift_module::{FuncId, Module};

pub(super) struct DeoptGeneratedHelperRefs {
    pub(super) trip_ref: Option<FuncRef>,
    pub(super) generated_value_fact_counter_ref: Option<FuncRef>,
    pub(super) trip_with_frame_base_ref: Option<FuncRef>,
}

pub(super) struct PropertyHelperRefs {
    pub(super) getprop_ref: Option<FuncRef>,
    pub(super) getprop_number_f64_ref: Option<FuncRef>,
    pub(super) getprop_number_f64_sentinel_ref: Option<FuncRef>,
    pub(super) getprop_number_f64_with_deopt_site_ref: Option<FuncRef>,
    pub(super) getprop_value_tag_ref: Option<FuncRef>,
    pub(super) getprop_value_lane_ref: Option<FuncRef>,
    pub(super) getprop_object_ref: Option<FuncRef>,
    pub(super) getprop_object_with_deopt_site_ref: Option<FuncRef>,
    pub(super) getprop_object_payload_cell_ref: Option<FuncRef>,
    pub(super) getprop_object_payload_cell_last_index_ref: Option<FuncRef>,
    pub(super) getprop_object_or_null_ref: Option<FuncRef>,
    pub(super) getprop_string_ref: Option<FuncRef>,
    pub(super) getprop_truthy_ref: Option<FuncRef>,
    pub(super) getprop_truthy_boolean_cell_ref: Option<FuncRef>,
    pub(super) helper_coercion_relational_lt_ref: Option<FuncRef>,
    pub(super) helper_coercion_relational_op_ref: Option<FuncRef>,
    pub(super) cwc_string_prop_len_ref: Option<FuncRef>,
    pub(super) cwc_boolean_prop_as_number_ref: Option<FuncRef>,
    pub(super) direct_call_obj_prop_add_const_ref: Option<FuncRef>,
    pub(super) string_prop_strict_eq_ref: Option<FuncRef>,
    pub(super) entry_this_string_prop_const_strict_eq_ref: Option<FuncRef>,
    pub(super) mwor_getprop_ref: Option<FuncRef>,
}

pub(super) struct IndexedStringHelperRefs {
    pub(super) getindex_ref: Option<FuncRef>,
    pub(super) getindex_number_f64_with_deopt_site_ref: Option<FuncRef>,
    pub(super) getindex_obj_ref: Option<FuncRef>,
    pub(super) getindex_obj_with_deopt_site_ref: Option<FuncRef>,
    pub(super) for_in_keys_object_ref: Option<FuncRef>,
    pub(super) getindex_symbol_obj_ref: Option<FuncRef>,
    pub(super) in_owned_string_key_on_object_ref: Option<FuncRef>,
    pub(super) indexed_prototype_epoch_ref: Option<FuncRef>,
    pub(super) getprop_string_payload_cell_ref: Option<FuncRef>,
    pub(super) getprop_string_boolean_cell_ref: Option<FuncRef>,
    pub(super) typed_array_data_ptr_ref: Option<FuncRef>,
    pub(super) typed_array_len_ref: Option<FuncRef>,
    pub(super) typed_array_kind_ref: Option<FuncRef>,
    pub(super) typed_array_byte_mask_xor_inplace_ref: Option<FuncRef>,
    pub(super) typed_array_byte_mask_xor_source_output_ref: Option<FuncRef>,
    pub(super) typed_array_site320_full_continuation_kernel_ref: Option<FuncRef>,
    pub(super) typed_array_site320_trip_point_trace_ref: Option<FuncRef>,
    pub(super) buffer_backing_epoch_ref: Option<FuncRef>,
    pub(super) string_direct_kind_ref: Option<FuncRef>,
    pub(super) string_direct_data_ptr_ref: Option<FuncRef>,
    pub(super) string_direct_len_ref: Option<FuncRef>,
    pub(super) string_direct_published_data_ptr_ref: Option<FuncRef>,
    pub(super) string_direct_published_len_ref: Option<FuncRef>,
    pub(super) css_site813_hash_unit_trace_ref: Option<FuncRef>,
    pub(super) css_site813_hash_store_trace_ref: Option<FuncRef>,
    pub(super) css_site813_charcode_gate_trace_ref: Option<FuncRef>,
    pub(super) raw_getindex_ref: Option<FuncRef>,
}

pub(super) struct WriteHelperRefs {
    pub(super) setprop_ref: Option<FuncRef>,
    pub(super) setprop_status_ref: Option<FuncRef>,
    pub(super) setprop_fresh_data_add_status_ref: Option<FuncRef>,
    pub(super) setprop_fresh_string_data_add_status_ref: Option<FuncRef>,
    pub(super) setprop_fresh_value_data_add_status_ref: Option<FuncRef>,
    pub(super) setprop_fresh_tagged_value_data_add_status_ref: Option<FuncRef>,
    pub(super) setprop_value_status_ref: Option<FuncRef>,
    pub(super) setprop_post_write_status_ref: Option<FuncRef>,
    pub(super) setprop_shape_numeric_post_write_status_ref: Option<FuncRef>,
    pub(super) object_field_rmw_dual_status_branch_trace_ref: Option<FuncRef>,
    pub(super) object_field_rmw_raw_lookup_miss_trace_ref: Option<FuncRef>,
    pub(super) object_field_rmw_value_cell_publish_ref: Option<FuncRef>,
    pub(super) object_field_rmw_value_cell_publish_index_ref: Option<FuncRef>,
    pub(super) object_field_rmw_value_cell_site_lookup_or_publish_ref: Option<FuncRef>,
    pub(super) object_field_rmw_value_cell_receiver_set_lookup_or_publish_ref: Option<FuncRef>,
    pub(super) object_field_rmw_value_cell_lookup_ref: Option<FuncRef>,
    pub(super) set_this_prop_bool_ref: Option<FuncRef>,
    pub(super) setprop_fresh_data_add_ref: Option<FuncRef>,
    pub(super) mwor_setprop_ref: Option<FuncRef>,
    pub(super) setindex_ref: Option<FuncRef>,
    pub(super) setindex_status_ref: Option<FuncRef>,
    pub(super) setindex_obj_ref: Option<FuncRef>,
    pub(super) setindex_value_ref: Option<FuncRef>,
    pub(super) setglobal_var_ref: Option<FuncRef>,
}

pub(super) struct DirectCapturedCallHelperRefs {
    pub(super) call_direct1_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call1_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call1_const_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call0_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call0_objret_ref: Option<FuncRef>,
    pub(super) captured_upvalue_string_from_code_point_ref: Option<FuncRef>,
    pub(super) captured_upvalue_predicate_call2_ref: Option<FuncRef>,
    pub(super) captured_upvalue_affine_charcode_strict_eq_ref: Option<FuncRef>,
    pub(super) captured_upvalue_range_helper_predicate_ref: Option<FuncRef>,
    pub(super) captured_upvalue_affine_helper_const_strict_eq_ref: Option<FuncRef>,
    pub(super) captured_upvalue_affine_helper_predicate_ref: Option<FuncRef>,
    pub(super) captured_comment_directive_helper_ref: Option<FuncRef>,
    pub(super) call_indexed_direct1_ref: Option<FuncRef>,
    pub(super) call_direct1_void_ref: Option<FuncRef>,
    pub(super) call_direct0_ref: Option<FuncRef>,
    pub(super) call_direct0_value_store_dead_upvalue_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call0_value_store_dead_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call0_pop_token_return_ref: Option<FuncRef>,
    pub(super) captured_upvalue_call1_bool_value_store_keep_ref: Option<FuncRef>,
    pub(super) call_direct1_value_store_dead_lanes_upvalue_ref: Option<FuncRef>,
    pub(super) call_direct2_value_store_dead_lanes_upvalue_ref: Option<FuncRef>,
    pub(super) call_direct3_value_store_dead_lanes_upvalue_ref: Option<FuncRef>,
    pub(super) call_direct3_numret_lanes_ref: Option<FuncRef>,
    pub(super) call_direct4_value_store_dead_lanes_upvalue_ref: Option<FuncRef>,
    pub(super) captured_upvalue_not_ref: Option<FuncRef>,
    pub(super) value_store_dead_lane_upvalue_ref: Option<FuncRef>,
    pub(super) captured_upvalue_copy_dead_ref: Option<FuncRef>,
    pub(super) captured_upvalue_ge_ref: Option<FuncRef>,
    pub(super) captured_upvalue_lt_ref: Option<FuncRef>,
    pub(super) local_captured_upvalue_lt_ref: Option<FuncRef>,
    pub(super) local_captured_upvalue_scaled_lt_ref: Option<FuncRef>,
    pub(super) captured_upvalue_const_strict_eq_ref: Option<FuncRef>,
    pub(super) captured_upvalue_string_const_strict_eq_ref: Option<FuncRef>,
    pub(super) captured_upvalue_bool_ref: Option<FuncRef>,
    pub(super) captured_upvalue_bitmask_truthy_ref: Option<FuncRef>,
    pub(super) captured_upvalue_numeric_truthy_bitmask_keep_chain_ref: Option<FuncRef>,
    pub(super) captured_upvalue_bitor_store_dead_ref: Option<FuncRef>,
    pub(super) captured_upvalue_add_store_dead_ref: Option<FuncRef>,
    pub(super) captured_upvalue_post_inc_store_dead_ref: Option<FuncRef>,
    pub(super) call_direct0_objret_ref: Option<FuncRef>,
    pub(super) call_direct1_objret_ref: Option<FuncRef>,
    pub(super) call_direct1_obj_objret_ref: Option<FuncRef>,
    pub(super) call_direct1_objret_nonnull_guard_ref: Option<FuncRef>,
}

pub(super) struct HostObjectMethodHelperRefs {
    pub(super) host_method1_objret_ref: Option<FuncRef>,
    pub(super) host_method2_objret_ref: Option<FuncRef>,
    pub(super) host_method2_void_ref: Option<FuncRef>,
    pub(super) host_map_string_key_increment_ref: Option<FuncRef>,
    pub(super) host_map_substr_key_increment_ref: Option<FuncRef>,
    pub(super) host_map_substr_key_increment_num_ref: Option<FuncRef>,
    pub(super) host_map_substr_key_increment_batch_ref: Option<FuncRef>,
    pub(super) host_map_storage_identity_ref: Option<FuncRef>,
    pub(super) host_map_storage_slice_key_increment_ref: Option<FuncRef>,
    pub(super) destructuring_iter_open_obj_ref: Option<FuncRef>,
    pub(super) destructuring_iter_close_ref: Option<FuncRef>,
    pub(super) host_method0_numret_ref: Option<FuncRef>,
    pub(super) host_method1_numret_ref: Option<FuncRef>,
    pub(super) host_method2_tagged_numret_ref: Option<FuncRef>,
    pub(super) host_method3_tagged_numret_ref: Option<FuncRef>,
    pub(super) host_method1_obj_numret_ref: Option<FuncRef>,
    pub(super) array_is_array_ref: Option<FuncRef>,
    pub(super) host_method1_string_ref: Option<FuncRef>,
    pub(super) host_method2_string_ref: Option<FuncRef>,
    pub(super) host_method2_string_len_ref: Option<FuncRef>,
    pub(super) host_method4_string_ref: Option<FuncRef>,
    pub(super) host_global_object_ref: Option<FuncRef>,
    pub(super) host_global_instanceof_ref: Option<FuncRef>,
    pub(super) host_object_prop_string_ref: Option<FuncRef>,
    pub(super) host_object_prop_numret_ref: Option<FuncRef>,
    pub(super) host_object_method0_string_ref: Option<FuncRef>,
    pub(super) host_object_method1_string_ref: Option<FuncRef>,
    pub(super) host_construct0_objret_ref: Option<FuncRef>,
    pub(super) host_construct1_objret_ref: Option<FuncRef>,
    pub(super) host_construct1_objarg_objret_ref: Option<FuncRef>,
    pub(super) host_construct2_num_num_objret_ref: Option<FuncRef>,
    pub(super) host_construct3_obj_num_num_objret_ref: Option<FuncRef>,
    pub(super) host_construct4_obj_mixed_num_num_objret_ref: Option<FuncRef>,
    pub(super) call_direct1_obj_ref: Option<FuncRef>,
    pub(super) call_object_method1_obj_bool_ref: Option<FuncRef>,
    pub(super) call_object_method1_mixed_bool_ref: Option<FuncRef>,
    pub(super) call_object_method1_mixed_numret_ref: Option<FuncRef>,
    pub(super) call_object_method1_mixed_objret_ref: Option<FuncRef>,
    pub(super) call_object_method1_mixed_void_ref: Option<FuncRef>,
    pub(super) method1_void_stable_entry_cell_lookup_ref: Option<FuncRef>,
    pub(super) call_object_method2_mixed_bool_ref: Option<FuncRef>,
    pub(super) call_object_method2_mixed_objret_ref: Option<FuncRef>,
    pub(super) call_object_method2_mixed_void_ref: Option<FuncRef>,
    pub(super) call_object_method3_mixed_bool_ref: Option<FuncRef>,
    pub(super) call_object_method3_mixed_objret_ref: Option<FuncRef>,
    pub(super) call_object_method5_mixed_objret_ref: Option<FuncRef>,
    pub(super) call_object_method4_mixed_objret_ref: Option<FuncRef>,
    pub(super) call_object_method4_mixed_bool_ref: Option<FuncRef>,
    pub(super) call_object_method4_mixed_void_ref: Option<FuncRef>,
    pub(super) call_object_method6_mixed_void_ref: Option<FuncRef>,
    pub(super) stable_function_call3_mixed_ref: Option<FuncRef>,
    pub(super) stable_function_call2_mixed_ref: Option<FuncRef>,
    pub(super) call_object_method1_obj_void_ref: Option<FuncRef>,
    pub(super) call_object_method0_void_ref: Option<FuncRef>,
    pub(super) call_object_method0_objret_ref: Option<FuncRef>,
    pub(super) call_object_method0_numret_ref: Option<FuncRef>,
    pub(super) method0_numret_stable_entry_cell_lookup_ref: Option<FuncRef>,
}

pub(super) struct LeafCallHelperRefs {
    pub(super) forof_fastnext_object_ref: Option<FuncRef>,
    pub(super) forof_fastnext_object_status_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_commit_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_pair_destructure_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_pair_publish_commit_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_map_entry_parts_publish_commit_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_map_storage_entry_publish_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_map_storage_entry_publish_direct_carrier_ref:
        Option<FuncRef>,
    pub(super) forof_fastnext_collection_map_storage_entry_published_commit_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_map_storage_generated_cursor_commit_ref: Option<FuncRef>,
    pub(super) forof_fastnext_collection_map_storage_stable_producer_handoff_witness_ref:
        Option<FuncRef>,
    pub(super) forof_fastnext_scalar_ref: Option<FuncRef>,
    pub(super) forof_fastnext_scalar_status_ref: Option<FuncRef>,
    pub(super) forof_fastnext_pair_payload_status_ref: Option<FuncRef>,
    pub(super) forof_fastnext_pair_key_handle_ref: Option<FuncRef>,
    pub(super) forof_fastnext_pair_value_ref: Option<FuncRef>,
    pub(super) call_direct2_obj_num_ref: Option<FuncRef>,
    pub(super) call_direct2_obj_num_void_ref: Option<FuncRef>,
    pub(super) call_direct2_mixed_void_ref: Option<FuncRef>,
    pub(super) nbody_advance_many_obj_num_void_ref: Option<FuncRef>,
    pub(super) call_direct3_diag_obj_num_mixed_void_ref: Option<FuncRef>,
    pub(super) call_direct3_obj_obj_obj_void_ref: Option<FuncRef>,
    pub(super) call_direct3_obj_obj_obj_objret_ref: Option<FuncRef>,
    pub(super) call_direct2_obj_num_objret_ref: Option<FuncRef>,
    pub(super) call_direct2_num_num_objret_ref: Option<FuncRef>,
    pub(super) call_direct2_num_num_ref: Option<FuncRef>,
    pub(super) call_direct2_num_num_void_ref: Option<FuncRef>,
    pub(super) call_direct2_obj_obj_predicate_ref: Option<FuncRef>,
    pub(super) call_direct2_obj_num_predicate_ref: Option<FuncRef>,
    pub(super) call_direct2_obj_string_predicate_ref: Option<FuncRef>,
    pub(super) call_direct2_num_obj_predicate_ref: Option<FuncRef>,
    pub(super) call_direct2_num_obj_ref: Option<FuncRef>,
    pub(super) packed_range_membership_dense_ptr_ref: Option<FuncRef>,
    pub(super) packed_range_membership_dense_len_ref: Option<FuncRef>,
    pub(super) call_direct2_prop_predicate_ref: Option<FuncRef>,
    pub(super) aria_parent_predicate_fusion_ref: Option<FuncRef>,
    pub(super) aria_string_content_eq_ref: Option<FuncRef>,
    pub(super) call_captured_add_arg_store_ref: Option<FuncRef>,
    pub(super) call_captured_numeric_guard_ref: Option<FuncRef>,
    pub(super) call_captured_lcg_ratio_ref: Option<FuncRef>,
    pub(super) call_captured_string_char_code_at_ref: Option<FuncRef>,
    pub(super) call_captured_string_char_code_at_upvalue_index_ref: Option<FuncRef>,
    pub(super) call_captured_charcode_eq_advance_ref: Option<FuncRef>,
    pub(super) call_captured_charcode_eq_advance_i64_ref: Option<FuncRef>,
    pub(super) call_captured_ascii_ident_advance_ref: Option<FuncRef>,
    pub(super) call_captured_numeric_set_ref: Option<FuncRef>,
    pub(super) call_captured_numeric_get_ref: Option<FuncRef>,
}

pub(super) struct BufferArrayHelperRefs {
    pub(super) buffer_write_u32be_leaf_ref: Option<FuncRef>,
    pub(super) buffer_write_u32le_leaf_ref: Option<FuncRef>,
    pub(super) buffer_write_u8_leaf_ref: Option<FuncRef>,
    pub(super) buffer_write_u16be_leaf_ref: Option<FuncRef>,
    pub(super) buffer_write_u16le_leaf_ref: Option<FuncRef>,
    pub(super) buffer_read_u8_integer_ref: Option<FuncRef>,
    pub(super) buffer_read_u16be_integer_ref: Option<FuncRef>,
    pub(super) buffer_read_u16le_integer_ref: Option<FuncRef>,
    pub(super) buffer_read_u32be_integer_ref: Option<FuncRef>,
    pub(super) buffer_read_u32le_integer_ref: Option<FuncRef>,
    pub(super) buffer_read_i32be_integer_ref: Option<FuncRef>,
    pub(super) number_mod_ref: Option<FuncRef>,
    pub(super) array_push1_ref: Option<FuncRef>,
    pub(super) array_push1_status_ref: Option<FuncRef>,
    pub(super) array_push1_obj_ref: Option<FuncRef>,
    pub(super) array_push1_obj_status_ref: Option<FuncRef>,
    pub(super) array_pop_obj_ref: Option<FuncRef>,
    pub(super) array_push1_owned_string_ref: Option<FuncRef>,
    pub(super) array_push1_owned_string_status_ref: Option<FuncRef>,
    pub(super) array_push1_literal_concat_value_ref: Option<FuncRef>,
    pub(super) array_push1_literal_concat_value_nostore_ref: Option<FuncRef>,
    pub(super) array_push1_literal_concat_i64_nostore_ref: Option<FuncRef>,
    pub(super) array_push1_literal_concat_i64_no_len_update_ref: Option<FuncRef>,
    pub(super) array_push_method_epoch_ref: Option<FuncRef>,
    pub(super) array_virtual_length_read_ref: Option<FuncRef>,
    pub(super) array_virtual_length_writeback_ref: Option<FuncRef>,
}

pub(super) struct StringHelperRefs {
    pub(super) string_from_char_code_ref: Option<FuncRef>,
    pub(super) string_from_code_point_ref: Option<FuncRef>,
    pub(super) scanner_charcode_isdigit_pair_ref: Option<FuncRef>,
    pub(super) string_ctor_ref: Option<FuncRef>,
    pub(super) primitive_number_to_radix_string_ref: Option<FuncRef>,
    pub(super) string_literal_ref: Option<FuncRef>,
    pub(super) string_local_const_strict_eq_ref: Option<FuncRef>,
    pub(super) string_local_strict_eq_ref: Option<FuncRef>,
    pub(super) owned_string_result_len_ref: Option<FuncRef>,
    pub(super) owned_string_result_len_i64_ref: Option<FuncRef>,
    pub(super) owned_string_result_charcode_ref: Option<FuncRef>,
    pub(super) owned_string_result_direct_data_ptr_ref: Option<FuncRef>,
    pub(super) owned_string_result_direct_len_ref: Option<FuncRef>,
    pub(super) string_fnv1a_update_owned_value_ref: Option<FuncRef>,
    pub(super) string_concat_owned_result_ref: Option<FuncRef>,
    pub(super) string_concat_owned_result_writeback_ref: Option<FuncRef>,
    pub(super) string_concat_owned_value_ref: Option<FuncRef>,
    pub(super) string_concat_owned_value_writeback_ref: Option<FuncRef>,
    pub(super) string_concat_value_owned_ref: Option<FuncRef>,
    pub(super) string_literal_concat_value_ref: Option<FuncRef>,
    pub(super) string_builder_row_literal_local_mod_literal_local_ref: Option<FuncRef>,
    pub(super) string_concat_owned_value_preserve_right_ref: Option<FuncRef>,
    pub(super) string_append_primitive_code_unit_ref: Option<FuncRef>,
    pub(super) string_append_primitive_direct_ascii_code_unit_ref: Option<FuncRef>,
    pub(super) primitive_string_ascii_ident_run_len_ref: Option<FuncRef>,
    pub(super) string_append_primitive_ascii_ident_run_ref: Option<FuncRef>,
    pub(super) primitive_string_ascii_non_ident_gt32_run_len_ref: Option<FuncRef>,
    pub(super) string_append_primitive_ascii_non_ident_gt32_run_ref: Option<FuncRef>,
    pub(super) captured_upvalue_string_add_ref: Option<FuncRef>,
    pub(super) getindex_string_ref: Option<FuncRef>,
    pub(super) primitive_string_index_owned_ref: Option<FuncRef>,
}

pub(super) struct ScannerContinuationHelperRefs {
    pub(super) identifier_keyword_continuation_pack_ref: Option<FuncRef>,
    pub(super) identifier_keyword_hash_continuation_ref: Option<FuncRef>,
    pub(super) numeric_literal_continuation_pack_ref: Option<FuncRef>,
    pub(super) numeric_literal_total_continuation_ref: Option<FuncRef>,
    pub(super) whitespace_comment_scanner_counts_ref: Option<FuncRef>,
    pub(super) whitespace_comment_scanner_hash_ref: Option<FuncRef>,
}

pub(super) struct RegexpStringCommaHelperRefs {
    pub(super) regexp_exec_global_object_or_null_ref: Option<FuncRef>,
    pub(super) regexp_match_length_count_ref: Option<FuncRef>,
    pub(super) string_comma_if_truthy_ref: Option<FuncRef>,
}

pub(super) struct AllocationInitHelperRefs {
    pub(super) new_object_ref: Option<FuncRef>,
    pub(super) new_array_ref: Option<FuncRef>,
    pub(super) initindex_ref: Option<FuncRef>,
    pub(super) initprop_object_ref: Option<FuncRef>,
    pub(super) initprop_value_ref: Option<FuncRef>,
}

pub(super) struct IcEntryHelperRefs {
    pub(super) entry_refs: Vec<Option<FuncRef>>,
}

pub(super) fn ic_entry_and_ref(
    idx: u8,
    entry_refs: &[Option<FuncRef>],
) -> (&'static crate::ic_table::IcEntry, FuncRef) {
    let entry = &crate::ic_table::IC_TABLE[idx as usize];
    let extern_ref =
        entry_refs[idx as usize].expect("IC_TABLE entry FuncRef must be set when used");
    (entry, extern_ref)
}

pub(super) fn declare_deopt_generated_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    trip_id_opt: Option<FuncId>,
    generated_value_fact_counter_id_opt: Option<FuncId>,
    trip_with_frame_base_id_opt: Option<FuncId>,
) -> DeoptGeneratedHelperRefs {
    let trip_ref = trip_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let generated_value_fact_counter_ref = generated_value_fact_counter_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let trip_with_frame_base_ref =
        trip_with_frame_base_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));

    DeoptGeneratedHelperRefs {
        trip_ref,
        generated_value_fact_counter_ref,
        trip_with_frame_base_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_property_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    getprop_id_opt: Option<FuncId>,
    getprop_number_f64_id_opt: Option<FuncId>,
    getprop_number_f64_sentinel_id_opt: Option<FuncId>,
    getprop_number_f64_with_deopt_site_id_opt: Option<FuncId>,
    getprop_value_tag_id_opt: Option<FuncId>,
    getprop_value_lane_id_opt: Option<FuncId>,
    getprop_object_id_opt: Option<FuncId>,
    getprop_object_with_deopt_site_id_opt: Option<FuncId>,
    getprop_object_payload_cell_id_opt: Option<FuncId>,
    getprop_object_payload_cell_last_index_id_opt: Option<FuncId>,
    getprop_object_or_null_id_opt: Option<FuncId>,
    getprop_string_id_opt: Option<FuncId>,
    getprop_truthy_id_opt: Option<FuncId>,
    getprop_truthy_boolean_cell_id_opt: Option<FuncId>,
    helper_coercion_relational_lt_id_opt: Option<FuncId>,
    helper_coercion_relational_op_id_opt: Option<FuncId>,
    cwc_string_prop_len_id_opt: Option<FuncId>,
    cwc_boolean_prop_as_number_id_opt: Option<FuncId>,
    direct_call_obj_prop_add_const_id_opt: Option<FuncId>,
    string_prop_strict_eq_id_opt: Option<FuncId>,
    entry_this_string_prop_const_strict_eq_id_opt: Option<FuncId>,
    mwor_getprop_id_opt: Option<FuncId>,
) -> PropertyHelperRefs {
    let getprop_ref = getprop_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_number_f64_ref =
        getprop_number_f64_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_number_f64_sentinel_ref = getprop_number_f64_sentinel_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_number_f64_with_deopt_site_ref = getprop_number_f64_with_deopt_site_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_value_tag_ref =
        getprop_value_tag_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_value_lane_ref =
        getprop_value_lane_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_object_ref =
        getprop_object_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_object_with_deopt_site_ref = getprop_object_with_deopt_site_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_object_payload_cell_ref = getprop_object_payload_cell_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_object_payload_cell_last_index_ref = getprop_object_payload_cell_last_index_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_object_or_null_ref =
        getprop_object_or_null_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_string_ref =
        getprop_string_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_truthy_ref =
        getprop_truthy_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_truthy_boolean_cell_ref = getprop_truthy_boolean_cell_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let helper_coercion_relational_lt_ref = helper_coercion_relational_lt_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let helper_coercion_relational_op_ref = helper_coercion_relational_op_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let cwc_string_prop_len_ref =
        cwc_string_prop_len_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let cwc_boolean_prop_as_number_ref = cwc_boolean_prop_as_number_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let direct_call_obj_prop_add_const_ref = direct_call_obj_prop_add_const_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_prop_strict_eq_ref =
        string_prop_strict_eq_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let entry_this_string_prop_const_strict_eq_ref = entry_this_string_prop_const_strict_eq_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let mwor_getprop_ref =
        mwor_getprop_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));

    PropertyHelperRefs {
        getprop_ref,
        getprop_number_f64_ref,
        getprop_number_f64_sentinel_ref,
        getprop_number_f64_with_deopt_site_ref,
        getprop_value_tag_ref,
        getprop_value_lane_ref,
        getprop_object_ref,
        getprop_object_with_deopt_site_ref,
        getprop_object_payload_cell_ref,
        getprop_object_payload_cell_last_index_ref,
        getprop_object_or_null_ref,
        getprop_string_ref,
        getprop_truthy_ref,
        getprop_truthy_boolean_cell_ref,
        helper_coercion_relational_lt_ref,
        helper_coercion_relational_op_ref,
        cwc_string_prop_len_ref,
        cwc_boolean_prop_as_number_ref,
        direct_call_obj_prop_add_const_ref,
        string_prop_strict_eq_ref,
        entry_this_string_prop_const_strict_eq_ref,
        mwor_getprop_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_indexed_string_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    getindex_id_opt: Option<FuncId>,
    getindex_number_f64_with_deopt_site_id_opt: Option<FuncId>,
    getindex_obj_id_opt: Option<FuncId>,
    getindex_obj_with_deopt_site_id_opt: Option<FuncId>,
    for_in_keys_object_id_opt: Option<FuncId>,
    getindex_symbol_obj_id_opt: Option<FuncId>,
    in_owned_string_key_on_object_id_opt: Option<FuncId>,
    indexed_prototype_epoch_id_opt: Option<FuncId>,
    getprop_string_payload_cell_id_opt: Option<FuncId>,
    getprop_string_boolean_cell_id_opt: Option<FuncId>,
    typed_array_data_ptr_id_opt: Option<FuncId>,
    typed_array_len_id_opt: Option<FuncId>,
    typed_array_kind_id_opt: Option<FuncId>,
    typed_array_byte_mask_xor_inplace_id_opt: Option<FuncId>,
    typed_array_byte_mask_xor_source_output_id_opt: Option<FuncId>,
    typed_array_site320_full_continuation_kernel_id_opt: Option<FuncId>,
    typed_array_site320_trip_point_trace_id_opt: Option<FuncId>,
    buffer_backing_epoch_id_opt: Option<FuncId>,
    string_direct_kind_id_opt: Option<FuncId>,
    string_direct_data_ptr_id_opt: Option<FuncId>,
    string_direct_len_id_opt: Option<FuncId>,
    string_direct_published_data_ptr_id_opt: Option<FuncId>,
    string_direct_published_len_id_opt: Option<FuncId>,
    css_site813_hash_unit_trace_id_opt: Option<FuncId>,
    css_site813_hash_store_trace_id_opt: Option<FuncId>,
    css_site813_charcode_gate_trace_id_opt: Option<FuncId>,
    raw_getindex_id_opt: Option<FuncId>,
) -> IndexedStringHelperRefs {
    let getindex_ref = getindex_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getindex_number_f64_with_deopt_site_ref = getindex_number_f64_with_deopt_site_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getindex_obj_ref =
        getindex_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getindex_obj_with_deopt_site_ref = getindex_obj_with_deopt_site_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let for_in_keys_object_ref =
        for_in_keys_object_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getindex_symbol_obj_ref =
        getindex_symbol_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let in_owned_string_key_on_object_ref = in_owned_string_key_on_object_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let indexed_prototype_epoch_ref =
        indexed_prototype_epoch_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_string_payload_cell_ref = getprop_string_payload_cell_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getprop_string_boolean_cell_ref = getprop_string_boolean_cell_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_data_ptr_ref =
        typed_array_data_ptr_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_len_ref =
        typed_array_len_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_kind_ref =
        typed_array_kind_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_byte_mask_xor_inplace_ref = typed_array_byte_mask_xor_inplace_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_byte_mask_xor_source_output_ref =
        typed_array_byte_mask_xor_source_output_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_site320_full_continuation_kernel_ref =
        typed_array_site320_full_continuation_kernel_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let typed_array_site320_trip_point_trace_ref = typed_array_site320_trip_point_trace_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_backing_epoch_ref =
        buffer_backing_epoch_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_direct_kind_ref =
        string_direct_kind_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_direct_data_ptr_ref =
        string_direct_data_ptr_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_direct_len_ref =
        string_direct_len_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_direct_published_data_ptr_ref = string_direct_published_data_ptr_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_direct_published_len_ref = string_direct_published_len_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let css_site813_hash_unit_trace_ref = css_site813_hash_unit_trace_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let css_site813_hash_store_trace_ref = css_site813_hash_store_trace_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let css_site813_charcode_gate_trace_ref = css_site813_charcode_gate_trace_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let raw_getindex_ref =
        raw_getindex_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));

    IndexedStringHelperRefs {
        getindex_ref,
        getindex_number_f64_with_deopt_site_ref,
        getindex_obj_ref,
        getindex_obj_with_deopt_site_ref,
        for_in_keys_object_ref,
        getindex_symbol_obj_ref,
        in_owned_string_key_on_object_ref,
        indexed_prototype_epoch_ref,
        getprop_string_payload_cell_ref,
        getprop_string_boolean_cell_ref,
        typed_array_data_ptr_ref,
        typed_array_len_ref,
        typed_array_kind_ref,
        typed_array_byte_mask_xor_inplace_ref,
        typed_array_byte_mask_xor_source_output_ref,
        typed_array_site320_full_continuation_kernel_ref,
        typed_array_site320_trip_point_trace_ref,
        buffer_backing_epoch_ref,
        string_direct_kind_ref,
        string_direct_data_ptr_ref,
        string_direct_len_ref,
        string_direct_published_data_ptr_ref,
        string_direct_published_len_ref,
        css_site813_hash_unit_trace_ref,
        css_site813_hash_store_trace_ref,
        css_site813_charcode_gate_trace_ref,
        raw_getindex_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_write_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    setprop_id_opt: Option<FuncId>,
    setprop_status_id_opt: Option<FuncId>,
    setprop_fresh_data_add_status_id_opt: Option<FuncId>,
    setprop_fresh_string_data_add_status_id_opt: Option<FuncId>,
    setprop_fresh_value_data_add_status_id_opt: Option<FuncId>,
    setprop_fresh_tagged_value_data_add_status_id_opt: Option<FuncId>,
    setprop_value_status_id_opt: Option<FuncId>,
    setprop_post_write_status_id_opt: Option<FuncId>,
    setprop_shape_numeric_post_write_status_id_opt: Option<FuncId>,
    object_field_rmw_dual_status_branch_trace_id_opt: Option<FuncId>,
    object_field_rmw_raw_lookup_miss_trace_id_opt: Option<FuncId>,
    object_field_rmw_value_cell_publish_id_opt: Option<FuncId>,
    object_field_rmw_value_cell_publish_index_id_opt: Option<FuncId>,
    object_field_rmw_value_cell_site_lookup_or_publish_id_opt: Option<FuncId>,
    object_field_rmw_value_cell_receiver_set_lookup_or_publish_id_opt: Option<FuncId>,
    object_field_rmw_value_cell_lookup_id_opt: Option<FuncId>,
    set_this_prop_bool_id_opt: Option<FuncId>,
    setprop_fresh_data_add_id_opt: Option<FuncId>,
    mwor_setprop_id_opt: Option<FuncId>,
    setindex_id_opt: Option<FuncId>,
    setindex_status_id_opt: Option<FuncId>,
    setindex_obj_id_opt: Option<FuncId>,
    setindex_value_id_opt: Option<FuncId>,
    setglobal_var_id_opt: Option<FuncId>,
) -> WriteHelperRefs {
    let setprop_ref = setprop_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_status_ref =
        setprop_status_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_fresh_data_add_status_ref = setprop_fresh_data_add_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_fresh_string_data_add_status_ref = setprop_fresh_string_data_add_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_fresh_value_data_add_status_ref = setprop_fresh_value_data_add_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_fresh_tagged_value_data_add_status_ref =
        setprop_fresh_tagged_value_data_add_status_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_value_status_ref =
        setprop_value_status_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_post_write_status_ref = setprop_post_write_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_shape_numeric_post_write_status_ref =
        setprop_shape_numeric_post_write_status_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_dual_status_branch_trace_ref =
        object_field_rmw_dual_status_branch_trace_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_raw_lookup_miss_trace_ref = object_field_rmw_raw_lookup_miss_trace_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_value_cell_publish_ref = object_field_rmw_value_cell_publish_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_value_cell_publish_index_ref =
        object_field_rmw_value_cell_publish_index_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_value_cell_site_lookup_or_publish_ref =
        object_field_rmw_value_cell_site_lookup_or_publish_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_value_cell_receiver_set_lookup_or_publish_ref =
        object_field_rmw_value_cell_receiver_set_lookup_or_publish_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let object_field_rmw_value_cell_lookup_ref = object_field_rmw_value_cell_lookup_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let set_this_prop_bool_ref =
        set_this_prop_bool_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setprop_fresh_data_add_ref =
        setprop_fresh_data_add_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let mwor_setprop_ref =
        mwor_setprop_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setindex_ref = setindex_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setindex_status_ref =
        setindex_status_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setindex_obj_ref =
        setindex_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setindex_value_ref =
        setindex_value_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let setglobal_var_ref =
        setglobal_var_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));

    WriteHelperRefs {
        setprop_ref,
        setprop_status_ref,
        setprop_fresh_data_add_status_ref,
        setprop_fresh_string_data_add_status_ref,
        setprop_fresh_value_data_add_status_ref,
        setprop_fresh_tagged_value_data_add_status_ref,
        setprop_value_status_ref,
        setprop_post_write_status_ref,
        setprop_shape_numeric_post_write_status_ref,
        object_field_rmw_dual_status_branch_trace_ref,
        object_field_rmw_raw_lookup_miss_trace_ref,
        object_field_rmw_value_cell_publish_ref,
        object_field_rmw_value_cell_publish_index_ref,
        object_field_rmw_value_cell_site_lookup_or_publish_ref,
        object_field_rmw_value_cell_receiver_set_lookup_or_publish_ref,
        object_field_rmw_value_cell_lookup_ref,
        set_this_prop_bool_ref,
        setprop_fresh_data_add_ref,
        mwor_setprop_ref,
        setindex_ref,
        setindex_status_ref,
        setindex_obj_ref,
        setindex_value_ref,
        setglobal_var_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_direct_captured_call_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    call_direct1_id_opt: Option<FuncId>,
    captured_upvalue_call1_id_opt: Option<FuncId>,
    captured_upvalue_call1_const_id_opt: Option<FuncId>,
    captured_upvalue_call0_id_opt: Option<FuncId>,
    captured_upvalue_call0_objret_id_opt: Option<FuncId>,
    captured_upvalue_string_from_code_point_id_opt: Option<FuncId>,
    captured_upvalue_predicate_call2_id_opt: Option<FuncId>,
    captured_upvalue_affine_charcode_strict_eq_id_opt: Option<FuncId>,
    captured_upvalue_range_helper_predicate_id_opt: Option<FuncId>,
    captured_upvalue_affine_helper_const_strict_eq_id_opt: Option<FuncId>,
    captured_upvalue_affine_helper_predicate_id_opt: Option<FuncId>,
    captured_comment_directive_helper_id_opt: Option<FuncId>,
    call_indexed_direct1_id_opt: Option<FuncId>,
    call_direct1_void_id_opt: Option<FuncId>,
    call_direct0_id_opt: Option<FuncId>,
    call_direct0_value_store_dead_upvalue_id_opt: Option<FuncId>,
    captured_upvalue_call0_value_store_dead_id_opt: Option<FuncId>,
    captured_upvalue_call0_pop_token_return_id_opt: Option<FuncId>,
    captured_upvalue_call1_bool_value_store_keep_id_opt: Option<FuncId>,
    call_direct1_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    call_direct2_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    call_direct3_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    call_direct3_numret_lanes_id_opt: Option<FuncId>,
    call_direct4_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    captured_upvalue_not_id_opt: Option<FuncId>,
    value_store_dead_lane_upvalue_id_opt: Option<FuncId>,
    captured_upvalue_copy_dead_id_opt: Option<FuncId>,
    captured_upvalue_ge_id_opt: Option<FuncId>,
    captured_upvalue_lt_id_opt: Option<FuncId>,
    local_captured_upvalue_lt_id_opt: Option<FuncId>,
    local_captured_upvalue_scaled_lt_id_opt: Option<FuncId>,
    captured_upvalue_const_strict_eq_id_opt: Option<FuncId>,
    captured_upvalue_string_const_strict_eq_id_opt: Option<FuncId>,
    captured_upvalue_bool_id_opt: Option<FuncId>,
    captured_upvalue_bitmask_truthy_id_opt: Option<FuncId>,
    captured_upvalue_numeric_truthy_bitmask_keep_chain_id_opt: Option<FuncId>,
    captured_upvalue_bitor_store_dead_id_opt: Option<FuncId>,
    captured_upvalue_add_store_dead_id_opt: Option<FuncId>,
    captured_upvalue_post_inc_store_dead_id_opt: Option<FuncId>,
    call_direct0_objret_id_opt: Option<FuncId>,
    call_direct1_objret_id_opt: Option<FuncId>,
    call_direct1_obj_objret_id_opt: Option<FuncId>,
    call_direct1_objret_nonnull_guard_id_opt: Option<FuncId>,
) -> DirectCapturedCallHelperRefs {
    let call_direct1_ref =
        call_direct1_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call1_ref =
        captured_upvalue_call1_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call1_const_ref = captured_upvalue_call1_const_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call0_ref =
        captured_upvalue_call0_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call0_objret_ref = captured_upvalue_call0_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_string_from_code_point_ref =
        captured_upvalue_string_from_code_point_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_predicate_call2_ref = captured_upvalue_predicate_call2_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_affine_charcode_strict_eq_ref =
        captured_upvalue_affine_charcode_strict_eq_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_range_helper_predicate_ref =
        captured_upvalue_range_helper_predicate_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_affine_helper_const_strict_eq_ref =
        captured_upvalue_affine_helper_const_strict_eq_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_affine_helper_predicate_ref =
        captured_upvalue_affine_helper_predicate_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_comment_directive_helper_ref = captured_comment_directive_helper_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_indexed_direct1_ref =
        call_indexed_direct1_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct1_void_ref =
        call_direct1_void_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct0_ref =
        call_direct0_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct0_value_store_dead_upvalue_ref = call_direct0_value_store_dead_upvalue_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call0_value_store_dead_ref =
        captured_upvalue_call0_value_store_dead_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call0_pop_token_return_ref =
        captured_upvalue_call0_pop_token_return_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_call1_bool_value_store_keep_ref =
        captured_upvalue_call1_bool_value_store_keep_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct1_value_store_dead_lanes_upvalue_ref =
        call_direct1_value_store_dead_lanes_upvalue_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_value_store_dead_lanes_upvalue_ref =
        call_direct2_value_store_dead_lanes_upvalue_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct3_value_store_dead_lanes_upvalue_ref =
        call_direct3_value_store_dead_lanes_upvalue_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct3_numret_lanes_ref = call_direct3_numret_lanes_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct4_value_store_dead_lanes_upvalue_ref =
        call_direct4_value_store_dead_lanes_upvalue_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_not_ref =
        captured_upvalue_not_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let value_store_dead_lane_upvalue_ref = value_store_dead_lane_upvalue_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_copy_dead_ref = captured_upvalue_copy_dead_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_ge_ref =
        captured_upvalue_ge_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_lt_ref =
        captured_upvalue_lt_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let local_captured_upvalue_lt_ref = local_captured_upvalue_lt_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let local_captured_upvalue_scaled_lt_ref = local_captured_upvalue_scaled_lt_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_const_strict_eq_ref = captured_upvalue_const_strict_eq_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_string_const_strict_eq_ref =
        captured_upvalue_string_const_strict_eq_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_bool_ref =
        captured_upvalue_bool_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_bitmask_truthy_ref = captured_upvalue_bitmask_truthy_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_numeric_truthy_bitmask_keep_chain_ref =
        captured_upvalue_numeric_truthy_bitmask_keep_chain_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_bitor_store_dead_ref = captured_upvalue_bitor_store_dead_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_add_store_dead_ref = captured_upvalue_add_store_dead_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_post_inc_store_dead_ref = captured_upvalue_post_inc_store_dead_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct0_objret_ref =
        call_direct0_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct1_objret_ref =
        call_direct1_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct1_obj_objret_ref =
        call_direct1_obj_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct1_objret_nonnull_guard_ref = call_direct1_objret_nonnull_guard_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));

    DirectCapturedCallHelperRefs {
        call_direct1_ref,
        captured_upvalue_call1_ref,
        captured_upvalue_call1_const_ref,
        captured_upvalue_call0_ref,
        captured_upvalue_call0_objret_ref,
        captured_upvalue_string_from_code_point_ref,
        captured_upvalue_predicate_call2_ref,
        captured_upvalue_affine_charcode_strict_eq_ref,
        captured_upvalue_range_helper_predicate_ref,
        captured_upvalue_affine_helper_const_strict_eq_ref,
        captured_upvalue_affine_helper_predicate_ref,
        captured_comment_directive_helper_ref,
        call_indexed_direct1_ref,
        call_direct1_void_ref,
        call_direct0_ref,
        call_direct0_value_store_dead_upvalue_ref,
        captured_upvalue_call0_value_store_dead_ref,
        captured_upvalue_call0_pop_token_return_ref,
        captured_upvalue_call1_bool_value_store_keep_ref,
        call_direct1_value_store_dead_lanes_upvalue_ref,
        call_direct2_value_store_dead_lanes_upvalue_ref,
        call_direct3_value_store_dead_lanes_upvalue_ref,
        call_direct3_numret_lanes_ref,
        call_direct4_value_store_dead_lanes_upvalue_ref,
        captured_upvalue_not_ref,
        value_store_dead_lane_upvalue_ref,
        captured_upvalue_copy_dead_ref,
        captured_upvalue_ge_ref,
        captured_upvalue_lt_ref,
        local_captured_upvalue_lt_ref,
        local_captured_upvalue_scaled_lt_ref,
        captured_upvalue_const_strict_eq_ref,
        captured_upvalue_string_const_strict_eq_ref,
        captured_upvalue_bool_ref,
        captured_upvalue_bitmask_truthy_ref,
        captured_upvalue_numeric_truthy_bitmask_keep_chain_ref,
        captured_upvalue_bitor_store_dead_ref,
        captured_upvalue_add_store_dead_ref,
        captured_upvalue_post_inc_store_dead_ref,
        call_direct0_objret_ref,
        call_direct1_objret_ref,
        call_direct1_obj_objret_ref,
        call_direct1_objret_nonnull_guard_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_host_object_method_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    host_method1_objret_id_opt: Option<FuncId>,
    host_method2_objret_id_opt: Option<FuncId>,
    host_method2_void_id_opt: Option<FuncId>,
    host_map_string_key_increment_id_opt: Option<FuncId>,
    host_map_substr_key_increment_id_opt: Option<FuncId>,
    host_map_substr_key_increment_num_id_opt: Option<FuncId>,
    host_map_substr_key_increment_batch_id_opt: Option<FuncId>,
    host_map_storage_identity_id_opt: Option<FuncId>,
    host_map_storage_slice_key_increment_id_opt: Option<FuncId>,
    destructuring_iter_open_obj_id_opt: Option<FuncId>,
    destructuring_iter_close_id_opt: Option<FuncId>,
    host_method0_numret_id_opt: Option<FuncId>,
    host_method1_numret_id_opt: Option<FuncId>,
    host_method2_tagged_numret_id_opt: Option<FuncId>,
    host_method3_tagged_numret_id_opt: Option<FuncId>,
    host_method1_obj_numret_id_opt: Option<FuncId>,
    array_is_array_id_opt: Option<FuncId>,
    host_method1_string_id_opt: Option<FuncId>,
    host_method2_string_id_opt: Option<FuncId>,
    host_method2_string_len_id_opt: Option<FuncId>,
    host_method4_string_id_opt: Option<FuncId>,
    host_global_object_id_opt: Option<FuncId>,
    host_global_instanceof_id_opt: Option<FuncId>,
    host_object_prop_string_id_opt: Option<FuncId>,
    host_object_prop_numret_id_opt: Option<FuncId>,
    host_object_method0_string_id_opt: Option<FuncId>,
    host_object_method1_string_id_opt: Option<FuncId>,
    host_construct0_objret_id_opt: Option<FuncId>,
    host_construct1_objret_id_opt: Option<FuncId>,
    host_construct1_objarg_objret_id_opt: Option<FuncId>,
    host_construct2_num_num_objret_id_opt: Option<FuncId>,
    host_construct3_obj_num_num_objret_id_opt: Option<FuncId>,
    host_construct4_obj_mixed_num_num_objret_id_opt: Option<FuncId>,
    call_direct1_obj_id_opt: Option<FuncId>,
    call_object_method1_obj_bool_id_opt: Option<FuncId>,
    call_object_method1_mixed_bool_id_opt: Option<FuncId>,
    call_object_method1_mixed_numret_id_opt: Option<FuncId>,
    call_object_method1_mixed_objret_id_opt: Option<FuncId>,
    call_object_method1_mixed_void_id_opt: Option<FuncId>,
    method1_void_stable_entry_cell_lookup_id_opt: Option<FuncId>,
    call_object_method2_mixed_bool_id_opt: Option<FuncId>,
    call_object_method2_mixed_objret_id_opt: Option<FuncId>,
    call_object_method2_mixed_void_id_opt: Option<FuncId>,
    call_object_method3_mixed_bool_id_opt: Option<FuncId>,
    call_object_method3_mixed_objret_id_opt: Option<FuncId>,
    call_object_method5_mixed_objret_id_opt: Option<FuncId>,
    call_object_method4_mixed_objret_id_opt: Option<FuncId>,
    call_object_method4_mixed_bool_id_opt: Option<FuncId>,
    call_object_method4_mixed_void_id_opt: Option<FuncId>,
    call_object_method6_mixed_void_id_opt: Option<FuncId>,
    stable_function_call3_mixed_id_opt: Option<FuncId>,
    stable_function_call2_mixed_id_opt: Option<FuncId>,
    call_object_method1_obj_void_id_opt: Option<FuncId>,
    call_object_method0_void_id_opt: Option<FuncId>,
    call_object_method0_objret_id_opt: Option<FuncId>,
    call_object_method0_numret_id_opt: Option<FuncId>,
    method0_numret_stable_entry_cell_lookup_id_opt: Option<FuncId>,
) -> HostObjectMethodHelperRefs {
    let host_method1_objret_ref =
        host_method1_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method2_objret_ref =
        host_method2_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method2_void_ref =
        host_method2_void_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_map_string_key_increment_ref = host_map_string_key_increment_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_map_substr_key_increment_ref = host_map_substr_key_increment_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_map_substr_key_increment_num_ref = host_map_substr_key_increment_num_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_map_substr_key_increment_batch_ref = host_map_substr_key_increment_batch_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_map_storage_identity_ref = host_map_storage_identity_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_map_storage_slice_key_increment_ref = host_map_storage_slice_key_increment_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let destructuring_iter_open_obj_ref = destructuring_iter_open_obj_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let destructuring_iter_close_ref = destructuring_iter_close_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method0_numret_ref =
        host_method0_numret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method1_numret_ref =
        host_method1_numret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method2_tagged_numret_ref = host_method2_tagged_numret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method3_tagged_numret_ref = host_method3_tagged_numret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method1_obj_numret_ref =
        host_method1_obj_numret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_is_array_ref =
        array_is_array_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method1_string_ref =
        host_method1_string_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method2_string_ref =
        host_method2_string_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method2_string_len_ref =
        host_method2_string_len_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_method4_string_ref =
        host_method4_string_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_global_object_ref =
        host_global_object_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_global_instanceof_ref =
        host_global_instanceof_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_object_prop_string_ref =
        host_object_prop_string_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_object_prop_numret_ref =
        host_object_prop_numret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_object_method0_string_ref = host_object_method0_string_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_object_method1_string_ref = host_object_method1_string_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_construct0_objret_ref =
        host_construct0_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_construct1_objret_ref =
        host_construct1_objret_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_construct1_objarg_objret_ref = host_construct1_objarg_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_construct2_num_num_objret_ref = host_construct2_num_num_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_construct3_obj_num_num_objret_ref = host_construct3_obj_num_num_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let host_construct4_obj_mixed_num_num_objret_ref =
        host_construct4_obj_mixed_num_num_objret_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct1_obj_ref =
        call_direct1_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method1_obj_bool_ref = call_object_method1_obj_bool_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method1_mixed_bool_ref = call_object_method1_mixed_bool_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method1_mixed_numret_ref = call_object_method1_mixed_numret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method1_mixed_objret_ref = call_object_method1_mixed_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method1_mixed_void_ref = call_object_method1_mixed_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let method1_void_stable_entry_cell_lookup_ref = method1_void_stable_entry_cell_lookup_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method2_mixed_bool_ref = call_object_method2_mixed_bool_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method2_mixed_objret_ref = call_object_method2_mixed_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method2_mixed_void_ref = call_object_method2_mixed_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method3_mixed_bool_ref = call_object_method3_mixed_bool_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method3_mixed_objret_ref = call_object_method3_mixed_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method5_mixed_objret_ref = call_object_method5_mixed_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method4_mixed_objret_ref = call_object_method4_mixed_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method4_mixed_bool_ref = call_object_method4_mixed_bool_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method4_mixed_void_ref = call_object_method4_mixed_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method6_mixed_void_ref = call_object_method6_mixed_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let stable_function_call3_mixed_ref = stable_function_call3_mixed_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let stable_function_call2_mixed_ref = stable_function_call2_mixed_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method1_obj_void_ref = call_object_method1_obj_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method0_void_ref = call_object_method0_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method0_objret_ref = call_object_method0_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_object_method0_numret_ref = call_object_method0_numret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let method0_numret_stable_entry_cell_lookup_ref =
        method0_numret_stable_entry_cell_lookup_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));

    HostObjectMethodHelperRefs {
        host_method1_objret_ref,
        host_method2_objret_ref,
        host_method2_void_ref,
        host_map_string_key_increment_ref,
        host_map_substr_key_increment_ref,
        host_map_substr_key_increment_num_ref,
        host_map_substr_key_increment_batch_ref,
        host_map_storage_identity_ref,
        host_map_storage_slice_key_increment_ref,
        destructuring_iter_open_obj_ref,
        destructuring_iter_close_ref,
        host_method0_numret_ref,
        host_method1_numret_ref,
        host_method2_tagged_numret_ref,
        host_method3_tagged_numret_ref,
        host_method1_obj_numret_ref,
        array_is_array_ref,
        host_method1_string_ref,
        host_method2_string_ref,
        host_method2_string_len_ref,
        host_method4_string_ref,
        host_global_object_ref,
        host_global_instanceof_ref,
        host_object_prop_string_ref,
        host_object_prop_numret_ref,
        host_object_method0_string_ref,
        host_object_method1_string_ref,
        host_construct0_objret_ref,
        host_construct1_objret_ref,
        host_construct1_objarg_objret_ref,
        host_construct2_num_num_objret_ref,
        host_construct3_obj_num_num_objret_ref,
        host_construct4_obj_mixed_num_num_objret_ref,
        call_direct1_obj_ref,
        call_object_method1_obj_bool_ref,
        call_object_method1_mixed_bool_ref,
        call_object_method1_mixed_numret_ref,
        call_object_method1_mixed_objret_ref,
        call_object_method1_mixed_void_ref,
        method1_void_stable_entry_cell_lookup_ref,
        call_object_method2_mixed_bool_ref,
        call_object_method2_mixed_objret_ref,
        call_object_method2_mixed_void_ref,
        call_object_method3_mixed_bool_ref,
        call_object_method3_mixed_objret_ref,
        call_object_method5_mixed_objret_ref,
        call_object_method4_mixed_objret_ref,
        call_object_method4_mixed_bool_ref,
        call_object_method4_mixed_void_ref,
        call_object_method6_mixed_void_ref,
        stable_function_call3_mixed_ref,
        stable_function_call2_mixed_ref,
        call_object_method1_obj_void_ref,
        call_object_method0_void_ref,
        call_object_method0_objret_ref,
        call_object_method0_numret_ref,
        method0_numret_stable_entry_cell_lookup_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_leaf_call_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    forof_fastnext_object_id_opt: Option<FuncId>,
    forof_fastnext_object_status_id_opt: Option<FuncId>,
    forof_fastnext_collection_commit_id_opt: Option<FuncId>,
    forof_fastnext_collection_pair_destructure_id_opt: Option<FuncId>,
    forof_fastnext_collection_pair_publish_commit_id_opt: Option<FuncId>,
    forof_fastnext_collection_map_entry_parts_publish_commit_id_opt: Option<FuncId>,
    forof_fastnext_collection_map_storage_entry_publish_id_opt: Option<FuncId>,
    forof_fastnext_collection_map_storage_entry_publish_direct_carrier_id_opt: Option<FuncId>,
    forof_fastnext_collection_map_storage_entry_published_commit_id_opt: Option<FuncId>,
    forof_fastnext_collection_map_storage_generated_cursor_commit_id_opt: Option<FuncId>,
    forof_fastnext_collection_map_storage_stable_producer_handoff_witness_id_opt: Option<FuncId>,
    forof_fastnext_scalar_id_opt: Option<FuncId>,
    forof_fastnext_scalar_status_id_opt: Option<FuncId>,
    forof_fastnext_pair_payload_status_id_opt: Option<FuncId>,
    forof_fastnext_pair_key_handle_id_opt: Option<FuncId>,
    forof_fastnext_pair_value_id_opt: Option<FuncId>,
    call_direct2_obj_num_id_opt: Option<FuncId>,
    call_direct2_obj_num_void_id_opt: Option<FuncId>,
    call_direct2_mixed_void_id_opt: Option<FuncId>,
    nbody_advance_many_obj_num_void_id_opt: Option<FuncId>,
    call_direct3_diag_obj_num_mixed_void_id_opt: Option<FuncId>,
    call_direct3_obj_obj_obj_void_id_opt: Option<FuncId>,
    call_direct3_obj_obj_obj_objret_id_opt: Option<FuncId>,
    call_direct2_obj_num_objret_id_opt: Option<FuncId>,
    call_direct2_num_num_objret_id_opt: Option<FuncId>,
    call_direct2_num_num_id_opt: Option<FuncId>,
    call_direct2_num_num_void_id_opt: Option<FuncId>,
    call_direct2_obj_obj_predicate_id_opt: Option<FuncId>,
    call_direct2_obj_num_predicate_id_opt: Option<FuncId>,
    call_direct2_obj_string_predicate_id_opt: Option<FuncId>,
    call_direct2_num_obj_predicate_id_opt: Option<FuncId>,
    call_direct2_num_obj_id_opt: Option<FuncId>,
    packed_range_membership_dense_ptr_id_opt: Option<FuncId>,
    packed_range_membership_dense_len_id_opt: Option<FuncId>,
    call_direct2_prop_predicate_id_opt: Option<FuncId>,
    aria_parent_predicate_fusion_id_opt: Option<FuncId>,
    aria_string_content_eq_id_opt: Option<FuncId>,
    call_captured_add_arg_store_id_opt: Option<FuncId>,
    call_captured_numeric_guard_id_opt: Option<FuncId>,
    call_captured_lcg_ratio_id_opt: Option<FuncId>,
    call_captured_string_char_code_at_id_opt: Option<FuncId>,
    call_captured_string_char_code_at_upvalue_index_id_opt: Option<FuncId>,
    call_captured_charcode_eq_advance_id_opt: Option<FuncId>,
    call_captured_charcode_eq_advance_i64_id_opt: Option<FuncId>,
    call_captured_ascii_ident_advance_id_opt: Option<FuncId>,
    call_captured_numeric_set_id_opt: Option<FuncId>,
    call_captured_numeric_get_id_opt: Option<FuncId>,
) -> LeafCallHelperRefs {
    let forof_fastnext_object_ref =
        forof_fastnext_object_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_object_status_ref = forof_fastnext_object_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_commit_ref = forof_fastnext_collection_commit_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_pair_destructure_ref =
        forof_fastnext_collection_pair_destructure_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_pair_publish_commit_ref =
        forof_fastnext_collection_pair_publish_commit_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_map_entry_parts_publish_commit_ref =
        forof_fastnext_collection_map_entry_parts_publish_commit_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_map_storage_entry_publish_ref =
        forof_fastnext_collection_map_storage_entry_publish_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_map_storage_entry_publish_direct_carrier_ref =
        forof_fastnext_collection_map_storage_entry_publish_direct_carrier_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_map_storage_entry_published_commit_ref =
        forof_fastnext_collection_map_storage_entry_published_commit_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_map_storage_generated_cursor_commit_ref =
        forof_fastnext_collection_map_storage_generated_cursor_commit_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_collection_map_storage_stable_producer_handoff_witness_ref =
        forof_fastnext_collection_map_storage_stable_producer_handoff_witness_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_scalar_ref =
        forof_fastnext_scalar_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_scalar_status_ref = forof_fastnext_scalar_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_pair_payload_status_ref = forof_fastnext_pair_payload_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_pair_key_handle_ref = forof_fastnext_pair_key_handle_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let forof_fastnext_pair_value_ref = forof_fastnext_pair_value_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_obj_num_ref =
        call_direct2_obj_num_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_obj_num_void_ref = call_direct2_obj_num_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_mixed_void_ref =
        call_direct2_mixed_void_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let nbody_advance_many_obj_num_void_ref = nbody_advance_many_obj_num_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct3_diag_obj_num_mixed_void_ref = call_direct3_diag_obj_num_mixed_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct3_obj_obj_obj_void_ref = call_direct3_obj_obj_obj_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct3_obj_obj_obj_objret_ref = call_direct3_obj_obj_obj_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_obj_num_objret_ref = call_direct2_obj_num_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_num_num_objret_ref = call_direct2_num_num_objret_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_num_num_ref =
        call_direct2_num_num_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_num_num_void_ref = call_direct2_num_num_void_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_obj_obj_predicate_ref = call_direct2_obj_obj_predicate_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_obj_num_predicate_ref = call_direct2_obj_num_predicate_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_obj_string_predicate_ref = call_direct2_obj_string_predicate_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_num_obj_predicate_ref = call_direct2_num_obj_predicate_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_num_obj_ref =
        call_direct2_num_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let packed_range_membership_dense_ptr_ref = packed_range_membership_dense_ptr_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let packed_range_membership_dense_len_ref = packed_range_membership_dense_len_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_direct2_prop_predicate_ref = call_direct2_prop_predicate_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let aria_parent_predicate_fusion_ref = aria_parent_predicate_fusion_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let aria_string_content_eq_ref =
        aria_string_content_eq_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_add_arg_store_ref = call_captured_add_arg_store_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_numeric_guard_ref = call_captured_numeric_guard_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_lcg_ratio_ref =
        call_captured_lcg_ratio_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_string_char_code_at_ref = call_captured_string_char_code_at_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_string_char_code_at_upvalue_index_ref =
        call_captured_string_char_code_at_upvalue_index_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_charcode_eq_advance_ref = call_captured_charcode_eq_advance_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_charcode_eq_advance_i64_ref = call_captured_charcode_eq_advance_i64_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_ascii_ident_advance_ref = call_captured_ascii_ident_advance_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_numeric_set_ref = call_captured_numeric_set_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let call_captured_numeric_get_ref = call_captured_numeric_get_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));

    LeafCallHelperRefs {
        forof_fastnext_object_ref,
        forof_fastnext_object_status_ref,
        forof_fastnext_collection_commit_ref,
        forof_fastnext_collection_pair_destructure_ref,
        forof_fastnext_collection_pair_publish_commit_ref,
        forof_fastnext_collection_map_entry_parts_publish_commit_ref,
        forof_fastnext_collection_map_storage_entry_publish_ref,
        forof_fastnext_collection_map_storage_entry_publish_direct_carrier_ref,
        forof_fastnext_collection_map_storage_entry_published_commit_ref,
        forof_fastnext_collection_map_storage_generated_cursor_commit_ref,
        forof_fastnext_collection_map_storage_stable_producer_handoff_witness_ref,
        forof_fastnext_scalar_ref,
        forof_fastnext_scalar_status_ref,
        forof_fastnext_pair_payload_status_ref,
        forof_fastnext_pair_key_handle_ref,
        forof_fastnext_pair_value_ref,
        call_direct2_obj_num_ref,
        call_direct2_obj_num_void_ref,
        call_direct2_mixed_void_ref,
        nbody_advance_many_obj_num_void_ref,
        call_direct3_diag_obj_num_mixed_void_ref,
        call_direct3_obj_obj_obj_void_ref,
        call_direct3_obj_obj_obj_objret_ref,
        call_direct2_obj_num_objret_ref,
        call_direct2_num_num_objret_ref,
        call_direct2_num_num_ref,
        call_direct2_num_num_void_ref,
        call_direct2_obj_obj_predicate_ref,
        call_direct2_obj_num_predicate_ref,
        call_direct2_obj_string_predicate_ref,
        call_direct2_num_obj_predicate_ref,
        call_direct2_num_obj_ref,
        packed_range_membership_dense_ptr_ref,
        packed_range_membership_dense_len_ref,
        call_direct2_prop_predicate_ref,
        aria_parent_predicate_fusion_ref,
        aria_string_content_eq_ref,
        call_captured_add_arg_store_ref,
        call_captured_numeric_guard_ref,
        call_captured_lcg_ratio_ref,
        call_captured_string_char_code_at_ref,
        call_captured_string_char_code_at_upvalue_index_ref,
        call_captured_charcode_eq_advance_ref,
        call_captured_charcode_eq_advance_i64_ref,
        call_captured_ascii_ident_advance_ref,
        call_captured_numeric_set_ref,
        call_captured_numeric_get_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_buffer_array_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    buffer_write_u32be_leaf_id_opt: Option<FuncId>,
    buffer_write_u32le_leaf_id_opt: Option<FuncId>,
    buffer_write_u8_leaf_id_opt: Option<FuncId>,
    buffer_write_u16be_leaf_id_opt: Option<FuncId>,
    buffer_write_u16le_leaf_id_opt: Option<FuncId>,
    buffer_read_u8_integer_id_opt: Option<FuncId>,
    buffer_read_u16be_integer_id_opt: Option<FuncId>,
    buffer_read_u16le_integer_id_opt: Option<FuncId>,
    buffer_read_u32be_integer_id_opt: Option<FuncId>,
    buffer_read_u32le_integer_id_opt: Option<FuncId>,
    buffer_read_i32be_integer_id_opt: Option<FuncId>,
    number_mod_id_opt: Option<FuncId>,
    array_push1_id_opt: Option<FuncId>,
    array_push1_status_id_opt: Option<FuncId>,
    array_push1_obj_id_opt: Option<FuncId>,
    array_push1_obj_status_id_opt: Option<FuncId>,
    array_pop_obj_id_opt: Option<FuncId>,
    array_push1_owned_string_id_opt: Option<FuncId>,
    array_push1_owned_string_status_id_opt: Option<FuncId>,
    array_push1_literal_concat_value_id_opt: Option<FuncId>,
    array_push1_literal_concat_value_nostore_id_opt: Option<FuncId>,
    array_push1_literal_concat_i64_nostore_id_opt: Option<FuncId>,
    array_push1_literal_concat_i64_no_len_update_id_opt: Option<FuncId>,
    array_push_method_epoch_id_opt: Option<FuncId>,
    array_virtual_length_read_id_opt: Option<FuncId>,
    array_virtual_length_writeback_id_opt: Option<FuncId>,
) -> BufferArrayHelperRefs {
    let buffer_write_u32be_leaf_ref =
        buffer_write_u32be_leaf_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_write_u32le_leaf_ref =
        buffer_write_u32le_leaf_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_write_u8_leaf_ref =
        buffer_write_u8_leaf_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_write_u16be_leaf_ref =
        buffer_write_u16be_leaf_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_write_u16le_leaf_ref =
        buffer_write_u16le_leaf_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_read_u8_integer_ref =
        buffer_read_u8_integer_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_read_u16be_integer_ref = buffer_read_u16be_integer_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_read_u16le_integer_ref = buffer_read_u16le_integer_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_read_u32be_integer_ref = buffer_read_u32be_integer_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_read_u32le_integer_ref = buffer_read_u32le_integer_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let buffer_read_i32be_integer_ref = buffer_read_i32be_integer_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let number_mod_ref =
        number_mod_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_ref =
        array_push1_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_status_ref =
        array_push1_status_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_obj_ref =
        array_push1_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_obj_status_ref =
        array_push1_obj_status_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_pop_obj_ref =
        array_pop_obj_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_owned_string_ref = array_push1_owned_string_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_owned_string_status_ref = array_push1_owned_string_status_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_literal_concat_value_ref = array_push1_literal_concat_value_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_literal_concat_value_nostore_ref =
        array_push1_literal_concat_value_nostore_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_literal_concat_i64_nostore_ref = array_push1_literal_concat_i64_nostore_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push1_literal_concat_i64_no_len_update_ref =
        array_push1_literal_concat_i64_no_len_update_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_push_method_epoch_ref =
        array_push_method_epoch_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_virtual_length_read_ref = array_virtual_length_read_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let array_virtual_length_writeback_ref = array_virtual_length_writeback_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));

    BufferArrayHelperRefs {
        buffer_write_u32be_leaf_ref,
        buffer_write_u32le_leaf_ref,
        buffer_write_u8_leaf_ref,
        buffer_write_u16be_leaf_ref,
        buffer_write_u16le_leaf_ref,
        buffer_read_u8_integer_ref,
        buffer_read_u16be_integer_ref,
        buffer_read_u16le_integer_ref,
        buffer_read_u32be_integer_ref,
        buffer_read_u32le_integer_ref,
        buffer_read_i32be_integer_ref,
        number_mod_ref,
        array_push1_ref,
        array_push1_status_ref,
        array_push1_obj_ref,
        array_push1_obj_status_ref,
        array_pop_obj_ref,
        array_push1_owned_string_ref,
        array_push1_owned_string_status_ref,
        array_push1_literal_concat_value_ref,
        array_push1_literal_concat_value_nostore_ref,
        array_push1_literal_concat_i64_nostore_ref,
        array_push1_literal_concat_i64_no_len_update_ref,
        array_push_method_epoch_ref,
        array_virtual_length_read_ref,
        array_virtual_length_writeback_ref,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn declare_string_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    string_from_char_code_id_opt: Option<FuncId>,
    string_from_code_point_id_opt: Option<FuncId>,
    scanner_charcode_isdigit_pair_id_opt: Option<FuncId>,
    string_ctor_id_opt: Option<FuncId>,
    primitive_number_to_radix_string_id_opt: Option<FuncId>,
    string_literal_id_opt: Option<FuncId>,
    string_local_const_strict_eq_id_opt: Option<FuncId>,
    string_local_strict_eq_id_opt: Option<FuncId>,
    owned_string_result_len_id_opt: Option<FuncId>,
    owned_string_result_len_i64_id_opt: Option<FuncId>,
    owned_string_result_charcode_id_opt: Option<FuncId>,
    owned_string_result_direct_data_ptr_id_opt: Option<FuncId>,
    owned_string_result_direct_len_id_opt: Option<FuncId>,
    string_fnv1a_update_owned_value_id_opt: Option<FuncId>,
    string_concat_owned_result_id_opt: Option<FuncId>,
    string_concat_owned_result_writeback_id_opt: Option<FuncId>,
    string_concat_owned_value_id_opt: Option<FuncId>,
    string_concat_owned_value_writeback_id_opt: Option<FuncId>,
    string_concat_value_owned_id_opt: Option<FuncId>,
    string_literal_concat_value_id_opt: Option<FuncId>,
    string_builder_row_literal_local_mod_literal_local_id_opt: Option<FuncId>,
    string_concat_owned_value_preserve_right_id_opt: Option<FuncId>,
    string_append_primitive_code_unit_id_opt: Option<FuncId>,
    string_append_primitive_direct_ascii_code_unit_id_opt: Option<FuncId>,
    primitive_string_ascii_ident_run_len_id_opt: Option<FuncId>,
    string_append_primitive_ascii_ident_run_id_opt: Option<FuncId>,
    primitive_string_ascii_non_ident_gt32_run_len_id_opt: Option<FuncId>,
    string_append_primitive_ascii_non_ident_gt32_run_id_opt: Option<FuncId>,
    captured_upvalue_string_add_id_opt: Option<FuncId>,
    getindex_string_id_opt: Option<FuncId>,
    primitive_string_index_owned_id_opt: Option<FuncId>,
) -> StringHelperRefs {
    let string_from_char_code_ref =
        string_from_char_code_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_from_code_point_ref =
        string_from_code_point_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let scanner_charcode_isdigit_pair_ref = scanner_charcode_isdigit_pair_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_ctor_ref =
        string_ctor_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let primitive_number_to_radix_string_ref = primitive_number_to_radix_string_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_literal_ref =
        string_literal_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_local_const_strict_eq_ref = string_local_const_strict_eq_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_local_strict_eq_ref =
        string_local_strict_eq_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let owned_string_result_len_ref =
        owned_string_result_len_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let owned_string_result_len_i64_ref = owned_string_result_len_i64_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let owned_string_result_charcode_ref = owned_string_result_charcode_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let owned_string_result_direct_data_ptr_ref = owned_string_result_direct_data_ptr_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let owned_string_result_direct_len_ref = owned_string_result_direct_len_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_fnv1a_update_owned_value_ref = string_fnv1a_update_owned_value_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_concat_owned_result_ref = string_concat_owned_result_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_concat_owned_result_writeback_ref = string_concat_owned_result_writeback_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_concat_owned_value_ref = string_concat_owned_value_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_concat_owned_value_writeback_ref = string_concat_owned_value_writeback_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_concat_value_owned_ref = string_concat_value_owned_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_literal_concat_value_ref = string_literal_concat_value_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_builder_row_literal_local_mod_literal_local_ref =
        string_builder_row_literal_local_mod_literal_local_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_concat_owned_value_preserve_right_ref =
        string_concat_owned_value_preserve_right_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_append_primitive_code_unit_ref = string_append_primitive_code_unit_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_append_primitive_direct_ascii_code_unit_ref =
        string_append_primitive_direct_ascii_code_unit_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let primitive_string_ascii_ident_run_len_ref = primitive_string_ascii_ident_run_len_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_append_primitive_ascii_ident_run_ref =
        string_append_primitive_ascii_ident_run_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let primitive_string_ascii_non_ident_gt32_run_len_ref =
        primitive_string_ascii_non_ident_gt32_run_len_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_append_primitive_ascii_non_ident_gt32_run_ref =
        string_append_primitive_ascii_non_ident_gt32_run_id_opt
            .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let captured_upvalue_string_add_ref = captured_upvalue_string_add_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let getindex_string_ref =
        getindex_string_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let primitive_string_index_owned_ref = primitive_string_index_owned_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));

    StringHelperRefs {
        string_from_char_code_ref,
        string_from_code_point_ref,
        scanner_charcode_isdigit_pair_ref,
        string_ctor_ref,
        primitive_number_to_radix_string_ref,
        string_literal_ref,
        string_local_const_strict_eq_ref,
        string_local_strict_eq_ref,
        owned_string_result_len_ref,
        owned_string_result_len_i64_ref,
        owned_string_result_charcode_ref,
        owned_string_result_direct_data_ptr_ref,
        owned_string_result_direct_len_ref,
        string_fnv1a_update_owned_value_ref,
        string_concat_owned_result_ref,
        string_concat_owned_result_writeback_ref,
        string_concat_owned_value_ref,
        string_concat_owned_value_writeback_ref,
        string_concat_value_owned_ref,
        string_literal_concat_value_ref,
        string_builder_row_literal_local_mod_literal_local_ref,
        string_concat_owned_value_preserve_right_ref,
        string_append_primitive_code_unit_ref,
        string_append_primitive_direct_ascii_code_unit_ref,
        primitive_string_ascii_ident_run_len_ref,
        string_append_primitive_ascii_ident_run_ref,
        primitive_string_ascii_non_ident_gt32_run_len_ref,
        string_append_primitive_ascii_non_ident_gt32_run_ref,
        captured_upvalue_string_add_ref,
        getindex_string_ref,
        primitive_string_index_owned_ref,
    }
}

pub(super) fn declare_scanner_continuation_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    identifier_keyword_continuation_pack_id_opt: Option<FuncId>,
    identifier_keyword_hash_continuation_id_opt: Option<FuncId>,
    numeric_literal_continuation_pack_id_opt: Option<FuncId>,
    numeric_literal_total_continuation_id_opt: Option<FuncId>,
    whitespace_comment_scanner_counts_id_opt: Option<FuncId>,
    whitespace_comment_scanner_hash_id_opt: Option<FuncId>,
) -> ScannerContinuationHelperRefs {
    let identifier_keyword_continuation_pack_ref = identifier_keyword_continuation_pack_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let identifier_keyword_hash_continuation_ref = identifier_keyword_hash_continuation_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let numeric_literal_continuation_pack_ref = numeric_literal_continuation_pack_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let numeric_literal_total_continuation_ref = numeric_literal_total_continuation_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let whitespace_comment_scanner_counts_ref = whitespace_comment_scanner_counts_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let whitespace_comment_scanner_hash_ref = whitespace_comment_scanner_hash_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));

    ScannerContinuationHelperRefs {
        identifier_keyword_continuation_pack_ref,
        identifier_keyword_hash_continuation_ref,
        numeric_literal_continuation_pack_ref,
        numeric_literal_total_continuation_ref,
        whitespace_comment_scanner_counts_ref,
        whitespace_comment_scanner_hash_ref,
    }
}

pub(super) fn declare_regexp_string_comma_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    regexp_exec_global_object_or_null_id_opt: Option<FuncId>,
    regexp_match_length_count_id_opt: Option<FuncId>,
    string_comma_if_truthy_id_opt: Option<FuncId>,
) -> RegexpStringCommaHelperRefs {
    let regexp_exec_global_object_or_null_ref = regexp_exec_global_object_or_null_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let regexp_match_length_count_ref = regexp_match_length_count_id_opt
        .map(|id| module.declare_func_in_func(id, &mut builder.func));
    let string_comma_if_truthy_ref =
        string_comma_if_truthy_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));

    RegexpStringCommaHelperRefs {
        regexp_exec_global_object_or_null_ref,
        regexp_match_length_count_ref,
        string_comma_if_truthy_ref,
    }
}

pub(super) fn declare_allocation_init_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    new_object_id_opt: Option<FuncId>,
    new_array_id_opt: Option<FuncId>,
    initindex_id_opt: Option<FuncId>,
    initprop_object_id_opt: Option<FuncId>,
    initprop_value_id_opt: Option<FuncId>,
) -> AllocationInitHelperRefs {
    let new_object_ref =
        new_object_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let new_array_ref =
        new_array_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let initindex_ref =
        initindex_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let initprop_object_ref =
        initprop_object_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));
    let initprop_value_ref =
        initprop_value_id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func));

    AllocationInitHelperRefs {
        new_object_ref,
        new_array_ref,
        initindex_ref,
        initprop_object_ref,
        initprop_value_ref,
    }
}

pub(super) fn declare_ic_entry_helper_refs(
    module: &mut JITModule,
    builder: &mut FunctionBuilder<'_>,
    ic_entry_ids: &[Option<FuncId>],
) -> IcEntryHelperRefs {
    let entry_refs = ic_entry_ids
        .iter()
        .map(|id_opt| id_opt.map(|id| module.declare_func_in_func(id, &mut builder.func)))
        .collect();

    IcEntryHelperRefs { entry_refs }
}

pub(super) fn report_shape_trip_frame_base_helper_publication_probe(
    trip_with_frame_base_ref: Option<FuncRef>,
) {
    eprintln!(
        "[shape-trip-frame-base-helper-publication] status={} helper_name=deopt_trip_with_frame_base helper_arg_count=10 site_id_arg_index=0 frame_base_arg_index=9 execute=false next=P-LEJIT-FRAME-ARRAY-OBJECT-STOREBACK-SITE135-SHAPE-TRIP-FRAME-BASE-DEOPT-ROW-PUBLICATION-2026-09-20",
        if trip_with_frame_base_ref.is_some() {
            "published"
        } else {
            "missing"
        }
    );
}
