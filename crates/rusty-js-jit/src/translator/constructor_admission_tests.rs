use super::*;

#[test]
fn node_api_script_alias_new_names_constructor_gate() {
    let mut constants = ConstantsPool::new();
    let usp_idx = constants.intern(Constant::String(
        "__nodeApiProbeURLSearchParams".to_string(),
    ));
    let query_idx = constants.intern(Constant::String("a=1&b=2&c=3".to_string()));
    let locals = vec![LocalDescriptor {
        name: "__nodeApiProbeURLSearchParams".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, usp_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, query_idx);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("URLSearchParams host-native constructor should enter the parsed alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeConstructor1ObjRet { ctor_slot: 0, .. }
        )),
        "expected HostNativeConstructor1ObjRet for URLSearchParams alias, got {parsed:?}"
    );
}

#[test]
fn buffer_three_arg_constructor_enters_host_native_object_alphabet() {
    let mut constants = ConstantsPool::new();
    let buffer_idx = constants.intern(Constant::String("Buffer".to_string()));
    let locals = vec![LocalDescriptor {
        name: "source_buffer".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, buffer_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Buffer(object, number, number) constructor should enter the parsed alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet { ctor_slot: 0, .. }
        )),
        "expected HostNativeConstructor3ObjNumNumObjRet for Buffer arity-3, got {parsed:?}"
    );
}

#[test]
fn uint8array_three_arg_constructor_enters_host_native_object_alphabet() {
    let mut constants = ConstantsPool::new();
    let uint8array_idx = constants.intern(Constant::String("Uint8Array".to_string()));
    let locals = vec![LocalDescriptor {
        name: "source_buffer".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, uint8array_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("Uint8Array(object, number, number) constructor should enter the parsed alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet {
                ctor_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Uint8Array,
            }
        )),
        "expected HostNativeConstructor3ObjNumNumObjRet for Uint8Array arity-3, got {parsed:?}"
    );
}

#[test]
fn stable_zero_arg_constructor_local_enters_object_alphabet() {
    let constants = ConstantsPool::new();
    let locals = vec![LocalDescriptor {
        name: "SourceLocation".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);
    let stable_slots = std::collections::HashSet::from([0]);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_slots,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable zero-arg constructor local should enter the parsed alphabet");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::StableConstructor0ObjRet { ctor_slot: 0 })),
        "expected StableConstructor0ObjRet, got {parsed:?}"
    );
}

#[test]
fn stable_three_arg_constructor_local_enters_object_num_num_alphabet() {
    let constants = ConstantsPool::new();
    let locals = vec![
        LocalDescriptor {
            name: "Node".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "parser".to_string(),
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
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 3);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);
    let stable_slots = std::collections::HashSet::from([0]);

    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_slots,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable three-arg constructor local should enter the parsed alphabet");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::StableConstructor3ObjNumNumObjRet { ctor_slot: 0 }
        )),
        "expected StableConstructor3ObjNumNumObjRet, got {parsed:?}"
    );
}

#[test]
fn stable_three_arg_constructor_refuses_property_read_trailing_arg_without_domain_proof() {
    let mut constants = ConstantsPool::new();
    constants.intern(Constant::String("endLoc".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "Node".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "parser".to_string(),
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
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::GetPropOnObject);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 3);
    encode_op(&mut bc, Op::Return);
    let stable_slots = std::collections::HashSet::from([0]);

    let err = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_slots,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect_err("property-read trailing arg needs a proven constructor domain");

    assert!(
        err.contains("property-read trailing argument with unproved numeric domain"),
        "{err}"
    );
}
