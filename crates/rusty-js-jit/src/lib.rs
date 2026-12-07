#![recursion_limit = "256"]

pub mod continuation_roles;
pub mod deopt;
pub mod ic_table;
pub mod promote;
pub mod stub;
pub mod stub_aarch64;
pub mod stub_cranelift;
pub mod stub_raw_aarch64;
pub mod tiny_baseline;
pub mod translator;
pub use deopt::{
    clear_active_getindex_fn, clear_active_getprop_fn, clear_active_getprop_number_f64_fn,
    clear_active_getprop_object_or_null_fn, clear_active_initprop_null_fn,
    clear_current_deopt_sites, clear_current_proto, clear_current_runtime,
    clear_entry_this_bool_slots, clear_forof_fastnext_pair_payload, clear_osr_deopt_flag,
    deopt_trip, deopt_trip_with_frame_base, entry_this_bool_slot_addr, entry_this_bool_slot_lane,
    forof_fastnext_map_storage_stable_producer_generated_handoff_witness_count_addr,
    get_current_deopt_sites_ptr, get_current_proto, get_current_runtime, get_force_shape_trip_addr,
    get_forof_fastnext_collection_index, get_forof_fastnext_collection_kind,
    get_forof_fastnext_collection_storage, get_forof_fastnext_collection_target,
    get_forof_fastnext_map_entry_parts_helper_call_count,
    get_forof_fastnext_map_storage_clean_row_direct_carrier_output_handoff_count,
    get_forof_fastnext_map_storage_clean_row_generated_producer_admission_count,
    get_forof_fastnext_map_storage_clean_row_generated_producer_body_carrier_count,
    get_forof_fastnext_map_storage_clean_row_indexmap_descriptor_producer_count,
    get_forof_fastnext_map_storage_clean_row_key_string_recovery_count,
    get_forof_fastnext_map_storage_clean_row_owned_key_handle_registration_count,
    get_forof_fastnext_map_storage_clean_row_publish_commit_return_handoff_count,
    get_forof_fastnext_map_storage_clean_row_runtime_producer_count,
    get_forof_fastnext_map_storage_clean_row_storage_entry_fact_carrier_count,
    get_forof_fastnext_map_storage_cursor_cell_creation_publish_count,
    get_forof_fastnext_map_storage_cursor_cell_reuse_count,
    get_forof_fastnext_map_storage_direct_borrowed_key_lookup_count,
    get_forof_fastnext_map_storage_direct_carrier_abi_count,
    get_forof_fastnext_map_storage_direct_carrier_consume_gate_count,
    get_forof_fastnext_map_storage_direct_carrier_cursor_ptr_store_count,
    get_forof_fastnext_map_storage_direct_carrier_generated_collection_snapshot,
    get_forof_fastnext_map_storage_direct_carrier_generated_status_value,
    get_forof_fastnext_map_storage_direct_carrier_writeback_not_ready_count,
    get_forof_fastnext_map_storage_direct_carrier_writeback_ready_count,
    get_forof_fastnext_map_storage_direct_cursor_store_count,
    get_forof_fastnext_map_storage_direct_owned_key_move_register_count,
    get_forof_fastnext_map_storage_direct_producer_lookup_count,
    get_forof_fastnext_map_storage_done_side_split_count,
    get_forof_fastnext_map_storage_entry_publish_helper_call_count,
    get_forof_fastnext_map_storage_entry_published_commit_helper_call_count,
    get_forof_fastnext_map_storage_generated_cursor_carrier_witness_count,
    get_forof_fastnext_map_storage_generated_cursor_commit_helper_call_count,
    get_forof_fastnext_map_storage_generated_keyed_source_global_cell_consumer_witness_count,
    get_forof_fastnext_map_storage_generated_pair_payload_handoff_witness_count,
    get_forof_fastnext_map_storage_generated_payload_source_carrier_witness_count,
    get_forof_fastnext_map_storage_generated_writeback_entry_witness_count,
    get_forof_fastnext_map_storage_inner_close_continuation_count,
    get_forof_fastnext_map_storage_inner_close_entry_count,
    get_forof_fastnext_map_storage_keyed_source_publication_boundary_witness_count,
    get_forof_fastnext_map_storage_pair_payload_publication_count,
    get_forof_fastnext_map_storage_payload_source_cell_replacement_count,
    get_forof_fastnext_map_storage_post_suffix_branch_handoff_count,
    get_forof_fastnext_map_storage_post_suffix_entry_count,
    get_forof_fastnext_map_storage_producer_sentinel_admission_clean_count,
    get_forof_fastnext_map_storage_producer_sentinel_admission_reject_count,
    get_forof_fastnext_map_storage_runtime_pair_payload_source_dependency_count,
    get_forof_fastnext_map_storage_site408_generated_output_handoff_count,
    get_forof_fastnext_map_storage_site408_semantic_branch_handoff_count,
    get_forof_fastnext_map_storage_site408_semantic_local_writeback_count,
    get_forof_fastnext_map_storage_stable_producer_carrier_witness_count,
    get_forof_fastnext_map_storage_stable_producer_generated_handoff_witness_count,
    get_forof_fastnext_map_storage_stable_producer_keyed_source_internalization_count,
    get_forof_fastnext_map_storage_storage_entry_direct_key_admission_clean_count,
    get_forof_fastnext_map_storage_storage_entry_direct_key_admission_done_reject_count,
    get_forof_fastnext_map_storage_storage_entry_direct_key_admission_other_reject_count,
    get_forof_fastnext_map_storage_storage_entry_direct_key_admission_reject_count,
    get_forof_fastnext_map_storage_storage_entry_direct_key_generated_consumer_count,
    get_forof_fastnext_pair_key_handle, get_forof_fastnext_pair_key_handle_helper_call_count,
    get_forof_fastnext_pair_payload_status,
    get_forof_fastnext_pair_payload_status_helper_call_count, get_forof_fastnext_pair_value,
    get_forof_fastnext_pair_value_helper_call_count, get_forof_fastnext_pc0_generated_entry_count,
    get_forof_fastnext_pc41_generated_entry_count,
    get_forof_fastnext_site380_generated_entry_count,
    get_forof_fastnext_site408_generated_entry_count, get_osr_deopt_flag_addr,
    jit_aria_parent_predicate_fusion, jit_aria_string_content_eq, jit_buffer_read_u32be,
    jit_buffer_write_u32be, jit_call_direct0, jit_call_direct0_objret, jit_call_direct1,
    jit_call_direct1_obj, jit_call_direct1_obj_objret, jit_call_direct1_void,
    jit_call_direct2_mixed_void, jit_call_direct2_num_num, jit_call_direct2_num_num_void,
    jit_call_direct2_num_obj, jit_call_direct2_num_obj_predicate, jit_call_direct2_obj_num,
    jit_call_direct2_obj_num_objret, jit_call_direct2_obj_num_void,
    jit_call_direct2_obj_obj_predicate, jit_call_direct2_obj_string_predicate,
    jit_call_direct2_prop_predicate, jit_call_direct3_diag_obj_num_mixed_void,
    jit_call_direct3_obj_obj_obj_void, jit_call_direct4_value_store_dead,
    jit_call_direct4_value_store_dead_lanes_upvalue, jit_call_direct4_value_store_dead_upvalue,
    jit_call_indexed_direct1, jit_call_object_method0_numret, jit_call_object_method1_mixed_numret,
    jit_call_object_method2_mixed_objret, jit_call_object_method3_mixed_bool,
    jit_call_object_method3_mixed_objret, jit_call_object_method4_mixed_objret,
    jit_call_object_method5_mixed_objret, jit_cwc_boolean_prop_as_number, jit_cwc_string_prop_len,
    jit_deopt_thunk, jit_entry_this_string_prop_const_strict_eq,
    jit_forof_fastnext_collection_commit,
    jit_forof_fastnext_collection_map_entry_parts_publish_commit,
    jit_forof_fastnext_collection_map_storage_entry_publish,
    jit_forof_fastnext_collection_map_storage_entry_publish_direct_carrier,
    jit_forof_fastnext_collection_map_storage_entry_published_commit,
    jit_forof_fastnext_collection_map_storage_generated_cursor_commit,
    jit_forof_fastnext_collection_map_storage_stable_producer_handoff_witness,
    jit_forof_fastnext_collection_pair_destructure,
    jit_forof_fastnext_collection_pair_publish_commit, jit_forof_fastnext_object,
    jit_forof_fastnext_object_status, jit_forof_fastnext_scalar, jit_forof_fastnext_scalar_status,
    jit_getindex_number_f64_on_object_with_deopt_site, jit_getindex_on_object,
    jit_getprop_number_f64_on_object, jit_getprop_number_f64_on_object_with_deopt_site,
    jit_getprop_object_on_object, jit_getprop_on_object, jit_getprop_string_on_object,
    jit_getprop_value_lane_on_object, jit_getprop_value_tag_on_object,
    jit_helper_coercion_relational_lt, jit_helper_coercion_relational_op,
    jit_host_construct1_objret, jit_host_construct3_obj_num_num_objret, jit_host_global_object,
    jit_host_method0_numret, jit_host_method1_numret, jit_host_method1_objret,
    jit_host_method1_string, jit_host_method2_objret, jit_host_method2_string,
    jit_host_method2_string_len, jit_host_method2_tagged_numret, jit_host_method3_tagged_numret,
    jit_host_method4_string, jit_host_object_method0_string, jit_host_object_method1_string,
    jit_host_object_prop_numret, jit_host_object_prop_string, jit_initindex_on_array,
    jit_initprop_null_on_object, jit_mwor_getprop_on_object, jit_mwor_setprop_on_object,
    jit_new_array, jit_new_object, jit_number_mod, jit_owned_string_result_char_code_at,
    jit_owned_string_result_direct_data_ptr, jit_owned_string_result_direct_len,
    jit_owned_string_result_len, jit_owned_string_result_len_i64,
    jit_packed_range_membership_dense_len, jit_packed_range_membership_dense_ptr,
    jit_set_this_prop_bool, jit_setglobal_var, jit_setindex_on_object,
    jit_setindex_value_on_object, jit_setprop_fresh_data_add_on_object,
    jit_setprop_fresh_data_add_on_object_status,
    jit_setprop_fresh_string_data_add_on_object_status, jit_setprop_on_object,
    jit_string_append_primitive_code_unit, jit_string_prop_strict_eq,
    object_bool_flag_expected_shape_bits_addr, osr_deopt_flag_set,
    publish_forof_fastnext_collection_cells,
    publish_forof_fastnext_map_storage_payload_source_cell, publish_forof_fastnext_pair_payload,
    reconstruct_state, record_forof_fastnext_map_storage_clean_row_direct_carrier_output_handoff,
    record_forof_fastnext_map_storage_clean_row_indexmap_descriptor_producer,
    record_forof_fastnext_map_storage_clean_row_key_string_recovery,
    record_forof_fastnext_map_storage_clean_row_owned_key_handle_registration,
    record_forof_fastnext_map_storage_clean_row_publish_commit_return_handoff,
    record_forof_fastnext_map_storage_clean_row_runtime_producer,
    record_forof_fastnext_map_storage_clean_row_storage_entry_fact_carrier,
    record_forof_fastnext_map_storage_cursor_cell_creation_publish,
    record_forof_fastnext_map_storage_cursor_cell_reuse,
    record_forof_fastnext_map_storage_direct_borrowed_key_lookup,
    record_forof_fastnext_map_storage_direct_carrier_abi,
    record_forof_fastnext_map_storage_direct_owned_key_move_register,
    record_forof_fastnext_map_storage_direct_producer_lookup,
    record_forof_fastnext_map_storage_done_side_split,
    record_forof_fastnext_map_storage_generated_pair_payload_handoff_witness,
    record_forof_fastnext_map_storage_generated_payload_source_carrier_witness,
    record_forof_fastnext_map_storage_generated_writeback_entry_witness,
    record_forof_fastnext_map_storage_keyed_source_publication_boundary_witness,
    record_forof_fastnext_map_storage_pair_payload_publication,
    record_forof_fastnext_map_storage_payload_source_cell_replacement,
    record_forof_fastnext_map_storage_producer_sentinel_admission_clean,
    record_forof_fastnext_map_storage_producer_sentinel_admission_reject,
    record_forof_fastnext_map_storage_runtime_pair_payload_source_dependency,
    record_forof_fastnext_map_storage_stable_producer_carrier_witness,
    record_forof_fastnext_map_storage_stable_producer_generated_handoff_witness,
    record_forof_fastnext_map_storage_stable_producer_keyed_source_internalization,
    record_forof_fastnext_map_storage_storage_entry_direct_key_admission_clean,
    record_forof_fastnext_map_storage_storage_entry_direct_key_admission_done_reject,
    record_forof_fastnext_map_storage_storage_entry_direct_key_admission_other_reject,
    record_forof_fastnext_map_storage_storage_entry_direct_key_admission_reject,
    restore_current_deopt_sites_ptr, set_active_aria_parent_predicate_fusion_fn,
    set_active_aria_string_content_eq_fn, set_active_array_pop_fn, set_active_array_push1_fn,
    set_active_array_push1_obj_fn, set_active_buffer_read_u32be_fn,
    set_active_buffer_write_u32be_fn, set_active_call_direct0_fn,
    set_active_call_direct0_objret_fn, set_active_call_direct1_fn, set_active_call_direct1_obj_fn,
    set_active_call_direct1_obj_objret_fn, set_active_call_direct1_void_fn,
    set_active_call_direct2_mixed_void_fn, set_active_call_direct2_num_num_fn,
    set_active_call_direct2_num_num_objret_fn, set_active_call_direct2_num_num_void_fn,
    set_active_call_direct2_num_obj_fn, set_active_call_direct2_num_obj_predicate_fn,
    set_active_call_direct2_obj_num_fn, set_active_call_direct2_obj_num_objret_fn,
    set_active_call_direct2_obj_num_predicate_fn, set_active_call_direct2_obj_num_void_fn,
    set_active_call_direct2_obj_obj_predicate_fn, set_active_call_direct2_obj_string_predicate_fn,
    set_active_call_direct2_prop_predicate_fn, set_active_call_direct3_diag_obj_num_mixed_void_fn,
    set_active_call_direct3_obj_obj_obj_objret_fn, set_active_call_direct3_obj_obj_obj_void_fn,
    set_active_call_direct4_value_store_dead_fn, set_active_call_direct4_value_store_dead_lanes_fn,
    set_active_call_indexed_direct1_fn, set_active_call_object_method0_numret_fn,
    set_active_call_object_method0_objret_fn, set_active_call_object_method0_void_fn,
    set_active_call_object_method1_mixed_bool_fn, set_active_call_object_method1_mixed_numret_fn,
    set_active_call_object_method1_mixed_objret_fn, set_active_call_object_method1_mixed_void_fn,
    set_active_call_object_method1_obj_bool_fn, set_active_call_object_method1_obj_void_fn,
    set_active_call_object_method2_mixed_bool_fn, set_active_call_object_method2_mixed_objret_fn,
    set_active_call_object_method2_mixed_void_fn, set_active_call_object_method3_mixed_bool_fn,
    set_active_call_object_method3_mixed_objret_fn, set_active_call_object_method4_mixed_bool_fn,
    set_active_call_object_method4_mixed_objret_fn, set_active_call_object_method4_mixed_void_fn,
    set_active_call_object_method5_mixed_objret_fn, set_active_call_object_method6_mixed_void_fn,
    set_active_cwc_boolean_prop_as_number_fn, set_active_cwc_string_prop_len_fn,
    set_active_destructuring_iter_close_fn, set_active_destructuring_iter_open_obj_fn,
    set_active_entry_this_string_prop_const_strict_eq_fn,
    set_active_forof_fastnext_collection_commit_fn,
    set_active_forof_fastnext_collection_map_entry_parts_publish_commit_fn,
    set_active_forof_fastnext_collection_map_storage_entry_publish_direct_carrier_fn,
    set_active_forof_fastnext_collection_map_storage_entry_publish_fn,
    set_active_forof_fastnext_collection_map_storage_entry_published_commit_fn,
    set_active_forof_fastnext_collection_map_storage_generated_cursor_commit_fn,
    set_active_forof_fastnext_collection_pair_destructure_fn,
    set_active_forof_fastnext_collection_pair_publish_commit_fn,
    set_active_forof_fastnext_object_fn, set_active_forof_fastnext_scalar_fn,
    set_active_getindex_fn, set_active_getprop_fn, set_active_getprop_object_fn,
    set_active_getprop_object_or_null_fn, set_active_getprop_string_fn,
    set_active_getprop_truthy_fn, set_active_getprop_value_lane_fn,
    set_active_getprop_value_tag_fn, set_active_host_construct0_objret_fn,
    set_active_host_construct1_objret_fn, set_active_host_construct3_obj_num_num_objret_fn,
    set_active_host_global_object_fn, set_active_host_map_storage_identity_fn,
    set_active_host_map_storage_slice_key_increment_fn,
    set_active_host_map_string_key_increment_fn, set_active_host_map_substr_key_increment_batch_fn,
    set_active_host_map_substr_key_increment_fn, set_active_host_map_substr_key_increment_num_fn,
    set_active_host_method0_numret_fn, set_active_host_method1_numret_fn,
    set_active_host_method1_objret_fn, set_active_host_method1_string_fn,
    set_active_host_method2_objret_fn, set_active_host_method2_string_fn,
    set_active_host_method2_string_len_fn, set_active_host_method2_tagged_numret_fn,
    set_active_host_method2_void_fn, set_active_host_method3_tagged_numret_fn,
    set_active_host_method4_string_fn, set_active_host_object_method0_string_fn,
    set_active_host_object_method1_string_fn, set_active_host_object_prop_numret_fn,
    set_active_host_object_prop_string_fn, set_active_initindex_fn, set_active_initprop_null_fn,
    set_active_initprop_object_fn, set_active_initprop_value_fn,
    set_active_lejit_generated_value_fact_counter_fn, set_active_mwor_getprop_fn,
    set_active_mwor_setprop_fn, set_active_newarray_fn, set_active_newobject_fn,
    set_active_owned_string_result_char_code_at_fn,
    set_active_owned_string_result_direct_data_ptr_fn,
    set_active_owned_string_result_direct_len_fn, set_active_owned_string_result_len_fn,
    set_active_owned_string_result_len_i64_fn, set_active_packed_range_membership_dense_len_fn,
    set_active_packed_range_membership_dense_ptr_fn, set_active_set_this_prop_bool_fn,
    set_active_setglobal_var_fn, set_active_setindex_fn, set_active_setprop_fn,
    set_active_setprop_fresh_data_add_fn, set_active_setprop_fresh_data_add_status_fn,
    set_active_setprop_fresh_string_data_add_status_fn, set_active_setprop_value_status_fn,
    set_active_stable_function_call2_mixed_fn, set_active_stable_function_call3_mixed_fn,
    set_active_string_prop_strict_eq_fn, set_current_deopt_sites, set_current_proto,
    set_current_runtime, set_entry_this_bool_slot, set_force_shape_trip,
    set_forof_fastnext_object_status, set_forof_fastnext_scalar_status,
    set_object_bool_flag_expected_shape_bits, set_osr_deopt_flag, take_last_deopt,
    AriaParentPredicateFusionFn, AriaStringContentEqFn, ArrayPopFn, ArrayPush1Fn, ArrayPush1ObjFn,
    BufferReadU32BeFn, BufferWriteU32BeFn, CallCapturedLcgRatioFn, CallDirect0Fn,
    CallDirect0ObjRetFn, CallDirect1Fn, CallDirect1ObjFn, CallDirect2MixedVoidFn,
    CallDirect2NumNumFn, CallDirect2NumObjFn, CallDirect2ObjNumFn, CallDirect2ObjObjPredicateFn,
    CallDirect2ObjStringPredicateFn, CallDirect2PropPredicateFn, CallDirect4ValueStoreDeadFn,
    CallDirect4ValueStoreDeadLanesFn, CallIndexedDirect1Fn, CallObjectMethod1MixedBoolFn,
    CallObjectMethod1MixedObjRetFn, CallObjectMethod2MixedBoolFn, CallObjectMethod3MixedBoolFn,
    CallObjectMethod4MixedBoolFn, DeoptCallFrame, DeoptLiveLocal, DeoptReason, DeoptRecoveredState,
    DeoptSite, DeoptSiteTable, EntryThisStringPropConstStrictEqFn, ForOfFastNextCollectionCommitFn,
    ForOfFastNextCollectionMapStorageEntryPublishDirectCarrierFn,
    ForOfFastNextCollectionMapStorageEntryPublishedCommitFn,
    ForOfFastNextCollectionMapStorageGeneratedCursorCommitFn, ForOfFastNextObjectFn,
    ForOfFastNextScalarFn, GetIndexFn, GetPropFn, GetPropObjectFn, GetPropObjectOrNullFn,
    HostConstruct0ObjRetFn, HostConstruct1ObjRetFn, HostConstruct3ObjNumNumObjRetFn,
    HostGlobalObjectFn, HostMethod0NumRetFn, HostMethod1NumRetFn, HostMethod1ObjRetFn,
    HostMethod1StringFn, HostMethod2ObjRetFn, HostMethod2StringFn, HostMethod2TaggedNumRetFn,
    HostMethod2VoidFn, HostMethod3TaggedNumRetFn, HostMethod4StringFn, HostObjectMethod1StringFn,
    HostObjectPropNumRetFn, InitIndexFn, InitPropNullFn, InitPropObjectFn, JitCallOutcome,
    JitLocation, MworGetPropFn, MworSetPropFn, NewArrayFn, NewObjectFn,
    OwnedStringResultCharCodeAtFn, OwnedStringResultDirectDataPtrFn, OwnedStringResultDirectLenFn,
    OwnedStringResultLenFn, SetGlobalVarFn, SetIndexFn, SetPropFn, SetPropFreshDataAddFn,
    StableFunctionCall2MixedFn, StableFunctionCall3MixedFn, StringPropStrictEqFn,
    DEOPT_CALL_FRAME_REGISTER_CAPACITY,
};
pub use promote::promote_to_typed_i64;
pub use tiny_baseline::{lejit_tb_enabled, TinyBaselineMetadata, TB_BYTECODE_LEN_THRESHOLD};
pub use translator::{
    assertion_leaf_undefined_or_throw_candidate, clear_string_slot_hint, compile_function,
    compile_function_entry_this_object_payload_policy,
    compile_function_entry_this_payload_predicate_call_bearing_result_abi_with_stable_preloads,
    compile_function_entry_this_payload_predicate_leaf_result_abi_with_stable_preloads,
    compile_function_entry_this_payload_with_direct_call_leafs_and_stable_preloads,
    compile_function_entry_this_payload_with_stable_preloads_object_and_string,
    compile_function_entry_typed_array_byte_mask_policy,
    compile_function_entry_typed_array_byte_mask_this_payload_numeric_upvalue_policy,
    compile_function_entry_typed_array_byte_mask_this_payload_policy,
    compile_function_entry_typed_array_byte_mask_this_payload_symbol_index_policy,
    compile_function_osr, compile_function_osr_direct_leaf_scalar_return,
    compile_function_osr_direct_leaf_scalar_return_with_stable_preloads,
    compile_function_osr_entry_this_payload_probe_with_facts_and_stable_preloads_and_string,
    compile_function_osr_f64, compile_function_osr_mdoa_f64,
    compile_function_osr_mdoa_f64_mixed_scalar_storeback,
    compile_function_osr_mdoa_f64_with_direct_call_leafs_and_stable_preloads,
    compile_function_osr_mdoa_f64_with_stable_preloads,
    compile_function_osr_mixed_scalar_storeback,
    compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_policy,
    compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_with_runtime_payload_contract,
    compile_function_osr_mixed_scalar_storeback_runtime_payload_shape_trip_frame_base_carrier,
    compile_function_osr_mixed_scalar_storeback_shape_trip_frame_base_carrier,
    compile_function_osr_mixed_scalar_storeback_with_runtime_payload_contract,
    compile_function_osr_packed_array_scalar_return,
    compile_function_osr_typed_array_scalar_return,
    compile_function_osr_typed_array_scalar_storeback, compile_function_osr_with_continuation,
    compile_function_osr_with_direct_call_leafs, compile_function_osr_with_facts,
    compile_function_osr_with_facts_and_stable_preloads,
    compile_function_osr_with_facts_and_stable_preloads_and_string,
    compile_function_predicate_call_bearing_result_abi,
    compile_function_predicate_call_bearing_result_abi_with_direct_call_leafs_and_stable_preloads,
    compile_function_predicate_leaf_result_abi,
    compile_function_predicate_leaf_result_abi_with_direct_call_leafs_and_stable_preloads,
    compile_function_predicate_result_abi_with_entry_object_params,
    compile_function_predicate_result_abi_with_stable_preloads_object_and_string,
    compile_function_with_direct_call_leafs,
    compile_function_with_direct_call_leafs_and_stable_preloads,
    compile_function_with_entry_object_params_and_direct_call_leafs_and_stable_preloads,
    compile_function_with_entry_object_params_direct_call_leafs_stable_preloads_and_string,
    compile_function_with_stable_host_global_preloads,
    compile_function_with_stable_object_upvalue_preloads, compile_function_with_stable_preloads,
    compile_function_with_stable_preloads_and_string,
    compile_function_with_stable_preloads_object_and_string,
    compile_generated_numeric_loop_bitpack_full_tail_consumer_for_slots,
    compile_mandelbrot_generated_full_tail_consumer_for_slots,
    compile_mandelbrot_scale10_generated_full_tail_consumer, compile_spectral_row_store_pair_entry,
    compile_tagged_callable_call1_entry_for_proto, compile_tagged_callable_call1_entry_witness,
    compile_tagged_callable_identity_entry_for_proto,
    compile_tagged_callable_identity_entry_witness,
    compile_tagged_callable_percent_hex_string_entry_for_proto,
    compile_tagged_callable_percent_hex_string_entry_witness, entry_return_projection_kind,
    function_proto_return_domains, function_proto_returns_numeric_like,
    function_proto_returns_string_like, function_proto_returns_string_like_with_string_upvalues,
    host_native_method2_void_receiver_payload_slots, mandelbrot_generated_full_tail_body_spec,
    predicate_call_bearing_result_abi_candidate,
    predicate_call_bearing_result_abi_has_unproven_method_result,
    predicate_leaf_result_abi_candidate, predicate_leaf_result_abi_has_runtime_call,
    predicate_result_abi_candidate, pure_primitive_boolean_predicate_effect_candidate,
    set_string_slot_hint, tagged_callable_boxed_instanceof_body_plan,
    tagged_callable_call1_bytecode_candidate, tagged_callable_equality_body_plan,
    tagged_callable_identity_bytecode_candidate, tagged_callable_multicall_branch_body_candidate,
    tagged_callable_multicall_branch_body_plan, tagged_callable_multicall_branch_sequence_outcome,
    tagged_callable_nullish_predicate_body_plan, tagged_callable_object_like_predicate_body_plan,
    tagged_callable_primitive_prefix_call_body_plan,
    tagged_callable_strict_equality_undef_return_plan,
    tagged_callable_unary_percent_hex_string_body_plan, tagged_callable_upvalue_branch_return_plan,
    AriaCallsiteDirectEntryContract, ArrayPushIcLoopCompositionRequest,
    CalleeBytecodeEffectDescriptor, CalleeBytecodeEffectKind, CompiledFn, DirectCallLeaf,
    DirectCallLeafSpec, EntryReturnProjectionKind, GeneratedBitPackReductionSpec,
    GeneratedBoundedPredicateSpec, GeneratedFullTailInductionSpec, GeneratedNumericRecurrenceKind,
    GeneratedNumericRecurrenceSpec, GuardedCapturedCellFact, GuardedCapturedDenseReadDescriptor,
    GuardedCapturedDenseReadIndex, GuardedCapturedIndexedLeafFact, IcSiteDescriptor, IcSiteKind,
    IndexedDirectCallLeafArraySpec, JitFn, JitFnTaggedCallableEntry,
    MandelbrotGeneratedFullTailAbiSlots, MandelbrotGeneratedFullTailBodySpec,
    NormalizedOsrLiveSlotDomain, NormalizedOsrLoopContinuationDomainShape, OsrLiveInNumericConst,
    OsrLiveSlotDomain, OsrNormalReturnEffect, OsrRuntimePayloadContinuationContract,
    OsrRuntimePayloadKind, OsrRuntimePayloadSlot, OsrScalarReturnContract,
    OsrScalarStorebackContract, OsrStorebackSuffixLiteral, OsrTaggedRuntimePayloadDeoptContract,
    OsrTaggedRuntimePayloadDeoptSlot, OsrTaggedRuntimePayloadEntryAbi,
    OsrTaggedRuntimePayloadVectorAbi, PackedReadAffineIndex, PackedReadAffineIndexGroup,
    PackedReadAffineIndexSite, PackedReadAffineLoopBoundProof, PackedReadAffineUpperBound,
    PackedReadBoundedIndexSite, PackedReadIndexMask, PairedIndexedWriteResumeContract,
    PairedIndexedWriteStructuralSelector, StableCalleePreloadSpec,
    StableHostGlobalObjectPreloadSpec, StableHostObjectPreloadSpec,
    StableNumericUpvaluePreloadSpec, StableObjectUpvaluePreloadSpec,
    StableStringUpvaluePreloadSpec, StableSymbolUpvalueIndexSpec,
    TaggedCallableBoxedInstanceofBodyPlan, TaggedCallableEntryStatus, TaggedCallableEntryWitness,
    TaggedCallableEqualityBodyPlan, TaggedCallableEqualityCallPlan,
    TaggedCallableMulticallBranchBodyPlan, TaggedCallableMulticallBranchSequenceOutcome,
    TaggedCallableNullishPredicateBodyPlan, TaggedCallableObjectLikePredicateBodyPlan,
    TaggedCallablePrimitivePrefixCallBodyPlan, TaggedCallableUnaryCallPlan,
    TaggedCallableUnaryPercentHexStringBodyPlan, TaggedCallableUpvalueBranchReturnPlan,
    TaggedCallableValueLocation, TypedArrayKindSpec, JIT_OBJECT_OR_UNDEFINED_RETURN_UNDEFINED_BITS,
};

#[cfg(test)]
pub fn synthetic_trip_smoke() -> Result<extern "C" fn() -> i64, String> {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag use_colocated_libcalls: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag is_pic: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa builder: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa finish: {e:?}"))?;

    let mut jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());

    jit_builder.symbol("deopt_trip", deopt::deopt_trip as *const u8);
    let mut module = JITModule::new(jit_builder);

    let mut trip_sig = module.make_signature();
    for _ in 0..5 {
        trip_sig.params.push(AbiParam::new(I64));
    }
    trip_sig.returns.push(AbiParam::new(I64));
    let trip_id = module
        .declare_function("deopt_trip", Linkage::Import, &trip_sig)
        .map_err(|e| format!("declare trip: {e}"))?;

    let mut ctx = module.make_context();
    let mut fb_ctx = FunctionBuilderContext::new();

    ctx.func.signature.returns.push(AbiParam::new(I64));

    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.switch_to_block(entry);
        builder.seal_block(entry);

        let trip_ref = module.declare_func_in_func(trip_id, &mut builder.func);

        let site_id = builder.ins().iconst(I64, 0);
        let r0 = builder.ins().iconst(I64, 42);
        let r1 = builder.ins().iconst(I64, 0);
        let r2 = builder.ins().iconst(I64, 0);
        let r3 = builder.ins().iconst(I64, 0);
        let call_inst = builder.ins().call(trip_ref, &[site_id, r0, r1, r2, r3]);
        let ret = builder.inst_results(call_inst)[0];
        builder.ins().return_(&[ret]);
        builder.finalize();
    }

    let id = module
        .declare_function("synthetic_trip", Linkage::Export, &ctx.func.signature)
        .map_err(|e| format!("declare synthetic: {e}"))?;
    module
        .define_function(id, &mut ctx)
        .map_err(|e| format!("define synthetic: {e}"))?;
    module.clear_context(&mut ctx);
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize: {e:?}"))?;

    let code_ptr = module.get_finalized_function(id);
    let f: extern "C" fn() -> i64 = unsafe { std::mem::transmute(code_ptr) };
    Box::leak(Box::new(module));
    Ok(f)
}

use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{AbiParam, InstBuilder};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module};

pub fn smoke_test_add() -> Result<extern "C" fn(i64, i64) -> i64, String> {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag use_colocated_libcalls: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag is_pic: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa builder: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa finish: {e:?}"))?;
    let builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(builder);

    let mut ctx = module.make_context();
    let mut fb_ctx = FunctionBuilderContext::new();

    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(I64));

    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let a = builder.block_params(entry)[0];
        let b = builder.block_params(entry)[1];
        let sum = builder.ins().iadd(a, b);
        builder.ins().return_(&[sum]);
        builder.finalize();
    }

    let id = module
        .declare_function("smoke_add", Linkage::Export, &ctx.func.signature)
        .map_err(|e| format!("declare_function: {e}"))?;
    module
        .define_function(id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module.clear_context(&mut ctx);
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;

    let code_ptr = module.get_finalized_function(id);

    let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(code_ptr) };
    Box::leak(Box::new(module));
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_add_works() {
        let add = smoke_test_add().expect("Cranelift smoke test failed");
        assert_eq!(add(2, 3), 5);
        assert_eq!(add(-10, 100), 90);
        assert_eq!(add(i64::MAX - 1, 1), i64::MAX);
    }

    #[test]
    fn synthetic_trip_calls_thunk_end_to_end() {

        let sites = vec![DeoptSite {
            reason: DeoptReason::IntegerOverflow { op_pc: 100 },
            resume_pc: 200,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);

        let trip_fn = synthetic_trip_smoke().expect("Cranelift extern wiring failed");
        let ret = trip_fn();
        assert_eq!(
            ret, 0,
            "thunk's sentinel propagates through Cranelift return"
        );

        let recovered = take_last_deopt().expect("trip should have recorded state");
        assert_eq!(
            recovered.reason,
            DeoptReason::IntegerOverflow { op_pc: 100 }
        );
        assert_eq!(recovered.resume_pc, 200);

        assert_eq!(recovered.local_values, vec![(0, 42)]);

        clear_current_deopt_sites();
    }
}
