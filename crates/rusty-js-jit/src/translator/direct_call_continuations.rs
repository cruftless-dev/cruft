use super::admission_sim::simulate_block_stack;
use super::admission_types::{Origin, ParsedOp};
use super::direct_call_facts::DirectCallLeaf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DirectCall2ObjectNumericValueContinuationSite {
    pub(super) call_pc: usize,
    pub(super) callee_slot: u16,
    pub(super) object_arg_slot: u16,
    pub(super) accumulator_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectLeafAdditiveLoopContinuationSite {
    pub call_pc: usize,
    pub callee_slot: u16,

    pub addend_bits: u64,
    pub bound: i32,
    pub mask: i32,
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub tmp_pre_increment_slot: u16,
    pub tmp_post_increment_slot: u16,
    pub backedge_pc: usize,
    pub backedge_target_pc: usize,
}

pub(super) fn direct_leaf_additive_loop_continuation_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<DirectLeafAdditiveLoopContinuationSite> {
    let mut sites = Vec::new();
    for call_index in 0..parsed.len() {
        let (callee_slot, addend) = match parsed[call_index].1 {
            ParsedOp::CallDirectLeaf {
                callee_slot,
                leaf: DirectCallLeaf::Arg0AddConst(addend),
            }
            | ParsedOp::CallDirectLeafConstI32 {
                callee_slot,
                leaf: DirectCallLeaf::Arg0AddConst(addend),
                ..
            } => (callee_slot, addend),
            _ => continue,
        };

        let Some(prefix_start) = call_index.checked_sub(5) else {
            continue;
        };
        let Some((_, ParsedOp::LoadLocal(accumulator_slot))) = parsed.get(prefix_start) else {
            continue;
        };
        let Some((_, ParsedOp::LoadLocal(call_callee_slot))) = parsed.get(prefix_start + 1) else {
            continue;
        };
        let Some((_, ParsedOp::LoadLocal(call_induction_slot))) = parsed.get(prefix_start + 2)
        else {
            continue;
        };
        let Some((_, ParsedOp::PushI32(mask))) = parsed.get(prefix_start + 3) else {
            continue;
        };
        if !matches!(parsed.get(call_index - 1), Some((_, ParsedOp::BitAnd)))
            || *call_callee_slot != callee_slot
            || *mask < 0
        {
            continue;
        }
        if !matches!(parsed.get(call_index + 1), Some((_, ParsedOp::Add))) {
            continue;
        }

        let accumulator_suffix_start = match parsed.get(call_index + 2..call_index + 5) {
            Some(
                [(_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(stored_slot) | ParsedOp::InitLocal(stored_slot)), (_, ParsedOp::Pop)],
            ) if stored_slot == accumulator_slot => call_index + 5,
            _ => match parsed.get(call_index + 2) {
                Some((_, ParsedOp::StoreLocal(stored_slot) | ParsedOp::InitLocal(stored_slot)))
                    if stored_slot == accumulator_slot =>
                {
                    call_index + 3
                }
                _ => continue,
            },
        };
        let Some((backedge_index, (backedge_pc, ParsedOp::Jump(backedge_target_pc)))) = parsed
            .iter()
            .enumerate()
            .skip(accumulator_suffix_start + 1)
            .find(|(_, (pc, op))| matches!(op, ParsedOp::Jump(target) if target < pc))
        else {
            continue;
        };
        let suffix = &parsed[accumulator_suffix_start..backedge_index];
        let (tmp_pre_increment, tmp_post_increment) = match suffix {
            [(_, ParsedOp::LoadLocal(update_induction)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(tmp_pre_increment)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(tmp_post_increment)), (_, ParsedOp::LoadLocal(tmp_post_increment_load)), (_, ParsedOp::StoreLocal(stored_induction)), (_, ParsedOp::LoadLocal(tmp_pre_increment_load)), (_, ParsedOp::Pop)]
                if update_induction == call_induction_slot
                    && stored_induction == call_induction_slot
                    && tmp_pre_increment == tmp_pre_increment_load
                    && tmp_post_increment == tmp_post_increment_load =>
            {
                (*tmp_pre_increment, *tmp_post_increment)
            }
            [(_, ParsedOp::LoadLocal(update_induction)), (_, ParsedOp::PushI32(1)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(stored_induction)), (_, ParsedOp::Pop)]
                if update_induction == call_induction_slot
                    && stored_induction == call_induction_slot =>
            {

                (*call_induction_slot, *call_induction_slot)
            }
            _ => continue,
        };
        let Some(loop_head_index) = parsed.iter().position(|(pc, _)| *pc == *backedge_target_pc)
        else {
            continue;
        };
        let Some((_, ParsedOp::LoadLocal(loop_induction_slot))) = parsed.get(loop_head_index)
        else {
            continue;
        };
        let Some((_, ParsedOp::PushI32(bound))) = parsed.get(loop_head_index + 1) else {
            continue;
        };
        let Some((_, ParsedOp::JumpIfFalse(exit_pc))) = parsed.get(loop_head_index + 3) else {
            continue;
        };
        if *loop_induction_slot != *call_induction_slot
            || *bound <= 0
            || *exit_pc <= *backedge_pc
            || !matches!(parsed.get(loop_head_index + 2), Some((_, ParsedOp::Lt)))
        {
            continue;
        }
        sites.push(DirectLeafAdditiveLoopContinuationSite {
            call_pc: parsed[call_index].0,
            callee_slot,
            addend_bits: addend.to_bits(),
            bound: *bound,
            mask: *mask,
            accumulator_slot: *accumulator_slot,
            induction_slot: *call_induction_slot,
            tmp_pre_increment_slot: tmp_pre_increment,
            tmp_post_increment_slot: tmp_post_increment,
            backedge_pc: *backedge_pc,
            backedge_target_pc: *backedge_target_pc,
        });
    }
    sites
}

pub(super) fn direct_call2_object_numeric_value_continuation_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<DirectCall2ObjectNumericValueContinuationSite> {
    let mut sites = Vec::new();
    for i in 0..parsed.len().saturating_sub(4) {
        let callee_slot = match parsed[i].1 {
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot,
            }
            | ParsedOp::CallDirectLeaf2 { callee_slot, .. } => callee_slot,
            ParsedOp::CallDirectLeaf2ConstI32 { callee_slot, .. } => callee_slot,
            _ => continue,
        };
        if !matches!(parsed[i + 1].1, ParsedOp::Add) || !matches!(parsed[i + 2].1, ParsedOp::Dup) {
            continue;
        }
        let accumulator_slot = match parsed[i + 3].1 {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => slot,
            _ => continue,
        };
        if !matches!(parsed[i + 4].1, ParsedOp::Pop) {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        if stack.len() < 3 {
            continue;
        }
        let Origin::Local(object_arg_slot) = stack[stack.len() - 2] else {
            continue;
        };
        sites.push(DirectCall2ObjectNumericValueContinuationSite {
            call_pc: parsed[i].0,
            callee_slot,
            object_arg_slot,
            accumulator_slot,
        });
    }
    sites
}

pub(super) fn direct_call2_receiver_slot(parsed_prefix: &[(usize, ParsedOp)]) -> Option<u16> {
    let stack = simulate_block_stack(parsed_prefix)?;
    if stack.len() < 3 {
        return None;
    }
    match stack[stack.len() - 2] {
        Origin::Local(slot) => Some(slot),
        _ => None,
    }
}

pub(super) fn direct_call_packed_sum_receiver_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for (_, op) in parsed {
        let ParsedOp::CallDirectLeaf2ConstI32 {
            leaf: DirectCallLeaf::Arg0PackedSumArg1,
            receiver_slot: Some(slot),
            ..
        } = op
        else {
            continue;
        };
        if !slot_is_assigned_in_body(parsed, *slot) && !slots.contains(slot) {
            slots.push(*slot);
        }
    }
    slots.sort_unstable();
    slots
}

pub(super) fn slot_is_assigned_in_body(parsed: &[(usize, ParsedOp)], slot: u16) -> bool {
    parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::StoreLocal(s) | ParsedOp::InitLocal(s) | ParsedOp::TdzSeedLocal(s)
                if *s == slot
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{
        direct_leaf_additive_loop_continuation_sites, DirectLeafAdditiveLoopContinuationSite,
    };
    use crate::translator::admission_types::ParsedOp;
    use crate::translator::direct_call_facts::DirectCallLeaf;

    #[test]
    fn additive_leaf_continuation_requires_accumulator_induction_and_backedge() {
        let parsed = [
            (0, ParsedOp::LoadLocal(3)),
            (3, ParsedOp::PushI32(100)),
            (8, ParsedOp::Lt),
            (9, ParsedOp::JumpIfFalse(60)),
            (14, ParsedOp::LoadLocal(2)),
            (17, ParsedOp::LoadLocal(1)),
            (20, ParsedOp::LoadLocal(3)),
            (23, ParsedOp::PushI32(31)),
            (28, ParsedOp::BitAnd),
            (
                29,
                ParsedOp::CallDirectLeaf {
                    callee_slot: 1,
                    leaf: DirectCallLeaf::Arg0AddConst(3.0),
                },
            ),
            (31, ParsedOp::Add),
            (32, ParsedOp::StoreLocal(2)),
            (35, ParsedOp::LoadLocal(3)),
            (38, ParsedOp::ToNumeric),
            (39, ParsedOp::Dup),
            (40, ParsedOp::StoreLocal(4)),
            (43, ParsedOp::Inc),
            (44, ParsedOp::StoreLocal(5)),
            (47, ParsedOp::LoadLocal(5)),
            (50, ParsedOp::StoreLocal(3)),
            (53, ParsedOp::LoadLocal(4)),
            (56, ParsedOp::Pop),
            (57, ParsedOp::Jump(0)),
            (60, ParsedOp::Return),
        ];
        assert_eq!(
            direct_leaf_additive_loop_continuation_sites(&parsed),
            vec![DirectLeafAdditiveLoopContinuationSite {
                call_pc: 29,
                callee_slot: 1,
                addend_bits: 3.0f64.to_bits(),
                bound: 100,
                mask: 31,
                accumulator_slot: 2,
                induction_slot: 3,
                tmp_pre_increment_slot: 4,
                tmp_post_increment_slot: 5,
                backedge_pc: 57,
                backedge_target_pc: 0,
            }]
        );

        let mut no_induction = parsed;
        no_induction[16] = (50, ParsedOp::Pop);
        assert!(direct_leaf_additive_loop_continuation_sites(&no_induction).is_empty());
    }

    #[test]
    fn additive_leaf_continuation_accepts_expression_value_store_and_add_increment() {
        let parsed = [
            (0, ParsedOp::LoadLocal(2)),
            (3, ParsedOp::PushI32(4_000_000)),
            (8, ParsedOp::Lt),
            (9, ParsedOp::JumpIfFalse(56)),
            (14, ParsedOp::LoadLocal(1)),
            (17, ParsedOp::LoadLocal(0)),
            (20, ParsedOp::LoadLocal(2)),
            (23, ParsedOp::PushI32(31)),
            (28, ParsedOp::BitAnd),
            (
                29,
                ParsedOp::CallDirectLeaf {
                    callee_slot: 0,
                    leaf: DirectCallLeaf::Arg0AddConst(3.0),
                },
            ),
            (31, ParsedOp::Add),
            (32, ParsedOp::Dup),
            (33, ParsedOp::StoreLocal(1)),
            (36, ParsedOp::Pop),
            (37, ParsedOp::LoadLocal(2)),
            (40, ParsedOp::PushI32(1)),
            (45, ParsedOp::Add),
            (46, ParsedOp::Dup),
            (47, ParsedOp::StoreLocal(2)),
            (50, ParsedOp::Pop),
            (51, ParsedOp::Jump(0)),
            (56, ParsedOp::ReturnUndef),
        ];
        assert_eq!(
            direct_leaf_additive_loop_continuation_sites(&parsed),
            vec![DirectLeafAdditiveLoopContinuationSite {
                call_pc: 29,
                callee_slot: 0,
                addend_bits: 3.0f64.to_bits(),
                bound: 4_000_000,
                mask: 31,
                accumulator_slot: 1,
                induction_slot: 2,
                tmp_pre_increment_slot: 2,
                tmp_post_increment_slot: 2,
                backedge_pc: 51,
                backedge_target_pc: 0,
            }]
        );
    }
}
