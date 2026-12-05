
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct ContinuationRegion {
    bytecode: Vec<u8>,
    local_count: usize,
    points: Vec<PostWriteResumePoint>,
    exits: Vec<StructuralRegionExitPoint>,
}

impl ContinuationRegion {
    pub fn analyze(
        bytecode: &[u8],
        start_pc: usize,
        end_pc: usize,
        local_count: usize,
        exit_live_slots: &[usize],
    ) -> Option<Self> {
        let points =
            post_write_resume_points(bytecode, start_pc, end_pc, local_count, exit_live_slots)?;
        let exits = structural_region_exit_points(
            bytecode,
            start_pc,
            end_pc,
            local_count,
            exit_live_slots,
        )?;
        Some(Self {
            bytecode: bytecode.get(start_pc..end_pc)?.to_vec(),
            local_count,
            points,
            exits,
        })
    }

    pub fn points_for(
        &self,
        bytecode: &[u8],
        local_count: usize,
    ) -> Option<&[PostWriteResumePoint]> {
        let tail = bytecode.strip_prefix(self.bytecode.as_slice())?;
        (local_count == self.local_count && (tail.is_empty() || tail == [Op::ReturnUndef as u8]))
            .then_some(self.points.as_slice())
    }

    pub fn exits_for(
        &self,
        bytecode: &[u8],
        local_count: usize,
    ) -> Option<&[StructuralRegionExitPoint]> {
        let tail = bytecode.strip_prefix(self.bytecode.as_slice())?;
        (local_count == self.local_count && (tail.is_empty() || tail == [Op::ReturnUndef as u8]))
            .then_some(self.exits.as_slice())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ContinuationLocalRoles {
    pub entry_payload_slots: Vec<usize>,
    pub writeback_slots: Vec<usize>,
}

struct LocalFlow {
    pc: usize,
    op: Op,
    reads: Vec<usize>,
    write: Option<usize>,
    successors: Vec<usize>,
}

struct ContinuationFlow {
    nodes: Vec<LocalFlow>,
    live: Vec<BTreeSet<usize>>,
    reachable: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexedWriteOperand {
    Receiver,
    Key,
    Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedWriteRetryPoint {
    pub resume_pc: usize,
    pub live_slots: Vec<usize>,

    pub operand_stack: [IndexedWriteOperand; 3],
    pub strict: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostWriteResumePoint {
    pub write_pc: usize,
    pub resume_pc: usize,
    pub live_slots: Vec<usize>,
    pub retry: IndexedWriteRetryPoint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedIndexedWriteContinuation {
    pub first: PostWriteResumePoint,
    pub second: PostWriteResumePoint,
    pub temporary_slot: usize,
}

pub fn paired_indexed_write_continuation(
    points: &[PostWriteResumePoint],
    first_write_pc: usize,
    first_resume_pc: usize,
    second_write_pc: usize,
    final_resume_pc: usize,
    temporary_slot: usize,
) -> Option<PairedIndexedWriteContinuation> {
    let first = points
        .iter()
        .find(|point| point.write_pc == first_write_pc)?;
    let second = points
        .iter()
        .find(|point| point.write_pc == second_write_pc)?;
    if first.resume_pc != first_resume_pc
        || second.resume_pc != final_resume_pc
        || first.write_pc >= first.resume_pc
        || first.resume_pc >= second.write_pc
        || second.write_pc >= second.resume_pc
        || !first.retry.strict
        || !second.retry.strict
        || !first.live_slots.contains(&temporary_slot)
        || !second.retry.live_slots.contains(&temporary_slot)
    {
        return None;
    }
    Some(PairedIndexedWriteContinuation {
        first: first.clone(),
        second: second.clone(),
        temporary_slot,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegionExitKind {
    Fallthrough,
    Branch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructuralRegionExitPoint {
    pub source_pc: usize,
    pub resume_pc: usize,
    pub kind: RegionExitKind,
    pub live_slots: Vec<usize>,
    pub operand_stack_height: usize,
    pub effect_commitment_proven: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreservedLiveSlotContract {
    pub write_pc: usize,
    pub retry_resume_pc: usize,
    pub resume_pc: usize,
    pub changed_slots: Vec<usize>,
    pub retry_preserved_slots: Vec<usize>,
    pub completed_preserved_slots: Vec<usize>,
    pub strict: bool,
}

impl PostWriteResumePoint {
    pub fn covers(&self, resume_pc: usize, live_slots: &[usize]) -> bool {
        self.resume_pc == resume_pc && self.live_slots.iter().all(|slot| live_slots.contains(slot))
    }
}

pub fn preserved_live_slot_contract(
    point: &PostWriteResumePoint,
    storeback_slots: &[usize],
) -> Option<PreservedLiveSlotContract> {
    let changed = storeback_slots.iter().copied().collect::<BTreeSet<_>>();
    if changed.len() != storeback_slots.len() {
        return None;
    }
    let retry_live = point
        .retry
        .live_slots
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    let completed_live = point.live_slots.iter().copied().collect::<BTreeSet<_>>();
    if !changed.is_subset(&retry_live) || !changed.is_subset(&completed_live) {
        return None;
    }
    Some(PreservedLiveSlotContract {
        write_pc: point.write_pc,
        retry_resume_pc: point.retry.resume_pc,
        resume_pc: point.resume_pc,
        changed_slots: changed.iter().copied().collect(),
        retry_preserved_slots: retry_live.difference(&changed).copied().collect(),
        completed_preserved_slots: completed_live.difference(&changed).copied().collect(),
        strict: point.retry.strict,
    })
}

pub fn continuation_local_roles(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
    post_loop_live_slots: &[usize],
) -> Option<ContinuationLocalRoles> {
    let analysis = continuation_flow(
        bytecode,
        start_pc,
        end_pc,
        local_count,
        post_loop_live_slots,
    )?;
    let writes: BTreeSet<_> = analysis
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, _)| analysis.reachable[*index])
        .filter_map(|(_, node)| node.write)
        .collect();
    let exit_live: BTreeSet<_> = post_loop_live_slots.iter().copied().collect();
    let preserved: BTreeSet<_> = analysis.live[0].union(&exit_live).copied().collect();
    Some(ContinuationLocalRoles {
        entry_payload_slots: analysis.live[0].iter().copied().collect(),
        writeback_slots: writes.intersection(&preserved).copied().collect(),
    })
}

fn continuation_flow(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
    post_loop_live_slots: &[usize],
) -> Option<ContinuationFlow> {
    if start_pc >= end_pc
        || end_pc > bytecode.len()
        || post_loop_live_slots.iter().any(|slot| *slot >= local_count)
    {
        return None;
    }
    let mut flow = Vec::new();
    let mut positions = BTreeMap::new();
    let mut pc = start_pc;
    while pc < end_pc {
        let op = op_from_byte(*bytecode.get(pc)?)?;
        let next = pc.checked_add(instruction_len_at(bytecode, pc)?)?;
        if next > end_pc {
            return None;
        }
        let mut node = LocalFlow {
            pc,
            op,
            reads: Vec::new(),
            write: None,
            successors: vec![next],
        };
        match op {
            Op::LoadLocal | Op::StoreLocal | Op::InitLocal => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slot >= local_count {
                    return None;
                }
                if op == Op::LoadLocal {
                    node.reads.push(slot);
                } else {
                    node.write = Some(slot);
                }
            }

            Op::LocalRelationalJump => {
                let lhs = usize::from(decode_u16(bytecode, pc + 1));
                let rhs = usize::from(decode_u16(bytecode, pc + 3));
                let cmp = op_from_byte(*bytecode.get(pc + 5)?)?;
                let jump = op_from_byte(*bytecode.get(pc + 6)?)?;
                if lhs >= local_count
                    || rhs >= local_count
                    || !matches!(cmp, Op::Lt | Op::Gt | Op::Le | Op::Ge)
                    || !matches!(jump, Op::JumpIfTrue | Op::JumpIfFalse)
                {
                    return None;
                }
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 7) as isize)?;
                if target < start_pc || target > end_pc {
                    return None;
                }
                node.reads.extend([lhs, rhs]);
                node.successors.push(target);
            }

            Op::LocalI32PredicateJump => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                let cmp = op_from_byte(*bytecode.get(pc + 7)?)?;
                let jump = op_from_byte(*bytecode.get(pc + 9)?)?;
                if slot >= local_count
                    || !matches!(
                        cmp,
                        Op::StrictEq | Op::StrictNe | Op::Lt | Op::Gt | Op::Le | Op::Ge
                    )
                    || !matches!(jump, Op::JumpIfTrue | Op::JumpIfFalse)
                {
                    return None;
                }
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 10) as isize)?;
                if target < start_pc || target > end_pc {
                    return None;
                }
                node.reads.push(slot);
                node.successors.push(target);
            }
            Op::LocalI32AddStorePop => {
                let read = usize::from(decode_u16(bytecode, pc + 1));
                let write = usize::from(decode_u16(bytecode, pc + 7));
                if read >= local_count || write >= local_count {
                    return None;
                }
                node.reads.push(read);
                node.write = Some(write);
            }
            Op::LocalI32AddStorePopJump => {
                let read = usize::from(decode_u16(bytecode, pc + 1));
                let write = usize::from(decode_u16(bytecode, pc + 7));
                if read >= local_count
                    || write >= local_count
                    || op_from_byte(*bytecode.get(pc + 14)?)? != Op::Jump
                {
                    return None;
                }
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 15) as isize)?;
                if target < start_pc || target > end_pc {
                    return None;
                }
                node.reads.push(read);
                node.write = Some(write);
                node.successors.clear();
                node.successors.push(target);
            }

            Op::IncLocalNoResultJump | Op::DecLocalNoResultJump => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slot >= local_count {
                    return None;
                }
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 4) as isize)?;
                if target < start_pc || target > end_pc {
                    return None;
                }
                node.reads.push(slot);
                node.write = Some(slot);
                node.successors.clear();
                node.successors.push(target);
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                let target = next.checked_add_signed(decode_i32(bytecode, pc + 1) as isize)?;
                if target < start_pc || target > end_pc {
                    return None;
                }
                if op == Op::Jump {
                    node.successors.clear();
                }
                node.successors.push(target);
            }
            Op::PushNull
            | Op::PushUndef

            | Op::PushTDZ
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushI32
            | Op::PushLiteral
            | Op::PushConst
            | Op::Pop
            | Op::Dup
            | Op::Swap
            | Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Mod
            | Op::Pow
            | Op::Neg
            | Op::Pos
            | Op::Inc
            | Op::Dec
            | Op::Lt
            | Op::Gt
            | Op::Le
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::BitAnd
            | Op::BitOr
            | Op::BitXor
            | Op::BitNot
            | Op::Shl
            | Op::Shr
            | Op::UShr
            | Op::Not
            | Op::GetIndex

            | Op::GetProp
            | Op::GetArrayLengthDirect
            | Op::SetIndex
            | Op::SetIndexStrict
            | Op::ResetLocalCell

            | Op::LoadUpvalue
            | Op::GetProp
            | Op::CallMethod => {}

            _ => {
                if std::env::var_os("CRUFT_LEJIT_CONTINUATION_ROLE_TRACE").is_some() {
                    eprintln!(
                        "[continuation-role-refusal] pc={pc} op={op:?} reason=unsupported-op"
                    );
                }
                return None;
            }
        }
        positions.insert(pc, flow.len());
        flow.push(node);
        pc = next;
    }
    let exit = flow.len();
    positions.insert(end_pc, exit);
    for node in &mut flow {
        for successor in &mut node.successors {
            *successor = *positions.get(successor)?;
        }
    }

    let mut reachable = vec![false; exit];
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        if index == exit || reachable[index] {
            continue;
        }
        reachable[index] = true;
        pending.extend(flow[index].successors.iter().copied());
    }

    let exit_live: BTreeSet<_> = post_loop_live_slots.iter().copied().collect();
    let mut live = vec![BTreeSet::new(); exit + 1];
    live[exit] = exit_live.clone();
    loop {
        let mut changed = false;
        for index in (0..exit).rev().filter(|index| reachable[*index]) {
            let node = &flow[index];
            let mut incoming = BTreeSet::new();
            for successor in &node.successors {
                incoming.extend(live[*successor].iter().copied());
            }
            if let Some(slot) = node.write {
                incoming.remove(&slot);
            }
            for slot in &node.reads {
                incoming.insert(*slot);
            }
            if incoming != live[index] {
                live[index] = incoming;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    Some(ContinuationFlow {
        nodes: flow,
        live,
        reachable,
    })
}

pub fn post_write_resume_points(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
    post_loop_live_slots: &[usize],
) -> Option<Vec<PostWriteResumePoint>> {
    let analysis = continuation_flow(
        bytecode,
        start_pc,
        end_pc,
        local_count,
        post_loop_live_slots,
    )?;
    let exit = analysis.nodes.len();
    let mut heights = vec![None; exit + 1];
    heights[0] = Some(0usize);
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        if index == exit {
            continue;
        }
        let node = &analysis.nodes[index];
        let (required, produced) = stack_effect(node.op)?;
        let height = heights[index]?
            .checked_sub(required)?
            .checked_add(produced)?;
        for &successor in &node.successors {
            match heights[successor] {
                Some(previous) if previous != height => return None,
                Some(_) => {}
                None => {
                    heights[successor] = Some(height);
                    pending.push(successor);
                }
            }
        }
    }
    if heights[exit].is_some_and(|height| height != 0) {
        return None;
    }
    let mut points = Vec::new();
    for (index, node) in analysis.nodes.iter().enumerate() {
        if !analysis.reachable[index] || !matches!(node.op, Op::SetIndex | Op::SetIndexStrict) {
            continue;
        }
        let Some(pop) = analysis.nodes.get(index + 1) else {
            continue;
        };
        let resume = index + 2;
        if pop.op != Op::Pop || heights[index] != Some(3) || heights[resume] != Some(0) {
            continue;
        }
        points.push(PostWriteResumePoint {
            write_pc: node.pc - start_pc,
            resume_pc: analysis.nodes.get(resume).map_or(end_pc, |node| node.pc) - start_pc,
            live_slots: analysis.live[resume].iter().copied().collect(),
            retry: IndexedWriteRetryPoint {
                resume_pc: node.pc - start_pc,
                live_slots: analysis.live[index].iter().copied().collect(),
                operand_stack: [
                    IndexedWriteOperand::Receiver,
                    IndexedWriteOperand::Key,
                    IndexedWriteOperand::Value,
                ],
                strict: node.op == Op::SetIndexStrict,
            },
        });
    }
    Some(points)
}

pub fn structural_region_exit_points(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
    post_loop_live_slots: &[usize],
) -> Option<Vec<StructuralRegionExitPoint>> {
    let analysis = continuation_flow(
        bytecode,
        start_pc,
        end_pc,
        local_count,
        post_loop_live_slots,
    )?;
    let exit = analysis.nodes.len();
    let heights = continuation_stack_heights(&analysis)?;
    let mut points = Vec::new();
    for (index, node) in analysis.nodes.iter().enumerate() {
        if !analysis.reachable[index] || !node.successors.contains(&exit) {
            continue;
        }
        let kind = match node.op {
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish
            | Op::LocalRelationalJump
            | Op::LocalI32PredicateJump
            | Op::LocalI32AddStorePopJump
            | Op::IncLocalNoResultJump
            | Op::DecLocalNoResultJump => RegionExitKind::Branch,
            _ => RegionExitKind::Fallthrough,
        };
        points.push(StructuralRegionExitPoint {
            source_pc: node.pc - start_pc,
            resume_pc: end_pc - start_pc,
            kind,
            live_slots: analysis.live[exit].iter().copied().collect(),
            operand_stack_height: heights[exit]?,
            effect_commitment_proven: false,
        });
    }
    Some(points)
}

fn continuation_stack_heights(analysis: &ContinuationFlow) -> Option<Vec<Option<usize>>> {
    let exit = analysis.nodes.len();
    let mut heights = vec![None; exit + 1];
    heights[0] = Some(0usize);
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        if index == exit {
            continue;
        }
        let node = &analysis.nodes[index];
        let (required, produced) = stack_effect(node.op)?;
        let height = heights[index]?
            .checked_sub(required)?
            .checked_add(produced)?;
        for &successor in &node.successors {
            match heights[successor] {
                Some(previous) if previous != height => return None,
                Some(_) => {}
                None => {
                    heights[successor] = Some(height);
                    pending.push(successor);
                }
            }
        }
    }
    Some(heights)
}

fn stack_effect(op: Op) -> Option<(usize, usize)> {
    Some(match op {
        Op::LoadLocal
        | Op::PushNull
        | Op::PushUndef
        | Op::PushTDZ
        | Op::PushTrue
        | Op::PushFalse
        | Op::PushI32
        | Op::PushLiteral
        | Op::PushConst => (0, 1),
        Op::StoreLocal
        | Op::InitLocal
        | Op::Pop
        | Op::JumpIfTrue
        | Op::JumpIfFalse
        | Op::JumpIfNullish => (1, 0),
        Op::Dup => (1, 2),
        Op::Swap => (2, 2),
        Op::Jump | Op::ResetLocalCell => (0, 0),
        Op::LocalRelationalJump
        | Op::LocalI32PredicateJump
        | Op::LocalI32AddStorePop
        | Op::LocalI32AddStorePopJump
        | Op::IncLocalNoResultJump
        | Op::DecLocalNoResultJump => (0, 0),
        Op::JumpIfTrueKeep
        | Op::JumpIfFalseKeep
        | Op::Neg
        | Op::Pos
        | Op::Inc
        | Op::Dec
        | Op::BitNot
        | Op::Not => (1, 1),
        Op::Add
        | Op::Sub
        | Op::Mul
        | Op::Div
        | Op::Mod
        | Op::Pow
        | Op::Lt
        | Op::Gt
        | Op::Le
        | Op::Ge
        | Op::Eq
        | Op::Ne
        | Op::StrictEq
        | Op::StrictNe
        | Op::BitAnd
        | Op::BitOr
        | Op::BitXor
        | Op::Shl
        | Op::Shr
        | Op::UShr
        | Op::GetIndex => (2, 1),
        Op::GetProp | Op::GetArrayLengthDirect => (1, 1),
        Op::SetIndex | Op::SetIndexStrict => (3, 1),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        continuation_local_roles, paired_indexed_write_continuation, preserved_live_slot_contract,
        structural_region_exit_points, ContinuationRegion, IndexedWriteOperand,
        IndexedWriteRetryPoint, PostWriteResumePoint, RegionExitKind,
    };
    use rusty_js_bytecode::op::Op;

    #[test]
    fn preserved_live_contract_requires_unique_changed_slots_at_both_boundaries() {
        let point = PostWriteResumePoint {
            write_pc: 25,
            resume_pc: 27,
            live_slots: vec![1, 2, 3],
            retry: IndexedWriteRetryPoint {
                resume_pc: 25,
                live_slots: vec![1, 2, 3],
                operand_stack: [
                    IndexedWriteOperand::Receiver,
                    IndexedWriteOperand::Key,
                    IndexedWriteOperand::Value,
                ],
                strict: true,
            },
        };

        let contract = preserved_live_slot_contract(&point, &[2])
            .expect("live changed slot should yield a preservation contract");
        assert_eq!(contract.changed_slots, vec![2]);
        assert_eq!(contract.retry_preserved_slots, vec![1, 3]);
        assert_eq!(contract.completed_preserved_slots, vec![1, 3]);
        let terminal = preserved_live_slot_contract(&point, &[])
            .expect("a source-owned terminal continuation preserves every live slot");
        assert!(terminal.changed_slots.is_empty());
        assert_eq!(terminal.retry_preserved_slots, vec![1, 2, 3]);
        assert_eq!(terminal.completed_preserved_slots, vec![1, 2, 3]);
        assert!(preserved_live_slot_contract(&point, &[2, 2]).is_none());
        assert!(preserved_live_slot_contract(&point, &[4]).is_none());
    }

    #[test]
    fn paired_indexed_write_continuation_requires_temp_live_between_commits() {
        let point =
            |write_pc: usize, resume_pc: usize, live_slots: Vec<usize>| PostWriteResumePoint {
                write_pc,
                resume_pc,
                live_slots: live_slots.clone(),
                retry: IndexedWriteRetryPoint {
                    resume_pc: write_pc,
                    live_slots,
                    operand_stack: [
                        IndexedWriteOperand::Receiver,
                        IndexedWriteOperand::Key,
                        IndexedWriteOperand::Value,
                    ],
                    strict: true,
                },
            };
        let points = vec![
            point(380, 382, vec![1, 10, 13, 14]),
            point(395, 397, vec![1, 10, 13, 14]),
        ];
        let paired = paired_indexed_write_continuation(&points, 380, 382, 395, 397, 14)
            .expect("the first completed write preserves the second write's temporary");
        assert_eq!(paired.temporary_slot, 14);

        let missing_temp = vec![
            point(380, 382, vec![1, 10, 13]),
            point(395, 397, vec![1, 10, 13, 14]),
        ];
        assert!(paired_indexed_write_continuation(&missing_temp, 380, 382, 395, 397, 14).is_none());
    }

    #[test]
    fn structural_exit_map_publishes_branch_and_fallthrough_without_effect_claims() {

        let bytecode = vec![
            Op::PushTrue as u8,
            Op::JumpIfTrue as u8,
            2,
            0,
            0,
            0,
            Op::PushFalse as u8,
            Op::Pop as u8,
        ];
        let points = structural_region_exit_points(&bytecode, 0, bytecode.len(), 1, &[0])
            .expect("balanced branch/fallthrough region should classify");
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].source_pc, 1);
        assert_eq!(points[0].kind, RegionExitKind::Branch);
        assert_eq!(points[1].source_pc, 7);
        assert_eq!(points[1].kind, RegionExitKind::Fallthrough);
        for point in points {
            assert_eq!(point.resume_pc, bytecode.len());
            assert_eq!(point.live_slots, vec![0]);
            assert_eq!(point.operand_stack_height, 0);
            assert!(!point.effect_commitment_proven);
        }
    }

    #[test]
    fn continuation_region_retains_source_bound_structural_exits() {
        let bytecode = vec![Op::PushTrue as u8, Op::Pop as u8];
        let region = ContinuationRegion::analyze(&bytecode, 0, bytecode.len(), 0, &[])
            .expect("balanced region should analyze");
        let exits = region
            .exits_for(&bytecode, 0)
            .expect("unchanged source should retain its exit facts");
        assert_eq!(exits.len(), 1);
        assert_eq!(exits[0].source_pc, 1);
        assert_eq!(exits[0].kind, RegionExitKind::Fallthrough);
        assert!(!exits[0].effect_commitment_proven);
        assert!(region.exits_for(&[Op::PushFalse as u8], 0).is_none());
    }

    #[test]
    fn local_roles_ignore_property_name_operands() {

        let bytecode = vec![
            Op::LoadLocal as u8,
            12,
            0,
            Op::LoadLocal as u8,
            10,
            0,
            Op::GetProp as u8,
            0,
            0,
            Op::Lt as u8,
            Op::JumpIfFalse as u8,
            34,
            0,
            0,
            0,
            Op::LoadLocal as u8,
            10,
            0,
            Op::LoadLocal as u8,
            12,
            0,
            Op::LoadLocal as u8,
            12,
            0,
            Op::PushI32 as u8,
            0,
            1,
            0,
            0,
            Op::Mod as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
            Op::LoadLocal as u8,
            12,
            0,
            Op::ResetLocalCell as u8,
            12,
            0,
            Op::StoreLocal as u8,
            12,
            0,
            Op::IncLocalNoResultJump as u8,
            12,
            0,
            96,
            207,
            255,
            255,
            255,
        ];
        let roles = continuation_local_roles(&bytecode, 0, bytecode.len(), 13, &[])
            .expect("the balanced counted indexed-write loop should classify");
        assert_eq!(roles.entry_payload_slots, vec![10, 12]);
        assert_eq!(roles.writeback_slots, vec![12]);
    }

    #[test]
    fn local_roles_preserve_the_captured_buffer_fill_slice() {
        let bytecode = vec![
            16, 12, 0, 16, 10, 0, 128, 0, 0, 48, 98, 34, 0, 0, 0, 16, 10, 0, 16, 12, 0, 16, 12, 0,
            5, 0, 1, 0, 0, 36, 136, 7, 16, 12, 0, 25, 12, 0, 17, 12, 0, 232, 12, 0, 96, 207, 255,
            255, 255,
        ];
        let roles = continuation_local_roles(&bytecode, 0, bytecode.len(), 13, &[])
            .expect("the captured Buffer fill slice should classify");
        assert_eq!(roles.entry_payload_slots, vec![10, 12]);
        assert_eq!(roles.writeback_slots, vec![12]);
    }
}
