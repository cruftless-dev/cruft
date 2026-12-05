use super::admission_sim::{simulate_block_stack, simulate_expr_stack};
use super::admission_types::{Origin, ParsedOp};
use super::direct_call_facts::{
    DirectCallLeaf, OsrScalarReturnContract, OsrScalarStorebackContract,
};
use super::direct_call_leaf_const_i32_result;
use super::object_rmw_contracts::{
    IndexedAdditiveClosureLoopDescriptor, MaskedInductionSumLoopDescriptor, OsrEntryRangeGuard,
    PackedReadAccumulatorRangeGuard, RecurrenceBodyDescriptor,
};
use super::recurrence_descriptors::{
    indexed_additive_closure_loop_descriptors, masked_induction_sum_loop_descriptors,
    recurrence_body_descriptors,
};
use super::{env_flag_enabled_by_default, env_flag_truthy};

pub(super) struct OsrRangeDescriptorMetadata {
    pub(super) osr_entry_range_guards: Vec<OsrEntryRangeGuard>,
    pub(super) recurrence_body_descriptors: Vec<RecurrenceBodyDescriptor>,
    pub(super) indexed_additive_closure_loop_descriptors: Vec<IndexedAdditiveClosureLoopDescriptor>,
    pub(super) masked_induction_sum_loop_descriptors: Vec<MaskedInductionSumLoopDescriptor>,
    pub(super) packed_read_accumulator_range_guards: Vec<PackedReadAccumulatorRangeGuard>,
    pub(super) scalar_i64_contract: bool,
    pub(super) range_guard_i64_consumption: bool,
    pub(super) range_guard_safe_i64_add_sites: std::collections::HashSet<usize>,
    pub(super) typed_i64_range_guard_safe_i64_add_sites: std::collections::HashSet<usize>,
    pub(super) range_guard_direct_leaf_sites: std::collections::HashSet<usize>,
    pub(super) range_guard_i64_accumulator_slots: std::collections::HashSet<u16>,
}

pub(super) fn osr_range_descriptor_metadata(
    parsed: &[(usize, ParsedOp)],
    osr_mode: bool,
    mixed_domain_osr: bool,
    typed_i64: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    stable_callee_object_return_nonnull_guard_factory_slots: &std::collections::HashSet<u16>,
) -> OsrRangeDescriptorMetadata {
    let osr_entry_range_guards = if (osr_mode
        || (mixed_domain_osr && env_flag_truthy("CRUFT_LEJIT_ENTRY_MDOA")))
        && env_flag_enabled_by_default("CRUFT_LEJIT_OSR_ENTRY_RANGE_GUARDS")
    {
        osr_entry_range_guards(parsed)
    } else {
        Vec::new()
    };
    let recurrence_body_descriptors = if osr_mode
        && env_flag_enabled_by_default("CRUFT_LEJIT_RECURRENCE_BODY_DESCRIPTOR")
        && !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::PushNull))
    {
        recurrence_body_descriptors(parsed, &osr_entry_range_guards)
    } else {
        Vec::new()
    };
    let indexed_additive_closure_loop_descriptors = if osr_mode
        && env_flag_enabled_by_default("CRUFT_LEJIT_INDEXED_ADDITIVE_CLOSURE_CLOSED_FORM")
    {
        indexed_additive_closure_loop_descriptors(parsed)
    } else {
        Vec::new()
    };
    let masked_induction_sum_loop_descriptors = if osr_mode
        && env_flag_enabled_by_default("CRUFT_LEJIT_MASKED_INDUCTION_SUM_CLOSED_FORM")
    {
        masked_induction_sum_loop_descriptors(
            parsed,
            stable_callee_object_return_nonnull_guard_factory_slots,
        )
    } else {
        Vec::new()
    };
    let packed_read_accumulator_range_guards = if osr_mode
        && mixed_domain_osr
        && env_flag_enabled_by_default("CRUFT_LEJIT_PACKED_READ_ACC_RANGE")
    {
        packed_read_accumulator_range_guards(parsed)
    } else {
        Vec::new()
    };
    let scalar_i64_contract = scalar_return_contract
        .is_some_and(|contract| !contract.i64_payload_slots.is_empty())
        || scalar_storeback_contract.is_some_and(|contract| !contract.i64_payload_slots.is_empty());
    let range_guard_i64_consumption = (mixed_domain_osr || scalar_i64_contract)
        && env_flag_enabled_by_default("CRUFT_LEJIT_OSR_RANGE_I64_CONSUME");

    let i64_consumable_guards: Vec<&OsrEntryRangeGuard> = osr_entry_range_guards
        .iter()
        .filter(|guard| accumulator_stores_only_at_delta_site(parsed, guard))
        .collect();
    let range_guard_safe_i64_add_sites = if range_guard_i64_consumption {
        i64_consumable_guards
            .iter()
            .copied()
            .filter_map(range_guard_safe_i64_add_site)
            .collect()
    } else {
        std::collections::HashSet::new()
    };
    let typed_i64_range_guard_safe_i64_add_sites = if typed_i64
        && osr_mode
        && env_flag_enabled_by_default("CRUFT_LEJIT_TI64_RANGE_GUARD_ELISION")
    {
        osr_entry_range_guards
            .iter()
            .filter_map(range_guard_safe_i64_add_site)
            .collect()
    } else {
        std::collections::HashSet::new()
    };
    let i64_consumable_guard_values: Vec<OsrEntryRangeGuard> = i64_consumable_guards
        .iter()
        .map(|guard| (*guard).clone())
        .collect();
    let range_guard_direct_leaf_sites = if range_guard_i64_consumption {
        range_guard_direct_leaf_sites(parsed, &i64_consumable_guard_values)
    } else {
        std::collections::HashSet::new()
    };
    let range_guard_i64_accumulator_slots = if range_guard_i64_consumption {
        i64_consumable_guards
            .iter()
            .copied()
            .filter_map(|guard| {
                let bounded_literal_delta =
                    guard.positive_delta_max_const.is_some() && guard.positive_delta_slot.is_none();
                let unit_direct_delta = guard.positive_unit_delta == 1
                    && guard.positive_delta_max_const.is_none()
                    && guard.positive_delta_slot.is_none();
                if bounded_literal_delta || unit_direct_delta {
                    Some(guard.accumulator_slot)
                } else {
                    None
                }
            })
            .collect()
    } else {
        std::collections::HashSet::new()
    };
    OsrRangeDescriptorMetadata {
        osr_entry_range_guards,
        recurrence_body_descriptors,
        indexed_additive_closure_loop_descriptors,
        masked_induction_sum_loop_descriptors,
        packed_read_accumulator_range_guards,
        scalar_i64_contract,
        range_guard_i64_consumption,
        range_guard_safe_i64_add_sites,
        typed_i64_range_guard_safe_i64_add_sites,
        range_guard_direct_leaf_sites,
        range_guard_i64_accumulator_slots,
    }
}

pub(super) fn accumulator_stores_only_at_delta_site(
    parsed: &[(usize, ParsedOp)],
    guard: &OsrEntryRangeGuard,
) -> bool {
    let acc = guard.accumulator_slot;
    let delta_store = (guard.add_site_index + 1..=guard.add_site_index + 2).find(|idx| {
        matches!(
            parsed.get(*idx).map(|(_, op)| op),
            Some(ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) if *slot == acc
        )
    });
    let Some(delta_store) = delta_store else {
        return false;
    };
    parsed.iter().enumerate().all(|(idx, (_, op))| match op {
        ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == acc => {
            idx == delta_store
        }
        _ => true,
    })
}

fn range_guard_safe_i64_add_site(guard: &OsrEntryRangeGuard) -> Option<usize> {
    let bounded_literal_delta =
        guard.positive_delta_max_const.is_some() && guard.positive_delta_slot.is_none();
    let guarded_positive_delta_slot = guard.positive_delta_slot.is_some()
        && guard.positive_unit_delta == 0
        && guard.positive_delta_max_const.is_none();
    let unit_direct_delta = guard.positive_unit_delta == 1
        && guard.positive_delta_max_const.is_none()
        && guard.positive_delta_slot.is_none();
    if bounded_literal_delta || guarded_positive_delta_slot || unit_direct_delta {
        Some(guard.add_site_index)
    } else {
        None
    }
}

fn range_guard_direct_leaf_sites(
    parsed: &[(usize, ParsedOp)],
    osr_entry_range_guards: &[OsrEntryRangeGuard],
) -> std::collections::HashSet<usize> {
    let mut sites = std::collections::HashSet::new();
    for guard in osr_entry_range_guards {
        if guard.positive_unit_delta == 1
            && guard.positive_delta_max_const.is_none()
            && guard.positive_delta_slot.is_none()
        {
            sites.insert(guard.add_site_index);
            continue;
        }
        if guard.positive_delta_max_const.is_some() && guard.positive_delta_slot.is_none() {
            if let Some(site) = guard.add_site_index.checked_sub(1).filter(|site| {
                matches!(
                    parsed.get(*site).map(|(_, op)| op),
                    Some(ParsedOp::CallDirectLeaf { .. } | ParsedOp::CallDirectLeafConstI32 { .. },)
                )
            }) {
                sites.insert(site);
            }
        }
    }
    sites
}

pub(super) fn osr_entry_range_guards(parsed: &[(usize, ParsedOp)]) -> Vec<OsrEntryRangeGuard> {
    let mut out = Vec::new();
    for loop_start in lt_loop_bound_starts(parsed) {
        let Some((induction_slot, bound_slot, bound_const)) = lt_loop_bound_at(parsed, loop_start)
        else {
            continue;
        };
        let Some(induction_step_const) =
            positive_literal_induction_update_from(parsed, loop_start, induction_slot)
        else {
            continue;
        };

        for idx in (loop_start + 1)..parsed.len().saturating_sub(2) {
            let ParsedOp::CallDirectLeaf {
                leaf: DirectCallLeaf::Arg0AddConst(delta),
                ..
            } = parsed[idx].1
            else {
                continue;
            };
            if delta != 1.0 {
                continue;
            }
            let ParsedOp::LoadLocal(accumulator_slot) = parsed[idx - 1].1 else {
                continue;
            };
            if !matches!(parsed[idx + 1].1, ParsedOp::Dup) {
                continue;
            }
            if !matches!(parsed[idx + 2].1, ParsedOp::StoreLocal(slot) if slot == accumulator_slot)
            {
                continue;
            }
            out.push(OsrEntryRangeGuard {
                accumulator_slot,
                induction_slot,
                bound_slot,
                bound_const,
                induction_step_const,
                add_site_index: idx,
                positive_unit_delta: 1,
                positive_delta_max_const: None,
                positive_delta_slot: None,
                positive_delta_pre_increment: false,
                requires_i32_no_wrap: false,
            });
        }

        for idx in (loop_start + 1)..parsed.len().saturating_sub(2) {
            if !matches!(parsed[idx].1, ParsedOp::Add | ParsedOp::AddI64) {
                continue;
            }
            if let Some((accumulator_slot, positive_delta_slot)) =
                transient_add_local_plus_induction(parsed, idx, induction_slot)
            {
                out.push(OsrEntryRangeGuard {
                    accumulator_slot,
                    induction_slot,
                    bound_slot,
                    bound_const,
                    induction_step_const,
                    add_site_index: idx,
                    positive_unit_delta: 0,
                    positive_delta_max_const: None,
                    positive_delta_slot: Some(positive_delta_slot),
                    positive_delta_pre_increment: false,
                    requires_i32_no_wrap: false,
                });
                continue;
            }
            if let Some(ParsedOp::LoadLocal(accumulator_slot)) = idx
                .checked_sub(2)
                .and_then(|pre_idx| parsed.get(pre_idx))
                .map(|(_, op)| *op)
            {
                if let ParsedOp::PushI32(delta) = parsed[idx - 1].1 {
                    if accumulator_slot != induction_slot
                        && delta > 0
                        && matches!(parsed[idx + 1].1, ParsedOp::Dup)
                        && matches!(parsed[idx + 2].1, ParsedOp::StoreLocal(slot) if slot == accumulator_slot)
                    {
                        out.push(OsrEntryRangeGuard {
                            accumulator_slot,
                            induction_slot,
                            bound_slot,
                            bound_const,
                            induction_step_const,
                            add_site_index: idx,
                            positive_unit_delta: if delta == 1 { 1 } else { 0 },
                            positive_delta_max_const: if delta == 1 {
                                None
                            } else {
                                Some(i64::from(delta))
                            },
                            positive_delta_slot: None,
                            positive_delta_pre_increment: false,
                            requires_i32_no_wrap: false,
                        });
                        continue;
                    }
                }
            }
            if let Some(ParsedOp::PushI32(delta)) = idx
                .checked_sub(2)
                .and_then(|pre_idx| parsed.get(pre_idx))
                .map(|(_, op)| *op)
            {
                if let ParsedOp::LoadLocal(accumulator_slot) = parsed[idx - 1].1 {
                    if accumulator_slot != induction_slot
                        && delta > 0
                        && matches!(parsed[idx + 1].1, ParsedOp::Dup)
                        && matches!(parsed[idx + 2].1, ParsedOp::StoreLocal(slot) if slot == accumulator_slot)
                    {
                        out.push(OsrEntryRangeGuard {
                            accumulator_slot,
                            induction_slot,
                            bound_slot,
                            bound_const,
                            induction_step_const,
                            add_site_index: idx,
                            positive_unit_delta: if delta == 1 { 1 } else { 0 },
                            positive_delta_max_const: if delta == 1 {
                                None
                            } else {
                                Some(i64::from(delta))
                            },
                            positive_delta_slot: None,
                            positive_delta_pre_increment: false,
                            requires_i32_no_wrap: false,
                        });
                        continue;
                    }
                }
            }
            let Some((accumulator_slot, max_delta, requires_i32_no_wrap)) =
                bounded_const_direct_leaf_delta(parsed, idx)
                    .or_else(|| bounded_direct_leaf_delta(parsed, idx))
                    .or_else(|| bounded_masked_delta(parsed, idx))
            else {
                continue;
            };
            out.push(OsrEntryRangeGuard {
                accumulator_slot,
                induction_slot,
                bound_slot,
                bound_const,
                induction_step_const,
                add_site_index: idx,
                positive_unit_delta: 0,
                positive_delta_max_const: Some(max_delta),
                positive_delta_slot: None,
                positive_delta_pre_increment: false,
                requires_i32_no_wrap,
            });
        }
    }
    out.sort_by_key(|guard| guard.add_site_index);
    out.dedup();
    out
}

fn transient_add_local_plus_induction(
    parsed: &[(usize, ParsedOp)],
    add_idx: usize,
    induction_slot: u16,
) -> Option<(u16, u16)> {
    if matches!(
        parsed.get(add_idx + 1).map(|(_, op)| op),
        Some(ParsedOp::Dup)
    ) && matches!(
        parsed.get(add_idx + 2).map(|(_, op)| op),
        Some(ParsedOp::StoreLocal(_))
    ) {
        return None;
    }
    let expr_stack = simulate_expr_stack(&parsed[..add_idx])?;
    if expr_stack.len() < 2 {
        return None;
    }
    let lhs = &expr_stack[expr_stack.len() - 2];
    let rhs = &expr_stack[expr_stack.len() - 1];
    let lhs_slot = match lhs.origin {
        Origin::Local(slot) => slot,
        _ => return None,
    };
    let rhs_slot = match rhs.origin {
        Origin::Local(slot) => slot,
        _ => return None,
    };
    if lhs_slot == induction_slot && rhs_slot != induction_slot {
        return Some((rhs_slot, lhs_slot));
    }
    if rhs_slot == induction_slot && lhs_slot != induction_slot {
        return Some((lhs_slot, rhs_slot));
    }
    None
}

pub(super) fn packed_read_accumulator_range_guards(
    parsed: &[(usize, ParsedOp)],
) -> Vec<PackedReadAccumulatorRangeGuard> {
    let Some((induction_slot, bound_const)) = literal_lt_loop_bound(parsed) else {
        return Vec::new();
    };
    if !has_unit_induction_update(parsed, induction_slot) {
        return Vec::new();
    }

    let mut out = Vec::new();
    for add_idx in 1..parsed.len().saturating_sub(2) {
        if !matches!(parsed[add_idx].1, ParsedOp::Add) {
            continue;
        }
        let read_site_index = add_idx - 1;
        if !matches!(parsed[read_site_index].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..read_site_index]) else {
            continue;
        };
        if stack.len() < 3 {
            continue;
        }
        let Origin::Local(accumulator_slot) = stack[stack.len() - 3] else {
            continue;
        };
        let Origin::Local(receiver_slot) = stack[stack.len() - 2] else {
            continue;
        };
        if !matches!(parsed[add_idx + 1].1, ParsedOp::Dup) {
            continue;
        }
        if !matches!(parsed[add_idx + 2].1, ParsedOp::StoreLocal(slot) if slot == accumulator_slot)
        {
            continue;
        }
        out.push(PackedReadAccumulatorRangeGuard {
            accumulator_slot,
            induction_slot,
            bound_slot: 0,
            bound_const: Some(bound_const),
            receiver_slot,
            read_site_index,
            add_site_index: add_idx,
        });
    }
    out.sort_by_key(|guard| guard.add_site_index);
    out.dedup();
    out
}

fn bounded_const_direct_leaf_delta(
    parsed: &[(usize, ParsedOp)],
    add_idx: usize,
) -> Option<(u16, i64, bool)> {
    let ParsedOp::CallDirectLeafConstI32 {
        callee_slot,
        leaf,
        arg0,
    } = parsed.get(add_idx.checked_sub(1)?)?.1
    else {
        return None;
    };
    let delta = direct_call_leaf_const_i32_result(leaf, arg0)?;
    if !delta.is_finite() || delta.fract() != 0.0 || delta <= 0.0 {
        return None;
    }
    let Some(ParsedOp::PushI32(pushed_arg)) =
        parsed.get(add_idx.checked_sub(2)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if pushed_arg != arg0 {
        return None;
    }
    let Some(ParsedOp::LoadLocal(loaded_callee_slot)) =
        parsed.get(add_idx.checked_sub(3)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if loaded_callee_slot != callee_slot {
        return None;
    }
    let Some(ParsedOp::LoadLocal(accumulator_slot)) =
        parsed.get(add_idx.checked_sub(4)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if matches!(
        (
            parsed.get(add_idx + 1).map(|(_, op)| *op),
            parsed.get(add_idx + 2).map(|(_, op)| *op)
        ),
        (Some(ParsedOp::Dup), Some(ParsedOp::StoreLocal(slot))) if slot == accumulator_slot
    ) {
        return Some((accumulator_slot, delta as i64, false));
    }
    if matches!(
        (
            parsed.get(add_idx + 1).map(|(_, op)| *op),
            parsed.get(add_idx + 2).map(|(_, op)| *op),
            parsed.get(add_idx + 3).map(|(_, op)| *op),
            parsed.get(add_idx + 4).map(|(_, op)| *op)
        ),
        (
            Some(ParsedOp::PushI32(0)),
            Some(ParsedOp::BitOr),
            Some(ParsedOp::Dup),
            Some(ParsedOp::StoreLocal(slot))
        ) if slot == accumulator_slot
    ) {
        return Some((accumulator_slot, delta as i64, true));
    }
    None
}

fn bounded_direct_leaf_delta(
    parsed: &[(usize, ParsedOp)],
    add_idx: usize,
) -> Option<(u16, i64, bool)> {
    let ParsedOp::CallDirectLeaf {
        leaf: DirectCallLeaf::Arg0AddConst(delta),
        ..
    } = parsed.get(add_idx.checked_sub(1)?)?.1
    else {
        return None;
    };
    if !delta.is_finite() || delta.fract() != 0.0 || delta < 0.0 {
        return None;
    }
    let Some(ParsedOp::BitAnd) = parsed.get(add_idx.checked_sub(2)?).map(|(_, op)| *op) else {
        return None;
    };
    let Some(ParsedOp::PushI32(mask)) = parsed.get(add_idx.checked_sub(3)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if mask < 0 {
        return None;
    }
    let Some(ParsedOp::LoadLocal(accumulator_slot)) =
        parsed.get(add_idx.checked_sub(6)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if !matches!(
        parsed.get(add_idx + 1).map(|(_, op)| *op),
        Some(ParsedOp::Dup)
    ) {
        return None;
    }
    if !matches!(
        parsed.get(add_idx + 2).map(|(_, op)| *op),
        Some(ParsedOp::StoreLocal(slot)) if slot == accumulator_slot
    ) {
        return None;
    }
    Some((accumulator_slot, i64::from(mask) + delta as i64, false))
}

fn bounded_masked_delta(parsed: &[(usize, ParsedOp)], add_idx: usize) -> Option<(u16, i64, bool)> {
    if !matches!(
        parsed.get(add_idx).map(|(_, op)| *op),
        Some(ParsedOp::Add | ParsedOp::AddI64)
    ) {
        return None;
    }
    let Some(ParsedOp::BitAnd) = parsed.get(add_idx.checked_sub(1)?).map(|(_, op)| *op) else {
        return None;
    };
    let Some(ParsedOp::PushI32(mask)) = parsed.get(add_idx.checked_sub(2)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if mask < 0 {
        return None;
    }
    let Some(ParsedOp::LoadLocal(accumulator_slot)) =
        parsed.get(add_idx.checked_sub(4)?).map(|(_, op)| *op)
    else {
        return None;
    };
    if !matches!(
        parsed.get(add_idx + 1).map(|(_, op)| *op),
        Some(ParsedOp::Dup)
    ) {
        return None;
    }
    if !matches!(
        parsed.get(add_idx + 2).map(|(_, op)| *op),
        Some(ParsedOp::StoreLocal(slot)) if slot == accumulator_slot
    ) {
        return None;
    }
    Some((accumulator_slot, i64::from(mask), false))
}

pub(super) fn literal_lt_loop_bound(parsed: &[(usize, ParsedOp)]) -> Option<(u16, i64)> {
    lt_loop_bound_at(parsed, 0).and_then(|(induction_slot, _bound_slot, bound_const)| {
        bound_const.map(|bound| (induction_slot, bound))
    })
}

fn lt_loop_bound_starts(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let mut starts = Vec::new();
    for start in 0..parsed.len().saturating_sub(3) {
        if lt_loop_bound_at(parsed, start).is_some() {
            starts.push(start);
        }
    }
    starts
}

fn lt_loop_bound_at(parsed: &[(usize, ParsedOp)], start: usize) -> Option<(u16, u16, Option<i64>)> {
    match (
        parsed.get(start).map(|(_, op)| *op),
        parsed.get(start + 1).map(|(_, op)| *op),
        parsed.get(start + 2).map(|(_, op)| *op),
        parsed.get(start + 3).map(|(_, op)| *op),
    ) {
        (
            Some(ParsedOp::LoadLocal(induction_slot)),
            Some(ParsedOp::PushI32(bound)),
            Some(ParsedOp::Lt | ParsedOp::LtI64),
            Some(ParsedOp::JumpIfFalse(_)),
        ) if bound >= 0 => Some((induction_slot, 0, Some(i64::from(bound)))),
        (
            Some(ParsedOp::LoadLocal(induction_slot)),
            Some(ParsedOp::LoadLocal(bound_slot)),
            Some(ParsedOp::Lt | ParsedOp::LtI64),
            Some(ParsedOp::JumpIfFalse(_)),
        ) if bound_slot != induction_slot => Some((induction_slot, bound_slot, None)),
        _ => None,
    }
}

pub(super) fn has_unit_induction_update(parsed: &[(usize, ParsedOp)], induction_slot: u16) -> bool {
    has_unit_induction_update_from(parsed, 0, induction_slot)
}

fn has_unit_induction_update_from(
    parsed: &[(usize, ParsedOp)],
    start: usize,
    induction_slot: u16,
) -> bool {
    positive_literal_induction_update_from(parsed, start, induction_slot) == Some(1)
}

fn positive_literal_induction_update_from(
    parsed: &[(usize, ParsedOp)],
    start: usize,
    induction_slot: u16,
) -> Option<i64> {
    for idx in start..parsed.len() {
        if idx + 7 < parsed.len() {
            if let (
                ParsedOp::LoadLocal(load_slot),
                ParsedOp::ToNumeric,
                ParsedOp::Dup,
                ParsedOp::StoreLocal(_old_temp),
                ParsedOp::Inc,
                ParsedOp::StoreLocal(new_temp),
                ParsedOp::LoadLocal(load_temp),
                ParsedOp::StoreLocal(store_slot),
            ) = (
                parsed[idx].1,
                parsed[idx + 1].1,
                parsed[idx + 2].1,
                parsed[idx + 3].1,
                parsed[idx + 4].1,
                parsed[idx + 5].1,
                parsed[idx + 6].1,
                parsed[idx + 7].1,
            ) {
                if load_slot == induction_slot
                    && load_temp == new_temp
                    && store_slot == induction_slot
                {
                    return Some(1);
                }
            }
        }
        if idx + 4 < parsed.len()
            && matches!(parsed[idx].1, ParsedOp::LoadLocal(slot) if slot == induction_slot)
            && matches!(parsed[idx + 1].1, ParsedOp::PushI32(delta) if delta > 0)
            && matches!(parsed[idx + 2].1, ParsedOp::Add | ParsedOp::AddI64)
            && matches!(parsed[idx + 3].1, ParsedOp::Dup)
            && matches!(parsed[idx + 4].1, ParsedOp::StoreLocal(slot) if slot == induction_slot)
        {
            if let ParsedOp::PushI32(delta) = parsed[idx + 1].1 {
                return Some(i64::from(delta));
            }
        }
    }
    None
}
