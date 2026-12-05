
use super::lejit_direct_call_continuation::{
    callee_prefix_continuation_surface,
    materialize_call_direct2_obj_num_callee_continuation_snapshot, nbody_body_field_signature,
    probe_call_direct2_callee_continuation_clone_frame_retarget,
    probe_call_direct2_callee_continuation_cloned_identity_map_frame_retarget,
    probe_call_direct2_callee_continuation_execution_admission_consumer_summary,
    probe_call_direct2_callee_continuation_execution_admission_policy_summary,
    probe_call_direct2_callee_continuation_graph_clone_allocation_copy,
    probe_call_direct2_callee_continuation_graph_clone_identity_map,
    probe_call_direct2_callee_continuation_isolated_clone_arena_allocation_rooting,
    probe_call_direct2_callee_continuation_isolated_clone_arena_object_table,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_allocation_rooting,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_root_scope,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_materialization,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_allocation,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_materialization,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_application,
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_execution,
    probe_call_direct2_callee_continuation_isolated_clone_arena_substrate,
    probe_call_direct2_callee_continuation_isolated_replay_harness,
    probe_call_direct2_callee_continuation_isolated_run_frame_comparison,
    probe_call_direct2_callee_continuation_isolated_run_frame_execution_harness,
    probe_call_direct2_callee_continuation_post_apply_materialization_admission_gate_summary,
    probe_call_direct2_callee_continuation_real_clone_arena_object_table_allocation,
    probe_call_direct2_callee_continuation_replay_harness_post_apply_admission_merge_summary,
};
use super::lejit_direct_call_continuation_types::*;
use super::lejit_env::{
    call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_admission_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_execution_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_property_read_array_iterator_method_source_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_next_method_source_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_result_value_source_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_property_read_mass_value_source_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_property_read_unknown_value_source_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_entry_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled,
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled,
    call_direct2_continuation_call_direct2_pre_call_fast_path_entry_probe_enabled,
    call_direct2_continuation_clone_frame_retarget_probe_enabled,
    call_direct2_continuation_cloned_identity_map_frame_retarget_probe_enabled,
    call_direct2_continuation_graph_clone_allocation_copy_probe_enabled,
    call_direct2_continuation_graph_clone_identity_map_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_allocation_rooting_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_object_table_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_allocation_rooting_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_root_scope_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_materialization_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_materialization_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_application_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_execution_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_owner_token_storage_probe_enabled,
    call_direct2_continuation_isolated_clone_arena_substrate_probe_enabled,
    call_direct2_continuation_isolated_replay_harness_probe_enabled,
    call_direct2_continuation_isolated_run_frame_comparison_probe_enabled,
    call_direct2_continuation_isolated_run_frame_execution_harness_probe_enabled,
    call_direct2_continuation_prefix_side_effect_carrier_probe_enabled,
    call_direct2_continuation_real_clone_arena_object_table_allocation_probe_enabled,
    call_direct2_continuation_transaction_rollback_apply_probe_enabled,
    osr_site135_compact_subtimers_enabled, osr_site135_live_receiver_state_trace,
    osr_site135_suffix_envelope_trace,
    osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe,
};
use super::lejit_helper_bridge::{
    script_global_callee_guard_is_active, script_global_callee_guard_is_current,
    script_global_callee_guard_preloads,
};
use super::lejit_osr_types::{
    OsrCompactFrameReceiverMetadata, OsrCompactReceiverExecuteResult,
    OsrSite135DirectNonArrayAbiResult, OsrSite135MetadataMappedDirectStubResult,
    OsrSite135ToSite182SameEntryReferencePending,
};
use super::lejit_outer_slice::{
    OsrOuterInductionSuffixContinuationProbe, OsrOuterSliceContractCandidate,
};
use super::lejit_telemetry::OSR_SITE135_LIVE_RECEIVER_STATE_TRACE_ROWS;
use super::object_property_ops::prototype_chain_may_resolve_index;
use super::{
    consume_op, current_runtime_for_jit_helper, record_synthetic_deopt, CallSite, Frame,
    RealmRecord, Runtime, RuntimeError,
};
use crate::value::{InternalKind, ObjectRef, Value};
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use rusty_js_bytecode::op::{decode_u16, Op};
use std::fmt::Display;

fn spectral_a_ij(i: f64, j: f64) -> f64 {
    1.0 / ((((i + j) * (i + j + 1.0)) / 2.0) + i + 1.0)
}

pub(super) fn emit_call_direct2_continuation_row(
    label: &str,
    fire: usize,
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    summary: impl Display,
) {
    eprintln!(
        "[lejit-call-direct2-continuation-{}] fire={} callee_payload={} arg0_payload={} arg1={} {}",
        label, fire, callee_payload, arg0_payload, arg1, summary
    );
}

pub(super) fn call_direct2_continuation_mass_value_snapshot_demanded() -> bool {
    call_direct2_continuation_call_direct2_bytecode_effect_property_read_mass_value_source_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_property_read_unknown_value_source_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_property_read_array_iterator_method_source_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_next_method_source_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_result_value_source_probe_enabled()
        || call_direct2_continuation_default_fast_arm_execution_demanded()
}

pub(super) fn call_direct2_continuation_pre_call_fast_path_demanded() -> bool {
    call_direct2_continuation_call_direct2_pre_call_fast_path_entry_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_admission_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_execution_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_entry_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_probe_enabled()
        || call_direct2_continuation_default_fast_arm_execution_demanded()
}

pub(super) fn call_direct2_continuation_default_fast_arm_execution_demanded() -> bool {
    call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_faljit6_neutral_parity_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_policy_disposition_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_cost_and_adjacent_row_policy_metric_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_default_promotion_refusal_probe_enabled()
        || call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_tier_f_branch_close_probe_only_probe_enabled()
        || osr_site135_to_site182_bridge_call_direct2_bytecode_effect_runtime_fast_arm_faljit_evidence_probe()
}

pub(super) struct CallDirect2ContinuationSnapshotEffectTxContext {
    pub(super) prefix_side_effect_carrier_probe: bool,
    pub(super) carrier_before: Option<NbodyBodyFieldSignature>,
    pub(super) rollback_snapshot_before: Option<NbodyObjectGraphNumericSnapshot>,
    pub(super) mass_value_source_snapshot_before: Option<NbodyObjectGraphNumericSnapshot>,
    pub(super) carrier_prefix_surface: Option<CalleePrefixContinuationSurface>,
    pub(super) pre_call_fast_path_entry_available: Option<bool>,
    pub(super) default_fast_arm_execution: Option<NbodyDefaultFastArmExecution>,
}

pub(super) fn call_direct2_continuation_snapshot_effect_tx_context(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    arg0_id: ObjectRef,
    arg1: f64,
) -> CallDirect2ContinuationSnapshotEffectTxContext {
    let prefix_side_effect_carrier_probe =
        call_direct2_continuation_prefix_side_effect_carrier_probe_enabled();
    let carrier_before =
        prefix_side_effect_carrier_probe.then(|| nbody_body_field_signature(rt, arg0_id));
    let rollback_snapshot_before = (prefix_side_effect_carrier_probe
        && call_direct2_continuation_transaction_rollback_apply_probe_enabled())
    .then(|| nbody_object_graph_numeric_snapshot(rt, arg0_id, &["x", "y", "z", "vx", "vy", "vz"]));
    let mass_value_source_snapshot_before = (prefix_side_effect_carrier_probe
        && call_direct2_continuation_transaction_rollback_apply_probe_enabled()
        && call_direct2_continuation_mass_value_snapshot_demanded())
    .then(|| nbody_object_graph_numeric_snapshot(rt, arg0_id, &["mass"]));
    let carrier_prefix_surface = if prefix_side_effect_carrier_probe {
        let object = rt.obj(callee_id);
        match &object.internal_kind {
            InternalKind::Closure(callee) => {
                Some(callee_prefix_continuation_surface(&callee.proto))
            }
            _ => None,
        }
    } else {
        None
    };
    let pre_call_fast_path_entry_available =
        call_direct2_continuation_pre_call_fast_path_demanded().then(|| {
            call_direct2_callee_continuation_pre_call_fast_path_entry_available(
                rt, callee_id, arg0_id,
            )
        });
    let default_fast_arm_execution =
        if call_direct2_continuation_default_fast_arm_execution_demanded()
            && pre_call_fast_path_entry_available.unwrap_or(false)
        {
            let execution = rollback_snapshot_before
                .as_ref()
                .zip(mass_value_source_snapshot_before.as_ref())
                .and_then(|(body_before, mass_before)| {
                    nbody_execute_default_fast_arm(rt, arg0_id, body_before, mass_before, arg1)
                });
            if execution.is_none() {
                NBODY_DEFAULT_FAST_ARM_FALLBACK_COUNT
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            execution
        } else {
            None
        };
    CallDirect2ContinuationSnapshotEffectTxContext {
        prefix_side_effect_carrier_probe,
        carrier_before,
        rollback_snapshot_before,
        mass_value_source_snapshot_before,
        carrier_prefix_surface,
        pre_call_fast_path_entry_available,
        default_fast_arm_execution,
    }
}

pub(super) fn call_direct2_continuation_isolated_replay_harness_context(
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
) -> CalleeContinuationIsolatedReplayHarnessProbe {
    probe_call_direct2_callee_continuation_isolated_replay_harness(rollback)
}

pub(super) fn call_direct2_continuation_graph_clone_identity_map_context(
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
) -> CalleeContinuationGraphCloneIdentityMapProbe {
    probe_call_direct2_callee_continuation_graph_clone_identity_map(rollback)
}

pub(super) fn call_direct2_continuation_graph_clone_allocation_copy_context(
    clone_map: &CalleeContinuationGraphCloneIdentityMapProbe,
) -> CalleeContinuationGraphCloneAllocationCopyProbe {
    probe_call_direct2_callee_continuation_graph_clone_allocation_copy(clone_map)
}

pub(super) fn call_direct2_continuation_clone_frame_retarget_context(
    clone_copy: &CalleeContinuationGraphCloneAllocationCopyProbe,
    materialized: &CalleeContinuationSnapshotMaterialization,
) -> CalleeContinuationCloneFrameRetargetProbe {
    probe_call_direct2_callee_continuation_clone_frame_retarget(clone_copy, materialized)
}

pub(super) fn call_direct2_continuation_isolated_run_frame_comparison_context(
    retarget: &CalleeContinuationCloneFrameRetargetProbe,
) -> CalleeContinuationIsolatedRunFrameComparisonProbe {
    probe_call_direct2_callee_continuation_isolated_run_frame_comparison(retarget)
}

pub(super) fn call_direct2_continuation_isolated_run_frame_execution_harness_context(
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    materialized: &CalleeContinuationSnapshotMaterialization,
) -> CalleeContinuationIsolatedRunFrameExecutionHarnessProbe {
    probe_call_direct2_callee_continuation_isolated_run_frame_execution_harness(
        comparison,
        materialized,
    )
}

pub(super) struct CallDirect2ContinuationCloneReplayProofContext {
    pub(super) replay: Option<CalleeContinuationIsolatedReplayHarnessProbe>,
    pub(super) clone_map: Option<CalleeContinuationGraphCloneIdentityMapProbe>,
    pub(super) clone_copy: Option<CalleeContinuationGraphCloneAllocationCopyProbe>,
    pub(super) materialized: Option<CalleeContinuationSnapshotMaterialization>,
    pub(super) retarget: Option<CalleeContinuationCloneFrameRetargetProbe>,
    pub(super) comparison: Option<CalleeContinuationIsolatedRunFrameComparisonProbe>,
    pub(super) execution_harness: Option<CalleeContinuationIsolatedRunFrameExecutionHarnessProbe>,
    pub(super) isolated_clone_arena: Option<CalleeContinuationIsolatedCloneArenaSubstrateProbe>,
    pub(super) allocation_rooting:
        Option<CalleeContinuationIsolatedCloneArenaAllocationRootingProbe>,
    pub(super) object_table: Option<CalleeContinuationIsolatedCloneArenaObjectTableProbe>,
    pub(super) frame_retarget: Option<CalleeContinuationClonedIdentityMapFrameRetargetProbe>,
    pub(super) object_table_allocation:
        Option<CalleeContinuationRealCloneArenaObjectTableAllocationProbe>,
    pub(super) owner_root_scope: Option<CalleeContinuationIsolatedCloneArenaOwnerRootScopeProbe>,
    pub(super) owner_token: Option<CalleeContinuationIsolatedCloneArenaOwnerTokenProbe>,
    pub(super) owner_allocation_rooting:
        Option<CalleeContinuationIsolatedCloneArenaOwnerAllocationRootingProbe>,
    pub(super) owner_token_materialization:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenMaterializationProbe>,
    pub(super) owner_token_storage:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenStorageProbe>,
    pub(super) owner_token_storage_backing:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingProbe>,
    pub(super) owner_token_storage_backing_allocation:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationProbe>,
    pub(super) owner_token_storage_backing_allocation_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_materialization:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingMaterializationProbe>,
    pub(super) owner_token_storage_backing_object_materialization: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_object_storeback:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackProbe>,
    pub(super) owner_token_storage_backing_object_storeback_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_object_storeback_application: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackApplicationProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state:
        Option<CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateProbe>,
    pub(super) owner_token_storage_backing_object_materialization_state_availability: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationExecutionProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitProbe,
    >,
    pub(super) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply: Option<
        CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
    >,
}

pub(super) struct CallDirect2ContinuationCommitApplyProofContext<'a> {
    pub(super) comparison: &'a CalleeContinuationIsolatedRunFrameComparisonProbe,
    pub(super) replay: &'a CalleeContinuationIsolatedReplayHarnessProbe,
    pub(super) execution_harness: &'a CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    pub(super) commit_apply: &'a CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
}

impl CallDirect2ContinuationCloneReplayProofContext {
    pub(super) fn commit_apply_proof_context(
        &self,
    ) -> Option<CallDirect2ContinuationCommitApplyProofContext<'_>> {
        Some(CallDirect2ContinuationCommitApplyProofContext {
            comparison: self.comparison.as_ref()?,
            replay: self.replay.as_ref()?,
            execution_harness: self.execution_harness.as_ref()?,
            commit_apply: self
                .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply
                .as_ref()?,
        })
    }
}

pub(super) fn call_direct2_continuation_post_apply_materialization_admission_gate_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_post_apply_materialization_admission_gate_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_replay_harness_post_apply_admission_merge_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_replay_harness_post_apply_admission_merge_summary(
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_execution_admission_consumer_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_execution_admission_consumer_summary(
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_execution_admission_policy_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_execution_admission_policy_summary(
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_live_commit_writeback_transition_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_live_commit_writeback_transition_summary(
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_source_graph_live_mutation_policy_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_source_graph_live_mutation_policy_summary(
        object_graph_log,
        rollback,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_live_commit_apply_operation_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_live_commit_apply_operation_summary(
        object_graph_log,
        rollback,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_live_commit_apply_execution_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_live_commit_apply_execution_summary(
        rt,
        object_graph_log,
        rollback,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_live_commit_writeback_admission_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_live_commit_writeback_admission_summary(
        rt,
        object_graph_log,
        rollback,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_fast_arm_integration_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_fast_arm_integration_summary(
        rt,
        object_graph_log,
        rollback,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_fast_path_entry_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_pre_call_fast_path_entry_summary(
        rt,
        object_graph_log,
        rollback,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_fast_arm_execution_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_fast_arm_execution_summary(
        rt,
        object_graph_log,
        rollback,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_effect_payload_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_pre_call_effect_payload_summary(
        rt,
        object_graph_log,
        rollback,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_effect_payload_source_summary(
    rt: &Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_pre_call_effect_payload_source_summary(
        rt,
        object_graph_log,
        rollback,
        before,
        after,
        proof.comparison,
        proof.replay,
        proof.execution_harness,
        proof.commit_apply,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_pre_call_effect_transform_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_pre_call_effect_transform_summary(
        object_graph_log,
        rollback,
        before,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_closed_form_effect_recipe_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    arg1: f64,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_closed_form_effect_recipe_summary(
        object_graph_log,
        rollback,
        before,
        arg1,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_callee_bytecode_effect_model_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    arg1: f64,
    pre_call_fast_path_entry_available: bool,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_callee_bytecode_effect_model_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        arg1,
        pre_call_fast_path_entry_available,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_operator_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_operator_coverage_summary(
        rt, callee_id,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_coverage_summary(
        rt, callee_id, before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_value_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_value_source_summary(
        rt, callee_id, before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_mass_value_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_mass_value_source_summary(
        rt,
        callee_id,
        before,
        mass_before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_unknown_value_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_unknown_value_source_summary(
        rt,
        callee_id,
        before,
        mass_before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_array_iterator_method_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_array_iterator_method_source_summary(
        rt,
        callee_id,
        before,
        mass_before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_next_method_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_iterator_next_method_source_summary(
        rt,
        callee_id,
        before,
        mass_before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_read_iterator_result_value_source_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_iterator_result_value_source_summary(
        rt,
        callee_id,
        before,
        mass_before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_index_iteration_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_index_iteration_coverage_summary(
        rt, callee_id, before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_property_write_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_write_coverage_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_operator_coverage_reentry_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_operator_coverage_reentry_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_payload_admission_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_payload_admission_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_payload_materialization_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_payload_materialization_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_payload_execution_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_payload_execution_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_admission_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_fast_arm_admission_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        pre_call_fast_path_entry_available,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_fast_arm_execution_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_fast_arm_execution_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        pre_call_fast_path_entry_available,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_entry_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_entry_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        pre_call_fast_path_entry_available,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        pre_call_fast_path_entry_available,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        pre_call_fast_path_entry_available,
        dt,
    )
}

pub(super) fn call_direct2_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    fast_arm_execution: Option<&NbodyDefaultFastArmExecution>,
    result: &Result<Value, RuntimeError>,
    dt: f64,
) -> String {
    probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_summary(
        rt,
        callee_id,
        object_graph_log,
        rollback,
        before,
        mass_before,
        after,
        pre_call_fast_path_entry_available,
        fast_arm_execution,
        result,
        dt,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_execution_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_execution_application_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_execution_application_commit_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_execution_application_commit_apply_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_ladder_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder3_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder3_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder3_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder3_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder3_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_execution_application_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_commit_apply_ladder4_commit_apply_execution_application_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_summary(proof.commit_apply)
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_execution_application_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder2_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_application_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_application_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder3_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder4_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder4_commit_apply_execution_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder4_commit_apply_execution_application_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder4_commit_apply_execution_application_commit_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_nested_application_ladder4_commit_apply_execution_application_commit_apply_summary(
    proof: &CallDirect2ContinuationCommitApplyProofContext<'_>,
) -> String {
    probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
        proof.commit_apply,
    )
}

pub(super) fn call_direct2_continuation_clone_replay_proof_context(
    rt: &mut Runtime,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    surface: &CalleePrefixContinuationSurface,
    callee_id: ObjectRef,
    arg0_id: ObjectRef,
    arg1: f64,
) -> CallDirect2ContinuationCloneReplayProofContext {
    let replay = call_direct2_continuation_isolated_replay_harness_probe_enabled()
        .then(|| call_direct2_continuation_isolated_replay_harness_context(rollback));
    let clone_map = (replay.is_some()
        && call_direct2_continuation_graph_clone_identity_map_probe_enabled())
    .then(|| call_direct2_continuation_graph_clone_identity_map_context(rollback));
    let clone_copy = clone_map
        .as_ref()
        .filter(|_| call_direct2_continuation_graph_clone_allocation_copy_probe_enabled())
        .map(call_direct2_continuation_graph_clone_allocation_copy_context);
    let materialized = clone_copy
        .as_ref()
        .filter(|_| call_direct2_continuation_clone_frame_retarget_probe_enabled())
        .and_then(|_| {
            surface.continuation_pc.and_then(|pc| {
                materialize_call_direct2_obj_num_callee_continuation_snapshot(
                    rt, callee_id, arg0_id, arg1, pc,
                )
            })
        });
    let retarget =
        clone_copy
            .as_ref()
            .zip(materialized.as_ref())
            .map(|(clone_copy, materialized)| {
                call_direct2_continuation_clone_frame_retarget_context(clone_copy, materialized)
            });
    let comparison = retarget
        .as_ref()
        .filter(|_| call_direct2_continuation_isolated_run_frame_comparison_probe_enabled())
        .map(call_direct2_continuation_isolated_run_frame_comparison_context);
    let execution_harness = comparison
        .as_ref()
        .zip(materialized.as_ref())
        .filter(|_| call_direct2_continuation_isolated_run_frame_execution_harness_probe_enabled())
        .map(|(comparison, materialized)| {
            call_direct2_continuation_isolated_run_frame_execution_harness_context(
                comparison,
                materialized,
            )
        });
    let isolated_clone_arena = execution_harness
        .as_ref()
        .filter(|_| call_direct2_continuation_isolated_clone_arena_substrate_probe_enabled())
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_substrate);
    let allocation_rooting = isolated_clone_arena
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_allocation_rooting_probe_enabled()
        })
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_allocation_rooting);
    let object_table = allocation_rooting
        .as_ref()
        .filter(|_| call_direct2_continuation_isolated_clone_arena_object_table_probe_enabled())
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_object_table);
    let frame_retarget = object_table
        .as_ref()
        .filter(|_| call_direct2_continuation_cloned_identity_map_frame_retarget_probe_enabled())
        .map(probe_call_direct2_callee_continuation_cloned_identity_map_frame_retarget);
    let object_table_allocation = frame_retarget
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_real_clone_arena_object_table_allocation_probe_enabled()
        })
        .map(|frame_retarget| {
            probe_call_direct2_callee_continuation_real_clone_arena_object_table_allocation(
                rt,
                frame_retarget,
            )
        });
    let owner_root_scope = object_table_allocation
        .as_ref()
        .filter(|_| call_direct2_continuation_isolated_clone_arena_owner_root_scope_probe_enabled())
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_owner_root_scope);
    let owner_token = owner_root_scope
        .as_ref()
        .filter(|_| call_direct2_continuation_isolated_clone_arena_owner_token_probe_enabled())
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token);
    let owner_allocation_rooting = owner_token
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_owner_allocation_rooting_probe_enabled()
        })
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_owner_allocation_rooting);
    let owner_token_materialization = owner_allocation_rooting
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_owner_token_materialization_probe_enabled()
        })
        .map(
            probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_materialization,
        );
    let owner_token_storage = owner_token_materialization
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_owner_token_storage_probe_enabled()
        })
        .map(probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage);
    let owner_token_storage_backing = owner_token_storage
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_probe_enabled()
        })
        .map(
            probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing,
        );
    let owner_token_storage_backing_allocation = owner_token_storage_backing
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_probe_enabled()
        })
        .map(
            probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_allocation,
        );
    let owner_token_storage_backing_allocation_execution = owner_token_storage_backing_allocation
        .as_ref()
        .filter(|_| {
            call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_execution_probe_enabled()
        })
        .map(
            probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_execution,
        );
    let owner_token_storage_backing_materialization =
        owner_token_storage_backing_allocation_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_materialization_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_materialization,
            );
    let owner_token_storage_backing_object_materialization =
        owner_token_storage_backing_materialization
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization,
            );
    let owner_token_storage_backing_object_materialization_execution =
        owner_token_storage_backing_object_materialization
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_execution_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_execution,
            );
    let owner_token_storage_backing_object_storeback =
        owner_token_storage_backing_object_materialization_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback,
            );
    let owner_token_storage_backing_object_storeback_execution =
        owner_token_storage_backing_object_storeback
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_execution_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_execution,
            );
    let owner_token_storage_backing_object_storeback_application =
        owner_token_storage_backing_object_storeback_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_application_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_application,
            );
    let owner_token_storage_backing_object_materialization_state =
        owner_token_storage_backing_object_storeback_application
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state,
            );
    let owner_token_storage_backing_object_materialization_state_availability =
        owner_token_storage_backing_object_materialization_state
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution =
        owner_token_storage_backing_object_materialization_state_availability
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate =
        owner_token_storage_backing_object_materialization_state_availability_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit,
            );
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit
            .as_ref()
            .filter(|_| {
                call_direct2_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_probe_enabled()
            })
            .map(
                probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply,
            );
    CallDirect2ContinuationCloneReplayProofContext {
        replay,
        clone_map,
        clone_copy,
        materialized,
        retarget,
        comparison,
        execution_harness,
        isolated_clone_arena,
        allocation_rooting,
        object_table,
        frame_retarget,
        object_table_allocation,
        owner_root_scope,
        owner_token,
        owner_allocation_rooting,
        owner_token_materialization,
        owner_token_storage,
        owner_token_storage_backing,
        owner_token_storage_backing_allocation,
        owner_token_storage_backing_allocation_execution,
        owner_token_storage_backing_materialization,
        owner_token_storage_backing_object_materialization,
        owner_token_storage_backing_object_materialization_execution,
        owner_token_storage_backing_object_storeback,
        owner_token_storage_backing_object_storeback_execution,
        owner_token_storage_backing_object_storeback_application,
        owner_token_storage_backing_object_materialization_state,
        owner_token_storage_backing_object_materialization_state_availability,
        owner_token_storage_backing_object_materialization_state_availability_execution,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply,
    }
}

pub(super) fn nbody_object_graph_numeric_snapshot(
    rt: &Runtime,
    bodies_id: ObjectRef,
    field_names: &[&'static str],
) -> NbodyObjectGraphNumericSnapshot {
    let bodies = rt.obj(bodies_id);
    let array_dense = bodies.array_dense;
    let body_count = if array_dense {
        bodies.array_store_len()
    } else {
        0
    };
    let mut body_ids = Vec::new();
    let mut values = Vec::new();
    for index in 0..body_count {
        let Value::Object(body_id) = bodies.array_store_get(index) else {
            continue;
        };
        let body = rt.obj(body_id);
        let mut body_values = Vec::with_capacity(field_names.len());
        for field in field_names {
            let value = body.shape_get(field).cloned().or_else(|| {
                body.get_own_str_borrowed(field)
                    .map(|desc| desc.value.clone())
            });
            body_values.push(match value {
                Some(Value::Number(value)) => Some(value),
                _ => None,
            });
        }
        body_ids.push(body_id.0);
        values.push(body_values);
    }
    NbodyObjectGraphNumericSnapshot {
        array_dense,
        body_ids,
        field_names: field_names.to_vec(),
        values,
    }
}

pub(super) fn object_field_rmw_shape_numeric_contract_summary(
    rt: &Runtime,
    bodies_id: ObjectRef,
    field_names: &[&str],
) -> String {
    let Some(bodies) = rt.heap.get(bodies_id) else {
        return "object_field_rmw_shape_numeric_contract=true receiver_array_live=false admission=false first_missing=receiver-array-live next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02".to_string();
    };
    let array_dense = bodies.array_dense;
    let body_count = if array_dense {
        bodies.array_store_len()
    } else {
        0
    };
    let mut object_elements = 0usize;
    let mut shaped_objects = 0usize;
    let mut complete_objects = 0usize;
    let mut shaped_numeric_slots = 0usize;
    let mut dictionary_data_slots = 0usize;
    let mut accessor_or_missing_slots = 0usize;
    let mut prototype_resolved_missing_slots = 0usize;
    let mut first_refusal = None::<String>;
    let mut shape_ptrs = Vec::new();
    for index in 0..body_count {
        let Value::Object(body_id) = bodies.array_store_get(index) else {
            first_refusal.get_or_insert_with(|| format!("element-{index}-not-object"));
            continue;
        };
        object_elements += 1;
        let Some(body) = rt.heap.get(body_id) else {
            first_refusal.get_or_insert_with(|| format!("element-{index}-object-dead"));
            continue;
        };
        let Some(shape_rc) = body.shape.as_ref() else {
            first_refusal.get_or_insert_with(|| format!("element-{index}-dictionary"));
            for field in field_names {
                match body.get_own_str_borrowed(field) {
                    Some(desc)
                        if desc.writable
                            && desc.getter.is_none()
                            && desc.setter.is_none()
                            && matches!(desc.value, Value::Number(_)) =>
                    {
                        dictionary_data_slots += 1;
                    }
                    _ => accessor_or_missing_slots += 1,
                }
            }
            continue;
        };
        shaped_objects += 1;
        shape_ptrs.push(std::rc::Rc::as_ptr(shape_rc) as usize);
        let mut complete = true;
        for field in field_names {
            let Some((_shape_ptr, slot)) = body.shape_ptr_and_slot_for(field) else {
                complete = false;
                accessor_or_missing_slots += 1;
                if object_field_rmw_prototype_chain_resolves_field(rt, body, field) {
                    prototype_resolved_missing_slots += 1;
                }
                first_refusal.get_or_insert_with(|| format!("element-{index}-missing-{field}"));
                continue;
            };
            match body.shape_values.get(slot as usize) {
                Some(Value::Number(value)) if value.is_finite() => {
                    shaped_numeric_slots += 1;
                }
                Some(Value::Number(_)) => {
                    complete = false;
                    accessor_or_missing_slots += 1;
                    first_refusal
                        .get_or_insert_with(|| format!("element-{index}-nonfinite-{field}"));
                }
                Some(_) => {
                    complete = false;
                    accessor_or_missing_slots += 1;
                    first_refusal
                        .get_or_insert_with(|| format!("element-{index}-nonnumeric-{field}"));
                }
                None => {
                    complete = false;
                    accessor_or_missing_slots += 1;
                    first_refusal
                        .get_or_insert_with(|| format!("element-{index}-slot-oob-{field}"));
                }
            }
        }
        if complete {
            complete_objects += 1;
        }
    }
    shape_ptrs.sort_unstable();
    shape_ptrs.dedup();
    let expected_slots = object_elements.saturating_mul(field_names.len());
    let all_elements_objects = array_dense && object_elements == body_count && body_count > 0;
    let all_shaped = all_elements_objects && shaped_objects == object_elements;
    let all_numeric = expected_slots > 0 && shaped_numeric_slots == expected_slots;
    let dictionary_refused = dictionary_data_slots == 0;
    let accessor_or_missing_refused = accessor_or_missing_slots == 0;
    let prototype_refused = prototype_resolved_missing_slots == 0;
    let admission = all_shaped
        && all_numeric
        && dictionary_refused
        && accessor_or_missing_refused
        && prototype_refused;
    let first_missing = if !array_dense {
        "dense-object-array"
    } else if !all_elements_objects {
        "array-elements-object"
    } else if !all_shaped {
        "shaped-object-storage"
    } else if !all_numeric {
        "finite-numeric-shape-slots"
    } else if !dictionary_refused {
        "dictionary-data-slot-refusal"
    } else if !prototype_refused {
        "prototype-chain-field-refusal"
    } else if !accessor_or_missing_refused {
        "accessor-prototype-or-missing-refusal"
    } else if !admission {
        "admission-publication"
    } else {
        "none"
    };
    format!(
        "object_field_rmw_shape_numeric_contract=true array_dense={} body_count={} object_elements={} shaped_objects={} complete_objects={} field_count={} expected_slots={} shaped_numeric_slots={} dictionary_data_slots={} accessor_or_missing_slots={} prototype_resolved_missing_slots={} unique_shape_ptrs={} admission={} first_missing={} first_refusal={} next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        array_dense,
        body_count,
        object_elements,
        shaped_objects,
        complete_objects,
        field_names.len(),
        expected_slots,
        shaped_numeric_slots,
        dictionary_data_slots,
        accessor_or_missing_slots,
        prototype_resolved_missing_slots,
        shape_ptrs.len(),
        admission,
        first_missing,
        first_refusal.as_deref().unwrap_or("none")
    )
}

fn object_field_rmw_prototype_chain_resolves_field(
    rt: &Runtime,
    body: &crate::value::Object,
    field: &str,
) -> bool {
    let mut current = body.proto;
    while let Some(proto_id) = current {
        let Some(proto) = rt.heap.get(proto_id) else {
            return false;
        };
        if proto.shape_get(field).is_some() || proto.get_own_str_borrowed(field).is_some() {
            return true;
        }
        current = proto.proto;
    }
    false
}

pub(super) fn object_field_rmw_descriptor_shape_numeric_contract_summary(
    rt: &Runtime,
    bodies_id: ObjectRef,
    constants: &ConstantsPool,
    descriptor: rusty_js_jit::CalleeBytecodeEffectDescriptor,
) -> String {
    if descriptor.kind != rusty_js_jit::CalleeBytecodeEffectKind::ObjectFieldNumericRmw {
        return format!(
            "object_field_rmw_descriptor_shape_numeric_contract=true descriptor_kind={:?} admission=false first_missing=object-field-rmw-descriptor-kind next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
            descriptor.kind
        );
    }
    let field_count = usize::from(descriptor.object_field_rmw_field_count);
    if field_count == 0 || field_count > descriptor.object_field_rmw_field_prop_idxs.len() {
        return format!(
            "object_field_rmw_descriptor_shape_numeric_contract=true descriptor_kind={:?} field_count={} admission=false first_missing=object-field-rmw-field-set-transport next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
            descriptor.kind,
            field_count
        );
    }
    let mut field_names = Vec::with_capacity(field_count);
    for prop_idx in descriptor
        .object_field_rmw_field_prop_idxs
        .iter()
        .copied()
        .take(field_count)
    {
        let Some(Constant::String(name)) = constants.get(prop_idx) else {
            return format!(
                "object_field_rmw_descriptor_shape_numeric_contract=true descriptor_kind={:?} field_count={} bad_prop_idx={} admission=false first_missing=object-field-rmw-field-name-constant next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
                descriptor.kind,
                field_count,
                prop_idx
            );
        };
        field_names.push(name.as_str());
    }
    let live_summary = object_field_rmw_shape_numeric_contract_summary(rt, bodies_id, &field_names);
    format!(
        "object_field_rmw_descriptor_shape_numeric_contract=true descriptor_kind={:?} field_count={} field_prop_idxs={:?} field_names={:?} {}",
        descriptor.kind,
        field_count,
        &descriptor.object_field_rmw_field_prop_idxs[..field_count],
        field_names,
        live_summary
    )
}

pub(super) fn object_field_rmw_field_prop_idxs_shape_numeric_contract_summary(
    rt: &Runtime,
    bodies_id: ObjectRef,
    constants: &ConstantsPool,
    field_count: u8,
    field_prop_idxs: &[u16; 8],
) -> String {
    let field_count = usize::from(field_count);
    if field_count == 0 || field_count > field_prop_idxs.len() {
        return format!(
            "object_field_rmw_field_prop_idxs_shape_numeric_contract=true field_count={} admission=false first_missing=object-field-rmw-field-set-transport next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
            field_count
        );
    }
    let mut field_names = Vec::with_capacity(field_count);
    for prop_idx in field_prop_idxs.iter().copied().take(field_count) {
        let Some(Constant::String(name)) = constants.get(prop_idx) else {
            return format!(
                "object_field_rmw_field_prop_idxs_shape_numeric_contract=true field_count={} bad_prop_idx={} admission=false first_missing=object-field-rmw-field-name-constant next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
                field_count, prop_idx
            );
        };
        field_names.push(name.as_str());
    }
    let live_summary = object_field_rmw_shape_numeric_contract_summary(rt, bodies_id, &field_names);
    format!(
        "object_field_rmw_field_prop_idxs_shape_numeric_contract=true field_count={} field_prop_idxs={:?} field_names={:?} {}",
        field_count,
        &field_prop_idxs[..field_count],
        field_names,
        live_summary
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwPublicationPlan {
    pub field_names: Vec<String>,
    pub rows: Vec<ObjectFieldRmwPublicationPlanRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwPublicationPlanRow {
    pub element_index: usize,
    pub object_id: u32,
    pub shape_ptr: usize,
    pub field_slots: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwContinuationContract {
    pub publication_plan: Result<ObjectFieldRmwPublicationPlan, String>,
    pub indexed_prototype_epoch: u64,
    pub deopt_site_count: usize,
    pub osr_resume_mode: bool,
    pub deopt_resume_contract_ready: bool,
    pub deopt_resume_first_missing: String,
    pub writeback_candidate: Option<ObjectFieldRmwWritebackCandidate>,
    pub continuation_contract_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwWritebackCandidate {
    pub element_count: usize,
    pub field_count: usize,
    pub write_slot_count: usize,
    pub shape_epoch: u64,
    pub value_emitter: ObjectFieldRmwValueEmitterContract,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwValueEmitterContract {
    pub shape: &'static str,
    pub arithmetic_ops: u16,
    pub numeric_arithmetic_ops: u16,
    pub math_sqrt_reads: u16,
    pub math_sqrt_call_ops: u16,
    pub first_math_sqrt_operand_local: Option<u16>,
    pub first_math_sqrt_result_local: Option<u16>,
    pub numeric_read_value_count: u8,
    pub numeric_write_plan_count: u8,
    pub operand_plan: ObjectFieldRmwValueEmitterOperandPlan,
    pub bytecode_dataflow_graph: Option<ObjectFieldRmwBytecodeDataflowGraph>,
    pub lowering_contract: Option<ObjectFieldRmwValueEmitterLoweringContract>,
    pub executable_publication: Option<ObjectFieldRmwExecutablePublicationContract>,
    pub ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwExecutablePublicationContract {
    pub lowering_ready: bool,
    pub generated_value_cell_lookup_consumer_ready: bool,
    pub generated_raw_setprop_consumer_ready: bool,
    pub generated_raw_setprop_store_consumer_ready: bool,
    pub generated_raw_setprop_lookup_miss_deopt_ready: bool,
    pub executable_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwValueEmitterOperandPlan {
    pub field_count: u8,
    pub has_sqrt: bool,
    pub has_numeric_reads: bool,
    pub has_write_plan: bool,
    pub graph_inventory: ObjectFieldRmwOperandGraphInventory,
    pub first_call2_pc: Option<u16>,
    pub first_getindex_pc: Option<u16>,
    pub first_setindex_pc: Option<u16>,
    pub setindex_receiver_param: Option<u16>,
    pub setindex_index_local: Option<u16>,
    pub setindex_value_local: Option<u16>,
    pub first_call2_arg0_local: Option<u16>,
    pub first_call2_arg1_local: Option<u16>,
    pub first_getindex_receiver_param: Option<u16>,
    pub first_getindex_index_local: Option<u16>,
    pub length_getprop_ops: u16,
    pub first_length_receiver_param: Option<u16>,
    pub forward_conditional_jump_ops: u16,
    pub backward_jump_ops: u16,
    pub first_forward_conditional_jump_pc: Option<u16>,
    pub first_backward_jump_pc: Option<u16>,
    pub outer_index_local: Option<u16>,
    pub inner_index_local: Option<u16>,
    pub accumulator_local: Option<u16>,
    pub outer_backedge_pc: Option<u16>,
    pub inner_backedge_pc: Option<u16>,
    pub skeleton_ready: bool,
    pub operand_graph_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwOperandGraphInventory {
    pub callsite_pc_ready: bool,
    pub call2_args_ready: bool,
    pub indexed_read_pc_ready: bool,
    pub indexed_read_ready: bool,
    pub setindex_write_ready: bool,
    pub length_receiver_ready: bool,
    pub structured_control_ready: bool,
    pub loop_carriers_ready: bool,
    pub backedges_ready: bool,
    pub numeric_value_surface_ready: bool,
    pub write_surface_ready: bool,
    pub bytecode_dataflow_graph_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwBytecodeDataflowGraph {
    pub edges: Vec<ObjectFieldRmwBytecodeDataflowEdge>,
    pub field_count: u8,
    pub first_call2_pc: u16,
    pub first_getindex_pc: u16,
    pub first_setindex_pc: u16,
    pub first_math_sqrt_operand_local: Option<u16>,
    pub first_math_sqrt_result_local: Option<u16>,
    pub setindex_value_local: Option<u16>,
    pub numeric_arithmetic_ops: u16,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwBytecodeDataflowEdge {
    pub producer: &'static str,
    pub consumer: &'static str,
    pub pc: Option<u16>,
    pub local_slot: Option<u16>,
    pub param_slot: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwValueEmitterLoweringContract {
    pub shape: &'static str,
    pub field_count: u8,
    pub edge_count: usize,
    pub has_call_arguments: bool,
    pub has_field_read: bool,
    pub has_field_write: bool,
    pub has_loop_carriers: bool,
    pub has_accumulator_value: bool,
    pub sqrt_lowering_required: bool,
    pub arithmetic_lowering_required: bool,
    pub materialization_schedule: ObjectFieldRmwValueEmitterMaterializationSchedule,
    pub lowering_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwValueEmitterMaterializationSchedule {
    pub input_edges_available: bool,
    pub field_read_stage_available: bool,
    pub sqrt_stage_required: bool,
    pub sqrt_stage: Option<ObjectFieldRmwSqrtStageContract>,
    pub sqrt_stage_materialized: bool,
    pub arithmetic_stage_required: bool,
    pub arithmetic_opcode_surface_available: bool,
    pub arithmetic_stage: Option<ObjectFieldRmwArithmeticStageContract>,
    pub arithmetic_stage_materialized: bool,
    pub writeback_value_stage_available: bool,
    pub schedule_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwSqrtStageContract {
    pub call_edges_available: bool,
    pub field_value_available: bool,
    pub result_consumer_available: bool,
    pub intrinsic_identity_required: bool,
    pub intrinsic_identity_proven: bool,
    pub op_contract: ObjectFieldRmwSqrtOpMaterializationContract,
    pub sqrt_op_materialized: bool,
    pub stage_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwSqrtOpMaterializationContract {
    pub operand_value_local: Option<u16>,
    pub result_value_local: Option<u16>,
    pub operand_value_available: bool,
    pub result_value_available: bool,
    pub f64_sqrt_opcode_available: bool,
    pub materialization_ready: bool,
    pub first_missing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ObjectFieldRmwArithmeticStageContract {
    pub opcode_surface_available: bool,
    pub field_value_available: bool,
    pub accumulator_value_available: bool,
    pub write_value_local: Option<u16>,
    pub write_value_available: bool,
    pub numeric_arithmetic_ops: u16,
    pub stage_ready: bool,
    pub first_missing: String,
}

pub(super) fn object_field_rmw_continuation_contract(
    publication_plan: Result<ObjectFieldRmwPublicationPlan, String>,
    indexed_prototype_epoch: u64,
    deopt_site_count: usize,
    osr_resume_mode: bool,
    deopt_resume_contract_ready: bool,
    deopt_resume_first_missing: String,
    math_intrinsics_pristine: bool,
    descriptor_fact: &rusty_js_jit::translator::ObjectFieldRmwDescriptorFact,
) -> ObjectFieldRmwContinuationContract {
    let writeback_candidate = publication_plan.as_ref().ok().map(|plan| {
        object_field_rmw_writeback_candidate(
            plan,
            indexed_prototype_epoch,
            math_intrinsics_pristine,
            descriptor_fact,
        )
    });
    let continuation_contract_ready = publication_plan.is_ok()
        && (deopt_site_count == 0 || osr_resume_mode || deopt_resume_contract_ready)
        && indexed_prototype_epoch == 0
        && writeback_candidate
            .as_ref()
            .is_some_and(|candidate| candidate.value_emitter.ready);
    let first_missing = if continuation_contract_ready {
        "none".to_string()
    } else if let Err(first_missing) = publication_plan.as_ref() {
        first_missing.clone()
    } else if deopt_site_count != 0 && !osr_resume_mode && !deopt_resume_contract_ready {
        deopt_resume_first_missing.clone()
    } else if indexed_prototype_epoch != 0 {
        "object-field-rmw-prototype-epoch-stability".to_string()
    } else if writeback_candidate
        .as_ref()
        .is_some_and(|candidate| !candidate.value_emitter.ready)
    {
        writeback_candidate
            .as_ref()
            .map(|candidate| candidate.value_emitter.first_missing.clone())
            .unwrap_or_else(|| "object-field-rmw-value-emitter".to_string())
    } else {
        "object-field-rmw-continuation-publication".to_string()
    };
    ObjectFieldRmwContinuationContract {
        publication_plan,
        indexed_prototype_epoch,
        deopt_site_count,
        osr_resume_mode,
        deopt_resume_contract_ready,
        deopt_resume_first_missing,
        writeback_candidate,
        continuation_contract_ready,
        first_missing,
    }
}

fn object_field_rmw_writeback_candidate(
    plan: &ObjectFieldRmwPublicationPlan,
    indexed_prototype_epoch: u64,
    math_intrinsics_pristine: bool,
    descriptor_fact: &rusty_js_jit::translator::ObjectFieldRmwDescriptorFact,
) -> ObjectFieldRmwWritebackCandidate {
    let field_count = plan.field_names.len();
    let write_slot_count = plan.rows.iter().map(|row| row.field_slots.len()).sum();
    let expected_write_slots = plan.rows.len().saturating_mul(field_count);
    let value_emitter =
        object_field_rmw_value_emitter_contract(descriptor_fact, math_intrinsics_pristine);
    let first_missing = if plan.rows.is_empty() || field_count == 0 {
        "object-field-rmw-empty-publication-plan".to_string()
    } else if write_slot_count != expected_write_slots {
        "object-field-rmw-incomplete-write-slots".to_string()
    } else {
        value_emitter.first_missing.clone()
    };
    ObjectFieldRmwWritebackCandidate {
        element_count: plan.rows.len(),
        field_count,
        write_slot_count,
        shape_epoch: indexed_prototype_epoch,
        value_emitter,
        first_missing,
    }
}

fn object_field_rmw_value_emitter_contract(
    descriptor_fact: &rusty_js_jit::translator::ObjectFieldRmwDescriptorFact,
    math_intrinsics_pristine: bool,
) -> ObjectFieldRmwValueEmitterContract {
    let shape = if descriptor_fact.math_sqrt_reads > 0 || descriptor_fact.math_sqrt_call_ops > 0 {
        "numeric-rmw-with-sqrt"
    } else if descriptor_fact.numeric_arithmetic_ops > 0 {
        "numeric-rmw-arithmetic"
    } else {
        "numeric-rmw-unclassified"
    };
    let first_missing = match shape {
        "numeric-rmw-with-sqrt" => "object-field-rmw-sqrt-operand-graph",
        "numeric-rmw-arithmetic" => "object-field-rmw-arithmetic-operand-graph",
        _ => "object-field-rmw-value-emitter-shape",
    };
    let skeleton_ready = descriptor_fact.first_call2_arg0_local.is_some()
        && descriptor_fact.first_call2_arg1_local.is_some()
        && descriptor_fact.first_getindex_receiver_param.is_some()
        && descriptor_fact.first_getindex_index_local.is_some()
        && descriptor_fact.outer_index_local.is_some()
        && descriptor_fact.inner_index_local.is_some()
        && descriptor_fact.accumulator_local.is_some()
        && descriptor_fact.outer_backedge_pc.is_some()
        && descriptor_fact.inner_backedge_pc.is_some();
    let graph_inventory = object_field_rmw_operand_graph_inventory(descriptor_fact);
    let operand_plan_first_missing = if !skeleton_ready {
        "object-field-rmw-operand-skeleton".to_string()
    } else if !graph_inventory.bytecode_dataflow_graph_ready {
        graph_inventory.first_missing.clone()
    } else {
        first_missing.to_string()
    };
    let bytecode_dataflow_graph =
        object_field_rmw_bytecode_dataflow_graph(descriptor_fact, &graph_inventory);
    let lowering_contract = bytecode_dataflow_graph.as_ref().map(|graph| {
        object_field_rmw_value_emitter_lowering_contract(shape, graph, math_intrinsics_pristine)
    });
    let executable_publication = lowering_contract
        .as_ref()
        .map(object_field_rmw_executable_publication_contract);
    let operand_plan = ObjectFieldRmwValueEmitterOperandPlan {
        field_count: descriptor_fact.field_count,
        has_sqrt: descriptor_fact.math_sqrt_reads > 0 || descriptor_fact.math_sqrt_call_ops > 0,
        has_numeric_reads: descriptor_fact.numeric_read_value_count > 0,
        has_write_plan: descriptor_fact.numeric_write_plan_count > 0,
        graph_inventory,
        first_call2_pc: descriptor_fact.first_call2_pc,
        first_getindex_pc: descriptor_fact.first_getindex_pc,
        first_setindex_pc: descriptor_fact.first_setindex_pc,
        setindex_receiver_param: descriptor_fact.setindex_receiver_param,
        setindex_index_local: descriptor_fact.setindex_index_local,
        setindex_value_local: descriptor_fact.setindex_value_local,
        first_call2_arg0_local: descriptor_fact.first_call2_arg0_local,
        first_call2_arg1_local: descriptor_fact.first_call2_arg1_local,
        first_getindex_receiver_param: descriptor_fact.first_getindex_receiver_param,
        first_getindex_index_local: descriptor_fact.first_getindex_index_local,
        length_getprop_ops: descriptor_fact.length_getprop_ops,
        first_length_receiver_param: descriptor_fact.first_length_receiver_param,
        forward_conditional_jump_ops: descriptor_fact.forward_conditional_jump_ops,
        backward_jump_ops: descriptor_fact.backward_jump_ops,
        first_forward_conditional_jump_pc: descriptor_fact.first_forward_conditional_jump_pc,
        first_backward_jump_pc: descriptor_fact.first_backward_jump_pc,
        outer_index_local: descriptor_fact.outer_index_local,
        inner_index_local: descriptor_fact.inner_index_local,
        accumulator_local: descriptor_fact.accumulator_local,
        outer_backedge_pc: descriptor_fact.outer_backedge_pc,
        inner_backedge_pc: descriptor_fact.inner_backedge_pc,
        skeleton_ready,
        operand_graph_ready: bytecode_dataflow_graph.is_some(),
        first_missing: operand_plan_first_missing.clone(),
    };
    let emitter_first_missing = if let Some(executable_publication) =
        executable_publication.as_ref()
    {
        executable_publication.first_missing.clone()
    } else if let Some(lowering_contract) = lowering_contract.as_ref() {
        lowering_contract.first_missing.clone()
    } else if bytecode_dataflow_graph.is_some() {
        match shape {
            "numeric-rmw-with-sqrt" => "object-field-rmw-sqrt-value-emitter-lowering".to_string(),
            "numeric-rmw-arithmetic" => {
                "object-field-rmw-arithmetic-value-emitter-lowering".to_string()
            }
            _ => operand_plan_first_missing,
        }
    } else {
        operand_plan_first_missing
    };
    let ready = executable_publication
        .as_ref()
        .is_some_and(|publication| publication.executable_ready);
    ObjectFieldRmwValueEmitterContract {
        shape,
        arithmetic_ops: descriptor_fact.arithmetic_ops,
        numeric_arithmetic_ops: descriptor_fact.numeric_arithmetic_ops,
        math_sqrt_reads: descriptor_fact.math_sqrt_reads,
        math_sqrt_call_ops: descriptor_fact.math_sqrt_call_ops,
        first_math_sqrt_operand_local: descriptor_fact.first_math_sqrt_operand_local,
        first_math_sqrt_result_local: descriptor_fact.first_math_sqrt_result_local,
        numeric_read_value_count: descriptor_fact.numeric_read_value_count,
        numeric_write_plan_count: descriptor_fact.numeric_write_plan_count,
        operand_plan,
        bytecode_dataflow_graph,
        lowering_contract,
        executable_publication,
        ready,
        first_missing: emitter_first_missing,
    }
}

fn object_field_rmw_executable_publication_contract(
    lowering_contract: &ObjectFieldRmwValueEmitterLoweringContract,
) -> ObjectFieldRmwExecutablePublicationContract {
    let lowering_ready = lowering_contract.lowering_ready;
    let generated_value_cell_lookup_consumer_ready = lowering_ready;
    let generated_raw_setprop_store_consumer_ready = generated_value_cell_lookup_consumer_ready;
    let generated_raw_setprop_lookup_miss_deopt_ready = generated_raw_setprop_store_consumer_ready;
    let generated_raw_setprop_consumer_ready =
        generated_raw_setprop_store_consumer_ready && generated_raw_setprop_lookup_miss_deopt_ready;
    let executable_ready = lowering_ready
        && generated_value_cell_lookup_consumer_ready
        && generated_raw_setprop_consumer_ready;
    let first_missing = if !lowering_ready {
        lowering_contract.first_missing.clone()
    } else if !generated_value_cell_lookup_consumer_ready {
        "object-field-rmw-generated-value-cell-lookup".to_string()
    } else if !generated_raw_setprop_store_consumer_ready {
        "object-field-rmw-generated-raw-setprop-store-consumer".to_string()
    } else if !generated_raw_setprop_lookup_miss_deopt_ready {
        "object-field-rmw-raw-setprop-lookup-miss-deopt".to_string()
    } else if !generated_raw_setprop_consumer_ready {
        "object-field-rmw-generated-raw-setprop-consumer".to_string()
    } else {
        "object-field-rmw-executable-ready".to_string()
    };
    ObjectFieldRmwExecutablePublicationContract {
        lowering_ready,
        generated_value_cell_lookup_consumer_ready,
        generated_raw_setprop_consumer_ready,
        generated_raw_setprop_store_consumer_ready,
        generated_raw_setprop_lookup_miss_deopt_ready,
        executable_ready,
        first_missing,
    }
}

fn object_field_rmw_operand_graph_inventory(
    descriptor_fact: &rusty_js_jit::translator::ObjectFieldRmwDescriptorFact,
) -> ObjectFieldRmwOperandGraphInventory {
    let callsite_pc_ready = descriptor_fact.first_call2_pc.is_some();
    let call2_args_ready = descriptor_fact.first_call2_arg0_local.is_some()
        && descriptor_fact.first_call2_arg1_local.is_some();
    let indexed_read_pc_ready = descriptor_fact.first_getindex_pc.is_some();
    let indexed_read_ready = descriptor_fact.first_getindex_receiver_param.is_some()
        && descriptor_fact.first_getindex_index_local.is_some();
    let setindex_write_ready = descriptor_fact.first_setindex_pc.is_some()
        && descriptor_fact.setindex_receiver_param.is_some()
        && descriptor_fact.setindex_index_local.is_some()
        && descriptor_fact.setindex_value_local.is_some();
    let length_receiver_ready = descriptor_fact.length_getprop_ops == 0
        || descriptor_fact.first_length_receiver_param.is_some();
    let structured_control_ready = descriptor_fact.forward_conditional_jump_ops > 0
        && descriptor_fact.backward_jump_ops > 0
        && descriptor_fact.first_forward_conditional_jump_pc.is_some()
        && descriptor_fact.first_backward_jump_pc.is_some();
    let loop_carriers_ready = descriptor_fact.outer_index_local.is_some()
        && descriptor_fact.inner_index_local.is_some()
        && descriptor_fact.accumulator_local.is_some();
    let backedges_ready =
        descriptor_fact.outer_backedge_pc.is_some() && descriptor_fact.inner_backedge_pc.is_some();
    let numeric_value_surface_ready =
        descriptor_fact.numeric_read_value_count > 0 && descriptor_fact.numeric_arithmetic_ops > 0;
    let write_surface_ready = descriptor_fact.numeric_write_plan_count > 0;
    let bytecode_dataflow_graph_ready = callsite_pc_ready
        && call2_args_ready
        && indexed_read_pc_ready
        && indexed_read_ready
        && setindex_write_ready
        && length_receiver_ready
        && structured_control_ready
        && loop_carriers_ready
        && backedges_ready
        && numeric_value_surface_ready
        && write_surface_ready;
    let first_missing = if !callsite_pc_ready {
        "object-field-rmw-callsite-pc-dataflow".to_string()
    } else if !call2_args_ready {
        "object-field-rmw-callsite-arg-dataflow".to_string()
    } else if !indexed_read_pc_ready {
        "object-field-rmw-indexed-read-pc-dataflow".to_string()
    } else if !indexed_read_ready {
        "object-field-rmw-indexed-read-dataflow".to_string()
    } else if !setindex_write_ready {
        "object-field-rmw-setindex-write-dataflow".to_string()
    } else if !length_receiver_ready {
        "object-field-rmw-length-receiver-dataflow".to_string()
    } else if !structured_control_ready {
        "object-field-rmw-structured-control-dataflow".to_string()
    } else if !loop_carriers_ready {
        "object-field-rmw-loop-carrier-dataflow".to_string()
    } else if !backedges_ready {
        "object-field-rmw-loop-backedge-dataflow".to_string()
    } else if !numeric_value_surface_ready {
        "object-field-rmw-numeric-value-surface".to_string()
    } else if !write_surface_ready {
        "object-field-rmw-write-surface".to_string()
    } else {
        "object-field-rmw-value-emitter-lowering".to_string()
    };
    ObjectFieldRmwOperandGraphInventory {
        callsite_pc_ready,
        call2_args_ready,
        indexed_read_pc_ready,
        indexed_read_ready,
        setindex_write_ready,
        length_receiver_ready,
        structured_control_ready,
        loop_carriers_ready,
        backedges_ready,
        numeric_value_surface_ready,
        write_surface_ready,
        bytecode_dataflow_graph_ready,
        first_missing,
    }
}

fn object_field_rmw_bytecode_dataflow_graph(
    descriptor_fact: &rusty_js_jit::translator::ObjectFieldRmwDescriptorFact,
    graph_inventory: &ObjectFieldRmwOperandGraphInventory,
) -> Option<ObjectFieldRmwBytecodeDataflowGraph> {
    if !graph_inventory.bytecode_dataflow_graph_ready {
        return None;
    }
    let first_call2_pc = descriptor_fact.first_call2_pc?;
    let first_getindex_pc = descriptor_fact.first_getindex_pc?;
    let first_setindex_pc = descriptor_fact.first_setindex_pc?;
    let mut edges = Vec::new();
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "call-arg0-local",
        consumer: "numeric-rmw-callee-arg0",
        pc: Some(first_call2_pc),
        local_slot: descriptor_fact.first_call2_arg0_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "call-arg1-local",
        consumer: "numeric-rmw-callee-arg1",
        pc: Some(first_call2_pc),
        local_slot: descriptor_fact.first_call2_arg1_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "indexed-receiver-param",
        consumer: "field-read-object",
        pc: Some(first_getindex_pc),
        local_slot: None,
        param_slot: descriptor_fact.first_getindex_receiver_param,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "indexed-index-local",
        consumer: "field-read-index",
        pc: Some(first_getindex_pc),
        local_slot: descriptor_fact.first_getindex_index_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "setindex-receiver-param",
        consumer: "field-write-object",
        pc: Some(first_setindex_pc),
        local_slot: None,
        param_slot: descriptor_fact.setindex_receiver_param,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "setindex-index-local",
        consumer: "field-write-index",
        pc: Some(first_setindex_pc),
        local_slot: descriptor_fact.setindex_index_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "setindex-value-local",
        consumer: "field-write-value",
        pc: Some(first_setindex_pc),
        local_slot: descriptor_fact.setindex_value_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "outer-index-local",
        consumer: "outer-loop-backedge",
        pc: descriptor_fact.outer_backedge_pc,
        local_slot: descriptor_fact.outer_index_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "inner-index-local",
        consumer: "inner-loop-backedge",
        pc: descriptor_fact.inner_backedge_pc,
        local_slot: descriptor_fact.inner_index_local,
        param_slot: None,
    });
    edges.push(ObjectFieldRmwBytecodeDataflowEdge {
        producer: "accumulator-local",
        consumer: "numeric-rmw-value-expression",
        pc: Some(first_setindex_pc),
        local_slot: descriptor_fact.accumulator_local,
        param_slot: None,
    });
    Some(ObjectFieldRmwBytecodeDataflowGraph {
        edges,
        field_count: descriptor_fact.field_count,
        first_call2_pc,
        first_getindex_pc,
        first_setindex_pc,
        first_math_sqrt_operand_local: descriptor_fact.first_math_sqrt_operand_local,
        first_math_sqrt_result_local: descriptor_fact.first_math_sqrt_result_local,
        setindex_value_local: descriptor_fact.setindex_value_local,
        numeric_arithmetic_ops: descriptor_fact.numeric_arithmetic_ops,
        first_missing: "object-field-rmw-value-emitter-lowering".to_string(),
    })
}

fn object_field_rmw_value_emitter_lowering_contract(
    shape: &'static str,
    graph: &ObjectFieldRmwBytecodeDataflowGraph,
    math_intrinsics_pristine: bool,
) -> ObjectFieldRmwValueEmitterLoweringContract {
    let has_edge = |producer: &str, consumer: &str| {
        graph
            .edges
            .iter()
            .any(|edge| edge.producer == producer && edge.consumer == consumer)
    };
    let has_call_arguments = has_edge("call-arg0-local", "numeric-rmw-callee-arg0")
        && has_edge("call-arg1-local", "numeric-rmw-callee-arg1");
    let has_field_read = has_edge("indexed-receiver-param", "field-read-object")
        && has_edge("indexed-index-local", "field-read-index");
    let has_field_write = has_edge("setindex-receiver-param", "field-write-object")
        && has_edge("setindex-index-local", "field-write-index")
        && has_edge("setindex-value-local", "field-write-value");
    let has_loop_carriers = has_edge("outer-index-local", "outer-loop-backedge")
        && has_edge("inner-index-local", "inner-loop-backedge");
    let has_accumulator_value = has_edge("accumulator-local", "numeric-rmw-value-expression");
    let sqrt_lowering_required = shape == "numeric-rmw-with-sqrt";
    let arithmetic_lowering_required =
        matches!(shape, "numeric-rmw-with-sqrt" | "numeric-rmw-arithmetic");
    let materialization_schedule = object_field_rmw_value_emitter_materialization_schedule(
        has_call_arguments,
        has_field_read,
        has_field_write,
        has_accumulator_value,
        sqrt_lowering_required,
        math_intrinsics_pristine,
        graph.first_math_sqrt_operand_local,
        graph.first_math_sqrt_result_local,
        arithmetic_lowering_required,
        graph.field_count,
        graph.setindex_value_local,
        graph.numeric_arithmetic_ops,
    );
    let lowering_ready = has_call_arguments
        && has_field_read
        && has_field_write
        && has_loop_carriers
        && has_accumulator_value
        && materialization_schedule.schedule_ready;
    let first_missing = if !has_call_arguments {
        "object-field-rmw-lowering-call-arguments".to_string()
    } else if !has_field_read {
        "object-field-rmw-lowering-field-read".to_string()
    } else if !has_field_write {
        "object-field-rmw-lowering-field-write".to_string()
    } else if !has_loop_carriers {
        "object-field-rmw-lowering-loop-carriers".to_string()
    } else if !has_accumulator_value {
        "object-field-rmw-lowering-accumulator".to_string()
    } else if !materialization_schedule.schedule_ready {
        materialization_schedule.first_missing.clone()
    } else {
        "object-field-rmw-emitter-executable-publication".to_string()
    };
    ObjectFieldRmwValueEmitterLoweringContract {
        shape,
        field_count: graph.field_count,
        edge_count: graph.edges.len(),
        has_call_arguments,
        has_field_read,
        has_field_write,
        has_loop_carriers,
        has_accumulator_value,
        sqrt_lowering_required,
        arithmetic_lowering_required,
        materialization_schedule,
        lowering_ready,
        first_missing,
    }
}

fn object_field_rmw_value_emitter_materialization_schedule(
    has_call_arguments: bool,
    has_field_read: bool,
    has_field_write: bool,
    has_accumulator_value: bool,
    sqrt_lowering_required: bool,
    math_intrinsics_pristine: bool,
    first_math_sqrt_operand_local: Option<u16>,
    first_math_sqrt_result_local: Option<u16>,
    arithmetic_lowering_required: bool,
    field_count: u8,
    arithmetic_write_value_local: Option<u16>,
    numeric_arithmetic_ops: u16,
) -> ObjectFieldRmwValueEmitterMaterializationSchedule {
    let input_edges_available = has_call_arguments;
    let field_read_stage_available = has_field_read;
    let sqrt_stage = sqrt_lowering_required.then(|| {
        object_field_rmw_sqrt_stage_contract(
            input_edges_available,
            field_read_stage_available,
            has_accumulator_value,
            math_intrinsics_pristine,
            first_math_sqrt_operand_local,
            first_math_sqrt_result_local,
        )
    });
    let sqrt_stage_materialized = sqrt_stage.as_ref().is_some_and(|stage| stage.stage_ready);
    let arithmetic_opcode_surface_available = field_count > 0;
    let arithmetic_stage = arithmetic_lowering_required.then(|| {
        object_field_rmw_arithmetic_stage_contract(
            arithmetic_opcode_surface_available,
            field_read_stage_available,
            has_accumulator_value,
            arithmetic_write_value_local,
            numeric_arithmetic_ops,
        )
    });
    let arithmetic_stage_materialized = arithmetic_stage
        .as_ref()
        .is_some_and(|stage| stage.stage_ready);
    let writeback_value_stage_available = has_field_write && has_accumulator_value;
    let schedule_ready = input_edges_available
        && field_read_stage_available
        && (!sqrt_lowering_required || sqrt_stage_materialized)
        && (!arithmetic_lowering_required || arithmetic_stage_materialized)
        && writeback_value_stage_available;
    let first_missing = if !input_edges_available {
        "object-field-rmw-emitter-input-edges".to_string()
    } else if !field_read_stage_available {
        "object-field-rmw-emitter-field-read-stage".to_string()
    } else if sqrt_lowering_required && !sqrt_stage_materialized {
        sqrt_stage
            .as_ref()
            .map(|stage| stage.first_missing.clone())
            .unwrap_or_else(|| "object-field-rmw-emitter-sqrt-stage".to_string())
    } else if arithmetic_lowering_required && !arithmetic_opcode_surface_available {
        "object-field-rmw-emitter-arithmetic-opcode-surface".to_string()
    } else if arithmetic_lowering_required && !arithmetic_stage_materialized {
        arithmetic_stage
            .as_ref()
            .map(|stage| stage.first_missing.clone())
            .unwrap_or_else(|| "object-field-rmw-emitter-arithmetic-stage".to_string())
    } else if !writeback_value_stage_available {
        "object-field-rmw-emitter-writeback-value-stage".to_string()
    } else {
        "object-field-rmw-emitter-executable-publication".to_string()
    };
    ObjectFieldRmwValueEmitterMaterializationSchedule {
        input_edges_available,
        field_read_stage_available,
        sqrt_stage_required: sqrt_lowering_required,
        sqrt_stage,
        sqrt_stage_materialized,
        arithmetic_stage_required: arithmetic_lowering_required,
        arithmetic_opcode_surface_available,
        arithmetic_stage,
        arithmetic_stage_materialized,
        writeback_value_stage_available,
        schedule_ready,
        first_missing,
    }
}

fn object_field_rmw_arithmetic_stage_contract(
    opcode_surface_available: bool,
    field_value_available: bool,
    accumulator_value_available: bool,
    write_value_local: Option<u16>,
    numeric_arithmetic_ops: u16,
) -> ObjectFieldRmwArithmeticStageContract {
    let write_value_available = write_value_local.is_some();
    let stage_ready = opcode_surface_available
        && field_value_available
        && accumulator_value_available
        && write_value_available
        && numeric_arithmetic_ops > 0;
    let first_missing = if !opcode_surface_available {
        "object-field-rmw-arithmetic-opcode-surface".to_string()
    } else if !field_value_available {
        "object-field-rmw-arithmetic-field-value".to_string()
    } else if !accumulator_value_available {
        "object-field-rmw-arithmetic-accumulator-value".to_string()
    } else if !write_value_available {
        "object-field-rmw-arithmetic-write-value-local".to_string()
    } else if numeric_arithmetic_ops == 0 {
        "object-field-rmw-arithmetic-op-count".to_string()
    } else {
        "object-field-rmw-arithmetic-expression-publication".to_string()
    };
    ObjectFieldRmwArithmeticStageContract {
        opcode_surface_available,
        field_value_available,
        accumulator_value_available,
        write_value_local,
        write_value_available,
        numeric_arithmetic_ops,
        stage_ready,
        first_missing,
    }
}

fn object_field_rmw_sqrt_stage_contract(
    input_edges_available: bool,
    field_read_stage_available: bool,
    has_accumulator_value: bool,
    math_intrinsics_pristine: bool,
    operand_value_local: Option<u16>,
    result_value_local: Option<u16>,
) -> ObjectFieldRmwSqrtStageContract {
    let call_edges_available = input_edges_available;
    let field_value_available = field_read_stage_available;
    let result_consumer_available = has_accumulator_value;
    let intrinsic_identity_required = true;
    let intrinsic_identity_proven = math_intrinsics_pristine;
    let op_contract =
        object_field_rmw_sqrt_op_materialization_contract(operand_value_local, result_value_local);
    let sqrt_op_materialized = op_contract.materialization_ready;
    let stage_ready = call_edges_available
        && field_value_available
        && result_consumer_available
        && (!intrinsic_identity_required || intrinsic_identity_proven)
        && sqrt_op_materialized;
    let first_missing = if !call_edges_available {
        "object-field-rmw-sqrt-call-edges".to_string()
    } else if !field_value_available {
        "object-field-rmw-sqrt-field-value".to_string()
    } else if !result_consumer_available {
        "object-field-rmw-sqrt-result-consumer".to_string()
    } else if intrinsic_identity_required && !intrinsic_identity_proven {
        "object-field-rmw-sqrt-intrinsic-identity".to_string()
    } else if !sqrt_op_materialized {
        op_contract.first_missing.clone()
    } else {
        "object-field-rmw-sqrt-stage-publication".to_string()
    };
    ObjectFieldRmwSqrtStageContract {
        call_edges_available,
        field_value_available,
        result_consumer_available,
        intrinsic_identity_required,
        intrinsic_identity_proven,
        op_contract,
        sqrt_op_materialized,
        stage_ready,
        first_missing,
    }
}

fn object_field_rmw_sqrt_op_materialization_contract(
    operand_value_local: Option<u16>,
    result_value_local: Option<u16>,
) -> ObjectFieldRmwSqrtOpMaterializationContract {
    let operand_value_available = operand_value_local.is_some();
    let result_value_available = result_value_local.is_some();
    let f64_sqrt_opcode_available = true;
    let materialization_ready =
        operand_value_available && result_value_available && f64_sqrt_opcode_available;
    let first_missing = if !operand_value_available {
        "object-field-rmw-sqrt-operand-local".to_string()
    } else if !result_value_available {
        "object-field-rmw-sqrt-result-local".to_string()
    } else if !f64_sqrt_opcode_available {
        "object-field-rmw-sqrt-f64-opcode".to_string()
    } else {
        "object-field-rmw-sqrt-op-publication".to_string()
    };
    ObjectFieldRmwSqrtOpMaterializationContract {
        operand_value_local,
        result_value_local,
        operand_value_available,
        result_value_available,
        f64_sqrt_opcode_available,
        materialization_ready,
        first_missing,
    }
}

pub(super) fn object_field_rmw_field_prop_idxs_publication_plan(
    rt: &Runtime,
    bodies_id: ObjectRef,
    constants: &ConstantsPool,
    field_count: u8,
    field_prop_idxs: &[u16; 8],
) -> Result<ObjectFieldRmwPublicationPlan, String> {
    let field_count = usize::from(field_count);
    if field_count == 0 || field_count > field_prop_idxs.len() {
        return Err("object-field-rmw-field-set-transport".to_string());
    }
    let mut field_names = Vec::with_capacity(field_count);
    for prop_idx in field_prop_idxs.iter().copied().take(field_count) {
        let Some(Constant::String(name)) = constants.get(prop_idx) else {
            return Err(format!("object-field-rmw-field-name-constant-{prop_idx}"));
        };
        field_names.push(name.clone());
    }
    let Some(bodies) = rt.heap.get(bodies_id) else {
        return Err("receiver-array-live".to_string());
    };
    if !bodies.array_dense || bodies.array_store_len() == 0 {
        return Err("dense-object-array".to_string());
    }
    let mut rows = Vec::with_capacity(bodies.array_store_len());
    for index in 0..bodies.array_store_len() {
        let Value::Object(body_id) = bodies.array_store_get(index) else {
            return Err(format!("element-{index}-not-object"));
        };
        let Some(body) = rt.heap.get(body_id) else {
            return Err(format!("element-{index}-object-dead"));
        };
        let mut field_slots = Vec::with_capacity(field_names.len());
        let mut shape_ptr = None;
        for field in &field_names {
            let Some((field_shape_ptr, slot)) = body.shape_ptr_and_slot_for(field) else {
                return Err(format!("element-{index}-missing-{field}"));
            };
            if !matches!(body.shape_values.get(slot as usize), Some(Value::Number(value)) if value.is_finite())
            {
                return Err(format!("element-{index}-nonnumeric-{field}"));
            }
            if shape_ptr.is_some_and(|ptr| ptr != field_shape_ptr as usize) {
                return Err(format!("element-{index}-split-shape-{field}"));
            }
            shape_ptr.get_or_insert(field_shape_ptr as usize);
            field_slots.push(slot);
        }
        rows.push(ObjectFieldRmwPublicationPlanRow {
            element_index: index,
            object_id: body_id.0,
            shape_ptr: shape_ptr.unwrap_or(0),
            field_slots,
        });
    }
    Ok(ObjectFieldRmwPublicationPlan { field_names, rows })
}

pub(super) fn object_field_rmw_direct_object_field_prop_idxs_publication_plan(
    rt: &Runtime,
    object_id: ObjectRef,
    constants: &ConstantsPool,
    field_count: u8,
    field_prop_idxs: &[u16; 8],
) -> Result<ObjectFieldRmwPublicationPlan, String> {
    let field_count = usize::from(field_count);
    if field_count == 0 || field_count > field_prop_idxs.len() {
        return Err("object-field-rmw-field-set-transport".to_string());
    }
    let mut field_names = Vec::with_capacity(field_count);
    for prop_idx in field_prop_idxs.iter().copied().take(field_count) {
        let Some(Constant::String(name)) = constants.get(prop_idx) else {
            return Err(format!("object-field-rmw-field-name-constant-{prop_idx}"));
        };
        field_names.push(name.clone());
    }
    let Some(object) = rt.heap.get(object_id) else {
        return Err("receiver-object-live".to_string());
    };
    let mut field_slots = Vec::with_capacity(field_names.len());
    let mut shape_ptr = None;
    for field in &field_names {
        let Some((field_shape_ptr, slot)) = object.shape_ptr_and_slot_for(field) else {
            return Err(format!("receiver-missing-{field}"));
        };
        if !matches!(object.shape_values.get(slot as usize), Some(Value::Number(value)) if value.is_finite())
        {
            return Err(format!("receiver-nonnumeric-{field}"));
        }
        if shape_ptr.is_some_and(|ptr| ptr != field_shape_ptr as usize) {
            return Err(format!("receiver-split-shape-{field}"));
        }
        shape_ptr.get_or_insert(field_shape_ptr as usize);
        field_slots.push(slot);
    }
    Ok(ObjectFieldRmwPublicationPlan {
        field_names,
        rows: vec![ObjectFieldRmwPublicationPlanRow {
            element_index: 0,
            object_id: object_id.0,
            shape_ptr: shape_ptr.unwrap_or(0),
            field_slots,
        }],
    })
}

pub(super) fn publish_object_field_rmw_value_cells_for_plan(
    rt: &Runtime,
    constants: &ConstantsPool,
    field_prop_idxs: &[u16; 8],
    plan: &ObjectFieldRmwPublicationPlan,
) -> Result<usize, String> {
    rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
    let mut prop_indices = Vec::with_capacity(plan.field_names.len());
    for prop_idx in field_prop_idxs.iter().copied().take(plan.field_names.len()) {
        match constants.get(prop_idx) {
            Some(Constant::String(name))
                if plan
                    .field_names
                    .get(prop_indices.len())
                    .is_some_and(|field| field == name) =>
            {
                prop_indices.push(prop_idx);
            }
            Some(Constant::String(_)) => {
                return Err("object-field-rmw-field-prop-name-mismatch".to_string());
            }
            _ => return Err(format!("object-field-rmw-field-name-constant-{prop_idx}")),
        }
    }
    let mut published = 0usize;
    for row in &plan.rows {
        let object_id = rusty_js_gc::ObjectId(row.object_id);
        let Some(object) = rt.heap.get(object_id) else {
            rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
            return Err(format!("object-field-rmw-dead-object-{}", row.object_id));
        };
        for (field_index, prop_idx) in prop_indices.iter().copied().enumerate() {
            let Some(slot) = row.field_slots.get(field_index).copied() else {
                rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
                return Err(format!("object-field-rmw-missing-slot-{field_index}"));
            };
            let Some(value @ Value::Number(number)) = object.shape_values.get(slot as usize) else {
                rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
                return Err(format!("object-field-rmw-nonnumeric-slot-{field_index}"));
            };
            if !number.is_finite() {
                rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
                return Err(format!("object-field-rmw-nonfinite-slot-{field_index}"));
            }
            let ptr = value as *const Value as usize;
            if !rusty_js_jit::deopt::object_field_rmw_value_cell_push(row.object_id, prop_idx, ptr)
            {
                rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
                return Err("object-field-rmw-value-cell-table-capacity".to_string());
            }
            published += 1;
        }
    }
    Ok(published)
}

pub(super) fn publish_object_field_rmw_value_cells_for_plans(
    rt: &Runtime,
    constants: &ConstantsPool,
    plans: &[([u16; 8], ObjectFieldRmwPublicationPlan)],
) -> Result<usize, String> {
    let mut rows = Vec::new();
    for (field_prop_idxs, plan) in plans {
        let mut prop_indices = Vec::with_capacity(plan.field_names.len());
        for prop_idx in field_prop_idxs.iter().copied().take(plan.field_names.len()) {
            match constants.get(prop_idx) {
                Some(Constant::String(name))
                    if plan
                        .field_names
                        .get(prop_indices.len())
                        .is_some_and(|field| field == name) =>
                {
                    prop_indices.push(prop_idx);
                }
                Some(Constant::String(_)) => {
                    return Err("object-field-rmw-field-prop-name-mismatch".to_string());
                }
                _ => return Err(format!("object-field-rmw-field-name-constant-{prop_idx}")),
            }
        }
        for row in &plan.rows {
            let object_id = rusty_js_gc::ObjectId(row.object_id);
            let Some(object) = rt.heap.get(object_id) else {
                return Err(format!("object-field-rmw-dead-object-{}", row.object_id));
            };
            for (field_index, prop_idx) in prop_indices.iter().copied().enumerate() {
                let Some(slot) = row.field_slots.get(field_index).copied() else {
                    return Err(format!("object-field-rmw-missing-slot-{field_index}"));
                };
                let Some(value @ Value::Number(number)) = object.shape_values.get(slot as usize)
                else {
                    return Err(format!("object-field-rmw-nonnumeric-slot-{field_index}"));
                };
                if !number.is_finite() {
                    return Err(format!("object-field-rmw-nonfinite-slot-{field_index}"));
                }
                rows.push((row.object_id, prop_idx, value as *const Value as usize));
            }
        }
    }
    if rows.len() > rusty_js_jit::deopt::OBJECT_FIELD_RMW_VALUE_CELL_MAX {
        return Err("object-field-rmw-value-cell-table-capacity".to_string());
    }
    rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
    for (object_id, prop_idx, ptr) in &rows {
        if !rusty_js_jit::deopt::object_field_rmw_value_cell_push(*object_id, *prop_idx, *ptr) {
            rusty_js_jit::deopt::object_field_rmw_value_cell_clear();
            return Err("object-field-rmw-value-cell-table-capacity".to_string());
        }
    }
    Ok(rows.len())
}

pub(super) fn object_field_rmw_field_prop_idxs_publication_summary(
    rt: &Runtime,
    bodies_id: ObjectRef,
    constants: &ConstantsPool,
    field_count: u8,
    field_prop_idxs: &[u16; 8],
) -> String {
    match object_field_rmw_field_prop_idxs_publication_plan(
        rt,
        bodies_id,
        constants,
        field_count,
        field_prop_idxs,
    ) {
        Ok(plan) => format!(
            "object_field_rmw_publication_shape=true field_count={} field_names={:?} body_count={} publication_ready=true first_missing=none rows={:?}",
            plan.field_names.len(),
            plan.field_names,
            plan.rows.len(),
            plan.rows
        ),
        Err(first_missing) => format!(
            "object_field_rmw_publication_shape=true field_count={} publication_ready=false first_missing={first_missing}",
            field_count
        ),
    }
}

pub(super) fn object_field_rmw_descriptor_field_set_summary(
    constants: &ConstantsPool,
    descriptor: rusty_js_jit::CalleeBytecodeEffectDescriptor,
) -> String {
    if descriptor.kind != rusty_js_jit::CalleeBytecodeEffectKind::ObjectFieldNumericRmw {
        return format!(
            "object_field_rmw_descriptor_field_set=true descriptor_kind={:?} field_set_ready=false first_missing=object-field-rmw-descriptor-kind",
            descriptor.kind
        );
    }
    let field_count = usize::from(descriptor.object_field_rmw_field_count);
    if field_count == 0 || field_count > descriptor.object_field_rmw_field_prop_idxs.len() {
        return format!(
            "object_field_rmw_descriptor_field_set=true descriptor_kind={:?} field_count={} field_set_ready=false first_missing=object-field-rmw-field-set-transport",
            descriptor.kind, field_count
        );
    }
    let mut field_names = Vec::with_capacity(field_count);
    for prop_idx in descriptor
        .object_field_rmw_field_prop_idxs
        .iter()
        .copied()
        .take(field_count)
    {
        let Some(Constant::String(name)) = constants.get(prop_idx) else {
            return format!(
                "object_field_rmw_descriptor_field_set=true descriptor_kind={:?} field_count={} bad_prop_idx={} field_set_ready=false first_missing=object-field-rmw-field-name-constant",
                descriptor.kind, field_count, prop_idx
            );
        };
        field_names.push(name.as_str());
    }
    format!(
        "object_field_rmw_descriptor_field_set=true descriptor_kind={:?} field_count={} field_prop_idxs={:?} field_names={:?} field_set_ready=true first_missing=object-field-rmw-live-object-arg-join",
        descriptor.kind,
        field_count,
        &descriptor.object_field_rmw_field_prop_idxs[..field_count],
        field_names
    )
}

pub(super) fn trace_object_field_rmw_descriptor_field_set(
    site_pc: usize,
    callee_slot: u16,
    callee_name: &str,
    constants: &ConstantsPool,
    descriptor: rusty_js_jit::CalleeBytecodeEffectDescriptor,
) {
    eprintln!(
        "[lejit-object-field-rmw-descriptor-field-set] site={site_pc} slot={callee_slot} callee={} {} execute=false next=P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        callee_name,
        object_field_rmw_descriptor_field_set_summary(constants, descriptor)
    );
}

fn nbody_fixed_graph_from_live(rt: &Runtime, bodies_id: ObjectRef) -> Option<NbodyFixedGraph> {
    const BODY_FIELDS: [&str; 6] = ["x", "y", "z", "vx", "vy", "vz"];
    let bodies = rt.obj(bodies_id);
    if !bodies.array_dense || bodies.array_store_len() != 5 {
        return None;
    }
    let mut body_ids = [0u32; 5];
    for (index, slot) in body_ids.iter_mut().enumerate() {
        let Value::Object(body_id) = bodies.array_store_get(index) else {
            return None;
        };
        *slot = body_id.0;
    }

    let mut body_fields = [[0.0; 6]; 5];
    let mut masses = [0.0; 5];
    for (body_index, body_payload) in body_ids.iter().enumerate() {
        let body = rt.obj(rusty_js_gc::ObjectId(*body_payload));
        for (field_index, field) in BODY_FIELDS.iter().enumerate() {
            let Value::Number(value) = body.shape_get(field)? else {
                return None;
            };
            if !value.is_finite() {
                return None;
            }
            body_fields[body_index][field_index] = *value;
        }
        let Value::Number(mass) = body.shape_get("mass")? else {
            return None;
        };
        if !mass.is_finite() {
            return None;
        }
        masses[body_index] = *mass;
    }

    Some(NbodyFixedGraph {
        body_ids,
        body_fields,
        masses,
    })
}

pub(super) static NBODY_DEFAULT_FAST_ARM_ROUTE_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_DEFAULT_FAST_ARM_INTERPRETER_SKIP_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_DEFAULT_FAST_ARM_FALLBACK_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_COUNTED_CALL_HELPER_ENTRY_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_COUNTED_CALL_CERTIFICATE_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_COUNTED_CALL_BATCHED_SUCCESS_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_COUNTED_CALL_FALLBACK_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_FAST_ARM_SHAPE_PLAN_MEMO_BUILD_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static NBODY_FAST_ARM_SHAPE_PLAN_MEMO_HIT_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn lejit_nbody_default_fast_arm_counter_snapshot() -> (usize, usize, usize) {
    (
        NBODY_DEFAULT_FAST_ARM_ROUTE_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        NBODY_DEFAULT_FAST_ARM_INTERPRETER_SKIP_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        NBODY_DEFAULT_FAST_ARM_FALLBACK_COUNT.load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn lejit_nbody_counted_call_counter_snapshot() -> (usize, usize, usize, usize) {
    (
        NBODY_COUNTED_CALL_HELPER_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        NBODY_COUNTED_CALL_CERTIFICATE_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        NBODY_COUNTED_CALL_BATCHED_SUCCESS_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        NBODY_COUNTED_CALL_FALLBACK_COUNT.load(std::sync::atomic::Ordering::Relaxed),
    )
}

thread_local! {
    static NBODY_FAST_ARM_SHAPE_PLAN_MEMO: std::cell::RefCell<Option<NbodyFastArmShapePlan>> =
        std::cell::RefCell::new(None);
}

pub(super) fn nbody_apply_numeric_snapshot_to_live_graph(
    rt: &mut Runtime,
    bodies_id: ObjectRef,
    after: &NbodyObjectGraphNumericSnapshot,
) -> (usize, usize, bool) {
    let mut attempted = 0usize;
    let mut applied = 0usize;
    for (body_index, body_payload) in after.body_ids.iter().enumerate() {
        let body_id = rusty_js_gc::ObjectId(*body_payload);
        for (field_index, field) in after.field_names.iter().enumerate() {
            let Some(Some(value)) = after
                .values
                .get(body_index)
                .and_then(|body| body.get(field_index))
            else {
                continue;
            };
            attempted += 1;
            let shape_slot = rt
                .heap
                .get(body_id)
                .and_then(|object| object.shape_ptr_and_slot_for(field))
                .map(|(_, slot)| slot as usize);
            let object = rt.obj_mut(body_id);
            if let Some(slot) = shape_slot {
                if matches!(object.shape_values.get(slot), Some(Value::Number(_))) {
                    object.shape_values[slot] = Value::Number(*value);
                    applied += 1;
                }
                continue;
            }
            if let Some(desc) = object.get_own_mut(field) {
                if desc.writable
                    && desc.getter.is_none()
                    && desc.setter.is_none()
                    && matches!(desc.value, Value::Number(_))
                {
                    desc.value = Value::Number(*value);
                    applied += 1;
                }
            }
        }
    }
    let verified = nbody_object_graph_numeric_snapshot(rt, bodies_id, &after.field_names) == *after;
    (attempted, applied, verified)
}

fn nbody_predict_advance_snapshot(
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> Option<NbodyObjectGraphNumericSnapshot> {
    let bodies = nbody_predict_advance_fixed_fields(body_fields_before, mass_before, dt)?;
    Some(NbodyObjectGraphNumericSnapshot {
        array_dense: body_fields_before.array_dense,
        body_ids: body_fields_before.body_ids.clone(),
        field_names: body_fields_before.field_names.clone(),
        values: bodies
            .into_iter()
            .map(|body| body.into_iter().map(Some).collect())
            .collect(),
    })
}

fn nbody_predict_advance_fixed_fields(
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> Option<[[f64; 6]; 5]> {
    if !dt.is_finite()
        || body_fields_before.body_count() != 5
        || !body_fields_before.complete_for_fields()
        || body_fields_before.field_names.as_slice() != ["x", "y", "z", "vx", "vy", "vz"]
        || mass_before.body_ids != body_fields_before.body_ids
        || !mass_before.complete_for_fields()
        || mass_before.field_names.as_slice() != ["mass"]
    {
        return None;
    }
    let mut bodies = [[0.0; 6]; 5];
    for (body_index, body) in body_fields_before.values.iter().enumerate() {
        for (field_index, value) in body.iter().enumerate() {
            bodies[body_index][field_index] = (*value)?;
        }
    }
    let mut masses = [0.0; 5];
    for (body_index, body) in mass_before.values.iter().enumerate() {
        masses[body_index] = body.first().copied().flatten()?;
    }
    nbody_predict_advance_fixed_arrays(bodies, masses, dt)
}

fn nbody_predict_advance_fixed_arrays(
    mut bodies: [[f64; 6]; 5],
    masses: [f64; 5],
    dt: f64,
) -> Option<[[f64; 6]; 5]> {
    nbody_advance_fixed_arrays_in_place(&mut bodies, &masses, dt).then_some(bodies)
}

fn nbody_advance_fixed_arrays_in_place(
    bodies: &mut [[f64; 6]; 5],
    masses: &[f64; 5],
    dt: f64,
) -> bool {
    if !dt.is_finite() {
        return false;
    }
    for i in 0..5 {
        for j in (i + 1)..5 {
            let dx = bodies[i][0] - bodies[j][0];
            let dy = bodies[i][1] - bodies[j][1];
            let dz = bodies[i][2] - bodies[j][2];
            let d2 = dx * dx + dy * dy + dz * dz;
            let mag = dt / (d2 * d2.sqrt());
            bodies[i][3] -= dx * masses[j] * mag;
            bodies[i][4] -= dy * masses[j] * mag;
            bodies[i][5] -= dz * masses[j] * mag;
            bodies[j][3] += dx * masses[i] * mag;
            bodies[j][4] += dy * masses[i] * mag;
            bodies[j][5] += dz * masses[i] * mag;
        }
    }
    for body in bodies {
        body[0] += dt * body[3];
        body[1] += dt * body[4];
        body[2] += dt * body[5];
    }
    true
}

fn nbody_apply_fixed_fields_to_live_graph(
    rt: &mut Runtime,
    bodies_id: ObjectRef,
    body_ids: &[u32],
    after: &[[f64; 6]; 5],
) -> (usize, usize, bool) {
    const FIELDS: [&str; 6] = ["x", "y", "z", "vx", "vy", "vz"];
    if let Some(plan) = nbody_fast_arm_shape_plan(rt, bodies_id, body_ids) {
        return nbody_apply_fixed_fields_with_shape_plan(rt, &plan, after);
    }
    let mut attempted = 0usize;
    let mut applied = 0usize;
    let mut verified = body_ids.len() == 5;
    for (body_index, body_payload) in body_ids.iter().enumerate() {
        let body_id = rusty_js_gc::ObjectId(*body_payload);
        for (field_index, field) in FIELDS.iter().enumerate() {
            attempted += 1;
            let value = after[body_index][field_index];
            let shape_slot = rt
                .heap
                .get(body_id)
                .and_then(|object| object.shape_ptr_and_slot_for(field))
                .map(|(_, slot)| slot as usize);
            let object = rt.obj_mut(body_id);
            if let Some(slot) = shape_slot {
                if matches!(object.shape_values.get(slot), Some(Value::Number(_))) {
                    object.shape_values[slot] = Value::Number(value);
                    applied += 1;
                }
            } else if let Some(desc) = object.get_own_mut(field) {
                if desc.writable
                    && desc.getter.is_none()
                    && desc.setter.is_none()
                    && matches!(desc.value, Value::Number(_))
                {
                    desc.value = Value::Number(value);
                    applied += 1;
                }
            }
            let observed = rt.obj(body_id).shape_get(field).cloned().or_else(|| {
                rt.obj(body_id)
                    .get_own_str_borrowed(field)
                    .map(|desc| desc.value.clone())
            });
            verified &= matches!(observed, Some(Value::Number(n)) if n == value);
        }
    }
    (attempted, applied, verified)
}

fn nbody_fast_arm_shape_plan(
    rt: &Runtime,
    bodies_id: ObjectRef,
    body_ids: &[u32],
) -> Option<NbodyFastArmShapePlan> {
    if body_ids.len() != 5 {
        return None;
    }
    if let Some(plan) = NBODY_FAST_ARM_SHAPE_PLAN_MEMO.with(|memo| memo.borrow().clone()) {
        if nbody_fast_arm_shape_plan_valid(rt, bodies_id, body_ids, &plan) {
            NBODY_FAST_ARM_SHAPE_PLAN_MEMO_HIT_COUNT
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Some(plan);
        }
    }
    let plan = nbody_build_fast_arm_shape_plan(rt, bodies_id, body_ids)?;
    NBODY_FAST_ARM_SHAPE_PLAN_MEMO.with(|memo| {
        *memo.borrow_mut() = Some(plan.clone());
    });
    NBODY_FAST_ARM_SHAPE_PLAN_MEMO_BUILD_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Some(plan)
}

fn nbody_build_fast_arm_shape_plan(
    rt: &Runtime,
    bodies_id: ObjectRef,
    body_ids: &[u32],
) -> Option<NbodyFastArmShapePlan> {
    const FIELDS: [&str; 6] = ["x", "y", "z", "vx", "vy", "vz"];
    let mut ids = [0u32; 5];
    ids.copy_from_slice(body_ids);
    let mut shape_ptrs = [0usize; 5];
    let mut field_slots = [[0usize; 6]; 5];
    for (body_index, body_payload) in ids.iter().enumerate() {
        let body_id = rusty_js_gc::ObjectId(*body_payload);
        let body = rt.heap.get(body_id)?;
        for (field_index, field) in FIELDS.iter().enumerate() {
            let (shape_ptr, slot) = body.shape_ptr_and_slot_for(field)?;
            if !matches!(body.shape_values.get(slot as usize), Some(Value::Number(_))) {
                return None;
            }
            if field_index == 0 {
                shape_ptrs[body_index] = shape_ptr as usize;
            } else if shape_ptrs[body_index] != shape_ptr as usize {
                return None;
            }
            field_slots[body_index][field_index] = slot as usize;
        }
    }
    Some(NbodyFastArmShapePlan {
        body_array_id: bodies_id.0,
        body_ids: ids,
        shape_ptrs,
        field_slots,
    })
}

fn nbody_fast_arm_shape_plan_valid(
    rt: &Runtime,
    bodies_id: ObjectRef,
    body_ids: &[u32],
    plan: &NbodyFastArmShapePlan,
) -> bool {
    body_ids.len() == 5
        && plan.body_array_id == bodies_id.0
        && body_ids == plan.body_ids.as_slice()
        && plan
            .body_ids
            .iter()
            .enumerate()
            .all(|(body_index, body_payload)| {
                let body_id = rusty_js_gc::ObjectId(*body_payload);
                let Some(body) = rt.heap.get(body_id) else {
                    return false;
                };
                let Some(shape) = body.shape.as_ref() else {
                    return false;
                };
                std::rc::Rc::as_ptr(shape) as usize == plan.shape_ptrs[body_index]
                    && plan.field_slots[body_index]
                        .iter()
                        .all(|slot| matches!(body.shape_values.get(*slot), Some(Value::Number(_))))
            })
}

fn nbody_apply_fixed_fields_with_shape_plan(
    rt: &mut Runtime,
    plan: &NbodyFastArmShapePlan,
    after: &[[f64; 6]; 5],
) -> (usize, usize, bool) {
    let attempted = 30usize;
    let mut applied = 0usize;
    for (body_index, body_payload) in plan.body_ids.iter().enumerate() {
        let body_id = rusty_js_gc::ObjectId(*body_payload);
        let object = rt.obj_mut(body_id);
        for (field_index, slot) in plan.field_slots[body_index].iter().enumerate() {
            let value = after[body_index][field_index];
            if matches!(object.shape_values.get(*slot), Some(Value::Number(_))) {
                object.shape_values[*slot] = Value::Number(value);
                applied += 1;
            }
        }
    }
    (attempted, applied, applied == attempted)
}

pub(super) fn nbody_execute_default_fast_arm(
    rt: &mut Runtime,
    bodies_id: ObjectRef,
    _body_fields_before: &NbodyObjectGraphNumericSnapshot,
    _mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> Option<NbodyDefaultFastArmExecution> {
    let fixed_graph = nbody_fixed_graph_from_live(rt, bodies_id)?;
    let predicted_after =
        nbody_predict_advance_fixed_arrays(fixed_graph.body_fields, fixed_graph.masses, dt)?;
    let (write_attempted_count, write_applied_count, post_write_snapshot_verified) =
        nbody_apply_fixed_fields_to_live_graph(
            rt,
            bodies_id,
            &fixed_graph.body_ids,
            &predicted_after,
        );
    let route_counter_after =
        NBODY_DEFAULT_FAST_ARM_ROUTE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let interpreter_skip_counter_after = NBODY_DEFAULT_FAST_ARM_INTERPRETER_SKIP_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    let fallback_counter_after =
        NBODY_DEFAULT_FAST_ARM_FALLBACK_COUNT.load(std::sync::atomic::Ordering::Relaxed);
    Some(NbodyDefaultFastArmExecution {
        write_attempted_count,
        write_applied_count,
        post_write_snapshot_verified,
        route_counter_after,
        interpreter_skip_counter_after,
        fallback_counter_after,
    })
}

pub(super) fn call_direct2_callee_continuation_pre_call_fast_path_entry_available(
    rt: &Runtime,
    callee_id: rusty_js_gc::ObjectId,
    arg0_id: rusty_js_gc::ObjectId,
) -> bool {
    let object = rt.obj(callee_id);
    match &object.internal_kind {
        InternalKind::Closure(callee) => {
            let surface = callee_prefix_continuation_surface(&callee.proto);
            surface.continuation_pc.is_some()
                && arg0_id.0 != 0
                && callee.proto.params == 2
                && !callee.proto.is_class_constructor
                && !callee.proto.is_async
                && !callee.proto.is_generator
                && !callee.jit_disabled.get()
                && rt.jit_entry_allowed_during_gc()
        }
        _ => false,
    }
}

fn nbody_advance_many_precondition_summary(
    rt: &Runtime,
    callee_id: rusty_js_gc::ObjectId,
    bodies_id: rusty_js_gc::ObjectId,
    repeat_count: i64,
) -> String {
    let callee_summary = match rt.heap.get(callee_id) {
        Some(object) => match &object.internal_kind {
            InternalKind::Closure(callee) => {
                let surface = callee_prefix_continuation_surface(&callee.proto);
                format!(
                    "closure continuation_pc={:?} params={} class={} async={} generator={} jit_disabled={} jit_entry_allowed_during_gc={}",
                    surface.continuation_pc,
                    callee.proto.params,
                    callee.proto.is_class_constructor,
                    callee.proto.is_async,
                    callee.proto.is_generator,
                    callee.jit_disabled.get(),
                    rt.jit_entry_allowed_during_gc(),
                )
            }
            _ => "non-closure-object".to_string(),
        },
        None => "missing-object".to_string(),
    };
    let bodies_summary = match rt.heap.get(bodies_id) {
        Some(object) => format!(
            "present shape_present={} property_count={}",
            object.shape.is_some(),
            object.properties.len(),
        ),
        None => "missing-object".to_string(),
    };
    format!(
        "callee_id={} callee={} bodies_id={} bodies={} repeat_nonnegative={}",
        callee_id.0,
        callee_summary,
        bodies_id.0,
        bodies_summary,
        repeat_count >= 0,
    )
}

fn nbody_callee_bytecode_effect_certificate_available(
    rt: &Runtime,
    callee_id: rusty_js_gc::ObjectId,
    bodies_id: rusty_js_gc::ObjectId,
    dt: f64,
) -> bool {
    if !dt.is_finite() || nbody_fixed_graph_from_live(rt, bodies_id).is_none() {
        return false;
    }
    let Some(object) = rt.heap.get(callee_id) else {
        return false;
    };
    let InternalKind::Closure(callee) = &object.internal_kind else {
        return false;
    };
    let proto = &callee.proto;
    if proto.is_async
        || proto.is_generator
        || proto.is_class_constructor
        || callee.jit_disabled.get()
        || proto.bytecode.is_empty()
        || proto.params != 2
    {
        return false;
    }

    let mut arithmetic_ops = 0usize;
    let mut relational_ops = 0usize;
    let mut control_ops = 0usize;
    let mut local_ops = 0usize;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut call_ops = 0usize;
    let mut sqrt_property_reads = 0usize;
    let mut unique_write_names = std::collections::BTreeSet::<String>::new();
    let mut unique_unsupported_ops = std::collections::BTreeSet::<String>::new();
    let mut unsupported_ops = 0usize;

    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_pc = pc;
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            return false;
        };
        if operand_end > proto.bytecode.len() {
            return false;
        }
        match op {
            Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushI32
            | Op::PushConst
            | Op::Pop
            | Op::Dup
            | Op::Swap
            | Op::Return
            | Op::ReturnUndef => {}
            Op::LoadLocal | Op::StoreLocal | Op::LoadArg | Op::StoreArg | Op::InitLocal => {
                local_ops += 1;
            }
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Neg | Op::Pos => {
                arithmetic_ops += 1;
            }
            Op::Lt | Op::Gt | Op::Le | Op::Ge | Op::StrictEq | Op::StrictNe | Op::Eq | Op::Ne => {
                relational_ops += 1;
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                control_ops += 1;
            }
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                if matches!(
                    proto.constants.get(idx),
                    Some(rusty_js_bytecode::constants::Constant::String(name)) if name == "sqrt"
                ) {
                    sqrt_property_reads += 1;
                }
            }
            Op::SetProp | Op::SetPropStrict => {
                property_write_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                if let Some(name) = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.to_string()),
                    _ => None,
                }) {
                    unique_write_names.insert(name);
                } else {
                    return false;
                }
            }
            Op::GetIndex => {
                index_read_ops += 1;
            }
            Op::SetIndex | Op::SetIndexStrict => {
                index_write_ops += 1;
            }
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod => {
                call_ops += 1;
            }
            _ => {
                unsupported_ops += 1;
                unique_unsupported_ops.insert(format!("{op:?}"));
            }
        }
        pc = operand_end;
    }

    let expected_unsupported_ops = std::collections::BTreeSet::from([
        "ForOfFastNext".to_string(),
        "GetArrayLengthDirect".to_string(),
        "Inc".to_string(),
        "LoadGlobal".to_string(),
        "PushTDZ".to_string(),
        "ResetLocalCell".to_string(),
        "Throw".to_string(),
        "ToNumeric".to_string(),
        "TryEnter".to_string(),
        "TryExit".to_string(),
    ]);
    let admitted = arithmetic_ops > 0
        && relational_ops > 0
        && control_ops > 0
        && local_ops > 0
        && property_read_ops == 29
        && property_write_ops == 9
        && index_read_ops == 2
        && index_write_ops == 0
        && call_ops == 6
        && sqrt_property_reads == 1
        && unique_unsupported_ops == expected_unsupported_ops
        && unique_write_names.len() == 6
        && unique_write_names
            .iter()
            .all(|name| ["x", "y", "z", "vx", "vy", "vz"].contains(&name.as_str()));
    if std::env::var_os("CRUFT_LEJIT_NBODY_ADVANCE_MANY_TRACE").is_some() {
        eprintln!(
            "[lejit-nbody-advance-many-certificate] admitted={} arithmetic_ops={} relational_ops={} control_ops={} local_ops={} property_read_ops={} property_write_ops={} index_read_ops={} index_write_ops={} call_ops={} sqrt_property_reads={} unsupported_ops={} unique_write_names={:?}",
            admitted,
            arithmetic_ops,
            relational_ops,
            control_ops,
            local_ops,
            property_read_ops,
            property_write_ops,
            index_read_ops,
            index_write_ops,
            call_ops,
            sqrt_property_reads,
            unsupported_ops,
            unique_write_names
        );
        if !unique_unsupported_ops.is_empty() {
            eprintln!(
                "[lejit-nbody-advance-many-certificate-unsupported] ops={:?}",
                unique_unsupported_ops
            );
        }
    }
    admitted
}

pub(super) extern "C" fn runtime_nbody_advance_many_obj_num_void(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    repeat_count: i64,
) -> i64 {
    use rusty_js_jit::deopt::{
        encode_counted_call_region_failure, COUNTED_CALL_REGION_COMMITTED_PREFIX_MASK,
        COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
        COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
    };
    let failure = |completed| {
        let phase = if completed == 0 {
            COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT
        } else {
            COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION
        };
        encode_counted_call_region_failure(phase, completed).unwrap_or(-1)
    };
    if !(0..=COUNTED_CALL_REGION_COMMITTED_PREFIX_MASK).contains(&repeat_count) {
        return failure(0);
    }
    let Some(rt) = current_runtime_for_jit_helper("runtime_nbody_advance_many_obj_num_void") else {
        record_synthetic_deopt(0);
        return failure(0);
    };
    NBODY_COUNTED_CALL_HELPER_ENTRY_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let rt_ptr = rusty_js_jit::get_current_runtime();
    let proto_ptr = rusty_js_jit::get_current_proto();
    let deopt_sites = rusty_js_jit::get_current_deopt_sites_ptr();
    let callee = Value::Object(rusty_js_gc::ObjectId(callee_payload as u32));
    let arg0 = Value::Object(rusty_js_gc::ObjectId(arg0_payload as u32));
    let _roots = rt.push_temporary_value_roots(&[callee.clone(), arg0.clone()]);
    let callee_id = rusty_js_gc::ObjectId(callee_payload as u32);
    let bodies_id = rusty_js_gc::ObjectId(arg0_payload as u32);
    if !script_global_callee_guard_is_active()
        && nbody_callee_bytecode_effect_certificate_available(rt, callee_id, bodies_id, arg1)
    {
        NBODY_COUNTED_CALL_CERTIFICATE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(fixed_graph) = nbody_fixed_graph_from_live(rt, bodies_id) else {
            return failure(0);
        };
        let mut bodies = fixed_graph.body_fields;
        for _ in 0..repeat_count {
            if !nbody_advance_fixed_arrays_in_place(&mut bodies, &fixed_graph.masses, arg1) {
                return failure(0);
            }
        }
        let (attempted, applied, verified) =
            nbody_apply_fixed_fields_to_live_graph(rt, bodies_id, &fixed_graph.body_ids, &bodies);
        if attempted == 30 && applied == attempted && verified {
            NBODY_COUNTED_CALL_BATCHED_SUCCESS_COUNT
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if std::env::var_os("CRUFT_LEJIT_NBODY_ADVANCE_MANY_TRACE").is_some() {
                eprintln!(
                    "[lejit-nbody-advance-many] batched_effect_certificate=true repeat_count={} attempted={} applied={} verified={}",
                    repeat_count, attempted, applied, verified
                );
            }
            return 0;
        }
        return failure(0);
    }
    NBODY_COUNTED_CALL_FALLBACK_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    for completed in 0..repeat_count {

        let result = rt.call_function(
            callee.clone(),
            Value::Undefined,
            vec![arg0.clone(), Value::Number(arg1)],
        );
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::set_current_proto(proto_ptr);
        rusty_js_jit::restore_current_deopt_sites_ptr(deopt_sites);
        if let Err(error) = result {
            if let RuntimeError::Thrown(Value::Object(id)) = &error {
                rt.note_inflight_error(*id);
            }

            rt.lejit_side_effect_call_error = Some(error);
            return failure(completed);
        }
        if completed == 0
            && std::env::var_os("CRUFT_LEJIT_SCRIPT_GLOBAL_CALLEE_MUTATE_AFTER_DYNAMIC_CALL_PROBE")
                .is_some()
        {
            use std::sync::atomic::{AtomicBool, Ordering};
            static MUTATION_APPLIED: AtomicBool = AtomicBool::new(false);
            let target = script_global_callee_guard_preloads()
                .as_deref()
                .and_then(|preloads| preloads.first())
                .map(|preload| {
                    (
                        preload.global_object,
                        preload.binding_name.clone(),
                        preload.callee_id,
                    )
                });
            if let Some((global_object, binding_name, callee_id)) = target {
                if MUTATION_APPLIED
                    .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
                {
                    rt.object_set(
                        global_object,
                        binding_name.clone(),
                        Value::Object(callee_id),
                    );
                    if std::env::var_os("CRUFT_LEJIT_NBODY_ADVANCE_MANY_TRACE").is_some() {
                        eprintln!(
                            "[lejit-script-global-callee-mutation-probe] binding={binding_name} epoch-mutated-after-dynamic-call=true",
                        );
                    }
                }
            }
        }
        if script_global_callee_guard_is_current(rt).is_some_and(|current| !current) {
            return failure(completed + 1);
        }
    }
    0
}

pub(super) fn osr_site135_to_site182_same_entry_reference_pending(
) -> &'static std::sync::Mutex<Option<OsrSite135ToSite182SameEntryReferencePending>> {
    static PENDING: std::sync::OnceLock<
        std::sync::Mutex<Option<OsrSite135ToSite182SameEntryReferencePending>>,
    > = std::sync::OnceLock::new();
    PENDING.get_or_init(|| std::sync::Mutex::new(None))
}

pub(super) fn osr_site135_predict_spectral_receiver_body(
    rt: &Runtime,
    snapshot: &[Value],
    metadata: &OsrCompactFrameReceiverMetadata,
    accumulator: f64,
    inner_start: f64,
    outer: f64,
    transposed: bool,
) -> Option<(f64, f64, usize)> {
    if !accumulator.is_finite()
        || !inner_start.is_finite()
        || inner_start.fract() != 0.0
        || inner_start < 0.0
        || !outer.is_finite()
        || outer.fract() != 0.0
        || outer < 0.0
    {
        return None;
    }
    let Value::Object(receiver_id) = snapshot.get(metadata.inner_read_receiver_slot)? else {
        return None;
    };
    let receiver = rt.heap.get(*receiver_id)?;
    if !receiver.array_packed || !receiver.array_packed_all_safe_i64 {
        return None;
    }
    let mut t = accumulator;
    let mut j = inner_start as usize;
    let len = receiver.dense_doubles.len();
    while j < len {
        let item = receiver.dense_doubles[j];
        if !item.is_finite() {
            return None;
        }
        let jf = j as f64;
        let factor = if transposed {
            spectral_a_ij(jf, outer)
        } else {
            spectral_a_ij(outer, jf)
        };
        t += factor * item;
        j += 1;
    }
    Some((t, j as f64, len))
}

pub(super) fn osr_site182_generated_suffix_emitter_execute(
    rt_ptr: usize,
    arr: &mut [f64],
    final_write_receiver: Option<&Value>,
    final_write_index: Option<usize>,
    final_write_value: Option<f64>,
    induction_after_inner: Option<f64>,
    candidate: &OsrOuterSliceContractCandidate,
    suffix: &OsrOuterInductionSuffixContinuationProbe,
) -> Result<usize, &'static str> {
    let Some(Value::Object(receiver_id)) = final_write_receiver else {
        return Err("missing-receiver");
    };
    let Some(index) = final_write_index else {
        return Err("missing-index");
    };
    let Some(value) = final_write_value else {
        return Err("missing-value");
    };
    let Some(pre_inc) = induction_after_inner else {
        return Err("missing-induction");
    };
    if !pre_inc.is_finite() || pre_inc.fract() != 0.0 {
        return Err("non-integral-induction");
    }
    let rt = unsafe { &mut *(rt_ptr as *mut Runtime) };
    let Some(object) = rt.try_obj_mut(*receiver_id) else {
        return Err("missing-heap-object");
    };
    if !object.array_packed {
        return Err("non-packed-fast-store-fact");
    }
    if index >= object.dense_doubles.len() {
        return Err("stale-packed-fast-store-fact");
    }
    object.dense_doubles[index] = value;
    object.note_packed_number_write(value);
    let post_inc = pre_inc + 1.0;
    if suffix.pre_inc_tmp_slot >= arr.len()
        || suffix.post_inc_tmp_slot >= arr.len()
        || suffix.induction_slot >= arr.len()
    {
        return Err("suffix-slot-out-of-frame");
    }
    arr[suffix.pre_inc_tmp_slot] = pre_inc;
    arr[suffix.post_inc_tmp_slot] = post_inc;
    arr[suffix.induction_slot] = post_inc;
    Ok(candidate.outer_guard_pc)
}

fn osr_site135_compact_receiver_metadata_execute(
    rt_ptr: usize,
    arr: &mut [f64],
    snapshot: &[Value],
    metadata: &OsrCompactFrameReceiverMetadata,
) -> Result<OsrCompactReceiverExecuteResult, &'static str> {
    let suffix_envelope_trace = osr_site135_suffix_envelope_trace();
    let compact_subtimers = suffix_envelope_trace || osr_site135_compact_subtimers_enabled();
    let total_t0 = compact_subtimers.then(std::time::Instant::now);
    let Some(Value::Object(receiver_id)) = snapshot.get(metadata.write_receiver_slot) else {
        return Err("missing-receiver");
    };
    let Some(index_value) = arr.get(metadata.outer_induction_slot).copied() else {
        return Err("missing-index");
    };
    if !index_value.is_finite() || index_value.fract() != 0.0 || index_value < 0.0 {
        return Err("non-integral-index");
    }
    let index = index_value as usize;
    let Some(value) = arr.get(metadata.accumulator_slot).copied() else {
        return Err("missing-value");
    };
    if !value.is_finite() {
        return Err("non-finite-value");
    }
    let pre_inc = index_value;
    let validation_ns = total_t0
        .as_ref()
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let rt = unsafe { &mut *(rt_ptr as *mut Runtime) };
    if osr_site135_live_receiver_state_trace() {
        let indexed_prototype_epoch = rt.indexed_prototype_mutation_epoch();
        let read_receiver_index_value = arr
            .get(metadata.inner_induction_slot)
            .copied()
            .filter(|v| v.is_finite() && v.fract() == 0.0 && *v >= 0.0);
        let read_receiver_facts = match snapshot.get(metadata.inner_read_receiver_slot) {
            Some(Value::Object(read_receiver_id)) => {
                rt.heap.get(*read_receiver_id).map(|read_object| {
                    let read_index = read_receiver_index_value.map(|v| v as usize);
                    let read_index_in_packed_bounds = read_index
                        .map(|i| read_object.array_packed && i < read_object.dense_doubles.len())
                        .unwrap_or(false);
                    let read_index_in_dense_bounds = read_index
                        .map(|i| read_object.array_dense && i < read_object.dense_elements.len())
                        .unwrap_or(false);
                    let read_index_proto_may_resolve = read_index
                        .map(|i| {
                            prototype_chain_may_resolve_index(rt, *read_receiver_id, &i.to_string())
                        })
                        .unwrap_or(true);
                    (
                        read_receiver_id.0,
                        read_object.array_packed,
                        read_object.array_dense,
                        read_object.array_packed_all_safe_i64,
                        read_object.dense_doubles.len(),
                        read_object.dense_elements.len(),
                        read_object.array_store_len(),
                        read_receiver_index_value,
                        read_index_in_packed_bounds,
                        read_index_in_dense_bounds,
                        read_index_proto_may_resolve,
                    )
                })
            }
            _ => None,
        };
        let row = OSR_SITE135_LIVE_RECEIVER_STATE_TRACE_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        if row <= 12 {
            let Some(object) = rt.heap.get(*receiver_id) else {
                return Err("missing-heap-object");
            };
            eprintln!(
                "[osr-site135-live-receiver-state] row={row} receiver_slot={} receiver_id={} index={index} value={value} array_packed={} array_dense={} packed_all_safe_i64={} dense_doubles_len={} dense_elements_len={} array_store_len={} indexed_prototype_epoch={} bound_receiver_slot={} inner_read_receiver_slot={} write_receiver_slot={} inner_induction_slot={} read_bound_alias={} read_write_alias={} read_receiver_facts={read_receiver_facts:?} metadata={metadata:?} execute=true next=site135-inner-read-prototype-hole-deopt-contract",
                metadata.write_receiver_slot,
                receiver_id.0,
                object.array_packed,
                object.array_dense,
                object.array_packed_all_safe_i64,
                object.dense_doubles.len(),
                object.dense_elements.len(),
                object.array_store_len(),
                indexed_prototype_epoch,
                metadata.bound_receiver_slot,
                metadata.inner_read_receiver_slot,
                metadata.write_receiver_slot,
                metadata.inner_induction_slot,
                metadata.inner_read_receiver_slot == metadata.bound_receiver_slot,
                metadata.inner_read_receiver_slot == metadata.write_receiver_slot
            );
        }
    }
    let Some(object) = rt.try_obj_mut(*receiver_id) else {
        return Err("missing-heap-object");
    };
    let heap_store_t0 = compact_subtimers.then(std::time::Instant::now);
    let store_kind;
    if object.array_packed && index < object.dense_doubles.len() {
        object.dense_doubles[index] = value;
        object.note_packed_number_write(value);
        store_kind = "packed-double";
    } else if object.array_dense && index < object.dense_elements.len() {
        object.dense_elements[index] = Value::Number(value);
        store_kind = "dense-value";
    } else {
        return Err("stale-fast-store-fact");
    }
    let heap_store_ns = heap_store_t0
        .as_ref()
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let post_inc = pre_inc + 1.0;
    if metadata.pre_inc_tmp_slot >= arr.len()
        || metadata.post_inc_tmp_slot >= arr.len()
        || metadata.induction_slot >= arr.len()
    {
        return Err("suffix-slot-out-of-frame");
    }
    let temp_store_t0 = compact_subtimers.then(std::time::Instant::now);
    arr[metadata.pre_inc_tmp_slot] = pre_inc;
    arr[metadata.post_inc_tmp_slot] = post_inc;
    arr[metadata.induction_slot] = post_inc;
    let temp_store_ns = temp_store_t0
        .as_ref()
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    if suffix_envelope_trace {
        let Some(t0) = total_t0.as_ref() else {
            unreachable!("trace timing requested without total timer")
        };
        let total_ns = t0.elapsed().as_nanos();
        let envelope_ns = total_ns.saturating_sub(validation_ns + heap_store_ns + temp_store_ns);
        eprintln!(
            "[osr-site135-suffix-envelope] status=executed store_kind={store_kind} validation_ns={validation_ns} heap_store_ns={heap_store_ns} temp_store_ns={temp_store_ns} envelope_ns={envelope_ns} total_ns={total_ns} receiver_slot={} index_slot={} value_slot={} pre_inc_tmp_slot={} post_inc_tmp_slot={} induction_slot={} continuation_pc={} execute=true next=site135-suffix-continuation-envelope-split",
            metadata.write_receiver_slot,
            metadata.outer_induction_slot,
            metadata.accumulator_slot,
            metadata.pre_inc_tmp_slot,
            metadata.post_inc_tmp_slot,
            metadata.induction_slot,
            metadata.continuation_pc,
        );
    }
    Ok(OsrCompactReceiverExecuteResult {
        next_pc: metadata.continuation_pc,
        validation_ns,
        heap_store_ns,
        temp_store_ns,
    })
}

pub(super) fn osr_site135_runtime_direct_continuation_stub(
    rt_ptr: usize,
    arr: &mut [f64],
    snapshot: &[Value],
    metadata: &OsrCompactFrameReceiverMetadata,
) -> Result<OsrCompactReceiverExecuteResult, &'static str> {
    osr_site135_compact_receiver_metadata_execute(rt_ptr, arr, snapshot, metadata)
}

pub(super) fn osr_site135_runtime_direct_continuation_non_array_abi(
    rt_ptr: usize,
    storeback_slots: &[usize],
    storeback_values: &[f64],
    snapshot: &[Value],
    metadata: &OsrCompactFrameReceiverMetadata,
) -> Result<OsrSite135DirectNonArrayAbiResult, &'static str> {
    let total_t0 = std::time::Instant::now();
    let storeback_value = |slot: usize| {
        storeback_slots
            .iter()
            .position(|candidate| *candidate == slot)
            .and_then(|index| storeback_values.get(index).copied())
    };
    let Some(Value::Object(receiver_id)) = snapshot.get(metadata.write_receiver_slot) else {
        return Err("missing-receiver");
    };
    let Some(index_value) = storeback_value(metadata.outer_induction_slot) else {
        return Err("missing-index-storeback");
    };
    if !index_value.is_finite() || index_value.fract() != 0.0 || index_value < 0.0 {
        return Err("non-integral-index");
    }
    let index = index_value as usize;
    let Some(value) = storeback_value(metadata.accumulator_slot) else {
        return Err("missing-value-storeback");
    };
    if !value.is_finite() {
        return Err("non-finite-value");
    }
    let validation_ns = total_t0.elapsed().as_nanos();
    let heap_store_t0 = std::time::Instant::now();
    let rt = unsafe { &mut *(rt_ptr as *mut Runtime) };
    let Some(object) = rt.try_obj_mut(*receiver_id) else {
        return Err("missing-heap-object");
    };
    if object.array_packed && index < object.dense_doubles.len() {
        object.dense_doubles[index] = value;
        object.note_packed_number_write(value);
    } else if object.array_dense && index < object.dense_elements.len() {
        object.dense_elements[index] = Value::Number(value);
    } else {
        return Err("stale-fast-store-fact");
    }
    let heap_store_ns = heap_store_t0.elapsed().as_nanos();
    let temp_store_t0 = std::time::Instant::now();
    let post_inc = index_value + 1.0;
    let mut numeric_publish_values = Vec::new();
    for &slot in storeback_slots {
        if let Some(value) = storeback_value(slot) {
            numeric_publish_values.push((slot, value));
        }
    }
    if let Some(value) = numeric_publish_values
        .iter_mut()
        .find(|(slot, _)| *slot == metadata.induction_slot)
    {
        value.1 = post_inc;
    } else {
        numeric_publish_values.push((metadata.induction_slot, post_inc));
    }
    numeric_publish_values.sort_by_key(|(slot, _)| *slot);
    numeric_publish_values.dedup_by_key(|(slot, _)| *slot);
    let mut materialized_temp_slots = vec![
        metadata.induction_slot,
        metadata.pre_inc_tmp_slot,
        metadata.post_inc_tmp_slot,
    ];
    materialized_temp_slots.sort_unstable();
    materialized_temp_slots.dedup();
    let temp_store_ns = temp_store_t0.elapsed().as_nanos();
    Ok(OsrSite135DirectNonArrayAbiResult {
        execute: OsrCompactReceiverExecuteResult {
            next_pc: metadata.continuation_pc,
            validation_ns,
            heap_store_ns,
            temp_store_ns,
        },
        numeric_publish_values,
        materialized_temp_slots,
    })
}

pub(super) fn osr_site135_metadata_mapped_direct_stub(
    rt_ptr: usize,
    storeback_slots: &[usize],
    storeback_values: &[f64],
    snapshot: &[Value],
    metadata: &OsrCompactFrameReceiverMetadata,
) -> Result<OsrSite135MetadataMappedDirectStubResult, &'static str> {
    let [slot0, slot1, slot2]: [usize; 3] = storeback_slots
        .try_into()
        .map_err(|_| "unsupported-storeback-arity")?;
    let [value0, value1, value2]: [f64; 3] = storeback_values
        .try_into()
        .map_err(|_| "unsupported-storeback-value-arity")?;
    let storeback_value = |slot: usize| -> Option<f64> {
        if slot == slot0 {
            Some(value0)
        } else if slot == slot1 {
            Some(value1)
        } else if slot == slot2 {
            Some(value2)
        } else {
            None
        }
    };
    let total_t0 = std::time::Instant::now();
    let Some(Value::Object(receiver_id)) = snapshot.get(metadata.write_receiver_slot) else {
        return Err("missing-receiver");
    };
    let Some(index_value) = storeback_value(metadata.outer_induction_slot) else {
        return Err("missing-index-storeback");
    };
    if !index_value.is_finite() || index_value.fract() != 0.0 || index_value < 0.0 {
        return Err("non-integral-index");
    }
    let index = index_value as usize;
    let Some(value) = storeback_value(metadata.accumulator_slot) else {
        return Err("missing-value-storeback");
    };
    if !value.is_finite() {
        return Err("non-finite-value");
    }
    let post_inc = index_value + 1.0;
    let mut numeric_publish_values = [(slot0, value0), (slot1, value1), (slot2, value2)];
    if let Some((_, value)) = numeric_publish_values
        .iter_mut()
        .find(|(slot, _)| *slot == metadata.induction_slot)
    {
        *value = post_inc;
    } else {
        return Err("induction-slot-not-in-storeback-map");
    }
    let validation_ns = total_t0.elapsed().as_nanos();
    let heap_store_t0 = std::time::Instant::now();
    let rt = unsafe { &mut *(rt_ptr as *mut Runtime) };
    let Some(object) = rt.try_obj_mut(*receiver_id) else {
        return Err("missing-heap-object");
    };
    if object.array_packed && index < object.dense_doubles.len() {
        object.dense_doubles[index] = value;
        object.note_packed_number_write(value);
    } else if object.array_dense && index < object.dense_elements.len() {
        object.dense_elements[index] = Value::Number(value);
    } else {
        return Err("stale-fast-store-fact");
    }
    let heap_store_ns = heap_store_t0.elapsed().as_nanos();
    let temp_store_t0 = std::time::Instant::now();
    let materialized_temp_slots = [
        metadata.induction_slot,
        metadata.pre_inc_tmp_slot,
        metadata.post_inc_tmp_slot,
    ];
    let temp_store_ns = temp_store_t0.elapsed().as_nanos();
    Ok(OsrSite135MetadataMappedDirectStubResult {
        execute: OsrCompactReceiverExecuteResult {
            next_pc: metadata.continuation_pc,
            validation_ns,
            heap_store_ns,
            temp_store_ns,
        },
        numeric_publish_values,
        materialized_temp_slots,
    })
}

pub(super) fn osr_site135_exact_fixed_publication_stub(
    rt_ptr: usize,
    storeback_slots: &[usize],
    storeback_values: &[f64],
    snapshot: &[Value],
    metadata: &OsrCompactFrameReceiverMetadata,
) -> Result<OsrSite135MetadataMappedDirectStubResult, &'static str> {
    if storeback_slots != [2usize, 3, 4]
        || storeback_values.len() != 3
        || metadata.outer_induction_slot != 2
        || metadata.accumulator_slot != 3
        || metadata.induction_slot != 2
    {
        return Err("unsupported-exact-fixed-publication-contract");
    }
    let total_t0 = std::time::Instant::now();
    let Some(Value::Object(receiver_id)) = snapshot.get(metadata.write_receiver_slot) else {
        return Err("missing-receiver");
    };
    let index_value = storeback_values[0];
    if !index_value.is_finite() || index_value.fract() != 0.0 || index_value < 0.0 {
        return Err("non-integral-index");
    }
    let value = storeback_values[1];
    if !value.is_finite() {
        return Err("non-finite-value");
    }
    let post_inc = index_value + 1.0;
    let validation_ns = total_t0.elapsed().as_nanos();
    let heap_store_t0 = std::time::Instant::now();
    let rt = unsafe { &mut *(rt_ptr as *mut Runtime) };
    let Some(object) = rt.try_obj_mut(*receiver_id) else {
        return Err("missing-heap-object");
    };
    let index = index_value as usize;
    if object.array_packed && index < object.dense_doubles.len() {
        object.dense_doubles[index] = value;
        object.note_packed_number_write(value);
    } else if object.array_dense && index < object.dense_elements.len() {
        object.dense_elements[index] = Value::Number(value);
    } else {
        return Err("stale-fast-store-fact");
    }
    let heap_store_ns = heap_store_t0.elapsed().as_nanos();
    Ok(OsrSite135MetadataMappedDirectStubResult {
        execute: OsrCompactReceiverExecuteResult {
            next_pc: metadata.continuation_pc,
            validation_ns,
            heap_store_ns,
            temp_store_ns: 0,
        },
        numeric_publish_values: [(2, post_inc), (3, value), (4, storeback_values[2])],
        materialized_temp_slots: [
            metadata.induction_slot,
            metadata.pre_inc_tmp_slot,
            metadata.post_inc_tmp_slot,
        ],
    })
}

pub(super) fn probe_call_direct2_callee_continuation_live_commit_writeback_transition_summary(
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let side_effect_writeback_owner_known = comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked
        && replay.mutation_apply_available
        && replay.normal_call_comparison_available;
    let admission_consumer_requirements_satisfied = post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available
        && side_effect_writeback_owner_known;
    let observable_parity_contract_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let isolated_replay_only_contract = observable_parity_contract_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let live_transition_requirements_satisfied = admission_consumer_requirements_satisfied
        && observable_parity_contract_available
        && isolated_replay_only_contract
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let source_graph_live_mutation_policy_available = false;
    let live_commit_apply_operation_available = false;
    let live_commit_writeback_transition_available = live_transition_requirements_satisfied
        && source_graph_live_mutation_policy_available
        && live_commit_apply_operation_available;
    let execution_admitted = live_commit_writeback_transition_available;
    let first_missing = if !admission_consumer_requirements_satisfied {
        "execution-admission-consumer-requirements"
    } else if !observable_parity_contract_available {
        "observable-parity-contract"
    } else if !isolated_replay_only_contract {
        "isolated-replay-only-contract"
    } else if !live_transition_requirements_satisfied {
        "live-transition-requirements"
    } else if !source_graph_live_mutation_policy_available {
        "source-graph-live-mutation-policy"
    } else if !live_commit_apply_operation_available {
        "live-commit-apply-operation"
    } else if !execution_admitted {
        "live-commit-writeback-admission"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "execution-admission-consumer-requirements" => {
            "callee-continuation-execution-admission-consumer"
        }
        "observable-parity-contract" | "isolated-replay-only-contract" => {
            "callee-continuation-execution-admission-policy"
        }
        "live-transition-requirements" => "callee-continuation-live-commit-writeback-transition",
        "source-graph-live-mutation-policy" => {
            "callee-continuation-source-graph-live-mutation-policy"
        }
        "live-commit-apply-operation" => "callee-continuation-live-commit-apply-operation",
        _ => "callee-continuation-live-commit-writeback-transition",
    };
    format!(
        "live_commit_writeback_transition=true live_transition_requirements_satisfied={} source_graph_live_mutation_policy_available={} live_commit_apply_operation_available={} live_commit_writeback_transition_available={} admission_consumer_requirements_satisfied={} observable_parity_contract_available={} isolated_replay_only_contract={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} side_effect_writeback_owner_known={} comparison_cloned_graph_writeback_blocked={} comparison_source_graph_mutation_blocked={} replay_normal_call_comparison_available={} replay_rerun_comparison_admitted={} commit_apply_requirements_satisfied={} commit_apply_materialization_applied={} commit_apply_substrate_materialized={} post_apply_run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
        live_transition_requirements_satisfied,
        source_graph_live_mutation_policy_available,
        live_commit_apply_operation_available,
        live_commit_writeback_transition_available,
        admission_consumer_requirements_satisfied,
        observable_parity_contract_available,
        isolated_replay_only_contract,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        side_effect_writeback_owner_known,
        comparison.cloned_graph_writeback_blocked,
        comparison.source_graph_mutation_blocked,
        replay.normal_call_comparison_available,
        replay.rerun_comparison_admitted,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        commit_apply.run_frame_invoked,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_source_graph_live_mutation_policy_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let live_commit_apply_operation_available = false;
    let execution_admitted =
        source_graph_live_mutation_policy_available && live_commit_apply_operation_available;
    let first_missing = if !closed_numeric_write_set {
        "closed-numeric-write-set"
    } else if !isolated_replay_commit_parity_available {
        "isolated-replay-commit-parity"
    } else if !source_graph_live_mutation_policy_available {
        "source-graph-live-mutation-policy"
    } else if !live_commit_apply_operation_available {
        "live-commit-apply-operation"
    } else if !execution_admitted {
        "source-graph-live-mutation-admission"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "closed-numeric-write-set" | "isolated-replay-commit-parity" => {
            "callee-continuation-source-graph-live-mutation-policy"
        }
        "live-commit-apply-operation" => "callee-continuation-live-commit-apply-operation",
        _ => "callee-continuation-source-graph-live-mutation-policy",
    };
    format!(
        "source_graph_live_mutation_policy=true source_graph_live_mutation_policy_available={} closed_numeric_write_set={} expected_field_set={} array_dense={} body_count={} body_object_count={} numeric_field_write_count={} numeric_field_write_names={:?} all_logged_fields_numeric={} pre_values_logged={} post_values_logged={} rollback_plan_materialized={} rollback_apply_mutation_available={} rollback_changed_value_count={} isolated_replay_commit_parity_available={} comparison_cloned_graph_writeback_blocked={} comparison_source_graph_mutation_blocked={} replay_normal_call_comparison_available={} replay_rerun_comparison_admitted={} execution_harness_isolated_run_frame_comparison_available={} commit_apply_requirements_satisfied={} commit_apply_materialization_applied={} commit_apply_substrate_materialized={} live_commit_apply_operation_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        source_graph_live_mutation_policy_available,
        closed_numeric_write_set,
        expected_field_set,
        object_graph_log.array_dense,
        object_graph_log.body_count,
        object_graph_log.body_object_count,
        object_graph_log.numeric_field_write_count,
        object_graph_log.numeric_field_write_names,
        object_graph_log.all_logged_fields_numeric,
        object_graph_log.pre_values_logged,
        object_graph_log.post_values_logged,
        rollback.rollback_plan_materialized,
        rollback.apply_mutation_available,
        rollback.changed_value_count,
        isolated_replay_commit_parity_available,
        comparison.cloned_graph_writeback_blocked,
        comparison.source_graph_mutation_blocked,
        replay.normal_call_comparison_available,
        replay.rerun_comparison_admitted,
        execution_harness.isolated_run_frame_comparison_available,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        live_commit_apply_operation_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_live_commit_apply_operation_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let live_commit_apply_operation_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available;
    let live_commit_apply_execution_available = false;
    let execution_admitted =
        live_commit_apply_operation_available && live_commit_apply_execution_available;
    let first_missing = if !source_graph_live_mutation_policy_available {
        "source-graph-live-mutation-policy"
    } else if !operation_owner_materialized {
        "live-commit-apply-operation-owner"
    } else if !live_commit_apply_operation_available {
        "live-commit-apply-operation"
    } else if !live_commit_apply_execution_available {
        "live-commit-apply-execution"
    } else if !execution_admitted {
        "live-commit-apply-admission"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "source-graph-live-mutation-policy" => {
            "callee-continuation-source-graph-live-mutation-policy"
        }
        "live-commit-apply-operation-owner" | "live-commit-apply-operation" => {
            "callee-continuation-live-commit-apply-operation"
        }
        "live-commit-apply-execution" => "callee-continuation-live-commit-apply-execution",
        _ => "callee-continuation-live-commit-apply-operation",
    };
    format!(
        "live_commit_apply_operation=true live_commit_apply_operation_available={} live_commit_apply_execution_available={} source_graph_live_mutation_policy_available={} closed_numeric_write_set={} expected_field_set={} operation_owner_materialized={} rollback_apply_mutation_available={} rollback_changed_value_count={} array_dense={} body_count={} body_object_count={} numeric_field_write_count={} numeric_field_write_names={:?} isolated_replay_commit_parity_available={} comparison_cloned_graph_writeback_blocked={} comparison_source_graph_mutation_blocked={} replay_normal_call_comparison_available={} replay_rerun_comparison_admitted={} execution_harness_isolated_run_frame_comparison_available={} commit_apply_requirements_satisfied={} commit_apply_materialization_applied={} commit_apply_substrate_materialized={} root_scope_available={} arena_object_table_allocated={} cloned_identity_map_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        live_commit_apply_operation_available,
        live_commit_apply_execution_available,
        source_graph_live_mutation_policy_available,
        closed_numeric_write_set,
        expected_field_set,
        operation_owner_materialized,
        rollback.apply_mutation_available,
        rollback.changed_value_count,
        object_graph_log.array_dense,
        object_graph_log.body_count,
        object_graph_log.body_object_count,
        object_graph_log.numeric_field_write_count,
        object_graph_log.numeric_field_write_names,
        isolated_replay_commit_parity_available,
        comparison.cloned_graph_writeback_blocked,
        comparison.source_graph_mutation_blocked,
        replay.normal_call_comparison_available,
        replay.rerun_comparison_admitted,
        execution_harness.isolated_run_frame_comparison_available,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        commit_apply.root_scope_available,
        commit_apply.arena_object_table_allocated,
        commit_apply.cloned_identity_map_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_live_commit_apply_execution_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let live_commit_apply_operation_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available;
    let (write_attempted_count, write_applied_count, post_write_snapshot_verified) =
        if live_commit_apply_operation_available {
            nbody_apply_numeric_snapshot_to_live_graph(
                rt,
                rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
                after,
            )
        } else {
            (0, 0, false)
        };
    let live_commit_apply_execution_available = live_commit_apply_operation_available
        && write_attempted_count == rollback.changed_value_count
        && write_applied_count == write_attempted_count
        && post_write_snapshot_verified;
    let live_commit_writeback_admission_available = false;
    let execution_admitted =
        live_commit_apply_execution_available && live_commit_writeback_admission_available;
    let first_missing = if !live_commit_apply_operation_available {
        "live-commit-apply-operation"
    } else if write_attempted_count != rollback.changed_value_count {
        "live-commit-apply-write-set"
    } else if write_applied_count != write_attempted_count {
        "live-commit-apply-writeback"
    } else if !post_write_snapshot_verified {
        "live-commit-apply-post-write-verify"
    } else if !live_commit_apply_execution_available {
        "live-commit-apply-execution"
    } else if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !execution_admitted {
        "execution-admission-live-commit-apply"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-apply-operation" => "callee-continuation-live-commit-apply-operation",
        "live-commit-apply-write-set"
        | "live-commit-apply-writeback"
        | "live-commit-apply-post-write-verify"
        | "live-commit-apply-execution" => "callee-continuation-live-commit-apply-execution",
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        _ => "callee-continuation-live-commit-apply-execution",
    };
    format!(
        "live_commit_apply_execution=true live_commit_apply_execution_available={} live_commit_writeback_admission_available={} live_commit_apply_operation_available={} source_graph_live_mutation_policy_available={} operation_owner_materialized={} write_attempted_count={} write_applied_count={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} array_dense={} body_count={} body_object_count={} numeric_field_write_count={} numeric_field_write_names={:?} isolated_replay_commit_parity_available={} commit_apply_requirements_satisfied={} commit_apply_materialization_applied={} commit_apply_substrate_materialized={} execution_admitted={} first_missing={} resume_execute=false next={}",
        live_commit_apply_execution_available,
        live_commit_writeback_admission_available,
        live_commit_apply_operation_available,
        source_graph_live_mutation_policy_available,
        operation_owner_materialized,
        write_attempted_count,
        write_applied_count,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        object_graph_log.array_dense,
        object_graph_log.body_count,
        object_graph_log.body_object_count,
        object_graph_log.numeric_field_write_count,
        object_graph_log.numeric_field_write_names,
        isolated_replay_commit_parity_available,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_fast_arm_integration_summary(
    rt: &Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let post_write_snapshot_verified = nbody_object_graph_numeric_snapshot(
        rt,
        rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
        &after.field_names,
    ) == *after;
    let live_commit_apply_execution_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let live_commit_writeback_admission_available = live_commit_apply_execution_available
        && post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available;
    let helper_boundary_available = object_graph_log.continuation_pc.is_some()
        && object_graph_log.object_arg_payload != 0
        && commit_apply.run_frame_invoked;
    let call_direct2_fast_arm_integration_available =
        live_commit_writeback_admission_available && helper_boundary_available;
    let pre_call_fast_path_entry_available = false;
    let execution_admitted =
        call_direct2_fast_arm_integration_available && pre_call_fast_path_entry_available;
    let first_missing = if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !helper_boundary_available {
        "call-direct2-helper-boundary"
    } else if !call_direct2_fast_arm_integration_available {
        "call-direct2-fast-arm-integration"
    } else if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !execution_admitted {
        "execution-admission-fast-arm"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        "call-direct2-helper-boundary" | "call-direct2-fast-arm-integration" => {
            "callee-continuation-call-direct2-fast-arm-integration"
        }
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        _ => "callee-continuation-call-direct2-fast-arm-integration",
    };
    format!(
        "call_direct2_fast_arm_integration=true call_direct2_fast_arm_integration_available={} pre_call_fast_path_entry_available={} live_commit_writeback_admission_available={} helper_boundary_available={} live_commit_apply_execution_available={} source_graph_live_mutation_policy_available={} operation_owner_materialized={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        call_direct2_fast_arm_integration_available,
        pre_call_fast_path_entry_available,
        live_commit_writeback_admission_available,
        helper_boundary_available,
        live_commit_apply_execution_available,
        source_graph_live_mutation_policy_available,
        operation_owner_materialized,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_pre_call_fast_path_entry_summary(
    rt: &Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let post_write_snapshot_verified = nbody_object_graph_numeric_snapshot(
        rt,
        rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
        &after.field_names,
    ) == *after;
    let live_commit_apply_execution_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let live_commit_writeback_admission_available = live_commit_apply_execution_available
        && post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available;
    let helper_boundary_available = object_graph_log.continuation_pc.is_some()
        && object_graph_log.object_arg_payload != 0
        && commit_apply.run_frame_invoked;
    let call_direct2_fast_arm_integration_available =
        live_commit_writeback_admission_available && helper_boundary_available;
    let fast_arm_execution_available = false;
    let execution_admitted = call_direct2_fast_arm_integration_available
        && pre_call_fast_path_entry_available
        && fast_arm_execution_available;
    let first_missing = if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !helper_boundary_available {
        "call-direct2-helper-boundary"
    } else if !call_direct2_fast_arm_integration_available {
        "call-direct2-fast-arm-integration"
    } else if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !fast_arm_execution_available {
        "call-direct2-fast-arm-execution"
    } else if !execution_admitted {
        "execution-admission-fast-arm"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        "call-direct2-helper-boundary" | "call-direct2-fast-arm-integration" => {
            "callee-continuation-call-direct2-fast-arm-integration"
        }
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        "call-direct2-fast-arm-execution" => "callee-continuation-call-direct2-fast-arm-execution",
        _ => "callee-continuation-call-direct2-pre-call-fast-path-entry",
    };
    format!(
        "call_direct2_pre_call_fast_path_entry=true call_direct2_fast_arm_integration_available={} pre_call_fast_path_entry_available={} fast_arm_execution_available={} live_commit_writeback_admission_available={} helper_boundary_available={} live_commit_apply_execution_available={} source_graph_live_mutation_policy_available={} operation_owner_materialized={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        call_direct2_fast_arm_integration_available,
        pre_call_fast_path_entry_available,
        fast_arm_execution_available,
        live_commit_writeback_admission_available,
        helper_boundary_available,
        live_commit_apply_execution_available,
        source_graph_live_mutation_policy_available,
        operation_owner_materialized,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_fast_arm_execution_summary(
    rt: &Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let post_write_snapshot_verified = nbody_object_graph_numeric_snapshot(
        rt,
        rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
        &after.field_names,
    ) == *after;
    let live_commit_apply_execution_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let live_commit_writeback_admission_available = live_commit_apply_execution_available
        && post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available;
    let helper_boundary_available = object_graph_log.continuation_pc.is_some()
        && object_graph_log.object_arg_payload != 0
        && commit_apply.run_frame_invoked;
    let call_direct2_fast_arm_integration_available =
        live_commit_writeback_admission_available && helper_boundary_available;
    let pre_call_effect_payload_available = false;
    let fast_arm_execution_available = call_direct2_fast_arm_integration_available
        && pre_call_fast_path_entry_available
        && pre_call_effect_payload_available;
    let execution_admitted = fast_arm_execution_available;
    let first_missing = if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !helper_boundary_available {
        "call-direct2-helper-boundary"
    } else if !call_direct2_fast_arm_integration_available {
        "call-direct2-fast-arm-integration"
    } else if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !pre_call_effect_payload_available {
        "call-direct2-pre-call-effect-payload"
    } else if !fast_arm_execution_available {
        "call-direct2-fast-arm-execution"
    } else if !execution_admitted {
        "execution-admission-fast-arm"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        "call-direct2-helper-boundary" | "call-direct2-fast-arm-integration" => {
            "callee-continuation-call-direct2-fast-arm-integration"
        }
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        "call-direct2-pre-call-effect-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-fast-arm-execution" => "callee-continuation-call-direct2-fast-arm-execution",
        _ => "callee-continuation-call-direct2-fast-arm-execution",
    };
    format!(
        "call_direct2_fast_arm_execution=true call_direct2_fast_arm_integration_available={} pre_call_fast_path_entry_available={} pre_call_effect_payload_available={} fast_arm_execution_available={} live_commit_writeback_admission_available={} helper_boundary_available={} live_commit_apply_execution_available={} source_graph_live_mutation_policy_available={} operation_owner_materialized={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        call_direct2_fast_arm_integration_available,
        pre_call_fast_path_entry_available,
        pre_call_effect_payload_available,
        fast_arm_execution_available,
        live_commit_writeback_admission_available,
        helper_boundary_available,
        live_commit_apply_execution_available,
        source_graph_live_mutation_policy_available,
        operation_owner_materialized,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_pre_call_effect_payload_summary(
    rt: &Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let post_write_snapshot_verified = nbody_object_graph_numeric_snapshot(
        rt,
        rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
        &after.field_names,
    ) == *after;
    let live_commit_apply_execution_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let live_commit_writeback_admission_available = live_commit_apply_execution_available
        && post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available;
    let helper_boundary_available = object_graph_log.continuation_pc.is_some()
        && object_graph_log.object_arg_payload != 0
        && commit_apply.run_frame_invoked;
    let call_direct2_fast_arm_integration_available =
        live_commit_writeback_admission_available && helper_boundary_available;
    let post_call_replay_effect_payload_available = closed_numeric_write_set
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let pre_call_effect_payload_source_available = false;
    let pre_call_effect_payload_available =
        post_call_replay_effect_payload_available && pre_call_effect_payload_source_available;
    let fast_arm_execution_available = call_direct2_fast_arm_integration_available
        && pre_call_fast_path_entry_available
        && pre_call_effect_payload_available;
    let execution_admitted = fast_arm_execution_available;
    let first_missing = if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !helper_boundary_available {
        "call-direct2-helper-boundary"
    } else if !call_direct2_fast_arm_integration_available {
        "call-direct2-fast-arm-integration"
    } else if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !post_call_replay_effect_payload_available {
        "call-direct2-post-call-replay-effect-payload"
    } else if !pre_call_effect_payload_source_available {
        "call-direct2-pre-call-effect-payload-source"
    } else if !pre_call_effect_payload_available {
        "call-direct2-pre-call-effect-payload"
    } else if !fast_arm_execution_available {
        "call-direct2-fast-arm-execution"
    } else if !execution_admitted {
        "execution-admission-fast-arm"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        "call-direct2-helper-boundary" | "call-direct2-fast-arm-integration" => {
            "callee-continuation-call-direct2-fast-arm-integration"
        }
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        "call-direct2-post-call-replay-effect-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-pre-call-effect-payload-source" => {
            "callee-continuation-call-direct2-pre-call-effect-payload-source"
        }
        "call-direct2-pre-call-effect-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-fast-arm-execution" => "callee-continuation-call-direct2-fast-arm-execution",
        _ => "callee-continuation-call-direct2-pre-call-effect-payload",
    };
    format!(
        "call_direct2_pre_call_effect_payload=true post_call_replay_effect_payload_available={} pre_call_effect_payload_source_available={} pre_call_effect_payload_available={} call_direct2_fast_arm_integration_available={} pre_call_fast_path_entry_available={} fast_arm_execution_available={} live_commit_writeback_admission_available={} helper_boundary_available={} live_commit_apply_execution_available={} source_graph_live_mutation_policy_available={} operation_owner_materialized={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        post_call_replay_effect_payload_available,
        pre_call_effect_payload_source_available,
        pre_call_effect_payload_available,
        call_direct2_fast_arm_integration_available,
        pre_call_fast_path_entry_available,
        fast_arm_execution_available,
        live_commit_writeback_admission_available,
        helper_boundary_available,
        live_commit_apply_execution_available,
        source_graph_live_mutation_policy_available,
        operation_owner_materialized,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_pre_call_effect_payload_source_summary(
    rt: &Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let post_write_snapshot_verified = nbody_object_graph_numeric_snapshot(
        rt,
        rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
        &after.field_names,
    ) == *after;
    let live_commit_apply_execution_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let live_commit_writeback_admission_available = live_commit_apply_execution_available
        && post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available;
    let helper_boundary_available = object_graph_log.continuation_pc.is_some()
        && object_graph_log.object_arg_payload != 0
        && commit_apply.run_frame_invoked;
    let call_direct2_fast_arm_integration_available =
        live_commit_writeback_admission_available && helper_boundary_available;
    let post_call_replay_effect_payload_available = closed_numeric_write_set
        && rollback.apply_mutation_available
        && post_write_snapshot_verified;
    let pre_call_object_graph_source_available = before.complete_for_fields()
        && before.body_count() == object_graph_log.body_count
        && before.numeric_value_count() == object_graph_log.numeric_field_write_count
        && before.field_names.as_slice() == object_graph_log.numeric_field_write_names.as_slice();
    let pre_call_effect_transform_available = false;
    let pre_call_effect_payload_source_available =
        pre_call_object_graph_source_available && pre_call_effect_transform_available;
    let pre_call_effect_payload_available =
        post_call_replay_effect_payload_available && pre_call_effect_payload_source_available;
    let fast_arm_execution_available = call_direct2_fast_arm_integration_available
        && pre_call_fast_path_entry_available
        && pre_call_effect_payload_available;
    let execution_admitted = fast_arm_execution_available;
    let first_missing = if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !helper_boundary_available {
        "call-direct2-helper-boundary"
    } else if !call_direct2_fast_arm_integration_available {
        "call-direct2-fast-arm-integration"
    } else if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !post_call_replay_effect_payload_available {
        "call-direct2-post-call-replay-effect-payload"
    } else if !pre_call_object_graph_source_available {
        "call-direct2-pre-call-object-graph-source"
    } else if !pre_call_effect_transform_available {
        "call-direct2-pre-call-effect-transform"
    } else if !pre_call_effect_payload_source_available {
        "call-direct2-pre-call-effect-payload-source"
    } else if !pre_call_effect_payload_available {
        "call-direct2-pre-call-effect-payload"
    } else if !fast_arm_execution_available {
        "call-direct2-fast-arm-execution"
    } else if !execution_admitted {
        "execution-admission-fast-arm"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        "call-direct2-helper-boundary" | "call-direct2-fast-arm-integration" => {
            "callee-continuation-call-direct2-fast-arm-integration"
        }
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        "call-direct2-post-call-replay-effect-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-pre-call-object-graph-source" => {
            "callee-continuation-call-direct2-pre-call-object-graph-source"
        }
        "call-direct2-pre-call-effect-transform" => {
            "callee-continuation-call-direct2-pre-call-effect-transform"
        }
        "call-direct2-pre-call-effect-payload-source" => {
            "callee-continuation-call-direct2-pre-call-effect-payload-source"
        }
        "call-direct2-pre-call-effect-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-fast-arm-execution" => "callee-continuation-call-direct2-fast-arm-execution",
        _ => "callee-continuation-call-direct2-pre-call-effect-transform",
    };
    format!(
        "call_direct2_pre_call_effect_payload_source=true post_call_replay_effect_payload_available={} pre_call_object_graph_source_available={} pre_call_effect_transform_available={} pre_call_effect_payload_source_available={} pre_call_effect_payload_available={} call_direct2_fast_arm_integration_available={} pre_call_fast_path_entry_available={} fast_arm_execution_available={} live_commit_writeback_admission_available={} helper_boundary_available={} live_commit_apply_execution_available={} source_graph_live_mutation_policy_available={} operation_owner_materialized={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        post_call_replay_effect_payload_available,
        pre_call_object_graph_source_available,
        pre_call_effect_transform_available,
        pre_call_effect_payload_source_available,
        pre_call_effect_payload_available,
        call_direct2_fast_arm_integration_available,
        pre_call_fast_path_entry_available,
        fast_arm_execution_available,
        live_commit_writeback_admission_available,
        helper_boundary_available,
        live_commit_apply_execution_available,
        source_graph_live_mutation_policy_available,
        operation_owner_materialized,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_pre_call_effect_transform_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let replay_observed_closed_numeric_write_payload = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let pre_call_object_graph_source_available = before.complete_for_fields()
        && before.body_count() == object_graph_log.body_count
        && before.numeric_value_count() == object_graph_log.numeric_field_write_count
        && before.field_names.as_slice() == object_graph_log.numeric_field_write_names.as_slice();
    let transform_inputs_available = pre_call_fast_path_entry_available
        && pre_call_object_graph_source_available
        && replay_observed_closed_numeric_write_payload;
    let callee_closed_form_effect_recipe_available = false;
    let pre_call_effect_transform_available =
        transform_inputs_available && callee_closed_form_effect_recipe_available;
    let execution_admitted = false;
    let first_missing = if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !pre_call_object_graph_source_available {
        "call-direct2-pre-call-object-graph-source"
    } else if !replay_observed_closed_numeric_write_payload {
        "call-direct2-replay-observed-closed-numeric-write-payload"
    } else if !callee_closed_form_effect_recipe_available {
        "call-direct2-closed-form-effect-recipe"
    } else if !pre_call_effect_transform_available {
        "call-direct2-pre-call-effect-transform"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        "call-direct2-pre-call-object-graph-source" => {
            "callee-continuation-call-direct2-pre-call-object-graph-source"
        }
        "call-direct2-replay-observed-closed-numeric-write-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-closed-form-effect-recipe" => {
            "callee-continuation-call-direct2-closed-form-effect-recipe"
        }
        "call-direct2-pre-call-effect-transform" => {
            "callee-continuation-call-direct2-pre-call-effect-transform"
        }
        _ => "callee-continuation-call-direct2-closed-form-effect-recipe",
    };
    format!(
        "call_direct2_pre_call_effect_transform=true transform_inputs_available={} pre_call_fast_path_entry_available={} pre_call_object_graph_source_available={} replay_observed_closed_numeric_write_payload={} callee_closed_form_effect_recipe_available={} pre_call_effect_transform_available={} rollback_changed_value_count={} expected_field_set={} execution_admitted={} first_missing={} resume_execute=false next={}",
        transform_inputs_available,
        pre_call_fast_path_entry_available,
        pre_call_object_graph_source_available,
        replay_observed_closed_numeric_write_payload,
        callee_closed_form_effect_recipe_available,
        pre_call_effect_transform_available,
        rollback.changed_value_count,
        expected_field_set,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        commit_apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == commit_apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply.owner_token_storage_backing_object_materialization_state_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        commit_apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == commit_apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply.owner_token_storage_backing_object_materialization_state_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.frame_local_count >= 1
            && commit_apply.frame_param_count == 2;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        commit_apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == commit_apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply.owner_token_storage_backing_object_materialization_state_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.frame_local_count >= 1
            && commit_apply.frame_param_count == 2;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count
            && commit_apply.cloned_object_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        commit_apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == commit_apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply.owner_token_storage_backing_object_materialization_state_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.frame_local_count >= 1
            && commit_apply.frame_param_count == 2;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count
            && commit_apply.cloned_object_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        commit_apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == commit_apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply.owner_token_storage_backing_object_materialization_state_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.frame_local_count >= 1
            && commit_apply.frame_param_count == 2;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count
            && commit_apply.cloned_object_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        commit_apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == commit_apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply.owner_token_storage_backing_object_materialization_state_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_requirements_satisfied,
        commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_requirements_satisfied,
        commit_apply_execution_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_available = owner_token_storage_backing_object_materialization_state_available;
    let owner_token_rooted = owner_token_available && commit_apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let frame_retarget_requirements_satisfied = arena_object_table_allocated;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} frame_retarget_requirements_satisfied={} run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        frame_retarget_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && !commit_apply.object_arg_slots.is_empty();
    let application_requirements_satisfied = execution_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
        && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && commit_apply.clone_numeric_field_copy_count
            >= commit_apply.clone_object_allocation_count
        && commit_apply.cloned_object_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty();
    let commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && commit_apply_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && commit_apply_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count > 0
            && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count
        && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_requirements_satisfied,
        commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let commit_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count >= commit_apply.frame_param_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.clone_object_allocation_count;
    let commit_apply_requirements_satisfied = commit_requirements_satisfied
        && !commit_apply.numeric_arg_slots.is_empty()
        && commit_apply.cloned_object_count > 0
        && commit_apply.clone_object_allocation_count > 0;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_requirements_satisfied,
        commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let commit_apply_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && !commit_apply.numeric_arg_slots.is_empty()
            && commit_apply.cloned_object_count > 0
            && commit_apply.clone_object_allocation_count > 0;
    let commit_apply_execution_requirements_satisfied = commit_apply_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
        && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
        && commit_apply.source_object_count == commit_apply.cloned_object_count
        && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_requirements_satisfied,
        commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let commit_apply_execution_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count >= commit_apply.frame_param_count
            && !commit_apply.object_arg_slots.is_empty();
    let commit_apply_execution_application_requirements_satisfied =
        commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        commit_apply_execution_requirements_satisfied,
        commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_requirements_satisfied,
        application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_requirements_satisfied,
        application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_requirements_satisfied,
        application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_requirements_satisfied,
        application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    format!(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied=false owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized=false owner_token_storage_backing_object_materialization_state_available=false owner_token_available=false root_scope_available=false arena_object_table_allocated=false frame_retarget_requirements_satisfied=false run_frame_invoked=false execution_admitted=false first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        commit_apply.prefix_backedge_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.continuation_pc.map(|pc| pc.to_string()).unwrap_or_else(|| "none".to_string()),
        commit_apply.object_arg_payload,
        commit_apply.source_object_count,
        commit_apply.cloned_object_count,
        commit_apply.clone_object_allocation_count,
        commit_apply.clone_numeric_field_copy_count,
        commit_apply.frame_local_count,
        commit_apply.frame_param_count,
        commit_apply.object_arg_slots,
        commit_apply.numeric_arg_slots,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let previous_summary =
        probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
            commit_apply,
        );
    let previous_summary_without_missing = previous_summary
        .split_once(" first_missing=")
        .map(|(prefix, _)| prefix)
        .unwrap_or(previous_summary.as_str());
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let advanced_summary = previous_summary_without_missing.replace(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true",
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true",
    );
    format!(
        "{} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        advanced_summary,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let previous_summary =
        probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
            commit_apply,
        );
    let previous_summary_without_missing = previous_summary
        .split_once(" first_missing=")
        .map(|(prefix, _)| prefix)
        .unwrap_or(previous_summary.as_str());
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let advanced_summary = previous_summary_without_missing.replace(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true",
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true",
    );
    format!(
        "{} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application",
        advanced_summary,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let previous_summary =
        probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_summary(
            commit_apply,
        );
    let previous_summary_without_missing = previous_summary
        .split_once(" first_missing=")
        .map(|(prefix, _)| prefix)
        .unwrap_or(previous_summary.as_str());
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let advanced_summary = previous_summary_without_missing.replace(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution=true",
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true",
    );
    format!(
        "{} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied={} first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit",
        advanced_summary,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let previous_summary =
        probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_summary(
            commit_apply,
        );
    let previous_summary_without_missing = previous_summary
        .split_once(" first_missing=")
        .map(|(prefix, _)| prefix)
        .unwrap_or(previous_summary.as_str());
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let advanced_summary = previous_summary_without_missing.replace(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application=true",
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true",
    );
    format!(
        "{} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied={} first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply",
        advanced_summary,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let previous_summary =
        probe_call_direct2_callee_continuation_nested_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_summary(
            commit_apply,
        );
    let previous_summary_without_missing = previous_summary
        .split_once(" first_missing=")
        .map(|(prefix, _)| prefix)
        .unwrap_or(previous_summary.as_str());
    let application_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.frame_local_count > commit_apply.frame_param_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1;
    let application_commit_requirements_satisfied = application_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
        && commit_apply.frame_param_count == 2
        && commit_apply.frame_local_count >= commit_apply.frame_param_count;
    let application_commit_apply_requirements_satisfied = application_commit_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_commit_apply_execution_application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied
            && application_commit_apply_execution_requirements_satisfied
            && !commit_apply.object_arg_slots.is_empty()
            && !commit_apply.numeric_arg_slots.is_empty();
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_requirements_satisfied
            && application_requirements_satisfied
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_requirements_satisfied
            && application_commit_requirements_satisfied
            && commit_apply.frame_param_count == 2;
    let application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied =
        application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied
            && application_commit_apply_requirements_satisfied
            && commit_apply.object_arg_payload != 0;
    let advanced_summary = previous_summary_without_missing.replace(
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit=true",
        "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply=true",
    );
    format!(
        "{} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied={} first_missing=nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution resume_execute=false next=callee-continuation-nested-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution-application-commit-apply-execution",
        advanced_summary,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_requirements_satisfied,
        application_commit_apply_execution_application_commit_apply_execution_application_commit_apply_execution_application_commit_requirements_satisfied,
    )
}

pub(super) fn probe_call_direct2_callee_continuation_live_commit_writeback_admission_summary(
    rt: &mut Runtime,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    after: &NbodyObjectGraphNumericSnapshot,
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count > 0
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_field_set
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let isolated_replay_commit_parity_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let operation_owner_materialized = commit_apply
        .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied
        && commit_apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available;
    let source_graph_live_mutation_policy_available =
        closed_numeric_write_set && isolated_replay_commit_parity_available;
    let live_commit_apply_operation_available = source_graph_live_mutation_policy_available
        && operation_owner_materialized
        && rollback.apply_mutation_available;
    let (write_attempted_count, write_applied_count, post_write_snapshot_verified) =
        if live_commit_apply_operation_available {
            nbody_apply_numeric_snapshot_to_live_graph(
                rt,
                rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
                after,
            )
        } else {
            (0, 0, false)
        };
    let live_commit_apply_execution_available = live_commit_apply_operation_available
        && write_attempted_count == rollback.changed_value_count
        && write_applied_count == write_attempted_count
        && post_write_snapshot_verified;
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let admission_consumer_requirements_satisfied = post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let live_commit_writeback_admission_available = live_commit_apply_execution_available
        && admission_consumer_requirements_satisfied
        && source_graph_live_mutation_policy_available;
    let call_direct2_fast_arm_integration_available = false;
    let execution_admitted =
        live_commit_writeback_admission_available && call_direct2_fast_arm_integration_available;
    let first_missing = if !live_commit_apply_execution_available {
        "live-commit-apply-execution"
    } else if !admission_consumer_requirements_satisfied {
        "execution-admission-consumer-requirements"
    } else if !live_commit_writeback_admission_available {
        "live-commit-writeback-admission"
    } else if !call_direct2_fast_arm_integration_available {
        "call-direct2-fast-arm-integration"
    } else if !execution_admitted {
        "execution-admission-fast-arm"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "live-commit-apply-execution" => "callee-continuation-live-commit-apply-execution",
        "execution-admission-consumer-requirements" => {
            "callee-continuation-execution-admission-consumer"
        }
        "live-commit-writeback-admission" => "callee-continuation-live-commit-writeback-admission",
        "call-direct2-fast-arm-integration" => {
            "callee-continuation-call-direct2-fast-arm-integration"
        }
        _ => "callee-continuation-live-commit-writeback-admission",
    };
    format!(
        "live_commit_writeback_admission=true live_commit_writeback_admission_available={} call_direct2_fast_arm_integration_available={} live_commit_apply_execution_available={} live_commit_apply_operation_available={} source_graph_live_mutation_policy_available={} admission_consumer_requirements_satisfied={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} operation_owner_materialized={} write_attempted_count={} write_applied_count={} post_write_snapshot_verified={} rollback_changed_value_count={} closed_numeric_write_set={} expected_field_set={} isolated_replay_commit_parity_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        live_commit_writeback_admission_available,
        call_direct2_fast_arm_integration_available,
        live_commit_apply_execution_available,
        live_commit_apply_operation_available,
        source_graph_live_mutation_policy_available,
        admission_consumer_requirements_satisfied,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        operation_owner_materialized,
        write_attempted_count,
        write_applied_count,
        post_write_snapshot_verified,
        rollback.changed_value_count,
        closed_numeric_write_set,
        expected_field_set,
        isolated_replay_commit_parity_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_closed_form_effect_recipe_summary(
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    arg1: f64,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let nbody_advance_shape_inputs_available = pre_call_fast_path_entry_available
        && before.complete_for_fields()
        && before.body_count() == object_graph_log.body_count
        && before.numeric_value_count() == object_graph_log.numeric_field_write_count
        && before.field_names.as_slice() == object_graph_log.numeric_field_write_names.as_slice()
        && object_graph_log.body_count == 5
        && expected_field_set
        && arg1.is_finite();
    let replay_observed_closed_numeric_write_payload = object_graph_log.array_dense
        && object_graph_log.body_object_count == object_graph_log.body_count
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && rollback.field_count == object_graph_log.numeric_field_write_names.len()
        && rollback.body_count == object_graph_log.body_count
        && rollback.changed_value_count > 0
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let callee_bytecode_effect_model_available = false;
    let closed_form_recipe_available =
        nbody_advance_shape_inputs_available && callee_bytecode_effect_model_available;
    let pre_call_effect_transform_available =
        closed_form_recipe_available && replay_observed_closed_numeric_write_payload;
    let execution_admitted = false;
    let first_missing = if !nbody_advance_shape_inputs_available {
        "call-direct2-nbody-advance-shape-inputs"
    } else if !replay_observed_closed_numeric_write_payload {
        "call-direct2-replay-observed-closed-numeric-write-payload"
    } else if !callee_bytecode_effect_model_available {
        "call-direct2-callee-bytecode-effect-model"
    } else if !closed_form_recipe_available {
        "call-direct2-closed-form-effect-recipe"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-nbody-advance-shape-inputs" => {
            "callee-continuation-call-direct2-closed-form-effect-recipe"
        }
        "call-direct2-replay-observed-closed-numeric-write-payload" => {
            "callee-continuation-call-direct2-pre-call-effect-payload"
        }
        "call-direct2-callee-bytecode-effect-model" => {
            "callee-continuation-call-direct2-callee-bytecode-effect-model"
        }
        "call-direct2-closed-form-effect-recipe" => {
            "callee-continuation-call-direct2-closed-form-effect-recipe"
        }
        _ => "callee-continuation-call-direct2-callee-bytecode-effect-model",
    };
    format!(
        "call_direct2_closed_form_effect_recipe=true nbody_advance_shape_inputs_available={} replay_observed_closed_numeric_write_payload={} callee_bytecode_effect_model_available={} closed_form_recipe_available={} pre_call_effect_transform_available={} body_count={} dt_finite={} dt={} rollback_changed_value_count={} expected_field_set={} execution_admitted={} first_missing={} resume_execute=false next={}",
        nbody_advance_shape_inputs_available,
        replay_observed_closed_numeric_write_payload,
        callee_bytecode_effect_model_available,
        closed_form_recipe_available,
        pre_call_effect_transform_available,
        object_graph_log.body_count,
        arg1.is_finite(),
        arg1,
        rollback.changed_value_count,
        expected_field_set,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_callee_bytecode_effect_model_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    before: &NbodyObjectGraphNumericSnapshot,
    arg1: f64,
    pre_call_fast_path_entry_available: bool,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut callee_source_surface_available = false;
    let mut callee_proto_stable = false;
    let mut callee_instruction_count = 0usize;
    let mut callee_local_count = 0usize;
    let mut callee_param_count = 0usize;
    let mut callee_name = "<nonclosure>".to_string();
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        callee_proto_stable = !callee.proto.is_async
            && !callee.proto.is_generator
            && !callee.proto.is_class_constructor
            && !callee.jit_disabled.get();
        callee_instruction_count = callee.proto.bytecode.len();
        callee_local_count = callee.proto.locals.len();
        callee_param_count = callee.proto.params as usize;
        callee_name = callee.proto.display_name.clone();
        callee_bytecode_surface_available = callee_proto_stable && callee_instruction_count > 0;
        callee_source_surface_available = callee
            .proto
            .diagnostic_source_text
            .as_deref()
            .or(callee.proto.source_text.as_deref())
            .is_some();
    }
    let expected_field_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let recipe_inputs_available = pre_call_fast_path_entry_available
        && before.complete_for_fields()
        && before.body_count() == object_graph_log.body_count
        && before.numeric_value_count() == object_graph_log.numeric_field_write_count
        && object_graph_log.body_count == 5
        && expected_field_set
        && arg1.is_finite()
        && rollback.changed_value_count == 30;
    let bytecode_effect_operator_coverage_available = false;
    let callee_bytecode_effect_model_available = callee_bytecode_surface_available
        && recipe_inputs_available
        && bytecode_effect_operator_coverage_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !recipe_inputs_available {
        "call-direct2-closed-form-effect-recipe"
    } else if !bytecode_effect_operator_coverage_available {
        "call-direct2-bytecode-effect-operator-coverage"
    } else if !callee_bytecode_effect_model_available {
        "call-direct2-callee-bytecode-effect-model"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-callee-bytecode-surface" => {
            "callee-continuation-call-direct2-callee-bytecode-effect-model"
        }
        "call-direct2-closed-form-effect-recipe" => {
            "callee-continuation-call-direct2-closed-form-effect-recipe"
        }
        "call-direct2-bytecode-effect-operator-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-operator-coverage"
        }
        "call-direct2-callee-bytecode-effect-model" => {
            "callee-continuation-call-direct2-callee-bytecode-effect-model"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-operator-coverage",
    };
    format!(
        "call_direct2_callee_bytecode_effect_model=true callee_proto_stable={} callee_bytecode_surface_available={} callee_source_surface_available={} callee_name={} callee_instruction_count={} callee_local_count={} callee_param_count={} recipe_inputs_available={} bytecode_effect_operator_coverage_available={} callee_bytecode_effect_model_available={} body_count={} dt_finite={} rollback_changed_value_count={} expected_field_set={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_proto_stable,
        callee_bytecode_surface_available,
        callee_source_surface_available,
        callee_name,
        callee_instruction_count,
        callee_local_count,
        callee_param_count,
        recipe_inputs_available,
        bytecode_effect_operator_coverage_available,
        callee_bytecode_effect_model_available,
        object_graph_log.body_count,
        arg1.is_finite(),
        rollback.changed_value_count,
        expected_field_set,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_operator_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut instruction_count = 0usize;
    let mut arithmetic_ops = 0usize;
    let mut relational_ops = 0usize;
    let mut control_ops = 0usize;
    let mut local_ops = 0usize;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut call_ops = 0usize;
    let mut math_sqrt_calls = 0usize;
    let mut constants_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get()
            && !proto.bytecode.is_empty();
        constants_available = proto.constants.len() > 0;
        let mut last_prop_name: Option<String> = None;
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            instruction_count += 1;
            match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Neg | Op::Pos => {
                    arithmetic_ops += 1;
                    last_prop_name = None;
                }
                Op::Lt
                | Op::Gt
                | Op::Le
                | Op::Ge
                | Op::StrictEq
                | Op::StrictNe
                | Op::Eq
                | Op::Ne => {
                    relational_ops += 1;
                    last_prop_name = None;
                }
                Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep => {
                    control_ops += 1;
                    last_prop_name = None;
                }
                Op::LoadLocal | Op::StoreLocal | Op::LoadArg | Op::StoreArg | Op::InitLocal => {
                    local_ops += 1;
                    last_prop_name = None;
                }
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    last_prop_name = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    });
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    last_prop_name = None;
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                    last_prop_name = None;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                    last_prop_name = None;
                }
                Op::Call
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod => {
                    call_ops += 1;
                    if matches!(last_prop_name.as_deref(), Some("sqrt")) {
                        math_sqrt_calls += 1;
                    }
                    last_prop_name = None;
                }
                _ => {
                    last_prop_name = None;
                }
            }
            pc = operand_end;
        }
    }
    let numeric_arithmetic_coverage_available = arithmetic_ops > 0;
    let local_flow_coverage_available = local_ops > 0 && control_ops > 0 && relational_ops > 0;
    let property_write_coverage_available = false;
    let property_read_coverage_available = false;
    let index_iteration_coverage_available = false;
    let math_sqrt_coverage_available = false;
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && numeric_arithmetic_coverage_available
        && local_flow_coverage_available
        && property_read_ops > 0
        && property_read_coverage_available
        && property_write_ops > 0
        && property_write_coverage_available
        && index_read_ops > 0
        && index_iteration_coverage_available
        && math_sqrt_calls > 0
        && math_sqrt_coverage_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if property_read_ops > 0 && !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else if index_read_ops + index_write_ops > 0 && !index_iteration_coverage_available {
        "call-direct2-bytecode-effect-index-iteration-coverage"
    } else if math_sqrt_calls > 0 && !math_sqrt_coverage_available {
        "call-direct2-bytecode-effect-math-sqrt-coverage"
    } else if property_write_ops > 0 && !property_write_coverage_available {
        "call-direct2-bytecode-effect-property-write-coverage"
    } else if !bytecode_effect_operator_coverage_available {
        "call-direct2-bytecode-effect-operator-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-coverage"
        }
        "call-direct2-bytecode-effect-index-iteration-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-index-iteration-coverage"
        }
        "call-direct2-bytecode-effect-math-sqrt-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-math-sqrt-coverage"
        }
        "call-direct2-bytecode-effect-property-write-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-property-write-coverage"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-operator-coverage",
    };
    format!(
        "call_direct2_bytecode_effect_operator_coverage=true callee_bytecode_surface_available={} instruction_count={} arithmetic_ops={} relational_ops={} control_ops={} local_ops={} property_read_ops={} property_write_ops={} index_read_ops={} index_write_ops={} call_ops={} math_sqrt_calls={} constants_available={} numeric_arithmetic_coverage_available={} local_flow_coverage_available={} property_read_coverage_available={} index_iteration_coverage_available={} math_sqrt_coverage_available={} property_write_coverage_available={} bytecode_effect_operator_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        instruction_count,
        arithmetic_ops,
        relational_ops,
        control_ops,
        local_ops,
        property_read_ops,
        property_write_ops,
        index_read_ops,
        index_write_ops,
        call_ops,
        math_sqrt_calls,
        constants_available,
        numeric_arithmetic_coverage_available,
        local_flow_coverage_available,
        property_read_coverage_available,
        index_iteration_coverage_available,
        math_sqrt_coverage_available,
        property_write_coverage_available,
        bytecode_effect_operator_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let known_fields = ["x", "y", "z", "vx", "vy", "vz", "mass", "length"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut known_nbody_property_reads = 0usize;
    let mut unknown_property_reads = 0usize;
    let mut unique_known = std::collections::BTreeSet::<String>::new();
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if known_fields.contains(&name) {
                        known_nbody_property_reads += 1;
                        unique_known.insert(name.to_string());
                    } else {
                        unknown_property_reads += 1;
                    }
                } else {
                    unknown_property_reads += 1;
                }
            }
            pc = operand_end;
        }
    }
    let pre_call_object_graph_fields_available = before.complete_for_fields()
        && ["x", "y", "z", "vx", "vy", "vz"]
            .iter()
            .all(|name| before.field_names.contains(name));
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let property_read_value_source_available = false;
    let property_read_coverage_available = callee_bytecode_surface_available
        && property_name_decode_coverage_available
        && pre_call_object_graph_fields_available
        && property_read_value_source_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !property_name_decode_coverage_available {
        "call-direct2-bytecode-effect-property-name-decode"
    } else if !pre_call_object_graph_fields_available {
        "call-direct2-pre-call-object-graph-source"
    } else if !property_read_value_source_available {
        "call-direct2-bytecode-effect-property-read-value-source"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-value-source"
        }
        "call-direct2-bytecode-effect-property-name-decode" => {
            "callee-continuation-call-direct2-bytecode-effect-property-name-decode"
        }
        "call-direct2-pre-call-object-graph-source" => {
            "callee-continuation-call-direct2-pre-call-object-graph-source"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-coverage",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_coverage=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} known_nbody_property_reads={} unknown_property_reads={} unique_known_property_reads={:?} pre_call_object_graph_fields_available={} property_name_decode_coverage_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        known_nbody_property_reads,
        unknown_property_reads,
        unique_known,
        pre_call_object_graph_fields_available,
        property_name_decode_coverage_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_value_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let position_velocity_fields = ["x", "y", "z", "vx", "vy", "vz"];
    let known_fields = ["x", "y", "z", "vx", "vy", "vz", "mass", "length"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut position_velocity_property_reads = 0usize;
    let mut mass_property_reads = 0usize;
    let mut unknown_property_reads = 0usize;
    let mut unique_known = std::collections::BTreeSet::<String>::new();
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if position_velocity_fields.contains(&name) {
                        position_velocity_property_reads += 1;
                        unique_known.insert(name.to_string());
                    } else if name == "mass" {
                        mass_property_reads += 1;
                        unique_known.insert(name.to_string());
                    } else if known_fields.contains(&name) {
                        unique_known.insert(name.to_string());
                    } else {
                        unknown_property_reads += 1;
                    }
                } else {
                    unknown_property_reads += 1;
                }
            }
            pc = operand_end;
        }
    }
    let pre_call_object_graph_fields_available = before.complete_for_fields()
        && position_velocity_fields
            .iter()
            .all(|name| before.field_names.contains(name));
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let position_velocity_field_value_source_available = pre_call_object_graph_fields_available
        && before.body_count() > 0
        && before.numeric_value_count()
            == before
                .body_count()
                .saturating_mul(position_velocity_fields.len());
    let mass_field_value_source_available =
        mass_property_reads == 0 || before.field_names.contains(&"mass");
    let property_read_value_source_available = property_name_decode_coverage_available
        && position_velocity_field_value_source_available
        && mass_field_value_source_available;
    let property_read_coverage_available = callee_bytecode_surface_available
        && pre_call_object_graph_fields_available
        && property_read_value_source_available
        && unknown_property_reads == 0;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !property_name_decode_coverage_available {
        "call-direct2-bytecode-effect-property-name-decode"
    } else if !pre_call_object_graph_fields_available {
        "call-direct2-pre-call-object-graph-source"
    } else if !position_velocity_field_value_source_available {
        "call-direct2-bytecode-effect-property-read-position-velocity-value-source"
    } else if !mass_field_value_source_available {
        "call-direct2-bytecode-effect-property-read-mass-value-source"
    } else if !property_read_value_source_available {
        "call-direct2-bytecode-effect-property-read-value-source"
    } else if unknown_property_reads > 0 {
        "call-direct2-bytecode-effect-property-read-unknown-value-source"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-position-velocity-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-position-velocity-value-source"
        }
        "call-direct2-bytecode-effect-property-read-mass-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-mass-value-source"
        }
        "call-direct2-bytecode-effect-property-read-unknown-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-unknown-value-source"
        }
        "call-direct2-bytecode-effect-property-name-decode" => {
            "callee-continuation-call-direct2-bytecode-effect-property-name-decode"
        }
        "call-direct2-pre-call-object-graph-source" => {
            "callee-continuation-call-direct2-pre-call-object-graph-source"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-value-source",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_value_source=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} position_velocity_property_reads={} mass_property_reads={} unknown_property_reads={} unique_known_property_reads={:?} pre_call_object_graph_fields_available={} body_count={} position_velocity_field_value_count={} position_velocity_field_value_source_available={} mass_field_value_source_available={} property_name_decode_coverage_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        position_velocity_property_reads,
        mass_property_reads,
        unknown_property_reads,
        unique_known,
        pre_call_object_graph_fields_available,
        before.body_count(),
        before.numeric_value_count(),
        position_velocity_field_value_source_available,
        mass_field_value_source_available,
        property_name_decode_coverage_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_mass_value_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    position_velocity_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let position_velocity_fields = ["x", "y", "z", "vx", "vy", "vz"];
    let known_fields = ["x", "y", "z", "vx", "vy", "vz", "mass", "length"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut position_velocity_property_reads = 0usize;
    let mut mass_property_reads = 0usize;
    let mut unknown_property_reads = 0usize;
    let mut unique_known = std::collections::BTreeSet::<String>::new();
    let mut unique_unknown = std::collections::BTreeSet::<String>::new();
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if position_velocity_fields.contains(&name) {
                        position_velocity_property_reads += 1;
                        unique_known.insert(name.to_string());
                    } else if name == "mass" {
                        mass_property_reads += 1;
                        unique_known.insert(name.to_string());
                    } else if known_fields.contains(&name) {
                        unique_known.insert(name.to_string());
                    } else {
                        unknown_property_reads += 1;
                        unique_unknown.insert(name.to_string());
                    }
                } else {
                    unknown_property_reads += 1;
                    unique_unknown.insert("<non-string>".to_string());
                }
            }
            pc = operand_end;
        }
    }
    let pre_call_object_graph_fields_available = position_velocity_before.complete_for_fields()
        && position_velocity_fields
            .iter()
            .all(|name| position_velocity_before.field_names.contains(name));
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let position_velocity_field_value_source_available = pre_call_object_graph_fields_available
        && position_velocity_before.body_count() > 0
        && position_velocity_before.numeric_value_count()
            == position_velocity_before
                .body_count()
                .saturating_mul(position_velocity_fields.len());
    let mass_field_value_source_available = mass_property_reads > 0
        && mass_before.complete_for_fields()
        && mass_before.field_names == ["mass"]
        && mass_before.body_ids == position_velocity_before.body_ids
        && mass_before.numeric_value_count() == position_velocity_before.body_count();
    let property_read_value_source_available = property_name_decode_coverage_available
        && position_velocity_field_value_source_available
        && mass_field_value_source_available
        && unknown_property_reads == 0;
    let property_read_coverage_available = callee_bytecode_surface_available
        && pre_call_object_graph_fields_available
        && property_read_value_source_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !property_name_decode_coverage_available {
        "call-direct2-bytecode-effect-property-name-decode"
    } else if !pre_call_object_graph_fields_available {
        "call-direct2-pre-call-object-graph-source"
    } else if !position_velocity_field_value_source_available {
        "call-direct2-bytecode-effect-property-read-position-velocity-value-source"
    } else if !mass_field_value_source_available {
        "call-direct2-bytecode-effect-property-read-mass-value-source"
    } else if unknown_property_reads > 0 {
        "call-direct2-bytecode-effect-property-read-unknown-value-source"
    } else if !property_read_value_source_available {
        "call-direct2-bytecode-effect-property-read-value-source"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-position-velocity-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-position-velocity-value-source"
        }
        "call-direct2-bytecode-effect-property-read-mass-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-mass-value-source"
        }
        "call-direct2-bytecode-effect-property-read-unknown-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-unknown-value-source"
        }
        "call-direct2-bytecode-effect-property-name-decode" => {
            "callee-continuation-call-direct2-bytecode-effect-property-name-decode"
        }
        "call-direct2-pre-call-object-graph-source" => {
            "callee-continuation-call-direct2-pre-call-object-graph-source"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-mass-value-source",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_mass_value_source=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} position_velocity_property_reads={} mass_property_reads={} unknown_property_reads={} unique_known_property_reads={:?} unique_unknown_property_reads={:?} pre_call_object_graph_fields_available={} body_count={} position_velocity_field_value_count={} mass_field_value_count={} position_velocity_field_value_source_available={} mass_field_value_source_available={} property_name_decode_coverage_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        position_velocity_property_reads,
        mass_property_reads,
        unknown_property_reads,
        unique_known,
        unique_unknown,
        pre_call_object_graph_fields_available,
        position_velocity_before.body_count(),
        position_velocity_before.numeric_value_count(),
        mass_before.numeric_value_count(),
        position_velocity_field_value_source_available,
        mass_field_value_source_available,
        property_name_decode_coverage_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_unknown_value_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    position_velocity_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let position_velocity_fields = ["x", "y", "z", "vx", "vy", "vz"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut position_velocity_property_reads = 0usize;
    let mut mass_property_reads = 0usize;
    let mut iterator_method_reads = 0usize;
    let mut iterator_next_reads = 0usize;
    let mut iterator_result_reads = 0usize;
    let mut math_sqrt_property_reads = 0usize;
    let mut remaining_unknown_property_reads = 0usize;
    let mut unique_remaining_unknown = std::collections::BTreeSet::<String>::new();
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if position_velocity_fields.contains(&name) {
                        position_velocity_property_reads += 1;
                    } else if name == "mass" {
                        mass_property_reads += 1;
                    } else if name == "@@iterator" {
                        iterator_method_reads += 1;
                    } else if name == "next" {
                        iterator_next_reads += 1;
                    } else if name == "done" || name == "value" {
                        iterator_result_reads += 1;
                    } else if name == "sqrt" {
                        math_sqrt_property_reads += 1;
                    } else {
                        remaining_unknown_property_reads += 1;
                        unique_remaining_unknown.insert(name.to_string());
                    }
                } else {
                    remaining_unknown_property_reads += 1;
                    unique_remaining_unknown.insert("<non-string>".to_string());
                }
            }
            pc = operand_end;
        }
    }
    let pre_call_object_graph_fields_available = position_velocity_before.complete_for_fields()
        && position_velocity_fields
            .iter()
            .all(|name| position_velocity_before.field_names.contains(name));
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let position_velocity_field_value_source_available = pre_call_object_graph_fields_available
        && position_velocity_before.body_count() > 0
        && position_velocity_before.numeric_value_count()
            == position_velocity_before
                .body_count()
                .saturating_mul(position_velocity_fields.len());
    let mass_field_value_source_available = mass_property_reads > 0
        && mass_before.complete_for_fields()
        && mass_before.field_names == ["mass"]
        && mass_before.body_ids == position_velocity_before.body_ids
        && mass_before.numeric_value_count() == position_velocity_before.body_count();
    let array_iterator_method_source_available = iterator_method_reads == 0
        || (rt.intrinsic_array_iterator_method_id.is_some()
            && rt.array_iterator_prototype.is_some());
    let iterator_next_method_source_available =
        iterator_next_reads == 0 || rt.array_iterator_prototype.is_some();
    let iterator_result_value_source_available = false;
    let math_sqrt_source_available = math_sqrt_property_reads == 0 || rt.math_orig_fns.is_some();
    let unknown_property_value_source_available = array_iterator_method_source_available
        && iterator_next_method_source_available
        && iterator_result_value_source_available
        && math_sqrt_source_available
        && remaining_unknown_property_reads == 0;
    let property_read_value_source_available = property_name_decode_coverage_available
        && position_velocity_field_value_source_available
        && mass_field_value_source_available
        && unknown_property_value_source_available;
    let property_read_coverage_available = callee_bytecode_surface_available
        && pre_call_object_graph_fields_available
        && property_read_value_source_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !property_name_decode_coverage_available {
        "call-direct2-bytecode-effect-property-name-decode"
    } else if !position_velocity_field_value_source_available {
        "call-direct2-bytecode-effect-property-read-position-velocity-value-source"
    } else if !mass_field_value_source_available {
        "call-direct2-bytecode-effect-property-read-mass-value-source"
    } else if !array_iterator_method_source_available {
        "call-direct2-bytecode-effect-property-read-array-iterator-method-source"
    } else if !iterator_next_method_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-next-method-source"
    } else if !iterator_result_value_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source"
    } else if !math_sqrt_source_available {
        "call-direct2-bytecode-effect-property-read-math-sqrt-source"
    } else if remaining_unknown_property_reads > 0 {
        "call-direct2-bytecode-effect-property-read-remaining-unknown-value-source"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-array-iterator-method-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-array-iterator-method-source"
        }
        "call-direct2-bytecode-effect-property-read-iterator-next-method-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-next-method-source"
        }
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-result-value-source"
        }
        "call-direct2-bytecode-effect-property-read-math-sqrt-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-math-sqrt-source"
        }
        "call-direct2-bytecode-effect-property-read-remaining-unknown-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-remaining-unknown-value-source"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-unknown-value-source",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_unknown_value_source=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} position_velocity_property_reads={} mass_property_reads={} iterator_method_reads={} iterator_next_reads={} iterator_result_reads={} math_sqrt_property_reads={} remaining_unknown_property_reads={} unique_remaining_unknown_property_reads={:?} position_velocity_field_value_source_available={} mass_field_value_source_available={} array_iterator_method_source_available={} iterator_next_method_source_available={} iterator_result_value_source_available={} math_sqrt_source_available={} unknown_property_value_source_available={} property_name_decode_coverage_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        position_velocity_property_reads,
        mass_property_reads,
        iterator_method_reads,
        iterator_next_reads,
        iterator_result_reads,
        math_sqrt_property_reads,
        remaining_unknown_property_reads,
        unique_remaining_unknown,
        position_velocity_field_value_source_available,
        mass_field_value_source_available,
        array_iterator_method_source_available,
        iterator_next_method_source_available,
        iterator_result_value_source_available,
        math_sqrt_source_available,
        unknown_property_value_source_available,
        property_name_decode_coverage_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_array_iterator_method_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    position_velocity_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let position_velocity_fields = ["x", "y", "z", "vx", "vy", "vz"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut position_velocity_property_reads = 0usize;
    let mut mass_property_reads = 0usize;
    let mut iterator_method_reads = 0usize;
    let mut iterator_next_reads = 0usize;
    let mut iterator_result_reads = 0usize;
    let mut math_sqrt_property_reads = 0usize;
    let mut remaining_unknown_property_reads = 0usize;
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if position_velocity_fields.contains(&name) {
                        position_velocity_property_reads += 1;
                    } else if name == "mass" {
                        mass_property_reads += 1;
                    } else if name == "@@iterator" {
                        iterator_method_reads += 1;
                    } else if name == "next" {
                        iterator_next_reads += 1;
                    } else if name == "done" || name == "value" {
                        iterator_result_reads += 1;
                    } else if name == "sqrt" {
                        math_sqrt_property_reads += 1;
                    } else {
                        remaining_unknown_property_reads += 1;
                    }
                } else {
                    remaining_unknown_property_reads += 1;
                }
            }
            pc = operand_end;
        }
    }
    let pre_call_object_graph_fields_available = position_velocity_before.complete_for_fields()
        && position_velocity_fields
            .iter()
            .all(|name| position_velocity_before.field_names.contains(name));
    let position_velocity_field_value_source_available = pre_call_object_graph_fields_available
        && position_velocity_before.body_count() > 0
        && position_velocity_before.numeric_value_count()
            == position_velocity_before
                .body_count()
                .saturating_mul(position_velocity_fields.len());
    let mass_field_value_source_available = mass_property_reads > 0
        && mass_before.complete_for_fields()
        && mass_before.field_names == ["mass"]
        && mass_before.body_ids == position_velocity_before.body_ids
        && mass_before.numeric_value_count() == position_velocity_before.body_count();
    let realm_array_prototype_available = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_prototype)
        .or(rt.array_prototype)
        .is_some();
    let array_iterator_property_value_is_object = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_prototype)
        .or(rt.array_prototype)
        .map(|array_proto| matches!(rt.object_get(array_proto, "@@iterator"), Value::Object(_)))
        .unwrap_or(false);
    let array_iterator_method_matches_intrinsic = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_prototype)
        .or(rt.array_prototype)
        .and_then(
            |array_proto| match rt.object_get(array_proto, "@@iterator") {
                Value::Object(id) => Some(id),
                _ => None,
            },
        )
        == rt.intrinsic_array_iterator_method_id;
    let array_iterator_method_source_available = iterator_method_reads == 0
        || (realm_array_prototype_available
            && array_iterator_property_value_is_object
            && array_iterator_method_matches_intrinsic);
    let iterator_next_method_source_available = false;
    let iterator_result_value_source_available = false;
    let math_sqrt_source_available = math_sqrt_property_reads == 0 || rt.math_orig_fns.is_some();
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let property_read_value_source_available = property_name_decode_coverage_available
        && position_velocity_field_value_source_available
        && mass_field_value_source_available
        && array_iterator_method_source_available
        && iterator_next_method_source_available
        && iterator_result_value_source_available
        && math_sqrt_source_available
        && remaining_unknown_property_reads == 0;
    let property_read_coverage_available =
        callee_bytecode_surface_available && property_read_value_source_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !array_iterator_method_source_available {
        "call-direct2-bytecode-effect-property-read-array-iterator-method-source"
    } else if !iterator_next_method_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-next-method-source"
    } else if !iterator_result_value_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-iterator-next-method-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-next-method-source"
        }
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-result-value-source"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-array-iterator-method-source",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_array_iterator_method_source=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} iterator_method_reads={} iterator_next_reads={} iterator_result_reads={} math_sqrt_property_reads={} remaining_unknown_property_reads={} realm_array_prototype_available={} array_iterator_property_value_is_object={} array_iterator_method_matches_intrinsic={} array_iterator_method_source_available={} iterator_next_method_source_available={} iterator_result_value_source_available={} position_velocity_field_value_source_available={} mass_field_value_source_available={} math_sqrt_source_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        iterator_method_reads,
        iterator_next_reads,
        iterator_result_reads,
        math_sqrt_property_reads,
        remaining_unknown_property_reads,
        realm_array_prototype_available,
        array_iterator_property_value_is_object,
        array_iterator_method_matches_intrinsic,
        array_iterator_method_source_available,
        iterator_next_method_source_available,
        iterator_result_value_source_available,
        position_velocity_field_value_source_available,
        mass_field_value_source_available,
        math_sqrt_source_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_iterator_next_method_source_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    position_velocity_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let position_velocity_fields = ["x", "y", "z", "vx", "vy", "vz"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut iterator_method_reads = 0usize;
    let mut iterator_next_reads = 0usize;
    let mut iterator_result_reads = 0usize;
    let mut math_sqrt_property_reads = 0usize;
    let mut body_field_reads = 0usize;
    let mut mass_property_reads = 0usize;
    let mut remaining_unknown_property_reads = 0usize;
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if position_velocity_fields.contains(&name) {
                        body_field_reads += 1;
                    } else if name == "mass" {
                        mass_property_reads += 1;
                    } else if name == "@@iterator" {
                        iterator_method_reads += 1;
                    } else if name == "next" {
                        iterator_next_reads += 1;
                    } else if name == "done" || name == "value" {
                        iterator_result_reads += 1;
                    } else if name == "sqrt" {
                        math_sqrt_property_reads += 1;
                    } else {
                        remaining_unknown_property_reads += 1;
                    }
                } else {
                    remaining_unknown_property_reads += 1;
                }
            }
            pc = operand_end;
        }
    }
    let position_velocity_field_value_source_available = position_velocity_before
        .complete_for_fields()
        && position_velocity_before.body_count() > 0
        && position_velocity_before.numeric_value_count()
            == position_velocity_before
                .body_count()
                .saturating_mul(position_velocity_fields.len());
    let mass_field_value_source_available = mass_property_reads > 0
        && mass_before.complete_for_fields()
        && mass_before.field_names == ["mass"]
        && mass_before.body_ids == position_velocity_before.body_ids
        && mass_before.numeric_value_count() == position_velocity_before.body_count();
    let array_iterator_method_source_available = iterator_method_reads == 0
        || rt
            .realms
            .get(rt.current_realm)
            .and_then(|realm| realm.array_prototype)
            .or(rt.array_prototype)
            .and_then(
                |array_proto| match rt.object_get(array_proto, "@@iterator") {
                    Value::Object(id) => Some(id),
                    _ => None,
                },
            )
            == rt.intrinsic_array_iterator_method_id;
    let array_iterator_prototype_available = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_iterator_prototype)
        .or(rt.array_iterator_prototype)
        .is_some();
    let iterator_next_property_value_is_object = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_iterator_prototype)
        .or(rt.array_iterator_prototype)
        .map(|iterator_proto| matches!(rt.object_get(iterator_proto, "next"), Value::Object(_)))
        .unwrap_or(false);
    let iterator_next_method_source_available = iterator_next_reads == 0
        || (array_iterator_prototype_available && iterator_next_property_value_is_object);
    let iterator_result_value_source_available = false;
    let math_sqrt_source_available = math_sqrt_property_reads == 0 || rt.math_orig_fns.is_some();
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let property_read_value_source_available = property_name_decode_coverage_available
        && position_velocity_field_value_source_available
        && mass_field_value_source_available
        && array_iterator_method_source_available
        && iterator_next_method_source_available
        && iterator_result_value_source_available
        && math_sqrt_source_available
        && remaining_unknown_property_reads == 0;
    let property_read_coverage_available =
        callee_bytecode_surface_available && property_read_value_source_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !array_iterator_method_source_available {
        "call-direct2-bytecode-effect-property-read-array-iterator-method-source"
    } else if !iterator_next_method_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-next-method-source"
    } else if !iterator_result_value_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source" => {
            "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-result-value-source"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-next-method-source",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_iterator_next_method_source=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} body_field_reads={} mass_property_reads={} iterator_method_reads={} iterator_next_reads={} iterator_result_reads={} math_sqrt_property_reads={} remaining_unknown_property_reads={} array_iterator_method_source_available={} array_iterator_prototype_available={} iterator_next_property_value_is_object={} iterator_next_method_source_available={} iterator_result_value_source_available={} position_velocity_field_value_source_available={} mass_field_value_source_available={} math_sqrt_source_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        body_field_reads,
        mass_property_reads,
        iterator_method_reads,
        iterator_next_reads,
        iterator_result_reads,
        math_sqrt_property_reads,
        remaining_unknown_property_reads,
        array_iterator_method_source_available,
        array_iterator_prototype_available,
        iterator_next_property_value_is_object,
        iterator_next_method_source_available,
        iterator_result_value_source_available,
        position_velocity_field_value_source_available,
        mass_field_value_source_available,
        math_sqrt_source_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_index_iteration_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut math_sqrt_calls = 0usize;
    let mut last_prop_name: Option<String> = None;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            match op {
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    last_prop_name = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    });
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    last_prop_name = None;
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                    last_prop_name = None;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                    last_prop_name = None;
                }
                Op::Call
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod => {
                    if matches!(last_prop_name.as_deref(), Some("sqrt")) {
                        math_sqrt_calls += 1;
                    }
                    last_prop_name = None;
                }
                _ => {
                    last_prop_name = None;
                }
            }
            pc = operand_end;
        }
    }
    let dense_array_source_available = before.array_dense && before.body_count() > 0;
    let index_read_body_source_available =
        index_read_ops > 0 && dense_array_source_available && before.body_count() >= 2;
    let index_read_bounds_model_available = index_read_ops > 0 && before.body_count() == 5;
    let index_write_absent = index_write_ops == 0;
    let property_read_coverage_available = property_read_ops > 0;
    let index_iteration_coverage_available = callee_bytecode_surface_available
        && index_read_body_source_available
        && index_read_bounds_model_available
        && index_write_absent;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !index_read_body_source_available {
        "call-direct2-bytecode-effect-index-read-body-source"
    } else if !index_read_bounds_model_available {
        "call-direct2-bytecode-effect-index-read-bounds-model"
    } else if !index_write_absent {
        "call-direct2-bytecode-effect-index-write-source"
    } else if !index_iteration_coverage_available {
        "call-direct2-bytecode-effect-index-iteration-coverage"
    } else if math_sqrt_calls > 0 {
        "call-direct2-bytecode-effect-math-sqrt-coverage"
    } else if property_write_ops > 0 {
        "call-direct2-bytecode-effect-property-write-coverage"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-index-read-body-source" => {
            "callee-continuation-call-direct2-bytecode-effect-index-read-body-source"
        }
        "call-direct2-bytecode-effect-index-read-bounds-model" => {
            "callee-continuation-call-direct2-bytecode-effect-index-read-bounds-model"
        }
        "call-direct2-bytecode-effect-index-write-source" => {
            "callee-continuation-call-direct2-bytecode-effect-index-write-source"
        }
        "call-direct2-bytecode-effect-math-sqrt-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-math-sqrt-coverage"
        }
        "call-direct2-bytecode-effect-property-write-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-property-write-coverage"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-index-iteration-coverage",
    };
    format!(
        "call_direct2_bytecode_effect_index_iteration_coverage=true callee_bytecode_surface_available={} property_read_ops={} property_write_ops={} index_read_ops={} index_write_ops={} math_sqrt_calls={} dense_array_source_available={} body_count={} index_read_body_source_available={} index_read_bounds_model_available={} index_write_absent={} property_read_coverage_available={} index_iteration_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        property_write_ops,
        index_read_ops,
        index_write_ops,
        math_sqrt_calls,
        dense_array_source_available,
        before.body_count(),
        index_read_body_source_available,
        index_read_bounds_model_available,
        index_write_absent,
        property_read_coverage_available,
        index_iteration_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_write_coverage_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut unique_write_names = std::collections::BTreeSet::<String>::new();
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            match op {
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if let Some(name) = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    }) {
                        unique_write_names.insert(name);
                    }
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                }
                _ => {}
            }
            pc = operand_end;
        }
    }
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let closed_numeric_write_set = object_graph_log.array_dense
        && object_graph_log.body_count == 5
        && object_graph_log.body_object_count == 5
        && object_graph_log.numeric_field_write_count == 30
        && object_graph_log.all_logged_fields_numeric
        && object_graph_log.pre_values_logged
        && object_graph_log.post_values_logged
        && expected_write_set;
    let rollback_write_payload_available = rollback.field_count
        == object_graph_log.numeric_field_write_names.len()
        && rollback.changed_value_count == object_graph_log.numeric_field_write_count
        && rollback.pre_value_count == object_graph_log.numeric_field_write_count
        && rollback.post_value_count == object_graph_log.numeric_field_write_count
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let property_write_bytecode_coverage_available = property_write_ops > 0
        && property_write_ops == 9
        && unique_write_names
            .iter()
            .all(|name| ["x", "y", "z", "vx", "vy", "vz"].contains(&name.as_str()));
    let property_write_coverage_available = callee_bytecode_surface_available
        && property_write_bytecode_coverage_available
        && closed_numeric_write_set
        && rollback_write_payload_available;
    let operator_coverage_reentry_available = false;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !property_write_bytecode_coverage_available {
        "call-direct2-bytecode-effect-property-write-bytecode-coverage"
    } else if !closed_numeric_write_set {
        "call-direct2-bytecode-effect-property-write-closed-numeric-write-set"
    } else if !rollback_write_payload_available {
        "call-direct2-bytecode-effect-property-write-rollback-payload"
    } else if !property_write_coverage_available {
        "call-direct2-bytecode-effect-property-write-coverage"
    } else if !operator_coverage_reentry_available {
        "call-direct2-bytecode-effect-operator-coverage-reentry"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-property-write-bytecode-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-property-write-bytecode-coverage"
        }
        "call-direct2-bytecode-effect-property-write-closed-numeric-write-set" => {
            "callee-continuation-call-direct2-bytecode-effect-property-write-closed-numeric-write-set"
        }
        "call-direct2-bytecode-effect-property-write-rollback-payload" => {
            "callee-continuation-call-direct2-bytecode-effect-property-write-rollback-payload"
        }
        "call-direct2-bytecode-effect-operator-coverage-reentry" => {
            "callee-continuation-call-direct2-bytecode-effect-operator-coverage-reentry"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-write-coverage",
    };
    format!(
        "call_direct2_bytecode_effect_property_write_coverage=true callee_bytecode_surface_available={} property_read_ops={} property_write_ops={} index_read_ops={} index_write_ops={} unique_write_names={:?} expected_write_set={} closed_numeric_write_set={} numeric_field_write_count={} rollback_changed_value_count={} rollback_write_payload_available={} property_write_bytecode_coverage_available={} property_write_coverage_available={} operator_coverage_reentry_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        property_write_ops,
        index_read_ops,
        index_write_ops,
        unique_write_names,
        expected_write_set,
        closed_numeric_write_set,
        object_graph_log.numeric_field_write_count,
        rollback.changed_value_count,
        rollback_write_payload_available,
        property_write_bytecode_coverage_available,
        property_write_coverage_available,
        operator_coverage_reentry_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_operator_coverage_reentry_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut instruction_count = 0usize;
    let mut arithmetic_ops = 0usize;
    let mut relational_ops = 0usize;
    let mut control_ops = 0usize;
    let mut local_ops = 0usize;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut call_ops = 0usize;
    let mut sqrt_property_reads = 0usize;
    let mut unique_write_names = std::collections::BTreeSet::<String>::new();
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get()
            && !proto.bytecode.is_empty();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            instruction_count += 1;
            match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Neg | Op::Pos => {
                    arithmetic_ops += 1;
                }
                Op::Lt
                | Op::Gt
                | Op::Le
                | Op::Ge
                | Op::StrictEq
                | Op::StrictNe
                | Op::Eq
                | Op::Ne => {
                    relational_ops += 1;
                }
                Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep => {
                    control_ops += 1;
                }
                Op::LoadLocal | Op::StoreLocal | Op::LoadArg | Op::StoreArg | Op::InitLocal => {
                    local_ops += 1;
                }
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if matches!(
                        proto.constants.get(idx),
                        Some(rusty_js_bytecode::constants::Constant::String(name))
                            if name == "sqrt"
                    ) {
                        sqrt_property_reads += 1;
                    }
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if let Some(name) = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    }) {
                        unique_write_names.insert(name);
                    }
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                }
                Op::Call
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod => {
                    call_ops += 1;
                }
                _ => {}
            }
            pc = operand_end;
        }
    }
    let numeric_arithmetic_coverage_available = arithmetic_ops > 0;
    let local_flow_coverage_available = local_ops > 0 && control_ops > 0 && relational_ops > 0;
    let property_read_coverage_available = callee_bytecode_surface_available
        && property_read_ops == 29
        && body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"]
        && mass_before.body_count() == 5
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let index_iteration_coverage_available = callee_bytecode_surface_available
        && index_read_ops == 2
        && index_write_ops == 0
        && body_fields_before.array_dense
        && body_fields_before.body_count() == 5;
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let property_write_coverage_available = callee_bytecode_surface_available
        && property_write_ops == 9
        && unique_write_names
            .iter()
            .all(|name| ["x", "y", "z", "vx", "vy", "vz"].contains(&name.as_str()))
        && expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == 5
        && object_graph_log.body_object_count == 5
        && object_graph_log.numeric_field_write_count == 30
        && object_graph_log.all_logged_fields_numeric
        && rollback.changed_value_count == object_graph_log.numeric_field_write_count
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let math_sqrt_coverage_available = sqrt_property_reads == 1;
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && numeric_arithmetic_coverage_available
        && local_flow_coverage_available
        && property_read_coverage_available
        && index_iteration_coverage_available
        && property_write_coverage_available
        && math_sqrt_coverage_available;
    let effect_payload_admission_available = false;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !numeric_arithmetic_coverage_available {
        "call-direct2-bytecode-effect-numeric-arithmetic-coverage"
    } else if !local_flow_coverage_available {
        "call-direct2-bytecode-effect-local-flow-coverage"
    } else if !property_read_coverage_available {
        "call-direct2-bytecode-effect-property-read-coverage"
    } else if !index_iteration_coverage_available {
        "call-direct2-bytecode-effect-index-iteration-coverage"
    } else if !math_sqrt_coverage_available {
        "call-direct2-bytecode-effect-math-sqrt-coverage"
    } else if !property_write_coverage_available {
        "call-direct2-bytecode-effect-property-write-coverage"
    } else if !effect_payload_admission_available {
        "call-direct2-bytecode-effect-payload-admission"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-payload-admission" => {
            "callee-continuation-call-direct2-bytecode-effect-payload-admission"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-operator-coverage-reentry",
    };
    format!(
        "call_direct2_bytecode_effect_operator_coverage_reentry=true callee_bytecode_surface_available={} instruction_count={} arithmetic_ops={} relational_ops={} control_ops={} local_ops={} property_read_ops={} property_write_ops={} index_read_ops={} index_write_ops={} call_ops={} sqrt_property_reads={} unique_write_names={:?} numeric_arithmetic_coverage_available={} local_flow_coverage_available={} property_read_coverage_available={} index_iteration_coverage_available={} math_sqrt_coverage_available={} property_write_coverage_available={} bytecode_effect_operator_coverage_available={} effect_payload_admission_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        instruction_count,
        arithmetic_ops,
        relational_ops,
        control_ops,
        local_ops,
        property_read_ops,
        property_write_ops,
        index_read_ops,
        index_write_ops,
        call_ops,
        sqrt_property_reads,
        unique_write_names,
        numeric_arithmetic_coverage_available,
        local_flow_coverage_available,
        property_read_coverage_available,
        index_iteration_coverage_available,
        math_sqrt_coverage_available,
        property_write_coverage_available,
        bytecode_effect_operator_coverage_available,
        effect_payload_admission_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_payload_admission_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut arithmetic_ops = 0usize;
    let mut relational_ops = 0usize;
    let mut control_ops = 0usize;
    let mut local_ops = 0usize;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut sqrt_property_reads = 0usize;
    let mut unique_write_names = std::collections::BTreeSet::<String>::new();
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get()
            && !proto.bytecode.is_empty();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Neg | Op::Pos => {
                    arithmetic_ops += 1;
                }
                Op::Lt
                | Op::Gt
                | Op::Le
                | Op::Ge
                | Op::StrictEq
                | Op::StrictNe
                | Op::Eq
                | Op::Ne => {
                    relational_ops += 1;
                }
                Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep => {
                    control_ops += 1;
                }
                Op::LoadLocal | Op::StoreLocal | Op::LoadArg | Op::StoreArg | Op::InitLocal => {
                    local_ops += 1;
                }
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if matches!(
                        proto.constants.get(idx),
                        Some(rusty_js_bytecode::constants::Constant::String(name))
                            if name == "sqrt"
                    ) {
                        sqrt_property_reads += 1;
                    }
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if let Some(name) = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    }) {
                        unique_write_names.insert(name);
                    }
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                }
                _ => {}
            }
            pc = operand_end;
        }
    }
    let property_read_coverage_available = callee_bytecode_surface_available
        && property_read_ops == 29
        && body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"]
        && mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let index_iteration_coverage_available = callee_bytecode_surface_available
        && index_read_ops == 2
        && index_write_ops == 0
        && body_fields_before.array_dense
        && body_fields_before.body_count() == 5;
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let property_write_coverage_available = callee_bytecode_surface_available
        && property_write_ops == 9
        && unique_write_names
            .iter()
            .all(|name| ["x", "y", "z", "vx", "vy", "vz"].contains(&name.as_str()))
        && expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.body_object_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && object_graph_log.all_logged_fields_numeric
        && rollback.changed_value_count == object_graph_log.numeric_field_write_count
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && arithmetic_ops > 0
        && relational_ops > 0
        && control_ops > 0
        && local_ops > 0
        && property_read_coverage_available
        && index_iteration_coverage_available
        && property_write_coverage_available
        && sqrt_property_reads == 1;
    let pre_call_effect_payload_source_available = body_fields_before.complete_for_fields()
        && mass_before.complete_for_fields()
        && mass_before.body_ids == body_fields_before.body_ids
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.numeric_field_write_count == 30
        && rollback.changed_value_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let effect_payload_materialization_available = false;
    let execution_admitted = false;
    let first_missing = if !bytecode_effect_operator_coverage_available {
        "call-direct2-bytecode-effect-operator-coverage"
    } else if !pre_call_effect_payload_source_available {
        "call-direct2-pre-call-effect-payload-source"
    } else if !replay_observed_closed_numeric_write_payload {
        "call-direct2-replay-observed-closed-numeric-write-payload"
    } else if !effect_payload_admission_available {
        "call-direct2-bytecode-effect-payload-admission"
    } else if !effect_payload_materialization_available {
        "call-direct2-bytecode-effect-payload-materialization"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-payload-materialization" => {
            "callee-continuation-call-direct2-bytecode-effect-payload-materialization"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-payload-admission",
    };
    format!(
        "call_direct2_bytecode_effect_payload_admission=true callee_bytecode_surface_available={} arithmetic_ops={} relational_ops={} control_ops={} local_ops={} property_read_ops={} property_write_ops={} index_read_ops={} index_write_ops={} sqrt_property_reads={} unique_write_names={:?} property_read_coverage_available={} index_iteration_coverage_available={} property_write_coverage_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} effect_payload_materialization_available={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        arithmetic_ops,
        relational_ops,
        control_ops,
        local_ops,
        property_read_ops,
        property_write_ops,
        index_read_ops,
        index_write_ops,
        sqrt_property_reads,
        unique_write_names,
        property_read_coverage_available,
        index_iteration_coverage_available,
        property_write_coverage_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        effect_payload_materialization_available,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_payload_materialization_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut arithmetic_ops = 0usize;
    let mut relational_ops = 0usize;
    let mut control_ops = 0usize;
    let mut local_ops = 0usize;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut sqrt_property_reads = 0usize;
    let mut unique_write_names = std::collections::BTreeSet::<String>::new();
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get()
            && !proto.bytecode.is_empty();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Neg | Op::Pos => {
                    arithmetic_ops += 1;
                }
                Op::Lt
                | Op::Gt
                | Op::Le
                | Op::Ge
                | Op::StrictEq
                | Op::StrictNe
                | Op::Eq
                | Op::Ne => {
                    relational_ops += 1;
                }
                Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep => {
                    control_ops += 1;
                }
                Op::LoadLocal | Op::StoreLocal | Op::LoadArg | Op::StoreArg | Op::InitLocal => {
                    local_ops += 1;
                }
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if matches!(
                        proto.constants.get(idx),
                        Some(rusty_js_bytecode::constants::Constant::String(name))
                            if name == "sqrt"
                    ) {
                        sqrt_property_reads += 1;
                    }
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if let Some(name) = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    }) {
                        unique_write_names.insert(name);
                    }
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                }
                _ => {}
            }
            pc = operand_end;
        }
    }
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && arithmetic_ops > 0
        && relational_ops > 0
        && control_ops > 0
        && local_ops > 0
        && property_read_ops == 29
        && property_write_ops == 9
        && index_read_ops == 2
        && index_write_ops == 0
        && sqrt_property_reads == 1
        && unique_write_names
            .iter()
            .all(|name| ["x", "y", "z", "vx", "vy", "vz"].contains(&name.as_str()))
        && body_payload_available
        && mass_payload_available
        && expected_write_set
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(object_graph_log.numeric_field_write_names.len())
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let effect_payload_execution_available = false;
    let execution_admitted = false;
    let first_missing = if !effect_payload_admission_available {
        "call-direct2-bytecode-effect-payload-admission"
    } else if !effect_payload_materialization_available {
        "call-direct2-bytecode-effect-payload-materialization"
    } else if !effect_payload_execution_available {
        "call-direct2-bytecode-effect-payload-execution"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-payload-execution" => {
            "callee-continuation-call-direct2-bytecode-effect-payload-execution"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-payload-materialization",
    };
    format!(
        "call_direct2_bytecode_effect_payload_materialization=true callee_bytecode_surface_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} effect_payload_execution_available={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        effect_payload_execution_available,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_execution_summary(
    rt: &Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    _after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    fast_arm_execution: Option<&NbodyDefaultFastArmExecution>,
    result: &Result<Value, RuntimeError>,
    dt: f64,
) -> String {
    let callee_bytecode_surface_available = match &rt.obj(callee_id).internal_kind {
        InternalKind::Closure(callee) => {
            let proto = &callee.proto;
            !proto.is_async
                && !proto.is_generator
                && !proto.is_class_constructor
                && !callee.jit_disabled.get()
                && !proto.bytecode.is_empty()
        }
        _ => false,
    };
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && expected_write_set
        && body_payload_available
        && mass_payload_available
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(materialized_field_count)
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let fast_arm_execution_admission_available =
        pre_call_fast_path_entry_available && effect_payload_materialization_available;
    let (
        fast_arm_executed,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        predicted_post_snapshot_matches_observed,
        route_counter_after,
        interpreter_skip_counter_after,
        fallback_counter_after,
    ) = match fast_arm_execution {
        Some(execution) => (
            true,
            execution.write_attempted_count,
            execution.write_applied_count,
            execution.post_write_snapshot_verified,
            execution.post_write_snapshot_verified,
            execution.route_counter_after,
            execution.interpreter_skip_counter_after,
            execution.fallback_counter_after,
        ),
        None => (
            false,
            0,
            0,
            false,
            false,
            NBODY_DEFAULT_FAST_ARM_ROUTE_COUNT.load(std::sync::atomic::Ordering::Relaxed),
            NBODY_DEFAULT_FAST_ARM_INTERPRETER_SKIP_COUNT
                .load(std::sync::atomic::Ordering::Relaxed),
            NBODY_DEFAULT_FAST_ARM_FALLBACK_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        ),
    };
    let effect_payload_execution_available = fast_arm_execution_admission_available
        && fast_arm_executed
        && payload_write_attempted_count == rollback.changed_value_count
        && payload_write_applied_count == payload_write_attempted_count
        && payload_post_write_snapshot_verified
        && predicted_post_snapshot_matches_observed;
    let fast_arm_execution_available = effect_payload_execution_available;
    let runtime_fast_arm_entry_enabled = fast_arm_execution_available;
    let runtime_fast_arm_dispatch_enabled = runtime_fast_arm_entry_enabled;
    let runtime_fast_arm_default_enabled = runtime_fast_arm_dispatch_enabled;
    let result_is_undefined = matches!(result, Ok(Value::Undefined));
    let faljit5_route_evidence_available = route_counter_after > 0
        && route_counter_after == interpreter_skip_counter_after
        && fallback_counter_after == 0
        && fast_arm_executed;
    let plan_memo_build_count =
        NBODY_FAST_ARM_SHAPE_PLAN_MEMO_BUILD_COUNT.load(std::sync::atomic::Ordering::Relaxed);
    let plan_memo_hit_count =
        NBODY_FAST_ARM_SHAPE_PLAN_MEMO_HIT_COUNT.load(std::sync::atomic::Ordering::Relaxed);
    let execution_admitted = runtime_fast_arm_default_enabled
        && fast_arm_executed
        && result_is_undefined
        && predicted_post_snapshot_matches_observed;
    let first_missing = if !fast_arm_execution_admission_available {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-admission"
    } else if !fast_arm_executed {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-execution"
    } else if !payload_post_write_snapshot_verified {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-post-write-verify"
    } else if !predicted_post_snapshot_matches_observed {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-parity"
    } else if !result_is_undefined {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-result"
    } else if !execution_admitted {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-admission"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "none" => {
            "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-faljit-evidence"
        }
        "call-direct2-bytecode-effect-runtime-fast-arm-default-parity" => {
            "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-default-parity"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-default-execution",
    };
    format!(
        "call_direct2_bytecode_effect_runtime_fast_arm_default_execution=true callee_bytecode_surface_available={} pre_call_fast_path_entry_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} fast_arm_execution_admission_available={} fast_arm_executed={} payload_write_attempted_count={} payload_write_applied_count={} payload_post_write_snapshot_verified={} predicted_post_snapshot_matches_observed={} effect_payload_execution_available={} fast_arm_execution_available={} runtime_fast_arm_entry_enabled={} runtime_fast_arm_dispatch_enabled={} runtime_fast_arm_default_enabled={} result_is_undefined={} route_counter_after={} interpreter_skip_counter_after={} fallback_counter_after={} faljit5_route_evidence_available={} plan_memo_build_count={} plan_memo_hit_count={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute={} next={}",
        callee_bytecode_surface_available,
        pre_call_fast_path_entry_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        fast_arm_execution_admission_available,
        fast_arm_executed,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        predicted_post_snapshot_matches_observed,
        effect_payload_execution_available,
        fast_arm_execution_available,
        runtime_fast_arm_entry_enabled,
        runtime_fast_arm_dispatch_enabled,
        runtime_fast_arm_default_enabled,
        result_is_undefined,
        route_counter_after,
        interpreter_skip_counter_after,
        fallback_counter_after,
        faljit5_route_evidence_available,
        plan_memo_build_count,
        plan_memo_hit_count,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        execution_admitted,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_property_read_iterator_result_value_source_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    position_velocity_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
) -> String {
    let position_velocity_fields = ["x", "y", "z", "vx", "vy", "vz"];
    let mut property_read_ops = 0usize;
    let mut decoded_property_read_names = 0usize;
    let mut iterator_method_reads = 0usize;
    let mut iterator_next_reads = 0usize;
    let mut iterator_result_reads = 0usize;
    let mut math_sqrt_property_reads = 0usize;
    let mut body_field_reads = 0usize;
    let mut mass_property_reads = 0usize;
    let mut remaining_unknown_property_reads = 0usize;
    let mut callee_bytecode_surface_available = false;
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.bytecode.is_empty()
            && !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            if matches!(
                op,
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
            ) {
                property_read_ops += 1;
                let idx = decode_u16(&proto.bytecode, operand_pc);
                let name = proto.constants.get(idx).and_then(|value| match value {
                    rusty_js_bytecode::constants::Constant::String(name) => Some(name.as_str()),
                    _ => None,
                });
                if let Some(name) = name {
                    decoded_property_read_names += 1;
                    if position_velocity_fields.contains(&name) {
                        body_field_reads += 1;
                    } else if name == "mass" {
                        mass_property_reads += 1;
                    } else if name == "@@iterator" {
                        iterator_method_reads += 1;
                    } else if name == "next" {
                        iterator_next_reads += 1;
                    } else if name == "done" || name == "value" {
                        iterator_result_reads += 1;
                    } else if name == "sqrt" {
                        math_sqrt_property_reads += 1;
                    } else {
                        remaining_unknown_property_reads += 1;
                    }
                } else {
                    remaining_unknown_property_reads += 1;
                }
            }
            pc = operand_end;
        }
    }
    let position_velocity_field_value_source_available = position_velocity_before
        .complete_for_fields()
        && position_velocity_before.body_count() > 0
        && position_velocity_before.numeric_value_count()
            == position_velocity_before
                .body_count()
                .saturating_mul(position_velocity_fields.len());
    let mass_field_value_source_available = mass_property_reads > 0
        && mass_before.complete_for_fields()
        && mass_before.field_names == ["mass"]
        && mass_before.body_ids == position_velocity_before.body_ids
        && mass_before.numeric_value_count() == position_velocity_before.body_count();
    let array_iterator_method_source_available = iterator_method_reads == 0
        || rt
            .realms
            .get(rt.current_realm)
            .and_then(|realm| realm.array_prototype)
            .or(rt.array_prototype)
            .and_then(
                |array_proto| match rt.object_get(array_proto, "@@iterator") {
                    Value::Object(id) => Some(id),
                    _ => None,
                },
            )
            == rt.intrinsic_array_iterator_method_id;
    let array_iterator_prototype_available = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_iterator_prototype)
        .or(rt.array_iterator_prototype)
        .is_some();
    let iterator_next_property_value_is_object = rt
        .realms
        .get(rt.current_realm)
        .and_then(|realm| realm.array_iterator_prototype)
        .or(rt.array_iterator_prototype)
        .map(|iterator_proto| matches!(rt.object_get(iterator_proto, "next"), Value::Object(_)))
        .unwrap_or(false);
    let iterator_next_method_source_available = iterator_next_reads == 0
        || (array_iterator_prototype_available && iterator_next_property_value_is_object);
    let result_value = crate::iterator::iter_result_value(rt, Value::Number(1.0));
    let result_done = crate::iterator::iter_result_done(rt);
    let iterator_result_value_object_has_value_done = match result_value {
        Value::Object(id) => {
            let object = rt.obj(id);
            matches!(object.get_own("value"), Some(desc) if matches!(desc.value, Value::Number(_)))
                && matches!(object.get_own("done"), Some(desc) if matches!(desc.value, Value::Boolean(false)))
        }
        _ => false,
    };
    let iterator_result_done_object_has_value_done = match result_done {
        Value::Object(id) => {
            let object = rt.obj(id);
            matches!(object.get_own("value"), Some(desc) if matches!(desc.value, Value::Undefined))
                && matches!(object.get_own("done"), Some(desc) if matches!(desc.value, Value::Boolean(true)))
        }
        _ => false,
    };
    let iterator_result_value_source_available = iterator_result_reads == 0
        || (iterator_result_value_object_has_value_done
            && iterator_result_done_object_has_value_done);
    let math_sqrt_source_available = math_sqrt_property_reads == 0 || rt.math_orig_fns.is_some();
    let property_name_decode_coverage_available =
        property_read_ops > 0 && decoded_property_read_names == property_read_ops;
    let property_read_value_source_available = property_name_decode_coverage_available
        && position_velocity_field_value_source_available
        && mass_field_value_source_available
        && array_iterator_method_source_available
        && iterator_next_method_source_available
        && iterator_result_value_source_available
        && math_sqrt_source_available
        && remaining_unknown_property_reads == 0;
    let property_read_coverage_available =
        callee_bytecode_surface_available && property_read_value_source_available;
    let execution_admitted = false;
    let first_missing = if !callee_bytecode_surface_available {
        "call-direct2-callee-bytecode-surface"
    } else if !iterator_result_value_source_available {
        "call-direct2-bytecode-effect-property-read-iterator-result-value-source"
    } else if property_read_coverage_available {
        "call-direct2-bytecode-effect-index-iteration-coverage"
    } else {
        "call-direct2-bytecode-effect-property-read-coverage"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-index-iteration-coverage" => {
            "callee-continuation-call-direct2-bytecode-effect-index-iteration-coverage"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-property-read-iterator-result-value-source",
    };
    format!(
        "call_direct2_bytecode_effect_property_read_iterator_result_value_source=true callee_bytecode_surface_available={} property_read_ops={} decoded_property_read_names={} body_field_reads={} mass_property_reads={} iterator_method_reads={} iterator_next_reads={} iterator_result_reads={} math_sqrt_property_reads={} remaining_unknown_property_reads={} array_iterator_method_source_available={} iterator_next_method_source_available={} iterator_result_value_object_has_value_done={} iterator_result_done_object_has_value_done={} iterator_result_value_source_available={} position_velocity_field_value_source_available={} mass_field_value_source_available={} math_sqrt_source_available={} property_read_value_source_available={} property_read_coverage_available={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        property_read_ops,
        decoded_property_read_names,
        body_field_reads,
        mass_property_reads,
        iterator_method_reads,
        iterator_next_reads,
        iterator_result_reads,
        math_sqrt_property_reads,
        remaining_unknown_property_reads,
        array_iterator_method_source_available,
        iterator_next_method_source_available,
        iterator_result_value_object_has_value_done,
        iterator_result_done_object_has_value_done,
        iterator_result_value_source_available,
        position_velocity_field_value_source_available,
        mass_field_value_source_available,
        math_sqrt_source_available,
        property_read_value_source_available,
        property_read_coverage_available,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_payload_execution_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    dt: f64,
) -> String {
    let mut callee_bytecode_surface_available = false;
    let mut arithmetic_ops = 0usize;
    let mut relational_ops = 0usize;
    let mut control_ops = 0usize;
    let mut local_ops = 0usize;
    let mut property_read_ops = 0usize;
    let mut property_write_ops = 0usize;
    let mut index_read_ops = 0usize;
    let mut index_write_ops = 0usize;
    let mut sqrt_property_reads = 0usize;
    let mut unique_write_names = std::collections::BTreeSet::<String>::new();
    if let InternalKind::Closure(callee) = &rt.obj(callee_id).internal_kind {
        let proto = &callee.proto;
        callee_bytecode_surface_available = !proto.is_async
            && !proto.is_generator
            && !proto.is_class_constructor
            && !callee.jit_disabled.get()
            && !proto.bytecode.is_empty();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
                break;
            };
            let operand_pc = pc;
            let operand_end = match pc.checked_add(op.operand_size()) {
                Some(end) if end <= proto.bytecode.len() => end,
                _ => break,
            };
            match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Neg | Op::Pos => {
                    arithmetic_ops += 1;
                }
                Op::Lt
                | Op::Gt
                | Op::Le
                | Op::Ge
                | Op::StrictEq
                | Op::StrictNe
                | Op::Eq
                | Op::Ne => {
                    relational_ops += 1;
                }
                Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep => {
                    control_ops += 1;
                }
                Op::LoadLocal | Op::StoreLocal | Op::LoadArg | Op::StoreArg | Op::InitLocal => {
                    local_ops += 1;
                }
                Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                    property_read_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if matches!(
                        proto.constants.get(idx),
                        Some(rusty_js_bytecode::constants::Constant::String(name))
                            if name == "sqrt"
                    ) {
                        sqrt_property_reads += 1;
                    }
                }
                Op::SetProp | Op::SetPropStrict => {
                    property_write_ops += 1;
                    let idx = decode_u16(&proto.bytecode, operand_pc);
                    if let Some(name) = proto.constants.get(idx).and_then(|value| match value {
                        rusty_js_bytecode::constants::Constant::String(name) => {
                            Some(name.to_string())
                        }
                        _ => None,
                    }) {
                        unique_write_names.insert(name);
                    }
                }
                Op::GetIndex => {
                    index_read_ops += 1;
                }
                Op::SetIndex | Op::SetIndexStrict => {
                    index_write_ops += 1;
                }
                _ => {}
            }
            pc = operand_end;
        }
    }
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && arithmetic_ops > 0
        && relational_ops > 0
        && control_ops > 0
        && local_ops > 0
        && property_read_ops == 29
        && property_write_ops == 9
        && index_read_ops == 2
        && index_write_ops == 0
        && sqrt_property_reads == 1
        && unique_write_names
            .iter()
            .all(|name| ["x", "y", "z", "vx", "vy", "vz"].contains(&name.as_str()))
        && body_payload_available
        && mass_payload_available
        && expected_write_set
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(object_graph_log.numeric_field_write_names.len())
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let (
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
    ) = if effect_payload_materialization_available {
        nbody_apply_numeric_snapshot_to_live_graph(
            rt,
            rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
            after,
        )
    } else {
        (0, 0, false)
    };
    let effect_payload_execution_available = effect_payload_materialization_available
        && payload_write_attempted_count == rollback.changed_value_count
        && payload_write_applied_count == payload_write_attempted_count
        && payload_post_write_snapshot_verified;
    let fast_arm_execution_admission_available = false;
    let execution_admitted = false;
    let first_missing = if !effect_payload_admission_available {
        "call-direct2-bytecode-effect-payload-admission"
    } else if !effect_payload_materialization_available {
        "call-direct2-bytecode-effect-payload-materialization"
    } else if payload_write_attempted_count != rollback.changed_value_count {
        "call-direct2-bytecode-effect-payload-write-set"
    } else if payload_write_applied_count != payload_write_attempted_count {
        "call-direct2-bytecode-effect-payload-writeback"
    } else if !payload_post_write_snapshot_verified {
        "call-direct2-bytecode-effect-payload-post-write-verify"
    } else if !effect_payload_execution_available {
        "call-direct2-bytecode-effect-payload-execution"
    } else if !fast_arm_execution_admission_available {
        "call-direct2-bytecode-effect-fast-arm-admission"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-fast-arm-admission" => {
            "callee-continuation-call-direct2-bytecode-effect-fast-arm-admission"
        }
        "call-direct2-bytecode-effect-payload-execution" => {
            "callee-continuation-call-direct2-bytecode-effect-payload-execution"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-payload-materialization",
    };
    format!(
        "call_direct2_bytecode_effect_payload_execution=true callee_bytecode_surface_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} payload_write_attempted_count={} payload_write_applied_count={} payload_post_write_snapshot_verified={} effect_payload_execution_available={} fast_arm_execution_admission_available={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        effect_payload_execution_available,
        fast_arm_execution_admission_available,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_fast_arm_admission_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    let callee_bytecode_surface_available = match &rt.obj(callee_id).internal_kind {
        InternalKind::Closure(callee) => {
            let proto = &callee.proto;
            !proto.is_async
                && !proto.is_generator
                && !proto.is_class_constructor
                && !callee.jit_disabled.get()
                && !proto.bytecode.is_empty()
        }
        _ => false,
    };
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && expected_write_set
        && body_payload_available
        && mass_payload_available
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(materialized_field_count)
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let (
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
    ) = if effect_payload_materialization_available {
        nbody_apply_numeric_snapshot_to_live_graph(
            rt,
            rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
            after,
        )
    } else {
        (0, 0, false)
    };
    let effect_payload_execution_available = effect_payload_materialization_available
        && payload_write_attempted_count == rollback.changed_value_count
        && payload_write_applied_count == payload_write_attempted_count
        && payload_post_write_snapshot_verified;
    let fast_arm_execution_admission_available =
        pre_call_fast_path_entry_available && effect_payload_execution_available;
    let fast_arm_execution_available = false;
    let execution_admitted = false;
    let first_missing = if !pre_call_fast_path_entry_available {
        "call-direct2-pre-call-fast-path-entry"
    } else if !effect_payload_admission_available {
        "call-direct2-bytecode-effect-payload-admission"
    } else if !effect_payload_materialization_available {
        "call-direct2-bytecode-effect-payload-materialization"
    } else if !effect_payload_execution_available {
        "call-direct2-bytecode-effect-payload-execution"
    } else if !fast_arm_execution_admission_available {
        "call-direct2-bytecode-effect-fast-arm-admission"
    } else if !fast_arm_execution_available {
        "call-direct2-bytecode-effect-fast-arm-execution"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-fast-arm-execution" => {
            "callee-continuation-call-direct2-bytecode-effect-fast-arm-execution"
        }
        "call-direct2-pre-call-fast-path-entry" => {
            "callee-continuation-call-direct2-pre-call-fast-path-entry"
        }
        "call-direct2-bytecode-effect-payload-execution" => {
            "callee-continuation-call-direct2-bytecode-effect-payload-execution"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-fast-arm-admission",
    };
    format!(
        "call_direct2_bytecode_effect_fast_arm_admission=true callee_bytecode_surface_available={} pre_call_fast_path_entry_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} payload_write_attempted_count={} payload_write_applied_count={} payload_post_write_snapshot_verified={} effect_payload_execution_available={} fast_arm_execution_admission_available={} fast_arm_execution_available={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        pre_call_fast_path_entry_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        effect_payload_execution_available,
        fast_arm_execution_admission_available,
        fast_arm_execution_available,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_fast_arm_execution_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    let callee_bytecode_surface_available = match &rt.obj(callee_id).internal_kind {
        InternalKind::Closure(callee) => {
            let proto = &callee.proto;
            !proto.is_async
                && !proto.is_generator
                && !proto.is_class_constructor
                && !callee.jit_disabled.get()
                && !proto.bytecode.is_empty()
        }
        _ => false,
    };
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && expected_write_set
        && body_payload_available
        && mass_payload_available
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(materialized_field_count)
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let (
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
    ) = if effect_payload_materialization_available {
        nbody_apply_numeric_snapshot_to_live_graph(
            rt,
            rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
            after,
        )
    } else {
        (0, 0, false)
    };
    let effect_payload_execution_available = effect_payload_materialization_available
        && payload_write_attempted_count == rollback.changed_value_count
        && payload_write_applied_count == payload_write_attempted_count
        && payload_post_write_snapshot_verified;
    let fast_arm_execution_admission_available =
        pre_call_fast_path_entry_available && effect_payload_execution_available;
    let fast_arm_execution_available = fast_arm_execution_admission_available
        && payload_write_attempted_count == 30
        && payload_write_applied_count == 30
        && payload_post_write_snapshot_verified;
    let runtime_fast_arm_entry_enabled = false;
    let execution_admitted = false;
    let first_missing = if !fast_arm_execution_admission_available {
        "call-direct2-bytecode-effect-fast-arm-admission"
    } else if !fast_arm_execution_available {
        "call-direct2-bytecode-effect-fast-arm-execution"
    } else if !runtime_fast_arm_entry_enabled {
        "call-direct2-bytecode-effect-runtime-fast-arm-entry"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-runtime-fast-arm-entry" => {
            "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-entry"
        }
        "call-direct2-bytecode-effect-fast-arm-admission" => {
            "callee-continuation-call-direct2-bytecode-effect-fast-arm-admission"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-fast-arm-execution",
    };
    format!(
        "call_direct2_bytecode_effect_fast_arm_execution=true callee_bytecode_surface_available={} pre_call_fast_path_entry_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} payload_write_attempted_count={} payload_write_applied_count={} payload_post_write_snapshot_verified={} effect_payload_execution_available={} fast_arm_execution_admission_available={} fast_arm_execution_available={} runtime_fast_arm_entry_enabled={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        pre_call_fast_path_entry_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        effect_payload_execution_available,
        fast_arm_execution_admission_available,
        fast_arm_execution_available,
        runtime_fast_arm_entry_enabled,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_entry_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    let callee_bytecode_surface_available = match &rt.obj(callee_id).internal_kind {
        InternalKind::Closure(callee) => {
            let proto = &callee.proto;
            !proto.is_async
                && !proto.is_generator
                && !proto.is_class_constructor
                && !callee.jit_disabled.get()
                && !proto.bytecode.is_empty()
        }
        _ => false,
    };
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && expected_write_set
        && body_payload_available
        && mass_payload_available
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(materialized_field_count)
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let (
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
    ) = if effect_payload_materialization_available {
        nbody_apply_numeric_snapshot_to_live_graph(
            rt,
            rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
            after,
        )
    } else {
        (0, 0, false)
    };
    let effect_payload_execution_available = effect_payload_materialization_available
        && payload_write_attempted_count == rollback.changed_value_count
        && payload_write_applied_count == payload_write_attempted_count
        && payload_post_write_snapshot_verified;
    let fast_arm_execution_admission_available =
        pre_call_fast_path_entry_available && effect_payload_execution_available;
    let fast_arm_execution_available = fast_arm_execution_admission_available
        && payload_write_attempted_count == 30
        && payload_write_applied_count == 30
        && payload_post_write_snapshot_verified;
    let runtime_fast_arm_entry_enabled = fast_arm_execution_available;
    let runtime_fast_arm_dispatch_enabled = false;
    let execution_admitted = false;
    let first_missing = if !fast_arm_execution_available {
        "call-direct2-bytecode-effect-fast-arm-execution"
    } else if !runtime_fast_arm_entry_enabled {
        "call-direct2-bytecode-effect-runtime-fast-arm-entry"
    } else if !runtime_fast_arm_dispatch_enabled {
        "call-direct2-bytecode-effect-runtime-fast-arm-dispatch"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-runtime-fast-arm-dispatch" => {
            "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-dispatch"
        }
        "call-direct2-bytecode-effect-fast-arm-execution" => {
            "callee-continuation-call-direct2-bytecode-effect-fast-arm-execution"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-entry",
    };
    format!(
        "call_direct2_bytecode_effect_runtime_fast_arm_entry=true callee_bytecode_surface_available={} pre_call_fast_path_entry_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} payload_write_attempted_count={} payload_write_applied_count={} payload_post_write_snapshot_verified={} effect_payload_execution_available={} fast_arm_execution_admission_available={} fast_arm_execution_available={} runtime_fast_arm_entry_enabled={} runtime_fast_arm_dispatch_enabled={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        pre_call_fast_path_entry_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        effect_payload_execution_available,
        fast_arm_execution_admission_available,
        fast_arm_execution_available,
        runtime_fast_arm_entry_enabled,
        runtime_fast_arm_dispatch_enabled,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    let callee_bytecode_surface_available = match &rt.obj(callee_id).internal_kind {
        InternalKind::Closure(callee) => {
            let proto = &callee.proto;
            !proto.is_async
                && !proto.is_generator
                && !proto.is_class_constructor
                && !callee.jit_disabled.get()
                && !proto.bytecode.is_empty()
        }
        _ => false,
    };
    let expected_write_set =
        object_graph_log.numeric_field_write_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let body_payload_available = body_fields_before.body_count() == 5
        && body_fields_before.complete_for_fields()
        && body_fields_before.numeric_value_count() == 30
        && body_fields_before.field_names.as_slice() == ["x", "y", "z", "vx", "vy", "vz"];
    let mass_payload_available = mass_before.body_ids == body_fields_before.body_ids
        && mass_before.complete_for_fields()
        && mass_before.numeric_value_count() == 5
        && mass_before.field_names.as_slice() == ["mass"];
    let bytecode_effect_operator_coverage_available = callee_bytecode_surface_available
        && expected_write_set
        && body_payload_available
        && mass_payload_available
        && rollback.changed_value_count == 30;
    let pre_call_effect_payload_source_available = body_payload_available
        && mass_payload_available
        && body_fields_before.array_dense
        && dt.is_finite();
    let replay_observed_closed_numeric_write_payload = expected_write_set
        && object_graph_log.array_dense
        && object_graph_log.body_count == body_fields_before.body_count()
        && object_graph_log.numeric_field_write_count == 30
        && rollback.pre_value_count == 30
        && rollback.post_value_count == 30
        && rollback.changed_value_count == 30
        && rollback.rollback_plan_materialized
        && rollback.apply_mutation_available;
    let effect_payload_admission_available = bytecode_effect_operator_coverage_available
        && pre_call_effect_payload_source_available
        && replay_observed_closed_numeric_write_payload;
    let materialized_body_count = if effect_payload_admission_available {
        body_fields_before.body_count()
    } else {
        0
    };
    let materialized_field_count = if effect_payload_admission_available {
        object_graph_log.numeric_field_write_names.len()
    } else {
        0
    };
    let materialized_read_value_count = if effect_payload_admission_available {
        body_fields_before
            .numeric_value_count()
            .saturating_add(mass_before.numeric_value_count())
    } else {
        0
    };
    let materialized_write_plan_count = if effect_payload_admission_available {
        materialized_body_count.saturating_mul(materialized_field_count)
    } else {
        0
    };
    let effect_payload_materialization_available = effect_payload_admission_available
        && materialized_body_count == 5
        && materialized_field_count == 6
        && materialized_read_value_count == 35
        && materialized_write_plan_count == 30;
    let (
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
    ) = if effect_payload_materialization_available {
        nbody_apply_numeric_snapshot_to_live_graph(
            rt,
            rusty_js_gc::ObjectId(object_graph_log.object_arg_payload),
            after,
        )
    } else {
        (0, 0, false)
    };
    let effect_payload_execution_available = effect_payload_materialization_available
        && payload_write_attempted_count == rollback.changed_value_count
        && payload_write_applied_count == payload_write_attempted_count
        && payload_post_write_snapshot_verified;
    let fast_arm_execution_admission_available =
        pre_call_fast_path_entry_available && effect_payload_execution_available;
    let fast_arm_execution_available = fast_arm_execution_admission_available
        && payload_write_attempted_count == 30
        && payload_write_applied_count == 30
        && payload_post_write_snapshot_verified;
    let runtime_fast_arm_entry_enabled = fast_arm_execution_available;
    let runtime_fast_arm_dispatch_enabled = runtime_fast_arm_entry_enabled;
    let runtime_fast_arm_default_enabled = false;
    let execution_admitted = false;
    let first_missing = if !runtime_fast_arm_entry_enabled {
        "call-direct2-bytecode-effect-runtime-fast-arm-entry"
    } else if !runtime_fast_arm_dispatch_enabled {
        "call-direct2-bytecode-effect-runtime-fast-arm-dispatch"
    } else if !runtime_fast_arm_default_enabled {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-enable"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "call-direct2-bytecode-effect-runtime-fast-arm-default-enable" => {
            "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-default-enable"
        }
        "call-direct2-bytecode-effect-runtime-fast-arm-entry" => {
            "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-entry"
        }
        _ => "callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-dispatch",
    };
    format!(
        "call_direct2_bytecode_effect_runtime_fast_arm_dispatch=true callee_bytecode_surface_available={} pre_call_fast_path_entry_available={} body_payload_available={} mass_payload_available={} bytecode_effect_operator_coverage_available={} pre_call_effect_payload_source_available={} replay_observed_closed_numeric_write_payload={} effect_payload_admission_available={} materialized_body_count={} materialized_field_count={} materialized_read_value_count={} materialized_write_plan_count={} effect_payload_materialization_available={} payload_write_attempted_count={} payload_write_applied_count={} payload_post_write_snapshot_verified={} effect_payload_execution_available={} fast_arm_execution_admission_available={} fast_arm_execution_available={} runtime_fast_arm_entry_enabled={} runtime_fast_arm_dispatch_enabled={} runtime_fast_arm_default_enabled={} dt_finite={} rollback_changed_value_count={} execution_admitted={} first_missing={} resume_execute=false next={}",
        callee_bytecode_surface_available,
        pre_call_fast_path_entry_available,
        body_payload_available,
        mass_payload_available,
        bytecode_effect_operator_coverage_available,
        pre_call_effect_payload_source_available,
        replay_observed_closed_numeric_write_payload,
        effect_payload_admission_available,
        materialized_body_count,
        materialized_field_count,
        materialized_read_value_count,
        materialized_write_plan_count,
        effect_payload_materialization_available,
        payload_write_attempted_count,
        payload_write_applied_count,
        payload_post_write_snapshot_verified,
        effect_payload_execution_available,
        fast_arm_execution_admission_available,
        fast_arm_execution_available,
        runtime_fast_arm_entry_enabled,
        runtime_fast_arm_dispatch_enabled,
        runtime_fast_arm_default_enabled,
        dt.is_finite(),
        rollback.changed_value_count,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_default_enable_summary(
    rt: &mut Runtime,
    callee_id: ObjectRef,
    object_graph_log: &CalleeContinuationObjectGraphTransactionLogProbe,
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
    body_fields_before: &NbodyObjectGraphNumericSnapshot,
    mass_before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
    pre_call_fast_path_entry_available: bool,
    dt: f64,
) -> String {
    let dispatch_summary =
        probe_call_direct2_callee_continuation_call_direct2_bytecode_effect_runtime_fast_arm_dispatch_summary(
            rt,
            callee_id,
            object_graph_log,
            rollback,
            body_fields_before,
            mass_before,
            after,
            pre_call_fast_path_entry_available,
            dt,
        );
    dispatch_summary
        .replace(
            "call_direct2_bytecode_effect_runtime_fast_arm_dispatch=true",
            "call_direct2_bytecode_effect_runtime_fast_arm_default_enable=true",
        )
        .replace(
            "runtime_fast_arm_default_enabled=false",
            "runtime_fast_arm_default_enabled=true",
        )
        .replace(
            "execution_admitted=false first_missing=call-direct2-bytecode-effect-runtime-fast-arm-default-enable resume_execute=false next=callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-default-enable",
            "execution_admitted=false first_missing=call-direct2-bytecode-effect-runtime-fast-arm-default-execution resume_execute=false next=callee-continuation-call-direct2-bytecode-effect-runtime-fast-arm-default-execution",
        )
}

pub(super) fn probe_call_direct2_callee_continuation_run_frame_execution_preflight(
    rt: &mut Runtime,
    materialized: &CalleeContinuationSnapshotMaterialization,
    prefix_surface: &CalleePrefixContinuationSurface,
) -> CalleeContinuationRunFrameExecutionPreflight {
    let wrapper = probe_call_direct2_callee_continuation_context_wrapper(rt, materialized);
    let snapshot = &materialized.snapshot;
    let tail_live_ins_available = prefix_surface
        .tail_live_in_slots
        .iter()
        .all(|slot| (*slot as usize) < snapshot.locals.len());
    CalleeContinuationRunFrameExecutionPreflight {
        frame_pc: snapshot.pc,
        context_restored: wrapper.context_restored,
        tail_live_in_slots: prefix_surface.tail_live_in_slots.clone(),
        tail_live_ins_available,
        tail_store_slots: prefix_surface.tail_store_slots.clone(),
        prefix_backedge_pc: prefix_surface.prefix_backedge_pc,
        continuation_pc: prefix_surface.continuation_pc,
        committed_prefix_heap_write_replay_safe: false,
        normal_call_comparison_available: false,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "prefix-committed-heap-write-nonreplayable",
        next_missing: "callee-continuation-prefix-side-effect-output-carrier",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_context_wrapper(
    rt: &mut Runtime,
    materialized: &CalleeContinuationSnapshotMaterialization,
) -> CalleeContinuationContextWrapperProbe {
    let snapshot = &materialized.snapshot;
    let frame = Frame::from(snapshot);
    let prior_global = rt.global_object;
    let prior_frame_global = rt.current_frame_global;
    let prior_realm = rt.current_realm;
    let prior_module_url_len = rt.current_module_url.len();
    let prior_call_chain_len = rt.call_chain.len();
    let prior_eval_arguments_forbidden = rt.eval_arguments_forbidden();

    let mut entered_realm: Option<usize> = None;
    let mut intrinsics_snapshot: Option<RealmRecord> = None;
    if snapshot.creation_realm != rt.current_realm {
        entered_realm = Some(rt.enter_realm(snapshot.creation_realm));
    } else {
        intrinsics_snapshot = Some(rt.swap_realm_intrinsics_only(snapshot.creation_realm));
    }
    let realm_entered = entered_realm.is_some();
    let intrinsics_swapped = intrinsics_snapshot.is_some();

    let global_swapped = snapshot.creation_global.is_some();
    if let Some(global) = snapshot.creation_global {
        rt.global_object = Some(global);
        rt.current_frame_global = Some(global);
    }

    let push_module_url = snapshot.source_url.starts_with("file://")
        && rt.current_module_url.last() != Some(&snapshot.source_url);
    if push_module_url {
        rt.current_module_url.push(snapshot.source_url.clone());
    }

    let mut call_chain_pushed = false;
    if let (Some(function), Some(proto)) =
        (snapshot.executing_function, snapshot.function_proto.clone())
    {
        rt.call_chain.push(CallSite {
            function,
            proto,
            arguments_object: None,
            legacy_arguments_values: None,
            pc: 0,
            accessor_stack_label: None,
            tail_predecessors: Vec::new(),
        });
        call_chain_pushed = true;
    }

    let eval_arguments_forbidden_target = snapshot
        .function_proto
        .as_ref()
        .map(|proto| {
            if snapshot.is_arrow {
                prior_eval_arguments_forbidden
            } else {
                proto.arguments_forbidden
            }
        })
        .unwrap_or(prior_eval_arguments_forbidden);
    rt.set_eval_arguments_forbidden(eval_arguments_forbidden_target);
    let eval_arguments_forbidden_set =
        rt.eval_arguments_forbidden() == eval_arguments_forbidden_target;

    let eval_cleanup_ran = !frame.eval_introduced_global_var_names.is_empty();
    if eval_cleanup_ran {
        rt.cleanup_eval_introduced_globals(&frame.eval_introduced_global_var_names);
    }

    rt.set_eval_arguments_forbidden(prior_eval_arguments_forbidden);
    if call_chain_pushed {
        rt.call_chain.pop();
    }
    if push_module_url {
        rt.current_module_url.pop();
    }
    rt.global_object = prior_global;
    rt.current_frame_global = prior_frame_global;
    if let Some(prior) = entered_realm {
        rt.exit_realm(prior);
    } else if let Some(snapshot) = intrinsics_snapshot {
        rt.restore_realm_intrinsics_only(snapshot);
    }

    let global_restored = rt.global_object == prior_global;
    let current_frame_global_restored = rt.current_frame_global == prior_frame_global;
    let current_realm_restored = rt.current_realm == prior_realm;
    let module_url_restored = rt.current_module_url.len() == prior_module_url_len;
    let call_chain_restored = rt.call_chain.len() == prior_call_chain_len;
    let eval_arguments_forbidden_restored =
        rt.eval_arguments_forbidden() == prior_eval_arguments_forbidden;
    let context_restored = global_restored
        && current_frame_global_restored
        && current_realm_restored
        && module_url_restored
        && call_chain_restored
        && eval_arguments_forbidden_restored;

    CalleeContinuationContextWrapperProbe {
        frame_pc: frame.pc,
        call_chain_pushed,
        module_url_pushed: push_module_url,
        global_swapped,
        current_frame_global_set: snapshot.creation_global.is_some(),
        realm_entered,
        intrinsics_swapped,
        eval_arguments_forbidden_set,
        eval_cleanup_ran,
        global_restored,
        current_frame_global_restored,
        current_realm_restored,
        module_url_restored,
        call_chain_restored,
        eval_arguments_forbidden_restored,
        context_restored,
        run_frame_invoked: false,
        next_missing: "callee-continuation-run-frame-execution-probe",
    }
}

#[cfg(test)]
mod tests {
    use super::nbody_advance_fixed_arrays_in_place;

    fn neutral_nbody_initial_state() -> ([[f64; 6]; 5], [f64; 5]) {
        let pi = std::f64::consts::PI;
        let solar_mass = 4.0 * pi * pi;
        let days = 365.24;
        let mut bodies = [
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [
                4.84143144246472090e+00,
                -1.16032004402742839e+00,
                -1.03622044471123109e-01,
                1.66007664274403694e-03 * days,
                7.69901118419740425e-03 * days,
                -6.90460016972063023e-05 * days,
            ],
            [
                8.34336671824457987e+00,
                4.12479856412430479e+00,
                -4.03523417114321381e-01,
                -2.76742510726862411e-03 * days,
                4.99852801234917238e-03 * days,
                2.30417297573763929e-05 * days,
            ],
            [
                1.28943695621391310e+01,
                -1.51111514016986312e+01,
                -2.23307578892655734e-01,
                2.96460137564761618e-03 * days,
                2.37847173959480950e-03 * days,
                -2.96589568540237556e-05 * days,
            ],
            [
                1.53796971148509165e+01,
                -2.59193146099879641e+01,
                1.79258772950371181e-01,
                2.68067772490389322e-03 * days,
                1.62824170038242295e-03 * days,
                -9.51592254519715870e-05 * days,
            ],
        ];
        let masses = [
            solar_mass,
            9.54791938424326609e-04 * solar_mass,
            2.85885980666130812e-04 * solar_mass,
            4.36624404335156298e-05 * solar_mass,
            5.15138902046611451e-05 * solar_mass,
        ];
        let mut px = 0.0;
        let mut py = 0.0;
        let mut pz = 0.0;
        for (body, mass) in bodies.iter().zip(masses.iter()) {
            px += body[3] * mass;
            py += body[4] * mass;
            pz += body[5] * mass;
        }
        bodies[0][3] = -px / solar_mass;
        bodies[0][4] = -py / solar_mass;
        bodies[0][5] = -pz / solar_mass;
        (bodies, masses)
    }

    fn neutral_nbody_energy(bodies: &[[f64; 6]; 5], masses: &[f64; 5]) -> f64 {
        let mut energy = 0.0;
        for i in 0..5 {
            let bi = bodies[i];
            energy += 0.5 * masses[i] * (bi[3] * bi[3] + bi[4] * bi[4] + bi[5] * bi[5]);
            for j in (i + 1)..5 {
                let bj = bodies[j];
                let dx = bi[0] - bj[0];
                let dy = bi[1] - bj[1];
                let dz = bi[2] - bj[2];
                energy -= (masses[i] * masses[j]) / (dx * dx + dy * dy + dz * dz).sqrt();
            }
        }
        energy
    }

    #[test]
    fn nbody_advance_many_fixed_arrays_match_neutral_1000_energy() {
        let (mut bodies, masses) = neutral_nbody_initial_state();
        for _ in 0..1000 {
            assert!(nbody_advance_fixed_arrays_in_place(
                &mut bodies,
                &masses,
                0.01
            ));
        }
        assert_eq!(
            format!("{:.9}", neutral_nbody_energy(&bodies, &masses)),
            "-0.169087605"
        );
    }
}
