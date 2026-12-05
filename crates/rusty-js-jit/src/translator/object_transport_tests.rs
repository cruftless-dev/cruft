use super::*;

#[test]
fn object_index_read_result_marks_row_receiver_object_domain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::LoadLocal(7)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::InitLocal(8)),
        (4, ParsedOp::LoadLocal(8)),
        (5, ParsedOp::LoadLocal(8)),
        (6, ParsedOp::GetPropOnObject(67)),
        (7, ParsedOp::LoadLocal(8)),
        (8, ParsedOp::GetPropOnObject(68)),
        (9, ParsedOp::Add),
        (10, ParsedOp::SetPropOnObject(69)),
        (11, ParsedOp::ReturnUndef),
    ];

    assert_eq!(object_index_read_result_sites(&parsed), vec![(2, 8)]);
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.object_slots.contains(&3));
    assert!(slots.object_slots.contains(&8));
    assert!(slots.i64_slots.contains(&7));
}

#[test]
fn object_property_read_result_value_slot_marks_object_domain_for_setprop() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::Dup),
        (2, ParsedOp::GetPropOnObject(67)),
        (5, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 67 }),
        (10, ParsedOp::JumpIfFalse(40)),
        (15, ParsedOp::LoadLocal(0)),
        (18, ParsedOp::GetPropOnObject(68)),
        (21, ParsedOp::InitLocal(2)),
        (24, ParsedOp::LoadLocal(0)),
        (27, ParsedOp::LoadLocal(2)),
        (30, ParsedOp::SetPropOnObject(70)),
        (33, ParsedOp::Pop),
        (34, ParsedOp::ReturnUndef),
        (40, ParsedOp::ReturnUndef),
    ];

    assert_eq!(object_property_read_result_value_slots(&parsed), vec![2]);
    assert!(slot_is_object_value_stable(&parsed, 2));
    assert!(!slot_is_numeric_stable(&parsed, 2));
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.object_slots.contains(&0));
    assert!(slots.object_slots.contains(&2));
    assert!(!slots.f64_slots.contains(&2));
    assert!(!slots.i64_slots.contains(&2));
}

#[test]
fn object_property_read_result_value_slot_requires_later_write_value_use() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(68)),
        (6, ParsedOp::InitLocal(2)),
        (9, ParsedOp::LoadLocal(2)),
        (12, ParsedOp::GetPropOnObject(69)),
        (15, ParsedOp::Return),
    ];

    assert!(object_property_read_result_value_slots(&parsed).is_empty());
    assert!(slot_is_object_value_stable(&parsed, 2));
}

#[test]
fn object_index_read_result_marks_host_native_property_receiver_object_domain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::LoadLocal(7)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::InitLocal(8)),
        (4, ParsedOp::LoadLocal(8)),
        (
            5,
            ParsedOp::HostNativeObjectProp {
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
                prop_idx: 67,
            },
        ),
        (8, ParsedOp::Return),
    ];

    assert_eq!(object_index_read_result_sites(&parsed), vec![(2, 8)]);
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.object_slots.contains(&3));
    assert!(slots.object_slots.contains(&8));
    assert!(slots.i64_slots.contains(&7));
}

#[test]
fn indexed_result_property_read_marks_object_result_pc() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::LoadLocal(7)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::GetPropOnObject(67)),
        (4, ParsedOp::Return),
    ];

    assert_eq!(object_index_read_result_pcs(&parsed), vec![2]);
    assert!(getindex_result_flows_to_property_read(&parsed, 2));
}

#[test]
fn loop_suffix_probe_admits_indexed_object_return_transport() {
    let saved = std::env::var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE").ok();
    std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", "1");

    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (1, ParsedOp::PushI32(0)),
        (2, ParsedOp::GetIndexOnObject),
        (3, ParsedOp::Return),
    ];
    assert!(getindex_result_flows_to_return(&parsed, 2));
    assert!(indexed_object_entry_return_candidate(&parsed));

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 4);
    proto.locals[3] = LocalDescriptor {
        name: "list".to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    compile_function_osr(&proto).expect("indexed object return transport should compile");

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE"),
    }
}

#[test]
fn indexed_result_property_read_parses_as_object_getprop() {
    let mut constants = ConstantsPool::new();
    let value_idx = constants.intern(Constant::String("value".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 7);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, value_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("indexed object result should admit a guarded property read");
    assert_eq!(parsed.len(), 5, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(3))));
    assert!(matches!(parsed[1], (3, ParsedOp::LoadLocal(7))));
    assert!(matches!(parsed[2], (6, ParsedOp::GetIndexOnObject)));
    assert!(matches!(
        parsed[3],
        (7, ParsedOp::GetPropOnObject(idx)) if idx == value_idx
    ));
    assert!(matches!(parsed[4], (10, ParsedOp::Return)));
}

#[test]
fn object_property_indexed_result_property_read_parses_as_object_path() {
    let mut constants = ConstantsPool::new();
    let buffers_idx = constants.intern(Constant::String("_buffers".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffers_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this object-property indexed result should admit property read");
    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::PushThis)));
    assert!(matches!(
        parsed[1],
        (1, ParsedOp::GetPropOnObject(idx)) if idx == buffers_idx
    ));
    assert!(matches!(parsed[2], (4, ParsedOp::PushI32(0))));
    assert!(matches!(parsed[3], (9, ParsedOp::GetIndexOnObject)));
    assert!(matches!(
        parsed[4],
        (10, ParsedOp::GetPropOnObject(idx)) if idx == length_idx
    ));
    assert!(matches!(parsed[5], (13, ParsedOp::Return)));
}

#[test]
fn entry_this_parts_index_marks_getprop_getindex_receiver_consumer() {
    let mut constants = ConstantsPool::new();
    let parts_idx = constants.intern(Constant::String("parts".to_string()));
    let kind_idx = constants.intern(Constant::String("kind".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, parts_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, kind_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this parts[index].kind should parse as object transport");

    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::PushThis)));
    assert!(matches!(
        parsed[1],
        (1, ParsedOp::GetPropOnObject(idx)) if idx == parts_idx
    ));
    assert!(matches!(parsed[2], (4, ParsedOp::LoadLocal(1))));
    assert!(matches!(parsed[3], (7, ParsedOp::GetIndexOnObject)));
    assert!(matches!(
        parsed[4],
        (8, ParsedOp::GetPropOnObject(idx)) if idx == kind_idx
    ));
    assert!(matches!(parsed[5], (11, ParsedOp::Return)));
    assert!(
        getprop_result_flows_to_object_receiver(&parsed, 1),
        "parts GetProp should classify as an object receiver bridge for GetIndex"
    );
    assert_eq!(object_index_read_result_pcs(&parsed), vec![7]);
    assert!(getindex_result_flows_to_property_read(&parsed, 3));

    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.i64_slots.contains(&1));
}

#[test]
fn entry_this_arbitrary_property_read_parses_as_object_getprop_under_payload_policy() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this payload policy should admit arbitrary property reads");
    assert_eq!(parsed.len(), 3, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::PushThis)));
    assert!(matches!(
        parsed[1],
        (1, ParsedOp::GetPropOnObject(idx)) if idx == pos_idx
    ));
    assert!(matches!(parsed[2], (4, ParsedOp::Return)));
}

#[test]
fn entry_this_payload_does_not_force_local0_object_domain() {
    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let input_idx = constants.intern(Constant::String("input".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, input_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this parser-state numeric predicate should parse");
    let slots = with_entry_this_object_payload_policy(|| mixed_domain_slots(&parsed, &[]));
    assert!(
        !slots.object_slots.contains(&0),
        "synthetic entry-this payload must not publish real local 0 as object-domain: {slots:?}"
    );
}

#[test]
fn initializer_default_local_property_store_parses_local_getprop_as_object() {
    let mut constants = ConstantsPool::new();
    let label_idx = constants.intern(Constant::String("label".to_string()));
    let keyword_idx = constants.intern(Constant::String("keyword".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, label_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, keyword_idx);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, keyword_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let locals = vec![
        LocalDescriptor {
            name: "label".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "conf".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("initializer local-object property read should admit object getprop");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(idx) if *idx == keyword_idx)),
        "expected local conf.keyword to parse as GetPropOnObject, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(idx) if *idx == keyword_idx)),
        "expected this.keyword store to parse as SetPropOnObject, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.params = 2;
    proto.locals[0].name = "label".to_string();
    proto.locals[1].name = "conf".to_string();
    let err = compile_function_entry_this_object_payload_policy(&proto).expect_err(
        "expression-valued this-property write should be the next refusal after object getprop",
    );
    assert!(
        !err.contains("GetProp at pc=12") && !err.contains("not in IC_TABLE"),
        "object getprop receiver should not be the compile refusal after lowering: {err}"
    );
    assert!(
        err.contains("direct-object-field-rmw-expression-value-local-materialization"),
        "expected next refusal to route to expression-valued object-field RMW materialization, got {err}"
    );
}

#[test]
fn entry_this_constructor_field_store_accepts_literal_defaults_after_params() {
    let saved = std::env::var("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_EXECUTE").ok();
    std::env::set_var("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_EXECUTE", "1");

    let mut constants = ConstantsPool::new();
    let pos_idx = constants.intern(Constant::String("pos".to_string()));
    let end_idx = constants.intern(Constant::String("end".to_string()));
    let flags_idx = constants.intern(Constant::String("flags".to_string()));
    let kind_idx = constants.intern(Constant::String("kind".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, pos_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, end_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, flags_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::PushUndef);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, kind_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let locals = (0..2)
        .map(|i| LocalDescriptor {
            name: format!("arg{i}"),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();
    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("constructor field-store default literals should parse");
    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.params = 2;

    assert!(
        with_entry_this_object_payload_policy(|| {
            entry_this_constructor_field_store_mixed_value_admission_allowed(&parsed, &proto)
        }),
        "expected constructor param stores plus literal defaults to admit, got {parsed:?}"
    );
    compile_function_entry_this_object_payload_policy(&proto)
        .expect("constructor field-store literal defaults should compile");

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_EXECUTE", value),
        None => std::env::remove_var("CRUFT_LEJIT_ENTRY_THIS_CTOR_SETPROP_EXECUTE"),
    }
}

#[test]
fn initializer_default_materialized_object_property_read_preserves_local_origin() {
    let mut constants = ConstantsPool::new();
    let label_idx = constants.intern(Constant::String("label".to_string()));
    let keyword_idx = constants.intern(Constant::String("keyword".to_string()));
    let before_expr_idx = constants.intern(Constant::String("beforeExpr".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::Void);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 10);
    encode_op(&mut bc, Op::NewObject);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, label_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, keyword_idx);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, keyword_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, before_expr_idx);
    encode_op(&mut bc, Op::Not);
    encode_op(&mut bc, Op::Not);
    encode_op(&mut bc, Op::SetPropStrict);
    encode_u16(&mut bc, before_expr_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let locals = (0..4)
        .map(|i| LocalDescriptor {
            name: format!("local{i}"),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect::<Vec<_>>();

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("defaulted local object property reads should preserve local origin");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(idx) if *idx == keyword_idx)),
        "expected defaulted conf.keyword to parse as GetPropOnObject, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::GetPropOnObject(idx) if *idx == before_expr_idx)),
        "expected defaulted conf.beforeExpr to parse as GetPropOnObject, got {parsed:?}"
    );
}

#[test]
fn entry_this_const_branch_value_setprop_preserves_receiver_origin() {
    let mut constants = ConstantsPool::new();
    let type_idx = constants.intern(Constant::String("type".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, type_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::StrictEq);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 10);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 7);
    encode_op(&mut bc, Op::SetProp);
    encode_u16(&mut bc, type_idx);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this branch-produced value should preserve SetProp receiver origin");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| { matches!(op, ParsedOp::SetPropOnObject(idx) if *idx == type_idx) }),
        "expected entry-this const-branch SetPropOnObject, got {parsed:?}"
    );
    let payloads = jumpifx_residual_block_payloads(&parsed, None);
    assert_eq!(
        payloads.get(&16),
        Some(&vec![LocalDomain::ObjectBits]),
        "fallthrough branch must carry entry-this receiver as object bits; parsed={parsed:?}; payloads={payloads:?}"
    );
    assert_eq!(
        payloads.get(&26),
        Some(&vec![LocalDomain::ObjectBits]),
        "jump target branch must carry entry-this receiver as object bits; parsed={parsed:?}; payloads={payloads:?}"
    );
    assert_eq!(
        payloads.get(&31),
        Some(&vec![LocalDomain::ObjectBits, LocalDomain::RawF64]),
        "branch join must preserve receiver object bits plus branch-produced numeric value; parsed={parsed:?}; payloads={payloads:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    proto.params = 0;
    with_entry_this_object_payload_policy(|| {
        compile_function(&proto)
            .expect("entry-this branch-produced SetProp receiver/value payload must verify")
    });
}

#[test]
fn entry_this_alias_nested_property_read_parses_as_object_getprop_under_payload_policy() {
    let mut constants = ConstantsPool::new();
    let options_idx = constants.intern(Constant::String("options".to_string()));
    let locations_idx = constants.intern(Constant::String("locations".to_string()));
    let locals = vec![LocalDescriptor {
        name: "this$1".to_string(),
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
    encode_u16(&mut bc, options_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, locations_idx);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this alias nested object property should parse");
    assert_eq!(parsed.len(), 5, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(
        parsed[1],
        (3, ParsedOp::GetPropOnObject(idx)) if idx == options_idx
    ));
    assert!(matches!(
        parsed[2],
        (6, ParsedOp::GetPropOnObject(idx)) if idx == locations_idx
    ));
    assert!(matches!(parsed[3], (9, ParsedOp::JumpIfFalse(_))));
    assert!(matches!(parsed[4], (14, ParsedOp::Return)));
}

#[test]
fn loop_suffix_probe_admits_host_native_object_return_transport_metadata() {
    let saved = std::env::var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE").ok();
    std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE");

    let mut constants = ConstantsPool::new();
    let alloc_idx = constants.intern(Constant::String("alloc".to_string()));
    let locals = vec![LocalDescriptor {
        name: "B".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, alloc_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals = locals;

    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("Buffer.alloc local-alias object return should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::HostNativeMethod1ObjRet { .. })),
        "expected host-native object-return method in {parsed:?}"
    );
    assert!(
        host_native_object_entry_return_candidate(&parsed),
        "host-native object return candidate should classify {parsed:?}"
    );

    let err = compile_function_osr(&proto)
        .expect_err("default OSR object return should remain mouth-gated");
    assert!(
        err.contains("object-domain return requires value-return transport"),
        "unexpected default compile error: {err}"
    );

    std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", "1");
    let jit = compile_function_osr(&proto)
        .expect("explicit loop-suffix probe should admit host-native object return transport");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled probe should publish object return transport metadata"
    );

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE"),
    }
}

#[test]
fn return_origin_preserves_host_native_object_through_local_store() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::PushThis),
        (4, ParsedOp::PushI32(0)),
        (9, ParsedOp::PushI32(8)),
        (
            14,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
            },
        ),
        (16, ParsedOp::StoreLocal(2)),
        (19, ParsedOp::LoadLocal(2)),
        (22, ParsedOp::Return),
    ];

    let stack = simulate_block_stack(&parsed[..7]).expect("return prefix should simulate");
    assert_eq!(
        stack.last().copied(),
        Some(Origin::HostNativeObject(
            crate::ic_table::HostNativeObjectKind::Buffer
        ))
    );
    assert!(host_native_object_entry_return_candidate(&parsed));
}

#[test]
fn opaque_return_origin_trace_names_recent_producer_ops() {
    let parsed = vec![
        (0, ParsedOp::PushI32(1)),
        (5, ParsedOp::StoreLocal(1)),
        (8, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::Return),
    ];

    let trace = opaque_return_origin_trace(&parsed, 3);
    assert!(
        trace.contains("pc=8"),
        "trace did not include LoadLocal pc: {trace}"
    );
    assert!(
        trace.contains("LoadLocal(1)"),
        "trace did not include producer op: {trace}"
    );
    assert!(
        trace.contains("top_after=Some(Local(1))"),
        "trace did not include simulated stack top: {trace}"
    );
}

#[test]
fn method0_object_return_preserves_indexed_object_origin() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(67)),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StableHelperObjectPropArg { prop_idx: 68 }),
        (8, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 68 }),
    ];

    let stack = simulate_block_stack(&parsed).expect("method object-return stack should simulate");
    assert_eq!(
        stack.last().copied(),
        Some(Origin::IndexedObjectCallee {
            receiver_slot: None,
            index_mask: None,
            index_slot: None,
        })
    );
}

#[test]
fn method1_object_return_preserves_indexed_object_origin() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(2)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::GetPropOnObject(67)),
        (7, ParsedOp::LoadLocal(0)),
        (10, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 67 }),
    ];

    let stack = simulate_block_stack(&parsed).expect("method object-return stack should simulate");
    assert_eq!(
        stack.last().copied(),
        Some(Origin::IndexedObjectCallee {
            receiver_slot: Some(2),
            index_mask: None,
            index_slot: None,
        })
    );
    assert_eq!(
        simulate_current_block_stack_suffix(&parsed).and_then(|stack| stack.last().copied()),
        Some(Origin::IndexedObjectCallee {
            receiver_slot: Some(2),
            index_mask: None,
            index_slot: None,
        })
    );
}

#[test]
fn regexp_exec_ic_result_preserves_indexed_object_origin() {
    let exec_idx = crate::ic_table::IC_TABLE
        .iter()
        .position(|entry| entry.key == "exec")
        .expect("regexp exec IC entry") as u8;
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::IcMethodResolve(exec_idx)),
        (7, ParsedOp::LoadLocal(0)),
        (10, ParsedOp::IcMethodCall(exec_idx)),
    ];

    let stack = simulate_block_stack(&parsed).expect("exec IC stack should simulate");
    assert_eq!(
        stack.last().copied(),
        Some(Origin::IndexedObjectCallee {
            receiver_slot: None,
            index_mask: None,
            index_slot: None,
        })
    );
}

#[test]
fn object_method2_object_return_admits_value_transport_candidate() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::Dup),
        (2, ParsedOp::GetPropOnObject(67)),
        (5, ParsedOp::LoadLocal(0)),
        (8, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::CallObjectMethod2MixedObjRet { prop_idx: 67 }),
        (13, ParsedOp::Return),
    ];

    assert!(
        object_method_mixed_objret_entry_return_candidate(&parsed),
        "arity-2 mixed object-return method should classify for value transport"
    );
    assert!(
        object_like_entry_return_candidate(&parsed, &MixedDomainSlots::default()),
        "object-like transport should accept arity-2 object-return method carrier"
    );

    let mixed_return_body = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::Dup),
        (2, ParsedOp::GetPropOnObject(68)),
        (5, ParsedOp::CallObjectMethod0NumRet { prop_idx: 68 }),
        (7, ParsedOp::Return),
        (8, ParsedOp::PushThis),
        (9, ParsedOp::Dup),
        (10, ParsedOp::GetPropOnObject(69)),
        (13, ParsedOp::LoadLocal(0)),
        (16, ParsedOp::LoadLocal(1)),
        (19, ParsedOp::CallObjectMethod2MixedObjRet { prop_idx: 69 }),
        (21, ParsedOp::Return),
    ];

    assert!(
        !object_method_mixed_objret_entry_return_candidate(&mixed_return_body),
        "legacy object-only classifier should reject mixed scalar/object returns"
    );
    assert!(
            has_object_method_mixed_objret_entry_return(&mixed_return_body),
            "transport gate should recognize structural object-return method inside mixed return bodies"
        );
}

#[test]
fn object_method5_object_return_admits_parser_state_value_transport_candidate() {
    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::Dup),
        (2, ParsedOp::GetPropOnObject(72)),
        (5, ParsedOp::LoadLocal(6)),
        (8, ParsedOp::LoadLocal(3)),
        (11, ParsedOp::LoadLocal(4)),
        (14, ParsedOp::PushI32(-1)),
        (19, ParsedOp::LoadLocal(0)),
        (22, ParsedOp::CallObjectMethod5MixedObjRet { prop_idx: 72 }),
        (24, ParsedOp::Return),
    ];

    assert!(
        object_method_mixed_objret_entry_return_candidate(&parsed),
        "arity-5 mixed object-return method should classify for value transport"
    );
    assert!(
        object_like_entry_return_candidate(&parsed, &MixedDomainSlots::default()),
        "object-like transport should accept arity-5 object-return method carrier"
    );

    let mut slots = MixedDomainSlots::default();
    slots.object_slots.push(6);
    let mixed_return_body = vec![
        (0, ParsedOp::LoadLocal(6)),
        (3, ParsedOp::Return),
        (4, ParsedOp::PushThis),
        (5, ParsedOp::Dup),
        (6, ParsedOp::GetPropOnObject(72)),
        (9, ParsedOp::LoadLocal(6)),
        (12, ParsedOp::LoadLocal(3)),
        (15, ParsedOp::LoadLocal(4)),
        (18, ParsedOp::PushI32(-1)),
        (23, ParsedOp::LoadLocal(0)),
        (26, ParsedOp::CallObjectMethod5MixedObjRet { prop_idx: 72 }),
        (28, ParsedOp::Return),
    ];

    assert!(
        !object_method_mixed_objret_entry_return_candidate(&mixed_return_body),
        "legacy object-method-only classifier should reject mixed local/method returns"
    );
    assert!(
        has_object_method_mixed_objret_entry_return(&mixed_return_body),
        "transport gate should recognize arity-5 object-return method inside mixed return bodies"
    );
    assert!(
        object_like_entry_return_candidate(&mixed_return_body, &slots),
        "object-like transport should accept parser-state local return plus arity-5 method tail"
    );
}

#[test]
fn loop_suffix_probe_admits_indexed_object_return_transport_metadata() {
    let saved = std::env::var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE").ok();
    std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE");

    let parsed = vec![
        (0, ParsedOp::PushThis),
        (1, ParsedOp::GetPropOnObject(67)),
        (4, ParsedOp::Dup),
        (5, ParsedOp::StableHelperObjectPropArg { prop_idx: 68 }),
        (8, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 68 }),
        (10, ParsedOp::Return),
    ];
    assert!(indexed_object_entry_return_candidate(&parsed));

    let mut constants = ConstantsPool::new();
    let buffers_idx = constants.intern(Constant::String("_buffers".to_string()));
    let shift_idx = constants.intern(Constant::String("shift".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffers_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, shift_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", "1");
    let jit = compile_function_osr(&proto)
        .expect("explicit loop-suffix probe should admit indexed object return transport");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled probe should publish object return transport metadata"
    );

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE"),
    }
}

#[test]
fn loop_suffix_probe_treats_buffer_property_as_constructor_object_arg0() {
    let saved = std::env::var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE").ok();
    std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE");

    let mut constants = ConstantsPool::new();
    let buffer_ctor_idx = constants.intern(Constant::String("Buffer".to_string()));
    let buffer_prop_idx = constants.intern(Constant::String("buffer".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_ctor_idx);
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffer_prop_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let err = {
        let mut proto = osr_proto_with_locals(bc.clone(), 1);
        proto.constants = constants.clone();
        compile_function_osr(&proto)
            .expect_err("buffer property arg0 object transport must remain default-off")
    };
    assert!(
        err.contains("arg0 must be object, got NumberF64"),
        "unexpected default compile error: {err}"
    );

    std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", "1");
    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let jit = compile_function_osr(&proto)
        .expect("explicit loop-suffix probe should carry buffer property as object arg0");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled probe should publish object return metadata"
    );

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_LOOP_SUFFIX_PROBE"),
    }
}

#[test]
fn straight_line_publication_probe_treats_buffer_property_as_constructor_object_arg0() {
    let saved = std::env::var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE").ok();
    std::env::remove_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE");

    let mut constants = ConstantsPool::new();
    let buffer_ctor_idx = constants.intern(Constant::String("Buffer".to_string()));
    let buffer_prop_idx = constants.intern(Constant::String("buffer".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_ctor_idx);
    encode_op(&mut bc, Op::NewArray);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffer_prop_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let err = {
        let mut proto = osr_proto_with_locals(bc.clone(), 1);
        proto.constants = constants.clone();
        compile_function_osr(&proto)
            .expect_err("buffer property arg0 object transport must remain default-off")
    };
    assert!(
        err.contains("arg0 must be object, got NumberF64"),
        "unexpected default compile error: {err}"
    );

    std::env::set_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE", "1");
    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let err = compile_function_osr(&proto).expect_err(
        "standalone constructor return still lacks straight-line publication transport",
    );
    assert!(
        !err.contains("arg0 must be object"),
        "straight-line publication probe should carry buffer property as object arg0: {err}"
    );
    assert!(
        err.contains("object-domain return requires value-return transport"),
        "unexpected post-arg0 compile error: {err}"
    );

    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_STRAIGHT_LINE_PUBLICATION_PROBE"),
    }
}

#[test]
fn indexed_publication_preserves_stable_constructed_object_return_origin() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(0)),
        (6, ParsedOp::LoadLocal(4)),
        (9, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::StableConstructor1ObjRet { ctor_slot: 4 }),
        (14, ParsedOp::SetIndexOnObject),
        (15, ParsedOp::Return),
        (16, ParsedOp::ReturnUndef),
    ];
    assert!(
        matches!(
            simulate_block_stack(&parsed[..6]).and_then(|stack| stack.last().copied()),
            Some(Origin::StableConstructedObject)
        ),
        "indexed publication should preserve stable constructed object origin, got {:?}",
        simulate_block_stack(&parsed[..6])
    );
    assert!(
        object_or_undefined_entry_return_candidate(&parsed, &MixedDomainSlots::default()),
        "indexed publication should preserve the constructed object as the returned value"
    );
}

#[test]
fn array_isarray_static_global_marks_value_arg_object_domain() {
    let mut constants = ConstantsPool::new();
    let array_idx = constants.intern(Constant::String("Array".to_string()));
    let is_array_idx = constants.intern(Constant::String("isArray".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, array_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, is_array_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("Array.isArray(arg) should enter the parsed host-global alphabet");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::ArrayIsArrayStatic)),
        "expected ArrayIsArrayStatic op in {parsed:?}"
    );
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.object_slots.contains(&0),
        "Array.isArray argument local should be object-domain, got {slots:?} for {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    compile_function_osr(&proto)
        .expect("Array.isArray(arg) should compile once the argument slot is object-domain");
}

#[test]
fn array_with_holes_shape_admits_object_or_undefined_return_transport() {
    let mut constants = ConstantsPool::new();
    let array_idx = constants.intern(Constant::String("Array".to_string()));
    let is_array_idx = constants.intern(Constant::String("isArray".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, array_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, is_array_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("_arrayWithHoles shape should enter the parsed host-global alphabet");
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
        slots.object_slots.contains(&0),
        "_arrayWithHoles array argument should be object-domain, got {slots:?} for {parsed:?}"
    );

    assert!(
        object_or_undefined_entry_return_candidate(&parsed, &slots),
        "_arrayWithHoles should classify as an object-or-undefined return candidate"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    let jit = compile_function_osr(&proto)
        .expect("object-or-undefined helper return transport should compile");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled helper should carry object-or-undefined return metadata"
    );
}

#[test]
fn captured_upvalue_call0_tail_return_admits_object_or_undefined_transport() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("captured call0 tail return should enter the parsed call alphabet");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CapturedUpvalueCall0ObjRet { .. })),
        "expected captured call0 object-return op in {parsed:?}"
    );
    assert!(
        object_or_undefined_entry_return_candidate(&parsed, &MixedDomainSlots::default()),
        "captured call0 object tail return plus undefined should classify as object-or-undefined"
    );

    let mut proto = osr_proto_with_locals(bc, 0);
    proto.constants = constants;
    let jit = compile_function_osr(&proto)
        .expect("captured call0 object-or-undefined transport should compile");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled helper should carry object-or-undefined return metadata"
    );
}

#[test]
fn direct_tailcall_entry_return_carries_transport_metadata() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::TailCall);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(1);
    let locals = vec![
        LocalDescriptor {
            name: "node".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "<entry.upvalue.0.skipOuterExpressions>".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &ConstantsPool::new(),
        &locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable direct TailCall helper should parse");
    assert!(
        direct_call_entry_return_candidate(&parsed),
        "stable direct TailCall return should be an entry transport candidate, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "skipOuterExpressions".to_string(),
        is_fn_self_name: false,
    });

    let unlicensed = compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 1,
            callee_payload: 6636,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 1,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
        &[],
        &[],
        &[],
    );
    let err = unlicensed.expect_err(
        "direct TailCall return with no callee return fact must refuse the transport ABI",
    );
    assert!(
        err.contains("direct-call return domain unlicensed"),
        "refusal must name the missing license, got: {err}"
    );
    let jit = compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 1,
            callee_payload: 6636,
            object_return_nonnull_guard_factory: true,
            object_arg_param_mask: 1,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
        &[],
        &[],
        &[],
    )
    .expect("stable direct TailCall helper with an object-return fact should compile");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled helper should carry transport metadata"
    );
}

#[test]
fn zero_arg_direct_tailcall_entry_return_carries_transport_metadata() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::TailCall);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::PushUndef);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(1);
    let locals = vec![
        LocalDescriptor {
            name: "arg0".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "<entry.upvalue.0.parseTokenNode>".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &ConstantsPool::new(),
        &locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable zero-arg direct TailCall helper should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallDirect { arity: 0, .. })),
        "stable zero-arg direct TailCall should parse as a direct call, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.locals = locals;
    proto.params = 1;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "parseTokenNode".to_string(),
        is_fn_self_name: false,
    });
    let jit = compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 1,
            callee_payload: 6637,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
        &[],
        &[],
        &[],
    )
    .expect("stable zero-arg direct TailCall helper should compile");
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled zero-arg helper should carry object-or-undefined transport metadata"
    );
}

#[test]
fn value_jump_to_return_rewrite_clones_live_return_edge() {
    let mut parsed = vec![
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::Jump(43)),
        (28, ParsedOp::NewObjectLiteral { capacity: 1 }),
        (31, ParsedOp::Return),
        (43, ParsedOp::Return),
    ];

    rewrite_value_jump_to_return(&mut parsed);

    assert!(
        matches!(parsed[1].1, ParsedOp::Return),
        "jump to shared Return with one live value should rewrite to direct Return: {parsed:?}"
    );
}

#[test]
fn fresh_object_stored_local_return_admits_object_transport() {
    let parsed = vec![
        (0, ParsedOp::NewObjectLiteral { capacity: 0 }),
        (1, ParsedOp::Dup),
        (2, ParsedOp::StoreLocal(4)),
        (5, ParsedOp::Pop),
        (6, ParsedOp::LoadLocal(4)),
        (9, ParsedOp::Return),
    ];
    let slots = MixedDomainSlots::default();

    assert!(
        object_entry_return_candidate(&parsed, &slots),
        "fresh object stored through a local should preserve object-return transport"
    );
}

#[test]
fn fresh_object_double_publication_marks_second_local_object_domain() {
    let parsed = vec![
        (0, ParsedOp::NewObjectLiteral { capacity: 0 }),
        (1, ParsedOp::Dup),
        (2, ParsedOp::StoreLocal(5)),
        (5, ParsedOp::InitLocal(4)),
        (8, ParsedOp::LoadLocal(4)),
        (11, ParsedOp::LoadLocal(0)),
        (14, ParsedOp::SetPropOnObject(66)),
        (17, ParsedOp::Pop),
        (18, ParsedOp::LoadLocal(4)),
        (21, ParsedOp::Return),
        (22, ParsedOp::ReturnUndef),
    ];
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(fresh_object_factory_mixed_domain_admission_allowed(
        &parsed, &slots
    ));
    assert!(
        slots.object_slots.contains(&4),
        "second fresh-object publication should be ObjectBits: {slots:?}"
    );
}

#[test]
fn fresh_object_static_init_factory_admits_object_transport() {
    std::env::remove_var("CRUFT_LEJIT_FRESH_OBJECT_STATIC_INIT_RETURN_PROBE");
    let parsed = vec![
        (0, ParsedOp::NewObjectLiteral { capacity: 1 }),
        (1, ParsedOp::Dup),
        (2, ParsedOp::StoreLocal(1)),
        (5, ParsedOp::LoadLocal(0)),
        (
            8,
            ParsedOp::InitPropStaticObject {
                prop_idx: 64,
                slot: 0,
                receiver_home_slot: Some(1),
            },
        ),
        (11, ParsedOp::LoadLocal(1)),
        (14, ParsedOp::Return),
        (15, ParsedOp::ReturnUndef),
    ];
    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(
        fresh_object_factory_mixed_domain_admission_allowed(&parsed, &slots),
        "static InitProp fresh-object factories should publish object return transport"
    );
    std::env::remove_var("CRUFT_LEJIT_FRESH_OBJECT_STATIC_INIT_RETURN_PROBE");
}

#[test]
fn fresh_object_static_init_factory_respects_policy_disable() {
    std::env::set_var("CRUFT_LEJIT_FRESH_OBJECT_STATIC_INIT_RETURN_PROBE", "0");
    let parsed = vec![
        (0, ParsedOp::NewObjectLiteral { capacity: 1 }),
        (1, ParsedOp::Dup),
        (2, ParsedOp::StoreLocal(1)),
        (5, ParsedOp::LoadLocal(0)),
        (
            8,
            ParsedOp::InitPropStaticObject {
                prop_idx: 64,
                slot: 0,
                receiver_home_slot: Some(1),
            },
        ),
        (11, ParsedOp::LoadLocal(1)),
        (14, ParsedOp::Return),
        (15, ParsedOp::ReturnUndef),
    ];
    let slots = mixed_domain_slots(&parsed, &[]);

    assert!(
        !fresh_object_factory_mixed_domain_admission_allowed(&parsed, &slots),
        "static InitProp fresh-object admission should retain the Tier-F rollback switch"
    );
    std::env::remove_var("CRUFT_LEJIT_FRESH_OBJECT_STATIC_INIT_RETURN_PROBE");
}

#[test]
fn interop_require_default_shape_admits_object_only_return_transport() {
    let default_idx = 65;
    let es_module_idx = 64;
    let mut parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalseKeep(28)),
        (8, ParsedOp::Pop),
        (9, ParsedOp::LoadLocal(0)),
        (12, ParsedOp::GetPropOnObject(es_module_idx)),
        (15, ParsedOp::JumpIfFalse(28)),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::Jump(43)),
        (28, ParsedOp::NewObjectLiteral { capacity: 1 }),
        (31, ParsedOp::Dup),
        (32, ParsedOp::StoreLocal(2)),
        (35, ParsedOp::LoadLocal(0)),
        (
            38,
            ParsedOp::InitPropStaticObject {
                prop_idx: default_idx,
                slot: 0,
                receiver_home_slot: None,
            },
        ),
        (43, ParsedOp::Return),
    ];

    rewrite_value_jump_to_return(&mut parsed);
    rewrite_getprop_truthy_branch_domain(&mut parsed);
    assert!(
        matches!(parsed[7].1, ParsedOp::Return),
        "_interopRequireDefault true arm should no longer need a cross-block value Jump"
    );
    assert!(
        matches!(parsed[4].1, ParsedOp::GetPropTruthyOnObject(idx) if idx == es_module_idx),
        "_interopRequireDefault __esModule branch read should use the truthiness GetProp lane: {parsed:?}"
    );

    let mut slots = mixed_domain_slots(&parsed, &[]);
    for slot in interop_require_default_value_return_object_slots(&parsed) {
        push_unique_sorted(&mut slots.object_slots, slot);
    }
    assert!(
        slots.object_slots.contains(&0),
        "_interopRequireDefault value arm should classify argument slot object-domain: {slots:?}"
    );
    assert!(
        object_entry_return_candidate(&parsed, &slots),
        "_interopRequireDefault should be an object-only entry-return candidate"
    );
}

#[test]
fn interop_require_default_encoded_entry_compiles_object_transport() {
    let mut constants = ConstantsPool::new();
    let es_module_idx = constants.intern(Constant::String("__esModule".to_string()));
    let default_idx = constants.intern(Constant::String("default".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::JumpIfFalseKeep);
    encode_i32(&mut bc, 20);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, es_module_idx);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 15);
    encode_op(&mut bc, Op::NewObjectWithCapacity);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitPropStaticSlot);
    encode_u16(&mut bc, default_idx);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut proto = empty_proto(bc, 1);
    proto.display_name = "_interopRequireDefault".to_string();
    proto.constants = constants;
    proto.locals.push(LocalDescriptor {
        name: "arguments".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });
    proto.locals.push(LocalDescriptor {
        name: "<object$2.home>".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    });

    let jit = compile_function(&proto)
        .expect("encoded _interopRequireDefault should compile object transport");
    assert!(jit.mixed_domain_osr);
    assert!(
        jit.entry_object_or_undefined_return,
        "compiled helper should publish object return transport metadata"
    );
}
