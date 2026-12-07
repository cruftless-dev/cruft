use super::admission_sim::simulate_expr_stack;
use super::admission_types::{Origin, ParsedOp};
use super::TypedArrayKindSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TypedArrayNestedReductionStorebackShape {
    pub(super) receiver_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) outer_induction_slot: u16,
    pub(super) inner_induction_slot: u16,
    pub(super) inner_tmp_pre_inc_slot: u16,
    pub(super) inner_tmp_post_inc_slot: u16,
    pub(super) outer_tmp_pre_inc_slot: u16,
    pub(super) outer_tmp_post_inc_slot: u16,
    pub(super) accumulator_only_storeback: bool,
}

pub(super) fn typed_array_nested_reduction_storeback_shape(
    parsed: &[(usize, ParsedOp)],
    payload_slots: &[usize],
    storeback_slots: &[usize],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Option<TypedArrayNestedReductionStorebackShape> {
    if parsed.len() != 42 {
        return None;
    }
    let [(outer_loop_pc, ParsedOp::LoadLocal(outer0)), (_, ParsedOp::LoadLocal(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(outer_exit_pc)), (_, ParsedOp::PushI32(zero)), (_, ParsedOp::InitLocal(inner0)), (inner_loop_pc, ParsedOp::LoadLocal(inner1)), (_, ParsedOp::LoadLocal(receiver0)), (_, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(inner_exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(receiver1)), (_, ParsedOp::LoadLocal(inner2)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(inner3)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(inner_tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(inner_tmp_post_inc)), (_, ParsedOp::LoadLocal(inner_tmp_post_inc_load)), (_, ParsedOp::StoreLocal(inner4)), (_, ParsedOp::LoadLocal(inner_tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(inner_backedge_pc)), (inner_exit_target_pc, ParsedOp::LoadLocal(outer1)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(outer_tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(outer_tmp_post_inc)), (_, ParsedOp::LoadLocal(outer_tmp_post_inc_load)), (_, ParsedOp::StoreLocal(outer2)), (_, ParsedOp::LoadLocal(outer_tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(outer_backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *zero != 0
        || outer0 != outer1
        || outer0 != outer2
        || inner0 != inner1
        || inner0 != inner2
        || inner0 != inner3
        || inner0 != inner4
        || receiver0 != receiver1
        || acc0 != acc1
        || inner_tmp_pre_inc != inner_tmp_pre_inc_load
        || inner_tmp_post_inc != inner_tmp_post_inc_load
        || outer_tmp_pre_inc != outer_tmp_pre_inc_load
        || outer_tmp_post_inc != outer_tmp_post_inc_load
        || *outer_loop_pc != *outer_backedge_pc
        || *inner_loop_pc != *inner_backedge_pc
        || outer_exit_pc != return_pc
        || inner_exit_pc != inner_exit_target_pc
    {
        return None;
    }
    if !typed_array_kind_specs
        .iter()
        .any(|spec| spec.receiver_slot == *receiver0)
    {
        return None;
    }
    let receiver_usize = usize::from(*receiver0);
    let acc_usize = usize::from(*acc0);
    let outer_usize = usize::from(*outer0);
    let inner_usize = usize::from(*inner0);
    for required in [receiver_usize, acc_usize, outer_usize, inner_usize] {
        if !payload_slots.contains(&required) {
            return None;
        }
    }
    let accumulator_only_storeback = storeback_slots == [acc_usize];
    if !accumulator_only_storeback && storeback_slots != [acc_usize, outer_usize, inner_usize] {
        return None;
    }
    Some(TypedArrayNestedReductionStorebackShape {
        receiver_slot: *receiver0,
        bound_slot: *bound,
        accumulator_slot: *acc0,
        outer_induction_slot: *outer0,
        inner_induction_slot: *inner0,
        inner_tmp_pre_inc_slot: *inner_tmp_pre_inc,
        inner_tmp_post_inc_slot: *inner_tmp_post_inc,
        outer_tmp_pre_inc_slot: *outer_tmp_pre_inc,
        outer_tmp_post_inc_slot: *outer_tmp_post_inc,
        accumulator_only_storeback,
    })
}

pub(super) fn typed_array_write_only_setindex_osr_ready(
    parsed: &[(usize, ParsedOp)],
    payload_slots: &[usize],
    storeback_slots: &[usize],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> bool {
    let Some(shape) = typed_array_nested_reduction_storeback_shape(
        parsed,
        payload_slots,
        storeback_slots,
        typed_array_kind_specs,
    ) else {
        return false;
    };
    shape.accumulator_only_storeback
        && typed_array_kind_specs
            .iter()
            .any(|spec| spec.receiver_slot == shape.receiver_slot && spec.kind == 4)
}

pub(super) fn typed_array_void_completion_setindex_osr_ready(
    parsed: &[(usize, ParsedOp)],
    payload_slots: &[usize],
    storeback_slots: &[usize],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> bool {
    if storeback_slots != [] || typed_array_kind_specs.len() != 1 {
        return false;
    }
    let receiver_slot = typed_array_kind_specs[0].receiver_slot;
    if typed_array_kind_specs[0].kind != 6 || payload_slots.len() != 2 {
        return false;
    }
    if !payload_slots.contains(&usize::from(receiver_slot))
        || parsed
            .iter()
            .filter(|(_, op)| matches!(op, ParsedOp::SetIndexOnObject))
            .count()
            != 1
    {
        return false;
    }

    let Some(setindex_index) = parsed
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::SetIndexOnObject))
    else {
        return false;
    };
    let Some(stack) = simulate_expr_stack(&parsed[..setindex_index]) else {
        return false;
    };
    if stack.len() < 3 {
        return false;
    }
    let receiver = &stack[stack.len() - 3];
    let index = &stack[stack.len() - 2];
    let value = &stack[stack.len() - 1];
    matches!(receiver.origin, Origin::Local(slot) if slot == receiver_slot)
        && matches!(index.origin, Origin::Local(slot) if payload_slots.contains(&usize::from(slot)))
        && !value.locals.is_empty()
}

pub(super) fn typed_array_byte_xor_setindex_storeback_shape_probe(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> bool {
    let uint8_receiver_slots = typed_array_kind_specs
        .iter()
        .filter_map(|spec| (spec.kind == 6).then_some(spec.receiver_slot))
        .collect::<Vec<_>>();
    if uint8_receiver_slots.is_empty() {
        return false;
    }

    let mut setindex_sites = 0usize;
    for (site_index, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::SetIndexOnObject) {
            continue;
        }
        setindex_sites += 1;
        let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
            return false;
        };
        if stack.len() < 3 {
            return false;
        }
        let receiver = &stack[stack.len() - 3];
        let index = &stack[stack.len() - 2];
        let value = &stack[stack.len() - 1];
        let Origin::Local(receiver_slot) = receiver.origin else {
            return false;
        };
        if !uint8_receiver_slots.contains(&receiver_slot) {
            return false;
        }
        if index.locals.is_empty() {
            return false;
        }
        if value.masked_index_guard_op_sites.is_empty() {
            return false;
        }
        if !value
            .locals
            .iter()
            .any(|slot| uint8_receiver_slots.contains(slot))
        {
            return false;
        }
    }
    setindex_sites > 0
}

pub(super) fn write_only_setindex_constant_overwrite_osr_ready(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut setindex_sites = 0usize;
    for (site_index, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::SetIndexOnObject) {
            continue;
        }
        setindex_sites += 1;
        let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
            return false;
        };
        if stack.len() < 3 {
            return false;
        }
        let receiver = &stack[stack.len() - 3];
        let index = &stack[stack.len() - 2];
        let value = &stack[stack.len() - 1];
        if !matches!(receiver.origin, Origin::Local(_)) {
            return false;
        }
        if !matches!(index.const_i32, Some(idx) if idx >= 0) {
            return false;
        }
        if !value.integer_rooted && value.const_number.is_none() && value.locals.is_empty() {
            return false;
        }
    }
    setindex_sites > 0
}
