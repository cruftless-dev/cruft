use super::*;

#[test]
fn siper_admits_empty_newarray_allocation() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 0);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("empty NewArray should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::NewArrayEmpty)),
        "expected NewArrayEmpty, got {parsed:?}"
    );
    compile_function(&proto).expect("empty NewArray should compile through allocation helper");
}

#[test]
fn siper_admits_nonempty_newarray_with_initindex() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::InitIndex);
    bc.extend_from_slice(&0u32.to_le_bytes());
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 0);
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("non-empty NewArray with InitIndex should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::NewArrayLiteral { len: 1 })),
        "expected NewArrayLiteral, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::InitIndex { idx: 0 })),
        "expected InitIndex, got {parsed:?}"
    );
    compile_function(&proto).expect("non-empty NewArray with InitIndex should compile");
}

#[test]
fn siper_admits_string_initindex_value_lane() {
    let mut constants = ConstantsPool::new();
    let t_idx = constants.intern(Constant::String("t".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, t_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::InitIndex);
    bc.extend_from_slice(&0u32.to_le_bytes());
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("string-producing InitIndex should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::InitIndex { idx: 0 })),
        "expected InitIndex, got {parsed:?}"
    );
    compile_function(&proto).expect("string-producing InitIndex should compile");
}

#[test]
fn stress_site150_mixed_static_object_literal_parses() {
    let mut constants = ConstantsPool::new();
    let a_idx = constants.intern(Constant::String("a".to_string()));
    let b_idx = constants.intern(Constant::String("b".to_string()));
    let c_idx = constants.intern(Constant::String("c".to_string()));
    let s_idx = constants.intern(Constant::String("s".to_string()));

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewObjectWithCapacity);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::InitPropStaticSlot);
    encode_u16(&mut bc, a_idx);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, s_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::InitPropStaticSlot);
    encode_u16(&mut bc, b_idx);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitIndex);
    bc.extend_from_slice(&0u32.to_le_bytes());
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::InitIndex);
    bc.extend_from_slice(&1u32.to_le_bytes());
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::InitIndex);
    bc.extend_from_slice(&2u32.to_le_bytes());
    encode_op(&mut bc, Op::InitPropStaticSlot);
    encode_u16(&mut bc, c_idx);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 5);
    proto.constants = constants;
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("site150 mixed static object literal envelope should parse");

    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::NewObjectLiteral { capacity: 3 })),
        "expected capacity-3 object literal, got {parsed:?}"
    );
    assert_eq!(
        parsed
            .iter()
            .filter(|(_, op)| matches!(op, ParsedOp::InitPropStaticObject { .. }))
            .count(),
        3,
        "expected three static property initializers, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::NewArrayLiteral { len: 3 })),
        "expected nested array literal, got {parsed:?}"
    );

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.object_slots.contains(&4),
        "fresh object home slot should publish object domain, got {slots:?}"
    );

    compile_function(&proto).expect("site150 mixed static literal envelope should compile");
}

#[test]
fn writebackrmw_fresh_object_static_init_admits_object_property_value() {
    let mut constants = ConstantsPool::new();
    let a_idx = constants.intern(Constant::String("a".to_string()));
    let c_idx = constants.intern(Constant::String("c".to_string()));

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewObjectWithCapacity);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::InitPropStaticSlot);
    encode_u16(&mut bc, a_idx);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);

    encode_op(&mut bc, Op::NewObjectWithCapacity);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, a_idx);
    encode_op(&mut bc, Op::InitPropStaticSlot);
    encode_u16(&mut bc, c_idx);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.constants = constants;
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("fresh object static init should admit object-property values");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(idx) if *idx == a_idx)),
        "expected object-property value origin, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::InitPropStaticObject { prop_idx, .. } if *prop_idx == c_idx)),
        "expected object-property value initializer to parse, got {parsed:?}"
    );

    compile_function(&proto)
        .expect("fresh object static init with object-property value should compile");
}

#[test]
fn siper_rejects_holey_newarray_literal() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 0x8001);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 0);
    let err = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect_err("holey NewArray should remain outside this rung");
    assert!(
        err.contains("only empty non-holey arrays admitted"),
        "unexpected error: {err}"
    );
}

#[test]
fn siper_admits_array_join_on_fresh_literal() {
    let mut constants = ConstantsPool::new();
    let join_idx = constants.intern(Constant::String("join".to_string()));
    let sep_idx = constants.intern(Constant::String(":".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::InitIndex);
    bc.extend_from_slice(&0u32.to_le_bytes());
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, join_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, sep_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    let join_ic = crate::ic_table::lookup_by_key("join").expect("join IC entry");
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("fresh literal join should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(i) if *i == join_ic)),
        "expected join IcMethodCall, got {parsed:?}"
    );
    compile_function(&proto).expect("fresh literal join should compile");
}

#[test]
fn plain_entry_rejects_side_effecting_array_push_without_contract() {
    let mut constants = ConstantsPool::new();
    let push_idx = constants.intern(Constant::String("push".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, push_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let push_ic = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("fresh literal push should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(i) if *i == push_ic)),
        "expected push IcMethodCall, got {parsed:?}"
    );
    let err = compile_function(&proto)
        .expect_err("plain entry must reject side-effecting array mutators");
    assert!(
        err.contains("array-mutator IC call is not entry-safe"),
        "unexpected error: {err}"
    );
}

#[test]
fn array_method_receiver_slot_recovers_method_resolve_receiver() {
    let push_ic = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(7)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(push_ic)),
        (5, ParsedOp::PushI32(1)),
        (10, ParsedOp::Add),
    ];

    assert_eq!(array_method_receiver_slot(&parsed, "push"), Some(7));
}

#[test]
fn array_mutator_element_domain_splits_object_and_numeric_receivers() {
    let push_ic = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let pop_ic = crate::ic_table::lookup_by_key("pop").expect("pop IC entry");
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (1, ParsedOp::Dup),
        (2, ParsedOp::IcMethodResolve(push_ic)),
        (3, ParsedOp::NewObjectLiteral { capacity: 2 }),
        (4, ParsedOp::IcMethodCall(push_ic)),
        (5, ParsedOp::Pop),
        (6, ParsedOp::LoadLocal(1)),
        (7, ParsedOp::Dup),
        (8, ParsedOp::IcMethodResolve(push_ic)),
        (9, ParsedOp::LoadLocal(2)),
        (10, ParsedOp::PushI32(1)),
        (11, ParsedOp::Add),
        (12, ParsedOp::IcMethodCall(push_ic)),
        (13, ParsedOp::Pop),
        (14, ParsedOp::LoadLocal(0)),
        (15, ParsedOp::Dup),
        (16, ParsedOp::IcMethodResolve(pop_ic)),
        (17, ParsedOp::IcMethodCall(pop_ic)),
        (18, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::Dup),
        (20, ParsedOp::IcMethodResolve(pop_ic)),
        (21, ParsedOp::IcMethodCall(pop_ic)),
    ];

    assert_eq!(
        array_mutator_receiver_element_domain(&parsed, 0),
        Some(ArrayMutatorElementDomain::Object)
    );
    assert_eq!(
        array_mutator_receiver_element_domain(&parsed, 1),
        Some(ArrayMutatorElementDomain::Numeric)
    );
}

#[test]
fn array_mutator_element_domain_tracks_fresh_object_stored_to_local() {
    let push_ic = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (0, ParsedOp::NewObjectLiteral { capacity: 3 }),
        (1, ParsedOp::Dup),
        (2, ParsedOp::StoreLocal(8)),
        (3, ParsedOp::LoadLocal(2)),
        (
            4,
            ParsedOp::InitPropStaticObject {
                prop_idx: 75,
                slot: 0,
                receiver_home_slot: Some(8),
            },
        ),
        (5, ParsedOp::InitLocal(5)),
        (6, ParsedOp::LoadLocal(0)),
        (7, ParsedOp::Dup),
        (8, ParsedOp::IcMethodResolve(push_ic)),
        (9, ParsedOp::LoadLocal(5)),
        (10, ParsedOp::IcMethodCall(push_ic)),
    ];

    assert_eq!(
        array_mutator_receiver_element_domain(&parsed, 0),
        Some(ArrayMutatorElementDomain::Object)
    );
}
