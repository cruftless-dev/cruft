use super::*;

#[test]
fn dcosr_ext7_inlines_direct_call_leaf_in_osr_body() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let proto = osr_proto_with_locals(bc, 4);
    let jit = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
    )
    .expect("direct-call leaf OSR body should compile");

    let mut locals = [0.0_f64, 0.0, f64::from_bits(17), 29.0];
    let result = jit.func.call_osr(locals.as_mut_ptr());
    assert_eq!(result, 32.0);
    assert_eq!(
        jit.callable_payload_direct_leaf_consumption,
        Some(CallablePayloadDirectLeafConsumptionFact {
            call_pcs: vec![6],
            callee_slots: vec![2],
        }),
        "the compiler must publish the rewritten direct leaf, not merely retain its request"
    );
}

#[test]
fn entry_upvalue_preload_admits_only_fact_matched_direct_leaf_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.display_name = "run".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "inc3".to_string(),
        is_fn_self_name: false,
    });

    let err = parse_bytecode(&proto.bytecode, &proto.constants, &proto.locals)
        .expect_err("generic LoadUpvalue must stay outside the JIT alphabet");
    assert!(
        err.contains("stable direct-callee fact"),
        "unexpected error: {err}"
    );

    let jit = compile_function_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
    )
    .expect("fact-matched LoadUpvalue preload should compile as direct leaf entry probe");

    assert_eq!(jit.func.call0(), 7.0);
}

#[test]
fn osr_upvalue_preload_consumes_fact_matched_direct_leaf_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 4);
    proto.display_name = "osr-run".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "inc3".to_string(),
        is_fn_self_name: false,
    });

    let err = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 1,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
    )
    .expect_err("OSR LoadUpvalue preload must require a fact for the target local");
    assert!(
        err.contains("stable direct-callee fact"),
        "unexpected error: {err}"
    );

    let jit = compile_function_osr_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
    )
    .expect("OSR fact-matched LoadUpvalue preload should compile");

    let mut locals = [0.0_f64, 0.0, 0.0, 4.0];
    assert_eq!(jit.func.call_osr(locals.as_mut_ptr()), 7.0);
}

#[test]
fn osr_upvalue_preload_admits_generic_direct0_stable_callee_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 0);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.display_name = "osr-call0".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "now".to_string(),
        is_fn_self_name: false,
    });

    let err = compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect_err("generic preload must still require a stable-callee fact");
    assert!(
        err.contains("stable direct-callee fact"),
        "unexpected error: {err}"
    );

    compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[StableCalleePreloadSpec {
            callee_slot: 2,
            callee_payload: 101,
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
        &[],
    )
    .expect("stable generic call0 preload should compile");
}

#[test]
fn osr_upvalue_preload_admits_stable_numeric_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 80);
    encode_op(&mut bc, Op::Lt);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.display_name = "osr-budget".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "BUDGET".to_string(),
        is_fn_self_name: false,
    });

    let err = compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect_err("numeric upvalue preload must require an explicit stable numeric fact");
    assert!(
        err.contains("stable numeric-upvalue fact"),
        "unexpected error: {err}"
    );

    compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[StableNumericUpvaluePreloadSpec { local_slot: 2 }],
    )
    .expect("fact-matched numeric upvalue preload should compile");
}

#[test]
fn osr_upvalue_preload_admits_stable_string_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.display_name = "osr-source".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "source".to_string(),
        is_fn_self_name: false,
    });

    let err = compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect_err("string upvalue preload must require an explicit stable string fact");
    assert!(
        err.contains("stable string-upvalue fact"),
        "unexpected error: {err}"
    );

    let err = compile_function_osr_with_facts_and_stable_preloads_and_string(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[StableStringUpvaluePreloadSpec { local_slot: 2 }],
    )
    .expect_err(
        "a fact-matched stable string preload alone is not an eligible mixed-domain OSR slot map",
    );
    assert!(
        err.contains("no eligible mixed-domain slot map"),
        "unexpected compile error: {err}"
    );
}

#[test]
fn osr_upvalue_preload_admits_stable_object_slot() {
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.display_name = "osr-objects".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "objects".to_string(),
        is_fn_self_name: false,
    });

    let err = compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    )
    .expect_err("object upvalue preload must require an explicit stable object fact");
    assert!(
        err.contains("stable object-upvalue fact"),
        "unexpected error: {err}"
    );

    compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[StableObjectUpvaluePreloadSpec {
            upvalue_slot: None,
            local_slot: 2,
            object_payload: 0,
            numeric_return_arity: None,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
        }],
        &[],
    )
    .expect("fact-matched object upvalue preload should compile");
}

#[test]
fn for_in_receiver_helper_on_stable_object_upvalue_is_identity() {
    let mut constants = ConstantsPool::new();
    let receiver_helper = constants.intern(Constant::String("__for_in_receiver".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, receiver_helper);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 4);
    proto.constants = constants;
    proto.display_name = "for-in-receiver".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "defaultOptions".to_string(),
        is_fn_self_name: false,
    });

    compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[StableObjectUpvaluePreloadSpec {
            upvalue_slot: None,
            local_slot: 2,
            object_payload: 0,
            numeric_return_arity: None,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
        }],
        &[],
    )
    .expect("for-in receiver helper should be identity for a proven object local");
}

#[test]
fn for_in_keys_helper_on_stable_object_receiver_returns_object_array() {
    let mut constants = ConstantsPool::new();
    let receiver_helper = constants.intern(Constant::String("__for_in_receiver".to_string()));
    let keys_helper = constants.intern(Constant::String("__for_in_keys".to_string()));
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, receiver_helper);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::LoadGlobal);
    encode_u16(&mut bc, keys_helper);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 3);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::StoreLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 4);
    encode_op(&mut bc, Op::Pop);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 5);
    proto.constants = constants;
    proto.display_name = "for-in-keys".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "defaultOptions".to_string(),
        is_fn_self_name: false,
    });

    compile_function_osr_with_facts_and_stable_preloads(
        &proto,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[StableObjectUpvaluePreloadSpec {
            upvalue_slot: None,
            local_slot: 2,
            object_payload: 0,
            numeric_return_arity: None,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
        }],
        &[],
    )
    .expect("for-in keys helper should produce an object payload for a proven object receiver");
}

#[test]
fn entry_upvalue_direct_leaf_preserves_entry_deopt_guard() {
    use crate::deopt::{
        clear_current_deopt_sites, set_current_deopt_sites, set_force_shape_trip, take_last_deopt,
        DeoptReason,
    };

    std::env::set_var("CRUFT_JIT_FORCE_SHAPE_TRIP", "1");
    let mut bc = Vec::new();
    encode_op(&mut bc, Op::LoadUpvalue);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::InitLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 2);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 4);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut proto = osr_proto_with_locals(bc, 3);
    proto.display_name = "run".to_string();
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(0),
        name: "inc3".to_string(),
        is_fn_self_name: false,
    });

    let jit = compile_function_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 2,
            leaf: DirectCallLeaf::Arg0AddConst(3.0),
        }],
    )
    .expect("direct leaf entry with shape-trip guard should compile");
    std::env::remove_var("CRUFT_JIT_FORCE_SHAPE_TRIP");

    assert_eq!(jit.deopt_sites.len(), 1, "expected one entry deopt site");
    assert!(matches!(
        jit.deopt_sites[0].reason,
        DeoptReason::ICShapeMismatch { .. }
    ));
    set_current_deopt_sites(&jit.deopt_sites);

    set_force_shape_trip(false);
    assert_eq!(jit.func.call0(), 7.0);
    assert!(
        take_last_deopt().is_none(),
        "shape-trip disabled should not deopt"
    );

    set_force_shape_trip(true);
    assert_eq!(jit.func.call0(), 0.0, "shape-trip should return sentinel");
    let state = take_last_deopt().expect("shape-trip should record deopt");
    assert!(matches!(state.reason, DeoptReason::ICShapeMismatch { .. }));
    assert_eq!(state.resume_pc, 0);
    assert!(
        state.local_values.is_empty(),
        "zero-arg entry guard should not recover phantom locals"
    );

    set_force_shape_trip(false);
    clear_current_deopt_sites();
}

static STABLE_SELF_RECURSIVE_CALL_PAYLOAD: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);
static STABLE_SELF_RECURSIVE_CALL_ARG_BITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static STABLE_SELF_RECURSIVE_LEAF_HELPER_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

extern "C" fn stable_self_recursive_call_probe(callee_payload: i64, arg0: f64) -> f64 {
    STABLE_SELF_RECURSIVE_CALL_PAYLOAD.store(callee_payload, std::sync::atomic::Ordering::SeqCst);
    STABLE_SELF_RECURSIVE_CALL_ARG_BITS.store(arg0.to_bits(), std::sync::atomic::Ordering::SeqCst);
    arg0 + 1.0
}

extern "C" fn stable_self_recursive_leaf_helper_probe(_callee_payload: i64, arg0: f64) -> f64 {
    STABLE_SELF_RECURSIVE_LEAF_HELPER_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    arg0 + 1000.0
}

#[test]
fn stable_self_callee_recursive_call_admits_raw_arg_bridge_shape() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let locals = vec![
        LocalDescriptor {
            name: "k".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
        LocalDescriptor {
            name: "syncChain".to_string(),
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
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::PushI32);
    encode_i32(&mut bc, 1);
    encode_op(&mut bc, Op::Add);
    encode_op(&mut bc, Op::Return);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(1);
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
    .expect("stable self-callee recursive call should parse");
    assert!(
        parsed.iter().any(|(_, op)| matches!(
            op,
            ParsedOp::CallDirect {
                arity: 1,
                callee_slot: 1
            }
        )),
        "expected stable self-callee recursive call to lower to CallDirect, got {parsed:?}"
    );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.display_name = "syncChain".to_string();
    proto.params = 0;
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "syncChain".to_string(),
        is_fn_self_name: true,
    });

    STABLE_SELF_RECURSIVE_CALL_PAYLOAD.store(0, std::sync::atomic::Ordering::SeqCst);
    STABLE_SELF_RECURSIVE_CALL_ARG_BITS.store(0, std::sync::atomic::Ordering::SeqCst);
    crate::deopt::set_active_call_direct1_fn(stable_self_recursive_call_probe);
    let compiled = compile_function_with_stable_preloads(
        &proto,
        &[StableCalleePreloadSpec {
            callee_slot: 1,
            callee_payload: 301,
            object_return_nonnull_guard_factory: false,
            object_arg_param_mask: 0,
            object_mutation_arg_param_mask: 0,
            bytecode_effect_descriptor: None,
            pure_primitive_boolean_predicate_effect: false,
            string_return_arity: None,
            numeric_return_arity: Some(1),
        }],
        &[],
        &[],
        &[],
    )
    .expect("raw recursive-arg shape should compile through the numeric direct-call bridge");
    let result = compiled.func.call0();
    crate::deopt::clear_active_call_direct1_fn();

    assert_eq!(result, 2.0);
    assert_eq!(
        STABLE_SELF_RECURSIVE_CALL_PAYLOAD.load(std::sync::atomic::Ordering::SeqCst),
        301
    );
    assert_eq!(
        f64::from_bits(
            STABLE_SELF_RECURSIVE_CALL_ARG_BITS.load(std::sync::atomic::Ordering::SeqCst)
        ),
        0.0
    );
}

#[test]
fn stable_self_callee_recursive_call_leaf_elides_helper_for_integer_depth() {
    let _guard = ENV_TEST_LOCK.lock().unwrap();
    let locals = vec![
        LocalDescriptor {
            name: "k".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        },
        LocalDescriptor {
            name: "syncChain".to_string(),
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
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 1);
    encode_op(&mut bc, Op::LoadLocal);
    encode_u16(&mut bc, 0);
    encode_op(&mut bc, Op::Call);
    encode_u8(&mut bc, 1);
    encode_op(&mut bc, Op::Return);

    let mut stable_callees = std::collections::HashSet::new();
    stable_callees.insert(1);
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
    .expect("stable self-callee recursive call should parse");
    assert!(
            parsed.iter().any(|(_, op)| matches!(
                op,
                ParsedOp::CallDirect {
                    arity: 1,
                    callee_slot: 1
                }
            )),
            "expected stable self-callee recursive call to parse as CallDirect before leaf publication, got {parsed:?}"
        );

    let mut proto = osr_proto_with_locals(bc, 2);
    proto.display_name = "syncChain".to_string();
    proto.params = 1;
    proto.locals = locals;
    proto.upvalues.push(UpvalueDescriptor {
        source: rusty_js_bytecode::UpvalueSource::Local(1),
        name: "syncChain".to_string(),
        is_fn_self_name: true,
    });

    STABLE_SELF_RECURSIVE_LEAF_HELPER_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    crate::deopt::set_active_call_direct1_fn(stable_self_recursive_leaf_helper_probe);
    let compiled = compile_function_with_direct_call_leafs(
        &proto,
        &[DirectCallLeafSpec {
            callee_slot: 1,
            leaf: DirectCallLeaf::Arg0RecursiveDecAdd {
                base: 1,
                add: 1,
                step: 1,
            },
        }],
    )
    .expect("recursive decrement/add leaf should compile without helper bridge");
    assert_eq!(compiled.func.call1(8.0), 9.0);
    assert_eq!(compiled.func.call1(0.0), 1.0);
    assert_eq!(compiled.func.call1(-2.0), 1.0);
    crate::deopt::clear_active_call_direct1_fn();
    assert_eq!(
        STABLE_SELF_RECURSIVE_LEAF_HELPER_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "direct recursive leaf must not call jit_call_direct1"
    );
}
