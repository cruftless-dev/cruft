
use rusty_js_jit::deopt::{
    DeoptReason, DeoptRecoveredState, RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE,
};
use rusty_js_jit::translator::{
    indexed_write_status_deopt_carrier, IndexedPostWriteResumeContract,
    IndexedWriteChangedSlotRepresentation as C, IndexedWriteOperandRepresentation as R,
    IndexedWriteRetryTransport, IndexedWriteStatusTransaction, PairedIndexedWriteFrameBaseSiteIds,
    PairedIndexedWriteFrameBaseTransport, PairedIndexedWriteStatusTransaction,
};
#[derive(Debug)]
pub(crate) enum IndexedWriteResumeValue {
    Object(i64),
    Number(f64),
}

#[derive(Debug)]
pub(super) enum IndexedWriteStatusSnapshotOverlay {
    Retry {
        resume_pc: usize,
        operand_stack: [crate::value::Value; 3],
    },
    Completed {
        resume_pc: usize,
        local_writes: Vec<(usize, crate::value::Value)>,
    },
}

fn value_matches_operand(value: &crate::value::Value, representation: R) -> bool {
    match (representation, value) {
        (R::BorrowedObjectBits, crate::value::Value::Object(_)) => true,
        (R::NumericI64, crate::value::Value::Number(number)) => {
            number.is_finite()
                && number.fract() == 0.0
                && *number >= i64::MIN as f64
                && *number <= i64::MAX as f64
        }
        (R::NumberF64Bits, crate::value::Value::Number(_)) => true,
        _ => false,
    }
}

fn value_matches_changed_slot(value: &crate::value::Value, representation: C) -> bool {
    match (representation, value) {
        (C::NumericI64, crate::value::Value::Number(number)) => {
            number.is_finite()
                && number.fract() == 0.0
                && *number >= i64::MIN as f64
                && *number <= i64::MAX as f64
        }
        (C::NumberF64Bits, crate::value::Value::Number(_)) => true,

        (C::BorrowedObjectBits, _) => false,
        _ => false,
    }
}

pub(super) fn indexed_write_status_operands_from_carrier(
    transaction: &IndexedWriteStatusTransaction,
    receiver_bits: i64,
    index_i64: i64,
    value_f64: f64,
    snapshot: &[crate::value::Value],
) -> Option<[crate::value::Value; 3]> {
    if !transaction.integer_key_admitted
        || transaction.operand_representations
            != [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits]
        || !transaction
            .preservation
            .retry_preserved_slots
            .contains(&transaction.receiver_root_slot)
        || !transaction
            .preservation
            .completed_preserved_slots
            .contains(&transaction.receiver_root_slot)
        || index_i64.unsigned_abs() > 9_007_199_254_740_991
    {
        return None;
    }
    let crate::value::Value::Object(receiver) =
        snapshot.get(transaction.receiver_root_slot)?.clone()
    else {
        return None;
    };
    (i64::from(receiver.0) == receiver_bits).then_some([
        crate::value::Value::Object(receiver),
        crate::value::Value::Number(index_i64 as f64),
        crate::value::Value::Number(value_f64),
    ])
}

pub(super) fn indexed_write_status_overlay_from_recovered_carrier(
    transaction: &IndexedWriteStatusTransaction,
    state: &DeoptRecoveredState,
    snapshot: &[crate::value::Value],
) -> Option<IndexedWriteStatusSnapshotOverlay> {
    let carrier = indexed_write_status_deopt_carrier(transaction)?;
    let (status, changed_local_values) = if state.reason == carrier.retry.reason
        && state.resume_pc == carrier.retry.resume_pc
        && state.local_values.is_empty()
    {
        (rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS, Vec::new())
    } else if state.reason == carrier.completed.reason
        && state.resume_pc == carrier.completed.resume_pc
    {
        let changed_local_values = match (
            transaction.changed_slot_representations.as_slice(),
            state.local_values.as_slice(),
        ) {
            ([], []) => Vec::new(),
            ([(expected_slot, C::NumericI64)], [(slot, raw)])
                if usize::from(*slot) == *expected_slot
                    && raw.unsigned_abs() <= 9_007_199_254_740_991 =>
            {
                vec![(*expected_slot, crate::value::Value::Number(*raw as f64))]
            }
            ([(expected_slot, C::NumberF64Bits)], [(slot, raw)])
                if usize::from(*slot) == *expected_slot =>
            {
                vec![(
                    *expected_slot,
                    crate::value::Value::Number(f64::from_bits(*raw as u64)),
                )]
            }
            _ => return None,
        };
        (
            rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK,
            changed_local_values,
        )
    } else {
        return None;
    };
    let [(receiver_slot, receiver_bits), (index_slot, index_i64), (value_slot, value_bits)] =
        state.stack_values.as_slice()
    else {
        return None;
    };
    if *receiver_slot != 0 || *index_slot != 1 || *value_slot != 2 {
        return None;
    }
    let operands = indexed_write_status_operands_from_carrier(
        transaction,
        *receiver_bits,
        *index_i64,
        f64::from_bits(*value_bits as u64),
        snapshot,
    )?;
    indexed_write_status_snapshot_overlay(
        transaction,
        status,
        operands,
        &changed_local_values,
        snapshot,
    )
}

pub(super) fn paired_indexed_write_status_overlay_from_recovered_carrier(
    transaction: &PairedIndexedWriteStatusTransaction,
    state: &DeoptRecoveredState,
    snapshot: &[crate::value::Value],
) -> Option<IndexedWriteStatusSnapshotOverlay> {
    let first_carrier = indexed_write_status_deopt_carrier(&transaction.first)?;
    let second_carrier = indexed_write_status_deopt_carrier(&transaction.second)?;
    if transaction.temporary_slot > usize::from(u16::MAX)
        || transaction.first.receiver_root_slot != transaction.second.receiver_root_slot
        || transaction.first.operand_representations
            != [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits]
        || transaction.second.operand_representations
            != [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits]
        || transaction.first.changed_slot_representations
            != [(transaction.temporary_slot, C::NumberF64Bits)]
        || !transaction.second.changed_slot_representations.is_empty()
        || first_carrier.completed_changed_slot
            != Some((transaction.temporary_slot as u16, C::NumberF64Bits))
        || second_carrier.completed_changed_slot.is_some()
        || transaction.first.preservation.write_pc >= transaction.first.preservation.resume_pc
        || transaction.first.preservation.resume_pc > transaction.second.preservation.write_pc
        || transaction.second.preservation.write_pc >= transaction.second.preservation.resume_pc
        || transaction.first.preservation.retry_resume_pc != transaction.first.preservation.write_pc
        || transaction.second.preservation.retry_resume_pc
            != transaction.second.preservation.write_pc
        || !transaction
            .second
            .preservation
            .retry_preserved_slots
            .contains(&transaction.temporary_slot)
    {
        return None;
    }

    if state.reason == first_carrier.retry.reason
        && state.resume_pc == first_carrier.retry.resume_pc
    {
        return indexed_write_status_overlay_from_recovered_carrier(
            &transaction.first,
            state,
            snapshot,
        );
    }
    if (state.reason == second_carrier.retry.reason
        && state.resume_pc == second_carrier.retry.resume_pc)
        || (state.reason == second_carrier.completed.reason
            && state.resume_pc == second_carrier.completed.resume_pc)
    {
        return indexed_write_status_overlay_from_recovered_carrier(
            &transaction.second,
            state,
            snapshot,
        );
    }
    None
}

pub(super) fn indexed_write_status_snapshot_overlay(
    transaction: &IndexedWriteStatusTransaction,
    status: i64,
    original_operands: [crate::value::Value; 3],
    changed_local_values: &[(usize, crate::value::Value)],
    snapshot: &[crate::value::Value],
) -> Option<IndexedWriteStatusSnapshotOverlay> {
    let preservation = &transaction.preservation;
    let changed_slots = &preservation.changed_slots;
    if !transaction.integer_key_admitted
        || changed_slots.len() != transaction.changed_slot_representations.len()
        || changed_slots.iter().any(|slot| *slot >= snapshot.len())
        || preservation
            .retry_preserved_slots
            .iter()
            .any(|slot| *slot >= snapshot.len())
        || preservation
            .completed_preserved_slots
            .iter()
            .any(|slot| *slot >= snapshot.len())
        || transaction.receiver_root_slot >= snapshot.len()
        || !preservation
            .retry_preserved_slots
            .contains(&transaction.receiver_root_slot)
        || !preservation
            .completed_preserved_slots
            .contains(&transaction.receiver_root_slot)
        || changed_slots.windows(2).any(|pair| pair[0] == pair[1])
        || preservation
            .retry_preserved_slots
            .iter()
            .chain(preservation.completed_preserved_slots.iter())
            .any(|slot| changed_slots.contains(slot))
        || transaction
            .changed_slot_representations
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| *slot != changed_slots[index])
        || original_operands
            .iter()
            .zip(transaction.operand_representations)
            .any(|(value, representation)| !value_matches_operand(value, representation))
    {
        return None;
    }
    if status == rusty_js_jit::deopt::JIT_SETINDEX_STATUS_MISS {
        return transaction.miss_means_no_write.then_some(
            IndexedWriteStatusSnapshotOverlay::Retry {
                resume_pc: preservation.retry_resume_pc,
                operand_stack: original_operands,
            },
        );
    }
    if status != rusty_js_jit::deopt::JIT_SETINDEX_STATUS_OK
        || !transaction.ok_means_write_committed
        || changed_local_values.len() != changed_slots.len()
    {
        return None;
    }
    let mut local_writes = Vec::with_capacity(changed_slots.len());
    for ((expected_slot, representation), (actual_slot, value)) in transaction
        .changed_slot_representations
        .iter()
        .zip(changed_local_values)
    {
        if expected_slot != actual_slot
            || !value_matches_changed_slot(value, *representation)
            || local_writes.iter().any(|(slot, _)| slot == actual_slot)
        {
            return None;
        }
        local_writes.push((*actual_slot, value.clone()));
    }
    Some(IndexedWriteStatusSnapshotOverlay::Completed {
        resume_pc: preservation.resume_pc,
        local_writes,
    })
}

pub(super) fn apply_indexed_write_status_snapshot_overlay(
    overlay: &IndexedWriteStatusSnapshotOverlay,
    locals: &mut [crate::value::Value],
    operand_stack: &mut Vec<crate::value::Value>,
    absolute_resume_pc: usize,
    pc: &mut usize,
) -> bool {
    if !operand_stack.is_empty() {
        return false;
    }
    let (new_stack, local_writes) = match overlay {
        IndexedWriteStatusSnapshotOverlay::Retry { operand_stack, .. } => {
            (Some(operand_stack.as_slice()), &[][..])
        }
        IndexedWriteStatusSnapshotOverlay::Completed { local_writes, .. } => {
            if local_writes.iter().any(|(slot, _)| *slot >= locals.len())
                || local_writes.iter().enumerate().any(|(index, (slot, _))| {
                    local_writes[..index]
                        .iter()
                        .any(|(previous, _)| previous == slot)
                })
            {
                return false;
            }
            (None, local_writes.as_slice())
        }
    };

    for (slot, value) in local_writes {
        locals[*slot] = value.clone();
    }
    if let Some(stack) = new_stack {
        operand_stack.extend_from_slice(stack);
    }
    *pc = absolute_resume_pc;
    true
}

pub(super) fn apply_indexed_write_status_recovered_carrier(
    transaction: &IndexedWriteStatusTransaction,
    state: &DeoptRecoveredState,
    snapshot: &[crate::value::Value],
    locals: &mut [crate::value::Value],
    operand_stack: &mut Vec<crate::value::Value>,
    absolute_resume_pc: usize,
    pc: &mut usize,
) -> bool {
    let Some(overlay) =
        indexed_write_status_overlay_from_recovered_carrier(transaction, state, snapshot)
    else {
        return false;
    };
    apply_indexed_write_status_snapshot_overlay(
        &overlay,
        locals,
        operand_stack,
        absolute_resume_pc,
        pc,
    )
}

#[derive(Debug)]
pub(super) struct IndexedWriteRetryValues {
    pub receiver_bits: i64,
    pub key: f64,
    pub value: f64,
}

pub(super) fn indexed_write_retry_values(
    transport: &IndexedWriteRetryTransport,
    state: &DeoptRecoveredState,
    frame_local_count: usize,
) -> Option<IndexedWriteRetryValues> {
    let site = transport.deopt_site();
    if state.reason
        != (DeoptReason::RuntimeHelperBailout {
            helper_id: RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE,
        })
        || state.resume_pc != site.resume_pc
        || site.stack_depth != 3
        || state.stack_values.len() != 3
        || state.local_values.len() != site.live_locals.len()
    {
        return None;
    }

    for local in &site.live_locals {
        if usize::from(local.interp_slot) >= frame_local_count
            || state
                .local_values
                .iter()
                .filter(|(slot, _)| *slot == local.interp_slot)
                .count()
                != 1
        {
            return None;
        }
    }
    let mut operands = [None; 3];
    for &(slot, raw) in &state.stack_values {
        let target = operands.get_mut(usize::from(slot))?;
        if target.replace(raw).is_some() {
            return None;
        }
    }
    let representations = transport.operand_representations();
    let number = |slot: usize| match representations[slot] {
        R::NumberF64Bits => Some(f64::from_bits(operands[slot]? as u64)),
        R::NumericI64 => Some(operands[slot]? as f64),
        R::BorrowedObjectBits => None,
    };
    Some(IndexedWriteRetryValues {
        receiver_bits: operands[0]?,
        key: number(1)?,
        value: number(2)?,
    })
}

#[derive(Debug)]
pub(crate) struct PairedIndexedWriteFrameBaseResume {
    pub(crate) resume_pc: usize,
    pub(crate) locals: Vec<(usize, IndexedWriteResumeValue)>,
    pub(crate) stack: Vec<IndexedWriteResumeValue>,
}

fn frame_base_locals(
    live: &[rusty_js_jit::deopt::DeoptLiveLocal],
    object_slots: &[u16],
    f64_slots: &[u16],
    state: &DeoptRecoveredState,
    snapshot: &[crate::value::Value],
) -> Option<Vec<(usize, IndexedWriteResumeValue)>> {
    if state.local_values.len() != live.len() {
        return None;
    }
    let mut values = Vec::with_capacity(live.len());
    for local in live {
        let slot = local.interp_slot;
        let [(_, raw)] = state
            .local_values
            .iter()
            .filter(|(actual, _)| *actual == slot)
            .collect::<Vec<_>>()
            .as_slice()
        else {
            return None;
        };
        let value = if object_slots.contains(&slot) {
            let crate::value::Value::Object(snapshot_object) = snapshot.get(usize::from(slot))?
            else {
                return None;
            };
            if *raw == 0 || i64::from(snapshot_object.0) != *raw {
                return None;
            }
            IndexedWriteResumeValue::Object(*raw)
        } else if f64_slots.contains(&slot) {
            IndexedWriteResumeValue::Number(f64::from_bits(*raw as u64))
        } else {
            IndexedWriteResumeValue::Number(*raw as f64)
        };
        values.push((usize::from(slot), value));
    }
    Some(values)
}

pub(crate) fn paired_indexed_write_frame_base_resume(
    bundle: &PairedIndexedWriteFrameBaseTransport,
    site_ids: PairedIndexedWriteFrameBaseSiteIds,
    observed_site_id: usize,
    state: &DeoptRecoveredState,
    snapshot: &[crate::value::Value],
) -> Option<PairedIndexedWriteFrameBaseResume> {
    if !site_ids.are_distinct() {
        return None;
    }
    let (retry, completion): (
        Option<&IndexedWriteRetryTransport>,
        Option<&IndexedPostWriteResumeContract>,
    ) = if observed_site_id == site_ids.first_retry
        && state.reason == bundle.first_retry.deopt_site().reason
        && state.resume_pc == bundle.first_retry.deopt_site().resume_pc
    {
        (Some(&bundle.first_retry), None)
    } else if observed_site_id == site_ids.second_retry
        && state.reason == bundle.second_retry.deopt_site().reason
        && state.resume_pc == bundle.second_retry.deopt_site().resume_pc
    {
        (Some(&bundle.second_retry), None)
    } else if observed_site_id == site_ids.second_completion
        && state.reason
            == (DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            })
        && state.resume_pc == bundle.second_completion.deopt_site.resume_pc
    {
        (None, Some(&bundle.second_completion))
    } else {
        return None;
    };
    if let Some(retry) = retry {
        let site = retry.deopt_site();
        let locals = frame_base_locals(
            &site.live_locals,
            retry.object_local_slots(),
            &retry.frame_plan().f64_bitcast_local_slots,
            state,
            snapshot,
        )?;
        if site.stack_depth != 3 || state.stack_values.len() != 3 {
            return None;
        }
        let mut stack = Vec::with_capacity(3);
        for (slot, representation) in retry.operand_representations().iter().enumerate() {
            let [(_, raw)] = state
                .stack_values
                .iter()
                .filter(|(actual, _)| usize::from(*actual) == slot)
                .collect::<Vec<_>>()
                .as_slice()
            else {
                return None;
            };
            stack.push(match representation {
                R::BorrowedObjectBits if *raw != 0 => IndexedWriteResumeValue::Object(*raw),
                R::NumericI64 => IndexedWriteResumeValue::Number(*raw as f64),
                R::NumberF64Bits => IndexedWriteResumeValue::Number(f64::from_bits(*raw as u64)),
                _ => return None,
            });
        }
        return Some(PairedIndexedWriteFrameBaseResume {
            resume_pc: site.resume_pc as usize,
            locals,
            stack,
        });
    }
    let completion = completion?;
    let site = &completion.deopt_site;
    if site.stack_depth != 0 || !state.stack_values.is_empty() {
        return None;
    }
    Some(PairedIndexedWriteFrameBaseResume {
        resume_pc: site.resume_pc as usize,
        locals: frame_base_locals(
            &site.deopt_live_local_table,
            &completion.object_local_slots,
            &site.f64_bitcast_local_slots,
            state,
            snapshot,
        )?,
        stack: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        apply_indexed_write_status_recovered_carrier, apply_indexed_write_status_snapshot_overlay,
        indexed_write_status_operands_from_carrier,
        indexed_write_status_overlay_from_recovered_carrier, indexed_write_status_snapshot_overlay,
        paired_indexed_write_status_overlay_from_recovered_carrier,
        IndexedWriteStatusSnapshotOverlay,
    };
    use crate::value::Value;
    use rusty_js_gc::ObjectId;
    use rusty_js_jit::continuation_roles::PreservedLiveSlotContract;
    use rusty_js_jit::deopt::{JIT_SETINDEX_STATUS_MISS, JIT_SETINDEX_STATUS_OK};
    use rusty_js_jit::translator::{
        IndexedWriteChangedSlotRepresentation as C, IndexedWriteOperandRepresentation as R,
        IndexedWriteStatusTransaction, PairedIndexedWriteStatusTransaction,
    };
    use std::rc::Rc;

    fn transaction() -> IndexedWriteStatusTransaction {
        IndexedWriteStatusTransaction {
            preservation: PreservedLiveSlotContract {
                write_pc: 25,
                retry_resume_pc: 25,
                resume_pc: 27,
                changed_slots: vec![11],
                retry_preserved_slots: vec![1, 2, 3, 9, 10, 17, 18],
                completed_preserved_slots: vec![1, 2, 3, 9, 10, 17, 18],
                strict: true,
            },
            operand_representations: [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits],
            changed_slot_representations: vec![(11, C::NumericI64)],
            receiver_root_slot: 3,
            integer_key_admitted: true,
            miss_means_no_write: true,
            ok_means_write_committed: true,
        }
    }

    fn terminal_transaction() -> IndexedWriteStatusTransaction {
        let mut transaction = transaction();
        transaction.preservation.changed_slots.clear();
        transaction.changed_slot_representations.clear();
        transaction.preservation.retry_preserved_slots = vec![1, 2, 3, 9, 10, 11, 17, 18];
        transaction.preservation.completed_preserved_slots = vec![1, 2, 3, 9, 10, 11, 17, 18];
        transaction
    }

    fn paired_transaction() -> PairedIndexedWriteStatusTransaction {
        let mut first = transaction();
        first.changed_slot_representations = vec![(11, C::NumberF64Bits)];
        let mut second = terminal_transaction();
        second.preservation.write_pc = 30;
        second.preservation.retry_resume_pc = 30;
        second.preservation.resume_pc = 32;
        PairedIndexedWriteStatusTransaction {
            first,
            second,
            temporary_slot: 11,
        }
    }

    fn snapshot() -> Vec<Value> {
        let mut values = vec![Value::Undefined; 21];
        values[1] = Value::Object(ObjectId(1));
        values[2] = Value::Object(ObjectId(2));
        values[3] = Value::Object(ObjectId(3));
        values[9] = Value::Symbol(Rc::new("left".to_string()));
        values[10] = Value::Symbol(Rc::new("right".to_string()));
        values[17] = Value::Object(ObjectId(6));
        values[18] = Value::Boolean(true);
        values
    }

    fn operands() -> [Value; 3] {
        [
            Value::Object(ObjectId(7)),
            Value::Number(4.0),
            Value::Number(8.5),
        ]
    }

    #[test]
    fn status_overlay_retry_reinstalls_operands_without_touching_snapshot() {
        let snapshot = snapshot();
        let overlay = indexed_write_status_snapshot_overlay(
            &transaction(),
            JIT_SETINDEX_STATUS_MISS,
            operands(),
            &[],
            &snapshot,
        )
        .expect("MISS materializes the original write");
        match overlay {
            IndexedWriteStatusSnapshotOverlay::Retry {
                resume_pc,
                operand_stack,
            } => {
                assert_eq!(resume_pc, 25);
                assert!(matches!(operand_stack[0], Value::Object(ObjectId(7))));
                assert!(matches!(operand_stack[1], Value::Number(4.0)));
                assert!(matches!(operand_stack[2], Value::Number(8.5)));
            }
            IndexedWriteStatusSnapshotOverlay::Completed { .. } => panic!("expected retry"),
        }
        assert!(matches!(snapshot[9], Value::Symbol(_)));
        assert!(matches!(snapshot[18], Value::Boolean(true)));
    }

    #[test]
    fn status_overlay_completed_writes_only_the_changed_numeric_slot() {
        let snapshot = snapshot();
        let overlay = indexed_write_status_snapshot_overlay(
            &transaction(),
            JIT_SETINDEX_STATUS_OK,
            operands(),
            &[(11, Value::Number(12.0))],
            &snapshot,
        )
        .expect("OK materializes the changed storeback only");
        match overlay {
            IndexedWriteStatusSnapshotOverlay::Completed {
                resume_pc,
                local_writes,
            } => {
                assert_eq!(resume_pc, 27);
                assert_eq!(local_writes.len(), 1);
                assert_eq!(local_writes[0].0, 11);
                assert!(matches!(local_writes[0].1, Value::Number(12.0)));
            }
            IndexedWriteStatusSnapshotOverlay::Retry { .. } => panic!("expected completion"),
        }
        assert!(matches!(snapshot[1], Value::Object(ObjectId(1))));
        assert!(matches!(snapshot[18], Value::Boolean(true)));
    }

    #[test]
    fn status_overlay_completed_terminal_write_preserves_the_entire_snapshot() {
        let transaction = terminal_transaction();
        let overlay = indexed_write_status_snapshot_overlay(
            &transaction,
            JIT_SETINDEX_STATUS_OK,
            operands(),
            &[],
            &snapshot(),
        )
        .expect("a committed terminal write needs no local reconstruction");
        let IndexedWriteStatusSnapshotOverlay::Completed {
            resume_pc,
            local_writes,
        } = overlay
        else {
            panic!("expected completed terminal transition");
        };
        assert_eq!(resume_pc, 27);
        assert!(local_writes.is_empty());

        let mut locals = snapshot();
        let before = locals.clone();
        let mut stack = Vec::new();
        let mut pc = 0;
        assert!(apply_indexed_write_status_snapshot_overlay(
            &IndexedWriteStatusSnapshotOverlay::Completed {
                resume_pc,
                local_writes,
            },
            &mut locals,
            &mut stack,
            245,
            &mut pc,
        ));
        assert_eq!(locals, before);
        assert!(stack.is_empty());
        assert_eq!(pc, 245);
    }

    #[test]
    fn status_overlay_refuses_malformed_changed_payloads() {
        let snapshot = snapshot();
        assert!(indexed_write_status_snapshot_overlay(
            &transaction(),
            JIT_SETINDEX_STATUS_OK,
            operands(),
            &[(11, Value::Number(1.5))],
            &snapshot,
        )
        .is_none());
        assert!(indexed_write_status_snapshot_overlay(
            &transaction(),
            JIT_SETINDEX_STATUS_OK,
            operands(),
            &[(11, Value::Number(2.0)), (11, Value::Number(3.0))],
            &snapshot,
        )
        .is_none());
    }

    #[test]
    fn status_overlay_refuses_an_unpreserved_receiver_root() {
        let snapshot = snapshot();
        let mut transaction = transaction();
        transaction.receiver_root_slot = 11;
        assert!(indexed_write_status_snapshot_overlay(
            &transaction,
            JIT_SETINDEX_STATUS_MISS,
            operands(),
            &[],
            &snapshot,
        )
        .is_none());
    }

    #[test]
    fn status_overlay_applies_retry_and_completion_without_partial_mutation() {
        let retry = indexed_write_status_snapshot_overlay(
            &transaction(),
            JIT_SETINDEX_STATUS_MISS,
            operands(),
            &[],
            &snapshot(),
        )
        .expect("retry overlay");
        let mut retry_locals = snapshot();
        let retry_before = retry_locals.clone();
        let mut retry_stack = Vec::new();
        let mut retry_pc = 0;
        assert!(apply_indexed_write_status_snapshot_overlay(
            &retry,
            &mut retry_locals,
            &mut retry_stack,
            243,
            &mut retry_pc,
        ));
        assert_eq!(retry_locals, retry_before);
        assert_eq!(retry_stack, operands());
        assert_eq!(retry_pc, 243);

        let completed = indexed_write_status_snapshot_overlay(
            &transaction(),
            JIT_SETINDEX_STATUS_OK,
            operands(),
            &[(11, Value::Number(12.0))],
            &snapshot(),
        )
        .expect("completed overlay");
        let mut completed_locals = snapshot();
        let completed_before = completed_locals.clone();
        let mut completed_stack = Vec::new();
        let mut completed_pc = 0;
        assert!(apply_indexed_write_status_snapshot_overlay(
            &completed,
            &mut completed_locals,
            &mut completed_stack,
            245,
            &mut completed_pc,
        ));
        assert_eq!(completed_locals[11], Value::Number(12.0));
        assert_eq!(completed_locals[1], completed_before[1]);
        assert!(completed_stack.is_empty());
        assert_eq!(completed_pc, 245);

        let mut refused_locals = snapshot();
        let refused_before = refused_locals.clone();
        let mut refused_stack = vec![Value::Boolean(true)];
        let refused_stack_before = refused_stack.clone();
        let mut refused_pc = 17;
        assert!(!apply_indexed_write_status_snapshot_overlay(
            &completed,
            &mut refused_locals,
            &mut refused_stack,
            245,
            &mut refused_pc,
        ));
        assert_eq!(refused_locals, refused_before);
        assert_eq!(refused_stack, refused_stack_before);
        assert_eq!(refused_pc, 17);
    }

    #[test]
    fn status_carrier_decodes_only_the_snapshot_rooted_receiver() {
        let snapshot = snapshot();
        let operands =
            indexed_write_status_operands_from_carrier(&transaction(), 3, 4, 8.5, &snapshot)
                .expect("rooted carrier decodes");
        assert!(matches!(operands[0], Value::Object(ObjectId(3))));
        assert_eq!(operands[1], Value::Number(4.0));
        assert_eq!(operands[2], Value::Number(8.5));

        assert!(
            indexed_write_status_operands_from_carrier(&transaction(), 7, 4, 8.5, &snapshot,)
                .is_none()
        );
        assert!(indexed_write_status_operands_from_carrier(
            &transaction(),
            3,
            9_007_199_254_740_992,
            8.5,
            &snapshot,
        )
        .is_none());
    }

    #[test]
    fn status_carrier_recovery_accepts_only_its_two_exact_layouts() {
        let transaction = transaction();
        let snapshot = snapshot();
        let retry = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE,
            },
            resume_pc: 25,
            local_values: Vec::new(),
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        assert!(matches!(
            indexed_write_status_overlay_from_recovered_carrier(&transaction, &retry, &snapshot),
            Some(IndexedWriteStatusSnapshotOverlay::Retry { .. })
        ));

        let completed = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: 27,
            local_values: vec![(11, 12)],
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        assert!(matches!(
            indexed_write_status_overlay_from_recovered_carrier(
                &transaction,
                &completed,
                &snapshot,
            ),
            Some(IndexedWriteStatusSnapshotOverlay::Completed { .. })
        ));

        let malformed = rusty_js_jit::DeoptRecoveredState {
            stack_values: vec![(0, 7), (1, 4), (2, 8.5_f64.to_bits() as i64)],
            ..retry
        };
        assert!(indexed_write_status_overlay_from_recovered_carrier(
            &transaction,
            &malformed,
            &snapshot,
        )
        .is_none());
    }

    #[test]
    fn status_carrier_recovers_a_number_bits_completed_local_without_integer_coercion() {
        let mut transaction = transaction();
        transaction.changed_slot_representations = vec![(11, C::NumberF64Bits)];
        let carrier = rusty_js_jit::translator::indexed_write_status_deopt_carrier(&transaction)
            .expect("number-bits local has a typed carrier");
        assert_eq!(carrier.completed_changed_slot, Some((11, C::NumberF64Bits)));
        let number = -3.25_f64;
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: 27,
            local_values: vec![(11, number.to_bits() as i64)],
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        let overlay =
            indexed_write_status_overlay_from_recovered_carrier(&transaction, &state, &snapshot())
                .expect("the raw lane is interpreted only as IEEE-754 bits");
        let IndexedWriteStatusSnapshotOverlay::Completed { local_writes, .. } = overlay else {
            panic!("expected completed overlay");
        };
        assert_eq!(local_writes, vec![(11, Value::Number(number))]);
    }

    #[test]
    fn paired_status_carrier_allows_only_first_retry_and_second_terminal_outcomes() {
        let transaction = paired_transaction();
        let first_retry = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE,
            },
            resume_pc: 25,
            local_values: Vec::new(),
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        assert!(matches!(
            paired_indexed_write_status_overlay_from_recovered_carrier(
                &transaction,
                &first_retry,
                &snapshot(),
            ),
            Some(IndexedWriteStatusSnapshotOverlay::Retry { resume_pc: 25, .. })
        ));

        let second_completed = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: 32,
            local_values: Vec::new(),
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        assert!(matches!(
            paired_indexed_write_status_overlay_from_recovered_carrier(
                &transaction,
                &second_completed,
                &snapshot(),
            ),
            Some(IndexedWriteStatusSnapshotOverlay::Completed {
                resume_pc: 32,
                local_writes,
            }) if local_writes.is_empty()
        ));

        let impossible_first_completed = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: 27,
            local_values: vec![(11, (-3.25_f64).to_bits() as i64)],
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        assert!(paired_indexed_write_status_overlay_from_recovered_carrier(
            &transaction,
            &impossible_first_completed,
            &snapshot(),
        )
        .is_none());
    }

    #[test]
    fn status_carrier_recovery_accepts_a_completed_source_owned_boundary() {
        let transaction = terminal_transaction();
        let carrier = rusty_js_jit::translator::indexed_write_status_deopt_carrier(&transaction)
            .expect("empty committed-local set has a source-owned carrier");
        assert!(carrier.completed.live_locals.is_empty());
        let completed = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: 27,
            local_values: Vec::new(),
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        assert!(matches!(
            indexed_write_status_overlay_from_recovered_carrier(
                &transaction,
                &completed,
                &snapshot(),
            ),
            Some(IndexedWriteStatusSnapshotOverlay::Completed { local_writes, .. })
                if local_writes.is_empty()
        ));
    }

    #[test]
    fn recovered_status_carrier_commits_the_completed_arm_atomically() {
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: 27,
            local_values: vec![(11, 12)],
            stack_values: vec![(0, 3), (1, 4), (2, 8.5_f64.to_bits() as i64)],
        };
        let mut locals = snapshot();
        let before = locals.clone();
        let mut stack = Vec::new();
        let mut pc = 0;
        assert!(apply_indexed_write_status_recovered_carrier(
            &transaction(),
            &state,
            &before,
            &mut locals,
            &mut stack,
            245,
            &mut pc,
        ));
        assert_eq!(locals[11], Value::Number(12.0));
        assert_eq!(locals[1], before[1]);
        assert_eq!(locals[18], before[18]);
        assert!(stack.is_empty());
        assert_eq!(pc, 245);
    }
}
