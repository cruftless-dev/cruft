use super::*;

#[test]
fn ic_resolved_indexof_one_arg_uses_optional_arg_host_numret_lane() {
    let mut constants = ConstantsPool::new();
    let scope_idx = constants.intern(Constant::String("scope".to_string()));
    let index_of_idx = constants.intern(Constant::String("indexOf".to_string()));
    let locals = vec![LocalDescriptor {
        name: "needle".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, scope_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, index_of_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("one-arg indexOf with adjacent IC resolve should parse through optional-arg lane");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::HostNativeMethod1NumRet { prop_idx } if *prop_idx == index_of_idx)
        }),
        "expected optional-arg indexOf HostNativeMethod1NumRet, got {parsed:?}"
    );
}

#[test]
fn entry_this_alias_object_method1_string_result_feeds_concat() {
    let mut constants = ConstantsPool::new();
    let read_idx = constants.intern(Constant::String("readEscapedChar".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "out".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "this$1".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, read_idx);
    encode_op(&mut bc, Op::PushFalse);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("entry-this alias method string result should parse");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::CallObjectMethod1MixedString { prop_idx }
                    if *prop_idx == read_idx
            )
        }),
        "expected generic object method1 string-result lane, got {parsed:?}"
    );
}

#[test]
fn entry_this_method4_consumed_result_parses_as_mixed_objret() {
    let mut constants = ConstantsPool::new();
    let create_idx = constants.intern(Constant::String("create".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "parent".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "container".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "key".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "listKey".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, create_idx);
    for slot in 0..4 {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, slot);
    }
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 4);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("consumed this.method(a,b,c,d) should use the method4 object-return ABI");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::CallObjectMethod4MixedObjRet { prop_idx } if *prop_idx == create_idx)
        }),
        "expected method4 object-return ABI, got {parsed:?}"
    );
}

#[test]
fn entry_this_raise_method2_ignored_result_uses_status_void_abi() {
    let mut constants = ConstantsPool::new();
    let raise_idx = constants.intern(Constant::String("raise".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "start".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "message".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, raise_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("this.raise(start, message) should use the status-returning method2 void ABI");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::CallObjectMethod2MixedVoid { prop_idx } if *prop_idx == raise_idx)
        }),
        "expected narrow raise method2 status ABI, got {parsed:?}"
    );
}

#[test]
fn entry_this_raise_recoverable_method2_ignored_result_uses_status_void_abi() {
    let mut constants = ConstantsPool::new();
    let raise_idx = constants.intern(Constant::String("raiseRecoverable".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "start".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "message".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, raise_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("this.raiseRecoverable(start, message) should use method2 void status ABI");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::CallObjectMethod2MixedVoid { prop_idx } if *prop_idx == raise_idx)
        }),
        "expected narrow raiseRecoverable method2 status ABI, got {parsed:?}"
    );
}

#[test]
fn entry_this_arbitrary_method2_ignored_result_stays_refused() {
    let mut constants = ConstantsPool::new();
    let other_idx = constants.intern(Constant::String("other".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "start".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "message".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, other_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::Return);

    let err = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect_err("generic this-object method2 void calls must remain refused");
    assert!(
        err.contains("this-object method 'other' arity 2 reached method-call lowering gate"),
        "unexpected refusal: {err}"
    );
}

#[test]
fn entry_this_method2_consumed_result_parses_as_mixed_objret() {
    let mut constants = ConstantsPool::new();
    let parse_idx = constants.intern(Constant::String("parseMaybeAssign".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "noIn".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "refDestructuringErrors".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, parse_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("consumed this.method(a,b) should use the method2 object-return ABI");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::CallObjectMethod2MixedObjRet { prop_idx } if *prop_idx == parse_idx)
        }),
        "expected method2 object-return ABI, got {parsed:?}"
    );
}

#[test]
fn entry_this_method3_consumed_result_parses_as_mixed_objret() {
    let mut constants = ConstantsPool::new();
    let parse_idx = constants.intern(Constant::String("parseSubscripts".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "base".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "startPos".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "noCalls".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, parse_idx);
    for slot in 0..3 {
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, slot);
    }
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("consumed this.method(a,b,c) should use the method3 object-return ABI");
    assert!(
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::CallObjectMethod3MixedObjRet { prop_idx } if *prop_idx == parse_idx)
        }),
        "expected method3 object-return ABI, got {parsed:?}"
    );
}

#[test]
fn object_property_indexed_result_store_parses_as_object_local() {
    let mut constants = ConstantsPool::new();
    let buffers_idx = constants.intern(Constant::String("_buffers".to_string()));
    let buffer_idx = constants.intern(Constant::String("buffer".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffers_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this object-property indexed result should admit object local store");
    assert_eq!(parsed.len(), 8, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::PushThis)));
    assert!(matches!(
        parsed[1],
        (1, ParsedOp::GetPropOnObject(idx)) if idx == buffers_idx
    ));
    assert!(matches!(parsed[2], (4, ParsedOp::PushI32(0))));
    assert!(matches!(parsed[3], (9, ParsedOp::GetIndexOnObject)));
    assert!(matches!(parsed[4], (10, ParsedOp::InitLocal(4))));
    assert!(matches!(parsed[5], (13, ParsedOp::LoadLocal(4))));
    assert!(matches!(parsed[6], (16, ParsedOp::GetPropOnObject(idx)) if idx == buffer_idx));
    assert!(matches!(parsed[7], (19, ParsedOp::Return)));

    assert_eq!(object_index_read_result_sites(&parsed), vec![(9, 4)]);
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(slots.object_slots.contains(&4));
}

#[test]
fn indexed_object_result_can_feed_second_index_read() {
    let constants = ConstantsPool::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("indexed object result should feed a second indexed read");
    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(4))));
    assert!(matches!(parsed[1], (3, ParsedOp::LoadLocal(3))));
    assert!(matches!(parsed[2], (6, ParsedOp::GetIndexOnObject)));
    assert!(matches!(parsed[3], (7, ParsedOp::PushI32(0))));
    assert!(matches!(parsed[4], (12, ParsedOp::GetIndexOnObject)));
    assert!(matches!(parsed[5], (13, ParsedOp::Return)));
}

#[test]
fn object_property_result_can_feed_chained_getprop() {
    let mut constants = ConstantsPool::new();
    let options_idx = constants.intern(Constant::String("options".to_string()));
    let locations_idx = constants.intern(Constant::String("locations".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, options_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, locations_idx);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 21);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("object-property receiver should feed chained getprop");
    assert_eq!(parsed.len(), 7, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(parsed[1], (3, ParsedOp::GetPropOnObject(idx)) if idx == options_idx));
    assert!(matches!(parsed[2], (6, ParsedOp::GetPropOnObject(idx)) if idx == locations_idx));
    assert!(matches!(parsed[3], (9, ParsedOp::JumpIfFalse(_))));
    assert!(matches!(parsed[4], (14, ParsedOp::LoadLocal(0))));
    assert!(matches!(parsed[5], (17, ParsedOp::Return)));
    assert!(matches!(parsed[6], (18, ParsedOp::ReturnUndef)));
}

#[test]
fn object_property_shift_call_parses_as_object_return_method() {
    let mut constants = ConstantsPool::new();
    let buffers_idx = constants.intern(Constant::String("_buffers".to_string()));
    let shift_idx = constants.intern(Constant::String("shift".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, buffers_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, shift_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &[]))
        .expect("entry-this object-property shift should admit object-return method call");
    assert_eq!(parsed.len(), 5, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::PushThis)));
    assert!(matches!(
        parsed[1],
        (1, ParsedOp::GetPropOnObject(idx)) if idx == buffers_idx
    ));
    assert!(matches!(
        parsed[2],
        (4, ParsedOp::StableHelperObjectPropArg { prop_idx }) if prop_idx == shift_idx
    ));
    assert!(
        matches!(parsed[3], (7, ParsedOp::CallObjectMethod0ObjRet { prop_idx }) if prop_idx == shift_idx)
    );
    assert!(matches!(parsed[4], (9, ParsedOp::Return)));
}

#[test]
fn object_property_iterator_call_parses_as_object_return_method() {
    let mut constants = ConstantsPool::new();
    let iterator_idx = constants.intern(Constant::String("@@iterator".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, iterator_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("@@iterator bootstrap should admit object-return method call");
    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(parsed[1], (3, ParsedOp::Dup)));
    assert!(matches!(parsed[2], (4, ParsedOp::DeadMethodPlaceholder)));
    assert!(
        matches!(parsed[3], (7, ParsedOp::CallObjectMethod0ObjRet { prop_idx }) if prop_idx == iterator_idx)
    );
    assert!(matches!(parsed[4], (9, ParsedOp::StoreLocal(1))));
    assert!(matches!(parsed[5], (12, ParsedOp::Return)));
}

#[test]
fn object_property_next_call_parses_as_object_return_method() {
    let mut constants = ConstantsPool::new();
    let next_idx = constants.intern(Constant::String("next".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, next_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("iterator next call should admit object-return method call");
    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(parsed[1], (3, ParsedOp::Dup)));
    assert!(matches!(parsed[2], (4, ParsedOp::DeadMethodPlaceholder)));
    assert!(matches!(
        parsed[3],
        (7, ParsedOp::CallObjectMethod0ObjRet { prop_idx }) if prop_idx == next_idx
    ));
    assert!(matches!(parsed[4], (9, ParsedOp::StoreLocal(1))));
    assert!(matches!(parsed[5], (12, ParsedOp::Return)));
}

#[test]
fn object_property_method0_numret_elides_dead_method_lookup() {
    let mut constants = ConstantsPool::new();
    let method_idx = constants.intern(Constant::String("fullCharCodeAtPos".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, method_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &[])
        .expect("zero-arg object numeric method should elide dead method lookup");
    assert_eq!(parsed.len(), 6, "unexpected parse: {parsed:?}");
    assert!(matches!(parsed[0], (0, ParsedOp::LoadLocal(0))));
    assert!(matches!(parsed[1], (3, ParsedOp::Dup)));
    assert!(matches!(parsed[2], (4, ParsedOp::DeadMethodPlaceholder)));
    assert!(
        matches!(parsed[3], (7, ParsedOp::CallObjectMethod0NumRet { prop_idx }) if prop_idx == method_idx)
    );
    assert!(matches!(parsed[4], (9, ParsedOp::StoreLocal(1))));
    assert!(matches!(parsed[5], (12, ParsedOp::Return)));
}

#[test]
fn getprop_numeric_flow_scan_stops_at_iterator_object_boundary() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(3)),
        (6, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 3 }),
        (
            8,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 9,
            },
        ),
        (9, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::LoadLocal(2)),
        (15, ParsedOp::Add),
        (16, ParsedOp::Return),
    ];

    assert!(
        !getprop_result_flows_to_numeric_use(&parsed, 1),
        "object-valued iterator method getprop must not route to numeric helper because later arithmetic exists nearby"
    );
}

#[test]
fn getprop_numeric_flow_scan_stops_at_stored_iterator_fastnext_boundary() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(3)),
        (6, ParsedOp::StoreLocal(28)),
        (
            9,
            ParsedOp::ForOfFastNext {
                iter_slot: 27,
                bind_slot: 29,
                done_target: 120,
                next_iter_target: 12,
            },
        ),
        (12, ParsedOp::LoadLocal(29)),
        (15, ParsedOp::GetPropOnObject(66)),
        (18, ParsedOp::LoadLocal(1)),
        (21, ParsedOp::Add),
        (22, ParsedOp::Return),
    ];

    assert!(
        !getprop_result_flows_to_numeric_use(&parsed, 1),
        "stored iterator next must not inherit numeric flow from later loop-body field arithmetic"
    );
    assert!(
        getprop_result_flows_to_stored_forof_fastnext_method(&parsed, 1),
        "stored iterator method getprop should route through the object-valued helper"
    );
}

#[test]
fn getprop_feeding_object_method_call_routes_as_object_value() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::GetPropOnObject(74)),
        (6, ParsedOp::PushI32(2)),
        (11, ParsedOp::CallObjectMethod1MixedVoid { prop_idx: 74 }),
        (13, ParsedOp::Pop),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::GetPropOnObject(66)),
        (20, ParsedOp::ToNumeric),
        (21, ParsedOp::Inc),
        (22, ParsedOp::Return),
    ];

    assert!(
        getprop_result_flows_to_object_method_call(&parsed, 1),
        "method callee property read should use the object-valued getprop helper"
    );
    assert!(
        !getprop_result_flows_to_numeric_use(&parsed, 1),
        "method callee property read must not inherit numeric flow from later receiver arithmetic"
    );
}

#[test]
fn jumpifx_residual_payload_domains_keep_void_method_status_i64() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::GetPropOnObject(74)),
        (7, ParsedOp::PushI32(2)),
        (12, ParsedOp::CallObjectMethod1MixedVoid { prop_idx: 74 }),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::JumpIfFalse(30)),
        (22, ParsedOp::ReturnUndef),
        (30, ParsedOp::ReturnUndef),
    ];

    let payloads = jumpifx_residual_block_payloads(&parsed, None);

    assert_eq!(
        payloads.get(&30),
        Some(&vec![LocalDomain::BooleanI64]),
        "status-returning void method helpers must thread an i64 residual payload, not a raw f64"
    );
}

#[test]
fn plain_jump_payload_domains_keep_void_method_status_i64() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::Dup),
        (4, ParsedOp::GetPropOnObject(71)),
        (7, ParsedOp::PushI32(2)),
        (12, ParsedOp::CallObjectMethod1MixedVoid { prop_idx: 71 }),
        (14, ParsedOp::LoadLocal(0)),
        (17, ParsedOp::Jump(30)),
        (22, ParsedOp::ReturnUndef),
        (30, ParsedOp::JumpIfFalse(40)),
        (35, ParsedOp::ReturnUndef),
        (40, ParsedOp::ReturnUndef),
    ];

    let domains = vec![LocalDomain::ObjectBits];
    let payloads = jumpifx_residual_block_payloads(&parsed, Some(&domains));

    assert_eq!(
        payloads.get(&30),
        Some(&vec![LocalDomain::BooleanI64, LocalDomain::ObjectBits]),
        "plain jump merge blocks carrying a void-helper status must allocate an i64 status param"
    );
}

#[test]
fn plain_jump_status_refines_existing_raw_payload_domain() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::JumpIfFalse(40)),
        (14, ParsedOp::ReturnUndef),
        (20, ParsedOp::LoadLocal(0)),
        (23, ParsedOp::Dup),
        (24, ParsedOp::GetPropOnObject(71)),
        (27, ParsedOp::PushI32(2)),
        (32, ParsedOp::CallObjectMethod1MixedVoid { prop_idx: 71 }),
        (34, ParsedOp::LoadLocal(1)),
        (37, ParsedOp::Jump(40)),
        (40, ParsedOp::ReturnUndef),
    ];

    let payloads = jumpifx_residual_block_payloads(&parsed, None);

    assert_eq!(
        payloads.get(&40),
        Some(&vec![LocalDomain::BooleanI64, LocalDomain::RawF64]),
        "status-helper plain jumps must refine an already discovered raw merge payload"
    );
}

#[test]
fn branch_joined_bool_method_payload_domains_keep_i64_truth_lane() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::JumpIfFalse(30)),
        (8, ParsedOp::LoadLocal(1)),
        (11, ParsedOp::Dup),
        (12, ParsedOp::GetPropOnObject(71)),
        (15, ParsedOp::PushI32(3)),
        (20, ParsedOp::CallObjectMethod1MixedBool { prop_idx: 71 }),
        (22, ParsedOp::LoadLocal(1)),
        (25, ParsedOp::Jump(50)),
        (30, ParsedOp::LoadLocal(1)),
        (33, ParsedOp::Dup),
        (34, ParsedOp::GetPropOnObject(72)),
        (37, ParsedOp::PushI32(4)),
        (42, ParsedOp::CallObjectMethod1MixedBool { prop_idx: 72 }),
        (44, ParsedOp::LoadLocal(1)),
        (47, ParsedOp::Jump(50)),
        (50, ParsedOp::JumpIfFalse(70)),
        (55, ParsedOp::ReturnUndef),
        (70, ParsedOp::ReturnUndef),
    ];

    let domains = vec![LocalDomain::ObjectBits, LocalDomain::ObjectBits];
    let payloads = jumpifx_residual_block_payloads(&parsed, Some(&domains));

    assert_eq!(
        payloads.get(&50),
        Some(&vec![LocalDomain::BooleanI64, LocalDomain::ObjectBits]),
        "branch-joined method predicate status must enter the shared truthiness block as i64"
    );
}

#[test]
fn plain_jump_payload_domains_keep_object_method_result_as_object_bits() {
    let parsed = vec![
        (8, ParsedOp::PushThis),
        (9, ParsedOp::Dup),
        (10, ParsedOp::GetPropOnObject(71)),
        (13, ParsedOp::LoadLocal(0)),
        (16, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 71 }),
        (18, ParsedOp::Jump(50)),
        (30, ParsedOp::PushThis),
        (31, ParsedOp::Dup),
        (32, ParsedOp::GetPropOnObject(72)),
        (35, ParsedOp::LoadLocal(0)),
        (38, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 72 }),
        (50, ParsedOp::JumpIfFalse(70)),
        (55, ParsedOp::ReturnUndef),
        (70, ParsedOp::ReturnUndef),
    ];

    let domain = plain_jump_single_stack_carry_domain(&parsed, 5, 50, None);

    assert_eq!(
        domain,
        Some(LocalDomain::ObjectBits),
        "object-returning method results must enter shared truthiness blocks as object/i64 lanes"
    );
}

#[test]
fn zero_arg_object_method_followed_by_pop_classifies_void() {
    let mut constants = ConstantsPool::new();
    let skip_block_comment_idx = constants.intern(Constant::String("skipBlockComment".to_string()));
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
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, skip_block_comment_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("zero-arg object method followed by Pop should parse");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod0Void { prop_idx }
                if *prop_idx == skip_block_comment_idx
        )),
        "expected void method classification instead of numeric-return method: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0NumRet { .. })),
        "ignored zero-arg method result must not classify as numret: {parsed:?}"
    );
}

#[test]
fn zero_arg_method_on_this_object_property_followed_by_pop_classifies_void() {
    let mut constants = ConstantsPool::new();
    let scope_idx = constants.intern(Constant::String("scope".to_string()));
    let init_idx = constants.intern(Constant::String("init".to_string()));
    let locals = Vec::new();
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushThis);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, scope_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, init_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let parsed = with_entry_this_object_payload_policy(|| parse_bytecode(&bc, &constants, &locals))
        .expect("ignored zero-arg method on this object property should parse");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallObjectMethod0Void { prop_idx }
                if *prop_idx == init_idx
        )),
        "expected this.<prop>.init() ignored result to use void method ABI: {parsed:?}"
    );
    assert!(
        !parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0NumRet { .. })),
        "ignored this.<prop>.init() result must not classify as numret: {parsed:?}"
    );
}
