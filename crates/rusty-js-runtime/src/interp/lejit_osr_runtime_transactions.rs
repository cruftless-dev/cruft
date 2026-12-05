use super::frame::Frame;
use super::lejit_entry_deopt::trace_frame_stack_local_object_payload_materialization;
use super::lejit_object_field_rmw::{
    apply_indexed_write_overflow_stack_materialization,
    indexed_write_overflow_stack_materialization,
};
use super::lejit_osr_types::{osr_absolute_resume_pc, TypedArrayMultiReceiverRestorePlan};

#[path = "lejit_property_write_resume.rs"]
pub(super) mod property_write_resume;

#[derive(Default)]
struct PairedObjectFieldRmwLedgerSlot {
    next_occurrence: u64,
    ledger: super::lejit_object_field_rmw::PairedObjectFieldRmwActiveTransactionLedger,
}

static PAIRED_OBJECT_FIELD_RMW_ACTIVE_TRANSACTION_LEDGERS: std::sync::OnceLock<
    std::sync::Mutex<
        std::collections::HashMap<(usize, usize, usize), PairedObjectFieldRmwLedgerSlot>,
    >,
> = std::sync::OnceLock::new();

static PAIRED_OBJECT_FIELD_RMW_INTERLEAVE_SCHEDULES: std::sync::OnceLock<
    std::sync::Mutex<
        std::collections::HashMap<
            (usize, usize, usize),
            super::lejit_object_field_rmw::PairedObjectFieldRmwInterleaveSchedule,
        >,
    >,
> = std::sync::OnceLock::new();

thread_local! {
    static PAIRED_OBJECT_FIELD_RMW_ACTIVE_INTERLEAVE_STAGE: std::cell::Cell<Option<super::lejit_object_field_rmw::PairedObjectFieldRmwInterleaveStage>> = const { std::cell::Cell::new(None) };
}

pub(super) struct PairedObjectFieldRmwInterleaveActivation;

impl Drop for PairedObjectFieldRmwInterleaveActivation {
    fn drop(&mut self) {
        PAIRED_OBJECT_FIELD_RMW_ACTIVE_INTERLEAVE_STAGE.with(|stage| stage.set(None));
    }
}

pub(super) fn activate_paired_object_field_rmw_interleave_stage(
    stage: super::lejit_object_field_rmw::PairedObjectFieldRmwInterleaveStage,
) -> PairedObjectFieldRmwInterleaveActivation {
    PAIRED_OBJECT_FIELD_RMW_ACTIVE_INTERLEAVE_STAGE.with(|active| active.set(Some(stage)));
    PairedObjectFieldRmwInterleaveActivation
}

pub(super) fn paired_object_field_rmw_forced_postwrite_stage_active() -> bool {
    PAIRED_OBJECT_FIELD_RMW_ACTIVE_INTERLEAVE_STAGE.with(|stage| {
        stage.get()
            == Some(
                super::lejit_object_field_rmw::PairedObjectFieldRmwInterleaveStage::ForcedPostwrite,
            )
    })
}

pub(super) fn paired_object_field_rmw_forced_prewrite_stage_active() -> bool {
    PAIRED_OBJECT_FIELD_RMW_ACTIVE_INTERLEAVE_STAGE.with(|stage| {
        stage.get()
            == Some(
                super::lejit_object_field_rmw::PairedObjectFieldRmwInterleaveStage::ForcedPrewrite,
            )
    })
}

pub(super) fn paired_object_field_rmw_interleave_stage(
    site_pc: usize,
    entry: &super::OsrCompiled,
) -> Option<super::lejit_object_field_rmw::PairedObjectFieldRmwInterleaveStage> {
    let repeated_recovery = super::runtime_env_truthy(
        "CRUFT_LEJIT_GENERIC_OBJECT_RMW_NORMAL_PREWRITE_POSTWRITE_NORMAL_INTERLEAVE_EXECUTE_PROBE",
    );
    let force_prewrite = repeated_recovery
        || super::runtime_env_truthy(
            "CRUFT_LEJIT_GENERIC_OBJECT_RMW_NORMAL_PREWRITE_NORMAL_INTERLEAVE_EXECUTE_PROBE",
        );
    if !repeated_recovery
        && !force_prewrite
        && !super::runtime_env_truthy(
            "CRUFT_LEJIT_GENERIC_OBJECT_RMW_NORMAL_POSTWRITE_NORMAL_INTERLEAVE_EXECUTE_PROBE",
        )
    {
        return None;
    }
    let schedules = PAIRED_OBJECT_FIELD_RMW_INTERLEAVE_SCHEDULES
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut schedules = schedules.lock().ok()?;
    schedules
        .entry((site_pc, entry.source_entry_pc, entry.source_end_pc))
        .or_default()
        .take_next(force_prewrite, repeated_recovery)
}

fn paired_object_field_rmw_begin_active_transaction(
    site_pc: usize,
    entry: &super::OsrCompiled,
    plan: &rusty_js_jit::translator::PairedObjectFieldRmwRecoveryPlan,
    admission: &super::lejit_object_field_rmw::PairedObjectFieldRmwActionRecoveryAdmission,
) -> Option<super::lejit_object_field_rmw::PairedObjectFieldRmwTransactionRowIdentity> {
    use super::lejit_object_field_rmw::paired_object_field_rmw_transaction_row_identity;

    let key = (site_pc, entry.source_entry_pc, entry.source_end_pc);
    let ledgers = PAIRED_OBJECT_FIELD_RMW_ACTIVE_TRANSACTION_LEDGERS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut ledgers = ledgers.lock().ok()?;
    let slot = ledgers.entry(key).or_default();
    let occurrence = slot.next_occurrence.checked_add(1)?;
    let identity = paired_object_field_rmw_transaction_row_identity(
        plan,
        admission,
        occurrence,
        slot.ledger.last_completed_occurrence(),
    )?;
    if !slot.ledger.begin(identity.clone()) {
        return None;
    }
    slot.next_occurrence = occurrence;
    Some(identity)
}

fn paired_object_field_rmw_complete_active_transaction(
    site_pc: usize,
    entry: &super::OsrCompiled,
    identity: &super::lejit_object_field_rmw::PairedObjectFieldRmwTransactionRowIdentity,
) -> bool {
    let key = (site_pc, entry.source_entry_pc, entry.source_end_pc);
    let Some(ledgers) = PAIRED_OBJECT_FIELD_RMW_ACTIVE_TRANSACTION_LEDGERS.get() else {
        return false;
    };
    let Ok(mut ledgers) = ledgers.lock() else {
        return false;
    };
    ledgers
        .get_mut(&key)
        .is_some_and(|slot| slot.ledger.complete(identity))
}

fn paired_object_field_rmw_repeated_active_frame_probe_enabled() -> bool {
    super::runtime_env_truthy(
        "CRUFT_LEJIT_PAIRED_OBJECT_FIELD_RMW_REPEATED_ACTIVE_FRAME_RESUME_PROBE",
    )
}

pub(super) fn observe_paired_object_field_rmw_postwrite_materialization_probe(
    frame: &Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
    local_snapshot: &[crate::value::Value],
) {
    if !super::runtime_env_truthy(
        "CRUFT_LEJIT_PAIRED_OBJECT_FIELD_RMW_POSTWRITE_MATERIALIZATION_PROBE",
    ) {
        return;
    }
    static OBSERVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if OBSERVED
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
        )
        .is_err()
    {
        return;
    }

    use super::lejit_object_field_rmw::{
        paired_object_field_rmw_action_recovery_admission,
        paired_object_field_rmw_materialize_frame,
        paired_object_field_rmw_runtime_recovery_contract,
    };
    use rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction;

    let Some(plan) = entry.func.paired_object_field_rmw_recovery_plan.as_ref() else {
        return;
    };
    let Some(recovery) = paired_object_field_rmw_runtime_recovery_contract(
        plan,
        state,
        local_snapshot,
        &entry.func.object_field_rmw_deopt_domain_maps,
    ) else {
        return;
    };
    if !matches!(
        recovery.action,
        PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
    ) {
        return;
    }
    let Some(admission) = paired_object_field_rmw_action_recovery_admission(plan, &recovery, None)
    else {
        return;
    };
    let base = super::FrameSnapshot::from_frame(frame, None);
    let Some(materialized) = paired_object_field_rmw_materialize_frame(
        &admission,
        &recovery,
        None,
        &base,
        entry.source_entry_pc,
    ) else {
        return;
    };
    let preserved_cells = base.local_cells.len() == materialized.snapshot.local_cells.len()
        && base
            .local_cells
            .iter()
            .zip(&materialized.snapshot.local_cells)
            .all(|(left, right)| match (left, right) {
                (Some(left), Some(right)) => std::rc::Rc::ptr_eq(left, right),
                (None, None) => true,
                _ => false,
            });
    let preserved_bindings = base.captured_bindings.len()
        == materialized.snapshot.captured_bindings.len()
        && base.local_captured_bindings.len()
            == materialized.snapshot.local_captured_bindings.len();
    let preserved_control = base.try_stack.len() == materialized.snapshot.try_stack.len()
        && base.with_env_stack == materialized.snapshot.with_env_stack
        && base.captured_with_env_count == materialized.snapshot.captured_with_env_count;
    let preserved_receiver = base.this_value == materialized.snapshot.this_value
        && match (&base.this_cell, &materialized.snapshot.this_cell) {
            (Some(left), Some(right)) => std::rc::Rc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        }
        && base.upvalues.len() == materialized.snapshot.upvalues.len()
        && base
            .upvalues
            .iter()
            .zip(&materialized.snapshot.upvalues)
            .all(|(left, right)| std::rc::Rc::ptr_eq(left, right))
        && base.executing_function == materialized.snapshot.executing_function;
    let boundary_pc = entry
        .source_entry_pc
        .saturating_add(state.resume_pc as usize);
    let recovered_slots = recovery
        .local_values
        .iter()
        .map(|(slot, _)| *slot)
        .collect::<Vec<_>>();
    eprintln!(
        "[osr-paired-object-field-rmw-postwrite-materialization] site={site_pc} relative_pc={} boundary_pc={boundary_pc} continuation_pc={} action={:?} recovered_slots={recovered_slots:?} recovered_stack={} live_stack={} frame_locals={} cells_preserved={} bindings_preserved={} control_preserved={} receiver_preserved={} materialized_stack={} execute=false next=derive-active-frame-postwrite-resume-transaction",
        state.resume_pc,
        materialized.snapshot.pc,
        materialized.action,
        recovery.stack_values.len(),
        frame.operand_stack.len(),
        frame.locals.len(),
        preserved_cells,
        preserved_bindings,
        preserved_control,
        preserved_receiver,
        materialized.snapshot.operand_stack.len(),
    );
}

pub(super) fn apply_paired_object_field_rmw_postwrite_active_frame_probe(
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
    local_snapshot: &[crate::value::Value],
) -> bool {
    if !super::runtime_env_truthy(
        "CRUFT_LEJIT_PAIRED_OBJECT_FIELD_RMW_POSTWRITE_ACTIVE_FRAME_RESUME_PROBE",
    ) {
        return false;
    }
    use super::lejit_object_field_rmw::{
        paired_object_field_rmw_action_recovery_admission,
        paired_object_field_rmw_materialize_frame,
        paired_object_field_rmw_runtime_recovery_contract,
    };
    use rusty_js_bytecode::op::Op;
    use rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction;

    let Some(plan) = entry.func.paired_object_field_rmw_recovery_plan.as_ref() else {
        return false;
    };
    let Some(recovery) = paired_object_field_rmw_runtime_recovery_contract(
        plan,
        state,
        local_snapshot,
        &entry.func.object_field_rmw_deopt_domain_maps,
    ) else {
        return false;
    };
    if !matches!(
        recovery.action,
        PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
    ) || !frame.operand_stack.is_empty()
    {
        return false;
    }
    let Some(admission) = paired_object_field_rmw_action_recovery_admission(plan, &recovery, None)
    else {
        return false;
    };
    let base = super::FrameSnapshot::from_frame(frame, None);
    let Some(materialized) = paired_object_field_rmw_materialize_frame(
        &admission,
        &recovery,
        None,
        &base,
        entry.source_entry_pc,
    ) else {
        return false;
    };
    let Some(postwrite_boundary_pc) = entry.source_entry_pc.checked_add(state.resume_pc as usize)
    else {
        return false;
    };
    let Some(expected_continuation_pc) =
        super::bytecode_utils::next_pc_after(frame.bytecode, postwrite_boundary_pc)
    else {
        return false;
    };
    if super::bytecode_utils::op_at_pc(frame.bytecode, postwrite_boundary_pc) != Some(Op::Pop)
        || materialized.snapshot.pc != expected_continuation_pc
        || materialized.snapshot.operand_stack != recovery.stack_values
        || materialized.snapshot.locals.len() != frame.locals.len()
    {
        return false;
    }
    let Some(transaction) =
        paired_object_field_rmw_begin_active_transaction(site_pc, entry, plan, &admission)
    else {
        return false;
    };
    for (slot, value) in &recovery.local_values {
        frame.write_local(*slot, value.clone());
    }
    frame.operand_stack.clear();
    frame.pc = materialized.snapshot.pc;
    if !paired_object_field_rmw_repeated_active_frame_probe_enabled() {
        frame.osr_cache.insert(site_pc, None);
    }
    let completion_acked =
        paired_object_field_rmw_complete_active_transaction(site_pc, entry, &transaction);
    eprintln!(
        "[osr-paired-object-field-rmw-postwrite-active-frame-resume] site={site_pc} occurrence={} pair={} completion_acked={completion_acked} relative_pc={} boundary_pc={postwrite_boundary_pc} continuation_pc={} locals={} stack={} replay=false execute_probe=true",
        transaction.occurrence,
        transaction.pair_index,
        state.resume_pc,
        frame.pc,
        recovery.local_values.len(),
        recovery.stack_values.len(),
    );
    true
}

pub(super) fn apply_paired_object_field_rmw_prewrite_active_frame_probe(
    rt: &mut super::Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
    local_snapshot: &[crate::value::Value],
) -> bool {
    if !super::runtime_env_truthy(
        "CRUFT_LEJIT_PAIRED_OBJECT_FIELD_RMW_PREWRITE_ACTIVE_FRAME_RESUME_PROBE",
    ) {
        return false;
    }
    use super::lejit_object_field_rmw::{
        paired_object_field_rmw_action_recovery_admission,
        paired_object_field_rmw_materialize_frame,
        paired_object_field_rmw_rooted_prewrite_recovery,
        paired_object_field_rmw_runtime_recovery_contract,
    };
    use rusty_js_bytecode::op::Op;
    use rusty_js_jit::translator::PairedObjectFieldRmwRecoveryAction;

    let Some(plan) = entry.func.paired_object_field_rmw_recovery_plan.as_ref() else {
        return false;
    };
    let Some(recovery) = paired_object_field_rmw_runtime_recovery_contract(
        plan,
        state,
        local_snapshot,
        &entry.func.object_field_rmw_deopt_domain_maps,
    ) else {
        return false;
    };
    if !matches!(
        recovery.action,
        PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
    ) || !frame.operand_stack.is_empty()
    {
        return false;
    }
    let Some(rooted) = paired_object_field_rmw_rooted_prewrite_recovery(rt, &recovery) else {
        return false;
    };
    let Some(admission) =
        paired_object_field_rmw_action_recovery_admission(plan, &recovery, Some(&rooted))
    else {
        return false;
    };
    let base = super::FrameSnapshot::from_frame(frame, None);
    let Some(materialized) = paired_object_field_rmw_materialize_frame(
        &admission,
        &recovery,
        Some(&rooted),
        &base,
        entry.source_entry_pc,
    ) else {
        return false;
    };
    if super::bytecode_utils::op_at_pc(frame.bytecode, materialized.snapshot.pc)
        .filter(|op| matches!(op, Op::SetProp | Op::SetPropStrict))
        .is_none()
        || materialized.snapshot.operand_stack != recovery.stack_values
        || materialized.snapshot.locals.len() != frame.locals.len()
    {
        return false;
    }
    let Some(transaction) =
        paired_object_field_rmw_begin_active_transaction(site_pc, entry, plan, &admission)
    else {
        return false;
    };
    for (slot, value) in &recovery.local_values {
        frame.write_local(*slot, value.clone());
    }
    frame.operand_stack = recovery.stack_values.clone();
    frame.pc = materialized.snapshot.pc;
    if !paired_object_field_rmw_repeated_active_frame_probe_enabled() {
        frame.osr_cache.insert(site_pc, None);
    }
    let completion_acked =
        paired_object_field_rmw_complete_active_transaction(site_pc, entry, &transaction);
    eprintln!(
        "[osr-paired-object-field-rmw-prewrite-active-frame-resume] site={site_pc} occurrence={} pair={} completion_acked={completion_acked} relative_pc={} boundary_pc={} locals={} stack={} replay=true execute_probe=true",
        transaction.occurrence,
        transaction.pair_index,
        state.resume_pc,
        frame.pc,
        recovery.local_values.len(),
        recovery.stack_values.len(),
    );
    true
}

fn materialize_generic_mixed_object_read_frame_values(
    rt: &super::Runtime,
    plan: &super::lejit_dynamic_call_payload::GenericMixedObjectReadSourceFrameValuePlan,
    local_count: usize,
) -> Option<(
    usize,
    Vec<(usize, crate::value::Value)>,
    Vec<crate::value::Value>,
)> {
    use super::lejit_dynamic_call_payload::GenericMixedObjectReadSourceFrameValue;
    use crate::value::Value;

    let decode = |value: &GenericMixedObjectReadSourceFrameValue| match value {
        GenericMixedObjectReadSourceFrameValue::Number(number) => Some(Value::Number(*number)),
        GenericMixedObjectReadSourceFrameValue::Object(raw) => {
            let id = rusty_js_gc::ObjectId(u32::try_from(*raw).ok()?);
            rt.heap.get(id)?;
            Some(Value::Object(id))
        }
    };
    let locals = plan
        .local_values
        .iter()
        .map(|(slot, value)| {
            if *slot >= local_count {
                return None;
            }
            Some((*slot, decode(value)?))
        })
        .collect::<Option<Vec<_>>>()?;
    if locals.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    let stack = plan
        .stack_values
        .iter()
        .map(decode)
        .collect::<Option<Vec<_>>>()?;
    Some((plan.source_resume_pc, locals, stack))
}

pub(super) fn materialize_spectral_fused_read_frame_values(
    rt: &super::Runtime,
    plan: &super::lejit_dynamic_call_payload::SpectralFusedReadSourceFramePlan,
) -> Option<(usize, Vec<crate::value::Value>)> {
    use crate::value::Value;

    let receiver = rusty_js_gc::ObjectId(u32::try_from(plan.receiver_raw).ok()?);
    rt.heap.get(receiver)?;
    Some((
        plan.source_resume_pc,
        vec![
            Value::Number(plan.call_result),
            Value::Object(receiver),
            Value::Number(plan.index),
        ],
    ))
}

pub(super) fn apply_spectral_fused_read_runtime_tx(
    rt: &mut super::Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    if !matches!(
        entry.invoke_kind,
        super::OsrInvokeKind::GenericMixedScalarReturn { .. }
    ) || !frame.operand_stack.is_empty()
    {
        return false;
    }
    let Some(plan) = super::lejit_dynamic_call_payload::spectral_fused_read_source_frame_plan(
        state,
        &entry.func.deopt_sites,
        &entry.func.spectral_fused_read_deopt_domain_maps,
        frame.bytecode,
        entry.source_entry_pc,
        entry.source_end_pc,
    ) else {
        return false;
    };
    let Some((source_pc, stack)) = materialize_spectral_fused_read_frame_values(rt, &plan) else {
        return false;
    };
    frame.operand_stack = stack;
    frame.pc = source_pc;
    frame.osr_cache.insert(site_pc, None);
    if super::osr_trace_enabled() {
        eprintln!(
            "[osr-spectral-fused-read-resume] site={site_pc} source_pc={source_pc} stack=3 replay=false execute=false"
        );
    }
    true
}

pub(super) fn apply_indexed_write_overflow_stack_recovery_tx(
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    if !matches!(entry.invoke_kind, super::OsrInvokeKind::FrameArray)
        || !frame.operand_stack.is_empty()
        || entry.source_entry_pc >= entry.source_end_pc
        || entry.source_end_pc > frame.bytecode.len()
    {
        return false;
    }
    let Some(plan) = entry
        .func
        .indexed_write_overflow_stack_recovery_plan
        .as_ref()
    else {
        return false;
    };
    let source_bytecode = &frame.bytecode[entry.source_entry_pc..entry.source_end_pc];
    let Some(materialization) = indexed_write_overflow_stack_materialization(
        plan,
        source_bytecode,
        state,
        &frame.locals,
        &entry.func.object_field_rmw_deopt_domain_maps,
    ) else {
        return false;
    };
    let absolute_resume_pc = osr_absolute_resume_pc(entry.source_entry_pc, state.resume_pc);
    if !apply_indexed_write_overflow_stack_materialization(
        &materialization,
        &mut frame.locals,
        &mut frame.operand_stack,
        absolute_resume_pc,
        &mut frame.pc,
    ) {
        return false;
    }
    frame.osr_cache.insert(site_pc, None);
    if super::osr_trace_enabled() {
        eprintln!(
            "[osr-indexed-write-overflow-resume] site={site_pc} relative_pc={} source_pc={absolute_resume_pc} locals={} stack={} replay=false generated_execute=false",
            state.resume_pc,
            state.local_values.len(),
            state.stack_values.len(),
        );
    }
    true
}

pub(super) fn apply_paired_indexed_write_frame_base_tx(
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    observed_site_id: Option<u32>,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &[crate::value::Value],
) -> bool {
    use super::lejit_osr_types::indexed_write_resume::{
        paired_indexed_write_frame_base_resume, IndexedWriteResumeValue,
    };
    use crate::value::Value;

    if !matches!(entry.invoke_kind, super::OsrInvokeKind::FrameArray)
        || !frame.operand_stack.is_empty()
        || entry.source_entry_pc >= entry.source_end_pc
        || entry.source_end_pc > frame.bytecode.len()
    {
        return false;
    }
    let (Some(bundle), Some(site_ids)) = (
        entry.func.paired_indexed_write_frame_base_transport(),
        entry.func.paired_indexed_write_frame_base_site_ids(),
    ) else {
        return false;
    };
    let Some(selector) = entry.func.paired_indexed_write_structural_selector.as_ref() else {
        return false;
    };
    let selector_matches_bundle = usize::try_from(bundle.first_retry.deopt_site().resume_pc)
        .ok()
        .is_some_and(|pc| pc == selector.continuation.first.write_pc)
        && usize::try_from(bundle.second_retry.deopt_site().resume_pc)
            .ok()
            .is_some_and(|pc| pc == selector.continuation.second.write_pc)
        && usize::try_from(bundle.second_completion.deopt_site.resume_pc)
            .ok()
            .is_some_and(|pc| pc == selector.continuation.second.resume_pc);
    if !selector_matches_bundle {
        return false;
    }
    let Some(observed_site_id) = observed_site_id
        .and_then(|id| usize::try_from(id).ok())
        .filter(|id| *id < entry.func.deopt_sites.len())
    else {
        return false;
    };
    let Some(resume) =
        paired_indexed_write_frame_base_resume(bundle, site_ids, observed_site_id, state, snapshot)
    else {
        return false;
    };
    let decode = |slot: usize, value: &IndexedWriteResumeValue| match value {
        IndexedWriteResumeValue::Number(number) => Some(Value::Number(*number)),
        IndexedWriteResumeValue::Object(raw) => match snapshot.get(slot) {
            Some(Value::Object(object)) if i64::from(object.0) == *raw => {
                Some(Value::Object(*object))
            }
            _ => None,
        },
    };
    if resume
        .locals
        .iter()
        .any(|(slot, _)| *slot >= frame.locals.len())
        || resume.locals.iter().enumerate().any(|(index, (slot, _))| {
            resume.locals[..index]
                .iter()
                .any(|(previous, _)| previous == slot)
        })
    {
        return false;
    }
    let Some(local_writes) = resume
        .locals
        .iter()
        .map(|(slot, value)| Some((*slot, decode(*slot, value)?)))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let Some(stack) = resume
        .stack
        .iter()
        .map(|value| match value {
            IndexedWriteResumeValue::Number(number) => Some(Value::Number(*number)),
            IndexedWriteResumeValue::Object(raw) => {
                resume.locals.iter().find_map(|(slot, local)| {
                    matches!(local, IndexedWriteResumeValue::Object(local_raw) if local_raw == raw)
                        .then(|| decode(*slot, local))
                        .flatten()
                })
            }
        })
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let Ok(relative_resume_pc) = u32::try_from(resume.resume_pc) else {
        return false;
    };
    let absolute_resume_pc = osr_absolute_resume_pc(entry.source_entry_pc, relative_resume_pc);
    if absolute_resume_pc > entry.source_end_pc {
        return false;
    }
    for (slot, value) in local_writes {
        frame.write_local(slot, value);
    }
    frame.operand_stack.extend(stack);
    frame.pc = absolute_resume_pc;
    frame.osr_cache.insert(site_pc, None);
    if super::osr_trace_enabled() {
        eprintln!(
            "[osr-paired-indexed-write-frame-base-resume] site={site_pc} deopt_site={observed_site_id} relative_pc={} source_pc={absolute_resume_pc} replay=false generated_execute=false",
            state.resume_pc,
        );
    }
    true
}

pub(super) fn apply_counted_call_exception_tx(
    rt: &mut super::Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    use rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout;
    let CountedCallRegionSideEffectPrefixBailout {
        call_pc,
        loop_head_pc,
        induction_slot,
        committed_prefix_count,
    } = state.reason
    else {
        return false;
    };
    if rt.lejit_side_effect_call_error.is_none() {
        return false;
    }
    let materialized = (|| {
        let slot = usize::try_from(induction_slot).ok()?;
        let [(recovered_slot, recovered)] = state.local_values.as_slice() else {
            return None;
        };
        let crate::value::Value::Number(initial) = frame.read_local(slot) else {
            return None;
        };
        let expected = super::lejit_osr_memo_policy::counted_call_policy::exception_induction(
            initial,
            committed_prefix_count,
            *recovered,
        )?;
        let pc = entry.source_entry_pc.checked_add(call_pc as usize)?;
        if state.resume_pc != loop_head_pc
            || !state.stack_values.is_empty()
            || !frame.operand_stack.is_empty()
            || usize::from(*recovered_slot) != slot
            || entry.func.osr_storeback_slots != [slot]
            || committed_prefix_count
                > rusty_js_jit::deopt::COUNTED_CALL_REGION_COMMITTED_PREFIX_MASK as u64
            || super::bytecode_utils::op_at_pc(frame.bytecode, pc)
                != Some(rusty_js_bytecode::op::Op::Call)
            || !entry.func.deopt_sites.iter().any(|site| {
                matches!(site.reason, CountedCallRegionSideEffectPrefixBailout {
                    call_pc: call, loop_head_pc: head, induction_slot: induction, ..
                } if call == call_pc && head == loop_head_pc && induction == induction_slot)
            })
        {
            return None;
        }
        Some((slot, expected, pc))
    })();
    let Some((slot, value, pc)) = materialized else {
        rt.lejit_side_effect_call_error = Some(super::RuntimeError::Unimplemented(
            "LeJIT counted-call exception packet violates its compiled contract".into(),
        ));
        frame.osr_cache.insert(site_pc, None);
        return true;
    };

    frame.write_local(slot, crate::value::Value::Number(value));
    frame.pc = pc;
    frame.osr_cache.insert(site_pc, None);
    if super::lejit_env::osr_trace_enabled() {
        eprintln!("[osr-counted-call-exception-commit] slot={slot} value={value} prefix={committed_prefix_count} call_pc={pc} pending_error=true");
    }
    true
}

pub(super) fn apply_counted_call_guard_tx(
    rt: &mut super::Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    use rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout;
    let CountedCallRegionSideEffectPrefixBailout {
        loop_head_pc,
        induction_slot,
        ..
    } = state.reason
    else {
        return false;
    };
    if rt.lejit_side_effect_call_error.is_some() {
        return false;
    }
    let Some((recovered_slot, recovered)) = state.local_values.first().copied() else {
        return false;
    };
    let Ok(slot) = usize::try_from(induction_slot) else {
        return false;
    };
    let Some(resume_pc) = entry.source_entry_pc.checked_add(loop_head_pc as usize) else {
        return false;
    };
    if state.local_values.len() != 1
        || state.resume_pc != loop_head_pc
        || !state.stack_values.is_empty()
        || !frame.operand_stack.is_empty()
        || usize::from(recovered_slot) != slot
        || entry.func.osr_storeback_slots != [slot]
        || resume_pc >= frame.bytecode.len()
    {
        return false;
    }
    frame.write_local(slot, crate::value::Value::Number(recovered as f64));
    frame.pc = resume_pc;
    frame.osr_cache.insert(site_pc, None);
    if super::lejit_env::osr_trace_enabled() {
        eprintln!(
            "[osr-counted-call-guard-commit] slot={slot} value={recovered} resume_pc={resume_pc}"
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_property_write_runtime_tx(
    rt: &mut super::Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &[crate::value::Value],
    object_payload_slots: &[usize],
) -> bool {
    use crate::value::Value;
    use property_write_resume::{
        decode_property_write_resume, has_property_write_exit, is_property_write_exit_site,
        ResumeValue,
    };
    if object_payload_slots.is_empty()
        || !has_property_write_exit(&entry.func.deopt_sites, state)
        || !entry.func.osr_resume_mode
        || entry.func.runtime_payload_continuation_contract.is_none()
        || entry.func.multi_write_osr_candidate.is_some()
        || entry.func.deopt_sites.iter().any(|site| {
            !is_property_write_exit_site(site)
                && !matches!(
                    site.reason,
                    rusty_js_jit::DeoptReason::IntegerOverflow { .. }
                )
        })
    {
        return false;
    }
    let materialized = (|| {
        if !frame.operand_stack.is_empty() {
            return None;
        }
        let plan = decode_property_write_resume(
            frame.bytecode,
            &entry.proto.bytecode,
            entry.source_entry_pc,
            entry.source_end_pc,
            &entry.func.deopt_sites,
            &entry.func.object_field_rmw_deopt_domain_maps,
            state,
            frame.locals.len(),
        )?;
        let decode = |value: &ResumeValue| match value {
            ResumeValue::Number(number) => Some(Value::Number(*number)),
            ResumeValue::Object(bits) => {
                object_payload_slots
                    .iter()
                    .find_map(|slot| match snapshot.get(*slot) {
                        Some(Value::Object(id))
                            if i64::from(id.0) == *bits
                                && *slot < frame.locals.len()
                                && rt.heap.get(*id).is_some()
                                && frame.read_local(*slot) == Value::Object(*id) =>
                        {
                            Some(Value::Object(*id))
                        }
                        _ => None,
                    })
            }
        };
        let locals = plan
            .locals
            .iter()
            .map(|(slot, value)| {
                let decoded = decode(value)?;
                if matches!(value, ResumeValue::Object(_)) && snapshot.get(*slot) != Some(&decoded)
                {
                    return None;
                }
                Some((*slot, decoded))
            })
            .collect::<Option<Vec<_>>>()?;
        let stack = plan.stack.iter().map(decode).collect::<Option<Vec<_>>>()?;
        Some((plan.pc, locals, stack))
    })();

    let Some((pc, locals, stack)) = materialized else {
        rt.lejit_side_effect_call_error = Some(super::RuntimeError::Unimplemented(
            "LeJIT property write resume packet violates its compiled contract".to_string(),
        ));
        frame.osr_cache.insert(site_pc, None);
        return true;
    };
    for (slot, value) in locals {
        frame.write_local(slot, value);
    }
    frame.operand_stack.extend(stack);
    frame.pc = pc;
    frame.osr_cache.insert(site_pc, None);
    if super::osr_trace_enabled() {
        eprintln!("[osr-property-write-resume] site={site_pc} relative_pc={} source_pc={pc} locals={} stack={} replay=false",
            state.resume_pc, state.local_values.len(), state.stack_values.len());
    }
    true
}

pub(super) fn apply_generic_mixed_object_read_runtime_tx(
    rt: &mut super::Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    use super::lejit_dynamic_call_payload::{
        generic_mixed_object_read_source_frame_recovery_plan,
        generic_mixed_object_read_source_frame_value_plan,
    };

    if !matches!(
        entry.invoke_kind,
        super::OsrInvokeKind::GenericMixedScalarReturn { .. }
    ) || frame.operand_stack.len() != 0
    {
        return false;
    }
    let site201_frame_equivalence_trace =
        site_pc == 201 && super::runtime_env_truthy("CRUFT_LEJIT_SITE201_FRAME_EQUIVALENCE_TRACE");
    if site201_frame_equivalence_trace {
        eprintln!(
            "[osr-site201-frame-equivalence] phase=before source_entry={} source_end={} resume_pc={} recovered_locals={:?} recovered_stack={:?} frame_locals={:?} frame_stack={:?}",
            entry.source_entry_pc,
            entry.source_end_pc,
            state.resume_pc,
            state.local_values,
            state.stack_values,
            frame.locals,
            frame.operand_stack,
        );
    }
    let materialized = (|| {
        let recovery = generic_mixed_object_read_source_frame_recovery_plan(
            state,
            &entry.func.deopt_sites,
            &entry.func.object_field_rmw_deopt_domain_maps,
            entry.rewrite_pc_map.as_ref(),
            entry.source_entry_pc,
            entry.source_end_pc,
        )?;
        let domain_map = entry
            .func
            .object_field_rmw_deopt_domain_maps
            .iter()
            .find(|map| map.resume_pc == state.resume_pc)?;
        let plan = generic_mixed_object_read_source_frame_value_plan(&recovery, domain_map)?;
        materialize_generic_mixed_object_read_frame_values(rt, &plan, frame.locals.len())
    })();
    let Some((pc, locals, stack)) = materialized else {
        return false;
    };
    if site201_frame_equivalence_trace {
        eprintln!(
            "[osr-site201-frame-equivalence] phase=commit source_pc={pc} restored_locals={locals:?} restored_stack={stack:?}"
        );
    }
    for (slot, value) in locals {
        frame.write_local(slot, value);
    }
    frame.operand_stack = stack;
    frame.pc = pc;
    frame.osr_cache.insert(site_pc, None);
    if super::osr_trace_enabled() {
        eprintln!(
            "[osr-generic-mixed-object-read-resume] site={site_pc} source_pc={pc} locals={} stack={} replay=false execute=false",
            state.local_values.len(),
            state.stack_values.len(),
        );
    }
    true
}

pub(super) fn apply_cold_dynamic_method_branch_runtime_tx(
    frame: &mut Frame<'_>,
    site_pc: usize,
    entry: &super::OsrCompiled,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    use rusty_js_bytecode::op::Op;
    use rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_COLD_DYNAMIC_METHOD_CALL_BRANCH;

    let helper_matches = matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == RUNTIME_HELPER_BAILOUT_COLD_DYNAMIC_METHOD_CALL_BRANCH
    );
    if !helper_matches
        || !matches!(
            entry.invoke_kind,
            super::OsrInvokeKind::GenericMixedScalarReturn { .. }
        )
        || !frame.operand_stack.is_empty()
        || !state.stack_values.is_empty()
        || state.local_values.len() != 1
    {
        return false;
    }
    let Some(site) = entry.func.deopt_sites.iter().find(|site| {
        site.resume_pc == state.resume_pc
            && matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == RUNTIME_HELPER_BAILOUT_COLD_DYNAMIC_METHOD_CALL_BRANCH
            )
            && site.live_locals.len() == 1
            && site.stack_depth == 0
            && site.stack_slots.is_empty()
    }) else {
        return false;
    };
    let Some(source_pc) = entry
        .rewrite_pc_map
        .as_ref()
        .and_then(|map| map.source_pc(site.resume_pc as usize, entry.source_entry_pc))
    else {
        return false;
    };
    if source_pc < entry.source_entry_pc
        || source_pc >= entry.source_end_pc
        || super::op_at_pc(frame.bytecode, source_pc) != Some(Op::LoadUpvalue)
    {
        return false;
    }
    let (slot, raw) = state.local_values[0];
    let slot = slot as usize;
    let value = raw as f64;
    if slot >= frame.locals.len() || !value.is_finite() {
        return false;
    }

    frame.write_local(slot, crate::value::Value::Number(value));
    frame.operand_stack.clear();
    frame.pc = source_pc;
    frame.osr_cache.insert(site_pc, None);
    if super::osr_trace_enabled() {
        eprintln!(
            "[osr-cold-dynamic-method-branch-resume] site={site_pc} source_pc={source_pc} slot={slot} value={value} replay=false"
        );
    }
    true
}

pub(super) fn apply_typed_array_multi_receiver_runtime_tx(
    frame: &mut Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    relative_resume_pc: u32,
    restore_plan: &TypedArrayMultiReceiverRestorePlan,
) -> usize {
    for (slot, value) in restore_plan.object_restores.iter().cloned() {
        frame.write_local(slot, value);
    }
    for (slot, raw, value) in restore_plan.numeric_restores.iter().cloned() {
        trace_frame_stack_local_object_payload_materialization(
            "typed-array-forced-trip-local-writeback",
            frame,
            raw,
            &value,
            slot,
            relative_resume_pc as usize,
        );
        frame.write_local(slot, value);
    }
    let absolute_resume_pc = osr_absolute_resume_pc(source_entry_pc, relative_resume_pc);
    frame.pc = absolute_resume_pc;
    frame.osr_cache.insert(site_pc, None);
    absolute_resume_pc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interp::lejit_dynamic_call_payload::{
        GenericMixedObjectReadSourceFrameValue as Lane, GenericMixedObjectReadSourceFrameValuePlan,
    };
    use crate::value::Value;

    #[test]
    fn generic_mixed_object_read_materializer_is_all_or_nothing() {
        let runtime = super::super::Runtime::new();
        let numeric = GenericMixedObjectReadSourceFrameValuePlan {
            source_resume_pc: 48,
            local_values: vec![(0, Lane::Number(4.5))],
            stack_values: vec![Lane::Number(-0.0)],
        };
        assert_eq!(
            materialize_generic_mixed_object_read_frame_values(&runtime, &numeric, 1),
            Some((48, vec![(0, Value::Number(4.5))], vec![Value::Number(-0.0)],)),
        );

        let invalid_object = GenericMixedObjectReadSourceFrameValuePlan {
            source_resume_pc: 48,
            local_values: vec![(0, Lane::Number(4.5)), (1, Lane::Object(999))],
            stack_values: Vec::new(),
        };
        assert!(
            materialize_generic_mixed_object_read_frame_values(&runtime, &invalid_object, 2)
                .is_none()
        );
    }

    #[test]
    fn spectral_fused_read_materializer_requires_a_live_receiver() {
        let mut runtime = super::super::Runtime::new();
        let receiver = runtime.alloc_object(crate::value::Object::new_ordinary());
        let plan = super::super::lejit_dynamic_call_payload::SpectralFusedReadSourceFramePlan {
            source_resume_pc: 85,
            call_result: 1.25,
            receiver_raw: i64::from(receiver.0),
            index: 7.0,
        };
        assert_eq!(
            materialize_spectral_fused_read_frame_values(&runtime, &plan),
            Some((
                85,
                vec![
                    Value::Number(1.25),
                    Value::Object(receiver),
                    Value::Number(7.0),
                ],
            ))
        );
        let invalid = super::super::lejit_dynamic_call_payload::SpectralFusedReadSourceFramePlan {
            receiver_raw: 999,
            ..plan
        };
        assert!(materialize_spectral_fused_read_frame_values(&runtime, &invalid).is_none());
    }
}
