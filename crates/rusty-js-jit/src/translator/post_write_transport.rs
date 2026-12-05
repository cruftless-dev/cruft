
use super::{CwcSuffixFrameBaseDeoptPlan, IndexedPostWriteDeoptSiteCandidate};
use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::{
    FuncRef, InstBuilder, MemFlags, StackSlotData, StackSlotKind, Value as ClValue,
};
use cranelift_frontend::{FunctionBuilder, Variable};

pub(super) fn typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(
    candidate: &IndexedPostWriteDeoptSiteCandidate,
) -> Option<CwcSuffixFrameBaseDeoptPlan> {
    let capacity = crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY;
    let fixed_capacity = crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY;
    let live = &candidate.live_local_slots;
    let overflow: Vec<_> = live.iter().skip(fixed_capacity).copied().collect();
    let memory: Vec<_> = live.iter().skip(capacity).copied().collect();
    let table: Vec<_> = live
        .iter()
        .enumerate()
        .map(|(index, slot)| crate::deopt::DeoptLiveLocal {
            interp_slot: *slot,
            jit_location: if index < capacity {
                crate::deopt::JitLocation::Register(index as u8)
            } else {
                crate::deopt::JitLocation::StackSlot(((index - capacity) * 8) as i32)
            },
        })
        .collect();

    if candidate.stack_depth != 0
        || !candidate.expression_stack_value_discarded
        || candidate.fixed_register_arg_capacity as usize != fixed_capacity
        || candidate.call_frame_register_capacity as usize != capacity
        || live.contains(&u16::MAX)
        || live.iter().collect::<std::collections::BTreeSet<_>>().len() != live.len()
        || candidate.argument_register_slots != *live
        || candidate.overflow_local_slots != overflow
        || candidate.requires_spill_payload != !overflow.is_empty()
        || candidate.memory_payload_local_slots != memory
        || candidate.requires_memory_payload != !memory.is_empty()
        || candidate.deopt_live_local_table != table
        || candidate
            .f64_bitcast_local_slots
            .iter()
            .any(|slot| !live.contains(slot))
        || candidate
            .f64_bitcast_local_slots
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != candidate.f64_bitcast_local_slots.len()
    {
        return None;
    }
    let mut register_local_slots = candidate
        .live_local_slots
        .iter()
        .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
        .copied()
        .collect::<Vec<_>>();
    while register_local_slots.len() < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        register_local_slots.push(u16::MAX);
    }
    Some(CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots,
        memory_payload_local_slots: memory,
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: candidate.f64_bitcast_local_slots.clone(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    })
}

pub(super) fn deopt_payload_i64(builder: &mut FunctionBuilder, value: ClValue) -> ClValue {
    match builder.func.dfg.value_type(value) {
        I64 => value,
        F64 => builder.ins().fcvt_to_sint_sat(I64, value),
        ty if ty.bits() < 64 => builder.ins().sextend(I64, value),
        _ => value,
    }
}

pub(super) fn deopt_payload_f64_bits(builder: &mut FunctionBuilder, value: ClValue) -> ClValue {
    match builder.func.dfg.value_type(value) {
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        I64 => value,
        ty if ty.bits() < 64 => builder.ins().sextend(I64, value),
        _ => value,
    }
}

fn frame_base_deopt_payload(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    local_slot: u16,
    value: ClValue,
) -> ClValue {
    if plan.f64_bitcast_local_slots.contains(&local_slot)
        || builder.func.dfg.value_type(value) == F64
    {
        deopt_payload_f64_bits(builder, value)
    } else {
        deopt_payload_i64(builder, value)
    }
}

pub(super) fn emit_cwc_suffix_frame_base_deopt_trip(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
) -> Result<ClValue, String> {
    if plan.helper_arg_count != 10 {
        return Err(format!(
            "CWC frame-base deopt helper arity must be 10, got {}",
            plan.helper_arg_count
        ));
    }
    if plan.frame_base_arg_index != 9 {
        return Err(format!(
            "CWC frame-base arg index must be 9, got {}",
            plan.frame_base_arg_index
        ));
    }
    if plan.frame_slot_size_bytes != 8 {
        return Err(format!(
            "CWC frame slot size must be 8, got {}",
            plan.frame_slot_size_bytes
        ));
    }
    if plan.register_local_slots.len() != crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        return Err(format!(
            "CWC register payload must carry {} locals, got {}",
            crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY,
            plan.register_local_slots.len()
        ));
    }
    if !plan.expression_payload_slots.is_empty() {
        return Err(
            "CWC expression payload lanes require expression-aware deopt emission".to_string(),
        );
    }
    let spill_size = ((usize::from(plan.frame_prefix_slots)
        + plan.memory_payload_local_slots.len())
        * usize::from(plan.frame_slot_size_bytes)) as u32;
    let spill_slot = if spill_size > 0 {
        Some(builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            spill_size,
            3,
        )))
    } else {
        None
    };
    if let Some(slot) = spill_slot {
        for (i, local_slot) in plan.memory_payload_local_slots.iter().copied().enumerate() {
            let local = local_vars
                .get(local_slot as usize)
                .ok_or_else(|| format!("CWC memory payload local {local_slot} out of range"))?;
            let raw = builder.use_var(*local);
            let value = frame_base_deopt_payload(builder, plan, local_slot, raw);
            let offset = (i * usize::from(plan.frame_slot_size_bytes)) as i32;
            builder.ins().stack_store(value, slot, offset);
        }
    }
    let mut args = Vec::with_capacity(plan.helper_arg_count as usize);
    args.push(builder.ins().iconst(I64, site_id));
    for local_slot in &plan.register_local_slots {
        if *local_slot == u16::MAX {
            args.push(builder.ins().iconst(I64, 0));
            continue;
        }
        let local = local_vars
            .get(*local_slot as usize)
            .ok_or_else(|| format!("CWC register payload local {local_slot} out of range"))?;
        let raw = builder.use_var(*local);
        let value = frame_base_deopt_payload(builder, plan, *local_slot, raw);
        args.push(value);
    }
    let frame_base = if let Some(slot) = spill_slot {
        builder.ins().stack_addr(I64, slot, 0)
    } else {
        builder.ins().iconst(I64, 0)
    };
    args.push(frame_base);
    let call = builder.ins().call(trip_ref, &args);
    Ok(builder.inst_results(call)[0])
}

pub(super) fn emit_cwc_suffix_frame_base_expression_deopt_trip(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
    expression_payload_values: &[(u16, ClValue)],
) -> Result<ClValue, String> {
    if plan.expression_payload_slots.is_empty() {
        return emit_cwc_suffix_frame_base_deopt_trip(builder, plan, trip_ref, site_id, local_vars);
    }
    if plan.helper_arg_count != 10 {
        return Err(format!(
            "CWC expression frame-base helper arity must be 10, got {}",
            plan.helper_arg_count
        ));
    }
    if plan.frame_base_arg_index != 9 {
        return Err(format!(
            "CWC expression frame-base arg index must be 9, got {}",
            plan.frame_base_arg_index
        ));
    }
    if plan.frame_slot_size_bytes != 8 {
        return Err(format!(
            "CWC expression frame slot size must be 8, got {}",
            plan.frame_slot_size_bytes
        ));
    }
    if plan.register_local_slots.len() != crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        return Err(format!(
            "CWC expression register payload must carry {} locals, got {}",
            crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY,
            plan.register_local_slots.len()
        ));
    }

    let local_payload_bytes =
        plan.memory_payload_local_slots.len() * usize::from(plan.frame_slot_size_bytes);
    let expression_payload_bytes = plan
        .expression_payload_slots
        .iter()
        .map(|payload| {
            usize::try_from(payload.stack_slot_offset.max(0)).unwrap_or(0)
                + usize::from(plan.frame_slot_size_bytes)
        })
        .max()
        .unwrap_or(0);
    let spill_size = local_payload_bytes.max(expression_payload_bytes) as u32;
    if spill_size == 0 {
        return Err("CWC expression payload requires a nonzero spill frame".to_string());
    }
    let spill_slot = builder.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        spill_size,
        3,
    ));

    for (i, local_slot) in plan.memory_payload_local_slots.iter().copied().enumerate() {
        let local = local_vars.get(local_slot as usize).ok_or_else(|| {
            format!("CWC expression memory payload local {local_slot} out of range")
        })?;
        let raw = builder.use_var(*local);
        let value = frame_base_deopt_payload(builder, plan, local_slot, raw);
        let offset = (i * usize::from(plan.frame_slot_size_bytes)) as i32;
        builder.ins().stack_store(value, spill_slot, offset);
    }

    for payload in &plan.expression_payload_slots {
        let (_, raw) = expression_payload_values
            .iter()
            .find(|(interp_slot, _)| *interp_slot == payload.interp_slot)
            .copied()
            .ok_or_else(|| {
                format!(
                    "CWC expression payload for local {} missing",
                    payload.interp_slot
                )
            })?;
        let value = if payload.f64_bitcast {
            deopt_payload_f64_bits(builder, raw)
        } else {
            deopt_payload_i64(builder, raw)
        };
        builder
            .ins()
            .stack_store(value, spill_slot, payload.stack_slot_offset);
    }

    let mut args = Vec::with_capacity(plan.helper_arg_count as usize);
    args.push(builder.ins().iconst(I64, site_id));
    for local_slot in &plan.register_local_slots {
        if *local_slot == u16::MAX {
            args.push(builder.ins().iconst(I64, 0));
            continue;
        }
        let local = local_vars.get(*local_slot as usize).ok_or_else(|| {
            format!("CWC expression register payload local {local_slot} out of range")
        })?;
        let raw = builder.use_var(*local);
        let value = frame_base_deopt_payload(builder, plan, *local_slot, raw);
        args.push(value);
    }
    args.push(builder.ins().stack_addr(I64, spill_slot, 0));

    let call = builder.ins().call(trip_ref, &args);
    Ok(builder.inst_results(call)[0])
}
