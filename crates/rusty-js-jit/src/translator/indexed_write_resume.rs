
use super::indexed_write_capture::{IndexedWriteCapture, IndexedWriteCaptureLayout};
use super::local_representation::{post_write_resume_contract, ResumeLocalRepresentation};
use super::retry_transport::{
    indexed_write_retry_transport, IndexedWriteOperandRepresentation, IndexedWriteRetryTransport,
};
use super::IndexedPostWriteResumeContract;
use super::ParsedOp;
use crate::continuation_roles::{
    preserved_live_slot_contract, PairedIndexedWriteContinuation, PostWriteResumePoint,
    PreservedLiveSlotContract,
};
use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

#[derive(Clone, Debug)]
pub struct IndexedWriteResumePair {
    pub retry: IndexedWriteRetryTransport,
    pub completed: IndexedPostWriteResumeContract,
    pub strict: bool,
    pub integer_key_admitted: bool,
}

#[derive(Clone, Debug)]
pub struct IndexedWriteStatusTransaction {
    pub preservation: PreservedLiveSlotContract,
    pub operand_representations: [IndexedWriteOperandRepresentation; 3],
    pub changed_slot_representations: Vec<(usize, IndexedWriteChangedSlotRepresentation)>,
    pub receiver_root_slot: usize,
    pub integer_key_admitted: bool,
    pub miss_means_no_write: bool,
    pub ok_means_write_committed: bool,
}

#[derive(Clone, Debug)]
pub struct IndexedWriteStatusDeoptCarrier {
    pub retry: DeoptSite,
    pub completed: DeoptSite,

    pub completed_changed_slot: Option<(u16, IndexedWriteChangedSlotRepresentation)>,
}

#[derive(Clone, Debug)]
pub struct PairedIndexedWriteStatusTransaction {
    pub first: IndexedWriteStatusTransaction,
    pub second: IndexedWriteStatusTransaction,
    pub temporary_slot: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedIndexedWriteResumeContract {
    pub receiver_slot: u16,
    pub induction_slot: u16,
    pub temporary_slot: u16,
    pub first_write_pc: usize,
    pub first_resume_pc: usize,
    pub second_write_pc: usize,
    pub final_resume_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedIndexedWriteStructuralSelector {
    pub contract: PairedIndexedWriteResumeContract,
    pub continuation: PairedIndexedWriteContinuation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PairedIndexedWriteNumericTempDomainFact {
    pub(super) temporary_slot: u16,
    pub(super) numeric_read_pc: usize,
    pub(super) first_write_pc: usize,
}

pub fn paired_indexed_write_resume_contract(
    receiver_slot: u16,
    induction_slot: u16,
    temporary_slot: u16,
    first_write_pc: usize,
    first_resume_pc: usize,
    second_write_pc: usize,
    final_resume_pc: usize,
) -> Option<PairedIndexedWriteResumeContract> {
    (first_write_pc < first_resume_pc
        && first_resume_pc < second_write_pc
        && second_write_pc < final_resume_pc)
        .then_some(PairedIndexedWriteResumeContract {
            receiver_slot,
            induction_slot,
            temporary_slot,
            first_write_pc,
            first_resume_pc,
            second_write_pc,
            final_resume_pc,
        })
}

pub fn paired_indexed_write_structural_selector(
    contract: &PairedIndexedWriteResumeContract,
    points: &[PostWriteResumePoint],
) -> Option<PairedIndexedWriteStructuralSelector> {
    let continuation = crate::continuation_roles::paired_indexed_write_continuation(
        points,
        contract.first_write_pc,
        contract.first_resume_pc,
        contract.second_write_pc,
        contract.final_resume_pc,
        usize::from(contract.temporary_slot),
    )?;
    Some(PairedIndexedWriteStructuralSelector {
        contract: contract.clone(),
        continuation,
    })
}

pub(super) fn paired_indexed_write_resume_evidence(
    parsed: &[(usize, ParsedOp)],
) -> Option<PairedIndexedWriteResumeContract> {
    let [(entry_pc, ParsedOp::LoadLocal(induction_slot)), (_, ParsedOp::LoadLocal(_bound_slot)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(_exit_pc)), rest @ ..] =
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
        _,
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
        || receiver_slot == induction_slot
        || receiver_slot == tmp_slot
        || induction_slot == tmp_slot
    {
        return None;
    }
    paired_indexed_write_resume_contract(
        *receiver_slot,
        *induction_slot,
        *tmp_slot,
        *first_write_pc,
        *first_resume_pc,
        *second_write_pc,
        *final_resume_pc,
    )
}

pub(super) fn paired_indexed_write_numeric_temp_domain_fact(
    parsed: &[(usize, ParsedOp)],
) -> Option<PairedIndexedWriteNumericTempDomainFact> {
    let resume = paired_indexed_write_resume_evidence(parsed)?;
    let numeric_read_pc = parsed.windows(2).find_map(|window| {
        matches!(
            window,
            [(_, ParsedOp::GetIndexOnObject), (_, ParsedOp::InitLocal(slot))]
                if *slot == resume.temporary_slot
        )
        .then(|| window[0].0)
    })?;
    (numeric_read_pc < resume.first_write_pc).then_some(PairedIndexedWriteNumericTempDomainFact {
        temporary_slot: resume.temporary_slot,
        numeric_read_pc,
        first_write_pc: resume.first_write_pc,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedWriteChangedSlotRepresentation {
    NumericI64,
    NumberF64Bits,
    BorrowedObjectBits,
}

impl From<ResumeLocalRepresentation> for IndexedWriteChangedSlotRepresentation {
    fn from(representation: ResumeLocalRepresentation) -> Self {
        match representation {
            ResumeLocalRepresentation::NumericI64 => Self::NumericI64,
            ResumeLocalRepresentation::NumberF64Bits => Self::NumberF64Bits,
            ResumeLocalRepresentation::BorrowedObjectBits => Self::BorrowedObjectBits,
        }
    }
}

impl IndexedWriteStatusTransaction {
    pub fn changed_slot_representation_count(&self) -> usize {
        self.changed_slot_representations.len()
    }
}

pub fn paired_indexed_write_status_transaction(
    continuation: &PairedIndexedWriteContinuation,
    first: &IndexedWriteStatusTransaction,
    second: &IndexedWriteStatusTransaction,
) -> Option<PairedIndexedWriteStatusTransaction> {
    use IndexedWriteChangedSlotRepresentation as C;
    use IndexedWriteOperandRepresentation as R;

    let matches_point = |transaction: &IndexedWriteStatusTransaction,
                         point: &PostWriteResumePoint| {
        transaction.preservation.write_pc == point.write_pc
            && transaction.preservation.retry_resume_pc == point.retry.resume_pc
            && transaction.preservation.resume_pc == point.resume_pc
            && transaction.preservation.strict == point.retry.strict
    };
    let canonical_operands = [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits];
    if !matches_point(first, &continuation.first)
        || !matches_point(second, &continuation.second)
        || first.receiver_root_slot != second.receiver_root_slot
        || first.operand_representations != canonical_operands
        || second.operand_representations != canonical_operands
        || !first.integer_key_admitted
        || !second.integer_key_admitted
        || !first.miss_means_no_write
        || !second.miss_means_no_write
        || !first.ok_means_write_committed
        || !second.ok_means_write_committed
        || first.changed_slot_representations != [(continuation.temporary_slot, C::NumberF64Bits)]
        || !second.changed_slot_representations.is_empty()
        || !first
            .preservation
            .retry_preserved_slots
            .contains(&first.receiver_root_slot)
        || !first
            .preservation
            .completed_preserved_slots
            .contains(&first.receiver_root_slot)
        || !second
            .preservation
            .retry_preserved_slots
            .contains(&second.receiver_root_slot)
        || !second
            .preservation
            .completed_preserved_slots
            .contains(&second.receiver_root_slot)
        || !second
            .preservation
            .retry_preserved_slots
            .contains(&continuation.temporary_slot)
    {
        return None;
    }
    Some(PairedIndexedWriteStatusTransaction {
        first: first.clone(),
        second: second.clone(),
        temporary_slot: continuation.temporary_slot,
    })
}

pub fn paired_indexed_write_status_lowering_contract(
    continuation: &PairedIndexedWriteContinuation,
    first: &IndexedWriteStatusTransaction,
    second: &IndexedWriteStatusTransaction,
) -> Option<PairedIndexedWriteStatusTransaction> {
    use IndexedWriteChangedSlotRepresentation as C;

    let transaction = paired_indexed_write_status_transaction(continuation, first, second)?;
    let first_carrier = indexed_write_status_deopt_carrier(&transaction.first)?;
    let second_carrier = indexed_write_status_deopt_carrier(&transaction.second)?;
    let first_write_pc = u32::try_from(continuation.first.write_pc).ok()?;
    let first_resume_pc = u32::try_from(continuation.first.resume_pc).ok()?;
    let second_write_pc = u32::try_from(continuation.second.write_pc).ok()?;
    let second_resume_pc = u32::try_from(continuation.second.resume_pc).ok()?;
    if first_carrier.completed_changed_slot
        != Some((
            u16::try_from(transaction.temporary_slot).ok()?,
            C::NumberF64Bits,
        ))
        || second_carrier.completed_changed_slot.is_some()
        || first_carrier.retry.resume_pc != first_write_pc
        || first_carrier.completed.resume_pc != first_resume_pc
        || second_carrier.retry.resume_pc != second_write_pc
        || second_carrier.completed.resume_pc != second_resume_pc
        || first_carrier.retry.stack_depth != 3
        || second_carrier.retry.stack_depth != 3
        || !first_carrier.retry.live_locals.is_empty()
        || !second_carrier
            .retry
            .live_locals
            .iter()
            .any(|live| usize::from(live.interp_slot) == transaction.temporary_slot)
    {
        return None;
    }
    Some(transaction)
}

pub fn paired_indexed_write_first_retry_frame_base_transport(
    continuation: &PairedIndexedWriteContinuation,
    first: &IndexedWriteStatusTransaction,
    second: &IndexedWriteStatusTransaction,
    representations: &[(usize, IndexedWriteChangedSlotRepresentation)],
) -> Option<IndexedWriteRetryTransport> {
    use IndexedWriteChangedSlotRepresentation as C;
    let transaction = paired_indexed_write_status_transaction(continuation, first, second)?;
    let max_slot = continuation.first.retry.live_slots.iter().copied().max()?;
    let mut domains = vec![None; max_slot.checked_add(1)?];
    for &(slot, representation) in representations {
        *domains.get_mut(slot)? = Some(match representation {
            C::NumericI64 => ResumeLocalRepresentation::NumericI64,
            C::NumberF64Bits => ResumeLocalRepresentation::NumberF64Bits,
            C::BorrowedObjectBits => ResumeLocalRepresentation::BorrowedObjectBits,
        });
    }
    let retry = post_write_resume_contract(
        continuation.first.write_pc,
        &continuation.first.retry.live_slots,
        &domains,
    )?;
    indexed_write_retry_transport(
        continuation.first.write_pc,
        &retry,
        transaction.first.operand_representations,
    )
}

pub fn paired_indexed_write_second_retry_frame_base_transport(
    continuation: &PairedIndexedWriteContinuation,
    first: &IndexedWriteStatusTransaction,
    second: &IndexedWriteStatusTransaction,
    representations: &[(usize, IndexedWriteChangedSlotRepresentation)],
) -> Option<IndexedWriteRetryTransport> {
    use IndexedWriteChangedSlotRepresentation as C;
    let transaction = paired_indexed_write_status_transaction(continuation, first, second)?;
    let max_slot = continuation.second.retry.live_slots.iter().copied().max()?;
    let mut domains = vec![None; max_slot.checked_add(1)?];
    for &(slot, representation) in representations {
        *domains.get_mut(slot)? = Some(match representation {
            C::NumericI64 => ResumeLocalRepresentation::NumericI64,
            C::NumberF64Bits => ResumeLocalRepresentation::NumberF64Bits,
            C::BorrowedObjectBits => ResumeLocalRepresentation::BorrowedObjectBits,
        });
    }
    let retry = post_write_resume_contract(
        continuation.second.write_pc,
        &continuation.second.retry.live_slots,
        &domains,
    )?;
    indexed_write_retry_transport(
        continuation.second.write_pc,
        &retry,
        transaction.second.operand_representations,
    )
}

pub fn paired_indexed_write_second_completion_frame_base_contract(
    continuation: &PairedIndexedWriteContinuation,
    first: &IndexedWriteStatusTransaction,
    second: &IndexedWriteStatusTransaction,
    representations: &[(usize, IndexedWriteChangedSlotRepresentation)],
) -> Option<IndexedPostWriteResumeContract> {
    use IndexedWriteChangedSlotRepresentation as C;
    let transaction = paired_indexed_write_status_transaction(continuation, first, second)?;
    if !transaction.second.changed_slot_representations.is_empty() {
        return None;
    }
    let max_slot = continuation.second.live_slots.iter().copied().max()?;
    let mut domains = vec![None; max_slot.checked_add(1)?];
    for &(slot, representation) in representations {
        *domains.get_mut(slot)? = Some(match representation {
            C::NumericI64 => ResumeLocalRepresentation::NumericI64,
            C::NumberF64Bits => ResumeLocalRepresentation::NumberF64Bits,
            C::BorrowedObjectBits => ResumeLocalRepresentation::BorrowedObjectBits,
        });
    }
    post_write_resume_contract(
        continuation.second.resume_pc,
        &continuation.second.live_slots,
        &domains,
    )
}

#[derive(Clone, Debug)]
pub struct PairedIndexedWriteFrameBaseTransport {
    pub first_retry: IndexedWriteRetryTransport,
    pub second_retry: IndexedWriteRetryTransport,
    pub second_completion: IndexedPostWriteResumeContract,
}

#[derive(Clone, Debug)]
pub struct PairedIndexedWriteStatusPacket {
    pub first: IndexedWriteStatusTransaction,
    pub second: IndexedWriteStatusTransaction,
}

pub(super) fn paired_indexed_write_status_packet(
    continuation: &PairedIndexedWriteContinuation,
    representations: &[Option<ResumeLocalRepresentation>],
    first_capture: &IndexedWriteCapture,
    second_capture: &IndexedWriteCapture,
) -> Option<PairedIndexedWriteStatusPacket> {
    paired_indexed_write_status_packet_from_layouts(
        continuation,
        representations,
        first_capture.layout(),
        second_capture.layout(),
    )
}

pub(super) fn paired_indexed_write_status_packet_from_layouts(
    continuation: &PairedIndexedWriteContinuation,
    representations: &[Option<ResumeLocalRepresentation>],
    first_layout: IndexedWriteCaptureLayout,
    second_layout: IndexedWriteCaptureLayout,
) -> Option<PairedIndexedWriteStatusPacket> {
    let first = indexed_write_status_transaction_from_layout(
        &continuation.first,

        &[continuation.temporary_slot],
        representations,
        first_layout,
    )?;
    let second = indexed_write_status_transaction_from_layout(
        &continuation.second,
        &[],
        representations,
        second_layout,
    )?;
    paired_indexed_write_status_transaction(continuation, &first, &second)?;
    Some(PairedIndexedWriteStatusPacket { first, second })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairedIndexedWriteFrameBaseSiteIds {
    pub first_retry: usize,
    pub second_retry: usize,
    pub second_completion: usize,
}

impl PairedIndexedWriteFrameBaseSiteIds {

    pub fn reserve_from_base(base: usize) -> Option<Self> {
        Some(Self {
            first_retry: base,
            second_retry: base.checked_add(1)?,
            second_completion: base.checked_add(2)?,
        })
    }

    pub fn are_distinct(self) -> bool {
        self.first_retry != self.second_retry
            && self.first_retry != self.second_completion
            && self.second_retry != self.second_completion
    }
}

pub fn paired_indexed_write_transaction_preflight(
    selector: &PairedIndexedWriteStructuralSelector,
    status: &PairedIndexedWriteStatusTransaction,
    transport: &PairedIndexedWriteFrameBaseTransport,
    site_ids: PairedIndexedWriteFrameBaseSiteIds,
) -> bool {
    let contract = &selector.contract;
    let continuation = &selector.continuation;
    contract.temporary_slot as usize == continuation.temporary_slot
        && contract.first_write_pc == continuation.first.write_pc
        && contract.first_resume_pc == continuation.first.resume_pc
        && contract.second_write_pc == continuation.second.write_pc
        && contract.final_resume_pc == continuation.second.resume_pc
        && status.temporary_slot == continuation.temporary_slot
        && paired_indexed_write_status_transaction(continuation, &status.first, &status.second)
            .is_some()
        && site_ids.are_distinct()
        && usize::try_from(transport.first_retry.deopt_site().resume_pc).ok()
            == Some(contract.first_write_pc)
        && usize::try_from(transport.second_retry.deopt_site().resume_pc).ok()
            == Some(contract.second_write_pc)
        && usize::try_from(transport.second_completion.deopt_site.resume_pc).ok()
            == Some(contract.final_resume_pc)
}

pub fn paired_indexed_write_frame_base_transport(
    continuation: &PairedIndexedWriteContinuation,
    first: &IndexedWriteStatusTransaction,
    second: &IndexedWriteStatusTransaction,
    representations: &[(usize, IndexedWriteChangedSlotRepresentation)],
) -> Option<PairedIndexedWriteFrameBaseTransport> {

    let completion_representations = representations
        .iter()
        .copied()
        .filter(|(slot, _)| continuation.second.live_slots.contains(slot))
        .collect::<Vec<_>>();
    Some(PairedIndexedWriteFrameBaseTransport {
        first_retry: paired_indexed_write_first_retry_frame_base_transport(
            continuation,
            first,
            second,
            representations,
        )?,
        second_retry: paired_indexed_write_second_retry_frame_base_transport(
            continuation,
            first,
            second,
            representations,
        )?,
        second_completion: paired_indexed_write_second_completion_frame_base_contract(
            continuation,
            first,
            second,
            &completion_representations,
        )?,
    })
}

pub fn indexed_write_status_deopt_carrier(
    transaction: &IndexedWriteStatusTransaction,
) -> Option<IndexedWriteStatusDeoptCarrier> {
    use IndexedWriteChangedSlotRepresentation as C;
    use IndexedWriteOperandRepresentation as R;

    let completed_changed_slot = match transaction.changed_slot_representations.as_slice() {
        [] => None,
        [(changed_slot, representation @ (C::NumericI64 | C::NumberF64Bits))] => {
            Some((u16::try_from(*changed_slot).ok()?, *representation))
        }
        _ => return None,
    };
    let completed_locals = completed_changed_slot
        .map(|(interp_slot, _)| {
            vec![DeoptLiveLocal {
                interp_slot,
                jit_location: JitLocation::Register(3),
            }]
        })
        .unwrap_or_default();
    if !transaction.integer_key_admitted
        || transaction.operand_representations
            != [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits]
        || !transaction.miss_means_no_write
        || !transaction.ok_means_write_committed
        || !transaction
            .preservation
            .retry_preserved_slots
            .contains(&transaction.receiver_root_slot)
        || !transaction
            .preservation
            .completed_preserved_slots
            .contains(&transaction.receiver_root_slot)
    {
        return None;
    }
    let retry_resume_pc = u32::try_from(transaction.preservation.retry_resume_pc).ok()?;
    let completed_resume_pc = u32::try_from(transaction.preservation.resume_pc).ok()?;
    if retry_resume_pc >= completed_resume_pc {
        return None;
    }
    let operand_stack = vec![
        DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(0),
        },
        DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(1),
        },
        DeoptLiveLocal {
            interp_slot: 2,
            jit_location: JitLocation::Register(2),
        },
    ];
    Some(IndexedWriteStatusDeoptCarrier {
        retry: DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE,
            },
            resume_pc: retry_resume_pc,
            live_locals: Vec::new(),
            stack_depth: 3,
            stack_slots: operand_stack.clone(),
        },
        completed: DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
            },
            resume_pc: completed_resume_pc,
            live_locals: completed_locals,
            stack_depth: 3,
            stack_slots: operand_stack,
        },
        completed_changed_slot,
    })
}

pub(super) fn indexed_write_status_transaction(
    point: &PostWriteResumePoint,
    committed_local_slots: &[usize],
    representations: &[Option<ResumeLocalRepresentation>],
    capture: &IndexedWriteCapture,
) -> Option<IndexedWriteStatusTransaction> {
    indexed_write_status_transaction_from_layout(
        point,
        committed_local_slots,
        representations,
        capture.layout(),
    )
}

pub(super) fn indexed_write_status_transaction_from_layout(
    point: &PostWriteResumePoint,
    committed_local_slots: &[usize],
    representations: &[Option<ResumeLocalRepresentation>],
    layout: IndexedWriteCaptureLayout,
) -> Option<IndexedWriteStatusTransaction> {
    use IndexedWriteOperandRepresentation as R;

    let preservation = preserved_live_slot_contract(point, committed_local_slots)?;
    let operand_representations = layout.representations;
    let receiver_root_slot = layout.receiver_root_slot?;
    if operand_representations[0] != R::BorrowedObjectBits
        || matches!(operand_representations[1], R::BorrowedObjectBits)
        || matches!(operand_representations[2], R::BorrowedObjectBits)
    {
        return None;
    }
    if !preservation
        .retry_preserved_slots
        .contains(&receiver_root_slot)
        || !preservation
            .completed_preserved_slots
            .contains(&receiver_root_slot)
    {
        return None;
    }
    let changed_slot_representations = preservation
        .changed_slots
        .iter()
        .map(|slot| Some((*slot, representations.get(*slot).copied().flatten()?.into())))
        .collect::<Option<Vec<_>>>()?;
    Some(IndexedWriteStatusTransaction {
        preservation,
        operand_representations,
        changed_slot_representations,
        receiver_root_slot,

        integer_key_admitted: operand_representations[1] == R::NumericI64,
        miss_means_no_write: true,
        ok_means_write_committed: true,
    })
}

pub(super) fn indexed_write_resume_pair(
    point: &PostWriteResumePoint,
    representations: &[Option<ResumeLocalRepresentation>],
    capture: &IndexedWriteCapture,
    integer_key_admitted: bool,
) -> Option<IndexedWriteResumePair> {
    let retry_locals = post_write_resume_contract(
        point.retry.resume_pc,
        &point.retry.live_slots,
        representations,
    )?;
    Some(IndexedWriteResumePair {
        retry: indexed_write_retry_transport(
            point.write_pc,
            &retry_locals,
            capture.layout().representations,
        )?,
        completed: post_write_resume_contract(point.resume_pc, &point.live_slots, representations)?,
        strict: point.retry.strict,
        integer_key_admitted,
    })
}

#[cfg(test)]
mod tests {
    use super::super::indexed_write_capture::IndexedWriteCaptureLayout;
    use super::super::local_representation::ResumeLocalRepresentation;
    use super::{
        indexed_write_status_deopt_carrier, paired_indexed_write_first_retry_frame_base_transport,
        paired_indexed_write_frame_base_transport, paired_indexed_write_numeric_temp_domain_fact,
        paired_indexed_write_resume_contract, paired_indexed_write_resume_evidence,
        paired_indexed_write_second_completion_frame_base_contract,
        paired_indexed_write_second_retry_frame_base_transport,
        paired_indexed_write_status_lowering_contract,
        paired_indexed_write_status_packet_from_layouts, paired_indexed_write_status_transaction,
        paired_indexed_write_structural_selector, paired_indexed_write_transaction_preflight,
        IndexedWriteChangedSlotRepresentation, IndexedWriteStatusTransaction,
        PairedIndexedWriteFrameBaseSiteIds, PairedIndexedWriteNumericTempDomainFact,
    };
    use crate::continuation_roles::{
        paired_indexed_write_continuation, IndexedWriteOperand, IndexedWriteRetryPoint,
        PostWriteResumePoint, PreservedLiveSlotContract,
    };
    use crate::translator::{IndexedWriteOperandRepresentation, ParsedOp};

    #[test]
    fn paired_write_contract_requires_ordered_intermediate_and_final_resumes() {
        let contract = paired_indexed_write_resume_contract(1, 13, 14, 380, 382, 395, 397)
            .expect("the canonical paired reversal has two ordered commits");
        assert_eq!(contract.receiver_slot, 1);
        assert_eq!(contract.final_resume_pc, 397);
        assert!(paired_indexed_write_resume_contract(1, 13, 14, 380, 397, 395, 398).is_none());
    }

    #[test]
    fn paired_write_evidence_requires_same_receiver_empty_stack_reversal() {
        let parsed = vec![
            (337, ParsedOp::LoadLocal(13)),
            (340, ParsedOp::LoadLocal(12)),
            (343, ParsedOp::Lt),
            (344, ParsedOp::JumpIfFalse(414)),
            (349, ParsedOp::LoadLocal(1)),
            (352, ParsedOp::LoadLocal(13)),
            (355, ParsedOp::GetIndexOnObject),
            (356, ParsedOp::InitLocal(14)),
            (359, ParsedOp::LoadLocal(1)),
            (362, ParsedOp::LoadLocal(13)),
            (365, ParsedOp::LoadLocal(1)),
            (368, ParsedOp::LoadLocal(10)),
            (371, ParsedOp::LoadLocal(13)),
            (374, ParsedOp::Sub),
            (375, ParsedOp::GetIndexOnObject),
            (380, ParsedOp::SetIndexOnObject),
            (381, ParsedOp::Pop),
            (382, ParsedOp::LoadLocal(1)),
            (385, ParsedOp::LoadLocal(10)),
            (388, ParsedOp::LoadLocal(13)),
            (391, ParsedOp::Sub),
            (392, ParsedOp::LoadLocal(14)),
            (395, ParsedOp::SetIndexOnObject),
            (396, ParsedOp::Pop),
            (397, ParsedOp::LoadLocal(13)),
            (400, ParsedOp::ResetLocalCellNop),
            (401, ParsedOp::StoreLocal(13)),
            (
                406,
                ParsedOp::LocalUpdateNoResult {
                    slot: 13,
                    increment: true,
                },
            ),
            (409, ParsedOp::Jump(337)),
        ];
        assert_eq!(
            paired_indexed_write_resume_evidence(&parsed),
            paired_indexed_write_resume_contract(1, 13, 14, 380, 382, 395, 397),
        );
        assert_eq!(
            paired_indexed_write_numeric_temp_domain_fact(&parsed),
            Some(PairedIndexedWriteNumericTempDomainFact {
                temporary_slot: 14,
                numeric_read_pc: 355,
                first_write_pc: 380,
            }),
        );

        let mut second_receiver_differs = parsed;
        second_receiver_differs[17].1 = ParsedOp::LoadLocal(2);
        assert!(paired_indexed_write_resume_evidence(&second_receiver_differs).is_none());
    }

    #[test]
    fn paired_status_transaction_requires_first_f64_storeback_and_second_preservation() {
        use IndexedWriteChangedSlotRepresentation as C;
        use IndexedWriteOperandRepresentation as R;

        let operands = [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits];
        let first = PostWriteResumePoint {
            write_pc: 380,
            resume_pc: 382,
            live_slots: vec![1, 10, 13, 14],
            retry: IndexedWriteRetryPoint {
                resume_pc: 380,
                live_slots: vec![1, 10, 13, 14],
                operand_stack: [
                    IndexedWriteOperand::Receiver,
                    IndexedWriteOperand::Key,
                    IndexedWriteOperand::Value,
                ],
                strict: true,
            },
        };
        let second = PostWriteResumePoint {
            write_pc: 395,
            resume_pc: 397,
            live_slots: vec![1, 10, 13],
            retry: IndexedWriteRetryPoint {
                resume_pc: 395,
                live_slots: vec![1, 10, 13, 14],
                operand_stack: [
                    IndexedWriteOperand::Receiver,
                    IndexedWriteOperand::Key,
                    IndexedWriteOperand::Value,
                ],
                strict: true,
            },
        };
        let continuation = paired_indexed_write_continuation(
            &[first.clone(), second.clone()],
            380,
            382,
            395,
            397,
            14,
        )
        .expect("the pair carries the temporary into the second write");
        let transaction = |point: &PostWriteResumePoint,
                           changed_slot_representations: Vec<(usize, C)>,
                           retry_preserved_slots: Vec<usize>,
                           completed_preserved_slots: Vec<usize>| {
            IndexedWriteStatusTransaction {
                preservation: PreservedLiveSlotContract {
                    write_pc: point.write_pc,
                    retry_resume_pc: point.retry.resume_pc,
                    resume_pc: point.resume_pc,
                    changed_slots: changed_slot_representations
                        .iter()
                        .map(|(slot, _)| *slot)
                        .collect(),
                    retry_preserved_slots,
                    completed_preserved_slots,
                    strict: true,
                },
                operand_representations: operands,
                changed_slot_representations,
                receiver_root_slot: 1,
                integer_key_admitted: true,
                miss_means_no_write: true,
                ok_means_write_committed: true,
            }
        };
        let first_tx = transaction(
            &first,
            vec![(14, C::NumberF64Bits)],
            vec![1, 10, 13],
            vec![1, 10, 13],
        );
        let second_tx = transaction(&second, vec![], vec![1, 10, 13, 14], vec![1, 10, 13]);
        let first_carrier = indexed_write_status_deopt_carrier(&first_tx)
            .expect("the f64 temporary has a typed first-commit lane");
        assert_eq!(
            first_carrier.completed_changed_slot,
            Some((14, C::NumberF64Bits))
        );
        assert_eq!(first_carrier.completed.live_locals[0].interp_slot, 14);
        assert!(matches!(
            first_carrier.completed.live_locals[0].jit_location,
            crate::deopt::JitLocation::Register(3)
        ));
        assert_eq!(
            paired_indexed_write_status_transaction(&continuation, &first_tx, &second_tx)
                .expect("first write restores the f64 temporary; second preserves it")
                .temporary_slot,
            14
        );
        let packet = paired_indexed_write_status_packet_from_layouts(
            &continuation,
            &[
                None,
                Some(ResumeLocalRepresentation::BorrowedObjectBits),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(ResumeLocalRepresentation::NumericI64),
                None,
                None,
                Some(ResumeLocalRepresentation::NumericI64),
                Some(ResumeLocalRepresentation::NumberF64Bits),
            ],
            IndexedWriteCaptureLayout {
                representations: operands,
                receiver_root_slot: Some(1),
            },
            IndexedWriteCaptureLayout {
                representations: operands,
                receiver_root_slot: Some(1),
            },
        )
        .expect("paired packet is constructible without retaining SSA operands");
        assert_eq!(
            packet.first.changed_slot_representations,
            vec![(14, C::NumberF64Bits)]
        );
        assert!(packet.second.changed_slot_representations.is_empty());

        assert!(paired_indexed_write_status_lowering_contract(
            &continuation,
            &first_tx,
            &second_tx,
        )
        .is_none());
        let retry = paired_indexed_write_first_retry_frame_base_transport(
            &continuation,
            &first_tx,
            &second_tx,
            &[
                (1, C::BorrowedObjectBits),
                (10, C::NumericI64),
                (13, C::NumericI64),
                (14, C::NumberF64Bits),
            ],
        )
        .expect("frame-base retry carries the first write's live locals");
        assert_eq!(retry.deopt_site().live_locals.len(), 4);
        assert_eq!(retry.deopt_site().stack_slots.len(), 3);
        assert_eq!(retry.frame_plan().helper_name, "deopt_trip_with_frame_base");
        let second_retry = paired_indexed_write_second_retry_frame_base_transport(
            &continuation,
            &first_tx,
            &second_tx,
            &[
                (1, C::BorrowedObjectBits),
                (10, C::NumericI64),
                (13, C::NumericI64),
                (14, C::NumberF64Bits),
            ],
        )
        .expect("frame-base retry retains the first write temporary for write two");
        assert_eq!(second_retry.deopt_site().live_locals.len(), 4);
        assert_eq!(second_retry.deopt_site().stack_slots.len(), 3);
        let completion = paired_indexed_write_second_completion_frame_base_contract(
            &continuation,
            &first_tx,
            &second_tx,
            &[
                (1, C::BorrowedObjectBits),
                (10, C::NumericI64),
                (13, C::NumericI64),
            ],
        )
        .expect("terminal continuation has a complete frame-base local map");
        assert_eq!(completion.deopt_site.resume_pc, 397);
        assert!(completion.deopt_site.stack_depth == 0);
        let bundle = paired_indexed_write_frame_base_transport(
            &continuation,
            &first_tx,
            &second_tx,
            &[
                (1, C::BorrowedObjectBits),
                (10, C::NumericI64),
                (13, C::NumericI64),
                (14, C::NumberF64Bits),
            ],
        )
        .expect("the published bundle must contain both retries and terminal completion");
        assert_eq!(bundle.first_retry.deopt_site().resume_pc, 380);
        assert_eq!(bundle.second_retry.deopt_site().resume_pc, 395);
        assert_eq!(bundle.second_completion.deopt_site.resume_pc, 397);
        let selector = paired_indexed_write_structural_selector(
            &paired_indexed_write_resume_contract(1, 13, 14, 380, 382, 395, 397)
                .expect("the selector uses the same canonical source coordinates"),
            &[first.clone(), second.clone()],
        )
        .expect("the structural selector binds both commits to this transaction");
        let status = paired_indexed_write_status_transaction(&continuation, &first_tx, &second_tx)
            .expect("the status pair is bound to the canonical continuation");
        let site_ids = PairedIndexedWriteFrameBaseSiteIds {
            first_retry: 41,
            second_retry: 42,
            second_completion: 43,
        };
        assert!(paired_indexed_write_transaction_preflight(
            &selector, &status, &bundle, site_ids,
        ));
        let mut spliced_status = status.clone();
        spliced_status.temporary_slot = 15;
        assert!(!paired_indexed_write_transaction_preflight(
            &selector,
            &spliced_status,
            &bundle,
            site_ids,
        ));
        let mut spliced_selector = selector.clone();
        spliced_selector.continuation.second.resume_pc = 398;
        assert!(!paired_indexed_write_transaction_preflight(
            &spliced_selector,
            &status,
            &bundle,
            site_ids,
        ));
        assert!(!paired_indexed_write_transaction_preflight(
            &selector,
            &status,
            &bundle,
            PairedIndexedWriteFrameBaseSiteIds {
                first_retry: 41,
                second_retry: 41,
                second_completion: 43,
            },
        ));
        assert!(PairedIndexedWriteFrameBaseSiteIds {
            first_retry: 41,
            second_retry: 42,
            second_completion: 43,
        }
        .are_distinct());
        assert_eq!(
            PairedIndexedWriteFrameBaseSiteIds::reserve_from_base(41),
            Some(PairedIndexedWriteFrameBaseSiteIds {
                first_retry: 41,
                second_retry: 42,
                second_completion: 43,
            })
        );
        assert!(PairedIndexedWriteFrameBaseSiteIds::reserve_from_base(usize::MAX - 1).is_none());
        assert!(!PairedIndexedWriteFrameBaseSiteIds {
            first_retry: 41,
            second_retry: 41,
            second_completion: 43,
        }
        .are_distinct());

        let wrong_second = transaction(
            &second,
            vec![(14, C::NumberF64Bits)],
            vec![1, 10, 13],
            vec![1, 10, 13],
        );
        assert!(
            paired_indexed_write_status_transaction(&continuation, &first_tx, &wrong_second)
                .is_none()
        );
        assert!(paired_indexed_write_status_lowering_contract(
            &continuation,
            &first_tx,
            &wrong_second,
        )
        .is_none());
    }

    #[test]
    fn paired_continuation_bridge_refuses_any_coordinate_relocation() {
        let first = PostWriteResumePoint {
            write_pc: 380,
            resume_pc: 382,
            live_slots: vec![1, 10, 13, 14],
            retry: IndexedWriteRetryPoint {
                resume_pc: 380,
                live_slots: vec![1, 10, 13, 14],
                operand_stack: [
                    IndexedWriteOperand::Receiver,
                    IndexedWriteOperand::Key,
                    IndexedWriteOperand::Value,
                ],
                strict: true,
            },
        };
        let second = PostWriteResumePoint {
            write_pc: 395,
            resume_pc: 397,
            live_slots: vec![1, 10, 13],
            retry: IndexedWriteRetryPoint {
                resume_pc: 395,
                live_slots: vec![1, 10, 13, 14],
                operand_stack: [
                    IndexedWriteOperand::Receiver,
                    IndexedWriteOperand::Key,
                    IndexedWriteOperand::Value,
                ],
                strict: true,
            },
        };
        let contract = paired_indexed_write_resume_contract(1, 13, 14, 380, 382, 395, 397)
            .expect("ordered parser coordinates");
        let selector =
            paired_indexed_write_structural_selector(&contract, &[first.clone(), second.clone()])
                .expect("matching source points must form one selector");
        assert_eq!(selector.contract, contract);
        assert_eq!(selector.continuation.temporary_slot, 14);

        let relocated = paired_indexed_write_resume_contract(1, 13, 14, 80, 82, 95, 97)
            .expect("ordered but unrelated coordinates");
        assert!(paired_indexed_write_structural_selector(&relocated, &[first, second]).is_none());
    }
}
