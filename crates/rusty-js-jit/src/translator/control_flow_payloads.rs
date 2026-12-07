use rusty_js_bytecode::compiler::LocalDescriptor;
use std::collections::HashMap;

use cranelift_codegen::ir::{
    types::{F64, I64},
    InstBuilder, Value as ClValue,
};
use cranelift_frontend::{FunctionBuilder, Variable};

use super::diagnostics::{describe_expr_origin_with_locals, describe_parsed_op_with_locals};
use super::{simulate_expr_stack, Block, LocalDomain, Origin, ParsedOp};

pub(super) fn canonical_lowered_jump_target(parsed: &[(usize, ParsedOp)], target: usize) -> usize {
    if parsed.iter().any(|(pc, _)| *pc == target) {
        return target;
    }
    parsed
        .iter()
        .map(|(pc, _)| *pc)
        .filter(|pc| *pc >= target)
        .min()

        .or_else(|| {
            parsed.iter().rev().find_map(|(pc, op)| {
                matches!(op, ParsedOp::Return | ParsedOp::ReturnUndef).then_some(*pc)
            })
        })
        .unwrap_or(target)
}

pub(super) struct BlockTargetMetadata {
    pub(super) targets: Vec<usize>,
    pub(super) needs_entry_pc_body_block: bool,
}

pub(super) fn block_target_metadata(
    parsed: &[(usize, ParsedOp)],
    osr_mode: bool,
) -> BlockTargetMetadata {
    let mut targets: Vec<usize> = parsed
        .iter()
        .filter_map(|(_, op)| {
            op.jump_target()
                .map(|target| canonical_lowered_jump_target(parsed, target))
        })
        .collect();
    targets.extend(parsed.iter().filter_map(|(_, op)| match op {
        ParsedOp::ForOfFastNext {
            next_iter_target, ..
        } => Some(canonical_lowered_jump_target(parsed, *next_iter_target)),
        _ => None,
    }));
    targets.push(0);
    for i in 0..parsed.len() {
        let is_terminator = matches!(
            &parsed[i].1,
            ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::ColdDynamicMethodCallBranchDeopt { .. }
                | ParsedOp::ForOfFastNext { .. }
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
        );
        if is_terminator {
            if let Some(next) = parsed.get(i + 1) {
                targets.push(next.0);
            }
        }
    }
    targets.sort();
    targets.dedup();
    let needs_entry_pc_body_block = !osr_mode
        && parsed.iter().any(|(pc, op)| {
            op.jump_target()
                .map(|target| canonical_lowered_jump_target(parsed, target) == 0 && *pc != 0)
                .unwrap_or(false)
        });

    BlockTargetMetadata {
        targets,
        needs_entry_pc_body_block,
    }
}

pub(super) fn find_next_block_pc(
    parsed: &[(usize, ParsedOp)],
    cur_pc: usize,
    blocks: &HashMap<usize, Block>,
) -> Result<usize, String> {
    let i = parsed
        .iter()
        .position(|(p, _)| *p == cur_pc)
        .expect("pc not found");
    for (p, _) in parsed[i + 1..].iter() {
        if blocks.contains_key(p) {
            return Ok(*p);
        }
    }
    Err(format!(
        "no fallthrough block after JumpIfX at pc={}",
        cur_pc
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_block_boundary_payload_transition(
    builder: &mut FunctionBuilder<'_>,
    pc: usize,
    blocks: &HashMap<usize, Block>,
    block_terminated: &mut bool,
    current_block: &mut Block,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    jumpifx_residual_block_payloads: &HashMap<usize, Vec<LocalDomain>>,
    final_suffix_local_payloads: &HashMap<usize, Vec<u16>>,
    local_vars: &[Variable],
    predicate_f64_payload_abi: bool,
) -> Result<bool, String> {
    if pc == 0 || !blocks.contains_key(&pc) {
        return Ok(false);
    }
    let next_block = blocks[&pc];

    if next_block == *current_block {
        return Ok(false);
    }
    if !*block_terminated {
        if !stack.is_empty() {
            if let Some(domains) = jumpifx_residual_block_payloads.get(&pc) {
                let mut args = if domains.len() == stack.len() {
                    stack.clone()
                } else if domains.len() == 1 {
                    vec![*stack.last().expect("checked non-empty stack")]
                } else {
                    return Err(format!(
                        "stack non-empty at block boundary pc={} (depth={}) payload_params={}",
                        pc,
                        stack.len(),
                        domains.len()
                    ));
                };
                if let Some(slots) = final_suffix_local_payloads.get(&pc) {
                    args.extend(
                        slots
                            .iter()
                            .filter_map(|slot| local_vars.get(usize::from(*slot)).copied())
                            .map(|local| builder.use_var(local)),
                    );
                }
                if predicate_f64_payload_abi {
                    if args.len() == 1 && builder.func.dfg.value_type(args[0]) == I64 {
                        args[0] = builder.ins().fcvt_from_sint(F64, args[0]);
                    } else if args.len() == 2
                        && builder.func.dfg.value_type(args[0]) == I64
                        && builder.func.dfg.value_type(args[1]) == F64
                    {
                        args[0] = builder.ins().fcvt_from_sint(F64, args[0]);
                    }
                }
                let param_tys = builder
                    .func
                    .dfg
                    .block_params(next_block)
                    .iter()
                    .map(|param| builder.func.dfg.value_type(*param))
                    .collect::<Vec<_>>();
                for (arg, param_ty) in args.iter_mut().zip(param_tys) {
                    if builder.func.dfg.value_type(*arg) == I64 && param_ty == F64 {
                        *arg = builder.ins().fcvt_from_sint(F64, *arg);
                    }
                }
                builder.ins().jump(next_block, &args);
                *block_terminated = true;
            } else {
                return Err(format!(
                    "stack non-empty at block boundary pc={} (depth={})",
                    pc,
                    stack.len()
                ));
            }
        } else {
            let mut args = final_suffix_local_payloads
                .get(&pc)
                .map(|slots| {
                    slots
                        .iter()
                        .filter_map(|slot| local_vars.get(usize::from(*slot)).copied())
                        .map(|local| builder.use_var(local))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let param_tys = builder
                .func
                .dfg
                .block_params(next_block)
                .iter()
                .map(|param| builder.func.dfg.value_type(*param))
                .collect::<Vec<_>>();
            for (arg, param_ty) in args.iter_mut().zip(param_tys) {
                if builder.func.dfg.value_type(*arg) == I64 && param_ty == F64 {
                    *arg = builder.ins().fcvt_from_sint(F64, *arg);
                }
            }
            builder.ins().jump(next_block, &args);
        }
    }
    builder.switch_to_block(next_block);
    *current_block = next_block;
    *block_terminated = false;
    stack.clear();
    stack_domains.clear();
    if let Some(domains) = jumpifx_residual_block_payloads.get(&pc) {
        let params = builder.block_params(next_block);
        if params.len() < domains.len() {
            return Err(format!(
                "JumpIfX residual payload block pc={} missing block params expected={} actual={}",
                pc,
                domains.len(),
                params.len()
            ));
        }
        for (payload, domain) in params.iter().copied().zip(domains.iter().copied()) {
            stack.push(payload);
            stack_domains.push(domain);
        }
    }
    if let Some(slots) = final_suffix_local_payloads.get(&pc) {
        let offset = jumpifx_residual_block_payloads
            .get(&pc)
            .map(|domains| domains.len())
            .unwrap_or(0);
        let params = builder.block_params(next_block);
        if params.len() < offset + slots.len() {
            return Err(format!(
                "final suffix local payload block pc={} missing block params expected={} actual={}",
                pc,
                offset + slots.len(),
                params.len()
            ));
        }
        let local_payload_params = params[offset..offset + slots.len()].to_vec();
        for (param, slot) in local_payload_params.into_iter().zip(slots) {
            if let Some(local) = local_vars.get(usize::from(*slot)).copied() {
                builder.def_var(local, param);
            }
        }
    }
    Ok(true)
}

pub(super) fn jumpifx_nonempty_stack_detail(
    parsed: &[(usize, ParsedOp)],
    branch_idx: usize,
    locals: &[LocalDescriptor],
) -> String {
    let Some((branch_pc, branch_op)) = parsed.get(branch_idx) else {
        return String::new();
    };
    let expr_stack = simulate_expr_stack(&parsed[..branch_idx]).unwrap_or_default();
    let cond = expr_stack
        .last()
        .map(|expr| describe_expr_origin_with_locals(expr, locals))
        .unwrap_or_else(|| "<missing-cond>".to_string());
    let residual = expr_stack
        .iter()
        .take(expr_stack.len().saturating_sub(1))
        .map(|expr| describe_expr_origin_with_locals(expr, locals))
        .collect::<Vec<_>>()
        .join(" | ");
    let recent_start = branch_idx.saturating_sub(12);
    let recent_ops = parsed[recent_start..=branch_idx]
        .iter()
        .map(|(pc, op)| describe_parsed_op_with_locals(*pc, op, locals))
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        " jumpifx-stack {{ branch_pc={}, branch_op={:?}, cond={}, residual_depth={}, residual=[{}], recent_ops=[{}] }}",
        branch_pc,
        branch_op,
        cond,
        expr_stack.len().saturating_sub(1),
        residual,
        recent_ops
    )
}

fn jumpifx_residual_origin_domain(
    origin: Origin,
    local_domains: Option<&[LocalDomain]>,
) -> LocalDomain {
    match origin {
        Origin::Local(slot) => local_domains
            .and_then(|domains| domains.get(usize::from(slot)).copied())
            .unwrap_or(LocalDomain::RawF64),
        Origin::OwnedStringResult => LocalDomain::OwnedStringResult,
        Origin::HostGlobalObject(_)
        | Origin::HostGlobalObjectProperty { .. }
        | Origin::HostNativeObject(_)
        | Origin::HostNativeObjectProperty { .. }
        | Origin::ThisObject
        | Origin::ThisObjectProperty { .. }
        | Origin::FreshObjectLiteral
        | Origin::StableConstructedObject
        | Origin::FreshArrayLiteral
        | Origin::ObjectProperty { .. }
        | Origin::IndexedObjectCallee { .. }
        | Origin::StableSymbolIndexedObject
        | Origin::DirectCallResult { .. } => LocalDomain::ObjectBits,
        Origin::BooleanLiteral | Origin::StatusI64 => LocalDomain::BooleanI64,
        Origin::ComparisonResult => {
            if local_domains.is_some() {
                LocalDomain::BooleanI64
            } else {
                LocalDomain::RawF64
            }
        }
        Origin::Null => LocalDomain::Null,
        Origin::GlobalThis
        | Origin::PendingStringGlobal
        | Origin::StringFromCharCodeCallee
        | Origin::PrimitiveNumberMethod { .. }
        | Origin::OwnedStringMethod { .. }
        | Origin::Other => LocalDomain::RawF64,
    }
}

pub(super) fn plain_jump_single_stack_carry_domain(
    parsed: &[(usize, ParsedOp)],
    jump_idx: usize,
    target_pc: usize,
    local_domains: Option<&[LocalDomain]>,
) -> Option<LocalDomain> {
    let target_idx = parsed.iter().position(|(pc, _)| *pc == target_pc)?;
    if target_idx <= jump_idx + 1 {
        return None;
    }
    if parsed[jump_idx + 1..target_idx].iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::JumpIfTrueKeep(_)
                | ParsedOp::JumpIfFalseKeep(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
        )
    }) {
        return None;
    }
    let jump_stack = simulate_expr_stack(&parsed[..jump_idx])?;
    let fallthrough_stack = simulate_expr_stack(&parsed[jump_idx + 1..target_idx])?;
    if jump_stack.len() != 1 || fallthrough_stack.len() != 1 {
        return None;
    }
    let jump_domain = jumpifx_residual_origin_domain(jump_stack[0].origin, local_domains);
    let fallthrough_domain =
        jumpifx_residual_origin_domain(fallthrough_stack[0].origin, local_domains);
    (jump_domain == fallthrough_domain).then_some(jump_domain)
}

pub(super) fn plain_backedge_discards_fused_increment_status(
    parsed: &[(usize, ParsedOp)],
    jump_idx: usize,
    target_pc: usize,
) -> bool {
    if target_pc != 0 {
        return false;
    }
    let block_start = parsed[..jump_idx]
        .iter()
        .rposition(|(_, op)| {
            matches!(
                op,
                ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::JumpIfTrueKeep(_)
                    | ParsedOp::JumpIfFalseKeep(_)
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef
            )
        })
        .map(|terminator_idx| terminator_idx + 1)
        .unwrap_or(0);
    let block = &parsed[block_start..jump_idx];
    if !block.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::HostNativeMapStringKeyIncrement { .. }
                | ParsedOp::HostNativeMapSubstrKeyIncrement { .. }
                | ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. }
        )
    }) {
        return false;
    }
    matches!(
        &parsed[block_start..=jump_idx],
        [
            ..,
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(_)),
            (_, ParsedOp::Inc),
            (_, ParsedOp::StoreLocal(_)),
            (_, ParsedOp::LoadLocal(_)),
            (_, ParsedOp::StoreLocal(_)),
            (_, ParsedOp::LoadLocal(_)),
            (_, ParsedOp::Pop),
            (_, ParsedOp::Jump(0)),
        ]
    )
}

pub(super) fn nonzero_backedge_fused_increment_status_requires_blockparam_commutation(
    parsed: &[(usize, ParsedOp)],
    jump_idx: usize,
    target_pc: usize,
) -> bool {
    let Some((jump_pc, _)) = parsed.get(jump_idx) else {
        return false;
    };
    if target_pc == 0 || target_pc >= *jump_pc {
        return false;
    }
    let block_start = parsed[..jump_idx]
        .iter()
        .rposition(|(_, op)| {
            matches!(
                op,
                ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::JumpIfTrueKeep(_)
                    | ParsedOp::JumpIfFalseKeep(_)
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef
            )
        })
        .map(|terminator_idx| terminator_idx + 1)
        .unwrap_or(0);
    let block = &parsed[block_start..jump_idx];
    if !block.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::HostNativeMapStringKeyIncrement { .. }
                | ParsedOp::HostNativeMapSubstrKeyIncrement { .. }
                | ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. }
        )
    }) {
        return false;
    }
    matches!(
        &parsed[block_start..=jump_idx],
        [
            ..,
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(_)),
            (_, ParsedOp::Inc),
            (_, ParsedOp::StoreLocal(_)),
            (_, ParsedOp::LoadLocal(_)),
            (_, ParsedOp::StoreLocal(_)),
            (_, ParsedOp::LoadLocal(_)),
            (_, ParsedOp::Pop),
            (_, ParsedOp::Jump(target)),
        ] if *target == target_pc
    )
}

fn plain_jump_status_stack_carry_domains(
    parsed: &[(usize, ParsedOp)],
    jump_idx: usize,
    local_domains: Option<&[LocalDomain]>,
) -> Option<Vec<LocalDomain>> {
    let block_start = parsed[..jump_idx]
        .iter()
        .rposition(|(_, op)| {
            matches!(
                op,
                ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::JumpIfTrueKeep(_)
                    | ParsedOp::JumpIfFalseKeep(_)
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef
            )
        })
        .map(|terminator_idx| terminator_idx + 1)
        .unwrap_or(0);
    let expr_stack = simulate_expr_stack(&parsed[block_start..jump_idx])
        .or_else(|| simulate_expr_stack(&parsed[..jump_idx]))?;
    if expr_stack.len() < 2
        || !expr_stack
            .iter()
            .any(|expr| matches!(expr.origin, Origin::StatusI64))
    {
        return None;
    }
    Some(
        expr_stack
            .iter()
            .map(|expr| jumpifx_residual_origin_domain(expr.origin, local_domains))
            .collect(),
    )
}

pub(super) fn jumpifx_residual_block_payloads(
    parsed: &[(usize, ParsedOp)],
    local_domains: Option<&[LocalDomain]>,
) -> std::collections::HashMap<usize, Vec<LocalDomain>> {
    let mut payloads = std::collections::HashMap::new();
    for (idx, (branch_pc, branch_op)) in parsed.iter().enumerate() {
        let target_pc = match branch_op {
            ParsedOp::JumpIfTrue(target) | ParsedOp::JumpIfFalse(target) => *target,
            _ => continue,
        };
        let target_pc = canonical_lowered_jump_target(parsed, target_pc);
        let mut local_block_start = parsed[..idx]
            .iter()
            .rposition(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::Jump(_)
                        | ParsedOp::JumpIfTrue(_)
                        | ParsedOp::JumpIfFalse(_)
                        | ParsedOp::JumpIfTrueKeep(_)
                        | ParsedOp::JumpIfFalseKeep(_)
                        | ParsedOp::Return
                        | ParsedOp::ReturnUndef
                )
            })
            .map(|terminator_idx| terminator_idx + 1)
            .unwrap_or(0);
        if matches!(
            parsed.get(local_block_start).map(|(_, op)| op),
            Some(ParsedOp::Pop)
        ) {
            local_block_start += 1;
        }
        if block_contains_scanner_predicate_materialization(&parsed[local_block_start..=idx]) {
            continue;
        }
        let simulated_residual_domains = simulate_expr_stack(&parsed[..idx])
            .or_else(|| simulate_expr_stack(&parsed[local_block_start..idx]))
            .and_then(|expr_stack| {
                if expr_stack.len() < 2 {
                    return None;
                }
                let mut domains = expr_stack[..expr_stack.len() - 1]
                    .iter()
                    .map(|expr| jumpifx_residual_origin_domain(expr.origin, local_domains))
                    .collect::<Vec<_>>();
                if domains.len() == 1
                    && idx >= 2
                    && matches!(
                        (&parsed[idx - 2].1, &parsed[idx - 1].1),
                        (ParsedOp::CallObjectMethod1MixedObjRet { .. }, ParsedOp::Dup)
                    )
                {
                    domains[0] = LocalDomain::ObjectBits;
                }
                if domains.len() >= 2
                    && matches!(domains.first(), Some(LocalDomain::RawF64))
                    && parsed[local_block_start..idx].iter().any(|(_, op)| {
                        matches!(
                            op,
                            ParsedOp::CallObjectMethod0Void { .. }
                                | ParsedOp::CallObjectMethod1MixedVoid { .. }
                                | ParsedOp::CallObjectMethod1ObjVoid { .. }
                                | ParsedOp::CallObjectMethod2MixedVoid { .. }
                                | ParsedOp::CallObjectMethod4MixedVoid { .. }
                                | ParsedOp::CallObjectMethod6MixedVoid { .. }
                                | ParsedOp::HostNativeMethod2Void { .. }
                        )
                    })
                {
                    domains[0] = LocalDomain::BooleanI64;
                }
                Some(domains)
            });
        let residual_domains = if let Some(domains) = simulated_residual_domains {
            domains
        } else if idx >= 3
            && matches!(
                (&parsed[idx - 3].1, &parsed[idx - 2].1, &parsed[idx - 1].1),
                (
                    ParsedOp::LoadLocal(_),
                    ParsedOp::LoadLocal(_),
                    ParsedOp::LoadLocal(_)
                )
            )
        {
            match (&parsed[idx - 3].1, &parsed[idx - 2].1, &parsed[idx - 1].1) {
                (
                    ParsedOp::LoadLocal(lhs_slot),
                    ParsedOp::LoadLocal(rhs_slot),
                    ParsedOp::LoadLocal(_cond_slot),
                ) => [*lhs_slot, *rhs_slot]
                    .into_iter()
                    .map(|slot| {
                        local_domains
                            .and_then(|domains| domains.get(usize::from(slot)).copied())
                            .unwrap_or(LocalDomain::RawF64)
                    })
                    .collect::<Vec<_>>(),
                _ => unreachable!("guarded by matches! above"),
            }
        } else if let Some(domains) =
            short_circuit_keep_residual_payload_domains(parsed, idx, local_domains)
        {
            domains
        } else if idx >= 1
            && matches!(
                parsed.get(idx - 1).map(|(_, op)| op),
                Some(ParsedOp::CallDirect { arity: 2, .. })
            )
        {
            let Some((_, ParsedOp::BranchJoinedSetIndexOnObject(entry_payload))) = parsed
                [idx + 1..]
                .iter()
                .find(|(_, op)| matches!(op, ParsedOp::BranchJoinedSetIndexOnObject(_)))
            else {
                continue;
            };
            [entry_payload.receiver_slot, entry_payload.index_slot]
                .into_iter()
                .map(|slot| {
                    local_domains
                        .and_then(|domains| domains.get(usize::from(slot)).copied())
                        .unwrap_or(LocalDomain::RawF64)
                })
                .collect::<Vec<_>>()
        } else {
            continue;
        };
        if residual_domains.is_empty() {
            continue;
        }
        let Some((fall_pc, _)) = parsed.get(idx + 1) else {
            continue;
        };
        if !parsed.iter().any(|(pc, _)| *pc == target_pc) {
            continue;
        };
        let fall_incoming = parsed
            .iter()
            .filter(|(pc, op)| {
                *pc != *branch_pc
                    && matches!(
                        op,
                        ParsedOp::Jump(target)
                            | ParsedOp::JumpIfTrue(target)
                            | ParsedOp::JumpIfFalse(target)
                            | ParsedOp::JumpIfTrueKeep(target)
                            | ParsedOp::JumpIfFalseKeep(target)
                            if *target == *fall_pc
                    )
            })
            .count();
        if fall_incoming != 0 {
            continue;
        }
        payloads.insert(*fall_pc, residual_domains.clone());
        payloads.insert(target_pc, residual_domains);
    }
    for (_, op) in parsed {
        let ParsedOp::Jump(target_pc) = op else {
            continue;
        };
        if parsed.iter().any(|(pc, op)| {
            *pc == *target_pc && matches!(op, ParsedOp::BranchJoinedSetIndexOnObject(_))
        }) {
            payloads
                .entry(*target_pc)
                .or_insert_with(|| vec![LocalDomain::RawF64]);
        }
    }
    for (idx, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::Jump(target_pc) = op else {
            continue;
        };
        if idx >= 1
            && matches!(
                parsed.get(idx - 1).map(|(_, op)| op),
                Some(
                    ParsedOp::CallObjectMethod0Void { .. }
                        | ParsedOp::CallObjectMethod1MixedVoid { .. }
                        | ParsedOp::CallObjectMethod1ObjVoid { .. }
                        | ParsedOp::CallObjectMethod2MixedVoid { .. }
                        | ParsedOp::CallObjectMethod4MixedVoid { .. }
                        | ParsedOp::CallObjectMethod6MixedVoid { .. }
                        | ParsedOp::HostNativeMethod2Void { .. }
                )
            )
        {
            if let Some(existing) = payloads.get_mut(target_pc) {
                if matches!(existing.first(), Some(LocalDomain::RawF64)) {
                    existing[0] = LocalDomain::BooleanI64;
                }
            }
        }
        if let Some(domains) = plain_jump_status_stack_carry_domains(parsed, idx, local_domains) {
            match payloads.get(target_pc) {
                Some(existing) if existing.len() == domains.len() => {
                    let refines_existing = existing.iter().zip(domains.iter()).any(|(old, new)| {
                        matches!(old, LocalDomain::RawF64) && matches!(new, LocalDomain::BooleanI64)
                    });
                    if refines_existing {
                        payloads.insert(*target_pc, domains);
                    }
                }
                Some(_) => {}
                None => {
                    payloads.insert(*target_pc, domains);
                }
            }
            continue;
        }
        if payloads.contains_key(target_pc) {
            continue;
        }
        if let Some(domain) =
            plain_jump_single_stack_carry_domain(parsed, idx, *target_pc, local_domains)
        {
            let source_block_pc = parsed[..idx]
                .iter()
                .rposition(|(_, op)| {
                    matches!(
                        op,
                        ParsedOp::Jump(_)
                            | ParsedOp::JumpIfTrue(_)
                            | ParsedOp::JumpIfFalse(_)
                            | ParsedOp::JumpIfTrueKeep(_)
                            | ParsedOp::JumpIfFalseKeep(_)
                            | ParsedOp::Return
                            | ParsedOp::ReturnUndef
                    )
                })
                .and_then(|terminator_idx| parsed.get(terminator_idx + 1))
                .map(|(pc, _)| *pc)
                .unwrap_or(0);
            let mut domains = payloads.get(&source_block_pc).cloned().unwrap_or_default();
            domains.push(domain);
            payloads.insert(*target_pc, domains);
        }
    }
    payloads
}

fn block_contains_scanner_predicate_materialization(parsed: &[(usize, ParsedOp)]) -> bool {
    parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::ScannerAsciiWordPredicate { .. }
                | ParsedOp::ScannerAsciiIdentPredicate { .. }
                | ParsedOp::ScannerAsciiIdentifierStartPredicate { .. }
                | ParsedOp::ScannerAsciiLineBreakPredicate { .. }
        )
    })
}

fn short_circuit_keep_residual_payload_domains(
    parsed: &[(usize, ParsedOp)],
    branch_idx: usize,
    local_domains: Option<&[LocalDomain]>,
) -> Option<Vec<LocalDomain>> {
    if branch_idx < 4 {
        return None;
    }
    if !matches!(
        parsed.get(branch_idx.wrapping_sub(1)).map(|(_, op)| op),
        Some(ParsedOp::CallDirect { arity: 2, .. })
    ) {
        return None;
    }
    let keep_idx = parsed[..branch_idx].iter().rposition(|(_, op)| {
        matches!(
            op,
            ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_)
        )
    })?;
    let pop_between = parsed[keep_idx + 1..branch_idx]
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::Pop));
    if !pop_between || keep_idx < 3 {
        return None;
    }
    let (
        ParsedOp::LoadLocal(lhs_slot),
        ParsedOp::LoadLocal(rhs_slot),
        ParsedOp::LoadLocal(_keep_condition_slot),
    ) = (
        &parsed[keep_idx - 3].1,
        &parsed[keep_idx - 2].1,
        &parsed[keep_idx - 1].1,
    )
    else {
        return None;
    };
    Some(
        [*lhs_slot, *rhs_slot]
            .into_iter()
            .map(|slot| {
                local_domains
                    .and_then(|domains| domains.get(usize::from(slot)).copied())
                    .unwrap_or(LocalDomain::RawF64)
            })
            .collect(),
    )
}

pub(super) fn short_circuit_branch_local_payload_slots(
    parsed: &[(usize, ParsedOp)],
    branch_idx: usize,
) -> Option<[u16; 2]> {
    if branch_idx < 3 {
        return None;
    }
    let (
        ParsedOp::LoadLocal(lhs_slot),
        ParsedOp::LoadLocal(rhs_slot),
        ParsedOp::LoadLocal(_condition_slot),
    ) = (
        &parsed[branch_idx - 3].1,
        &parsed[branch_idx - 2].1,
        &parsed[branch_idx - 1].1,
    )
    else {
        return None;
    };
    Some([*lhs_slot, *rhs_slot])
}
