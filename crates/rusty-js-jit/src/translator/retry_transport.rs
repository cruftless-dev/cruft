
use super::{
    CwcSuffixExpressionPayloadSlot, CwcSuffixFrameBaseDeoptPlan, IndexedPostWriteResumeContract,
};
use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};
use cranelift_codegen::ir::{
    types::{F64, I64},
    FuncRef, Value,
};
use cranelift_frontend::{FunctionBuilder, Variable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedWriteOperandRepresentation {
    BorrowedObjectBits,
    NumericI64,
    NumberF64Bits,
}

#[derive(Clone, Debug)]
pub struct IndexedWriteRetryTransport {
    site: DeoptSite,
    plan: CwcSuffixFrameBaseDeoptPlan,
    operands: [IndexedWriteOperandRepresentation; 3],
    object_locals: Vec<u16>,
}

impl IndexedWriteRetryTransport {
    pub fn deopt_site(&self) -> &DeoptSite {
        &self.site
    }
    pub fn frame_plan(&self) -> &CwcSuffixFrameBaseDeoptPlan {
        &self.plan
    }
    pub fn operand_representations(&self) -> &[IndexedWriteOperandRepresentation; 3] {
        &self.operands
    }
    pub fn object_local_slots(&self) -> &[u16] {
        &self.object_locals
    }
}

pub fn indexed_write_retry_transport(
    write_pc: usize,
    locals: &IndexedPostWriteResumeContract,
    operands: [IndexedWriteOperandRepresentation; 3],
) -> Option<IndexedWriteRetryTransport> {
    use IndexedWriteOperandRepresentation as R;
    if operands[0] != R::BorrowedObjectBits
        || operands[1..].iter().any(|r| *r == R::BorrowedObjectBits)
    {
        return None;
    }
    let resume_pc = u32::try_from(write_pc).ok()?;
    if locals.object_local_slots.iter().any(|slot| {
        !locals.deopt_site.live_local_slots.contains(slot)
            || locals.deopt_site.f64_bitcast_local_slots.contains(slot)
    }) || locals
        .object_local_slots
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != locals.object_local_slots.len()
    {
        return None;
    }
    let mut plan = super::post_write_transport::typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(&locals.deopt_site)?;
    let mut stack_slots = Vec::new();
    for (slot, representation) in operands.iter().enumerate() {

        let offset = plan
            .memory_payload_local_slots
            .len()
            .checked_add(slot)?
            .checked_mul(8)?;
        let offset = i32::try_from(offset).ok()?;
        offset.checked_add(8)?;
        plan.expression_payload_slots
            .push(CwcSuffixExpressionPayloadSlot {
                interp_slot: slot as u16,
                source_local_slot: u16::MAX,
                stack_slot_offset: offset,

                source_site_index: usize::MAX,
                capture_before_site_index: usize::MAX,
                f64_bitcast: *representation == R::NumberF64Bits,
            });
        stack_slots.push(DeoptLiveLocal {
            interp_slot: slot as u16,
            jit_location: JitLocation::StackSlot(offset),
        });
    }
    Some(IndexedWriteRetryTransport {
        site: DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE,
            },
            resume_pc,
            live_locals: locals.deopt_site.deopt_live_local_table.clone(),
            stack_depth: 3,
            stack_slots,
        },
        plan,
        operands,
        object_locals: locals.object_local_slots.clone(),
    })
}

pub(super) fn emit_indexed_write_retry_trip(
    builder: &mut FunctionBuilder,
    transport: &IndexedWriteRetryTransport,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
    original_operands: [Value; 3],
) -> Result<Value, String> {
    for (value, representation) in original_operands.iter().zip(transport.operands) {
        let expected = match representation {
            IndexedWriteOperandRepresentation::NumberF64Bits => F64,
            _ => I64,
        };
        if builder.func.dfg.value_type(*value) != expected {
            return Err("indexed-write retry operand representation/type mismatch".into());
        }
    }
    for local in &transport.site.live_locals {
        let variable = local_vars
            .get(local.interp_slot as usize)
            .ok_or("indexed-write retry local outside frame")?;
        let value = builder.use_var(*variable);
        let expected = if transport
            .plan
            .f64_bitcast_local_slots
            .contains(&local.interp_slot)
        {
            F64
        } else {
            I64
        };
        if builder.func.dfg.value_type(value) != expected {
            return Err("indexed-write retry local representation/type mismatch".into());
        }
    }
    let operands = original_operands
        .into_iter()
        .enumerate()
        .map(|(slot, value)| (slot as u16, value))
        .collect::<Vec<_>>();
    super::post_write_transport::emit_cwc_suffix_frame_base_expression_deopt_trip(
        builder,
        &transport.plan,
        trip_ref,
        site_id,
        local_vars,
        &operands,
    )
}
