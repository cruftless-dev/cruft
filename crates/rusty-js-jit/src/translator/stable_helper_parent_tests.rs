use super::*;

#[test]
fn stable_helper_predicate_parent_rejects_value_polymorphic_getprop() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(name_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::GetPropOnObject(name_idx)),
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
        (31, ParsedOp::GetPropOnObject(constraints_idx)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(constraints_idx)),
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
        (60, ParsedOp::GetPropOnObject(attributes_idx)),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::GetPropOnObject(attributes_idx)),
        (
            69,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (71, ParsedOp::Return),
    ];

    let err = stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants)
        .expect("ARIA-shaped stable-helper parent should reject non-length getprop");
    assert!(
        err.contains("value-polymorphic GetProp") && err.contains("prop=\"name\""),
        "unexpected gate reason: {err}"
    );
    assert!(
        err.contains("string-eq props=[\"name\"]"),
        "expected string equality transport split: {err}"
    );
    assert!(
        err.contains("helper-arg props=[\"constraints\", \"attributes\"]"),
        "expected helper argument transport split: {err}"
    );
}

#[test]
fn stable_helper_parent_rewrites_string_prop_stricteq_before_value_gate() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(name_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::GetPropOnObject(name_idx)),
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
        (31, ParsedOp::GetPropOnObject(constraints_idx)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(constraints_idx)),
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
        (60, ParsedOp::GetPropOnObject(attributes_idx)),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::GetPropOnObject(attributes_idx)),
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

    rewrite_stable_helper_parent_string_prop_stricteq(&mut parsed, &constants);
    assert!(matches!(
        parsed[0],
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx
            }
        ) if prop_idx == name_idx
    ));
    let err = stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants)
        .expect("object helper argument props should remain gated");
    assert!(
        !err.contains("string-eq"),
        "string equality transport should be consumed before the residual gate: {err}"
    );
    assert!(
        err.contains("helper-arg props=[\"constraints\", \"attributes\"]"),
        "expected helper argument residual: {err}"
    );
}

#[test]
fn stable_helper_keep_chain_rewrites_after_string_prop_stricteq_fusion() {
    let mut parsed = vec![
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: 64,
            },
        ),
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
        stable_helper_predicate_keep_chain(&parsed, 1),
        Some(StableHelperPredicateKeepChain {
            first_keep_pc: 13,
            keep_count: 2,
            direct_call_count: 2,
            tail_call_count: 1,
        })
    );

    rewrite_stable_helper_predicate_keep_chain(&mut parsed);

    assert!(matches!(parsed[1], (13, ParsedOp::JumpIfFalse(73))));
    assert!(!parsed
        .iter()
        .any(|(pc, op)| { matches!((*pc, op), (18, ParsedOp::Pop) | (47, ParsedOp::Pop)) }));
    assert!(parsed
        .iter()
        .any(|entry| matches!(entry, (42, ParsedOp::JumpIfFalse(73)))));
}

#[test]
fn stable_helper_parent_rewrites_object_prop_direct_call_args() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let mut parsed = vec![
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: name_idx,
            },
        ),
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
        (31, ParsedOp::GetPropOnObject(constraints_idx)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(constraints_idx)),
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
        (60, ParsedOp::GetPropOnObject(attributes_idx)),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::GetPropOnObject(attributes_idx)),
        (
            69,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 4,
            },
        ),
        (71, ParsedOp::Return),
    ];

    rewrite_stable_helper_parent_object_prop_direct_call_args(&mut parsed, &constants);

    assert!(parsed.iter().any(|entry| {
        matches!(entry, (31, ParsedOp::StableHelperObjectPropArg { prop_idx }) if *prop_idx == constraints_idx)
    }));
    assert!(parsed.iter().any(|entry| {
        matches!(entry, (37, ParsedOp::StableHelperObjectPropArg { prop_idx }) if *prop_idx == constraints_idx)
    }));
    assert!(parsed.iter().any(|entry| {
        matches!(entry, (60, ParsedOp::StableHelperObjectPropArg { prop_idx }) if *prop_idx == attributes_idx)
    }));
    assert!(parsed.iter().any(|entry| {
        matches!(entry, (66, ParsedOp::StableHelperObjectPropArg { prop_idx }) if *prop_idx == attributes_idx)
    }));
    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_parent_fuses_prop_predicate_calls_after_object_arg_rewrite() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let mut parsed = vec![
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: name_idx,
            },
        ),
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
        (31, ParsedOp::GetPropOnObject(constraints_idx)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(constraints_idx)),
        (
            40,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 3,
                leaf: DirectCallLeaf::PredicateObjObj,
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
        (60, ParsedOp::GetPropOnObject(attributes_idx)),
        (63, ParsedOp::LoadLocal(1)),
        (66, ParsedOp::GetPropOnObject(attributes_idx)),
        (
            69,
            ParsedOp::CallDirectLeaf2 {
                callee_slot: 4,
                leaf: DirectCallLeaf::PredicateObjObj,
            },
        ),
        (71, ParsedOp::Return),
    ];

    rewrite_stable_helper_parent_object_prop_direct_call_args(&mut parsed, &constants);
    rewrite_stable_helper_parent_prop_predicate_calls(&mut parsed);

    assert!(parsed.iter().any(|entry| {
        matches!(
            entry,
            (
                25,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot: 3,
                    lhs_slot: 0,
                    rhs_slot: 1,
                    prop_idx
                }
            ) if *prop_idx == constraints_idx
        )
    }));
    assert!(parsed.iter().any(|entry| {
        matches!(
            entry,
            (
                54,
                ParsedOp::CallDirect2PropPredicate {
                    callee_slot: 4,
                    lhs_slot: 0,
                    rhs_slot: 1,
                    prop_idx
                }
            ) if *prop_idx == attributes_idx
        )
    }));
    assert!(!parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StableHelperObjectPropArg { .. })));
}

#[test]
fn stable_helper_parent_fuses_aria_predicate_bridge_pair() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let mut parsed = vec![
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: name_idx,
            },
        ),
        (13, ParsedOp::JumpIfFalseKeep(18)),
        (18, ParsedOp::Pop),
        (
            25,
            ParsedOp::CallDirect2PropPredicate {
                callee_slot: 3,
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: constraints_idx,
            },
        ),
        (42, ParsedOp::JumpIfFalseKeep(18)),
        (47, ParsedOp::Pop),
        (
            54,
            ParsedOp::CallDirect2PropPredicate {
                callee_slot: 4,
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: attributes_idx,
            },
        ),
        (71, ParsedOp::Return),
    ];

    rewrite_aria_parent_predicate_fusion(&mut parsed, &constants);

    assert_eq!(parsed.len(), 1);
    assert!(matches!(
        parsed[0],
        (
            0,
            ParsedOp::AriaParentPredicateFusion {
                constraints_callee_slot: 3,
                attributes_callee_slot: 4,
                lhs_slot: 0,
                rhs_slot: 1,
                name_prop_idx,
                constraints_prop_idx,
                attributes_prop_idx,
            }
        ) if name_prop_idx == name_idx
            && constraints_prop_idx == constraints_idx
            && attributes_prop_idx == attributes_idx
    ));
}

#[test]
fn stable_helper_parent_fuses_aria_predicate_bridge_pair_with_stable_preloads() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let mut parsed = vec![
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: name_idx,
            },
        ),
        (13, ParsedOp::JumpIfFalse(73)),
        (
            19,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (
            25,
            ParsedOp::CallDirect2PropPredicate {
                callee_slot: 3,
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: constraints_idx,
            },
        ),
        (42, ParsedOp::JumpIfFalse(73)),
        (
            48,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 4,
            },
        ),
        (
            54,
            ParsedOp::CallDirect2PropPredicate {
                callee_slot: 4,
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: attributes_idx,
            },
        ),
        (71, ParsedOp::Return),
    ];

    rewrite_aria_parent_predicate_fusion(&mut parsed, &constants);

    assert_eq!(parsed.len(), 4);
    assert!(matches!(
        parsed[0].1,
        ParsedOp::StableCalleePreload { local_slot: 3, .. }
    ));
    assert!(matches!(
        parsed[1].1,
        ParsedOp::StableCalleePreload { local_slot: 4, .. }
    ));
    assert!(matches!(
        parsed[2],
        (
            0,
            ParsedOp::AriaParentPredicateFusion {
                constraints_callee_slot: 3,
                attributes_callee_slot: 4,
                lhs_slot: 0,
                rhs_slot: 1,
                name_prop_idx,
                constraints_prop_idx,
                attributes_prop_idx,
            }
        ) if name_prop_idx == name_idx
            && constraints_prop_idx == constraints_idx
            && attributes_prop_idx == attributes_idx
    ));
    assert!(matches!(parsed[3].1, ParsedOp::Return));
}

#[test]
fn stable_helper_parent_fuses_aria_keep_pop_pair_with_stable_preloads() {
    let mut constants = ConstantsPool::new();
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let constraints_idx = constants.intern(Constant::String("constraints".to_string()));
    let attributes_idx = constants.intern(Constant::String("attributes".to_string()));
    let mut parsed = vec![
        (
            0,
            ParsedOp::StringPropStrictEq {
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: name_idx,
            },
        ),
        (13, ParsedOp::JumpIfFalseKeep(36)),
        (18, ParsedOp::Pop),
        (
            19,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (
            25,
            ParsedOp::CallDirect2PropPredicate {
                callee_slot: 3,
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: constraints_idx,
            },
        ),
        (42, ParsedOp::JumpIfFalseKeep(65)),
        (47, ParsedOp::Pop),
        (
            48,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 1,
                local_slot: 4,
            },
        ),
        (
            54,
            ParsedOp::CallDirect2PropPredicate {
                callee_slot: 4,
                lhs_slot: 0,
                rhs_slot: 1,
                prop_idx: attributes_idx,
            },
        ),
        (71, ParsedOp::Return),
    ];

    rewrite_aria_parent_predicate_fusion(&mut parsed, &constants);

    assert_eq!(parsed.len(), 4);
    assert!(matches!(
        parsed[0].1,
        ParsedOp::StableCalleePreload { local_slot: 3, .. }
    ));
    assert!(matches!(
        parsed[1].1,
        ParsedOp::StableCalleePreload { local_slot: 4, .. }
    ));
    assert!(matches!(
        parsed[2].1,
        ParsedOp::AriaParentPredicateFusion { .. }
    ));
    assert!(matches!(parsed[3].1, ParsedOp::Return));
}

#[test]
fn stable_helper_predicate_parent_allows_length_getprop() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(length_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::GetPropOnObject(length_idx)),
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
        (31, ParsedOp::GetPropOnObject(length_idx)),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::GetPropOnObject(length_idx)),
        (
            40,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 3,
            },
        ),
        (42, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_predicate_parent_allows_parser_state_numeric_getprop() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(pos_idx)),
        (8, ParsedOp::PushThis),
        (13, ParsedOp::GetPropOnObject(input_idx)),
        (16, ParsedOp::GetPropOnObject(length_idx)),
        (17, ParsedOp::Lt),
        (18, ParsedOp::JumpIfFalseKeep(42)),
        (21, ParsedOp::Pop),
        (
            22,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (28, ParsedOp::LoadLocal(3)),
        (31, ParsedOp::PushThis),
        (
            34,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (36, ParsedOp::JumpIfFalseKeep(42)),
        (42, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_predicate_parent_allows_stored_parser_state_numeric_getprop_after_reads() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(pos_idx)),
        (8, ParsedOp::InitLocal(2)),
        (11, ParsedOp::PushThis),
        (14, ParsedOp::GetPropOnObject(input_idx)),
        (17, ParsedOp::GetPropOnObject(length_idx)),
        (20, ParsedOp::JumpIfFalseKeep(44)),
        (25, ParsedOp::Pop),
        (
            26,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (32, ParsedOp::LoadLocal(3)),
        (35, ParsedOp::LoadLocal(2)),
        (
            38,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (40, ParsedOp::JumpIfFalseKeep(44)),
        (44, ParsedOp::PushThis),
        (47, ParsedOp::GetPropOnObject(pos_idx)),
        (50, ParsedOp::LoadLocal(0)),
        (53, ParsedOp::Add),
        (54, ParsedOp::StoreLocal(4)),
        (57, ParsedOp::PushThis),
        (60, ParsedOp::LoadLocal(4)),
        (63, ParsedOp::SetPropOnObject(pos_idx)),
        (66, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_predicate_parent_allows_parser_options_field_truthiness() {
    let mut constants = ConstantsPool::new();
    let options_idx = constants.intern(Constant::String("options".to_string()));
    let on_comment_idx = constants.intern(Constant::String("onComment".to_string()));
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::InitLocal(1)),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(pos_idx)),
        (8, ParsedOp::InitLocal(2)),
        (11, ParsedOp::PushThis),
        (12, ParsedOp::GetPropOnObject(options_idx)),
        (15, ParsedOp::GetPropOnObject(on_comment_idx)),
        (18, ParsedOp::JumpIfFalseKeep(42)),
        (23, ParsedOp::Pop),
        (
            24,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 3,
            },
        ),
        (30, ParsedOp::LoadLocal(3)),
        (33, ParsedOp::LoadLocal(2)),
        (
            36,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (38, ParsedOp::JumpIfFalseKeep(42)),
        (42, ParsedOp::PushThis),
        (43, ParsedOp::GetPropOnObject(pos_idx)),
        (46, ParsedOp::LoadLocal(0)),
        (49, ParsedOp::Add),
        (50, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_predicate_parent_allows_parser_method_receiver_getprop() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let cur_position_idx = constants.intern(Constant::String("curPosition".to_string()));
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::InitLocal(1)),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(pos_idx)),
        (8, ParsedOp::InitLocal(2)),
        (18, ParsedOp::JumpIfFalseKeep(42)),
        (23, ParsedOp::Pop),
        (24, ParsedOp::PushThis),
        (25, ParsedOp::Dup),
        (26, ParsedOp::GetPropOnObject(cur_position_idx)),
        (
            29,
            ParsedOp::CallObjectMethod0ObjRet {
                prop_idx: cur_position_idx,
            },
        ),
        (31, ParsedOp::InitLocal(3)),
        (
            34,
            ParsedOp::StableCalleePreload {
                upvalue_slot: 0,
                local_slot: 4,
            },
        ),
        (40, ParsedOp::LoadLocal(4)),
        (43, ParsedOp::LoadLocal(2)),
        (
            46,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 4,
            },
        ),
        (48, ParsedOp::JumpIfFalseKeep(52)),
        (52, ParsedOp::PushThis),
        (53, ParsedOp::GetPropOnObject(pos_idx)),
        (56, ParsedOp::LoadLocal(0)),
        (59, ParsedOp::Add),
        (60, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_predicate_parent_allows_repeated_object_field_truthy_getprop() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let options_idx = constants.intern(Constant::String("options".to_string()));
    let on_comment_idx = constants.intern(Constant::String("onComment".to_string()));
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::InitLocal(1)),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(pos_idx)),
        (8, ParsedOp::InitLocal(2)),
        (18, ParsedOp::JumpIfFalseKeep(42)),
        (23, ParsedOp::Pop),
        (24, ParsedOp::PushThis),
        (25, ParsedOp::GetPropOnObject(options_idx)),
        (28, ParsedOp::GetPropOnObject(on_comment_idx)),
        (31, ParsedOp::JumpIfFalseKeep(42)),
        (36, ParsedOp::PushThis),
        (37, ParsedOp::GetPropOnObject(pos_idx)),
        (40, ParsedOp::LoadLocal(0)),
        (43, ParsedOp::Add),
        (44, ParsedOp::StoreLocal(2)),
        (47, ParsedOp::PushThis),
        (48, ParsedOp::GetPropOnObject(options_idx)),
        (51, ParsedOp::GetPropOnObject(on_comment_idx)),
        (54, ParsedOp::JumpIfFalse(64)),
        (59, ParsedOp::LoadLocal(2)),
        (62, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}

#[test]
fn stable_helper_predicate_parent_allows_repeated_numeric_getprop_after_prior_proof() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::InitLocal(1)),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::GetPropOnObject(pos_idx)),
        (8, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::Add),
        (12, ParsedOp::StoreLocal(2)),
        (18, ParsedOp::JumpIfFalseKeep(42)),
        (23, ParsedOp::Pop),
        (24, ParsedOp::PushThis),
        (25, ParsedOp::GetPropOnObject(pos_idx)),
        (28, ParsedOp::LoadLocal(2)),
        (31, ParsedOp::Return),
    ];

    assert_eq!(
        stable_helper_predicate_parent_value_polymorphic_getprop_gap(&parsed, &constants),
        None
    );
}
