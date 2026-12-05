use super::*;

#[test]
fn node_api_urlsearchparams_tostring_lowers_to_owned_string_after_store() {
    let mut constants = ConstantsPool::new();
    let usp_idx = constants.intern(Constant::String(
        "__nodeApiProbeURLSearchParams".to_string(),
    ));
    let to_string_idx = constants.intern(Constant::String("toString".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "__nodeApiProbeURLSearchParams".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: true,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "__urlQ".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: true,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, usp_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, to_string_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("stored URLSearchParams result should publish toString method gate");
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
            slots.object_slots.contains(&1),
            "stored URLSearchParams constructor result should mark local 1 object-domain, got {slots:?} for {parsed:?}"
        );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeObjectMethod0 {
                object_kind: crate::ic_table::HostNativeObjectKind::UrlSearchParams,
                prop_idx
            } if *prop_idx == to_string_idx
        )),
        "expected URLSearchParams.toString HostNativeObjectMethod0 gate, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals = locals;
    compile_function_osr(&proto).expect(
        "URLSearchParams.toString should lower through the host object method string bridge",
    );
}

#[test]
fn node_api_urlsearchparams_dup_store_marks_constructor_result_object_domain() {
    let mut constants = ConstantsPool::new();
    let usp_idx = constants.intern(Constant::String(
        "__nodeApiProbeURLSearchParams".to_string(),
    ));
    let to_string_idx = constants.intern(Constant::String("toString".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "__nodeApiProbeURLSearchParams".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: true,
            pure_local_no_mirror: false,
        },
        LocalDescriptor {
            name: "__urlQ".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: true,
            pure_local_no_mirror: false,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, usp_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::New);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, to_string_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("duplicated URLSearchParams result should parse");
    let slots = mixed_domain_slots(&parsed, &[]);
    assert!(
            slots.object_slots.contains(&1),
            "duplicated stored URLSearchParams constructor result should mark local 1 object-domain, got {slots:?} for {parsed:?}"
        );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals = locals;
    compile_function_osr(&proto).expect(
        "duplicated URLSearchParams constructor result should compile through owned string length",
    );
}
