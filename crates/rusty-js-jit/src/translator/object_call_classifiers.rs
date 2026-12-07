use super::admission_sim::simulate_block_stack;
use super::admission_types::{Origin, ParsedOp};
use super::direct_call_facts::DirectCallLeaf;
use std::collections::HashSet;

pub(super) fn object_receiver_slots_in_block(parsed: &[(usize, ParsedOp)]) -> HashSet<u16> {
    let mut object_slots = HashSet::new();
    for (_, _, slot) in direct_call0_object_return_store_sites(parsed) {
        if slot != u16::MAX {
            object_slots.insert(slot);
        }
    }
    for i in 0..parsed.len() {
        if !matches!(
            parsed[i].1,
            ParsedOp::GetIndexOnObject | ParsedOp::GetPropOnObject(_)
        ) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        if let Origin::Local(slot) = stack[stack.len() - 2] {
            object_slots.insert(slot);
        }
    }
    object_slots
}

pub(super) fn direct_call_object_arg_sites(parsed: &[(usize, ParsedOp)]) -> Vec<(usize, u16, u16)> {
    let object_slots = object_receiver_slots_in_block(parsed);
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        if let Origin::Local(arg_slot) = stack[stack.len() - 1] {
            if object_slots.contains(&arg_slot) {
                sites.push((parsed[i].0, callee_slot, arg_slot));
            }
        }
    }
    sites
}

pub(super) fn direct_call2_object_numeric_arg_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let object_slots = object_receiver_slots_in_block(parsed);
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        let callee_slot = match parsed[i].1 {
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot,
            } => callee_slot,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: _,
                leaf:
                    DirectCallLeaf::ScannerAsciiIdentifierStartPredicate
                    | DirectCallLeaf::ScannerAsciiIdentifierCharPredicate,
            } => continue,
            ParsedOp::CallDirectLeaf2 { callee_slot, .. } => callee_slot,
            ParsedOp::CallDirectLeaf2ConstI32 { callee_slot, .. } => callee_slot,
            _ => continue,
        };
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 3 {
            continue;
        }
        if let Origin::Local(arg_slot) = stack[stack.len() - 2] {
            if object_slots.contains(&arg_slot) {
                sites.push((parsed[i].0, callee_slot, arg_slot));
            }
        }
    }
    sites
}

pub(super) fn direct_call2_object_string_predicate_arg_sites(
    parsed: &[(usize, ParsedOp)],
    known_string_slots: &[u16],
) -> Vec<(usize, u16, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        } = parsed[i].1
        else {
            continue;
        };
        if !matches!(
            parsed.get(i + 1).map(|(_, op)| op),
            Some(ParsedOp::JumpIfFalse(_))
                | Some(ParsedOp::JumpIfFalseKeep(_))
                | Some(ParsedOp::JumpIfTrue(_))
                | Some(ParsedOp::JumpIfTrueKeep(_))
        ) {
            continue;
        }
        let mut arg_slots = None;
        if let Some(stack) = simulate_block_stack(&parsed[..i]) {
            if stack.len() >= 3 {
                if let (Origin::Local(arg0_slot), Origin::Local(arg1_slot)) =
                    (stack[stack.len() - 2], stack[stack.len() - 1])
                {
                    arg_slots = Some((arg0_slot, arg1_slot));
                }
            }
        }
        if arg_slots.is_none() && i >= 3 {
            if let (
                ParsedOp::LoadLocal(_callee_load_slot),
                ParsedOp::LoadLocal(arg0_slot),
                ParsedOp::LoadLocal(arg1_slot),
            ) = (&parsed[i - 3].1, &parsed[i - 2].1, &parsed[i - 1].1)
            {
                arg_slots = Some((*arg0_slot, *arg1_slot));
            }
        }
        let Some((arg0_slot, arg1_slot)) = arg_slots else {
            continue;
        };
        if super::string_slot_hint_contains(arg1_slot) || known_string_slots.contains(&arg1_slot) {
            sites.push((parsed[i].0, callee_slot, arg0_slot, arg1_slot));
        }
    }
    sites
}

pub(super) fn direct_call0_object_return_store_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<(usize, u16, u16)> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(1) {
        let ParsedOp::CallDirect {
            arity: 0,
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
            Some(ParsedOp::CallDirect { arity: 0, .. }) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            Some(ParsedOp::InitPropStaticObject { .. }) => {
                sites.push((parsed[i].0, callee_slot, u16::MAX));
            }
            _ => {}
        }
    }
    sites
}
