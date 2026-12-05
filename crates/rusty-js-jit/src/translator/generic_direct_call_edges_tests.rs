use super::*;

fn stable_callee_preload(
    callee_slot: u16,
    callee_payload: i64,
    numeric_return_arity: Option<u8>,
    string_return_arity: Option<u8>,
) -> StableCalleePreloadSpec {
    StableCalleePreloadSpec {
        callee_slot,
        callee_payload,
        object_return_nonnull_guard_factory: false,
        string_return_arity,
        numeric_return_arity,
        object_arg_param_mask: 0,
        object_mutation_arg_param_mask: 0,
        bytecode_effect_descriptor: None,
        pure_primitive_boolean_predicate_effect: false,
    }
}

#[test]
fn generic_direct_call_edges_recover_ordered_operands_and_resume() {
    let parsed = vec![
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::LoadLocal(2)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (14, ParsedOp::Return),
    ];

    assert_eq!(
        generic_direct_call_edges(&parsed),
        vec![GenericDirectCallEdge {
            call_pc: 12,
            resume_pc: 14,
            callee_slot: 4,
            arguments: vec![Origin::Local(1), Origin::Local(2)],
            continuation: GenericDirectCallContinuation::Return,
        }]
    );
}

#[test]
fn generic_direct_call_edges_classify_truthy_and_falsy_result_consumers() {
    let truthy = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (8, ParsedOp::JumpIfTrueKeep(21)),
    ];
    let falsy = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (8, ParsedOp::JumpIfFalseKeep(21)),
    ];

    assert!(matches!(
        generic_direct_call_edges(&truthy).as_slice(),
        [GenericDirectCallEdge {
            continuation: GenericDirectCallContinuation::TruthyBranch { target_pc: 21 },
            ..
        }]
    ));
    assert!(matches!(
        generic_direct_call_edges(&falsy).as_slice(),
        [GenericDirectCallEdge {
            continuation: GenericDirectCallContinuation::FalsyBranch { target_pc: 21 },
            ..
        }]
    ));
}

#[test]
fn generic_direct_call_edges_refuse_mismatched_or_unresumable_sites() {
    let mismatched = vec![
        (0, ParsedOp::LoadLocal(1)),
        (3, ParsedOp::LoadLocal(2)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (8, ParsedOp::Return),
    ];
    let terminal = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
    ];

    assert!(generic_direct_call_edges(&mismatched).is_empty());
    assert!(generic_direct_call_edges(&terminal).is_empty());

    let unsupported_continuation = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (8, ParsedOp::Pop),
    ];
    assert!(generic_direct_call_edges(&unsupported_continuation).is_empty());
}

#[test]
fn generic_direct_call_preload_bindings_require_unique_matching_result_facts() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(4)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::LoadLocal(2)),
        (
            9,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (11, ParsedOp::Return),
    ];
    let edges = generic_direct_call_edges(&parsed);

    assert_eq!(
        generic_direct_call_preload_bindings(
            &edges,
            &[stable_callee_preload(4, 91, Some(2), None)],
        ),
        vec![GenericDirectCallPreloadBinding {
            call_pc: 9,
            callee_slot: 4,
            callee_payload: 91,
            normal_result: GenericDirectCallNormalResult::Numeric,
        }]
    );

    assert!(generic_direct_call_preload_bindings(
        &edges,
        &[stable_callee_preload(4, 91, Some(1), None)],
    )
    .is_empty());
    assert!(generic_direct_call_preload_bindings(
        &edges,
        &[
            stable_callee_preload(4, 91, Some(2), None),
            stable_callee_preload(4, 92, Some(2), None),
        ],
    )
    .is_empty());
    assert!(generic_direct_call_preload_bindings(
        &edges,
        &[stable_callee_preload(4, 91, Some(2), Some(2))],
    )
    .is_empty());
}

#[test]
fn generic_direct_call_completion_descriptors_preserve_three_way_ownership() {
    let edge = GenericDirectCallEdge {
        call_pc: 12,
        resume_pc: 14,
        callee_slot: 4,
        arguments: vec![Origin::Local(1), Origin::Local(2)],
        continuation: GenericDirectCallContinuation::Return,
    };
    let binding = GenericDirectCallPreloadBinding {
        call_pc: 12,
        callee_slot: 4,
        callee_payload: 91,
        normal_result: GenericDirectCallNormalResult::Numeric,
    };

    assert_eq!(
        generic_direct_call_completion_descriptors(
            std::slice::from_ref(&edge),
            std::slice::from_ref(&binding),
        ),
        vec![GenericDirectCallCompletionDescriptor {
            edge: edge.clone(),
            binding,
            pre_effect_deopt_resume_pc: 12,
            abrupt_transport: GenericDirectCallAbruptTransport::RuntimeSideEffectError,
        }]
    );
    assert!(generic_direct_call_completion_descriptors(
        std::slice::from_ref(&edge),
        &[
            binding,
            GenericDirectCallPreloadBinding {
                callee_payload: 92,
                ..binding
            },
        ],
    )
    .is_empty());
}

#[test]
fn generic_tagged_value_completion_descriptor_needs_no_scalar_preload() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::LoadLocal(0)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 2,
            },
        ),
        (8, ParsedOp::JumpIfFalseKeep(21)),
    ];
    let edges = generic_direct_call_edges(&parsed);

    assert_eq!(
        generic_tagged_value_call_completion_descriptors(&edges),
        vec![GenericTaggedValueCallCompletionDescriptor {
            edge: GenericDirectCallEdge {
                call_pc: 6,
                resume_pc: 8,
                callee_slot: 2,
                arguments: vec![Origin::Local(0)],
                continuation: GenericDirectCallContinuation::FalsyBranch { target_pc: 21 },
            },
            pre_effect_deopt_resume_pc: 6,
            abrupt_transport: GenericDirectCallAbruptTransport::RuntimeSideEffectError,
        }]
    );
}
