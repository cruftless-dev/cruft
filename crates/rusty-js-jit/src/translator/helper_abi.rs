use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::AbiParam;
use cranelift_jit::JITModule;
use cranelift_module::{FuncId, Linkage, Module};

use super::policy::{env_flag_truthy, env_flag_truthy_or_default_unless_disabled};

pub(super) struct GetpropBaseHelperIds {
    pub(super) getprop_id_opt: Option<FuncId>,
    pub(super) getprop_value_tag_id_opt: Option<FuncId>,
    pub(super) getprop_value_lane_id_opt: Option<FuncId>,
}

pub(super) struct GetpropNumberHelperIds {
    pub(super) getprop_number_f64_id_opt: Option<FuncId>,
    pub(super) getprop_number_f64_sentinel_id_opt: Option<FuncId>,
    pub(super) getprop_number_f64_with_deopt_site_id_opt: Option<FuncId>,
}

pub(super) struct GetpropObjectHelperIds {
    pub(super) getprop_object_id_opt: Option<FuncId>,
    pub(super) getprop_object_with_deopt_site_id_opt: Option<FuncId>,
    pub(super) getprop_object_payload_cell_id_opt: Option<FuncId>,
    pub(super) getprop_object_payload_cell_last_index_id_opt: Option<FuncId>,
    pub(super) getprop_object_or_null_id_opt: Option<FuncId>,
}

pub(super) struct GetpropStringHelperIds {
    pub(super) getprop_string_id_opt: Option<FuncId>,
    pub(super) getprop_string_payload_cell_id_opt: Option<FuncId>,
    pub(super) getprop_string_boolean_cell_id_opt: Option<FuncId>,
}

pub(super) struct GetpropTruthyHelperIds {
    pub(super) getprop_truthy_id_opt: Option<FuncId>,
    pub(super) getprop_truthy_boolean_cell_id_opt: Option<FuncId>,
}

pub(super) struct GetpropShapedHelperIds {
    pub(super) getprop_object_id_opt: Option<FuncId>,
    pub(super) getprop_object_with_deopt_site_id_opt: Option<FuncId>,
    pub(super) getprop_object_payload_cell_id_opt: Option<FuncId>,
    pub(super) getprop_object_payload_cell_last_index_id_opt: Option<FuncId>,
    pub(super) getprop_object_or_null_id_opt: Option<FuncId>,
    pub(super) getprop_string_id_opt: Option<FuncId>,
    pub(super) getprop_string_payload_cell_id_opt: Option<FuncId>,
    pub(super) getprop_string_boolean_cell_id_opt: Option<FuncId>,
    pub(super) getprop_truthy_id_opt: Option<FuncId>,
    pub(super) getprop_truthy_boolean_cell_id_opt: Option<FuncId>,
}

pub(super) struct HelperCoercionHelperIds {
    pub(super) helper_coercion_relational_lt_id_opt: Option<FuncId>,
    pub(super) helper_coercion_relational_op_id_opt: Option<FuncId>,
}

pub(super) struct DirectCallObjectReturnHelperIds {
    pub(super) call_direct0_objret_id_opt: Option<FuncId>,
    pub(super) call_direct1_objret_id_opt: Option<FuncId>,
    pub(super) call_direct1_obj_objret_id_opt: Option<FuncId>,
    pub(super) call_direct1_objret_nonnull_guard_id_opt: Option<FuncId>,
}

pub(super) struct HostMethodCoreHelperIds {
    pub(super) host_method1_objret_id_opt: Option<FuncId>,
    pub(super) host_method2_objret_id_opt: Option<FuncId>,
    pub(super) host_method2_void_id_opt: Option<FuncId>,
    pub(super) host_map_string_key_increment_id_opt: Option<FuncId>,
    pub(super) host_map_substr_key_increment_id_opt: Option<FuncId>,
    pub(super) host_map_substr_key_increment_num_id_opt: Option<FuncId>,
    pub(super) host_map_substr_key_increment_batch_id_opt: Option<FuncId>,
    pub(super) host_map_storage_identity_id_opt: Option<FuncId>,
    pub(super) host_map_storage_slice_key_increment_id_opt: Option<FuncId>,
    pub(super) destructuring_iter_open_obj_id_opt: Option<FuncId>,
    pub(super) destructuring_iter_close_id_opt: Option<FuncId>,
    pub(super) host_method0_numret_id_opt: Option<FuncId>,
    pub(super) host_method1_numret_id_opt: Option<FuncId>,
    pub(super) host_method2_tagged_numret_id_opt: Option<FuncId>,
    pub(super) host_method3_tagged_numret_id_opt: Option<FuncId>,
    pub(super) host_method1_obj_numret_id_opt: Option<FuncId>,
    pub(super) array_is_array_id_opt: Option<FuncId>,
}

pub(super) struct HostStringGlobalPropertyHelperIds {
    pub(super) host_method1_string_id_opt: Option<FuncId>,
    pub(super) host_method2_string_id_opt: Option<FuncId>,
    pub(super) host_method2_string_len_id_opt: Option<FuncId>,
    pub(super) host_method4_string_id_opt: Option<FuncId>,
    pub(super) host_global_object_id_opt: Option<FuncId>,
    pub(super) host_global_instanceof_id_opt: Option<FuncId>,
    pub(super) host_object_prop_string_id_opt: Option<FuncId>,
    pub(super) host_object_prop_numret_id_opt: Option<FuncId>,
    pub(super) direct_call_obj_prop_add_const_id_opt: Option<FuncId>,
    pub(super) host_object_method0_string_id_opt: Option<FuncId>,
    pub(super) host_object_method1_string_id_opt: Option<FuncId>,
}

pub(super) struct HostConstructHelperIds {
    pub(super) host_construct0_objret_id_opt: Option<FuncId>,
    pub(super) host_construct1_objret_id_opt: Option<FuncId>,
    pub(super) host_construct1_objarg_objret_id_opt: Option<FuncId>,
    pub(super) host_construct2_num_num_objret_id_opt: Option<FuncId>,
    pub(super) host_construct3_obj_num_num_objret_id_opt: Option<FuncId>,
    pub(super) host_construct4_obj_mixed_num_num_objret_id_opt: Option<FuncId>,
}

pub(super) struct ObjectMethod1HelperIds {
    pub(super) call_direct1_obj_id_opt: Option<FuncId>,
    pub(super) call_object_method1_obj_bool_id_opt: Option<FuncId>,
    pub(super) call_object_method1_mixed_bool_id_opt: Option<FuncId>,
    pub(super) call_object_method1_mixed_numret_id_opt: Option<FuncId>,
    pub(super) call_object_method1_mixed_objret_id_opt: Option<FuncId>,
    pub(super) call_object_method1_mixed_void_id_opt: Option<FuncId>,
    pub(super) method1_void_stable_entry_cell_lookup_id_opt: Option<FuncId>,
}

pub(super) struct ObjectMethodVariadicHelperIds {
    pub(super) call_object_method2_mixed_bool_id_opt: Option<FuncId>,
    pub(super) call_object_method2_mixed_objret_id_opt: Option<FuncId>,
    pub(super) call_object_method2_mixed_void_id_opt: Option<FuncId>,
    pub(super) call_object_method3_mixed_bool_id_opt: Option<FuncId>,
    pub(super) call_object_method3_mixed_objret_id_opt: Option<FuncId>,
    pub(super) call_object_method5_mixed_objret_id_opt: Option<FuncId>,
    pub(super) call_object_method4_mixed_objret_id_opt: Option<FuncId>,
    pub(super) call_object_method4_mixed_bool_id_opt: Option<FuncId>,
    pub(super) call_object_method4_mixed_void_id_opt: Option<FuncId>,
    pub(super) call_object_method6_mixed_void_id_opt: Option<FuncId>,
}

pub(super) struct StableFunctionCallHelperIds {
    pub(super) stable_function_call3_mixed_id_opt: Option<FuncId>,
    pub(super) stable_function_call2_mixed_id_opt: Option<FuncId>,
}

pub(super) struct ObjectMethodResidualHelperIds {
    pub(super) call_object_method1_obj_void_id_opt: Option<FuncId>,
    pub(super) call_object_method0_void_id_opt: Option<FuncId>,
    pub(super) call_object_method0_objret_id_opt: Option<FuncId>,
    pub(super) call_object_method0_numret_id_opt: Option<FuncId>,
    pub(super) method0_numret_stable_entry_cell_lookup_id_opt: Option<FuncId>,
}

pub(super) struct DirectCall2CoreHelperIds {
    pub(super) helper_deopt_pending_id_opt: Option<FuncId>,
    pub(super) direct_call_begin_id_opt: Option<FuncId>,
    pub(super) call_direct2_obj_num_id_opt: Option<FuncId>,
    pub(super) call_direct2_obj_num_void_id_opt: Option<FuncId>,
    pub(super) call_direct2_mixed_void_id_opt: Option<FuncId>,
    pub(super) call_direct2_obj_num_objret_id_opt: Option<FuncId>,
    pub(super) call_direct2_num_num_objret_id_opt: Option<FuncId>,
    pub(super) call_direct2_num_num_id_opt: Option<FuncId>,
    pub(super) call_direct2_num_num_void_id_opt: Option<FuncId>,
    pub(super) call_direct2_obj_obj_predicate_id_opt: Option<FuncId>,
    pub(super) call_direct2_obj_num_predicate_id_opt: Option<FuncId>,
    pub(super) call_direct2_obj_string_predicate_id_opt: Option<FuncId>,
    pub(super) call_direct2_num_obj_predicate_id_opt: Option<FuncId>,
    pub(super) call_direct2_num_obj_id_opt: Option<FuncId>,
}

pub(super) struct DirectCallResidualHelperIds {
    pub(super) nbody_advance_many_obj_num_void_id_opt: Option<FuncId>,
    pub(super) call_direct3_diag_obj_num_mixed_void_id_opt: Option<FuncId>,
    pub(super) call_direct3_obj_obj_obj_void_id_opt: Option<FuncId>,
    pub(super) call_direct3_obj_obj_obj_objret_id_opt: Option<FuncId>,
    pub(super) packed_range_membership_dense_ptr_id_opt: Option<FuncId>,
    pub(super) packed_range_membership_dense_len_id_opt: Option<FuncId>,
    pub(super) call_direct2_prop_predicate_id_opt: Option<FuncId>,
}

pub(super) struct AriaGeneratedConstraintHelperIds {
    pub(super) aria_parent_predicate_fusion_id_opt: Option<FuncId>,
    pub(super) aria_string_content_eq_id_opt: Option<FuncId>,
}

pub(super) struct CapturedCallLeafHelperIds {
    pub(super) call_captured_add_arg_store_id_opt: Option<FuncId>,
    pub(super) call_captured_numeric_guard_id_opt: Option<FuncId>,
    pub(super) call_captured_lcg_ratio_id_opt: Option<FuncId>,
    pub(super) call_captured_string_char_code_at_id_opt: Option<FuncId>,
    pub(super) call_captured_string_char_code_at_upvalue_index_id_opt: Option<FuncId>,
    pub(super) call_captured_charcode_eq_advance_id_opt: Option<FuncId>,
    pub(super) call_captured_ascii_ident_advance_id_opt: Option<FuncId>,
    pub(super) call_captured_numeric_set_id_opt: Option<FuncId>,
    pub(super) call_captured_numeric_get_id_opt: Option<FuncId>,
    pub(super) call_captured_charcode_eq_advance_i64_id_opt: Option<FuncId>,
}

pub(super) struct BufferIntegerBridgeHelperIds {
    pub(super) buffer_write_u32be_leaf_id_opt: Option<FuncId>,
    pub(super) buffer_write_u32le_leaf_id_opt: Option<FuncId>,
    pub(super) buffer_write_u8_leaf_id_opt: Option<FuncId>,
    pub(super) buffer_write_u16be_leaf_id_opt: Option<FuncId>,
    pub(super) buffer_write_u16le_leaf_id_opt: Option<FuncId>,
    pub(super) buffer_read_u8_integer_id_opt: Option<FuncId>,
    pub(super) buffer_read_u16be_integer_id_opt: Option<FuncId>,
    pub(super) buffer_read_u16le_integer_id_opt: Option<FuncId>,
    pub(super) buffer_read_u32be_integer_id_opt: Option<FuncId>,
    pub(super) buffer_read_u32le_integer_id_opt: Option<FuncId>,
    pub(super) buffer_read_i32be_integer_id_opt: Option<FuncId>,
}

pub(super) struct ScalarStringScannerHelperIds {
    pub(super) number_mod_id_opt: Option<FuncId>,
    pub(super) string_from_char_code_id_opt: Option<FuncId>,
    pub(super) string_from_code_point_id_opt: Option<FuncId>,
    pub(super) scanner_charcode_isdigit_pair_id_opt: Option<FuncId>,
    pub(super) string_ctor_id_opt: Option<FuncId>,
    pub(super) primitive_number_to_radix_string_id_opt: Option<FuncId>,
    pub(super) string_literal_id_opt: Option<FuncId>,
    pub(super) string_local_const_strict_eq_id_opt: Option<FuncId>,
    pub(super) string_local_strict_eq_id_opt: Option<FuncId>,
}

pub(super) struct OwnedStringResultHelperIds {
    pub(super) owned_string_result_len_id_opt: Option<FuncId>,
    pub(super) owned_string_result_len_i64_id_opt: Option<FuncId>,
    pub(super) owned_string_result_charcode_id_opt: Option<FuncId>,
    pub(super) owned_string_result_direct_data_ptr_id_opt: Option<FuncId>,
    pub(super) owned_string_result_direct_len_id_opt: Option<FuncId>,
    pub(super) string_fnv1a_update_owned_value_id_opt: Option<FuncId>,
}

pub(super) struct StringConcatBuilderHelperIds {
    pub(super) string_concat_owned_result_id_opt: Option<FuncId>,
    pub(super) string_concat_owned_result_writeback_id_opt: Option<FuncId>,
    pub(super) string_concat_owned_value_id_opt: Option<FuncId>,
    pub(super) string_concat_owned_value_writeback_id_opt: Option<FuncId>,
    pub(super) string_concat_value_owned_id_opt: Option<FuncId>,
    pub(super) string_literal_concat_value_id_opt: Option<FuncId>,
    pub(super) string_builder_row_literal_local_mod_literal_local_id_opt: Option<FuncId>,
    pub(super) string_concat_owned_value_preserve_right_id_opt: Option<FuncId>,
}

pub(super) struct PrimitiveStringAppendHelperIds {
    pub(super) string_append_primitive_code_unit_id_opt: Option<FuncId>,
    pub(super) string_append_primitive_direct_ascii_code_unit_id_opt: Option<FuncId>,
    pub(super) primitive_string_ascii_ident_run_len_id_opt: Option<FuncId>,
    pub(super) string_append_primitive_ascii_ident_run_id_opt: Option<FuncId>,
    pub(super) primitive_string_ascii_non_ident_gt32_run_len_id_opt: Option<FuncId>,
    pub(super) string_append_primitive_ascii_non_ident_gt32_run_id_opt: Option<FuncId>,
}

pub(super) struct CapturedStringIndexHelperIds {
    pub(super) captured_upvalue_string_add_id_opt: Option<FuncId>,
    pub(super) to_number_index_id_opt: Option<FuncId>,
    pub(super) getindex_string_id_opt: Option<FuncId>,
    pub(super) primitive_string_index_owned_id_opt: Option<FuncId>,
}

pub(super) struct ContinuationScannerHelperIds {
    pub(super) identifier_keyword_continuation_pack_id_opt: Option<FuncId>,
    pub(super) identifier_keyword_hash_continuation_id_opt: Option<FuncId>,
    pub(super) numeric_literal_continuation_pack_id_opt: Option<FuncId>,
    pub(super) numeric_literal_total_continuation_id_opt: Option<FuncId>,
    pub(super) whitespace_comment_scanner_counts_id_opt: Option<FuncId>,
    pub(super) whitespace_comment_scanner_hash_id_opt: Option<FuncId>,
}

pub(super) struct RegexpStringCommaHelperIds {
    pub(super) regexp_exec_global_object_or_null_id_opt: Option<FuncId>,
    pub(super) regexp_match_length_count_id_opt: Option<FuncId>,
    pub(super) string_comma_if_truthy_id_opt: Option<FuncId>,
}

pub(super) struct AllocationInitHelperIds {
    pub(super) new_object_id_opt: Option<FuncId>,
    pub(super) new_array_id_opt: Option<FuncId>,
    pub(super) initindex_id_opt: Option<FuncId>,
    pub(super) initprop_object_id_opt: Option<FuncId>,
    pub(super) initprop_value_id_opt: Option<FuncId>,
}

pub(super) struct CwcStringPropHelperIds {
    pub(super) cwc_string_prop_len_id_opt: Option<FuncId>,
    pub(super) cwc_boolean_prop_as_number_id_opt: Option<FuncId>,
    pub(super) string_prop_strict_eq_id_opt: Option<FuncId>,
    pub(super) entry_this_string_prop_const_strict_eq_id_opt: Option<FuncId>,
}

pub(super) struct HelperCoercionCwcHelperIds {
    pub(super) helper_coercion_relational_lt_id_opt: Option<FuncId>,
    pub(super) helper_coercion_relational_op_id_opt: Option<FuncId>,
    pub(super) cwc_string_prop_len_id_opt: Option<FuncId>,
    pub(super) cwc_boolean_prop_as_number_id_opt: Option<FuncId>,
    pub(super) string_prop_strict_eq_id_opt: Option<FuncId>,
    pub(super) entry_this_string_prop_const_strict_eq_id_opt: Option<FuncId>,
}

pub(super) struct IndexedObjectHelperIds {
    pub(super) mwor_getprop_id_opt: Option<FuncId>,
    pub(super) getindex_id_opt: Option<FuncId>,
    pub(super) getindex_number_f64_with_deopt_site_id_opt: Option<FuncId>,
    pub(super) getindex_obj_id_opt: Option<FuncId>,
    pub(super) getindex_obj_with_deopt_site_id_opt: Option<FuncId>,
    pub(super) for_in_keys_object_id_opt: Option<FuncId>,
    pub(super) getindex_symbol_obj_id_opt: Option<FuncId>,
    pub(super) in_owned_string_key_on_object_id_opt: Option<FuncId>,
    pub(super) indexed_prototype_epoch_id_opt: Option<FuncId>,
}

pub(super) struct TypedArrayBufferHelperIds {
    pub(super) typed_array_data_ptr_id_opt: Option<FuncId>,
    pub(super) typed_array_len_id_opt: Option<FuncId>,
    pub(super) typed_array_kind_id_opt: Option<FuncId>,
    pub(super) typed_array_byte_mask_xor_inplace_id_opt: Option<FuncId>,
    pub(super) typed_array_byte_mask_xor_source_output_id_opt: Option<FuncId>,
    pub(super) typed_array_site320_full_continuation_kernel_id_opt: Option<FuncId>,
    pub(super) typed_array_site320_trip_point_trace_id_opt: Option<FuncId>,
    pub(super) buffer_backing_epoch_id_opt: Option<FuncId>,
}

pub(super) struct StringDirectCssTraceHelperIds {
    pub(super) string_direct_kind_id_opt: Option<FuncId>,
    pub(super) string_direct_data_ptr_id_opt: Option<FuncId>,
    pub(super) string_direct_len_id_opt: Option<FuncId>,
    pub(super) string_direct_published_data_ptr_id_opt: Option<FuncId>,
    pub(super) string_direct_published_len_id_opt: Option<FuncId>,
    pub(super) css_site813_hash_unit_trace_id_opt: Option<FuncId>,
    pub(super) css_site813_hash_store_trace_id_opt: Option<FuncId>,
    pub(super) css_site813_charcode_gate_trace_id_opt: Option<FuncId>,
}

pub(super) struct SetpropWriteStatusHelperIds {
    pub(super) setprop_id_opt: Option<FuncId>,
    pub(super) setprop_status_id_opt: Option<FuncId>,
    pub(super) setprop_value_status_id_opt: Option<FuncId>,
    pub(super) setprop_fresh_data_add_status_id_opt: Option<FuncId>,
    pub(super) setprop_fresh_string_data_add_status_id_opt: Option<FuncId>,
    pub(super) setprop_fresh_value_data_add_status_id_opt: Option<FuncId>,
    pub(super) setprop_fresh_tagged_value_data_add_status_id_opt: Option<FuncId>,
    pub(super) setprop_post_write_status_id_opt: Option<FuncId>,
    pub(super) setprop_shape_numeric_post_write_status_id_opt: Option<FuncId>,
}

pub(super) struct ObjectFieldRmwValueCellHelperIds {
    pub(super) object_field_rmw_dual_status_branch_trace_id_opt: Option<FuncId>,
    pub(super) object_field_rmw_raw_lookup_miss_trace_id_opt: Option<FuncId>,
    pub(super) object_field_rmw_value_cell_publish_id_opt: Option<FuncId>,
    pub(super) object_field_rmw_value_cell_publish_index_id_opt: Option<FuncId>,
    pub(super) object_field_rmw_value_cell_site_lookup_or_publish_id_opt: Option<FuncId>,
    pub(super) object_field_rmw_value_cell_receiver_set_lookup_or_publish_id_opt: Option<FuncId>,
    pub(super) object_field_rmw_value_cell_lookup_id_opt: Option<FuncId>,
}

pub(super) struct WriteIndexGlobalHelperIds {
    pub(super) set_this_prop_bool_id_opt: Option<FuncId>,
    pub(super) setprop_fresh_data_add_id_opt: Option<FuncId>,
    pub(super) mwor_setprop_id_opt: Option<FuncId>,
    pub(super) setindex_id_opt: Option<FuncId>,
    pub(super) setindex_status_id_opt: Option<FuncId>,
    pub(super) setindex_obj_id_opt: Option<FuncId>,
    pub(super) setindex_value_id_opt: Option<FuncId>,
    pub(super) setglobal_var_id_opt: Option<FuncId>,
}

pub(super) struct CapturedDirectCallPredicateHelperIds {
    pub(super) call_direct1_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call1_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call1_const_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call0_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call0_objret_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_string_from_code_point_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_predicate_call2_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_affine_charcode_strict_eq_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_range_helper_predicate_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_affine_helper_const_strict_eq_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_affine_helper_predicate_id_opt: Option<FuncId>,
    pub(super) captured_comment_directive_helper_id_opt: Option<FuncId>,
}

pub(super) struct DirectCallValueStoreHelperIds {
    pub(super) call_indexed_direct1_id_opt: Option<FuncId>,
    pub(super) call_direct1_void_id_opt: Option<FuncId>,
    pub(super) call_direct0_id_opt: Option<FuncId>,
    pub(super) call_direct0_value_store_dead_upvalue_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call0_value_store_dead_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call0_pop_token_return_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_call1_bool_value_store_keep_id_opt: Option<FuncId>,
    pub(super) call_direct1_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    pub(super) call_direct2_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    pub(super) call_direct3_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
    pub(super) call_direct3_numret_lanes_id_opt: Option<FuncId>,
    pub(super) call_direct4_value_store_dead_lanes_upvalue_id_opt: Option<FuncId>,
}

pub(super) struct CapturedUpvalueMutationHelperIds {
    pub(super) captured_upvalue_not_id_opt: Option<FuncId>,
    pub(super) value_store_dead_lane_upvalue_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_copy_dead_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_ge_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_lt_id_opt: Option<FuncId>,
    pub(super) local_captured_upvalue_lt_id_opt: Option<FuncId>,
    pub(super) local_captured_upvalue_scaled_lt_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_const_strict_eq_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_string_const_strict_eq_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_bool_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_bitmask_truthy_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_numeric_truthy_bitmask_keep_chain_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_bitor_store_dead_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_add_store_dead_id_opt: Option<FuncId>,
    pub(super) captured_upvalue_post_inc_store_dead_id_opt: Option<FuncId>,
}

pub(super) struct ArrayMutationHelperIds {
    pub(super) array_push1_id_opt: Option<FuncId>,
    pub(super) array_push1_status_id_opt: Option<FuncId>,
    pub(super) array_push1_obj_id_opt: Option<FuncId>,
    pub(super) array_push1_obj_status_id_opt: Option<FuncId>,
    pub(super) array_pop_obj_id_opt: Option<FuncId>,
    pub(super) array_push1_owned_string_id_opt: Option<FuncId>,

    pub(super) array_push1_owned_string_status_id_opt: Option<FuncId>,
    pub(super) array_push1_literal_concat_value_id_opt: Option<FuncId>,
    pub(super) array_push1_literal_concat_value_nostore_id_opt: Option<FuncId>,
    pub(super) array_push1_literal_concat_i64_nostore_id_opt: Option<FuncId>,
    pub(super) array_push1_literal_concat_i64_no_len_update_id_opt: Option<FuncId>,
    pub(super) array_push_method_epoch_id_opt: Option<FuncId>,
    pub(super) array_virtual_length_read_id_opt: Option<FuncId>,
    pub(super) array_virtual_length_writeback_id_opt: Option<FuncId>,
}

pub(super) fn declare_raw_packed_read_helper(
    module: &mut JITModule,
    has_getindex: bool,
    packed_read_raw_probe: bool,
) -> Result<Option<FuncId>, String> {
    if has_getindex && packed_read_raw_probe {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Ok(Some(
            module
                .declare_function("jit_packed_read_raw_thunk", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_packed_read_raw_thunk: {e}"))?,
        ))
    } else {
        Ok(None)
    }
}

pub(super) fn declare_setprop_write_status_helpers(
    module: &mut JITModule,
    has_setprop: bool,
    lejit_stub: bool,
    function_tier_setprop_status_deopt: bool,
    direct_object_field_rmw_pre_write_trip_for_lowering: bool,
    straight_line_final_metadata_setprop_site_index_is_some: bool,
    mixed_local_domains_is_some: bool,
    fresh_object_factory_mixed_domain_admission: bool,
    entry_this_constructor_field_store_mixed_value_admission: bool,
    direct_object_field_rmw_dual_status_trip_for_lowering: bool,
) -> Result<SetpropWriteStatusHelperIds, String> {
    let setprop_id_opt = if has_setprop {
        let mut sig = module.make_signature();
        if lejit_stub {
            sig.params.push(AbiParam::new(I64));
        }
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        let name = if lejit_stub {
            "jit_setprop_with_ic"
        } else {
            "jit_setprop_on_object"
        };
        Some(
            module
                .declare_function(name, Linkage::Import, &sig)
                .map_err(|e| format!("declare {name}: {e}"))?,
        )
    } else {
        None
    };
    let setprop_status_id_opt = if has_setprop
        && (function_tier_setprop_status_deopt
            || direct_object_field_rmw_pre_write_trip_for_lowering
            || straight_line_final_metadata_setprop_site_index_is_some)
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_setprop_on_object_status", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setprop_on_object_status: {e}"))?,
        )
    } else {
        None
    };
    let setprop_value_status_id_opt = if has_setprop && mixed_local_domains_is_some {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_setprop_value_on_object_status", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setprop_value_on_object_status: {e}"))?,
        )
    } else {
        None
    };
    let setprop_fresh_data_add_status_id_opt = if has_setprop
        && fresh_object_factory_mixed_domain_admission
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_setprop_fresh_data_add_on_object_status",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_setprop_fresh_data_add_on_object_status: {e}"))?,
        )
    } else {
        None
    };
    let setprop_fresh_string_data_add_status_id_opt =
        if has_setprop && fresh_object_factory_mixed_domain_admission {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function(
                        "jit_setprop_fresh_string_data_add_on_object_status",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_setprop_fresh_string_data_add_on_object_status: {e}")
                    })?,
            )
        } else {
            None
        };
    let setprop_fresh_value_data_add_status_id_opt =
        if has_setprop && entry_this_constructor_field_store_mixed_value_admission {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function(
                        "jit_setprop_fresh_value_data_add_on_object_status",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_setprop_fresh_value_data_add_on_object_status: {e}")
                    })?,
            )
        } else {
            None
        };
    let setprop_fresh_tagged_value_data_add_status_id_opt = if has_setprop
        && entry_this_constructor_field_store_mixed_value_admission
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_setprop_fresh_tagged_value_data_add_on_object_status",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_setprop_fresh_tagged_value_data_add_on_object_status: {e}")
                })?,
        )
    } else {
        None
    };
    let setprop_post_write_status_id_opt =
        if has_setprop && direct_object_field_rmw_dual_status_trip_for_lowering {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function(
                        "jit_setprop_on_object_post_write_status",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| format!("declare jit_setprop_on_object_post_write_status: {e}"))?,
            )
        } else {
            None
        };
    let setprop_shape_numeric_post_write_status_id_opt = if has_setprop
        && direct_object_field_rmw_dual_status_trip_for_lowering
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_setprop_shape_numeric_post_write_status",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_setprop_shape_numeric_post_write_status: {e}"))?,
        )
    } else {
        None
    };

    Ok(SetpropWriteStatusHelperIds {
        setprop_id_opt,
        setprop_status_id_opt,
        setprop_value_status_id_opt,
        setprop_fresh_data_add_status_id_opt,
        setprop_fresh_string_data_add_status_id_opt,
        setprop_fresh_value_data_add_status_id_opt,
        setprop_fresh_tagged_value_data_add_status_id_opt,
        setprop_post_write_status_id_opt,
        setprop_shape_numeric_post_write_status_id_opt,
    })
}

pub(super) fn declare_object_field_rmw_value_cell_helpers(
    module: &mut JITModule,
    has_setprop: bool,
    direct_object_field_rmw_dual_status_trip_for_lowering: bool,
    direct_object_field_rmw_frame_base_trip_for_lowering: bool,
) -> Result<ObjectFieldRmwValueCellHelperIds, String> {
    let object_field_rmw_dual_status_branch_trace_id_opt = if has_setprop
        && direct_object_field_rmw_dual_status_trip_for_lowering
        && env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_DUAL_STATUS_BRANCH_TRACE")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_dual_status_branch_trace",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_object_field_rmw_dual_status_branch_trace: {e}")
                })?,
        )
    } else {
        None
    };
    let object_field_rmw_raw_lookup_miss_trace_id_opt = if has_setprop
        && direct_object_field_rmw_dual_status_trip_for_lowering
        && env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RAW_LOOKUP_MISS_TRACE")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_raw_lookup_miss_trace",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_object_field_rmw_raw_lookup_miss_trace: {e}"))?,
        )
    } else {
        None
    };
    let object_field_rmw_value_cell_publish_id_opt = if has_setprop
        && direct_object_field_rmw_dual_status_trip_for_lowering
        && (env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH")
            || env_flag_truthy(
                "CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_UNSAFE_D_NEGATIVE",
            )) {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_value_cell_publish",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_object_field_rmw_value_cell_publish: {e}"))?,
        )
    } else {
        None
    };
    let object_field_rmw_value_cell_publish_index_id_opt = if has_setprop
        && direct_object_field_rmw_dual_status_trip_for_lowering
        && env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_INDEX")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_value_cell_publish_index",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_object_field_rmw_value_cell_publish_index: {e}")
                })?,
        )
    } else {
        None
    };
    let object_field_rmw_value_cell_site_lookup_or_publish_id_opt = if has_setprop
        && (direct_object_field_rmw_dual_status_trip_for_lowering
            || direct_object_field_rmw_frame_base_trip_for_lowering)
        && env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_value_cell_site_lookup_or_publish",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_object_field_rmw_value_cell_site_lookup_or_publish: {e}")
                })?,
        )
    } else {
        None
    };
    let object_field_rmw_value_cell_receiver_set_lookup_or_publish_id_opt = if has_setprop
        && (direct_object_field_rmw_dual_status_trip_for_lowering
            || direct_object_field_rmw_frame_base_trip_for_lowering)
        && (env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RECEIVER_SET_CELL_INDEX_CACHE")
            || env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RECEIVER_SET_INLINE_CONSUMPTION"))
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_value_cell_receiver_set_lookup_or_publish",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!(
                        "declare jit_object_field_rmw_value_cell_receiver_set_lookup_or_publish: {e}"
                    )
                })?,
        )
    } else {
        None
    };
    let object_field_rmw_value_cell_lookup_id_opt = if has_setprop
        && (direct_object_field_rmw_dual_status_trip_for_lowering
            || direct_object_field_rmw_frame_base_trip_for_lowering)
        && env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_VALUE_CELL_LOOKUP_HELPER")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_object_field_rmw_value_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_object_field_rmw_value_cell_lookup: {e}"))?,
        )
    } else {
        None
    };

    Ok(ObjectFieldRmwValueCellHelperIds {
        object_field_rmw_dual_status_branch_trace_id_opt,
        object_field_rmw_raw_lookup_miss_trace_id_opt,
        object_field_rmw_value_cell_publish_id_opt,
        object_field_rmw_value_cell_publish_index_id_opt,
        object_field_rmw_value_cell_site_lookup_or_publish_id_opt,
        object_field_rmw_value_cell_receiver_set_lookup_or_publish_id_opt,
        object_field_rmw_value_cell_lookup_id_opt,
    })
}

pub(super) fn declare_write_index_global_helpers(
    module: &mut JITModule,
    has_set_this_prop_bool: bool,
    has_setprop: bool,
    committed_write_continuation_candidate_is_some: bool,
    mwor_guard_probe: bool,
    has_setindex: bool,
    has_setglobal_var: bool,
) -> Result<WriteIndexGlobalHelperIds, String> {
    let set_this_prop_bool_id_opt = if has_set_this_prop_bool {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_set_this_prop_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_set_this_prop_bool: {e}"))?,
        )
    } else {
        None
    };
    let setprop_fresh_data_add_id_opt =
        if has_setprop && committed_write_continuation_candidate_is_some {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_setprop_fresh_data_add_on_object",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| format!("declare jit_setprop_fresh_data_add_on_object: {e}"))?,
            )
        } else {
            None
        };
    let mwor_setprop_id_opt = if has_setprop && mwor_guard_probe {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_mwor_setprop_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_mwor_setprop_on_object: {e}"))?,
        )
    } else {
        None
    };
    let setindex_id_opt = if has_setindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_setindex_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setindex_on_object: {e}"))?,
        )
    } else {
        None
    };
    let setindex_status_id_opt = if has_setindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_setindex_on_object_status", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setindex_on_object_status: {e}"))?,
        )
    } else {
        None
    };
    let setindex_obj_id_opt = if has_setindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_setindex_obj_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setindex_obj_on_object: {e}"))?,
        )
    } else {
        None
    };
    let setindex_value_id_opt = if has_setindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_setindex_value_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setindex_value_on_object: {e}"))?,
        )
    } else {
        None
    };
    let setglobal_var_id_opt = if has_setglobal_var {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_setglobal_var", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_setglobal_var: {e}"))?,
        )
    } else {
        None
    };

    Ok(WriteIndexGlobalHelperIds {
        set_this_prop_bool_id_opt,
        setprop_fresh_data_add_id_opt,
        mwor_setprop_id_opt,
        setindex_id_opt,
        setindex_status_id_opt,
        setindex_obj_id_opt,
        setindex_value_id_opt,
        setglobal_var_id_opt,
    })
}

pub(super) fn declare_captured_direct_call_predicate_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<CapturedDirectCallPredicateHelperIds, String> {
    let call_direct1_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct1", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct1: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call1_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_captured_upvalue_call1", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_call1: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call1_const_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_captured_upvalue_call1_const", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_call1_const: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call0_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_captured_upvalue_call0", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_call0: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call0_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_call0_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_call0_objret: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_string_from_code_point_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_string_from_code_point",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_string_from_code_point: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_predicate_call2_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_predicate_call2",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_predicate_call2: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_affine_charcode_strict_eq_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_affine_charcode_strict_eq",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_captured_upvalue_affine_charcode_strict_eq: {e}")
                })?,
        )
    } else {
        None
    };
    let captured_upvalue_range_helper_predicate_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_range_helper_predicate",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_range_helper_predicate: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_affine_helper_const_strict_eq_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_affine_helper_const_strict_eq",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_captured_upvalue_affine_helper_const_strict_eq: {e}")
                })?,
        )
    } else {
        None
    };
    let captured_upvalue_affine_helper_predicate_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_affine_helper_predicate",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_captured_upvalue_affine_helper_predicate: {e}")
                })?,
        )
    } else {
        None
    };
    let captured_comment_directive_helper_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_comment_directive_helper",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_comment_directive_helper: {e}"))?,
        )
    } else {
        None
    };

    Ok(CapturedDirectCallPredicateHelperIds {
        call_direct1_id_opt,
        captured_upvalue_call1_id_opt,
        captured_upvalue_call1_const_id_opt,
        captured_upvalue_call0_id_opt,
        captured_upvalue_call0_objret_id_opt,
        captured_upvalue_string_from_code_point_id_opt,
        captured_upvalue_predicate_call2_id_opt,
        captured_upvalue_affine_charcode_strict_eq_id_opt,
        captured_upvalue_range_helper_predicate_id_opt,
        captured_upvalue_affine_helper_const_strict_eq_id_opt,
        captured_upvalue_affine_helper_predicate_id_opt,
        captured_comment_directive_helper_id_opt,
    })
}

pub(super) fn declare_direct_call_value_store_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<DirectCallValueStoreHelperIds, String> {
    let call_indexed_direct1_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_indexed_direct1", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_indexed_direct1: {e}"))?,
        )
    } else {
        None
    };
    let call_direct1_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct1_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct1_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct0_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct0", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct0: {e}"))?,
        )
    } else {
        None
    };
    let call_direct0_value_store_dead_upvalue_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct0_value_store_dead_upvalue",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_direct0_value_store_dead_upvalue: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call0_value_store_dead_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_call0_value_store_dead",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_call0_value_store_dead: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call0_pop_token_return_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_call0_pop_token_return",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_call0_pop_token_return: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_call1_bool_value_store_keep_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_call1_bool_value_store_keep",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_captured_upvalue_call1_bool_value_store_keep: {e}")
                })?,
        )
    } else {
        None
    };
    let call_direct1_value_store_dead_lanes_upvalue_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct1_value_store_dead_lanes_upvalue",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_call_direct1_value_store_dead_lanes_upvalue: {e}")
                })?,
        )
    } else {
        None
    };
    let call_direct2_value_store_dead_lanes_upvalue_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..2 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct2_value_store_dead_lanes_upvalue",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_call_direct2_value_store_dead_lanes_upvalue: {e}")
                })?,
        )
    } else {
        None
    };
    let call_direct3_value_store_dead_lanes_upvalue_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..3 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct3_value_store_dead_lanes_upvalue",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_call_direct3_value_store_dead_lanes_upvalue: {e}")
                })?,
        )
    } else {
        None
    };
    let call_direct3_numret_lanes_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        for _ in 0..3 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct3_numret_lanes", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct3_numret_lanes: {e}"))?,
        )
    } else {
        None
    };
    let call_direct4_value_store_dead_lanes_upvalue_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..4 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct4_value_store_dead_lanes_upvalue",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_call_direct4_value_store_dead_lanes_upvalue: {e}")
                })?,
        )
    } else {
        None
    };

    Ok(DirectCallValueStoreHelperIds {
        call_indexed_direct1_id_opt,
        call_direct1_void_id_opt,
        call_direct0_id_opt,
        call_direct0_value_store_dead_upvalue_id_opt,
        captured_upvalue_call0_value_store_dead_id_opt,
        captured_upvalue_call0_pop_token_return_id_opt,
        captured_upvalue_call1_bool_value_store_keep_id_opt,
        call_direct1_value_store_dead_lanes_upvalue_id_opt,
        call_direct2_value_store_dead_lanes_upvalue_id_opt,
        call_direct3_value_store_dead_lanes_upvalue_id_opt,
        call_direct3_numret_lanes_id_opt,
        call_direct4_value_store_dead_lanes_upvalue_id_opt,
    })
}

pub(super) fn declare_captured_upvalue_mutation_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<CapturedUpvalueMutationHelperIds, String> {
    let captured_upvalue_not_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_not", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_not: {e}"))?,
        )
    } else {
        None
    };
    let value_store_dead_lane_upvalue_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_value_store_dead_lane_upvalue", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_value_store_dead_lane_upvalue: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_copy_dead_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_copy_dead", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_copy_dead: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_ge_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_ge", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_ge: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_lt_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_lt", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_lt: {e}"))?,
        )
    } else {
        None
    };
    let local_captured_upvalue_lt_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_local_captured_upvalue_lt", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_local_captured_upvalue_lt: {e}"))?,
        )
    } else {
        None
    };
    let local_captured_upvalue_scaled_lt_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_local_captured_upvalue_scaled_lt",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_local_captured_upvalue_scaled_lt: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_const_strict_eq_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_const_strict_eq",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_const_strict_eq: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_string_const_strict_eq_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_string_const_strict_eq",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_string_const_strict_eq: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_bool_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_bool: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_bitmask_truthy_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_bitmask_truthy", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_bitmask_truthy: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_numeric_truthy_bitmask_keep_chain_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_numeric_truthy_bitmask_keep_chain",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_captured_upvalue_numeric_truthy_bitmask_keep_chain: {e}")
                })?,
        )
    } else {
        None
    };
    let captured_upvalue_bitor_store_dead_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_bitor_store_dead",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_bitor_store_dead: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_add_store_dead_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_captured_upvalue_add_store_dead", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_add_store_dead: {e}"))?,
        )
    } else {
        None
    };
    let captured_upvalue_post_inc_store_dead_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_captured_upvalue_post_inc_store_dead",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_captured_upvalue_post_inc_store_dead: {e}"))?,
        )
    } else {
        None
    };

    Ok(CapturedUpvalueMutationHelperIds {
        captured_upvalue_not_id_opt,
        value_store_dead_lane_upvalue_id_opt,
        captured_upvalue_copy_dead_id_opt,
        captured_upvalue_ge_id_opt,
        captured_upvalue_lt_id_opt,
        local_captured_upvalue_lt_id_opt,
        local_captured_upvalue_scaled_lt_id_opt,
        captured_upvalue_const_strict_eq_id_opt,
        captured_upvalue_string_const_strict_eq_id_opt,
        captured_upvalue_bool_id_opt,
        captured_upvalue_bitmask_truthy_id_opt,
        captured_upvalue_numeric_truthy_bitmask_keep_chain_id_opt,
        captured_upvalue_bitor_store_dead_id_opt,
        captured_upvalue_add_store_dead_id_opt,
        captured_upvalue_post_inc_store_dead_id_opt,
    })
}

pub(super) fn declare_array_mutation_helpers(
    module: &mut JITModule,
    parser_state_this_prop_array_push_local_value_contract: bool,
    fresh_array_push_indexed_read_entry_contract: bool,
    array_push_ic_loop_status_contract: bool,
    array_mutator_object_push_direct: bool,
    array_mutator_factory_object_push_direct: bool,
    array_mutator_object_pop_contract: bool,
    array_mutator_owned_string_push_contract: bool,
) -> Result<ArrayMutationHelperIds, String> {
    let array_push1_id_opt = if parser_state_this_prop_array_push_local_value_contract
        || fresh_array_push_indexed_read_entry_contract
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_array_push1", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push1: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_obj_id_opt = if array_mutator_object_push_direct
        || array_mutator_factory_object_push_direct
        || parser_state_this_prop_array_push_local_value_contract
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_array_push1_obj", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push1_obj: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_status_id_opt = if parser_state_this_prop_array_push_local_value_contract
        || fresh_array_push_indexed_read_entry_contract
        || array_push_ic_loop_status_contract
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_array_push1_status", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push1_status: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_obj_status_id_opt = if array_mutator_factory_object_push_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_array_push1_obj_status", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push1_obj_status: {e}"))?,
        )
    } else {
        None
    };
    let array_pop_obj_id_opt = if array_mutator_object_pop_contract {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_array_pop_obj", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_pop_obj: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_owned_string_id_opt = if array_mutator_owned_string_push_contract {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_array_push1_owned_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push1_owned_string: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_owned_string_status_id_opt = if array_mutator_owned_string_push_contract {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_array_push1_owned_string_status", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push1_owned_string_status: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_literal_concat_value_id_opt = if array_mutator_owned_string_push_contract {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_array_push1_literal_concat_value",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_array_push1_literal_concat_value: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_literal_concat_value_nostore_id_opt =
        if array_mutator_owned_string_push_contract {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_array_push1_literal_concat_value_nostore",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_array_push1_literal_concat_value_nostore: {e}")
                    })?,
            )
        } else {
            None
        };
    let array_push1_literal_concat_i64_nostore_id_opt = if array_mutator_owned_string_push_contract
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_array_push1_literal_concat_i64_nostore",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_array_push1_literal_concat_i64_nostore: {e}"))?,
        )
    } else {
        None
    };
    let array_push1_literal_concat_i64_no_len_update_id_opt =
        if array_mutator_owned_string_push_contract {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_array_push1_literal_concat_i64_no_len_update",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_array_push1_literal_concat_i64_no_len_update: {e}")
                    })?,
            )
        } else {
            None
        };
    let array_push_method_epoch_id_opt = if array_mutator_owned_string_push_contract {
        let mut sig = module.make_signature();
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_array_push_method_epoch", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_push_method_epoch: {e}"))?,
        )
    } else {
        None
    };
    let array_virtual_length_read_id_opt = if array_mutator_owned_string_push_contract {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_array_virtual_length_read", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_virtual_length_read: {e}"))?,
        )
    } else {
        None
    };
    let array_virtual_length_writeback_id_opt = if array_mutator_owned_string_push_contract {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_array_virtual_length_writeback", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_virtual_length_writeback: {e}"))?,
        )
    } else {
        None
    };

    Ok(ArrayMutationHelperIds {
        array_push1_id_opt,
        array_push1_status_id_opt,
        array_push1_obj_id_opt,
        array_push1_obj_status_id_opt,
        array_pop_obj_id_opt,
        array_push1_owned_string_id_opt,
        array_push1_owned_string_status_id_opt,
        array_push1_literal_concat_value_id_opt,
        array_push1_literal_concat_value_nostore_id_opt,
        array_push1_literal_concat_i64_nostore_id_opt,
        array_push1_literal_concat_i64_no_len_update_id_opt,
        array_push_method_epoch_id_opt,
        array_virtual_length_read_id_opt,
        array_virtual_length_writeback_id_opt,
    })
}

pub(super) fn declare_direct_call_object_return_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<DirectCallObjectReturnHelperIds, String> {
    let call_direct0_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct0_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct0_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_direct1_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct1_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct1_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_direct1_obj_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct1_obj_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct1_obj_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_direct1_objret_nonnull_guard_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct1_objret_nonnull_guard",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_direct1_objret_nonnull_guard: {e}"))?,
        )
    } else {
        None
    };

    Ok(DirectCallObjectReturnHelperIds {
        call_direct0_objret_id_opt,
        call_direct1_objret_id_opt,
        call_direct1_obj_objret_id_opt,
        call_direct1_objret_nonnull_guard_id_opt,
    })
}

pub(super) fn declare_host_method_core_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
    has_host_method2_void: bool,
    has_host_map_string_key_increment: bool,
    has_host_map_substr_key_increment: bool,
    has_destructuring_iter_open_obj: bool,
    has_destructuring_iter_close: bool,
) -> Result<HostMethodCoreHelperIds, String> {
    let host_method1_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_method1_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method1_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_method2_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_method2_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method2_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_method2_void_id_opt = if has_host_method2_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_method2_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method2_void: {e}"))?,
        )
    } else {
        None
    };
    let host_map_string_key_increment_id_opt = if has_host_map_string_key_increment {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_map_string_key_increment", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_map_string_key_increment: {e}"))?,
        )
    } else {
        None
    };
    let host_map_substr_key_increment_id_opt = if has_host_map_substr_key_increment {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_map_substr_key_increment", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_map_substr_key_increment: {e}"))?,
        )
    } else {
        None
    };
    let host_map_substr_key_increment_num_id_opt = if has_host_map_substr_key_increment {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_host_map_substr_key_increment_num",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_host_map_substr_key_increment_num: {e}"))?,
        )
    } else {
        None
    };
    let host_map_substr_key_increment_batch_id_opt = if has_host_map_substr_key_increment {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_host_map_substr_key_increment_batch",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_host_map_substr_key_increment_batch: {e}"))?,
        )
    } else {
        None
    };
    let host_map_storage_slice_key_increment_id_opt = if has_host_map_substr_key_increment {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_host_map_storage_slice_key_increment",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_host_map_storage_slice_key_increment: {e}"))?,
        )
    } else {
        None
    };
    let host_map_storage_identity_id_opt = if has_host_map_substr_key_increment {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_map_storage_identity", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_map_storage_identity: {e}"))?,
        )
    } else {
        None
    };
    let destructuring_iter_open_obj_id_opt = if has_destructuring_iter_open_obj {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_destr_iter_open_obj", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_destr_iter_open_obj: {e}"))?,
        )
    } else {
        None
    };
    let destructuring_iter_close_id_opt = if has_destructuring_iter_close {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_destr_iter_close", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_destr_iter_close: {e}"))?,
        )
    } else {
        None
    };
    let host_method0_numret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method0_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method0_numret: {e}"))?,
        )
    } else {
        None
    };
    let host_method1_numret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method1_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method1_numret: {e}"))?,
        )
    } else {
        None
    };
    let host_method2_tagged_numret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        for _ in 0..6 {
            sig.params.push(AbiParam::new(I64));
        }
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method2_tagged_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method2_tagged_numret: {e}"))?,
        )
    } else {
        None
    };
    let host_method3_tagged_numret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        for _ in 0..8 {
            sig.params.push(AbiParam::new(I64));
        }
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method3_tagged_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method3_tagged_numret: {e}"))?,
        )
    } else {
        None
    };
    let host_method1_obj_numret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method1_obj_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method1_obj_numret: {e}"))?,
        )
    } else {
        None
    };
    let array_is_array_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_array_is_array", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_array_is_array: {e}"))?,
        )
    } else {
        None
    };

    Ok(HostMethodCoreHelperIds {
        host_method1_objret_id_opt,
        host_method2_objret_id_opt,
        host_method2_void_id_opt,
        host_map_string_key_increment_id_opt,
        host_map_substr_key_increment_id_opt,
        host_map_substr_key_increment_num_id_opt,
        host_map_substr_key_increment_batch_id_opt,
        host_map_storage_identity_id_opt,
        host_map_storage_slice_key_increment_id_opt,
        destructuring_iter_open_obj_id_opt,
        destructuring_iter_close_id_opt,
        host_method0_numret_id_opt,
        host_method1_numret_id_opt,
        host_method2_tagged_numret_id_opt,
        host_method3_tagged_numret_id_opt,
        host_method1_obj_numret_id_opt,
        array_is_array_id_opt,
    })
}

pub(super) fn declare_host_string_global_property_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<HostStringGlobalPropertyHelperIds, String> {
    let host_method1_string_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method1_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method1_string: {e}"))?,
        )
    } else {
        None
    };
    let host_method2_string_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method2_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method2_string: {e}"))?,
        )
    } else {
        None
    };
    let host_method2_string_len_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method2_string_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method2_string_len: {e}"))?,
        )
    } else {
        None
    };
    let host_method4_string_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_method4_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_method4_string: {e}"))?,
        )
    } else {
        None
    };
    let host_global_object_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_global_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_global_object: {e}"))?,
        )
    } else {
        None
    };
    let host_global_instanceof_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_global_instanceof", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_global_instanceof: {e}"))?,
        )
    } else {
        None
    };
    let host_object_prop_string_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_object_prop_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_object_prop_string: {e}"))?,
        )
    } else {
        None
    };
    let host_object_prop_numret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_object_prop_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_object_prop_numret: {e}"))?,
        )
    } else {
        None
    };
    let direct_call_obj_prop_add_const_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_direct_call_obj_prop_add_const", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_direct_call_obj_prop_add_const: {e}"))?,
        )
    } else {
        None
    };
    let host_object_method0_string_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_object_method0_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_object_method0_string: {e}"))?,
        )
    } else {
        None
    };
    let host_object_method1_string_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_host_object_method1_string", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_object_method1_string: {e}"))?,
        )
    } else {
        None
    };

    Ok(HostStringGlobalPropertyHelperIds {
        host_method1_string_id_opt,
        host_method2_string_id_opt,
        host_method2_string_len_id_opt,
        host_method4_string_id_opt,
        host_global_object_id_opt,
        host_global_instanceof_id_opt,
        host_object_prop_string_id_opt,
        host_object_prop_numret_id_opt,
        direct_call_obj_prop_add_const_id_opt,
        host_object_method0_string_id_opt,
        host_object_method1_string_id_opt,
    })
}

pub(super) fn declare_host_construct_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<HostConstructHelperIds, String> {
    let host_construct0_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_construct0_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_construct0_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_construct1_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_construct1_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_construct1_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_construct1_objarg_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_construct1_objarg_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_construct1_objarg_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_construct2_num_num_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_host_construct2_num_num_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_host_construct2_num_num_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_construct3_obj_num_num_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_host_construct3_obj_num_num_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_host_construct3_obj_num_num_objret: {e}"))?,
        )
    } else {
        None
    };
    let host_construct4_obj_mixed_num_num_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_host_construct4_obj_mixed_num_num_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_host_construct4_obj_mixed_num_num_objret: {e}")
                })?,
        )
    } else {
        None
    };

    Ok(HostConstructHelperIds {
        host_construct0_objret_id_opt,
        host_construct1_objret_id_opt,
        host_construct1_objarg_objret_id_opt,
        host_construct2_num_num_objret_id_opt,
        host_construct3_obj_num_num_objret_id_opt,
        host_construct4_obj_mixed_num_num_objret_id_opt,
    })
}

pub(super) fn declare_object_method1_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
    has_call_object_method1_obj_bool: bool,
    has_call_object_method1_mixed_bool: bool,
    has_call_object_method1_mixed_numret: bool,
    has_call_object_method1_mixed_objret: bool,
    has_call_object_method1_mixed_void: bool,
) -> Result<ObjectMethod1HelperIds, String> {
    let call_direct1_obj_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct1_obj", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct1_obj: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method1_obj_bool_id_opt = if has_call_object_method1_obj_bool {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_object_method1_obj_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method1_obj_bool: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method1_mixed_bool_id_opt = if has_call_object_method1_mixed_bool {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_object_method1_mixed_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method1_mixed_bool: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method1_mixed_numret_id_opt = if has_call_object_method1_mixed_numret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_call_object_method1_mixed_numret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_object_method1_mixed_numret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method1_mixed_objret_id_opt = if has_call_object_method1_mixed_objret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_object_method1_mixed_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_object_method1_mixed_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method1_mixed_void_id_opt = if has_call_object_method1_mixed_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method1_mixed_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method1_mixed_void: {e}"))?,
        )
    } else {
        None
    };
    let method1_void_stable_entry_cell_lookup_id_opt = if has_call_object_method1_mixed_void
        && env_flag_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_METHOD1_VOID_STABLE_ENTRY_CELL_CONSUMER",
            "CRUFT_LEJIT_METHOD1_VOID_STABLE_ENTRY_CELL_CONSUMER_DISABLE",
        ) {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_method1_void_stable_entry_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_method1_void_stable_entry_cell_lookup: {e}"))?,
        )
    } else {
        None
    };

    Ok(ObjectMethod1HelperIds {
        call_direct1_obj_id_opt,
        call_object_method1_obj_bool_id_opt,
        call_object_method1_mixed_bool_id_opt,
        call_object_method1_mixed_numret_id_opt,
        call_object_method1_mixed_objret_id_opt,
        call_object_method1_mixed_void_id_opt,
        method1_void_stable_entry_cell_lookup_id_opt,
    })
}

pub(super) fn declare_object_method_variadic_helpers(
    module: &mut JITModule,
    has_call_object_method2_mixed_bool: bool,
    has_call_object_method2_mixed_objret: bool,
    has_call_object_method2_mixed_void: bool,
    has_call_object_method3_mixed_bool: bool,
    has_call_object_method3_mixed_objret: bool,
    has_call_object_method5_mixed_objret: bool,
    has_call_object_method4_mixed_objret: bool,
    has_call_object_method4_mixed_bool: bool,
    has_call_object_method4_mixed_void: bool,
    has_call_object_method6_mixed_void: bool,
) -> Result<ObjectMethodVariadicHelperIds, String> {
    let call_object_method2_mixed_bool_id_opt = if has_call_object_method2_mixed_bool {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_object_method2_mixed_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method2_mixed_bool: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method2_mixed_objret_id_opt = if has_call_object_method2_mixed_objret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_object_method2_mixed_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_object_method2_mixed_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method2_mixed_void_id_opt = if has_call_object_method2_mixed_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method2_mixed_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method2_mixed_void: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method3_mixed_bool_id_opt = if has_call_object_method3_mixed_bool {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..3 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_object_method3_mixed_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method3_mixed_bool: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method3_mixed_objret_id_opt = if has_call_object_method3_mixed_objret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..3 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_object_method3_mixed_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_object_method3_mixed_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method5_mixed_objret_id_opt = if has_call_object_method5_mixed_objret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..5 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_object_method5_mixed_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_object_method5_mixed_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method4_mixed_objret_id_opt = if has_call_object_method4_mixed_objret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..4 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_object_method4_mixed_objret",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_object_method4_mixed_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method4_mixed_bool_id_opt = if has_call_object_method4_mixed_bool {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..4 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_object_method4_mixed_bool", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method4_mixed_bool: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method4_mixed_void_id_opt = if has_call_object_method4_mixed_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..4 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method4_mixed_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method4_mixed_void: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method6_mixed_void_id_opt = if has_call_object_method6_mixed_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        for _ in 0..6 {
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
        }
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method6_mixed_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method6_mixed_void: {e}"))?,
        )
    } else {
        None
    };

    Ok(ObjectMethodVariadicHelperIds {
        call_object_method2_mixed_bool_id_opt,
        call_object_method2_mixed_objret_id_opt,
        call_object_method2_mixed_void_id_opt,
        call_object_method3_mixed_bool_id_opt,
        call_object_method3_mixed_objret_id_opt,
        call_object_method5_mixed_objret_id_opt,
        call_object_method4_mixed_objret_id_opt,
        call_object_method4_mixed_bool_id_opt,
        call_object_method4_mixed_void_id_opt,
        call_object_method6_mixed_void_id_opt,
    })
}

pub(super) fn declare_stable_function_call_helpers(
    module: &mut JITModule,
    has_stable_function_call3_mixed: bool,
    has_stable_function_call2_mixed: bool,
) -> Result<StableFunctionCallHelperIds, String> {
    let stable_function_call3_mixed_id_opt = if has_stable_function_call3_mixed {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_stable_function_call3_mixed", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_stable_function_call3_mixed: {e}"))?,
        )
    } else {
        None
    };
    let stable_function_call2_mixed_id_opt = if has_stable_function_call2_mixed {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_stable_function_call2_mixed", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_stable_function_call2_mixed: {e}"))?,
        )
    } else {
        None
    };

    Ok(StableFunctionCallHelperIds {
        stable_function_call3_mixed_id_opt,
        stable_function_call2_mixed_id_opt,
    })
}

pub(super) fn declare_object_method_residual_helpers(
    module: &mut JITModule,
    has_call_object_method1_obj_void: bool,
    has_call_object_method0_void: bool,
    has_call_object_method0_objret: bool,
    has_call_object_method0_numret: bool,
) -> Result<ObjectMethodResidualHelperIds, String> {
    let call_object_method1_obj_void_id_opt = if has_call_object_method1_obj_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method1_obj_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method1_obj_void: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method0_void_id_opt = if has_call_object_method0_void {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method0_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method0_void: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method0_objret_id_opt = if has_call_object_method0_objret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_object_method0_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method0_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_object_method0_numret_id_opt = if has_call_object_method0_numret {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_object_method0_numret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_object_method0_numret: {e}"))?,
        )
    } else {
        None
    };
    let method0_numret_stable_entry_cell_lookup_id_opt = if has_call_object_method0_numret
        && env_flag_truthy("CRUFT_LEJIT_METHOD0_NUMRET_STABLE_ENTRY_CELL_CONSUMER")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_method0_numret_stable_entry_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_method0_numret_stable_entry_cell_lookup: {e}"))?,
        )
    } else {
        None
    };

    Ok(ObjectMethodResidualHelperIds {
        call_object_method1_obj_void_id_opt,
        call_object_method0_void_id_opt,
        call_object_method0_objret_id_opt,
        call_object_method0_numret_id_opt,
        method0_numret_stable_entry_cell_lookup_id_opt,
    })
}

pub(super) fn declare_forof_fastnext_helper(
    module: &mut JITModule,
    has_forof_fastnext: bool,
) -> Result<
    (
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
        Option<FuncId>,
    ),
    String,
> {
    if has_forof_fastnext {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        let object_id = module
            .declare_function("jit_forof_fastnext_object", Linkage::Import, &sig)
            .map_err(|e| format!("declare jit_forof_fastnext_object: {e}"))?;

        let mut object_status_sig = module.make_signature();
        object_status_sig.returns.push(AbiParam::new(I64));
        let object_status_id = module
            .declare_function(
                "jit_forof_fastnext_object_status",
                Linkage::Import,
                &object_status_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_object_status: {e}"))?;

        let mut collection_commit_sig = module.make_signature();
        collection_commit_sig.params.push(AbiParam::new(I64));
        collection_commit_sig.returns.push(AbiParam::new(I64));
        let collection_commit_id = module
            .declare_function(
                "jit_forof_fastnext_collection_commit",
                Linkage::Import,
                &collection_commit_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_collection_commit: {e}"))?;

        let mut collection_pair_destructure_sig = module.make_signature();
        collection_pair_destructure_sig
            .params
            .push(AbiParam::new(I64));
        collection_pair_destructure_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_pair_destructure_id = module
            .declare_function(
                "jit_forof_fastnext_collection_pair_destructure",
                Linkage::Import,
                &collection_pair_destructure_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_collection_pair_destructure: {e}"))?;

        let mut collection_pair_publish_commit_sig = module.make_signature();
        collection_pair_publish_commit_sig
            .params
            .push(AbiParam::new(I64));
        collection_pair_publish_commit_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_pair_publish_commit_id = module
            .declare_function(
                "jit_forof_fastnext_collection_pair_publish_commit",
                Linkage::Import,
                &collection_pair_publish_commit_sig,
            )
            .map_err(|e| {
                format!("declare jit_forof_fastnext_collection_pair_publish_commit: {e}")
            })?;

        let mut collection_map_entry_parts_publish_commit_sig = module.make_signature();
        collection_map_entry_parts_publish_commit_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_entry_parts_publish_commit_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_map_entry_parts_publish_commit_id = module
            .declare_function(
                "jit_forof_fastnext_collection_map_entry_parts_publish_commit",
                Linkage::Import,
                &collection_map_entry_parts_publish_commit_sig,
            )
            .map_err(|e| {
                format!("declare jit_forof_fastnext_collection_map_entry_parts_publish_commit: {e}")
            })?;

        let mut collection_map_storage_entry_publish_sig = module.make_signature();
        collection_map_storage_entry_publish_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_entry_publish_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_map_storage_entry_publish_id = module
            .declare_function(
                "jit_forof_fastnext_collection_map_storage_entry_publish",
                Linkage::Import,
                &collection_map_storage_entry_publish_sig,
            )
            .map_err(|e| {
                format!("declare jit_forof_fastnext_collection_map_storage_entry_publish: {e}")
            })?;

        let mut collection_map_storage_entry_publish_direct_carrier_sig = module.make_signature();
        collection_map_storage_entry_publish_direct_carrier_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_entry_publish_direct_carrier_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_entry_publish_direct_carrier_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_entry_publish_direct_carrier_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_entry_publish_direct_carrier_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_map_storage_entry_publish_direct_carrier_id = module
            .declare_function(
                "jit_forof_fastnext_collection_map_storage_entry_publish_direct_carrier",
                Linkage::Import,
                &collection_map_storage_entry_publish_direct_carrier_sig,
            )
            .map_err(|e| {
                format!(
                    "declare jit_forof_fastnext_collection_map_storage_entry_publish_direct_carrier: {e}"
                )
            })?;

        let mut collection_map_storage_entry_published_commit_sig = module.make_signature();
        collection_map_storage_entry_published_commit_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_entry_published_commit_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_map_storage_entry_published_commit_id = module
            .declare_function(
                "jit_forof_fastnext_collection_map_storage_entry_published_commit",
                Linkage::Import,
                &collection_map_storage_entry_published_commit_sig,
            )
            .map_err(|e| {
                format!(
                    "declare jit_forof_fastnext_collection_map_storage_entry_published_commit: {e}"
                )
            })?;

        let mut collection_map_storage_generated_cursor_commit_sig = module.make_signature();
        collection_map_storage_generated_cursor_commit_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_generated_cursor_commit_sig
            .params
            .push(AbiParam::new(I64));
        collection_map_storage_generated_cursor_commit_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_map_storage_generated_cursor_commit_id = module
            .declare_function(
                "jit_forof_fastnext_collection_map_storage_generated_cursor_commit",
                Linkage::Import,
                &collection_map_storage_generated_cursor_commit_sig,
            )
            .map_err(|e| {
                format!(
                    "declare jit_forof_fastnext_collection_map_storage_generated_cursor_commit: {e}"
                )
            })?;

        let mut collection_map_storage_stable_producer_handoff_witness_sig =
            module.make_signature();
        for _ in 0..7 {
            collection_map_storage_stable_producer_handoff_witness_sig
                .params
                .push(AbiParam::new(I64));
        }
        collection_map_storage_stable_producer_handoff_witness_sig
            .returns
            .push(AbiParam::new(I64));
        let collection_map_storage_stable_producer_handoff_witness_id = module
            .declare_function(
                "jit_forof_fastnext_collection_map_storage_stable_producer_handoff_witness",
                Linkage::Import,
                &collection_map_storage_stable_producer_handoff_witness_sig,
            )
            .map_err(|e| {
                format!(
                    "declare jit_forof_fastnext_collection_map_storage_stable_producer_handoff_witness: {e}"
                )
            })?;

        let mut scalar_sig = module.make_signature();
        scalar_sig.params.push(AbiParam::new(I64));
        scalar_sig.returns.push(AbiParam::new(F64));
        let scalar_id = module
            .declare_function("jit_forof_fastnext_scalar", Linkage::Import, &scalar_sig)
            .map_err(|e| format!("declare jit_forof_fastnext_scalar: {e}"))?;

        let mut status_sig = module.make_signature();
        status_sig.returns.push(AbiParam::new(I64));
        let scalar_status_id = module
            .declare_function(
                "jit_forof_fastnext_scalar_status",
                Linkage::Import,
                &status_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_scalar_status: {e}"))?;

        let mut pair_status_sig = module.make_signature();
        pair_status_sig.returns.push(AbiParam::new(I64));
        let pair_payload_status_id = module
            .declare_function(
                "jit_forof_fastnext_pair_payload_status",
                Linkage::Import,
                &pair_status_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_pair_payload_status: {e}"))?;

        let mut pair_key_sig = module.make_signature();
        pair_key_sig.returns.push(AbiParam::new(I64));
        let pair_key_handle_id = module
            .declare_function(
                "jit_forof_fastnext_pair_key_handle",
                Linkage::Import,
                &pair_key_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_pair_key_handle: {e}"))?;

        let mut pair_value_sig = module.make_signature();
        pair_value_sig.returns.push(AbiParam::new(F64));
        let pair_value_id = module
            .declare_function(
                "jit_forof_fastnext_pair_value",
                Linkage::Import,
                &pair_value_sig,
            )
            .map_err(|e| format!("declare jit_forof_fastnext_pair_value: {e}"))?;

        Ok((
            Some(object_id),
            Some(object_status_id),
            Some(collection_commit_id),
            Some(collection_pair_destructure_id),
            Some(collection_pair_publish_commit_id),
            Some(collection_map_entry_parts_publish_commit_id),
            Some(collection_map_storage_entry_publish_id),
            Some(collection_map_storage_entry_publish_direct_carrier_id),
            Some(collection_map_storage_entry_published_commit_id),
            Some(collection_map_storage_generated_cursor_commit_id),
            Some(collection_map_storage_stable_producer_handoff_witness_id),
            Some(scalar_id),
            Some(scalar_status_id),
            Some(pair_payload_status_id),
            Some(pair_key_handle_id),
            Some(pair_value_id),
        ))
    } else {
        Ok((
            None, None, None, None, None, None, None, None, None, None, None, None, None, None,
            None, None,
        ))
    }
}

pub(super) fn declare_direct_call2_core_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
) -> Result<DirectCall2CoreHelperIds, String> {
    let call_direct2_obj_num_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct2_obj_num", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_obj_num: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_obj_num_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_obj_num_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_obj_num_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_mixed_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_mixed_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_mixed_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_obj_num_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_obj_num_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_obj_num_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_num_num_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_num_num_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_num_num_objret: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_num_num_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct2_num_num", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_num_num: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_num_num_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_num_num_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_num_num_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_obj_obj_predicate_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_obj_obj_predicate", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_obj_obj_predicate: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_obj_num_predicate_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_obj_num_predicate", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_obj_num_predicate: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_obj_string_predicate_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct2_obj_string_predicate",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_direct2_obj_string_predicate: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_num_obj_predicate_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_num_obj_predicate", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_num_obj_predicate: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_num_obj_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_direct2_num_obj", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_num_obj: {e}"))?,
        )
    } else {
        None
    };

    Ok(DirectCall2CoreHelperIds {
        helper_deopt_pending_id_opt: if has_call_direct {
            let mut sig = module.make_signature();
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function("jit_direct_call_completion_status", Linkage::Import, &sig)
                    .map_err(|e| format!("declare jit_direct_call_completion_status: {e}"))?,
            )
        } else {
            None
        },
        direct_call_begin_id_opt: if has_call_direct {
            let sig = module.make_signature();
            Some(
                module
                    .declare_function("jit_direct_call_begin", Linkage::Import, &sig)
                    .map_err(|e| format!("declare jit_direct_call_begin: {e}"))?,
            )
        } else {
            None
        },
        call_direct2_obj_num_id_opt,
        call_direct2_obj_num_void_id_opt,
        call_direct2_mixed_void_id_opt,
        call_direct2_obj_num_objret_id_opt,
        call_direct2_num_num_objret_id_opt,
        call_direct2_num_num_id_opt,
        call_direct2_num_num_void_id_opt,
        call_direct2_obj_obj_predicate_id_opt,
        call_direct2_obj_num_predicate_id_opt,
        call_direct2_obj_string_predicate_id_opt,
        call_direct2_num_obj_predicate_id_opt,
        call_direct2_num_obj_id_opt,
    })
}

pub(super) fn declare_direct_call_residual_helpers(
    module: &mut JITModule,
    has_call_direct: bool,
    has_call_direct2_prop_predicate: bool,
) -> Result<DirectCallResidualHelperIds, String> {
    let nbody_advance_many_obj_num_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_nbody_advance_many_obj_num_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_nbody_advance_many_obj_num_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct3_diag_obj_num_mixed_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_call_direct3_diag_obj_num_mixed_void",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_direct3_diag_obj_num_mixed_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct3_obj_obj_obj_void_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct3_obj_obj_obj_void", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct3_obj_obj_obj_void: {e}"))?,
        )
    } else {
        None
    };
    let call_direct3_obj_obj_obj_objret_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct3_obj_obj_obj_objret", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct3_obj_obj_obj_objret: {e}"))?,
        )
    } else {
        None
    };
    let packed_range_membership_dense_ptr_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_packed_range_membership_dense_ptr",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_packed_range_membership_dense_ptr: {e}"))?,
        )
    } else {
        None
    };
    let packed_range_membership_dense_len_id_opt = if has_call_direct {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_packed_range_membership_dense_len",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_packed_range_membership_dense_len: {e}"))?,
        )
    } else {
        None
    };
    let call_direct2_prop_predicate_id_opt = if has_call_direct2_prop_predicate {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_direct2_prop_predicate", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_direct2_prop_predicate: {e}"))?,
        )
    } else {
        None
    };

    Ok(DirectCallResidualHelperIds {
        nbody_advance_many_obj_num_void_id_opt,
        call_direct3_diag_obj_num_mixed_void_id_opt,
        call_direct3_obj_obj_obj_void_id_opt,
        call_direct3_obj_obj_obj_objret_id_opt,
        packed_range_membership_dense_ptr_id_opt,
        packed_range_membership_dense_len_id_opt,
        call_direct2_prop_predicate_id_opt,
    })
}

pub(super) fn declare_aria_generated_constraint_helpers(
    module: &mut JITModule,
    has_aria_parent_predicate_fusion: bool,
    aria_string_content_comparison_enabled: bool,
) -> Result<AriaGeneratedConstraintHelperIds, String> {
    let aria_parent_predicate_fusion_id_opt = if has_aria_parent_predicate_fusion {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_aria_parent_predicate_fusion", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_aria_parent_predicate_fusion: {e}"))?,
        )
    } else {
        None
    };
    let aria_string_content_eq_id_opt =
        if has_aria_parent_predicate_fusion && aria_string_content_comparison_enabled {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function("jit_aria_string_content_eq", Linkage::Import, &sig)
                    .map_err(|e| format!("declare jit_aria_string_content_eq: {e}"))?,
            )
        } else {
            None
        };

    Ok(AriaGeneratedConstraintHelperIds {
        aria_parent_predicate_fusion_id_opt,
        aria_string_content_eq_id_opt,
    })
}

pub(super) fn declare_captured_call_leaf_helpers(
    module: &mut JITModule,
    has_captured_call_leaf: bool,
) -> Result<CapturedCallLeafHelperIds, String> {
    let call_captured_add_arg_store_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_captured_add_arg_store", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_captured_add_arg_store: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_numeric_guard_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_call_captured_numeric_guard", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_captured_numeric_guard: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_lcg_ratio_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_captured_lcg_ratio", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_captured_lcg_ratio: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_string_char_code_at_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_call_captured_string_char_code_at",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_captured_string_char_code_at: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_string_char_code_at_upvalue_index_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_call_captured_string_char_code_at_upvalue_index",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_call_captured_string_char_code_at_upvalue_index: {e}")
                })?,
        )
    } else {
        None
    };
    let call_captured_charcode_eq_advance_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_call_captured_charcode_eq_advance",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_captured_charcode_eq_advance: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_ascii_ident_advance_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_call_captured_ascii_ident_advance",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_captured_ascii_ident_advance: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_numeric_set_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_captured_numeric_set", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_captured_numeric_set: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_numeric_get_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_call_captured_numeric_get", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_call_captured_numeric_get: {e}"))?,
        )
    } else {
        None
    };
    let call_captured_charcode_eq_advance_i64_id_opt = if has_captured_call_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_call_captured_charcode_eq_advance_i64",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_call_captured_charcode_eq_advance_i64: {e}"))?,
        )
    } else {
        None
    };

    Ok(CapturedCallLeafHelperIds {
        call_captured_add_arg_store_id_opt,
        call_captured_numeric_guard_id_opt,
        call_captured_lcg_ratio_id_opt,
        call_captured_string_char_code_at_id_opt,
        call_captured_string_char_code_at_upvalue_index_id_opt,
        call_captured_charcode_eq_advance_id_opt,
        call_captured_ascii_ident_advance_id_opt,
        call_captured_numeric_set_id_opt,
        call_captured_numeric_get_id_opt,
        call_captured_charcode_eq_advance_i64_id_opt,
    })
}

pub(super) fn declare_buffer_integer_bridge_helpers(
    module: &mut JITModule,
    has_buffer_write_u32be_integer_bridge: bool,
    has_buffer_write_u32le_integer_bridge: bool,
    has_buffer_write_u8_integer_bridge: bool,
    has_buffer_write_u16be_integer_bridge: bool,
    has_buffer_write_u16le_integer_bridge: bool,
    has_buffer_numeric_read_integer_bridge: bool,
) -> Result<BufferIntegerBridgeHelperIds, String> {
    let buffer_write_u32be_leaf_id_opt = if has_buffer_write_u32be_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_buffer_write_u32be_u32_offset", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_write_u32be_u32_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_write_u32le_leaf_id_opt = if has_buffer_write_u32le_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_buffer_write_u32le_u32_offset", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_write_u32le_u32_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_write_u8_leaf_id_opt = if has_buffer_write_u8_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_buffer_write_u8_u32_offset", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_write_u8_u32_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_write_u16be_leaf_id_opt = if has_buffer_write_u16be_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_buffer_write_u16be_u32_offset", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_write_u16be_u32_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_write_u16le_leaf_id_opt = if has_buffer_write_u16le_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_buffer_write_u16le_u32_offset", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_write_u16le_u32_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_read_u8_integer_id_opt = if has_buffer_numeric_read_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_buffer_read_u8_integer_offset", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_read_u8_integer_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_read_u16be_integer_id_opt = if has_buffer_numeric_read_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_buffer_read_u16be_integer_offset",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_buffer_read_u16be_integer_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_read_u16le_integer_id_opt = if has_buffer_numeric_read_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_buffer_read_u16le_integer_offset",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_buffer_read_u16le_integer_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_read_u32be_integer_id_opt = if has_buffer_numeric_read_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_buffer_read_u32be_integer_offset",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_buffer_read_u32be_integer_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_read_u32le_integer_id_opt = if has_buffer_numeric_read_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_buffer_read_u32le_integer_offset",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_buffer_read_u32le_integer_offset: {e}"))?,
        )
    } else {
        None
    };
    let buffer_read_i32be_integer_id_opt = if has_buffer_numeric_read_integer_bridge {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_buffer_read_i32be_integer_offset",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_buffer_read_i32be_integer_offset: {e}"))?,
        )
    } else {
        None
    };

    Ok(BufferIntegerBridgeHelperIds {
        buffer_write_u32be_leaf_id_opt,
        buffer_write_u32le_leaf_id_opt,
        buffer_write_u8_leaf_id_opt,
        buffer_write_u16be_leaf_id_opt,
        buffer_write_u16le_leaf_id_opt,
        buffer_read_u8_integer_id_opt,
        buffer_read_u16be_integer_id_opt,
        buffer_read_u16le_integer_id_opt,
        buffer_read_u32be_integer_id_opt,
        buffer_read_u32le_integer_id_opt,
        buffer_read_i32be_integer_id_opt,
    })
}

pub(super) fn declare_scalar_string_scanner_helpers(
    module: &mut JITModule,
    has_mod: bool,
    has_string_from_char_code: bool,
    has_scanner_charcode_isdigit_pair: bool,
    has_string_ctor: bool,
    has_primitive_number_to_radix_string: bool,
    has_string_literal: bool,
    has_string_local_const_strict_eq: bool,
    has_string_local_strict_eq: bool,
) -> Result<ScalarStringScannerHelperIds, String> {
    let number_mod_id_opt = if has_mod {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_number_mod", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_number_mod: {e}"))?,
        )
    } else {
        None
    };
    let string_from_char_code_id_opt = if has_string_from_char_code {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_from_char_code", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_from_char_code: {e}"))?,
        )
    } else {
        None
    };
    let string_from_code_point_id_opt = if has_string_from_char_code {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_from_code_point", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_from_code_point: {e}"))?,
        )
    } else {
        None
    };
    let scanner_charcode_isdigit_pair_id_opt = if has_scanner_charcode_isdigit_pair {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_scanner_charcode_isdigit_pair", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_scanner_charcode_isdigit_pair: {e}"))?,
        )
    } else {
        None
    };
    let string_ctor_id_opt = if has_string_ctor {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_ctor", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_ctor: {e}"))?,
        )
    } else {
        None
    };
    let primitive_number_to_radix_string_id_opt = if has_primitive_number_to_radix_string {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_primitive_number_to_radix_string",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_primitive_number_to_radix_string: {e}"))?,
        )
    } else {
        None
    };
    let string_literal_id_opt = if has_string_literal {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_literal", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_literal: {e}"))?,
        )
    } else {
        None
    };
    let string_local_const_strict_eq_id_opt = if has_string_local_const_strict_eq {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_local_const_strict_eq", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_local_const_strict_eq: {e}"))?,
        )
    } else {
        None
    };
    let string_local_strict_eq_id_opt = if has_string_local_strict_eq {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_local_strict_eq", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_local_strict_eq: {e}"))?,
        )
    } else {
        None
    };

    Ok(ScalarStringScannerHelperIds {
        number_mod_id_opt,
        string_from_char_code_id_opt,
        string_from_code_point_id_opt,
        scanner_charcode_isdigit_pair_id_opt,
        string_ctor_id_opt,
        primitive_number_to_radix_string_id_opt,
        string_literal_id_opt,
        string_local_const_strict_eq_id_opt,
        string_local_strict_eq_id_opt,
    })
}

pub(super) fn declare_owned_string_result_helpers(
    module: &mut JITModule,
    has_owned_string_result_length: bool,
    has_owned_string_result_charcode: bool,
    needs_owned_string_result_direct_metadata: bool,
    has_string_fnv1a_update_owned_value: bool,
) -> Result<OwnedStringResultHelperIds, String> {
    let owned_string_result_len_id_opt = if has_owned_string_result_length {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_owned_string_result_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_owned_string_result_len: {e}"))?,
        )
    } else {
        None
    };
    let owned_string_result_len_i64_id_opt = if has_owned_string_result_length {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_owned_string_result_len_i64", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_owned_string_result_len_i64: {e}"))?,
        )
    } else {
        None
    };
    let owned_string_result_charcode_id_opt = if has_owned_string_result_charcode {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_owned_string_result_char_code_at",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_owned_string_result_char_code_at: {e}"))?,
        )
    } else {
        None
    };
    let owned_string_result_direct_data_ptr_id_opt = if needs_owned_string_result_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_owned_string_result_direct_data_ptr",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_owned_string_result_direct_data_ptr: {e}"))?,
        )
    } else {
        None
    };
    let owned_string_result_direct_len_id_opt = if needs_owned_string_result_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_owned_string_result_direct_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_owned_string_result_direct_len: {e}"))?,
        )
    } else {
        None
    };
    let string_fnv1a_update_owned_value_id_opt = if has_string_fnv1a_update_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_fnv1a_update_owned_value", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_fnv1a_update_owned_value: {e}"))?,
        )
    } else {
        None
    };

    Ok(OwnedStringResultHelperIds {
        owned_string_result_len_id_opt,
        owned_string_result_len_i64_id_opt,
        owned_string_result_charcode_id_opt,
        owned_string_result_direct_data_ptr_id_opt,
        owned_string_result_direct_len_id_opt,
        string_fnv1a_update_owned_value_id_opt,
    })
}

pub(super) fn declare_string_concat_builder_helpers(
    module: &mut JITModule,
    has_string_concat_owned_result: bool,
    has_string_concat_owned_value: bool,
) -> Result<StringConcatBuilderHelperIds, String> {
    let string_concat_owned_result_id_opt = if has_string_concat_owned_result {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_concat_owned_result", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_concat_owned_result: {e}"))?,
        )
    } else {
        None
    };
    let string_concat_owned_result_writeback_id_opt = if has_string_concat_owned_result {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_string_concat_owned_result_writeback",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_string_concat_owned_result_writeback: {e}"))?,
        )
    } else {
        None
    };
    let string_concat_owned_value_id_opt = if has_string_concat_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_concat_owned_value", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_concat_owned_value: {e}"))?,
        )
    } else {
        None
    };
    let string_concat_owned_value_writeback_id_opt = if has_string_concat_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_string_concat_owned_value_writeback",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_string_concat_owned_value_writeback: {e}"))?,
        )
    } else {
        None
    };
    let string_concat_value_owned_id_opt = if has_string_concat_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_concat_value_owned", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_concat_value_owned: {e}"))?,
        )
    } else {
        None
    };
    let string_literal_concat_value_id_opt = if has_string_concat_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_literal_concat_value", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_literal_concat_value: {e}"))?,
        )
    } else {
        None
    };
    let string_builder_row_literal_local_mod_literal_local_id_opt = if has_string_concat_owned_value
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        for _ in 0..8 {
            sig.params.push(AbiParam::new(I64));
        }
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_string_builder_row_literal_local_mod_literal_local",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_string_builder_row_literal_local_mod_literal_local: {e}")
                })?,
        )
    } else {
        None
    };
    let string_concat_owned_value_preserve_right_id_opt = if has_string_concat_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_string_concat_owned_value_preserve_right",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_string_concat_owned_value_preserve_right: {e}")
                })?,
        )
    } else {
        None
    };

    Ok(StringConcatBuilderHelperIds {
        string_concat_owned_result_id_opt,
        string_concat_owned_result_writeback_id_opt,
        string_concat_owned_value_id_opt,
        string_concat_owned_value_writeback_id_opt,
        string_concat_value_owned_id_opt,
        string_literal_concat_value_id_opt,
        string_builder_row_literal_local_mod_literal_local_id_opt,
        string_concat_owned_value_preserve_right_id_opt,
    })
}

pub(super) fn declare_primitive_string_append_helpers(
    module: &mut JITModule,
    has_string_append_primitive_code_unit: bool,
    string_append_direct_ascii_code_unit: bool,
    has_string_append_primitive_ascii_ident_run: bool,
    has_string_append_primitive_ascii_non_ident_gt32_run: bool,
) -> Result<PrimitiveStringAppendHelperIds, String> {
    let string_append_primitive_code_unit_id_opt = if has_string_append_primitive_code_unit {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_string_append_primitive_code_unit",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_string_append_primitive_code_unit: {e}"))?,
        )
    } else {
        None
    };
    let string_append_primitive_direct_ascii_code_unit_id_opt =
        if string_append_direct_ascii_code_unit {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(F64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_string_append_primitive_direct_ascii_code_unit",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_string_append_primitive_direct_ascii_code_unit: {e}")
                    })?,
            )
        } else {
            None
        };
    let primitive_string_ascii_ident_run_len_id_opt = if has_string_append_primitive_ascii_ident_run
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_primitive_string_ascii_ident_run_len",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_primitive_string_ascii_ident_run_len: {e}"))?,
        )
    } else {
        None
    };
    let string_append_primitive_ascii_ident_run_id_opt =
        if has_string_append_primitive_ascii_ident_run {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(F64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_string_append_primitive_ascii_ident_run",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_string_append_primitive_ascii_ident_run: {e}")
                    })?,
            )
        } else {
            None
        };
    let primitive_string_ascii_non_ident_gt32_run_len_id_opt =
        if has_string_append_primitive_ascii_non_ident_gt32_run {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function(
                        "jit_primitive_string_ascii_non_ident_gt32_run_len",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_primitive_string_ascii_non_ident_gt32_run_len: {e}")
                    })?,
            )
        } else {
            None
        };
    let string_append_primitive_ascii_non_ident_gt32_run_id_opt =
        if has_string_append_primitive_ascii_non_ident_gt32_run {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(F64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_string_append_primitive_ascii_non_ident_gt32_run",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_string_append_primitive_ascii_non_ident_gt32_run: {e}")
                    })?,
            )
        } else {
            None
        };

    Ok(PrimitiveStringAppendHelperIds {
        string_append_primitive_code_unit_id_opt,
        string_append_primitive_direct_ascii_code_unit_id_opt,
        primitive_string_ascii_ident_run_len_id_opt,
        string_append_primitive_ascii_ident_run_id_opt,
        primitive_string_ascii_non_ident_gt32_run_len_id_opt,
        string_append_primitive_ascii_non_ident_gt32_run_id_opt,
    })
}

pub(super) fn declare_captured_string_index_helpers(
    module: &mut JITModule,
    has_string_concat_owned_value: bool,
    has_to_number_index: bool,
    has_getindex_string: bool,
    has_primitive_string_index_read: bool,
) -> Result<CapturedStringIndexHelperIds, String> {
    let captured_upvalue_string_add_id_opt = if has_string_concat_owned_value {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_captured_upvalue_string_add", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_captured_upvalue_string_add: {e}"))?,
        )
    } else {
        None
    };
    let to_number_index_id_opt = if has_to_number_index {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_to_number_index", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_to_number_index: {e}"))?,
        )
    } else {
        None
    };
    let getindex_string_id_opt = if has_getindex_string {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_getindex_string_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getindex_string_on_object: {e}"))?,
        )
    } else {
        None
    };
    let primitive_string_index_owned_id_opt = if has_primitive_string_index_read {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_primitive_string_index_owned", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_primitive_string_index_owned: {e}"))?,
        )
    } else {
        None
    };

    Ok(CapturedStringIndexHelperIds {
        captured_upvalue_string_add_id_opt,
        to_number_index_id_opt,
        getindex_string_id_opt,
        primitive_string_index_owned_id_opt,
    })
}

pub(super) fn declare_continuation_scanner_helpers(
    module: &mut JITModule,
    has_identifier_keyword_continuation_produce: bool,
    has_numeric_literal_continuation_produce: bool,
    has_whitespace_comment_scanner_body_produce: bool,
) -> Result<ContinuationScannerHelperIds, String> {
    let identifier_keyword_continuation_pack_id_opt = if has_identifier_keyword_continuation_produce
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_identifier_keyword_continuation_pack",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_identifier_keyword_continuation_pack: {e}"))?,
        )
    } else {
        None
    };
    let identifier_keyword_hash_continuation_id_opt = if has_identifier_keyword_continuation_produce
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_identifier_keyword_hash_continuation",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_identifier_keyword_hash_continuation: {e}"))?,
        )
    } else {
        None
    };
    let numeric_literal_continuation_pack_id_opt = if has_numeric_literal_continuation_produce {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_numeric_literal_continuation_pack",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_numeric_literal_continuation_pack: {e}"))?,
        )
    } else {
        None
    };
    let numeric_literal_total_continuation_id_opt = if has_numeric_literal_continuation_produce {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_numeric_literal_total_continuation",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_numeric_literal_total_continuation: {e}"))?,
        )
    } else {
        None
    };
    let whitespace_comment_scanner_counts_id_opt = if has_whitespace_comment_scanner_body_produce {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_whitespace_comment_scanner_counts",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_whitespace_comment_scanner_counts: {e}"))?,
        )
    } else {
        None
    };
    let whitespace_comment_scanner_hash_id_opt = if has_whitespace_comment_scanner_body_produce {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_whitespace_comment_scanner_hash", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_whitespace_comment_scanner_hash: {e}"))?,
        )
    } else {
        None
    };

    Ok(ContinuationScannerHelperIds {
        identifier_keyword_continuation_pack_id_opt,
        identifier_keyword_hash_continuation_id_opt,
        numeric_literal_continuation_pack_id_opt,
        numeric_literal_total_continuation_id_opt,
        whitespace_comment_scanner_counts_id_opt,
        whitespace_comment_scanner_hash_id_opt,
    })
}

pub(super) fn declare_regexp_string_comma_helpers(
    module: &mut JITModule,
    has_regexp_exec_global_object_or_null_ic: bool,
    has_regexp_match_length_add: bool,
    has_string_comma_if_truthy: bool,
) -> Result<RegexpStringCommaHelperIds, String> {
    let regexp_exec_global_object_or_null_id_opt = if has_regexp_exec_global_object_or_null_ic {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_regexp_exec_global_object_or_null_ic",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_regexp_exec_global_object_or_null_ic: {e}"))?,
        )
    } else {
        None
    };
    let regexp_match_length_count_id_opt = if has_regexp_match_length_add {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));

        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_regexp_match_length_count", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_regexp_match_length_count: {e}"))?,
        )
    } else {
        None
    };
    let string_comma_if_truthy_id_opt = if has_string_comma_if_truthy {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_comma_if_truthy", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_comma_if_truthy: {e}"))?,
        )
    } else {
        None
    };

    Ok(RegexpStringCommaHelperIds {
        regexp_exec_global_object_or_null_id_opt,
        regexp_match_length_count_id_opt,
        string_comma_if_truthy_id_opt,
    })
}

pub(super) fn declare_allocation_init_helpers(
    module: &mut JITModule,
    has_new_object: bool,
    has_new_array: bool,
    has_init_index: bool,
    has_initprop_object: bool,
) -> Result<AllocationInitHelperIds, String> {
    let new_object_id_opt = if has_new_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_new_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_new_object: {e}"))?,
        )
    } else {
        None
    };
    let new_array_id_opt = if has_new_array {
        let mut sig = module.make_signature();
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_new_array", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_new_array: {e}"))?,
        )
    } else {
        None
    };
    let initindex_id_opt = if has_init_index {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_initindex_on_array", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_initindex_on_array: {e}"))?,
        )
    } else {
        None
    };
    let initprop_object_id_opt = if has_initprop_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_initprop_object_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_initprop_object_on_object: {e}"))?,
        )
    } else {
        None
    };
    let initprop_value_id_opt = if has_initprop_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_initprop_value_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_initprop_value_on_object: {e}"))?,
        )
    } else {
        None
    };

    Ok(AllocationInitHelperIds {
        new_object_id_opt,
        new_array_id_opt,
        initindex_id_opt,
        initprop_object_id_opt,
        initprop_value_id_opt,
    })
}

pub(super) fn declare_ic_table_helpers(
    module: &mut JITModule,
    ic_entry_used: &[bool],
) -> Result<Vec<Option<FuncId>>, String> {
    let mut ic_entry_ids: Vec<Option<FuncId>> = vec![None; crate::ic_table::IC_TABLE.len()];
    for (i, entry) in crate::ic_table::IC_TABLE.iter().enumerate() {
        if ic_entry_used[i] {
            let mut sig = module.make_signature();
            (entry.extern_sig)(&mut sig);
            let id = module
                .declare_function(entry.extern_name, Linkage::Import, &sig)
                .map_err(|e| format!("declare {}: {e}", entry.extern_name))?;
            ic_entry_ids[i] = Some(id);
        }
    }

    Ok(ic_entry_ids)
}

pub(super) struct DeoptTripHelperIds {
    pub(super) trip_id_opt: Option<FuncId>,
    pub(super) trip_with_frame_base_id_opt: Option<FuncId>,
}

pub(super) fn declare_generated_value_fact_counter(
    module: &mut JITModule,
    enabled: bool,
) -> Result<Option<FuncId>, String> {
    if enabled {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Ok(Some(
            module
                .declare_function(
                    "jit_lejit_generated_value_fact_counter",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_lejit_generated_value_fact_counter: {e}"))?,
        ))
    } else {
        Ok(None)
    }
}

pub(super) fn declare_getprop_number_helpers(
    module: &mut JITModule,
    has_getprop: bool,
) -> Result<GetpropNumberHelperIds, String> {
    let getprop_number_f64_id_opt = if has_getprop {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_getprop_number_f64_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getprop_number_f64_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getprop_number_f64_sentinel_id_opt = if has_getprop {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_getprop_number_f64_on_object_sentinel",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getprop_number_f64_on_object_sentinel: {e}"))?,
        )
    } else {
        None
    };
    let getprop_number_f64_with_deopt_site_id_opt = if has_getprop {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_getprop_number_f64_on_object_with_deopt_site",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_getprop_number_f64_on_object_with_deopt_site: {e}")
                })?,
        )
    } else {
        None
    };

    Ok(GetpropNumberHelperIds {
        getprop_number_f64_id_opt,
        getprop_number_f64_sentinel_id_opt,
        getprop_number_f64_with_deopt_site_id_opt,
    })
}

pub(super) fn declare_getprop_base_helpers(
    module: &mut JITModule,
    has_getprop: bool,
    lejit_stub: bool,
    has_setprop: bool,
    has_mixed_local_domains: bool,
) -> Result<GetpropBaseHelperIds, String> {

    let getprop_id_opt = if has_getprop {
        let mut sig = module.make_signature();
        if lejit_stub {
            sig.params.push(AbiParam::new(I64));
        }
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        let name = if lejit_stub {
            "jit_getprop_with_ic"
        } else {
            "jit_getprop_on_object"
        };
        Some(
            module
                .declare_function(name, Linkage::Import, &sig)
                .map_err(|e| format!("declare {name}: {e}"))?,
        )
    } else {
        None
    };
    let getprop_value_tag_id_opt = if has_getprop && has_setprop && has_mixed_local_domains {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_getprop_value_tag_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getprop_value_tag_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getprop_value_lane_id_opt = if has_getprop && has_setprop && has_mixed_local_domains {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_getprop_value_lane_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getprop_value_lane_on_object: {e}"))?,
        )
    } else {
        None
    };

    Ok(GetpropBaseHelperIds {
        getprop_id_opt,
        getprop_value_tag_id_opt,
        getprop_value_lane_id_opt,
    })
}

pub(super) fn declare_getprop_object_helpers(
    module: &mut JITModule,
    has_getprop_object: bool,
    has_getprop_object_or_null: bool,
) -> Result<GetpropObjectHelperIds, String> {
    let getprop_object_id_opt = if has_getprop_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_getprop_object_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getprop_object_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getprop_object_with_deopt_site_id_opt = if has_getprop_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getprop_object_on_object_with_deopt_site",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_getprop_object_on_object_with_deopt_site: {e}")
                })?,
        )
    } else {
        None
    };
    let getprop_object_payload_cell_id_opt = if has_getprop_object
        && env_flag_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getprop_object_payload_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getprop_object_payload_cell_lookup: {e}"))?,
        )
    } else {
        None
    };
    let getprop_object_payload_cell_last_index_id_opt = if has_getprop_object
        && env_flag_truthy("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_CONSUMER")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getprop_object_payload_cell_last_index_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_getprop_object_payload_cell_last_index_lookup: {e}")
                })?,
        )
    } else {
        None
    };
    let getprop_object_or_null_id_opt = if has_getprop_object_or_null {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getprop_object_or_null_on_object",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getprop_object_or_null_on_object: {e}"))?,
        )
    } else {
        None
    };

    Ok(GetpropObjectHelperIds {
        getprop_object_id_opt,
        getprop_object_with_deopt_site_id_opt,
        getprop_object_payload_cell_id_opt,
        getprop_object_payload_cell_last_index_id_opt,
        getprop_object_or_null_id_opt,
    })
}

pub(super) fn declare_getprop_string_helpers(
    module: &mut JITModule,
    has_getprop_string: bool,
) -> Result<GetpropStringHelperIds, String> {
    let getprop_string_id_opt = if has_getprop_string {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_getprop_string_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getprop_string_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getprop_string_payload_cell_id_opt = if has_getprop_string
        && env_flag_truthy("CRUFT_LEJIT_GETPROP_STRING_PAYLOAD_CELL_CONSUMER")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getprop_string_payload_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getprop_string_payload_cell_lookup: {e}"))?,
        )
    } else {
        None
    };
    let getprop_string_boolean_cell_id_opt = if has_getprop_string
        && env_flag_truthy("CRUFT_LEJIT_GETPROP_STRING_BOOLEAN_CELL_CONSUMER")
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getprop_string_boolean_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getprop_string_boolean_cell_lookup: {e}"))?,
        )
    } else {
        None
    };

    Ok(GetpropStringHelperIds {
        getprop_string_id_opt,
        getprop_string_payload_cell_id_opt,
        getprop_string_boolean_cell_id_opt,
    })
}

pub(super) fn declare_getprop_truthy_helpers(
    module: &mut JITModule,
    has_getprop_truthy: bool,
) -> Result<GetpropTruthyHelperIds, String> {
    let getprop_truthy_id_opt = if has_getprop_truthy {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_getprop_truthy_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getprop_truthy_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getprop_truthy_boolean_cell_id_opt = if has_getprop_truthy
        && env_flag_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER",
            "CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER_DEFAULT_DISABLE",
        ) {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_getprop_truthy_boolean_cell_lookup",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getprop_truthy_boolean_cell_lookup: {e}"))?,
        )
    } else {
        None
    };

    Ok(GetpropTruthyHelperIds {
        getprop_truthy_id_opt,
        getprop_truthy_boolean_cell_id_opt,
    })
}

pub(super) fn declare_getprop_shaped_helpers(
    module: &mut JITModule,
    has_getprop_object: bool,
    has_getprop_object_or_null: bool,
    has_getprop_string: bool,
    has_getprop_truthy: bool,
) -> Result<GetpropShapedHelperIds, String> {
    let object =
        declare_getprop_object_helpers(module, has_getprop_object, has_getprop_object_or_null)?;
    let string = declare_getprop_string_helpers(module, has_getprop_string)?;
    let truthy = declare_getprop_truthy_helpers(module, has_getprop_truthy)?;

    Ok(GetpropShapedHelperIds {
        getprop_object_id_opt: object.getprop_object_id_opt,
        getprop_object_with_deopt_site_id_opt: object.getprop_object_with_deopt_site_id_opt,
        getprop_object_payload_cell_id_opt: object.getprop_object_payload_cell_id_opt,
        getprop_object_payload_cell_last_index_id_opt: object
            .getprop_object_payload_cell_last_index_id_opt,
        getprop_object_or_null_id_opt: object.getprop_object_or_null_id_opt,
        getprop_string_id_opt: string.getprop_string_id_opt,
        getprop_string_payload_cell_id_opt: string.getprop_string_payload_cell_id_opt,
        getprop_string_boolean_cell_id_opt: string.getprop_string_boolean_cell_id_opt,
        getprop_truthy_id_opt: truthy.getprop_truthy_id_opt,
        getprop_truthy_boolean_cell_id_opt: truthy.getprop_truthy_boolean_cell_id_opt,
    })
}

pub(super) fn declare_helper_coercion_helpers(
    module: &mut JITModule,
    has_helper_coercion_relational_lt: bool,
    has_helper_coercion_relational_op: bool,
) -> Result<HelperCoercionHelperIds, String> {
    let helper_coercion_relational_lt_id_opt = if has_helper_coercion_relational_lt {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(F64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_helper_coercion_relational_lt", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_helper_coercion_relational_lt: {e}"))?,
        )
    } else {
        None
    };
    let helper_coercion_relational_op_id_opt = if has_helper_coercion_relational_op {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(F64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_helper_coercion_relational_op", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_helper_coercion_relational_op: {e}"))?,
        )
    } else {
        None
    };

    Ok(HelperCoercionHelperIds {
        helper_coercion_relational_lt_id_opt,
        helper_coercion_relational_op_id_opt,
    })
}

pub(super) fn declare_cwc_string_prop_helpers(
    module: &mut JITModule,
    has_cwc_string_prop_length: bool,
    has_cwc_boolean_prop_as_number: bool,
    has_string_prop_strict_eq: bool,
    has_entry_this_string_prop_const_strict_eq: bool,
) -> Result<CwcStringPropHelperIds, String> {
    let cwc_string_prop_len_id_opt = if has_cwc_string_prop_length {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_cwc_string_prop_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_cwc_string_prop_len: {e}"))?,
        )
    } else {
        None
    };
    let cwc_boolean_prop_as_number_id_opt = if has_cwc_boolean_prop_as_number {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_cwc_boolean_prop_as_number", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_cwc_boolean_prop_as_number: {e}"))?,
        )
    } else {
        None
    };
    let string_prop_strict_eq_id_opt = if has_string_prop_strict_eq {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_string_prop_strict_eq", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_prop_strict_eq: {e}"))?,
        )
    } else {
        None
    };
    let entry_this_string_prop_const_strict_eq_id_opt =
        if has_entry_this_string_prop_const_strict_eq {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(F64));
            Some(
                module
                    .declare_function(
                        "jit_entry_this_string_prop_const_strict_eq",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!("declare jit_entry_this_string_prop_const_strict_eq: {e}")
                    })?,
            )
        } else {
            None
        };

    Ok(CwcStringPropHelperIds {
        cwc_string_prop_len_id_opt,
        cwc_boolean_prop_as_number_id_opt,
        string_prop_strict_eq_id_opt,
        entry_this_string_prop_const_strict_eq_id_opt,
    })
}

pub(super) fn declare_helper_coercion_cwc_helpers(
    module: &mut JITModule,
    has_helper_coercion_relational_lt: bool,
    has_helper_coercion_relational_op: bool,
    has_cwc_string_prop_length: bool,
    has_cwc_boolean_prop_as_number: bool,
    has_string_prop_strict_eq: bool,
    has_entry_this_string_prop_const_strict_eq: bool,
) -> Result<HelperCoercionCwcHelperIds, String> {
    let helper_coercion = declare_helper_coercion_helpers(
        module,
        has_helper_coercion_relational_lt,
        has_helper_coercion_relational_op,
    )?;
    let cwc = declare_cwc_string_prop_helpers(
        module,
        has_cwc_string_prop_length,
        has_cwc_boolean_prop_as_number,
        has_string_prop_strict_eq,
        has_entry_this_string_prop_const_strict_eq,
    )?;

    Ok(HelperCoercionCwcHelperIds {
        helper_coercion_relational_lt_id_opt: helper_coercion.helper_coercion_relational_lt_id_opt,
        helper_coercion_relational_op_id_opt: helper_coercion.helper_coercion_relational_op_id_opt,
        cwc_string_prop_len_id_opt: cwc.cwc_string_prop_len_id_opt,
        cwc_boolean_prop_as_number_id_opt: cwc.cwc_boolean_prop_as_number_id_opt,
        string_prop_strict_eq_id_opt: cwc.string_prop_strict_eq_id_opt,
        entry_this_string_prop_const_strict_eq_id_opt: cwc
            .entry_this_string_prop_const_strict_eq_id_opt,
    })
}

pub(super) fn declare_indexed_object_helpers(
    module: &mut JITModule,
    has_getprop: bool,
    mwor_guard_probe: bool,
    has_getindex: bool,
    has_for_in_keys_object: bool,
    has_getindex_stable_symbol_obj: bool,
    has_in_owned_string_key_on_object: bool,
) -> Result<IndexedObjectHelperIds, String> {
    let mwor_getprop_id_opt = if has_getprop && mwor_guard_probe {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_mwor_getprop_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_mwor_getprop_on_object: {e}"))?,
        )
    } else {
        None
    };

    let getindex_id_opt = if has_getindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function("jit_getindex_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getindex_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getindex_number_f64_with_deopt_site_id_opt = if has_getindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        Some(
            module
                .declare_function(
                    "jit_getindex_number_f64_on_object_with_deopt_site",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| {
                    format!("declare jit_getindex_number_f64_on_object_with_deopt_site: {e}")
                })?,
        )
    } else {
        None
    };
    let getindex_obj_id_opt = if has_getindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_getindex_obj_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getindex_obj_on_object: {e}"))?,
        )
    } else {
        None
    };
    let getindex_obj_with_deopt_site_id_opt = if has_getindex {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_getindex_obj_on_object_with_deopt_site",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_getindex_obj_on_object_with_deopt_site: {e}"))?,
        )
    } else {
        None
    };
    let for_in_keys_object_id_opt = if has_for_in_keys_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_for_in_keys_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_for_in_keys_object: {e}"))?,
        )
    } else {
        None
    };
    let getindex_symbol_obj_id_opt = if has_getindex_stable_symbol_obj {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_getindex_symbol_obj_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_getindex_symbol_obj_on_object: {e}"))?,
        )
    } else {
        None
    };
    let in_owned_string_key_on_object_id_opt = if has_in_owned_string_key_on_object {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_in_owned_string_key_on_object", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_in_owned_string_key_on_object: {e}"))?,
        )
    } else {
        None
    };
    let indexed_prototype_epoch_id_opt = if has_getindex {
        let mut sig = module.make_signature();
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_indexed_prototype_epoch", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_indexed_prototype_epoch: {e}"))?,
        )
    } else {
        None
    };

    Ok(IndexedObjectHelperIds {
        mwor_getprop_id_opt,
        getindex_id_opt,
        getindex_number_f64_with_deopt_site_id_opt,
        getindex_obj_id_opt,
        getindex_obj_with_deopt_site_id_opt,
        for_in_keys_object_id_opt,
        getindex_symbol_obj_id_opt,
        in_owned_string_key_on_object_id_opt,
        indexed_prototype_epoch_id_opt,
    })
}

pub(super) fn declare_typed_array_buffer_helpers(
    module: &mut JITModule,
    typed_array_direct_read: bool,
    has_getindex: bool,
    has_typed_array_length_ic: bool,
    buffer_write_u32be_const_direct: bool,
    has_captured_buffer_write_u32be_leaf: bool,
    has_byte_mask_expression_indexed_rmw_candidate: bool,
    has_byte_mask_source_output_candidate: bool,
    has_site320_full_continuation_kernel_abi: bool,
) -> Result<TypedArrayBufferHelperIds, String> {
    let has_typed_array_metadata = (typed_array_direct_read
        && (has_getindex || has_typed_array_length_ic))
        || buffer_write_u32be_const_direct
        || has_captured_buffer_write_u32be_leaf;
    let typed_array_data_ptr_id_opt = if has_typed_array_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_typed_array_data_ptr", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_typed_array_data_ptr: {e}"))?,
        )
    } else {
        None
    };
    let typed_array_len_id_opt = if has_typed_array_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_typed_array_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_typed_array_len: {e}"))?,
        )
    } else {
        None
    };
    let typed_array_kind_id_opt = if has_typed_array_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_typed_array_kind", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_typed_array_kind: {e}"))?,
        )
    } else {
        None
    };
    let typed_array_byte_mask_xor_inplace_id_opt =
        if typed_array_direct_read && has_byte_mask_expression_indexed_rmw_candidate {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function(
                        "jit_typed_array_byte_mask_xor_inplace",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| format!("declare jit_typed_array_byte_mask_xor_inplace: {e}"))?,
            )
        } else {
            None
        };
    let typed_array_byte_mask_xor_source_output_id_opt = if typed_array_direct_read
        && has_byte_mask_source_output_candidate
    {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_typed_array_byte_mask_xor_source_output",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_typed_array_byte_mask_xor_source_output: {e}"))?,
        )
    } else {
        None
    };
    let buffer_backing_epoch_id_opt = if has_captured_buffer_write_u32be_leaf {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_buffer_backing_epoch", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_buffer_backing_epoch: {e}"))?,
        )
    } else {
        None
    };
    let typed_array_site320_full_continuation_kernel_id_opt =
        if has_site320_full_continuation_kernel_abi {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(I64));
            sig.returns.push(AbiParam::new(I64));
            Some(
                module
                    .declare_function(
                        "cruft_lejit_site320_typed_array_full_continuation_kernel",
                        Linkage::Import,
                        &sig,
                    )
                    .map_err(|e| {
                        format!(
                            "declare cruft_lejit_site320_typed_array_full_continuation_kernel: {e}"
                        )
                    })?,
            )
        } else {
            None
        };
    let typed_array_site320_trip_point_trace_id_opt = if has_site320_full_continuation_kernel_abi {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "cruft_lejit_site320_trip_point_trace",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare cruft_lejit_site320_trip_point_trace: {e}"))?,
        )
    } else {
        None
    };

    Ok(TypedArrayBufferHelperIds {
        typed_array_data_ptr_id_opt,
        typed_array_len_id_opt,
        typed_array_kind_id_opt,
        typed_array_byte_mask_xor_inplace_id_opt,
        typed_array_byte_mask_xor_source_output_id_opt,
        typed_array_site320_full_continuation_kernel_id_opt,
        typed_array_site320_trip_point_trace_id_opt,
        buffer_backing_epoch_id_opt,
    })
}

pub(super) fn declare_string_direct_css_trace_helpers(
    module: &mut JITModule,
    has_string_direct_metadata: bool,
    css_site813_hash_unit_trace: bool,
    css_site813_hash_store_trace: bool,
    css_site813_charcode_gate_trace: bool,
) -> Result<StringDirectCssTraceHelperIds, String> {
    let string_direct_kind_id_opt = if has_string_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_string_direct_kind", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_direct_kind: {e}"))?,
        )
    } else {
        None
    };
    let string_direct_data_ptr_id_opt = if has_string_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_string_direct_data_ptr", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_direct_data_ptr: {e}"))?,
        )
    } else {
        None
    };
    let string_direct_len_id_opt = if has_string_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_string_direct_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_direct_len: {e}"))?,
        )
    } else {
        None
    };
    let string_direct_published_data_ptr_id_opt = if has_string_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function(
                    "jit_string_direct_published_data_ptr",
                    Linkage::Import,
                    &sig,
                )
                .map_err(|e| format!("declare jit_string_direct_published_data_ptr: {e}"))?,
        )
    } else {
        None
    };
    let string_direct_published_len_id_opt = if has_string_direct_metadata {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_string_direct_published_len", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_string_direct_published_len: {e}"))?,
        )
    } else {
        None
    };
    let css_site813_hash_unit_trace_id_opt = if css_site813_hash_unit_trace {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_css_site813_hash_unit_trace", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_css_site813_hash_unit_trace: {e}"))?,
        )
    } else {
        None
    };
    let css_site813_hash_store_trace_id_opt = if css_site813_hash_store_trace {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_css_site813_hash_store_trace", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_css_site813_hash_store_trace: {e}"))?,
        )
    } else {
        None
    };
    let css_site813_charcode_gate_trace_id_opt = if css_site813_charcode_gate_trace {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        sig.params.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("jit_css_site813_charcode_gate_trace", Linkage::Import, &sig)
                .map_err(|e| format!("declare jit_css_site813_charcode_gate_trace: {e}"))?,
        )
    } else {
        None
    };

    Ok(StringDirectCssTraceHelperIds {
        string_direct_kind_id_opt,
        string_direct_data_ptr_id_opt,
        string_direct_len_id_opt,
        string_direct_published_data_ptr_id_opt,
        string_direct_published_len_id_opt,
        css_site813_hash_unit_trace_id_opt,
        css_site813_hash_store_trace_id_opt,
        css_site813_charcode_gate_trace_id_opt,
    })
}

pub(super) fn declare_deopt_trip_helpers(
    module: &mut JITModule,
    has_trip: bool,
    has_frame_base_trip: bool,
) -> Result<DeoptTripHelperIds, String> {
    let trip_id_opt = if has_trip {
        let mut trip_sig = module.make_signature();
        for _ in 0..5 {
            trip_sig.params.push(AbiParam::new(I64));
        }
        trip_sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("deopt_trip", Linkage::Import, &trip_sig)
                .map_err(|e| format!("declare deopt_trip: {e}"))?,
        )
    } else {
        None
    };
    let trip_with_frame_base_id_opt = if has_frame_base_trip {
        let mut trip_sig = module.make_signature();
        for _ in 0..10 {
            trip_sig.params.push(AbiParam::new(I64));
        }
        trip_sig.returns.push(AbiParam::new(I64));
        Some(
            module
                .declare_function("deopt_trip_with_frame_base", Linkage::Import, &trip_sig)
                .map_err(|e| format!("declare deopt_trip_with_frame_base: {e}"))?,
        )
    } else {
        None
    };

    Ok(DeoptTripHelperIds {
        trip_id_opt,
        trip_with_frame_base_id_opt,
    })
}
