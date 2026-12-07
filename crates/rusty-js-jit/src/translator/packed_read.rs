use super::admission_rewrite::{property_get_receiver_slot, spectral_atau_wrapper_pair_candidate};
use super::admission_sim::{simulate_block_stack, simulate_expr_stack};
use super::admission_types::{ExprOrigin, Origin, ParsedOp};
use super::affine_proofs::affine_exclusive_upper_bound_for_slot;
use super::direct_call_facts::StableCalleePreloadSpec;
use super::domain::LocalDomain;
use super::object_rmw_contracts::{
    PackedReadAffineIndex, PackedReadAffineIndexGroup, PackedReadAffineIndexSite,
    PackedReadAffineLoopBoundProof, PackedReadAffineUpperBound, PackedReadBoundedIndexSite,
    PackedReadIndexMask, PackedReadMaskedIndexBoundRequirement, PackedReadMaskedIndexGuardOp,
    PackedReadMaskedIndexGuardSite, PackedReadMaskedIndexOperandBound,
    SpectralPairLengthFactRequirement, TypedArrayDirectEntryCandidate, TypedArrayReductionSite,
};
use super::policy::env_flag_truthy;
use super::scalar_loop_shapes::spectral_row_store_loop_shape;
use super::{push_unique_sorted, TypedArrayKindSpec};

pub(super) fn packed_read_elision_slots(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> Vec<u16> {
    let mut slots = Vec::new();
    let mut push_slot = |slot: u16| {
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    };

    let read_only_getindex_body = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
        && parsed.iter().enumerate().all(|(i, (_, op))| {
            matches!(
                op,
                ParsedOp::LoadArg(_)
                    | ParsedOp::LoadLocal(_)
                    | ParsedOp::StoreLocal(_)
                    | ParsedOp::InitLocal(_)
                    | ParsedOp::PushI32(_)
                    | ParsedOp::PushConst(_)
                    | ParsedOp::PushStringConst { .. }
                    | ParsedOp::StringLocalConstStrictEq { .. }
                    | ParsedOp::StringCommaIfTruthy { .. }
                    | ParsedOp::NewArrayLiteral { .. }
                    | ParsedOp::InitIndex { .. }
                    | ParsedOp::Add
                    | ParsedOp::Sub
                    | ParsedOp::Mul
                    | ParsedOp::Div
                    | ParsedOp::Inc
                    | ParsedOp::Dec
                    | ParsedOp::Lt
                    | ParsedOp::Le
                    | ParsedOp::Gt
                    | ParsedOp::Ge
                    | ParsedOp::Eq
                    | ParsedOp::Ne
                    | ParsedOp::StrictEq
                    | ParsedOp::StrictNe
                    | ParsedOp::Dup
                    | ParsedOp::Pop
                    | ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef
                    | ParsedOp::AddI64
                    | ParsedOp::SubI64
                    | ParsedOp::MulI64
                    | ParsedOp::IncI64
                    | ParsedOp::DecI64
                    | ParsedOp::LtI64
                    | ParsedOp::LeI64
                    | ParsedOp::GtI64
                    | ParsedOp::GeI64
                    | ParsedOp::EqI64
                    | ParsedOp::NeI64
                    | ParsedOp::BitOr
                    | ParsedOp::BitAnd
                    | ParsedOp::BitXor
                    | ParsedOp::UShr
                    | ParsedOp::ResetLocalCellNop
                    | ParsedOp::TdzSeedLocal(_)
                    | ParsedOp::GetIndexOnObject
                    | ParsedOp::StableCalleePreload { .. }
                    | ParsedOp::LocalCapturedUpvalueLt { .. }
            ) || (matches!(op, ParsedOp::ToNumeric)
                && tonumeric_operands_proven_numeric(parsed, i, local_domains))
        });
    if !read_only_getindex_body {
        return slots;
    }

    for i in 0..parsed.len() {
        if matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                let n = st.len();
                if n >= 2 {
                    if let Origin::Local(slot) = st[n - 2] {
                        push_slot(slot);
                    }
                }
            }
        }
    }
    slots
}

pub(super) fn indexed_leaf_array_mask_matches(
    mask: Option<PackedReadIndexMask>,
    leaf_count: usize,
) -> bool {
    let Some(PackedReadIndexMask::I32(mask)) = mask else {
        return false;
    };
    if mask < 0 || leaf_count == 0 || !leaf_count.is_power_of_two() {
        return false;
    }
    mask as usize == leaf_count - 1
}

pub(super) fn packed_read_elision_exclusion_reason(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> String {
    if !parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
    {
        return "no-getindex".to_string();
    }

    for (i, (_, op)) in parsed.iter().enumerate() {
        let allowed = matches!(
            op,
            ParsedOp::LoadArg(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::PushStringConst { .. }
                | ParsedOp::StringLocalConstStrictEq { .. }
                | ParsedOp::StringCommaIfTruthy { .. }
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
                | ParsedOp::EqI64
                | ParsedOp::NeI64
                | ParsedOp::BitOr
                | ParsedOp::BitAnd
                | ParsedOp::BitXor
                | ParsedOp::UShr
                | ParsedOp::ResetLocalCellNop
                | ParsedOp::TdzSeedLocal(_)
                | ParsedOp::GetIndexOnObject
                | ParsedOp::StableCalleePreload { .. }
                | ParsedOp::CallDirect2PropPredicate { .. }
                | ParsedOp::LocalCapturedUpvalueLt { .. }
        ) || (matches!(op, ParsedOp::ToNumeric)
            && tonumeric_operands_proven_numeric(parsed, i, local_domains));

        if !allowed {
            return format!("first-disallowed-op@{i}:{op:?}");
        }
    }

    "eligible".to_string()
}

pub(super) fn packed_read_length_guarded_exclusion_reason(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    receiver_slot: Option<u16>,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "no-direct-receiver-slot".to_string();
    };
    if !parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
    {
        return "no-getindex".to_string();
    }

    for (i, (_, op)) in parsed.iter().enumerate() {
        let allowed = matches!(
            op,
            ParsedOp::LoadArg(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::PushStringConst { .. }
                | ParsedOp::StringLocalConstStrictEq { .. }
                | ParsedOp::StringCommaIfTruthy { .. }
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
                | ParsedOp::EqI64
                | ParsedOp::NeI64
                | ParsedOp::BitOr
                | ParsedOp::BitAnd
                | ParsedOp::BitXor
                | ParsedOp::UShr
                | ParsedOp::ResetLocalCellNop
                | ParsedOp::GetIndexOnObject
        ) || (matches!(op, ParsedOp::ToNumeric)
            && tonumeric_operands_proven_numeric(parsed, i, local_domains))
            || same_receiver_length_property_get(parsed, i, receiver_slot);

        if !allowed {
            return format!("first-disallowed-op@{i}:{op:?}");
        }
    }

    "eligible".to_string()
}

pub(super) fn packed_read_length_and_callee_preload_exclusion_reason(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    receiver_slot: Option<u16>,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "no-direct-receiver-slot".to_string();
    };
    if !parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
    {
        return "no-getindex".to_string();
    }

    for (i, (_, op)) in parsed.iter().enumerate() {
        let allowed = matches!(
            op,
            ParsedOp::LoadArg(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::StableCalleePreload { .. }
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::PushStringConst { .. }
                | ParsedOp::StringLocalConstStrictEq { .. }
                | ParsedOp::StringCommaIfTruthy { .. }
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
                | ParsedOp::EqI64
                | ParsedOp::NeI64
                | ParsedOp::BitOr
                | ParsedOp::BitAnd
                | ParsedOp::BitXor
                | ParsedOp::UShr
                | ParsedOp::ResetLocalCellNop
                | ParsedOp::GetIndexOnObject
        ) || (matches!(op, ParsedOp::ToNumeric)
            && tonumeric_operands_proven_numeric(parsed, i, local_domains))
            || same_receiver_length_property_get(parsed, i, receiver_slot);

        if !allowed {
            return format!("first-disallowed-op@{i}:{op:?}");
        }
    }

    "eligible".to_string()
}

pub(super) fn packed_read_length_preload_and_spectral_leaf_exclusion_reason(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    receiver_slot: Option<u16>,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "no-direct-receiver-slot".to_string();
    };
    if !parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
    {
        return "no-getindex".to_string();
    }

    for (i, (_, op)) in parsed.iter().enumerate() {
        let allowed = matches!(
            op,
            ParsedOp::LoadArg(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::StableCalleePreload { .. }
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::PushStringConst { .. }
                | ParsedOp::StringLocalConstStrictEq { .. }
                | ParsedOp::StringCommaIfTruthy { .. }
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::AddI64
                | ParsedOp::SubI64
                | ParsedOp::MulI64
                | ParsedOp::IncI64
                | ParsedOp::DecI64
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
                | ParsedOp::EqI64
                | ParsedOp::NeI64
                | ParsedOp::BitOr
                | ParsedOp::BitAnd
                | ParsedOp::BitXor
                | ParsedOp::UShr
                | ParsedOp::ResetLocalCellNop
                | ParsedOp::GetIndexOnObject
        ) || (matches!(op, ParsedOp::ToNumeric)
            && tonumeric_operands_proven_numeric(parsed, i, local_domains))
            || same_receiver_length_property_get(parsed, i, receiver_slot);

        if !allowed {
            return format!("first-disallowed-op@{i}:{op:?}");
        }
    }

    "eligible".to_string()
}

pub(super) fn tonumeric_operands_proven_numeric(
    parsed: &[(usize, ParsedOp)],
    tonumeric_index: usize,
    local_domains: Option<&[LocalDomain]>,
) -> bool {
    let Some(local_domains) = local_domains else {
        return false;
    };
    let Some(stack) = simulate_expr_stack(&parsed[..tonumeric_index]) else {
        return false;
    };
    let Some(top) = stack.last() else {
        return false;
    };
    if top.locals.is_empty() {
        return top.const_i32.is_some();
    }
    top.locals.iter().all(|slot| {
        matches!(
            local_domains.get(*slot as usize),
            Some(LocalDomain::SafeI64 | LocalDomain::NumberF64)
        )
    })
}

pub(super) fn same_receiver_length_property_get(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    receiver_slot: u16,
) -> bool {
    let Some((_, ParsedOp::IcPropertyGet(idx))) = parsed.get(site_index) else {
        return false;
    };
    let Some(entry) = crate::ic_table::IC_TABLE.get(*idx as usize) else {
        return false;
    };
    entry.key == "length"
        && matches!(entry.kind, crate::ic_table::IcEntryKind::PropertyGet)
        && property_get_receiver_slot(&parsed[..site_index]) == Some(receiver_slot)
}

fn spectral_pair_packed_read_site_allowed(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    requirements: &[SpectralPairLengthFactRequirement],
) -> bool {
    if requirements.is_empty() {
        return false;
    }
    if let Some((_, ParsedOp::SpectralCallReadMulAccumulate { receiver_slot, .. })) =
        parsed.get(site_index)
    {
        return requirements.iter().any(|requirement| {
            *receiver_slot == requirement.bound_receiver_slot
                && site_index < requirement.setindex_site_index
                && matches!(
                    parsed
                        .get(requirement.setindex_site_index)
                        .map(|(_, op)| op),
                    Some(ParsedOp::SetIndexOnObject)
                )
        });
    }
    if !matches!(
        parsed.get(site_index).map(|(_, op)| op),
        Some(ParsedOp::GetIndexOnObject)
    ) {
        return false;
    }
    let Some(st) = simulate_block_stack(&parsed[..site_index]) else {
        return false;
    };
    let n = st.len();
    if n < 2 {
        return false;
    }
    let Origin::Local(receiver_slot) = st[n - 2] else {
        return false;
    };
    requirements.iter().any(|requirement| {
        receiver_slot == requirement.bound_receiver_slot
            && site_index < requirement.setindex_site_index
            && matches!(
                parsed
                    .get(requirement.setindex_site_index)
                    .map(|(_, op)| op),
                Some(ParsedOp::SetIndexOnObject)
            )
    })
}

pub(super) fn spectral_pair_packed_read_site_indices(
    parsed: &[(usize, ParsedOp)],
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<usize> {
    (0..parsed.len())
        .filter(|site| spectral_pair_packed_read_site_allowed(parsed, *site, requirements))
        .collect()
}

fn spectral_pair_packed_read_slots(
    parsed: &[(usize, ParsedOp)],
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in spectral_pair_packed_read_site_indices(parsed, requirements) {
        let Some(st) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        let n = st.len();
        if n < 2 {
            continue;
        }
        if let Origin::Local(slot) = st[n - 2] {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn packed_read_elision_slots_with_spectral_pair(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<u16> {
    let mut slots = packed_read_elision_slots(parsed, local_domains);
    for slot in spectral_pair_packed_read_slots(parsed, requirements) {
        push_unique_sorted(&mut slots, slot);
    }
    slots
}

pub(super) fn hoistable_packed_read_obj_addr_slots(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> Vec<u16> {
    let assigned: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();
    packed_read_elision_slots(parsed, local_domains)
        .into_iter()
        .filter(|slot| !assigned.contains(slot))
        .collect()
}

pub(super) fn frame_array_packed_metadata_receiver_slots(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Vec<u16> {
    let mut slots = Vec::new();
    if env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ROW_STORE_LOOP_PROBE") {
        if let Some(shape) = spectral_row_store_loop_shape(parsed) {
            push_unique_sorted(&mut slots, shape.read_receiver_slot);
            push_unique_sorted(&mut slots, shape.write_receiver_slot);
        }
    }
    if env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ATAU_WRAPPER_PAIR_ROW_STORE_CONSUMER") {
        if let Some(candidate) = spectral_atau_wrapper_pair_candidate(parsed, local_domains) {
            push_unique_sorted(&mut slots, candidate.first_arg0_slot);
            push_unique_sorted(&mut slots, candidate.first_arg1_slot);
            push_unique_sorted(&mut slots, candidate.shared_arg2_slot);
        }
    }
    for slot in packed_range_membership_call_receiver_slots(parsed, stable_callee_preloads) {
        push_unique_sorted(&mut slots, slot);
    }
    for i in 0..parsed.len() {
        if let ParsedOp::SpectralCallReadMulAccumulate { receiver_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut slots, receiver_slot);
            continue;
        }
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = stack[stack.len() - 2] else {
            continue;
        };
        if site135_exact_read_edge_candidate(parsed, i, local_domains, receiver_slot) {
            push_unique_sorted(&mut slots, receiver_slot);
        }
    }
    slots
}

pub(super) fn site135_exact_read_edge_candidate(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    local_domains: Option<&[LocalDomain]>,
    receiver_slot: u16,
) -> bool {
    if packed_read_length_preload_and_spectral_leaf_exclusion_reason(
        parsed,
        local_domains,
        Some(receiver_slot),
    ) != "eligible"
    {
        return false;
    }
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return false;
    };
    if stack.len() < 2 {
        return false;
    }
    let Some(index) = stack[stack.len() - 1].affine_index else {
        return false;
    };
    let same_receiver_upper = matches!(
        affine_exclusive_upper_bound_for_slot(parsed, index.slot),
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    if !same_receiver_upper {
        return false;
    }
    (0..site_index).any(|i| {
        if !matches!(
            parsed[i].1,
            ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
        ) || !matches!(
            parsed.get(i + 1).map(|(_, op)| *op),
            Some(ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_))
        ) {
            return false;
        }
        let Some(compare_stack) = simulate_expr_stack(&parsed[..i]) else {
            return false;
        };
        if compare_stack.len() < 2 {
            return false;
        }
        let lhs = &compare_stack[compare_stack.len() - 2];
        let rhs = &compare_stack[compare_stack.len() - 1];
        lhs.affine_index
            == Some(PackedReadAffineIndex {
                slot: index.slot,
                offset: 0,
            })
            && (rhs.typed_array_length_receiver_slot == Some(receiver_slot)
                || rhs.string_length_receiver_slot == Some(receiver_slot))
    })
}

fn packed_range_membership_call_receiver_slots(
    parsed: &[(usize, ParsedOp)],
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Vec<u16> {
    let mut slots = Vec::new();
    let trace = env_flag_truthy("CRUFT_LEJIT_PACKED_RANGE_MEMBERSHIP_METADATA_TRACE");
    for (i, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        } = *op
        else {
            continue;
        };
        let preload_match = stable_callee_preloads.iter().any(|preload| {
            preload.callee_slot == callee_slot
                && preload.numeric_return_arity == Some(2)
                && preload.object_arg_param_mask == 0b10
        });
        if !preload_match {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            if trace {
                eprintln!(
                    "[lejit-packed-range-membership-metadata] site_index={i} pc={} callee_slot={callee_slot} preload_match=true stack=unavailable action=refuse",
                    parsed[i].0
                );
            }
            continue;
        };
        if stack.len() < 3 {
            if trace {
                eprintln!(
                    "[lejit-packed-range-membership-metadata] site_index={i} pc={} callee_slot={callee_slot} preload_match=true stack_len={} action=refuse",
                    parsed[i].0,
                    stack.len()
                );
            }
            continue;
        }
        let callee_index = stack.len() - 3;
        let receiver_origin = stack[callee_index + 2];
        let Origin::Local(receiver_slot) = receiver_origin else {
            if trace {
                eprintln!(
                    "[lejit-packed-range-membership-metadata] site_index={i} pc={} callee_slot={callee_slot} preload_match=true callee_origin={:?} arg0_origin={:?} arg1_origin={:?} action=refuse",
                    parsed[i].0,
                    stack[callee_index],
                    stack[callee_index + 1],
                    receiver_origin
                );
            }
            continue;
        };
        if trace {
            eprintln!(
                "[lejit-packed-range-membership-metadata] site_index={i} pc={} callee_slot={callee_slot} receiver_slot={receiver_slot} action=publish",
                parsed[i].0
            );
        }
        push_unique_sorted(&mut slots, receiver_slot);
    }
    slots
}

pub(super) fn packed_range_membership_call_receiver_slot_at(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Option<u16> {
    let (
        _,
        ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        },
    ) = parsed.get(site_index).copied()?
    else {
        return None;
    };
    if !stable_callee_preloads.iter().any(|preload| {
        preload.callee_slot == callee_slot
            && preload.numeric_return_arity == Some(2)
            && preload.object_arg_param_mask == 0b10
    }) {
        return None;
    }
    let stack = simulate_block_stack(&parsed[..site_index])?;
    if stack.len() < 3 {
        return None;
    }
    let callee_index = stack.len() - 3;
    match stack[callee_index + 2] {
        Origin::Local(slot) if !local_written_before_site(parsed, site_index, slot) => Some(slot),
        _ => None,
    }
}

fn local_written_before_site(parsed: &[(usize, ParsedOp)], site_index: usize, slot: u16) -> bool {
    parsed[..site_index].iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if *write_slot == slot
        )
    })
}

pub(super) fn site135_packed_read_bounds_prototype_fact(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    receiver_slot: Option<u16>,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "receiver=none".to_string();
    };
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return "expr_stack=unavailable".to_string();
    };
    if stack.len() < 2 {
        return format!("expr_stack=too-shallow depth={}", stack.len());
    }
    let index_origin = &stack[stack.len() - 1];
    let Some(index) = index_origin.affine_index else {
        return "index_affine=none".to_string();
    };
    let upper_bound = affine_exclusive_upper_bound_for_slot(parsed, index.slot);
    let same_receiver_upper = matches!(
        upper_bound,
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    let mut compare_evidence = "none".to_string();
    for i in 0..site_index {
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
        let Some(compare_stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        if compare_stack.len() < 2 {
            continue;
        }
        let lhs = &compare_stack[compare_stack.len() - 2];
        let rhs = &compare_stack[compare_stack.len() - 1];
        let lhs_matches_index = lhs.affine_index
            == Some(PackedReadAffineIndex {
                slot: index.slot,
                offset: 0,
            });
        let rhs_same_receiver_length = rhs.typed_array_length_receiver_slot == Some(receiver_slot)
            || rhs.string_length_receiver_slot == Some(receiver_slot);
        if lhs_matches_index && rhs_same_receiver_length {
            compare_evidence = format!(
                "compare@{i}:{compare:?}->jump@{} lhs=index_slot:{} rhs=same_receiver_length:{}",
                i + 1,
                index.slot,
                receiver_slot
            );
            break;
        }
    }
    format!(
        "index_slot={} index_offset={} upper_bound={:?} same_receiver_upper={} compare_evidence={} helper_free_semantics=unproved-packed-array-hole-prototype",
        index.slot, index.offset, upper_bound, same_receiver_upper, compare_evidence
    )
}

pub(super) fn site135_read_edge_admission_candidate(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    local_domains: Option<&[LocalDomain]>,
    receiver_slot: Option<u16>,
    current_admitted: bool,
    current_generated_fast_path: bool,
    epoch_ref_available: bool,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "candidate=false reason=no-direct-receiver-slot action=refuse".to_string();
    };
    let alphabet = packed_read_length_preload_and_spectral_leaf_exclusion_reason(
        parsed,
        local_domains,
        Some(receiver_slot),
    );
    if alphabet != "eligible" {
        return format!("candidate=false reason=alphabet:{alphabet} action=refuse");
    }
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return "candidate=false reason=expr-stack-unavailable action=refuse".to_string();
    };
    if stack.len() < 2 {
        return format!(
            "candidate=false reason=expr-stack-too-shallow:{} action=refuse",
            stack.len()
        );
    }
    let Some(index) = stack[stack.len() - 1].affine_index else {
        return "candidate=false reason=index-affine-missing action=refuse".to_string();
    };
    let same_receiver_upper = matches!(
        affine_exclusive_upper_bound_for_slot(parsed, index.slot),
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    if !same_receiver_upper {
        return format!(
            "candidate=false reason=no-same-receiver-upper-bound receiver_slot={receiver_slot} index_slot={} action=refuse",
            index.slot
        );
    }
    let mut compare_guard = false;
    for i in 0..site_index {
        if !matches!(
            parsed[i].1,
            ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::LtI64
                | ParsedOp::LeI64
                | ParsedOp::GtI64
                | ParsedOp::GeI64
        ) || !matches!(
            parsed.get(i + 1).map(|(_, op)| *op),
            Some(ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_))
        ) {
            continue;
        }
        let Some(compare_stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        if compare_stack.len() < 2 {
            continue;
        }
        let lhs = &compare_stack[compare_stack.len() - 2];
        let rhs = &compare_stack[compare_stack.len() - 1];
        if lhs.affine_index
            == Some(PackedReadAffineIndex {
                slot: index.slot,
                offset: 0,
            })
            && (rhs.typed_array_length_receiver_slot == Some(receiver_slot)
                || rhs.string_length_receiver_slot == Some(receiver_slot))
        {
            compare_guard = true;
            break;
        }
    }
    if !compare_guard {
        return format!(
            "candidate=false reason=no-dominating-compare receiver_slot={receiver_slot} index_slot={} action=refuse",
            index.slot
        );
    }
    let action = if current_admitted && current_generated_fast_path {
        "consume-current-fast-path"
    } else if epoch_ref_available {
        "refuse-until-prototype-hole-or-deopt-contract"
    } else {
        "refuse-until-prototype-epoch-and-deopt-contract"
    };
    format!(
        "candidate=true kind=exact-spectral-read-edge receiver_slot={receiver_slot} index_slot={} current_admitted={current_admitted} generated_fast_path={current_generated_fast_path} epoch_ref_available={epoch_ref_available} action={action}",
        index.slot
    )
}

pub(super) fn site135_read_edge_admission_site_indices(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> std::collections::HashSet<usize> {
    let mut sites = std::collections::HashSet::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = stack[stack.len() - 2] else {
            continue;
        };
        if site135_exact_read_edge_candidate(parsed, i, local_domains, receiver_slot) {
            sites.insert(i);
        }
    }
    sites
}

pub(super) fn site135_prototype_hole_or_deopt_contract(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    receiver_slot: Option<u16>,
    current_admitted: bool,
    current_generated_fast_path: bool,
    epoch_ref_available: bool,
    osr_deopt_block_available: bool,
    static_deopt_sites: usize,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "contract=false reason=no-direct-receiver-slot action=refuse".to_string();
    };
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return "contract=false reason=expr-stack-unavailable action=refuse".to_string();
    };
    if stack.len() < 2 {
        return format!(
            "contract=false reason=expr-stack-too-shallow:{} action=refuse",
            stack.len()
        );
    }
    let Some(index) = stack[stack.len() - 1].affine_index else {
        return "contract=false reason=index-affine-missing action=refuse".to_string();
    };
    let same_receiver_upper = matches!(
        affine_exclusive_upper_bound_for_slot(parsed, index.slot),
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    if !same_receiver_upper {
        return format!(
            "contract=false reason=no-same-receiver-upper-bound receiver_slot={receiver_slot} index_slot={} action=refuse",
            index.slot
        );
    }
    let action = if current_generated_fast_path {
        "consume-current-generated-fast-path"
    } else if osr_deopt_block_available || static_deopt_sites > 0 {
        "derive-packed-read-deopt-consumption"
    } else if current_admitted && epoch_ref_available {
        "guarded-meta-preserves-value-but-retains-static-helper"
    } else if epoch_ref_available {
        "derive-admission-plus-deopt-materialization"
    } else {
        "derive-prototype-epoch-and-deopt-materialization"
    };
    format!(
        "contract=false receiver_slot={receiver_slot} index_slot={} same_receiver_upper=true current_admitted={current_admitted} current_generated_fast_path={current_generated_fast_path} epoch_ref_available={epoch_ref_available} osr_deopt_block_available={osr_deopt_block_available} static_deopt_sites={static_deopt_sites} guarded_meta_value_safe=true guarded_meta_sheds_static_helper=false raw_inbounds_sheds_static_helper=true raw_inbounds_parity=failed-rung212 action={action}",
        index.slot
    )
}

pub(super) fn site135_packed_read_deopt_materialization(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    receiver_slot: Option<u16>,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "materializable=false reason=no-direct-receiver-slot action=refuse".to_string();
    };
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return "materializable=false reason=expr-stack-unavailable action=refuse".to_string();
    };
    if stack.len() < 2 {
        return format!(
            "materializable=false reason=expr-stack-too-shallow:{} action=refuse",
            stack.len()
        );
    }
    let Some(index) = stack[stack.len() - 1].affine_index else {
        return "materializable=false reason=index-affine-missing action=refuse".to_string();
    };
    let same_receiver_upper = matches!(
        affine_exclusive_upper_bound_for_slot(parsed, index.slot),
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    let resume_pc = parsed
        .get(site_index)
        .map(|(pc, _)| *pc)
        .unwrap_or_default();
    let stack_depth = 2;
    format!(
        "materializable=false reason=site135-hole-prototype-miss reason_variant=Site135HolePrototypeMiss read_pc={resume_pc} resume_pc={resume_pc} stack_depth={stack_depth} required_stack=receiver_slot:{receiver_slot},index_slot:{} same_receiver_upper={same_receiver_upper} current_deopt_payload=numeric-only object_receiver_payload=missing value_stack_payload=missing index_payload=available-as-i64 blocker=value-object-stack-reconstruction action=derive-object-value-capable-deopt-payload",
        index.slot
    )
}

pub(super) fn site135_helperless_value_fallback_contract(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    receiver_slot: Option<u16>,
    epoch_ref_available: bool,
    packed_metadata_receiver_slot_available: bool,
    packed_metadata_abi_slot: Option<u16>,
    scalar_return_contract_available: bool,
    osr_scalar_i64_payload: bool,
    direct_leaf_fact_receiver_slot_available: bool,
    frame_array_metadata_receiver_slot_available: bool,
    raw_packed_read_thunk_available: bool,
    current_admitted: bool,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "fallback=false reason=no-direct-receiver-slot action=refuse".to_string();
    };
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return "fallback=false reason=expr-stack-unavailable action=refuse".to_string();
    };
    if stack.len() < 2 {
        return format!(
            "fallback=false reason=expr-stack-too-shallow:{} action=refuse",
            stack.len()
        );
    }
    let Some(index) = stack[stack.len() - 1].affine_index else {
        return "fallback=false reason=index-affine-missing action=refuse".to_string();
    };
    let same_receiver_upper = matches!(
        affine_exclusive_upper_bound_for_slot(parsed, index.slot),
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    let success_path_shape = same_receiver_upper && epoch_ref_available;
    let abi_route_shape = scalar_return_contract_available && osr_scalar_i64_payload;
    let blocker = if !same_receiver_upper {
        "same-receiver-upper-bound"
    } else if !epoch_ref_available {
        "prototype-epoch-ref"
    } else if !packed_metadata_receiver_slot_available {
        "packed-dense-metadata-publication"
    } else if !raw_packed_read_thunk_available {
        "helperless-read-thunk"
    } else if !current_admitted {
        "admission-consumption"
    } else {
        "fallback-edge-emission"
    };
    let publication_route = if packed_metadata_receiver_slot_available {
        "packed-metadata-abi"
    } else if frame_array_metadata_receiver_slot_available {
        "frame-array-packed-metadata-candidate"
    } else if direct_leaf_fact_receiver_slot_available {
        "direct-leaf-packed-facts"
    } else if abi_route_shape {
        "abi-shape-present-wrong-slot-or-receiver-set"
    } else {
        "no-current-publication-route"
    };
    let action = if success_path_shape
        && packed_metadata_receiver_slot_available
        && raw_packed_read_thunk_available
        && current_admitted
    {
        "derive-fallback-edge-emission"
    } else if success_path_shape && frame_array_metadata_receiver_slot_available {
        "derive-frame-array-runtime-publication-and-miss-path"
    } else if success_path_shape && !abi_route_shape && !direct_leaf_fact_receiver_slot_available {
        "derive-frame-array-packed-metadata-publication"
    } else if success_path_shape {
        "derive-packed-dense-metadata-or-admission"
    } else {
        "refuse-until-success-path-proof"
    };
    format!(
        "fallback=false receiver_slot={receiver_slot} index_slot={} same_receiver_upper={same_receiver_upper} epoch_ref_available={epoch_ref_available} packed_metadata_receiver_slot_available={packed_metadata_receiver_slot_available} packed_metadata_abi_slot={packed_metadata_abi_slot:?} scalar_return_contract_available={scalar_return_contract_available} osr_scalar_i64_payload={osr_scalar_i64_payload} direct_leaf_fact_receiver_slot_available={direct_leaf_fact_receiver_slot_available} frame_array_metadata_receiver_slot_available={frame_array_metadata_receiver_slot_available} publication_route={publication_route} raw_packed_read_thunk_available={raw_packed_read_thunk_available} current_admitted={current_admitted} success_path_shape={success_path_shape} miss_path=deopt-or-helper blocker={blocker} action={action}",
        index.slot
    )
}

pub(super) fn site135_raw_packed_read_consumption_contract(
    parsed: &[(usize, ParsedOp)],
    site_index: usize,
    receiver_slot: Option<u16>,
    raw_packed_read_thunk_available: bool,
    frame_array_runtime_publication_available: bool,
    current_admitted: bool,
    raw_probe_enabled: bool,
) -> String {
    let Some(receiver_slot) = receiver_slot else {
        return "consumption=false reason=no-direct-receiver-slot action=refuse".to_string();
    };
    let Some(stack) = simulate_expr_stack(&parsed[..site_index]) else {
        return "consumption=false reason=expr-stack-unavailable action=refuse".to_string();
    };
    if stack.len() < 2 {
        return format!(
            "consumption=false reason=expr-stack-too-shallow:{} action=refuse",
            stack.len()
        );
    }
    let Some(index) = stack[stack.len() - 1].affine_index else {
        return "consumption=false reason=index-affine-missing action=refuse".to_string();
    };
    let same_receiver_upper = matches!(
        affine_exclusive_upper_bound_for_slot(parsed, index.slot),
        Some(PackedReadAffineUpperBound::TypedArrayLength {
            receiver_slot: bound_receiver
        }) if bound_receiver == receiver_slot
    );
    let raw_call_emitted = raw_probe_enabled && current_admitted;
    let blocker = if !same_receiver_upper {
        "same-receiver-upper-bound"
    } else if !frame_array_runtime_publication_available {
        "frame-array-runtime-publication"
    } else if !raw_packed_read_thunk_available {
        "raw-packed-read-thunk"
    } else if !current_admitted {
        "read-edge-admission"
    } else if !raw_call_emitted {
        "raw-probe-disabled"
    } else {
        "none"
    };
    let action = if raw_call_emitted {
        "prove-parity-and-speed-before-default"
    } else if same_receiver_upper
        && frame_array_runtime_publication_available
        && raw_packed_read_thunk_available
        && !current_admitted
    {
        "derive-read-edge-admission-consumption"
    } else if same_receiver_upper && !frame_array_runtime_publication_available {
        "derive-frame-array-runtime-publication"
    } else if same_receiver_upper {
        "derive-raw-thunk-or-enable-probe"
    } else {
        "refuse-until-success-path-proof"
    };
    format!(
        "consumption=false receiver_slot={receiver_slot} index_slot={} same_receiver_upper={same_receiver_upper} frame_array_runtime_publication_available={frame_array_runtime_publication_available} raw_packed_read_thunk_available={raw_packed_read_thunk_available} raw_probe_enabled={raw_probe_enabled} current_admitted={current_admitted} raw_call_emitted={raw_call_emitted} blocker={blocker} action={action}",
        index.slot
    )
}

pub(super) fn packed_read_elision_site_indices(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> Vec<usize> {
    let slots = packed_read_elision_slots(parsed, local_domains);
    if slots.is_empty() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            if let Some(st) = simulate_block_stack(&parsed[0..i]) {
                let n = st.len();
                if n >= 2 {
                    if let Origin::Local(slot) = st[n - 2] {
                        if slots.contains(&slot) {
                            sites.push(i);
                        }
                    }
                }
            }
        }
    }
    sites
}

pub(super) fn packed_read_elision_site_indices_with_spectral_pair(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<usize> {
    let mut sites = packed_read_elision_site_indices(parsed, local_domains);
    for i in spectral_pair_packed_read_site_indices(parsed, requirements) {
        if !sites.contains(&i) {
            sites.push(i);
        }
    }
    sites.sort_unstable();
    sites
}

pub(super) fn packed_read_bounded_index_sites(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> Vec<PackedReadBoundedIndexSite> {
    let slots = packed_read_elision_slots(parsed, local_domains);
    if slots.is_empty() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(origin_stack) = simulate_block_stack(&parsed[0..i]) else {
            continue;
        };
        let Some(expr_stack) = simulate_expr_stack(&parsed[0..i]) else {
            continue;
        };
        let n = origin_stack.len();
        if n < 2 || expr_stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = origin_stack[n - 2] else {
            continue;
        };
        if !slots.contains(&receiver_slot) {
            continue;
        }
        let index_expr = &expr_stack[expr_stack.len() - 1];
        let (mask, index_slot_bound) = if let Some(mask) = index_expr.bitand_mask {
            let index_slot_bound = if let Origin::Local(slot) = index_expr.origin {
                matches!(local_mask_assignment_bound(parsed, slot), Some(local_mask) if local_mask == mask)
                    .then_some(slot)
            } else {
                None
            };
            (mask, index_slot_bound)
        } else if let Some(PackedReadAffineIndex { slot, offset: 0 }) = index_expr.affine_index {
            let Some(mask) = local_mask_assignment_bound(parsed, slot) else {
                continue;
            };
            (mask, Some(slot))
        } else {
            continue;
        };
        sites.push(PackedReadBoundedIndexSite {
            site_index: i,
            receiver_slot,
            mask,
            index_slot_bound,
        });
    }
    sites
}

pub(super) fn packed_read_bounded_index_sites_with_spectral_pair(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<PackedReadBoundedIndexSite> {
    if requirements.is_empty() {
        return packed_read_bounded_index_sites(parsed, local_domains);
    }
    let slots = packed_read_elision_slots_with_spectral_pair(parsed, local_domains, requirements);
    if slots.is_empty() {
        return Vec::new();
    }
    let allowed_sites: std::collections::HashSet<usize> =
        packed_read_elision_site_indices_with_spectral_pair(parsed, local_domains, requirements)
            .into_iter()
            .collect();
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if !allowed_sites.contains(&i) {
            continue;
        }
        let Some(origin_stack) = simulate_block_stack(&parsed[0..i]) else {
            continue;
        };
        let Some(expr_stack) = simulate_expr_stack(&parsed[0..i]) else {
            continue;
        };
        let n = origin_stack.len();
        if n < 2 || expr_stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = origin_stack[n - 2] else {
            continue;
        };
        if !slots.contains(&receiver_slot) {
            continue;
        }
        let index_expr = &expr_stack[expr_stack.len() - 1];
        let (mask, index_slot_bound) = if let Some(mask) = index_expr.bitand_mask {
            let index_slot_bound = if let Origin::Local(slot) = index_expr.origin {
                matches!(local_mask_assignment_bound(parsed, slot), Some(local_mask) if local_mask == mask)
                    .then_some(slot)
            } else {
                None
            };
            (mask, index_slot_bound)
        } else if let Some(PackedReadAffineIndex { slot, offset: 0 }) = index_expr.affine_index {
            let Some(mask) = local_mask_assignment_bound(parsed, slot) else {
                continue;
            };
            (mask, Some(slot))
        } else {
            continue;
        };
        sites.push(PackedReadBoundedIndexSite {
            site_index: i,
            receiver_slot,
            mask,
            index_slot_bound,
        });
    }
    sites
}

pub(super) fn packed_read_strict_inbounds_site_indices(
    bounded_sites: &[PackedReadBoundedIndexSite],
) -> std::collections::HashSet<usize> {
    bounded_sites
        .iter()
        .filter(|site| matches!(site.mask, PackedReadIndexMask::I32(_)))
        .map(|site| site.site_index)
        .collect()
}

pub(super) fn local_mask_assignment_bound(
    parsed: &[(usize, ParsedOp)],
    slot: u16,
) -> Option<PackedReadIndexMask> {
    let mut bound = None;
    let mut saw_assignment = false;
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot) {
            continue;
        }
        saw_assignment = true;
        let stack = simulate_expr_stack(&parsed[..i])?;
        let mask = stack.last()?.bitand_mask?;
        match bound {
            Some(existing) if existing != mask => return None,
            Some(_) => {}
            None => bound = Some(mask),
        }
    }
    saw_assignment.then_some(bound?)
}

pub(super) fn packed_read_affine_index_sites(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> Vec<PackedReadAffineIndexSite> {
    let slots = packed_read_elision_slots(parsed, local_domains);
    if slots.is_empty() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(origin_stack) = simulate_block_stack(&parsed[0..i]) else {
            continue;
        };
        let Some(expr_stack) = simulate_expr_stack(&parsed[0..i]) else {
            continue;
        };
        let n = origin_stack.len();
        if n < 2 || expr_stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = origin_stack[n - 2] else {
            continue;
        };
        if !slots.contains(&receiver_slot) {
            continue;
        }
        let Some(index) = expr_stack[expr_stack.len() - 1].affine_index else {
            continue;
        };
        sites.push(PackedReadAffineIndexSite {
            site_index: i,
            receiver_slot,
            index,
        });
    }
    sites
}

pub(super) fn packed_read_affine_index_sites_with_spectral_pair(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<PackedReadAffineIndexSite> {
    if requirements.is_empty() {
        return packed_read_affine_index_sites(parsed, local_domains);
    }
    let slots = packed_read_elision_slots_with_spectral_pair(parsed, local_domains, requirements);
    if slots.is_empty() {
        return Vec::new();
    }
    let allowed_sites: std::collections::HashSet<usize> =
        packed_read_elision_site_indices_with_spectral_pair(parsed, local_domains, requirements)
            .into_iter()
            .collect();
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if !allowed_sites.contains(&i) {
            continue;
        }
        let Some(origin_stack) = simulate_block_stack(&parsed[0..i]) else {
            continue;
        };
        let Some(expr_stack) = simulate_expr_stack(&parsed[0..i]) else {
            continue;
        };
        let n = origin_stack.len();
        if n < 2 || expr_stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = origin_stack[n - 2] else {
            continue;
        };
        if !slots.contains(&receiver_slot) {
            continue;
        }
        let Some(index) = expr_stack[expr_stack.len() - 1].affine_index else {
            continue;
        };
        sites.push(PackedReadAffineIndexSite {
            site_index: i,
            receiver_slot,
            index,
        });
    }
    sites
}

pub(super) fn packed_read_affine_index_groups(
    sites: &[PackedReadAffineIndexSite],
) -> Vec<PackedReadAffineIndexGroup> {
    let mut groups: Vec<PackedReadAffineIndexGroup> = Vec::new();
    for site in sites {
        if site.index.offset < 0 {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|group| {
            group.receiver_slot == site.receiver_slot && group.index_slot == site.index.slot
        }) {
            group.max_non_negative_offset = group.max_non_negative_offset.max(site.index.offset);
            group.site_indices.push(site.site_index);
        } else {
            groups.push(PackedReadAffineIndexGroup {
                receiver_slot: site.receiver_slot,
                index_slot: site.index.slot,
                max_non_negative_offset: site.index.offset,
                site_indices: vec![site.site_index],
            });
        }
    }
    groups.sort_by_key(|group| (group.receiver_slot, group.index_slot));
    groups
}

pub(super) fn typed_array_length_bound_index_sites(parsed: &[(usize, ParsedOp)]) -> Vec<usize> {
    let sites = typed_array_affine_index_sites(parsed);
    if sites.is_empty() {
        return Vec::new();
    }
    let groups = packed_read_affine_index_groups(&sites);
    let proofs = packed_read_affine_loop_bound_proofs(parsed, &groups);
    sites
        .into_iter()
        .filter(|site| {
            site.index.offset == 0
                && proofs.iter().any(|proof| {
                    proof.receiver_slot == site.receiver_slot
                        && proof.index_slot == site.index.slot
                        && proof.max_non_negative_offset == 0
                        && matches!(
                            proof.exclusive_upper_bound,
                            PackedReadAffineUpperBound::TypedArrayLength { receiver_slot }
                                if receiver_slot == site.receiver_slot
                        )
                })
        })
        .map(|site| site.site_index)
        .collect()
}

pub(super) fn typed_array_reduction_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<TypedArrayReductionSite> {
    let affine_sites = typed_array_affine_index_sites(parsed);
    if affine_sites.is_empty() {
        return Vec::new();
    }
    let bound_sites: std::collections::HashSet<usize> =
        typed_array_length_bound_index_sites(parsed)
            .into_iter()
            .collect();
    let mut reductions = Vec::new();

    for site in affine_sites {
        let i = site.site_index;
        if i < 3 || i + 4 >= parsed.len() {
            continue;
        }
        let ParsedOp::LoadLocal(accumulator_slot) = parsed[i - 3].1 else {
            continue;
        };
        if !matches!(parsed[i - 2].1, ParsedOp::LoadLocal(slot) if slot == site.receiver_slot) {
            continue;
        }
        if !matches!(parsed[i - 1].1, ParsedOp::LoadLocal(slot) if slot == site.index.slot) {
            continue;
        }
        if !matches!(parsed[i + 1].1, ParsedOp::Add) {
            continue;
        }
        if !matches!(parsed[i + 2].1, ParsedOp::Dup) {
            continue;
        }
        if !matches!(parsed[i + 3].1, ParsedOp::StoreLocal(slot) if slot == accumulator_slot) {
            continue;
        }
        if !matches!(parsed[i + 4].1, ParsedOp::Pop) {
            continue;
        }
        reductions.push(TypedArrayReductionSite {
            get_index_site: i,
            add_site: i + 1,
            receiver_slot: site.receiver_slot,
            index_slot: site.index.slot,
            index_offset: site.index.offset,
            accumulator_slot,
            bound_elided: bound_sites.contains(&i),
        });
    }

    reductions
}

pub(super) fn typed_array_direct_entry_candidates(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Vec<TypedArrayDirectEntryCandidate> {
    typed_array_reduction_sites(parsed)
        .into_iter()
        .filter_map(|site| {
            let kind = typed_array_kind_specs
                .iter()
                .find(|spec| spec.receiver_slot == site.receiver_slot)
                .map(|spec| spec.kind)?;
            Some(TypedArrayDirectEntryCandidate {
                get_index_site: site.get_index_site,
                add_site: site.add_site,
                receiver_slot: site.receiver_slot,
                index_slot: site.index_slot,
                accumulator_slot: site.accumulator_slot,
                kind,
                bound_elided: site.bound_elided,
            })
        })
        .collect()
}

pub(super) fn entry_stable_typed_array_kind_specs(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Vec<TypedArrayKindSpec> {
    let written_receiver_slots: std::collections::HashSet<u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        })
        .collect();
    typed_array_kind_specs
        .iter()
        .copied()
        .filter(|spec| !written_receiver_slots.contains(&spec.receiver_slot))
        .collect()
}

pub(super) fn typed_array_affine_index_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<PackedReadAffineIndexSite> {
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        if !matches!(parsed[i].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some(origin_stack) = simulate_block_stack(&parsed[0..i]) else {
            continue;
        };
        let Some(expr_stack) = simulate_expr_stack(&parsed[0..i]) else {
            continue;
        };
        let n = origin_stack.len();
        if n < 2 || expr_stack.len() < 2 {
            continue;
        }
        let Origin::Local(receiver_slot) = origin_stack[n - 2] else {
            continue;
        };
        let Some(index) = expr_stack[expr_stack.len() - 1].affine_index else {
            continue;
        };
        sites.push(PackedReadAffineIndexSite {
            site_index: i,
            receiver_slot,
            index,
        });
    }
    sites
}

pub(super) fn packed_read_affine_loop_bound_proofs(
    parsed: &[(usize, ParsedOp)],
    groups: &[PackedReadAffineIndexGroup],
) -> Vec<PackedReadAffineLoopBoundProof> {
    let mut proofs = Vec::new();
    for group in groups {
        let Some(exclusive_upper_bound) =
            affine_exclusive_upper_bound_for_slot(parsed, group.index_slot)
        else {
            continue;
        };
        match exclusive_upper_bound {
            PackedReadAffineUpperBound::TypedArrayLength { receiver_slot } => {
                if receiver_slot != group.receiver_slot {
                    continue;
                }
            }
            PackedReadAffineUpperBound::StringLength { .. } => continue,
            _ => {}
        }
        if !exclusive_upper_bound.can_fit_offset(group.max_non_negative_offset) {
            continue;
        }
        proofs.push(PackedReadAffineLoopBoundProof {
            receiver_slot: group.receiver_slot,
            index_slot: group.index_slot,
            max_non_negative_offset: group.max_non_negative_offset,
            exclusive_upper_bound,
        });
    }
    proofs.sort_by_key(|proof| (proof.receiver_slot, proof.index_slot));
    proofs
}

pub(super) fn packed_read_affine_loop_bound_proofs_with_spectral_pair(
    parsed: &[(usize, ParsedOp)],
    groups: &[PackedReadAffineIndexGroup],
    requirements: &[SpectralPairLengthFactRequirement],
) -> Vec<PackedReadAffineLoopBoundProof> {
    let mut proofs = packed_read_affine_loop_bound_proofs(parsed, groups);
    for group in groups {
        if proofs.iter().any(|proof| {
            proof.receiver_slot == group.receiver_slot && proof.index_slot == group.index_slot
        }) {
            continue;
        }
        let Some(exclusive_upper_bound) =
            spectral_pair_affine_upper_bound_for_group(parsed, group, requirements)
        else {
            continue;
        };
        if !exclusive_upper_bound.can_fit_offset(group.max_non_negative_offset) {
            continue;
        }
        proofs.push(PackedReadAffineLoopBoundProof {
            receiver_slot: group.receiver_slot,
            index_slot: group.index_slot,
            max_non_negative_offset: group.max_non_negative_offset,
            exclusive_upper_bound,
        });
    }
    proofs.sort_by_key(|proof| (proof.receiver_slot, proof.index_slot));
    proofs
}

fn spectral_pair_affine_upper_bound_for_group(
    parsed: &[(usize, ParsedOp)],
    group: &PackedReadAffineIndexGroup,
    requirements: &[SpectralPairLengthFactRequirement],
) -> Option<PackedReadAffineUpperBound> {
    if group.max_non_negative_offset != 0 {
        return None;
    }
    requirements.iter().find_map(|requirement| {
        if requirement.bound_receiver_slot != group.receiver_slot {
            return None;
        }
        if !group
            .site_indices
            .iter()
            .all(|site| *site < requirement.setindex_site_index)
        {
            return None;
        }
        let bound_upvalue_slot = match parsed.get(requirement.bound_site_index).map(|(_, op)| op) {
            Some(ParsedOp::LocalCapturedUpvalueLt {
                rhs_upvalue_slot, ..
            }) => *rhs_upvalue_slot,
            _ => return None,
        };
        let read_index_has_same_bound = group.site_indices.iter().any(|site| {
            parsed[..*site].iter().any(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::LocalCapturedUpvalueLt {
                        lhs_local_slot,
                        rhs_upvalue_slot,
                        ..
                    } if *lhs_local_slot == group.index_slot
                        && *rhs_upvalue_slot == bound_upvalue_slot
                )
            })
        });
        read_index_has_same_bound.then_some(PackedReadAffineUpperBound::SpectralPairLength {
            write_receiver_slot: requirement.write_receiver_slot,
            bound_site_index: requirement.bound_site_index,
            setindex_site_index: requirement.setindex_site_index,
        })
    })
}

impl PackedReadAffineUpperBound {
    fn can_fit_offset(self, max_offset: i32) -> bool {
        match self {
            PackedReadAffineUpperBound::Constant(bound) => {
                bound > 0 && bound.checked_add(max_offset).is_some()
            }
            PackedReadAffineUpperBound::LocalMinusI32 { subtrahend, .. } => {
                subtrahend >= 0 && subtrahend.checked_sub(max_offset).is_some()
            }
            PackedReadAffineUpperBound::TypedArrayLength { .. } => max_offset == 0,
            PackedReadAffineUpperBound::StringLength { .. } => max_offset == 0,
            PackedReadAffineUpperBound::SpectralPairLength { .. } => max_offset == 0,
        }
    }
}

pub(super) fn packed_read_affine_index_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
    fast_sites: &std::collections::HashSet<usize>,
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for &site in fast_sites {
        let Some(expr_stack) = simulate_expr_stack(&parsed[..site]) else {
            continue;
        };
        let Some(index_expr) = expr_stack.last() else {
            continue;
        };
        if index_expr.affine_index.is_none() {
            continue;
        }
        out.extend(index_expr.safe_i64_guard_op_sites.iter().copied());
    }
    out
}

pub(super) fn packed_read_affine_index_value_materialization_elision_sites(
    parsed: &[(usize, ParsedOp)],
    fast_sites: &std::collections::HashSet<usize>,
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for &site in fast_sites {
        if site == 0 || !matches!(parsed[site].1, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let op_site = site - 1;
        if !matches!(
            parsed[op_site].1,
            ParsedOp::Add | ParsedOp::AddI64 | ParsedOp::Sub | ParsedOp::SubI64
        ) {
            continue;
        }
        let Some(expr_stack) = simulate_expr_stack(&parsed[..site]) else {
            continue;
        };
        let Some(index_expr) = expr_stack.last() else {
            continue;
        };
        if index_expr.affine_index.is_some()
            && index_expr.safe_i64_guard_op_sites.contains(&op_site)
        {
            out.insert(op_site);
        }
    }
    out
}

pub(super) fn packed_read_masked_index_guard_candidate_sites(
    parsed: &[(usize, ParsedOp)],
    bounded_sites: &[PackedReadBoundedIndexSite],
) -> Vec<usize> {
    let mut out = Vec::new();
    for site in bounded_sites {
        let Some(expr_stack) = simulate_expr_stack(&parsed[..site.site_index]) else {
            continue;
        };
        let Some(index_expr) = expr_stack.last() else {
            continue;
        };
        if index_expr.bitand_mask != Some(site.mask) {
            continue;
        }
        for op_site in &index_expr.masked_index_guard_op_sites {
            if !out.contains(&op_site.site_index) {
                out.push(op_site.site_index);
            }
        }
    }
    out.sort_unstable();
    out
}

pub(super) fn packed_read_masked_index_bound_requirements(
    parsed: &[(usize, ParsedOp)],
    bounded_sites: &[PackedReadBoundedIndexSite],
) -> Vec<PackedReadMaskedIndexBoundRequirement> {
    let mut out = Vec::new();
    for site in bounded_sites {
        let Some(expr_stack) = simulate_expr_stack(&parsed[..site.site_index]) else {
            continue;
        };
        let Some(index_expr) = expr_stack.last() else {
            continue;
        };
        let Some(index_expr) = packed_read_masked_index_requirement_expr(parsed, site, index_expr)
        else {
            continue;
        };
        if index_expr.bitand_mask != Some(site.mask)
            || index_expr.masked_index_guard_op_sites.is_empty()
        {
            continue;
        }
        let mut operand_slots = index_expr.locals.clone();
        if let PackedReadIndexMask::Local(mask_slot) = site.mask {
            operand_slots.retain(|slot| *slot != mask_slot);
        }
        operand_slots.sort_unstable();
        operand_slots.dedup();

        let mut operand_bounds = Vec::new();
        for operand_slot in &operand_slots {
            if let Some(exclusive_upper_bound) =
                affine_exclusive_upper_bound_for_slot(parsed, *operand_slot)
            {
                operand_bounds.push(PackedReadMaskedIndexOperandBound {
                    operand_slot: *operand_slot,
                    exclusive_upper_bound,
                });
            }
        }
        if let (Some(index_slot_bound), PackedReadIndexMask::I32(mask)) =
            (site.index_slot_bound, site.mask)
        {
            if mask >= 0
                && operand_slots.contains(&index_slot_bound)
                && !operand_bounds
                    .iter()
                    .any(|bound| bound.operand_slot == index_slot_bound)
            {
                operand_bounds.push(PackedReadMaskedIndexOperandBound {
                    operand_slot: index_slot_bound,
                    exclusive_upper_bound: PackedReadAffineUpperBound::Constant(mask + 1),
                });
            }
        }
        operand_bounds.sort_by_key(|bound| bound.operand_slot);
        let guard_sites = index_expr
            .masked_index_guard_op_sites
            .iter()
            .filter_map(|site| {
                let op = match parsed.get(site.site_index).map(|(_, op)| *op) {
                    Some(ParsedOp::Add | ParsedOp::AddI64) => PackedReadMaskedIndexGuardOp::Add,
                    Some(ParsedOp::Sub | ParsedOp::SubI64) => PackedReadMaskedIndexGuardOp::Sub,
                    Some(ParsedOp::Mul | ParsedOp::MulI64) => PackedReadMaskedIndexGuardOp::Mul,
                    Some(ParsedOp::BitXor) => PackedReadMaskedIndexGuardOp::Xor,
                    _ => return None,
                };
                Some(PackedReadMaskedIndexGuardSite {
                    site_index: site.site_index,
                    op,
                    operand_slots: site.operand_slots.clone(),
                })
            })
            .collect();
        let guard_site_indices = index_expr
            .masked_index_guard_op_sites
            .iter()
            .map(|site| site.site_index)
            .collect();

        out.push(PackedReadMaskedIndexBoundRequirement {
            read_site_index: site.site_index,
            receiver_slot: site.receiver_slot,
            mask: site.mask,
            guard_site_indices,
            guard_sites,
            operand_slots,
            operand_bounds,
        });
    }
    out.sort_by_key(|req| req.read_site_index);
    out
}

fn packed_read_masked_index_requirement_expr(
    parsed: &[(usize, ParsedOp)],
    site: &PackedReadBoundedIndexSite,
    index_expr: &ExprOrigin,
) -> Option<ExprOrigin> {
    if index_expr.bitand_mask == Some(site.mask) {
        return Some(index_expr.clone());
    }
    let slot = site.index_slot_bound?;
    for i in (0..site.site_index).rev() {
        if !matches!(parsed[i].1, ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) if s == slot) {
            continue;
        }
        let stack = simulate_expr_stack(&parsed[..i])?;
        let stored = stack.last()?;
        if stored.bitand_mask == Some(site.mask) {
            return Some(stored.clone());
        }
    }
    None
}

pub(super) fn packed_read_local_mask_assignment_safe_i64_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
    bounded_sites: &[PackedReadBoundedIndexSite],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    let bounded_index_slots: std::collections::HashSet<u16> = bounded_sites
        .iter()
        .filter_map(|site| site.index_slot_bound)
        .collect();
    if bounded_index_slots.is_empty() {
        return out;
    }
    for i in 0..parsed.len() {
        let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[i].1 else {
            continue;
        };
        if !bounded_index_slots.contains(&slot) {
            continue;
        }
        let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
            continue;
        };
        let Some(top) = stack.last() else {
            continue;
        };
        if top.bitand_mask.is_some() {
            out.extend(top.safe_i64_guard_op_sites.iter().copied());
        }
    }
    out
}

pub(super) fn packed_read_i64_reduction_receiver_slots(
    parsed: &[(usize, ParsedOp)],
    sites: &std::collections::HashSet<usize>,
) -> Vec<u16> {
    let mut slots = Vec::new();
    for &site in sites {
        let Some(stack) = simulate_block_stack(&parsed[..site]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        if let Origin::Local(slot) = stack[stack.len() - 2] {
            if !slots.contains(&slot) {
                slots.push(slot);
            }
        }
    }
    slots.sort_unstable();
    slots
}
