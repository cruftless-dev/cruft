use super::admission_sim::simulate_expr_stack;
use super::admission_types::{ExprOrigin, Origin, ParsedOp};
use super::object_rmw_contracts::{PackedReadAffineIndex, PackedReadAffineUpperBound};

pub(super) fn local_bitand_mask_slots_in_region(
    parsed: &[(usize, ParsedOp)],
    start: usize,
    end: usize,
) -> Vec<u16> {
    let mut out = Vec::new();
    for i in start..end.min(parsed.len()) {
        if !matches!(parsed[i].1, ParsedOp::BitAnd) {
            continue;
        }
        let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        let lhs = &stack[stack.len() - 2];
        let rhs = &stack[stack.len() - 1];
        match (lhs.origin, rhs.origin) {
            (_, Origin::Local(slot)) => super::push_unique_sorted(&mut out, slot),
            (Origin::Local(slot), _) => super::push_unique_sorted(&mut out, slot),
            _ => {}
        }
    }
    out
}

pub(super) fn affine_exclusive_upper_bound_for_slot(
    parsed: &[(usize, ParsedOp)],
    slot: u16,
) -> Option<PackedReadAffineUpperBound> {
    let mut best: Option<PackedReadAffineUpperBound> = None;
    for i in 0..parsed.len() {
        let compare = parsed[i].1;
        if !matches!(
            compare,
            ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
        ) {
            continue;
        }
        if !matches!(
            parsed.get(i + 1).map(|(_, op)| *op),
            Some(ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_))
        ) {
            continue;
        }
        let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        let lhs = &stack[stack.len() - 2];
        let rhs = &stack[stack.len() - 1];
        let bound = match compare {
            ParsedOp::Lt | ParsedOp::LtI64 => upper_bound_from_less_than(lhs, rhs, slot, 0),
            ParsedOp::Le | ParsedOp::LeI64 => upper_bound_from_less_than(lhs, rhs, slot, 1),
            ParsedOp::Gt | ParsedOp::GtI64 => upper_bound_from_less_than(rhs, lhs, slot, 0),
            ParsedOp::Ge | ParsedOp::GeI64 => upper_bound_from_less_than(rhs, lhs, slot, 1),
            _ => None,
        };
        if let Some(bound) = bound {
            best = Some(match (best, bound) {
                (
                    Some(PackedReadAffineUpperBound::Constant(a)),
                    PackedReadAffineUpperBound::Constant(b),
                ) => PackedReadAffineUpperBound::Constant(a.min(b)),
                (_, bound) => bound,
            });
        }
    }
    best
}

fn upper_bound_from_less_than(
    lhs: &ExprOrigin,
    rhs: &ExprOrigin,
    index_slot: u16,
    inclusive_adjust: i32,
) -> Option<PackedReadAffineUpperBound> {
    if lhs.affine_index
        != Some(PackedReadAffineIndex {
            slot: index_slot,
            offset: 0,
        })
    {
        return None;
    }
    if let Some(bound) = rhs
        .const_i32
        .and_then(|bound| bound.checked_add(inclusive_adjust))
    {
        return Some(PackedReadAffineUpperBound::Constant(bound));
    }
    if inclusive_adjust == 0 {
        if let Some(receiver_slot) = rhs.typed_array_length_receiver_slot {
            return Some(PackedReadAffineUpperBound::TypedArrayLength { receiver_slot });
        }
        if let Some(receiver_slot) = rhs.string_length_receiver_slot {
            return Some(PackedReadAffineUpperBound::StringLength { receiver_slot });
        }
    }
    let affine = rhs.affine_index?;
    if affine.slot == index_slot || affine.offset > 0 {
        return None;
    }
    let subtrahend = affine.offset.checked_neg()?.checked_sub(inclusive_adjust)?;
    Some(PackedReadAffineUpperBound::LocalMinusI32 {
        slot: affine.slot,
        subtrahend,
    })
}
