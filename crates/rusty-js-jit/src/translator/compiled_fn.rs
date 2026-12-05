use super::direct_call_continuations::DirectLeafAdditiveLoopContinuationSite;
use super::direct_call_facts::{
    CallablePayloadDirectLeafConsumptionFact, DeoptLocalRepresentation, GuardedCapturedCellFact,
    GuardedCapturedDenseReadDescriptor, OsrTaggedNormalReturnFact, Site135PackedReadDeoptDomainMap,
    SpectralFusedReadDeoptDomainMap, TaggedNormalReturnTlsRequirements,
    TaggedRuntimePayloadDeoptDomainMap,
};
use super::helper_tls::TaggedNormalReturnHelperRequirement;
use super::object_rmw_contracts::IndexedWriteOverflowStackRecoveryPlan;
use super::osr_metadata::{
    CompiledFnExecutionPolicyFacts, CompiledFnPublishedCounterFacts, CompiledFnTailMetadataFacts,
    NormalizedOsrLoopContinuationDomainShape, NormalizedOsrLoopContinuationShape,
    NormalizedOsrOwnedStringPushStackShape, OsrFinalizationFacts, OsrPackedReadPublicationFacts,
    OsrPublicationMetadataFacts, PostEmissionPublicationFacts,
};
use super::publication_classifiers::JitFunctionPublicationBundle;
use super::*;

pub struct CompiledFn {
    pub func: JitFn,

    pub uses_math: bool,
    pub(super) _module: &'static mut JITModule,

    pub(super) _literal_storage: Vec<String>,

    pub deopt_sites: crate::deopt::DeoptSiteTable,

    pub vti_enabled: bool,

    pub tb_metadata: Option<crate::tiny_baseline::TinyBaselineMetadata>,

    pub tb_requires_proto_pairing: bool,

    pub typed_i64: bool,

    pub osr_snapshot_live_slots: Vec<usize>,

    pub osr_storeback_slots: Vec<usize>,

    pub osr_normal_return_effects: Vec<OsrNormalReturnEffect>,

    pub osr_storeback_suffix_literal_len: usize,

    pub osr_livein_numeric_consts: Vec<OsrLiveInNumericConst>,

    pub osr_entry_initialized_slots: Vec<u16>,

    pub indexed_additive_closure_loop_descriptors: Vec<IndexedAdditiveClosureLoopDescriptor>,

    pub aria_callsite_direct_entry_contracts: Vec<AriaCallsiteDirectEntryContract>,
    pub site135_in_body_packed_read_emit_count: u32,
    pub site135_length_fact_emit_count: u32,

    pub helper_coercion_relational_op_emit_count: u32,

    pub getprop_object_payload_cell_emit_count: u32,

    pub getprop_object_payload_cell_last_index_emit_count: u32,

    pub array_push1_obj_emit_count: u32,

    pub array_push1_num_emit_count: u32,

    pub array_push1_obj_effect_consumer_candidate_count: u32,

    pub array_push1_obj_result_transport_consumer_count: u32,

    pub array_push1_obj_static_init_prop_count: u32,

    pub array_push1_obj_receiver_slot: u16,

    pub array_push1_num_receiver_slot: u16,

    pub array_push1_num_pushed_value_slot: u16,

    pub array_push1_num_return_slot: u16,

    pub array_push1_num_return_call_pc: u32,

    pub array_push1_num_poststate_element_count: u32,

    pub array_push1_obj_receiver_slot_consumed_count: u32,

    pub array_push1_obj_receiver_slot_consumed_slot: u16,

    pub array_push1_num_receiver_slot_consumed_count: u32,

    pub array_push1_num_receiver_slot_consumed_slot: u16,

    pub side_effecting_array_method_call_count: u32,

    pub captured_upvalue_cell_helper_count: u32,

    pub masked_induction_sum_loop_descriptors: Vec<MaskedInductionSumLoopDescriptor>,

    pub osr_scalar_payload_slots: Vec<usize>,

    pub osr_scalar_i64_payload_slots: Vec<usize>,

    pub stable_object_upvalue_indexed_property_shape_proofs:
        Vec<StableObjectUpvalueIndexedPropertyShapeProof>,

    pub stable_object_upvalue_entry_execute_ready: bool,

    pub ic_site_ids: Vec<crate::stub_aarch64::ICSiteId>,

    pub ic_site_descriptors: Vec<IcSiteDescriptor>,

    pub proved_array_length_mod_nonnegative_slots: Vec<u16>,

    pub getprop_receiver_slots: Vec<u16>,

    pub primitive_string_index_receiver_slots: Vec<u16>,

    pub value_number_slots: Vec<u16>,

    pub packed_read_elision_slots: Vec<u16>,

    pub ordinary_packed_read_entry_request: Option<OrdinaryPackedReadEntryRequest>,

    pub ordinary_packed_positive_step_range_request: Option<OrdinaryPackedPositiveStepRangeRequest>,

    pub array_push_ic_loop_composition_request: Option<ArrayPushIcLoopCompositionRequest>,

    pub ordinary_array_object_field_transaction_request:
        Option<OrdinaryArrayObjectFieldTransactionRequest>,

    pub spectral_row_store_entry_request: Option<SpectralRowStoreEntryRequest>,

    pub frame_array_packed_metadata_receiver_slots: Vec<u16>,

    pub packed_read_all_safe_i64_slots: Vec<u16>,

    pub masked_accumulator_u30_guards: Vec<MaskedAccumulatorU30Guard>,

    pub packed_read_accumulator_range_guards: Vec<PackedReadAccumulatorRangeGuard>,

    pub packed_read_bounded_index_sites: Vec<PackedReadBoundedIndexSite>,

    pub packed_read_masked_index_guard_candidate_sites: Vec<usize>,

    pub packed_read_masked_index_bound_requirements: Vec<PackedReadMaskedIndexBoundRequirement>,

    pub packed_read_affine_index_sites: Vec<PackedReadAffineIndexSite>,

    pub packed_read_affine_index_groups: Vec<PackedReadAffineIndexGroup>,

    pub packed_read_affine_loop_bound_proofs: Vec<PackedReadAffineLoopBoundProof>,

    pub mixed_domain_slots: MixedDomainSlots,

    pub mixed_domain_osr: bool,

    pub regexp_match_length_add: bool,

    pub entry_object_or_undefined_return: bool,

    pub entry_owned_string_result_return: bool,

    pub entry_boolean_predicate_return: bool,

    pub osr_resume_mode: bool,

    pub multi_write_osr_candidate: Option<MultiWriteOsrCandidate>,

    pub monomorphic_property_read_candidate: Option<MonomorphicPropertyReadCandidate>,

    pub monomorphic_string_property_read_candidate: Option<MonomorphicStringPropertyReadCandidate>,

    pub committed_write_continuation_candidate: Option<CommittedWriteContinuationCandidate>,

    pub committed_write_continuation_suffix_contract:
        Option<CommittedWriteContinuationSuffixContract>,

    pub indexed_post_write_deopt_site_candidate: Option<IndexedPostWriteDeoptSiteCandidate>,

    pub frame_array_indexed_mutation_replay_prefix_contract:
        Option<FrameArrayIndexedMutationReplayPrefixContract>,

    pub guarded_captured_leaf_numeric_continuation_contracts:
        Vec<GuardedCapturedLeafNumericContinuationContract>,

    pub guarded_captured_cell_facts: Vec<GuardedCapturedCellFact>,

    pub guarded_captured_entry_vector_straight_body_candidate: bool,

    pub guarded_captured_round_robin_branch_body_candidate: bool,

    pub guarded_captured_entry_vector_read_receiver_slots: Vec<u16>,

    pub guarded_captured_dense_read_descriptors: Vec<GuardedCapturedDenseReadDescriptor>,

    pub guarded_captured_indexed_leaf_facts: Vec<GuardedCapturedIndexedLeafFact>,

    pub indexed_write_overflow_stack_recovery_plan: Option<IndexedWriteOverflowStackRecoveryPlan>,

    pub heterogeneous_rmw_recovery_plan: Option<HeterogeneousRmwRecoveryPlan>,

    pub paired_object_field_rmw_recovery_plan: Option<PairedObjectFieldRmwRecoveryPlan>,
    pub(super) indexed_post_write_local_representations:
        Vec<Option<local_representation::ResumeLocalRepresentation>>,
    pub(super) indexed_write_operand_representations: std::collections::BTreeMap<
        usize,
        [super::retry_transport::IndexedWriteOperandRepresentation; 3],
    >,
    pub(super) indexed_write_resume_pairs:
        std::collections::BTreeMap<usize, super::IndexedWriteResumePair>,
    pub(super) indexed_write_status_transactions:
        std::collections::BTreeMap<usize, super::IndexedWriteStatusTransaction>,

    pub(super) paired_indexed_write_status_transaction:
        Option<super::PairedIndexedWriteStatusTransaction>,

    pub paired_indexed_write_structural_selector:
        Option<super::PairedIndexedWriteStructuralSelector>,
    pub(super) paired_indexed_write_frame_base_transport:
        Option<super::PairedIndexedWriteFrameBaseTransport>,
    pub(super) paired_indexed_write_frame_base_site_ids:
        Option<super::PairedIndexedWriteFrameBaseSiteIds>,

    pub(super) indexed_write_status_carrier_site_ids:
        std::collections::BTreeMap<usize, (usize, usize)>,

    pub runtime_payload_continuation_contract: Option<OsrRuntimePayloadContinuationContract>,

    pub callable_payload_direct_leaf_consumption: Option<CallablePayloadDirectLeafConsumptionFact>,

    pub direct_leaf_additive_loop_continuations: Vec<DirectLeafAdditiveLoopContinuationSite>,

    pub runtime_payload_loop_continuation_shapes: Vec<NormalizedOsrLoopContinuationShape>,

    pub osr_loop_continuation_domain_shapes: Vec<NormalizedOsrLoopContinuationDomainShape>,

    pub runtime_payload_owned_string_push_stack_shapes: Vec<NormalizedOsrOwnedStringPushStackShape>,

    pub tagged_normal_return_fact: Option<OsrTaggedNormalReturnFact>,

    pub tagged_normal_return_tls_requirements: Option<TaggedNormalReturnTlsRequirements>,

    pub(crate) tagged_normal_return_helper_requirements:
        Option<Vec<TaggedNormalReturnHelperRequirement>>,

    pub normalized_osr_normal_return_control: bool,
    pub(super) bounded_numeric_loop_proven: bool,
    pub(super) bounded_packed_read_loop_proven: bool,

    pub spectral_pair_length_fact_requirements: Vec<SpectralPairLengthFactRequirement>,

    pub osr_entry_range_guards: Vec<OsrEntryRangeGuard>,

    pub recurrence_body_descriptors: Vec<RecurrenceBodyDescriptor>,

    pub typed_array_kind_specs: Vec<TypedArrayKindSpec>,

    pub string_direct_charcode_receiver_slots: Vec<u16>,

    pub borrowed_string_result_direct_charcode_receiver_slots: Vec<u16>,

    pub direct_call_packed_sum_receiver_slots: Vec<u16>,

    pub fannkuch_active_continuation_candidates: Vec<FannkuchActiveContinuationCandidate>,

    pub dense_packed_counted_region_candidates: Vec<DensePackedCountedRegionCandidate>,

    pub dense_packed_whole_body_candidates: Vec<DensePackedWholeBodyCandidate>,

    pub object_field_rmw_descriptor_facts: Vec<ObjectFieldRmwDescriptorFact>,

    pub object_field_rmw_own_segment_fact_count: usize,

    pub object_field_rmw_own_segment_facts: Vec<ObjectFieldRmwOwnSegmentFact>,

    pub object_field_rmw_multi_receiver_own_segment_candidate_count: u32,

    pub object_field_rmw_deopt_domain_maps: Vec<ObjectFieldRmwDeoptDomainMap>,

    pub tagged_runtime_payload_deopt_domain_maps: Vec<TaggedRuntimePayloadDeoptDomainMap>,

    pub site135_packed_read_deopt_domain_maps: Vec<Site135PackedReadDeoptDomainMap>,

    pub safe_int_overflow_deopt_domain_maps: Vec<SafeIntOverflowDeoptDomainMap>,

    pub spectral_fused_read_deopt_domain_maps: Vec<SpectralFusedReadDeoptDomainMap>,

    pub deopt_local_representations: Vec<DeoptLocalRepresentation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrayPushIcLoopCompositionRequest {
    pub loop_head_pc: u32,
    pub induction_slot: u16,
    pub source_slot: u16,
    pub destination_slot: u16,
    pub length_pc: u32,
    pub push_call_pc: u32,
    pub deopt_site_id: u32,
}

pub(super) struct GeneratedCompiledFnDefaults {
    pub(super) func: JitFn,
    pub(super) module: &'static mut JITModule,
    pub(super) typed_i64: bool,
    pub(super) osr_snapshot_live_slots: Vec<usize>,
    pub(super) osr_storeback_slots: Vec<usize>,
    pub(super) osr_scalar_payload_slots: Vec<usize>,
    pub(super) osr_scalar_i64_payload_slots: Vec<usize>,
    pub(super) value_number_slots: Vec<u16>,
    pub(super) frame_array_packed_metadata_receiver_slots: Vec<u16>,
    pub(super) packed_read_all_safe_i64_slots: Vec<u16>,
    pub(super) stable_object_upvalue_indexed_property_shape_proofs:
        Vec<StableObjectUpvalueIndexedPropertyShapeProof>,
    pub(super) ic_site_ids: Vec<crate::stub_aarch64::ICSiteId>,
    pub(super) ic_site_descriptors: Vec<IcSiteDescriptor>,
}

pub(super) struct OrdinaryCompiledFnPublicationInput {
    pub(super) func: JitFn,
    pub(super) module: &'static mut JITModule,
    pub(super) tb_metadata: Option<crate::tiny_baseline::TinyBaselineMetadata>,
    pub(super) lowering_publication: OrdinaryCompiledFnLoweringPublication,
    pub(super) entry_return_publication: OrdinaryCompiledFnEntryReturnPublication,
    pub(super) osr_finalization: OsrFinalizationFacts,
    pub(super) candidate_publication: OrdinaryCompiledFnCandidatePublication,
    pub(super) loop_metadata: OrdinaryCompiledFnLoopMetadataPublication,
    pub(super) execution_policy: CompiledFnExecutionPolicyFacts,
    pub(super) osr_publication_metadata: OsrPublicationMetadataFacts,
    pub(super) osr_normal_return_effects: Vec<OsrNormalReturnEffect>,
    pub(super) packed_read_publication: OsrPackedReadPublicationFacts,
    pub(super) published_counters: CompiledFnPublishedCounterFacts,
    pub(super) tail_metadata: CompiledFnTailMetadataFacts,
}

pub(super) struct OrdinaryCompiledFnTailPublicationInput {
    pub(super) jit_publication: JitFunctionPublicationBundle,
    pub(super) deopt_sites: crate::deopt::DeoptSiteTable,
    pub(super) vti_enabled: bool,
    pub(super) typed_i64: bool,
    pub(super) literal_storage: Vec<String>,
    pub(super) osr_scalar_payload_slots: Vec<usize>,
    pub(super) osr_scalar_i64_payload_slots: Vec<usize>,
    pub(super) stable_object_upvalue_indexed_property_shape_proofs:
        Vec<StableObjectUpvalueIndexedPropertyShapeProof>,
    pub(super) ic_site_ids: Vec<crate::stub_aarch64::ICSiteId>,
    pub(super) ic_site_descriptors: Vec<IcSiteDescriptor>,
    pub(super) proved_array_length_mod_nonnegative_slots: Vec<u16>,
    pub(super) packed_read_accumulator_range_guards: Vec<PackedReadAccumulatorRangeGuard>,
    pub(super) mixed_domain_slots: MixedDomainSlots,
    pub(super) mixed_domain_osr: bool,
    pub(super) regexp_match_length_add: bool,
    pub(super) entry_object_or_undefined_return: bool,
    pub(super) entry_owned_string_result_return: bool,
    pub(super) entry_boolean_predicate_return: bool,
    pub(super) multi_write_osr_candidate: Option<MultiWriteOsrCandidate>,
    pub(super) publish_multi_write_osr_candidate: bool,
    pub(super) monomorphic_property_read_candidate: Option<MonomorphicPropertyReadCandidate>,
    pub(super) monomorphic_string_property_read_candidate:
        Option<MonomorphicStringPropertyReadCandidate>,
    pub(super) committed_write_continuation_candidate: Option<CommittedWriteContinuationCandidate>,
    pub(super) committed_write_continuation_suffix_candidate:
        Option<CommittedWriteContinuationSuffixContract>,
    pub(super) publish_committed_write_continuation_suffix_candidate: bool,
    pub(super) indexed_post_write_deopt_site_candidate: Option<IndexedPostWriteDeoptSiteCandidate>,
    pub(super) publish_indexed_post_write_deopt_site_candidate: bool,
    pub(super) frame_array_indexed_mutation_replay_prefix_contract:
        Option<FrameArrayIndexedMutationReplayPrefixContract>,
    pub(super) spectral_pair_length_fact_requirements: Vec<SpectralPairLengthFactRequirement>,
    pub(super) osr_entry_range_guards: Vec<OsrEntryRangeGuard>,
    pub(super) recurrence_body_descriptors: Vec<RecurrenceBodyDescriptor>,
    pub(super) indexed_additive_closure_loop_descriptors: Vec<IndexedAdditiveClosureLoopDescriptor>,
    pub(super) masked_induction_sum_loop_descriptors: Vec<MaskedInductionSumLoopDescriptor>,
    pub(super) typed_array_kind_specs: Vec<TypedArrayKindSpec>,
    pub(super) osr_normal_return_effects: Vec<OsrNormalReturnEffect>,
    pub(super) published_counters: CompiledFnPublishedCounterFacts,
    pub(super) post_emission_publication: PostEmissionPublicationFacts,
}

pub(super) struct OrdinaryCompiledFnLoweringPublication {
    pub(super) deopt_sites: crate::deopt::DeoptSiteTable,
    pub(super) vti_enabled: bool,
    pub(super) typed_i64: bool,
    pub(super) literal_storage: Vec<String>,
    pub(super) osr_scalar_payload_slots: Vec<usize>,
    pub(super) osr_scalar_i64_payload_slots: Vec<usize>,
    pub(super) stable_object_upvalue_indexed_property_shape_proofs:
        Vec<StableObjectUpvalueIndexedPropertyShapeProof>,
    pub(super) ic_site_ids: Vec<crate::stub_aarch64::ICSiteId>,
    pub(super) ic_site_descriptors: Vec<IcSiteDescriptor>,
    pub(super) proved_array_length_mod_nonnegative_slots: Vec<u16>,
    pub(super) getprop_receiver_slots: Vec<u16>,
    pub(super) value_number_slots: Vec<u16>,
    pub(super) packed_read_accumulator_range_guards: Vec<PackedReadAccumulatorRangeGuard>,
    pub(super) mixed_domain_slots: MixedDomainSlots,
    pub(super) mixed_domain_osr: bool,
}

pub(super) struct OrdinaryCompiledFnEntryReturnPublication {
    pub(super) regexp_match_length_add: bool,
    pub(super) entry_object_or_undefined_return: bool,
    pub(super) entry_owned_string_result_return: bool,
    pub(super) entry_boolean_predicate_return: bool,
}

pub(super) struct OrdinaryCompiledFnLoopMetadataPublication {
    pub(super) spectral_pair_length_fact_requirements: Vec<SpectralPairLengthFactRequirement>,
    pub(super) osr_entry_range_guards: Vec<OsrEntryRangeGuard>,
    pub(super) recurrence_body_descriptors: Vec<RecurrenceBodyDescriptor>,
    pub(super) indexed_additive_closure_loop_descriptors: Vec<IndexedAdditiveClosureLoopDescriptor>,
    pub(super) masked_induction_sum_loop_descriptors: Vec<MaskedInductionSumLoopDescriptor>,
    pub(super) typed_array_kind_specs: Vec<TypedArrayKindSpec>,
}

pub(super) struct OrdinaryCompiledFnCandidatePublication {
    pub(super) multi_write_osr_candidate: Option<MultiWriteOsrCandidate>,
    pub(super) publish_multi_write_osr_candidate: bool,
    pub(super) monomorphic_property_read_candidate: Option<MonomorphicPropertyReadCandidate>,
    pub(super) monomorphic_string_property_read_candidate:
        Option<MonomorphicStringPropertyReadCandidate>,
    pub(super) committed_write_continuation_candidate: Option<CommittedWriteContinuationCandidate>,
    pub(super) committed_write_continuation_suffix_candidate:
        Option<CommittedWriteContinuationSuffixContract>,
    pub(super) publish_committed_write_continuation_suffix_candidate: bool,
    pub(super) indexed_post_write_deopt_site_candidate: Option<IndexedPostWriteDeoptSiteCandidate>,
    pub(super) publish_indexed_post_write_deopt_site_candidate: bool,
    pub(super) frame_array_indexed_mutation_replay_prefix_contract:
        Option<FrameArrayIndexedMutationReplayPrefixContract>,
}

impl CompiledFn {

    pub fn has_bounded_numeric_loop_proof(&self) -> bool {
        self.bounded_numeric_loop_proven
    }

    pub fn has_bounded_packed_read_loop_proof(&self) -> bool {
        self.bounded_packed_read_loop_proven
    }

    pub fn indexed_write_resume_pair(
        &self,
        write_pc: usize,
    ) -> Option<&super::IndexedWriteResumePair> {
        self.indexed_write_resume_pairs.get(&write_pc)
    }

    pub fn indexed_write_status_transaction(
        &self,
        write_pc: usize,
    ) -> Option<&super::IndexedWriteStatusTransaction> {
        self.indexed_write_status_transactions.get(&write_pc)
    }

    pub fn paired_indexed_write_status_transaction(
        &self,
    ) -> Option<&super::PairedIndexedWriteStatusTransaction> {
        self.paired_indexed_write_status_transaction.as_ref()
    }

    pub fn paired_indexed_write_frame_base_transport(
        &self,
    ) -> Option<&super::PairedIndexedWriteFrameBaseTransport> {
        self.paired_indexed_write_frame_base_transport.as_ref()
    }
    pub fn paired_indexed_write_frame_base_site_ids(
        &self,
    ) -> Option<super::PairedIndexedWriteFrameBaseSiteIds> {
        self.paired_indexed_write_frame_base_site_ids
    }

    pub fn paired_indexed_write_transaction_preflight(&self) -> bool {
        let (Some(selector), Some(status), Some(transport), Some(site_ids)) = (
            self.paired_indexed_write_structural_selector.as_ref(),
            self.paired_indexed_write_status_transaction.as_ref(),
            self.paired_indexed_write_frame_base_transport.as_ref(),
            self.paired_indexed_write_frame_base_site_ids,
        ) else {
            return false;
        };
        super::paired_indexed_write_transaction_preflight(selector, status, transport, site_ids)
    }

    pub fn indexed_write_status_carrier_site_ids(&self, write_pc: usize) -> Option<(usize, usize)> {
        self.indexed_write_status_carrier_site_ids
            .get(&write_pc)
            .copied()
    }

    pub fn indexed_write_retry_transport(
        &self,
        write_pc: usize,
        live_slots: &[usize],
    ) -> Option<super::retry_transport::IndexedWriteRetryTransport> {
        let locals = self.indexed_post_write_resume_contract(write_pc, live_slots)?;
        super::retry_transport::indexed_write_retry_transport(
            write_pc,
            &locals,
            *self.indexed_write_operand_representations.get(&write_pc)?,
        )
    }

    pub fn indexed_post_write_resume_contract(
        &self,
        resume_pc: usize,
        live_slots: &[usize],
    ) -> Option<IndexedPostWriteResumeContract> {
        local_representation::post_write_resume_contract(
            resume_pc,
            live_slots,
            &self.indexed_post_write_local_representations,
        )
    }

    pub(super) fn generated_osr_defaults(input: GeneratedCompiledFnDefaults) -> Self {
        Self {
            func: input.func,
            uses_math: false,
            _module: input.module,
            _literal_storage: Vec::new(),
            deopt_sites: Vec::new(),
            vti_enabled: false,
            tb_metadata: None,
            tb_requires_proto_pairing: false,
            typed_i64: input.typed_i64,
            osr_snapshot_live_slots: input.osr_snapshot_live_slots,
            osr_storeback_slots: input.osr_storeback_slots,
            osr_normal_return_effects: Vec::new(),
            osr_storeback_suffix_literal_len: 0,
            osr_livein_numeric_consts: Vec::new(),
            osr_entry_initialized_slots: Vec::new(),
            indexed_additive_closure_loop_descriptors: Vec::new(),
            aria_callsite_direct_entry_contracts: Vec::new(),
            site135_in_body_packed_read_emit_count: 0,
            site135_length_fact_emit_count: 0,
            helper_coercion_relational_op_emit_count: 0,
            getprop_object_payload_cell_emit_count: 0,
            getprop_object_payload_cell_last_index_emit_count: 0,
            array_push1_obj_emit_count: 0,
            array_push1_num_emit_count: 0,
            array_push1_obj_effect_consumer_candidate_count: 0,
            array_push1_obj_result_transport_consumer_count: 0,
            array_push1_obj_static_init_prop_count: 0,
            array_push1_obj_receiver_slot: u16::MAX,
            array_push1_num_receiver_slot: u16::MAX,
            array_push1_num_pushed_value_slot: u16::MAX,
            array_push1_num_return_slot: u16::MAX,
            array_push1_num_return_call_pc: u32::MAX,
            array_push1_num_poststate_element_count: 0,
            array_push1_obj_receiver_slot_consumed_count: 0,
            array_push1_obj_receiver_slot_consumed_slot: u16::MAX,
            array_push1_num_receiver_slot_consumed_count: 0,
            array_push1_num_receiver_slot_consumed_slot: u16::MAX,
            side_effecting_array_method_call_count: 0,
            captured_upvalue_cell_helper_count: 0,
            masked_induction_sum_loop_descriptors: Vec::new(),
            osr_scalar_payload_slots: input.osr_scalar_payload_slots,
            osr_scalar_i64_payload_slots: input.osr_scalar_i64_payload_slots,
            stable_object_upvalue_indexed_property_shape_proofs: input
                .stable_object_upvalue_indexed_property_shape_proofs,
            stable_object_upvalue_entry_execute_ready: false,
            ic_site_ids: input.ic_site_ids,
            ic_site_descriptors: input.ic_site_descriptors,
            proved_array_length_mod_nonnegative_slots: Vec::new(),
            getprop_receiver_slots: Vec::new(),
            primitive_string_index_receiver_slots: Vec::new(),
            value_number_slots: input.value_number_slots,
            packed_read_elision_slots: Vec::new(),
            ordinary_packed_read_entry_request: None,
            ordinary_packed_positive_step_range_request: None,
            array_push_ic_loop_composition_request: None,
            ordinary_array_object_field_transaction_request: None,
            spectral_row_store_entry_request: None,
            frame_array_packed_metadata_receiver_slots: input
                .frame_array_packed_metadata_receiver_slots,
            packed_read_all_safe_i64_slots: input.packed_read_all_safe_i64_slots,
            masked_accumulator_u30_guards: Vec::new(),
            packed_read_accumulator_range_guards: Vec::new(),
            packed_read_bounded_index_sites: Vec::new(),
            packed_read_masked_index_guard_candidate_sites: Vec::new(),
            packed_read_masked_index_bound_requirements: Vec::new(),
            packed_read_affine_index_sites: Vec::new(),
            packed_read_affine_index_groups: Vec::new(),
            packed_read_affine_loop_bound_proofs: Vec::new(),
            mixed_domain_slots: MixedDomainSlots::default(),
            mixed_domain_osr: false,
            regexp_match_length_add: false,
            entry_object_or_undefined_return: false,
            entry_owned_string_result_return: false,
            entry_boolean_predicate_return: false,
            osr_resume_mode: false,
            multi_write_osr_candidate: None,
            monomorphic_property_read_candidate: None,
            monomorphic_string_property_read_candidate: None,
            committed_write_continuation_candidate: None,
            committed_write_continuation_suffix_contract: None,
            indexed_post_write_deopt_site_candidate: None,
            frame_array_indexed_mutation_replay_prefix_contract: None,
            guarded_captured_leaf_numeric_continuation_contracts: Vec::new(),
            guarded_captured_cell_facts: Vec::new(),
            guarded_captured_entry_vector_straight_body_candidate: false,
            guarded_captured_round_robin_branch_body_candidate: false,
            guarded_captured_entry_vector_read_receiver_slots: Vec::new(),
            guarded_captured_dense_read_descriptors: Vec::new(),
            guarded_captured_indexed_leaf_facts: Vec::new(),
            indexed_write_overflow_stack_recovery_plan: None,
            heterogeneous_rmw_recovery_plan: None,
            paired_object_field_rmw_recovery_plan: None,
            indexed_post_write_local_representations: Vec::new(),
            indexed_write_operand_representations: std::collections::BTreeMap::new(),
            indexed_write_resume_pairs: std::collections::BTreeMap::new(),
            indexed_write_status_transactions: std::collections::BTreeMap::new(),
            paired_indexed_write_status_transaction: None,
            paired_indexed_write_structural_selector: None,
            paired_indexed_write_frame_base_transport: None,
            paired_indexed_write_frame_base_site_ids: None,
            indexed_write_status_carrier_site_ids: std::collections::BTreeMap::new(),
            runtime_payload_continuation_contract: None,
            callable_payload_direct_leaf_consumption: None,
            direct_leaf_additive_loop_continuations: Vec::new(),
            runtime_payload_loop_continuation_shapes: Vec::new(),
            osr_loop_continuation_domain_shapes: Vec::new(),
            runtime_payload_owned_string_push_stack_shapes: Vec::new(),
            tagged_normal_return_fact: None,
            tagged_normal_return_tls_requirements: None,
            tagged_normal_return_helper_requirements: None,
            normalized_osr_normal_return_control: false,
            bounded_numeric_loop_proven: false,
            bounded_packed_read_loop_proven: false,
            spectral_pair_length_fact_requirements: Vec::new(),
            osr_entry_range_guards: Vec::new(),
            recurrence_body_descriptors: Vec::new(),
            typed_array_kind_specs: Vec::new(),
            string_direct_charcode_receiver_slots: Vec::new(),
            borrowed_string_result_direct_charcode_receiver_slots: Vec::new(),
            direct_call_packed_sum_receiver_slots: Vec::new(),
            fannkuch_active_continuation_candidates: Vec::new(),
            dense_packed_counted_region_candidates: Vec::new(),
            dense_packed_whole_body_candidates: Vec::new(),
            object_field_rmw_descriptor_facts: Vec::new(),
            object_field_rmw_own_segment_fact_count: 0,
            object_field_rmw_own_segment_facts: Vec::new(),
            object_field_rmw_multi_receiver_own_segment_candidate_count: 0,
            object_field_rmw_deopt_domain_maps: Vec::new(),
            tagged_runtime_payload_deopt_domain_maps: Vec::new(),
            site135_packed_read_deopt_domain_maps: Vec::new(),
            safe_int_overflow_deopt_domain_maps: Vec::new(),
            spectral_fused_read_deopt_domain_maps: Vec::new(),
            deopt_local_representations: Vec::new(),
        }
    }

    pub(super) fn ordinary_from_tail_publication(
        input: OrdinaryCompiledFnTailPublicationInput,
    ) -> Self {
        let post_emission_publication = input.post_emission_publication;
        Self::ordinary_from_publication(OrdinaryCompiledFnPublicationInput {
            func: input.jit_publication.func,
            module: input.jit_publication.leaked_module,
            tb_metadata: input.jit_publication.tb_metadata,
            lowering_publication: OrdinaryCompiledFnLoweringPublication {
                deopt_sites: input.deopt_sites,
                vti_enabled: input.vti_enabled,
                typed_i64: input.typed_i64,
                literal_storage: input.literal_storage,
                osr_scalar_payload_slots: input.osr_scalar_payload_slots,
                osr_scalar_i64_payload_slots: input.osr_scalar_i64_payload_slots,
                stable_object_upvalue_indexed_property_shape_proofs: input
                    .stable_object_upvalue_indexed_property_shape_proofs,
                ic_site_ids: input.ic_site_ids,
                ic_site_descriptors: input.ic_site_descriptors,
                proved_array_length_mod_nonnegative_slots: input
                    .proved_array_length_mod_nonnegative_slots,
                getprop_receiver_slots: post_emission_publication.getprop_receiver_slots,
                value_number_slots: post_emission_publication.value_number_slots,
                packed_read_accumulator_range_guards: input.packed_read_accumulator_range_guards,
                mixed_domain_slots: input.mixed_domain_slots,
                mixed_domain_osr: input.mixed_domain_osr,
            },
            entry_return_publication: OrdinaryCompiledFnEntryReturnPublication {
                regexp_match_length_add: input.regexp_match_length_add,
                entry_object_or_undefined_return: input.entry_object_or_undefined_return,
                entry_owned_string_result_return: input.entry_owned_string_result_return,
                entry_boolean_predicate_return: input.entry_boolean_predicate_return,
            },
            osr_finalization: post_emission_publication.osr_finalization,
            candidate_publication: OrdinaryCompiledFnCandidatePublication {
                multi_write_osr_candidate: input.multi_write_osr_candidate,
                publish_multi_write_osr_candidate: input.publish_multi_write_osr_candidate,
                monomorphic_property_read_candidate: input.monomorphic_property_read_candidate,
                monomorphic_string_property_read_candidate: input
                    .monomorphic_string_property_read_candidate,
                committed_write_continuation_candidate: input
                    .committed_write_continuation_candidate,
                committed_write_continuation_suffix_candidate: input
                    .committed_write_continuation_suffix_candidate,
                publish_committed_write_continuation_suffix_candidate: input
                    .publish_committed_write_continuation_suffix_candidate,
                indexed_post_write_deopt_site_candidate: input
                    .indexed_post_write_deopt_site_candidate,
                publish_indexed_post_write_deopt_site_candidate: input
                    .publish_indexed_post_write_deopt_site_candidate,
                frame_array_indexed_mutation_replay_prefix_contract: input
                    .frame_array_indexed_mutation_replay_prefix_contract,
            },
            loop_metadata: OrdinaryCompiledFnLoopMetadataPublication {
                spectral_pair_length_fact_requirements: input
                    .spectral_pair_length_fact_requirements,
                osr_entry_range_guards: input.osr_entry_range_guards,
                recurrence_body_descriptors: input.recurrence_body_descriptors,
                indexed_additive_closure_loop_descriptors: input
                    .indexed_additive_closure_loop_descriptors,
                masked_induction_sum_loop_descriptors: input.masked_induction_sum_loop_descriptors,
                typed_array_kind_specs: input.typed_array_kind_specs,
            },
            execution_policy: post_emission_publication.execution_policy,
            osr_publication_metadata: post_emission_publication.osr_publication_metadata,
            osr_normal_return_effects: input.osr_normal_return_effects,
            packed_read_publication: post_emission_publication.packed_read_publication,
            published_counters: input.published_counters,
            tail_metadata: post_emission_publication.tail_metadata,
        })
    }

    pub(super) fn ordinary_from_publication(input: OrdinaryCompiledFnPublicationInput) -> Self {
        Self {
            func: input.func,
            uses_math: input.execution_policy.uses_math,
            _module: input.module,
            _literal_storage: input.lowering_publication.literal_storage,
            deopt_sites: input.lowering_publication.deopt_sites,
            vti_enabled: input.lowering_publication.vti_enabled,
            tb_metadata: input.tb_metadata,
            tb_requires_proto_pairing: input.execution_policy.tb_requires_proto_pairing,
            osr_snapshot_live_slots: input.osr_publication_metadata.snapshot_live_slots,
            osr_storeback_slots: input.osr_publication_metadata.storeback_slots,
            osr_normal_return_effects: input.osr_normal_return_effects,
            osr_storeback_suffix_literal_len: input
                .osr_publication_metadata
                .storeback_suffix_literal_len,
            osr_livein_numeric_consts: input.osr_publication_metadata.livein_numeric_consts,
            osr_entry_initialized_slots: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .osr_entry_initialized_slots,
            osr_scalar_payload_slots: input.lowering_publication.osr_scalar_payload_slots,
            osr_scalar_i64_payload_slots: input.lowering_publication.osr_scalar_i64_payload_slots,
            stable_object_upvalue_indexed_property_shape_proofs: input
                .lowering_publication
                .stable_object_upvalue_indexed_property_shape_proofs,
            stable_object_upvalue_entry_execute_ready: input
                .osr_finalization
                .stable_object_upvalue_entry_execute_ready,
            deopt_local_representations: input.osr_finalization.deopt_local_representations,
            site135_in_body_packed_read_emit_count: input
                .published_counters
                .site135_in_body_packed_read_emit_count,
            site135_length_fact_emit_count: input.published_counters.site135_length_fact_emit_count,
            ic_site_ids: input.lowering_publication.ic_site_ids,
            ic_site_descriptors: input.lowering_publication.ic_site_descriptors,
            proved_array_length_mod_nonnegative_slots: input
                .lowering_publication
                .proved_array_length_mod_nonnegative_slots,
            getprop_receiver_slots: input.lowering_publication.getprop_receiver_slots,
            primitive_string_index_receiver_slots: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .primitive_string_index_receiver_slots,
            value_number_slots: input.lowering_publication.value_number_slots,
            packed_read_elision_slots: input.packed_read_publication.packed_read_elision_slots,
            ordinary_packed_read_entry_request: None,
            ordinary_packed_positive_step_range_request: None,
            array_push_ic_loop_composition_request: None,
            ordinary_array_object_field_transaction_request: None,
            spectral_row_store_entry_request: None,
            frame_array_packed_metadata_receiver_slots: input
                .packed_read_publication
                .frame_array_packed_metadata_receiver_slots,
            packed_read_all_safe_i64_slots: input
                .packed_read_publication
                .packed_read_all_safe_i64_slots,
            masked_accumulator_u30_guards: input
                .packed_read_publication
                .masked_accumulator_u30_guards,
            packed_read_accumulator_range_guards: input
                .lowering_publication
                .packed_read_accumulator_range_guards,
            packed_read_bounded_index_sites: input
                .packed_read_publication
                .packed_read_bounded_index_sites,
            packed_read_masked_index_guard_candidate_sites: input
                .packed_read_publication
                .packed_read_masked_index_guard_candidate_sites,
            packed_read_masked_index_bound_requirements: input
                .packed_read_publication
                .packed_read_masked_index_bound_requirements,
            packed_read_affine_index_sites: input
                .packed_read_publication
                .packed_read_affine_index_sites,
            packed_read_affine_index_groups: input
                .packed_read_publication
                .packed_read_affine_index_groups,
            packed_read_affine_loop_bound_proofs: input
                .packed_read_publication
                .packed_read_affine_loop_bound_proofs,
            mixed_domain_slots: input.lowering_publication.mixed_domain_slots.clone(),
            mixed_domain_osr: input.lowering_publication.mixed_domain_osr,
            regexp_match_length_add: input.entry_return_publication.regexp_match_length_add,
            entry_object_or_undefined_return: input
                .entry_return_publication
                .entry_object_or_undefined_return,
            entry_owned_string_result_return: input
                .entry_return_publication
                .entry_owned_string_result_return,
            entry_boolean_predicate_return: input
                .entry_return_publication
                .entry_boolean_predicate_return,
            osr_resume_mode: input.osr_finalization.osr_resume_mode,
            multi_write_osr_candidate: if input
                .candidate_publication
                .publish_multi_write_osr_candidate
            {
                input.candidate_publication.multi_write_osr_candidate
            } else {
                None
            },
            monomorphic_property_read_candidate: input
                .candidate_publication
                .monomorphic_property_read_candidate,
            monomorphic_string_property_read_candidate: input
                .candidate_publication
                .monomorphic_string_property_read_candidate,
            committed_write_continuation_candidate: input
                .candidate_publication
                .committed_write_continuation_candidate,
            committed_write_continuation_suffix_contract: if input
                .candidate_publication
                .publish_committed_write_continuation_suffix_candidate
            {
                input
                    .candidate_publication
                    .committed_write_continuation_suffix_candidate
            } else {
                None
            },
            indexed_post_write_deopt_site_candidate: if input
                .candidate_publication
                .publish_indexed_post_write_deopt_site_candidate
            {
                input
                    .candidate_publication
                    .indexed_post_write_deopt_site_candidate
            } else {
                None
            },
            frame_array_indexed_mutation_replay_prefix_contract: input
                .candidate_publication
                .frame_array_indexed_mutation_replay_prefix_contract,
            guarded_captured_leaf_numeric_continuation_contracts: Vec::new(),
            guarded_captured_cell_facts: Vec::new(),
            guarded_captured_entry_vector_straight_body_candidate: false,
            guarded_captured_round_robin_branch_body_candidate: false,
            guarded_captured_entry_vector_read_receiver_slots: Vec::new(),
            guarded_captured_dense_read_descriptors: Vec::new(),
            guarded_captured_indexed_leaf_facts: Vec::new(),
            indexed_write_overflow_stack_recovery_plan: None,
            heterogeneous_rmw_recovery_plan: None,
            paired_object_field_rmw_recovery_plan: None,
            indexed_post_write_local_representations: Vec::new(),
            indexed_write_operand_representations: std::collections::BTreeMap::new(),
            indexed_write_resume_pairs: std::collections::BTreeMap::new(),
            indexed_write_status_transactions: std::collections::BTreeMap::new(),
            paired_indexed_write_status_transaction: None,
            paired_indexed_write_structural_selector: None,
            paired_indexed_write_frame_base_transport: None,
            paired_indexed_write_frame_base_site_ids: None,
            indexed_write_status_carrier_site_ids: std::collections::BTreeMap::new(),
            runtime_payload_continuation_contract: None,
            callable_payload_direct_leaf_consumption: None,
            direct_leaf_additive_loop_continuations: Vec::new(),
            runtime_payload_loop_continuation_shapes: Vec::new(),
            osr_loop_continuation_domain_shapes: Vec::new(),
            runtime_payload_owned_string_push_stack_shapes: Vec::new(),
            tagged_normal_return_fact: None,
            tagged_normal_return_tls_requirements: None,
            tagged_normal_return_helper_requirements: None,
            normalized_osr_normal_return_control: false,
            bounded_numeric_loop_proven: false,
            bounded_packed_read_loop_proven: false,
            spectral_pair_length_fact_requirements: input
                .loop_metadata
                .spectral_pair_length_fact_requirements,
            osr_entry_range_guards: input.loop_metadata.osr_entry_range_guards,
            recurrence_body_descriptors: input.loop_metadata.recurrence_body_descriptors,
            indexed_additive_closure_loop_descriptors: input
                .loop_metadata
                .indexed_additive_closure_loop_descriptors,
            aria_callsite_direct_entry_contracts: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .aria_callsite_direct_entry_contracts,
            masked_induction_sum_loop_descriptors: input
                .loop_metadata
                .masked_induction_sum_loop_descriptors,
            helper_coercion_relational_op_emit_count: input
                .published_counters
                .helper_coercion_relational_op_emit_count,
            getprop_object_payload_cell_emit_count: input
                .published_counters
                .getprop_object_payload_cell_emit_count,
            getprop_object_payload_cell_last_index_emit_count: input
                .published_counters
                .getprop_object_payload_cell_last_index_emit_count,
            array_push1_obj_emit_count: input.published_counters.array_push1_obj_emit_count,
            array_push1_num_emit_count: input.published_counters.array_push1_num_emit_count,
            array_push1_obj_effect_consumer_candidate_count: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_obj_effect_consumer_candidate_count,
            array_push1_obj_result_transport_consumer_count: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_obj_result_transport_consumer_count,
            array_push1_obj_static_init_prop_count: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_obj_static_init_prop_count,
            array_push1_obj_receiver_slot: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_obj_receiver_slot,
            array_push1_num_receiver_slot: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_num_receiver_slot,
            array_push1_num_pushed_value_slot: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_num_pushed_value_slot,
            array_push1_num_return_slot: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_num_return_slot,
            array_push1_num_return_call_pc: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_num_return_call_pc,
            array_push1_num_poststate_element_count: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .array_push1_num_poststate_element_count,
            array_push1_obj_receiver_slot_consumed_count: input
                .published_counters
                .array_push1_obj_receiver_slot_consumed_count,
            array_push1_obj_receiver_slot_consumed_slot: input
                .published_counters
                .array_push1_obj_receiver_slot_consumed_slot,
            array_push1_num_receiver_slot_consumed_count: input
                .published_counters
                .array_push1_num_receiver_slot_consumed_count,
            array_push1_num_receiver_slot_consumed_slot: input
                .published_counters
                .array_push1_num_receiver_slot_consumed_slot,
            side_effecting_array_method_call_count: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .side_effecting_array_method_call_count,
            captured_upvalue_cell_helper_count: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .captured_upvalue_cell_helper_count,
            typed_i64: input.lowering_publication.typed_i64,
            typed_array_kind_specs: input.loop_metadata.typed_array_kind_specs,
            string_direct_charcode_receiver_slots: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .string_direct_charcode_receiver_slots
                .into_iter()

                .filter(|slot| {
                    !input
                        .lowering_publication
                        .mixed_domain_slots
                        .object_slots
                        .contains(slot)
                        && !input
                            .lowering_publication
                            .mixed_domain_slots
                            .object_or_null_slots
                            .contains(slot)
                })
                .collect(),
            borrowed_string_result_direct_charcode_receiver_slots: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .borrowed_string_result_direct_charcode_receiver_slots,
            direct_call_packed_sum_receiver_slots: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .direct_call_packed_sum_receiver_slots,
            fannkuch_active_continuation_candidates: Vec::new(),
            dense_packed_counted_region_candidates: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .dense_packed_counted_region_candidates,
            dense_packed_whole_body_candidates: input
                .tail_metadata
                .compiled_fn_publication_metadata
                .dense_packed_whole_body_candidates,
            object_field_rmw_descriptor_facts: input
                .tail_metadata
                .object_field_rmw_publication
                .descriptor_facts,
            object_field_rmw_own_segment_fact_count: input
                .tail_metadata
                .object_field_rmw_publication
                .own_segment_fact_count,
            object_field_rmw_own_segment_facts: input
                .tail_metadata
                .object_field_rmw_publication
                .own_segment_facts,
            object_field_rmw_multi_receiver_own_segment_candidate_count: input
                .tail_metadata
                .object_field_rmw_publication
                .multi_receiver_own_segment_candidate_count,
            object_field_rmw_deopt_domain_maps: input
                .osr_finalization
                .object_field_rmw_deopt_domain_maps,
            tagged_runtime_payload_deopt_domain_maps: Vec::new(),
            site135_packed_read_deopt_domain_maps: input
                .osr_finalization
                .site135_packed_read_deopt_domain_maps,
            safe_int_overflow_deopt_domain_maps: input
                .osr_finalization
                .safe_int_overflow_deopt_domain_maps,
            spectral_fused_read_deopt_domain_maps: Vec::new(),
        }
    }
}

impl std::fmt::Debug for CompiledFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CompiledFn({:?})", self.func)
    }
}
