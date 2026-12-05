use super::*;

#[test]
fn loadglobal_undefined_parses_to_stack_only_compare_domain() {
    let mut constants = ConstantsPool::new();
    let prop_idx = constants.intern(Constant::String("constraints".to_string()));
    let undef_idx = constants.intern(Constant::String("undefined".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, prop_idx);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, undef_idx);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("LoadGlobal undefined should parse as admitted compare literal");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::PushUndefined)),
        "expected PushUndefined in parsed ops, got {parsed:?}"
    );
    let jit = compile_function_inner(&proto, true, false, true)
        .expect("object property compared to undefined should compile in mixed domain");
    assert!(jit.mixed_domain_osr);
    assert_eq!(jit.mixed_domain_slots.object_slots, vec![0]);
}

#[test]
fn loadglobal_undefined_stays_distinct_from_null_domain() {
    let mut constants = ConstantsPool::new();
    let undef_idx = constants.intern(Constant::String("undefined".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, undef_idx);
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 0);
    proto.constants = constants;
    let err = compile_function(&proto)
        .expect_err("undefined/null compare is not admitted outside mixed-domain proof");
    assert!(
        err.contains("PushUndefined") || err.contains("PushNull"),
        "unexpected error: {err}"
    );
}

#[test]
fn jit_admits_object_return_null_guard_in_mixed_domain() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 15);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    bc.push(1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 1);
    proto.locals[0].name = "makeAdder".to_string();
    proto.locals.push(LocalDescriptor {
        name: "i".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "f".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("object/null guard should parse");
    assert_eq!(direct_call1_object_return_sites(&parsed), vec![(12, 0, 2)]);
    assert_eq!(
        direct_call1_object_return_nonnull_guard_sites(&parsed),
        vec![(12, 0, 2)]
    );
    match compile_function_inner(&proto, true, false, true) {
        Ok(_) => {}
        Err(e) => {
            panic!("object-return local compared with null should compile in mixed-domain OSR: {e}")
        }
    }
}

#[test]
fn jit_rejects_object_return_nonnull_guard_when_result_is_read_later() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 15);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    bc.push(1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 1);
    proto.locals[0].name = "makeAdder".to_string();
    proto.locals.push(LocalDescriptor {
        name: "i".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "f".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("object/null guard with later read should parse");
    assert_eq!(direct_call1_object_return_sites(&parsed), vec![(12, 0, 2)]);
    assert_eq!(
        direct_call1_object_return_nonnull_guard_sites(&parsed),
        Vec::<(usize, u16, u16)>::new()
    );
}

#[test]
fn regexp_exec_object_or_null_domain_admits_null_guard_under_probe() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let mut constants = ConstantsPool::new();
    let exec_key_idx = constants.intern(Constant::String("exec".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, exec_key_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethodIcCached);
    bc.push(exec_idx);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::StrictNe);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 0);
    proto.constants = constants;
    proto.locals.push(LocalDescriptor {
        name: "re".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "source".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "m".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    std::env::set_var("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN", "1");
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("regexp exec null guard should parse");
    let slots = mixed_domain_slots(&parsed, &[]);
    std::env::remove_var("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN");

    assert!(slots.object_slots.contains(&0), "receiver remains object");
    assert!(
        slots.object_or_null_slots.contains(&2),
        "exec result local should carry object-or-null domain"
    );
    assert!(
        !slots.object_slots.contains(&2),
        "exec result must not be treated as definitely non-null object"
    );
}

#[test]
fn regexp_exec_object_or_null_nonnull_region_classifies_result_read() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::IcMethodResolve(exec_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::IcMethodCall(exec_idx)),
        (11, ParsedOp::InitLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::PushNull),
        (18, ParsedOp::StrictNe),
        (19, ParsedOp::JumpIfFalse(42)),
        (24, ParsedOp::LoadLocal(2)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::GetPropOnObject(7)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::Jump(0)),
        (42, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(9, 2, 14)]
    );
}

#[test]
fn regexp_exec_object_or_null_nonnull_region_classifies_negated_truthy_guard() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (59, ParsedOp::LoadLocal(5)),
        (68, ParsedOp::IcMethodResolve(exec_idx)),
        (72, ParsedOp::LoadLocal(1)),
        (75, ParsedOp::GetPropOnObject(68)),
        (78, ParsedOp::LoadLocal(0)),
        (85, ParsedOp::IcMethodCall(exec_idx)),
        (89, ParsedOp::InitLocal(2)),
        (92, ParsedOp::LoadLocal(2)),
        (95, ParsedOp::Not),
        (96, ParsedOp::JumpIfFalse(103)),
        (101, ParsedOp::PushBooleanLiteral(false)),
        (102, ParsedOp::Return),
        (103, ParsedOp::LoadLocal(2)),
        (106, ParsedOp::PushI32(1)),
        (111, ParsedOp::GetIndexOnObject),
        (112, ParsedOp::JumpIfTrueKeep(138)),
        (117, ParsedOp::Pop),
        (118, ParsedOp::LoadLocal(2)),
        (121, ParsedOp::PushI32(2)),
        (126, ParsedOp::GetIndexOnObject),
        (127, ParsedOp::PushConst(0.0)),
        (130, ParsedOp::Eq),
        (131, ParsedOp::JumpIfFalse(138)),
        (136, ParsedOp::PushBooleanLiteral(true)),
        (137, ParsedOp::Return),
        (138, ParsedOp::LoadLocal(0)),
        (141, ParsedOp::LoadLocal(2)),
        (144, ParsedOp::PushI32(0)),
        (149, ParsedOp::GetIndexOnObject),
        (150, ParsedOp::GetPropOnObject(0)),
        (153, ParsedOp::Add),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(85, 2, 92)]
    );
    assert_eq!(
        regexp_exec_object_or_null_narrowed_getindex_sites(&parsed),
        vec![14, 19, 28]
    );
    assert!(
        regexp_exec_object_or_null_admitted_call_pcs(
            &parsed,
            &regexp_exec_object_or_null_length_consumers(&parsed)
        )
        .contains(&85),
        "truthy-guarded stored exec call should pass preflight admission"
    );
}

#[test]
fn regexp_exec_object_or_null_global_ic_lowers_only_proved_exec_pc() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::IcMethodResolve(exec_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::IcMethodCall(exec_idx)),
        (11, ParsedOp::InitLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::PushNull),
        (18, ParsedOp::StrictNe),
        (19, ParsedOp::JumpIfFalse(42)),
        (24, ParsedOp::LoadLocal(2)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::GetPropOnObject(7)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::Jump(0)),
        (42, ParsedOp::ReturnUndef),
        (45, ParsedOp::LoadLocal(0)),
        (48, ParsedOp::IcMethodResolve(exec_idx)),
        (51, ParsedOp::LoadLocal(1)),
        (54, ParsedOp::IcMethodCall(exec_idx)),
        (56, ParsedOp::Pop),
    ];
    let call_pcs = regexp_exec_object_or_null_admitted_call_pcs(
        &parsed,
        &regexp_exec_object_or_null_length_consumers(&parsed),
    );

    assert!(
        call_pcs.contains(&9),
        "guarded stored exec call should pass preflight and lower to object-or-null IC"
    );
    assert!(
        !call_pcs.contains(&54),
        "unconsumed exec call must keep the legacy object-id/deopt lowering"
    );
}

#[test]
fn regexp_exec_object_or_null_nonnull_region_rejects_rewrite_before_read() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::IcMethodResolve(exec_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::IcMethodCall(exec_idx)),
        (11, ParsedOp::InitLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::PushNull),
        (18, ParsedOp::StrictNe),
        (19, ParsedOp::JumpIfFalse(42)),
        (24, ParsedOp::LoadLocal(0)),
        (27, ParsedOp::StoreLocal(2)),
        (30, ParsedOp::LoadLocal(2)),
        (33, ParsedOp::Pop),
        (37, ParsedOp::Jump(0)),
        (42, ParsedOp::ReturnUndef),
    ];

    assert!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed).is_empty(),
        "rewriting the exec result inside the guarded region invalidates narrowing"
    );
}

#[test]
fn regexp_exec_object_or_null_narrowed_getindex_consumes_result_object() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::IcMethodResolve(exec_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::IcMethodCall(exec_idx)),
        (11, ParsedOp::InitLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::PushNull),
        (18, ParsedOp::StrictNe),
        (19, ParsedOp::JumpIfFalse(42)),
        (24, ParsedOp::LoadLocal(2)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::GetPropOnObject(7)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::Jump(0)),
        (42, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_narrowed_getindex_sites(&parsed),
        vec![11]
    );
    assert!(
        regexp_exec_object_or_null_narrowed_getprop_sites(&parsed).is_empty(),
        "m[0].length narrows the m[0] indexed read first, not direct m.length"
    );
}

#[test]
fn regexp_exec_object_or_null_length_consumer_witnesses_loadlocal_guard_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::IcMethodResolve(exec_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::IcMethodCall(exec_idx)),
        (11, ParsedOp::InitLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::PushNull),
        (18, ParsedOp::StrictNe),
        (19, ParsedOp::JumpIfFalse(42)),
        (24, ParsedOp::LoadLocal(2)),
        (27, ParsedOp::PushI32(0)),
        (32, ParsedOp::GetIndexOnObject),
        (33, ParsedOp::GetPropOnObject(7)),
        (36, ParsedOp::Pop),
        (37, ParsedOp::Jump(0)),
        (42, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 9,
            match_slot: Some(2),
            getindex_pc: 32,
            getindex_op_index: 11,
            getprop_pc: 33,
            prop_idx: 7,
        }]
    );
}

#[test]
fn regexp_exec_object_or_null_length_consumer_witnesses_immediate_index_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::LoadLocal(3)),
        (26, ParsedOp::InitLocal(4)),
        (29, ParsedOp::LoadLocal(4)),
        (32, ParsedOp::Dup),
        (33, ParsedOp::IcMethodResolve(exec_idx)),
        (36, ParsedOp::LoadLocal(1)),
        (39, ParsedOp::GetPropOnObject(68)),
        (42, ParsedOp::IcMethodCall(exec_idx)),
        (44, ParsedOp::PushI32(0)),
        (49, ParsedOp::GetIndexOnObject),
        (50, ParsedOp::GetPropOnObject(0)),
        (53, ParsedOp::Add),
    ];

    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 42,
            match_slot: None,
            getindex_pc: 49,
            getindex_op_index: 10,
            getprop_pc: 50,
            prop_idx: 0,
        }]
    );
    assert_eq!(
        regexp_exec_object_or_null_indexed_length_sites(&parsed),
        vec![10],
        "immediate exec()[0].length lowers only the direct indexed read"
    );
}

#[test]
fn regexp_exec_object_or_null_length_consumer_witnesses_stored_direct_index_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (64, ParsedOp::IcMethodResolve(exec_idx)),
        (67, ParsedOp::LoadLocal(1)),
        (70, ParsedOp::IcMethodCall(exec_idx)),
        (72, ParsedOp::InitLocal(0)),
        (75, ParsedOp::PushThis),
        (76, ParsedOp::GetPropStringOnObject(69)),
        (79, ParsedOp::LoadLocal(0)),
        (82, ParsedOp::PushI32(0)),
        (87, ParsedOp::GetIndexOnObject),
        (88, ParsedOp::GetPropOnObject(0)),
        (91, ParsedOp::StringConcatOwnedValue),
        (92, ParsedOp::InitLocal(1)),
    ];

    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 70,
            match_slot: Some(0),
            getindex_pc: 87,
            getindex_op_index: 8,
            getprop_pc: 88,
            prop_idx: 0,
        }]
    );
    assert_eq!(
        regexp_exec_object_or_null_indexed_length_sites(&parsed),
        vec![8],
        "stored exec result should feed the same indexed-length lowering as direct exec()[0].length"
    );
}

#[test]
fn regexp_exec_immediate_index_length_parses_from_bytecode() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let mut constants = ConstantsPool::new();
    let exec_key_idx = constants.intern(Constant::String("exec".to_string()));
    let length_key_idx = constants.intern(Constant::String("length".to_string()));
    let input_key_idx = constants.intern(Constant::String("input".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, exec_key_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_key_idx);
    encode_op(&mut bc, Op::CallMethod);
    bc.push(1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_key_idx);

    let mut proto = empty_proto(bc, 0);
    proto.constants = constants;
    proto.locals.push(LocalDescriptor {
        name: "re".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "state".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("immediate exec()[0].length bytecode should parse");
    let exec_site = parsed
        .iter()
        .position(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx) if *idx == exec_idx))
        .unwrap_or_else(|| panic!("parsed ops lacked exec IC call: {parsed:?}"));
    assert!(
        matches!(parsed[exec_site], (_, ParsedOp::IcMethodCall(idx)) if idx == exec_idx),
        "CallMethod should resolve through the exec IC"
    );
    assert!(matches!(
        parsed.get(exec_site + 2),
        Some((_, ParsedOp::GetIndexOnObject))
    ));
    assert!(matches!(
        parsed.get(exec_site + 3),
        Some((_, ParsedOp::GetPropOnObject(idx))) if *idx == length_key_idx
    ));
    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: parsed[exec_site].0,
            match_slot: None,
            getindex_pc: parsed[exec_site + 2].0,
            getindex_op_index: exec_site + 2,
            getprop_pc: parsed[exec_site + 3].0,
            prop_idx: length_key_idx,
        }]
    );
}

#[test]
fn regexp_match_length_consumer_witnesses_truthy_length_ternary() {
    let parsed = vec![
        (497, ParsedOp::LoadLocal(6)),
        (500, ParsedOp::Dup),
        (501, ParsedOp::GetPropOnObject(80)),
        (504, ParsedOp::LoadLocal(16)),
        (
            507,
            ParsedOp::RegexpMatchMethod {
                receiver_slot: 6,
                prop_idx: 80,
            },
        ),
        (509, ParsedOp::InitLocal(17)),
        (512, ParsedOp::LoadLocal(8)),
        (515, ParsedOp::LoadLocal(17)),
        (518, ParsedOp::JumpIfFalse(534)),
        (523, ParsedOp::LoadLocal(17)),
        (526, ParsedOp::GetPropOnObject(0)),
        (529, ParsedOp::Jump(539)),
        (534, ParsedOp::PushI32(0)),
        (539, ParsedOp::Add),
        (540, ParsedOp::Dup),
        (541, ParsedOp::StoreLocal(8)),
        (544, ParsedOp::Pop),
    ];

    assert_eq!(
        regexp_match_length_consumers(&parsed),
        vec![RegexpMatchLengthConsumer {
            match_pc: 507,
            input_slot: 6,
            regexp_slot: 16,
            match_slot: 17,
            accumulator_slot: 8,
            getprop_pc: 526,
            prop_idx: 0,
            add_pc: 539,
        }]
    );
}

#[test]
fn regexp_match_length_consumer_rejects_later_escape_read() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::GetPropOnObject(80)),
        (7, ParsedOp::LoadLocal(16)),
        (
            10,
            ParsedOp::RegexpMatchMethod {
                receiver_slot: 6,
                prop_idx: 80,
            },
        ),
        (12, ParsedOp::InitLocal(17)),
        (15, ParsedOp::LoadLocal(8)),
        (18, ParsedOp::LoadLocal(17)),
        (21, ParsedOp::JumpIfFalse(37)),
        (26, ParsedOp::LoadLocal(17)),
        (29, ParsedOp::GetPropOnObject(0)),
        (32, ParsedOp::Jump(42)),
        (37, ParsedOp::PushI32(0)),
        (42, ParsedOp::Add),
        (43, ParsedOp::StoreLocal(8)),
        (46, ParsedOp::LoadLocal(17)),
        (49, ParsedOp::Pop),
    ];

    assert!(
        regexp_match_length_consumers(&parsed).is_empty(),
        "a later read of the match result means the array object escapes"
    );
}

#[test]
fn regexp_match_length_rewrite_emits_folded_add_only_for_length_prop() {
    let mut constants = ConstantsPool::new();
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let mut parsed = vec![
        (497, ParsedOp::LoadLocal(6)),
        (500, ParsedOp::Dup),
        (501, ParsedOp::GetPropOnObject(80)),
        (504, ParsedOp::LoadLocal(16)),
        (
            507,
            ParsedOp::RegexpMatchMethod {
                receiver_slot: 6,
                prop_idx: 80,
            },
        ),
        (509, ParsedOp::InitLocal(17)),
        (512, ParsedOp::LoadLocal(8)),
        (515, ParsedOp::LoadLocal(17)),
        (518, ParsedOp::JumpIfFalse(534)),
        (523, ParsedOp::LoadLocal(17)),
        (526, ParsedOp::GetPropOnObject(length_idx)),
        (529, ParsedOp::Jump(539)),
        (534, ParsedOp::PushI32(0)),
        (539, ParsedOp::Add),
        (540, ParsedOp::Dup),
        (541, ParsedOp::StoreLocal(8)),
        (544, ParsedOp::Pop),
    ];

    assert_eq!(
        rewrite_regexp_match_length_consumers(&mut parsed, &constants),
        1
    );
    assert!(matches!(
        parsed[0],
        (
            507,
            ParsedOp::RegexpMatchLengthAdd {
                input_slot: 6,
                regexp_slot: 16,
                accumulator_slot: 8,
            }
        )
    ));
    assert_eq!(parsed.len(), 4);
    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::LoadLocal(17) | ParsedOp::GetPropOnObject(_))),
        "the non-escaping match result local should be eliminated from the folded span"
    );
}

#[test]
fn regexp_literal_match_length_rewrite_eliminates_short_circuit_array_transport() {
    let mut constants = ConstantsPool::new();
    let match_idx = constants.intern(Constant::String("match".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let mut parsed = vec![
        (59, ParsedOp::LoadLocal(8)),
        (62, ParsedOp::LoadLocal(10)),
        (65, ParsedOp::Dup),
        (66, ParsedOp::GetPropOnObject(match_idx)),
        (
            69,
            ParsedOp::RegexpLiteralCreate {
                pattern_idx: 70,
                flags_idx: 68,
            },
        ),
        (
            74,
            ParsedOp::HostNativeMethod1ObjRet {
                receiver_slot: 10,
                prop_idx: match_idx,
                object_kind: crate::ic_table::HostNativeObjectKind::Array,
            },
        ),
        (76, ParsedOp::JumpIfTrueKeep(85)),
        (81, ParsedOp::Pop),
        (82, ParsedOp::NewArrayEmpty),
        (85, ParsedOp::IcPropertyGet(length_idx as u8)),
        (88, ParsedOp::Add),
    ];

    assert_eq!(
        rewrite_regexp_literal_match_length_consumers(&mut parsed, &constants),
        1
    );
    assert_eq!(parsed.len(), 2);
    assert!(matches!(
        parsed[0],
        (
            69,
            ParsedOp::RegexpLiteralCreate {
                pattern_idx: 70,
                flags_idx: 68
            }
        )
    ));
    assert!(matches!(
        parsed[1],
        (
            74,
            ParsedOp::RegexpLiteralMatchLengthAdd {
                input_slot: 10,
                accumulator_slot: 8,
            }
        )
    ));
}

#[test]
fn regexp_exec_object_or_null_length_consumer_witnesses_dup_store_guard_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(exec_idx)),
        (7, ParsedOp::LoadLocal(1)),
        (10, ParsedOp::IcMethodCall(exec_idx)),
        (12, ParsedOp::Dup),
        (13, ParsedOp::StoreLocal(4)),
        (16, ParsedOp::PushNull),
        (17, ParsedOp::StrictNe),
        (18, ParsedOp::JumpIfFalse(44)),
        (23, ParsedOp::LoadLocal(2)),
        (26, ParsedOp::LoadLocal(4)),
        (29, ParsedOp::PushI32(0)),
        (34, ParsedOp::GetIndexOnObject),
        (35, ParsedOp::GetPropOnObject(0)),
        (38, ParsedOp::Add),
        (39, ParsedOp::StoreLocal(2)),
        (42, ParsedOp::Jump(0)),
        (44, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(10, 4, 16)]
    );
    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 10,
            match_slot: Some(4),
            getindex_pc: 34,
            getindex_op_index: 13,
            getprop_pc: 35,
            prop_idx: 0,
        }]
    );
}

#[test]
fn regexp_exec_object_or_null_length_consumer_witnesses_live_continuation_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::PushConst(0.0)),
        (3, ParsedOp::InitLocal(5)),
        (6, ParsedOp::LoadLocal(5)),
        (9, ParsedOp::Dup),
        (10, ParsedOp::IcMethodResolve(exec_idx)),
        (13, ParsedOp::PushConst(1.0)),
        (16, ParsedOp::InitLocal(6)),
        (19, ParsedOp::LoadLocal(6)),
        (22, ParsedOp::IcMethodCall(exec_idx)),
        (24, ParsedOp::Dup),
        (25, ParsedOp::StoreLocal(4)),
        (28, ParsedOp::PushNull),
        (29, ParsedOp::StrictNe),
        (30, ParsedOp::JumpIfFalse(61)),
        (35, ParsedOp::LoadLocal(2)),
        (38, ParsedOp::LoadLocal(4)),
        (41, ParsedOp::PushI32(0)),
        (46, ParsedOp::GetIndexOnObject),
        (47, ParsedOp::GetPropOnObject(0)),
        (50, ParsedOp::Add),
        (51, ParsedOp::Dup),
        (52, ParsedOp::StoreLocal(2)),
        (55, ParsedOp::Pop),
        (56, ParsedOp::Jump(0)),
        (61, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(22, 4, 28)]
    );
    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 22,
            match_slot: Some(4),
            getindex_pc: 46,
            getindex_op_index: 17,
            getprop_pc: 47,
            prop_idx: 0,
        }]
    );
    assert_eq!(
        regexp_exec_object_or_null_indexed_length_sites(&parsed),
        vec![17],
        "only the proved m[0].length indexed read may lower as owned string"
    );

    let mut relative_jump_dump = parsed.clone();
    relative_jump_dump[13] = (30, ParsedOp::JumpIfFalse(26));
    relative_jump_dump[18] = (47, ParsedOp::IcPropertyGet(0));
    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&relative_jump_dump),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 22,
            match_slot: Some(4),
            getindex_pc: 46,
            getindex_op_index: 17,
            getprop_pc: 47,
            prop_idx: 0,
        }]
    );
    assert_eq!(
        regexp_exec_object_or_null_indexed_length_sites(&relative_jump_dump),
        vec![17],
        "live IcPropertyGet(length) dump should preserve the same owned-string index site"
    );
}

#[test]
fn regexp_exec_object_or_null_length_consumer_witnesses_truthy_keep_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::InitLocal(7)),
        (6, ParsedOp::LoadLocal(7)),
        (9, ParsedOp::SetPropOnObject(66)),
        (12, ParsedOp::Pop),
        (16, ParsedOp::LoadLocal(7)),
        (19, ParsedOp::Dup),
        (20, ParsedOp::IcMethodResolve(exec_idx)),
        (23, ParsedOp::LoadLocal(1)),
        (26, ParsedOp::IcMethodCall(exec_idx)),
        (28, ParsedOp::InitLocal(4)),
        (31, ParsedOp::LoadLocal(4)),
        (34, ParsedOp::JumpIfFalseKeep(61)),
        (39, ParsedOp::Pop),
        (40, ParsedOp::LoadLocal(4)),
        (43, ParsedOp::PushI32(0)),
        (48, ParsedOp::GetIndexOnObject),
        (49, ParsedOp::GetPropOnObject(0)),
        (52, ParsedOp::LoadLocal(2)),
        (55, ParsedOp::Lt),
        (56, ParsedOp::JumpIfFalse(61)),
        (61, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(26, 4, 31)]
    );
    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        vec![RegexpObjectOrNullLengthConsumer {
            exec_pc: 26,
            match_slot: Some(4),
            getindex_pc: 48,
            getindex_op_index: 16,
            getprop_pc: 49,
            prop_idx: 0,
        }]
    );
    assert!(
        regexp_exec_object_or_null_admitted_call_pcs(
            &parsed,
            &regexp_exec_object_or_null_length_consumers(&parsed)
        )
        .contains(&26),
        "truthy-keep guarded exec result should pass preflight admission"
    );
}

#[test]
fn regexp_exec_object_or_null_classifies_but_withholds_truthy_branch_property_read_shape() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::InitLocal(7)),
        (6, ParsedOp::LoadLocal(7)),
        (9, ParsedOp::LoadLocal(3)),
        (12, ParsedOp::SetPropOnObject(66)),
        (15, ParsedOp::Pop),
        (16, ParsedOp::LoadLocal(7)),
        (19, ParsedOp::InitLocal(8)),
        (22, ParsedOp::LoadLocal(8)),
        (25, ParsedOp::Dup),
        (26, ParsedOp::IcMethodResolve(exec_idx)),
        (29, ParsedOp::LoadLocal(0)),
        (32, ParsedOp::IcMethodCall(exec_idx)),
        (34, ParsedOp::InitLocal(4)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::JumpIfFalseKeep(108)),
        (45, ParsedOp::Pop),
        (46, ParsedOp::LoadLocal(4)),
        (49, ParsedOp::GetPropOnObject(68)),
        (52, ParsedOp::LoadLocal(1)),
        (55, ParsedOp::Lt),
        (56, ParsedOp::JumpIfFalse(108)),
        (61, ParsedOp::LoadLocal(2)),
        (64, ParsedOp::ToNumeric),
        (65, ParsedOp::Inc),
        (66, ParsedOp::StoreLocal(6)),
    ];

    assert_eq!(
        regexp_exec_object_or_null_nonnull_region_sites(&parsed),
        vec![(32, 4, 37)]
    );
    assert_eq!(
        regexp_exec_object_or_null_length_consumers(&parsed),
        Vec::<RegexpObjectOrNullLengthConsumer>::new()
    );
    assert_eq!(
        regexp_exec_object_or_null_narrowed_getprop_sites(&parsed),
        vec![18]
    );
    assert!(
        !regexp_exec_object_or_null_admitted_call_pcs(
            &parsed,
            &regexp_exec_object_or_null_length_consumers(&parsed)
        )
        .contains(&32),
        "truthy guarded regexp result property reads are classified, but executable object-or-null exec admission waits for the receiver/writeback proof"
    );
}

#[test]
fn regexp_match0_length_add_store_source_is_numeric_for_acorn_cursor() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (25, ParsedOp::Dup),
        (26, ParsedOp::IcMethodResolve(exec_idx)),
        (29, ParsedOp::LoadLocal(0)),
        (32, ParsedOp::IcMethodCall(exec_idx)),
        (34, ParsedOp::InitLocal(4)),
        (37, ParsedOp::LoadLocal(4)),
        (40, ParsedOp::JumpIfFalseKeep(108)),
        (45, ParsedOp::Pop),
        (46, ParsedOp::LoadLocal(4)),
        (49, ParsedOp::GetPropOnObject(68)),
        (52, ParsedOp::LoadLocal(1)),
        (55, ParsedOp::Lt),
        (56, ParsedOp::JumpIfFalse(108)),
        (61, ParsedOp::LoadLocal(2)),
        (64, ParsedOp::ToNumeric),
        (65, ParsedOp::Inc),
        (66, ParsedOp::StoreLocal(6)),
        (69, ParsedOp::LoadLocal(6)),
        (72, ParsedOp::StoreLocal(2)),
        (75, ParsedOp::LoadLocal(6)),
        (78, ParsedOp::Pop),
        (79, ParsedOp::LoadLocal(4)),
        (82, ParsedOp::GetPropOnObject(68)),
        (85, ParsedOp::LoadLocal(4)),
        (88, ParsedOp::PushI32(0)),
        (93, ParsedOp::GetIndexOnObject),
        (94, ParsedOp::GetPropOnObject(0)),
        (97, ParsedOp::Add),
        (98, ParsedOp::Dup),
        (99, ParsedOp::StoreLocal(3)),
        (108, ParsedOp::ReturnUndef),
    ];

    assert!(
        regexp_match0_length_add_store_source_is_numeric(&parsed, 29, 3),
        "cur += match[0].length should prove the stored cursor value numeric"
    );
    assert!(store_local_source_is_numeric(&parsed, 29, 3));
}

#[test]
fn regexp_match0_length_add_store_source_rejects_unproved_getprop() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(4)),
        (6, ParsedOp::PushI32(0)),
        (9, ParsedOp::GetIndexOnObject),
        (10, ParsedOp::GetPropOnObject(0)),
        (13, ParsedOp::Add),
        (14, ParsedOp::Dup),
        (15, ParsedOp::StoreLocal(3)),
    ];

    assert!(!regexp_match0_length_add_store_source_is_numeric(
        &parsed, 7, 3
    ));
}

#[test]
fn regexp_exec_object_or_null_narrowed_getprop_consumes_direct_result_object() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::IcMethodResolve(exec_idx)),
        (6, ParsedOp::LoadLocal(1)),
        (9, ParsedOp::IcMethodCall(exec_idx)),
        (11, ParsedOp::InitLocal(2)),
        (14, ParsedOp::LoadLocal(2)),
        (17, ParsedOp::PushNull),
        (18, ParsedOp::StrictNe),
        (19, ParsedOp::JumpIfFalse(38)),
        (24, ParsedOp::LoadLocal(2)),
        (27, ParsedOp::GetPropOnObject(7)),
        (30, ParsedOp::Pop),
        (33, ParsedOp::Jump(0)),
        (38, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        regexp_exec_object_or_null_narrowed_getprop_sites(&parsed),
        vec![10]
    );
    assert!(regexp_exec_object_or_null_narrowed_getindex_sites(&parsed).is_empty());
}

#[test]
fn regexp_exec_with_stable_upvalue_facts_does_not_fallback_to_factless_lowering() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let mut constants = ConstantsPool::new();
    let exec_key_idx = constants.intern(Constant::String("exec".to_string()));
    let length_key_idx = constants.intern(Constant::String("length".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, exec_key_idx);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::CallMethodIcCached);
    bc.push(exec_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::StrictNe);
    encode_op(&mut bc, Op::JumpIfFalse);
    let exit_disp_at = bc.len();
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_key_idx);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::ReturnUndef);
    let exit_pc = bc.len();
    let exit_disp = exit_pc as i32 - (exit_disp_at + 4) as i32;
    bc[exit_disp_at..exit_disp_at + 4].copy_from_slice(&exit_disp.to_le_bytes());
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = osr_proto_with_locals(bc, 7);
    proto.constants = constants;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "re".to_string(),
        is_fn_self_name: false,
    });
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "source".to_string(),
        is_fn_self_name: false,
    });

    std::env::set_var("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN", "1");
    let compiled = compile_function_osr_with_facts_and_stable_preloads_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[StableObjectUpvaluePreloadSpec {
            upvalue_slot: None,
            local_slot: 5,
            object_payload: 0,
            numeric_return_arity: None,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
        }],
        &[],
        &[StableStringUpvaluePreloadSpec { local_slot: 6 }],
    )
    .expect(
        "regexp continuation now admits through the published object-or-null indexed-length proof",
    );
    std::env::remove_var("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN");
    assert!(compiled.mixed_domain_osr);
}

#[test]
fn jit_rejects_null_outside_immediate_equality_guard() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 15);
    encode_op(&mut bc, Op::BitAnd);
    encode_op(&mut bc, Op::Call);
    bc.push(1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushNull);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 1);
    proto.locals[0].name = "makeAdder".to_string();
    proto.locals.push(LocalDescriptor {
        name: "i".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "f".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    let err = compile_function_inner(&proto, true, false, true)
        .expect_err("null admission must remain equality-guard-only");
    assert!(
        err.contains("immediate equality comparison"),
        "unexpected error: {err}"
    );
}
