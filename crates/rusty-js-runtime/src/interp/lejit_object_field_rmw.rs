
use super::bytecode_utils::{
    instruction_pcs, local_operand_at, next_pc_after, op_at_pc, op_trace_detail,
};
use super::describe_runtime_error_for_entry_deopt;
use super::describe_value_for_diag;
use super::lejit_entry_deopt::entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class;
use super::lejit_env::lejit_entry_trace_enabled;
use super::lejit_telemetry::record_lejit_entry_compiled_invoke_phase_timing;
use super::{
    with_current_osr_owned_string_results, Frame, FrameSnapshot, Runtime, RuntimeError,
    TemporaryValueRootGuard,
};
use crate::value::Value;
use rusty_js_bytecode::op::Op;
use std::time::Instant;

pub(super) fn direct_object_field_rmw_pre_write_runtime_resume_consumer_policy(
    state: &rusty_js_jit::DeoptRecoveredState,
    object_local_slots: &[usize],
    numeric_local_slots: &[usize],
) -> Option<DirectObjectFieldRmwPreWriteRuntimeResumeConsumerPolicy> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) || state.stack_values.len() != 2
    {
        return None;
    }

    let mut materialized_local_slots = state
        .local_values
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    materialized_local_slots.sort_unstable();
    materialized_local_slots.dedup();

    let mut object_local_slots = object_local_slots.to_vec();
    object_local_slots.sort_unstable();
    object_local_slots.dedup();
    let mut numeric_local_slots = numeric_local_slots.to_vec();
    numeric_local_slots.sort_unstable();
    numeric_local_slots.dedup();

    let has_mixed_domain_payload =
        !object_local_slots.is_empty() && !numeric_local_slots.is_empty();
    let stack_contains_receiver_value_operands = state.stack_values.len() == 2;
    Some(DirectObjectFieldRmwPreWriteRuntimeResumeConsumerPolicy {
        resume_pc: state.resume_pc as usize,
        object_local_slots,
        numeric_local_slots,
        materialized_local_slots,
        stack_value_count: state.stack_values.len(),
        stack_contains_receiver_value_operands,
        side_effecting_prefix_commits_before_deopt: true,
        whole_call_fallback_duplicates_prefix_writes: true,
        current_default_runframe_allowed: false,
        requires_deopt_state_resume: true,
        requires_mixed_domain_value_recovery: has_mixed_domain_payload,
        ready_for_execution: false,
        next_owner: "derive-standard-entry-mixed-domain-deopt-state-resume-consumer",
    })
}

pub(super) fn direct_object_field_rmw_default_resume_policy_allowed(
    deopt_state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if deopt_state.resume_pc == 0 {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == deopt_state.resume_pc && map.ready_for_mixed_domain_frame_snapshot
    }) else {
        return false;
    };
    let stackless_rmw = deopt_state.stack_values.is_empty()
        && domain_map.object_stack_indices.is_empty()
        && domain_map.f64_bits_stack_indices.is_empty();
    let stackful_prewrite_rmw = deopt_state.stack_values.len() == 2
        && domain_map.object_stack_indices.len() == 1
        && domain_map.f64_bits_stack_indices.len() == 1
        && domain_map.object_stack_indices[0] != domain_map.f64_bits_stack_indices[0];
    stackless_rmw || stackful_prewrite_rmw
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwPairedHelperExit {
    pub(super) prewrite_resume_pc: u32,
    pub(super) prewrite_source_pc: usize,
    pub(super) postwrite_resume_pc: u32,
    pub(super) postwrite_source_pc: usize,
    pub(super) prewrite_local_count: usize,
    pub(super) postwrite_local_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwPairedHelperTransactionContract {
    pub(super) pairs: Vec<DirectObjectFieldRmwPairedHelperExit>,
    pub(super) prewrite_setprop_replay_proven: bool,
    pub(super) postwrite_pop_no_replay_proven: bool,
    pub(super) helper_pairs_are_bijective: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn direct_object_field_rmw_paired_helper_transaction_contract(
    source_bytecode: &[u8],
    source_entry_pc: usize,
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> Option<DirectObjectFieldRmwPairedHelperTransactionContract> {
    let helper = rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let mut prewrite = Vec::new();
    let mut postwrite = Vec::new();

    for (site_index, site) in deopt_sites.iter().enumerate() {
        if deopt_sites[..site_index]
            .iter()
            .any(|prior| prior.resume_pc == site.resume_pc)
            || !matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == helper
            )
        {
            return None;
        }
        match (site.stack_depth, site.stack_slots.len()) {
            (2, 2) => prewrite.push(site),
            (0, 0) => postwrite.push(site),
            _ => return None,
        }
    }

    if prewrite.is_empty() || prewrite.len() != postwrite.len() {
        return None;
    }

    let mut pairs = Vec::with_capacity(prewrite.len());
    for prewrite_site in &prewrite {
        let prewrite_pc = source_entry_pc.checked_add(prewrite_site.resume_pc as usize)?;
        if !matches!(
            op_at_pc(source_bytecode, prewrite_pc),
            Some(Op::SetProp | Op::SetPropStrict)
        ) {
            return None;
        }
        let postwrite_pc = next_pc_after(source_bytecode, prewrite_pc)?;
        if op_at_pc(source_bytecode, postwrite_pc) != Some(Op::Pop) {
            return None;
        }
        let matching_postwrite = postwrite
            .iter()
            .filter(|site| {
                source_entry_pc
                    .checked_add(site.resume_pc as usize)
                    .is_some_and(|source_pc| source_pc == postwrite_pc)
            })
            .collect::<Vec<_>>();
        if matching_postwrite.len() != 1 {
            return None;
        }
        pairs.push(DirectObjectFieldRmwPairedHelperExit {
            prewrite_resume_pc: prewrite_site.resume_pc,
            prewrite_source_pc: prewrite_pc,
            postwrite_resume_pc: matching_postwrite[0].resume_pc,
            postwrite_source_pc: postwrite_pc,
            prewrite_local_count: prewrite_site.live_locals.len(),
            postwrite_local_count: matching_postwrite[0].live_locals.len(),
        });
    }

    let helper_pairs_are_bijective = postwrite.iter().all(|postwrite_site| {
        pairs
            .iter()
            .filter(|pair| pair.postwrite_resume_pc == postwrite_site.resume_pc)
            .count()
            == 1
    });
    helper_pairs_are_bijective.then_some(DirectObjectFieldRmwPairedHelperTransactionContract {
        pairs,
        prewrite_setprop_replay_proven: true,
        postwrite_pop_no_replay_proven: true,
        helper_pairs_are_bijective,
        ready_for_execution: false,
        next_owner: "derive-paired-rmw-prewrite-replay-postwrite-no-replay-recovery-consumer",
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PairedObjectFieldRmwRuntimeRecoveryContract {
    pub(super) resume_pc: usize,
    pub(super) action: rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction,
    pub(super) local_values: Vec<(usize, Value)>,
    pub(super) stack_values: Vec<Value>,
    pub(super) receiver_object_id: Option<rusty_js_gc::ObjectId>,
    pub(super) replay_required: bool,
    pub(super) replay_forbidden: bool,
    pub(super) receiver_rooting_required: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn paired_object_field_rmw_runtime_recovery_contract(
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    state: &rusty_js_jit::DeoptRecoveredState,
    base_snapshot_locals: &[Value],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<PairedObjectFieldRmwRuntimeRecoveryContract> {
    if plan.ready_for_execution {
        return None;
    }
    let row = plan
        .rows
        .iter()
        .filter(|row| row.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    if row.len() != 1 {
        return None;
    }
    let row = row[0];
    let domain_map = domain_maps
        .iter()
        .filter(|map| map.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    if domain_map.len() != 1 || !domain_map[0].ready_for_mixed_domain_frame_snapshot {
        return None;
    }
    let domain_map = domain_map[0];
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        state,
        base_snapshot_locals,
        &domain_map
            .object_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .numeric_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .f64_bits_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .object_stack_indices
            .iter()
            .map(|index| usize::from(*index))
            .collect::<Vec<_>>(),
        &domain_map
            .f64_bits_stack_indices
            .iter()
            .map(|index| usize::from(*index))
            .collect::<Vec<_>>(),
        &domain_map
            .owned_string_stack_indices
            .iter()
            .map(|index| usize::from(*index))
            .collect::<Vec<_>>(),
    )?;
    if !values.ready_for_frame_resume || values.ready_for_default_execution {
        return None;
    }

    match row.action {
        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
            if state.stack_values.len() == 2
                && row.object_stack_indices.len() == 1
                && row.f64_bits_stack_indices.len() == 1
                && row.object_stack_indices[0] != row.f64_bits_stack_indices[0]
                && domain_map.object_stack_indices == row.object_stack_indices
                && domain_map.f64_bits_stack_indices == row.f64_bits_stack_indices =>
        {
            let receiver_index = usize::from(row.object_stack_indices[0]);
            let value_index = usize::from(row.f64_bits_stack_indices[0]);
            let receiver_object_id = match values.stack_values.get(receiver_index)? {
                Value::Object(receiver_object_id) => *receiver_object_id,
                _ => return None,
            };
            if !matches!(values.stack_values.get(value_index)?, Value::Number(_)) {
                return None;
            }
            Some(PairedObjectFieldRmwRuntimeRecoveryContract {
                resume_pc: values.resume_pc,
                action: row.action.clone(),
                local_values: values.local_values,
                stack_values: values.stack_values,
                receiver_object_id: Some(receiver_object_id),
                replay_required: true,
                replay_forbidden: false,
                receiver_rooting_required: true,
                ready_for_execution: false,
                next_owner: "derive-paired-rmw-rooted-prewrite-replay-transaction",
            })
        }
        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
            if state.stack_values.is_empty()
                && row.object_stack_indices.is_empty()
                && row.f64_bits_stack_indices.is_empty()
                && domain_map.object_stack_indices.is_empty()
                && domain_map.f64_bits_stack_indices.is_empty()
                && domain_map.owned_string_stack_indices.is_empty()
                && values.stack_values.is_empty() =>
        {
            Some(PairedObjectFieldRmwRuntimeRecoveryContract {
                resume_pc: values.resume_pc,
                action: row.action.clone(),
                local_values: values.local_values,
                stack_values: values.stack_values,
                receiver_object_id: None,
                replay_required: false,
                replay_forbidden: true,
                receiver_rooting_required: false,
                ready_for_execution: false,
                next_owner: "derive-paired-rmw-postwrite-pop-resume-transaction",
            })
        }
        _ => None,
    }
}

pub(super) struct PairedObjectFieldRmwRootedPrewriteRecovery {
    pub(super) resume_pc: usize,
    pub(super) receiver_object_id: rusty_js_gc::ObjectId,
    pub(super) property_value: Value,
    pub(super) receiver_rooted: bool,
    pub(super) replay_required: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
    _receiver_root: TemporaryValueRootGuard,
}

pub(super) fn paired_object_field_rmw_rooted_prewrite_recovery(
    rt: &mut Runtime,
    recovery: &PairedObjectFieldRmwRuntimeRecoveryContract,
) -> Option<PairedObjectFieldRmwRootedPrewriteRecovery> {
    if !matches!(
        recovery.action,
        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
    ) || !recovery.replay_required
        || recovery.replay_forbidden
        || !recovery.receiver_rooting_required
        || recovery.ready_for_execution
        || recovery.stack_values.len() != 2
    {
        return None;
    }
    let receiver_object_id = recovery.receiver_object_id?;
    let receiver_count = recovery
        .stack_values
        .iter()
        .filter(|value| matches!(value, Value::Object(id) if *id == receiver_object_id))
        .count();
    let property_values = recovery
        .stack_values
        .iter()
        .filter(|value| matches!(value, Value::Number(_)))
        .collect::<Vec<_>>();
    if receiver_count != 1 || property_values.len() != 1 {
        return None;
    }
    let receiver = Value::Object(receiver_object_id);
    let receiver_root = rt.push_temporary_value_roots(std::slice::from_ref(&receiver));
    Some(PairedObjectFieldRmwRootedPrewriteRecovery {
        resume_pc: recovery.resume_pc,
        receiver_object_id,
        property_value: (*property_values[0]).clone(),
        receiver_rooted: true,
        replay_required: true,
        ready_for_execution: false,
        next_owner: "derive-paired-rmw-prewrite-replay-resume-transaction",
        _receiver_root: receiver_root,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PairedObjectFieldRmwRecoveryJoin {
    pub(super) prewrite_resume_pc: usize,
    pub(super) postwrite_resume_pc: usize,
    pub(super) rooted_prewrite_replay: bool,
    pub(super) postwrite_replay_forbidden: bool,
    pub(super) all_pair_actions_accounted_for: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn paired_object_field_rmw_recovery_join(
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    prewrite: &PairedObjectFieldRmwRootedPrewriteRecovery,
    postwrite: &PairedObjectFieldRmwRuntimeRecoveryContract,
) -> Option<PairedObjectFieldRmwRecoveryJoin> {
    if plan.ready_for_execution
        || plan.prewrite_replay_count == 0
        || plan.prewrite_replay_count != plan.postwrite_no_replay_count
        || plan.rows.len() != plan.prewrite_replay_count.saturating_mul(2)
        || plan.pairs.len() != plan.prewrite_replay_count
        || !prewrite.receiver_rooted
        || !prewrite.replay_required
        || prewrite.ready_for_execution
        || !matches!(
            postwrite.action,
            rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
        )
        || postwrite.replay_required
        || !postwrite.replay_forbidden
        || postwrite.receiver_rooting_required
        || postwrite.ready_for_execution
        || !postwrite.stack_values.is_empty()
    {
        return None;
    }
    let prewrite_row_count = plan
        .rows
        .iter()
        .filter(|row| {
            row.resume_pc as usize == prewrite.resume_pc
                && matches!(
                    row.action,
                    rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
                )
        })
        .count();
    let postwrite_row_count = plan
        .rows
        .iter()
        .filter(|row| {
            row.resume_pc as usize == postwrite.resume_pc
                && matches!(
                    row.action,
                    rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
                )
        })
        .count();
    let exact_pair_count = plan
        .pairs
        .iter()
        .filter(|pair| {
            pair.prewrite_resume_pc as usize == prewrite.resume_pc
                && pair.postwrite_resume_pc as usize == postwrite.resume_pc
        })
        .count();
    if prewrite_row_count != 1 || postwrite_row_count != 1 || exact_pair_count != 1 {
        return None;
    }
    Some(PairedObjectFieldRmwRecoveryJoin {
        prewrite_resume_pc: prewrite.resume_pc,
        postwrite_resume_pc: postwrite.resume_pc,
        rooted_prewrite_replay: true,
        postwrite_replay_forbidden: true,
        all_pair_actions_accounted_for: true,
        ready_for_execution: false,
        next_owner: "derive-paired-rmw-interpreter-resume-transaction",
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PairedObjectFieldRmwActionRecoveryAdmission {
    pub(super) action: rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction,
    pub(super) resume_pc: usize,
    pub(super) counterpart_resume_pc: usize,
    pub(super) rooted_prewrite_replay: bool,
    pub(super) postwrite_replay_forbidden: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn paired_object_field_rmw_action_recovery_admission(
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    recovery: &PairedObjectFieldRmwRuntimeRecoveryContract,
    rooted_prewrite: Option<&PairedObjectFieldRmwRootedPrewriteRecovery>,
) -> Option<PairedObjectFieldRmwActionRecoveryAdmission> {
    if plan.ready_for_execution
        || recovery.ready_for_execution
        || plan.pairs.len() != plan.prewrite_replay_count
        || plan.prewrite_replay_count != plan.postwrite_no_replay_count
    {
        return None;
    }
    let (counterpart_resume_pc, rooted_prewrite_replay, postwrite_replay_forbidden) =
        match recovery.action {
            rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp => {
                let rooted = rooted_prewrite?;
                if !rooted.receiver_rooted
                    || !rooted.replay_required
                    || rooted.ready_for_execution
                    || rooted.resume_pc != recovery.resume_pc
                    || !recovery.replay_required
                    || recovery.replay_forbidden
                    || !recovery.receiver_rooting_required
                {
                    return None;
                }
                let pairs = plan
                    .pairs
                    .iter()
                    .filter(|pair| pair.prewrite_resume_pc as usize == recovery.resume_pc)
                    .collect::<Vec<_>>();
                if pairs.len() != 1 {
                    return None;
                }
                (pairs[0].postwrite_resume_pc as usize, true, false)
            }
            rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay => {
                if rooted_prewrite.is_some()
                    || recovery.replay_required
                    || !recovery.replay_forbidden
                    || recovery.receiver_rooting_required
                    || !recovery.stack_values.is_empty()
                {
                    return None;
                }
                let pairs = plan
                    .pairs
                    .iter()
                    .filter(|pair| pair.postwrite_resume_pc as usize == recovery.resume_pc)
                    .collect::<Vec<_>>();
                if pairs.len() != 1 {
                    return None;
                }
                (pairs[0].prewrite_resume_pc as usize, false, true)
            }
        };
    let counterpart_count = plan
        .rows
        .iter()
        .filter(|row| match recovery.action {
            rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp => {
                row.resume_pc as usize == counterpart_resume_pc
                    && matches!(
                        row.action,
                        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
                    )
            }
            rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay => {
                row.resume_pc as usize == counterpart_resume_pc
                    && matches!(
                        row.action,
                        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
                    )
            }
        })
        .count();
    (counterpart_count == 1).then_some(PairedObjectFieldRmwActionRecoveryAdmission {
        action: recovery.action.clone(),
        resume_pc: recovery.resume_pc,
        counterpart_resume_pc,
        rooted_prewrite_replay,
        postwrite_replay_forbidden,
        ready_for_execution: false,
        next_owner: "derive-paired-rmw-action-specific-runframe-resume-adapter",
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PairedObjectFieldRmwTransactionRowIdentity {
    pub(super) occurrence: u64,
    pub(super) pair_index: usize,
    pub(super) action: rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction,
    pub(super) resume_pc: usize,
    pub(super) counterpart_resume_pc: usize,
    pub(super) default_execution_allowed: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn paired_object_field_rmw_transaction_row_identity(
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    admission: &PairedObjectFieldRmwActionRecoveryAdmission,
    occurrence: u64,
    previous_occurrence: Option<u64>,
) -> Option<PairedObjectFieldRmwTransactionRowIdentity> {
    use rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction;

    if plan.ready_for_execution
        || admission.ready_for_execution
        || occurrence == 0
        || previous_occurrence.is_some_and(|previous| occurrence <= previous)
        || plan.pairs.len() != plan.prewrite_replay_count
        || plan.prewrite_replay_count != plan.postwrite_no_replay_count
    {
        return None;
    }
    let pairs = plan
        .pairs
        .iter()
        .enumerate()
        .filter(|(_, pair)| match admission.action {
            PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp => {
                pair.prewrite_resume_pc as usize == admission.resume_pc
                    && pair.postwrite_resume_pc as usize == admission.counterpart_resume_pc
            }
            PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay => {
                pair.postwrite_resume_pc as usize == admission.resume_pc
                    && pair.prewrite_resume_pc as usize == admission.counterpart_resume_pc
            }
        })
        .collect::<Vec<_>>();
    if pairs.len() != 1 {
        return None;
    }
    let (pair_index, pair) = pairs[0];
    let (expected_action, expected_resume_pc, expected_counterpart_resume_pc) =
        match admission.action {
            PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp => (
                PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp,
                pair.prewrite_resume_pc as usize,
                pair.postwrite_resume_pc as usize,
            ),
            PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay => (
                PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay,
                pair.postwrite_resume_pc as usize,
                pair.prewrite_resume_pc as usize,
            ),
        };
    (admission.action == expected_action
        && admission.resume_pc == expected_resume_pc
        && admission.counterpart_resume_pc == expected_counterpart_resume_pc)
        .then_some(PairedObjectFieldRmwTransactionRowIdentity {
            occurrence,
            pair_index,
            action: expected_action,
            resume_pc: expected_resume_pc,
            counterpart_resume_pc: expected_counterpart_resume_pc,
            default_execution_allowed: false,
            next_owner: "derive-paired-rmw-active-transaction-completion-ledger",
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PairedObjectFieldRmwInterleaveStage {
    FirstNormal,
    ForcedPostwrite,
    ForcedPrewrite,
    SecondNormal,
    ThirdNormal,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct PairedObjectFieldRmwInterleaveSchedule {
    next_stage: u8,
}

impl PairedObjectFieldRmwInterleaveSchedule {
    pub(super) fn take_next(
        &mut self,
        force_prewrite: bool,
        include_second_recovery: bool,
    ) -> Option<PairedObjectFieldRmwInterleaveStage> {
        let stage = match self.next_stage {
            0 => PairedObjectFieldRmwInterleaveStage::FirstNormal,
            1 if force_prewrite => PairedObjectFieldRmwInterleaveStage::ForcedPrewrite,
            1 => PairedObjectFieldRmwInterleaveStage::ForcedPostwrite,
            2 => PairedObjectFieldRmwInterleaveStage::SecondNormal,
            3 if include_second_recovery => PairedObjectFieldRmwInterleaveStage::ForcedPostwrite,
            4 if include_second_recovery => PairedObjectFieldRmwInterleaveStage::ThirdNormal,
            _ => return None,
        };
        self.next_stage += 1;
        Some(stage)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct PairedObjectFieldRmwActiveTransactionLedger {
    active: Option<PairedObjectFieldRmwTransactionRowIdentity>,
    last_completed_occurrence: Option<u64>,
}

impl PairedObjectFieldRmwActiveTransactionLedger {
    pub(super) fn begin(&mut self, identity: PairedObjectFieldRmwTransactionRowIdentity) -> bool {
        if identity.default_execution_allowed
            || self.active.is_some()
            || self
                .last_completed_occurrence
                .is_some_and(|completed| identity.occurrence <= completed)
        {
            return false;
        }
        self.active = Some(identity);
        true
    }

    pub(super) fn complete(
        &mut self,
        identity: &PairedObjectFieldRmwTransactionRowIdentity,
    ) -> bool {
        if self.active.as_ref() != Some(identity) {
            return false;
        }
        self.last_completed_occurrence = Some(identity.occurrence);
        self.active = None;
        true
    }

    pub(super) fn last_completed_occurrence(&self) -> Option<u64> {
        self.last_completed_occurrence
    }
}

#[derive(Clone, Debug)]
pub(super) struct PairedObjectFieldRmwMaterializedFrame {
    pub(super) snapshot: FrameSnapshot,
    pub(super) action: rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction,
    pub(super) rooted_prewrite_replay: bool,
    pub(super) postwrite_replay_forbidden: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn paired_object_field_rmw_materialize_frame(
    admission: &PairedObjectFieldRmwActionRecoveryAdmission,
    recovery: &PairedObjectFieldRmwRuntimeRecoveryContract,
    rooted_prewrite: Option<&PairedObjectFieldRmwRootedPrewriteRecovery>,
    base_snapshot: &FrameSnapshot,
    source_entry_pc: usize,
) -> Option<PairedObjectFieldRmwMaterializedFrame> {
    if admission.ready_for_execution
        || recovery.ready_for_execution
        || admission.action != recovery.action
        || admission.resume_pc != recovery.resume_pc
    {
        return None;
    }
    let is_prewrite = matches!(
        recovery.action,
        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
    );
    let rooted_prewrite_replay = if is_prewrite {
        let rooted = rooted_prewrite?;
        rooted.resume_pc == recovery.resume_pc
            && rooted.receiver_rooted
            && rooted.replay_required
            && !rooted.ready_for_execution
            && admission.rooted_prewrite_replay
            && recovery.replay_required
            && !recovery.replay_forbidden
            && recovery.receiver_rooting_required
            && recovery.stack_values.len() == 2
    } else {
        rooted_prewrite.is_none()
    };
    let postwrite_replay_forbidden = if is_prewrite {
        false
    } else {
        matches!(
            recovery.action,
            rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
        ) && admission.postwrite_replay_forbidden
            && !recovery.replay_required
            && recovery.replay_forbidden
            && !recovery.receiver_rooting_required
            && recovery.stack_values.is_empty()
    };
    if !rooted_prewrite_replay && !postwrite_replay_forbidden {
        return None;
    }
    let mut snapshot = base_snapshot.clone();
    for (slot, value) in &recovery.local_values {
        *snapshot.locals.get_mut(*slot)? = value.clone();
    }
    snapshot.operand_stack = recovery.stack_values.clone();

    let source_pc = source_entry_pc.checked_add(recovery.resume_pc)?;
    snapshot.pc = match recovery.action {
        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp => {
            source_pc
        }
        rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay => {
            (op_at_pc(&base_snapshot.bytecode, source_pc) == Some(Op::Pop))
                .then(|| next_pc_after(&base_snapshot.bytecode, source_pc))
                .flatten()?
        }
    };
    Some(PairedObjectFieldRmwMaterializedFrame {
        snapshot,
        action: recovery.action.clone(),
        rooted_prewrite_replay,
        postwrite_replay_forbidden,
        ready_for_execution: false,
        next_owner: "derive-paired-rmw-replay-and-runframe-resume-transaction",
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PairedObjectFieldRmwDispatcherAdmission {
    pub(super) resume_pc: usize,
    pub(super) prewrite_replay: bool,
    pub(super) postwrite_no_replay: bool,
    pub(super) default_execution_forbidden: bool,
}

pub(super) fn paired_object_field_rmw_dispatcher_admission(
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    materialized: &PairedObjectFieldRmwMaterializedFrame,
    opt_in_probe: bool,
) -> Option<PairedObjectFieldRmwDispatcherAdmission> {
    if !opt_in_probe || plan.ready_for_execution || materialized.ready_for_execution {
        return None;
    }
    let prewrite_replay = materialized.rooted_prewrite_replay;
    let postwrite_no_replay = materialized.postwrite_replay_forbidden;
    if prewrite_replay == postwrite_no_replay
        || !plan
            .rows
            .iter()
            .any(|row| row.resume_pc as usize == materialized.snapshot.pc)
    {
        return None;
    }
    Some(PairedObjectFieldRmwDispatcherAdmission {
        resume_pc: materialized.snapshot.pc,
        prewrite_replay,
        postwrite_no_replay,
        default_execution_forbidden: true,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum HeterogeneousRmwOverflowDeoptExitTag {
    PrewriteHelper,
    PostwriteHelper,
    Overflow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct HeterogeneousRmwOverflowDeoptExit {
    pub(super) tag: HeterogeneousRmwOverflowDeoptExitTag,
    pub(super) resume_pc: u32,
    pub(super) local_count: usize,
    pub(super) stack_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct HeterogeneousRmwOverflowDeoptTransactionContract {
    pub(super) prewrite_helper_exits: usize,
    pub(super) postwrite_helper_exits: usize,
    pub(super) overflow_exits: usize,
    pub(super) exits: Vec<HeterogeneousRmwOverflowDeoptExit>,
    pub(super) transaction_domain_map_count: usize,
    pub(super) unrelated_domain_map_count: usize,
    pub(super) complete_domain_map_coverage_proven: bool,
    pub(super) paired_helper_boundary_proven: bool,
    pub(super) helper_pairs_are_bijective: bool,
    pub(super) standalone_overflow_boundary_proven: bool,
    pub(super) prewrite_setprop_replay_proven: bool,
    pub(super) postwrite_pop_continuation_proven: bool,
    pub(super) overflow_init_local_materialization_proven: bool,
    pub(super) recovery_plan_published: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_overflow_deopt_transaction_contract(
    source_bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<HeterogeneousRmwOverflowDeoptTransactionContract> {
    let helper = rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let mut prewrite_helper_exits = 0;
    let mut postwrite_helper_exits = 0;
    let mut overflow_exits = 0;
    let mut exits = Vec::with_capacity(deopt_sites.len());

    for (site_index, site) in deopt_sites.iter().enumerate() {
        if deopt_sites[..site_index]
            .iter()
            .any(|prior| prior.resume_pc == site.resume_pc)
        {
            return None;
        }
        let map_matches = domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc)
            .collect::<Vec<_>>();
        if map_matches.len() != 1 {
            return None;
        }
        let map = map_matches[0];
        if !map.ready_for_mixed_domain_frame_snapshot {
            return None;
        }
        match site.reason {
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == helper && site.stack_depth == 2 && site.stack_slots.len() == 2 =>
            {
                prewrite_helper_exits += 1;
                exits.push(HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper,
                    resume_pc: site.resume_pc,
                    local_count: site.live_locals.len(),
                    stack_count: site.stack_slots.len(),
                });
            }
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == helper && site.stack_depth == 0 && site.stack_slots.is_empty() =>
            {
                postwrite_helper_exits += 1;
                exits.push(HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper,
                    resume_pc: site.resume_pc,
                    local_count: site.live_locals.len(),
                    stack_count: site.stack_slots.len(),
                });
            }
            rusty_js_jit::DeoptReason::IntegerOverflow { op_pc }
                if site.resume_pc == op_pc.saturating_add(1)
                    && site.live_locals.is_empty()
                    && site.stack_depth == 1
                    && site.stack_slots.len() == 1 =>
            {
                overflow_exits += 1;
                exits.push(HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::Overflow,
                    resume_pc: site.resume_pc,
                    local_count: site.live_locals.len(),
                    stack_count: site.stack_slots.len(),
                });
            }
            _ => return None,
        }
    }

    let transaction_domain_map_count = domain_maps
        .iter()
        .filter(|map| {
            deopt_sites
                .iter()
                .any(|site| site.resume_pc == map.resume_pc)
        })
        .count();
    let unrelated_domain_map_count = domain_maps.len() - transaction_domain_map_count;
    let complete_domain_map_coverage_proven = deopt_sites.iter().all(|site| {
        domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc)
            .count()
            == 1
    }) && domain_maps
        .iter()
        .filter(|map| {
            deopt_sites
                .iter()
                .any(|site| site.resume_pc == map.resume_pc)
        })
        .all(|map| {
            deopt_sites
                .iter()
                .filter(|site| site.resume_pc == map.resume_pc)
                .count()
                == 1
        });
    let paired_helper_boundary_proven = prewrite_helper_exits == postwrite_helper_exits
        && exits
            .iter()
            .filter(|exit| {
                matches!(
                    exit.tag,
                    HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
                )
            })
            .all(|prewrite| {
                exits.iter().any(|postwrite| {
                    matches!(
                        postwrite.tag,
                        HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper
                    ) && postwrite.resume_pc == prewrite.resume_pc.saturating_add(3)
                })
            });
    let helper_pairs_are_bijective = paired_helper_boundary_proven
        && exits
            .iter()
            .filter(|exit| {
                matches!(
                    exit.tag,
                    HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper
                )
            })
            .all(|postwrite| {
                exits
                    .iter()
                    .filter(|prewrite| {
                        matches!(
                            prewrite.tag,
                            HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
                        ) && postwrite.resume_pc == prewrite.resume_pc.saturating_add(3)
                    })
                    .count()
                    == 1
            });
    let standalone_overflow_boundary_proven = exits
        .iter()
        .filter(|exit| matches!(exit.tag, HeterogeneousRmwOverflowDeoptExitTag::Overflow))
        .all(|overflow| overflow.local_count == 0 && overflow.stack_count == 1);
    let prewrite_setprop_replay_proven = exits
        .iter()
        .filter(|exit| {
            matches!(
                exit.tag,
                HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
            )
        })
        .all(|prewrite| {
            let pc = prewrite.resume_pc as usize;
            matches!(
                op_at_pc(source_bytecode, pc),
                Some(Op::SetProp | Op::SetPropStrict)
            ) && next_pc_after(source_bytecode, pc)
                .and_then(|next_pc| op_at_pc(source_bytecode, next_pc))
                == Some(Op::Pop)
        });
    let postwrite_pop_continuation_proven = exits
        .iter()
        .filter(|exit| {
            matches!(
                exit.tag,
                HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper
            )
        })
        .all(|postwrite| {
            let pc = postwrite.resume_pc as usize;
            op_at_pc(source_bytecode, pc) == Some(Op::Pop)
                && instruction_pcs(source_bytecode, 0, pc)
                    .last()
                    .copied()
                    .is_some_and(|prior_pc| {
                        matches!(
                            op_at_pc(source_bytecode, prior_pc),
                            Some(Op::SetProp | Op::SetPropStrict)
                        ) && exits.iter().any(|prewrite| {
                            matches!(
                                prewrite.tag,
                                HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
                            ) && prewrite.resume_pc as usize == prior_pc
                        })
                    })
        });
    let overflow_init_local_materialization_proven = exits
        .iter()
        .filter(|exit| matches!(exit.tag, HeterogeneousRmwOverflowDeoptExitTag::Overflow))
        .all(|overflow| {
            op_at_pc(source_bytecode, overflow.resume_pc as usize) == Some(Op::InitLocal)
        });

    (prewrite_helper_exits > 0
        && complete_domain_map_coverage_proven
        && paired_helper_boundary_proven
        && helper_pairs_are_bijective
        && overflow_exits == 1
        && standalone_overflow_boundary_proven
        && prewrite_setprop_replay_proven
        && postwrite_pop_continuation_proven
        && overflow_init_local_materialization_proven)
        .then_some(HeterogeneousRmwOverflowDeoptTransactionContract {
            prewrite_helper_exits,
            postwrite_helper_exits,
            overflow_exits,
            exits,
            transaction_domain_map_count,
            unrelated_domain_map_count,
            complete_domain_map_coverage_proven,
            paired_helper_boundary_proven,
            helper_pairs_are_bijective,
            standalone_overflow_boundary_proven,
            prewrite_setprop_replay_proven,
            postwrite_pop_continuation_proven,
            overflow_init_local_materialization_proven,
            recovery_plan_published: false,
            ready_for_execution: false,
            next_owner: "derive-per-tag-rmw-replay-no-replay-and-overflow-materialization",
        })
}

pub(super) fn heterogeneous_rmw_overflow_deopt_transaction_consumer_contract(
    source_bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    recovery_plan: Option<&rusty_js_jit::translator::HeterogeneousRmwRecoveryPlan>,
) -> Option<HeterogeneousRmwOverflowDeoptTransactionContract> {
    let mut contract = heterogeneous_rmw_overflow_deopt_transaction_contract(
        source_bytecode,
        deopt_sites,
        domain_maps,
    )?;
    let plan = recovery_plan?;
    if plan.ready_for_execution
        || plan.prewrite_replay_count != contract.prewrite_helper_exits
        || plan.postwrite_no_replay_count != contract.postwrite_helper_exits
        || plan.overflow_f64_materialization_count != contract.overflow_exits
        || plan.rows.len() != deopt_sites.len()
    {
        return None;
    }
    let action_at = |resume_pc| {
        plan.rows
            .iter()
            .find(|row| row.resume_pc == resume_pc)
            .map(|row| &row.action)
    };
    if !contract.exits.iter().all(|exit| match exit.tag {
        HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper => matches!(
            action_at(exit.resume_pc),
            Some(rusty_js_jit::translator::HeterogeneousRmwRecoveryAction::ReplayPrewriteSetProp)
        ),
        HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper => matches!(
            action_at(exit.resume_pc),
            Some(rusty_js_jit::translator::HeterogeneousRmwRecoveryAction::ResumePostwritePopWithoutReplay)
        ),
        HeterogeneousRmwOverflowDeoptExitTag::Overflow => matches!(
            action_at(exit.resume_pc),
            Some(rusty_js_jit::translator::HeterogeneousRmwRecoveryAction::MaterializeOverflowF64StackForInitLocal)
        ),
    }) {
        return None;
    }
    contract.recovery_plan_published = true;
    Some(contract)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct HeterogeneousRmwDeoptDispatchObservation {
    pub(super) transaction_exit_count: usize,
    pub(super) payload_slot_count: usize,
    pub(super) object_payload_slot_count: usize,
    pub(super) numeric_payload_slot_count: usize,
    pub(super) storeback_slot_count: usize,
    pub(super) recovery_plan_published: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_overflow_deopt_dispatch_observation(
    transaction: &HeterogeneousRmwOverflowDeoptTransactionContract,
    runtime_payload_contract_present: bool,
    osr_resume_mode: bool,
    mixed_i64_arity: Option<usize>,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    numeric_payload_slots: &[usize],
    storeback_slots: &[usize],
    payload_len: usize,
    out_len: usize,
) -> Option<HeterogeneousRmwDeoptDispatchObservation> {
    if !runtime_payload_contract_present
        || !osr_resume_mode
        || !transaction.recovery_plan_published
        || transaction.ready_for_execution
        || payload_slots.len() != payload_len
        || mixed_i64_arity != Some(payload_len)
        || object_payload_slots.len() != 1
        || numeric_payload_slots.len() != 1
        || storeback_slots != numeric_payload_slots
        || out_len < storeback_slots.len()
    {
        return None;
    }

    Some(HeterogeneousRmwDeoptDispatchObservation {
        transaction_exit_count: transaction.exits.len(),
        payload_slot_count: payload_slots.len(),
        object_payload_slot_count: object_payload_slots.len(),
        numeric_payload_slot_count: numeric_payload_slots.len(),
        storeback_slot_count: storeback_slots.len(),
        recovery_plan_published: true,
        ready_for_execution: false,
        next_owner: "derive-heterogeneous-rmw-transaction-recovery-dispatch-consumer",
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct HeterogeneousRmwPrewriteStackMaterializationContract {
    pub(super) resume_pc: usize,
    pub(super) receiver_stack_index: usize,
    pub(super) receiver_object_id: rusty_js_gc::ObjectId,
    pub(super) value_stack_index: usize,
    pub(super) property_value: Value,
    pub(super) receiver_rooting_required: bool,
    pub(super) replay_required: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_prewrite_stack_materialization_contract(
    transaction: &HeterogeneousRmwOverflowDeoptTransactionContract,
    state: &rusty_js_jit::DeoptRecoveredState,
    base_snapshot_locals: &[Value],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<HeterogeneousRmwPrewriteStackMaterializationContract> {
    if !transaction.recovery_plan_published
        || transaction.ready_for_execution
        || !transaction.complete_domain_map_coverage_proven
        || !transaction.paired_helper_boundary_proven
        || !transaction.helper_pairs_are_bijective
        || !transaction.prewrite_setprop_replay_proven
        || state.stack_values.len() != 2
    {
        return None;
    }
    let prewrite_exit = transaction
        .exits
        .iter()
        .filter(|exit| {
            exit.resume_pc as usize == state.resume_pc as usize
                && matches!(
                    exit.tag,
                    HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
                )
        })
        .collect::<Vec<_>>();
    if prewrite_exit.len() != 1 || prewrite_exit[0].stack_count != 2 {
        return None;
    }
    let domain_map = domain_maps
        .iter()
        .filter(|map| map.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    if domain_map.len() != 1 {
        return None;
    }
    let domain_map = domain_map[0];
    if !domain_map.ready_for_mixed_domain_frame_snapshot
        || domain_map.object_stack_indices.len() != 1
        || domain_map.f64_bits_stack_indices.len() != 1
        || !domain_map.owned_string_stack_indices.is_empty()
    {
        return None;
    }
    let receiver_stack_index = usize::from(domain_map.object_stack_indices[0]);
    let value_stack_index = usize::from(domain_map.f64_bits_stack_indices[0]);
    if receiver_stack_index == value_stack_index
        || receiver_stack_index >= state.stack_values.len()
        || value_stack_index >= state.stack_values.len()
    {
        return None;
    }
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        state,
        base_snapshot_locals,
        &domain_map
            .object_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .numeric_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .f64_bits_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &[receiver_stack_index],
        &[value_stack_index],
        &[],
    )?;
    if !values.ready_for_frame_resume
        || values.ready_for_default_execution
        || values.object_stack_indices != [receiver_stack_index]
        || values.f64_bits_stack_indices != [value_stack_index]
    {
        return None;
    }
    let Value::Object(receiver_object_id) = values.stack_values.get(receiver_stack_index)? else {
        return None;
    };
    let property_value = values.stack_values.get(value_stack_index)?.clone();
    if !matches!(property_value, Value::Number(_)) {
        return None;
    }
    Some(HeterogeneousRmwPrewriteStackMaterializationContract {
        resume_pc: values.resume_pc,
        receiver_stack_index,
        receiver_object_id: *receiver_object_id,
        value_stack_index,
        property_value,
        receiver_rooting_required: true,
        replay_required: true,
        ready_for_execution: false,
        next_owner: "derive-heterogeneous-rmw-rooted-prewrite-replay-transaction",
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct HeterogeneousRmwPostwriteContinuationContract {
    pub(super) resume_pc: usize,
    pub(super) local_values: Vec<(usize, Value)>,
    pub(super) restored_object_local_slots: Vec<usize>,
    pub(super) restored_numeric_local_slots: Vec<usize>,
    pub(super) stackless_pop_continuation: bool,
    pub(super) replay_forbidden: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_postwrite_continuation_contract(
    transaction: &HeterogeneousRmwOverflowDeoptTransactionContract,
    state: &rusty_js_jit::DeoptRecoveredState,
    base_snapshot_locals: &[Value],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<HeterogeneousRmwPostwriteContinuationContract> {
    if !transaction.recovery_plan_published
        || transaction.ready_for_execution
        || !transaction.complete_domain_map_coverage_proven
        || !transaction.paired_helper_boundary_proven
        || !transaction.helper_pairs_are_bijective
        || !transaction.postwrite_pop_continuation_proven
        || !state.stack_values.is_empty()
    {
        return None;
    }
    let postwrite_exit = transaction
        .exits
        .iter()
        .filter(|exit| {
            exit.resume_pc == state.resume_pc
                && matches!(
                    exit.tag,
                    HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper
                )
        })
        .collect::<Vec<_>>();
    if postwrite_exit.len() != 1 || postwrite_exit[0].stack_count != 0 {
        return None;
    }
    let domain_map = domain_maps
        .iter()
        .filter(|map| map.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    if domain_map.len() != 1 {
        return None;
    }
    let domain_map = domain_map[0];
    if !domain_map.ready_for_mixed_domain_frame_snapshot
        || !domain_map.object_stack_indices.is_empty()
        || !domain_map.f64_bits_stack_indices.is_empty()
        || !domain_map.owned_string_stack_indices.is_empty()
    {
        return None;
    }
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        state,
        base_snapshot_locals,
        &domain_map
            .object_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .numeric_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &domain_map
            .f64_bits_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>(),
        &[],
        &[],
        &[],
    )?;
    if !values.ready_for_frame_resume
        || values.ready_for_default_execution
        || !values.stack_values.is_empty()
        || !values.object_stack_indices.is_empty()
        || !values.f64_bits_stack_indices.is_empty()
    {
        return None;
    }
    Some(HeterogeneousRmwPostwriteContinuationContract {
        resume_pc: values.resume_pc,
        local_values: values.local_values,
        restored_object_local_slots: values.restored_object_local_slots,
        restored_numeric_local_slots: values.restored_numeric_local_slots,
        stackless_pop_continuation: true,
        replay_forbidden: true,
        ready_for_execution: false,
        next_owner: "derive-heterogeneous-rmw-postwrite-pop-resume-transaction",
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct HeterogeneousRmwOverflowInitLocalMaterializationContract {
    pub(super) resume_pc: usize,
    pub(super) destination_local_slot: usize,
    pub(super) materialized_value: Value,
    pub(super) stack_word_is_f64_bits: bool,
    pub(super) init_local_required: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_overflow_init_local_materialization_contract(
    transaction: &HeterogeneousRmwOverflowDeoptTransactionContract,
    source_bytecode: &[u8],
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<HeterogeneousRmwOverflowInitLocalMaterializationContract> {
    if !transaction.recovery_plan_published
        || transaction.ready_for_execution
        || !transaction.complete_domain_map_coverage_proven
        || !transaction.standalone_overflow_boundary_proven
        || !transaction.overflow_init_local_materialization_proven
        || !state.local_values.is_empty()
        || state.stack_values.len() != 1
    {
        return None;
    }
    let rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } = &state.reason else {
        return None;
    };
    if state.resume_pc != op_pc.saturating_add(1) {
        return None;
    }
    let overflow_exit = transaction
        .exits
        .iter()
        .filter(|exit| {
            exit.resume_pc == state.resume_pc
                && matches!(exit.tag, HeterogeneousRmwOverflowDeoptExitTag::Overflow)
        })
        .collect::<Vec<_>>();
    if overflow_exit.len() != 1
        || overflow_exit[0].local_count != 0
        || overflow_exit[0].stack_count != 1
    {
        return None;
    }
    let domain_map = domain_maps
        .iter()
        .filter(|map| map.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    if domain_map.len() != 1 {
        return None;
    }
    let domain_map = domain_map[0];
    if !domain_map.ready_for_mixed_domain_frame_snapshot
        || !domain_map.object_local_slots.is_empty()
        || !domain_map.numeric_local_slots.is_empty()
        || !domain_map.f64_bits_local_slots.is_empty()
        || !domain_map.owned_string_local_slots.is_empty()
        || !domain_map.materialized_local_slots.is_empty()
        || !domain_map.object_stack_indices.is_empty()
        || domain_map.f64_bits_stack_indices != [0]
        || !domain_map.owned_string_stack_indices.is_empty()
        || op_at_pc(source_bytecode, state.resume_pc as usize) != Some(Op::InitLocal)
    {
        return None;
    }
    let destination_local_slot =
        local_operand_at(source_bytecode, state.resume_pc as usize, Op::InitLocal)?;
    let raw = state.stack_values[0].1;
    Some(HeterogeneousRmwOverflowInitLocalMaterializationContract {
        resume_pc: state.resume_pc as usize,
        destination_local_slot,
        materialized_value: Value::Number(f64::from_bits(raw as u64)),
        stack_word_is_f64_bits: true,
        init_local_required: true,
        ready_for_execution: false,
        next_owner: "derive-heterogeneous-rmw-overflow-initlocal-resume-transaction",
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct IndexedWriteOverflowStackMaterialization {
    pub(super) resume_pc: usize,
    pub(super) local_values: Vec<(usize, Value)>,
    pub(super) stack_values: Vec<Value>,
    pub(super) no_replay: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn indexed_write_overflow_stack_materialization(
    plan: &rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan,
    source_bytecode: &[u8],
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot_locals: &[Value],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<IndexedWriteOverflowStackMaterialization> {
    let rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } = state.reason else {
        return None;
    };
    if plan.ready_for_execution
        || state.resume_pc != plan.resume_pc
        || state.resume_pc != op_pc.saturating_add(1)
        || state.local_values.len() != 1
        || state.stack_values.len() != 1
        || state.local_values[0].0 != plan.induction_slot
        || state.stack_values[0].0 != plan.recovered_index_stack_slot
    {
        return None;
    }
    let maps = domain_maps
        .iter()
        .filter(|map| map.resume_pc == plan.resume_pc)
        .collect::<Vec<_>>();
    let [map] = maps.as_slice() else {
        return None;
    };
    let f64_packet =
        map.f64_bits_local_slots == [plan.induction_slot] && map.f64_bits_stack_indices == [0];
    let safe_i64_packet =
        map.f64_bits_local_slots.is_empty() && map.f64_bits_stack_indices.is_empty();
    if !map.ready_for_mixed_domain_frame_snapshot
        || !map.object_local_slots.is_empty()
        || map.numeric_local_slots != [plan.induction_slot]
        || !map.owned_string_local_slots.is_empty()
        || map.materialized_local_slots != [plan.induction_slot]
        || !map.object_stack_indices.is_empty()
        || !map.owned_string_stack_indices.is_empty()
        || !(f64_packet || safe_i64_packet)
    {
        return None;
    }
    let resume_pc = usize::try_from(plan.resume_pc).ok()?;
    if op_at_pc(source_bytecode, resume_pc) != Some(Op::GetIndex) {
        return None;
    }
    let setindex_pc = next_pc_after(source_bytecode, resume_pc)?;
    if !matches!(
        op_at_pc(source_bytecode, setindex_pc),
        Some(Op::SetIndex | Op::SetIndexStrict)
    ) || op_at_pc(
        source_bytecode,
        next_pc_after(source_bytecode, setindex_pc)?,
    ) != Some(Op::Pop)
    {
        return None;
    }
    let write_receiver = snapshot_locals
        .get(usize::from(plan.write_receiver_slot))?
        .clone();
    let value_receiver = snapshot_locals
        .get(usize::from(plan.value_receiver_slot))?
        .clone();
    if !matches!(write_receiver, Value::Object(_)) || !matches!(value_receiver, Value::Object(_)) {
        return None;
    }
    let decode_number = |raw| {
        if f64_packet {
            f64::from_bits(raw as u64)
        } else {
            raw as f64
        }
    };
    let induction = Value::Number(decode_number(state.local_values[0].1));
    let recovered_index = Value::Number(decode_number(state.stack_values[0].1));
    Some(IndexedWriteOverflowStackMaterialization {
        resume_pc,
        local_values: vec![(usize::from(plan.induction_slot), induction.clone())],
        stack_values: vec![write_receiver, induction, value_receiver, recovered_index],
        no_replay: true,
        ready_for_execution: false,
        next_owner: "derive-indexed-write-overflow-frame-commit-and-no-replay-resume-consumer",
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct IndexedWriteOverflowFrameArrayAdmission {
    pub(super) resume_pc: usize,
    pub(super) source_stack_words: usize,
    pub(super) pre_effect_overflow: bool,
    pub(super) no_replay_continuation: bool,
    pub(super) default_execution_forbidden: bool,
}

pub(super) fn indexed_write_overflow_framearray_admission(
    plan: &rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan,
    source_bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<IndexedWriteOverflowFrameArrayAdmission> {
    if plan.ready_for_execution || deopt_sites.len() != 1 {
        return None;
    }
    let site = &deopt_sites[0];
    let rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } = site.reason else {
        return None;
    };
    if site.resume_pc != plan.resume_pc
        || site.resume_pc != op_pc.saturating_add(1)
        || site.live_locals.len() != 1
        || site.live_locals[0].interp_slot != plan.induction_slot
        || site.stack_depth != 1
        || site.stack_slots.len() != 1
        || site.stack_slots[0].interp_slot != plan.recovered_index_stack_slot
    {
        return None;
    }
    let maps = domain_maps
        .iter()
        .filter(|map| map.resume_pc == plan.resume_pc)
        .collect::<Vec<_>>();
    let [map] = maps.as_slice() else {
        return None;
    };
    let f64_packet =
        map.f64_bits_local_slots == [plan.induction_slot] && map.f64_bits_stack_indices == [0];
    let safe_i64_packet =
        map.f64_bits_local_slots.is_empty() && map.f64_bits_stack_indices.is_empty();
    if !map.ready_for_mixed_domain_frame_snapshot
        || !map.object_local_slots.is_empty()
        || map.numeric_local_slots != [plan.induction_slot]
        || map.materialized_local_slots != [plan.induction_slot]
        || !map.owned_string_local_slots.is_empty()
        || !map.object_stack_indices.is_empty()
        || !map.owned_string_stack_indices.is_empty()
        || !(f64_packet || safe_i64_packet)
    {
        return None;
    }
    let resume_pc = usize::try_from(plan.resume_pc).ok()?;
    if op_at_pc(source_bytecode, resume_pc) != Some(Op::GetIndex) {
        return None;
    }
    let setindex_pc = next_pc_after(source_bytecode, resume_pc)?;
    if !matches!(
        op_at_pc(source_bytecode, setindex_pc),
        Some(Op::SetIndex | Op::SetIndexStrict)
    ) || op_at_pc(
        source_bytecode,
        next_pc_after(source_bytecode, setindex_pc)?,
    ) != Some(Op::Pop)
    {
        return None;
    }
    Some(IndexedWriteOverflowFrameArrayAdmission {
        resume_pc,
        source_stack_words: 4,
        pre_effect_overflow: true,
        no_replay_continuation: true,
        default_execution_forbidden: true,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct IndexedWriteOverflowFrameArrayInvokeAdmission {
    pub(super) overflow: IndexedWriteOverflowFrameArrayAdmission,
    pub(super) normal_return_storeback_slot: usize,
    pub(super) normal_return_storeback_dead: bool,
    pub(super) default_execution_forbidden: bool,
}

pub(super) fn indexed_write_overflow_framearray_invoke_admission(
    plan: &rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan,
    source_bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    storeback_slots: &[usize],
    post_return_live_slots: &[usize],
) -> Option<IndexedWriteOverflowFrameArrayInvokeAdmission> {
    let overflow = indexed_write_overflow_framearray_admission(
        plan,
        source_bytecode,
        deopt_sites,
        domain_maps,
    )?;
    let [storeback_slot] = storeback_slots else {
        return None;
    };
    if *storeback_slot != usize::from(plan.induction_slot)
        || post_return_live_slots.contains(storeback_slot)
    {
        return None;
    }
    Some(IndexedWriteOverflowFrameArrayInvokeAdmission {
        overflow,
        normal_return_storeback_slot: *storeback_slot,
        normal_return_storeback_dead: true,
        default_execution_forbidden: true,
    })
}

pub(super) fn apply_indexed_write_overflow_stack_materialization(
    materialization: &IndexedWriteOverflowStackMaterialization,
    locals: &mut [Value],
    operand_stack: &mut Vec<Value>,
    absolute_resume_pc: usize,
    pc: &mut usize,
) -> bool {
    if materialization.ready_for_execution
        || !materialization.no_replay
        || !operand_stack.is_empty()
    {
        return false;
    }
    if materialization
        .local_values
        .iter()
        .any(|(slot, _)| *slot >= locals.len())
        || materialization
            .local_values
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| {
                materialization.local_values[..index]
                    .iter()
                    .any(|(previous, _)| previous == slot)
            })
    {
        return false;
    }
    for (slot, value) in materialization.local_values.iter().cloned() {
        locals[slot] = value;
    }
    *operand_stack = materialization.stack_values.clone();
    *pc = absolute_resume_pc;
    true
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct HeterogeneousRmwCompleteRecoveryJoinContract {
    pub(super) prewrite_replay_count: usize,
    pub(super) postwrite_no_replay_count: usize,
    pub(super) overflow_init_local_count: usize,
    pub(super) all_transaction_exits_accounted_for: bool,
    pub(super) every_prewrite_requires_rooting: bool,
    pub(super) every_postwrite_forbids_replay: bool,
    pub(super) overflow_f64_materialization_present: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_complete_recovery_join_contract(
    transaction: &HeterogeneousRmwOverflowDeoptTransactionContract,
    prewrite: &[HeterogeneousRmwPrewriteStackMaterializationContract],
    postwrite: &[HeterogeneousRmwPostwriteContinuationContract],
    overflow: &[HeterogeneousRmwOverflowInitLocalMaterializationContract],
) -> Option<HeterogeneousRmwCompleteRecoveryJoinContract> {
    if !transaction.recovery_plan_published
        || transaction.ready_for_execution
        || !transaction.complete_domain_map_coverage_proven
        || !transaction.paired_helper_boundary_proven
        || !transaction.helper_pairs_are_bijective
        || !transaction.prewrite_setprop_replay_proven
        || !transaction.postwrite_pop_continuation_proven
        || !transaction.overflow_init_local_materialization_proven
        || transaction.prewrite_helper_exits == 0
        || transaction.prewrite_helper_exits != transaction.postwrite_helper_exits
        || transaction.overflow_exits != 1
        || prewrite.len() != transaction.prewrite_helper_exits
        || postwrite.len() != transaction.postwrite_helper_exits
        || overflow.len() != transaction.overflow_exits
        || transaction.exits.len()
            != transaction.prewrite_helper_exits
                + transaction.postwrite_helper_exits
                + transaction.overflow_exits
    {
        return None;
    }
    let mut expected_prewrite = transaction
        .exits
        .iter()
        .filter(|exit| {
            matches!(
                exit.tag,
                HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
            )
        })
        .map(|exit| exit.resume_pc as usize)
        .collect::<Vec<_>>();
    let mut expected_postwrite = transaction
        .exits
        .iter()
        .filter(|exit| {
            matches!(
                exit.tag,
                HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper
            )
        })
        .map(|exit| exit.resume_pc as usize)
        .collect::<Vec<_>>();
    let mut expected_overflow = transaction
        .exits
        .iter()
        .filter(|exit| matches!(exit.tag, HeterogeneousRmwOverflowDeoptExitTag::Overflow))
        .map(|exit| exit.resume_pc as usize)
        .collect::<Vec<_>>();
    let mut actual_prewrite = prewrite
        .iter()
        .map(|carrier| carrier.resume_pc)
        .collect::<Vec<_>>();
    let mut actual_postwrite = postwrite
        .iter()
        .map(|carrier| carrier.resume_pc)
        .collect::<Vec<_>>();
    let mut actual_overflow = overflow
        .iter()
        .map(|carrier| carrier.resume_pc)
        .collect::<Vec<_>>();
    expected_prewrite.sort_unstable();
    expected_postwrite.sort_unstable();
    expected_overflow.sort_unstable();
    actual_prewrite.sort_unstable();
    actual_postwrite.sort_unstable();
    actual_overflow.sort_unstable();
    if expected_prewrite != actual_prewrite
        || expected_postwrite != actual_postwrite
        || expected_overflow != actual_overflow
        || actual_prewrite.windows(2).any(|pair| pair[0] == pair[1])
        || actual_postwrite.windows(2).any(|pair| pair[0] == pair[1])
        || actual_overflow.windows(2).any(|pair| pair[0] == pair[1])
        || !prewrite.iter().all(|carrier| {
            carrier.receiver_rooting_required
                && carrier.replay_required
                && !carrier.ready_for_execution
                && postwrite
                    .iter()
                    .any(|postwrite| postwrite.resume_pc == carrier.resume_pc.saturating_add(3))
        })
        || !postwrite.iter().all(|carrier| {
            carrier.stackless_pop_continuation
                && carrier.replay_forbidden
                && !carrier.ready_for_execution
        })
        || !overflow.iter().all(|carrier| {
            carrier.stack_word_is_f64_bits
                && carrier.init_local_required
                && !carrier.ready_for_execution
        })
    {
        return None;
    }
    Some(HeterogeneousRmwCompleteRecoveryJoinContract {
        prewrite_replay_count: prewrite.len(),
        postwrite_no_replay_count: postwrite.len(),
        overflow_init_local_count: overflow.len(),
        all_transaction_exits_accounted_for: true,
        every_prewrite_requires_rooting: true,
        every_postwrite_forbids_replay: true,
        overflow_f64_materialization_present: true,
        ready_for_execution: false,
        next_owner: "derive-heterogeneous-rmw-rooted-prewrite-replay-transaction",
    })
}

pub(super) struct HeterogeneousRmwRootedPrewriteReplayTransaction {
    pub(super) resume_pc: usize,
    pub(super) receiver_object_id: rusty_js_gc::ObjectId,
    pub(super) property_value: Value,
    pub(super) receiver_rooted: bool,
    pub(super) replay_required: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
    _receiver_root: TemporaryValueRootGuard,
}

pub(super) fn heterogeneous_rmw_rooted_prewrite_replay_transaction(
    rt: &mut Runtime,
    transaction: &HeterogeneousRmwOverflowDeoptTransactionContract,
    join: &HeterogeneousRmwCompleteRecoveryJoinContract,
    prewrite: &HeterogeneousRmwPrewriteStackMaterializationContract,
) -> Option<HeterogeneousRmwRootedPrewriteReplayTransaction> {
    if !transaction.recovery_plan_published
        || transaction.ready_for_execution
        || !join.all_transaction_exits_accounted_for
        || !join.every_prewrite_requires_rooting
        || !join.every_postwrite_forbids_replay
        || !join.overflow_f64_materialization_present
        || join.ready_for_execution
        || !prewrite.receiver_rooting_required
        || !prewrite.replay_required
        || prewrite.ready_for_execution
        || !transaction.exits.iter().any(|exit| {
            exit.resume_pc as usize == prewrite.resume_pc
                && matches!(
                    exit.tag,
                    HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper
                )
        })
    {
        return None;
    }
    let receiver = Value::Object(prewrite.receiver_object_id);
    let receiver_root = rt.push_temporary_value_roots(std::slice::from_ref(&receiver));
    Some(HeterogeneousRmwRootedPrewriteReplayTransaction {
        resume_pc: prewrite.resume_pc,
        receiver_object_id: prewrite.receiver_object_id,
        property_value: prewrite.property_value.clone(),
        receiver_rooted: true,
        replay_required: true,
        ready_for_execution: false,
        next_owner: "derive-heterogeneous-rmw-rooted-prewrite-replay-execution-contract",
        _receiver_root: receiver_root,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct HeterogeneousRmwOptInPrewriteReplayAdmission {
    pub(super) resume_pc: usize,
    pub(super) receiver_rooted: bool,
    pub(super) two_word_stack_materialized: bool,
    pub(super) forced_trip_probe_only: bool,
    pub(super) default_execution_forbidden: bool,
    pub(super) ready_for_opt_in_execution: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn heterogeneous_rmw_opt_in_prewrite_replay_admission(
    rooted: &HeterogeneousRmwRootedPrewriteReplayTransaction,
    request: &DirectObjectFieldRmwResumeRequest,
    force_shape_trip_probe: bool,
    runframe_resume_enabled: bool,
) -> Option<HeterogeneousRmwOptInPrewriteReplayAdmission> {
    if !rooted.receiver_rooted
        || !rooted.replay_required
        || rooted.ready_for_execution
        || rooted.resume_pc != request.resume_pc
        || !request.force_edge_requested
        || !request.ready_for_forced_trip_probe
        || request.ready_for_default_execution
        || request.default_execution_enabled
        || !request.snapshot_materialized
        || !request.replay_required
        || request.restored_stack_count != 2
        || !force_shape_trip_probe
        || !runframe_resume_enabled
    {
        return None;
    }
    Some(HeterogeneousRmwOptInPrewriteReplayAdmission {
        resume_pc: rooted.resume_pc,
        receiver_rooted: true,
        two_word_stack_materialized: true,
        forced_trip_probe_only: true,
        default_execution_forbidden: true,
        ready_for_opt_in_execution: true,
        next_owner: "wire-heterogeneous-rmw-guarded-prewrite-replay-probe",
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwProductContinuationEntryCertificate {
    pub(super) site_pc: usize,
    pub(super) source_entry_pc: usize,
    pub(super) source_end_pc: usize,
    pub(super) object_payload_slot: usize,
    pub(super) numeric_storeback_slot: usize,
    pub(super) deopt_site_count: usize,
    pub(super) domain_map_count: usize,
    pub(super) mixed_i64_arity: usize,
    pub(super) osr_resume_mode: bool,
    pub(super) ready_for_resume_consumer_derivation: bool,
    pub(super) default_execution_allowed: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwMultiReceiverContinuationCertificate {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) deopt_site_count: usize,
    pub(super) domain_map_count: usize,
    pub(super) ready_for_consumer_derivation: bool,
    pub(super) default_execution_allowed: bool,
    pub(super) next_owner: &'static str,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn direct_object_field_rmw_multi_receiver_continuation_certificate(
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    runtime_numeric_payload_slots: &[usize],
    storeback_slots: &[usize],
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    mixed_i64_arity: Option<usize>,
    osr_resume_mode: bool,
    runtime_payload_deopt_resume_contract_ready: bool,
    multi_receiver_own_segment_candidate_count: u32,
) -> Option<DirectObjectFieldRmwMultiReceiverContinuationCertificate> {
    if object_payload_slots.len() < 2
        || runtime_numeric_payload_slots.is_empty()
        || payload_slots.len() != object_payload_slots.len() + runtime_numeric_payload_slots.len()
        || mixed_i64_arity != Some(payload_slots.len())
        || !storeback_slots.is_empty()
        || !osr_resume_mode
        || !runtime_payload_deopt_resume_contract_ready
        || multi_receiver_own_segment_candidate_count == 0
        || deopt_sites.is_empty()
        || domain_maps.len() < deopt_sites.len()
        || !deopt_sites.iter().all(|site| {
            domain_maps.iter().any(|map| {
                map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
            })
        })
    {
        return None;
    }

    Some(DirectObjectFieldRmwMultiReceiverContinuationCertificate {
        object_payload_slots: object_payload_slots.to_vec(),
        numeric_payload_slots: runtime_numeric_payload_slots.to_vec(),
        deopt_site_count: deopt_sites.len(),
        domain_map_count: domain_maps.len(),
        ready_for_consumer_derivation: true,
        default_execution_allowed: false,
        next_owner: "derive-multi-receiver-rooted-object-rmw-normal-and-deopt-consumer",
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal {
    MissingContinuationCertificate,
    ExecuteProbeNotRequested,
    NormalCompletionHasStoreback,
    OneShotAlreadyConsumed,
}

pub(super) fn direct_object_field_rmw_multi_receiver_normal_completion_probe_admission(
    certificate: Option<&DirectObjectFieldRmwMultiReceiverContinuationCertificate>,
    execute_probe_requested: bool,
    normal_completion_out_len: usize,
    one_shot_available: bool,
) -> Result<(), DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal> {
    let Some(certificate) = certificate else {
        return Err(
            DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal::MissingContinuationCertificate,
        );
    };
    if !certificate.ready_for_consumer_derivation || certificate.default_execution_allowed {
        return Err(
            DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal::MissingContinuationCertificate,
        );
    }
    if !execute_probe_requested {
        return Err(
            DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal::ExecuteProbeNotRequested,
        );
    }
    if normal_completion_out_len != 0 {
        return Err(
            DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal::NormalCompletionHasStoreback,
        );
    }
    if !one_shot_available {
        return Err(
            DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal::OneShotAlreadyConsumed,
        );
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PairedObjectFieldRmwDiagnosticCoverageCertificate {
    pub(super) pair_count: usize,
    pub(super) all_prewrite_packets_observed: bool,
    pub(super) all_postwrite_packets_observed: bool,
    pub(super) ready_for_opt_in_transaction_derivation: bool,
    pub(super) default_execution_allowed: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn paired_object_field_rmw_diagnostic_coverage_certificate(
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    observed_prewrite_resume_pcs: &[usize],
    observed_postwrite_resume_pcs: &[usize],
) -> Option<PairedObjectFieldRmwDiagnosticCoverageCertificate> {
    use rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction;

    if plan.ready_for_execution
        || plan.prewrite_replay_count == 0
        || plan.prewrite_replay_count != plan.postwrite_no_replay_count
        || plan.pairs.len() != plan.prewrite_replay_count
        || plan.rows.len() != plan.pairs.len() * 2
    {
        return None;
    }
    let mut expected_prewrite = plan
        .pairs
        .iter()
        .map(|pair| pair.prewrite_resume_pc as usize)
        .collect::<Vec<_>>();
    let mut expected_postwrite = plan
        .pairs
        .iter()
        .map(|pair| pair.postwrite_resume_pc as usize)
        .collect::<Vec<_>>();
    let mut observed_prewrite = observed_prewrite_resume_pcs.to_vec();
    let mut observed_postwrite = observed_postwrite_resume_pcs.to_vec();
    expected_prewrite.sort_unstable();
    expected_postwrite.sort_unstable();
    observed_prewrite.sort_unstable();
    observed_postwrite.sort_unstable();
    if expected_prewrite.windows(2).any(|pair| pair[0] == pair[1])
        || expected_postwrite.windows(2).any(|pair| pair[0] == pair[1])
        || observed_prewrite != expected_prewrite
        || observed_postwrite != expected_postwrite
        || !plan.pairs.iter().all(|pair| {
            pair.postwrite_resume_pc == pair.prewrite_resume_pc.saturating_add(3)
                && plan.rows.iter().any(|row| {
                    row.resume_pc == pair.prewrite_resume_pc
                        && matches!(
                            row.action,
                            PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
                        )
                })
                && plan.rows.iter().any(|row| {
                    row.resume_pc == pair.postwrite_resume_pc
                        && matches!(
                            row.action,
                            PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
                        )
                })
        })
    {
        return None;
    }
    Some(PairedObjectFieldRmwDiagnosticCoverageCertificate {
        pair_count: plan.pairs.len(),
        all_prewrite_packets_observed: true,
        all_postwrite_packets_observed: true,
        ready_for_opt_in_transaction_derivation: true,
        default_execution_allowed: false,
        next_owner: "derive-paired-rmw-repeated-transaction-mismatch-contract",
    })
}

#[cfg(test)]
mod multi_receiver_continuation_certificate_tests {
    use super::*;

    #[test]
    fn refuses_incomplete_deopt_surface() {
        assert!(
            direct_object_field_rmw_multi_receiver_continuation_certificate(
                &[0, 1, 3, 4],
                &[0, 3],
                &[1, 4],
                &[],
                &[],
                &[],
                Some(4),
                true,
                true,
                1,
            )
            .is_none()
        );
    }

    #[test]
    fn probe_requires_a_void_certified_packet() {
        let certificate = DirectObjectFieldRmwMultiReceiverContinuationCertificate {
            object_payload_slots: vec![0, 3],
            numeric_payload_slots: vec![1, 4],
            deopt_site_count: 12,
            domain_map_count: 13,
            ready_for_consumer_derivation: true,
            default_execution_allowed: false,
            next_owner: "test",
        };
        assert_eq!(
            direct_object_field_rmw_multi_receiver_normal_completion_probe_admission(
                Some(&certificate), true, 1, true,
            ),
            Err(DirectObjectFieldRmwMultiReceiverNormalCompletionProbeRefusal::NormalCompletionHasStoreback),
        );
        assert_eq!(
            direct_object_field_rmw_multi_receiver_normal_completion_probe_admission(
                Some(&certificate),
                true,
                0,
                true,
            ),
            Ok(()),
        );
    }

    #[test]
    fn paired_coverage_requires_every_distinct_packet() {
        use rusty_js_jit::translator::{
            PairedObjectFieldRmwRecoveryAction as Action, PairedObjectFieldRmwRecoveryPair,
            PairedObjectFieldRmwRecoveryPlan, PairedObjectFieldRmwRecoveryRow,
        };
        let plan = PairedObjectFieldRmwRecoveryPlan {
            rows: vec![
                PairedObjectFieldRmwRecoveryRow {
                    action: Action::ReplayPrewriteSetProp,
                    resume_pc: 10,
                    object_stack_indices: vec![0],
                    f64_bits_stack_indices: vec![1],
                },
                PairedObjectFieldRmwRecoveryRow {
                    action: Action::ResumePostwritePopWithoutReplay,
                    resume_pc: 13,
                    object_stack_indices: vec![],
                    f64_bits_stack_indices: vec![],
                },
            ],
            pairs: vec![PairedObjectFieldRmwRecoveryPair {
                prewrite_resume_pc: 10,
                postwrite_resume_pc: 13,
            }],
            prewrite_replay_count: 1,
            postwrite_no_replay_count: 1,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        assert!(
            paired_object_field_rmw_diagnostic_coverage_certificate(&plan, &[10], &[13]).is_some()
        );
        assert!(
            paired_object_field_rmw_diagnostic_coverage_certificate(&plan, &[10], &[]).is_none()
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn direct_object_field_rmw_product_continuation_entry_certificate(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    runtime_numeric_payload_slots: &[usize],
    storeback_slots: &[usize],
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    mixed_i64_arity: Option<usize>,
    osr_resume_mode: bool,
    runtime_payload_deopt_resume_contract_ready: bool,
) -> Option<DirectObjectFieldRmwProductContinuationEntryCertificate> {
    let (&object_payload_slot, &numeric_storeback_slot) = match (
        object_payload_slots,
        runtime_numeric_payload_slots,
        storeback_slots,
    ) {
        ([object_payload_slot], [numeric_storeback_slot], [storeback_slot])
            if numeric_storeback_slot == storeback_slot =>
        {
            (object_payload_slot, numeric_storeback_slot)
        }
        _ => return None,
    };
    if payload_slots != [object_payload_slot, numeric_storeback_slot]
        || mixed_i64_arity != Some(2)
        || !osr_resume_mode
        || !runtime_payload_deopt_resume_contract_ready
        || deopt_sites.len() != 4
        || domain_maps.len() != 4
        || !entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
            deopt_sites,
            domain_maps,
        )
    {
        return None;
    }

    Some(DirectObjectFieldRmwProductContinuationEntryCertificate {
        site_pc,
        source_entry_pc,
        source_end_pc,
        object_payload_slot,
        numeric_storeback_slot,
        deopt_site_count: deopt_sites.len(),
        domain_map_count: domain_maps.len(),
        mixed_i64_arity: payload_slots.len(),
        osr_resume_mode,
        ready_for_resume_consumer_derivation: true,
        default_execution_allowed: false,
        next_owner: "derive-product-continuation-rooted-object-writeback-resume-consumer",
    })
}

pub(super) fn direct_object_field_rmw_product_continuation_execute_ready(
    certificate: Option<&DirectObjectFieldRmwProductContinuationEntryCertificate>,
    execute_probe_enabled: bool,
) -> bool {
    certificate.is_some_and(|certificate| {
        (execute_probe_enabled || certificate.default_execution_allowed)
            && certificate.ready_for_resume_consumer_derivation
            && certificate.osr_resume_mode
            && certificate.deopt_site_count == 4
            && certificate.domain_map_count == 4
            && certificate.mixed_i64_arity == 2
    })
}

pub(super) fn direct_object_field_rmw_stackless_postwrite_continuation_pc(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
) -> Option<usize> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) || !state.stack_values.is_empty()
        || !values.stack_values.is_empty()
        || values.restored_numeric_local_slots.is_empty()
        || op_at_pc(&proto.bytecode, values.resume_pc) != Some(Op::GetProp)
    {
        return None;
    }

    let pcs = instruction_pcs(&proto.bytecode, values.resume_pc, proto.bytecode.len());
    let resume_index = pcs.iter().position(|pc| *pc == values.resume_pc)?;
    for pc in pcs.iter().skip(resume_index + 1).take(8).copied() {
        match op_at_pc(&proto.bytecode, pc)? {
            Op::SetProp
            | Op::SetPropStrict
            | Op::SetIndex
            | Op::SetIndexStrict
            | Op::Call
            | Op::CallMethod
            | Op::TailCall
            | Op::TailCallMethod
            | Op::Return
            | Op::ReturnUndef
            | Op::Jump
            | Op::JumpIfFalse
            | Op::JumpIfTrue
            | Op::JumpIfFalseKeep
            | Op::JumpIfTrueKeep => return None,
            Op::StoreLocal => {
                let slot = local_operand_at(&proto.bytecode, pc, Op::StoreLocal)?;
                if !values.restored_numeric_local_slots.contains(&slot) {
                    return None;
                }
                return next_pc_after(&proto.bytecode, pc);
            }
            _ => {}
        }
    }
    None
}

pub(super) fn direct_object_field_rmw_stackless_postwrite_this_local_slot(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
) -> Option<usize> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) || !state.stack_values.is_empty()
        || !values.stack_values.is_empty()
        || op_at_pc(&proto.bytecode, values.resume_pc) != Some(Op::GetProp)
    {
        return None;
    }

    let pcs = instruction_pcs(
        &proto.bytecode,
        0,
        next_pc_after(&proto.bytecode, values.resume_pc)?,
    );
    let resume_prefix_index = pcs.len();
    for store_index in (0..resume_prefix_index).rev().take(4) {
        let store_pc = pcs[store_index];
        if op_at_pc(&proto.bytecode, store_pc) != Some(Op::StoreLocal) {
            continue;
        }
        let slot = local_operand_at(&proto.bytecode, store_pc, Op::StoreLocal)?;
        let load_pc = *pcs.get(store_index + 1)?;
        if local_operand_at(&proto.bytecode, load_pc, Op::LoadLocal) != Some(slot) {
            continue;
        }
        if *pcs.get(store_index + 2)? != values.resume_pc {
            continue;
        }
        let push_this_pc = *pcs.get(store_index.checked_sub(1)?)?;
        if op_at_pc(&proto.bytecode, push_this_pc) != Some(Op::PushThis) {
            return None;
        }
        return Some(slot);
    }
    None
}

pub(super) fn direct_object_field_rmw_mixed_domain_deopt_values(
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &[Value],
    object_local_slots: &[usize],
    numeric_local_slots: &[usize],
    f64_bits_local_slots: &[usize],
    object_stack_indices: &[usize],
    f64_bits_stack_indices: &[usize],
    owned_string_stack_indices: &[usize],
) -> Option<DirectObjectFieldRmwMixedDomainDeoptValues> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) || (state.stack_values.len() != 2 && !state.stack_values.is_empty())
    {
        return None;
    }

    let mut object_local_slots = object_local_slots.to_vec();
    object_local_slots.sort_unstable();
    object_local_slots.dedup();
    let mut numeric_local_slots = numeric_local_slots.to_vec();
    numeric_local_slots.sort_unstable();
    numeric_local_slots.dedup();
    let mut materialized_local_slots = state
        .local_values
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    materialized_local_slots.sort_unstable();
    materialized_local_slots.dedup();
    if !object_local_slots
        .iter()
        .chain(numeric_local_slots.iter())
        .all(|slot| materialized_local_slots.contains(slot))
    {
        return None;
    }

    let mut local_values = Vec::new();
    let mut restored_object_local_slots = Vec::new();
    for slot in object_local_slots.iter().copied() {

        if !matches!(snapshot.get(slot), Some(Value::Object(_))) {
            return None;
        }
        let raw = state
            .local_values
            .iter()
            .find_map(|(state_slot, raw)| (usize::from(*state_slot) == slot).then_some(*raw))?;
        let object_id = rusty_js_gc::ObjectId(u32::try_from(raw).ok()?);
        if object_id.0 == 0 {
            return None;
        }
        restored_object_local_slots.push(slot);
        local_values.push((slot, Value::Object(object_id)));
    }

    let mut restored_numeric_local_slots = Vec::new();
    for slot in numeric_local_slots.iter().copied() {
        let raw = state
            .local_values
            .iter()
            .find_map(|(state_slot, raw)| (usize::from(*state_slot) == slot).then_some(*raw))?;
        restored_numeric_local_slots.push(slot);
        let value = if f64_bits_local_slots.contains(&slot) {
            let value = f64::from_bits(raw as u64);
            if raw != 0 && value.abs() < f64::MIN_POSITIVE && raw.unsigned_abs() < (1_u64 << 53) {
                raw as f64
            } else {
                value
            }
        } else {
            raw as f64
        };
        local_values.push((slot, Value::Number(value)));
    }
    local_values.sort_by_key(|(slot, _)| *slot);

    let mut stack_values = Vec::new();
    for (idx, &(_stack_slot, raw)) in state.stack_values.iter().enumerate() {
        let value = if object_stack_indices.contains(&idx) {
            if raw == 0 {
                return None;
            }
            Value::Object(rusty_js_gc::ObjectId(raw as u32))
        } else if f64_bits_stack_indices.contains(&idx) {
            Value::Number(f64::from_bits(raw as u64))
        } else if owned_string_stack_indices.contains(&idx) {
            with_current_osr_owned_string_results(|owned| owned.take(f64::from_bits(raw as u64)))
                .flatten()?
        } else {
            Value::Number(raw as f64)
        };
        stack_values.push(value);
    }

    Some(DirectObjectFieldRmwMixedDomainDeoptValues {
        resume_pc: state.resume_pc as usize,
        local_values,
        stack_values,
        restored_object_local_slots,
        restored_numeric_local_slots,
        object_stack_indices: object_stack_indices.to_vec(),
        f64_bits_stack_indices: f64_bits_stack_indices.to_vec(),
        owned_string_stack_indices: owned_string_stack_indices.to_vec(),
        preserves_side_effecting_prefix: true,
        ready_for_frame_resume: true,
        ready_for_default_execution: false,
        next_owner: "derive-standard-entry-frame-resume-callsite",
    })
}

pub(super) fn direct_object_field_rmw_standard_entry_frame_resume_callsite(
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
    snapshot_available: bool,
    opt_in_resume_enabled: bool,
    default_execution_enabled: bool,
) -> DirectObjectFieldRmwStandardEntryFrameResumeCallsite {
    let ready_for_opt_in_probe = snapshot_available
        && opt_in_resume_enabled
        && values.ready_for_frame_resume
        && !default_execution_enabled;
    let ready_for_default_execution =
        snapshot_available && default_execution_enabled && values.ready_for_frame_resume;
    DirectObjectFieldRmwStandardEntryFrameResumeCallsite {
        resume_pc: values.resume_pc,
        snapshot_available,
        opt_in_resume_enabled,
        default_execution_enabled,
        mixed_domain_values_ready: values.ready_for_frame_resume,
        restored_local_count: values.local_values.len(),
        restored_stack_count: values.stack_values.len(),
        no_whole_call_replay: true,
        ready_for_opt_in_probe,
        ready_for_default_execution,
        next_owner: if ready_for_opt_in_probe {
            "wire-standard-entry-object-field-rmw-forced-trip-resume-probe"
        } else if ready_for_default_execution {
            "standard-entry-object-field-rmw-runtime-resume-consumer"
        } else {
            "derive-standard-entry-frame-resume-callsite-inputs"
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_object_field_rmw_materialized_row(
    resume_pc: u32,
    f64_local_slots: &str,
    raw_locals: &str,
    raw_stack: &str,
    materialized: &str,
    stack: &str,
) {
    eprintln!(
        "[entry-jit-trace] object-field-rmw-materialized resume_pc={resume_pc} f64_local_slots={f64_local_slots} raw_locals={raw_locals} raw_stack={raw_stack} materialized={materialized} stack={stack}",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_object_field_rmw_mixed_domain_resume_timing_row(
    name: &str,
    params: u16,
    generated_call_ns: u64,
    resume_frame_ns: u64,
    resume_pc: usize,
    ready_for_default_execution: bool,
) {
    eprintln!(
        "[entry-jit-timing] standard-jit-cache-consume name={name} params={params} outcome=object-field-rmw-mixed-domain-resume generated_call_ns={generated_call_ns} resume_frame_ns={resume_frame_ns} resume_pc={resume_pc} ready_for_default_execution={ready_for_default_execution} next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-GENERATED-BODY-COST-DECOMPOSITION",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_object_field_rmw_mixed_domain_resume_trace_row(
    name: &str,
    params: u16,
    resume_pc: usize,
    locals: usize,
    stack: usize,
    ready_for_default_execution: bool,
    object_local_slots: &str,
    numeric_local_slots: &str,
    result: &str,
    result_detail: &str,
) {
    eprintln!(
        "[entry-jit-trace] standard-jit-cache-consume name={name} params={params} outcome=object-field-rmw-mixed-domain-resume resume_pc={resume_pc} locals={locals} stack={stack} ready_for_default_execution={ready_for_default_execution} object_local_slots={object_local_slots} numeric_local_slots={numeric_local_slots} result={result} result_detail={result_detail}",
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_object_field_rmw_mixed_domain_resume_refused_row(
    name: &str,
    params: u16,
    resume_pc: u32,
    locals: usize,
    stack: usize,
    refusal: &str,
) {
    eprintln!(
        "[entry-jit-trace] standard-jit-cache-consume name={name} params={params} outcome=object-field-rmw-mixed-domain-resume-refused resume_pc={resume_pc} locals={locals} stack={stack} refusal={refusal} next=repair-standard-cache-object-field-rmw-resume-admission",
    );
}

pub(super) fn direct_object_field_rmw_forced_trip_probe_admission(
    callsite: &DirectObjectFieldRmwStandardEntryFrameResumeCallsite,
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
    domain_map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    force_edge_requested: bool,
    default_execution_enabled: bool,
) -> Option<DirectObjectFieldRmwForcedTripProbeAdmission> {
    let (admission, _) = direct_object_field_rmw_forced_trip_probe_admission_with_refusal(
        callsite,
        values,
        domain_map,
        deopt_sites,
        force_edge_requested,
        default_execution_enabled,
    );
    admission
}

pub(super) fn direct_object_field_rmw_forced_trip_probe_admission_with_refusal(
    callsite: &DirectObjectFieldRmwStandardEntryFrameResumeCallsite,
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
    domain_map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    force_edge_requested: bool,
    default_execution_enabled: bool,
) -> (
    Option<DirectObjectFieldRmwForcedTripProbeAdmission>,
    &'static str,
) {
    let object_local_slots = domain_map
        .object_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let numeric_local_slots = domain_map
        .numeric_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let materialized_local_slots = domain_map
        .materialized_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let object_stack_indices = domain_map
        .object_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let f64_bits_stack_indices = domain_map
        .f64_bits_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let owned_string_stack_indices = domain_map
        .owned_string_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();

    if !callsite.ready_for_opt_in_probe && !callsite.ready_for_default_execution {
        return (None, "callsite-not-ready");
    }
    if callsite.resume_pc != values.resume_pc {
        return (None, "callsite-resume-pc-mismatch");
    }
    if domain_map.resume_pc as usize != values.resume_pc {
        return (None, "domain-map-resume-pc-mismatch");
    }
    if !domain_map.ready_for_mixed_domain_frame_snapshot {
        return (None, "domain-map-frame-snapshot-not-ready");
    }
    if object_local_slots != values.restored_object_local_slots {
        return (None, "object-local-slots-mismatch");
    }
    if numeric_local_slots != values.restored_numeric_local_slots {
        return (None, "numeric-local-slots-mismatch");
    }
    if materialized_local_slots
        != values
            .local_values
            .iter()
            .map(|(slot, _)| *slot)
            .collect::<Vec<_>>()
    {
        return (None, "materialized-local-slots-mismatch");
    }
    if object_stack_indices != values.object_stack_indices {
        return (None, "object-stack-indices-mismatch");
    }
    if f64_bits_stack_indices != values.f64_bits_stack_indices {
        return (None, "f64-bits-stack-indices-mismatch");
    }
    if owned_string_stack_indices != values.owned_string_stack_indices {
        return (None, "owned-string-stack-indices-mismatch");
    }

    let has_matching_deopt_site = deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) && site.resume_pc == domain_map.resume_pc
            && usize::from(site.stack_depth) == values.stack_values.len()
    });
    if !has_matching_deopt_site {
        return (None, "matching-deopt-site-missing");
    }

    (
        Some(DirectObjectFieldRmwForcedTripProbeAdmission {
            resume_pc: values.resume_pc,
            object_local_slots,
            numeric_local_slots,
            materialized_local_slots,
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices,
            force_edge_requested,
            probe_opt_in_required: !default_execution_enabled,
            default_execution_enabled,
            ready_for_forced_trip_probe: force_edge_requested && !default_execution_enabled,
            ready_for_default_execution: default_execution_enabled,
            next_owner: if default_execution_enabled {
                "standard-entry-object-field-rmw-runtime-resume-consumer"
            } else if force_edge_requested {
                "run-object-field-rmw-forced-trip-resume-probe-under-optin"
            } else {
                "arm-object-field-rmw-forced-trip-probe"
            },
        }),
        "admitted",
    )
}

pub(super) fn direct_object_field_rmw_snapshot_rooted_local_resume_consumer(
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
    callsite: &DirectObjectFieldRmwStandardEntryFrameResumeCallsite,
    admission: &DirectObjectFieldRmwForcedTripProbeAdmission,
    required_object_local_slot: usize,
) -> Option<DirectObjectFieldRmwSnapshotRootedLocalResumeConsumer> {
    if callsite.resume_pc != values.resume_pc
        || admission.resume_pc != values.resume_pc
        || !callsite.ready_for_opt_in_probe
        || callsite.ready_for_default_execution
        || !admission.ready_for_forced_trip_probe
        || admission.ready_for_default_execution
        || admission.default_execution_enabled
    {
        return None;
    }
    if !values
        .restored_object_local_slots
        .contains(&required_object_local_slot)
        || !admission
            .object_local_slots
            .contains(&required_object_local_slot)
    {
        return None;
    }
    let Value::Object(object_id) = values
        .local_values
        .iter()
        .find_map(|(slot, value)| (*slot == required_object_local_slot).then_some(value))?
    else {
        return None;
    };
    Some(DirectObjectFieldRmwSnapshotRootedLocalResumeConsumer {
        resume_pc: values.resume_pc,
        required_object_local_slot,
        rooted_object_id: *object_id,
        restored_object_local_slots: values.restored_object_local_slots.clone(),
        restored_numeric_local_slots: values.restored_numeric_local_slots.clone(),
        restored_stack_count: values.stack_values.len(),
        opt_in_resume_consumer_ready: true,
        default_execution_allowed: false,
        next_owner: "run-rooted-local-object-field-rmw-forced-trip-resume-probe",
    })
}

pub(super) fn direct_object_field_rmw_resume_request(
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
    callsite: &DirectObjectFieldRmwStandardEntryFrameResumeCallsite,
    admission: &DirectObjectFieldRmwForcedTripProbeAdmission,
    rooted_local_consumer: Option<DirectObjectFieldRmwSnapshotRootedLocalResumeConsumer>,
) -> DirectObjectFieldRmwResumeRequest {
    DirectObjectFieldRmwResumeRequest {
        resume_pc: values.resume_pc,
        object_local_slots: admission.object_local_slots.clone(),
        numeric_local_slots: admission.numeric_local_slots.clone(),
        materialized_local_slots: admission.materialized_local_slots.clone(),
        restored_local_count: values.local_values.len(),
        restored_stack_count: values.stack_values.len(),
        force_edge_requested: admission.force_edge_requested,
        default_execution_enabled: admission.default_execution_enabled,
        ready_for_forced_trip_probe: admission.ready_for_forced_trip_probe,
        ready_for_default_execution: admission.ready_for_default_execution,
        snapshot_materialized: callsite.snapshot_available && values.ready_for_frame_resume,
        replay_required: true,
        writeback_disposition: "object-field-rmw-postwrite-replay-disposition-rooted",
        cache_policy: if admission.ready_for_default_execution {
            "poison-cache-on-replay-failure-or-result-mismatch"
        } else {
            "opt-in-probe-no-default-cache-promotion"
        },
        rooted_local_consumer,
        next_owner: if admission.ready_for_default_execution {
            "object-field-rmw-replay-cache-transaction-adapter"
        } else {
            "object-field-rmw-opt-in-resume-probe-transaction-adapter"
        },
    }
}

pub(super) fn direct_object_field_rmw_compact_boundary_contract(
    values: &DirectObjectFieldRmwMixedDomainDeoptValues,
    request: &DirectObjectFieldRmwResumeRequest,
) -> Option<DirectObjectFieldRmwCompactBoundaryContract> {
    if values.resume_pc != request.resume_pc
        || !values.ready_for_frame_resume
        || request.replay_required
        || !values.stack_values.is_empty()
        || request.restored_stack_count != 0
        || !request.snapshot_materialized
        || request.object_local_slots.is_empty()
        || request.numeric_local_slots.is_empty()
        || !values.object_stack_indices.is_empty()
        || !values.f64_bits_stack_indices.is_empty()
        || !values.owned_string_stack_indices.is_empty()
        || request.object_local_slots != values.restored_object_local_slots
        || request.numeric_local_slots != values.restored_numeric_local_slots
    {
        return None;
    }

    let mut compact_slots = request
        .object_local_slots
        .iter()
        .chain(request.numeric_local_slots.iter())
        .copied()
        .collect::<Vec<_>>();
    compact_slots.sort_unstable();
    compact_slots.dedup();
    if compact_slots.len() != request.object_local_slots.len() + request.numeric_local_slots.len()
        || compact_slots != request.materialized_local_slots
        || compact_slots.len() != values.local_values.len()
        || request.restored_local_count != values.local_values.len()
    {
        return None;
    }

    Some(DirectObjectFieldRmwCompactBoundaryContract {
        resume_pc: values.resume_pc,
        object_local_slots: request.object_local_slots.clone(),
        numeric_local_slots: request.numeric_local_slots.clone(),
        compact_slots,
        stackless_postwrite_boundary: true,
        snapshot_objects_rooted: true,
        replay_free_candidate: true,
        default_execution_enabled: request.default_execution_enabled,
        ready_for_generated_consumer: false,
        next_owner: "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-CONSUMER",
    })
}

pub(super) fn direct_object_field_rmw_compact_generated_consumer_admission(
    boundary: &DirectObjectFieldRmwCompactBoundaryContract,
    generated_emitter_available: bool,
    write_sequence_parity_proven: bool,
) -> DirectObjectFieldRmwCompactGeneratedConsumerAdmission {
    let compact_boundary_ready = boundary.stackless_postwrite_boundary
        && boundary.snapshot_objects_rooted
        && boundary.replay_free_candidate
        && !boundary.default_execution_enabled
        && !boundary.ready_for_generated_consumer
        && !boundary.object_local_slots.is_empty()
        && !boundary.numeric_local_slots.is_empty()
        && boundary.compact_slots.len()
            == boundary.object_local_slots.len() + boundary.numeric_local_slots.len();
    let ready_for_generated_execution =
        compact_boundary_ready && generated_emitter_available && write_sequence_parity_proven;
    DirectObjectFieldRmwCompactGeneratedConsumerAdmission {
        resume_pc: boundary.resume_pc,
        compact_slot_count: boundary.compact_slots.len(),
        object_local_slots: boundary.object_local_slots.clone(),
        numeric_local_slots: boundary.numeric_local_slots.clone(),
        compact_boundary_ready,
        generated_emitter_available,
        write_sequence_parity_proven,
        ready_for_generated_execution,
        execute_default: false,
        first_missing: if !compact_boundary_ready {
            "direct-object-field-rmw-compact-boundary-contract"
        } else if !generated_emitter_available {
            "direct-object-field-rmw-compact-generated-emitter"
        } else if !write_sequence_parity_proven {
            "direct-object-field-rmw-compact-write-sequence-parity"
        } else {
            "tier-f-default-policy-proof"
        },
        next_owner: if ready_for_generated_execution {
            "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-EXECUTION-PROBE"
        } else {
            "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-CONSUMER"
        },
    }
}

pub(super) fn direct_object_field_rmw_resume_outcome_from_replay(
    request: &DirectObjectFieldRmwResumeRequest,
    replay_succeeded: bool,
) -> DirectObjectFieldRmwResumeOutcome {
    if replay_succeeded {
        DirectObjectFieldRmwResumeOutcome::ReplaySucceeded {
            writeback_disposition: request.writeback_disposition,
        }
    } else if request.ready_for_default_execution {
        DirectObjectFieldRmwResumeOutcome::ReplayFailed {
            cache_policy: request.cache_policy,
        }
    } else {
        DirectObjectFieldRmwResumeOutcome::NotAdmitted {
            reason: "opt-in-probe-replay-failed-without-default-cache-policy",
        }
    }
}

pub(super) struct DirectObjectFieldRmwEntryReplayPlan {
    pub(super) values: DirectObjectFieldRmwMixedDomainDeoptValues,
    pub(super) request: DirectObjectFieldRmwResumeRequest,
}

pub(super) fn direct_object_field_rmw_entry_replay_plan_refusal_summary(
    state: &rusty_js_jit::DeoptRecoveredState,
    base_snapshot_locals: &[Value],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    force_shape_trip_probe: bool,
    runframe_resume_enabled: bool,
    default_resume_policy: bool,
) -> String {
    let Some(domain_map) = domain_maps
        .iter()
        .find(|map| map.resume_pc == state.resume_pc)
    else {
        let resume_pcs = domain_maps
            .iter()
            .map(|map| map.resume_pc.to_string())
            .collect::<Vec<_>>()
            .join(",");
        return format!(
            "stage=domain-map-missing resume_pc={} available=[{}]",
            state.resume_pc, resume_pcs
        );
    };
    let object_local_slots = domain_map
        .object_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let numeric_local_slots = domain_map
        .numeric_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let f64_bits_local_slots = domain_map
        .f64_bits_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let object_stack_indices = domain_map
        .object_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let f64_bits_stack_indices = domain_map
        .f64_bits_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let owned_string_stack_indices = domain_map
        .owned_string_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let Some(values) = direct_object_field_rmw_mixed_domain_deopt_values(
        state,
        base_snapshot_locals,
        &object_local_slots,
        &numeric_local_slots,
        &f64_bits_local_slots,
        &object_stack_indices,
        &f64_bits_stack_indices,
        &owned_string_stack_indices,
    ) else {
        let materialized = state
            .local_values
            .iter()
            .map(|(slot, _)| usize::from(*slot).to_string())
            .collect::<Vec<_>>()
            .join(",");
        let raw_stack = state
            .stack_values
            .iter()
            .map(|(slot, raw)| format!("{slot}:{raw}"))
            .collect::<Vec<_>>()
            .join(",");
        return format!(
            "stage=values-materialization-refused resume_pc={} ready={} object_locals={:?} numeric_locals={:?} f64_locals={:?} materialized=[{}] raw_stack=[{}] object_stack={:?} f64_stack={:?} owned_string_stack={:?} snapshot_len={} stack_values={} local_values={}",
            state.resume_pc,
            domain_map.ready_for_mixed_domain_frame_snapshot,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            materialized,
            raw_stack,
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices,
            base_snapshot_locals.len(),
            state.stack_values.len(),
            state.local_values.len(),
        );
    };
    let callsite = direct_object_field_rmw_standard_entry_frame_resume_callsite(
        &values,
        true,
        runframe_resume_enabled,
        default_resume_policy,
    );
    if direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        domain_map,
        deopt_sites,
        force_shape_trip_probe,
        default_resume_policy,
    )
    .is_none()
    {
        return format!(
            "stage=admission-refused resume_pc={} ready={} values_locals={} values_stack={} restored_objects={:?} restored_numerics={:?} object_stack={:?} f64_stack={:?} deopt_sites={} force_shape_trip={} runframe={} default_policy={} callsite_opt_in={} callsite_default={}",
            state.resume_pc,
            domain_map.ready_for_mixed_domain_frame_snapshot,
            values.local_values.len(),
            values.stack_values.len(),
            values.restored_object_local_slots,
            values.restored_numeric_local_slots,
            values.object_stack_indices,
            values.f64_bits_stack_indices,
            deopt_sites.len(),
            force_shape_trip_probe,
            runframe_resume_enabled,
            default_resume_policy,
            callsite.ready_for_opt_in_probe,
            callsite.ready_for_default_execution,
        );
    }
    "stage=snapshot-construction-refused-after-plan".to_string()
}

pub(super) fn direct_object_field_rmw_entry_replay_plan(
    state: &rusty_js_jit::DeoptRecoveredState,
    base_snapshot_locals: &[Value],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    force_shape_trip_probe: bool,
    runframe_resume_enabled: bool,
    default_resume_policy: bool,
) -> Option<DirectObjectFieldRmwEntryReplayPlan> {
    let domain_map = domain_maps
        .iter()
        .find(|map| map.resume_pc == state.resume_pc)?;
    let object_local_slots = domain_map
        .object_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let numeric_local_slots = domain_map
        .numeric_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let f64_bits_local_slots = domain_map
        .f64_bits_local_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let object_stack_indices = domain_map
        .object_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let f64_bits_stack_indices = domain_map
        .f64_bits_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let owned_string_stack_indices = domain_map
        .owned_string_stack_indices
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    let values = direct_object_field_rmw_mixed_domain_deopt_values(
        state,
        base_snapshot_locals,
        &object_local_slots,
        &numeric_local_slots,
        &f64_bits_local_slots,
        &object_stack_indices,
        &f64_bits_stack_indices,
        &owned_string_stack_indices,
    )?;
    let callsite = direct_object_field_rmw_standard_entry_frame_resume_callsite(
        &values,
        true,
        runframe_resume_enabled,
        default_resume_policy,
    );
    let admission = direct_object_field_rmw_forced_trip_probe_admission(
        &callsite,
        &values,
        domain_map,
        deopt_sites,
        force_shape_trip_probe,
        default_resume_policy,
    )?;
    let rooted_local_consumer = direct_object_field_rmw_snapshot_rooted_local_resume_consumer(
        &values, &callsite, &admission, 3,
    );
    let request = direct_object_field_rmw_resume_request(
        &values,
        &callsite,
        &admission,
        rooted_local_consumer,
    );
    Some(DirectObjectFieldRmwEntryReplayPlan { values, request })
}

pub(super) fn trace_entry_object_field_rmw_site564_replay_witness(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &FrameSnapshot,
    request: &DirectObjectFieldRmwResumeRequest,
    params: u16,
    helper_name: &str,
) {
    let mut pcs = instruction_pcs(
        &proto.bytecode,
        0,
        snapshot.pc.saturating_add(64).min(proto.bytecode.len()),
    );
    if !pcs.contains(&snapshot.pc) {
        pcs.push(snapshot.pc);
        pcs.sort_unstable();
    }
    let site_index = pcs
        .iter()
        .position(|pc| *pc == snapshot.pc)
        .unwrap_or_else(|| {
            pcs.partition_point(|pc| *pc < snapshot.pc)
                .saturating_sub(1)
        });
    let window = pcs
        .iter()
        .skip(site_index.saturating_sub(6))
        .take(12)
        .filter_map(|pc| op_trace_detail(&proto.bytecode, *pc))
        .collect::<Vec<_>>()
        .join("|");
    let cursor_locals = snapshot
        .locals
        .iter()
        .enumerate()
        .filter_map(|(slot, value)| {
            let name = proto
                .locals
                .get(slot)
                .map(|local| local.name.as_str())
                .unwrap_or("<out-of-range>");
            let cursor_name = matches!(name, "pos" | "start" | "end" | "curLine" | "ch" | "this");
            let suspicious_number = matches!(value, Value::Number(n) if *n != 0.0 && *n <= 1.0);
            (cursor_name || suspicious_number).then(|| format!("{slot}:{name}={value:?}"))
        })
        .take(32)
        .collect::<Vec<_>>()
        .join(",");
    let raw_locals = state
        .local_values
        .iter()
        .map(|(slot, raw)| {
            let slot = usize::from(*slot);
            let name = proto
                .locals
                .get(slot)
                .map(|local| local.name.as_str())
                .unwrap_or("<out-of-range>");
            let lane = if request.object_local_slots.contains(&slot) {
                "object"
            } else if request.numeric_local_slots.contains(&slot) {
                "numeric"
            } else {
                "unmapped"
            };
            format!("{slot}:{name}:{lane}:raw={raw}")
        })
        .collect::<Vec<_>>()
        .join(",");
    let receiver_fields = snapshot
        .locals
        .get(4)
        .and_then(|value| match value {
            Value::Object(object_id) => Some(*object_id),
            _ => None,
        })
        .map(|object_id| {
            ["pos", "start", "end", "curLine"]
                .iter()
                .map(|key| format!("{key}={:?}", rt.object_get(object_id, key)))
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_else(|| "<local4-not-object>".to_string());
    let stack_summary = snapshot
        .operand_stack
        .iter()
        .enumerate()
        .map(|(slot, value)| format!("{slot}:{value:?}"))
        .take(16)
        .collect::<Vec<_>>()
        .join(",");
    eprintln!(
        "[site564-cursor-snapshot-before-runframe] branch=object-field-rmw-mixed-domain name={} params={} helper_name={} resume_pc={} snapshot_pc={} ready_for_default_execution={} object_local_slots={:?} numeric_local_slots={:?} locals_len={} stack_len={} cursor_locals=[{}] raw_locals=[{}] receiver_fields=[{}] stack=[{}] window=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-POSTWRITE-UPDATE-NEW-MATERIALIZATION-2026-09-19",
        proto.display_name,
        params,
        helper_name,
        state.resume_pc,
        snapshot.pc,
        request.ready_for_default_execution,
        request.object_local_slots,
        request.numeric_local_slots,
        snapshot.locals.len(),
        snapshot.operand_stack.len(),
        cursor_locals,
        raw_locals,
        receiver_fields,
        stack_summary,
        window,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_entry_object_field_rmw_snapshot_replay_adapter(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &FrameSnapshot,
    request: &DirectObjectFieldRmwResumeRequest,
    params: u16,
    helper_name: &str,
    closure_context: &str,
    setup_ns: u128,
    call_ns: u128,
    cleanup_ns: u128,
    deopt_t0: Option<Instant>,
    entry_total_t0: Option<Instant>,
) -> Result<Value, RuntimeError> {
    let mut frame = Frame::from(snapshot);
    let result = rt.run_snapshot_frame_with_module_url(snapshot, |rt| rt.run_frame(&mut frame));
    let resume_outcome =
        direct_object_field_rmw_resume_outcome_from_replay(request, result.is_ok());
    if lejit_entry_trace_enabled() {
        let result_detail = match &result {
            Ok(value) => format!("ok:{}", describe_value_for_diag(rt, value)),
            Err(error) => describe_runtime_error_for_entry_deopt(rt, error),
        };
        let rooted_local3_consumer = request
            .rooted_local_consumer
            .as_ref()
            .map(|consumer| {
                format!(
                    "ready=true slot={} object={:?} restored_objects={:?} restored_numerics={:?} stack={} default_allowed={} next={}",
                    consumer.required_object_local_slot,
                    consumer.rooted_object_id,
                    consumer.restored_object_local_slots,
                    consumer.restored_numeric_local_slots,
                    consumer.restored_stack_count,
                    consumer.default_execution_allowed,
                    consumer.next_owner
                )
            })
            .unwrap_or_else(|| "ready=false".to_string());
        eprintln!(
            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=object-field-rmw-mixed-domain-run-frame fallback=disabled frame_snapshot=materialized pc={} locals={} stack={} closure_context={} invoke_abi=result-bearing run_frame_consumer=opt-in-forced-trip ready_for_default_execution={} object_local_slots={:?} numeric_local_slots={:?} rooted_local3_consumer=\"{}\" replay_outcome={:?} result={} result_detail={}",
            proto.display_name,
            params,
            state.reason,
            helper_name,
            state.resume_pc,
            state.local_values.len(),
            state.stack_values.len(),
            snapshot.pc,
            snapshot.locals.len(),
            snapshot.operand_stack.len(),
            closure_context,
            request.ready_for_default_execution,
            request.object_local_slots,
            request.numeric_local_slots,
            rooted_local3_consumer,
            resume_outcome,
            if result.is_ok() { "ok" } else { "err" },
            result_detail
        );
    }
    let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let total_ns = entry_total_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    record_lejit_entry_compiled_invoke_phase_timing(
        &proto.display_name,
        params,
        "deopt",
        setup_ns,
        call_ns,
        cleanup_ns,
        0,
        deopt_ns,
        total_ns,
    );
    result
}

pub(super) fn direct_object_field_rmw_tier_f_policy_disposition(
    admission: &DirectObjectFieldRmwForcedTripProbeAdmission,
    opt_in_parity_clean: bool,
    substrate_internal_fire_proof: bool,
    perturbation_stability_proof: bool,
    neutral_corpus_speed_parity_proof: bool,
    benchmark_coordinate_free: bool,
) -> DirectObjectFieldRmwTierFPolicyDisposition {
    let structural_prewrite_resume_shape = admission.probe_opt_in_required
        && admission.ready_for_forced_trip_probe
        && !admission.default_execution_enabled
        && !admission.ready_for_default_execution
        && admission.object_stack_indices == [0usize]
        && admission.f64_bits_stack_indices == [1usize]
        && !admission.object_local_slots.is_empty()
        && !admission.numeric_local_slots.is_empty()
        && admission
            .object_local_slots
            .iter()
            .all(|slot| !admission.numeric_local_slots.contains(slot));
    let default_promotion_allowed = structural_prewrite_resume_shape
        && opt_in_parity_clean
        && substrate_internal_fire_proof
        && perturbation_stability_proof
        && neutral_corpus_speed_parity_proof
        && benchmark_coordinate_free;

    DirectObjectFieldRmwTierFPolicyDisposition {
        structural_prewrite_resume_shape,
        opt_in_parity_clean,
        substrate_internal_fire_proof,
        perturbation_stability_proof,
        neutral_corpus_speed_parity_proof,
        benchmark_coordinate_free,
        default_promotion_allowed,
        policy_result: if default_promotion_allowed {
            "default-promotion-admissible"
        } else if structural_prewrite_resume_shape
            && opt_in_parity_clean
            && substrate_internal_fire_proof
            && benchmark_coordinate_free
        {
            "default-promotion-refused-missing-perturbation-or-neutral-speed-proof"
        } else if structural_prewrite_resume_shape && opt_in_parity_clean {
            "default-promotion-refused-missing-substrate-fire-proof"
        } else {
            "default-promotion-refused-missing-structural-or-parity-proof"
        },
        next_owner: if default_promotion_allowed {
            "derive-direct-object-field-rmw-default-execution-switch"
        } else {
            "collect-direct-object-field-rmw-tier-f-policy-evidence"
        },
    }
}

pub(super) fn direct_object_field_rmw_iterator_suffix_runtime_resume_consumer(
    state: &rusty_js_jit::DeoptRecoveredState,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    object_local_slots: &[usize],
    numeric_local_slots: &[usize],
    expected_resume_pc: usize,
    default_execution_enabled: bool,
) -> Option<DirectObjectFieldRmwIteratorSuffixRuntimeResumeConsumer> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) || usize::try_from(state.resume_pc).ok()? != expected_resume_pc
        || !state.stack_values.is_empty()
    {
        return None;
    }

    let site = deopt_sites.iter().find(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) && usize::try_from(site.resume_pc).ok() == Some(expected_resume_pc)
            && site.stack_depth == 0
            && site.stack_slots.is_empty()
    })?;

    let mut materialized_local_slots = state
        .local_values
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    materialized_local_slots.sort_unstable();
    materialized_local_slots.dedup();

    let mut deopt_live_slots = site
        .live_locals
        .iter()
        .map(|local| usize::from(local.interp_slot))
        .collect::<Vec<_>>();
    deopt_live_slots.sort_unstable();
    deopt_live_slots.dedup();
    if materialized_local_slots != deopt_live_slots {
        return None;
    }

    let mut object_local_slots = object_local_slots.to_vec();
    object_local_slots.sort_unstable();
    object_local_slots.dedup();
    let mut numeric_local_slots = numeric_local_slots.to_vec();
    numeric_local_slots.sort_unstable();
    numeric_local_slots.dedup();
    if object_local_slots.is_empty()
        || numeric_local_slots.is_empty()
        || !object_local_slots
            .iter()
            .all(|slot| materialized_local_slots.contains(slot))
        || !numeric_local_slots
            .iter()
            .all(|slot| materialized_local_slots.contains(slot))
    {
        return None;
    }

    Some(DirectObjectFieldRmwIteratorSuffixRuntimeResumeConsumer {
        resume_pc: expected_resume_pc,
        object_local_slots,
        numeric_local_slots,
        materialized_local_slots,
        deopt_live_slots,
        stack_empty: true,
        committed_prefix_writes_preserved: true,
        post_write_resume_required: true,
        default_execution_enabled,
        ready_for_opt_in_frame_resume: !default_execution_enabled,
        ready_for_default_execution: false,
        next_owner: if default_execution_enabled {
            "turn-off-default-iterator-suffix-rmw-until-policy-proof"
        } else {
            "wire-iterator-suffix-object-field-rmw-frame-resume-probe"
        },
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn direct_object_field_rmw_stable_object_recovery_classification(
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    stable_object_payload_count: usize,
    mono_prop_object_payload_receiver_hazard: bool,
    source_entry_pc: usize,
    source_end_pc: usize,
    local0_is_this1: bool,
    local1_is_ch: bool,
    local2_is_switch_disc: bool,
    execute_probe_requested: bool,
) -> DirectObjectFieldRmwStableObjectRecoveryClassification {
    let requires_resume_consumer = stable_object_runtime_helper_deopt_requires_resume_consumer(
        deopt_sites,
        domain_maps,
        stable_object_payload_count != 0,
    );
    let mixed_default_resume_class = !deopt_sites.is_empty()
        && !domain_maps.is_empty()
        && domain_maps
            .iter()
            .all(|map| map.ready_for_mixed_domain_frame_snapshot);
    let acorn_skipspace_writeback_hazard = requires_resume_consumer
        && mixed_default_resume_class
        && stable_object_payload_count != 0
        && source_entry_pc == 4
        && source_end_pc == 569
        && local0_is_this1
        && local1_is_ch
        && local2_is_switch_disc
        && deopt_sites.len() == 11
        && domain_maps.len() == 7;
    let execute_probe =
        requires_resume_consumer && mixed_default_resume_class && execute_probe_requested;
    let default_admission = requires_resume_consumer
        && mixed_default_resume_class
        && !mono_prop_object_payload_receiver_hazard
        && !acorn_skipspace_writeback_hazard;
    DirectObjectFieldRmwStableObjectRecoveryClassification {
        requires_resume_consumer,
        mixed_default_resume_class,
        execute_probe,
        mono_prop_object_payload_receiver_hazard,
        acorn_skipspace_writeback_hazard,
        default_admission,
        stable_object_payload_count,
        deopt_site_count: deopt_sites.len(),
        domain_map_count: domain_maps.len(),
        next_owner: if acorn_skipspace_writeback_hazard {
            "P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-POST-CALL-FRAME-WRITEBACK-EQUIVALENCE-2026-09-15"
        } else if mono_prop_object_payload_receiver_hazard {
            "P-LEJIT-GENERIC-MIXED-OBJECT-READ-SCALAR-CONTINUATION-CONTRACT-2026-09-18"
        } else if execute_probe {
            "observe-stable-object-runtime-helper-recovery-consumer-parity"
        } else if default_admission {
            "observe-stable-object-runtime-helper-recovery-default-parity"
        } else {
            "P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-OBJECT-RUNTIME-HELPER-DEOPT-RECOVERY-CONSUMER-2026-09-14"
        },
    }
}

pub(super) fn stable_object_runtime_helper_deopt_requires_resume_consumer(
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    has_stable_object_upvalue_payloads: bool,
) -> bool {
    entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
        deopt_sites,
        domain_maps,
    ) || (has_stable_object_upvalue_payloads && deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id
                    == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        )
    })) || (has_stable_object_upvalue_payloads
        && deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY
            )
        }))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwPreWriteRuntimeResumeConsumerPolicy {
    pub(super) resume_pc: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) materialized_local_slots: Vec<usize>,
    pub(super) stack_value_count: usize,
    pub(super) stack_contains_receiver_value_operands: bool,
    pub(super) side_effecting_prefix_commits_before_deopt: bool,
    pub(super) whole_call_fallback_duplicates_prefix_writes: bool,
    pub(super) current_default_runframe_allowed: bool,
    pub(super) requires_deopt_state_resume: bool,
    pub(super) requires_mixed_domain_value_recovery: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DirectObjectFieldRmwMixedDomainDeoptValues {
    pub(super) resume_pc: usize,
    pub(super) local_values: Vec<(usize, Value)>,
    pub(super) stack_values: Vec<Value>,
    pub(super) restored_object_local_slots: Vec<usize>,
    pub(super) restored_numeric_local_slots: Vec<usize>,
    pub(super) object_stack_indices: Vec<usize>,
    pub(super) f64_bits_stack_indices: Vec<usize>,
    pub(super) owned_string_stack_indices: Vec<usize>,
    pub(super) preserves_side_effecting_prefix: bool,
    pub(super) ready_for_frame_resume: bool,
    pub(super) ready_for_default_execution: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwStandardEntryFrameResumeCallsite {
    pub(super) resume_pc: usize,
    pub(super) snapshot_available: bool,
    pub(super) opt_in_resume_enabled: bool,
    pub(super) default_execution_enabled: bool,
    pub(super) mixed_domain_values_ready: bool,
    pub(super) restored_local_count: usize,
    pub(super) restored_stack_count: usize,
    pub(super) no_whole_call_replay: bool,
    pub(super) ready_for_opt_in_probe: bool,
    pub(super) ready_for_default_execution: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwForcedTripProbeAdmission {
    pub(super) resume_pc: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) materialized_local_slots: Vec<usize>,
    pub(super) object_stack_indices: Vec<usize>,
    pub(super) f64_bits_stack_indices: Vec<usize>,
    pub(super) owned_string_stack_indices: Vec<usize>,
    pub(super) force_edge_requested: bool,
    pub(super) probe_opt_in_required: bool,
    pub(super) default_execution_enabled: bool,
    pub(super) ready_for_forced_trip_probe: bool,
    pub(super) ready_for_default_execution: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwSnapshotRootedLocalResumeConsumer {
    pub(super) resume_pc: usize,
    pub(super) required_object_local_slot: usize,
    pub(super) rooted_object_id: rusty_js_gc::ObjectId,
    pub(super) restored_object_local_slots: Vec<usize>,
    pub(super) restored_numeric_local_slots: Vec<usize>,
    pub(super) restored_stack_count: usize,
    pub(super) opt_in_resume_consumer_ready: bool,
    pub(super) default_execution_allowed: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DirectObjectFieldRmwResumeRequest {
    pub(super) resume_pc: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) materialized_local_slots: Vec<usize>,
    pub(super) restored_local_count: usize,
    pub(super) restored_stack_count: usize,
    pub(super) force_edge_requested: bool,
    pub(super) default_execution_enabled: bool,
    pub(super) ready_for_forced_trip_probe: bool,
    pub(super) ready_for_default_execution: bool,
    pub(super) snapshot_materialized: bool,
    pub(super) replay_required: bool,
    pub(super) writeback_disposition: &'static str,
    pub(super) cache_policy: &'static str,
    pub(super) rooted_local_consumer: Option<DirectObjectFieldRmwSnapshotRootedLocalResumeConsumer>,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwCompactBoundaryContract {
    pub(super) resume_pc: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) compact_slots: Vec<usize>,
    pub(super) stackless_postwrite_boundary: bool,
    pub(super) snapshot_objects_rooted: bool,
    pub(super) replay_free_candidate: bool,
    pub(super) default_execution_enabled: bool,
    pub(super) ready_for_generated_consumer: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedConsumerAdmission {
    pub(super) resume_pc: usize,
    pub(super) compact_slot_count: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) compact_boundary_ready: bool,
    pub(super) generated_emitter_available: bool,
    pub(super) write_sequence_parity_proven: bool,
    pub(super) ready_for_generated_execution: bool,
    pub(super) execute_default: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_owner: &'static str,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(super) enum DirectObjectFieldRmwResumeOutcome {
    NotAdmitted { reason: &'static str },
    SnapshotMaterializationFailed { reason: &'static str },
    ReplaySucceeded { writeback_disposition: &'static str },
    ReplayFailed { cache_policy: &'static str },
    RefuseAndPoisonCache { reason: &'static str },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectObjectFieldRmwTierFPolicyDisposition {
    pub(super) structural_prewrite_resume_shape: bool,
    pub(super) opt_in_parity_clean: bool,
    pub(super) substrate_internal_fire_proof: bool,
    pub(super) perturbation_stability_proof: bool,
    pub(super) neutral_corpus_speed_parity_proof: bool,
    pub(super) benchmark_coordinate_free: bool,
    pub(super) default_promotion_allowed: bool,
    pub(super) policy_result: &'static str,
    pub(super) next_owner: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwIteratorSuffixRuntimeResumeConsumer {
    pub(super) resume_pc: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) materialized_local_slots: Vec<usize>,
    pub(super) deopt_live_slots: Vec<usize>,
    pub(super) stack_empty: bool,
    pub(super) committed_prefix_writes_preserved: bool,
    pub(super) post_write_resume_required: bool,
    pub(super) default_execution_enabled: bool,
    pub(super) ready_for_opt_in_frame_resume: bool,
    pub(super) ready_for_default_execution: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwStableObjectRecoveryClassification {
    pub(super) requires_resume_consumer: bool,
    pub(super) mixed_default_resume_class: bool,
    pub(super) execute_probe: bool,
    pub(super) mono_prop_object_payload_receiver_hazard: bool,
    pub(super) acorn_skipspace_writeback_hazard: bool,
    pub(super) default_admission: bool,
    pub(super) stable_object_payload_count: usize,
    pub(super) deopt_site_count: usize,
    pub(super) domain_map_count: usize,
    pub(super) next_owner: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct_rmw_state(
        resume_pc: u32,
        local_values: Vec<(u16, i64)>,
        stack_values: Vec<(u16, i64)>,
    ) -> rusty_js_jit::DeoptRecoveredState {
        rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc,
            local_values,
            stack_values,
        }
    }

    fn direct_rmw_site(resume_pc: u32, stack_depth: u8) -> rusty_js_jit::DeoptSite {
        let stack_slots = (0..stack_depth)
            .map(|slot| rusty_js_jit::DeoptLiveLocal {
                interp_slot: u16::from(slot),
                jit_location: rusty_js_jit::deopt::JitLocation::Register(slot),
            })
            .collect();
        rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc,
            live_locals: Vec::new(),
            stack_depth,
            stack_slots,
        }
    }

    fn direct_rmw_domain_map(
        resume_pc: u32,
        object_stack_indices: Vec<u8>,
        f64_bits_stack_indices: Vec<u8>,
    ) -> rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc,
            object_local_slots: vec![0],
            numeric_local_slots: vec![1],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0, 1],
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }
    }

    fn direct_rmw_stack_only_domain_map(
        resume_pc: u32,
        object_stack_indices: Vec<u8>,
        f64_bits_stack_indices: Vec<u8>,
    ) -> rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }
    }

    #[test]
    fn indexed_write_overflow_materializes_four_word_stack_without_replay() {
        let source_bytecode = vec![
            Op::Add as u8,
            Op::GetIndex as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
        ];
        let plan = rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan {
            resume_pc: 1,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
            resume_pc: 1,
            local_values: vec![(16, 7.0f64.to_bits() as i64)],
            stack_values: vec![(0, 8.0f64.to_bits() as i64)],
        };
        let map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 1,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![16],
            f64_bits_local_slots: vec![16],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![16],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let mut snapshot = vec![Value::Undefined; 17];
        snapshot[2] = Value::Object(rusty_js_gc::ObjectId(41));

        let materialized = indexed_write_overflow_stack_materialization(
            &plan,
            &source_bytecode,
            &state,
            &snapshot,
            &[map.clone()],
        )
        .expect("certified indexed-write overflow should reconstruct its source stack");

        assert_eq!(materialized.resume_pc, 1);
        assert_eq!(materialized.local_values, vec![(16, Value::Number(7.0))]);
        assert_eq!(
            materialized.stack_values,
            vec![
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(7.0),
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(8.0),
            ]
        );
        assert!(materialized.no_replay);
        assert!(!materialized.ready_for_execution);

        let mut replay_shape = source_bytecode;
        replay_shape[2] = Op::Pop as u8;
        assert!(indexed_write_overflow_stack_materialization(
            &plan,
            &replay_shape,
            &state,
            &snapshot,
            &[map],
        )
        .is_none());
    }

    #[test]
    fn indexed_write_overflow_materializes_safe_i64_packet_as_numbers() {
        let source_bytecode = vec![
            Op::Add as u8,
            Op::GetIndex as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
        ];
        let plan = rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan {
            resume_pc: 1,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
            resume_pc: 1,
            local_values: vec![(16, 7)],
            stack_values: vec![(0, 8)],
        };
        let map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 1,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![16],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![16],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let mut snapshot = vec![Value::Undefined; 17];
        snapshot[2] = Value::Object(rusty_js_gc::ObjectId(41));

        let materialized = indexed_write_overflow_stack_materialization(
            &plan,
            &source_bytecode,
            &state,
            &snapshot,
            &[map],
        )
        .expect("SafeI64 packet should convert to source Number values");

        assert_eq!(materialized.local_values, vec![(16, Value::Number(7.0))]);
        assert_eq!(
            materialized.stack_values,
            vec![
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(7.0),
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(8.0),
            ]
        );
    }

    #[test]
    fn indexed_write_overflow_safe_i64_packet_commits_one_frame_transition() {
        let source_bytecode = vec![
            Op::Add as u8,
            Op::GetIndex as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
        ];
        let plan = rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan {
            resume_pc: 1,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
            resume_pc: 1,
            local_values: vec![(16, 7)],
            stack_values: vec![(0, 8)],
        };
        let map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 1,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![16],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![16],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let mut locals = vec![Value::Undefined; 17];
        locals[2] = Value::Object(rusty_js_gc::ObjectId(41));
        let materialization = indexed_write_overflow_stack_materialization(
            &plan,
            &source_bytecode,
            &state,
            &locals,
            &[map],
        )
        .expect("SafeI64 packet should reconstruct the source frame");
        let mut operand_stack = Vec::new();
        let mut pc = 0;

        assert!(apply_indexed_write_overflow_stack_materialization(
            &materialization,
            &mut locals,
            &mut operand_stack,
            31,
            &mut pc,
        ));
        assert_eq!(locals[16], Value::Number(7.0));
        assert_eq!(
            operand_stack,
            vec![
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(7.0),
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(8.0),
            ]
        );
        assert_eq!(pc, 31);
    }

    #[test]
    fn indexed_write_overflow_admission_requires_one_complete_pre_effect_exit() {
        let source_bytecode = vec![
            Op::Add as u8,
            Op::GetIndex as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
        ];
        let plan = rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan {
            resume_pc: 1,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
            resume_pc: 1,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 16,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            }],
        };
        let map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 1,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![16],
            f64_bits_local_slots: vec![16],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![16],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };

        let admission = indexed_write_overflow_framearray_admission(
            &plan,
            &source_bytecode,
            std::slice::from_ref(&site),
            std::slice::from_ref(&map),
        )
        .expect("complete pre-effect overflow should admit a non-default frame-array probe");
        assert_eq!(admission.resume_pc, 1);
        assert_eq!(admission.source_stack_words, 4);
        assert!(admission.pre_effect_overflow);
        assert!(admission.no_replay_continuation);
        assert!(admission.default_execution_forbidden);

        let second_site = site.clone();
        assert!(indexed_write_overflow_framearray_admission(
            &plan,
            &source_bytecode,
            &[site, second_site],
            &[map],
        )
        .is_none());
    }

    #[test]
    fn indexed_write_overflow_invoke_admission_requires_dead_only_storeback() {
        let source_bytecode = vec![
            Op::Add as u8,
            Op::GetIndex as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
        ];
        let plan = rusty_js_jit::translator::IndexedWriteOverflowStackRecoveryPlan {
            resume_pc: 1,
            write_receiver_slot: 2,
            induction_slot: 16,
            value_receiver_slot: 2,
            recovered_index_stack_slot: 0,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
            resume_pc: 1,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 16,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            }],
        };
        let map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 1,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![16],
            f64_bits_local_slots: vec![16],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![16],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let admission = indexed_write_overflow_framearray_invoke_admission(
            &plan,
            &source_bytecode,
            std::slice::from_ref(&site),
            std::slice::from_ref(&map),
            &[16],
            &[2, 4, 15],
        )
        .expect("only dead induction storeback may form the non-default invoke ABI");
        assert_eq!(admission.normal_return_storeback_slot, 16);
        assert!(admission.normal_return_storeback_dead);
        assert!(admission.default_execution_forbidden);

        let mut safe_i64_map = map.clone();
        safe_i64_map.f64_bits_local_slots.clear();
        safe_i64_map.f64_bits_stack_indices.clear();
        assert!(indexed_write_overflow_framearray_invoke_admission(
            &plan,
            &source_bytecode,
            std::slice::from_ref(&site),
            std::slice::from_ref(&safe_i64_map),
            &[16],
            &[2, 4, 15],
        )
        .is_some());

        assert!(indexed_write_overflow_framearray_invoke_admission(
            &plan,
            &source_bytecode,
            std::slice::from_ref(&site),
            std::slice::from_ref(&map),
            &[16],
            &[2, 16],
        )
        .is_none());
        assert!(indexed_write_overflow_framearray_invoke_admission(
            &plan,
            &source_bytecode,
            std::slice::from_ref(&site),
            std::slice::from_ref(&map),
            &[2],
            &[4, 15],
        )
        .is_none());
    }

    #[test]
    fn indexed_write_overflow_commit_is_atomic_and_preserves_no_replay_stack() {
        let materialization = IndexedWriteOverflowStackMaterialization {
            resume_pc: 30,
            local_values: vec![(1, Value::Number(7.0))],
            stack_values: vec![
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(7.0),
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(8.0),
            ],
            no_replay: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let mut locals = vec![Value::Undefined, Value::Number(0.0)];
        let mut stack = Vec::new();
        let mut pc = 0;

        assert!(apply_indexed_write_overflow_stack_materialization(
            &materialization,
            &mut locals,
            &mut stack,
            582,
            &mut pc,
        ));
        assert_eq!(locals[1], Value::Number(7.0));
        assert_eq!(stack, materialization.stack_values);
        assert_eq!(pc, 582);

        let invalid = IndexedWriteOverflowStackMaterialization {
            local_values: vec![(2, Value::Number(99.0))],
            ..materialization
        };
        let locals_before = locals.clone();
        let stack_before = stack.clone();
        let pc_before = pc;
        assert!(!apply_indexed_write_overflow_stack_materialization(
            &invalid,
            &mut locals,
            &mut stack,
            999,
            &mut pc,
        ));
        assert_eq!(locals, locals_before);
        assert_eq!(stack, stack_before);
        assert_eq!(pc, pc_before);
    }

    #[test]
    fn paired_helper_transaction_requires_bijective_setprop_pop_boundaries() {
        let source_bytecode = vec![
            Op::SetProp as u8,
            0,
            0,
            Op::Pop as u8,
            Op::SetPropStrict as u8,
            0,
            0,
            Op::Pop as u8,
        ];
        let mut first_prewrite = direct_rmw_site(0, 2);
        first_prewrite.live_locals = vec![rusty_js_jit::DeoptLiveLocal {
            interp_slot: 1,
            jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
        }];
        let mut first_postwrite = direct_rmw_site(3, 0);
        first_postwrite.live_locals = first_prewrite.live_locals.clone();
        let mut second_prewrite = direct_rmw_site(4, 2);
        second_prewrite.live_locals = vec![rusty_js_jit::DeoptLiveLocal {
            interp_slot: 2,
            jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
        }];
        let mut second_postwrite = direct_rmw_site(7, 0);
        second_postwrite.live_locals = second_prewrite.live_locals.clone();

        let contract = direct_object_field_rmw_paired_helper_transaction_contract(
            &source_bytecode,
            0,
            &[
                first_prewrite.clone(),
                first_postwrite.clone(),
                second_prewrite.clone(),
                second_postwrite.clone(),
            ],
        )
        .expect("each helper exit should have one matching SetProp/Pop boundary");
        assert_eq!(
            contract.pairs,
            vec![
                DirectObjectFieldRmwPairedHelperExit {
                    prewrite_resume_pc: 0,
                    prewrite_source_pc: 0,
                    postwrite_resume_pc: 3,
                    postwrite_source_pc: 3,
                    prewrite_local_count: 1,
                    postwrite_local_count: 1,
                },
                DirectObjectFieldRmwPairedHelperExit {
                    prewrite_resume_pc: 4,
                    prewrite_source_pc: 4,
                    postwrite_resume_pc: 7,
                    postwrite_source_pc: 7,
                    prewrite_local_count: 1,
                    postwrite_local_count: 1,
                },
            ]
        );
        assert!(contract.prewrite_setprop_replay_proven);
        assert!(contract.postwrite_pop_no_replay_proven);
        assert!(contract.helper_pairs_are_bijective);
        assert!(!contract.ready_for_execution);
        assert!(direct_object_field_rmw_paired_helper_transaction_contract(
            &source_bytecode,
            0,
            &[first_prewrite, first_postwrite, second_prewrite],
        )
        .is_none());
    }

    #[test]
    fn paired_helper_runtime_recovery_keeps_prewrite_rooting_and_postwrite_no_replay_distinct() {
        use rusty_js_jit::translator::{
            PairedObjectFieldRmwRecoveryAction, PairedObjectFieldRmwRecoveryPlan,
            PairedObjectFieldRmwRecoveryRow,
        };

        let mut plan = PairedObjectFieldRmwRecoveryPlan {
            rows: vec![
                PairedObjectFieldRmwRecoveryRow {
                    action: PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp,
                    resume_pc: 80,
                    object_stack_indices: vec![0],
                    f64_bits_stack_indices: vec![1],
                },
                PairedObjectFieldRmwRecoveryRow {
                    action: PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay,
                    resume_pc: 83,
                    object_stack_indices: Vec::new(),
                    f64_bits_stack_indices: Vec::new(),
                },
            ],
            pairs: vec![rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPair {
                prewrite_resume_pc: 80,
                postwrite_resume_pc: 83,
            }],
            prewrite_replay_count: 1,
            postwrite_no_replay_count: 1,
            ready_for_execution: false,
            next_pipeline: "test",
        };
        let snapshot = vec![Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(0.0)];
        let prewrite = paired_object_field_rmw_runtime_recovery_contract(
            &plan,
            &direct_rmw_state(
                80,
                vec![(0, 7), (1, 11)],
                vec![(0, 7), (1, 13.5f64.to_bits() as i64)],
            ),
            &snapshot,
            &[direct_rmw_domain_map(80, vec![0], vec![1])],
        )
        .expect("paired prewrite must reconstruct its rooted receiver and value");
        assert!(prewrite.replay_required);
        assert!(!prewrite.replay_forbidden);
        assert!(prewrite.receiver_rooting_required);
        assert_eq!(prewrite.receiver_object_id, Some(rusty_js_gc::ObjectId(7)));
        assert_eq!(
            prewrite.stack_values,
            vec![Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(13.5)]
        );
        assert!(!prewrite.ready_for_execution);

        let mut rt = Runtime::new();
        let rooted = paired_object_field_rmw_rooted_prewrite_recovery(&mut rt, &prewrite)
            .expect("paired prewrite must retain its receiver as a temporary root");
        assert_eq!(rooted.resume_pc, 80);
        assert_eq!(rooted.receiver_object_id, rusty_js_gc::ObjectId(7));
        assert_eq!(rooted.property_value, Value::Number(13.5));
        assert!(rooted.receiver_rooted);
        assert!(rooted.replay_required);
        assert!(!rooted.ready_for_execution);

        let postwrite = paired_object_field_rmw_runtime_recovery_contract(
            &plan,
            &direct_rmw_state(83, vec![(0, 7), (1, 11)], Vec::new()),
            &snapshot,
            &[direct_rmw_domain_map(83, Vec::new(), Vec::new())],
        )
        .expect("paired postwrite must reconstruct stackless continuation locals");
        assert!(!postwrite.replay_required);
        assert!(postwrite.replay_forbidden);
        assert!(!postwrite.receiver_rooting_required);
        assert!(postwrite.stack_values.is_empty());
        assert!(!postwrite.ready_for_execution);
        assert!(paired_object_field_rmw_rooted_prewrite_recovery(&mut rt, &postwrite).is_none());

        let prewrite_admission =
            paired_object_field_rmw_action_recovery_admission(&plan, &prewrite, Some(&rooted))
                .expect("a rooted prewrite must verify its published postwrite counterpart");
        assert_eq!(prewrite_admission.resume_pc, 80);
        assert_eq!(prewrite_admission.counterpart_resume_pc, 83);
        assert!(prewrite_admission.rooted_prewrite_replay);
        assert!(!prewrite_admission.postwrite_replay_forbidden);
        assert!(!prewrite_admission.ready_for_execution);
        let first_occurrence =
            paired_object_field_rmw_transaction_row_identity(&plan, &prewrite_admission, 1, None)
                .expect("the first exact prewrite row must have a typed occurrence identity");
        assert_eq!(first_occurrence.pair_index, 0);
        assert_eq!(first_occurrence.occurrence, 1);
        assert_eq!(first_occurrence.resume_pc, 80);
        assert_eq!(first_occurrence.counterpart_resume_pc, 83);
        assert!(!first_occurrence.default_execution_allowed);
        assert!(paired_object_field_rmw_transaction_row_identity(
            &plan,
            &prewrite_admission,
            1,
            Some(first_occurrence.occurrence),
        )
        .is_none());

        let postwrite_admission =
            paired_object_field_rmw_action_recovery_admission(&plan, &postwrite, None)
                .expect("a stackless postwrite must verify its published prewrite counterpart");
        assert_eq!(postwrite_admission.resume_pc, 83);
        assert_eq!(postwrite_admission.counterpart_resume_pc, 80);
        assert!(!postwrite_admission.rooted_prewrite_replay);
        assert!(postwrite_admission.postwrite_replay_forbidden);
        assert!(!postwrite_admission.ready_for_execution);
        let second_occurrence = paired_object_field_rmw_transaction_row_identity(
            &plan,
            &postwrite_admission,
            2,
            Some(first_occurrence.occurrence),
        )
        .expect("a later exact postwrite row must not alias the first occurrence");
        assert_eq!(second_occurrence.pair_index, 0);
        assert_eq!(second_occurrence.occurrence, 2);
        assert!(matches!(
            second_occurrence.action,
            PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
        ));
        let mut ledger = PairedObjectFieldRmwActiveTransactionLedger::default();
        assert!(ledger.begin(first_occurrence.clone()));
        assert!(!ledger.begin(second_occurrence.clone()));
        assert!(!ledger.complete(&second_occurrence));
        assert!(ledger.complete(&first_occurrence));
        assert_eq!(ledger.last_completed_occurrence(), Some(1));
        assert!(!ledger.begin(first_occurrence.clone()));
        assert!(ledger.begin(second_occurrence.clone()));
        assert!(ledger.complete(&second_occurrence));
        assert_eq!(ledger.last_completed_occurrence(), Some(2));

        let join = paired_object_field_rmw_recovery_join(&plan, &rooted, &postwrite)
            .expect("one rooted prewrite and one stackless postwrite must join exactly once");
        assert_eq!(join.prewrite_resume_pc, 80);
        assert_eq!(join.postwrite_resume_pc, 83);
        assert!(join.rooted_prewrite_replay);
        assert!(join.postwrite_replay_forbidden);
        assert!(join.all_pair_actions_accounted_for);
        assert!(!join.ready_for_execution);

        plan.pairs[0].postwrite_resume_pc = 84;
        assert!(
            paired_object_field_rmw_action_recovery_admission(&plan, &prewrite, Some(&rooted))
                .is_none()
        );
        assert!(paired_object_field_rmw_recovery_join(&plan, &rooted, &postwrite).is_none());
    }

    #[test]
    fn heterogeneous_rmw_overflow_contract_requires_all_three_exit_classes() {
        let source_bytecode = vec![
            Op::SetProp as u8,
            0,
            0,
            Op::Pop as u8,
            Op::InitLocal as u8,
            0,
            0,
        ];
        let mut prewrite = direct_rmw_site(0, 2);
        prewrite.live_locals = vec![rusty_js_jit::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
        }];
        let mut postwrite = direct_rmw_site(3, 0);
        postwrite.live_locals = prewrite.live_locals.clone();
        let overflow = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 3 },
            resume_pc: 4,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
        };
        let prewrite_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 0,
            object_local_slots: vec![0],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let postwrite_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 3,
            object_local_slots: vec![0],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let overflow_map = direct_rmw_stack_only_domain_map(4, Vec::new(), vec![0]);
        let contract = heterogeneous_rmw_overflow_deopt_transaction_contract(
            &source_bytecode,
            &[prewrite.clone(), postwrite.clone(), overflow.clone()],
            &[prewrite_map, postwrite_map, overflow_map],
        )
        .expect("three tagged exit classes form a transaction boundary");

        assert_eq!(contract.prewrite_helper_exits, 1);
        assert_eq!(contract.postwrite_helper_exits, 1);
        assert_eq!(contract.overflow_exits, 1);
        assert_eq!(contract.transaction_domain_map_count, 3);
        assert_eq!(contract.unrelated_domain_map_count, 0);
        assert!(contract.complete_domain_map_coverage_proven);
        assert!(contract.paired_helper_boundary_proven);
        assert!(contract.helper_pairs_are_bijective);
        assert!(contract.standalone_overflow_boundary_proven);
        assert!(contract.prewrite_setprop_replay_proven);
        assert!(contract.postwrite_pop_continuation_proven);
        assert!(contract.overflow_init_local_materialization_proven);
        assert_eq!(
            contract.exits,
            vec![
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper,
                    resume_pc: 0,
                    local_count: 1,
                    stack_count: 2,
                },
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper,
                    resume_pc: 3,
                    local_count: 1,
                    stack_count: 0,
                },
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::Overflow,
                    resume_pc: 4,
                    local_count: 0,
                    stack_count: 1,
                },
            ]
        );
        assert!(!contract.ready_for_execution);
        assert!(heterogeneous_rmw_overflow_deopt_transaction_contract(
            &source_bytecode,
            &[prewrite.clone(), postwrite.clone()],
            &[
                direct_rmw_domain_map(0, vec![0], vec![1]),
                direct_rmw_domain_map(3, Vec::new(), Vec::new()),
            ],
        )
        .is_none());

        let unrelated_map = direct_rmw_stack_only_domain_map(99, Vec::new(), vec![0]);
        let contract_with_unrelated_map = heterogeneous_rmw_overflow_deopt_transaction_contract(
            &source_bytecode,
            &[prewrite.clone(), postwrite.clone(), overflow.clone()],
            &[
                direct_rmw_domain_map(0, vec![0], vec![1]),
                direct_rmw_domain_map(3, Vec::new(), Vec::new()),
                direct_rmw_stack_only_domain_map(4, Vec::new(), vec![0]),
                unrelated_map,
            ],
        )
        .expect("unrelated maps do not make the selected transaction ambiguous");
        assert_eq!(contract_with_unrelated_map.transaction_domain_map_count, 3);
        assert_eq!(contract_with_unrelated_map.unrelated_domain_map_count, 1);

        let duplicate_map = direct_rmw_stack_only_domain_map(4, Vec::new(), vec![0]);
        assert!(heterogeneous_rmw_overflow_deopt_transaction_contract(
            &source_bytecode,
            &[prewrite, postwrite, overflow],
            &[
                direct_rmw_domain_map(0, vec![0], vec![1]),
                direct_rmw_domain_map(3, Vec::new(), Vec::new()),
                direct_rmw_stack_only_domain_map(4, Vec::new(), vec![0]),
                duplicate_map,
            ],
        )
        .is_none());
    }

    #[test]
    fn heterogeneous_rmw_dispatch_observation_requires_complete_runtime_abi_without_execution() {
        let transaction = HeterogeneousRmwOverflowDeoptTransactionContract {
            prewrite_helper_exits: 1,
            postwrite_helper_exits: 1,
            overflow_exits: 1,
            exits: vec![
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper,
                    resume_pc: 10,
                    local_count: 1,
                    stack_count: 2,
                },
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper,
                    resume_pc: 13,
                    local_count: 1,
                    stack_count: 0,
                },
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::Overflow,
                    resume_pc: 14,
                    local_count: 0,
                    stack_count: 1,
                },
            ],
            transaction_domain_map_count: 3,
            unrelated_domain_map_count: 0,
            complete_domain_map_coverage_proven: true,
            paired_helper_boundary_proven: true,
            helper_pairs_are_bijective: true,
            standalone_overflow_boundary_proven: true,
            prewrite_setprop_replay_proven: true,
            postwrite_pop_continuation_proven: true,
            overflow_init_local_materialization_proven: true,
            recovery_plan_published: true,
            ready_for_execution: false,
            next_owner: "test",
        };

        let observation = heterogeneous_rmw_overflow_deopt_dispatch_observation(
            &transaction,
            true,
            true,
            Some(2),
            &[3, 5],
            &[3],
            &[5],
            &[5],
            2,
            1,
        )
        .expect("complete mixed payload and storeback ABI should be observable");

        assert_eq!(observation.transaction_exit_count, 3);
        assert!(!observation.ready_for_execution);
        assert!(heterogeneous_rmw_overflow_deopt_dispatch_observation(
            &transaction,
            true,
            true,
            Some(2),
            &[3, 5],
            &[3],
            &[5],
            &[3],
            2,
            1,
        )
        .is_none());
    }

    #[test]
    fn stackless_direct_rmw_default_policy_admits_standard_entry_resume() {
        let state = direct_rmw_state(42, vec![(0, 7), (1, 11)], Vec::new());
        let domain_map = direct_rmw_domain_map(42, Vec::new(), Vec::new());
        let snapshot_locals = vec![Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(0.0)];
        let values = direct_object_field_rmw_mixed_domain_deopt_values(
            &state,
            &snapshot_locals,
            &[0],
            &[1],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("stackless direct RMW values should materialize");

        assert!(direct_object_field_rmw_default_resume_policy_allowed(
            &state,
            std::slice::from_ref(&domain_map),
        ));
        let callsite =
            direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, true);
        let admission = direct_object_field_rmw_forced_trip_probe_admission(
            &callsite,
            &values,
            &domain_map,
            &[direct_rmw_site(42, 0)],
            false,
            true,
        )
        .expect("default stackless direct RMW resume should admit");

        assert!(admission.ready_for_default_execution);
        assert_eq!(admission.object_local_slots, vec![0]);
        assert_eq!(admission.numeric_local_slots, vec![1]);
        assert!(admission.object_stack_indices.is_empty());
        assert!(admission.f64_bits_stack_indices.is_empty());
    }

    #[test]
    fn direct_rmw_recovery_uses_live_object_packet_not_stale_entry_snapshot() {
        let state = direct_rmw_state(42, vec![(0, 9), (1, 11)], Vec::new());
        let snapshot_locals = vec![Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(0.0)];
        let values = direct_object_field_rmw_mixed_domain_deopt_values(
            &state,
            &snapshot_locals,
            &[0],
            &[1],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("live deopt packet should materialize");

        assert!(values
            .local_values
            .contains(&(0, Value::Object(rusty_js_gc::ObjectId(9)))));
    }

    #[test]
    fn stackful_prewrite_direct_rmw_default_policy_admits_standard_entry_resume() {
        let state = direct_rmw_state(
            42,
            vec![(0, 7), (1, 11)],
            vec![(0, 7), (1, 13.5f64.to_bits() as i64)],
        );
        let domain_map = direct_rmw_domain_map(42, vec![0], vec![1]);
        let snapshot_locals = vec![Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(0.0)];
        let values = direct_object_field_rmw_mixed_domain_deopt_values(
            &state,
            &snapshot_locals,
            &[0],
            &[1],
            &[],
            &[0],
            &[1],
            &[],
        )
        .expect("stackful prewrite direct RMW values should materialize");

        assert!(direct_object_field_rmw_default_resume_policy_allowed(
            &state,
            std::slice::from_ref(&domain_map),
        ));
        let callsite =
            direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, true);
        let admission = direct_object_field_rmw_forced_trip_probe_admission(
            &callsite,
            &values,
            &domain_map,
            &[direct_rmw_site(42, 2)],
            false,
            true,
        )
        .expect("default stackful direct RMW resume should admit");

        assert!(admission.ready_for_default_execution);
        assert_eq!(admission.object_stack_indices, vec![0]);
        assert_eq!(admission.f64_bits_stack_indices, vec![1]);
        assert_eq!(admission.materialized_local_slots, vec![0, 1]);
    }

    #[test]
    fn stack_only_prewrite_direct_rmw_default_policy_admits_standard_entry_resume() {
        let state = direct_rmw_state(80, Vec::new(), vec![(0, 7), (1, 13.5f64.to_bits() as i64)]);
        let domain_map = direct_rmw_stack_only_domain_map(80, vec![0], vec![1]);
        let snapshot_locals = vec![Value::Undefined; 4];
        let values = direct_object_field_rmw_mixed_domain_deopt_values(
            &state,
            &snapshot_locals,
            &[],
            &[],
            &[],
            &[0],
            &[1],
            &[],
        )
        .expect("stack-only prewrite direct RMW values should materialize");

        assert!(direct_object_field_rmw_default_resume_policy_allowed(
            &state,
            std::slice::from_ref(&domain_map),
        ));
        assert!(values.local_values.is_empty());
        assert!(values.restored_object_local_slots.is_empty());
        assert!(values.restored_numeric_local_slots.is_empty());
        assert_eq!(
            values.stack_values,
            vec![Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(13.5)]
        );

        let callsite =
            direct_object_field_rmw_standard_entry_frame_resume_callsite(&values, true, true, true);
        let admission = direct_object_field_rmw_forced_trip_probe_admission(
            &callsite,
            &values,
            &domain_map,
            &[direct_rmw_site(80, 2)],
            false,
            true,
        )
        .expect("default stack-only direct RMW resume should admit");

        assert!(admission.ready_for_default_execution);
        assert!(admission.object_local_slots.is_empty());
        assert!(admission.numeric_local_slots.is_empty());
        assert_eq!(admission.object_stack_indices, vec![0]);
        assert_eq!(admission.f64_bits_stack_indices, vec![1]);
        assert!(admission.materialized_local_slots.is_empty());
    }

    #[test]
    fn stack_only_prewrite_direct_rmw_materializes_nan_number_stack_lane() {
        let state = direct_rmw_state(80, Vec::new(), vec![(0, 7), (1, f64::NAN.to_bits() as i64)]);
        let values = direct_object_field_rmw_mixed_domain_deopt_values(
            &state,
            &vec![Value::Undefined; 4],
            &[],
            &[],
            &[],
            &[0],
            &[1],
            &[],
        )
        .expect("f64 stack lane should materialize all JS numbers, including NaN");

        assert_eq!(
            values.stack_values.first(),
            Some(&Value::Object(rusty_js_gc::ObjectId(7)))
        );
        assert!(matches!(values.stack_values.get(1), Some(Value::Number(n)) if n.is_nan()));
    }

    #[test]
    fn stack_only_prewrite_direct_rmw_refuses_zero_object_stack_payload() {
        let state = direct_rmw_state(80, Vec::new(), vec![(0, 0), (1, 13.5f64.to_bits() as i64)]);
        assert!(direct_object_field_rmw_mixed_domain_deopt_values(
            &state,
            &vec![Value::Undefined; 4],
            &[],
            &[],
            &[],
            &[0],
            &[1],
            &[],
        )
        .is_none());
    }

    #[test]
    fn heterogeneous_prewrite_contract_carries_tagged_stack_pair_without_execution() {
        let transaction = HeterogeneousRmwOverflowDeoptTransactionContract {
            prewrite_helper_exits: 1,
            postwrite_helper_exits: 1,
            overflow_exits: 1,
            exits: vec![HeterogeneousRmwOverflowDeoptExit {
                tag: HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper,
                resume_pc: 80,
                local_count: 0,
                stack_count: 2,
            }],
            transaction_domain_map_count: 1,
            unrelated_domain_map_count: 0,
            complete_domain_map_coverage_proven: true,
            paired_helper_boundary_proven: true,
            helper_pairs_are_bijective: true,
            standalone_overflow_boundary_proven: true,
            prewrite_setprop_replay_proven: true,
            postwrite_pop_continuation_proven: true,
            overflow_init_local_materialization_proven: true,
            recovery_plan_published: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let state = direct_rmw_state(80, Vec::new(), vec![(0, 7), (1, 13.5f64.to_bits() as i64)]);
        let domain_map = direct_rmw_stack_only_domain_map(80, vec![0], vec![1]);

        let contract = heterogeneous_rmw_prewrite_stack_materialization_contract(
            &transaction,
            &state,
            &vec![Value::Undefined; 4],
            &[domain_map],
        )
        .expect("published prewrite row should carry its mixed stack pair");

        assert_eq!(contract.resume_pc, 80);
        assert_eq!(contract.receiver_stack_index, 0);
        assert_eq!(contract.receiver_object_id, rusty_js_gc::ObjectId(7));
        assert_eq!(contract.value_stack_index, 1);
        assert_eq!(contract.property_value, Value::Number(13.5));
        assert!(contract.receiver_rooting_required);
        assert!(contract.replay_required);
        assert!(!contract.ready_for_execution);

        let overlapping_map = direct_rmw_stack_only_domain_map(80, vec![0], vec![0]);
        assert!(heterogeneous_rmw_prewrite_stack_materialization_contract(
            &transaction,
            &state,
            &vec![Value::Undefined; 4],
            &[overlapping_map],
        )
        .is_none());
    }

    #[test]
    fn heterogeneous_postwrite_contract_preserves_locals_and_forbids_replay() {
        let transaction = HeterogeneousRmwOverflowDeoptTransactionContract {
            prewrite_helper_exits: 1,
            postwrite_helper_exits: 1,
            overflow_exits: 1,
            exits: vec![HeterogeneousRmwOverflowDeoptExit {
                tag: HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper,
                resume_pc: 83,
                local_count: 2,
                stack_count: 0,
            }],
            transaction_domain_map_count: 1,
            unrelated_domain_map_count: 0,
            complete_domain_map_coverage_proven: true,
            paired_helper_boundary_proven: true,
            helper_pairs_are_bijective: true,
            standalone_overflow_boundary_proven: true,
            prewrite_setprop_replay_proven: true,
            postwrite_pop_continuation_proven: true,
            overflow_init_local_materialization_proven: true,
            recovery_plan_published: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let state = direct_rmw_state(83, vec![(0, 7), (1, 11)], Vec::new());
        let domain_map = direct_rmw_domain_map(83, Vec::new(), Vec::new());

        let contract = heterogeneous_rmw_postwrite_continuation_contract(
            &transaction,
            &state,
            &[Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(0.0)],
            &[domain_map],
        )
        .expect("published postwrite row should preserve stackless continuation locals");

        assert_eq!(contract.resume_pc, 83);
        assert_eq!(contract.restored_object_local_slots, vec![0]);
        assert_eq!(contract.restored_numeric_local_slots, vec![1]);
        assert!(contract.stackless_pop_continuation);
        assert!(contract.replay_forbidden);
        assert!(!contract.ready_for_execution);
        assert!(contract
            .local_values
            .contains(&(0, Value::Object(rusty_js_gc::ObjectId(7)))));
        assert!(contract.local_values.contains(&(1, Value::Number(11.0))));

        let stackful_state = direct_rmw_state(83, vec![(0, 7), (1, 11)], vec![(0, 7)]);
        assert!(heterogeneous_rmw_postwrite_continuation_contract(
            &transaction,
            &stackful_state,
            &[Value::Object(rusty_js_gc::ObjectId(7)), Value::Number(0.0)],
            &[direct_rmw_domain_map(83, Vec::new(), Vec::new())],
        )
        .is_none());
    }

    #[test]
    fn heterogeneous_overflow_contract_materializes_f64_for_init_local() {
        let transaction = HeterogeneousRmwOverflowDeoptTransactionContract {
            prewrite_helper_exits: 1,
            postwrite_helper_exits: 1,
            overflow_exits: 1,
            exits: vec![HeterogeneousRmwOverflowDeoptExit {
                tag: HeterogeneousRmwOverflowDeoptExitTag::Overflow,
                resume_pc: 1,
                local_count: 0,
                stack_count: 1,
            }],
            transaction_domain_map_count: 1,
            unrelated_domain_map_count: 0,
            complete_domain_map_coverage_proven: true,
            paired_helper_boundary_proven: true,
            helper_pairs_are_bijective: true,
            standalone_overflow_boundary_proven: true,
            prewrite_setprop_replay_proven: true,
            postwrite_pop_continuation_proven: true,
            overflow_init_local_materialization_proven: true,
            recovery_plan_published: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 0 },
            resume_pc: 1,
            local_values: Vec::new(),
            stack_values: vec![(0, 13.5f64.to_bits() as i64)],
        };
        let source_bytecode = vec![Op::Add as u8, Op::InitLocal as u8, 2, 0];
        let domain_map = direct_rmw_stack_only_domain_map(1, Vec::new(), vec![0]);

        let contract = heterogeneous_rmw_overflow_init_local_materialization_contract(
            &transaction,
            &source_bytecode,
            &state,
            &[domain_map],
        )
        .expect("published overflow row should materialize its f64 stack word");

        assert_eq!(contract.resume_pc, 1);
        assert_eq!(contract.destination_local_slot, 2);
        assert_eq!(contract.materialized_value, Value::Number(13.5));
        assert!(contract.stack_word_is_f64_bits);
        assert!(contract.init_local_required);
        assert!(!contract.ready_for_execution);

        let non_initlocal_bytecode = vec![Op::Add as u8, Op::Pop as u8];
        assert!(
            heterogeneous_rmw_overflow_init_local_materialization_contract(
                &transaction,
                &non_initlocal_bytecode,
                &state,
                &[direct_rmw_stack_only_domain_map(1, Vec::new(), vec![0])],
            )
            .is_none()
        );
    }

    #[test]
    fn heterogeneous_recovery_join_requires_every_tagged_exit_carrier() {
        let transaction = HeterogeneousRmwOverflowDeoptTransactionContract {
            prewrite_helper_exits: 1,
            postwrite_helper_exits: 1,
            overflow_exits: 1,
            exits: vec![
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PrewriteHelper,
                    resume_pc: 80,
                    local_count: 0,
                    stack_count: 2,
                },
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::PostwriteHelper,
                    resume_pc: 83,
                    local_count: 0,
                    stack_count: 0,
                },
                HeterogeneousRmwOverflowDeoptExit {
                    tag: HeterogeneousRmwOverflowDeoptExitTag::Overflow,
                    resume_pc: 90,
                    local_count: 0,
                    stack_count: 1,
                },
            ],
            transaction_domain_map_count: 3,
            unrelated_domain_map_count: 0,
            complete_domain_map_coverage_proven: true,
            paired_helper_boundary_proven: true,
            helper_pairs_are_bijective: true,
            standalone_overflow_boundary_proven: true,
            prewrite_setprop_replay_proven: true,
            postwrite_pop_continuation_proven: true,
            overflow_init_local_materialization_proven: true,
            recovery_plan_published: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let prewrite = HeterogeneousRmwPrewriteStackMaterializationContract {
            resume_pc: 80,
            receiver_stack_index: 0,
            receiver_object_id: rusty_js_gc::ObjectId(7),
            value_stack_index: 1,
            property_value: Value::Number(13.5),
            receiver_rooting_required: true,
            replay_required: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let postwrite = HeterogeneousRmwPostwriteContinuationContract {
            resume_pc: 83,
            local_values: Vec::new(),
            restored_object_local_slots: Vec::new(),
            restored_numeric_local_slots: Vec::new(),
            stackless_pop_continuation: true,
            replay_forbidden: true,
            ready_for_execution: false,
            next_owner: "test",
        };
        let overflow = HeterogeneousRmwOverflowInitLocalMaterializationContract {
            resume_pc: 90,
            destination_local_slot: 2,
            materialized_value: Value::Number(13.5),
            stack_word_is_f64_bits: true,
            init_local_required: true,
            ready_for_execution: false,
            next_owner: "test",
        };

        let join = heterogeneous_rmw_complete_recovery_join_contract(
            &transaction,
            std::slice::from_ref(&prewrite),
            std::slice::from_ref(&postwrite),
            std::slice::from_ref(&overflow),
        )
        .expect("complete tagged carrier set should form a proof-only join");

        assert!(join.all_transaction_exits_accounted_for);
        assert!(join.every_prewrite_requires_rooting);
        assert!(join.every_postwrite_forbids_replay);
        assert!(join.overflow_f64_materialization_present);
        assert!(!join.ready_for_execution);
        assert!(heterogeneous_rmw_complete_recovery_join_contract(
            &transaction,
            std::slice::from_ref(&prewrite),
            std::slice::from_ref(&postwrite),
            &[],
        )
        .is_none());
    }

    #[test]
    fn paired_rmw_interleave_schedule_is_bounded_and_ordered() {
        let mut schedule = PairedObjectFieldRmwInterleaveSchedule::default();
        assert_eq!(
            schedule.take_next(false, false),
            Some(PairedObjectFieldRmwInterleaveStage::FirstNormal)
        );
        assert_eq!(
            schedule.take_next(false, false),
            Some(PairedObjectFieldRmwInterleaveStage::ForcedPostwrite)
        );
        assert_eq!(
            schedule.take_next(false, false),
            Some(PairedObjectFieldRmwInterleaveStage::SecondNormal)
        );
        assert_eq!(schedule.take_next(false, false), None);

        let mut prewrite_schedule = PairedObjectFieldRmwInterleaveSchedule::default();
        assert_eq!(
            prewrite_schedule.take_next(true, false),
            Some(PairedObjectFieldRmwInterleaveStage::FirstNormal)
        );
        assert_eq!(
            prewrite_schedule.take_next(true, false),
            Some(PairedObjectFieldRmwInterleaveStage::ForcedPrewrite)
        );
        assert_eq!(
            prewrite_schedule.take_next(true, false),
            Some(PairedObjectFieldRmwInterleaveStage::SecondNormal)
        );
        assert_eq!(prewrite_schedule.take_next(true, false), None);

        let mut repeated_schedule = PairedObjectFieldRmwInterleaveSchedule::default();
        assert_eq!(
            repeated_schedule.take_next(true, true),
            Some(PairedObjectFieldRmwInterleaveStage::FirstNormal)
        );
        assert_eq!(
            repeated_schedule.take_next(true, true),
            Some(PairedObjectFieldRmwInterleaveStage::ForcedPrewrite)
        );
        assert_eq!(
            repeated_schedule.take_next(true, true),
            Some(PairedObjectFieldRmwInterleaveStage::SecondNormal)
        );
        assert_eq!(
            repeated_schedule.take_next(true, true),
            Some(PairedObjectFieldRmwInterleaveStage::ForcedPostwrite)
        );
        assert_eq!(
            repeated_schedule.take_next(true, true),
            Some(PairedObjectFieldRmwInterleaveStage::ThirdNormal)
        );
        assert_eq!(repeated_schedule.take_next(true, true), None);
    }
}
