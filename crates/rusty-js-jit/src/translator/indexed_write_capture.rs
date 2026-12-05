
use super::local_representation::{
    resume_local_representation, LocalDomain, ResumeLocalRepresentation,
};
use super::retry_transport::IndexedWriteOperandRepresentation as R;
use crate::continuation_roles::PairedIndexedWriteContinuation;
use cranelift_codegen::ir::Value;
use cranelift_frontend::FunctionBuilder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IndexedWriteCaptureLayout {
    pub(super) representations: [R; 3],

    pub(super) receiver_root_slot: Option<usize>,
}

#[derive(Clone)]
pub(super) struct IndexedWriteCapture {
    pub(super) values: [Value; 3],
    pub(super) layout: IndexedWriteCaptureLayout,
}

impl IndexedWriteCapture {
    pub(super) fn layout(&self) -> IndexedWriteCaptureLayout {
        self.layout
    }
}

pub(super) fn paired_indexed_write_source_layouts(
    continuation: &PairedIndexedWriteContinuation,
    receiver_slot: usize,
    induction_slot: usize,
    domains: &[LocalDomain],
) -> Option<(IndexedWriteCaptureLayout, IndexedWriteCaptureLayout)> {
    let domain = |slot: usize| domains.get(slot).copied();
    if !matches!(domain(receiver_slot), Some(LocalDomain::ObjectBits))
        || !matches!(domain(induction_slot), Some(LocalDomain::SafeI64))
        || !matches!(
            domain(continuation.temporary_slot),
            Some(LocalDomain::NumberF64 | LocalDomain::RawF64)
        )
        || receiver_slot == induction_slot
        || receiver_slot == continuation.temporary_slot
        || induction_slot == continuation.temporary_slot
    {
        return None;
    }
    let layout = IndexedWriteCaptureLayout {
        representations: [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits],
        receiver_root_slot: Some(receiver_slot),
    };
    Some((layout, layout))
}

pub(super) fn capture_indexed_write_operands(
    builder: &FunctionBuilder,
    original_values: [Value; 3],
    mut domains: [LocalDomain; 3],
    numeric_origin_proven: bool,
    receiver_root_slot: Option<usize>,
) -> Option<IndexedWriteCapture> {
    if !numeric_origin_proven {
        return None;
    }
    for domain in &mut domains[1..] {
        if *domain == LocalDomain::RawF64 {
            *domain = LocalDomain::NumberF64;
        }
    }
    let mut representations = [R::BorrowedObjectBits; 3];
    for (index, (value, domain)) in original_values.iter().zip(domains).enumerate() {
        representations[index] =
            match resume_local_representation(Some(domain), builder.func.dfg.value_type(*value))? {
                ResumeLocalRepresentation::BorrowedObjectBits if index == 0 => {
                    R::BorrowedObjectBits
                }
                ResumeLocalRepresentation::NumericI64 if index != 0 => R::NumericI64,
                ResumeLocalRepresentation::NumberF64Bits if index != 0 => R::NumberF64Bits,
                _ => return None,
            };
    }
    Some(IndexedWriteCapture {
        values: original_values,
        layout: IndexedWriteCaptureLayout {
            representations,
            receiver_root_slot,
        },
    })
}
