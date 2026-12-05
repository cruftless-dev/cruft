
use super::ObjectFieldRmwDeoptDomainMap;

#[derive(Clone, Copy)]
pub(super) enum PayloadDomain {
    ObjectBits,
    SafeI64,
    F64Bits,
    Unsupported,
}

pub(super) fn describe(
    site: &crate::deopt::DeoptSite,
    locals: &[PayloadDomain],
    stack: &[PayloadDomain],
) -> Option<ObjectFieldRmwDeoptDomainMap> {
    use crate::deopt::JitLocation;
    if !matches!(
        site.reason,
        crate::deopt::DeoptReason::SideEffectCallError { .. }
            | crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL
            }
    ) || usize::from(site.stack_depth) != stack.len()
        || site.stack_slots.len() != stack.len()
        || site
            .stack_slots
            .iter()
            .enumerate()
            .any(|(i, slot)| usize::from(slot.interp_slot) != i)
    {
        return None;
    }
    let mut registers = Vec::new();
    for live in site.live_locals.iter().chain(&site.stack_slots) {
        let JitLocation::Register(reg) = live.jit_location else {
            return None;
        };
        if usize::from(reg) >= crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
            || registers.contains(&reg)
        {
            return None;
        }
        registers.push(reg);
    }
    let mut map = ObjectFieldRmwDeoptDomainMap {
        resume_pc: site.resume_pc,
        object_local_slots: vec![],
        numeric_local_slots: vec![],
        f64_bits_local_slots: vec![],
        owned_string_local_slots: vec![],
        materialized_local_slots: vec![],
        object_stack_indices: vec![],
        f64_bits_stack_indices: vec![],
        owned_string_stack_indices: vec![],
        ready_for_mixed_domain_frame_snapshot: true,
    };
    for live in &site.live_locals {
        let slot = live.interp_slot;
        if map.materialized_local_slots.contains(&slot) {
            return None;
        }
        match locals.get(usize::from(slot))? {
            PayloadDomain::ObjectBits => map.object_local_slots.push(slot),
            PayloadDomain::SafeI64 => map.numeric_local_slots.push(slot),
            PayloadDomain::F64Bits => map.f64_bits_local_slots.push(slot),

            _ => return None,
        }
        map.materialized_local_slots.push(slot);
    }
    for (i, domain) in stack.iter().enumerate() {
        let index = u8::try_from(i).ok()?;
        match domain {
            PayloadDomain::ObjectBits => map.object_stack_indices.push(index),
            PayloadDomain::F64Bits => map.f64_bits_stack_indices.push(index),
            PayloadDomain::SafeI64 => {}
            _ => return None,
        }
    }
    Some(map)
}
