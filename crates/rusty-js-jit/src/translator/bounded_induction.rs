
use super::{
    admission_types::ParsedOp, compile_context::osr_livein_numeric_const_hint, domain::LocalDomain,
    function_tier::OrdinaryPackedPositiveStepRangeRequest,
};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CanonicalPropertyKeyIndexPreflight {
    pub(super) key_slot: u16,
    pub(super) bound_slot: u16,
    pub(super) coercion_pc: usize,
}

pub(super) fn canonical_property_key_index_preflight(
    parsed: &[(usize, ParsedOp)],
    domains: &[LocalDomain],
) -> Option<CanonicalPropertyKeyIndexPreflight> {
    let coercion = parsed
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::ToPropertyKeyLocal(_)))?;
    let (coercion_pc, ParsedOp::ToPropertyKeyLocal(key_slot)) = parsed[coercion] else {
        return None;
    };
    if !matches!(parsed.get(coercion.checked_sub(1)?)?.1, ParsedOp::LoadLocal(slot) if slot == key_slot)
        || !matches!(parsed.get(coercion + 1)?.1, ParsedOp::StoreLocal(slot) if slot == key_slot)
        || domains.get(key_slot as usize) != Some(&LocalDomain::SafeI64)
    {
        return None;
    }
    let header = (0..parsed.len().saturating_sub(3)).find(|&index| {
        matches!(parsed[index].1, ParsedOp::LoadLocal(slot) if slot == key_slot)
            && matches!(parsed[index + 1].1, ParsedOp::LoadLocal(_))
            && matches!(parsed[index + 2].1, ParsedOp::Lt | ParsedOp::LtI64)
            && matches!(parsed[index + 3].1, ParsedOp::JumpIfFalse(_))
    })?;
    let ParsedOp::LoadLocal(bound_slot) = parsed[header + 1].1 else {
        return None;
    };
    if bound_slot == key_slot
        || domains.get(bound_slot as usize) != Some(&LocalDomain::SafeI64)
        || parsed[..header].iter().all(|(_, op)| {
            !matches!(op, ParsedOp::PushI32(0))
        })
        || parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == bound_slot)
        })
    {
        return None;
    }
    Some(CanonicalPropertyKeyIndexPreflight {
        key_slot,
        bound_slot,
        coercion_pc,
    })
}

pub(super) fn ordinary_packed_positive_step_range_safe_i64_add_sites(
    parsed: &[(usize, ParsedOp)],
    request: OrdinaryPackedPositiveStepRangeRequest,
    packed_len_safe_i64: i64,
) -> Option<HashSet<usize>> {
    const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
    let step = i64::from(request.step);
    if step <= 0
        || packed_len_safe_i64 < 0
        || packed_len_safe_i64 > MAX_SAFE_INTEGER.checked_sub(step)?
    {
        return None;
    }

    let header = (0..parsed.len().saturating_sub(4)).find(|&index| {
        matches!(parsed[index].1, ParsedOp::LoadLocal(slot) if slot == request.induction_slot)
            && matches!(parsed[index + 1].1, ParsedOp::LoadLocal(slot) if slot == request.bound_receiver_slot)
            && matches!(parsed[index + 2], (pc, ParsedOp::IcPropertyGet(_)) if pc == request.bound_read_pc)
            && matches!(parsed[index + 3].1, ParsedOp::Lt)
            && matches!(parsed[index + 4].1, ParsedOp::JumpIfFalse(_))
    })?;
    let header_pc = parsed[header].0;

    let mut sites = HashSet::new();
    let mut update_sites = 0usize;
    for index in 2..parsed.len().saturating_sub(4) {
        if !matches!(parsed[index].1, ParsedOp::Add | ParsedOp::AddI64)
            || !matches!(parsed[index - 2].1, ParsedOp::LoadLocal(slot) if slot == request.induction_slot)
        {
            continue;
        }
        let ParsedOp::PushI32(delta) = parsed[index - 1].1 else {
            continue;
        };
        if delta <= 0 || i64::from(delta) > step {
            return None;
        }
        if matches!(parsed.get(index + 1)?.1, ParsedOp::GetIndexOnObject) {
            if i64::from(delta) >= step {
                return None;
            }
            sites.insert(index);
            continue;
        }
        if delta == request.step
            && matches!(parsed.get(index + 1)?.1, ParsedOp::Dup)
            && matches!(parsed.get(index + 2)?.1, ParsedOp::StoreLocal(slot) if slot == request.induction_slot)
            && matches!(parsed.get(index + 4)?.1, ParsedOp::Jump(target) if target == header_pc)
        {
            sites.insert(index);
            update_sites += 1;
        }
    }
    (update_sites == 1 && !sites.is_empty()).then_some(sites)
}

pub(super) fn safe_unit_add_sites(
    parsed: &[(usize, ParsedOp)],
    domains: &[LocalDomain],
) -> HashSet<usize> {
    prove(parsed, domains).into_iter().collect()
}

pub(super) fn packed_read_loop_proven(
    parsed: &[(usize, ParsedOp)],
    domains: &[LocalDomain],
    bounds: &[super::PackedReadMaskedIndexBoundRequirement],
    ranges: &[super::PackedReadAccumulatorRangeGuard],
) -> bool {
    if bounds.is_empty() || ranges.is_empty() {
        return false;
    }
    let mut numeric_shape = parsed.to_vec();
    let mut reads = 0;
    for (index, (_, op)) in parsed.iter().enumerate() {
        match op {
            ParsedOp::GetIndexOnObject => {
                let Some(bound) = bounds.iter().find(|b| b.read_site_index == index) else {
                    return false;
                };
                if !ranges
                    .iter()
                    .any(|r| r.read_site_index == index && r.receiver_slot == bound.receiver_slot)
                {
                    return false;
                }

                numeric_shape[index].1 = ParsedOp::Nop;
                reads += 1;
            }
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)
                if bounds.iter().any(|b| b.receiver_slot == *slot) =>
            {
                return false;
            }
            _ => {}
        }
    }
    reads > 0 && prove(&numeric_shape, domains).is_some()
}

fn safe_number(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && value.abs() <= 9007199254740992.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ordinary_packed_range_request() -> OrdinaryPackedPositiveStepRangeRequest {
        OrdinaryPackedPositiveStepRangeRequest {
            packed_read: super::super::function_tier::OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 2,
            },
            induction_slot: 3,
            bound_receiver_slot: 1,
            bound_read_pc: 4,
            step: 2,
        }
    }

    fn ordinary_packed_range_body() -> Vec<(usize, ParsedOp)> {
        vec![
            (0, ParsedOp::PushI32(0)),
            (1, ParsedOp::InitLocal(3)),
            (2, ParsedOp::LoadLocal(3)),
            (3, ParsedOp::LoadLocal(1)),
            (4, ParsedOp::IcPropertyGet(0)),
            (5, ParsedOp::Lt),
            (6, ParsedOp::JumpIfFalse(30)),
            (7, ParsedOp::LoadLocal(1)),
            (8, ParsedOp::LoadLocal(3)),
            (9, ParsedOp::GetIndexOnObject),
            (10, ParsedOp::LoadLocal(1)),
            (11, ParsedOp::LoadLocal(3)),
            (12, ParsedOp::PushI32(1)),
            (13, ParsedOp::Add),
            (14, ParsedOp::GetIndexOnObject),
            (15, ParsedOp::LoadLocal(3)),
            (16, ParsedOp::PushI32(2)),
            (17, ParsedOp::Add),
            (18, ParsedOp::Dup),
            (19, ParsedOp::StoreLocal(3)),
            (20, ParsedOp::Pop),
            (21, ParsedOp::Jump(2)),
            (30, ParsedOp::ReturnUndef),
        ]
    }

    #[test]
    fn ordinary_packed_positive_step_proves_only_affine_index_additions() {
        let sites = ordinary_packed_positive_step_range_safe_i64_add_sites(
            &ordinary_packed_range_body(),
            ordinary_packed_range_request(),
            64,
        )
        .expect("descriptor-safe positive-step body should prove affine additions");
        assert_eq!(sites, HashSet::from([13, 17]));
    }

    #[test]
    fn ordinary_packed_positive_step_refuses_length_without_step_headroom() {
        assert!(ordinary_packed_positive_step_range_safe_i64_add_sites(
            &ordinary_packed_range_body(),
            ordinary_packed_range_request(),
            9_007_199_254_740_990,
        )
        .is_none());
    }

    #[test]
    fn canonical_property_key_preflight_requires_zero_origin_and_immutable_bound() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (1, ParsedOp::InitLocal(2)),
            (2, ParsedOp::LoadLocal(2)),
            (3, ParsedOp::LoadLocal(3)),
            (4, ParsedOp::Lt),
            (5, ParsedOp::JumpIfFalse(20)),
            (6, ParsedOp::LoadLocal(2)),
            (7, ParsedOp::ToPropertyKeyLocal(2)),
            (8, ParsedOp::StoreLocal(2)),
            (20, ParsedOp::ReturnUndef),
        ];
        let domains = vec![
            LocalDomain::NumberF64,
            LocalDomain::NumberF64,
            LocalDomain::SafeI64,
            LocalDomain::SafeI64,
        ];
        assert_eq!(
            canonical_property_key_index_preflight(&parsed, &domains),
            Some(CanonicalPropertyKeyIndexPreflight {
                key_slot: 2,
                bound_slot: 3,
                coercion_pc: 7,
            })
        );
        let mut mutable_bound = parsed.clone();
        mutable_bound.insert(6, (5, ParsedOp::StoreLocal(3)));
        assert!(canonical_property_key_index_preflight(&mutable_bound, &domains).is_none());
    }

    #[test]
    fn packed_loop_requires_read_coverage_and_immutable_receiver() {
        let ops = vec![
            ParsedOp::LoadLocal(2),
            ParsedOp::PushI32(64),
            ParsedOp::Lt,
            ParsedOp::JumpIfFalse(17),
            ParsedOp::LoadLocal(1),
            ParsedOp::LoadLocal(0),
            ParsedOp::LoadLocal(2),
            ParsedOp::GetIndexOnObject,
            ParsedOp::Add,
            ParsedOp::StoreLocal(1),
            ParsedOp::LoadLocal(2),
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::Dup,
            ParsedOp::StoreLocal(2),
            ParsedOp::Pop,
            ParsedOp::Jump(0),
            ParsedOp::ReturnUndef,
        ];
        let mut parsed: Vec<_> = ops.into_iter().enumerate().collect();
        let domains = vec![LocalDomain::SafeI64; 3];
        let bounds = vec![super::super::PackedReadMaskedIndexBoundRequirement {
            read_site_index: 7,
            receiver_slot: 0,
            mask: super::super::PackedReadIndexMask::I32(63),
            guard_site_indices: vec![],
            guard_sites: vec![],
            operand_slots: vec![],
            operand_bounds: vec![],
        }];
        let ranges = vec![super::super::PackedReadAccumulatorRangeGuard {
            accumulator_slot: 1,
            induction_slot: 2,
            bound_slot: 2,
            bound_const: Some(64),
            receiver_slot: 0,
            read_site_index: 7,
            add_site_index: 8,
        }];
        assert!(packed_read_loop_proven(&parsed, &domains, &bounds, &ranges));
        assert!(!packed_read_loop_proven(&parsed, &domains, &[], &ranges));
        assert!(!packed_read_loop_proven(&parsed, &domains, &bounds, &[]));
        parsed[9].1 = ParsedOp::StoreLocal(0);
        assert!(!packed_read_loop_proven(
            &parsed, &domains, &bounds, &ranges
        ));
        parsed[9].1 = ParsedOp::Jump(10);
        assert!(!packed_read_loop_proven(
            &parsed, &domains, &bounds, &ranges
        ));
        parsed[9].1 = ParsedOp::StoreLocal(2);
        assert!(!packed_read_loop_proven(
            &parsed, &domains, &bounds, &ranges
        ));
    }

    #[test]
    fn bounded_numeric_loop_allows_internal_numeric_branch_joins_only() {
        let ops = vec![
            ParsedOp::LoadLocal(2),
            ParsedOp::PushI32(10),
            ParsedOp::Lt,
            ParsedOp::JumpIfFalse(60),
            ParsedOp::LoadLocal(2),
            ParsedOp::PushI32(2),
            ParsedOp::Mod,
            ParsedOp::PushI32(0),
            ParsedOp::StrictEq,
            ParsedOp::JumpIfFalse(40),
            ParsedOp::Nop,
            ParsedOp::Jump(45),
            ParsedOp::Nop,
            ParsedOp::LoadLocal(2),
            ParsedOp::PushI32(1),
            ParsedOp::Add,
            ParsedOp::Dup,
            ParsedOp::StoreLocal(2),
            ParsedOp::Pop,
            ParsedOp::Jump(0),
            ParsedOp::ReturnUndef,
        ];
        let pcs = [
            0, 3, 8, 9, 14, 17, 22, 23, 28, 29, 34, 35, 40, 45, 48, 53, 54, 55, 58, 59, 60,
        ];
        let parsed = pcs.into_iter().zip(ops).collect::<Vec<_>>();
        let domains = vec![
            LocalDomain::NumberF64,
            LocalDomain::NumberF64,
            LocalDomain::SafeI64,
        ];

        assert!(safe_unit_add_sites(&parsed, &domains).contains(&15));

        let mut escaping = parsed.clone();
        escaping[9].1 = ParsedOp::JumpIfFalse(60);
        assert!(safe_unit_add_sites(&escaping, &domains).is_empty());
    }
}

fn prove(parsed: &[(usize, ParsedOp)], domains: &[LocalDomain]) -> Option<usize> {
    let (_, ParsedOp::LoadLocal(induction)) = *parsed.first()? else {
        return None;
    };
    if domains.get(induction as usize) != Some(&LocalDomain::SafeI64) {
        return None;
    }
    let bound_slot = match parsed.get(1)?.1 {
        ParsedOp::PushI32(_) => None,
        ParsedOp::PushConst(n) if safe_number(n) => None,
        ParsedOp::LoadLocal(slot) if slot != induction => {
            if domains.get(slot as usize) != Some(&LocalDomain::SafeI64)
                && !osr_livein_numeric_const_hint(slot).is_some_and(safe_number)
            {
                return None;
            }
            Some(slot)
        }
        _ => return None,
    };
    if !matches!(parsed.get(2)?.1, ParsedOp::Lt | ParsedOp::LtI64) {
        return None;
    }
    let ParsedOp::JumpIfFalse(exit_pc) = parsed.get(3)?.1 else {
        return None;
    };
    let exit = parsed.iter().position(|(pc, _)| *pc == exit_pc)?;
    if !parsed[exit..]
        .iter()
        .all(|(_, op)| matches!(op, ParsedOp::ReturnUndef))
        || exit < 6
        || !matches!(parsed[exit - 1].1, ParsedOp::Jump(pc) if pc == parsed[0].0)
    {
        return None;
    }
    let is_internal_target = |target| parsed[4..exit].iter().any(|(pc, _)| *pc == target);
    let mut update = None;
    for index in 4..exit - 1 {
        match parsed[index].1 {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if Some(slot) == bound_slot => {
                return None
            }
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == induction => {
                if update.is_some()
                    || index < 8
                    || !matches!(parsed[index].1, ParsedOp::StoreLocal(_))
                    || !matches!(parsed[index - 4].1, ParsedOp::LoadLocal(s) if s == induction)
                    || !matches!(parsed[index - 3].1, ParsedOp::PushI32(1))
                    || !matches!(parsed[index - 2].1, ParsedOp::Add | ParsedOp::AddI64)
                    || !matches!(parsed[index - 1].1, ParsedOp::Dup)
                {
                    return None;
                }
                update = Some(index - 2);
            }

            ParsedOp::LoadLocal(_)
            | ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::Mod
            | ParsedOp::StrictEq
            | ParsedOp::Gt
            | ParsedOp::Nop
            | ParsedOp::ResetLocalCellNop
            | ParsedOp::Dup
            | ParsedOp::Pop
            | ParsedOp::Add
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::AddI64
            | ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::UShr
            | ParsedOp::BitNot
            | ParsedOp::MathImul
            | ParsedOp::StaticMathImul => {}
            ParsedOp::JumpIfFalse(target) | ParsedOp::JumpIfTrue(target)
                if is_internal_target(target) => {}
            ParsedOp::Jump(target) if is_internal_target(target) => {}
            _ => return None,
        }
    }

    update
}
