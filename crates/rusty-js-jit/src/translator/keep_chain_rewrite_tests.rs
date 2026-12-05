use super::*;

#[test]
fn scanner_predicate_keep_chain_classifies_word_scanner_or_chain() {
    let parsed = vec![
        (30, ParsedOp::LoadLocal(8)),
        (33, ParsedOp::PushI32(95)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrueKeep(64)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(8)),
        (48, ParsedOp::PushI32(48)),
        (53, ParsedOp::Ge),
        (54, ParsedOp::JumpIfFalseKeep(64)),
        (59, ParsedOp::Pop),
        (60, ParsedOp::LoadLocal(8)),
        (63, ParsedOp::PushI32(57)),
        (68, ParsedOp::Le),
        (69, ParsedOp::JumpIfTrueKeep(94)),
        (74, ParsedOp::InitLocal(9)),
    ];

    assert_eq!(
        scanner_predicate_keep_chain(&parsed, 3),
        Some(ScannerPredicateKeepChain {
            first_keep_pc: 39,
            keep_count: 3,
            tested_slot: 8,
            materialized_slot: Some(9),
        })
    );
    assert_eq!(
        scanner_predicate_materialization_contract(&parsed, 3),
        Some(ScannerPredicateMaterializationContract {
            first_keep_pc: 39,
            tested_slot: 8,
            materialized_slot: 9,
            true_keep_count: 2,
            false_keep_count: 1,
            requires_synthetic_boolean: true,
        })
    );
    assert_eq!(
        scanner_predicate_materialization_contracts(&parsed, 3),
        vec![
            ScannerPredicateMaterializationContract {
                first_keep_pc: 39,
                tested_slot: 8,
                materialized_slot: 9,
                true_keep_count: 2,
                false_keep_count: 1,
                requires_synthetic_boolean: true,
            },
            ScannerPredicateMaterializationContract {
                first_keep_pc: 54,
                tested_slot: 8,
                materialized_slot: 9,
                true_keep_count: 1,
                false_keep_count: 1,
                requires_synthetic_boolean: true,
            },
        ]
    );
}

#[test]
fn jumpifkeep_kept_stack_candidate_classifies_control_residual() {
    let parsed = vec![
        (80, ParsedOp::LoadLocal(4)),
        (83, ParsedOp::PushI32(2)),
        (88, ParsedOp::Lt),
        (93, ParsedOp::JumpIfFalseKeep(120)),
        (98, ParsedOp::Pop),
        (99, ParsedOp::LoadLocal(5)),
        (102, ParsedOp::PushI32(4)),
        (107, ParsedOp::Gt),
        (112, ParsedOp::JumpIfFalse(140)),
        (120, ParsedOp::Pop),
        (121, ParsedOp::LoadLocal(6)),
        (124, ParsedOp::Return),
    ];

    assert_eq!(
        jumpifkeep_kept_stack_candidate(&parsed, 3),
        Some(JumpIfKeepKeptStackCandidate {
            keep_pc: 93,
            keep_kind: "JumpIfFalseKeep",
            keep_target_pc: 120,
            pop_pc: Some(98),
            target_op: Some("Pop"),
            kept_origin: Origin::ComparisonResult,
            kept_locals: vec![4],
            kept_integer_rooted: false,
            incoming_to_keep_target: 0,
            incoming_to_pop: 0,
            materialized_slot: None,
            next_plain_branch_pc: Some(112),
        })
    );
}

#[test]
fn jumpifkeep_refusal_detail_includes_general_kept_stack_candidate() {
    let parsed = vec![
        (80, ParsedOp::LoadLocal(4)),
        (83, ParsedOp::PushI32(2)),
        (88, ParsedOp::Lt),
        (93, ParsedOp::JumpIfFalseKeep(120)),
        (98, ParsedOp::Pop),
        (120, ParsedOp::Pop),
        (121, ParsedOp::Return),
    ];

    let detail = jumpifkeep_refusal_detail(
        &parsed,
        3,
        scanner_predicate_keep_chain_detail(&parsed, 3).unwrap_or_default(),
    );

    assert!(
        detail.contains("jumpifkeep-kept-stack"),
        "detail missing general candidate: {detail}"
    );
    assert!(
        detail.contains("kept_locals=[4]"),
        "detail missing kept local: {detail}"
    );
    assert!(
        detail.contains("target_op=Some(\"Pop\")"),
        "detail missing target op: {detail}"
    );
    assert!(
        detail.contains("context=["),
        "detail missing local op context: {detail}"
    );
    assert!(
        detail.contains("93:JumpIfFalseKeep(120)|98:Pop|120:Pop"),
        "detail missing kept-stack op window: {detail}"
    );
}

#[test]
fn local_origin_true_keep_materialization_rewrites_to_plain_branch() {
    let mut parsed = vec![
        (660, ParsedOp::LoadLocal(5)),
        (670, ParsedOp::JumpIfTrueKeep(680)),
        (675, ParsedOp::Pop),
        (676, ParsedOp::PushI32(0)),
        (680, ParsedOp::LoadLocal(5)),
        (683, ParsedOp::InitLocal(5)),
        (686, ParsedOp::LoadLocal(5)),
        (690, ParsedOp::Return),
    ];

    assert_eq!(
        jumpifkeep_kept_stack_candidate(&parsed, 1)
            .and_then(|candidate| candidate.materialized_slot),
        Some(5)
    );

    rewrite_local_origin_true_keep_materialization(&mut parsed);

    assert!(matches!(parsed[1], (670, ParsedOp::JumpIfTrue(680))));
    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))));
    assert!(!parsed
        .iter()
        .any(|(pc, op)| *pc == 675 && matches!(op, ParsedOp::Pop)));
}

#[test]
fn short_circuit_rewrite_scans_past_nonmatching_keep() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfTrueKeep(30)),
        (9, ParsedOp::LoadLocal(7)),
        (12, ParsedOp::PushI32(48)),
        (17, ParsedOp::Ge),
        (18, ParsedOp::JumpIfFalse(60)),
        (24, ParsedOp::LoadLocal(7)),
        (27, ParsedOp::PushI32(57)),
        (32, ParsedOp::Le),
        (33, ParsedOp::JumpIfTrueKeep(49)),
        (39, ParsedOp::Pop),
        (40, ParsedOp::LoadLocal(7)),
        (43, ParsedOp::PushI32(46)),
        (48, ParsedOp::StrictEq),
        (49, ParsedOp::Not),
        (50, ParsedOp::JumpIfFalse(60)),
        (55, ParsedOp::Jump(80)),
        (60, ParsedOp::LoadLocal(6)),
        (63, ParsedOp::Inc),
        (64, ParsedOp::StoreLocal(6)),
        (80, ParsedOp::ReturnUndef),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("short-circuit rewrite should scan");

    assert!(
        parsed
            .iter()
            .any(|entry| matches!(entry, (33, ParsedOp::JumpIfTrue(60)))),
        "later exact JumpIfTrueKeep/Pop shape should rewrite: {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|entry| matches!(entry, (3, ParsedOp::JumpIfTrueKeep(30)))),
        "nonmatching earlier keep remains refused for its own rung: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|entry| matches!(entry, (39, ParsedOp::Pop))),
        "rewritten keep pop should be removed: {parsed:?}"
    );
}

#[test]
fn object_property_or_null_true_keep_setprop_materializes_branch_payloads() {
    let prop_idx = 74;
    let mut parsed = vec![
        (122, ParsedOp::PushThis),
        (123, ParsedOp::LoadLocal(1)),
        (126, ParsedOp::GetPropOnObject(prop_idx)),
        (129, ParsedOp::JumpIfTrueKeep(136)),
        (134, ParsedOp::Pop),
        (135, ParsedOp::PushNull),
        (136, ParsedOp::SetPropOnObject(prop_idx)),
        (139, ParsedOp::Pop),
        (140, ParsedOp::PushThis),
        (141, ParsedOp::PushNull),
        (142, ParsedOp::SetPropOnObject(75)),
        (145, ParsedOp::Pop),
        (146, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        jumpifkeep_kept_stack_candidate(&parsed, 3),
        Some(JumpIfKeepKeptStackCandidate {
            keep_pc: 129,
            keep_kind: "JumpIfTrueKeep",
            keep_target_pc: 136,
            pop_pc: Some(134),
            target_op: Some("Other"),
            kept_origin: Origin::Other,
            kept_locals: vec![],
            kept_integer_rooted: false,
            incoming_to_keep_target: 0,
            incoming_to_pop: 0,
            materialized_slot: None,
            next_plain_branch_pc: None,
        })
    );

    rewrite_object_property_or_null_true_keep_setprop(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))),
        "object/null SetProp keep should be consumed: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (127, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (129, ParsedOp::JumpIfFalse(134)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (130, ParsedOp::SetPropOnObject(74)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (132, ParsedOp::Jump(140)))));
    assert_eq!(
        object_property_or_null_true_keep_setprop_original_resume_pc(&parsed, 5),
        Some(136)
    );

    let domains = vec![LocalDomain::RawF64, LocalDomain::ObjectBits];
    let payloads = jumpifx_residual_block_payloads(&parsed, Some(&domains));
    assert_eq!(
        payloads.get(&130),
        Some(&vec![LocalDomain::ObjectBits, LocalDomain::RawF64])
    );
    assert_eq!(
        payloads.get(&134),
        Some(&vec![LocalDomain::ObjectBits, LocalDomain::RawF64])
    );
}

#[test]
fn scanner_method_result_or_chain_true_keep_materializes_payload_test() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::GetPropOnObject(66)),
        (7, ParsedOp::PushI32(46)),
        (12, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 66 }),
        (14, ParsedOp::JumpIfTrueKeep(30)),
        (19, ParsedOp::Pop),
        (20, ParsedOp::PushThis),
        (21, ParsedOp::Dup),
        (22, ParsedOp::GetPropOnObject(67)),
        (25, ParsedOp::LoadLocal(0)),
        (28, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 67 }),
        (30, ParsedOp::JumpIfTrueKeep(46)),
        (35, ParsedOp::Pop),
        (36, ParsedOp::PushThis),
        (37, ParsedOp::Dup),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::LoadLocal(0)),
        (44, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 68 }),
        (46, ParsedOp::JumpIfTrueKeep(62)),
        (51, ParsedOp::Pop),
        (52, ParsedOp::PushI32(0)),
        (57, ParsedOp::Return),
        (62, ParsedOp::Return),
        (63, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        scanner_method_result_or_chain_final_target(&parsed, 5),
        Some(62)
    );

    rewrite_scanner_method_result_or_chain_true_keep(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))),
        "scanner method-result OR chain should be plain-branch materialized: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (13, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (14, ParsedOp::JumpIfTrue(62)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (29, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (30, ParsedOp::JumpIfTrue(62)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (45, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (46, ParsedOp::JumpIfTrue(62)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (19, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (35, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (51, ParsedOp::Pop))));

    let domains = vec![LocalDomain::ObjectBits];
    let payloads = jumpifx_residual_block_payloads(&parsed, Some(&domains));
    assert_eq!(payloads.get(&19), Some(&vec![LocalDomain::ObjectBits]));
    assert_eq!(payloads.get(&35), Some(&vec![LocalDomain::ObjectBits]));
    assert_eq!(payloads.get(&51), Some(&vec![LocalDomain::ObjectBits]));
    assert_eq!(payloads.get(&62), Some(&vec![LocalDomain::ObjectBits]));
}

#[test]
fn scanner_method_result_or_chain_true_keep_rejects_side_edge() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::GetPropOnObject(66)),
        (7, ParsedOp::PushI32(46)),
        (12, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 66 }),
        (14, ParsedOp::JumpIfTrueKeep(30)),
        (19, ParsedOp::Pop),
        (20, ParsedOp::PushI32(0)),
        (21, ParsedOp::Jump(30)),
        (30, ParsedOp::JumpIfTrueKeep(46)),
        (35, ParsedOp::Pop),
        (36, ParsedOp::PushThis),
        (37, ParsedOp::Dup),
        (38, ParsedOp::GetPropOnObject(68)),
        (41, ParsedOp::LoadLocal(0)),
        (44, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 68 }),
        (46, ParsedOp::Return),
    ];

    rewrite_scanner_method_result_or_chain_true_keep(&mut parsed);

    assert!(
        parsed
            .iter()
            .any(|entry| matches!(entry, (14, ParsedOp::JumpIfTrueKeep(30)))),
        "side edge into the next keep target must leave the chain refused: {parsed:?}"
    );
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (13, ParsedOp::Dup))));
}

#[test]
fn kept_stack_plain_branch_target_dup_preserves_value_for_target_branch() {
    let mut parsed = vec![
        (7, ParsedOp::LoadLocal(0)),
        (10, ParsedOp::HostNativeMethod1NumRet { prop_idx: 66 }),
        (12, ParsedOp::JumpIfFalse(19)),
        (17, ParsedOp::PushI32(0)),
        (18, ParsedOp::Return),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::PushI32(4352)),
        (27, ParsedOp::Ge),
        (28, ParsedOp::JumpIfFalseKeep(478)),
        (33, ParsedOp::Pop),
        (34, ParsedOp::LoadLocal(0)),
        (37, ParsedOp::PushI32(4447)),
        (42, ParsedOp::Le),
        (43, ParsedOp::JumpIfTrue(483)),
        (49, ParsedOp::LoadLocal(0)),
        (52, ParsedOp::PushI32(9001)),
        (57, ParsedOp::StrictEq),
        (478, ParsedOp::JumpIfFalse(600)),
        (483, ParsedOp::PushI32(1)),
        (484, ParsedOp::Return),
        (600, ParsedOp::PushI32(0)),
        (601, ParsedOp::Return),
    ];

    rewrite_kept_stack_plain_branch_target_dup(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))),
        "plain-branch target keep should be consumed: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (_, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (28, ParsedOp::JumpIfFalse(478)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (33, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (478, ParsedOp::JumpIfFalse(600)))));
}

#[test]
fn kept_stack_return_target_dup_preserves_value_for_return() {
    let mut parsed = vec![
        (9, ParsedOp::JumpIfFalse(28)),
        (14, ParsedOp::PushI32(36)),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::StrictEq),
        (23, ParsedOp::Return),
        (28, ParsedOp::LoadLocal(0)),
        (31, ParsedOp::PushI32(91)),
        (36, ParsedOp::Lt),
        (37, ParsedOp::JumpIfTrueKeep(170)),
        (42, ParsedOp::Pop),
        (43, ParsedOp::LoadLocal(0)),
        (46, ParsedOp::PushI32(97)),
        (51, ParsedOp::Lt),
        (52, ParsedOp::JumpIfFalse(71)),
        (170, ParsedOp::Return),
    ];

    rewrite_kept_stack_plain_branch_target_dup(&mut parsed);

    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))),
        "return-target keep should be consumed: {parsed:?}"
    );
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (_, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (37, ParsedOp::JumpIfTrue(170)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (42, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (170, ParsedOp::Return))));
}

#[test]
fn kept_stack_plain_branch_target_dup_rejects_side_edge_to_pop() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushI32(1)),
        (8, ParsedOp::Ge),
        (9, ParsedOp::JumpIfFalseKeep(30)),
        (14, ParsedOp::Pop),
        (15, ParsedOp::PushI32(1)),
        (16, ParsedOp::Jump(14)),
        (30, ParsedOp::JumpIfFalse(50)),
        (35, ParsedOp::Return),
        (50, ParsedOp::Return),
    ];

    rewrite_kept_stack_plain_branch_target_dup(&mut parsed);

    assert!(
        parsed
            .iter()
            .any(|entry| matches!(entry, (9, ParsedOp::JumpIfFalseKeep(30)))),
        "side edge into pop must keep the branch refused: {parsed:?}"
    );
}

#[test]
fn stable_string_upvalue_eq_or_chain_rewrites_to_true_return() {
    let mut parsed = vec![
        (
            0,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 2,
            },
        ),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::LoadLocal(0)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 2,
            },
        ),
        (14, ParsedOp::InitLocal(1)),
        (17, ParsedOp::LoadLocal(1)),
        (
            20,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 1,
                local_slot: 3,
            },
        ),
        (26, ParsedOp::LoadLocal(3)),
        (29, ParsedOp::Eq),
        (30, ParsedOp::JumpIfTrueKeep(43)),
        (35, ParsedOp::Pop),
        (36, ParsedOp::LoadLocal(1)),
        (
            39,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 2,
                local_slot: 4,
            },
        ),
        (45, ParsedOp::LoadLocal(4)),
        (48, ParsedOp::Eq),
        (49, ParsedOp::JumpIfTrueKeep(62)),
        (54, ParsedOp::Pop),
        (55, ParsedOp::LoadLocal(1)),
        (
            58,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 3,
                local_slot: 5,
            },
        ),
        (64, ParsedOp::LoadLocal(5)),
        (67, ParsedOp::Eq),
        (68, ParsedOp::Return),
        (69, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        stable_string_upvalue_eq_or_chain_shape(&parsed, 9),
        Some((2, 55))
    );

    rewrite_stable_string_upvalue_eq_or_chain_true_keep(&mut parsed);

    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))));
    assert!(!parsed
        .iter()
        .any(|(pc, op)| { matches!((*pc, op), (35, ParsedOp::Pop) | (54, ParsedOp::Pop)) }));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (30, ParsedOp::JumpIfTrue(70)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (49, ParsedOp::JumpIfTrue(70)))));
    assert!(matches!(
        parsed.as_slice(),
        [.., (70, ParsedOp::PushI32(1)), (71, ParsedOp::Return)]
    ));
}

#[test]
fn stable_string_upvalue_eq_or_chain_requires_helper_prefix() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(1)),
        (
            3,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 1,
                local_slot: 3,
            },
        ),
        (9, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::Eq),
        (13, ParsedOp::JumpIfTrueKeep(26)),
        (18, ParsedOp::Pop),
        (19, ParsedOp::LoadLocal(1)),
        (
            22,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 2,
                local_slot: 4,
            },
        ),
        (28, ParsedOp::LoadLocal(4)),
        (31, ParsedOp::Eq),
        (32, ParsedOp::JumpIfTrueKeep(45)),
        (37, ParsedOp::Pop),
        (38, ParsedOp::LoadLocal(1)),
        (
            41,
            ParsedOp::StableStringUpvaluePreload {
                upvalue_slot: 3,
                local_slot: 5,
            },
        ),
        (47, ParsedOp::LoadLocal(5)),
        (50, ParsedOp::Eq),
        (51, ParsedOp::Return),
        (52, ParsedOp::ReturnUndef),
    ];

    assert_eq!(stable_string_upvalue_eq_or_chain_shape(&parsed, 4), None);
    rewrite_stable_string_upvalue_eq_or_chain_true_keep(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (13, ParsedOp::JumpIfTrueKeep(26)))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (53, ParsedOp::PushI32(1)))));
}

#[test]
fn stable_call_tail_false_keep_value_return_inserts_dup_before_branch() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalseKeep(35)),
        (8, ParsedOp::Pop),
        (
            9,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 2,
            },
        ),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::LoadLocal(0)),
        (21, ParsedOp::LoadLocal(1)),
        (
            24,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 3,
            },
        ),
        (30, ParsedOp::LoadLocal(3)),
        (
            33,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 2,
            },
        ),
        (35, ParsedOp::Return),
        (36, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        stable_call_tail_false_keep_value_return_shape(&parsed, 1),
        Some(())
    );

    rewrite_stable_call_tail_false_keep_value_return(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (2, ParsedOp::Dup))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3, ParsedOp::JumpIfFalse(35)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (8, ParsedOp::Pop))));
    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfFalseKeep(_))));
}

#[test]
fn stable_call_tail_false_keep_value_return_rejects_side_edge_to_pop() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalseKeep(35)),
        (8, ParsedOp::Pop),
        (
            9,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 2,
            },
        ),
        (15, ParsedOp::LoadLocal(2)),
        (18, ParsedOp::LoadLocal(0)),
        (21, ParsedOp::LoadLocal(1)),
        (24, ParsedOp::Jump(8)),
        (
            25,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 2,
            },
        ),
        (35, ParsedOp::Return),
        (36, ParsedOp::ReturnUndef),
    ];

    rewrite_stable_call_tail_false_keep_value_return(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (3, ParsedOp::JumpIfFalseKeep(35)))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (2, ParsedOp::Dup))));
}

#[test]
fn regexp_indexed_capture_true_keep_materializes_taken_capture_compare() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let mut parsed = vec![
        (0, ParsedOp::IcMethodResolve(exec_idx)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::IcMethodCall(exec_idx)),
        (7, ParsedOp::StoreLocal(2)),
        (8, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::PushNull),
        (10, ParsedOp::StrictNe),
        (11, ParsedOp::JumpIfFalse(52)),
        (20, ParsedOp::LoadLocal(2)),
        (23, ParsedOp::PushI32(1)),
        (28, ParsedOp::GetIndexOnObject),
        (29, ParsedOp::JumpIfTrueKeep(44)),
        (34, ParsedOp::Pop),
        (35, ParsedOp::LoadLocal(2)),
        (38, ParsedOp::PushI32(2)),
        (43, ParsedOp::GetIndexOnObject),
        (44, ParsedOp::PushConst(0.0)),
        (45, ParsedOp::Eq),
        (46, ParsedOp::JumpIfFalse(52)),
        (47, ParsedOp::PushBooleanLiteral(true)),
        (48, ParsedOp::Return),
        (52, ParsedOp::PushBooleanLiteral(false)),
        (53, ParsedOp::Return),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(6, 2, 8)]
    );
    rewrite_regexp_indexed_capture_true_keep_compare_materialization(&mut parsed);

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (29, ParsedOp::JumpIfTrue(54)))));
    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::JumpIfTrueKeep(_))));
    assert!(!parsed
        .iter()
        .any(|(pc, op)| *pc == 34 && matches!(op, ParsedOp::Pop)));
    assert!(parsed.windows(7).any(|window| {
        matches!(
            window,
            [
                (54, ParsedOp::LoadLocal(2)),
                (55, ParsedOp::PushI32(1)),
                (56, ParsedOp::GetIndexOnObject),
                (57, ParsedOp::PushConst(0.0)),
                (58, ParsedOp::Eq),
                (59, ParsedOp::JumpIfFalse(52)),
                (60, ParsedOp::Jump(47)),
            ]
        )
    }));
}

#[test]
fn and_chain_loop_condition_rewrites_false_keep_to_after_true_branch() {
    let mut parsed = vec![
        (80, ParsedOp::LoadLocal(12)),
        (83, ParsedOp::PushI32(50)),
        (88, ParsedOp::Lt),
        (93, ParsedOp::JumpIfFalseKeep(112)),
        (98, ParsedOp::Pop),
        (99, ParsedOp::LoadLocal(10)),
        (102, ParsedOp::LoadLocal(11)),
        (105, ParsedOp::Add),
        (108, ParsedOp::PushI32(4)),
        (111, ParsedOp::Le),
        (112, ParsedOp::JumpIfTrue(80)),
        (117, ParsedOp::ReturnUndef),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(matches!(parsed[3], (93, ParsedOp::JumpIfFalse(117))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (98, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (112, ParsedOp::JumpIfTrue(80)))));
}

#[test]
fn and_chain_loop_condition_rewrites_terminal_true_branch_to_synthetic_end() {
    let mut parsed = vec![
        (62, ParsedOp::LoadLocal(12)),
        (65, ParsedOp::ToNumeric),
        (66, ParsedOp::PushI32(50)),
        (71, ParsedOp::Lt),
        (93, ParsedOp::JumpIfFalseKeep(112)),
        (98, ParsedOp::Pop),
        (99, ParsedOp::LoadLocal(10)),
        (102, ParsedOp::LoadLocal(11)),
        (105, ParsedOp::Add),
        (108, ParsedOp::PushI32(4)),
        (111, ParsedOp::Le),
        (112, ParsedOp::JumpIfTrue(0)),
        (117, ParsedOp::ReturnUndef),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should use synthetic end");

    assert!(matches!(parsed[4], (93, ParsedOp::JumpIfFalse(117))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (98, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (112, ParsedOp::JumpIfTrue(0)))));
}

#[test]
fn negated_and_chain_keeps_false_arm_for_later_boolean_lowering() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(7)),
        (3, ParsedOp::PushI32(42)),
        (8, ParsedOp::StrictEq),
        (9, ParsedOp::JumpIfFalseKeep(30)),
        (14, ParsedOp::Pop),
        (15, ParsedOp::LoadLocal(7)),
        (18, ParsedOp::PushI32(1)),
        (23, ParsedOp::Add),
        (24, ParsedOp::PushI32(47)),
        (29, ParsedOp::StrictEq),
        (30, ParsedOp::Not),
        (31, ParsedOp::JumpIfFalse(45)),
        (36, ParsedOp::LoadLocal(7)),
        (39, ParsedOp::Inc),
        (40, ParsedOp::Jump(0)),
        (45, ParsedOp::ReturnUndef),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(matches!(parsed[3], (9, ParsedOp::JumpIfFalseKeep(30))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (14, ParsedOp::Pop))));
}

#[test]
fn and_chain_rewrites_expression_target_to_next_false_consumer() {
    let mut parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(66)),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(70)),
        (8, ParsedOp::GetPropOnObject(0)),
        (11, ParsedOp::Lt),
        (12, ParsedOp::JumpIfFalseKeep(27)),
        (17, ParsedOp::Pop),
        (
            18,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 10,
            },
        ),
        (24, ParsedOp::LoadLocal(10)),
        (27, ParsedOp::LoadLocal(4)),
        (
            30,
            ParsedOp::CallDirectLeaf {
                callee_slot: 10,
                leaf: DirectCallLeaf::ScannerLineBreakPredicate,
            },
        ),
        (32, ParsedOp::Not),
        (33, ParsedOp::JumpIfFalse(52)),
        (38, ParsedOp::LoadLocal(1)),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(matches!(parsed[6], (12, ParsedOp::JumpIfFalse(52))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (17, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (33, ParsedOp::JumpIfFalse(52)))));
}

#[test]
fn acorn_whitespace_or_chain_rewrites_true_keep_to_plain_branch_true_arm() {
    let mut parsed = vec![
        (448, ParsedOp::LoadLocal(1)),
        (451, ParsedOp::PushI32(8)),
        (456, ParsedOp::Gt),
        (457, ParsedOp::JumpIfFalseKeep(514)),
        (462, ParsedOp::Pop),
        (463, ParsedOp::LoadLocal(1)),
        (466, ParsedOp::PushI32(14)),
        (471, ParsedOp::Lt),
        (472, ParsedOp::JumpIfTrueKeep(514)),
        (477, ParsedOp::Pop),
        (478, ParsedOp::LoadLocal(1)),
        (481, ParsedOp::PushI32(5760)),
        (486, ParsedOp::Ge),
        (487, ParsedOp::JumpIfFalseKeep(514)),
        (492, ParsedOp::Pop),
        (
            493,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 19,
            },
        ),
        (499, ParsedOp::LoadLocal(19)),
        (502, ParsedOp::Dup),
        (503, ParsedOp::GetPropOnObject(75)),
        (506, ParsedOp::PushI32(0)),
        (509, ParsedOp::Dup),
        (510, ParsedOp::GetPropOnObject(28)),
        (513, ParsedOp::LoadLocal(1)),
        (
            516,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 19,
            },
        ),
        (
            518,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 19,
            },
        ),
        (520, ParsedOp::JumpIfFalse(556)),
        (525, ParsedOp::LoadLocal(0)),
        (528, ParsedOp::StoreLocal(16)),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (472, ParsedOp::JumpIfTrue(525)))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (477, ParsedOp::Pop))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (487, ParsedOp::JumpIfFalseKeep(514)))));
}

#[test]
fn acorn_whitespace_or_chain_rewrites_converged_true_keep_to_final_branch_fallthrough() {
    let mut parsed = vec![
        (448, ParsedOp::LoadLocal(1)),
        (451, ParsedOp::PushI32(8)),
        (456, ParsedOp::Gt),
        (457, ParsedOp::JumpIfFalseKeep(520)),
        (462, ParsedOp::Pop),
        (463, ParsedOp::LoadLocal(1)),
        (466, ParsedOp::PushI32(14)),
        (471, ParsedOp::Lt),
        (472, ParsedOp::JumpIfTrueKeep(520)),
        (477, ParsedOp::Pop),
        (478, ParsedOp::LoadLocal(1)),
        (481, ParsedOp::PushI32(5760)),
        (486, ParsedOp::Ge),
        (487, ParsedOp::JumpIfFalseKeep(520)),
        (492, ParsedOp::Pop),
        (
            493,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 19,
            },
        ),
        (499, ParsedOp::LoadLocal(19)),
        (502, ParsedOp::Dup),
        (503, ParsedOp::GetPropOnObject(75)),
        (506, ParsedOp::PushI32(0)),
        (509, ParsedOp::Dup),
        (510, ParsedOp::GetPropOnObject(28)),
        (513, ParsedOp::LoadLocal(1)),
        (
            516,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 19,
            },
        ),
        (
            518,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 19,
            },
        ),
        (520, ParsedOp::JumpIfFalse(556)),
        (525, ParsedOp::LoadLocal(0)),
        (528, ParsedOp::StoreLocal(16)),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (472, ParsedOp::JumpIfTrue(525)))));
    assert!(!parsed
        .iter()
        .any(|entry| matches!(entry, (477, ParsedOp::Pop))));
}

#[test]
fn true_keep_or_chain_rewrites_multi_hop_to_final_branch_fallthrough() {
    let mut parsed = vec![
        (47, ParsedOp::PushThis),
        (48, ParsedOp::GetPropOnObject(68)),
        (51, ParsedOp::Not),
        (52, ParsedOp::JumpIfTrueKeep(67)),
        (57, ParsedOp::Pop),
        (58, ParsedOp::LoadLocal(4)),
        (61, ParsedOp::PushI32(55295)),
        (66, ParsedOp::Le),
        (67, ParsedOp::JumpIfTrueKeep(82)),
        (72, ParsedOp::Pop),
        (73, ParsedOp::LoadLocal(4)),
        (76, ParsedOp::PushI32(57344)),
        (81, ParsedOp::Ge),
        (82, ParsedOp::JumpIfTrueKeep(101)),
        (87, ParsedOp::Pop),
        (88, ParsedOp::LoadLocal(0)),
        (91, ParsedOp::PushI32(1)),
        (96, ParsedOp::Add),
        (97, ParsedOp::LoadLocal(3)),
        (100, ParsedOp::Ge),
        (101, ParsedOp::JumpIfFalse(116)),
        (106, ParsedOp::LoadLocal(0)),
        (109, ParsedOp::PushI32(1)),
        (114, ParsedOp::Add),
        (115, ParsedOp::Return),
        (116, ParsedOp::LoadLocal(0)),
        (119, ParsedOp::PushI32(2)),
        (124, ParsedOp::Add),
        (125, ParsedOp::Return),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (52, ParsedOp::JumpIfTrue(106)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (67, ParsedOp::JumpIfTrue(106)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (82, ParsedOp::JumpIfTrue(106)))));
    assert!(!parsed.iter().any(|(_, op)| matches!(
        op,
        ParsedOp::JumpIfTrueKeep(_) | ParsedOp::JumpIfFalseKeep(_)
    )));
}

#[test]
fn true_keep_or_chain_rewrites_numeric_predicate_to_final_true_target() {
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushI32(10)),
        (8, ParsedOp::StrictEq),
        (9, ParsedOp::JumpIfTrueKeep(24)),
        (14, ParsedOp::Pop),
        (15, ParsedOp::LoadLocal(0)),
        (18, ParsedOp::PushI32(13)),
        (23, ParsedOp::StrictEq),
        (24, ParsedOp::JumpIfTrueKeep(39)),
        (29, ParsedOp::Pop),
        (30, ParsedOp::LoadLocal(0)),
        (33, ParsedOp::PushI32(8232)),
        (38, ParsedOp::StrictEq),
        (39, ParsedOp::JumpIfTrue(54)),
        (44, ParsedOp::Pop),
        (45, ParsedOp::LoadLocal(0)),
        (48, ParsedOp::PushI32(8233)),
        (53, ParsedOp::StrictEq),
        (54, ParsedOp::Return),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should succeed");

    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (9, ParsedOp::JumpIfTrue(54)))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (24, ParsedOp::JumpIfTrue(54)))));
    assert!(!parsed.iter().any(|(_, op)| matches!(
        op,
        ParsedOp::JumpIfTrueKeep(_) | ParsedOp::JumpIfFalseKeep(_)
    )));
    assert!(!parsed.iter().any(|(_, op)| matches!(op, ParsedOp::Dup)));
}

#[test]
fn and_chain_loop_condition_keeps_stack_when_target_has_other_incoming() {
    let mut parsed = vec![
        (80, ParsedOp::LoadLocal(12)),
        (83, ParsedOp::PushI32(50)),
        (88, ParsedOp::Lt),
        (93, ParsedOp::JumpIfFalseKeep(112)),
        (98, ParsedOp::Pop),
        (99, ParsedOp::LoadLocal(10)),
        (102, ParsedOp::LoadLocal(11)),
        (105, ParsedOp::Add),
        (108, ParsedOp::PushI32(4)),
        (111, ParsedOp::Le),
        (112, ParsedOp::JumpIfTrue(80)),
        (117, ParsedOp::Jump(112)),
        (122, ParsedOp::ReturnUndef),
    ];

    rewrite_and_chain_short_circuit(&mut parsed).expect("rewrite should leave shape refused");

    assert!(matches!(parsed[3], (93, ParsedOp::JumpIfFalseKeep(112))));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (98, ParsedOp::Pop))));
}

#[test]
fn jumpifx_nonempty_stack_detail_names_condition_and_residual() {
    let parsed = vec![
        (200, ParsedOp::LoadLocal(8)),
        (203, ParsedOp::LoadLocal(9)),
        (206, ParsedOp::Add),
        (207, ParsedOp::LoadLocal(12)),
        (210, ParsedOp::PushI32(50)),
        (215, ParsedOp::Lt),
        (220, ParsedOp::JumpIfFalse(300)),
    ];
    let locals: Vec<LocalDescriptor> = (0..13)
        .map(|slot| LocalDescriptor {
            name: if slot == 12 {
                "i".to_string()
            } else {
                format!("l{slot}")
            },
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect();

    let detail = jumpifx_nonempty_stack_detail(&parsed, 6, &locals);

    assert!(
        detail.contains("jumpifx-stack"),
        "missing classifier: {detail}"
    );
    assert!(
        detail.contains("cond=ComparisonResult locals=[12:i]"),
        "missing condition local: {detail}"
    );
    assert!(
        detail.contains("residual_depth=1"),
        "missing residual depth: {detail}"
    );
    assert!(
        detail.contains("residual=[Other locals=[8:l8,9:l9]"),
        "missing residual expression: {detail}"
    );
}
