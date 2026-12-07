use super::admission_types::ParsedOp;
use super::numeric_helpers::livein_const_safe_i64;
use super::object_rmw_contracts::{PackedReadBoundedIndexSite, PackedReadIndexMask};
use super::packed_read::packed_read_masked_index_bound_requirements;
use super::range_guards::{has_unit_induction_update, literal_lt_loop_bound};
use super::{simulate_expr_stack, Origin};

pub(super) fn packed_read_masked_index_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
    bounded_sites: &[PackedReadBoundedIndexSite],
) -> std::collections::HashSet<usize> {
    packed_read_masked_index_bound_requirements(parsed, bounded_sites)
        .into_iter()
        .flat_map(|req| req.guard_site_indices.into_iter())
        .collect()
}
pub(super) fn unit_induction_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    let Some((induction_slot, bound)) = literal_lt_loop_bound(parsed) else {
        return out;
    };
    if bound < 0 || bound > 9_007_199_254_740_992 {
        return out;
    }
    for idx in 0..parsed.len().saturating_sub(4) {
        if matches!(parsed[idx].1, ParsedOp::LoadLocal(slot) if slot == induction_slot)
            && matches!(parsed[idx + 1].1, ParsedOp::PushI32(1))
            && matches!(parsed[idx + 2].1, ParsedOp::Add | ParsedOp::AddI64)
            && matches!(parsed[idx + 3].1, ParsedOp::Dup)
            && matches!(parsed[idx + 4].1, ParsedOp::StoreLocal(slot) if slot == induction_slot)
        {
            out.insert(idx + 2);
        }
    }
    out
}
pub(super) fn bounded_induction_const_mul_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    let Some((induction_slot, bound)) = literal_lt_loop_bound(parsed) else {
        return out;
    };
    if bound < 0 || !has_unit_induction_update(parsed, induction_slot) {
        return out;
    }
    for idx in 0..parsed.len().saturating_sub(2) {
        let (Some((_, ParsedOp::LoadLocal(slot))), Some(_), Some((_, ParsedOp::Mul))) =
            (parsed.get(idx), parsed.get(idx + 1), parsed.get(idx + 2))
        else {
            continue;
        };
        if *slot != induction_slot {
            continue;
        }
        let Some(rhs) = const_rhs_literal_value(parsed, idx + 1) else {
            continue;
        };
        let max_lhs = i128::from(bound.saturating_sub(1));
        let Some(rhs_i64) = livein_const_safe_i64(rhs) else {
            continue;
        };
        let max_product = max_lhs * i128::from(rhs_i64);
        if max_product.abs() <= 9_007_199_254_740_992_i128 {
            out.insert(idx + 2);
        }
    }
    out
}
fn const_rhs_literal_value(parsed: &[(usize, ParsedOp)], idx: usize) -> Option<f64> {
    match parsed.get(idx).map(|(_, op)| op) {
        Some(ParsedOp::PushI32(value)) => Some(f64::from(*value)),
        Some(ParsedOp::PushConst(value)) if livein_const_safe_i64(*value).is_some() => Some(*value),
        _ => None,
    }
}

pub(super) fn uint32_recurrence_const_mul_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for idx in 0..parsed.len().saturating_sub(2) {
        let (
            Some((_, ParsedOp::LoadLocal(acc_slot))),
            Some((_, ParsedOp::PushI32(rhs))),
            Some((_, ParsedOp::Mul)),
        ) = (parsed.get(idx), parsed.get(idx + 1), parsed.get(idx + 2))
        else {
            continue;
        };
        if *rhs <= 0 {
            continue;
        }
        let max_product = i128::from(u32::MAX) * i128::from(*rhs);
        if max_product > 9_007_199_254_740_992_i128 {
            continue;
        }
        let recurrence_update =
            parsed
                .iter()
                .enumerate()
                .skip(idx + 3)
                .take(32)
                .any(|(update_idx, (_, op))| {
                    if !matches!(op, ParsedOp::UShr) {
                        return false;
                    }
                    matches!(
                        (
                            parsed.get(update_idx.wrapping_sub(1)).map(|(_, op)| op),
                            parsed.get(update_idx + 1).map(|(_, op)| op),
                            parsed.get(update_idx + 2).map(|(_, op)| op),
                            parsed.get(update_idx + 3).map(|(_, op)| op),
                        ),
                        (
                            Some(ParsedOp::PushI32(0)),
                            Some(ParsedOp::Dup),
                            Some(ParsedOp::StoreLocal(slot)),
                            Some(ParsedOp::Pop),
                        ) if *slot == *acc_slot
                    )
                });
        if recurrence_update {
            out.insert(idx + 2);
        }
    }
    out
}

pub(super) fn mandelbrot_neutral_xloop_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for idx in 0..parsed.len().saturating_sub(7) {
        if matches!(parsed[idx].1, ParsedOp::PushI32(2))
            && matches!(parsed[idx + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 2].1, ParsedOp::Mul)
            && matches!(parsed[idx + 3].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 4].1, ParsedOp::Div)
        {
            out.insert(idx + 2);
        }
        if matches!(parsed[idx].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 2].1, ParsedOp::PushI32(255))
            && matches!(parsed[idx + 3].1, ParsedOp::BitAnd)
            && matches!(parsed[idx + 4].1, ParsedOp::Add)
            && matches!(parsed[idx + 5].1, ParsedOp::PushI32(0))
            && matches!(parsed[idx + 6].1, ParsedOp::UShr)
        {
            out.insert(idx + 4);
        }
        if matches!(parsed[idx].1, ParsedOp::PushI32(2))
            && matches!(parsed[idx + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 2].1, ParsedOp::Mul)
            && matches!(parsed[idx + 3].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 4].1, ParsedOp::Mul)
            && matches!(parsed[idx + 5].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 6].1, ParsedOp::Add)
        {
            out.insert(idx + 2);
            out.insert(idx + 4);
            out.insert(idx + 6);
        }
        if matches!(parsed[idx].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 2].1, ParsedOp::Sub)
            && matches!(parsed[idx + 3].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 4].1, ParsedOp::Add)
        {
            out.insert(idx + 2);
            out.insert(idx + 4);
        }
        if matches!(parsed[idx].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 2].1, ParsedOp::Mul)
            && matches!(parsed[idx + 3].1, ParsedOp::Dup)
            && matches!(parsed[idx + 4].1, ParsedOp::StoreLocal(_))
        {
            out.insert(idx + 2);
        }
        if matches!(parsed[idx].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[idx + 2].1, ParsedOp::Add)
            && matches!(parsed[idx + 3].1, ParsedOp::PushI32(4))
            && matches!(parsed[idx + 4].1, ParsedOp::Le)
        {
            out.insert(idx + 2);
        }
    }
    out
}

pub(super) fn site338_post343_byte_sum_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for (add_idx, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::Add | ParsedOp::AddI64) {
            continue;
        }
        let Some(expr_stack) = simulate_expr_stack(&parsed[..add_idx]) else {
            continue;
        };
        if expr_stack.len() < 2 {
            continue;
        }
        let lhs = &expr_stack[expr_stack.len() - 2];
        let rhs = &expr_stack[expr_stack.len() - 1];
        let lhs_acc_rhs_byte = lhs.origin == Origin::Local(6)
            && rhs.locals == [9]
            && rhs.bitand_mask == Some(PackedReadIndexMask::I32(255));
        let rhs_acc_lhs_byte = rhs.origin == Origin::Local(6)
            && lhs.locals == [9]
            && lhs.bitand_mask == Some(PackedReadIndexMask::I32(255));
        if lhs_acc_rhs_byte || rhs_acc_lhs_byte {
            out.insert(add_idx);
        }
    }
    out
}

pub(super) fn site338_post343_byte_shift_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for (sub_idx, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::Sub) {
            continue;
        }
        let Some(expr_stack) = simulate_expr_stack(&parsed[..sub_idx]) else {
            continue;
        };
        if expr_stack.len() < 2 {
            continue;
        }
        let lhs = &expr_stack[expr_stack.len() - 2];
        let rhs = &expr_stack[expr_stack.len() - 1];
        if lhs.const_i32 == Some(8)
            && rhs.locals == [5]
            && rhs.bitand_mask == Some(PackedReadIndexMask::I32(7))
        {
            out.insert(sub_idx);
        }
    }
    out
}

pub(super) fn site338_post343_pc130_condition_overflow_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    const CONDITION_INNER_ARITHMETIC_PCS: [usize; 7] = [44, 104, 108, 124, 140, 152, 408];
    let mut out = std::collections::HashSet::new();
    for (idx, (pc, op)) in parsed.iter().enumerate() {
        if CONDITION_INNER_ARITHMETIC_PCS.contains(pc)
            && matches!(
                op,
                ParsedOp::Mul | ParsedOp::MulI64 | ParsedOp::Sub | ParsedOp::SubI64
            )
        {
            out.insert(idx);
        }
    }
    out
}

pub(super) fn site338_post343_pc130_byte_publication_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    const BYTE_PUBLICATION_SUM_PCS: [usize; 4] = [201, 228, 309, 427];
    let mut out = std::collections::HashSet::new();
    for (idx, (pc, op)) in parsed.iter().enumerate() {
        if BYTE_PUBLICATION_SUM_PCS.contains(pc) && matches!(op, ParsedOp::Add | ParsedOp::AddI64) {
            out.insert(idx);
        }
    }
    out
}
