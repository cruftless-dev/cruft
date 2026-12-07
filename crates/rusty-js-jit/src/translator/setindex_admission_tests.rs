use super::*;

#[test]
fn siper137_skips_write_only_setindex_osr_by_default() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::SetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 2);
    let err = compile_function_inner(&proto, true, false, true)
        .expect_err("write-only SetIndex OSR should be a default Tier F skip");
    assert!(
        err.contains("write-only SetIndex OSR skipped"),
        "unexpected error: {err}"
    );
}

#[test]
fn setindex_constant_overwrite_osr_admitted_by_default() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::SetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 1);
    let _jit = compile_function_inner(&proto, true, false, true)
        .expect("constant-index overwrite SetIndex OSR should be admitted by default");
}

#[test]
fn dense_append_growth_setindex_osr_admitted_by_default() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ToNumeric);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Inc);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 15);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::SetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 5);
    let _jit = compile_function_inner(&proto, true, false, true)
        .expect("dense append length++ SetIndex OSR should be admitted by default");
}

#[test]
fn siper137_write_only_setindex_osr_opt_out_bypasses_skip_diagnostic() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR", "0");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::SetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 2);
    if let Err(err) = compile_function_inner(&proto, true, false, true) {
        assert!(
            !err.contains("write-only SetIndex OSR skipped"),
            "opt-out should not produce the new skip diagnostic: {err}"
        );
    }
    std::env::remove_var("CRUFT_LEJIT_SKIP_WRITE_ONLY_SETINDEX_OSR");
}

#[test]
fn dcosr_admits_strict_setindex_with_direct_local_receiver() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::SetIndexStrict);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 2);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("strict indexed store with direct local receiver should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::SetIndexOnObject)),
        "expected strict SetIndex to map to SetIndexOnObject, got {parsed:?}"
    );
}

#[test]
fn dcosr_admits_strict_setindex_receiver_from_current_suffix() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::SetIndexStrict);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 3);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("current suffix direct receiver should admit despite alternate predecessor");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::SetIndexOnObject)),
        "expected strict SetIndex to map to SetIndexOnObject, got {parsed:?}"
    );
}

#[test]
fn acorn_branch_joined_setindex_routes_to_stack_owner_without_admission() {
    let parsed_before_setindex = vec![
        (
            53,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 1,
                local_slot: 12,
            },
        ),
        (59, ParsedOp::LoadLocal(12)),
        (62, ParsedOp::InitLocal(11)),
        (65, ParsedOp::LoadLocal(11)),
        (68, ParsedOp::LoadLocal(0)),
        (71, ParsedOp::LoadLocal(2)),
        (
            74,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 12,
            },
        ),
        (76, ParsedOp::JumpIfFalse(93)),
        (81, ParsedOp::LoadLocal(0)),
        (84, ParsedOp::LoadLocal(2)),
        (87, ParsedOp::GetIndexOnObject),
        (88, ParsedOp::Jump(106)),
        (
            93,
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot: 0,
                local_slot: 13,
            },
        ),
        (99, ParsedOp::LoadLocal(13)),
        (102, ParsedOp::LoadLocal(2)),
        (105, ParsedOp::GetIndexOnObject),
    ];

    let route = branch_joined_setindex_expression_payload_route(&parsed_before_setindex, 106)
        .expect("Acorn branch-joined SetIndex should route to stack owner");
    assert_eq!(route.predicate_call_site_index, 6);
    assert_eq!(route.true_branch_getindex_site_index, 10);
    assert_eq!(route.false_branch_getindex_site_index, 15);
    assert_eq!(route.observed_stack_depth_before_setindex, 1);
    assert_eq!(route.required_stack_depth_for_setindex, 3);
    assert_eq!(route.true_branch_receiver_slot, Some(0));
    assert_eq!(route.true_branch_index_slot, Some(2));
    assert_eq!(route.false_branch_receiver_slot, Some(13));
    assert_eq!(route.false_branch_index_slot, Some(2));
    assert!(!route.execution_admitted);
    assert_eq!(
        route.first_missing,
        "branch-joined-setindex-lhs-target-and-generic-value-payload"
    );
    assert_eq!(
        route.next_pipeline,
        "P-LEJIT-V8-WEBTOOLING-ACORN-BRANCH-JOINED-SETINDEX-LHS-TARGET-AND-GENERIC-VALUE-PAYLOAD-2026-09-08"
    );
    assert_eq!(route.required_value_transport, "generic-js-value");
    assert!(route.requires_lhs_target_payload);
    assert!(route.requires_entry_stack_payload);
}

#[test]
fn ws_consume_strict_setindex_admits_object_property_receiver() {
    let mut constants = ConstantsPool::new();
    let buffers_idx = constants.intern(Constant::String("_buffers".to_string()));
    let locals = vec![LocalDescriptor {
        name: "receiver".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffers_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::SetIndexStrict);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("strict indexed store to object-property receiver should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::SetIndexOnObject)),
        "expected strict SetIndex to map to SetIndexOnObject, got {parsed:?}"
    );
}

#[test]
fn dcosr_rejects_strict_setindex_with_computed_receiver() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 31);
    encode_op(&mut bc, Op::Mul);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::SetIndexStrict);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let proto = osr_proto_with_locals(bc, 2);
    let err = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect_err("strict indexed store with computed receiver should still bail");
    assert!(
        err.contains("SetIndexStrict") && err.contains("receiver not a direct local"),
        "unexpected error: {err}"
    );
}
