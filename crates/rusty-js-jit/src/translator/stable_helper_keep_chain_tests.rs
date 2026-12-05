use super::*;

#[test]
fn stable_helper_predicate_keep_chain_classifies_direct_call_chain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(64)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::GetPropOnObject(64)),
        (12, ParsedOp::StrictEq),
        (13, ParsedOp::JumpIfFalseKeep(18)),
        (18, ParsedOp::Pop),
        (
            19,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (25, ParsedOp::LoadLocal(3)),
        (28, ParsedOp::LoadLocal(0)),
        (31, ParsedOp::GetPropOnObject(65)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(65)),
        (
            40,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 3,
            },
        ),
        (42, ParsedOp::JumpIfFalseKeep(18)),
        (47, ParsedOp::Pop),
        (
            48,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 4,
            },
        ),
        (54, ParsedOp::LoadLocal(4)),
        (57, ParsedOp::LoadLocal(0)),
        (60, ParsedOp::GetPropOnObject(66)),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::GetPropOnObject(66)),
        (
            69,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (71, ParsedOp::Return),
        (72, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        stable_helper_predicate_keep_chain(&parsed, 5),
        Some(StableHelperPredicateKeepChain {
            first_keep_pc: 13,
            keep_count: 2,
            direct_call_count: 2,
            tail_call_count: 1,
        })
    );
    assert!(scanner_predicate_keep_chain_detail(&parsed, 5)
        .unwrap()
        .contains("stable_helper_chain=Some"));
}

#[test]
fn stable_helper_value_keep_chain_classifies_sliced_to_array_or_chain() {
    let parsed = sliced_to_array_value_keep_chain_parsed();

    assert_eq!(
        stable_helper_value_keep_chain(&parsed, 4),
        Some(StableHelperValueKeepChain {
            first_keep_pc: 14,
            keep_count: 3,
            direct_call_count: 4,
            return_pc: 77,
            candidate_materialization_slots: vec![3, 4, 5, 6],
        })
    );
    let detail = jumpifkeep_refusal_detail(
        &parsed,
        4,
        scanner_predicate_keep_chain_detail(&parsed, 4).unwrap_or_default(),
    );
    assert!(
        detail.contains("stable_helper_value_chain=Some"),
        "missing value-chain classifier: {detail}"
    );
}

#[test]
fn stable_helper_value_keep_chain_rewrites_to_materialized_object_returns() {
    let mut parsed = sliced_to_array_value_keep_chain_parsed();
    rewrite_stable_helper_value_keep_chain(&mut parsed);

    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))));
    assert_eq!(direct_call1_object_return_sites(&parsed), vec![(8, 3, 3)]);
    assert_eq!(
        direct_call2_object_return_sites(&parsed),
        vec![(30, 4, 4), (50, 5, 5)]
    );
    assert_eq!(
        direct_call0_object_return_store_sites(&parsed),
        vec![(68, 6, 6)]
    );
    assert_eq!(
        materialized_helper_object_return_arg_sites(&parsed),
        vec![(8, 3, 0), (30, 4, 0), (50, 5, 0)]
    );

    let mut slots = mixed_domain_slots(&parsed, &[]);
    for (_, _, arg_slot) in materialized_helper_object_return_arg_sites(&parsed) {
        push_unique_sorted(&mut slots.object_slots, arg_slot);
    }
    assert!(slots.object_slots.contains(&0));
    assert!(slots.object_slots.contains(&3));
    assert!(slots.object_slots.contains(&4));
    assert!(slots.object_slots.contains(&5));
    assert!(slots.object_slots.contains(&6));
    assert!(materialized_object_or_undefined_entry_return_candidate(
        &parsed, &slots
    ));

    parsed.push((79, ParsedOp::PushI32(0)));
    parsed.push((80, ParsedOp::Return));
    assert!(materialized_object_or_undefined_entry_return_candidate(
        &parsed, &slots
    ));
}

fn sliced_to_array_value_keep_chain_parsed() -> Vec<(usize, ParsedOp)> {
    vec![
        (
            0,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (6, ParsedOp::LoadLocal(3)),
        (9, ParsedOp::LoadLocal(0)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (14, ParsedOp::JumpIfTrueKeep(77)),
        (19, ParsedOp::Pop),
        (
            20,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 4,
            },
        ),
        (26, ParsedOp::LoadLocal(4)),
        (29, ParsedOp::LoadLocal(0)),
        (32, ParsedOp::LoadLocal(1)),
        (
            35,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (37, ParsedOp::JumpIfTrueKeep(77)),
        (42, ParsedOp::Pop),
        (
            43,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 2,
                local_slot: 5,
            },
        ),
        (49, ParsedOp::LoadLocal(5)),
        (52, ParsedOp::LoadLocal(0)),
        (55, ParsedOp::LoadLocal(1)),
        (
            58,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 5,
            },
        ),
        (60, ParsedOp::JumpIfTrueKeep(77)),
        (65, ParsedOp::Pop),
        (
            66,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 3,
                local_slot: 6,
            },
        ),
        (72, ParsedOp::LoadLocal(6)),
        (
            75,
            ParsedOp::CallDirect {
                arity: 0,
                callee_slot: 6,
            },
        ),
        (77, ParsedOp::Return),
        (78, ParsedOp::ReturnUndef),
    ]
}

#[test]
fn stable_helper_predicate_keep_chain_rewrites_to_false_return() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(64)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::GetPropOnObject(64)),
        (12, ParsedOp::StrictEq),
        (13, ParsedOp::JumpIfFalseKeep(18)),
        (18, ParsedOp::Pop),
        (
            19,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (25, ParsedOp::LoadLocal(3)),
        (28, ParsedOp::LoadLocal(0)),
        (31, ParsedOp::GetPropOnObject(65)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(65)),
        (
            40,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 3,
            },
        ),
        (42, ParsedOp::JumpIfFalseKeep(18)),
        (47, ParsedOp::Pop),
        (
            48,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 4,
            },
        ),
        (54, ParsedOp::LoadLocal(4)),
        (57, ParsedOp::LoadLocal(0)),
        (60, ParsedOp::GetPropOnObject(66)),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::GetPropOnObject(66)),
        (
            69,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (71, ParsedOp::Return),
        (72, ParsedOp::ReturnUndef),
    ];

    rewrite_stable_helper_predicate_keep_chain(&mut parsed);

    assert!(matches!(parsed[5], (13, ParsedOp::JumpIfFalse(73))));
    assert!(!parsed
        .iter()
        .any(|(pc, op)| { matches!((*pc, op), (18, ParsedOp::Pop) | (47, ParsedOp::Pop)) }));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (42, ParsedOp::JumpIfFalse(73)))));
    assert!(matches!(
        parsed.as_slice(),
        [.., (73, ParsedOp::PushI32(0)), (74, ParsedOp::Return)]
    ));
}

#[test]
fn stable_helper_predicate_keep_chain_accepts_negated_tail_call() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushNull),
        (4, ParsedOp::Ne),
        (5, ParsedOp::JumpIfFalseKeep(49)),
        (10, ParsedOp::Pop),
        (
            11,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 1,
            },
        ),
        (17, ParsedOp::LoadLocal(1)),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::GetPropOnObject(0)),
        (
            26,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 1,
            },
        ),
        (28, ParsedOp::JumpIfFalseKeep(49)),
        (33, ParsedOp::Pop),
        (
            34,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 2,
            },
        ),
        (40, ParsedOp::LoadLocal(2)),
        (43, ParsedOp::LoadLocal(0)),
        (
            46,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 2,
            },
        ),
        (48, ParsedOp::Not),
        (49, ParsedOp::Return),
        (50, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        stable_helper_predicate_keep_chain(&parsed, 3),
        Some(StableHelperPredicateKeepChain {
            first_keep_pc: 5,
            keep_count: 2,
            direct_call_count: 2,
            tail_call_count: 1,
        })
    );

    rewrite_stable_helper_predicate_keep_chain(&mut parsed);

    assert!(matches!(parsed[3], (5, ParsedOp::JumpIfFalse(51))));
    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))));
    assert!(!parsed
        .iter()
        .any(|(pc, op)| { matches!((*pc, op), (10, ParsedOp::Pop) | (33, ParsedOp::Pop)) }));
    assert!(matches!(
        parsed.as_slice(),
        [.., (51, ParsedOp::PushI32(0)), (52, ParsedOp::Return)]
    ));
}

#[test]
fn stable_helper_predicate_keep_chain_accepts_intermediate_materialized_helper_result() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushNull),
        (4, ParsedOp::Ne),
        (5, ParsedOp::JumpIfFalseKeep(28)),
        (10, ParsedOp::Pop),
        (
            11,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (17, ParsedOp::LoadLocal(3)),
        (20, ParsedOp::InitLocal(1)),
        (23, ParsedOp::LoadLocal(1)),
        (26, ParsedOp::LoadLocal(0)),
        (29, ParsedOp::GetPropOnObject(0)),
        (
            32,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (34, ParsedOp::JumpIfFalseKeep(55)),
        (39, ParsedOp::Pop),
        (
            40,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 4,
            },
        ),
        (46, ParsedOp::LoadLocal(4)),
        (49, ParsedOp::InitLocal(2)),
        (52, ParsedOp::LoadLocal(2)),
        (55, ParsedOp::LoadLocal(0)),
        (
            58,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 4,
            },
        ),
        (60, ParsedOp::Not),
        (61, ParsedOp::Return),
        (62, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        stable_helper_predicate_keep_chain(&parsed, 3),
        Some(StableHelperPredicateKeepChain {
            first_keep_pc: 5,
            keep_count: 2,
            direct_call_count: 2,
            tail_call_count: 1,
        })
    );

    rewrite_stable_helper_predicate_keep_chain(&mut parsed);

    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (5, ParsedOp::JumpIfFalse(63)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (34, ParsedOp::JumpIfFalse(63)))));
}
