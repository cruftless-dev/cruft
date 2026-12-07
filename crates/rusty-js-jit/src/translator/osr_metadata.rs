use super::admission_parse::{
    entry_initialized_local_slots, parsed_op_reads_indexed_heap,
    remove_entry_initialized_receiver_guard_slots,
};
use super::admission_rewrite::{
    arithmetic_operand_number_slots, array_push1_num_poststate_element_count,
    array_push1_num_pushed_value_slot, array_push1_num_receiver_slot,
    array_push1_num_return_call_pc, array_push1_num_return_slot,
    array_push1_obj_effect_consumer_candidate_count, array_push1_obj_receiver_slot,
    array_push1_obj_result_transport_consumer_count, array_push1_obj_static_init_prop_count,
    array_push_ic_loop_composition_candidate,
    borrowed_string_result_direct_charcode_receiver_slots_for_metadata, constant_string_is,
    factory_object_push_counted_prefix_deopt_route_contract,
    factory_object_push_generated_status_branch_deopt_trip_consumer_contract,
    fresh_array_push_indexed_read_numeric_domain_sites,
    getindex_result_feeds_assigned_local_string_charcode_receiver,
    getindex_result_feeds_borrowed_string_direct_charcode_receiver,
    getprop_result_flows_to_entry_this_constructor_field_store,
    getprop_result_flows_to_object_equality_compare, getprop_result_flows_to_object_method_call,
    getprop_result_flows_to_stored_forof_fastnext_method, hoistable_string_charcode_receiver_slots,
    host_method2_string_len_owned_result_receiver_slots_for_domain,
    host_method2_string_len_receiver_slots_for_guard_exemption, ic_property_get_is,
    object_field_rmw_descriptor_facts, osr_livein_numeric_consts_for, osr_snapshot_live_slots_for,
    osr_snapshot_live_slots_policy_only_arguments_narrowed, osr_storeback_slots_for,
    parsed_written_slots, postinc_temp_storeback_exclusions, primitive_string_index_receiver_slots,
    property_get_receiver_slot, pure_numeric_scalar_osr_storeback_slots_for,
    regexp_match_length_consumers, remove_substr_length_carrier_slots,
    scalar_osr_i64_payload_enabled, scalar_osr_payload_slots_for,
    scalar_storeback_contract_storeback_slots, side_effecting_array_method_call_count,
    slot_is_numeric_stable, slot_is_object_value_stable, slot_numeric_stability_refusal_summary,
    string_charcode_inbounds_sites, string_charcode_length_bound_index_slots,
    string_charcode_receiver_is_owned_string_result, string_charcode_result_storeback_exclusions,
    string_charcode_write_only_setindex_osr_ready, string_constant_assigned_slots,
    string_direct_charcode_receiver_slots_for_metadata, substr_length_carrier_slots,
    write_only_setindex_dense_append_growth_osr_ready, RegexpMatchLengthConsumer,
};
use super::admission_rewrite::{
    osr_backward_livein_slots_at_targets, osr_changed_live_slots_at_targets,
};
use super::admission_sim::{simulate_block_stack, simulate_expr_stack};
use super::admission_types::{Origin, ParsedOp};
use super::affine_proofs::affine_exclusive_upper_bound_for_slot;
use super::aria_contracts::aria_callsite_direct_entry_contracts;
use super::deopt_lowering::{
    buildstring_resume_mode_deopt_table_ready, canonicalize_deopt_site_resume_pcs_to_bytecode,
};
use super::diagnostics::emit_packed_read_publication_shape_trace;
use super::direct_call_continuations::direct_call_packed_sum_receiver_slots;
use super::direct_call_facts::{
    captured_lcg_seed_local_storeback_slots, direct_call_leaf_may_deopt,
    AriaCallsiteDirectEntryContract, DeoptLocalRepresentation, DirectCallLeaf, DirectCallLeafSpec,
    ObjectFieldRmwDeoptDomainMap, ObjectFieldRmwDescriptorFact, ObjectFieldRmwOwnSegmentFact,
    OsrScalarReturnContract, OsrScalarStorebackContract, StableCalleePreloadSpec,
    TaggedNormalReturnTlsRequirements,
};
use super::direct_call_facts::{
    site135_packed_read_deopt_domain_maps, SafeIntOverflowDeoptDomainMap,
    Site135PackedReadDeoptDomainMap,
};
use super::domain::{LocalDomain, MixedDomainSlots, OsrLiveInNumericConst};
use super::indexed_write_resume::paired_indexed_write_resume_evidence;
use super::masked_accumulator::masked_accumulator_u30_guards;
use super::method_bridges::buffer_numeric_read_method_bridge_symbol;
use super::object_rmw_contracts::{
    forof_fastnext_status_deopt_resume_mode_ready, object_field_rmw_deopt_domain_maps,
    object_field_rmw_own_segment_fact_count, object_field_rmw_own_segment_facts,
    parser_state_getprop_resume_domain_maps,
    stable_object_upvalue_generic_boundary_resume_maps_ready, DirectObjectFieldRmwSegment,
    IndexedPostWriteResumeEvidence, MaskedAccumulatorU30Guard, MonomorphicPropertyReadCandidate,
    PackedReadAffineIndexGroup, PackedReadAffineIndexSite, PackedReadAffineLoopBoundProof,
    PackedReadAffineUpperBound, PackedReadBoundedIndexSite, PackedReadMaskedIndexBoundRequirement,
    SpectralPairLengthFactRequirement,
};
use super::packed_read::{
    frame_array_packed_metadata_receiver_slots, packed_read_affine_index_groups,
    packed_read_affine_index_sites_with_spectral_pair,
    packed_read_affine_loop_bound_proofs_with_spectral_pair,
    packed_read_bounded_index_sites_with_spectral_pair, packed_read_elision_site_indices,
    packed_read_elision_site_indices_with_spectral_pair,
    packed_read_elision_slots_with_spectral_pair, packed_read_i64_reduction_receiver_slots,
    packed_read_masked_index_bound_requirements, packed_read_masked_index_guard_candidate_sites,
    site135_read_edge_admission_site_indices,
};
use super::policy::{
    cruft_env_var, env_flag_enabled_by_default, env_flag_truthy, loop_suffix_probe_enabled,
    straight_line_publication_probe_enabled,
};
use super::scanner_continuations::{
    identifier_boolean_continuation_contract, scanner_predicate_materialized_slots,
    scanner_word_charcode_count_hash_generic_safe, scanner_word_charcode_count_hash_generic_slots,
};
use super::typed_array_classifiers::{
    typed_array_byte_xor_setindex_storeback_shape_probe,
    typed_array_void_completion_setindex_osr_ready, typed_array_write_only_setindex_osr_ready,
    write_only_setindex_constant_overwrite_osr_ready,
};
use rusty_js_bytecode::compiler::LocalDescriptor;
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IcSiteKind {
    GetPropOnObject,
    SetPropOnObject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IcSiteDescriptor {
    pub site_id: crate::stub_aarch64::ICSiteId,
    pub parse_index: usize,
    pub pc: usize,
    pub kind: IcSiteKind,
    pub prop_idx: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypedArrayKindSpec {
    pub receiver_slot: u16,
    pub kind: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FannkuchActiveContinuationCandidate {
    pub site_pc: usize,
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub direct_payload_slots: Vec<u16>,
    pub object_slots: Vec<u16>,
    pub i64_slots: Vec<u16>,
    pub read_receiver_slot: u16,
    pub write_receiver_slot: u16,
    pub induction_slot: u16,
    pub bound_slot: u16,
    pub pre_tmp_slot: u16,
    pub post_tmp_slot: u16,
    pub read_index_offset: i32,
    pub write_index_offset: i32,
    pub storeback_slots: Vec<u16>,
    pub active_backedge_pc: usize,
    pub terminal_exit_pc: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DensePackedCountedRegionCandidate {
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub receiver_slots: Vec<u16>,
    pub scalar_slots: Vec<u16>,
    pub induction_slot: u16,
    pub bound_slot: u16,
    pub storeback_slots: Vec<u16>,
    pub active_backedge_pc: usize,
    pub terminal_exit_pc: usize,
    pub operation_shape: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DensePackedWholeBodyCandidate {
    pub entry_pc: usize,
    pub exit_pc: usize,
    pub receiver_slots: Vec<u16>,
    pub scalar_slots: Vec<u16>,
    pub required_region_shapes: Vec<&'static str>,
    pub operation_shape: &'static str,
}

pub(super) struct IcStringMetadataFacts {
    pub(super) ic_entry_used: Vec<bool>,
    pub(super) has_string_char_code_at_ic: bool,
    pub(super) string_direct_metadata_slots: Vec<u16>,
    pub(super) host_method2_string_len_receiver_slots: Vec<u16>,
    pub(super) has_string_direct_metadata: bool,
}

pub(super) struct PrimitiveStringFeatureFacts {
    pub(super) has_scanner_charcode_isdigit_pair: bool,
    pub(super) has_string_append_primitive_code_unit: bool,
    pub(super) string_append_direct_ascii_code_unit: bool,
    pub(super) has_string_append_primitive_ascii_ident_run: bool,
    pub(super) has_string_append_primitive_ascii_non_ident_gt32_run: bool,
    pub(super) has_string_fnv1a_update_owned_value: bool,
}

pub(super) struct OwnedStringCharcodeProbePolicyFacts {
    pub(super) has_owned_string_result_charcode: bool,
    pub(super) primitive_string_index_owned_result_direct_probe: bool,
    pub(super) css_site813_hash_unit_trace: bool,
    pub(super) css_site813_hash_store_trace: bool,
    pub(super) css_site813_charcode_gate_trace: bool,
    pub(super) css_site813_hash_store_trace_site: Option<(usize, u16)>,
}

pub(super) fn runtime_ic_bytecode_hash(bytecode: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytecode {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn string_direct_metadata_mixed_overlap_allowed(
    parsed: &[(usize, ParsedOp)],
    direct_metadata_slots: &[u16],
    slot: u16,
) -> bool {

    direct_metadata_slots.contains(&slot)
        && hoistable_string_charcode_receiver_slots(parsed).contains(&slot)
}

fn push_unique_sorted(v: &mut Vec<u16>, slot: u16) {
    if !v.contains(&slot) {
        v.push(slot);
        v.sort_unstable();
    }
}

pub(super) fn ic_string_metadata_facts(
    _bytecode: &[u8],
    parsed: &[(usize, ParsedOp)],
    scalar_storeback_string_payload_slots: Option<&[usize]>,
    mixed_domain_string_slots: &[u16],
) -> IcStringMetadataFacts {
    let mut ic_entry_used: Vec<bool> = vec![false; crate::ic_table::IC_TABLE.len()];
    for (_, op) in parsed {
        match op {
            ParsedOp::IcPropertyGet(i) | ParsedOp::IcMethodCall(i) => {
                ic_entry_used[*i as usize] = true;
            }
            _ => {}
        }
    }

    let has_string_char_code_at_ic = crate::ic_table::lookup_by_key("charCodeAt")
        .map(|idx| ic_entry_used[idx as usize])
        .unwrap_or(false);
    let direct_metadata_slots = string_direct_charcode_receiver_slots_for_metadata(parsed);
    let mut string_direct_metadata_slots = direct_metadata_slots.clone();
    if let Some(slots) = scalar_storeback_string_payload_slots {
        for &slot in slots {
            if let Ok(slot) = u16::try_from(slot) {
                push_unique_sorted(&mut string_direct_metadata_slots, slot);
            }
        }
    }
    string_direct_metadata_slots.retain(|slot| !mixed_domain_string_slots.contains(slot));
    for &slot in mixed_domain_string_slots {
        if string_direct_metadata_mixed_overlap_allowed(parsed, &direct_metadata_slots, slot) {
            push_unique_sorted(&mut string_direct_metadata_slots, slot);
        }
    }

    let host_method2_string_len_receiver_slots =
        host_method2_string_len_receiver_slots_for_guard_exemption(parsed);
    let has_map_substr_source_len_carrier = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::HostNativeMapSubstrKeyIncrement { .. }
                | ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. }
        )
    });
    let has_stack_owned_string_char_code_at_ic = crate::ic_table::lookup_by_key("charCodeAt")
        .is_some_and(|char_idx| {
            parsed.iter().enumerate().any(|(site, (_, op))| {
                matches!(op, ParsedOp::IcMethodCall(idx) if *idx == char_idx)
                    && string_charcode_receiver_is_owned_string_result(&parsed[..site])
            })
        });
    let has_string_direct_metadata = has_string_char_code_at_ic
        || !string_direct_metadata_slots.is_empty()
        || has_map_substr_source_len_carrier
        || has_stack_owned_string_char_code_at_ic;

    IcStringMetadataFacts {
        ic_entry_used,
        has_string_char_code_at_ic,
        string_direct_metadata_slots,
        host_method2_string_len_receiver_slots,
        has_string_direct_metadata,
    }
}

pub(super) fn monomorphic_property_read_metadata_overlap(
    candidate: Option<&MonomorphicPropertyReadCandidate>,
    string_direct_metadata_slots: &[u16],
    host_method2_string_len_receiver_slots: &[u16],
) -> bool {
    candidate.is_some_and(|candidate| {
        string_direct_metadata_slots.contains(&candidate.receiver_slot)
            || host_method2_string_len_receiver_slots.contains(&candidate.receiver_slot)
    })
}

pub(super) fn primitive_string_feature_facts(
    parsed: &[(usize, ParsedOp)],
    string_append_direct_ascii_code_unit_enabled: bool,
) -> PrimitiveStringFeatureFacts {
    let has_scanner_charcode_isdigit_pair = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::ScannerCharCodeIsDigitPair {
                producer_slot: _,
                consumer_slot: _
            }
        )
    });
    let has_string_append_primitive_code_unit = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StringAppendPrimitiveCodeUnit { .. }));
    let string_append_direct_ascii_code_unit =
        has_string_append_primitive_code_unit && string_append_direct_ascii_code_unit_enabled;
    let has_string_append_primitive_ascii_ident_run = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }));
    let has_string_append_primitive_ascii_non_ident_gt32_run = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run { .. }
        )
    });
    let has_string_fnv1a_update_owned_value = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StringFnv1aUpdateOwnedValue { .. }));

    PrimitiveStringFeatureFacts {
        has_scanner_charcode_isdigit_pair,
        has_string_append_primitive_code_unit,
        string_append_direct_ascii_code_unit,
        has_string_append_primitive_ascii_ident_run,
        has_string_append_primitive_ascii_non_ident_gt32_run,
        has_string_fnv1a_update_owned_value,
    }
}

pub(super) fn owned_string_charcode_probe_policy_facts(
    has_string_char_code_at_ic: bool,
    has_primitive_string_index_read: bool,
    assigned_local_receiver_meta_probe_enabled: bool,
    primitive_string_index_owned_result_direct_probe_enabled: bool,
    css_site813_hash_unit_trace: bool,
    css_site813_hash_store_trace: bool,
    css_site813_charcode_gate_trace: bool,
    css_site813_hash_store_trace_site: Option<(usize, u16)>,
) -> OwnedStringCharcodeProbePolicyFacts {
    let has_owned_string_result_charcode = (has_string_char_code_at_ic
        || has_primitive_string_index_read)
        && assigned_local_receiver_meta_probe_enabled;
    let primitive_string_index_owned_result_direct_probe =
        has_primitive_string_index_read && primitive_string_index_owned_result_direct_probe_enabled;

    OwnedStringCharcodeProbePolicyFacts {
        has_owned_string_result_charcode,
        primitive_string_index_owned_result_direct_probe,
        css_site813_hash_unit_trace,
        css_site813_hash_store_trace,
        css_site813_charcode_gate_trace,
        css_site813_hash_store_trace_site,
    }
}

pub(super) fn osr_value_number_slots(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_osr: bool,
    indexed_post_write_probe_setindex_site: Option<usize>,
) -> Result<Vec<u16>, String> {
    let mut value_number_slots: Vec<u16> = Vec::new();
    for i in 0..parsed.len() {
        let is_write = matches!(
            parsed[i].1,
            ParsedOp::SetPropOnObject(_) | ParsedOp::SetIndexOnObject
        );
        if is_write && i >= 1 {
            if let ParsedOp::LoadLocal(vslot) = parsed[i - 1].1 {
                let indexed_post_write_probe_site =
                    indexed_post_write_probe_setindex_site == Some(i);
                if !indexed_post_write_probe_site
                    && !slot_is_numeric_stable(parsed, vslot)
                    && !slot_is_object_value_stable(parsed, vslot)
                {
                    let stability = slot_numeric_stability_refusal_summary(parsed, vslot);
                    return Err(format!(
                            "SetProp/SetIndex value slot {vslot} not provably numeric (non-numeric store in body) {stability}"
                        ));
                }
                if slot_is_numeric_stable(parsed, vslot) {
                    push_unique_sorted(&mut value_number_slots, vslot);
                }
            }
        }
    }
    for slot in arithmetic_operand_number_slots(parsed) {
        push_unique_sorted(&mut value_number_slots, slot);
    }
    if mixed_domain_osr {
        let entry_initialized_slots = entry_initialized_local_slots(parsed);
        value_number_slots.retain(|slot| !entry_initialized_slots.contains(slot));
    }
    for carrier_slot in substr_length_carrier_slots(parsed) {
        value_number_slots.retain(|slot| *slot != carrier_slot);
    }
    Ok(value_number_slots)
}

pub(super) fn value_number_slots_for_publication(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_osr: bool,
    indexed_post_write_resume_probe: bool,
    indexed_post_write_pair_no_deopt: bool,
    indexed_post_write_resume_evidence: Option<&IndexedPostWriteResumeEvidence>,
) -> Result<Vec<u16>, String> {
    let indexed_post_write_probe_setindex_site = (indexed_post_write_resume_probe
        || indexed_post_write_pair_no_deopt)
        .then(|| indexed_post_write_resume_evidence.map(|evidence| evidence.setindex_site_index))
        .flatten();
    osr_value_number_slots(
        parsed,
        mixed_domain_osr,
        indexed_post_write_probe_setindex_site,
    )
}

pub(super) struct PostEmissionPublicationFacts {
    pub(super) getprop_receiver_slots: Vec<u16>,
    pub(super) value_number_slots: Vec<u16>,
    pub(super) packed_read_publication: OsrPackedReadPublicationFacts,
    pub(super) osr_publication_metadata: OsrPublicationMetadataFacts,
    pub(super) execution_policy: CompiledFnExecutionPolicyFacts,
    pub(super) osr_finalization: OsrFinalizationFacts,
    pub(super) tail_metadata: CompiledFnTailMetadataFacts,
}

pub(super) struct OsrPackedReadPublicationFacts {
    pub(super) packed_read_elision_slots: Vec<u16>,
    pub(super) packed_read_bounded_index_sites: Vec<PackedReadBoundedIndexSite>,
    pub(super) packed_read_affine_index_sites: Vec<PackedReadAffineIndexSite>,
    pub(super) packed_read_affine_index_groups: Vec<PackedReadAffineIndexGroup>,
    pub(super) packed_read_affine_loop_bound_proofs: Vec<PackedReadAffineLoopBoundProof>,
    pub(super) packed_read_masked_index_guard_candidate_sites: Vec<usize>,
    pub(super) packed_read_masked_index_bound_requirements:
        Vec<PackedReadMaskedIndexBoundRequirement>,
    pub(super) packed_read_all_safe_i64_slots: Vec<u16>,
    pub(super) masked_accumulator_u30_guards: Vec<MaskedAccumulatorU30Guard>,
    pub(super) frame_array_packed_metadata_receiver_slots: Vec<u16>,
}

pub(super) fn osr_packed_read_publication_facts(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    spectral_pair_length_fact_requirements: &[SpectralPairLengthFactRequirement],
    packed_read_i64_reduction_requested: bool,
) -> OsrPackedReadPublicationFacts {
    let packed_read_elision_slots = packed_read_elision_slots_with_spectral_pair(
        parsed,
        mixed_local_domains,
        spectral_pair_length_fact_requirements,
    );
    let packed_read_bounded_index_sites = packed_read_bounded_index_sites_with_spectral_pair(
        parsed,
        mixed_local_domains,
        spectral_pair_length_fact_requirements,
    );
    let packed_read_affine_index_sites = packed_read_affine_index_sites_with_spectral_pair(
        parsed,
        mixed_local_domains,
        spectral_pair_length_fact_requirements,
    );
    let packed_read_affine_index_groups =
        packed_read_affine_index_groups(&packed_read_affine_index_sites);
    let packed_read_affine_loop_bound_proofs =
        packed_read_affine_loop_bound_proofs_with_spectral_pair(
            parsed,
            &packed_read_affine_index_groups,
            spectral_pair_length_fact_requirements,
        );
    let packed_read_masked_index_guard_candidate_sites =
        packed_read_masked_index_guard_candidate_sites(parsed, &packed_read_bounded_index_sites);
    let packed_read_masked_index_bound_requirements = if packed_read_i64_reduction_requested {
        packed_read_masked_index_bound_requirements(parsed, &packed_read_bounded_index_sites)
    } else {
        Vec::new()
    };
    let i64_reduction_sites = if packed_read_i64_reduction_requested {
        packed_read_i64_reduction_sites(
            parsed,
            mixed_local_domains,
            spectral_pair_length_fact_requirements,
            &packed_read_bounded_index_sites,
            &packed_read_affine_index_groups,
            &packed_read_affine_loop_bound_proofs,
        )
    } else {
        std::collections::HashSet::new()
    };
    let packed_read_all_safe_i64_slots = if packed_read_i64_reduction_requested {
        let mut slots = packed_read_i64_reduction_receiver_slots(parsed, &i64_reduction_sites);
        for (receiver_slot, _) in fresh_array_push_indexed_read_numeric_domain_sites(parsed) {
            push_unique_sorted(&mut slots, receiver_slot);
        }
        slots
    } else {
        Vec::new()
    };
    let masked_accumulator_u30_guards = if packed_read_i64_reduction_requested {
        masked_accumulator_u30_guards(parsed, &i64_reduction_sites)
    } else {
        Vec::new()
    };
    let frame_array_packed_metadata_receiver_slots = frame_array_packed_metadata_receiver_slots(
        parsed,
        mixed_local_domains,
        stable_callee_preloads,
    );
    OsrPackedReadPublicationFacts {
        packed_read_elision_slots,
        packed_read_bounded_index_sites,
        packed_read_affine_index_sites,
        packed_read_affine_index_groups,
        packed_read_affine_loop_bound_proofs,
        packed_read_masked_index_guard_candidate_sites,
        packed_read_masked_index_bound_requirements,
        packed_read_all_safe_i64_slots,
        masked_accumulator_u30_guards,
        frame_array_packed_metadata_receiver_slots,
    }
}

pub(super) struct OsrPublicationMetadataFacts {
    pub(super) storeback_slots: Vec<usize>,
    pub(super) snapshot_live_slots: Vec<usize>,
    pub(super) storeback_suffix_literal_len: usize,
    pub(super) livein_numeric_consts: Vec<OsrLiveInNumericConst>,
}

pub(super) fn osr_publication_metadata_facts(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    osr_mode: bool,
    mixed_domain_osr: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    osr_scalar_payload_slots: &[usize],
) -> OsrPublicationMetadataFacts {
    let mut metadata_written_slots = parsed_written_slots(parsed);
    for carrier_slot in substr_length_carrier_slots(parsed) {
        metadata_written_slots.remove(&carrier_slot);
    }
    if mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_DROP_POSTINC_TEMP_STOREBACK")
    {
        for slot in postinc_temp_storeback_exclusions(parsed) {
            metadata_written_slots.remove(&slot);
        }
    }
    if mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_RESULT_STOREBACK_ELISION")
    {
        for slot in string_charcode_result_storeback_exclusions(parsed) {
            metadata_written_slots.remove(&slot);
        }
    }
    let metadata_string_charcode_i64_index_store_written = mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_INDEX")
        && !string_charcode_length_bound_index_slots(parsed).is_empty();
    let mut storeback_slots = if osr_mode {
        osr_storeback_slots_for(
            mixed_domain_osr,
            locals.len(),
            &metadata_written_slots,
            metadata_string_charcode_i64_index_store_written,
        )
    } else {
        Vec::new()
    };
    if let Some(contract) = scalar_storeback_contract {
        storeback_slots = scalar_storeback_contract_storeback_slots(contract);
    }
    if osr_mode && !mixed_domain_osr && !osr_scalar_payload_slots.is_empty() {
        let narrowed_storeback = pure_numeric_scalar_osr_storeback_slots_for(
            parsed,
            &metadata_written_slots,
            osr_scalar_payload_slots,
            locals.len(),
        );
        if !narrowed_storeback.is_empty() {
            storeback_slots = narrowed_storeback;
        }
    }
    if osr_mode {
        remove_substr_length_carrier_slots(&mut storeback_slots, parsed);
    }
    let snapshot_live_slots = if osr_mode {
        osr_snapshot_live_slots_policy_only_arguments_narrowed(
            parsed,
            locals,
            osr_snapshot_live_slots_for(parsed, locals.len(), &storeback_slots),
        )
    } else {
        Vec::new()
    };
    let storeback_suffix_literal_len = scalar_storeback_contract
        .map(|contract| {
            contract
                .storeback_suffix_literals
                .iter()
                .map(|literal| literal.values.len())
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    let livein_numeric_consts = if osr_mode {
        osr_livein_numeric_consts_for(parsed, osr_scalar_payload_slots)
    } else {
        Vec::new()
    };
    OsrPublicationMetadataFacts {
        storeback_slots,
        snapshot_live_slots,
        storeback_suffix_literal_len,
        livein_numeric_consts,
    }
}

pub(super) struct OsrFinalizationFacts {
    pub(super) osr_resume_mode: bool,
    pub(super) object_field_rmw_deopt_domain_maps: Vec<ObjectFieldRmwDeoptDomainMap>,
    pub(super) site135_packed_read_deopt_domain_maps: Vec<Site135PackedReadDeoptDomainMap>,
    pub(super) safe_int_overflow_deopt_domain_maps: Vec<SafeIntOverflowDeoptDomainMap>,
    pub(super) stable_object_upvalue_entry_execute_ready: bool,
    pub(super) deopt_local_representations: Vec<DeoptLocalRepresentation>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn osr_publication_finalization_facts(
    parsed: &[(usize, ParsedOp)],
    bytecode: &[u8],
    direct_object_field_rmw_segments: &[DirectObjectFieldRmwSegment],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    local_count: usize,
    mixed_local_domains: Option<&[LocalDomain]>,
    display_name: &str,
    osr_resume_mode: bool,
    osr_mode: bool,
    stable_object_upvalue_preloads_empty: bool,
    osr_scalar_payload_slots: &[usize],
    osr_storeback_slots_metadata: &[usize],
    value_number_slots: &[u16],
    getprop_receiver_slots: &[u16],
    mixed_domain_slots: &MixedDomainSlots,
    string_direct_metadata_slots: &[u16],
    safe_int_overflow_deopt_domain_maps: &mut [SafeIntOverflowDeoptDomainMap],
) -> OsrFinalizationFacts {
    emit_osr_compile_metadata_trace(
        parsed,
        osr_mode,
        osr_scalar_payload_slots,
        osr_storeback_slots_metadata,
        value_number_slots,
        getprop_receiver_slots,
        mixed_domain_slots,
        string_direct_metadata_slots,
    );
    publish_factory_object_push_counted_prefix_deopt_site(parsed, deopt_sites);
    canonicalize_deopt_site_resume_pcs_to_bytecode(deopt_sites, bytecode);
    canonicalize_safe_int_overflow_deopt_domain_map_resume_pcs(
        safe_int_overflow_deopt_domain_maps,
        deopt_sites,
    );
    let mut facts = osr_finalization_facts(
        parsed,
        direct_object_field_rmw_segments,
        deopt_sites,
        local_count,
        mixed_local_domains,
        display_name,
        osr_resume_mode,
        osr_mode,
        stable_object_upvalue_preloads_empty,
    );
    facts.safe_int_overflow_deopt_domain_maps = safe_int_overflow_deopt_domain_maps.to_vec();
    facts
}

pub(super) fn canonicalize_safe_int_overflow_deopt_domain_map_resume_pcs(
    maps: &mut [SafeIntOverflowDeoptDomainMap],
    deopt_sites: &[crate::deopt::DeoptSite],
) {
    for map in maps {
        let Some(site) = deopt_sites.get(map.site_id as usize) else {
            continue;
        };
        if matches!(
            site.reason,
            crate::deopt::DeoptReason::IntegerOverflow { op_pc } if op_pc == map.op_pc
        ) {
            map.resume_pc = site.resume_pc;
        }
    }
}

pub(super) fn publish_factory_object_push_counted_prefix_deopt_site(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) {
    let effect_consumer_count = array_push1_obj_effect_consumer_candidate_count(parsed);
    let result_transport_count = array_push1_obj_result_transport_consumer_count(parsed);
    let receiver_slot = array_push1_obj_receiver_slot(parsed);
    let shapes = factory_object_push_counted_prefix_shapes(parsed);
    if crate::translator::policy::env_flag_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
        eprintln!(
            "[factory-object-push-counted-prefix-publisher] phase=pre-lowering-or-finalization effect_consumers={effect_consumer_count} result_transports={result_transport_count} receiver_slot={receiver_slot:?} shapes={shapes:?} deopt_sites_before={}",
            deopt_sites.len()
        );
    }
    if receiver_slot.is_none() || shapes.is_empty() {
        return;
    }
    for (loop_head_pc, induction_slot, call_pc, resume_pc) in shapes {
        if deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    call_pc: existing_call_pc,
                    ..
                } if existing_call_pc == call_pc as u32
            )
        }) {
            continue;
        }
        deopt_sites.push(crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: call_pc as u32,
                loop_head_pc: loop_head_pc as u32,
                induction_slot: u32::from(induction_slot),
                committed_prefix_count: 0,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: induction_slot,
                jit_location: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        });
    }
    if crate::translator::policy::env_flag_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
        let route_contract_ready =
            factory_object_push_counted_prefix_deopt_route_contract(parsed, deopt_sites).is_some();
        let branch_contract_ready =
            factory_object_push_generated_status_branch_deopt_trip_consumer_contract(
                parsed,
                deopt_sites,
            )
            .is_some();
        eprintln!(
            "[factory-object-push-counted-prefix-publisher-route] route_contract_ready={route_contract_ready} branch_contract_ready={branch_contract_ready} execute=false first_missing=generated-status-branch-emission next=P-LEJIT-FACTORY-OBJECT-PUSH-COUNTED-PREFIX-DEOPT-ROUTE-2026-10-06"
        );
    }
}

pub(super) fn publish_array_push_ic_loop_composition_deopt_site(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) {
    let Some(candidate) = array_push_ic_loop_composition_candidate(parsed) else {
        if crate::translator::policy::env_flag_truthy("CRUFT_ARRAY_PUSH_IC_LOOP_CLASSIFIER_TRACE") {
            eprintln!("[array-push-ic-loop-classifier] candidate=false parsed={parsed:?}");
        }
        return;
    };
    if deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc,
                ..
            } if call_pc == candidate.push_call_pc
        )
    }) {
        return;
    }
    deopt_sites.push(crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: candidate.push_call_pc,
            loop_head_pc: candidate.loop_head_pc,
            induction_slot: u32::from(candidate.induction_slot),
            committed_prefix_count: 0,
        },
        resume_pc: candidate.loop_head_pc,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: candidate.induction_slot,
            jit_location: crate::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    });
}

pub(super) fn factory_object_push_counted_prefix_shapes(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, usize, usize)> {
    let Some(push_idx) = crate::ic_table::lookup_by_key("push") else {
        return Vec::new();
    };
    let (loop_head_pc, induction_slot) = match parsed.first() {
        Some((pc, ParsedOp::LoadLocal(slot))) => (*pc, *slot),
        _ => return Vec::new(),
    };
    let Some(tail_pc) = parsed.windows(7).find_map(|window| {
        let [
            (tail_pc, ParsedOp::LoadLocal(tail_induction_slot)),
            (_, ParsedOp::PushI32(1)),
            (_, ParsedOp::Add),
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(store_induction_slot)),
            (_, ParsedOp::Pop),
            (_, ParsedOp::Jump(jump_target)),
        ] = window
        else {
            return None;
        };
        (tail_induction_slot == &induction_slot
            && store_induction_slot == &induction_slot
            && *jump_target == loop_head_pc
            && *tail_pc > loop_head_pc)
            .then_some(*tail_pc)
    }) else {
        return Vec::new();
    };
    let mut shapes = Vec::new();
    for (idx, (pc, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::IcMethodCall(call_idx) if *call_idx == push_idx) {
            continue;
        }
        let has_resolve = parsed[..idx]
            .iter()
            .rev()
            .take(8)
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodResolve(resolve_idx) if *resolve_idx == push_idx));
        let has_direct_call = parsed[..idx]
            .iter()
            .rev()
            .take(8)
            .any(|(_, op)| matches!(op, ParsedOp::CallDirect { .. }));
        let reaches_tail = parsed
            .get(idx + 1)
            .is_some_and(|(_, op)| matches!(op, ParsedOp::Pop))
            && (parsed.get(idx + 2).is_some_and(|(next_pc, op)| {
                *next_pc == tail_pc || matches!(op, ParsedOp::Jump(target) if *target == tail_pc)
            }));
        if has_resolve && has_direct_call && reaches_tail {
            shapes.push((loop_head_pc, induction_slot, *pc, loop_head_pc));
        }
    }
    shapes
}

pub(super) fn osr_finalization_facts(
    parsed: &[(usize, ParsedOp)],
    direct_object_field_rmw_segments: &[DirectObjectFieldRmwSegment],
    deopt_sites: &[crate::deopt::DeoptSite],
    local_count: usize,
    mixed_local_domains: Option<&[LocalDomain]>,
    display_name: &str,
    mut osr_resume_mode: bool,
    osr_mode: bool,
    stable_object_upvalue_preloads_empty: bool,
) -> OsrFinalizationFacts {
    if !osr_resume_mode
        && display_name.contains("#buildString-hot-slice-witness")
        && buildstring_resume_mode_deopt_table_ready(deopt_sites)
    {
        osr_resume_mode = true;
    }
    let mut object_field_rmw_deopt_domain_maps = object_field_rmw_deopt_domain_maps(
        parsed,
        direct_object_field_rmw_segments,
        deopt_sites,
        local_count,
        mixed_local_domains,
    );
    for map in parser_state_getprop_resume_domain_maps(
        parsed,
        deopt_sites,
        mixed_local_domains,
        display_name,
    ) {
        object_field_rmw_deopt_domain_maps.retain(|existing| existing.resume_pc != map.resume_pc);
        object_field_rmw_deopt_domain_maps.push(map);
    }
    if !osr_resume_mode
        && mixed_local_domains.is_some()
        && forof_fastnext_status_deopt_resume_mode_ready(
            parsed,
            deopt_sites,
            &object_field_rmw_deopt_domain_maps,
        )
    {
        osr_resume_mode = true;
    }
    let stable_object_upvalue_entry_execute_ready = osr_mode
        || stable_object_upvalue_preloads_empty
        || !parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::IcPropertyGet(_)
                    | ParsedOp::IcMethodResolve(_)
                    | ParsedOp::IcMethodCall(_)
                    | ParsedOp::GetIndexOnObject
            )
        })
        || stable_object_upvalue_generic_boundary_resume_maps_ready(
            deopt_sites,
            &object_field_rmw_deopt_domain_maps,
        );
    let deopt_local_representations = mixed_local_domains
        .unwrap_or_default()
        .iter()
        .map(|domain| match domain {
            LocalDomain::RawF64 | LocalDomain::NumberF64 => DeoptLocalRepresentation::F64Bits,
            LocalDomain::SafeI64 | LocalDomain::BooleanI64 => DeoptLocalRepresentation::I64,
            LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
                DeoptLocalRepresentation::ObjectBits
            }
            LocalDomain::OwnedStringResult => DeoptLocalRepresentation::OwnedString,
            LocalDomain::Null | LocalDomain::Undefined => DeoptLocalRepresentation::Nullish,
        })
        .collect();
    OsrFinalizationFacts {
        osr_resume_mode,
        object_field_rmw_deopt_domain_maps,
        site135_packed_read_deopt_domain_maps: site135_packed_read_deopt_domain_maps(deopt_sites),
        safe_int_overflow_deopt_domain_maps: Vec::new(),
        stable_object_upvalue_entry_execute_ready,
        deopt_local_representations,
    }
}

pub(super) struct CompiledFnPublicationMetadataFacts {
    pub(super) osr_entry_initialized_slots: Vec<u16>,
    pub(super) primitive_string_index_receiver_slots: Vec<u16>,
    pub(super) aria_callsite_direct_entry_contracts: Vec<AriaCallsiteDirectEntryContract>,
    pub(super) array_push1_obj_effect_consumer_candidate_count: u32,
    pub(super) array_push1_obj_result_transport_consumer_count: u32,
    pub(super) array_push1_obj_static_init_prop_count: u32,
    pub(super) array_push1_obj_receiver_slot: u16,
    pub(super) array_push1_num_receiver_slot: u16,
    pub(super) array_push1_num_pushed_value_slot: u16,
    pub(super) array_push1_num_return_slot: u16,
    pub(super) array_push1_num_return_call_pc: u32,
    pub(super) array_push1_num_poststate_element_count: u32,
    pub(super) side_effecting_array_method_call_count: u32,
    pub(super) captured_upvalue_cell_helper_count: u32,
    pub(super) string_direct_charcode_receiver_slots: Vec<u16>,
    pub(super) borrowed_string_result_direct_charcode_receiver_slots: Vec<u16>,
    pub(super) direct_call_packed_sum_receiver_slots: Vec<u16>,
    pub(super) dense_packed_counted_region_candidates: Vec<DensePackedCountedRegionCandidate>,
    pub(super) dense_packed_whole_body_candidates: Vec<DensePackedWholeBodyCandidate>,
}

pub(super) struct CompiledFnPublishedCounterFacts {
    pub(super) site135_in_body_packed_read_emit_count: u32,
    pub(super) site135_length_fact_emit_count: u32,
    pub(super) helper_coercion_relational_op_emit_count: u32,
    pub(super) getprop_object_payload_cell_emit_count: u32,
    pub(super) getprop_object_payload_cell_last_index_emit_count: u32,
    pub(super) array_push1_obj_emit_count: u32,
    pub(super) array_push1_num_emit_count: u32,
    pub(super) array_push1_obj_receiver_slot_consumed_count: u32,
    pub(super) array_push1_obj_receiver_slot_consumed_slot: u16,
    pub(super) array_push1_num_receiver_slot_consumed_count: u32,
    pub(super) array_push1_num_receiver_slot_consumed_slot: u16,
}

pub(super) fn compiled_fn_published_counter_facts(
    site135_in_body_packed_read_emit_count: usize,
    site135_length_fact_emit_count: usize,
    helper_coercion_relational_op_emit_count: u32,
    getprop_object_payload_cell_emit_count: u32,
    getprop_object_payload_cell_last_index_emit_count: u32,
    array_push1_obj_emit_count: usize,
    array_push1_num_emit_count: usize,
    array_push1_obj_receiver_slot_consumed_count: usize,
    array_push1_obj_receiver_slot_consumed_slot: u16,
    array_push1_num_receiver_slot_consumed_count: usize,
    array_push1_num_receiver_slot_consumed_slot: u16,
) -> CompiledFnPublishedCounterFacts {
    CompiledFnPublishedCounterFacts {
        site135_in_body_packed_read_emit_count: site135_in_body_packed_read_emit_count as u32,
        site135_length_fact_emit_count: site135_length_fact_emit_count as u32,
        helper_coercion_relational_op_emit_count,
        getprop_object_payload_cell_emit_count,
        getprop_object_payload_cell_last_index_emit_count,
        array_push1_obj_emit_count: array_push1_obj_emit_count as u32,
        array_push1_num_emit_count: array_push1_num_emit_count as u32,
        array_push1_obj_receiver_slot_consumed_count: array_push1_obj_receiver_slot_consumed_count
            as u32,
        array_push1_obj_receiver_slot_consumed_slot,
        array_push1_num_receiver_slot_consumed_count: array_push1_num_receiver_slot_consumed_count
            as u32,
        array_push1_num_receiver_slot_consumed_slot,
    }
}

pub(super) struct CompiledFnExecutionPolicyFacts {
    pub(super) uses_math: bool,
    pub(super) tb_requires_proto_pairing: bool,
}

pub(super) struct CompiledFnExecutionPolicyInputs {
    has_getprop: bool,
    has_getprop_object: bool,
    has_getprop_object_or_null: bool,
    has_getprop_truthy: bool,
    has_call_object_method1_obj_bool: bool,
    has_call_object_method1_mixed_bool: bool,
    has_call_object_method1_mixed_numret: bool,
    has_call_object_method1_mixed_objret: bool,
    has_call_object_method1_mixed_void: bool,
    has_call_object_method2_mixed_bool: bool,
    has_call_object_method2_mixed_objret: bool,
    has_call_object_method4_mixed_bool: bool,
    has_call_object_method4_mixed_void: bool,
    has_call_object_method1_obj_void: bool,
    has_call_object_method0_void: bool,
    has_call_object_method0_objret: bool,
    has_call_object_method0_numret: bool,
}

pub(super) fn compiled_fn_execution_policy_inputs(
    getprop_prebind: &GetPropPrebindFacts,
    lowering_fact_scan: &LoweringFactScan,
) -> CompiledFnExecutionPolicyInputs {
    CompiledFnExecutionPolicyInputs {
        has_getprop: getprop_prebind.has_getprop,
        has_getprop_object: getprop_prebind.has_getprop_object,
        has_getprop_object_or_null: getprop_prebind.has_getprop_object_or_null,
        has_getprop_truthy: getprop_prebind.has_getprop_truthy,
        has_call_object_method1_obj_bool: lowering_fact_scan.has_call_object_method1_obj_bool,
        has_call_object_method1_mixed_bool: lowering_fact_scan.has_call_object_method1_mixed_bool,
        has_call_object_method1_mixed_numret: lowering_fact_scan
            .has_call_object_method1_mixed_numret,
        has_call_object_method1_mixed_objret: lowering_fact_scan
            .has_call_object_method1_mixed_objret,
        has_call_object_method1_mixed_void: lowering_fact_scan.has_call_object_method1_mixed_void,
        has_call_object_method2_mixed_bool: lowering_fact_scan.has_call_object_method2_mixed_bool,
        has_call_object_method2_mixed_objret: lowering_fact_scan
            .has_call_object_method2_mixed_objret,
        has_call_object_method4_mixed_bool: lowering_fact_scan.has_call_object_method4_mixed_bool,
        has_call_object_method4_mixed_void: lowering_fact_scan.has_call_object_method4_mixed_void,
        has_call_object_method1_obj_void: lowering_fact_scan.has_call_object_method1_obj_void,
        has_call_object_method0_void: lowering_fact_scan.has_call_object_method0_void,
        has_call_object_method0_objret: lowering_fact_scan.has_call_object_method0_objret,
        has_call_object_method0_numret: lowering_fact_scan.has_call_object_method0_numret,
    }
}

pub(super) fn compiled_fn_execution_policy_facts(
    parsed: &[(usize, ParsedOp)],
    inputs: &CompiledFnExecutionPolicyInputs,
) -> CompiledFnExecutionPolicyFacts {
    CompiledFnExecutionPolicyFacts {
        uses_math: parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::MathImul | ParsedOp::MathMax | ParsedOp::StaticMathImul
            )
        }),
        tb_requires_proto_pairing: inputs.has_getprop
            || inputs.has_getprop_object
            || inputs.has_getprop_object_or_null
            || inputs.has_getprop_truthy
            || inputs.has_call_object_method1_obj_bool
            || inputs.has_call_object_method1_mixed_bool
            || inputs.has_call_object_method1_mixed_numret
            || inputs.has_call_object_method1_mixed_objret
            || inputs.has_call_object_method1_mixed_void
            || inputs.has_call_object_method2_mixed_bool
            || inputs.has_call_object_method2_mixed_objret
            || inputs.has_call_object_method4_mixed_bool
            || inputs.has_call_object_method4_mixed_void
            || inputs.has_call_object_method1_obj_void
            || inputs.has_call_object_method0_void
            || inputs.has_call_object_method0_objret
            || inputs.has_call_object_method0_numret,
    }
}

pub(super) fn emit_osr_compile_metadata_trace(
    parsed: &[(usize, ParsedOp)],
    osr_mode: bool,
    osr_scalar_payload_slots: &[usize],
    osr_storeback_slots_metadata: &[usize],
    value_number_slots: &[u16],
    getprop_receiver_slots: &[u16],
    mixed_domain_slots: &MixedDomainSlots,
    string_direct_metadata_slots: &[u16],
) {
    if osr_mode && cruft_env_var("CRUFT_OSR_TRACE").is_ok() {
        eprintln!(
            "[osr-compile-metadata] carriers={:?} payload={:?} storeback={:?} value_number={:?} receiver={:?} mixed_f64={:?} mixed_string={:?} string_direct={:?}",
            substr_length_carrier_slots(parsed),
            osr_scalar_payload_slots,
            osr_storeback_slots_metadata,
            value_number_slots,
            getprop_receiver_slots,
            mixed_domain_slots.f64_slots,
            mixed_domain_slots.string_slots,
            string_direct_metadata_slots,
        );
    }
}

pub(super) fn compiled_fn_publication_metadata_facts(
    parsed: &[(usize, ParsedOp)],
) -> CompiledFnPublicationMetadataFacts {
    CompiledFnPublicationMetadataFacts {
        osr_entry_initialized_slots: entry_initialized_local_slots(parsed),
        primitive_string_index_receiver_slots: primitive_string_index_receiver_slots(parsed),
        aria_callsite_direct_entry_contracts: aria_callsite_direct_entry_contracts(parsed),
        array_push1_obj_effect_consumer_candidate_count:
            array_push1_obj_effect_consumer_candidate_count(parsed),
        array_push1_obj_result_transport_consumer_count:
            array_push1_obj_result_transport_consumer_count(parsed),
        array_push1_obj_static_init_prop_count: array_push1_obj_static_init_prop_count(parsed),
        array_push1_obj_receiver_slot: array_push1_obj_receiver_slot(parsed).unwrap_or(u16::MAX),
        array_push1_num_receiver_slot: array_push1_num_receiver_slot(parsed).unwrap_or(u16::MAX),
        array_push1_num_pushed_value_slot: array_push1_num_pushed_value_slot(parsed)
            .unwrap_or(u16::MAX),
        array_push1_num_return_slot: array_push1_num_return_slot(parsed).unwrap_or(u16::MAX),
        array_push1_num_return_call_pc: array_push1_num_return_call_pc(parsed),
        array_push1_num_poststate_element_count: array_push1_num_poststate_element_count(parsed),
        side_effecting_array_method_call_count: side_effecting_array_method_call_count(parsed)
            as u32,
        captured_upvalue_cell_helper_count: captured_upvalue_cell_helper_count(parsed),
        string_direct_charcode_receiver_slots: string_direct_charcode_receiver_slots_for_metadata(
            parsed,
        ),
        borrowed_string_result_direct_charcode_receiver_slots:
            borrowed_string_result_direct_charcode_receiver_slots_for_metadata(parsed),
        direct_call_packed_sum_receiver_slots: direct_call_packed_sum_receiver_slots(parsed),
        dense_packed_counted_region_candidates: dense_packed_counted_region_candidates(parsed),
        dense_packed_whole_body_candidates: dense_packed_whole_body_candidates(parsed),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NormalizedOsrNormalReturnControlDisposition {
    Normalized,
    MissingTerminalReturnUndef,
    InvalidBranchTarget { pc: usize, target: usize },
    KeptBranch { pc: usize },
    ValueReturn { pc: usize },
    NonterminalAfterReturn { pc: usize, later_pc: usize },
}

pub(super) fn normalized_osr_normal_return_control_disposition(
    parsed: &[(usize, ParsedOp)],
) -> NormalizedOsrNormalReturnControlDisposition {
    let Some((_, ParsedOp::ReturnUndef)) = parsed.last() else {
        return NormalizedOsrNormalReturnControlDisposition::MissingTerminalReturnUndef;
    };
    let pcs = parsed.iter().map(|(pc, _)| *pc).collect::<HashSet<_>>();
    for (index, (pc, op)) in parsed.iter().enumerate() {
        match op {
            ParsedOp::Jump(target)
            | ParsedOp::JumpIfTrue(target)
            | ParsedOp::JumpIfFalse(target)
                if !pcs.contains(target) =>
            {
                return NormalizedOsrNormalReturnControlDisposition::InvalidBranchTarget {
                    pc: *pc,
                    target: *target,
                };
            }
            ParsedOp::JumpIfTrueKeep(_) | ParsedOp::JumpIfFalseKeep(_) => {
                return NormalizedOsrNormalReturnControlDisposition::KeptBranch { pc: *pc };
            }
            ParsedOp::Return => {
                return NormalizedOsrNormalReturnControlDisposition::ValueReturn { pc: *pc };
            }

            ParsedOp::ReturnUndef => {
                if let Some((later_pc, _)) = parsed[index + 1..]
                    .iter()
                    .find(|(_, trailing)| !matches!(trailing, ParsedOp::ReturnUndef))
                {
                    return NormalizedOsrNormalReturnControlDisposition::NonterminalAfterReturn {
                        pc: *pc,
                        later_pc: *later_pc,
                    };
                }
            }
            _ => {}
        }
    }
    NormalizedOsrNormalReturnControlDisposition::Normalized
}

pub(super) fn normalized_osr_normal_return_control(parsed: &[(usize, ParsedOp)]) -> bool {
    matches!(
        normalized_osr_normal_return_control_disposition(parsed),
        NormalizedOsrNormalReturnControlDisposition::Normalized
    )
}

pub(super) fn normalized_osr_runtime_payload_normal_return_control(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    match normalized_osr_normal_return_control_disposition(parsed) {
        NormalizedOsrNormalReturnControlDisposition::Normalized => true,
        NormalizedOsrNormalReturnControlDisposition::ValueReturn { pc } => parsed
            .iter()
            .position(|(candidate, _)| *candidate == pc)
            .is_some_and(|index| {
                parsed[index + 1..]
                    .iter()
                    .all(|(_, op)| matches!(op, ParsedOp::ReturnUndef))
            }),
        _ => false,
    }
}

pub(super) fn normalized_osr_terminal_runtime_payload_control(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    normalized_osr_runtime_payload_normal_return_control(parsed)
        && !parsed.iter().any(|(pc, op)| {
            matches!(
                op,
                ParsedOp::Jump(target)
                    | ParsedOp::JumpIfTrue(target)
                    | ParsedOp::JumpIfFalse(target)
                    if target < pc
            )
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalizedOsrBackedge {
    pub pc: usize,
    pub target_pc: usize,
}

pub(super) fn normalized_osr_runtime_payload_backedges(
    parsed: &[(usize, ParsedOp)],
) -> Option<Vec<NormalizedOsrBackedge>> {
    if !normalized_osr_runtime_payload_normal_return_control(parsed) {
        return None;
    }
    let backedges = parsed
        .iter()
        .filter_map(|(pc, op)| {
            let target_pc = match op {
                ParsedOp::Jump(target)
                | ParsedOp::JumpIfTrue(target)
                | ParsedOp::JumpIfFalse(target)
                    if target < pc =>
                {
                    *target
                }
                _ => return None,
            };
            Some(NormalizedOsrBackedge { pc: *pc, target_pc })
        })
        .collect::<Vec<_>>();
    (!backedges.is_empty()).then_some(backedges)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedOsrLoopContinuationShape {
    pub backedge: NormalizedOsrBackedge,
    pub live_slots: Vec<usize>,
    pub changed_live_slots: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedOsrLiveSlotDomain {
    pub slot: usize,
    pub domain: Option<OsrLiveSlotDomain>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedOsrLoopContinuationDomainShape {
    pub backedge: NormalizedOsrBackedge,
    pub live_slots: Vec<NormalizedOsrLiveSlotDomain>,
    pub changed_live_slots: Vec<NormalizedOsrLiveSlotDomain>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsrLiveSlotDomain {
    BooleanI64,
    NumberF64,
    SafeI64,
    ObjectOrNullBits,
    ObjectBits,
    OwnedStringResult,
}

fn explicit_mixed_domain_for_slot(
    slots: &MixedDomainSlots,
    slot: usize,
) -> Option<OsrLiveSlotDomain> {
    let slot = u16::try_from(slot).ok()?;
    if slots.boolean_slots.contains(&slot) {
        Some(OsrLiveSlotDomain::BooleanI64)
    } else if slots.f64_slots.contains(&slot) {
        Some(OsrLiveSlotDomain::NumberF64)
    } else if slots.i64_slots.contains(&slot) {
        Some(OsrLiveSlotDomain::SafeI64)
    } else if slots.object_or_null_slots.contains(&slot) {
        Some(OsrLiveSlotDomain::ObjectOrNullBits)
    } else if slots.object_slots.contains(&slot) {
        Some(OsrLiveSlotDomain::ObjectBits)
    } else if slots.string_slots.contains(&slot) {
        Some(OsrLiveSlotDomain::OwnedStringResult)
    } else {
        None
    }
}

pub(super) fn normalized_osr_loop_continuation_domain_shapes(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
    domains: &MixedDomainSlots,
) -> Option<Vec<NormalizedOsrLoopContinuationDomainShape>> {
    normalized_osr_runtime_payload_loop_continuation_shapes(parsed, local_count).map(|shapes| {
        shapes
            .into_iter()
            .map(|shape| NormalizedOsrLoopContinuationDomainShape {
                backedge: shape.backedge,
                live_slots: shape
                    .live_slots
                    .into_iter()
                    .map(|slot| NormalizedOsrLiveSlotDomain {
                        domain: explicit_mixed_domain_for_slot(domains, slot),
                        slot,
                    })
                    .collect(),
                changed_live_slots: shape
                    .changed_live_slots
                    .into_iter()
                    .map(|slot| NormalizedOsrLiveSlotDomain {
                        domain: explicit_mixed_domain_for_slot(domains, slot),
                        slot,
                    })
                    .collect(),
            })
            .collect()
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedOsrOwnedStringPushStackShape {
    pub call_pc: usize,
    pub pop_pc: usize,
    pub receiver_slot: u16,
    pub stack_depth: usize,
}

pub(super) fn normalized_osr_owned_string_push_stack_shapes(
    parsed: &[(usize, ParsedOp)],
) -> Vec<NormalizedOsrOwnedStringPushStackShape> {
    parsed
        .iter()
        .enumerate()
        .filter_map(|(call_index, (call_pc, op))| {
            let ParsedOp::IcMethodCall(ic_index) = op else {
                return None;
            };
            let entry = crate::ic_table::IC_TABLE.get(*ic_index as usize)?;
            if entry.key != "push"
                || !matches!(entry.kind, crate::ic_table::IcEntryKind::MethodCall { arity: 1 })
                || !matches!(
                    parsed.get(call_index.checked_sub(1)?)?.1,
                    ParsedOp::PrimitiveStringIndexRead { .. }
                )
                || !matches!(parsed.get(call_index + 1)?.1, ParsedOp::Pop)
            {
                return None;
            }
            let resolver_index = (0..call_index).rev().find(|&index| {
                matches!(parsed[index].1, ParsedOp::IcMethodResolve(indexed) if indexed == *ic_index)
            })?;
            let receiver_slot = match (
                parsed.get(resolver_index.checked_sub(2)?)?.1,
                parsed.get(resolver_index.checked_sub(1)?)?.1,
            ) {
                (ParsedOp::LoadLocal(slot), ParsedOp::Dup) => slot,
                _ => return None,
            };
            Some(NormalizedOsrOwnedStringPushStackShape {
                call_pc: *call_pc,
                pop_pc: parsed[call_index + 1].0,
                receiver_slot,
                stack_depth: 3,
            })
        })
        .collect()
}

pub(super) fn normalized_osr_runtime_payload_loop_continuation_shapes(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
) -> Option<Vec<NormalizedOsrLoopContinuationShape>> {
    let backedges = normalized_osr_runtime_payload_backedges(parsed)?;
    if backedges.iter().any(|backedge| {
        !matches!(
            parsed.iter().find(|(pc, _)| *pc == backedge.pc),
            Some((_, ParsedOp::Jump(target))) if *target == backedge.target_pc
        )
    }) {
        return None;
    }
    let targets = backedges
        .iter()
        .map(|backedge| backedge.target_pc)
        .collect::<Vec<_>>();
    let live_by_target = osr_backward_livein_slots_at_targets(parsed, local_count, &[], &targets)
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let changed_by_target = osr_changed_live_slots_at_targets(parsed, local_count, &targets)
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    backedges
        .into_iter()
        .map(|backedge| {
            Some(NormalizedOsrLoopContinuationShape {
                live_slots: live_by_target.get(&backedge.target_pc)?.clone(),
                changed_live_slots: changed_by_target
                    .get(&backedge.target_pc)
                    .cloned()
                    .unwrap_or_default(),
                backedge,
            })
        })
        .collect()
}

pub(super) fn tagged_normal_return_tls_requirements(
    parsed: &[(usize, ParsedOp)],
    string_payload_slots: &[usize],
) -> TaggedNormalReturnTlsRequirements {
    super::helper_tls::tagged_normal_return_tls_requirements(parsed, string_payload_slots)
}

pub(super) fn tagged_normal_return_tls_requirement_trace(parsed: &[(usize, ParsedOp)]) -> String {
    parsed
        .iter()
        .map(|(pc, op)| format!("{pc}:{op:?}"))
        .collect::<Vec<_>>()
        .join(" | ")
}

#[cfg(test)]
mod tests {
    use super::{
        normalized_osr_loop_continuation_domain_shapes, normalized_osr_normal_return_control,
        normalized_osr_normal_return_control_disposition,
        normalized_osr_owned_string_push_stack_shapes, normalized_osr_runtime_payload_backedges,
        normalized_osr_runtime_payload_loop_continuation_shapes,
        normalized_osr_runtime_payload_normal_return_control,
        normalized_osr_terminal_runtime_payload_control, tagged_normal_return_tls_requirements,
        NormalizedOsrBackedge, NormalizedOsrLiveSlotDomain,
        NormalizedOsrLoopContinuationDomainShape, NormalizedOsrLoopContinuationShape,
        NormalizedOsrNormalReturnControlDisposition, NormalizedOsrOwnedStringPushStackShape,
        OsrLiveSlotDomain,
    };
    use crate::translator::admission_types::ParsedOp;
    use crate::translator::direct_call_facts::TaggedNormalReturnTlsRequirements;
    use crate::translator::domain::MixedDomainSlots;

    #[test]
    fn normalized_osr_normal_return_control_accepts_synthetic_terminal_run() {
        let parsed = [
            (0, ParsedOp::PushI32(1)),
            (1, ParsedOp::ReturnUndef),
            (2, ParsedOp::ReturnUndef),
        ];
        assert!(normalized_osr_normal_return_control(&parsed));
    }

    #[test]
    fn tagged_normal_return_tls_requirements_admit_only_native_terminal_body() {
        let native = [(0, ParsedOp::LoadLocal(2)), (1, ParsedOp::Return)];
        assert_eq!(
            tagged_normal_return_tls_requirements(&native, &[]),
            TaggedNormalReturnTlsRequirements::none()
        );
        let unknown = [(0, ParsedOp::GetPropOnObject(1)), (1, ParsedOp::Return)];
        assert_eq!(
            tagged_normal_return_tls_requirements(&unknown, &[]),
            TaggedNormalReturnTlsRequirements::conservative()
        );
    }

    #[test]
    fn normalized_osr_normal_return_control_rejects_nonterminal_after_return() {
        let parsed = [
            (0, ParsedOp::ReturnUndef),
            (1, ParsedOp::PushI32(1)),
            (2, ParsedOp::ReturnUndef),
        ];
        assert!(!normalized_osr_normal_return_control(&parsed));
        assert_eq!(
            normalized_osr_normal_return_control_disposition(&parsed),
            NormalizedOsrNormalReturnControlDisposition::NonterminalAfterReturn {
                pc: 0,
                later_pc: 1,
            }
        );
    }

    #[test]
    fn normalized_osr_normal_return_control_classifies_value_return() {
        let parsed = [(0, ParsedOp::Return), (1, ParsedOp::ReturnUndef)];
        assert!(!normalized_osr_normal_return_control(&parsed));
        assert!(normalized_osr_runtime_payload_normal_return_control(
            &parsed
        ));
        assert_eq!(
            normalized_osr_normal_return_control_disposition(&parsed),
            NormalizedOsrNormalReturnControlDisposition::ValueReturn { pc: 0 }
        );
    }

    #[test]
    fn terminal_runtime_payload_control_refuses_a_backedge_without_storeback() {
        let parsed = [
            (0, ParsedOp::PushI32(1)),
            (5, ParsedOp::Jump(0)),
            (10, ParsedOp::ReturnUndef),
        ];
        assert!(normalized_osr_runtime_payload_normal_return_control(
            &parsed
        ));
        assert!(!normalized_osr_terminal_runtime_payload_control(&parsed));
        assert_eq!(
            normalized_osr_runtime_payload_backedges(&parsed),
            Some(vec![NormalizedOsrBackedge {
                pc: 5,
                target_pc: 0,
            }])
        );
    }

    #[test]
    fn runtime_payload_backedge_witness_refuses_nonterminal_control() {
        let parsed = [(0, ParsedOp::Jump(0))];
        assert_eq!(normalized_osr_runtime_payload_backedges(&parsed), None);
    }

    #[test]
    fn runtime_payload_loop_shape_carries_changed_loop_head_locals() {
        let parsed = [
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::PushI32(1)),
            (8, ParsedOp::Add),
            (9, ParsedOp::StoreLocal(1)),
            (12, ParsedOp::Jump(0)),
            (17, ParsedOp::ReturnUndef),
        ];
        assert_eq!(
            normalized_osr_runtime_payload_loop_continuation_shapes(&parsed, 2),
            Some(vec![NormalizedOsrLoopContinuationShape {
                backedge: NormalizedOsrBackedge {
                    pc: 12,
                    target_pc: 0,
                },
                live_slots: vec![1],
                changed_live_slots: vec![1],
            }])
        );
    }

    #[test]
    fn runtime_payload_loop_shape_refuses_conditional_backedges() {
        let parsed = [
            (0, ParsedOp::PushBooleanLiteral(true)),
            (1, ParsedOp::JumpIfTrue(0)),
            (6, ParsedOp::ReturnUndef),
        ];
        assert_eq!(
            normalized_osr_runtime_payload_loop_continuation_shapes(&parsed, 0),
            None
        );
    }

    #[test]
    fn runtime_payload_loop_domain_shape_preserves_unknown_live_slots() {
        let parsed = [
            (0, ParsedOp::LoadLocal(0)),
            (3, ParsedOp::LoadLocal(1)),
            (6, ParsedOp::Add),
            (9, ParsedOp::StoreLocal(1)),
            (12, ParsedOp::Jump(0)),
            (17, ParsedOp::ReturnUndef),
        ];
        assert_eq!(
            normalized_osr_loop_continuation_domain_shapes(
                &parsed,
                2,
                &MixedDomainSlots {
                    i64_slots: vec![1],
                    ..Default::default()
                },
            ),
            Some(vec![NormalizedOsrLoopContinuationDomainShape {
                backedge: NormalizedOsrBackedge {
                    pc: 12,
                    target_pc: 0,
                },
                live_slots: vec![
                    NormalizedOsrLiveSlotDomain {
                        slot: 0,
                        domain: None,
                    },
                    NormalizedOsrLiveSlotDomain {
                        slot: 1,
                        domain: Some(OsrLiveSlotDomain::SafeI64),
                    },
                ],
                changed_live_slots: vec![NormalizedOsrLiveSlotDomain {
                    slot: 1,
                    domain: Some(OsrLiveSlotDomain::SafeI64),
                }],
            }])
        );
    }

    #[test]
    fn owned_string_push_stack_shape_requires_matched_resolve_index_and_discarded_result() {
        let parsed = [
            (0, ParsedOp::LoadLocal(17)),
            (3, ParsedOp::Dup),
            (4, ParsedOp::IcMethodResolve(5)),
            (7, ParsedOp::LoadLocal(10)),
            (
                10,
                ParsedOp::PrimitiveStringIndexRead {
                    predicate_pc: 10,
                    accumulator_slot: 10,
                    receiver_slot: 10,
                    index_slot: 0,
                },
            ),
            (11, ParsedOp::IcMethodCall(5)),
            (13, ParsedOp::Pop),
        ];
        assert_eq!(
            normalized_osr_owned_string_push_stack_shapes(&parsed),
            vec![NormalizedOsrOwnedStringPushStackShape {
                call_pc: 11,
                pop_pc: 13,
                receiver_slot: 17,
                stack_depth: 3,
            }]
        );

        let mut wrong_resolve = parsed;
        wrong_resolve[2] = (4, ParsedOp::IcMethodResolve(4));
        assert!(normalized_osr_owned_string_push_stack_shapes(&wrong_resolve).is_empty());

        let mut visible_result = parsed;
        visible_result[6] = (13, ParsedOp::Return);
        assert!(normalized_osr_owned_string_push_stack_shapes(&visible_result).is_empty());
    }
}

fn captured_upvalue_cell_helper_count(parsed: &[(usize, ParsedOp)]) -> u32 {
    parsed
        .iter()
        .filter(|(_, op)| {
            matches!(
                op,
                ParsedOp::CapturedUpvalueCall1 { .. }
                    | ParsedOp::CapturedUpvalueCall1Const { .. }
                    | ParsedOp::CapturedUpvalueCall0 { .. }
                    | ParsedOp::CapturedUpvalueStringFromCodePoint { .. }
                    | ParsedOp::CapturedUpvaluePredicateCall2 { .. }
                    | ParsedOp::CapturedUpvalueAffineCharCodeStrictEq { .. }
                    | ParsedOp::CapturedUpvalueRangeHelperPredicate { .. }
                    | ParsedOp::CapturedUpvalueAffineHelperConstStrictEq { .. }
                    | ParsedOp::CapturedUpvalueAffineHelperConstStrictNe { .. }
                    | ParsedOp::CapturedUpvalueAffineHelperPredicate { .. }
                    | ParsedOp::CapturedUpvalueStringAdd { .. }
            )
        })
        .count() as u32
}

pub(super) struct ObjectFieldRmwPublicationFacts {
    pub(super) descriptor_facts: Vec<ObjectFieldRmwDescriptorFact>,
    pub(super) own_segment_fact_count: usize,
    pub(super) own_segment_facts: Vec<ObjectFieldRmwOwnSegmentFact>,

    pub(super) multi_receiver_own_segment_candidate_count: u32,
}

pub(super) struct CompiledFnTailMetadataFacts {
    pub(super) compiled_fn_publication_metadata: CompiledFnPublicationMetadataFacts,
    pub(super) object_field_rmw_publication: ObjectFieldRmwPublicationFacts,
}

pub(super) fn compiled_fn_tail_metadata_facts(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    direct_object_field_rmw_segments: &[DirectObjectFieldRmwSegment],
) -> CompiledFnTailMetadataFacts {
    CompiledFnTailMetadataFacts {
        compiled_fn_publication_metadata: compiled_fn_publication_metadata_facts(parsed),
        object_field_rmw_publication: object_field_rmw_publication_facts(
            parsed,
            mixed_local_domains,
            stable_callee_preloads,
            direct_object_field_rmw_segments,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn post_emission_publication_facts(
    parsed: &[(usize, ParsedOp)],
    bytecode: &[u8],
    locals: &[LocalDescriptor],
    direct_object_field_rmw_segments_for_lowering: &[DirectObjectFieldRmwSegment],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    mixed_local_domains: Option<&[LocalDomain]>,
    display_name: &str,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    array_length_entry_guard_slots: &[u16],
    string_direct_metadata_slots: &[u16],
    has_regexp_match_length_add: bool,
    mixed_domain_slots: &MixedDomainSlots,
    mixed_domain_osr: bool,
    indexed_post_write_resume_probe: bool,
    indexed_post_write_pair_no_deopt: bool,
    indexed_post_write_resume_evidence: Option<&IndexedPostWriteResumeEvidence>,
    spectral_pair_length_fact_requirements: &[SpectralPairLengthFactRequirement],
    packed_read_i64_reduction_requested: bool,
    osr_mode: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    osr_scalar_payload_slots: &[usize],
    execution_policy_inputs: &CompiledFnExecutionPolicyInputs,
    osr_resume_mode: bool,
    stable_object_upvalue_preloads_empty: bool,
    safe_int_overflow_deopt_domain_maps: &mut [SafeIntOverflowDeoptDomainMap],
) -> Result<PostEmissionPublicationFacts, String> {
    let getprop_receiver_slots = getprop_receiver_slots_for_publication(
        parsed,
        array_length_entry_guard_slots,
        string_direct_metadata_slots,
        has_regexp_match_length_add,
        mixed_domain_slots,
    );
    let value_number_slots = value_number_slots_for_publication(
        parsed,
        mixed_domain_osr,
        indexed_post_write_resume_probe,
        indexed_post_write_pair_no_deopt,
        indexed_post_write_resume_evidence,
    )?;
    let packed_read_publication = osr_packed_read_publication_facts(
        parsed,
        mixed_local_domains,
        stable_callee_preloads,
        spectral_pair_length_fact_requirements,
        packed_read_i64_reduction_requested,
    );
    emit_packed_read_publication_shape_trace(
        parsed,
        mixed_local_domains,
        spectral_pair_length_fact_requirements,
        &packed_read_publication,
    );
    let osr_publication_metadata = osr_publication_metadata_facts(
        parsed,
        locals,
        osr_mode,
        mixed_local_domains.is_some(),
        scalar_storeback_contract,
        osr_scalar_payload_slots,
    );
    let execution_policy = compiled_fn_execution_policy_facts(parsed, execution_policy_inputs);
    let osr_finalization = osr_publication_finalization_facts(
        parsed,
        bytecode,
        direct_object_field_rmw_segments_for_lowering,
        deopt_sites,
        locals.len(),
        mixed_local_domains,
        display_name,
        osr_resume_mode,
        osr_mode,
        stable_object_upvalue_preloads_empty,
        osr_scalar_payload_slots,
        &osr_publication_metadata.storeback_slots,
        &value_number_slots,
        &getprop_receiver_slots,
        mixed_domain_slots,
        string_direct_metadata_slots,
        safe_int_overflow_deopt_domain_maps,
    );
    let tail_metadata = compiled_fn_tail_metadata_facts(
        parsed,
        mixed_local_domains,
        stable_callee_preloads,
        direct_object_field_rmw_segments_for_lowering,
    );
    Ok(PostEmissionPublicationFacts {
        getprop_receiver_slots,
        value_number_slots,
        packed_read_publication,
        osr_publication_metadata,
        execution_policy,
        osr_finalization,
        tail_metadata,
    })
}

pub(super) fn object_field_rmw_publication_facts(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    segments: &[DirectObjectFieldRmwSegment],
) -> ObjectFieldRmwPublicationFacts {
    let own_segment_facts = object_field_rmw_own_segment_facts(segments);
    let multi_receiver_own_segment_candidate_count = own_segment_facts
        .iter()
        .filter(|fact| {
            fact.write_receiver_slots.len() > 1
                && !fact.write_prop_idxs.is_empty()
                && fact.write_value_local_slots.len()
                    == fact
                        .write_receiver_slots
                        .len()
                        .saturating_mul(fact.write_prop_idxs.len())
        })
        .count() as u32;
    ObjectFieldRmwPublicationFacts {
        descriptor_facts: object_field_rmw_descriptor_facts(
            parsed,
            mixed_local_domains,
            stable_callee_preloads,
        ),
        own_segment_fact_count: object_field_rmw_own_segment_fact_count(segments),
        own_segment_facts,
        multi_receiver_own_segment_candidate_count,
    }
}

fn packed_read_i64_reduction_sites(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    spectral_pair_length_fact_requirements: &[SpectralPairLengthFactRequirement],
    packed_read_bounded_index_sites: &[PackedReadBoundedIndexSite],
    packed_read_affine_index_groups: &[PackedReadAffineIndexGroup],
    packed_read_affine_loop_bound_proofs: &[PackedReadAffineLoopBoundProof],
) -> std::collections::HashSet<usize> {
    let packed_read_elision_sites = packed_read_elision_site_indices_with_spectral_pair(
        parsed,
        mixed_local_domains,
        spectral_pair_length_fact_requirements,
    );
    let packed_read_bounded_fast_sites: std::collections::HashSet<usize> =
        packed_read_bounded_index_sites
            .iter()
            .map(|site| site.site_index)
            .collect();
    let packed_read_affine_fast_sites: std::collections::HashSet<usize> =
        packed_read_affine_index_groups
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
    packed_read_elision_sites
        .into_iter()
        .filter(|site| {
            packed_read_bounded_fast_sites.contains(site)
                || packed_read_affine_fast_sites.contains(site)
        })
        .collect()
}

pub(super) struct OsrStorebackSnapshotPrelude {
    pub(super) written_slots: HashSet<u16>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) snapshot_live_slots: Vec<usize>,
}

pub(super) fn osr_storeback_snapshot_prelude(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    osr_mode: bool,
    mixed_domain_osr: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    direct_call_leafs: &[DirectCallLeafSpec],
) -> Result<OsrStorebackSnapshotPrelude, String> {
    let mut written_slots = parsed_written_slots(parsed);
    if mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_DROP_POSTINC_TEMP_STOREBACK")
    {
        for slot in postinc_temp_storeback_exclusions(parsed) {
            written_slots.remove(&slot);
        }
    }
    if mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_RESULT_STOREBACK_ELISION")
    {
        for slot in string_charcode_result_storeback_exclusions(parsed) {
            written_slots.remove(&slot);
        }
    }
    let string_charcode_i64_index_store_written = mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_INDEX")
        && !string_charcode_length_bound_index_slots(parsed).is_empty();
    let mut storeback_slots = if osr_mode {
        osr_storeback_slots_for(
            mixed_domain_osr,
            locals.len(),
            &written_slots,
            string_charcode_i64_index_store_written,
        )
    } else {
        Vec::new()
    };
    if let Some(contract) = scalar_storeback_contract {
        storeback_slots = scalar_storeback_contract_storeback_slots(contract);
    }
    if osr_mode {
        for slot in captured_lcg_seed_local_storeback_slots(direct_call_leafs) {
            let slot = usize::from(slot);
            if !storeback_slots.contains(&slot) {
                storeback_slots.push(slot);
            }
        }
        storeback_slots.sort_unstable();
    }
    if osr_mode {
        remove_substr_length_carrier_slots(&mut storeback_slots, parsed);
        if let Some(slot) = storeback_slots
            .iter()
            .copied()
            .find(|slot| *slot >= locals.len())
        {
            return Err(format!(
                "OSR storeback slot {slot} exceeds local count {}; refusing stale storeback contract",
                locals.len()
            ));
        }
    }
    let mut snapshot_live_slots = if osr_mode {
        osr_snapshot_live_slots_for(parsed, locals.len(), &storeback_slots)
    } else {
        Vec::new()
    };
    if osr_mode {
        snapshot_live_slots = osr_snapshot_live_slots_policy_only_arguments_narrowed(
            parsed,
            locals,
            snapshot_live_slots,
        );
        remove_substr_length_carrier_slots(&mut snapshot_live_slots, parsed);
    }
    Ok(OsrStorebackSnapshotPrelude {
        written_slots,
        storeback_slots,
        snapshot_live_slots,
    })
}

pub(super) struct OsrScalarPayloadPrelude {
    pub(super) payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) snapshot_live_slots: Vec<usize>,
}

pub(super) fn osr_scalar_payload_prelude(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    written_slots: &HashSet<u16>,
    mut storeback_slots: Vec<usize>,
    mut snapshot_live_slots: Vec<usize>,
) -> OsrScalarPayloadPrelude {
    let mut payload_slots = if let Some(contract) = scalar_return_contract {
        contract.payload_slots.clone()
    } else if let Some(contract) = scalar_storeback_contract {
        contract.payload_slots.clone()
    } else {
        scalar_osr_payload_slots_for(
            osr_mode,
            typed_i64,
            mixed_domain_osr,
            parsed,
            &snapshot_live_slots,
            written_slots,
            locals.len(),
        )
    };
    if osr_mode && mixed_domain_osr && !typed_i64 {
        if let Some((
            source_slot,
            token_slot,
            p_slot,
            exports_slot,
            functions_slot,
            constants_slot,
            checksum_slot,
        )) = parsed.iter().find_map(|(_, op)| match op {
            ParsedOp::Site874WordRunContinuationProduce {
                source_slot,
                token_slot,
                p_slot,
                exports_slot,
                functions_slot,
                constants_slot,
                checksum_slot,
            } => Some((
                *source_slot,
                *token_slot,
                *p_slot,
                *exports_slot,
                *functions_slot,
                *constants_slot,
                *checksum_slot,
            )),
            _ => None,
        }) {
            payload_slots = vec![
                usize::from(source_slot),
                usize::from(token_slot),
                usize::from(p_slot),
                usize::from(exports_slot),
                usize::from(functions_slot),
                usize::from(constants_slot),
                usize::from(checksum_slot),
            ];
        }
        if scalar_storeback_contract.is_none() {
            if let Some((source_slot, cursor_slot, count_slot, hash_slot)) =
                scanner_word_charcode_count_hash_generic_slots(parsed)
            {
                payload_slots = vec![
                    usize::from(source_slot),
                    usize::from(cursor_slot),
                    usize::from(count_slot),
                    usize::from(hash_slot),
                ];
                storeback_slots = vec![
                    usize::from(cursor_slot),
                    usize::from(count_slot),
                    usize::from(hash_slot),
                ];
                snapshot_live_slots =
                    osr_snapshot_live_slots_for(parsed, locals.len(), &storeback_slots);
                snapshot_live_slots = osr_snapshot_live_slots_policy_only_arguments_narrowed(
                    parsed,
                    locals,
                    snapshot_live_slots,
                );
                remove_substr_length_carrier_slots(&mut snapshot_live_slots, parsed);
            }
        }
    }
    if osr_mode {
        remove_substr_length_carrier_slots(&mut payload_slots, parsed);
    }
    if osr_mode && !mixed_domain_osr && !payload_slots.is_empty() {
        let narrowed_storeback = pure_numeric_scalar_osr_storeback_slots_for(
            parsed,
            written_slots,
            &payload_slots,
            locals.len(),
        );
        if !narrowed_storeback.is_empty() {
            storeback_slots = narrowed_storeback;
            snapshot_live_slots =
                osr_snapshot_live_slots_for(parsed, locals.len(), &storeback_slots);
            snapshot_live_slots = osr_snapshot_live_slots_policy_only_arguments_narrowed(
                parsed,
                locals,
                snapshot_live_slots,
            );
            remove_substr_length_carrier_slots(&mut snapshot_live_slots, parsed);
        }
    }
    OsrScalarPayloadPrelude {
        payload_slots,
        storeback_slots,
        snapshot_live_slots,
    }
}

pub(super) fn enforce_write_only_setindex_osr_policy(
    parsed: &[(usize, ParsedOp)],
    osr_mode: bool,
    preflight_has_setindex: bool,
    preflight_has_read: bool,
    buildstring_branch_side_exit_trip_for_lowering: bool,
    payload_slots: &[usize],
    storeback_slots: &[usize],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Result<(), String> {
    let typed_array_storeback_ready = typed_array_write_only_setindex_osr_ready(
        parsed,
        payload_slots,
        storeback_slots,
        typed_array_kind_specs,
    );
    let typed_array_void_completion_ready = typed_array_void_completion_setindex_osr_ready(
        parsed,
        payload_slots,
        storeback_slots,
        typed_array_kind_specs,
    );
    let byte_xor_storeback_shape =
        typed_array_byte_xor_setindex_storeback_shape_probe(parsed, typed_array_kind_specs);
    let constant_overwrite_ready = write_only_setindex_constant_overwrite_osr_ready(parsed);
    let dense_append_ready = write_only_setindex_dense_append_growth_osr_ready(parsed);
    if env_flag_truthy("CRUFT_LEJIT_WRITE_ONLY_SETINDEX_POLICY_TRACE")
        && osr_mode
        && preflight_has_setindex
        && !preflight_has_read
    {
        eprintln!(
            "[lejit-write-only-setindex-policy] parsed_ops={} payload_slots={payload_slots:?} storeback_slots={storeback_slots:?} typed_array_ready={typed_array_storeback_ready} typed_array_void_completion={typed_array_void_completion_ready} byte_xor={byte_xor_storeback_shape} constant_overwrite={constant_overwrite_ready} dense_append={dense_append_ready} string_charcode={} buildstring_trip={buildstring_branch_side_exit_trip_for_lowering}",
            parsed.len(),
            string_charcode_write_only_setindex_osr_ready(parsed),
        );
    }
    if osr_mode
        && preflight_has_setindex
        && !preflight_has_read
        && env_flag_enabled_by_default("CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR")
        && !typed_array_storeback_ready
        && !typed_array_void_completion_ready
        && !constant_overwrite_ready
        && !dense_append_ready
        && !string_charcode_write_only_setindex_osr_ready(parsed)
        && !buildstring_branch_side_exit_trip_for_lowering
    {
        if byte_xor_storeback_shape {
            return Err(
                "typed-array byte XOR SetIndex storeback shape formed; execution refused pending P-WBM-BYTE-XOR-STOREBACK mutation/deopt contract"
                    .to_string(),
            );
        }
        return Err(
            "write-only SetIndex OSR skipped: append/length-growth loops deopt immediately; opt out with CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR=0"
                .to_string(),
        );
    }
    Ok(())
}

pub(super) struct OsrScalarContinuationPolicy {
    pub(super) scalar_i64_payload: bool,
    pub(super) scalar_single_return_slot: Option<usize>,
}

pub(super) fn osr_scalar_continuation_policy(
    parsed: &[(usize, ParsedOp)],
    osr_mode: bool,
    typed_i64: bool,
    mixed_domain_osr: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    payload_slots: &[usize],
    storeback_slots: &[usize],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Result<OsrScalarContinuationPolicy, String> {
    let scalar_i64_payload = if let Some(contract) = scalar_return_contract {
        !contract.i64_payload_slots.is_empty()
            && contract.i64_payload_slots == contract.payload_slots
            && matches!(contract.i64_payload_slots.len(), 2 | 3 | 4)
    } else if let Some(contract) = scalar_storeback_contract {
        !contract.i64_payload_slots.is_empty()
            && contract.i64_payload_slots == contract.payload_slots
            && matches!(contract.i64_payload_slots.len(), 2 | 4)
    } else {
        scalar_osr_i64_payload_enabled(payload_slots, mixed_local_domains)
    };
    let has_site874_word_run_continuation_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::Site874WordRunContinuationProduce { .. }));
    let has_identifier_keyword_continuation_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::IdentifierKeywordContinuationProduce { .. }));
    let has_numeric_literal_continuation_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::NumericLiteralContinuationProduce { .. }));
    let has_whitespace_comment_scanner_body_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::WhitespaceCommentScannerBodyProduce { .. }));
    let scanner_word_charcode_count_hash_safe =
        scanner_word_charcode_count_hash_generic_safe(parsed);
    if env_flag_truthy("CRUFT_LEJIT_IDENTIFIER_BOOLEAN_CONTINUATION_TRACE") {
        let contract = identifier_boolean_continuation_contract(parsed);
        let ops = contract.is_none().then(|| {
            parsed
                .iter()
                .map(|(pc, op)| format!("{pc}:{op:?}"))
                .collect::<Vec<_>>()
                .join(";")
        });
        eprintln!(
            "[identifier-boolean-continuation-contract] contract={contract:?} ops={} execute=false",
            ops.as_deref().unwrap_or("<matched>")
        );
    }
    if osr_mode
        && mixed_domain_osr
        && !typed_i64
        && !scanner_predicate_materialized_slots(parsed).is_empty()
        && !has_site874_word_run_continuation_produce
        && !has_identifier_keyword_continuation_produce
        && !has_numeric_literal_continuation_produce
        && !has_whitespace_comment_scanner_body_produce
        && !scanner_word_charcode_count_hash_safe
    {
        return Err(
            "scanner predicate materialization requires a generated scanner continuation payload; refusing generic mixed-domain OSR before IR emission (P-LEJIT-V8-WEBTOOLING-ACORN-GENERATED-SCANNER-CONTINUATION-SIX-SLOT-PAYLOAD-2026-09-15)"
                .to_string(),
        );
    }
    let scalar_single_return_slot = if let Some(contract) = scalar_return_contract {
        Some(contract.return_slot)
    } else if osr_mode
        && scalar_storeback_contract.is_none()
        && !payload_slots.is_empty()
        && matches!(payload_slots.len(), 2 | 4)
        && env_flag_enabled_by_default("CRUFT_LEJIT_SCALAR_OSR_SINGLE_RETURN")
        && !osr_region_may_deopt(parsed)
        && !has_site874_word_run_continuation_produce
        && !has_identifier_keyword_continuation_produce
        && !has_numeric_literal_continuation_produce
        && !has_whitespace_comment_scanner_body_produce
    {
        storeback_slots.first().copied()
    } else {
        None
    };
    Ok(OsrScalarContinuationPolicy {
        scalar_i64_payload,
        scalar_single_return_slot,
    })
}

pub(super) struct MixedWidthStorebackAbiFacts {
    pub(super) mixed_width_storeback_abi: bool,
    pub(super) site338_mixed_width_storeback_abi: bool,
    pub(super) site182_mixed_width_storeback_abi: bool,
    pub(super) nbody_object_pair_mixed_width_storeback_abi: bool,
    pub(super) arrow_prefix_mixed_width_storeback_abi: bool,
    pub(super) helper_coercion_mixed_width_storeback_abi: bool,
    pub(super) dynamic_call_mixed_width_storeback_abi: bool,
}

pub(super) fn mixed_width_storeback_abi_facts(
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
) -> MixedWidthStorebackAbiFacts {
    let site338_mixed_width_storeback_abi = scalar_storeback_contract.is_some_and(|contract| {
        ((contract.payload_slots == [3, 7, 14, 15, 16, 17, 18, 19, 20]
            || contract.payload_slots == [7, 14, 15, 16, 17, 18, 19, 20])
            && contract.i64_payload_slots == [18, 19, 20]
            && contract.storeback_slots.as_deref() == Some(&[14, 15, 16, 17, 18]))
            || (contract.payload_slots == [8, 12, 13, 14, 15, 16, 17, 18, 19]
                && contract.i64_payload_slots == [17, 18, 19]
                && contract.storeback_slots.as_deref() == Some(&[13, 14, 15, 16, 17]))
            || (contract.payload_slots == [2, 3, 4, 7, 8]
                && contract.i64_payload_slots == [7, 8]
                && contract.storeback_slots.as_deref() == Some(&[2, 3, 4, 7, 8]))
            || (contract.payload_slots == [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]
                && contract.i64_payload_slots == [2, 5, 6, 7, 13]
                && contract.storeback_slots.as_deref() == Some(&[2, 5, 6, 7]))
            || (contract.payload_slots == [1, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]
                && contract.i64_payload_slots == [6, 9, 10, 11, 17]
                && contract.storeback_slots.as_deref() == Some(&[6, 9, 10, 11]))
    });
    let site182_mixed_width_storeback_abi = scalar_storeback_contract.is_some_and(|contract| {
        contract.payload_slots == [0, 1, 2, 3, 4, 7, 8, 9]
            && contract.i64_payload_slots == [7, 8]
            && contract.object_payload_slots == [0, 1, 9]
            && contract.storeback_slots.as_deref() == Some(&[2, 3, 4, 7, 8])
    });
    let nbody_object_pair_mixed_width_storeback_abi =
        scalar_storeback_contract.is_some_and(|contract| {
            contract.payload_slots == [0, 1, 3, 4, 5, 6, 7, 8]
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots == [0, 3, 5]
                && contract.storeback_slots.as_deref() == Some(&[1, 4, 5, 6, 7, 8])
        });
    let arrow_prefix_mixed_width_storeback_abi =
        scalar_storeback_contract.is_some_and(|contract| {
            contract.payload_slots == [6, 7, 12, 13, 16, 19]
                && contract.i64_payload_slots == [7, 16, 19]
                && contract.object_payload_slots == [6, 12, 13]
                && contract.storeback_slots.as_deref() == Some(&[7])
        });
    let helper_coercion_mixed_width_storeback_abi =
        scalar_storeback_contract.is_some_and(|contract| {
            contract.payload_slots == [1, 2, 3]
                && contract.i64_payload_slots == [1]
                && contract.object_payload_slots == [1]
                && contract.storeback_slots.as_deref() == Some(&[2, 3])
        });
    let dynamic_call_mixed_width_storeback_abi =
        scalar_storeback_contract.is_some_and(|contract| {
            let compact_string_f64_shape = contract.payload_slots.len() == 4
                && contract.string_payload_slots.len() == 1
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    slots.len() == 3
                        && slots.iter().all(|slot| {
                            contract.payload_slots.contains(slot)
                                && !contract.string_payload_slots.contains(slot)
                        })
                });
            if compact_string_f64_shape {
                return true;
            }
            let compact_string_head_numeric_tail_shape = contract.payload_slots.len() >= 2
                && contract.string_payload_slots.len() == 1
                && contract.string_payload_slots[0] == contract.payload_slots[0]
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && !slots.contains(&contract.payload_slots[0])
                        && slots
                            .iter()
                            .all(|slot| contract.payload_slots.contains(slot))
                });
            if compact_string_head_numeric_tail_shape {
                return true;
            }
            let compact_string_object_numeric_tail_shape = contract.payload_slots.len() == 3
                && contract.string_payload_slots == [contract.payload_slots[0]]
                && contract.object_payload_slots == [contract.payload_slots[1]]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref() == Some(&[contract.payload_slots[2]]);
            if compact_string_object_numeric_tail_shape {
                return true;
            }
            let compact_string_middle_numeric_shape = contract.payload_slots.len() == 3
                && contract.string_payload_slots.as_slice() == [contract.payload_slots[1]]
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && slots.iter().all(|slot| {
                            contract.payload_slots.contains(slot)
                                && !contract.string_payload_slots.contains(slot)
                        })
                });
            if compact_string_middle_numeric_shape {
                return true;
            }
            let compact_string_head_f64_tail_shape = contract.payload_slots.len() == 5
                && contract.string_payload_slots.len() == 1
                && contract.string_payload_slots[0] == contract.payload_slots[0]
                && contract.i64_payload_slots.is_empty()
                && contract
                    .object_payload_slots
                    .iter()
                    .all(|slot| contract.payload_slots.contains(slot))
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && !slots.contains(&contract.payload_slots[0])
                        && slots
                            .iter()
                            .all(|slot| contract.payload_slots.contains(slot))
                });
            if compact_string_head_f64_tail_shape {
                return true;
            }
            let map_update_string_key_shape = contract.payload_slots.len() == 5
                && contract.string_payload_slots.len() == 1
                && contract.string_payload_slots[0] == contract.payload_slots[4]
                && contract.object_payload_slots.len() == 1
                && contract.object_payload_slots[0] == contract.payload_slots[1]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    slots == [contract.payload_slots[3]]
                        || slots == [contract.payload_slots[3], contract.payload_slots[4]]
                });
            if map_update_string_key_shape {
                return true;
            }
            let map_substr_update_string_tail_shape = contract.payload_slots.len() == 3
                && contract.string_payload_slots.len() == 1
                && contract.string_payload_slots[0] == contract.payload_slots[2]
                && contract.object_payload_slots.is_empty()
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref() == Some(&[contract.payload_slots[1]]);
            if map_substr_update_string_tail_shape {
                return true;
            }
            let object_second_no_storeback_shape = contract.payload_slots.len() == 5
                && contract.string_payload_slots.is_empty()
                && contract.object_payload_slots.len() == 1
                && contract.object_payload_slots[0] == contract.payload_slots[1]
                && contract.i64_payload_slots.is_empty()
                && contract
                    .storeback_slots
                    .as_deref()
                    .is_none_or(|slots| slots.is_empty());
            if object_second_no_storeback_shape {
                return true;
            }
            let map_update_string_key_with_stable_receiver_shape = contract.payload_slots.len()
                == 6
                && contract.string_payload_slots.len() == 2
                && contract.string_payload_slots[0] == contract.payload_slots[4]
                && contract.string_payload_slots[1] == contract.payload_slots[5]
                && contract.object_payload_slots.len() == 1
                && contract.object_payload_slots[0] == contract.payload_slots[1]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    slots == [contract.payload_slots[3]]
                        || slots == [contract.payload_slots[3], contract.payload_slots[4]]
                });
            if map_update_string_key_with_stable_receiver_shape {
                return true;
            }
            let object_head_stable_string_tail_shape = contract.payload_slots.len() == 4
                && contract.string_payload_slots.len() == 1
                && contract.string_payload_slots[0] == contract.payload_slots[3]
                && contract.object_payload_slots.len() == 1
                && contract.object_payload_slots[0] == contract.payload_slots[0]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && slots.iter().all(|slot| {
                            contract.payload_slots.contains(slot)
                                && !contract.object_payload_slots.contains(slot)
                                && !contract.string_payload_slots.contains(slot)
                        })
                });
            if object_head_stable_string_tail_shape {
                return true;
            }
            let object_head_string_middle_f64_tail_shape = contract.payload_slots.len() == 5
                && contract.object_payload_slots.len() == 1
                && contract.object_payload_slots[0] == contract.payload_slots[0]
                && contract.string_payload_slots.len() == 1
                && contract.string_payload_slots[0] == contract.payload_slots[2]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && slots.iter().all(|slot| {
                            contract.payload_slots.contains(slot)
                                && !contract.object_payload_slots.contains(slot)
                                && !contract.string_payload_slots.contains(slot)
                        })
                });
            if object_head_string_middle_f64_tail_shape {
                return true;
            }
            let object_head_string_second_f64_tail_shape = contract.payload_slots.len() == 5
                && contract.object_payload_slots == [contract.payload_slots[0]]
                && contract.string_payload_slots == [contract.payload_slots[1]]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref()
                    == Some(&[
                        contract.payload_slots[2],
                        contract.payload_slots[3],
                        contract.payload_slots[4],
                    ]);
            if object_head_string_second_f64_tail_shape {
                return true;
            }
            let string_pair_object_pair_f64_tail_shape = contract.payload_slots.len() == 5
                && contract.i64_payload_slots.is_empty()
                && contract.string_payload_slots
                    == [contract.payload_slots[0], contract.payload_slots[1]]
                && contract.object_payload_slots
                    == [contract.payload_slots[2], contract.payload_slots[3]]
                && contract
                    .storeback_slots
                    .as_deref()
                    .is_none_or(|slots| slots.is_empty());
            if string_pair_object_pair_f64_tail_shape {
                return true;
            }
            let object_separated_no_storeback_shape = contract.payload_slots.len() == 4
                && contract.string_payload_slots.is_empty()
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots
                    == [contract.payload_slots[0], contract.payload_slots[2]]
                && contract
                    .storeback_slots
                    .as_deref()
                    .is_none_or(|slots| slots.is_empty());
            if object_separated_no_storeback_shape {
                return true;
            }
            let object_pair_head_no_storeback_shape = contract.payload_slots.len() == 4
                && contract.string_payload_slots.is_empty()
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots
                    == [contract.payload_slots[0], contract.payload_slots[1]]
                && contract
                    .storeback_slots
                    .as_deref()
                    .is_none_or(|slots| slots.is_empty());
            if object_pair_head_no_storeback_shape {
                return true;
            }
            let identifier_keyword_six_slot_shape = contract.payload_slots.len() == 6
                && contract.i64_payload_slots.len() == 1
                && contract.object_payload_slots.is_empty()
                && contract.string_payload_slots.len() == 2
                && contract.string_payload_slots[0] == contract.payload_slots[0]
                && contract.string_payload_slots[1] == contract.payload_slots[1]
                && contract.i64_payload_slots[0] == contract.payload_slots[2]
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    slots.len() == 5
                        && !slots.contains(&contract.payload_slots[0])
                        && slots
                            .iter()
                            .all(|slot| contract.payload_slots.contains(slot))
                });
            if identifier_keyword_six_slot_shape {
                return true;
            }
            let string_object_head_twelve_slot_shape = contract.payload_slots.len() == 12
                && contract.string_payload_slots.len() == 2
                && contract.string_payload_slots[0] == contract.payload_slots[0]
                && contract.string_payload_slots[1] == contract.payload_slots[1]
                && contract.object_payload_slots.len() == 3
                && contract.object_payload_slots[0] == contract.payload_slots[2]
                && contract.object_payload_slots[1] == contract.payload_slots[3]
                && contract.object_payload_slots[2] == contract.payload_slots[4]
                && contract.i64_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && slots.iter().all(|slot| {
                            contract.payload_slots.contains(slot)
                                && !contract.string_payload_slots.contains(slot)
                                && !contract.object_payload_slots.contains(slot)
                        })
                });
            if string_object_head_twelve_slot_shape {
                return true;
            }
            let object_f64_storeback_shape = !contract.object_payload_slots.is_empty()
                && contract.string_payload_slots.is_empty()
                && contract.i64_payload_slots.is_empty()
                && contract
                    .object_payload_slots
                    .iter()
                    .all(|slot| contract.payload_slots.contains(slot))
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && slots
                            .iter()
                            .all(|slot| contract.payload_slots.contains(slot))
                });
            if object_f64_storeback_shape {
                return true;
            }
            if !env_flag_truthy("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS") {
                return false;
            }
            let top_level_shape = contract.payload_slots == (0..=22).collect::<Vec<_>>()
                && contract.i64_payload_slots == [9];
            let shifted_function_shape = contract.payload_slots == (0..=23).collect::<Vec<_>>()
                && contract.i64_payload_slots == [10];
            let identifier_keyword_shape = contract.payload_slots == (0..=17).collect::<Vec<_>>()
                && contract.i64_payload_slots == [8];
            let nbody_site484_object_f64_shape = contract.payload_slots
                == [
                    0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                ]
                && contract.i64_payload_slots.is_empty()
                && contract.object_payload_slots == [0, 3, 5, 11, 13, 15, 17, 19, 21]
                && contract.string_payload_slots.is_empty()
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    slots
                        == [
                            4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                        ]
                });
            (contract.object_payload_slots.is_empty()
                && (top_level_shape || shifted_function_shape || identifier_keyword_shape)
                || nbody_site484_object_f64_shape)
                && contract.storeback_slots.as_deref().is_some_and(|slots| {
                    !slots.is_empty()
                        && slots
                            .iter()
                            .all(|slot| contract.payload_slots.contains(slot))
                })
        });
    let mixed_width_storeback_abi = site338_mixed_width_storeback_abi
        || site182_mixed_width_storeback_abi
        || nbody_object_pair_mixed_width_storeback_abi
        || arrow_prefix_mixed_width_storeback_abi
        || helper_coercion_mixed_width_storeback_abi
        || dynamic_call_mixed_width_storeback_abi;
    MixedWidthStorebackAbiFacts {
        mixed_width_storeback_abi,
        site338_mixed_width_storeback_abi,
        site182_mixed_width_storeback_abi,
        nbody_object_pair_mixed_width_storeback_abi,
        arrow_prefix_mixed_width_storeback_abi,
        helper_coercion_mixed_width_storeback_abi,
        dynamic_call_mixed_width_storeback_abi,
    }
}

pub(super) struct MetadataAbiFacts {
    pub(super) typed_array_metadata_abi_slot: Option<u16>,
    pub(super) typed_array_metadata_mixed_abi: bool,
    pub(super) packed_array_metadata_abi_slot: Option<u16>,
}

pub(super) fn metadata_abi_facts(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    osr_mode: bool,
    typed_array_direct_read: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_single_return_slot: Option<usize>,
    scalar_i64_payload: bool,
    payload_slots: &[usize],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> MetadataAbiFacts {
    let typed_array_metadata_abi_slot = if osr_mode
        && typed_array_direct_read
        && scalar_return_contract.is_some()
        && scalar_single_return_slot.is_some()
        && payload_slots.len() == 9
        && typed_array_kind_specs.len() == 1
        && env_flag_truthy("CRUFT_LEJIT_TYPED_ARRAY_METADATA_ABI")
    {
        Some(typed_array_kind_specs[0].receiver_slot)
    } else {
        None
    };
    let typed_array_metadata_mixed_abi = typed_array_metadata_abi_slot.is_some()
        && env_flag_truthy("CRUFT_LEJIT_TYPED_ARRAY_MIXED_BOUND_ABI")
        && scalar_return_contract.is_some_and(|contract| {
            contract.payload_slots == [0, 1, 4, 5, 6, 7, 8, 9, 10]
                && contract.i64_payload_slots == [1, 5, 6, 7, 8, 9, 10]
        });
    let packed_array_metadata_abi_slot = if osr_mode
        && scalar_return_contract.is_some()
        && scalar_single_return_slot.is_some()
        && scalar_i64_payload
        && env_flag_enabled_by_default("CRUFT_LEJIT_PACKED_ARRAY_METADATA_ABI")
    {
        let sites: HashSet<usize> = packed_read_elision_site_indices(parsed, mixed_local_domains)
            .into_iter()
            .collect();
        let receiver_slots = packed_read_i64_reduction_receiver_slots(parsed, &sites);
        if receiver_slots.len() == 1
            && scalar_return_contract.is_some_and(|contract| {
                contract
                    .i64_payload_slots
                    .contains(&(receiver_slots[0] as usize))
                    && matches!(contract.payload_slots.len(), 3 | 4)
            })
        {
            Some(receiver_slots[0])
        } else {
            None
        }
    } else {
        None
    };
    MetadataAbiFacts {
        typed_array_metadata_abi_slot,
        typed_array_metadata_mixed_abi,
        packed_array_metadata_abi_slot,
    }
}

pub(super) struct GetPropPrebindFacts {
    pub(super) has_getprop: bool,
    pub(super) has_getprop_truthy: bool,
    pub(super) has_getprop_string: bool,
    pub(super) has_getprop_object: bool,
    pub(super) has_getprop_object_or_null: bool,
}

pub(super) fn getprop_prebind_facts(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) -> GetPropPrebindFacts {
    let has_getprop = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(_)));
    let has_getprop_truthy = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetPropTruthyOnObject(_)));
    let has_getprop_string = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetPropStringOnObject(_)));
    let has_getprop_feeds_index_receiver =
        parsed
            .windows(3)
            .any(|window| match (&window[0].1, &window[1].1, &window[2].1) {
                (
                    ParsedOp::GetPropOnObject(_),
                    ParsedOp::PushI32(_)
                    | ParsedOp::PushConst(_)
                    | ParsedOp::LoadLocal(_)
                    | ParsedOp::LoadArg(_),
                    ParsedOp::GetIndexOnObject,
                ) => true,
                _ => false,
            });
    let has_getprop_feeds_property_receiver = parsed.windows(2).any(|window| {
        matches!(
            (&window[0].1, &window[1].1),
            (
                ParsedOp::GetPropOnObject(_),
                ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_)
            )
        )
    });
    let has_getprop_object = parsed.iter().enumerate().any(|(parsed_idx, (_, op))| {
        matches!(op, ParsedOp::StableHelperObjectPropArg { .. })
            || has_getprop_feeds_index_receiver
            || has_getprop_feeds_property_receiver
            || getprop_result_flows_to_stored_forof_fastnext_method(parsed, parsed_idx)
            || getprop_result_flows_to_object_method_call(parsed, parsed_idx)
            || getprop_result_flows_to_object_equality_compare(parsed, parsed_idx)
            || getprop_result_flows_to_entry_this_constructor_field_store(parsed, parsed_idx)
            || ((loop_suffix_probe_enabled() || straight_line_publication_probe_enabled())
                && matches!(
                    op,
                    ParsedOp::GetPropOnObject(prop_idx)
                        if matches!(
                            constants.get(*prop_idx),
                            Some(Constant::String(s)) if matches!(s.as_str(), "_buffers" | "buffer")
                        )
                ))
            || matches!(
                op,
                ParsedOp::HostNativeObjectProp {
                    object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                    prop_idx,
                } if matches!(
                    constants.get(*prop_idx),
                    Some(Constant::String(s)) if s.as_str() == "buffer"
                )
            )
    });
    let has_getprop_object_or_null = parsed.windows(4).any(|window| {
        matches!(
            (&window[0].1, &window[1].1, &window[2].1, &window[3].1),
            (
                ParsedOp::GetPropOnObject(_),
                ParsedOp::PushNull,
                ParsedOp::StrictNe,
                ParsedOp::JumpIfFalse(_)
            )
        )
    }) || parsed.windows(2).any(|window| {
        matches!(
            (&window[0].1, &window[1].1),
            (
                ParsedOp::GetPropOnObject(_),
                ParsedOp::CallDirect { arity: 1, .. }
            )
        )
    });
    GetPropPrebindFacts {
        has_getprop,
        has_getprop_truthy,
        has_getprop_string,
        has_getprop_object,
        has_getprop_object_or_null,
    }
}

pub(super) struct LoweringFactScan {
    pub(super) has_cwc_string_prop_length: bool,
    pub(super) has_cwc_boolean_prop_as_number: bool,
    pub(super) has_string_prop_strict_eq: bool,
    pub(super) has_string_local_const_strict_eq: bool,
    pub(super) has_string_local_strict_eq: bool,
    pub(super) has_entry_this_string_prop_const_strict_eq: bool,
    pub(super) has_call_direct2_prop_predicate: bool,
    pub(super) has_call_object_method1_obj_bool: bool,
    pub(super) has_call_object_method1_mixed_bool: bool,
    pub(super) has_call_object_method1_mixed_numret: bool,
    pub(super) has_call_object_method1_mixed_objret: bool,
    pub(super) has_call_object_method1_mixed_void: bool,
    pub(super) has_call_object_method2_mixed_bool: bool,
    pub(super) has_call_object_method2_mixed_objret: bool,
    pub(super) has_call_object_method2_mixed_void: bool,
    pub(super) has_call_object_method3_mixed_bool: bool,
    pub(super) has_call_object_method3_mixed_objret: bool,
    pub(super) has_call_object_method5_mixed_objret: bool,
    pub(super) has_call_object_method4_mixed_objret: bool,
    pub(super) has_call_object_method4_mixed_bool: bool,
    pub(super) has_call_object_method4_mixed_void: bool,
    pub(super) has_call_object_method6_mixed_void: bool,
    pub(super) has_stable_function_call3_mixed: bool,
    pub(super) has_stable_function_call2_mixed: bool,
    pub(super) has_call_object_method1_obj_void: bool,
    pub(super) has_host_method2_void: bool,
    pub(super) has_host_map_string_key_increment: bool,
    pub(super) has_host_map_substr_key_increment: bool,
    pub(super) has_destructuring_iter_open_obj: bool,
    pub(super) has_destructuring_iter_close: bool,
    pub(super) has_call_object_method0_void: bool,
    pub(super) has_call_object_method0_objret: bool,
    pub(super) has_call_object_method0_numret: bool,
    pub(super) has_forof_fastnext: bool,
    pub(super) has_aria_parent_predicate_fusion: bool,
}

pub(super) fn lowering_fact_scan(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> LoweringFactScan {
    let has_cwc_string_prop_length = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CwcStringPropLength(_)));
    let has_cwc_boolean_prop_as_number = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CwcBooleanPropAsNumber(_)));
    let has_string_prop_strict_eq = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StringPropStrictEq { .. }));
    let has_string_local_const_strict_eq = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StringLocalConstStrictEq { .. }));
    let has_string_local_strict_eq = mixed_local_domains.is_some_and(|domains| {
        let has_owned_string_domain = domains
            .iter()
            .any(|domain| *domain == LocalDomain::OwnedStringResult);
        let has_equality_op = parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::StrictEq | ParsedOp::Eq | ParsedOp::StrictNe | ParsedOp::Ne
            )
        });
        (has_owned_string_domain && has_equality_op)
            || parsed.windows(3).any(|window| {
                let lhs = match &window[0].1 {
                    ParsedOp::LoadLocal(slot) | ParsedOp::LoadArg(slot) => *slot,
                    _ => return false,
                };
                let rhs = match &window[1].1 {
                    ParsedOp::LoadLocal(slot) | ParsedOp::LoadArg(slot) => *slot,
                    _ => return false,
                };
                if !matches!(
                    window[2].1,
                    ParsedOp::StrictEq | ParsedOp::Eq | ParsedOp::StrictNe | ParsedOp::Ne
                ) {
                    return false;
                }
                matches!(
                    (domains.get(usize::from(lhs)), domains.get(usize::from(rhs))),
                    (
                        Some(LocalDomain::OwnedStringResult),
                        Some(LocalDomain::OwnedStringResult)
                    )
                )
            })
    });
    let has_entry_this_string_prop_const_strict_eq = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::EntryThisStringPropConstStrictEq { .. }
                | ParsedOp::ObjectStringPropConstStrictEq { .. }
        )
    });
    let has_call_direct2_prop_predicate = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallDirect2PropPredicate { .. }));
    let has_call_object_method1_obj_bool = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod1ObjBool { .. }));
    let has_call_object_method1_mixed_bool = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod1MixedBool { .. }));
    let has_call_object_method1_mixed_numret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod1MixedNumRet { .. }));
    let has_call_object_method1_mixed_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod1MixedObjRet { .. }));
    let has_call_object_method1_mixed_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod1MixedVoid { .. }));
    let has_call_object_method2_mixed_bool = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod2MixedBool { .. }));
    let has_call_object_method2_mixed_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod2MixedObjRet { .. }));
    let has_call_object_method2_mixed_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod2MixedVoid { .. }));
    let has_call_object_method3_mixed_bool = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod3MixedBool { .. }));
    let has_call_object_method3_mixed_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod3MixedObjRet { .. }));
    let has_call_object_method5_mixed_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod5MixedObjRet { .. }));
    let has_call_object_method4_mixed_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod4MixedObjRet { .. }));
    let has_call_object_method4_mixed_bool = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod4MixedBool { .. }));
    let has_call_object_method4_mixed_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod4MixedVoid { .. }));
    let has_call_object_method6_mixed_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod6MixedVoid { .. }));
    let has_stable_function_call3_mixed = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StableFunctionCall3Mixed { .. }));
    let has_stable_function_call2_mixed = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StableFunctionCall2Mixed { .. }));
    let has_call_object_method1_obj_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod1ObjVoid { .. }));
    let has_host_method2_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::HostNativeMethod2Void { .. }));
    let has_host_map_string_key_increment = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::HostNativeMapStringKeyIncrement { .. }));
    let has_host_map_substr_key_increment = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::HostNativeMapSubstrKeyIncrement { .. }
                | ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. }
        )
    });
    let has_destructuring_iter_open_obj = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::DestructuringIterOpenObj { .. }));
    let has_destructuring_iter_close = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::DestructuringIterClose { .. }));
    let has_call_object_method0_void = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0Void { .. }));
    let has_call_object_method0_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }));
    let has_call_object_method0_numret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0NumRet { .. }));
    let has_forof_fastnext = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }));
    let has_aria_parent_predicate_fusion = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::AriaParentPredicateFusion { .. }));
    LoweringFactScan {
        has_cwc_string_prop_length,
        has_cwc_boolean_prop_as_number,
        has_string_prop_strict_eq,
        has_string_local_const_strict_eq,
        has_string_local_strict_eq,
        has_entry_this_string_prop_const_strict_eq,
        has_call_direct2_prop_predicate,
        has_call_object_method1_obj_bool,
        has_call_object_method1_mixed_bool,
        has_call_object_method1_mixed_numret,
        has_call_object_method1_mixed_objret,
        has_call_object_method1_mixed_void,
        has_call_object_method2_mixed_bool,
        has_call_object_method2_mixed_objret,
        has_call_object_method2_mixed_void,
        has_call_object_method3_mixed_bool,
        has_call_object_method3_mixed_objret,
        has_call_object_method5_mixed_objret,
        has_call_object_method4_mixed_objret,
        has_call_object_method4_mixed_bool,
        has_call_object_method4_mixed_void,
        has_call_object_method6_mixed_void,
        has_stable_function_call3_mixed,
        has_stable_function_call2_mixed,
        has_call_object_method1_obj_void,
        has_host_method2_void,
        has_host_map_string_key_increment,
        has_host_map_substr_key_increment,
        has_destructuring_iter_open_obj,
        has_destructuring_iter_close,
        has_call_object_method0_void,
        has_call_object_method0_objret,
        has_call_object_method0_numret,
        has_forof_fastnext,
        has_aria_parent_predicate_fusion,
    }
}

pub(super) struct GetIndexPrebindFacts {
    pub(super) has_getindex: bool,
    pub(super) has_for_in_keys_object: bool,
    pub(super) has_getindex_stable_symbol_obj: bool,
    pub(super) has_in_owned_string_key_on_object: bool,
    pub(super) has_typed_array_length_ic: bool,
    pub(super) has_buffer_write_u32be_ic: bool,
    pub(super) has_buffer_write_u32le_ic: bool,
    pub(super) has_buffer_write_u8_ic: bool,
    pub(super) has_buffer_write_u16be_ic: bool,
    pub(super) has_buffer_write_u16le_ic: bool,
    pub(super) has_buffer_numeric_read_integer_bridge: bool,
    pub(super) buffer_write_u32be_const_direct: bool,
}

pub(super) fn getindex_prebind_facts(
    parsed: &[(usize, ParsedOp)],
    typed_array_direct_read: bool,
) -> GetIndexPrebindFacts {
    let has_getindex = parsed
        .iter()
        .any(|(_, op)| parsed_op_reads_indexed_heap(op));
    let has_for_in_keys_object = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::ForInKeysObject { .. }));
    let has_getindex_stable_symbol_obj = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetIndexStableSymbolObject { .. }));
    let has_in_owned_string_key_on_object = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::InOwnedStringKeyOnObject));
    let has_typed_array_length_ic = typed_array_direct_read
        && parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::IcPropertyGet(idx)
                if crate::ic_table::IC_TABLE[*idx as usize].key == "length")
        });
    let has_buffer_write_u32be_ic = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32BE")
    });
    let has_buffer_write_u32le_ic = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32LE")
    });
    let has_buffer_write_u8_ic = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt8")
    });
    let has_buffer_write_u16be_ic = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt16BE")
    });
    let has_buffer_write_u16le_ic = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcMethodCall(idx)
            if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt16LE")
    });
    let has_buffer_numeric_read_integer_bridge = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcMethodCall(idx)
            if buffer_numeric_read_method_bridge_symbol(crate::ic_table::IC_TABLE[*idx as usize].key).is_some())
    });
    let buffer_write_u32be_const_direct =
        has_buffer_write_u32be_ic && env_flag_truthy("CRUFT_LEJIT_BUFFER_WRITE_U32BE_CONST_DIRECT");
    GetIndexPrebindFacts {
        has_getindex,
        has_for_in_keys_object,
        has_getindex_stable_symbol_obj,
        has_in_owned_string_key_on_object,
        has_typed_array_length_ic,
        has_buffer_write_u32be_ic,
        has_buffer_write_u32le_ic,
        has_buffer_write_u8_ic,
        has_buffer_write_u16be_ic,
        has_buffer_write_u16le_ic,
        has_buffer_numeric_read_integer_bridge,
        buffer_write_u32be_const_direct,
    }
}

pub(super) struct WriteHelperPrebindFacts {
    pub(super) has_set_this_prop_bool: bool,
    pub(super) has_setindex: bool,
    pub(super) has_setglobal_var: bool,
}

pub(super) fn write_helper_prebind_facts(parsed: &[(usize, ParsedOp)]) -> WriteHelperPrebindFacts {
    let has_set_this_prop_bool = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::SetThisPropBoolAndPop { .. }));
    let has_setindex = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetIndexOnObject | ParsedOp::BranchJoinedSetIndexOnObject(_)
        )
    });
    let has_setglobal_var = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StoreScriptGlobalVar { .. }));
    WriteHelperPrebindFacts {
        has_set_this_prop_bool,
        has_setindex,
        has_setglobal_var,
    }
}

pub(super) struct DirectCallPrebindFacts {
    pub(super) has_call_direct: bool,
    pub(super) has_cold_throw_deopt: bool,
    pub(super) has_captured_call_leaf: bool,
    pub(super) has_captured_buffer_write_u32be_leaf: bool,
}

pub(super) fn direct_call_prebind_facts(parsed: &[(usize, ParsedOp)]) -> DirectCallPrebindFacts {
    let has_call_direct = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallDirect { .. }
                | ParsedOp::RegexpLiteralCreate { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                | ParsedOp::CallDirectLeaf3 { .. }
                | ParsedOp::CallDirect0ValueStoreDead { .. }
                | ParsedOp::CallDirect1ValueStoreDead { .. }
                | ParsedOp::CallDirect2ValueStoreDead { .. }
                | ParsedOp::CallDirect3ValueStoreDead { .. }
                | ParsedOp::CallDirect3NumRetStoreLocalDead { .. }
                | ParsedOp::CallDirect4ValueStoreDead { .. }
                | ParsedOp::CapturedUpvalueCall0 { .. }
                | ParsedOp::CapturedUpvalueCall0ObjRet { .. }
                | ParsedOp::CapturedUpvalueCall0ValueStoreDead { .. }
                | ParsedOp::CapturedUpvalueCall0PopTokenReturn { .. }
                | ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep { .. }
                | ParsedOp::CapturedUpvalueCall1 { .. }
                | ParsedOp::CapturedUpvalueCall1Const { .. }
                | ParsedOp::CapturedUpvalueStringFromCodePoint { .. }
                | ParsedOp::CapturedUpvaluePredicateCall2 { .. }
                | ParsedOp::CapturedUpvalueAffineCharCodeStrictEq { .. }
                | ParsedOp::CapturedUpvalueRangeHelperPredicate { .. }
                | ParsedOp::CapturedUpvalueAffineHelperConstStrictEq { .. }
                | ParsedOp::CapturedUpvalueAffineHelperConstStrictNe { .. }
                | ParsedOp::CapturedUpvalueAffineHelperPredicate { .. }
                | ParsedOp::CapturedCommentDirectiveHelper { .. }
                | ParsedOp::CapturedUpvalueCopyDead { .. }
                | ParsedOp::CapturedUpvalueConstStrictEq { .. }
                | ParsedOp::CapturedUpvalueStringConstStrictEq { .. }
                | ParsedOp::CapturedUpvalueBitmaskTruthy { .. }
                | ParsedOp::CapturedUpvalueNumericTruthyBitmaskKeepChain { .. }
                | ParsedOp::CapturedUpvalueBitOrStoreDead { .. }
                | ParsedOp::CapturedUpvalueAddStoreDead { .. }
                | ParsedOp::CapturedUpvaluePostIncStoreDead { .. }
                | ParsedOp::CapturedUpvalueGe { .. }
                | ParsedOp::CapturedUpvalueLt { .. }
                | ParsedOp::LocalCapturedUpvalueLt { .. }
                | ParsedOp::LocalCapturedUpvalueScaledLt { .. }
                | ParsedOp::CapturedUpvalueBool { .. }
                | ParsedOp::CapturedUpvalueNot { .. }
                | ParsedOp::ValueStoreKeep { .. }
                | ParsedOp::ValueStoreDead { .. }
                | ParsedOp::CallIndexedDirect1
                | ParsedOp::CallIndexedDirectLeaf1 { .. }
                | ParsedOp::CallIndexedDirectLeafSwitch1 { .. }
                | ParsedOp::HostNativeMethod1ObjRet { .. }
                | ParsedOp::HostNativeMethod2ObjRet { .. }
                | ParsedOp::HostNativeMethod2Void { .. }
                | ParsedOp::HostNativeMethod0NumRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::ArrayIsArrayStatic
                | ParsedOp::HostNativeMethod1String { .. }
                | ParsedOp::HostNativeMethod1OwnedString { .. }
                | ParsedOp::HostNativeMethod2String { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod2StringLenDirect { .. }
                | ParsedOp::HostNativeMethod4String { .. }
                | ParsedOp::HostGlobalObject { .. }
                | ParsedOp::HostNativeObjectProp { .. }
                | ParsedOp::HostNativeObjectMethod0 { .. }
                | ParsedOp::HostNativeObjectMethod1String { .. }
                | ParsedOp::CallObjectMethod1MixedString { .. }
                | ParsedOp::HostNativeConstructor1ObjRet { .. }
                | ParsedOp::StableConstructor0ObjRet { .. }
                | ParsedOp::StableConstructor1ObjRet { .. }
                | ParsedOp::StableConstructor2NumNumObjRet { .. }
                | ParsedOp::StableConstructor3ObjNumNumObjRet { .. }
                | ParsedOp::StableConstructor4ObjMixedNumNumObjRet { .. }
                | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                | ParsedOp::CallDirect2PropPredicate { .. }
                | ParsedOp::AriaParentPredicateFusion { .. }
        )
    });
    let has_cold_throw_deopt = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::ColdThrowDeopt { .. }));
    let has_captured_call_leaf = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallDirectLeaf {
                leaf: DirectCallLeaf::CapturedAddArgStore { .. }
                    | DirectCallLeaf::CapturedAddArgStoreVoid { .. }
                    | DirectCallLeaf::CapturedAdd3ArgStoreVoid { .. }
                    | DirectCallLeaf::CapturedTypeofNumberSinkStore { .. }
                    | DirectCallLeaf::CapturedConstNumberSinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw { .. }
                    | DirectCallLeaf::CapturedMaskedU8DecimalLenSinkStore { .. }
                    | DirectCallLeaf::CapturedMaskedU4DecimalLenSinkStore { .. }
                    | DirectCallLeaf::CapturedMaskedU10DecimalLenSinkStore { .. }
                    | DirectCallLeaf::CapturedLcgRatio { .. }
                    | DirectCallLeaf::CapturedStringCharCodeAt { .. }
                    | DirectCallLeaf::CapturedStringCharCodeAtUpvalueIndex { .. }
                    | DirectCallLeaf::CapturedCharCodeEqAdvance { .. }
                    | DirectCallLeaf::CapturedAsciiIdentAdvance { .. }
                    | DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                    | DirectCallLeaf::GuardedCapturedArg0SubConst { .. }
                    | DirectCallLeaf::GuardedCapturedArg0MulConst { .. }
                    | DirectCallLeaf::RuntimeCallDirect0NumRet { .. },
                ..
            } | ParsedOp::CallDirectLeafConstI32 {
                leaf: DirectCallLeaf::CapturedAddArgStore { .. }
                    | DirectCallLeaf::CapturedAddArgStoreVoid { .. }
                    | DirectCallLeaf::CapturedAdd3ArgStoreVoid { .. }
                    | DirectCallLeaf::CapturedTypeofNumberSinkStore { .. }
                    | DirectCallLeaf::CapturedConstNumberSinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw { .. }
                    | DirectCallLeaf::CapturedMaskedU8DecimalLenSinkStore { .. }
                    | DirectCallLeaf::CapturedMaskedU4DecimalLenSinkStore { .. }
                    | DirectCallLeaf::CapturedMaskedU10DecimalLenSinkStore { .. }
                    | DirectCallLeaf::CapturedStringCharCodeAt { .. }
                    | DirectCallLeaf::CapturedStringCharCodeAtUpvalueIndex { .. }
                    | DirectCallLeaf::CapturedCharCodeEqAdvance { .. }
                    | DirectCallLeaf::CapturedAsciiIdentAdvance { .. }
                    | DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                    | DirectCallLeaf::GuardedCapturedArg0SubConst { .. }
                    | DirectCallLeaf::GuardedCapturedArg0MulConst { .. },
                ..
            } | ParsedOp::CallDirectLeaf3 {
                leaf: DirectCallLeaf::CapturedAdd3ArgStoreVoid { .. },
                ..
            } | ParsedOp::FunctionCallDirectLeaf {
                leaf: DirectCallLeaf::CapturedAddArgStoreVoid { .. },
                ..
            }
        )
    }) || parsed.iter().any(|(_, op)| match op {
        ParsedOp::CallIndexedDirectLeaf1 { leaf, .. } => {
            matches!(leaf, DirectCallLeaf::GuardedCapturedArg0AddConst { .. })
        }
        ParsedOp::CallIndexedDirectLeafSwitch1 { leaves, .. } => leaves
            .iter()
            .any(|leaf| matches!(leaf, DirectCallLeaf::GuardedCapturedArg0AddConst { .. })),
        _ => false,
    });
    let has_captured_buffer_write_u32be_leaf = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallDirectLeaf {
                leaf: DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw { .. },
                ..
            } | ParsedOp::CallDirectLeafConstI32 {
                leaf: DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0Void { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw { .. }
                    | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw { .. },
                ..
            }
        )
    });
    DirectCallPrebindFacts {
        has_call_direct,
        has_cold_throw_deopt,
        has_captured_call_leaf,
        has_captured_buffer_write_u32be_leaf,
    }
}

pub(super) struct AllocationStringInitPrebindFacts {
    pub(super) has_mod: bool,
    pub(super) has_new_object: bool,
    pub(super) has_new_array: bool,
    pub(super) has_init_index: bool,
    pub(super) has_initprop_object: bool,
    pub(super) has_string_from_char_code: bool,
    pub(super) has_string_ctor: bool,
    pub(super) has_primitive_number_to_radix_string: bool,
    pub(super) has_string_literal: bool,
    pub(super) has_length_property_get: bool,
}

pub(super) fn allocation_string_init_prebind_facts(
    parsed: &[(usize, ParsedOp)],
    constants: &ConstantsPool,
) -> AllocationStringInitPrebindFacts {
    let has_mod = parsed.iter().any(|(_, op)| matches!(op, ParsedOp::Mod));
    let has_new_object = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::NewObjectLiteral { .. }));
    let has_new_array = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::NewArrayEmpty | ParsedOp::NewArrayLiteral { .. }
        )
    });
    let has_init_index = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::InitIndex { .. }));
    let has_initprop_object = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::InitPropStaticObject { .. }));
    let has_string_from_char_code = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallStringFromCharCode
                | ParsedOp::CallStringFromCharCodeMethod
                | ParsedOp::CapturedUpvalueStringFromCodePoint { .. }
                | ParsedOp::CallDirectLeaf {
                    leaf: DirectCallLeaf::StringFromCodePoint,
                    ..
                }
        )
    });
    let has_string_ctor = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CallStringCtor));
    let has_primitive_number_to_radix_string = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::PrimitiveNumberToRadixString { .. }));
    let has_string_literal = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::PushStringConst { .. }
                | ParsedOp::Site874TokenFinalizationAggregateProduce { .. }
                | ParsedOp::Site874WordRunContinuationProduce { .. }
                | ParsedOp::IdentifierKeywordContinuationProduce { .. }
                | ParsedOp::NumericLiteralContinuationProduce { .. }
                | ParsedOp::WhitespaceCommentScannerBodyProduce { .. }
        )
    });
    let has_length_property_get = parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::IcPropertyGet(idx)
            if crate::ic_table::IC_TABLE[*idx as usize].key == "length")
            || matches!(op, ParsedOp::GetPropOnObject(prop_idx)
                if constant_string_is(constants, *prop_idx, "length"))
    });
    AllocationStringInitPrebindFacts {
        has_mod,
        has_new_object,
        has_new_array,
        has_init_index,
        has_initprop_object,
        has_string_from_char_code,
        has_string_ctor,
        has_primitive_number_to_radix_string,
        has_string_literal,
        has_length_property_get,
    }
}

pub(super) struct ScannerStringPostAdmissionFacts {
    pub(super) has_owned_string_result_length: bool,
    pub(super) has_string_concat_owned_result: bool,
    pub(super) has_string_concat_owned_value: bool,
    pub(super) has_getindex_string: bool,
    pub(super) has_primitive_string_index_read: bool,
    pub(super) has_site874_token_finalization_aggregate_produce: bool,
    pub(super) has_site874_word_run_continuation_produce: bool,
    pub(super) has_identifier_keyword_continuation_produce: bool,
    pub(super) has_numeric_literal_continuation_produce: bool,
    pub(super) has_whitespace_comment_scanner_body_produce: bool,
    pub(super) has_to_number_index: bool,
    pub(super) has_regexp_match_length_add: bool,
    pub(super) regexp_match_length_consumers: Vec<RegexpMatchLengthConsumer>,
    pub(super) has_regexp_exec_global_object_or_null_ic: bool,
    pub(super) has_string_comma_if_truthy: bool,
}

pub(super) fn scanner_string_post_admission_facts(
    parsed: &[(usize, ParsedOp)],
    has_length_property_get: bool,
    has_regexp_exec_object_or_null_length_consumer: bool,
    regexp_exec_object_or_null_domain_ready: bool,
    admitted_regexp_exec_call_pcs_empty: bool,
) -> ScannerStringPostAdmissionFacts {
    let has_owned_string_result_length = has_length_property_get;
    let has_string_concat_owned_result = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::StringConcatOwnedResult { .. } | ParsedOp::StringConcatOwnedPair
        )
    });
    let has_string_concat_owned_value = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::StringConcatOwnedValue
                | ParsedOp::StringConcatValueOwned
                | ParsedOp::StringLiteralConcatValue { .. }
                | ParsedOp::StringConcatLocalValue { .. }
                | ParsedOp::StringConcatLocalValuePreserveRight { .. }
                | ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal { .. }
                | ParsedOp::CapturedUpvalueStringAdd { .. }
        )
    });
    let has_getindex_string = parsed.iter().enumerate().any(|(idx, (_, op))| {
        matches!(op, ParsedOp::GetIndexStringOnObject)
            || getindex_result_feeds_assigned_local_string_charcode_receiver(parsed, idx)
            || getindex_result_feeds_borrowed_string_direct_charcode_receiver(parsed, idx)
    }) || has_regexp_exec_object_or_null_length_consumer;
    let has_primitive_string_index_read = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::PrimitiveStringIndexRead { .. }));
    let has_site874_token_finalization_aggregate_produce = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::Site874TokenFinalizationAggregateProduce { .. }
        )
    });
    let has_site874_word_run_continuation_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::Site874WordRunContinuationProduce { .. }));
    let has_identifier_keyword_continuation_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::IdentifierKeywordContinuationProduce { .. }));
    let has_numeric_literal_continuation_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::NumericLiteralContinuationProduce { .. }));
    let has_whitespace_comment_scanner_body_produce = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::WhitespaceCommentScannerBodyProduce { .. }));
    let has_to_number_index = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::ToNumberIndexOnObject));
    let has_regexp_match_length_add = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::RegexpMatchLengthAdd { .. } | ParsedOp::RegexpLiteralMatchLengthAdd { .. }
        )
    });
    let regexp_match_length_consumers = regexp_match_length_consumers(parsed);
    let has_regexp_exec_global_object_or_null_ic =
        regexp_exec_object_or_null_domain_ready && !admitted_regexp_exec_call_pcs_empty;
    let has_string_comma_if_truthy = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StringCommaIfTruthy { .. }));
    ScannerStringPostAdmissionFacts {
        has_owned_string_result_length,
        has_string_concat_owned_result,
        has_string_concat_owned_value,
        has_getindex_string,
        has_primitive_string_index_read,
        has_site874_token_finalization_aggregate_produce,
        has_site874_word_run_continuation_produce,
        has_identifier_keyword_continuation_produce,
        has_numeric_literal_continuation_produce,
        has_whitespace_comment_scanner_body_produce,
        has_to_number_index,
        has_regexp_match_length_add,
        regexp_match_length_consumers,
        has_regexp_exec_global_object_or_null_ic,
        has_string_comma_if_truthy,
    }
}

pub(super) fn osr_region_deopt_reasons(parsed: &[(usize, ParsedOp)]) -> Vec<String> {
    parsed
        .iter()
        .filter_map(|(pc, op)| {
            let reason = match op {
                ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::IncI64
                | ParsedOp::DecI64 => "i64-overflow-or-domain",
                ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject => {
                    "indexed-read-helper"
                }
                ParsedOp::InOwnedStringKeyOnObject => "in-owned-string-key-helper",
                ParsedOp::SetIndexOnObject => "indexed-write-helper",
                ParsedOp::NewArrayEmpty
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. } => "array-allocation-or-init",
                ParsedOp::GetPropOnObject(_) | ParsedOp::SetPropOnObject(_) => "property-helper",
                ParsedOp::IcPropertyGet(_)
                | ParsedOp::IcMethodResolve(_)
                | ParsedOp::IcMethodCall(_) => "inline-cache-helper",
                ParsedOp::HostNativeMethod1ObjRet { .. }
                | ParsedOp::HostNativeMethod2ObjRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::HostNativeMethod1String { .. }
                | ParsedOp::HostNativeMethod2String { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod2StringLenDirect { .. }
                | ParsedOp::HostNativeMethod4String { .. }
                | ParsedOp::HostNativeObjectMethod0 { .. }
                | ParsedOp::HostNativeConstructor1ObjRet { .. }
                | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. } => "host-native-helper",
                ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. } => "direct-call-helper",
                ParsedOp::SpectralCallReadMulAccumulate { .. } => {
                    "spectral-call-read-mul-fused-deopt"
                }
                ParsedOp::CallDirectLeaf { leaf, .. }
                | ParsedOp::CallDirectLeafConstI32 { leaf, .. }
                    if direct_call_leaf_may_deopt(*leaf) =>
                {
                    "direct-call-leaf-deopt"
                }
                _ => return None,
            };
            Some(format!("{pc}:{reason}:{op:?}"))
        })
        .collect()
}

pub(super) fn osr_indexed_helper_boundary_facts(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> Vec<String> {
    let frame_array_meta_slots =
        frame_array_packed_metadata_receiver_slots(parsed, local_domains, &[]);
    let site135_read_edge_sites = site135_read_edge_admission_site_indices(parsed, local_domains);
    parsed
        .iter()
        .enumerate()
        .filter_map(|(site_index, (pc, op))| match op {
            ParsedOp::GetIndexOnObject => {
                let stack = simulate_block_stack(&parsed[..site_index])?;
                if stack.len() < 2 {
                    return None;
                }
                let receiver_slot = match stack[stack.len() - 2] {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let index_slot = match stack[stack.len() - 1] {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let exact_read_edge = site135_read_edge_sites.contains(&site_index);
                let frame_meta = receiver_slot
                    .is_some_and(|slot| frame_array_meta_slots.contains(&slot));
                Some(format!(
                    "site={site_index}:pc={pc}:op=getindex:receiver={receiver_slot:?}:index={index_slot:?}:frame_array_meta={frame_meta}:exact_read_edge={exact_read_edge}:existing_fast_path=packed-read-elision-or-inline-array-ic:residual=deopt-payload-or-write-boundary"
                ))
            }
            ParsedOp::SetIndexOnObject => {
                let stack = simulate_block_stack(&parsed[..site_index])?;
                if stack.len() < 3 {
                    return None;
                }
                let receiver_slot = match stack[stack.len() - 3] {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let index_slot = match stack[stack.len() - 2] {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let value_slot = match stack[stack.len() - 1] {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let frame_meta = receiver_slot
                    .is_some_and(|slot| frame_array_meta_slots.contains(&slot));
                Some(format!(
                    "site={site_index}:pc={pc}:op=setindex:receiver={receiver_slot:?}:index={index_slot:?}:value={value_slot:?}:frame_array_meta={frame_meta}:existing_fast_path=inline-array-ic-with-helper-fallback:residual=no-deopt-packed-write-contract-or-narrow-deopt-payload"
                ))
            }
            _ => None,
        })
        .collect()
}

pub(super) fn osr_inline_array_ic_no_deopt_publication_facts(
    parsed: &[(usize, ParsedOp)],
) -> Vec<String> {
    parsed
        .iter()
        .enumerate()
        .filter_map(|(site_index, (pc, op))| match op {
            ParsedOp::GetIndexOnObject | ParsedOp::SetIndexOnObject => {
                let stack = simulate_block_stack(&parsed[..site_index])?;
                let (kind, receiver_origin, index_origin) = match op {
                    ParsedOp::GetIndexOnObject => {
                        if stack.len() < 2 {
                            return None;
                        }
                        ("getindex", stack[stack.len() - 2], stack[stack.len() - 1])
                    }
                    ParsedOp::SetIndexOnObject => {
                        if stack.len() < 3 {
                            return None;
                        }
                        ("setindex", stack[stack.len() - 3], stack[stack.len() - 2])
                    }
                    _ => unreachable!(),
                };
                let receiver_slot = match receiver_origin {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let index_slot = match index_origin {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                let expr_index = simulate_expr_stack(&parsed[..site_index])
                    .and_then(|stack| stack.last().and_then(|expr| expr.affine_index));
                let affine_index_slot = expr_index.map(|index| index.slot);
                let affine_offset = expr_index.map(|index| index.offset);
                let bound = index_slot
                    .or(affine_index_slot)
                    .and_then(|slot| affine_exclusive_upper_bound_for_slot(parsed, slot));
                let same_receiver_bound = matches!(
                    (receiver_slot, bound),
                    (
                        Some(receiver_slot),
                        Some(PackedReadAffineUpperBound::TypedArrayLength { receiver_slot: bound_receiver })
                            | Some(PackedReadAffineUpperBound::StringLength { receiver_slot: bound_receiver })
                    ) if receiver_slot == bound_receiver
                );
                let publishable = receiver_slot.is_some()
                    && (index_slot.is_some() || expr_index.is_some())
                    && same_receiver_bound;
                let blocker = if publishable {
                    "none"
                } else if receiver_slot.is_none() {
                    "no-direct-receiver-slot"
                } else if index_slot.is_none() && expr_index.is_none() {
                    "no-local-or-affine-index-fact"
                } else if !same_receiver_bound {
                    "no-same-receiver-upper-bound"
                } else {
                    "unknown"
                };
                Some(format!(
                    "site={site_index}:pc={pc}:op={kind}:receiver={receiver_slot:?}:index={index_slot:?}:affine_index_slot={affine_index_slot:?}:affine_offset={affine_offset:?}:bound={bound:?}:same_receiver_bound={same_receiver_bound}:publishable={publishable}:blocker={blocker}"
                ))
            }
            _ => None,
        })
        .collect()
}

pub(super) fn dense_packed_counted_region_candidates(
    parsed: &[(usize, ParsedOp)],
) -> Vec<DensePackedCountedRegionCandidate> {
    if parsed.iter().any(|(_, op)| {
        osr_op_may_deopt(*op)
            && !matches!(op, ParsedOp::GetIndexOnObject | ParsedOp::SetIndexOnObject)
    }) {
        return Vec::new();
    }

    if let Some(candidate) = dense_packed_paired_reversal_candidate(parsed) {
        return vec![candidate];
    }

    let Some((entry_pc, ParsedOp::LoadLocal(induction_slot))) = parsed.first().copied() else {
        return Vec::new();
    };
    let [(_, ParsedOp::LoadLocal(bound_slot)), (_, ParsedOp::Lt | ParsedOp::LtI64), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(write_receiver_slot)), (_, ParsedOp::LoadLocal(write_index_slot)), (_, ParsedOp::LoadLocal(read_receiver_slot)), (_, ParsedOp::LoadLocal(read_index_slot)), rest @ ..] =
        &parsed[1..]
    else {
        return Vec::new();
    };
    if induction_slot == *bound_slot
        || *write_index_slot != induction_slot
        || *read_index_slot != induction_slot
    {
        return Vec::new();
    }

    let (read_index_offset, rest) = match rest {
        [(_, ParsedOp::PushI32(1)), (_, ParsedOp::Add | ParsedOp::AddI64), rest @ ..] => (1, rest),
        _ => (0, rest),
    };
    let [(_, ParsedOp::GetIndexOnObject), (_, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(storeback_slot)), rest @ ..] =
        rest
    else {
        return Vec::new();
    };
    if *storeback_slot != induction_slot {
        return Vec::new();
    }
    let rest = match rest {
        [(_, ParsedOp::ResetLocalCellNop), rest @ ..] => rest,
        _ => rest,
    };
    let (backedge_pc, backedge_target, terminal_exit_pc) = match rest {
        [(_, ParsedOp::StoreLocal(stored_induction_slot)), (_, ParsedOp::LoadLocal(incremented_induction_slot)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(final_induction_slot)), (backedge_pc, ParsedOp::Jump(backedge_target)), (terminal_exit_pc, ParsedOp::ReturnUndef)]
            if *stored_induction_slot == induction_slot
                && *incremented_induction_slot == induction_slot
                && *final_induction_slot == induction_slot =>
        {
            (*backedge_pc, *backedge_target, *terminal_exit_pc)
        }
        [(_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(final_induction_slot)), (backedge_pc, ParsedOp::Jump(backedge_target)), (terminal_exit_pc, ParsedOp::ReturnUndef)]
            if *final_induction_slot == induction_slot =>
        {
            (*backedge_pc, *backedge_target, *terminal_exit_pc)
        }
        _ => return Vec::new(),
    };
    if backedge_target != entry_pc || *exit_pc != terminal_exit_pc {
        return Vec::new();
    }

    let mut receiver_slots = Vec::new();
    push_unique_sorted(&mut receiver_slots, *write_receiver_slot);
    push_unique_sorted(&mut receiver_slots, *read_receiver_slot);
    let mut scalar_slots = Vec::new();
    push_unique_sorted(&mut scalar_slots, *bound_slot);
    push_unique_sorted(&mut scalar_slots, induction_slot);
    let operation_shape = if read_receiver_slot == write_receiver_slot && read_index_offset == 1 {
        "dense-packed-same-receiver-shifted-index-copy"
    } else if read_receiver_slot != write_receiver_slot && read_index_offset == 0 {
        "dense-packed-cross-receiver-index-copy"
    } else {
        return Vec::new();
    };

    vec![DensePackedCountedRegionCandidate {

        source_entry_pc: entry_pc,
        source_end_pc: terminal_exit_pc,
        receiver_slots,
        scalar_slots,
        induction_slot,
        bound_slot: *bound_slot,
        storeback_slots: vec![induction_slot],
        active_backedge_pc: backedge_pc,
        terminal_exit_pc,
        operation_shape,
    }]
}

fn dense_packed_paired_reversal_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<DensePackedCountedRegionCandidate> {
    let [(entry_pc, ParsedOp::LoadLocal(induction_slot)), (_, ParsedOp::LoadLocal(bound_slot)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), rest @ ..] =
        parsed
    else {
        return None;
    };
    let rest = match rest {
        [(_, ParsedOp::TdzSeedLocal(tmp_slot)), (_, ParsedOp::InitLocal(init_slot)), rest @ ..]
            if tmp_slot == init_slot =>
        {
            rest
        }
        rest => rest,
    };
    let [(_, ParsedOp::LoadLocal(receiver_slot)), (_, ParsedOp::LoadLocal(read_index_slot)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::InitLocal(tmp_slot)), (_, ParsedOp::LoadLocal(left_receiver_slot)), (_, ParsedOp::LoadLocal(left_index_slot)), (_, ParsedOp::LoadLocal(right_receiver_slot)), (_, ParsedOp::LoadLocal(key_slot)), (_, ParsedOp::LoadLocal(right_index_slot)), (_, ParsedOp::Sub), (_, ParsedOp::GetIndexOnObject), (first_write_pc, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (first_resume_pc, ParsedOp::LoadLocal(write_receiver_slot)), (_, ParsedOp::LoadLocal(write_key_slot)), (_, ParsedOp::LoadLocal(write_index_slot)), (_, ParsedOp::Sub), (_, ParsedOp::LoadLocal(write_value_slot)), (second_write_pc, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (final_resume_pc, ParsedOp::LoadLocal(stored_induction_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(reset_induction_slot)), (
        backedge_pc,
        ParsedOp::LocalUpdateNoResult {
            slot: updated_induction_slot,
            increment: true,
        },
    ), (_, ParsedOp::Jump(backedge_target)), ..] = rest
    else {
        return None;
    };
    if read_index_slot != induction_slot
        || left_receiver_slot != receiver_slot
        || left_index_slot != induction_slot
        || right_receiver_slot != receiver_slot
        || right_index_slot != induction_slot
        || write_receiver_slot != receiver_slot
        || write_key_slot != key_slot
        || write_index_slot != induction_slot
        || write_value_slot != tmp_slot
        || stored_induction_slot != induction_slot
        || reset_induction_slot != induction_slot
        || updated_induction_slot != induction_slot
        || backedge_target != entry_pc
    {
        return None;
    }

    let resume = paired_indexed_write_resume_evidence(parsed)?;
    if resume.receiver_slot != *receiver_slot
        || resume.induction_slot != *induction_slot
        || resume.temporary_slot != *tmp_slot
        || resume.first_write_pc != *first_write_pc
        || resume.first_resume_pc != *first_resume_pc
        || resume.second_write_pc != *second_write_pc
        || resume.final_resume_pc != *final_resume_pc
    {
        return None;
    }
    Some(DensePackedCountedRegionCandidate {
        source_entry_pc: *entry_pc,
        source_end_pc: *exit_pc,
        receiver_slots: vec![*receiver_slot],
        scalar_slots: vec![*bound_slot, *induction_slot, *key_slot, *tmp_slot],
        induction_slot: *induction_slot,
        bound_slot: *bound_slot,
        storeback_slots: vec![*induction_slot],
        active_backedge_pc: *backedge_pc,
        terminal_exit_pc: *exit_pc,
        operation_shape: "dense-packed-same-receiver-paired-reversal",
    })
}

pub(super) fn dense_packed_whole_body_candidates(
    parsed: &[(usize, ParsedOp)],
) -> Vec<DensePackedWholeBodyCandidate> {
    let mut counted = Vec::new();
    for start in 0..parsed.len() {
        for end in (start + 1)..=parsed.len().min(start + 40) {
            for candidate in dense_packed_counted_region_candidates(&parsed[start..end]) {
                if !counted.contains(&candidate) {
                    counted.push(candidate);
                }
            }
        }
    }
    let has_cross_receiver = counted.iter().any(|candidate| {
        candidate.operation_shape == "dense-packed-cross-receiver-index-copy"
            && candidate.source_entry_pc < candidate.source_end_pc
    });
    let has_same_receiver_shift = counted.iter().any(|candidate| {
        candidate.operation_shape == "dense-packed-same-receiver-shifted-index-copy"
            && candidate.source_entry_pc < candidate.source_end_pc
    });
    if has_cross_receiver && has_same_receiver_shift {
        let mut receiver_slots = Vec::new();
        let mut scalar_slots = Vec::new();
        for candidate in &counted {
            for &slot in &candidate.receiver_slots {
                push_unique_sorted(&mut receiver_slots, slot);
            }
            for &slot in &candidate.scalar_slots {
                push_unique_sorted(&mut scalar_slots, slot);
            }
        }
        vec![DensePackedWholeBodyCandidate {
            entry_pc: counted
                .iter()
                .map(|candidate| candidate.source_entry_pc)
                .min()
                .unwrap_or(0),
            exit_pc: counted
                .iter()
                .map(|candidate| candidate.terminal_exit_pc)
                .max()
                .unwrap_or(0),
            receiver_slots,
            scalar_slots,
            required_region_shapes: vec![
                "dense-packed-cross-receiver-index-copy",
                "dense-packed-same-receiver-shifted-index-copy",
            ],
            operation_shape: "dense-packed-whole-body-counted-permutation",
        }]
    } else {
        Vec::new()
    }
}

fn string_charcode_metadata_covers_all_region_deopts(parsed: &[(usize, ParsedOp)]) -> bool {
    if !env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_METADATA_NO_DEOPT") {
        return false;
    }
    let inbounds_sites = string_charcode_inbounds_sites(parsed);
    if inbounds_sites.is_empty() {
        return false;
    }
    let mut direct_string_slots = string_direct_charcode_receiver_slots_for_metadata(parsed);
    for slot in string_constant_assigned_slots(parsed) {
        push_unique_sorted(&mut direct_string_slots, slot);
    }

    parsed
        .iter()
        .enumerate()
        .filter(|(_, (_, op))| osr_op_may_deopt(*op))
        .all(|(site_index, (_, op))| match op {
            ParsedOp::IcMethodCall(idx) => {
                let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) else {
                    return false;
                };
                entry.key == "charCodeAt" && inbounds_sites.contains(&site_index)
            }
            ParsedOp::IcMethodResolve(idx) => {
                let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) else {
                    return false;
                };
                entry.key == "charCodeAt"
                    && inbounds_sites.iter().any(|call_site| {
                        site_index < *call_site && *call_site <= site_index.saturating_add(3)
                    })
            }
            ParsedOp::IcPropertyGet(idx) => {
                let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) else {
                    return false;
                };
                entry.key == "length"
                    && (inbounds_sites
                        .iter()
                        .any(|call_site| site_index < *call_site)
                        || property_get_receiver_slot(&parsed[..site_index])
                            .is_some_and(|slot| direct_string_slots.contains(&slot)))
            }
            _ => false,
        })
}

pub(super) fn spectral_pair_local_captured_upvalue_lt_no_deopt_guard(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    lhs_local_slot: u16,
    rhs_upvalue_slot: u16,
    requirements: &[SpectralPairLengthFactRequirement],
) -> bool {
    requirements.iter().any(|requirement| {
        let bound_uses_same_upvalue = matches!(
            parsed.get(requirement.bound_site_index).map(|(_, op)| op),
            Some(ParsedOp::LocalCapturedUpvalueLt {
                rhs_upvalue_slot: bound_rhs,
                ..
            }) if *bound_rhs == rhs_upvalue_slot
        );
        if !bound_uses_same_upvalue {
            return false;
        }
        if requirement.bound_site_index == site_index && requirement.index_slot == lhs_local_slot {
            return true;
        }
        if site_index >= requirement.setindex_site_index {
            return false;
        }
        parsed
            .iter()
            .enumerate()
            .skip(site_index + 1)
            .take(requirement.setindex_site_index.saturating_sub(site_index + 1))
            .any(|(read_site_index, (_, op))| {
                if let ParsedOp::SpectralCallReadMulAccumulate {
                    receiver_slot,
                    read_index_slot,
                    ..
                } = op
                {
                    return *receiver_slot == requirement.bound_receiver_slot
                        && *read_index_slot == lhs_local_slot;
                }
                if !matches!(op, ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject) {
                    return false;
                }
                let Some(stack) = simulate_block_stack(&parsed[..read_site_index]) else {
                    return false;
                };
                let n = stack.len();
                n >= 2
                    && matches!(stack[n - 2], Origin::Local(slot) if slot == requirement.bound_receiver_slot)
                    && matches!(stack[n - 1], Origin::Local(slot) if slot == lhs_local_slot)
            })
    })
}

fn osr_op_may_deopt(op: ParsedOp) -> bool {
    if let ParsedOp::CallDirectLeaf { leaf, .. } | ParsedOp::CallDirectLeafConstI32 { leaf, .. } =
        op
    {
        return direct_call_leaf_may_deopt(leaf);
    }

    matches!(
        op,
        ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::SetIndexOnObject
            | ParsedOp::NewArrayEmpty
            | ParsedOp::NewArrayLiteral { .. }
            | ParsedOp::InitIndex { .. }
            | ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::SetPropOnObject(_)
            | ParsedOp::IcPropertyGet(_)
            | ParsedOp::IcMethodResolve(_)
            | ParsedOp::IcMethodCall(_)
            | ParsedOp::HostNativeMethod1ObjRet { .. }
            | ParsedOp::HostNativeMethod2ObjRet { .. }
            | ParsedOp::HostNativeMethod1NumRet { .. }
            | ParsedOp::HostNativeMethod1String { .. }
            | ParsedOp::HostNativeMethod2String { .. }
            | ParsedOp::HostNativeMethod2StringLen { .. }
            | ParsedOp::HostNativeMethod2StringLenConst { .. }
            | ParsedOp::HostNativeMethod2StringLenDirect { .. }
            | ParsedOp::HostNativeMethod4String { .. }
            | ParsedOp::HostNativeObjectMethod0 { .. }
            | ParsedOp::HostNativeConstructor1ObjRet { .. }
            | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
            | ParsedOp::CallDirect { .. }
            | ParsedOp::CallDirectLeaf2 { .. }
            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
            | ParsedOp::SpectralCallReadMulAccumulate { .. }
    )
}

pub(in crate::translator) fn osr_region_may_deopt(parsed: &[(usize, ParsedOp)]) -> bool {
    let may_deopt = parsed.iter().any(|(_, op)| osr_op_may_deopt(*op));
    may_deopt && !string_charcode_metadata_covers_all_region_deopts(parsed)
}

pub(super) fn array_length_entry_guard_slots_for_publication(
    parsed: &[(usize, ParsedOp)],
    array_length_direct: bool,
    typed_array_kind_specs: &[TypedArrayKindSpec],
    typed_array_meta_cache: &std::collections::HashMap<u16, impl Sized>,
    string_direct_meta_cache: &std::collections::HashMap<u16, impl Sized>,
) -> Vec<u16> {
    if !array_length_direct {
        return Vec::new();
    }
    let mut array_length_entry_guard_slots = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::IcPropertyGet(idx) = parsed[i].1 else {
            continue;
        };
        if !ic_property_get_is(idx, "length") {
            continue;
        }
        let Some(slot) = property_get_receiver_slot(&parsed[0..i]) else {
            continue;
        };
        let is_typed_array = typed_array_kind_specs
            .iter()
            .any(|spec| spec.receiver_slot == slot)
            || typed_array_meta_cache.contains_key(&slot);
        let is_string_direct = string_direct_meta_cache.contains_key(&slot);
        if !is_typed_array && !is_string_direct && !array_length_entry_guard_slots.contains(&slot) {
            array_length_entry_guard_slots.push(slot);
        }
    }
    array_length_entry_guard_slots
}

pub(super) fn getprop_receiver_slots_for_publication(
    parsed: &[(usize, ParsedOp)],
    array_length_entry_guard_slots: &[u16],
    string_direct_metadata_slots: &[u16],
    has_regexp_match_length_add: bool,
    mixed_domain_slots: &MixedDomainSlots,
) -> Vec<u16> {

    let mut getprop_receiver_slots: Vec<u16> = Vec::new();
    let push_slot = |slot: u16, v: &mut Vec<u16>| {
        if !v.contains(&slot) {
            v.push(slot);
        }
    };
    for i in 0..parsed.len() {
        match parsed[i].1 {

            ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropStringOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::StableHelperObjectPropArg { .. }
                if i >= 1 =>
            {
                if let ParsedOp::LoadLocal(slot) = parsed[i - 1].1 {
                    push_slot(slot, &mut getprop_receiver_slots);
                } else if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                    if let Some(Origin::Local(slot)) = st.last().copied() {
                        push_slot(slot, &mut getprop_receiver_slots);
                    }
                }
            }
            ParsedOp::StringPropStrictEq {
                lhs_slot, rhs_slot, ..
            } => {
                push_slot(lhs_slot, &mut getprop_receiver_slots);
                push_slot(rhs_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::ObjectStringPropConstStrictEq { receiver_slot, .. } => {
                push_slot(receiver_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::CallDirect2PropPredicate {
                callee_slot,
                lhs_slot,
                rhs_slot,
                ..
            } => {
                push_slot(callee_slot, &mut getprop_receiver_slots);
                push_slot(lhs_slot, &mut getprop_receiver_slots);
                push_slot(rhs_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::AriaParentPredicateFusion {
                constraints_callee_slot,
                attributes_callee_slot,
                lhs_slot,
                rhs_slot,
                ..
            } => {
                push_slot(constraints_callee_slot, &mut getprop_receiver_slots);
                push_slot(attributes_callee_slot, &mut getprop_receiver_slots);
                push_slot(lhs_slot, &mut getprop_receiver_slots);
                push_slot(rhs_slot, &mut getprop_receiver_slots);
            }

            ParsedOp::GetIndexOnObject => {
                if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                    let n = st.len();
                    if n >= 2 {
                        if let Origin::Local(slot) = st[n - 2] {
                            push_slot(slot, &mut getprop_receiver_slots);
                        }
                    }
                }
            }
            ParsedOp::InOwnedStringKeyOnObject => {
                if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                    let n = st.len();
                    if n >= 2 {
                        if let Origin::Local(slot) = st[n - 1] {
                            push_slot(slot, &mut getprop_receiver_slots);
                        }
                    }
                }
            }

            ParsedOp::SetPropOnObject(_) => {
                if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                    let n = st.len();
                    if n >= 2 {
                        if let Origin::Local(slot) = st[n - 2] {
                            push_slot(slot, &mut getprop_receiver_slots);
                        }
                    }
                }
            }

            ParsedOp::SetIndexOnObject => {
                if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                    let n = st.len();
                    if n >= 3 {
                        if let Origin::Local(slot) = st[n - 3] {
                            push_slot(slot, &mut getprop_receiver_slots);
                        }
                    }
                }
            }
            ParsedOp::BranchJoinedSetIndexOnObject(entry_payload) => {
                push_slot(entry_payload.receiver_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::CallDirect { callee_slot, .. } => {
                push_slot(callee_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::CallDirectLeaf { callee_slot, .. } => {
                push_slot(callee_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::CallDirectLeafConstI32 { callee_slot, .. } => {
                push_slot(callee_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::CallDirectLeaf2 { callee_slot, .. } => {
                push_slot(callee_slot, &mut getprop_receiver_slots);
            }
            ParsedOp::CallDirectLeaf2ConstI32 { callee_slot, .. } => {
                push_slot(callee_slot, &mut getprop_receiver_slots);
            }
            _ => {}
        }
    }

    for slot in array_length_entry_guard_slots {
        push_slot(*slot, &mut getprop_receiver_slots);
    }
    for slot in string_direct_metadata_slots {
        getprop_receiver_slots.retain(|receiver_slot| receiver_slot != slot);
    }
    let host_method2_string_owned_result_receiver_slots =
        host_method2_string_len_owned_result_receiver_slots_for_domain(parsed);
    for slot in &host_method2_string_owned_result_receiver_slots {
        getprop_receiver_slots.retain(|receiver_slot| receiver_slot != slot);
    }
    let host_method2_string_len_receiver_slots =
        host_method2_string_len_receiver_slots_for_guard_exemption(parsed);
    for slot in &host_method2_string_len_receiver_slots {
        getprop_receiver_slots.retain(|receiver_slot| receiver_slot != slot);
    }
    for (_, op) in parsed {
        if let ParsedOp::RegexpMatchLengthAdd { input_slot, .. }
        | ParsedOp::RegexpLiteralMatchLengthAdd { input_slot, .. } = *op
        {
            getprop_receiver_slots.retain(|receiver_slot| *receiver_slot != input_slot);
        }
    }
    if has_regexp_match_length_add {
        for slot in &mixed_domain_slots.string_slots {
            getprop_receiver_slots.retain(|receiver_slot| receiver_slot != slot);
        }
    }
    remove_entry_initialized_receiver_guard_slots(parsed, &mut getprop_receiver_slots);

    getprop_receiver_slots
}
