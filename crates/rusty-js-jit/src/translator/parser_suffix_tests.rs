use super::*;

#[test]
fn current_block_suffix_recovers_direct_call_after_poisoned_prefix() {
    let parsed = vec![
        (0, ParsedOp::GetIndexOnObject),
        (1, ParsedOp::Return),
        (2, ParsedOp::LoadLocal(2)),
        (5, ParsedOp::InitLocal(3)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::PushI32(1)),
    ];
    assert!(
        simulate_block_stack(&parsed).is_none(),
        "whole-prefix simulation should remain poisoned"
    );
    assert_eq!(
        simulate_current_block_stack_suffix(&parsed),
        Some(vec![Origin::Local(2), Origin::Other])
    );
}

#[test]
fn scanner_computed_string_index_tail_recovers_receiver_after_keep_pop() {
    let mut constants = ConstantsPool::new();
    let slash_idx = constants.intern_literal(Constant::String("/".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushTrue);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 211);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 203);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::PushLiteral);
    encode_u16(&mut bc, slash_idx as u16);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 212);
    proto.constants = constants;
    proto.locals[211].name = "text".to_string();
    proto.locals[203].name = "pos".to_string();
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("computed string index tail should recover direct receiver after keep/pop");

    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject)),
        "expected GetIndexOnObject admission, got {parsed:?}"
    );
}

#[test]
fn entry_return_projection_allows_non_return_boolean_operand() {
    let mut constants = ConstantsPool::new();
    let helper_idx = constants.intern(Constant::String("__script_var_global_bind".to_string()));
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let locals = vec![LocalDescriptor {
        name: "x".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, helper_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, x_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = empty_proto(bc.clone(), 0);
    assert_eq!(
        entry_return_projection_kind(&proto),
        EntryReturnProjectionKind::NumericOrUnknown
    );
    parse_bytecode(&bc, &constants, &locals)
        .expect("non-return boolean operands keep their existing parse behavior");
}

#[test]
fn dcosr_ext2_rejects_non_local_call_callee() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);

    let err = parse_bytecode(&bc, &constants, &[])
        .expect_err("computed/non-local callee should stay outside DCOSR-EXT 2");
    assert!(
        err.contains("callee not a direct local"),
        "unexpected parse error: {err}"
    );
}

#[test]
fn fused_local_increment_backedge_preserves_atomic_source_coordinate() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::IncLocalNoResultJump);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, -8);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("fused local increment backedge should normalize");
    assert_eq!(
        parsed,
        vec![
            (
                0,
                ParsedOp::LocalUpdateNoResult {
                    slot: 3,
                    increment: true,
                },
            ),
            (0, ParsedOp::Jump(0)),
        ]
    );
    assert_eq!(simulate_block_stack(&parsed), Some(Vec::new()));
}

#[test]
fn bare_local_increment_without_result_preserves_atomic_source_coordinate() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::IncLocalNoResult);
    encode_u16(&mut bc, 3);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("bare local increment without result should normalize");
    assert_eq!(
        parsed,
        vec![(
            0,
            ParsedOp::LocalUpdateNoResult {
                slot: 3,
                increment: true,
            },
        ),]
    );
    assert_eq!(simulate_block_stack(&parsed), Some(Vec::new()));
}

#[test]
fn conditional_can_target_the_successor_of_atomic_local_update() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);

    encode_i32(&mut bc, 3);
    encode_op(&mut bc, Op::IncLocalNoResult);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("conditional branch must skip the whole local update");
    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(0)),
            (3, ParsedOp::PushI32(1)),
            (8, ParsedOp::Lt),
            (9, ParsedOp::JumpIfFalse(17)),
            (
                14,
                ParsedOp::LocalUpdateNoResult {
                    slot: 1,
                    increment: true,
                },
            ),
            (17, ParsedOp::ReturnUndef),
        ]
    );
    assert_eq!(simulate_block_stack(&parsed), Some(Vec::new()));
}

#[test]
fn require_object_coercible_retains_adjacent_local_identity() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::RequireObjectCoercible);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("an adjacent local receiver should retain its coercibility proof");
    assert_eq!(
        parsed,
        vec![
            (0, ParsedOp::LoadLocal(7)),
            (3, ParsedOp::RequireObjectCoercibleLocal(7)),
        ]
    );
    assert_eq!(simulate_block_stack(&parsed), Some(Vec::new()));
}

#[test]
fn require_object_coercible_refuses_nonlocal_receiver() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::RequireObjectCoercible);

    assert!(parse_bytecode(&bc, &constants, &[])
        .expect_err("a null receiver cannot be erased as a JIT pop")
        .contains("lacks an adjacent local receiver"));
}

#[test]
fn to_property_key_retains_adjacent_local_identity() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 9);
    encode_op(&mut bc, Op::ToPropertyKey);

    assert_eq!(
        parse_bytecode(&bc, &constants, &[])
            .expect("an adjacent local key should be retained for typed transport"),
        vec![
            (0, ParsedOp::LoadLocal(9)),
            (3, ParsedOp::ToPropertyKeyLocal(9))
        ]
    );
}
