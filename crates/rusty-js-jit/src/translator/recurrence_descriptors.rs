use super::admission_sim::simulate_block_stack;
use super::admission_types::{Origin, ParsedOp};
use super::direct_call_facts::{
    DirectCallLeaf, GuardedCapturedDenseReadDescriptor, GuardedCapturedDenseReadIndex,
    GuardedCapturedIndexedLeafFact,
};
use super::object_rmw_contracts::{
    IndexedAdditiveClosureLoopDescriptor, MaskedInductionSumLoopDescriptor, OsrEntryRangeGuard,
    RecurrenceBodyDescriptor,
};

pub(super) fn recurrence_body_descriptors(
    parsed: &[(usize, ParsedOp)],
    guards: &[OsrEntryRangeGuard],
) -> Vec<RecurrenceBodyDescriptor> {
    guards
        .iter()
        .filter_map(|guard| {
            if !recurrence_delta_site_is_straight_line(parsed, guard.add_site_index) {
                return None;
            }
            if guard.positive_delta_slot.is_some() || guard.positive_delta_pre_increment {
                return None;
            }
            if guard.positive_delta_max_const.is_some() || guard.positive_unit_delta <= 0 {
                return None;
            }
            Some(RecurrenceBodyDescriptor {
                accumulator_slot: guard.accumulator_slot,
                induction_slot: guard.induction_slot,
                bound_slot: guard.bound_slot,
                bound_const: guard.bound_const,
                induction_step_const: guard.induction_step_const,
                add_site_index: guard.add_site_index,
                positive_delta_max_const: guard.positive_unit_delta,
                requires_i32_no_wrap: guard.requires_i32_no_wrap,
                body_exact: recurrence_body_is_exact(parsed, guard),
            })
        })
        .collect()
}

pub(super) fn guarded_captured_entry_vector_straight_body_candidate(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut guarded_leaf_calls = 0usize;
    let allowed = parsed.iter().all(|(_, op)| match op {
        ParsedOp::LoadLocal(_)
        | ParsedOp::PushI32(_)
        | ParsedOp::Lt
        | ParsedOp::JumpIfFalse(_)
        | ParsedOp::Dup
        | ParsedOp::BitAnd
        | ParsedOp::GetIndexOnObject
        | ParsedOp::Add
        | ParsedOp::StoreLocal(_)
        | ParsedOp::Pop
        | ParsedOp::Jump(_)
        | ParsedOp::ReturnUndef => true,
        ParsedOp::CallIndexedDirectLeaf1 { leaf, .. }
        | ParsedOp::CallDirectLeaf { leaf, .. }
        | ParsedOp::CallDirectLeafConstI32 { leaf, .. } => {
            guarded_leaf_calls += 1;
            matches!(
                leaf,
                DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                    | DirectCallLeaf::EntryValidatedCapturedArg0AddConst { .. }
            )
        }
        ParsedOp::CallIndexedDirectLeafSwitch1 {
            leaf_count, leaves, ..
        } => {
            guarded_leaf_calls += 1;
            let active = usize::from(*leaf_count);
            active > 0
                && active <= leaves.len()
                && leaves[..active].iter().all(|leaf| {
                    matches!(
                        leaf,
                        DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                            | DirectCallLeaf::EntryValidatedCapturedArg0AddConst { .. }
                    )
                })
        }
        _ => false,
    });
    allowed && guarded_leaf_calls == 1
}

pub(super) fn guarded_captured_round_robin_branch_body_candidate(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    fn guarded_call(op: &ParsedOp, callee_slot: u16) -> bool {
        matches!(
            op,
            ParsedOp::CallDirectLeaf {
                callee_slot: observed_slot,
                leaf: DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                    | DirectCallLeaf::EntryValidatedCapturedArg0AddConst { .. },
            } if *observed_slot == callee_slot
        )
    }

    fn branch_body(
        parsed: &[(usize, ParsedOp)],
        start: usize,
        accumulator_slot: u16,
        argument_slot: u16,
    ) -> Option<(usize, Option<usize>)> {
        let [(_, ParsedOp::LoadLocal(observed_acc)), (_, ParsedOp::LoadLocal(callee_slot)), (_, ParsedOp::LoadLocal(observed_arg)), (_, call), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(stored_acc)), (_, ParsedOp::Pop), ..] =
            parsed.get(start..)?
        else {
            return None;
        };
        if *observed_acc != accumulator_slot
            || *observed_arg != argument_slot
            || *stored_acc != accumulator_slot
            || !guarded_call(call, *callee_slot)
        {
            return None;
        }
        let next = start + 8;
        match parsed.get(next).map(|(_, op)| op) {
            Some(ParsedOp::Jump(target)) => Some((next + 1, Some(*target))),
            _ => Some((next, None)),
        }
    }

    let [(_, ParsedOp::LoadLocal(induction_slot)), (_, ParsedOp::PushI32(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_target)), (_, ParsedOp::LoadLocal(first_induction)), (_, ParsedOp::PushI32(_)), (_, ParsedOp::BitAnd), (_, ParsedOp::InitLocal(argument_slot)), (_, ParsedOp::LoadLocal(second_induction)), (_, ParsedOp::PushI32(_)), (_, ParsedOp::BitAnd), (_, ParsedOp::InitLocal(selector_slot)), ..] =
        parsed
    else {
        return false;
    };
    if first_induction != induction_slot || second_induction != induction_slot {
        return false;
    }

    let mut cursor = 12;
    let mut join_target = None;
    let mut accumulator_slot = None;
    for case in 0..3_i32 {
        let Some(
            [(_, ParsedOp::LoadLocal(observed_selector)), (_, ParsedOp::PushI32(value)), (_, ParsedOp::StrictEq), (_, ParsedOp::JumpIfFalse(next_target)), ..],
        ) = parsed.get(cursor..)
        else {
            return false;
        };
        if observed_selector != selector_slot || *value != case {
            return false;
        }
        let body_start = cursor + 4;
        let Some((next_cursor, body_join_target)) = branch_body(
            parsed,
            body_start,
            accumulator_slot.unwrap_or_else(|| match parsed.get(body_start) {
                Some((_, ParsedOp::LoadLocal(slot))) => *slot,
                _ => u16::MAX,
            }),
            *argument_slot,
        ) else {
            return false;
        };
        let Some((_, ParsedOp::LoadLocal(body_accumulator))) = parsed.get(body_start) else {
            return false;
        };
        if accumulator_slot
            .replace(*body_accumulator)
            .is_some_and(|slot| slot != *body_accumulator)
        {
            return false;
        }
        let Some(body_join_target) = body_join_target else {
            return false;
        };
        if join_target
            .replace(body_join_target)
            .is_some_and(|target| target != body_join_target)
        {
            return false;
        }
        let Some((next_pc, _)) = parsed.get(next_cursor) else {
            return false;
        };
        if *next_target != *next_pc {
            return false;
        }
        cursor = next_cursor;
    }

    let Some(accumulator_slot) = accumulator_slot else {
        return false;
    };
    let Some((after_default, default_join)) =
        branch_body(parsed, cursor, accumulator_slot, *argument_slot)
    else {
        return false;
    };
    if default_join.is_some() {
        return false;
    }
    let Some(join_target) = join_target else {
        return false;
    };
    let Some((join_pc, _)) = parsed.get(after_default) else {
        return false;
    };
    if join_target != *join_pc {
        return false;
    }
    let Some(
        [(_, ParsedOp::LoadLocal(observed_induction)), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(stored_induction)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_target)), (exit_pc, ParsedOp::ReturnUndef)],
    ) = parsed.get(after_default..)
    else {
        return false;
    };
    observed_induction == induction_slot
        && stored_induction == induction_slot
        && *backedge_target == parsed[0].0
        && *exit_target == *exit_pc
        && after_default + 8 == parsed.len()
}

pub(super) fn guarded_captured_entry_vector_read_receiver_slots(
    parsed: &[(usize, ParsedOp)],
) -> Option<Vec<u16>> {
    if !guarded_captured_entry_vector_straight_body_candidate(parsed) {
        return None;
    }

    let mut slots = Vec::new();
    for (index, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let stack = simulate_block_stack(&parsed[..index])?;
        let Origin::Local(slot) = *stack.get(stack.len().checked_sub(2)?)? else {
            return None;
        };
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    Some(slots)
}

pub(super) fn guarded_captured_dense_read_descriptors(
    parsed: &[(usize, ParsedOp)],
) -> Vec<GuardedCapturedDenseReadDescriptor> {
    if !guarded_captured_entry_vector_straight_body_candidate(parsed) {
        return Vec::new();
    }

    let mut descriptors = Vec::new();
    for (read_site_index, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..read_site_index]) else {
            return Vec::new();
        };
        let Some(Origin::Local(receiver_slot)) = stack.get(stack.len().saturating_sub(2)) else {
            return Vec::new();
        };
        let index = match parsed
            .get(read_site_index.wrapping_sub(1))
            .map(|(_, op)| op)
        {
            Some(ParsedOp::PushI32(value)) => GuardedCapturedDenseReadIndex::Constant(*value),
            Some(ParsedOp::BitAnd) => match (
                parsed
                    .get(read_site_index.wrapping_sub(3))
                    .map(|(_, op)| op),
                parsed
                    .get(read_site_index.wrapping_sub(2))
                    .map(|(_, op)| op),
            ) {
                (Some(ParsedOp::LoadLocal(slot)), Some(ParsedOp::PushI32(mask))) => {
                    GuardedCapturedDenseReadIndex::MaskedLocal {
                        slot: *slot,
                        mask: *mask,
                    }
                }
                _ => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        descriptors.push(GuardedCapturedDenseReadDescriptor {
            read_site_index,
            receiver_slot: *receiver_slot,
            index,
        });
    }
    (!descriptors.is_empty())
        .then_some(descriptors)
        .unwrap_or_default()
}

pub(super) fn guarded_captured_indexed_leaf_facts(
    parsed: &[(usize, ParsedOp)],
) -> Vec<GuardedCapturedIndexedLeafFact> {
    if !guarded_captured_entry_vector_straight_body_candidate(parsed) {
        return Vec::new();
    }
    parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::CallIndexedDirectLeaf1 {
                receiver_slot,
                leaf: leaf @ DirectCallLeaf::GuardedCapturedArg0AddConst { .. },
            } => Some(GuardedCapturedIndexedLeafFact {
                receiver_slot: *receiver_slot,
                leaves: vec![*leaf],
            }),
            ParsedOp::CallIndexedDirectLeafSwitch1 {
                receiver_slot,
                leaf_count,
                leaves,
                ..
            } if usize::from(*leaf_count) > 0
                && usize::from(*leaf_count) <= leaves.len()
                && leaves[..usize::from(*leaf_count)].iter().all(|leaf| {
                    matches!(leaf, DirectCallLeaf::GuardedCapturedArg0AddConst { .. })
                }) =>
            {
                Some(GuardedCapturedIndexedLeafFact {
                    receiver_slot: *receiver_slot,
                    leaves: leaves[..usize::from(*leaf_count)].to_vec(),
                })
            }
            _ => None,
        })
        .collect()
}

fn recurrence_body_is_exact(parsed: &[(usize, ParsedOp)], guard: &OsrEntryRangeGuard) -> bool {
    if parsed.is_empty() {
        return false;
    }
    match parsed.get(guard.add_site_index).map(|(_, op)| op) {
        Some(ParsedOp::Add) => {}
        Some(
            ParsedOp::CallDirectLeaf { leaf, .. } | ParsedOp::CallDirectLeafConstI32 { leaf, .. },
        ) if matches!(leaf, DirectCallLeaf::Arg0AddConst(_)) => {}
        _ => return false,
    }
    let mut exits = 0usize;
    let mut backedges = 0usize;
    let mut acc_stores = 0usize;
    let mut ind_stores = 0usize;
    for (index, (_, op)) in parsed.iter().enumerate() {
        match op {
            ParsedOp::LoadLocal(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::Lt
            | ParsedOp::Add
            | ParsedOp::BitOr
            | ParsedOp::ToNumeric
            | ParsedOp::Inc
            | ParsedOp::Dup
            | ParsedOp::Pop
            | ParsedOp::ReturnUndef => {}
            ParsedOp::CallDirectLeaf { .. } | ParsedOp::CallDirectLeafConstI32 { .. }
                if index == guard.add_site_index => {}
            ParsedOp::JumpIfFalse(_) => exits += 1,
            ParsedOp::Jump(_) => backedges += 1,
            ParsedOp::StoreLocal(slot) if *slot == guard.accumulator_slot => acc_stores += 1,
            ParsedOp::StoreLocal(slot) if *slot == guard.induction_slot => ind_stores += 1,
            ParsedOp::StoreLocal(_) => {}
            _ => return false,
        }
    }
    exits == 1 && backedges == 1 && acc_stores == 1 && ind_stores == 1
}

fn recurrence_delta_site_is_straight_line(
    parsed: &[(usize, ParsedOp)],
    add_site_index: usize,
) -> bool {
    let branch_count_before_delta = parsed
        .iter()
        .take(add_site_index)
        .filter(|(_, op)| matches!(op, ParsedOp::JumpIfTrue(_) | ParsedOp::JumpIfFalse(_)))
        .count();
    branch_count_before_delta <= 1
}

pub(super) fn indexed_additive_closure_loop_descriptors(
    parsed: &[(usize, ParsedOp)],
) -> Vec<IndexedAdditiveClosureLoopDescriptor> {
    let (
        ind0,
        bound,
        exit_pc,
        acc0,
        _receiver,
        ind2,
        arg_mask,
        leaf_mask,
        leaf_constants,
        acc1,
        ind3,
        step,
        ind4,
        backedge_pc,
        return_pc,
    ) = match parsed {
        [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(receiver)), (_, ParsedOp::Dup), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(leaf_mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(arg_mask)), (_, ParsedOp::BitAnd), (
            _,
            ParsedOp::CallIndexedDirectLeafSwitch1 {
                receiver_slot,
                index_mask: _,
                index_slot,
                leaf_count,
                leaves,
            },
        ), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind3)), (_, ParsedOp::PushI32(step)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind4)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)]
            if *ind0 == *ind1 && *receiver == *receiver_slot && *index_slot == Some(*ind0) =>
        {
            let leaf_count = usize::from(*leaf_count);
            if leaf_count == 0 || leaf_count > leaves.len() || !leaf_count.is_power_of_two() {
                return Vec::new();
            }
            if *leaf_mask as usize != leaf_count - 1 {
                return Vec::new();
            }
            let mut leaf_constants = Vec::with_capacity(leaf_count);
            for leaf in &leaves[..leaf_count] {
                let DirectCallLeaf::Arg0AddConst(n) = *leaf else {
                    return Vec::new();
                };
                if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64
                {
                    return Vec::new();
                }
                leaf_constants.push(n as i64);
            }
            (
                *ind0,
                *bound,
                *exit_pc,
                *acc0,
                *receiver,
                *ind2,
                *arg_mask,
                *leaf_mask,
                leaf_constants,
                *acc1,
                *ind3,
                *step,
                *ind4,
                *backedge_pc,
                *return_pc,
            )
        }
        [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(receiver)), (_, ParsedOp::Dup), (_, ParsedOp::PushI32(0)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(arg_mask)), (_, ParsedOp::BitAnd), (
            _,
            ParsedOp::CallIndexedDirectLeaf1 {
                receiver_slot,
                leaf,
            },
        ), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind3)), (_, ParsedOp::PushI32(step)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind4)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)]
            if *receiver == *receiver_slot =>
        {
            let DirectCallLeaf::Arg0AddConst(n) = *leaf else {
                return Vec::new();
            };
            if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
                return Vec::new();
            }
            (
                *ind0,
                *bound,
                *exit_pc,
                *acc0,
                *receiver,
                *ind2,
                *arg_mask,
                0,
                vec![n as i64],
                *acc1,
                *ind3,
                *step,
                *ind4,
                *backedge_pc,
                *return_pc,
            )
        }
        [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(callee_slot)), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(arg_mask)), (_, ParsedOp::BitAnd), (
            _,
            ParsedOp::CallDirectLeaf {
                callee_slot: call_callee_slot,
                leaf,
            },
        ), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind3)), (_, ParsedOp::PushI32(step)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind4)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)]
            if *callee_slot == *call_callee_slot =>
        {
            let DirectCallLeaf::Arg0AddConst(n) = *leaf else {
                return Vec::new();
            };
            if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
                return Vec::new();
            }
            (
                *ind0,
                *bound,
                *exit_pc,
                *acc0,
                *callee_slot,
                *ind2,
                *arg_mask,
                0,
                vec![n as i64],
                *acc1,
                *ind3,
                *step,
                *ind4,
                *backedge_pc,
                *return_pc,
            )
        }
        _ => return Vec::new(),
    };
    if ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || acc0 != acc1
        || leaf_mask < 0
        || arg_mask < 0
        || step != 1
        || backedge_pc != parsed[0].0
        || exit_pc != return_pc
        || bound <= 0
    {
        return Vec::new();
    }
    vec![IndexedAdditiveClosureLoopDescriptor {
        accumulator_slot: acc0,
        induction_slot: ind0,
        bound_const: i64::from(bound),
        induction_step_const: i64::from(step),
        arg_mask_const: i64::from(arg_mask),
        leaf_mask_const: i64::from(leaf_mask),
        leaf_constants,
    }]
}

pub(super) fn masked_induction_sum_loop_descriptors(
    parsed: &[(usize, ParsedOp)],
    stable_object_return_nonnull_factory_slots: &std::collections::HashSet<u16>,
) -> Vec<MaskedInductionSumLoopDescriptor> {
    let (
        ind0,
        bound,
        exit_pc,
        callee_slot,
        call_ind,
        call_mask,
        temp_slot,
        acc0,
        sum_ind,
        sum_mask,
        acc1,
        null_slot,
        null_exit_pc,
        dead_acc0,
        dead_acc1,
        ind1,
        step,
        ind2,
        backedge_pc,
        return_pc,
    ) = match parsed {
        [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(sum_ind)), (_, ParsedOp::PushI32(sum_mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(step)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind2)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] => {
            (
                *ind0,
                *bound,
                *exit_pc,
                0,
                *ind0,
                *sum_mask,
                0,
                *acc0,
                *sum_ind,
                *sum_mask,
                *acc1,
                0,
                *return_pc,
                *acc0,
                *acc1,
                *ind1,
                *step,
                *ind2,
                *backedge_pc,
                *return_pc,
            )
        }
        [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (
            _,
            ParsedOp::StableObjectUpvaluePreload {
                local_slot: preload_slot,
                ..
            }
            | ParsedOp::StableCalleePreload {
                local_slot: preload_slot,
                ..
            },
        ), (_, ParsedOp::LoadLocal(callee_slot)), (_, ParsedOp::LoadLocal(call_ind)), (_, ParsedOp::PushI32(call_mask)), (_, ParsedOp::BitAnd), (
            _,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: call_callee_slot,
            },
        ), (_, ParsedOp::InitLocal(temp_slot)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(sum_ind)), (_, ParsedOp::PushI32(sum_mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(null_slot)), (_, ParsedOp::PushNull), (_, ParsedOp::StrictEq), (_, ParsedOp::JumpIfFalse(null_exit_pc)), (_, ParsedOp::LoadLocal(dead_acc0)), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(dead_acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(step)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind2)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)]
            if *callee_slot == *call_callee_slot && *callee_slot == *preload_slot =>
        {
            (
                *ind0,
                *bound,
                *exit_pc,
                *callee_slot,
                *call_ind,
                *call_mask,
                *temp_slot,
                *acc0,
                *sum_ind,
                *sum_mask,
                *acc1,
                *null_slot,
                *null_exit_pc,
                *dead_acc0,
                *dead_acc1,
                *ind1,
                *step,
                *ind2,
                *backedge_pc,
                *return_pc,
            )
        }
        _ => return Vec::new(),
    };
    if ind0 != call_ind
        || ind0 != sum_ind
        || ind0 != ind1
        || ind0 != ind2
        || acc0 != acc1
        || acc0 != dead_acc0
        || acc0 != dead_acc1
        || temp_slot != null_slot
        || call_mask < 0
        || sum_mask < 0
        || step != 1
        || backedge_pc != parsed[0].0
        || exit_pc != return_pc
        || (parsed.len() != 20 && null_exit_pc != parsed[29].0)
        || bound <= 0
        || (parsed.len() != 20
            && !stable_object_return_nonnull_factory_slots.contains(&callee_slot))
    {
        return Vec::new();
    }
    vec![MaskedInductionSumLoopDescriptor {
        accumulator_slot: acc0,
        induction_slot: ind0,
        bound_const: i64::from(bound),
        induction_step_const: i64::from(step),
        mask_const: i64::from(sum_mask),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closure_factory_alloc_only_parsed_body() -> Vec<(usize, ParsedOp)> {
        vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::PushI32(3_000_000)),
            (8, ParsedOp::Lt),
            (9, ParsedOp::JumpIfFalse(98)),
            (
                14,
                ParsedOp::StableCalleePreload {
                    upvalue_slot: 0,
                    local_slot: 3,
                },
            ),
            (20, ParsedOp::LoadLocal(3)),
            (23, ParsedOp::LoadLocal(1)),
            (26, ParsedOp::PushI32(15)),
            (31, ParsedOp::BitAnd),
            (
                32,
                ParsedOp::CallDirect {
                    arity: 1,
                    callee_slot: 3,
                },
            ),
            (34, ParsedOp::InitLocal(2)),
            (37, ParsedOp::LoadLocal(0)),
            (40, ParsedOp::LoadLocal(1)),
            (43, ParsedOp::PushI32(255)),
            (48, ParsedOp::BitAnd),
            (49, ParsedOp::Add),
            (50, ParsedOp::Dup),
            (51, ParsedOp::StoreLocal(0)),
            (54, ParsedOp::Pop),
            (55, ParsedOp::LoadLocal(2)),
            (58, ParsedOp::PushNull),
            (59, ParsedOp::StrictEq),
            (60, ParsedOp::JumpIfFalse(79)),
            (65, ParsedOp::LoadLocal(0)),
            (68, ParsedOp::PushI32(1)),
            (73, ParsedOp::Add),
            (74, ParsedOp::Dup),
            (75, ParsedOp::StoreLocal(0)),
            (78, ParsedOp::Pop),
            (79, ParsedOp::LoadLocal(1)),
            (82, ParsedOp::PushI32(1)),
            (87, ParsedOp::Add),
            (88, ParsedOp::Dup),
            (89, ParsedOp::StoreLocal(1)),
            (92, ParsedOp::Pop),
            (93, ParsedOp::Jump(0)),
            (98, ParsedOp::ReturnUndef),
        ]
    }

    #[test]
    fn masked_induction_sum_descriptor_admits_plain_numeric_sum_shape() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::PushI32(12_000_000)),
            (8, ParsedOp::Lt),
            (9, ParsedOp::JumpIfFalse(51)),
            (14, ParsedOp::LoadLocal(0)),
            (17, ParsedOp::LoadLocal(1)),
            (20, ParsedOp::PushI32(255)),
            (25, ParsedOp::BitAnd),
            (26, ParsedOp::Add),
            (27, ParsedOp::Dup),
            (28, ParsedOp::StoreLocal(0)),
            (31, ParsedOp::Pop),
            (32, ParsedOp::LoadLocal(1)),
            (35, ParsedOp::PushI32(1)),
            (40, ParsedOp::Add),
            (41, ParsedOp::Dup),
            (42, ParsedOp::StoreLocal(1)),
            (45, ParsedOp::Pop),
            (46, ParsedOp::Jump(0)),
            (51, ParsedOp::ReturnUndef),
        ];
        let stable_nonnull_factory_slots = std::collections::HashSet::new();

        let descriptors =
            masked_induction_sum_loop_descriptors(&parsed, &stable_nonnull_factory_slots);

        assert_eq!(
            descriptors,
            vec![MaskedInductionSumLoopDescriptor {
                accumulator_slot: 0,
                induction_slot: 1,
                bound_const: 12_000_000,
                induction_step_const: 1,
                mask_const: 255,
            }]
        );
    }

    #[test]
    fn masked_induction_sum_descriptor_admits_closure_factory_alloc_only_shape_with_nonnull_proof()
    {
        let parsed = closure_factory_alloc_only_parsed_body();
        let stable_nonnull_factory_slots = std::collections::HashSet::from([3]);

        let descriptors =
            masked_induction_sum_loop_descriptors(&parsed, &stable_nonnull_factory_slots);

        assert_eq!(descriptors.len(), 1);
        let descriptor = &descriptors[0];
        assert_eq!(descriptor.accumulator_slot, 0);
        assert_eq!(descriptor.induction_slot, 1);
        assert_eq!(descriptor.bound_const, 3_000_000);
        assert_eq!(descriptor.induction_step_const, 1);
        assert_eq!(descriptor.mask_const, 255);
    }

    #[test]
    fn masked_induction_sum_descriptor_requires_nonnull_factory_proof() {
        let parsed = closure_factory_alloc_only_parsed_body();
        let stable_nonnull_factory_slots = std::collections::HashSet::new();

        let descriptors =
            masked_induction_sum_loop_descriptors(&parsed, &stable_nonnull_factory_slots);

        assert!(descriptors.is_empty());
    }
}
