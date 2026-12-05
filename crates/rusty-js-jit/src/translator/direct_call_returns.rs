use super::admission_types::ParsedOp;
use super::direct_call_facts::{
    direct_call_leaf_arity, DirectCallLeaf, DirectCallLeafSpec, StableCalleePreloadSpec,
};
use super::helper_scanner_classifiers::scanner_codeunit_predicate_chain_pcs;
use rusty_js_bytecode::compiler::LocalDescriptor;
use std::collections::HashSet;

pub(super) fn direct_call_numeric_return_store_sites(
    parsed: &[(usize, ParsedOp)],
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Vec<(usize, u16, u16)> {
    let numeric_callee_arities = stable_callee_preloads
        .iter()
        .filter_map(|spec| {
            spec.numeric_return_arity
                .map(|arity| (spec.callee_slot, arity))
        })
        .collect::<HashSet<_>>();
    if numeric_callee_arities.is_empty() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect { arity, callee_slot } = parsed[i].1 else {
            continue;
        };
        if !numeric_callee_arities.contains(&(callee_slot, arity)) {
            continue;
        }
        if let ParsedOp::StoreLocal(dst_slot) | ParsedOp::InitLocal(dst_slot) = parsed[i + 1].1 {
            sites.push((parsed[i].0, callee_slot, dst_slot));
        }
    }
    sites
}

pub(super) fn direct_call1_object_return_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        let next = if matches!(parsed[i + 1].1, ParsedOp::IcMethodResolve(_)) {
            parsed.get(i + 2).map(|(_, op)| op)
        } else {
            parsed.get(i + 1).map(|(_, op)| op)
        };
        match next {
            Some(ParsedOp::StoreLocal(dst_slot)) | Some(ParsedOp::InitLocal(dst_slot)) => {
                sites.push((parsed[i].0, callee_slot, *dst_slot));
            }
            Some(ParsedOp::IcMethodCall(_)) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            Some(ParsedOp::FunctionCallMethod { .. }) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            Some(ParsedOp::CallDirect { arity: 1, .. }) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            Some(ParsedOp::InitPropStaticObject { .. }) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            Some(ParsedOp::Return) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            _ => {}
        }
    }
    sites
}

pub(super) fn direct_call1_stack_fed_direct_call_object_return_sites(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
) -> Vec<(usize, u16, u16)> {
    let scanner_codeunit_predicate_chain_pcs = scanner_codeunit_predicate_chain_pcs(parsed, locals);
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        if let ParsedOp::CallDirect {
            arity: 1,
            callee_slot: consumer_slot,
        } = parsed[i + 1].1
        {
            if scanner_codeunit_predicate_chain_pcs.contains(&parsed[i].0) {
                continue;
            }
            sites.push((parsed[i].0, callee_slot, consumer_slot));
        }
    }
    sites
}

pub(super) fn direct_call1_object_return_nonnull_guard_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        let (ParsedOp::StoreLocal(dst_slot) | ParsedOp::InitLocal(dst_slot)) = parsed[i + 1].1
        else {
            continue;
        };
        for j in (i + 2)..parsed.len().saturating_sub(2) {
            if matches!(
                parsed[j].1,
                ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef
            ) {
                break;
            }
            if matches!(parsed[j].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == dst_slot)
            {
                break;
            }
            if !matches!(parsed[j].1, ParsedOp::LoadLocal(slot) if slot == dst_slot) {
                continue;
            }
            if matches!(parsed[j + 1].1, ParsedOp::PushNull)
                && matches!(
                    parsed[j + 2].1,
                    ParsedOp::Eq | ParsedOp::StrictEq | ParsedOp::Ne | ParsedOp::StrictNe
                )
                && !parsed[j + 3..].iter().any(|(_, later_op)| {
                    matches!(later_op, ParsedOp::LoadLocal(slot) if *slot == dst_slot)
                })
            {
                sites.push((parsed[i].0, callee_slot, dst_slot));
            }
            break;
        }
    }
    sites
}

pub(super) fn direct_call2_object_return_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        match parsed.get(i + 1).map(|(_, op)| op) {
            Some(ParsedOp::StoreLocal(dst_slot)) | Some(ParsedOp::InitLocal(dst_slot)) => {
                sites.push((parsed[i].0, callee_slot, *dst_slot));
            }
            Some(ParsedOp::IcMethodCall(_)) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            _ => {}
        }
    }
    sites
}

pub(super) fn direct_call3_object_return_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 3,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        match parsed.get(i + 1).map(|(_, op)| op) {
            Some(ParsedOp::Return) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            _ => {}
        }
    }
    sites
}

pub(super) fn numeric_direct_call2_leaf_callee_slots(
    direct_call_leafs: &[DirectCallLeafSpec],
) -> HashSet<u16> {
    direct_call_leafs
        .iter()
        .filter(|spec| direct_call_leaf_arity(spec.leaf) == 2)
        .filter(|spec| {
            matches!(
                spec.leaf,
                DirectCallLeaf::Arg0AddArg1
                    | DirectCallLeaf::Arg0PackedSumArg1
                    | DirectCallLeaf::Arg0Arg1SpectralNormA
                    | DirectCallLeaf::Arg0Arg1AffineDiv { .. }
                    | DirectCallLeaf::PredicateObjObj
                    | DirectCallLeaf::PredicateObjNum
            )
        })
        .map(|spec| spec.callee_slot)
        .collect()
}
