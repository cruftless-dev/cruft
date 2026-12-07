use super::admission_sim::{simulate_block_stack, simulate_expr_stack};
use super::admission_types::{Origin, ParsedOp};
use super::affine_proofs::{
    affine_exclusive_upper_bound_for_slot, local_bitand_mask_slots_in_region,
};
use super::object_rmw_contracts::MaskedAccumulatorU30Guard;

pub(super) fn masked_accumulator_u30_guards(
    parsed: &[(usize, ParsedOp)],
    packed_read_i64_sites: &std::collections::HashSet<usize>,
) -> Vec<MaskedAccumulatorU30Guard> {
    let mut out = Vec::new();
    for bitand_idx in 0..parsed.len() {
        if !matches!(parsed[bitand_idx].1, ParsedOp::BitAnd) {
            continue;
        }
        if bitand_idx + 2 >= parsed.len() || !matches!(parsed[bitand_idx + 1].1, ParsedOp::Dup) {
            continue;
        }
        let ParsedOp::StoreLocal(accumulator_slot) = parsed[bitand_idx + 2].1 else {
            continue;
        };
        if !matches!(
            parsed.get(bitand_idx.wrapping_sub(1)).map(|(_, op)| op),
            Some(ParsedOp::PushI32(1_073_741_823))
        ) {
            continue;
        }

        let mut start = 0;
        for j in (0..bitand_idx).rev() {
            if matches!(
                parsed[j].1,
                ParsedOp::StoreLocal(_)
                    | ParsedOp::InitLocal(_)
                    | ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::Pop
            ) {
                start = j + 1;
                break;
            }
        }

        let mut receiver_slots = Vec::new();
        let mut add_site_indices = Vec::new();
        let mut rejected = false;
        for add_idx in start..bitand_idx {
            if !matches!(parsed[add_idx].1, ParsedOp::Add) {
                continue;
            }
            if add_idx == 0 || !matches!(parsed[add_idx - 1].1, ParsedOp::GetIndexOnObject) {
                continue;
            }
            let get_index_site = add_idx - 1;
            if !packed_read_i64_sites.contains(&get_index_site) {
                rejected = true;
                break;
            }
            let Some(stack) = simulate_block_stack(&parsed[..get_index_site]) else {
                rejected = true;
                break;
            };
            if stack.len() < 2 {
                rejected = true;
                break;
            }
            let Origin::Local(receiver_slot) = stack[stack.len() - 2] else {
                rejected = true;
                break;
            };
            super::push_unique_sorted(&mut receiver_slots, receiver_slot);
            add_site_indices.push(add_idx);
        }
        if rejected
            || receiver_slots.is_empty()
            || add_site_indices.is_empty()
            || add_site_indices.len() > 8
        {
            continue;
        }
        out.push(MaskedAccumulatorU30Guard {
            accumulator_slot,
            receiver_slots,
            add_site_indices,
        });
    }
    out.sort_by_key(|guard| guard.accumulator_slot);
    out.dedup();
    out
}

pub(super) fn pure_numeric_masked_accumulator_guard_elision_sites(
    parsed: &[(usize, ParsedOp)],
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::GetIndexOnObject
                | ParsedOp::SetIndexOnObject
                | ParsedOp::GetPropOnObject(_)
                | ParsedOp::SetPropOnObject(_)
                | ParsedOp::IcPropertyGet(_)
                | ParsedOp::IcMethodResolve(_)
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::HostNativeMethod1ObjRet { .. }
                | ParsedOp::HostNativeMethod2ObjRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::ArrayIsArrayStatic
                | ParsedOp::HostNativeMethod1String { .. }
                | ParsedOp::HostNativeMethod2String { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod2StringLenDirect { .. }
                | ParsedOp::HostNativeMethod4String { .. }
                | ParsedOp::HostNativeObjectMethod0 { .. }
                | ParsedOp::HostNativeObjectMethod1String { .. }
                | ParsedOp::HostNativeConstructor1ObjRet { .. }
                | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
        )
    }) {
        return out;
    }

    for bitand_idx in 0..parsed.len() {
        if !matches!(parsed[bitand_idx].1, ParsedOp::BitAnd) {
            continue;
        }
        if bitand_idx + 2 >= parsed.len() || !matches!(parsed[bitand_idx + 1].1, ParsedOp::Dup) {
            continue;
        }
        let ParsedOp::StoreLocal(accumulator_slot) = parsed[bitand_idx + 2].1 else {
            continue;
        };
        if !matches!(
            parsed.get(bitand_idx.wrapping_sub(1)).map(|(_, op)| op),
            Some(ParsedOp::PushI32(1_073_741_823))
        ) {
            continue;
        }
        let Some(expr_stack) = simulate_expr_stack(&parsed[..bitand_idx]) else {
            continue;
        };
        if expr_stack.len() < 2 {
            continue;
        }
        let lhs = &expr_stack[expr_stack.len() - 2];
        let rhs = &expr_stack[expr_stack.len() - 1];
        let masked_expr = if rhs.const_i32 == Some(1_073_741_823) {
            lhs
        } else if lhs.const_i32 == Some(1_073_741_823) {
            rhs
        } else {
            continue;
        };
        if masked_expr.masked_index_guard_op_sites.is_empty() {
            continue;
        }
        let mask_slots = local_bitand_mask_slots_in_region(parsed, 0, bitand_idx);
        if !masked_expr.locals.iter().all(|slot| {
            *slot == accumulator_slot
                || mask_slots.contains(slot)
                || affine_exclusive_upper_bound_for_slot(parsed, *slot).is_some()
        }) {
            continue;
        }
        for site in &masked_expr.masked_index_guard_op_sites {
            if matches!(
                parsed.get(site.site_index).map(|(_, op)| op),
                Some(ParsedOp::Add | ParsedOp::AddI64 | ParsedOp::Mul | ParsedOp::MulI64)
            ) {
                out.insert(site.site_index);
            }
        }
    }
    out
}
