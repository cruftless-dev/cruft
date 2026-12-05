use cranelift_module::Module;
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::compiler::LocalDescriptor;
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use rusty_js_bytecode::op::op_from_byte;
use std::collections::HashMap;

use super::admission_rewrite::{
    assigned_local_string_charcode_receiver_site,
    borrowed_string_direct_charcode_receiver_probe_site,
    pc0_runtime_helper_direct_continuation_result_local_publication_contract_summary,
    primitive_string_index_admission_gap, primitive_string_index_cross_block_candidate,
    spectral_call_read_mul_fusion_sites, string_charcode_receiver_is_owned_string_result,
    string_charcode_receiver_slot,
};
use super::admission_sim::{simulate_block_stack, simulate_expr_stack};
use super::direct_call_facts::DirectCallLeafSpec;
use super::helper_scanner_classifiers::scanner_codeunit_pair_probe_op_label;
use super::object_rmw_contracts::{
    direct_object_field_rmw_dual_status_branch_emission_gate_summary,
    direct_object_field_rmw_entry_descriptor_fact_source_contract_summary,
    direct_object_field_rmw_expression_iterator_final_suffix_state_materialization,
    direct_object_field_rmw_expression_iterator_final_suffix_state_materialization_summary,
    direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_summary,
    direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_summary,
    direct_object_field_rmw_expression_value_executable_deopt_table_reentry_summary,
    direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_summary,
    direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_summary,
    direct_object_field_rmw_expression_value_generated_branch_consumption_reentry_summary,
    direct_object_field_rmw_expression_value_lowering_consumer_contract_summary,
    direct_object_field_rmw_expression_value_materialization_plan_summary,
    direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry_summary,
    direct_object_field_rmw_expression_value_postwrite_local_bridge_contract_summary,
    direct_object_field_rmw_expression_value_status_branch_consumption_reentry_summary,
    direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_summary,
    direct_object_field_rmw_expression_value_status_lattice_reentry_summary,
    direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry_summary,
    direct_object_field_rmw_generated_consumer_route_summary,
    direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract_summary,
    direct_object_field_rmw_generated_setprop_status_branch_consumption_summary,
    direct_object_field_rmw_getprop_local_update_continuation_contract_summary,
    direct_object_field_rmw_getprop_local_update_site_payload_contract_summary,
    direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract_summary,
    direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract_summary,
    direct_object_field_rmw_iterator_prewrite_admission_falsifier_summary,
    direct_object_field_rmw_iterator_suffix_writeback_control_contract_summary,
    direct_object_field_rmw_multiwrite_post_write_resume_contract_summary,
    direct_object_field_rmw_post_write_deopt_site_publication_summary,
    direct_object_field_rmw_post_write_executable_branch_emission_blocker_summary,
    direct_object_field_rmw_post_write_executable_deopt_table_summary,
    direct_object_field_rmw_post_write_full_resume_state_contract_summary,
    direct_object_field_rmw_post_write_generated_branch_consumption_summary,
    direct_object_field_rmw_post_write_status_branch_consumption_summary,
    direct_object_field_rmw_post_write_status_helper_commit_order_summary,
    direct_object_field_rmw_post_write_status_lattice_requirement_summary,
    direct_object_field_rmw_post_write_synthetic_helper_resume_blocker_summary,
    direct_object_field_rmw_post_write_trip_helper_lane_consumption_summary,
    direct_object_field_rmw_pre_write_live_local_frame_base_contract_summary,
    direct_object_field_rmw_pre_write_runtime_resume_consumer_contract_summary,
    direct_object_field_rmw_pre_write_stack_resume_contract_summary,
    direct_object_field_rmw_segment_deopt_site_publication_route_summary,
    direct_object_field_rmw_segment_deopt_trip_call_emission_route_summary,
    direct_object_field_rmw_segment_resume_contract_summary,
    direct_object_field_rmw_segment_value_replay_contract_summary,
    direct_object_field_rmw_suffix_forof_continuation_placement_contract_summary,
    direct_setprop_status_generated_lowering_contract_summary,
    helper67_truthy_chain_generated_consumer_coverage_summary,
    helper67_truthy_chain_payload_contract_summary, DirectObjectFieldRmwSegment,
    MonomorphicPropertyReadCandidate, ObjectGetpropDeoptSiteContract, PackedReadAffineIndexGroup,
    PackedReadAffineIndexSite, PackedReadAffineLoopBoundProof, PackedReadBoundedIndexSite,
    SpectralPairLengthFactRequirement, TypedArrayReductionSite,
};
use super::osr_metadata::OsrPackedReadPublicationFacts;
use super::packed_read::{
    packed_read_elision_exclusion_reason, typed_array_direct_entry_candidates,
};
use super::policy::{
    counters_enabled, cruft_env_var, dump_filter_matches, env_flag_enabled_by_default,
    env_flag_truthy, spectral_call_read_mul_fused_lowering_enabled,
};
use super::publication_classifiers::{
    sideeffect_call_direct_loop_storeback_gap_summary,
    sideeffect_setprop_continuation_candidate_sites,
    sideeffect_setprop_continuation_contract_summary,
    skip_comment_method0_void_continuation_contract_summary,
};
use super::{ExprOrigin, LocalDomain, Origin, ParsedOp, TypedArrayKindSpec};

pub(super) struct OsrResumeRefusalDiagnosticInput {
    pub(super) header_fields: Vec<(&'static str, String)>,
    pub(super) fragments: Vec<String>,
    pub(super) candidate_fields: Vec<(&'static str, String)>,
    pub(super) last_read: String,
    pub(super) first_write: String,
    pub(super) last_heap_op: String,
    pub(super) parsed_trace: String,
}

pub(super) fn osr_resume_refusal_parsed_trace(
    enabled: bool,
    parsed: &[(usize, ParsedOp)],
) -> String {
    if !enabled {
        return String::new();
    }
    let ops = parsed
        .iter()
        .enumerate()
        .map(|(idx, (pc, op))| format!("{idx}:{pc}:{op:?}"))
        .collect::<Vec<_>>()
        .join("|");
    format!(" parsed_ops=[{ops}]")
}

pub(super) fn report_site135_length_guard_origin_trace(
    parsed_idx: usize,
    pc: usize,
    ic_index: u8,
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    runtime_stack_len: usize,
) {
    let block_receiver_origin =
        simulate_block_stack(&parsed[..parsed_idx]).and_then(|st| st.last().copied());
    let expr_receiver_origin =
        simulate_expr_stack(&parsed[..parsed_idx]).and_then(|st| st.last().cloned());
    let domain_top = mixed_local_domains.and_then(|domains| match block_receiver_origin {
        Some(Origin::Local(slot)) => domains.get(slot as usize),
        _ => None,
    });
    eprintln!(
        "[lejit-site135-length-guard-origin] property_site_index={parsed_idx} property_pc={pc} ic_index={} key=length block_receiver_origin={:?} expr_receiver_origin={:?} domain_top={:?} runtime_stack_len={} lowering=decision-only execute=false next=derive-length-guard-receiver-origin-fact",
        ic_index,
        block_receiver_origin,
        expr_receiver_origin,
        domain_top,
        runtime_stack_len
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn report_buffer_write_u32be_decision_trace(
    pc: usize,
    osr_mode: bool,
    direct_receiver_slot: Option<u16>,
    value_domain: LocalDomain,
    offset_domain: LocalDomain,
    value_const: Option<f64>,
    offset_const: Option<f64>,
    leaf_ref_present: bool,
    slot_kind6: bool,
    contract_buffer_meta_slot: bool,
    meta_cached: bool,
    buffer_write_u32be_const_direct: bool,
) {
    eprintln!(
        "[buffer-write-u32be-decision] pc={pc} osr={} receiver_slot={:?} value_domain={:?} offset_domain={:?} value_const={:?} offset_const={:?} leaf_ref={} slot_kind6={} contract_buffer_meta_slot={} meta_cached={} published_meta={} buffer_published_meta={} const_direct={}",
        osr_mode,
        direct_receiver_slot,
        value_domain,
        offset_domain,
        value_const,
        offset_const,
        leaf_ref_present,
        slot_kind6,
        contract_buffer_meta_slot,
        meta_cached,
        env_flag_enabled_by_default("CRUFT_LEJIT_TYPED_ARRAY_PUBLISHED_META"),
        env_flag_enabled_by_default("CRUFT_LEJIT_BUFFER_WRITE_U32BE_PUBLISHED_META"),
        buffer_write_u32be_const_direct,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn report_length_lowering_decision_trace(
    pc: usize,
    parsed_idx: usize,
    length_receiver_slot: Option<u16>,
    length_receiver_is_owned_string_result: bool,
    stack_domain: Option<LocalDomain>,
    has_string_direct_meta: bool,
    array_length_direct: bool,
    typed_array_direct_read: bool,
    length_receiver_is_typed_array: bool,
    array_mutator_direct: bool,
) {
    eprintln!(
        "[lejit-length-lowering-decision] pc={pc} parsed_idx={parsed_idx} receiver_slot={length_receiver_slot:?} owned_origin={length_receiver_is_owned_string_result} stack_domain={stack_domain:?} string_direct_meta={} array_length_direct={array_length_direct} typed_array_direct_read={typed_array_direct_read} typed_array_receiver={length_receiver_is_typed_array} array_mutator_direct={array_mutator_direct} next=P-LEJIT-V8-WEBTOOLING-ACORN-BUILDSTRING-ENTRY-LENGTH-HELPER-NONDEOPTING-ADMISSION-2026-09-14",
        has_string_direct_meta,
    );
}

pub(super) fn osr_resume_refusal_method_call_summary(parsed: &[(usize, ParsedOp)]) -> String {
    let summary = parsed
        .iter()
        .enumerate()
        .filter_map(|(idx, (pc, op))| match op {
            ParsedOp::CallObjectMethod0ObjRet { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod0ObjRet(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod0Void { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod0Void(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1ObjBool { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1ObjBool(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1ObjVoid { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1ObjVoid(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1MixedBool { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1MixedBool(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1MixedNumRet { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1MixedNumRet(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1MixedObjRet { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1MixedObjRet(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1MixedString { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1MixedString(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod1MixedVoid { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod1MixedVoid(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod2MixedBool { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod2MixedBool(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod2MixedObjRet { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod2MixedObjRet(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod2MixedVoid { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod2MixedVoid(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod3MixedBool { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod3MixedBool(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod3MixedObjRet { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod3MixedObjRet(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod4MixedBool { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod4MixedBool(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod4MixedVoid { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod4MixedVoid(prop_idx={prop_idx})"
            )),
            ParsedOp::CallObjectMethod6MixedVoid { prop_idx } => Some(format!(
                "{idx}:{pc}:CallObjectMethod6MixedVoid(prop_idx={prop_idx})"
            )),
            ParsedOp::IcMethodCall(idx) => {
                let key = crate::ic_table::IC_TABLE[*idx as usize].key;
                Some(format!("{idx}:{pc}:IcMethodCall(key={key})"))
            }
            ParsedOp::FunctionCallMethod { receiver_slot } => Some(format!(
                "{idx}:{pc}:FunctionCallMethod(receiver_slot={receiver_slot})"
            )),
            _ => None,
        })
        .collect::<Vec<_>>();
    if summary.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", summary.join(","))
    }
}

pub(super) fn osr_resume_refusal_object_prop_rmw_summary(parsed: &[(usize, ParsedOp)]) -> String {
    let summary = parsed
        .iter()
        .enumerate()
        .filter_map(|(idx, (pc, op))| match op {
            ParsedOp::GetPropOnObject(prop_idx) => Some(format!("{idx}:{pc}:get({prop_idx})")),
            ParsedOp::SetPropOnObject(prop_idx) => Some(format!("{idx}:{pc}:set({prop_idx})")),
            _ => None,
        })
        .collect::<Vec<_>>();
    if summary.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", summary.join(","))
    }
}

pub(super) fn emit_monomorphic_property_read_metadata_overlap_trace(
    candidate: Option<&MonomorphicPropertyReadCandidate>,
    string_direct_metadata_slots: &[u16],
    host_method2_string_len_receiver_slots: &[u16],
) {
    if let Some(candidate) = candidate {
        eprintln!(
            "[mono-prop-read-admission] cleared reason=metadata-overlap receiver_slot={} string_direct_slots={:?} host_method2_string_len_slots={:?}",
            candidate.receiver_slot,
            string_direct_metadata_slots,
            host_method2_string_len_receiver_slots
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn osr_resume_refusal_header_fields(
    write_count: usize,
    reads_before_write: bool,
    ops_before_stores: bool,
    has_backward_jump: bool,
    method_call_summary: String,
    method0_objret_deopt_publication: bool,
    object_prop_rmw_summary: String,
    direct_object_field_rmw_segments: String,
) -> Vec<(&'static str, String)> {
    vec![
        ("write_count", write_count.to_string()),
        ("reads_before_write", reads_before_write.to_string()),
        ("ops_before_stores", ops_before_stores.to_string()),
        ("backward_jump", has_backward_jump.to_string()),
        ("method_call_summary", method_call_summary),
        (
            "method0_objret_deopt_publication",
            method0_objret_deopt_publication.to_string(),
        ),
        ("object_prop_rmw_summary", object_prop_rmw_summary),
        (
            "direct_object_field_rmw_segments",
            direct_object_field_rmw_segments,
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
pub(super) fn osr_resume_refusal_fragments(
    direct_object_field_rmw_segment_resume_contract: String,
    direct_object_field_rmw_segment_value_replay_contract: String,
    direct_object_field_rmw_generated_consumer_route: String,
    direct_setprop_status_generated_lowering_contract: String,
    direct_object_field_rmw_segment_deopt_site_publication_route: String,
    direct_object_field_rmw_segment_deopt_trip_call_emission_route: String,
    direct_object_field_rmw_generated_setprop_status_branch_consumption: String,
    direct_object_field_rmw_multiwrite_post_write_resume_contract: String,
    direct_object_field_rmw_expression_value_materialization_plan: String,
    direct_object_field_rmw_expression_value_lowering_consumer_contract: String,
    direct_object_field_rmw_expression_value_postwrite_local_bridge_contract: String,
    direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry: String,
    direct_object_field_rmw_expression_value_generated_branch_consumption_reentry: String,
    direct_object_field_rmw_expression_value_executable_deopt_table_reentry: String,
    direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry: String,
    direct_object_field_rmw_expression_value_status_helper_commit_order_reentry: String,
    direct_object_field_rmw_expression_value_status_lattice_reentry: String,
    direct_object_field_rmw_expression_value_status_branch_consumption_reentry: String,
    direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry: String,
    direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry: String,
    direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry: String,
    direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry: String,
    direct_object_field_rmw_expression_iterator_final_suffix_state_materialization: String,
    direct_object_field_rmw_post_write_deopt_site_publication: String,
    direct_object_field_rmw_post_write_generated_branch_consumption: String,
    direct_object_field_rmw_post_write_executable_deopt_table: String,
    direct_object_field_rmw_post_write_trip_helper_lane_consumption: String,
    direct_object_field_rmw_post_write_status_helper_commit_order: String,
    direct_object_field_rmw_post_write_executable_branch_emission_blocker: String,
    direct_object_field_rmw_post_write_status_lattice_requirement: String,
    direct_object_field_rmw_post_write_status_branch_consumption: String,
    direct_object_field_rmw_dual_status_branch_emission_gate: String,
    direct_object_field_rmw_post_write_full_resume_state_contract: String,
    direct_object_field_rmw_iterator_suffix_writeback_control_contract: String,
    direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract: String,
    direct_object_field_rmw_post_write_synthetic_helper_resume_blocker: String,
    direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract: String,
    direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract: String,
    direct_object_field_rmw_suffix_forof_continuation_placement_contract: String,
    direct_object_field_rmw_entry_descriptor_fact_source_contract: String,
    direct_object_field_rmw_iterator_prewrite_admission_falsifier: String,
    direct_object_field_rmw_pre_write_stack_resume_contract: String,
    direct_object_field_rmw_pre_write_live_local_frame_base_contract: String,
    direct_object_field_rmw_pre_write_runtime_resume_consumer_contract: String,
) -> Vec<String> {
    vec![
        direct_object_field_rmw_segment_resume_contract,
        direct_object_field_rmw_segment_value_replay_contract,
        direct_object_field_rmw_generated_consumer_route,
        direct_setprop_status_generated_lowering_contract,
        direct_object_field_rmw_segment_deopt_site_publication_route,
        direct_object_field_rmw_segment_deopt_trip_call_emission_route,
        direct_object_field_rmw_generated_setprop_status_branch_consumption,
        direct_object_field_rmw_multiwrite_post_write_resume_contract,
        direct_object_field_rmw_expression_value_materialization_plan,
        direct_object_field_rmw_expression_value_lowering_consumer_contract,
        direct_object_field_rmw_expression_value_postwrite_local_bridge_contract,
        direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry,
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry,
        direct_object_field_rmw_expression_value_executable_deopt_table_reentry,
        direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry,
        direct_object_field_rmw_expression_value_status_helper_commit_order_reentry,
        direct_object_field_rmw_expression_value_status_lattice_reentry,
        direct_object_field_rmw_expression_value_status_branch_consumption_reentry,
        direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry,
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry,
        direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry,
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry,
        direct_object_field_rmw_expression_iterator_final_suffix_state_materialization,
        direct_object_field_rmw_post_write_deopt_site_publication,
        direct_object_field_rmw_post_write_generated_branch_consumption,
        direct_object_field_rmw_post_write_executable_deopt_table,
        direct_object_field_rmw_post_write_trip_helper_lane_consumption,
        direct_object_field_rmw_post_write_status_helper_commit_order,
        direct_object_field_rmw_post_write_executable_branch_emission_blocker,
        direct_object_field_rmw_post_write_status_lattice_requirement,
        direct_object_field_rmw_post_write_status_branch_consumption,
        direct_object_field_rmw_dual_status_branch_emission_gate,
        direct_object_field_rmw_post_write_full_resume_state_contract,
        direct_object_field_rmw_iterator_suffix_writeback_control_contract,
        direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract,
        direct_object_field_rmw_post_write_synthetic_helper_resume_blocker,
        direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract,
        direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract,
        direct_object_field_rmw_suffix_forof_continuation_placement_contract,
        direct_object_field_rmw_entry_descriptor_fact_source_contract,
        direct_object_field_rmw_iterator_prewrite_admission_falsifier,
        direct_object_field_rmw_pre_write_stack_resume_contract,
        direct_object_field_rmw_pre_write_live_local_frame_base_contract,
        direct_object_field_rmw_pre_write_runtime_resume_consumer_contract,
    ]
}

pub(super) fn osr_resume_refusal_direct_object_field_rmw_fragments(
    parsed: &[(usize, ParsedOp)],
    direct_object_field_rmw_segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
    local_count: usize,
    descriptor_fact_count: usize,
) -> Vec<String> {
    osr_resume_refusal_fragments(
        direct_object_field_rmw_segment_resume_contract_summary(
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_segment_value_replay_contract_summary(
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_generated_consumer_route_summary(direct_object_field_rmw_segments),
        direct_setprop_status_generated_lowering_contract_summary(
            direct_object_field_rmw_segments,
            function_tier_setprop_status_deopt,
        ),
        direct_object_field_rmw_segment_deopt_site_publication_route_summary(
            direct_object_field_rmw_segments,
            function_tier_setprop_status_deopt,
        ),
        direct_object_field_rmw_segment_deopt_trip_call_emission_route_summary(
            direct_object_field_rmw_segments,
            function_tier_setprop_status_deopt,
        ),
        direct_object_field_rmw_generated_setprop_status_branch_consumption_summary(
            parsed,
            direct_object_field_rmw_segments,
            function_tier_setprop_status_deopt,
        ),
        direct_object_field_rmw_multiwrite_post_write_resume_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_materialization_plan_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_lowering_consumer_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_postwrite_local_bridge_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_executable_deopt_table_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_status_lattice_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_status_branch_consumption_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
            local_count,
        ),
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_summary(
            parsed,
            direct_object_field_rmw_segments,
            local_count,
        ),
        direct_object_field_rmw_expression_iterator_final_suffix_state_materialization_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_deopt_site_publication_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_generated_branch_consumption_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_executable_deopt_table_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_trip_helper_lane_consumption_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_status_helper_commit_order_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_executable_branch_emission_blocker_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_status_lattice_requirement_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_status_branch_consumption_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_dual_status_branch_emission_gate_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_full_resume_state_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
            local_count,
        ),
        direct_object_field_rmw_iterator_suffix_writeback_control_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_post_write_synthetic_helper_resume_blocker_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
            local_count,
        ),
        direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_suffix_forof_continuation_placement_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_entry_descriptor_fact_source_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
            descriptor_fact_count,
        ),
        direct_object_field_rmw_iterator_prewrite_admission_falsifier_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_pre_write_stack_resume_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
        ),
        direct_object_field_rmw_pre_write_live_local_frame_base_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
            local_count,
        ),
        direct_object_field_rmw_pre_write_runtime_resume_consumer_contract_summary(
            parsed,
            direct_object_field_rmw_segments,
            local_count,
        ),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn osr_resume_refusal_candidate_fields(
    mwor_candidate: bool,
    committed_write_continuation: bool,
    cwc_suffix: String,
    nested_indexed_rmw: String,
    nested_indexed_rmw_refusal: String,
    indexed_post_write_readback: String,
    typed_array_multi_receiver_continuation_rmw: String,
    typed_array_multi_receiver_continuation_resume: String,
    typed_array_multi_receiver_continuation_generated_consumer: String,
    typed_array_multi_receiver_normal_return_storeback_consumer: String,
    typed_array_multi_receiver_generated_full_continuation_kernel: String,
    typed_array_multi_receiver_generated_full_continuation_kernel_abi: String,
    typed_array_multi_receiver_helper_invocation_consumer: String,
    loop_suffix_side_effect_rmw: String,
    loop_suffix_side_effect_resume: String,
    straight_line_local_publication_rmw: String,
    loop_suffix_register_payload_deopt: String,
    loop_suffix_register_payload_consumer: String,
    loop_suffix_metadata_publication: String,
    byte_mask_expression_indexed_rmw: String,
    byte_mask_source_output: String,
    indexed_overwrite_bound: String,
    paired_length_equality: String,
    indexed_post_write_resume: String,
    indexed_post_write_deopt: String,
    indexed_post_write_pair_no_deopt_gates: String,
) -> Vec<(&'static str, String)> {
    vec![
        ("mwor_candidate", mwor_candidate.to_string()),
        (
            "committed_write_continuation",
            committed_write_continuation.to_string(),
        ),
        ("cwc_suffix_candidate", cwc_suffix),
        (
            "nested_indexed_rmw_candidate",
            format!("{nested_indexed_rmw}{nested_indexed_rmw_refusal}"),
        ),
        (
            "indexed_post_write_readback_candidate",
            indexed_post_write_readback,
        ),
        (
            "typed_array_multi_receiver_continuation_rmw_candidate",
            typed_array_multi_receiver_continuation_rmw,
        ),
        (
            "typed_array_multi_receiver_continuation_resume_contract",
            typed_array_multi_receiver_continuation_resume,
        ),
        (
            "typed_array_multi_receiver_continuation_generated_consumer_route",
            typed_array_multi_receiver_continuation_generated_consumer,
        ),
        (
            "typed_array_multi_receiver_normal_return_storeback_consumer_status",
            typed_array_multi_receiver_normal_return_storeback_consumer,
        ),
        (
            "typed_array_multi_receiver_generated_full_continuation_kernel_contract",
            typed_array_multi_receiver_generated_full_continuation_kernel,
        ),
        (
            "typed_array_multi_receiver_generated_full_continuation_kernel_abi_contract",
            typed_array_multi_receiver_generated_full_continuation_kernel_abi,
        ),
        (
            "typed_array_multi_receiver_helper_invocation_consumer",
            typed_array_multi_receiver_helper_invocation_consumer,
        ),
        (
            "loop_suffix_side_effect_rmw_candidate",
            loop_suffix_side_effect_rmw,
        ),
        (
            "loop_suffix_side_effect_resume_contract",
            loop_suffix_side_effect_resume,
        ),
        (
            "straight_line_local_publication_rmw_candidate",
            straight_line_local_publication_rmw,
        ),
        (
            "loop_suffix_register_payload_deopt_plan",
            loop_suffix_register_payload_deopt,
        ),
        (
            "loop_suffix_register_payload_consumer_route",
            loop_suffix_register_payload_consumer,
        ),
        (
            "loop_suffix_compiled_metadata_publication_route",
            loop_suffix_metadata_publication,
        ),
        (
            "byte_mask_expression_indexed_rmw_candidate",
            byte_mask_expression_indexed_rmw,
        ),
        ("byte_mask_source_output_candidate", byte_mask_source_output),
        ("indexed_overwrite_bound_evidence", indexed_overwrite_bound),
        ("paired_length_equality_evidence", paired_length_equality),
        (
            "indexed_post_write_resume_evidence",
            indexed_post_write_resume,
        ),
        (
            "indexed_post_write_deopt_site_candidate",
            indexed_post_write_deopt,
        ),
        (
            "indexed_post_write_pair_no_deopt_gates",
            indexed_post_write_pair_no_deopt_gates,
        ),
    ]
}

pub(super) fn format_osr_resume_refusal_diagnostic(
    input: OsrResumeRefusalDiagnosticInput,
) -> String {
    let mut diagnostic = String::from("OSR RMW not resume-eligible:");
    for (label, value) in input.header_fields {
        diagnostic.push(' ');
        diagnostic.push_str(label);
        diagnostic.push('=');
        diagnostic.push_str(&value);
    }
    for fragment in input.fragments {
        diagnostic.push(' ');
        diagnostic.push_str(&fragment);
    }
    for (label, value) in input.candidate_fields {
        diagnostic.push(' ');
        diagnostic.push_str(label);
        diagnostic.push('=');
        diagnostic.push_str(&value);
    }
    diagnostic.push_str(" (last_read=");
    diagnostic.push_str(&input.last_read);
    diagnostic.push_str(" first_write=");
    diagnostic.push_str(&input.first_write);
    diagnostic.push_str(" last_heap_op=");
    diagnostic.push_str(&input.last_heap_op);
    diagnostic.push(')');
    diagnostic.push_str(&input.parsed_trace);
    diagnostic
}

pub(super) fn local_slot_name(locals: &[LocalDescriptor], slot: u16) -> String {
    locals
        .get(usize::from(slot))
        .map(|local| local.name.clone())
        .unwrap_or_else(|| format!("<slot-{slot}>"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PrimitiveStringAppendRunCandidate {
    append_pc: usize,
    store_pc: Option<usize>,
    left_slot: u16,
    receiver_slot: u16,
    index_slot: u16,
    stores_back_to_left: bool,
}

fn primitive_string_append_run_candidates(
    parsed: &[(usize, ParsedOp)],
) -> Vec<PrimitiveStringAppendRunCandidate> {
    let mut candidates = Vec::new();
    for (idx, (append_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::StringAppendPrimitiveCodeUnit {
            left_slot,
            receiver_slot,
            index_slot,
        } = op
        else {
            continue;
        };
        let (store_pc, stores_back_to_left) = parsed[idx + 1..parsed.len().min(idx + 6)]
            .iter()
            .find_map(|(pc, next)| match next {
                ParsedOp::StoreLocal(dst) => Some((*pc, *dst == *left_slot)),
                _ => None,
            })
            .map(|(pc, ok)| (Some(pc), ok))
            .unwrap_or((None, false));
        candidates.push(PrimitiveStringAppendRunCandidate {
            append_pc: *append_pc,
            store_pc,
            left_slot: *left_slot,
            receiver_slot: *receiver_slot,
            index_slot: *index_slot,
            stores_back_to_left,
        });
    }
    candidates
}

fn local_name_for_probe(locals: &[LocalDescriptor], slot: u16) -> &str {
    locals
        .get(usize::from(slot))
        .map(|local| local.name.as_str())
        .unwrap_or("?")
}

pub(super) fn report_primitive_string_append_run_candidates(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) {
    if !env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_APPEND_RUN_CANDIDATE_PROBE") {
        return;
    }
    let candidates = primitive_string_append_run_candidates(parsed);
    if candidates.is_empty() {
        eprintln!(
            "[primitive-string-append-run-candidates] count=0 execute=false next=derive-primitive-string-index-plus-concat-rewrite"
        );
        return;
    }
    let storeback_count = candidates
        .iter()
        .filter(|candidate| candidate.stores_back_to_left)
        .count();
    let mut slot_families = Vec::new();
    for candidate in &candidates {
        let family = (
            candidate.left_slot,
            candidate.receiver_slot,
            candidate.index_slot,
        );
        if !slot_families.contains(&family) {
            slot_families.push(family);
        }
    }
    let details = candidates
        .iter()
        .map(|candidate| {
            format!(
                "{{append_pc:{} store_pc:{:?} left:{}({}) receiver:{}({}) index:{}({}) storeback:{}}}",
                candidate.append_pc,
                candidate.store_pc,
                candidate.left_slot,
                local_name_for_probe(locals, candidate.left_slot),
                candidate.receiver_slot,
                local_name_for_probe(locals, candidate.receiver_slot),
                candidate.index_slot,
                local_name_for_probe(locals, candidate.index_slot),
                candidate.stores_back_to_left
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    eprintln!(
        "[primitive-string-append-run-candidates] count={} storeback_count={} slot_families={slot_families:?} details=[{details}] execute=false next=P-LEJIT-WEBTOOLING-CSS-SITE813-PRIMITIVE-BYTE-RUN-APPEND-2026-09-07",
        candidates.len(),
        storeback_count
    );
    if env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_APPEND_RUN_WINDOW_PROBE") {
        for candidate in candidates {
            let Some(append_idx) = parsed.iter().position(|(pc, op)| {
                *pc == candidate.append_pc
                    && matches!(
                        op,
                        ParsedOp::StringAppendPrimitiveCodeUnit {
                            left_slot,
                            receiver_slot,
                            index_slot,
                        } if *left_slot == candidate.left_slot
                            && *receiver_slot == candidate.receiver_slot
                            && *index_slot == candidate.index_slot
                    )
            }) else {
                continue;
            };
            let start = append_idx.saturating_sub(12);
            let end = (append_idx + 18).min(parsed.len());
            let backedge = parsed[start..end].iter().find_map(|(pc, op)| match op {
                ParsedOp::Jump(target) if *target <= candidate.append_pc => Some((*pc, *target)),
                _ => None,
            });
            let exit_branch =
                parsed[start..append_idx]
                    .iter()
                    .rev()
                    .find_map(|(pc, op)| match op {
                        ParsedOp::JumpIfFalse(target) => Some((*pc, *target)),
                        _ => None,
                    });
            let window = parsed[start..end]
                .iter()
                .map(|(pc, op)| format!("{pc}:{op:?}"))
                .collect::<Vec<_>>();
            eprintln!(
                "[primitive-string-append-run-window] append_pc={} left={}({}) receiver={}({}) index={}({}) store_pc={:?} exit_branch={exit_branch:?} backedge={backedge:?} window={window:?} execute=false next=derive-loop-carried-run-boundary-or-route-away",
                candidate.append_pc,
                candidate.left_slot,
                local_name_for_probe(locals, candidate.left_slot),
                candidate.receiver_slot,
                local_name_for_probe(locals, candidate.receiver_slot),
                candidate.index_slot,
                local_name_for_probe(locals, candidate.index_slot),
                candidate.store_pc,
            );
        }
    }
}

pub(super) fn report_object_getprop_deopt_site_publication(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    contracts: &[ObjectGetpropDeoptSiteContract],
    proto_display_name: &str,
    source_url: &str,
    osr_mode: bool,
) {
    if !env_flag_truthy("CRUFT_LEJIT_OBJECT_GETPROP_DEOPT_SITE_PUBLICATION_TRACE_ALL") {
        return;
    }
    let report = contracts
        .iter()
        .map(|contract| {
            format!(
                "helper={} getprop_pc={} resume_pc={} receiver_site={} live={:?}",
                contract.prop_idx,
                contract.getprop_pc,
                contract.resume_pc,
                contract.push_this_site_index,
                contract.live_local_slots
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    eprintln!(
        "[object-getprop-deopt-site-publication] proto={} source={} osr_mode={} contracts={} [{}]",
        proto_display_name,
        source_url,
        osr_mode,
        contracts.len(),
        report
    );
    if env_flag_truthy("CRUFT_LEJIT_OBJECT_GETPROP_DEOPT_SITE_PUBLICATION_OPS_TRACE") {
        let ops = parsed
            .iter()
            .map(|(pc, op)| format!("{pc}:{}", scanner_codeunit_pair_probe_op_label(*op, locals)))
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!(
            "[object-getprop-deopt-site-publication-ops] proto={} ops={}",
            proto_display_name, ops
        );
    }
}

pub(super) fn describe_origin_with_local(origin: Origin, locals: &[LocalDescriptor]) -> String {
    match origin {
        Origin::Local(slot) => format!("Local({slot}:{})", local_slot_name(locals, slot)),
        other => format!("{other:?}"),
    }
}

pub(super) fn describe_expr_origin_with_locals(
    expr: &ExprOrigin,
    locals: &[LocalDescriptor],
) -> String {
    let origin = describe_origin_with_local(expr.origin, locals);
    let local_names = expr
        .locals
        .iter()
        .map(|slot| format!("{slot}:{}", local_slot_name(locals, *slot)))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{origin} locals=[{local_names}] integer_rooted={} const_i32={:?} affine={:?} bitand={:?} string_len_slot={:?}",
        expr.integer_rooted,
        expr.const_i32,
        expr.affine_index,
        expr.bitand_mask,
        expr.string_length_receiver_slot
    )
}

pub(super) fn describe_parsed_op_with_locals(
    pc: usize,
    op: &ParsedOp,
    locals: &[LocalDescriptor],
) -> String {
    match op {
        ParsedOp::LoadLocal(slot) => {
            format!("{pc}:LoadLocal({slot}:{})", local_slot_name(locals, *slot))
        }
        ParsedOp::StoreLocal(slot) => {
            format!("{pc}:StoreLocal({slot}:{})", local_slot_name(locals, *slot))
        }
        ParsedOp::InitLocal(slot) => {
            format!("{pc}:InitLocal({slot}:{})", local_slot_name(locals, *slot))
        }
        ParsedOp::TdzSeedLocal(slot) => {
            format!(
                "{pc}:TdzSeedLocal({slot}:{})",
                local_slot_name(locals, *slot)
            )
        }
        other => format!("{pc}:{other:?}"),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_packed_read_shape_trace(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    spectral_pair_length_fact_requirements: &[SpectralPairLengthFactRequirement],
    packed_read_elision_slots: &[u16],
    packed_read_bounded_index_sites: &[PackedReadBoundedIndexSite],
    packed_read_affine_index_sites: &[PackedReadAffineIndexSite],
    packed_read_affine_index_groups: &[PackedReadAffineIndexGroup],
    packed_read_affine_loop_bound_proofs: &[PackedReadAffineLoopBoundProof],
) {
    if !env_flag_truthy("CRUFT_LEJIT_PACKED_READ_SHAPE_TRACE") {
        return;
    }
    let affine_fast_sites: std::collections::HashSet<usize> = packed_read_affine_index_groups
        .iter()
        .filter(|group| {
            packed_read_affine_loop_bound_proofs.iter().any(|proof| {
                proof.receiver_slot == group.receiver_slot
                    && proof.index_slot == group.index_slot
                    && proof.max_non_negative_offset == group.max_non_negative_offset
            })
        })
        .flat_map(|group| group.site_indices.iter().copied())
        .collect();
    eprintln!(
        "[lejit-packed-read-shape] requirements={:?} slots={:?} exclusion_reason={} bounded_sites={:?} affine_sites={:?} affine_groups={:?} affine_proofs={:?} affine_fast_sites={:?}",
        spectral_pair_length_fact_requirements,
        packed_read_elision_slots,
        packed_read_elision_exclusion_reason(parsed, mixed_local_domains),
        packed_read_bounded_index_sites,
        packed_read_affine_index_sites,
        packed_read_affine_index_groups,
        packed_read_affine_loop_bound_proofs,
        affine_fast_sites,
    );
    for (site_index, (pc, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let receiver_slot = simulate_block_stack(&parsed[..site_index]).and_then(|stack| {
            let n = stack.len();
            (n >= 2)
                .then(|| stack[n - 2])
                .and_then(|origin| match origin {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                })
        });
        let index_expr =
            simulate_expr_stack(&parsed[..site_index]).and_then(|stack| stack.last().cloned());
        let before_pair_write = spectral_pair_length_fact_requirements
            .iter()
            .any(|req| site_index < req.setindex_site_index);
        eprintln!(
            "[lejit-packed-read-shape-site] site_index={site_index} pc={pc} op={op:?} receiver_slot={receiver_slot:?} before_pair_write={before_pair_write} index_expr={index_expr:?}",
        );
    }
}

pub(super) fn emit_packed_read_publication_shape_trace(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    spectral_pair_length_fact_requirements: &[SpectralPairLengthFactRequirement],
    facts: &OsrPackedReadPublicationFacts,
) {
    emit_packed_read_shape_trace(
        parsed,
        mixed_local_domains,
        spectral_pair_length_fact_requirements,
        &facts.packed_read_elision_slots,
        &facts.packed_read_bounded_index_sites,
        &facts.packed_read_affine_index_sites,
        &facts.packed_read_affine_index_groups,
        &facts.packed_read_affine_loop_bound_proofs,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_packed_read_counter_summaries(
    packed_read_raw_observe: bool,
    raw_packed_read_emit_count: usize,
    site135_in_body_packed_read_requested: bool,
    site135_in_body_packed_read_emit_count: usize,
    site135_length_fact_emit_count: usize,
    packed_read_addr_cache_probe: bool,
    packed_read_addr_cache_hits: usize,
    packed_read_addr_cache_misses: usize,
    packed_read_meta_cache_probe: bool,
    packed_read_meta_cache_hits: usize,
    packed_read_meta_cache_misses: usize,
    packed_read_inbounds_fast_probe: bool,
    packed_read_inbounds_fast_emit_count: usize,
    packed_read_bounded_fast_probe: bool,
    packed_read_bounded_fast_emit_count: usize,
    packed_read_masked_proof_lowering_probe: bool,
    packed_read_masked_proof_lowering_emit_count: usize,
    packed_read_affine_fast_probe: bool,
    packed_read_affine_fast_emit_count: usize,
    packed_read_affine_addr_reuse_emit_count: usize,
    packed_read_guarded_emit_count: usize,
    has_string_char_code_at_ic: bool,
    string_direct_charcode_emit_count: usize,
    string_direct_mod_emit_count: usize,
) {
    if packed_read_raw_observe {
        eprintln!("[rpar-raw-probe] emit raw_call_sites={raw_packed_read_emit_count}");
    }
    if site135_in_body_packed_read_requested || counters_enabled() {
        eprintln!(
            "[site135-in-body-packed-read] emit direct_load_sites={site135_in_body_packed_read_emit_count}"
        );
    }
    if site135_in_body_packed_read_requested || counters_enabled() {
        eprintln!(
            "[site135-length-fact] emit direct_length_sites={site135_length_fact_emit_count}"
        );
    }
    if packed_read_addr_cache_probe {
        eprintln!(
            "[packed-read-addr-cache] hits={packed_read_addr_cache_hits} misses={packed_read_addr_cache_misses}"
        );
    }
    if packed_read_meta_cache_probe {
        eprintln!(
            "[packed-read-meta-cache] hits={packed_read_meta_cache_hits} misses={packed_read_meta_cache_misses}"
        );
    }
    if packed_read_inbounds_fast_probe {
        eprintln!(
            "[packed-read-inbounds-fast] emits={packed_read_inbounds_fast_emit_count} meta_hits={packed_read_meta_cache_hits} meta_misses={packed_read_meta_cache_misses}"
        );
    }
    if packed_read_bounded_fast_probe && counters_enabled() {
        eprintln!(
            "[packed-read-bounded-fast] emits={packed_read_bounded_fast_emit_count} meta_hits={packed_read_meta_cache_hits} meta_misses={packed_read_meta_cache_misses}"
        );
    }
    if packed_read_masked_proof_lowering_probe && counters_enabled() {
        eprintln!(
            "[packed-read-masked-proof-lowering] emits={packed_read_masked_proof_lowering_emit_count}"
        );
    }
    if packed_read_affine_fast_probe && counters_enabled() {
        eprintln!(
            "[packed-read-affine-fast] emits={packed_read_affine_fast_emit_count} addr_reuse={packed_read_affine_addr_reuse_emit_count} meta_hits={packed_read_meta_cache_hits} meta_misses={packed_read_meta_cache_misses}"
        );
    }
    if (packed_read_bounded_fast_probe || packed_read_affine_fast_probe) && counters_enabled() {
        eprintln!(
            "[packed-read-guarded] emits={packed_read_guarded_emit_count} addr_hits={packed_read_addr_cache_hits} addr_misses={packed_read_addr_cache_misses} meta_hits={packed_read_meta_cache_hits} meta_misses={packed_read_meta_cache_misses}"
        );
    }
    if has_string_char_code_at_ic && counters_enabled() {
        eprintln!("[string-direct-charcode] emits={string_direct_charcode_emit_count}");
        eprintln!("[string-direct-mod] emits={string_direct_mod_emit_count}");
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_string_direct_charcode_summary(
    parsed: &[(usize, ParsedOp)],
    has_string_char_code_at_ic: bool,
    string_direct_meta_cache: &std::collections::HashMap<u16, impl Copy>,
    string_direct_metadata_slots: &[u16],
    string_direct_charcode_emit_count: usize,
    owned_string_result_charcode_helper_emit_count: usize,
    string_charcode_bound_elided_emit_count: usize,
) {
    if !(has_string_char_code_at_ic
        && env_flag_truthy("CRUFT_LEJIT_STRING_DIRECT_CHARCODE_SUMMARY"))
    {
        return;
    }
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let mut charcode_sites = Vec::new();
    let mut direct_sites = 0usize;
    let mut missing_receiver_sites = 0usize;
    let mut owned_string_result_sites = 0usize;
    let mut assigned_local_sites = 0usize;
    let mut borrowed_result_sites = 0usize;
    for site in 0..parsed.len() {
        let ParsedOp::IcMethodCall(idx) = parsed[site].1 else {
            continue;
        };
        if Some(idx) != char_idx {
            continue;
        }
        let receiver_slot = string_charcode_receiver_slot(&parsed[..site]);
        let direct = receiver_slot
            .as_ref()
            .is_some_and(|slot| string_direct_meta_cache.contains_key(slot));
        if direct {
            direct_sites += 1;
        } else if receiver_slot.is_none() {
            missing_receiver_sites += 1;
        }
        let owned_string_result = string_charcode_receiver_is_owned_string_result(&parsed[..site]);
        if owned_string_result {
            owned_string_result_sites += 1;
        }
        let assigned_local = assigned_local_string_charcode_receiver_site(parsed, site);
        if assigned_local {
            assigned_local_sites += 1;
        }
        let borrowed_result = borrowed_string_direct_charcode_receiver_probe_site(parsed, site);
        if borrowed_result {
            borrowed_result_sites += 1;
        }
        charcode_sites.push(format!(
            "{{site:{site},receiver:{receiver_slot:?},direct:{direct},owned_result:{owned_string_result},assigned_local:{assigned_local},borrowed_result:{borrowed_result}}}"
        ));
    }
    eprintln!(
        "[string-direct-charcode-summary] ic_sites={} direct_sites={} missing_receiver_sites={} owned_string_result_sites={} assigned_local_sites={} borrowed_result_sites={} metadata_slots={:?} cache_slots={:?} emits={} owned_helper_emits={} bound_elides={} sites=[{}]",
        charcode_sites.len(),
        direct_sites,
        missing_receiver_sites,
        owned_string_result_sites,
        assigned_local_sites,
        borrowed_result_sites,
        string_direct_metadata_slots,
        string_direct_meta_cache.keys().copied().collect::<Vec<_>>(),
        string_direct_charcode_emit_count,
        owned_string_result_charcode_helper_emit_count,
        string_charcode_bound_elided_emit_count,
        charcode_sites.join(",")
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_mixed_domain_trace_summaries(
    mixed_local_domains_present: bool,
    mdoa_cmp_i64_count: usize,
    mdoa_cmp_f64_count: usize,
    mdoa_branch_i64_truthy_count: usize,
    mdoa_branch_f64_truthy_count: usize,
    mdoa_add_i64_count: usize,
    mdoa_add_f64_count: usize,
    mdoa_int_reduction_read_count: usize,
    typed_array_direct_read_emit_count: usize,
    typed_array_length_bound_elided_count: usize,
    typed_array_length_direct_emit_count: usize,
    string_charcode_bound_elided_emit_count: usize,
    typed_array_kind_i32_direct_count: usize,
    typed_array_kind_u32_direct_count: usize,
    typed_array_kind_f32_direct_count: usize,
    typed_array_kind_f64_direct_count: usize,
    typed_array_kind_i8_direct_count: usize,
    typed_array_kind_u8_direct_count: usize,
    typed_array_kind_u8clamped_direct_count: usize,
    typed_array_kind_i16_direct_count: usize,
    typed_array_kind_u16_direct_count: usize,
    typed_array_reduction_trace_sites: &[TypedArrayReductionSite],
) {
    if mixed_local_domains_present && env_flag_truthy("CRUFT_LEJIT_MDOA_LOOP_TRACE") {
        eprintln!(
            "[mdoa-loop] cmp_i64={} cmp_f64={} branch_i64_truthy={} branch_f64_truthy={} add_i64={} add_f64={} int_reduction_reads={} typed_array_direct_reads={} typed_array_bound_elides={} typed_array_length_direct={} string_charcode_bound_elides={} ta_i32={} ta_u32={} ta_f32={} ta_f64={} ta_i8={} ta_u8={} ta_u8clamped={} ta_i16={} ta_u16={}",
            mdoa_cmp_i64_count,
            mdoa_cmp_f64_count,
            mdoa_branch_i64_truthy_count,
            mdoa_branch_f64_truthy_count,
            mdoa_add_i64_count,
            mdoa_add_f64_count,
            mdoa_int_reduction_read_count,
            typed_array_direct_read_emit_count,
            typed_array_length_bound_elided_count,
            typed_array_length_direct_emit_count,
            string_charcode_bound_elided_emit_count,
            typed_array_kind_i32_direct_count,
            typed_array_kind_u32_direct_count,
            typed_array_kind_f32_direct_count,
            typed_array_kind_f64_direct_count,
            typed_array_kind_i8_direct_count,
            typed_array_kind_u8_direct_count,
            typed_array_kind_u8clamped_direct_count,
            typed_array_kind_i16_direct_count,
            typed_array_kind_u16_direct_count
        );
    }
    if mixed_local_domains_present && env_flag_truthy("CRUFT_LEJIT_MDOA_REDUCTION_TRACE") {
        for site in typed_array_reduction_trace_sites {
            eprintln!(
                "[mdoa-reduction] receiver={} index={} offset={} acc={} get_index_site={} add_site={} bound_elided={}",
                site.receiver_slot,
                site.index_slot,
                site.index_offset,
                site.accumulator_slot,
                site.get_index_site,
                site.add_site,
                site.bound_elided
            );
        }
    }
}

pub(super) fn emit_typed_array_direct_entry_trace(
    parsed: &[(usize, ParsedOp)],
    typed_array_direct_read: bool,
    typed_array_kind_specs: &[TypedArrayKindSpec],
) {
    if !(typed_array_direct_read && env_flag_truthy("CRUFT_LEJIT_TYPED_ARRAY_DIRECT_ENTRY_TRACE")) {
        return;
    }
    for candidate in typed_array_direct_entry_candidates(parsed, typed_array_kind_specs) {
        eprintln!(
            "[typed-array-direct-entry-candidate] receiver={} index={} acc={} kind={} get_index_site={} add_site={} bound_elided={}",
            candidate.receiver_slot,
            candidate.index_slot,
            candidate.accumulator_slot,
            candidate.kind,
            candidate.get_index_site,
            candidate.add_site,
            candidate.bound_elided
        );
    }
}

pub(super) fn emit_final_suffix_payload_trace(
    parsed: &[(usize, ParsedOp)],
    final_suffix_local_payloads: &HashMap<usize, Vec<u16>>,
    jumpifx_residual_block_payloads: &HashMap<usize, Vec<LocalDomain>>,
    direct_object_field_rmw_segments_for_lowering: &[DirectObjectFieldRmwSegment],
) {
    if !env_flag_truthy("CRUFT_LEJIT_FINAL_SUFFIX_PAYLOAD_TRACE") {
        return;
    }
    let expression_iterator_classifier =
        direct_object_field_rmw_expression_iterator_final_suffix_state_materialization(
            parsed,
            direct_object_field_rmw_segments_for_lowering,
        )
        .map(|classifier| {
            format!(
                "Some(expression_write_site_indices={:?}, method_flow_site_count={}, fastnext_site_count={})",
                classifier.expression_write_site_indices,
                classifier.method_flow_site_count,
                classifier.fastnext_site_count
            )
        })
        .unwrap_or_else(|| "None".to_string());
    let branch_targets = parsed
        .iter()
        .filter_map(|(pc, op)| match op {
            ParsedOp::JumpIfTrue(target)
            | ParsedOp::JumpIfFalse(target)
            | ParsedOp::Jump(target) => Some((*pc, *target)),
            _ => None,
        })
        .collect::<Vec<_>>();
    eprintln!(
        "[final-suffix-local-payload] classifier={expression_iterator_classifier} payloads={final_suffix_local_payloads:?} branch_targets={branch_targets:?}"
    );
    eprintln!("[jumpifx-residual-payload] payloads={jumpifx_residual_block_payloads:?}");
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_array_mutator_trace_summaries(
    array_mutator_push_direct: bool,
    array_mutator_factory_object_push_direct: bool,
    array_mutator_direct_emit_count: usize,
    array_push1_obj_status_available: bool,
    array_virtual_length_writeback_available: bool,
    array_literal_concat_i64_nostore_emit_count: usize,
    array_literal_concat_i64_no_len_update_candidate_count: usize,
    array_literal_concat_i64_no_len_update_emit_count: usize,
    array_virtual_length_carry_seed_count: usize,
    array_virtual_length_carry_increment_count: usize,
    array_virtual_length_carry_writeback_count: usize,
) {
    if !((array_mutator_push_direct || array_mutator_factory_object_push_direct)
        && (env_flag_truthy("CRUFT_ARRAY_MUTATOR_TRACE") || counters_enabled()))
    {
        return;
    }
    eprintln!("[array-mutator-direct] emits={array_mutator_direct_emit_count}");
    if array_mutator_factory_object_push_direct {
        eprintln!(
            "[factory-object-push-status-helper-route] ref_available={array_push1_obj_status_available} execute=false first_missing=generated-status-branch-deopt-trip-consumer next=P-LEJIT-FACTORY-OBJECT-PUSH-COUNTED-PREFIX-DEOPT-ROUTE-2026-10-06"
        );
    }
    if array_virtual_length_writeback_available {
        eprintln!("[array-virtual-length-writeback] ref_available=true");
    }
    if array_literal_concat_i64_nostore_emit_count > 0 {
        eprintln!(
            "[array-literal-concat-i64-nostore] emits={array_literal_concat_i64_nostore_emit_count}"
        );
    }
    if array_literal_concat_i64_no_len_update_candidate_count > 0 {
        eprintln!(
            "[array-literal-concat-i64-no-len-update-candidate] emits={array_literal_concat_i64_no_len_update_candidate_count}"
        );
    }
    if array_literal_concat_i64_no_len_update_emit_count > 0 {
        eprintln!(
            "[array-literal-concat-i64-no-len-update] emits={array_literal_concat_i64_no_len_update_emit_count}"
        );
    }
    if array_virtual_length_carry_seed_count > 0 {
        eprintln!(
            "[array-virtual-length-carry-seed] emits={array_virtual_length_carry_seed_count}"
        );
    }
    if array_virtual_length_carry_increment_count > 0 {
        eprintln!(
            "[array-virtual-length-carry-increment] emits={array_virtual_length_carry_increment_count}"
        );
    }
    if array_virtual_length_carry_writeback_count > 0 {
        eprintln!(
            "[array-virtual-length-carry-writeback] emits={array_virtual_length_carry_writeback_count}"
        );
    }
}

pub(super) fn emit_parsed_body_full_trace(
    display_name: &str,
    bytecode_len: usize,
    parsed: &[(usize, ParsedOp)],
) {
    if !env_flag_truthy("CRUFT_LEJIT_PARSED_BODY_FULL_TRACE") {
        return;
    }
    let ops = parsed
        .iter()
        .map(|(pc, op)| format!("{pc}:{op:?}"))
        .collect::<Vec<_>>()
        .join(";");
    eprintln!(
        "[lejit-parsed-body-full-trace] name=\"{}\" bytecode_len={} ops=[{}]",
        display_name.replace('"', "'"),
        bytecode_len,
        ops
    );
}

pub(super) fn emit_array_length_trace(
    array_length_direct: bool,
    array_length_direct_emit_count: usize,
    array_length_mod_emit_count: usize,
) {
    if array_length_direct && env_flag_truthy("CRUFT_ARRAY_LENGTH_TRACE") {
        eprintln!(
            "[array-length-direct] emits={array_length_direct_emit_count} mod_emits={array_length_mod_emit_count}"
        );
    }
}

pub(super) fn handle_jit_dump_and_verify_probes(
    name: &str,
    ir_dump: &str,
    ctx: &mut cranelift_codegen::Context,
    module: &cranelift_jit::JITModule,
    osr_scalar_single_return_slot_present: bool,
) -> Result<bool, String> {
    if cruft_env_var("CRUFT_JIT_DUMP_IR").is_ok() {
        eprintln!("=== JIT CLIF for {name} ===\n{ir_dump}\n=== end {name} ===");
    }

    if dump_filter_matches("CRUFT_JIT_DUMP_OPT", name) {
        let mut cp = cranelift_codegen::control::ControlPlane::default();
        if ctx.optimize(module.isa(), &mut cp).is_ok() {
            eprintln!(
                "=== OPT CLIF for {name} ===\n{}\n=== end {name} ===",
                ctx.func.display()
            );
        }
        return Err("recon: dump-opt abort".to_string());
    }

    let dump_asm_scalar_only = env_flag_truthy("CRUFT_JIT_DUMP_ASM_SCALAR_ONLY");
    if dump_filter_matches("CRUFT_JIT_DUMP_ASM", name)
        && (!dump_asm_scalar_only || osr_scalar_single_return_slot_present)
    {
        let mut cp = cranelift_codegen::control::ControlPlane::default();
        if cruft_env_var("CRUFT_JIT_OPT").as_deref() == Ok("speed") {
            let _ = ctx.optimize(module.isa(), &mut cp);
        }
        ctx.set_disasm(true);
        match ctx.compile(module.isa(), &mut cp) {
            Ok(compiled) => {
                if let Some(vcode) = compiled.vcode.as_ref() {
                    eprintln!("=== JIT ASM for {name} ===\n{vcode}\n=== end {name} ===");
                }
            }
            Err(e) => eprintln!("=== JIT ASM for {name}: compile err {e:?} ==="),
        }
        return Err("recon: dump-asm abort".to_string());
    }
    if env_flag_truthy("CRUFT_JIT_VERIFY_DETAIL") {
        if let Err(errors) = cranelift_codegen::verify_function(&ctx.func, module.isa().flags()) {
            let pretty =
                cranelift_codegen::print_errors::pretty_verifier_error(&ctx.func, None, errors);
            return Err(format!(
                "verify_function:\n{pretty}\nIR:\n{}",
                ctx.func.display()
            ));
        }
    }
    Ok(false)
}

fn recent_ops_with_locals(out: &[(usize, ParsedOp)], locals: &[LocalDescriptor]) -> String {
    let start = out.len().saturating_sub(14);
    out[start..]
        .iter()
        .map(|(pc, op)| describe_parsed_op_with_locals(*pc, op, locals))
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn primitive_string_index_bail_detail(
    out: &[(usize, ParsedOp)],
    bc: &[u8],
    pc_after_getindex: usize,
    locals: &[LocalDescriptor],
) -> Option<String> {
    if !env_flag_truthy("CRUFT_OSR_TRACE") {
        return None;
    }
    let block_stack = simulate_block_stack(out);
    let expr_stack = simulate_expr_stack(out);
    let block_top = block_stack
        .as_ref()
        .map(|st| {
            let n = st.len();
            let receiver = n
                .checked_sub(2)
                .and_then(|idx| st.get(idx).copied())
                .map(|origin| describe_origin_with_local(origin, locals))
                .unwrap_or_else(|| "<missing>".to_string());
            let index = st
                .last()
                .copied()
                .map(|origin| describe_origin_with_local(origin, locals))
                .unwrap_or_else(|| "<missing>".to_string());
            format!("block_receiver={receiver} block_index={index} block_depth={n}")
        })
        .unwrap_or_else(|| "block_stack=<unavailable>".to_string());
    let expr_top = expr_stack
        .as_ref()
        .map(|st| {
            let n = st.len();
            let receiver = n
                .checked_sub(2)
                .and_then(|idx| st.get(idx))
                .map(|expr| describe_expr_origin_with_locals(expr, locals))
                .unwrap_or_else(|| "<missing>".to_string());
            let index = st
                .last()
                .map(|expr| describe_expr_origin_with_locals(expr, locals))
                .unwrap_or_else(|| "<missing>".to_string());
            format!("expr_receiver={receiver} expr_index={index} expr_depth={n}")
        })
        .unwrap_or_else(|| "expr_stack=<unavailable>".to_string());
    let next_op = bc
        .get(pc_after_getindex)
        .and_then(|byte| op_from_byte(*byte))
        .map(|op| format!("{op:?}"))
        .unwrap_or_else(|| "<eof-or-unknown>".to_string());
    let recent_ops = recent_ops_with_locals(out, locals);
    Some(format!(
        " primitive-string-index-candidate {{{block_top}; {expr_top}; next_op={next_op}; recent_ops=[{recent_ops}]; old_object_lane=not-used}}"
    ))
}

pub(super) fn describe_constant_name(constants: &ConstantsPool, idx: u16) -> String {
    match constants.get(idx) {
        Some(Constant::String(s)) => format!("{s:?}"),
        Some(other) => format!("{other:?}"),
        None => format!("<missing const {idx}>"),
    }
}

pub(super) fn describe_constant_value(value: &Constant) -> String {
    match value {
        Constant::Number(n) => format!("Number({n})"),
        Constant::BigInt(s) => format!("BigInt({s})"),
        Constant::String(s) => format!("String({s:?})"),
        Constant::WtfString(units) => {
            format!("WtfString({:?})", String::from_utf16_lossy(units))
        }
        Constant::Regex { body, flags } => format!("Regex(/{body}/{flags})"),
        Constant::Function(proto) => format!("Function({})", proto.display_name),
        Constant::LazyFunction(_) => "LazyFunction".to_string(),
    }
}

pub(super) fn describe_script_global_var_aliases(locals: &[LocalDescriptor]) -> String {
    let aliases: Vec<String> = locals
        .iter()
        .enumerate()
        .filter(|(_, desc)| desc.script_global_var && desc.depth == 0)
        .map(|(slot, desc)| format!("{slot}:{}", desc.name))
        .collect();
    if aliases.is_empty() {
        "<none>".to_string()
    } else {
        aliases.join(",")
    }
}

pub(super) fn emit_spectral_direct_call_result_receiver_stack_domain_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) {
    if !env_flag_truthy("CRUFT_LEJIT_SPECTRAL_DIRECT_CALL_RESULT_RECEIVER_STACK_PROBE") {
        return;
    }
    let mut emitted = false;
    let name = |slot: u16| {
        locals
            .get(usize::from(slot))
            .map(|local| local.name.as_str())
            .unwrap_or("<missing>")
    };
    for site_index in 0..parsed.len() {
        let (pc, ParsedOp::GetIndexOnObject) = parsed[site_index] else {
            continue;
        };
        let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
            continue;
        };
        let n = stack.len();
        if n < 2 {
            continue;
        }
        let receiver = &stack[n - 2];
        let index = &stack[n - 1];
        let Origin::DirectCallResult { arity, callee_slot } = receiver.origin else {
            continue;
        };
        emitted = true;
        let index_slot = index.locals.last().copied();
        eprintln!(
            "[lejit-compiled-call-result-receiver-stack-domain] site_index={site_index} pc={pc} receiver_origin=direct-call-result arity={arity} callee_slot={callee_slot}:{} index_slot={} status=observed receiver_identity_cell=false receiver_array_fact=false execute=false next=P-LEJIT-SPECTRAL-GENERATED-CALL-RESULT-INDEXED-READ-CONTRACT-2026-08-30",
            name(callee_slot),
            index_slot
                .map(|slot| format!("{slot}:{}", name(slot)))
                .unwrap_or_else(|| "none".to_string())
        );
    }
    if !emitted {
        for site_index in 0..parsed.len() {
            let (pc, ParsedOp::GetIndexOnObject) = parsed[site_index] else {
                continue;
            };
            let window_start = site_index.saturating_sub(10);
            let call_like = parsed[window_start..site_index]
                .iter()
                .enumerate()
                .filter_map(|(offset, (op_pc, op))| {
                    let parse_index = window_start + offset;
                    let label = scanner_codeunit_pair_probe_op_label(*op, locals);
                    if label.contains("Call") || label.contains("call") {
                        Some(format!("{parse_index}:{op_pc}:{label}"))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            if call_like.is_empty() {
                continue;
            }
            let window_end = (site_index + 8).min(parsed.len().saturating_sub(1));
            let window = parsed[window_start..=window_end]
                .iter()
                .enumerate()
                .map(|(offset, (op_pc, op))| {
                    let parse_index = window_start + offset;
                    format!(
                        "{parse_index}:{op_pc}:{}",
                        scanner_codeunit_pair_probe_op_label(*op, locals)
                    )
                })
                .collect::<Vec<_>>()
                .join(" | ");
            eprintln!(
                "[lejit-compiled-call-result-receiver-stack-domain] site_index={site_index} pc={pc} receiver_origin=not-direct-call-result nearby_call_ops=[{}] window=[{}] status=observed-alternate-topology execute=false next=P-LEJIT-SPECTRAL-BYTECODE-TO-PARSED-CALL-RESULT-RECEIVER-TOPOLOGY-2026-08-30",
                call_like.join(","),
                window
            );
            emitted = true;
        }
    }
    if !emitted {
        eprintln!(
            "[lejit-compiled-call-result-receiver-stack-domain] sites=0 execute=false next=route-away-or-broaden-compiled-receiver-probe"
        );
    }
}

pub(super) fn emit_spectral_call_read_mul_fusion_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    direct_call_leafs: &[DirectCallLeafSpec],
) {
    if !env_flag_truthy("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSION_PROBE") {
        return;
    }
    let sites = spectral_call_read_mul_fusion_sites(parsed, direct_call_leafs);
    if sites.is_empty() {
        eprintln!(
            "[lejit-spectral-call-read-mul-fusion-probe] sites=0 execute=false next=derive-shape-or-route-away"
        );
        return;
    }
    for (
        pc,
        _read_resume_pc,
        callee_slot,
        leaf,
        row_slot,
        arg1_slot,
        receiver_slot,
        read_index_slot,
        acc_slot,
    ) in sites
    {
        let name = |slot: u16| {
            locals
                .get(usize::from(slot))
                .map(|local| local.name.as_str())
                .unwrap_or("<missing>")
        };
        eprintln!(
            "[lejit-spectral-call-read-mul-fusion-probe] pc={pc} callee_slot={callee_slot}:{} leaf={leaf:?} row_slot={row_slot}:{} arg1_slot={arg1_slot}:{} receiver_slot={receiver_slot}:{} read_index_slot={read_index_slot}:{} accumulator_slot={acc_slot}:{} status=observed lowering=probe-only execute=false first_missing=direct-call-live-admission next=P-LEJIT-SPECTRAL-DIRECT-CALL-LIVE-OBSERVABILITY-AND-ADMISSION-2026-08-28",
            name(callee_slot),
            name(row_slot),
            name(arg1_slot),
            name(receiver_slot),
            name(read_index_slot),
            name(acc_slot)
        );
    }
}

pub(super) fn emit_spectral_call_read_mul_fusion_rewrite_probe(
    candidate_sites_before_rewrite: usize,
    parsed: &[(usize, ParsedOp)],
) {
    if !env_flag_truthy("CRUFT_LEJIT_SPECTRAL_CALL_READ_MUL_FUSION_PROBE") {
        return;
    }
    let fused_ops_after_rewrite = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::SpectralCallReadMulAccumulate { .. }))
        .count();
    let lowering_enabled = spectral_call_read_mul_fused_lowering_enabled();
    let status = if !lowering_enabled {
        "probe-only"
    } else if candidate_sites_before_rewrite == fused_ops_after_rewrite {
        "rewritten"
    } else {
        "partial-or-missed"
    };
    eprintln!(
        "[lejit-spectral-call-read-mul-fusion-rewrite-probe] candidate_sites_before_rewrite={candidate_sites_before_rewrite} fused_ops_after_rewrite={fused_ops_after_rewrite} lowering_enabled={lowering_enabled} status={status} execute={lowering_enabled} next=attribute-generated-fusion-collapse"
    );
}

pub(super) fn emit_osr_generated_body_helper_density_summary(
    proto: &FunctionProto,
    parsed: &[(usize, ParsedOp)],
) {
    if !env_flag_truthy("CRUFT_LEJIT_OSR_BODY_HELPER_DENSITY_SUMMARY") {
        return;
    }
    if !proto.display_name.starts_with("<osr-loop@") {
        return;
    }

    let mut object_getprops = 0usize;
    let mut truthy_getprops = 0usize;
    let mut string_getprops = 0usize;
    let mut ic_property_gets = 0usize;
    let mut ic_method_calls = 0usize;
    let mut object_method_calls = 0usize;
    let mut direct_leaf_calls = 0usize;
    let mut stable_callee_preloads = 0usize;
    let mut stable_object_upvalue_preloads = 0usize;
    let mut stable_numeric_upvalue_preloads = 0usize;
    let mut stable_string_upvalue_preloads = 0usize;
    let mut bitwise_ops = 0usize;
    let mut side_effect_deopt_edges = 0usize;
    let mut cold_throw_deopts = 0usize;
    let mut prop_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut method_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut ic_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut leaf_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut residual_sites = Vec::new();

    let prop_name = |prop_idx: u16| -> String {
        proto
            .constants
            .get(prop_idx)
            .map(|constant| match constant {
                Constant::String(value) => value.clone(),
                other => format!("{other:?}"),
            })
            .unwrap_or_else(|| format!("#{prop_idx}"))
    };

    for (pc, op) in parsed {
        match op {
            ParsedOp::GetPropOnObject(prop_idx) => {
                object_getprops += 1;
                let prop = prop_name(*prop_idx);
                *prop_counts.entry(prop.clone()).or_default() += 1;
                residual_sites.push(format!("{pc}:getprop-object:{prop}"));
            }
            ParsedOp::GetPropTruthyOnObject(prop_idx) => {
                truthy_getprops += 1;
                let prop = prop_name(*prop_idx);
                *prop_counts.entry(format!("{prop}:truthy")).or_default() += 1;
                residual_sites.push(format!("{pc}:getprop-truthy:{prop}"));
            }
            ParsedOp::GetPropStringOnObject(prop_idx) => {
                string_getprops += 1;
                let prop = prop_name(*prop_idx);
                *prop_counts.entry(format!("{prop}:string")).or_default() += 1;
                residual_sites.push(format!("{pc}:getprop-string:{prop}"));
            }
            ParsedOp::IcPropertyGet(idx) => {
                ic_property_gets += 1;
                if let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) {
                    let key = entry.key;
                    *ic_counts.entry(format!("get:{key}")).or_default() += 1;
                    residual_sites.push(format!("{pc}:ic-get:{key}"));
                }
            }
            ParsedOp::IcMethodCall(idx) => {
                ic_method_calls += 1;
                if let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) {
                    let key = entry.key;
                    *ic_counts.entry(format!("call:{key}")).or_default() += 1;
                    residual_sites.push(format!("{pc}:ic-call:{key}"));
                }
            }
            ParsedOp::CallObjectMethod0Void { prop_idx }
            | ParsedOp::CallObjectMethod0NumRet { prop_idx }
            | ParsedOp::CallObjectMethod1MixedVoid { prop_idx }
            | ParsedOp::CallObjectMethod1MixedNumRet { prop_idx }
            | ParsedOp::CallObjectMethod1MixedString { prop_idx }
            | ParsedOp::CallObjectMethod1MixedBool { prop_idx }
            | ParsedOp::CallObjectMethod1MixedObjRet { prop_idx }
            | ParsedOp::CallObjectMethod1ObjBool { prop_idx }
            | ParsedOp::CallObjectMethod2MixedVoid { prop_idx }
            | ParsedOp::CallObjectMethod2MixedBool { prop_idx }
            | ParsedOp::CallObjectMethod2MixedObjRet { prop_idx } => {
                object_method_calls += 1;
                let prop = prop_name(*prop_idx);
                *method_counts.entry(prop.clone()).or_default() += 1;
                residual_sites.push(format!("{pc}:call-object-method:{prop}"));
                side_effect_deopt_edges += 1;
            }
            ParsedOp::CallDirectLeaf { leaf, .. }
            | ParsedOp::CallDirectLeafConstI32 { leaf, .. }
            | ParsedOp::CallDirectLeaf2 { leaf, .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { leaf, .. }
            | ParsedOp::FunctionCallDirectLeaf { leaf, .. }
            | ParsedOp::CallDirectLeaf3 { leaf, .. } => {
                direct_leaf_calls += 1;
                *leaf_counts.entry(format!("{leaf:?}")).or_default() += 1;
            }
            ParsedOp::StableCalleePreload { .. } => stable_callee_preloads += 1,
            ParsedOp::StableObjectUpvaluePreload { .. } => stable_object_upvalue_preloads += 1,
            ParsedOp::StableNumericUpvaluePreload { .. } => stable_numeric_upvalue_preloads += 1,
            ParsedOp::StableStringUpvaluePreload { .. } => stable_string_upvalue_preloads += 1,
            ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::BitNot => bitwise_ops += 1,
            ParsedOp::ColdThrowDeopt { .. } => cold_throw_deopts += 1,
            _ => {}
        }
    }
    let runtime_helper_deopt_edges =
        object_getprops + truthy_getprops + string_getprops + ic_property_gets + ic_method_calls;

    eprintln!(
        "[osr-body-helper-density-summary] proto={} parsed_ops={} object_getprops={} truthy_getprops={} string_getprops={} ic_property_gets={} ic_method_calls={} object_method_calls={} direct_leaf_calls={} stable_callee_preloads={} stable_object_upvalue_preloads={} stable_numeric_upvalue_preloads={} stable_string_upvalue_preloads={} bitwise_ops={} runtime_helper_deopt_edges={} side_effect_deopt_edges={} cold_throw_deopts={} props={:?} methods={:?} ics={:?} leaves={:?} residual_sites={:?}",
        proto.display_name,
        parsed.len(),
        object_getprops,
        truthy_getprops,
        string_getprops,
        ic_property_gets,
        ic_method_calls,
        object_method_calls,
        direct_leaf_calls,
        stable_callee_preloads,
        stable_object_upvalue_preloads,
        stable_numeric_upvalue_preloads,
        stable_string_upvalue_preloads,
        bitwise_ops,
        runtime_helper_deopt_edges,
        side_effect_deopt_edges,
        cold_throw_deopts,
        prop_counts,
        method_counts,
        ic_counts,
        leaf_counts,
        residual_sites
    );
}

pub(super) fn trace_primitive_string_index_mouth(
    op_pc: usize,
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !env_flag_truthy("CRUFT_LEJIT_PRIMITIVE_STRING_INDEX_TRACE") {
        return;
    }

    let block_stack = simulate_block_stack(parsed).unwrap_or_default();
    let expr_stack = simulate_expr_stack(parsed).unwrap_or_default();
    let origin_receiver = block_stack.get(block_stack.len().saturating_sub(2));
    let expr_receiver = expr_stack.get(expr_stack.len().saturating_sub(2));
    let expr_index = expr_stack.last();
    let receiver_slots = expr_receiver
        .map(|expr| expr.locals.clone())
        .unwrap_or_default();
    let index_slots = expr_index
        .map(|expr| expr.locals.clone())
        .unwrap_or_default();
    let receiver_names: Vec<String> = receiver_slots
        .iter()
        .map(|slot| {
            let name = locals
                .get(usize::from(*slot))
                .map(|local| local.name.as_str())
                .unwrap_or("<unknown-local>");
            format!("{slot}:{name}")
        })
        .collect();
    let index_names: Vec<String> = index_slots
        .iter()
        .map(|slot| {
            let name = locals
                .get(usize::from(*slot))
                .map(|local| local.name.as_str())
                .unwrap_or("<unknown-local>");
            format!("{slot}:{name}")
        })
        .collect();
    let consumer = parsed
        .last()
        .map(|(pc, op)| format!("prev_pc={pc} prev_op={op:?}"))
        .unwrap_or_else(|| "prev=<none>".to_string());
    let recent_ops: Vec<String> = parsed
        .iter()
        .rev()
        .take(8)
        .rev()
        .map(|(pc, op)| format!("{pc}:{op:?}"))
        .collect();
    let immediate_index_slot = match parsed.last().map(|(_, op)| *op) {
        Some(ParsedOp::LoadLocal(slot)) => Some(slot),
        _ => None,
    };
    let nearby_receiver_slot = immediate_index_slot.and_then(|index_slot| {
        parsed.iter().rev().skip(1).find_map(|(_, op)| match *op {
            ParsedOp::LoadLocal(slot) if slot != index_slot => Some(slot),
            _ => None,
        })
    });
    let nearby_receiver_name = nearby_receiver_slot
        .and_then(|slot| {
            locals
                .get(usize::from(slot))
                .map(|local| format!("{slot}:{}", local.name))
        })
        .unwrap_or_else(|| "<none>".to_string());
    let cross_block_candidate = primitive_string_index_cross_block_candidate(parsed);
    let admission_gap = primitive_string_index_admission_gap(parsed);

    eprintln!(
        "[primitive-string-index-mouth] pc={op_pc} origin_receiver={origin_receiver:?} receiver_locals={receiver_names:?} index_locals={index_names:?} immediate_index_slot={immediate_index_slot:?} nearby_receiver={nearby_receiver_name} cross_block_candidate={cross_block_candidate:?} admission_gap={admission_gap:?} index_integer_rooted={} index_string_mod_length={:?} consumer={} recent_ops={recent_ops:?} object_string_lane=false",
        expr_index
            .map(|expr| expr.integer_rooted)
            .unwrap_or(false),
        expr_index.and_then(|expr| expr.string_mod_length_index),
        consumer
    );
}

pub(super) fn emit_generated_body_shape_summary(
    name: &str,
    proto: &FunctionProto,
    parsed: &[(usize, ParsedOp)],
    ir_dump: &str,
    deopt_sites: &[crate::deopt::DeoptSite],
    direct_object_field_rmw_segments_for_lowering: &[DirectObjectFieldRmwSegment],
    object_getprop_deopt_site_ids: &[i64],
) {
    if env_flag_truthy("CRUFT_LEJIT_GENERATED_BODY_SHAPE_SUMMARY")
        && ((proto.params == 1 && (200..=260).contains(&proto.bytecode.len()))
            || proto.display_name.starts_with("<osr-loop@")
            || !sideeffect_setprop_continuation_candidate_sites(&parsed).is_empty())
    {
        let block_count = ir_dump
            .lines()
            .filter(|line| line.trim_start().starts_with("block"))
            .count();
        let call_count = ir_dump.matches("call ").count();
        let jump_count = ir_dump.matches("jump ").count();
        let brif_count = ir_dump.matches("brif ").count();
        let br_table_count = ir_dump.matches("br_table ").count();
        let load_count = ir_dump.matches("load.").count();
        let store_count = ir_dump.matches("store.").count();
        let icmp_count = ir_dump.matches("icmp ").count();
        let fcmp_count = ir_dump.matches("fcmp ").count();
        let deopt_trip_count = ir_dump.matches("deopt_trip").count();
        let getprop_helper_count = ir_dump.matches("jit_getprop").count();
        let setprop_helper_count = ir_dump.matches("jit_setprop").count();
        let call_method_helper_count = ir_dump.matches("jit_call_object_method").count();
        let call_direct_helper_count = ir_dump.matches("jit_call_direct").count();
        let runtime_helper_count = ir_dump.matches("runtime_").count();
        let mut block_instruction_counts = Vec::new();
        let mut current_block_instruction_count: Option<usize> = None;
        for line in ir_dump.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("block") {
                if let Some(count) = current_block_instruction_count.replace(0) {
                    block_instruction_counts.push(count);
                }
                continue;
            }
            if let Some(count) = current_block_instruction_count.as_mut() {
                let is_instruction = !trimmed.is_empty()
                    && !trimmed.starts_with(';')
                    && !trimmed.starts_with('}')
                    && !trimmed.starts_with("function ")
                    && !trimmed.starts_with("ebb");
                if is_instruction {
                    *count += 1;
                }
            }
        }
        if let Some(count) = current_block_instruction_count {
            block_instruction_counts.push(count);
        }
        let empty_blocks = block_instruction_counts
            .iter()
            .filter(|&&count| count == 0)
            .count();
        let one_instruction_blocks = block_instruction_counts
            .iter()
            .filter(|&&count| count == 1)
            .count();
        let two_or_three_instruction_blocks = block_instruction_counts
            .iter()
            .filter(|&&count| (2..=3).contains(&count))
            .count();
        let max_block_instructions = block_instruction_counts.iter().copied().max().unwrap_or(0);
        let mut deopt_reason_counts = std::collections::BTreeMap::<String, usize>::new();
        let mut deopt_resume_pcs = Vec::new();
        let mut max_deopt_live_locals = 0usize;
        let mut max_deopt_stack_depth = 0u8;
        for site in deopt_sites {
            *deopt_reason_counts
                .entry(format!("{:?}", site.reason))
                .or_default() += 1;
            deopt_resume_pcs.push(site.resume_pc);
            max_deopt_live_locals = max_deopt_live_locals.max(site.live_locals.len());
            max_deopt_stack_depth = max_deopt_stack_depth.max(site.stack_depth);
        }
        deopt_resume_pcs.sort_unstable();
        deopt_resume_pcs.dedup();
        let deopt_reason_summary = deopt_reason_counts
            .iter()
            .map(|(reason, count)| format!("{reason}:{count}"))
            .collect::<Vec<_>>()
            .join("|");
        let deopt_resume_summary = deopt_resume_pcs
            .iter()
            .map(|pc| pc.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let parsed_context_for_pc = |pc: u32| -> String {
            let pc = pc as usize;
            let index = parsed
                .iter()
                .position(|(op_pc, _)| *op_pc == pc)
                .or_else(|| parsed.iter().position(|(op_pc, _)| *op_pc > pc))
                .unwrap_or(parsed.len().saturating_sub(1));
            let start = index.saturating_sub(3);
            let end = (index + 4).min(parsed.len());
            parsed[start..end]
                .iter()
                .map(|(op_pc, op)| format!("{op_pc}:{op:?}"))
                .collect::<Vec<_>>()
                .join("|")
        };
        let deopt_context_summary = deopt_sites
            .iter()
            .enumerate()
            .map(|(index, site)| {
                let owner_pc = match site.reason {
                    crate::deopt::DeoptReason::SideEffectCallError { call_pc } => call_pc,
                    _ => site.resume_pc,
                };
                format!(
                    "#{index}:reason={:?}:resume_pc={}:owner_pc={}:context=[{}]",
                    site.reason,
                    site.resume_pc,
                    owner_pc,
                    parsed_context_for_pc(owner_pc)
                )
            })
            .collect::<Vec<_>>()
            .join(" || ");
        let postwrite_deopt_publication =
            direct_object_field_rmw_post_write_deopt_site_publication_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let postwrite_branch_consumption =
            direct_object_field_rmw_post_write_generated_branch_consumption_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let postwrite_executable_table =
            direct_object_field_rmw_post_write_executable_deopt_table_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let postwrite_trip_lanes =
            direct_object_field_rmw_post_write_trip_helper_lane_consumption_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let postwrite_status_lattice =
            direct_object_field_rmw_post_write_status_lattice_requirement_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let postwrite_status_branch =
            direct_object_field_rmw_post_write_status_branch_consumption_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let postwrite_full_resume =
            direct_object_field_rmw_post_write_full_resume_state_contract_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
                proto.locals.len(),
            );
        let postwrite_getprop_number_payload =
            direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
                proto.locals.len(),
            );
        let postwrite_getprop_number_consumer =
            direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract_summary(
                &parsed,
                &direct_object_field_rmw_segments_for_lowering,
            );
        let getprop_local_update_continuation =
            direct_object_field_rmw_getprop_local_update_continuation_contract_summary(
                &parsed,
                &deopt_sites,
            );
        let getprop_local_update_site_payload =
            direct_object_field_rmw_getprop_local_update_site_payload_contract_summary(
                &parsed,
                &deopt_sites,
            );
        let sideeffect_setprop_continuation =
            sideeffect_setprop_continuation_contract_summary(&parsed, &deopt_sites);
        let helper67_truthy_chain =
            helper67_truthy_chain_payload_contract_summary(&parsed, &deopt_sites);
        let helper67_truthy_generated_consumer =
            helper67_truthy_chain_generated_consumer_coverage_summary(
                &parsed,
                &deopt_sites,
                proto.locals.len(),
                &object_getprop_deopt_site_ids,
                env_flag_truthy("CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_CONSUMER"),
            );
        let pc0_runtime_helper_result_publication =
            pc0_runtime_helper_direct_continuation_result_local_publication_contract_summary(
                proto,
                &deopt_sites,
            );
        let sideeffect_call_direct_loop_storeback_gap =
            sideeffect_call_direct_loop_storeback_gap_summary(&parsed, &deopt_sites, store_count);
        let skip_comment_method0_void_continuation =
            skip_comment_method0_void_continuation_contract_summary(&parsed, &deopt_sites);
        eprintln!(
            "[lejit-generated-body-shape-summary] name=\"{}\" params={} bytecode_len={} locals={} upvalues={} constants={} deopt_sites={} blocks={} calls={} jumps={} brif={} br_table={} loads={} stores={} icmp={} fcmp={} deopt_trips={} jit_getprop={} jit_setprop={} jit_call_object_method={} jit_call_direct={} runtime_helpers={} empty_blocks={} one_instruction_blocks={} two_or_three_instruction_blocks={} max_block_instructions={} deopt_reasons=\"{}\" deopt_resume_pcs=\"{}\" max_deopt_live_locals={} max_deopt_stack_depth={} deopt_contexts=\"{}\" postwrite_deopt_publication=\"{}\" postwrite_branch_consumption=\"{}\" postwrite_executable_table=\"{}\" postwrite_trip_lanes=\"{}\" postwrite_status_lattice=\"{}\" postwrite_status_branch=\"{}\" postwrite_full_resume=\"{}\" postwrite_getprop_number_payload=\"{}\" postwrite_getprop_number_consumer=\"{}\" getprop_local_update_continuation=\"{}\" getprop_local_update_site_payload=\"{}\" sideeffect_setprop_continuation=\"{}\" helper67_truthy_chain=\"{}\" helper67_truthy_generated_consumer=\"{}\" pc0_runtime_helper_result_publication=\"{}\" sideeffect_call_direct_loop_storeback_gap=\"{}\" skip_comment_method0_void_continuation=\"{}\" next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-RUNTIME-HELPER-DIRECT-CONTINUATION-RESULT-LOCAL-PUBLICATION-2026-09-16",
            name.replace('"', "'"),
            proto.params,
            proto.bytecode.len(),
            proto.locals.len(),
            proto.upvalues.len(),
            proto.constants.len(),
            deopt_sites.len(),
            block_count,
            call_count,
            jump_count,
            brif_count,
            br_table_count,
            load_count,
            store_count,
            icmp_count,
            fcmp_count,
            deopt_trip_count,
            getprop_helper_count,
            setprop_helper_count,
            call_method_helper_count,
            call_direct_helper_count,
            runtime_helper_count,
            empty_blocks,
            one_instruction_blocks,
            two_or_three_instruction_blocks,
            max_block_instructions,
            deopt_reason_summary,
            deopt_resume_summary,
            max_deopt_live_locals,
            max_deopt_stack_depth,
            deopt_context_summary.replace('"', "'"),
            postwrite_deopt_publication.replace('"', "'"),
            postwrite_branch_consumption.replace('"', "'"),
            postwrite_executable_table.replace('"', "'"),
            postwrite_trip_lanes.replace('"', "'"),
            postwrite_status_lattice.replace('"', "'"),
            postwrite_status_branch.replace('"', "'"),
            postwrite_full_resume.replace('"', "'"),
            postwrite_getprop_number_payload.replace('"', "'"),
            postwrite_getprop_number_consumer.replace('"', "'"),
            getprop_local_update_continuation.replace('"', "'"),
            getprop_local_update_site_payload.replace('"', "'"),
            sideeffect_setprop_continuation.replace('"', "'"),
            helper67_truthy_chain.replace('"', "'"),
            helper67_truthy_generated_consumer.replace('"', "'"),
            pc0_runtime_helper_result_publication.replace('"', "'"),
            sideeffect_call_direct_loop_storeback_gap.replace('"', "'"),
            skip_comment_method0_void_continuation.replace('"', "'")
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_post_declaration_diagnostics_and_verify(
    name: &str,
    proto: &FunctionProto,
    parsed: &[(usize, ParsedOp)],
    ir_dump: &str,
    deopt_sites: &[crate::deopt::DeoptSite],
    direct_object_field_rmw_segments_for_lowering: &[DirectObjectFieldRmwSegment],
    object_getprop_deopt_site_ids: &[i64],
    ctx: &mut cranelift_codegen::Context,
    module: &cranelift_jit::JITModule,
    osr_scalar_single_return_slot_present: bool,
) -> Result<bool, String> {
    emit_generated_body_shape_summary(
        name,
        proto,
        parsed,
        ir_dump,
        deopt_sites,
        direct_object_field_rmw_segments_for_lowering,
        object_getprop_deopt_site_ids,
    );
    handle_jit_dump_and_verify_probes(
        name,
        ir_dump,
        ctx,
        module,
        osr_scalar_single_return_slot_present,
    )
}
