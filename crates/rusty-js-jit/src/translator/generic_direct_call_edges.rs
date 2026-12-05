use super::admission_sim::simulate_block_stack;
use super::admission_types::{Origin, ParsedOp};
use super::direct_call_facts::StableCalleePreloadSpec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GenericDirectCallEdge {
    pub(super) call_pc: usize,
    pub(super) resume_pc: usize,
    pub(super) callee_slot: u16,
    pub(super) arguments: Vec<Origin>,
    pub(super) continuation: GenericDirectCallContinuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GenericDirectCallContinuation {
    TruthyBranch { target_pc: usize },
    FalsyBranch { target_pc: usize },
    Return,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GenericDirectCallPreloadBinding {
    pub(super) call_pc: usize,
    pub(super) callee_slot: u16,
    pub(super) callee_payload: i64,
    pub(super) normal_result: GenericDirectCallNormalResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GenericDirectCallNormalResult {
    Numeric,
    String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GenericDirectCallCompletionDescriptor {
    pub(super) edge: GenericDirectCallEdge,
    pub(super) binding: GenericDirectCallPreloadBinding,
    pub(super) pre_effect_deopt_resume_pc: usize,
    pub(super) abrupt_transport: GenericDirectCallAbruptTransport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GenericDirectCallAbruptTransport {
    RuntimeSideEffectError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GenericTaggedValueCallCompletionDescriptor {
    pub(super) edge: GenericDirectCallEdge,
    pub(super) pre_effect_deopt_resume_pc: usize,
    pub(super) abrupt_transport: GenericDirectCallAbruptTransport,
}

pub(super) fn generic_direct_call_edges(
    parsed: &[(usize, ParsedOp)],
) -> Vec<GenericDirectCallEdge> {
    let mut edges = Vec::new();
    for (index, (call_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::CallDirect { arity, callee_slot } = *op else {
            continue;
        };
        let Some((resume_pc, next)) = parsed.get(index + 1) else {
            continue;
        };
        let continuation = match next {
            ParsedOp::JumpIfTrueKeep(target_pc) => GenericDirectCallContinuation::TruthyBranch {
                target_pc: *target_pc,
            },
            ParsedOp::JumpIfFalseKeep(target_pc) => GenericDirectCallContinuation::FalsyBranch {
                target_pc: *target_pc,
            },
            ParsedOp::Return => GenericDirectCallContinuation::Return,
            _ => continue,
        };
        let Some(stack) = simulate_block_stack(&parsed[..index]) else {
            continue;
        };
        let required = usize::from(arity) + 1;
        if stack.len() < required {
            continue;
        }
        let callee_index = stack.len() - required;
        if !matches!(stack[callee_index], Origin::Local(slot) if slot == callee_slot) {
            continue;
        }
        edges.push(GenericDirectCallEdge {
            call_pc: *call_pc,
            resume_pc: *resume_pc,
            callee_slot,
            arguments: stack[callee_index + 1..].to_vec(),
            continuation,
        });
    }
    edges
}

pub(super) fn generic_direct_call_preload_bindings(
    edges: &[GenericDirectCallEdge],
    stable_callee_preloads: &[StableCalleePreloadSpec],
) -> Vec<GenericDirectCallPreloadBinding> {
    edges
        .iter()
        .filter_map(|edge| {
            let mut matches = stable_callee_preloads
                .iter()
                .filter(|spec| spec.callee_slot == edge.callee_slot);
            let spec = matches.next()?;
            if matches.next().is_some() {
                return None;
            }

            let arity = edge.arguments.len().try_into().ok()?;
            let normal_result = match (
                spec.numeric_return_arity == Some(arity),
                spec.string_return_arity == Some(arity),
            ) {
                (true, false) => GenericDirectCallNormalResult::Numeric,
                (false, true) => GenericDirectCallNormalResult::String,
                _ => return None,
            };
            Some(GenericDirectCallPreloadBinding {
                call_pc: edge.call_pc,
                callee_slot: edge.callee_slot,
                callee_payload: spec.callee_payload,
                normal_result,
            })
        })
        .collect()
}

pub(super) fn generic_direct_call_completion_descriptors(
    edges: &[GenericDirectCallEdge],
    bindings: &[GenericDirectCallPreloadBinding],
) -> Vec<GenericDirectCallCompletionDescriptor> {
    edges
        .iter()
        .filter_map(|edge| {
            let mut matches = bindings.iter().filter(|binding| {
                binding.call_pc == edge.call_pc && binding.callee_slot == edge.callee_slot
            });
            let binding = matches.next()?;
            if matches.next().is_some() {
                return None;
            }
            Some(GenericDirectCallCompletionDescriptor {
                edge: edge.clone(),
                binding: *binding,
                pre_effect_deopt_resume_pc: edge.call_pc,
                abrupt_transport: GenericDirectCallAbruptTransport::RuntimeSideEffectError,
            })
        })
        .collect()
}

pub(super) fn generic_tagged_value_call_completion_descriptors(
    edges: &[GenericDirectCallEdge],
) -> Vec<GenericTaggedValueCallCompletionDescriptor> {
    edges
        .iter()
        .cloned()
        .map(|edge| GenericTaggedValueCallCompletionDescriptor {
            pre_effect_deopt_resume_pc: edge.call_pc,
            edge,
            abrupt_transport: GenericDirectCallAbruptTransport::RuntimeSideEffectError,
        })
        .collect()
}
