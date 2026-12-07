use super::*;

static PATH_LOCAL_PRELOAD_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

extern "C" fn path_local_preload_host_method1_numret(
    receiver_payload: i64,
    prop_idx: i64,
    arg0_payload: i64,
) -> f64 {
    assert_eq!(receiver_payload, 701);
    assert_eq!(prop_idx, 0);
    assert_ne!(arg0_payload, 0);
    PATH_LOCAL_PRELOAD_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    1.0
}

#[test]
fn node_api_host_native_candidates_are_receiver_qualified() {
    let mut constants = ConstantsPool::new();
    let other_idx = constants.intern(Constant::String("__nodeApiProbeOther".to_string()));
    let alloc_idx = constants.intern(Constant::String("alloc".to_string()));
    let locals = vec![LocalDescriptor {
        name: "__nodeApiProbeOther".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, other_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, alloc_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let err = parse_bytecode(&bc, &constants, &locals)
        .expect_err("unknown receiver must not match host-native candidate table");
    assert!(
            err.contains(
                "generic object method '__nodeApiProbeOther.alloc' arity 1 reached method-call lowering gate"
            ),
            "expected generic method gate for unknown receiver, got {err}"
        );
    assert!(
        !err.contains("host-native candidate"),
        "key-only host-native match would be unsound: {err}"
    );
}

#[test]
fn node_api_path_parse_result_name_lowers_to_owned_string() {
    let mut constants = ConstantsPool::new();
    let path_idx = constants.intern(Constant::String("__nodeApiProbePath".to_string()));
    let parse_idx = constants.intern(Constant::String("parse".to_string()));
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let locals = vec![LocalDescriptor {
        name: "__nodeApiProbePath".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: true,
        pure_local_no_mirror: false,
    }];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, path_idx);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, parse_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, name_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let parsed = parse_bytecode(&bc, &constants, &locals)
        .expect("path.parse object-result property should reach parsed publication gate");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1String { prop_idx } if *prop_idx == parse_idx
        )),
        "expected path.parse(...).name fused string bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    compile_function_osr(&proto)
        .expect("path.parse .name.length should lower through the owned string length bridge");
}

#[test]
fn node_api_path_namespace_upvalue_preload_admits_host_method() {
    let mut constants = ConstantsPool::new();
    let parse_idx = constants.intern(Constant::String("parse".to_string()));
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let length_idx = constants.intern(Constant::String("length".to_string()));
    let locals = vec![LocalDescriptor {
        name: "P".to_string(),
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
    encode_u16(&mut bc, parse_idx);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, name_idx);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, length_idx);
    encode_op(&mut bc, Op::Return);

    let mut stable_host_globals = std::collections::HashMap::new();
    stable_host_globals.insert(0, crate::ic_table::HostGlobalObjectKind::Path);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &std::collections::HashSet::new(),
        &stable_host_globals,
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured path namespace preload should admit path.parse host method");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::StableHostGlobalObjectPreload {
                upvalue_slot: 0,
                local_slot: 0,
                object_kind: crate::ic_table::HostGlobalObjectKind::Path
            }
        )),
        "expected stable host-global preload, got {parsed:?}"
    );
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1String { prop_idx } if *prop_idx == parse_idx
        )),
        "expected fused path.parse(...).name string bridge, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 1);
    proto.constants = constants;
    proto.locals[0] = locals[0].clone();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "P".to_string(),
        is_fn_self_name: false,
    });
    compile_function_with_stable_host_global_preloads(
        &proto,
        &[StableHostGlobalObjectPreloadSpec {
            local_slot: 0,
            object_payload: 201,
            object_kind: crate::ic_table::HostGlobalObjectKind::Path,
        }],
    )
    .expect("captured path namespace host-global preload should compile through .name.length");
}

#[test]
fn node_api_path_local_preload_recovers_method_fact_across_string_branch() {
    let mut constants = ConstantsPool::new();
    let is_absolute_idx = constants.intern(Constant::String("isAbsolute".to_string()));
    let slash_idx = constants.intern(Constant::String("/tmp/demo.js".to_string()));
    let relative_idx = constants.intern(Constant::String("demo.js".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "path".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
        LocalDescriptor {
            name: "absolute".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, is_absolute_idx);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::JumpIfFalse);
    encode_i32(&mut bc, 8);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, slash_idx);
    encode_op(&mut bc, Op::Jump);
    encode_i32(&mut bc, 3);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, relative_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::ReturnUndef);

    let mut stable_host_globals = std::collections::HashMap::new();
    stable_host_globals.insert(0, crate::ic_table::HostGlobalObjectKind::Path);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &std::collections::HashSet::new(),
        &stable_host_globals,
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("Path method fact must survive a branch-selected string argument");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1NumRet { prop_idx } if *prop_idx == is_absolute_idx
        )),
        "expected branch-carried path.isAbsolute native method fact, got {parsed:?}"
    );
    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals.clone_from(&locals);
    let jit = compile_function_with_stable_host_global_preloads(
        &proto,
        &[StableHostGlobalObjectPreloadSpec {
            local_slot: 0,
            object_payload: 701,
            object_kind: crate::ic_table::HostGlobalObjectKind::Path,
        }],
    )
    .expect("Path local branch call should compile when its Boolean result is consumed");

    PATH_LOCAL_PRELOAD_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    crate::set_active_host_method1_numret_fn(path_local_preload_host_method1_numret);
    let mut locals = [f64::from_bits(701), 1.0];
    let result = jit.func.call_osr(locals.as_mut_ptr());
    crate::deopt::clear_active_host_method1_numret_fn();
    assert!(
        result.is_nan(),
        "the fixture returns undefined after consuming the Boolean result"
    );
    assert_eq!(
        PATH_LOCAL_PRELOAD_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the generated Path method packet must invoke the configured host ABI exactly once"
    );
}

#[test]
fn node_api_path_scalar_helpers_admit_import_namespace_receiver() {
    let mut constants = ConstantsPool::new();
    let path_idx = constants.intern(Constant::String("P".to_string()));
    let basename_idx = constants.intern(Constant::String("basename".to_string()));
    let dirname_idx = constants.intern(Constant::String("dirname".to_string()));
    let extname_idx = constants.intern(Constant::String("extname".to_string()));
    let arg_idx = constants.intern(Constant::String("/tmp/demo.txt".to_string()));
    let locals = vec![LocalDescriptor {
        name: "P".to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    }];

    for prop_idx in [basename_idx, dirname_idx, extname_idx] {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::Dup);
        encode_op(&mut bc, Op::GetProp);
        encode_u16(&mut bc, prop_idx);
        encode_op(&mut bc, Op::PushConst);
        encode_u16(&mut bc, arg_idx);
        encode_op(&mut bc, Op::CallMethod);
        encode_u8(&mut bc, 1);
        encode_op(&mut bc, Op::Return);

        let parsed = parse_bytecode(&bc, &constants, &locals)
            .expect("path scalar helper should enter the host-native parsed alphabet");
        assert!(
            parsed.iter().any(|(_, op)| matches!(
                op,
                ParsedOp::HostNativeMethod1String { prop_idx: actual }
                    if *actual == prop_idx
            )),
            "expected string bridge for prop {prop_idx}, got {parsed:?}"
        );

        let mut proto = osr_proto_with_locals(bc, 1);
        proto.constants = constants.clone();
        proto.locals[0] = locals[0].clone();
        compile_function_osr(&proto).expect("path scalar helper host-native bridge should compile");
    }
    assert!(matches!(constants.get(path_idx), Some(Constant::String(name)) if name == "P"));
}

#[test]
fn entry_stable_string_upvalue_slice2_and_substr2_lower_to_owned_string() {
    for method in ["slice", "substr"] {
        let mut constants = ConstantsPool::new();
        let method_idx = constants.intern(Constant::String(method.to_string()));
        let locals = vec![LocalDescriptor {
            name: "<entry.string-upvalue.8.text>".to_string(),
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
        encode_u16(&mut bc, method_idx);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 1);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 3);
        encode_op(&mut bc, Op::CallMethod);
        encode_u8(&mut bc, 2);
        encode_op(&mut bc, Op::Return);

        let parsed = parse_bytecode_with_stable_callee_preloads(
            &bc,
            &constants,
            &locals,
            &std::collections::HashSet::new(),
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
            &std::collections::HashSet::from([0]),
        )
        .expect("stable string upvalue slice(start,end) should enter string lane");
        assert!(
            parsed.iter().any(|(_, op)| matches!(
                op,
                ParsedOp::HostNativeMethod2String { prop_idx } if *prop_idx == method_idx
            )),
            "expected HostNativeMethod2String for stable string .{method}, got {parsed:?}"
        );

        let mut proto = osr_proto_with_locals(bc, 1);
        proto.constants = constants;
        proto.locals[0] = locals[0].clone();
        proto.upvalues.push(UpvalueDescriptor {
            source: rusty_js_bytecode::UpvalueSource::Local(0),
            name: "text".to_string(),
            is_fn_self_name: false,
        });
        compile_function_with_stable_preloads_and_string(
            &proto,
            &[],
            &[],
            &[],
            &[],
            &[StableStringUpvaluePreloadSpec { local_slot: 0 }],
        )
        .unwrap_or_else(|err| {
            panic!(
                "stable string .{method}(start,end) should compile to owned-string result: {err}"
            )
        });
    }
}

#[test]
fn node_api_stable_upvalue_tailcall_admits_captured_callee_but_refuses_unlicensed_string_arg() {
    let mut constants = ConstantsPool::new();
    let parse_idx = constants.intern(Constant::String("parse".to_string()));
    let path_arg_idx = constants.intern(Constant::String("/tmp/demo.txt".to_string()));
    let name_idx = constants.intern(Constant::String("name".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "eat".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
        LocalDescriptor {
            name: "P".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, parse_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, path_arg_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, name_idx);
    encode_op(&mut bc, Op::TailCall);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(0);
    let mut stable_host_globals = std::collections::HashMap::new();
    stable_host_globals.insert(1, crate::ic_table::HostGlobalObjectKind::Path);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_callees,
        &stable_host_globals,
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("stable captured callee TailCall should parse as CallDirect");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 0
            }
        )),
        "expected TailCall 1 over stable callee to become CallDirect, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "eat".to_string(),
        is_fn_self_name: false,
    });
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "P".to_string(),
        is_fn_self_name: false,
    });
    let error = compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 0,
            callee_payload: 301,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
        &[StableHostGlobalObjectPreloadSpec {
            local_slot: 1,
            object_payload: 302,
            object_kind: crate::ic_table::HostGlobalObjectKind::Path,
        }],
        &[],
        &[],
    )
    .expect_err("unlicensed string argument must not enter the numeric object-return bridge");
    assert!(
        error.contains("CallDirect1ObjRet lowering requires numeric arg0; got OwnedStringResult"),
        "stable preload must preserve the direct-call argument-domain mouth: {error}"
    );
}

#[test]
fn node_api_path_normalize_upvalue_preload_lowers_string_result() {
    let mut constants = ConstantsPool::new();
    let normalize_idx = constants.intern(Constant::String("normalize".to_string()));
    let path_arg_idx = constants.intern(Constant::String("/tmp/demo/../file.txt".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "eat".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
        LocalDescriptor {
            name: "P".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, normalize_idx);
    encode_op(&mut bc, Op::PushConst);
    encode_u16(&mut bc, path_arg_idx);
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::TailCall);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(0);
    let mut stable_host_globals = std::collections::HashMap::new();
    stable_host_globals.insert(1, crate::ic_table::HostGlobalObjectKind::Path);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_callees,
        &stable_host_globals,
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured Path.normalize should parse as string-return host method");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod1String { prop_idx } if *prop_idx == normalize_idx
        )),
        "expected Path.normalize to lower as HostNativeMethod1String, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "eat".to_string(),
        is_fn_self_name: false,
    });
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "P".to_string(),
        is_fn_self_name: false,
    });
    compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 0,
            callee_payload: 401,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
        &[StableHostGlobalObjectPreloadSpec {
            local_slot: 1,
            object_payload: 402,
            object_kind: crate::ic_table::HostGlobalObjectKind::Path,
        }],
        &[],
        &[],
    )
    .expect("captured Path.normalize string-return bridge should compile");
}

#[test]
fn node_api_path_join_upvalue_preload_lowers_string_result() {
    let mut constants = ConstantsPool::new();
    let join_idx = constants.intern(Constant::String("join".to_string()));
    let arg0_idx = constants.intern(Constant::String("/tmp".to_string()));
    let arg1_idx = constants.intern(Constant::String("demo".to_string()));
    let arg2_idx = constants.intern(Constant::String("asset".to_string()));
    let arg3_idx = constants.intern(Constant::String("file.txt".to_string()));
    let locals = vec![
        LocalDescriptor {
            name: "eat".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
        LocalDescriptor {
            name: "P".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
    ];
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::Dup);
    encode_op(&mut bc, Op::GetProp);
    encode_u16(&mut bc, join_idx);
    for idx in [arg0_idx, arg1_idx, arg2_idx, arg3_idx] {
        encode_op(&mut bc, Op::PushConst);
        encode_u16(&mut bc, idx);
    }
    encode_op(&mut bc, Op::CallMethod);
    encode_u8(&mut bc, 4);
    encode_op(&mut bc, Op::TailCall);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(0);
    let mut stable_host_globals = std::collections::HashMap::new();
    stable_host_globals.insert(1, crate::ic_table::HostGlobalObjectKind::Path);
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &bc,
        &constants,
        &locals,
        &stable_callees,
        &stable_host_globals,
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .expect("captured Path.join should parse as arity-4 string-return host method");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::HostNativeMethod4String { prop_idx } if *prop_idx == join_idx
        )),
        "expected Path.join to lower as HostNativeMethod4String, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.constants = constants;
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "eat".to_string(),
        is_fn_self_name: false,
    });
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "P".to_string(),
        is_fn_self_name: false,
    });
    compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 0,
            callee_payload: 501,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: None,
        }],
        &[StableHostGlobalObjectPreloadSpec {
            local_slot: 1,
            object_payload: 502,
            object_kind: crate::ic_table::HostGlobalObjectKind::Path,
        }],
        &[],
        &[],
    )
    .expect("captured Path.join arity-4 string-return bridge should compile");
}
