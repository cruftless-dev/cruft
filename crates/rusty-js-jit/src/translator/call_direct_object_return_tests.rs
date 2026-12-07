use super::test_fixtures::empty_proto;
use super::*;
use rusty_js_bytecode::compiler::LocalDescriptor;
use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, encode_u8};

#[test]
fn call_direct1_object_return_marks_stack_fed_method_receiver() {
    let push_idx = crate::ic_table::lookup_by_key("push").expect("push IC entry");
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::LoadLocal(1)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (13, ParsedOp::IcMethodResolve(push_idx)),
        (14, ParsedOp::IcMethodCall(push_idx)),
        (15, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        direct_call1_object_return_sites(&parsed),
        vec![(12, 0, u16::MAX)]
    );
}

#[test]
fn call_direct1_object_return_marks_stack_fed_direct_call_arg() {
    let locals = vec![
        LocalDescriptor {
            name: "genericConsumer".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "genericProducer".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "arg".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::LoadLocal(2)),
        (
            13,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 1,
            },
        ),
        (
            14,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (15, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        direct_call1_object_return_sites(&parsed),
        vec![(13, 1, u16::MAX)]
    );
    assert_eq!(
        direct_call1_stack_fed_direct_call_object_return_sites(&parsed, &locals),
        vec![(13, 1, 0)]
    );
}

#[test]
fn call_direct1_object_return_marks_direct_return_value() {
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::LoadLocal(1)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (13, ParsedOp::Return),
    ];

    assert_eq!(
        direct_call1_object_return_sites(&parsed),
        vec![(12, 0, u16::MAX)]
    );
}

#[test]
fn stack_fed_call_direct1_object_return_probe_reaches_lowering() {
    std::env::remove_var("CRUFT_LEJIT_STACK_FED_CALL1_OBJECT_RETURN_EXECUTE_PROBE");

    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Call);
    bc.push(1);
    encode_op(&mut bc, Op::Call);
    bc.push(1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let mut proto = empty_proto(bc, 3);
    proto.locals[0].name = "check".to_string();
    proto.locals[1].name = "makeTree".to_string();
    proto.locals[2].name = "depth".to_string();

    let parsed = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect("stack-fed call-direct object-return shape should parse");
    assert_eq!(
        direct_call1_stack_fed_direct_call_object_return_sites(&parsed, &proto.locals),
        vec![(9, 1, 0)]
    );
    let default_err = compile_function_inner(&proto, true, false, true)
        .expect_err("default mouth gate must keep the stack-fed object-return shape refused");
    assert!(
        default_err.contains("stack-fed direct CallDirect1 object-return"),
        "unexpected default refusal: {default_err}"
    );

    std::env::set_var(
        "CRUFT_LEJIT_STACK_FED_CALL1_OBJECT_RETURN_EXECUTE_PROBE",
        "1",
    );
    let probe_result = compile_function_inner(&proto, true, false, true);
    std::env::remove_var("CRUFT_LEJIT_STACK_FED_CALL1_OBJECT_RETURN_EXECUTE_PROBE");
    match probe_result {
        Ok(_) => {}
        Err(err) => panic!(
            "object-return execute probe should publish consumer object domain and reach lowering: {err}"
        ),
    }
}

#[test]
fn scanner_codeunit_predicate_chain_is_not_generic_object_return_recursion() {
    let locals = vec![
        LocalDescriptor {
            name: "<entry.object-upvalue.12.isWhiteSpaceSingleLine>".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "<entry.object-upvalue.11.charCodeUnchecked>".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "pos".to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    let parsed = vec![
        (10, ParsedOp::LoadLocal(0)),
        (11, ParsedOp::LoadLocal(1)),
        (12, ParsedOp::LoadLocal(2)),
        (
            13,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 1,
            },
        ),
        (
            14,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0,
            },
        ),
        (15, ParsedOp::ReturnUndef),
    ];

    assert_eq!(
        scanner_codeunit_predicate_chain_sites(&parsed, &locals),
        vec![(13, 1, 0)]
    );
    assert!(direct_call1_stack_fed_direct_call_object_return_sites(&parsed, &locals).is_empty());
}

#[test]
fn direct_call3_tail_return_classifies_object_return_site() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(0)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::LoadLocal(2)),
        (9, ParsedOp::LoadLocal(3)),
        (
            12,
            ParsedOp::CallDirect {
                arity: 3,
                callee_slot: 0,
            },
        ),
        (15, ParsedOp::Return),
    ];

    assert_eq!(
        direct_call3_object_return_sites(&parsed),
        vec![(12, 0, u16::MAX)]
    );
}

#[test]
fn binary_trees_generic_call_producer_consumer_requires_call_fact_admission() {
    let direct_shape = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(1)),
        (
            6,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 3,
            },
        ),
        (9, ParsedOp::StoreLocal(4)),
        (12, ParsedOp::LoadLocal(5)),
        (15, ParsedOp::LoadLocal(4)),
        (
            18,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 5,
            },
        ),
        (21, ParsedOp::StoreLocal(6)),
    ];
    assert_eq!(
        direct_call1_object_return_sites(&direct_shape),
        vec![(6, 3, 4), (18, 5, 6)]
    );

    let generic_shape_without_direct_call_fact = vec![
        (0, ParsedOp::LoadLocal(3)),
        (3, ParsedOp::LoadLocal(1)),
        (6, ParsedOp::StoreLocal(4)),
        (9, ParsedOp::LoadLocal(5)),
        (12, ParsedOp::LoadLocal(4)),
        (15, ParsedOp::StoreLocal(6)),
    ];
    assert!(direct_call1_object_return_sites(&generic_shape_without_direct_call_fact).is_empty());
    assert!(direct_call2_object_return_sites(&generic_shape_without_direct_call_fact).is_empty());
}

#[test]
fn numeric_direct_call2_leaf_excludes_object_return_site_classification() {
    let parsed = vec![
        (0, ParsedOp::LoadLocal(9)),
        (3, ParsedOp::LoadLocal(2)),
        (6, ParsedOp::LoadLocal(4)),
        (
            9,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 9,
            },
        ),
        (12, ParsedOp::StoreLocal(3)),
    ];
    let raw_object_return_pcs: std::collections::HashSet<usize> =
        direct_call2_object_return_sites(&parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .collect();
    let numeric_leaf_callees = numeric_direct_call2_leaf_callee_slots(&[DirectCallLeafSpec {
        callee_slot: 9,
        leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
    }]);
    let admitted_object_return_pcs: std::collections::HashSet<usize> =
        direct_call2_object_return_sites(&parsed)
            .into_iter()
            .filter(|(_, callee_slot, _)| !numeric_leaf_callees.contains(callee_slot))
            .map(|(pc, _, _)| pc)
            .collect();

    assert!(raw_object_return_pcs.contains(&9));
    assert!(
        admitted_object_return_pcs.is_empty(),
        "numeric arity-2 direct leafs store NumberF64, not object payloads"
    );
}

#[test]
fn binary_trees_stable_preload_admits_call_direct_object_return_chain() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 5);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 6);
    encode_op(&mut bc, Op::Return);

    let mut locals = Vec::new();
    for name in [
        "node", "unused1", "unused2", "makeTree", "tree", "check", "checked",
    ] {
        locals.push(LocalDescriptor {
            name: name.to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        });
    }
    let mut proto = osr_proto_with_locals(bc, locals.len() as u16);
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "makeTree".to_string(),
        is_fn_self_name: false,
    });
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "check".to_string(),
        is_fn_self_name: false,
    });

    let stable_callees = std::collections::HashSet::from([3, 5]);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &stable_callees,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable binary-trees callees should parse as direct calls");

    assert!(matches!(
        parsed[0].1,
        ParsedOp::StableCalleePreload {
            upvalue_slot: 0,
            local_slot: 3
        }
    ));
    assert!(parsed.iter().any(|(_, op)| matches!(
        op,
        ParsedOp::StableCalleePreload {
            upvalue_slot: 1,
            local_slot: 5
        }
    )));
    assert_eq!(
        direct_call1_object_return_sites(&parsed),
        vec![(12, 3, 4), (29, 5, 6)]
    );
}
