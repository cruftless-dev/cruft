use super::*;

#[test]
fn node_api_buffer_write_u32be_rewrite_reaches_lowering_gate() {
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let locals = vec![LocalDescriptor {
        name: "__nodeApiProbeBufferInstance".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 42);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("rewritten Buffer.writeUInt32BE method shape should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32BE")),
        "expected writeUInt32BE IcMethodCall, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_inner_with_facts(
        &proto,
        true,
        false,
        true,
        &[],
        &[],
        &[TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 4,
        }],
        &[],
    )
    .expect("Buffer.writeUInt32BE should lower through the guarded runtime bridge");
}

#[test]
fn regexp_test_interpreter_cached_ihi_reaches_jit_ic_bridge() {
    let constants = ConstantsPool::new();
    let locals = vec![LocalDescriptor {
        name: "re".to_string(),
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
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("cached RegExp.test IHI should bridge to the JIT IC table");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::IcMethodCall(idx)
                if crate::ic_table::IC_TABLE[*idx as usize].key == "test"
        )),
        "expected RegExp.test IcMethodCall, got {parsed:?}"
    );
}

#[test]
fn string_charcode_interpreter_cached_ihi_reaches_jit_ic_bridge_without_resolve() {
    let constants = ConstantsPool::new();
    let locals = vec![LocalDescriptor {
        name: "source".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    }];
    let char_idx = crate::ic_table::lookup_by_key("charCodeAt").expect("charCodeAt IC entry");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 5);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("cached String.charCodeAt IHI should bridge to the JIT IC table");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx) if *idx == char_idx)),
        "expected charCodeAt IcMethodCall({char_idx}), got {parsed:?}"
    );
}

#[test]
fn typed_array_kind_spec_marks_buffer_receiver_object_slot_for_mdoa() {
    let write_ic = crate::ic_table::lookup_by_key("writeUInt32BE")
        .expect("writeUInt32BE should have an IC table entry");
    let parsed = vec![
        (10, ParsedOp::LoadLocal(2)),
        (12, ParsedOp::Dup),
        (13, ParsedOp::IcMethodResolve(write_ic)),
        (16, ParsedOp::PushConst(0xdead_beefu32 as f64)),
        (19, ParsedOp::PushI32(0)),
        (22, ParsedOp::IcMethodCall(write_ic)),
    ];

    let slots = mixed_domain_slots(
        &parsed,
        &[TypedArrayKindSpec {
            receiver_slot: 2,
            kind: 6,
        }],
    );

    assert!(
            slots.object_slots.contains(&2),
            "typed-array receiver facts must seed ObjectBits slots for Buffer method lowering: {slots:?}"
        );
}

#[test]
fn node_api_buffer_read_u32be_rewrite_reaches_lowering_gate() {
    let mut constants = ConstantsPool::new();
    let read_idx = constants.intern(Constant::String("readUInt32BE".to_string()));
    let locals = vec![LocalDescriptor {
        name: "__nodeApiProbeBufferInstance".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::GetIndex);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, read_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("rewritten Buffer.readUInt32BE method shape should parse");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE[*idx as usize].key == "readUInt32BE")),
        "expected readUInt32BE IcMethodCall, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_inner_with_facts(
        &proto,
        true,
        false,
        true,
        &[],
        &[],
        &[TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        }],
        &[],
    )
    .expect("Buffer.readUInt32BE should lower through the guarded runtime bridge");
}

#[test]
fn node_api_buffer_instance_upvalue_preload_admits_write_u32be_receiver() {
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 42);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut stable_host_objects = std::collections::HashMap::new();
    stable_host_objects.insert(0, crate::ic_table::HostNativeObjectKind::Buffer);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &stable_host_objects,
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured Buffer instance preload should admit writeUInt32BE method IC");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::StableHostObjectPreload {
                upvalue_slot: 0,
                local_slot: 0,
                object_kind: crate::ic_table::HostNativeObjectKind::Buffer
            }
        )),
        "expected stable Buffer object preload, got {parsed:?}"
    );
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32BE")),
        "expected writeUInt32BE IcMethodCall after host-object preload, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "b".to_string(),
        is_fn_self_name: false,
    });
    compile_function_with_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableHostObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
        }],
        &[],
    )
    .expect("captured Buffer instance should lower through writeUInt32BE bridge");
}

#[test]
fn node_api_buffer_instance_upvalue_preload_admits_write_u32le_receiver() {
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32LE".to_string()));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 42);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 2);
    encode_op(&mut bc, Op::Return);

    let mut stable_host_objects = std::collections::HashMap::new();
    stable_host_objects.insert(0, crate::ic_table::HostNativeObjectKind::Buffer);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &stable_host_objects,
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured Buffer instance preload should admit writeUInt32LE method IC");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32LE")),
        "expected writeUInt32LE IcMethodCall after host-object preload, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "b".to_string(),
        is_fn_self_name: false,
    });
    compile_function_with_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableHostObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
        }],
        &[],
    )
    .expect("captured Buffer instance should lower through writeUInt32LE bridge");
}

#[test]
fn cached_ihi_buffer_adjacent_unsigned_writes_admit_without_resolve() {
    for (key, ihi_idx, value) in [
        ("writeUInt8", 10_u8, 200_f64),
        ("writeUInt16BE", 11_u8, 0xbeef_u32 as f64),
        ("writeUInt16LE", 12_u8, 0xbeef_u32 as f64),
    ] {
        let mut constants = ConstantsPool::new();
        let write_idx = constants.intern(Constant::String(key.to_string()));
        let value_idx = constants.intern(Constant::Number(value));
        let locals = vec![LocalDescriptor {
            name: "b".to_string(),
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
        encode_op(&mut bc, Op::GetPropSkipForMethod);
        encode_u16(&mut bc, write_idx);
        encode_op(&mut bc, Op::PushConst);
        encode_u16(&mut bc, value_idx);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 0);
        encode_op(&mut bc, Op::CallMethodIcCached);
        encode_u8(&mut bc, ihi_idx);
        encode_op(&mut bc, Op::Return);

        let parsed = parse_bytecode(&bc, &constants, &locals)
            .unwrap_or_else(|err| panic!("cached Buffer.{key} should parse: {err}"));
        assert!(
            parsed
                .iter()
                .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE[*idx as usize].key == key)),
            "expected cached {key} method call, got {parsed:?}"
        );

        let mut proto = osr_proto_with_locals(bc, 1);
        proto.constants = constants;
        proto.locals[0] = locals[0].clone();
        compile_function_inner_with_facts(
            &proto,
            true,
            false,
            true,
            &[],
            &[],
            &[TypedArrayKindSpec {
                receiver_slot: 0,
                kind: 6,
            }],
            &[],
        )
        .unwrap_or_else(|err| panic!("cached Buffer.{key} should lower: {err}"));
    }
}

#[test]
fn cached_ihi_buffer_write_u32be_admits_without_resolve() {
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let deadbeef_idx = constants.intern(Constant::Number(0xdead_beefu32 as f64));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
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
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, deadbeef_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 13);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("cached Buffer.writeUInt32BE IHI site should recover JIT IC identity");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32BE")),
        "expected cached writeUInt32BE method call, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_inner_with_facts(
        &proto,
        true,
        false,
        true,
        &[],
        &[],
        &[TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        }],
        &[],
    )
    .expect("cached Buffer.writeUInt32BE IHI site should lower after IC recovery");
}

#[test]
fn cached_ihi_buffer_write_u32le_admits_without_resolve() {
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32LE".to_string()));
    let deadbeef_idx = constants.intern(Constant::Number(0xdead_beefu32 as f64));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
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
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, deadbeef_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 14);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("cached Buffer.writeUInt32LE IHI site should recover JIT IC identity");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                if crate::ic_table::IC_TABLE[*idx as usize].key == "writeUInt32LE")),
        "expected cached writeUInt32LE method call, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_inner_with_facts(
        &proto,
        true,
        false,
        true,
        &[],
        &[],
        &[TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        }],
        &[],
    )
    .expect("cached Buffer.writeUInt32LE IHI site should lower after IC recovery");
}

#[test]
fn cached_ihi_buffer_numeric_reads_admit_without_resolve() {
    for (key, ihi_idx) in [
        ("readUInt8", 20_u8),
        ("readUInt16BE", 21_u8),
        ("readUInt16LE", 22_u8),
        ("readUInt32BE", 23_u8),
        ("readUInt32LE", 24_u8),
        ("readInt32BE", 28_u8),
    ] {
        let mut constants = ConstantsPool::new();
        let read_idx = constants.intern(Constant::String(key.to_string()));
        let locals = vec![LocalDescriptor {
            name: "b".to_string(),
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
        encode_op(&mut bc, Op::GetPropSkipForMethod);
        encode_u16(&mut bc, read_idx);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 0);
        encode_op(&mut bc, Op::CallMethodIcCached);
        encode_u8(&mut bc, ihi_idx);
        encode_op(&mut bc, Op::Return);

        let parsed = parse_bytecode(&bc, &constants, &locals)
            .unwrap_or_else(|err| panic!("cached Buffer.{key} should parse: {err}"));
        assert!(
            parsed
                .iter()
                .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE[*idx as usize].key == key)),
            "expected cached {key} method call, got {parsed:?}"
        );

        let mut proto = osr_proto_with_locals(bc, 1);
        proto.constants = constants;
        proto.locals[0] = locals[0].clone();
        compile_function_inner_with_facts(
            &proto,
            true,
            false,
            true,
            &[],
            &[],
            &[TypedArrayKindSpec {
                receiver_slot: 0,
                kind: 6,
            }],
            &[],
        )
        .unwrap_or_else(|err| panic!("cached Buffer.{key} should lower: {err}"));
    }
}

#[test]
fn cached_ihi_buffer_read_u32be_admits_without_resolve() {
    let mut constants = ConstantsPool::new();
    let read_idx = constants.intern(Constant::String("readUInt32BE".to_string()));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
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
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, read_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 23);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("cached Buffer.readUInt32BE IHI site should recover JIT IC identity");
    assert!(
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::IcMethodCall(idx)
                if crate::ic_table::IC_TABLE[*idx as usize].key == "readUInt32BE")),
        "expected cached readUInt32BE method call, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_inner_with_facts(
        &proto,
        true,
        false,
        true,
        &[],
        &[],
        &[TypedArrayKindSpec {
            receiver_slot: 0,
            kind: 6,
        }],
        &[],
    )
    .expect("cached Buffer.readUInt32BE IHI site should lower after IC recovery");
}

extern "C" fn buffer_write_u32be_u32_receiver_payload_probe(
    receiver_payload: i64,
    _value: i64,
    _offset: i64,
) -> f64 {
    receiver_payload as f64
}

#[test]
fn stable_host_object_preload_defines_buffer_receiver_payload() {
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 42);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "b".to_string(),
        is_fn_self_name: false,
    });

    crate::deopt::set_active_buffer_write_u32be_u32_offset_fn(
        buffer_write_u32be_u32_receiver_payload_probe,
    );
    let compiled = compile_function_with_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableHostObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
        }],
        &[],
    )
    .expect("captured Buffer receiver should compile through writeUInt32BE bridge");
    let result = compiled.func.call0();
    crate::deopt::clear_active_buffer_write_u32be_u32_offset_fn();

    assert_eq!(result, 701.0);
}

static BUFFER_WRITE_DIRECT_TEST_PTR: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

extern "C" fn buffer_write_u32be_direct_test_data_ptr(_receiver_payload: i64) -> i64 {
    BUFFER_WRITE_DIRECT_TEST_PTR.load(std::sync::atomic::Ordering::SeqCst) as i64
}

extern "C" fn buffer_write_u32be_direct_test_len(_receiver_payload: i64) -> i64 {
    8
}

extern "C" fn buffer_write_u32be_direct_test_kind(_receiver_payload: i64) -> i64 {
    6
}

extern "C" fn buffer_write_u32be_direct_test_fallback(
    _receiver_payload: i64,
    _value: f64,
    _offset: f64,
) -> f64 {
    -99.0
}

static BUFFER_WRITE_U32BE_INTEGER_TEST_RECEIVER: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);
static BUFFER_WRITE_U32BE_INTEGER_TEST_VALUE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);
static BUFFER_WRITE_U32BE_INTEGER_TEST_OFFSET: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);

extern "C" fn buffer_write_u32be_integer_bridge_probe(
    receiver_payload: i64,
    value: i64,
    offset: i64,
) -> f64 {
    BUFFER_WRITE_U32BE_INTEGER_TEST_RECEIVER
        .store(receiver_payload, std::sync::atomic::Ordering::SeqCst);
    BUFFER_WRITE_U32BE_INTEGER_TEST_VALUE.store(value, std::sync::atomic::Ordering::SeqCst);
    BUFFER_WRITE_U32BE_INTEGER_TEST_OFFSET.store(offset, std::sync::atomic::Ordering::SeqCst);
    777.0
}

#[test]
fn buffer_write_u32be_ic_const_args_use_integer_bridge_by_default() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::remove_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_CONST_DIRECT");
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let deadbeef_idx = constants.intern(Constant::Number(0xdead_beefu32 as f64));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, deadbeef_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "b".to_string(),
        is_fn_self_name: false,
    });

    BUFFER_WRITE_U32BE_INTEGER_TEST_RECEIVER.store(0, std::sync::atomic::Ordering::SeqCst);
    BUFFER_WRITE_U32BE_INTEGER_TEST_VALUE.store(0, std::sync::atomic::Ordering::SeqCst);
    BUFFER_WRITE_U32BE_INTEGER_TEST_OFFSET.store(-1, std::sync::atomic::Ordering::SeqCst);
    crate::deopt::set_active_buffer_write_u32be_u32_offset_fn(
        buffer_write_u32be_integer_bridge_probe,
    );
    let compiled = compile_function_with_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableHostObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
        }],
        &[],
    )
    .expect("constant Buffer.writeUInt32BE should compile through integer IC bridge");
    let result = compiled.func.call0();
    crate::deopt::clear_active_buffer_write_u32be_u32_offset_fn();

    assert_eq!(result, 777.0);
    assert_eq!(
        BUFFER_WRITE_U32BE_INTEGER_TEST_RECEIVER.load(std::sync::atomic::Ordering::SeqCst),
        701
    );
    assert_eq!(
        BUFFER_WRITE_U32BE_INTEGER_TEST_VALUE.load(std::sync::atomic::Ordering::SeqCst),
        0xdead_beefu32 as i64
    );
    assert_eq!(
        BUFFER_WRITE_U32BE_INTEGER_TEST_OFFSET.load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

#[test]
fn buffer_write_u32be_const_direct_stores_without_bridge() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_CONST_DIRECT", "1");
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let deadbeef_idx = constants.intern(Constant::Number(0xdead_beefu32 as f64));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, deadbeef_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 0);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "b".to_string(),
        is_fn_self_name: false,
    });

    let mut backing = Box::new([0u8; 8]);
    BUFFER_WRITE_DIRECT_TEST_PTR.store(
        backing.as_mut_ptr() as usize,
        std::sync::atomic::Ordering::SeqCst,
    );
    crate::deopt::set_active_typed_array_data_ptr_fn(buffer_write_u32be_direct_test_data_ptr);
    crate::deopt::set_active_typed_array_len_fn(buffer_write_u32be_direct_test_len);
    crate::deopt::set_active_typed_array_kind_fn(buffer_write_u32be_direct_test_kind);
    crate::deopt::set_active_buffer_write_u32be_fn(buffer_write_u32be_direct_test_fallback);
    let compiled = compile_function_with_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableHostObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
        }],
        &[],
    )
    .expect("constant Buffer.writeUInt32BE should compile with direct byte-store fallback");
    let result = compiled.func.call0();
    crate::deopt::clear_active_buffer_write_u32be_fn();
    crate::deopt::clear_active_typed_array_data_ptr_fn();
    crate::deopt::clear_active_typed_array_len_fn();
    crate::deopt::clear_active_typed_array_kind_fn();
    BUFFER_WRITE_DIRECT_TEST_PTR.store(0, std::sync::atomic::Ordering::SeqCst);
    std::env::remove_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_CONST_DIRECT");

    assert_eq!(result, 4.0);
    assert_eq!(&backing[0..4], &[0xde, 0xad, 0xbe, 0xef]);
}

#[test]
fn buffer_write_u32be_direct_handles_offset_and_value_variation() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    std::env::set_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_CONST_DIRECT", "1");
    let mut constants = ConstantsPool::new();
    let write_idx = constants.intern(Constant::String("writeUInt32BE".to_string()));
    let value_idx = constants.intern(Constant::Number(0x1234_5678u32 as f64));
    let locals = vec![LocalDescriptor {
        name: "b".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetPropSkipForMethod);
    encode_u16(&mut bc, write_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, value_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::CallMethodIcCached);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "b".to_string(),
        is_fn_self_name: false,
    });

    let mut backing = Box::new([0u8; 8]);
    BUFFER_WRITE_DIRECT_TEST_PTR.store(
        backing.as_mut_ptr() as usize,
        std::sync::atomic::Ordering::SeqCst,
    );
    crate::deopt::set_active_typed_array_data_ptr_fn(buffer_write_u32be_direct_test_data_ptr);
    crate::deopt::set_active_typed_array_len_fn(buffer_write_u32be_direct_test_len);
    crate::deopt::set_active_typed_array_kind_fn(buffer_write_u32be_direct_test_kind);
    crate::deopt::set_active_buffer_write_u32be_fn(buffer_write_u32be_direct_test_fallback);
    let compiled = compile_function_with_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableHostObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostNativeObjectKind::Buffer,
        }],
        &[],
    )
    .expect("non-zero-offset Buffer.writeUInt32BE should compile with direct byte-store fallback");
    let result = compiled.func.call0();
    crate::deopt::clear_active_buffer_write_u32be_fn();
    crate::deopt::clear_active_typed_array_data_ptr_fn();
    crate::deopt::clear_active_typed_array_len_fn();
    crate::deopt::clear_active_typed_array_kind_fn();
    BUFFER_WRITE_DIRECT_TEST_PTR.store(0, std::sync::atomic::Ordering::SeqCst);
    std::env::remove_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_CONST_DIRECT");

    assert_eq!(result, 8.0);
    assert_eq!(&backing[0..4], &[0, 0, 0, 0]);
    assert_eq!(&backing[4..8], &[0x12, 0x34, 0x56, 0x78]);
}
