
use super::IndexedPostWriteDeoptSiteCandidate;
use cranelift_codegen::ir::{
    types::{F64, I64},
    Type,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalDomain {
    RawF64,
    ObjectBits,
    ObjectOrNullBits,
    Null,
    Undefined,
    SafeI64,
    BooleanI64,
    NumberF64,
    OwnedStringResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResumeLocalRepresentation {
    NumericI64,
    NumberF64Bits,
    BorrowedObjectBits,
}

pub(super) fn resume_local_representation(
    domain: Option<LocalDomain>,
    actual_type: Type,
) -> Option<ResumeLocalRepresentation> {
    match (domain?, actual_type) {
        (LocalDomain::SafeI64, I64) => Some(ResumeLocalRepresentation::NumericI64),
        (LocalDomain::NumberF64, F64) => Some(ResumeLocalRepresentation::NumberF64Bits),
        (LocalDomain::ObjectBits, I64) => Some(ResumeLocalRepresentation::BorrowedObjectBits),

        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedPostWriteResumeContract {
    pub deopt_site: IndexedPostWriteDeoptSiteCandidate,
    pub object_local_slots: Vec<u16>,
}

pub(super) fn post_write_resume_contract(
    resume_pc: usize,
    live_slots: &[usize],
    representations: &[Option<ResumeLocalRepresentation>],
) -> Option<IndexedPostWriteResumeContract> {
    let resume_pc = u32::try_from(resume_pc).ok()?;
    let fixed = crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY;
    let capacity = crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY;
    let mut live = Vec::with_capacity(live_slots.len());
    let mut floats = Vec::new();
    let mut objects = Vec::new();
    for &slot in live_slots {
        let encoded = u16::try_from(slot).ok()?;
        if encoded == u16::MAX || live.contains(&encoded) {
            return None;
        }
        match representations.get(slot).copied().flatten()? {
            ResumeLocalRepresentation::NumberF64Bits => floats.push(encoded),
            ResumeLocalRepresentation::BorrowedObjectBits => objects.push(encoded),
            ResumeLocalRepresentation::NumericI64 => {}
        }
        live.push(encoded);
    }
    let table = live
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            Some(crate::deopt::DeoptLiveLocal {
                interp_slot: *slot,
                jit_location: if index < capacity {
                    crate::deopt::JitLocation::Register(u8::try_from(index).ok()?)
                } else {
                    crate::deopt::JitLocation::StackSlot(
                        i32::try_from((index - capacity) * 8).ok()?,
                    )
                },
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let candidate = IndexedPostWriteDeoptSiteCandidate {
        resume_pc,
        argument_register_slots: live.clone(),
        f64_bitcast_local_slots: floats,
        expression_stack_value_discarded: true,
        fixed_register_arg_capacity: u8::try_from(fixed).ok()?,
        overflow_local_slots: live.iter().skip(fixed).copied().collect(),
        requires_spill_payload: live.len() > fixed,
        call_frame_register_capacity: u8::try_from(capacity).ok()?,
        memory_payload_local_slots: live.iter().skip(capacity).copied().collect(),
        requires_memory_payload: live.len() > capacity,
        deopt_live_local_table: table,
        live_local_slots: live,
        stack_depth: 0,
    };
    super::post_write_transport::typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(&candidate)?;
    Some(IndexedPostWriteResumeContract {
        deopt_site: candidate,
        object_local_slots: objects,
    })
}
